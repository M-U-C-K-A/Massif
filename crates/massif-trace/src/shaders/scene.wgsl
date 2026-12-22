// The scene and its surfaces: where a ray's point lies in the textures,
// the models' faces, the sky. (Kept from the first engine: measured and
// read, they are right.)

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> grid: array<u32>;
@group(0) @binding(2) var<storage, read> records: array<u32>;
@group(0) @binding(3) var<storage, read> tree: array<u32>;
@group(0) @binding(4) var<storage, read> voxels: array<u32>;
@group(0) @binding(5) var<storage, read> pyramid: array<u32>;
@group(0) @binding(6) var<storage, read> materials: array<vec4<u32>>;
@group(0) @binding(9) var atlas: texture_2d_array<f32>;
@group(0) @binding(10) var atlas_sampler: sampler;
@group(0) @binding(11) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(12) var multi_lut: texture_2d<f32>;
@group(0) @binding(13) var sky_view_lut: texture_2d<f32>;
@group(0) @binding(14) var lut_sampler: sampler;
@group(0) @binding(15) var<storage, read> lights: array<u32>;
@group(0) @binding(18) var fine_atlas: texture_2d_array<f32>;

const UNIFORM: u32 = 0x80000000u;
const CLASS_CUTOUT: u32 = 2u;
const CLASS_WATER: u32 = 3u;
const CLASS_SHAPED: u32 = 5u;
const CLASS_BLADES: u32 = 6u;
const EPS: f32 = 0.004;
const GLOW: f32 = 0.05;

var<private> LOD_U: f32;

// Random numbers (PCG).
fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash3(p: vec3<i32>) -> f32 {
    let h = pcg(u32(p.x) * 73856093u ^ u32(p.y) * 19349663u ^ u32(p.z) * 83492791u);
    return f32(h >> 8u) / 16777216.0;
}

fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 1e-9);
    if (n.z < 0.0) {
        return (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    }
    return p;
}

// The level of a texture's detail on a surface `t` from where the ray
// started, seen at `facing` (the cosine between the ray and the normal):
// the texture's pixels about one a pixel of the image (the 16 of a block's
// side over its size on screen), coarser the more slanting, so that far
// land and leaves do not flicker; the finest up close, as crisp as the game.
fn texture_lod(t: f32, facing: f32) -> f32 {
    let size = t * P.up.w * 16.0 / sqrt(max(facing, 0.05));
    return clamp(log2(max(size, 1e-6)), 0.0, 4.0);
}

// The same for a texture of the fine atlas, 64 pixels a side.
fn fine_lod(t: f32, facing: f32) -> f32 {
    let size = t * P.up.w * 64.0 / sqrt(max(facing, 0.05));
    return clamp(log2(max(size, 1e-6)), 0.0, 6.0);
}

// Whether a texture of alpha `a` (filtered: the share of its pixels there
// that are not holes) stops this sample's ray in `cell`: as often as `a`
// says, a threshold of its own each sample and each cell, so that leaves
// far off add up to their coverage, not to a fixed pattern of holes.
fn covers(a: f32, cell: vec3<i32>) -> bool {
    return a > fract(LOD_U * 7.31 + hash3(cell));
}

struct Quad {
    origin: vec3<f32>,
    u: vec3<f32>,
    v: vec3<f32>,
    // The texture's coordinates at the corner, and how they go along u
    // (xy) and along v (zw).
    st: vec2<f32>,
    ds: vec4<f32>,
    layer: u32,
    tinted: bool,
    holes: bool,
    triangle: bool,
    // Its layer is in the fine atlas.
    fine: bool,
}

fn quad_at(i: u32) -> Quad {
    let at = u32(P.lens.z) + i * 4u;
    let a = materials[at];
    let b = materials[at + 1u];
    let c = materials[at + 2u];
    let d = materials[at + 3u];
    var q: Quad;
    q.origin = bitcast<vec3<f32>>(a.xyz);
    q.layer = a.w & 0xffffu;
    q.tinted = ((a.w >> 18u) & 1u) != 0u;
    q.holes = ((a.w >> 19u) & 1u) != 0u;
    q.triangle = ((a.w >> 20u) & 1u) != 0u;
    q.fine = ((a.w >> 21u) & 1u) != 0u;
    q.u = bitcast<vec3<f32>>(b.xyz);
    q.v = bitcast<vec3<f32>>(c.xyz);
    q.st = vec2<f32>(bitcast<f32>(b.w), bitcast<f32>(c.w));
    q.ds = bitcast<vec4<f32>>(d);
    return q;
}

// Where on a face the point h (the block's space) lies: (a, b) along its
// edges, which need not be square to each other.
fn quad_coords(q: Quad, h: vec3<f32>) -> vec2<f32> {
    let d = h - q.origin;
    let uu = dot(q.u, q.u);
    let uv = dot(q.u, q.v);
    let vv = dot(q.v, q.v);
    let du = dot(d, q.u);
    let dv = dot(d, q.v);
    return vec2<f32>(vv * du - uv * dv, uu * dv - uv * du) / max(uu * vv - uv * uv, 1e-20);
}

// Whether (a, b) is on the face: its parallelogram, or its triangle.
fn quad_inside(q: Quad, ab: vec2<f32>) -> bool {
    if (any(ab < vec2<f32>(0.0)) || any(ab > vec2<f32>(1.0))) {
        return false;
    }
    return !q.triangle || ab.x + ab.y <= 1.0;
}

// The texture's coordinates at (a, b) on a face.
fn quad_uv(q: Quad, ab: vec2<f32>) -> vec2<f32> {
    return q.st + ab.x * q.ds.xy + ab.y * q.ds.zw;
}

// A face's texture at uv, seen from t away.
fn quad_texel(q: Quad, uv: vec2<f32>, t: f32) -> vec4<f32> {
    if (q.fine) {
        return textureSampleLevel(fine_atlas, atlas_sampler, uv, i32(q.layer), fine_lod(t, 1.0));
    }
    return textureSampleLevel(atlas, atlas_sampler, uv, i32(q.layer), texture_lod(t, 1.0));
}

// The nearest of the `count` faces from `first` of the model of the block
// at `owner` that a ray from ro along rd crosses between t0 and t1 (holes
// in their texture let it through): (t, the face's number), or y < 0.
fn faces_hit(first: u32, count: u32, ro: vec3<f32>, rd: vec3<f32>, owner: vec3<i32>, t0: f32, t1: f32, cell: vec3<i32>) -> vec2<f32> {
    let o = ro - vec3<f32>(owner);
    var best = vec2<f32>(t1, -1.0);
    for (var k = 0u; k < count; k++) {
        let q = quad_at(first + k);
        let n = cross(q.u, q.v);
        let denom = dot(rd, n);
        if (abs(denom) < 1e-12) {
            continue;
        }
        let t = dot(q.origin - o, n) / denom;
        // A face on the side the ray came in by counts (t at t0).
        if (t <= 1e-5 || t < t0 - 1e-3 || t >= best.x) {
            continue;
        }
        let ab = quad_coords(q, o + rd * t);
        if (!quad_inside(q, ab)) {
            continue;
        }
        if (q.holes && !covers(quad_texel(q, quad_uv(q, ab), t).a, cell)) {
            continue;
        }
        best = vec2<f32>(t, f32(k));
    }
    return best;
}

// The face of a model met in a cell: how far, its number in the model
// (-1: none), the model's material and its block.
struct ShapedHit {
    t: f32,
    quad: i32,
    mat: u32,
    cell: vec3<i32>,
}

// The nearest face a ray from ro along rd crosses in the cell at `cell`,
// of material mat, between t0 and t1: of its own model, or of the models
// of the neighbours that reach into it.
fn shaped_hit(mat: u32, ro: vec3<f32>, rd: vec3<f32>, cell: vec3<i32>, t0: f32, t1: f32) -> ShapedHit {
    var best: ShapedHit;
    best.t = t1;
    best.quad = -1;
    best.mat = mat;
    best.cell = cell;
    let w = materials[mat * 3u + 1u];
    // The box around the model's faces first: most rays miss a carpet.
    let o = ro - vec3<f32>(cell);
    let b = w.w;
    let lo = vec3<f32>(f32(b & 31u), f32((b >> 5u) & 31u), f32((b >> 10u) & 31u)) / 16.0 - 1e-3;
    let hi = vec3<f32>(f32((b >> 15u) & 31u), f32((b >> 20u) & 31u), f32((b >> 25u) & 31u)) / 16.0 + 1e-3;
    let inv = 1.0 / select(rd, select(vec3<f32>(-1e-12), vec3<f32>(1e-12), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-12));
    let ta = (lo - o) * inv;
    let tb = (hi - o) * inv;
    let near = max(max(min(ta.x, tb.x), min(ta.y, tb.y)), min(ta.z, tb.z));
    let far = min(min(max(ta.x, tb.x), max(ta.y, tb.y)), max(ta.z, tb.z));
    if (w.z > 0u && far >= max(near, 0.0) && near <= t1) {
        let own = faces_hit(w.y, w.z, ro, rd, cell, t0, t1, cell);
        if (own.y >= 0.0) {
            best.t = own.x;
            best.quad = i32(own.y);
        }
    }
    var ghosts = materials[mat * 3u + 2u].w;
    while (ghosts != 0u) {
        let bit = firstTrailingBit(ghosts);
        ghosts &= ghosts - 1u;
        let n = cell + vec3<i32>(i32(bit % 3u) - 1, i32((bit / 3u) % 3u) - 1, i32(bit / 9u) - 1);
        let nm = material_at(n);
        if (nm == 0u || class_of(materials[nm * 3u]) != CLASS_SHAPED) {
            continue;
        }
        let nw = materials[nm * 3u + 1u];
        let g = faces_hit(nw.y, nw.z, ro, rd, n, t0, best.t, cell);
        if (g.y >= 0.0) {
            best.t = g.x;
            best.quad = i32(g.y);
            best.mat = nm;
            best.cell = n;
        }
    }
    return best;
}

fn level_offset(l: u32) -> u32 {
    return P.level_off[l >> 2u][l & 3u];
}

fn level_width(l: u32) -> u32 {
    return P.level_w[l >> 2u][l & 3u];
}

// One above the highest block a ray can reach in the square of 2^l chunks
// holding chunk (cx, cz), from the bottom of the scene.
fn top_at(l: u32, cx: i32, cz: i32) -> i32 {
    return i32(pyramid[level_offset(l) + u32(cz >> l) * level_width(l) + u32(cx >> l)]);
}

fn has_bit(lo: u32, hi: u32, i: u32) -> bool {
    if (i < 32u) {
        return ((lo >> i) & 1u) != 0u;
    }
    return ((hi >> (i - 32u)) & 1u) != 0u;
}

// The bits set below bit i.
fn rank(lo: u32, hi: u32, i: u32) -> u32 {
    if (i < 32u) {
        return countOneBits(lo & ((1u << i) - 1u));
    }
    return countOneBits(lo) + countOneBits(hi & ((1u << (i - 32u)) - 1u));
}

fn voxel_material(index: u32) -> u32 {
    let w = voxels[index >> 1u];
    return (w >> ((index & 1u) * 16u)) & 0xffffu;
}

// The material of the block at v (0: air, or nothing kept there).
fn material_at(v: vec3<i32>) -> u32 {
    let dims = vec3<i32>(P.grid.x * 16, P.grid.z, P.grid.y * 16);
    if (any(v < vec3<i32>(0)) || any(v >= dims)) {
        return 0u;
    }
    let cx = v.x >> 4u;
    let cz = v.z >> 4u;
    if (v.y >= top_at(0u, cx, cz)) {
        return 0u;
    }
    let slot = grid[u32(cz) * u32(P.grid.x) + u32(cx)];
    if (slot == 0u) {
        return 0u;
    }
    let rec = (slot - 1u) * P.info.x;
    let entry = records[rec + 4u + u32(v.y >> 4u)];
    if (entry == 0u) {
        return 0u;
    }
    if ((entry & UNIFORM) != 0u) {
        return entry & 0xffffu;
    }
    let base = records[rec + 1u];
    let root = base + entry - 1u;
    let b = (v & vec3<i32>(15)) >> vec3<u32>(2u);
    let bi = u32(b.x + b.z * 4 + b.y * 16);
    let mlo = tree[root];
    let mhi = tree[root + 1u];
    if (!has_bit(mlo, mhi, bi)) {
        return 0u;
    }
    let brick = base + tree[root + 2u] + rank(mlo, mhi, bi) * 3u;
    let w = v & vec3<i32>(3);
    let vi = u32(w.x + w.z * 4 + w.y * 16);
    let blo = tree[brick];
    let bhi = tree[brick + 1u];
    if (!has_bit(blo, bhi, vi)) {
        return 0u;
    }
    let data = tree[brick + 2u];
    if ((data & UNIFORM) != 0u) {
        return data & 0xffffu;
    }
    return voxel_material(records[rec + 2u] + data + rank(blo, bhi, vi));
}

fn class_of(m: vec4<u32>) -> u32 {
    return (m.y >> 16u) & 7u;
}

// The texture of the face of material m a ray going along rd entered at p
// through a face across `axis`: its coordinates and its layer.
fn face_uv(m: vec4<u32>, p: vec3<f32>, axis: i32, rd: vec3<f32>) -> vec3<f32> {
    let f = fract(p);
    var uv: vec2<f32>;
    var up = false;
    if (axis == 1) {
        up = rd.y < 0.0;
        uv = vec2<f32>(f.x, f.z);
    } else if (axis == 0) {
        // East (+x) when the ray goes west.
        uv = vec2<f32>(select(f.z, 1.0 - f.z, rd.x < 0.0), 1.0 - f.y);
    } else {
        // South (+z) when the ray goes north.
        uv = vec2<f32>(select(1.0 - f.x, f.x, rd.z < 0.0), 1.0 - f.y);
    }
    // A log's ends are across its axis: 0 y, 1 x, 2 z.
    let log_axis = (m.y >> 19u) & 3u;
    let ends = select(select(2, 0, log_axis == 1u), 1, log_axis == 0u);
    var layer: u32;
    if (axis == ends) {
        if (axis == 1 && !up) {
            layer = m.y & 0xffffu;
        } else {
            layer = m.x & 0xffffu;
        }
    } else {
        layer = m.x >> 16u;
        if (axis != 1 && log_axis != 0u) {
            // A log lying down: its bark runs along it.
            uv = vec2<f32>(uv.y, uv.x);
        }
    }
    return vec3<f32>(uv, f32(layer));
}

// A hash of a block's position: which of its turns it takes (the same as
// the 3D views').
fn turn_hash(c: vec3<i32>) -> u32 {
    var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 19349663u) ^ (u32(c.z) * 83492791u);
    h ^= h >> 13u;
    h *= 0x5bd1e995u;
    h ^= h >> 15u;
    return h;
}

// uv turned `quarters` (tops only: sides stay upright) and mirrored.
fn turn_uv(uv0: vec2<f32>, quarters: u32, mirrored: bool, top: bool) -> vec2<f32> {
    var uv = uv0;
    if (mirrored) {
        uv.x = 1.0 - uv.x;
    }
    if (top) {
        if (quarters == 1u) {
            uv = vec2<f32>(1.0 - uv.y, uv.x);
        } else if (quarters == 2u) {
            uv = vec2<f32>(1.0 - uv.x, 1.0 - uv.y);
        } else if (quarters == 3u) {
            uv = vec2<f32>(uv.y, 1.0 - uv.x);
        }
    }
    return uv;
}

fn basis(n: vec3<f32>) -> mat3x3<f32> {
    let a = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(n.x) > 0.5);
    let b = normalize(cross(n, a));
    let t = cross(b, n);
    return mat3x3<f32>(t, b, n);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(c, vec3<f32>(2.2));
}

fn unpack_rgb(u: u32) -> vec3<f32> {
    return srgb_to_linear(vec3<f32>(f32(u & 255u), f32((u >> 8u) & 255u), f32((u >> 16u) & 255u)) / 255.0);
}

fn observer_r() -> f32 {
    return BOTTOM + max(P.air.w, 0.001);
}

// The sky's light along d (the sun's disc aside), from the sky-view table.
fn sky(d: vec3<f32>) -> vec3<f32> {
    let r = observer_r();
    var cos_az = 1.0;
    let ls = length(P.sun.xz);
    let ld = length(d.xz);
    if (ls > 1e-4 && ld > 1e-4) {
        cos_az = dot(P.sun.xz / ls, d.xz / ld);
    }
    let l = textureSampleLevel(sky_view_lut, lut_sampler, sky_view_uv(r, d.y, cos_az), 0.0).rgb;
    return l * P.sun_light.rgb * P.sun_light.w;
}

// Light the air scatters more than once, a unit of scattering (Hillaire's
// isotropic approximation), at the eyes' height.
fn multi_scattering() -> vec3<f32> {
    let uv = vec2<f32>(P.sun.y * 0.5 + 0.5, clamp(P.air.w / (TOP - BOTTOM), 0.0, 1.0));
    let st = (uv * (MULTI_SIZE - 1.0) + 0.5) / MULTI_SIZE;
    return textureSampleLevel(multi_lut, lut_sampler, st, 0.0).rgb * P.sun_light.rgb * P.sun_light.w;
}

fn schlick(f0: vec3<f32>, c: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - clamp(c, 0.0, 1.0), 5.0);
}

fn ggx_d(nh: f32, a2: f32) -> f32 {
    let d = max(1.0 - min(nh*nh,1.0) * (1.0 - a2), a2);
    return a2 / (PI * d * d);
}

fn smith_g1(nx: f32, a2: f32) -> f32 {
    return 2.0 * nx / (nx + sqrt(a2 + (1.0 - a2) * nx * nx));
}

// A microfacet normal seen from v (Heitz's sampling of the visible
// normals), in the frame of n.
fn sample_vndf(v: vec3<f32>, alpha: f32, u1: f32, u2: f32) -> vec3<f32> {
    let vh = normalize(vec3<f32>(alpha * v.x, alpha * v.y, v.z));
    let lensq = vh.x * vh.x + vh.y * vh.y;
    var t1 = vec3<f32>(1.0, 0.0, 0.0);
    if (lensq > 0.0) {
        t1 = vec3<f32>(-vh.y, vh.x, 0.0) / sqrt(lensq);
    }
    let t2 = cross(vh, t1);
    let r = sqrt(u1);
    let phi = 2.0 * PI * u2;
    let p1 = r * cos(phi);
    let s = 0.5 * (1.0 + vh.z);
    let p2 = (1.0 - s) * sqrt(max(1.0 - p1 * p1, 0.0)) + s * r * sin(phi);
    let nh = p1 * t1 + p2 * t2 + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * vh;
    return normalize(vec3<f32>(alpha * nh.x, alpha * nh.y, max(0.0, nh.z)));
}

// The media of the scene, each thinning exponentially with height: 0 the
// air, 1 the haze (aerosols), 2 the fog. Per block (a metre).
fn medium_base(k: i32) -> f32 {
    if (k == 2) {
        return P.fog.y;
    }
    return P.media.y;
}

fn medium_height(k: i32) -> f32 {
    if (k == 0) {
        return RAYLEIGH_HEIGHT * 1000.0;
    }
    if (k == 1) {
        return MIE_HEIGHT * 1000.0;
    }
    return P.fog.z;
}

fn medium_extinction(k: i32) -> vec3<f32> {
    if (k == 0) {
        return RAYLEIGH_SCATTERING * 0.001 * P.air.x;
    }
    if (k == 1) {
        return vec3<f32>(MIE_EXTINCTION * 0.001 * P.air.y);
    }
    return vec3<f32>(P.fog.x);
}

fn medium_scattering(k: i32) -> vec3<f32> {
    if (k == 1) {
        return vec3<f32>(MIE_SCATTERING * 0.001 * P.air.y);
    }
    return medium_extinction(k);
}

fn medium_phase(k: i32, c: f32) -> f32 {
    if (k == 0) {
        return rayleigh_phase(c);
    }
    if (k == 1) {
        return mie_phase(c, P.air.z);
    }
    return hg_phase(c, P.fog.w);
}

fn density(k: i32, y: f32) -> f32 {
    return exp(clamp(-(y - medium_base(k)) / medium_height(k), -40.0, 8.0));
}

// The integral of the density along a ray from height oy going up dy a
// block, over t blocks.
fn depth_along(k: i32, oy: f32, dy: f32, t: f32) -> f32 {
    let h = medium_height(k);
    let a = density(k, oy);
    if (abs(dy * t) < h * 1e-3) {
        return a * t;
    }
    let b = density(k, oy + dy * t);
    return h / dy * (a - b);
}

fn medium_on(k: i32) -> bool {
    return dot(medium_extinction(k), vec3<f32>(1.0)) > 0.0;
}

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        n = vec3<f32>((1.0 - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0)), n.z);
    }
    return normalize(n);
}

// The sun's illuminance at height y of the scene: through the air above it
// once, whatever the height of the eyes, then through the fog.
fn sun_at(y: f32) -> vec3<f32> {
    let r = BOTTOM + max((y - P.media.y) * 0.001, 0.0) + 0.001;
    if (hits_ground(r, P.sun.y)) {
        return vec3<f32>(0.0);
    }
    var fog = 1.0;
    if (P.fog.x > 0.0) {
        fog = exp(-P.fog.x * P.fog.z / max(P.sun.y, 0.02) * density(2, y));
    }
    return P.sun_light.rgb * fog * textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, P.sun.y), 0.0).rgb;
}

// The way off a surface at p: enough for a float so far from the corner.
fn off(p: vec3<f32>) -> f32 {
    return max(EPS, max(abs(p.x), max(abs(p.y), abs(p.z))) * 3e-7);
}

struct Surface {
    albedo: vec3<f32>,
    n: vec3<f32>,
    rough: f32,
    metal: f32,
    leaf: bool,
    water: bool,
    glows: bool,
    // The light it gives itself.
    emission: vec3<f32>,
}

// What a ray met: its colour, its normal, its shine.
fn surface(h: Hit, ro: vec3<f32>, rd: vec3<f32>) -> Surface {
    var s: Surface;
    let m = materials[h.mat * 3u];
    let look = materials[h.mat * 3u + 2u];
    let p = ro + rd * h.t;
    var n = vec3<f32>(0.0);
    var uvl: vec3<f32>;
    var tint: vec3<f32>;
    var fine = false;
    if (h.axis >= 0) {
        n[h.axis] = -sign(rd[h.axis]);
        uvl = face_uv(m, p, h.axis, rd);
        let turns = look.z >> 16u;
        let top = h.axis == 1 && rd.y < 0.0;
        if ((turns & 4u) != 0u) {
            let v = (turns >> (4u + 3u * (turn_hash(h.cell) >> 30u))) & 7u;
            if (v != 0u) {
                uvl = vec3<f32>(turn_uv(uvl.xy, v & 3u, (v & 4u) != 0u, h.axis == 1), uvl.z);
            }
            if (top && (look.z & 2u) != 0u) {
                uvl = vec3<f32>(fract(uvl.xy + ground_shift(h.cell.xz)), uvl.z);
            }
        }
        tint = unpack_rgb(select(m.w, m.z, top));
        if (top && (look.z & 2u) != 0u) {
            let gd = distance(p, P.eye.xyz);
            tint *= ground_patch(p.xz, gd) * ground_jitter(h.cell.xz, gd);
        }
        if (P.history.y != 0u) {
            let li = u32(uvl.z);
            let w = materials[P.history.y + li / 4u][li % 4u];
            if (w != 0u) {
                fine = true;
                uvl.z = f32(w - 1u);
            }
        }
    } else {
        let q = quad_at(materials[h.mat * 3u + 1u].y + h.quad);
        n = normalize(cross(q.u, q.v));
        if (dot(n, rd) > 0.0) {
            n = -n;
        }
        let ab = quad_coords(q, p - vec3<f32>(h.cell));
        uvl = vec3<f32>(quad_uv(q, clamp(ab, vec2<f32>(0.0), vec2<f32>(1.0))), f32(q.layer));
        fine = q.fine;
        tint = select(vec3<f32>(1.0), unpack_rgb(m.z), q.tinted);
    }
    if (class_of(m) == CLASS_WATER && P.water.w > 0.0) {
        // Real water where light bounces: as dark and blue as the deep.
        s.albedo = vec3<f32>(0.018, 0.065, 0.075);
        s.n = n;
        s.rough = 0.1;
        return s;
    }
    let facing = abs(dot(n, rd));
    var tex: vec4<f32>;
    if (fine) {
        tex = textureSampleLevel(fine_atlas, atlas_sampler, uvl.xy, i32(uvl.z), fine_lod(h.t, facing));
    } else {
        tex = textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), texture_lod(h.t, facing));
    }
    s.albedo = min(tex.rgb * tint, vec3<f32>(1.0));
    s.n = n;
    s.rough = bitcast<f32>(look.x);
    s.metal = bitcast<f32>(look.y);
    s.leaf = ((look.z >> 16u) & 2u) != 0u;
    s.glows = ((m.y >> 21u) & 1u) != 0u;
    if (s.glows) {
        let level = f32(materials[h.mat * 3u + 1u].x >> 24u) / 15.0;
        s.emission = s.albedo * (8.0 * level * smoothstep(0.35, 0.7, max(tex.r, max(tex.g, tex.b))) * GLOW * P.media.z);
    }
    return s;
}
