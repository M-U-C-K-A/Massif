// The Grow trees window's tree as it grows (tree_gpu.rs): its wood, its
// leaves, the ground and grass under it, lit by the sky and a sun whose
// shadow map the tree casts on itself and on the ground. Out in linear
// light, tone mapped and written in sRGB, as the interface reads it.

struct U {
    view_proj: mat4x4<f32>,
    sun_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    // The eye, and the time in seconds (the grass's sway).
    eye: vec4<f32>,
    // Towards the sun, and the ground's radius.
    sun: vec4<f32>,
    // The trunk's foot (x, z), its radius, and the shadow's depth bias.
    trunk: vec4<f32>,
    // The bark's colour, and how much snow lies.
    bark: vec4<f32>,
    // The shadow map's texel in blocks, its size in texels, the grass's
    // height, how far the ground goes.
    misc: vec4<f32>,
    // The crown's radius and half height, the view's height in pixels.
    crown: vec4<f32>,
    // The bark's kind: how much longer than wide its ridges or plates, how
    // wide (of a ridge) their sloping sides, how many round (of forty), and
    // how much it is a birch's (white with dark lenticels, black at its
    // foot).
    kind: vec4<f32>,
    // Its finer relief: how rough the ridges, how much they flake in
    // layers, how much the fissures' depth varies, how much lichen.
    rough: vec4<f32>,
    // The trunk's buttresses: their way across the ground (x, z), and their
    // size (none 0).
    roots: array<vec4<f32>, 8>,
    // Where someone stands (x, z), whether anyone does, and what the ground
    // is (`Ground`): grass (0), snow, rock, sand or red sand (4).
    person: vec4<f32>,
    // Where no grass grows: a house's floors (x0, z0, x1, z1), empty past
    // the last.
    floors: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var linear: sampler;
@group(0) @binding(3) var shadow_map: texture_depth_2d;
@group(0) @binding(4) var shadow_cmp: sampler_comparison;
@group(0) @binding(6) var tiles: texture_2d_array<f32>;

const PI: f32 = 3.14159265;
const SUN_LIGHT: vec3<f32> = vec3<f32>(3.3, 2.95, 2.4);
const SKY_LIGHT: vec3<f32> = vec3<f32>(0.56, 0.69, 0.94);
const BOUNCE: vec3<f32> = vec3<f32>(0.30, 0.29, 0.22);

// ---- noise ----

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.3183099 + vec3<f32>(0.71, 0.113, 0.419));
    q = q * 17.0;
    return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

fn hash1(n: u32) -> f32 {
    var h = n * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    return f32(h) / 4294967295.0;
}

fn noise3(x: vec3<f32>) -> f32 {
    let i = floor(x);
    let f = fract(x);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), w.x), mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), w.x), w.y),
        mix(mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), w.x), mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), w.x), w.y),
        w.z);
}

fn fbm(p: vec3<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        s += a * noise3(q);
        q = q * 2.03 + vec3(1.7, 9.2, 3.1);
        a *= 0.5;
    }
    return s;
}

// ---- light ----

const TAPS: array<vec2<f32>, 16> = array<vec2<f32>, 16>(
    vec2(-0.326, -0.406), vec2(-0.840, -0.074), vec2(-0.696, 0.457), vec2(-0.203, 0.621),
    vec2(0.962, -0.195), vec2(0.473, -0.480), vec2(0.519, 0.767), vec2(0.185, -0.893),
    vec2(0.507, 0.064), vec2(0.896, 0.412), vec2(-0.322, -0.933), vec2(-0.792, -0.598),
    vec2(0.0, 0.0), vec2(-0.45, 0.1), vec2(0.25, 0.35), vec2(0.1, -0.45));

// How much of the sun reaches `p` (normal `n`, at pixel `px`): the shadow
// map, sampled over a disc as wide as the sun (some 2° across) makes the
// shade's edge that far below what casts it: sharp at the trunk's foot,
// soft under the crown. (The disc turned at each pixel: grain, not bands.)
fn sunlit(p: vec3<f32>, n: vec3<f32>, px: vec2<f32>) -> f32 {
    let q = u.sun_proj * vec4<f32>(p + n * u.misc.x * 2.5, 1.0);
    let uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
    if (any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || q.z > 1.0) {
        return 1.0;
    }
    let depth = q.z - u.trunk.w;
    let texel = 1.0 / u.misc.y;
    let spin = fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let turn = mat2x2<f32>(cos(spin), sin(spin), -sin(spin), cos(spin));
    // What shades it, on average how far above.
    let size = vec2<f32>(u.misc.y);
    var above = 0.0;
    var found = 0.0;
    for (var i = 0; i < 16; i++) {
        let t = clamp(uv + turn * TAPS[i] * texel * 20.0, vec2(0.0), vec2(1.0));
        let d = textureLoad(shadow_map, vec2<i32>(min(t * size, size - 1.0)), 0);
        if (d < depth) {
            above += depth - d;
            found += 1.0;
        }
    }
    if (found == 0.0) {
        return 1.0;
    }
    // (The map's depth is 4 of its half-widths deep, in blocks.)
    let far = above / found * 2.0 * u.misc.x * u.misc.y;
    let r = clamp(far * 0.035 / u.misc.x, 1.2, 20.0) * texel;
    var s = 0.0;
    for (var i = 0; i < 16; i++) {
        s += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + turn * TAPS[i] * r, depth);
    }
    return s / 16.0;
}

fn sky_light(n: vec3<f32>) -> vec3<f32> {
    return mix(BOUNCE, SKY_LIGHT, n.y * 0.5 + 0.5);
}

// The backdrop seen along `d`: a plain light sky, paler down to the horizon.
// Over snow, stone or sand, a quieter one: a pale ground under a bright sky
// hurts the eyes.
fn backdrop(d: vec3<f32>) -> vec3<f32> {
    let up = smoothstep(0.0, 1.0, max(d.y, 0.0) * 1.3);
    if (u.person.w > 0.5) {
        return mix(vec3<f32>(0.40, 0.49, 0.60), vec3<f32>(0.17, 0.26, 0.41), up);
    }
    return mix(vec3<f32>(0.95, 1.18, 1.45), vec3<f32>(0.40, 0.68, 1.22), up);
}

// The ground's `c` at `p` as seen from the eye: its own colour nearly all
// the way, then into the sky in a narrow haze along the horizon, the same
// whatever the tree's size. (But never under what stands there: seen from
// near the ground, a great rock's foot is in that haze, and hung in the sky.)
fn hazed(c: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let d = normalize(p - u.eye.xyz);
    let under = 1.0 - smoothstep(u.sun.w * 0.9, u.sun.w * 2.2, length(p.xz - u.trunk.xy));
    return mix(backdrop(d), c, max(smoothstep(0.022, 0.085, -d.y), under) * 0.94);
}

fn tone(c: vec3<f32>) -> vec3<f32> {
    // A soft shoulder, the shadows kept open.
    let l = vec3<f32>(1.0) - exp(-c * 1.25);
    return select(1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055, l * 12.92, l < vec3<f32>(0.0031308));
}

// ---- backdrop ----

struct Back {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_back(@builtin(vertex_index) i: u32) -> Back {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    var o: Back;
    o.pos = vec4<f32>(p, 1.0, 1.0);
    o.ndc = p;
    return o;
}

// ---- the studio ----

// A house stands in a studio rather than a meadow (u.crown.w = 1): a plain
// backdrop, and a box ruled evenly: its floor, and its walls behind the
// house. What a tree uses for its bark says then: kind, the backdrop's colour
// and how strong the lines are; rough, the lines' colour; roots[0], from a
// line to the next in blocks, nothing, the pixels a point and how dark a shade
// is; roots[1], the box's middle (x, z) and how high its walls start and end
// fading; roots[2], the box (x0, x1, z0, z1).
// (Colours as they are shown: not through `tone`.)

// The backdrop at `ndc`: a little lighter behind the house. (Grain under
// a level of grey: no bands.)
fn studio_back(ndc: vec2<f32>, px: vec2<f32>) -> vec3<f32> {
    let lit = 1.0 - smoothstep(0.0, 1.35, length(ndc * vec2<f32>(0.75, 0.9)));
    return mix(u.kind.rgb, u.rough.rgb, 0.055 * lit) + (hash3(vec3<f32>(px, 1.0)) - 0.5) / 255.0;
}

// Lines at each whole `p`, `w` of it a pixel, `wide` pixels wide: gone
// where they are too close to tell apart.
fn ruled(p: vec2<f32>, w: vec2<f32>, wide: f32) -> f32 {
    let d = abs(fract(p - 0.5) - 0.5) / max(w, vec2<f32>(1e-6));
    let a = clamp(vec2<f32>(wide * 0.5 + 0.5) - d, vec2<f32>(0.0), vec2<f32>(1.0)) * (1.0 - smoothstep(vec2<f32>(0.12), vec2<f32>(0.4), w));
    return max(a.x, a.y);
}

// How much of a pixel at `p` lies from `a` to `b`.
fn within(p: f32, w: f32, a: f32, b: f32) -> f32 {
    let s = max(w, 1e-4);
    return clamp((p - a) / s + 1.0, 0.0, 1.0) * clamp((b - p) / s + 1.0, 0.0, 1.0);
}

// How much of the box's grid shows at `p`, in blocks, `w` of them a pixel:
// its lines, each as strong as the next, counted from `start`: the box's edge,
// or the floor.
fn grid(p: vec2<f32>, w: vec2<f32>, start: vec2<f32>) -> f32 {
    let step = u.roots[0].x;
    return ruled((p - start) / step, w / step, u.roots[0].z * 1.25) * u.kind.w;
}

// The walls behind the house as the eye goes round it (x and z), and how
// much of each shows: none seen along itself, so that it comes and goes
// unnoticed, nor from right above.
fn walls() -> vec4<f32> {
    let e = u.eye.xyz - vec3<f32>(u.roots[1].x, 0.0, u.roots[1].y);
    let flat_way = e.xz / max(length(e.xz), 1e-4);
    let low = 1.0 - smoothstep(0.8, 0.97, e.y / max(length(e), 1e-4));
    let w = smoothstep(vec2<f32>(0.08), vec2<f32>(0.45), abs(flat_way)) * low;
    return vec4<f32>(select(u.roots[2].y, u.roots[2].x, e.x > 0.0), select(u.roots[2].w, u.roots[2].z, e.z > 0.0), w);
}

fn studio_wall(d: vec3<f32>, ndc: vec2<f32>, px: vec2<f32>) -> vec3<f32> {
    let e = u.eye.xyz;
    let w = walls();
    let box = u.roots[2];
    let tx = (w.x - e.x) / select(d.x, 1e-5, abs(d.x) < 1e-5);
    let tz = (w.y - e.z) / select(d.z, 1e-5, abs(d.z) < 1e-5);
    let a = e + d * tx;
    let b = e + d * tz;
    let wa = fwidth(a.zy);
    let wb = fwidth(b.xy);
    let fade = 1.0 - smoothstep(vec2<f32>(u.roots[1].z), vec2<f32>(u.roots[1].w), vec2<f32>(a.y, b.y));
    var la = grid(a.zy, wa, vec2<f32>(box.z, 0.0)) * w.z * fade.x * within(a.z, wa.x, box.z, box.w);
    var lb = grid(b.xy, wb, vec2<f32>(box.x, 0.0)) * w.w * fade.y * within(b.x, wb.x, box.x, box.y);
    la = select(0.0, la, tx > 0.0 && a.y > 0.0);
    lb = select(0.0, lb, tz > 0.0 && b.y > 0.0);
    return mix(studio_back(ndc, px), u.rough.rgb, max(la, lb) * 0.55);
}

fn studio_floor(pos: vec3<f32>, clip: vec2<f32>) -> vec3<f32> {
    let p = pos.xz;
    let box = u.roots[2];
    let wide = fwidth(p);
    let on = within(p.x, wide.x, box.x, box.y) * within(p.y, wide.y, box.z, box.w);
    let line = grid(p, wide, box.xz) * on;
    let q = u.view_proj * vec4<f32>(pos, 1.0);
    // (The walls hide the floor past them: what shows there is theirs.)
    var col = mix(studio_wall(normalize(pos - u.eye.xyz), q.xy / q.w, clip), u.rough.rgb, line);
    // The house's shade, gone before the box's edge, and a darker rim where
    // it meets the floor.
    var d = 1e4;
    for (var k = 0; k < 16; k++) {
        let f = u.floors[k];
        if (f.z > f.x) {
            d = min(d, length(max(max(f.xy - p, p - f.zw), vec2<f32>(0.0))));
        }
    }
    let inner = min(min(p.x - box.x, box.y - p.x), min(p.y - box.z, box.w - p.y)) / u.roots[0].x;
    let shade = (1.0 - sunlit(pos, vec3<f32>(0.0, 1.0, 0.0), clip)) * u.roots[0].w * smoothstep(0.0, 0.8, inner);
    let rim = exp(-d / 0.8) * u.roots[0].w * 0.8;
    return col * (1.0 - shade) * (1.0 - rim);
}

@fragment
fn fs_back(i: Back) -> @location(0) vec4<f32> {
    let far = u.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let d = normalize(far.xyz / far.w - u.eye.xyz);
    if (u.crown.w > 0.5) {
        return vec4<f32>(studio_wall(d, i.ndc, i.pos.xy), 1.0);
    }
    return vec4<f32>(tone(backdrop(d) * 1.0), 1.0);
}

// ---- wood ----

// Furrows round a branch, whatever its girth.
const ROUND: f32 = 40.0;

struct WoodIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Where on its bark: round it and along it in furrows (ROUND round),
    // how rough it is there, and how many furrows a block.
    @location(2) bark: vec4<f32>,
    // Its colour, and its share of the sky.
    @location(3) color: vec4<f32>,
};

struct WoodOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) bark: vec4<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_wood(v: WoodIn) -> WoodOut {
    var o: WoodOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.pos = v.pos;
    o.normal = v.normal;
    o.bark = v.bark;
    o.color = v.color;
    return o;
}

@vertex
fn vs_wood_shadow(v: WoodIn) -> @builtin(position) vec4<f32> {
    return u.sun_proj * vec4<f32>(v.pos, 1.0);
}

// Value noise that repeats every `period` cells across (x).
fn pnoise(p: vec2<f32>, period: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let x0 = i.x - period * floor(i.x / period);
    let x1 = (i.x + 1.0) - period * floor((i.x + 1.0) / period);
    let a = hash3(vec3<f32>(x0, i.y, 7.0));
    let b = hash3(vec3<f32>(x1, i.y, 7.0));
    let c = hash3(vec3<f32>(x0, i.y + 1.0, 7.0));
    let d = hash3(vec3<f32>(x1, i.y + 1.0, 7.0));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

// Points scattered one to a cell of a square grid, repeating every
// `period` cells across (x): how far `p` is from the edge between the
// nearest two, how much that edge runs along y (1) or across it (0), and
// the nearest's own number. (Stretched, the cells are as long as the grid
// is, the edges between them as much wider where they run across.)
struct Cells {
    gap: f32,
    along: f32,
    id: f32,
};

fn cells(p: vec2<f32>, period: f32) -> Cells {
    // (The four by four cells round the nearest corner: the second
    // nearest point is among them.)
    let i = floor(p - 0.5);
    let f = p - i;
    var d1 = 1e9;
    var d2 = 1e9;
    var p1 = vec2<f32>(0.0);
    var p2 = vec2<f32>(1.0);
    var id = 0.0;
    for (var y = -1; y <= 2; y++) {
        for (var x = -1; x <= 2; x++) {
            let o = vec2<f32>(f32(x), f32(y));
            let c = i + o;
            let cx = c.x - period * floor(c.x / period);
            let h = vec2<f32>(hash3(vec3<f32>(cx, c.y, 3.0)), hash3(vec3<f32>(cx, c.y, 11.0)));
            let r = o + 0.05 + h * 0.9 - f;
            let d = dot(r, r);
            if (d < d1) {
                d2 = d1;
                p2 = p1;
                d1 = d;
                p1 = r;
                id = h.x;
            } else if (d < d2) {
                d2 = d;
                p2 = r;
            }
        }
    }
    var o: Cells;
    let w = p2 - p1;
    let l = max(length(w), 1e-5);
    // (To the line halfway between the two.)
    o.gap = (d2 - d1) / (2.0 * l);
    o.along = abs(w.x) / l;
    o.id = id;
    return o;
}

// The bark at `b` (round and along it in furrows; `px` furrows a pixel;
// `old` how rough it is there): ridges or plates of the bark's kind (an
// oak's long and narrow) that wander, meet and part, between V-shaped
// fissures each of a depth of its own, broken across here and there by
// shallower cracks; grainy on top, ragged at their edges, a pine's flaking
// in layers; young bark smooth. Its relief (0 deep in a fissure, 1 on a
// ridge), how much is ridge, and the ridge's own tone.
struct Bark {
    h: f32,
    plate: f32,
    tone: f32,
};

fn bark_at(b: vec2<f32>, px: f32, old: f32) -> Bark {
    let n = ROUND;
    let wander = pnoise(vec2<f32>(b.x * 0.25, b.y * 0.06), n * 0.25) - 0.5;
    let wiggle = pnoise(vec2<f32>(b.x * 0.75, b.y * 0.22), n * 0.75) - 0.5;
    let q = vec2<f32>(b.x + wander * 2.0 + wiggle * 0.7, b.y);
    let k = round(n * u.kind.z);
    let w = n / k;
    let c = cells(vec2<f32>(q.x / w, q.y / (w * u.kind.x)), k);
    // Grain in three sizes, each fading where finer than a pixel.
    let g1 = pnoise(vec2<f32>(b.x * 1.7, b.y * 0.9), n * 1.7) - 0.5;
    let g2 = (pnoise(vec2<f32>(b.x * 3.9, b.y * 2.6), n * 3.9) - 0.5) * (1.0 - smoothstep(0.06, 0.13, px));
    let g3 = (pnoise(vec2<f32>(b.x * 8.3, b.y * 6.1), n * 8.3) - 0.5) * (1.0 - smoothstep(0.03, 0.06, px));
    let grain = g1 * 0.5 + g2 * 0.32 + g3 * 0.18;
    // Each ridge's sides slope into the fissures beside it, rounding over
    // its top, ragged at their edges.
    let x = u.kind.y * (0.7 + 0.6 * fract(c.id * 7.1)) + px / w * 0.5;
    let t = clamp((c.gap + grain * 0.08) / x, 0.0, 1.0);
    let ridge = 1.0 - pow(1.0 - t, 1.6);
    // Broken across now and then, each ridge at its own places.
    let every = w * (2.0 + 2.5 * fract(c.id * 13.7));
    let brk = fract(q.y / every + c.id * 5.3 + g1 * 0.35);
    let soft = 0.1 + px / every;
    let crack = smoothstep(0.0, soft, brk) * (1.0 - smoothstep(1.0 - soft, 1.0, brk));
    // Some fissures shallower than others, and along each.
    let depth = 1.0 - u.rough.z * pnoise(vec2<f32>(q.x * 0.5, b.y * 0.11), n * 0.5);
    // A plate's layers flaking off: ledges along the grain's contours.
    let lay = (g1 + 0.5) * 3.0 + g2;
    let ledge = (floor(lay) + smoothstep(0.7, 1.0, fract(lay))) / 3.0;
    let lines = pnoise(vec2<f32>(q.x * 3.0, b.y * 0.35), n * 3.0) - 0.5;
    let top = 1.0 - u.rough.y * 0.2 * ledge + (grain * 0.22 + lines * 0.1) * u.rough.x;
    var o: Bark;
    let relief = mix(1.0 - depth, top, ridge * mix(0.5, 1.0, crack));
    o.h = mix(0.85 + 0.1 * grain, relief, old);
    o.plate = mix(1.0, ridge * mix(0.6, 1.0, crack), old);
    o.tone = clamp(0.5 + 0.35 * (c.id - 0.5) + 0.6 * grain + 0.3 * lines, 0.0, 1.0);
    return o;
}

// (How deep the bark's relief is, in furrows.)
const DEPTH: f32 = 0.65;

@fragment
fn fs_wood(i: WoodOut) -> @location(0) vec4<f32> {
    let n0 = normalize(i.normal);
    var n = n0;
    let dpx = dpdx(i.pos);
    let dpy = dpdy(i.pos);
    let dbx = dpdx(i.bark.xy);
    let dby = dpdy(i.bark.xy);
    // (Furrows a pixel: the relief fades where they are finer than one.)
    let px = max(length(dpx), length(dpy)) * i.bark.w;
    let fade = 1.0 - smoothstep(0.2, 0.6, px);
    let old = i.bark.z;
    let bk = bark_at(i.bark.xy, px, old);
    let sun = u.sun.xyz;
    let shade = sunlit(i.pos, n0, i.clip.xy);
    // (How much of the sun the relief itself hides here.)
    var hidden = 0.0;
    if (fade > 0.0) {
        // The relief's slope round and along the bark, over about a pixel,
        // turned onto the surface by the ways round and along it there
        // (the gradients of the bark's coordinates: Schüler's cotangent
        // frame).
        let e = max(px * 0.5, 0.03);
        let hu = (bark_at(i.bark.xy + vec2<f32>(e, 0.0), px, old).h - bk.h) / e;
        let hv = (bark_at(i.bark.xy + vec2<f32>(0.0, e), px, old).h - bk.h) / e;
        let r1 = cross(dpy, n0);
        let r2 = cross(n0, dpx);
        let det = dot(dpx, r1);
        if (abs(det) > 1e-24) {
            let gu = (r1 * dbx.x + r2 * dby.x) / det;
            let gv = (r1 * dbx.y + r2 * dby.y) / det;
            // (The relief's depth in blocks.)
            let deep = DEPTH / i.bark.w * fade;
            let m = normalize(n0 - (gu * hu + gv * hv) * deep);
            // (Never turned past the surface.)
            if (dot(m, n0) > 0.2) {
                n = m;
            }
            // Towards the sun across the bark, the relief a tenth and a
            // third of a furrow away shades this spot where it rises above
            // the sun's ray.
            let cs = dot(sun, n0);
            let st = sun - n0 * cs;
            let sl = length(st);
            let way = vec2<f32>(dot(gu, st), dot(gv, st)) / max(sl, 1e-4);
            let wl = length(way);
            if (shade > 0.0 && cs > 0.0 && sl > 1e-3 && wl > 1e-4) {
                for (var s = 0; s < 2; s++) {
                    let d = select(0.1, 0.33, s == 1);
                    let hs = bark_at(i.bark.xy + way / wl * d, px, old).h;
                    let above = (hs - bk.h) * deep - d / wl * cs / sl;
                    hidden = max(hidden, smoothstep(-deep * 0.05, deep * 0.3, above));
                }
            }
        }
    }
    var ao = i.color.a;
    // Ridges weathered greyer in patches, a little lichen on them; the
    // fissures' sides browner and darker deep down.
    let base = i.color.rgb;
    let grey = vec3<f32>(dot(base, vec3<f32>(0.3, 0.45, 0.25)));
    let weather = pnoise(vec2<f32>(i.bark.x * 0.3, i.bark.y * 0.12), ROUND * 0.3);
    let top = mix(base, grey * 1.08, 0.15 + 0.3 * weather) * (0.8 + 0.4 * bk.tone);
    let deep = base * vec3<f32>(0.7, 0.64, 0.58);
    var albedo = mix(base * 0.85, mix(deep, top, smoothstep(0.0, 0.85, bk.h)), fade);
    let spots = pnoise(vec2<f32>(i.bark.x * 0.9, i.bark.y * 0.5), ROUND * 0.9) * 0.65 + pnoise(vec2<f32>(i.bark.x * 2.6, i.bark.y * 1.7), ROUND * 2.6) * 0.35;
    albedo = mix(albedo, max(albedo, grey * 1.5) * vec3<f32>(0.95, 1.05, 0.85), smoothstep(0.62, 0.72, spots) * bk.plate * u.rough.w * 0.45 * fade);
    // (Patches a little greyer or browner.)
    let tint = pnoise(vec2<f32>(i.bark.x * 0.1, i.bark.y * 0.03), ROUND * 0.1);
    albedo = albedo * (0.9 + 0.2 * tint);
    // A birch's lenticels, dark dashes across it, and its foot black but
    // for the tops of its ridges.
    let dash = pnoise(vec2<f32>(i.bark.x * 0.35, i.bark.y * 2.5), ROUND * 0.35) * (0.6 + 0.4 * tint);
    albedo = albedo * (1.0 - 0.8 * u.kind.w * smoothstep(0.5, 0.56, dash) * fade);
    let black = u.kind.w * smoothstep(0.5, 0.95, old);
    albedo = mix(albedo, albedo * vec3<f32>(0.18, 0.17, 0.16), black * (1.0 - 0.6 * smoothstep(0.4, 0.9, bk.h)));
    // Moss and damp low on the trunk, on its north side.
    let low = 1.0 - smoothstep(0.0, 1.6, i.pos.y);
    let north = clamp(-n.z * 0.7 + 0.4, 0.0, 1.0);
    albedo = mix(albedo, vec3<f32>(0.10, 0.12, 0.05), low * north * 0.45 * (1.0 - bk.plate * 0.4));
    // (Earth on its foot where it goes into the ground, and the ground's
    // shade on it.)
    let soiled = 1.0 - smoothstep(0.0, 0.5, i.pos.y + (bk.h - 0.5) * 0.15);
    albedo = mix(albedo, vec3<f32>(0.06, 0.045, 0.03), soiled * 0.8);
    ao = ao * (0.5 + 0.5 * smoothstep(-0.05, 0.6, i.pos.y));
    // Snow on what faces up.
    albedo = mix(albedo, vec3<f32>(0.85, 0.87, 0.9), u.bark.w * smoothstep(0.45, 0.8, n.y));
    // (Down in a fissure, its walls shade it from the sky.)
    let cavity = mix(1.0, 0.5 + 0.5 * smoothstep(0.0, 0.9, bk.h), fade);
    let lit = shade * max(dot(n, sun), 0.0) * (1.0 - hidden);
    let c = albedo * (SUN_LIGHT * lit + (sky_light(n) * 1.2 + vec3<f32>(0.10, 0.11, 0.06)) * ao * cavity);
    return vec4<f32>(tone(c), 1.0);
}

// ---- leaves ----

struct LeafIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Its colour, and its share of the sky.
    @location(3) color: vec4<f32>,
};

struct LeafOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_leaf(v: LeafIn) -> LeafOut {
    var o: LeafOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.pos = v.pos;
    o.normal = v.normal;
    o.uv = v.uv;
    o.color = v.color;
    return o;
}

struct ShadowLeaf {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_leaf_shadow(v: LeafIn) -> ShadowLeaf {
    var o: ShadowLeaf;
    o.clip = u.sun_proj * vec4<f32>(v.pos, 1.0);
    o.uv = v.uv;
    return o;
}

@fragment
fn fs_leaf_shadow(i: ShadowLeaf) {
    if (textureSample(atlas, linear, i.uv).a < 0.5) {
        discard;
    }
}

@fragment
fn fs_leaf(i: LeafOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let t = textureSample(atlas, linear, i.uv);
    // Sharp edges, smoothed over the samples (alpha to coverage).
    let a = clamp((t.a - 0.45) / max(fwidth(t.a), 0.0001) + 0.5, 0.0, 1.0);
    let leaf = t.rgb / max(t.a, 0.001);
    let n = normalize(i.normal);
    let v = normalize(u.eye.xyz - i.pos);
    let sun = u.sun.xyz;
    let ao = i.color.a;
    let shadow = sunlit(i.pos, n, i.clip.xy);
    // Wrapped light through the crown, and the sun through the leaves seen
    // against it: some of it through the leaves in front of them too.
    let wrap = max(dot(n, sun) * 0.6 + 0.4, 0.0);
    // (Through a leaf the light comes out yellow-green; more of it seen
    // against the sun.)
    let through = pow(max(dot(-v, sun), 0.0), 2.5) * 0.95 + 0.22;
    let passed = max(shadow, 0.35 * ao);
    let raw = leaf * i.color.rgb;
    let albedo = mix(vec3<f32>(dot(raw, vec3<f32>(0.3, 0.55, 0.15))), raw, 0.88);
    let glow = albedo * vec3<f32>(1.35, 1.3, 0.55);
    // (A leaf shines by the way it faces itself, not by its crown's, which
    // would shine in one round patch.)
    let flat_way = cross(dpdx(i.pos), dpdy(i.pos));
    let own = normalize(n + flat_way * (1.5 * sign(dot(flat_way, v)) / max(length(flat_way), 1e-12)));
    let spec = pow(max(dot(own, normalize(sun + v)), 0.0), 24.0) * 0.08;
    // (The light the crown passes on inside it, greener.)
    let inner = vec3<f32>(0.28, 0.42, 0.14) * (0.5 + 0.5 * ao);
    let c = albedo * (SUN_LIGHT * shadow * wrap * 0.9 + sky_light(n) * (0.5 + 0.6 * ao) + inner) + glow * SUN_LIGHT * passed * through * 0.55 + SUN_LIGHT * shadow * spec;
    return vec4<f32>(tone(c), a);
}

// ---- blocks ----

struct BlockIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Its texture's layer, and whether it is leaves.
    @location(3) kind: vec2<f32>,
    // Its colour, and its share of the sky.
    @location(4) color: vec4<f32>,
};

struct BlockOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) kind: vec2<f32>,
    @location(4) color: vec4<f32>,
};

@vertex
fn vs_block(v: BlockIn) -> BlockOut {
    var o: BlockOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.pos = v.pos;
    o.normal = v.normal;
    o.uv = v.uv;
    o.kind = v.kind;
    o.color = v.color;
    return o;
}

struct ShadowBlock {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: f32,
};

@vertex
fn vs_block_shadow(v: BlockIn) -> ShadowBlock {
    var o: ShadowBlock;
    o.clip = u.sun_proj * vec4<f32>(v.pos, 1.0);
    o.uv = v.uv;
    o.layer = v.kind.x;
    return o;
}

@fragment
fn fs_block_shadow(i: ShadowBlock) {
    if (textureSample(tiles, linear, i.uv, i32(i.layer + 0.5)).a < 0.5) {
        discard;
    }
}

@fragment
fn fs_block(i: BlockOut) -> @location(0) vec4<f32> {
    // The texture's pixels crisp, their edges as wide as one of the view's.
    let size = 32.0;
    let p = i.uv * size;
    let w = clamp(fwidth(p), vec2<f32>(1e-4), vec2<f32>(1.0));
    let seam = floor(p + 0.5);
    let q = (seam + clamp((p - seam) / w, vec2<f32>(-0.5), vec2<f32>(0.5))) / size;
    let t = textureSampleGrad(tiles, linear, q, i32(i.kind.x + 0.5), dpdx(i.uv), dpdy(i.uv));
    // (Cut out where it shows nothing, smoothed over the samples: alpha to
    // coverage.)
    let a = clamp((t.a - 0.45) / max(fwidth(t.a), 0.0001) + 0.5, 0.0, 1.0);
    let raw = t.rgb * i.color.rgb;
    // (Leaves a little less bright a green than under the game's flat light.)
    let albedo = mix(raw, vec3<f32>(dot(raw, vec3<f32>(0.3, 0.55, 0.15))), 0.16 * i.kind.y);
    let v = normalize(u.eye.xyz - i.pos);
    let sun = u.sun.xyz;
    let ao = i.color.a;
    var n = normalize(i.normal);
    var c: vec3<f32>;
    if (i.kind.y > 0.5) {
        // Leaves: the light wraps round the crown and passes through them.
        let shadow = sunlit(i.pos, n, i.clip.xy);
        let wrap = max(dot(n, sun) * 0.65 + 0.35, 0.0);
        let through = pow(max(dot(-v, sun), 0.0), 2.5) * 0.8 + 0.15;
        let glow = albedo * vec3<f32>(1.1, 1.15, 0.7);
        c = albedo * (SUN_LIGHT * shadow * wrap * 0.62 + sky_light(n) * (0.2 + 0.85 * ao) + vec3<f32>(0.14, 0.2, 0.08) * ao) + glow * SUN_LIGHT * max(shadow, 0.3 * ao) * through * 0.45;
    } else {
        if (dot(n, v) < 0.0) {
            n = -n;
        }
        let lit = sunlit(i.pos, n, i.clip.xy) * max(dot(n, sun), 0.0);
        // (Sides that face east or west a shade darker: the edges read in
        // the shade too, as in the game.)
        let side = 1.0 - 0.18 * n.x * n.x;
        // (In the studio, the light around is near white: no sky.)
        let sky = sky_light(n);
        let around = mix(sky, vec3<f32>(dot(sky, vec3<f32>(0.3, 0.55, 0.15))), 0.75 * u.crown.w);
        c = albedo * (SUN_LIGHT * lit + (around * 1.15 + vec3<f32>(0.08, 0.08, 0.06)) * ao * side);
    }
    return vec4<f32>(tone(c), a);
}

// ---- ground ----

struct GroundOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
};

@vertex
fn vs_ground(@location(0) p: vec3<f32>) -> GroundOut {
    var o: GroundOut;
    o.clip = u.view_proj * vec4<f32>(p, 1.0);
    o.pos = p;
    return o;
}

// Noise turned off the grid it is made on, for patches with no straight
// edges.
fn patches(p: vec2<f32>, seed: f32) -> f32 {
    let q = mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * p;
    return fbm(vec3<f32>(q, seed));
}

// How far the trunk's foot reaches towards `d` (a unit way across the
// ground): flared, and further along its buttresses.
fn foot_reach(d: vec2<f32>) -> f32 {
    var b = 0.0;
    for (var i = 0; i < 8; i++) {
        let root = u.roots[i];
        let a = acos(clamp(dot(d, root.xy), -1.0, 1.0)) / 0.42;
        b += root.z * exp(-a * a);
    }
    return u.trunk.z * 1.22 * (1.0 + 0.5 * min(b, 1.2));
}

// The sky the ground sees at `p`: less against the trunk's foot and its
// buttresses, and under the crown.
fn ground_ao(p: vec2<f32>) -> f32 {
    let v = p - u.trunk.xy;
    let d = length(v);
    let edge = foot_reach(v / max(d, 1e-4));
    let foot = 1.0 - 0.75 * exp(-max(d - edge * 0.95, 0.0) / (u.trunk.z * 0.8 + 0.25));
    let crown = u.crown.x * 0.85;
    let under = 1.0 - 0.45 * (1.0 - smoothstep(crown * 0.2, crown * 1.3, d));
    return foot * under;
}

// How grassy the ground is at `p`: bare only where the trunk's foot and
// its buttresses go into it, the grass thinning towards them; a few bare
// patches out in the meadow.
fn grassy(p: vec2<f32>) -> f32 {
    let r = u.trunk.z;
    let v = p - u.trunk.xy;
    let d = length(v);
    let edge = foot_reach(v / max(d, 1e-4));
    let wob = (noise3(vec3<f32>(p * 1.3, 9.0)) - 0.5) * (0.5 + r * 0.5);
    let near = smoothstep(edge, edge + 0.3 + r * 0.45, d + wob);
    let patchy = noise3(vec3<f32>(p * 0.8, 2.0)) * 0.55 + noise3(vec3<f32>(p * 2.9, 5.0)) * 0.45;
    return near * smoothstep(0.1, 0.3, patchy + 0.1);
}

// Bare earth under the tree: dark soil, small dry leaves, twigs, a stone
// here and there (all fading into their mean where finer than a pixel,
// `px` blocks).
fn soil(p: vec2<f32>, px: f32) -> vec3<f32> {
    let q = vec3<f32>(mat2x2<f32>(0.8, 0.6, -0.6, 0.8) * p, 0.0);
    let n1 = fbm(q * 1.1);
    var c = mix(vec3<f32>(0.058, 0.048, 0.036), vec3<f32>(0.115, 0.094, 0.07), n1);
    let fine = 1.0 - smoothstep(0.02, 0.06, px);
    let l1 = noise3(q * 13.0 + vec3<f32>(0.0, 0.0, 3.0));
    let l2 = noise3(q * 21.0 + vec3<f32>(0.0, 0.0, 7.0));
    c = mix(c, vec3<f32>(0.16, 0.115, 0.07), smoothstep(0.6, 0.78, l1) * mix(0.25, 0.55, fine));
    c = mix(c, vec3<f32>(0.12, 0.10, 0.055), smoothstep(0.58, 0.74, l2) * mix(0.2, 0.45, fine));
    c = mix(c, vec3<f32>(0.25, 0.24, 0.21), smoothstep(0.9, 0.95, noise3(q * 5.0 + vec3<f32>(0.0, 0.0, 11.0))) * 0.55 * fine);
    return c;
}

// The ground where no grass grows: snow, a little uneven where the wind laid
// it, bare rock with its cracks and gravel, or sand in ripples.
fn bare(p: vec2<f32>, px: f32) -> vec3<f32> {
    let wide = patches(p * 0.12, 6.0);
    let fine = 1.0 - smoothstep(0.03, 0.15, px);
    let grain = (noise3(vec3<f32>(p * 7.0, 4.0)) - 0.5) * fine;
    if (u.person.w < 1.5) {
        return vec3<f32>(0.235, 0.275, 0.325) * (0.88 + 0.22 * wide + 0.06 * grain);
    }
    if (u.person.w < 2.5) {
        let near = 1.0 - smoothstep(0.1, 0.5, px);
        let stones = noise3(vec3<f32>(p * 1.7, 12.0));
        let crack = 1.0 - smoothstep(0.0, 0.035, abs(patches(p * 0.22, 15.0) - 0.5));
        let c = mix(vec3<f32>(0.082, 0.080, 0.076), vec3<f32>(0.155, 0.150, 0.140), smoothstep(0.25, 0.75, wide)) * (0.92 + 0.3 * grain + 0.22 * (stones - 0.5) * near);
        return c * (1.0 - 0.4 * crack * near);
    }
    let ripple = sin((p.x * 0.8 + p.y * 0.45 + 2.2 * patches(p * 0.1, 21.0)) * 5.0) * (1.0 - smoothstep(0.1, 0.35, px));
    let sand = select(vec3<f32>(0.330, 0.270, 0.170), vec3<f32>(0.290, 0.130, 0.055), u.person.w > 3.5);
    return sand * (0.86 + 0.24 * wide + 0.035 * ripple + 0.12 * grain);
}

@fragment
fn fs_ground(i: GroundOut) -> @location(0) vec4<f32> {
    if (u.crown.w > 0.5) {
        return vec4<f32>(studio_floor(i.pos, i.clip.xy), 1.0);
    }
    let p = i.pos.xz;
    let px = length(fwidth(p));
    let g = grassy(p);
    let tuft = noise3(vec3<f32>(p * 5.0, 1.0));
    var grass = mix(vec3<f32>(0.042, 0.078, 0.022), vec3<f32>(0.095, 0.135, 0.04), mix(0.5, tuft, 1.0 - smoothstep(0.05, 0.2, px)));
    // (A meadow, from afar: lusher and drier stretches.)
    grass = grass * (0.75 + 0.5 * patches(p * 0.05, 3.0));
    grass = mix(grass, vec3<f32>(0.14, 0.13, 0.05), smoothstep(0.45, 0.75, patches(p * 0.025, 8.0)) * 0.45);
    // (Darker down among the blades.)
    // (And as bright as they are where there are none.)
    grass = grass * mix(0.8, 1.2, smoothstep(u.sun.w * 0.15, u.sun.w * 0.95, length(p - u.trunk.xy)));
    var albedo = mix(soil(p, px), grass, smoothstep(0.0, 0.7, g) * 0.92);
    if (u.person.w > 0.5) {
        albedo = bare(p, px);
    }
    let n = vec3<f32>(0.0, 1.0, 0.0);
    let lit = sunlit(i.pos, n, i.clip.xy) * u.sun.y;
    var c = albedo * (SUN_LIGHT * lit + SKY_LIGHT * ground_ao(p) * 0.9);
    return vec4<f32>(tone(hazed(c, i.pos)), 1.0);
}

// ---- grass ----

// A blade of grass, worked out once for the tree (cs_blades): where it
// stands, how tall (none 0), the sky and the sun it gets.
struct Blade {
    at: vec2<f32>,
    height: f32,
    ao: f32,
    sun: f32,
};

@group(0) @binding(5) var<storage, read_write> blades: array<Blade>;

// Where: in tufts of six blades anywhere on the ground's disc, kept where
// it is grassy, each blade leaning out of its tuft, taller in the lusher
// stretches of the meadow.
@compute @workgroup_size(64)
fn cs_blades(@builtin(global_invocation_id) id: vec3<u32>) {
    let b = id.x;
    if (b >= arrayLength(&blades)) {
        return;
    }
    let h0 = hash1(b * 4u + 1u);
    let h1 = hash1(b * 4u + 2u);
    let h2 = hash1(b * 4u + 3u);
    let h3 = hash1(b * 4u + 7u);
    let tuft = b / 6u;
    let reach = u.sun.w * 0.98;
    let rr = sqrt(hash1(tuft * 4u + 1u)) * reach;
    let a = hash1(tuft * 4u + 2u) * 6.2831853;
    let ba = h1 * 6.2831853;
    let at = u.trunk.xy + vec2<f32>(cos(a), sin(a)) * rr + vec2<f32>(cos(ba), sin(ba)) * sqrt(h0) * 0.09;
    let edge = 1.0 - smoothstep(reach * 0.15, reach, rr);
    // (Trodden round someone's feet.)
    let trodden = mix(1.0, smoothstep(0.35, 1.1, length(at - u.person.xy)) * 0.85 + 0.15, u.person.z);
    var keep = grassy(at) * edge;
    for (var k = 0u; k < 16u; k++) {
        let f = u.floors[k];
        if (at.x > f.x && at.y > f.y && at.x < f.z && at.y < f.w) {
            keep = 0.0;
        }
    }
    let meadow = 1.0 + 0.9 * smoothstep(0.45, 0.75, patches(at * 0.2, 4.0));
    var o: Blade;
    o.at = at;
    o.height = trodden * u.misc.z * meadow * (0.45 + 0.75 * h2) * (0.3 + 0.7 * keep) * step(h3, keep * 1.15) * step(0.0001, keep);
    o.ao = ground_ao(at);
    o.sun = sunlit(vec3<f32>(at.x, 0.2, at.y), vec3<f32>(0.0, 1.0, 0.0), vec2<f32>(f32(b % 1024u), f32(b / 1024u)));
    blades[b] = o;
}

struct GrassOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) pos: vec3<f32>,
    @location(1) color: vec3<f32>,
    // How far up the blade, and its blade's own normal across.
    @location(2) up: f32,
    @location(3) normal: vec3<f32>,
    // Its share of the sky, and of the sun.
    @location(4) ao: f32,
    @location(5) sun: f32,
};

@vertex
fn vs_grass(@builtin(vertex_index) k: u32, @builtin(instance_index) b: u32, @location(0) blade: vec4<f32>, @location(1) lit: f32) -> GrassOut {
    var o: GrassOut;
    let at = blade.xy;
    let height = blade.z;
    // Left out off the view, and thinned where its blades stand only a few
    // pixels tall, none under one (the ground's colour stands for them
    // there).
    let m = u.view_proj;
    let sx = length(vec3<f32>(m[0].x, m[1].x, m[2].x));
    let sy = length(vec3<f32>(m[0].y, m[1].y, m[2].y));
    let c = m * vec4<f32>(at.x, 0.35, at.y, 1.0);
    let off = c.w < -0.8 || abs(c.x) > c.w + 0.8 * sx || abs(c.y) > c.w + 0.8 * sy;
    let tall = height * sy / max(c.w, 0.05) * u.crown.z * 0.5;
    if (height <= 0.0 || off || hash1(b * 4u + 5u) > (tall - 1.0) / 5.0) {
        o.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        o.pos = vec3<f32>(0.0);
        o.color = vec3<f32>(0.0);
        o.up = 0.0;
        o.normal = vec3<f32>(0.0, 1.0, 0.0);
        o.ao = 0.0;
        o.sun = 0.0;
        return o;
    }
    let h0 = hash1(b * 4u + 1u);
    let h1 = hash1(b * 4u + 2u);
    let h2 = hash1(b * 4u + 3u);
    let h3 = hash1(b * 4u + 7u);
    let ba = h1 * 6.2831853;
    let out = vec2<f32>(cos(ba), sin(ba));
    // (Seen small, a blade is one triangle.)
    let tip = k >= 8u || (tall < 10.0 && k >= 2u);
    let level = f32(k / 2u) / 4.0;
    let side = f32(k % 2u) * 2.0 - 1.0;
    let t = select(level, 1.0, tip);
    let turn = h3 * 6.2831853 + h2 * 3.0;
    let across = vec3<f32>(cos(turn), 0.0, sin(turn));
    let face = vec3<f32>(-across.z, 0.0, across.x);
    let width = 0.022 * (0.7 + 0.6 * h0) * (1.0 - t * 0.85);
    // Bent over a little, and swaying.
    let time = u.eye.w;
    let gust = sin(time * 1.6 + at.x * 0.35 + at.y * 0.21) * 0.6 + sin(time * 2.7 + h1 * 12.0) * 0.4;
    let lean = (face * 0.4 + vec3<f32>(out.x, 0.0, out.y)) * (0.2 + 0.3 * h2) + vec3<f32>(0.5, 0.0, 0.3) * gust * 0.35;
    var p = vec3<f32>(at.x, 0.0, at.y) + across * width * select(side, 0.0, tip);
    p = p + vec3<f32>(0.0, height * t, 0.0) + lean * height * t * t;
    o.clip = u.view_proj * vec4<f32>(p, 1.0);
    o.pos = p;
    let tint = mix(vec3<f32>(0.075, 0.13, 0.035), vec3<f32>(0.15, 0.20, 0.06), h1);
    o.color = mix(tint * 0.5, mix(tint, vec3<f32>(0.26, 0.25, 0.10), h0 * 0.45), t);
    o.up = t;
    o.normal = normalize(face + vec3<f32>(0.0, 0.6, 0.0));
    o.ao = (0.35 + 0.65 * t) * blade.w;
    o.sun = lit;
    return o;
}

@fragment
fn fs_grass(i: GrassOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(i.normal);
    if (!front) {
        n = vec3<f32>(-n.x, n.y, -n.z);
    }
    let v = normalize(u.eye.xyz - i.pos);
    let sun = u.sun.xyz;
    let wrap = max(dot(n, sun) * 0.5 + 0.5, 0.0);
    let through = pow(max(dot(-v, sun), 0.0), 3.0) * 0.5;
    let c = i.color * (SUN_LIGHT * i.sun * (wrap * 0.8 + through) + sky_light(n) * i.ao * 0.9);
    return vec4<f32>(tone(hazed(c, i.pos)), 1.0);
}
