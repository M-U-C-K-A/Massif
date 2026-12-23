// The drawn looks, Comic, Neon and the others: images of their own from the
// same scene, not graded from the light traced (after params.wgsl, tone.wgsl,
// ground.wgsl and trace.wgsl, whose rays through the scene they use).
//
// A sample has one ray a pixel for what the eyes see, one toward the light
// for a hard shadow, and in water a look at how deep it is; no light is
// drawn at random, so that a single sample is already the image, without
// grain, and a moving view does not flicker. Samples only smooth its edges:
// all the pixels of a sample are looked through at the same place, another
// one each sample.
//
// Everything drawn over the land is fixed to the world (contours, patches,
// hatching, the water's veins), and to the sky's directions over the
// horizon (bands, sun, clouds, stars). What gets finer nearer the eyes goes
// from one step to the next by fading. Widths are a share of the image's
// height, whatever its size.
//
// Passes: `ground_main`, `smooth_x`, `smooth_z` make a map of the ground's
// height, smoothed, seen from above through trees and roofs: contours and
// slopes follow the hills, not each block's edge. `look_main` draws what
// each pixel sees and keeps how far, which way it faces and what it is;
// `ink_main` draws the lines where those change and adds the sample up;
// then the glow of what is bright (`bright_main`, `half_main`, `blur_x`,
// `blur_y`) and the image shown (`show_main`).

struct Look {
    // Its number (see `style.rs`): 3 Comic, 4 Neon, or those of a file of
    // their own, which come after this one (see drawn.wgsl).
    style: u32,
    // Blocks a pixel of the ground's map covers, and its size.
    texel: f32,
    ground: vec2<u32>,
    // The one ink of a print (1 on; 0: many).
    ink: u32,
}

@group(1) @binding(0) var<uniform> K: Look;
@group(1) @binding(1) var ground_in: texture_2d<f32>;
@group(1) @binding(2) var ground_out: texture_storage_2d<rg32float, write>;
@group(1) @binding(3) var glow_a: texture_2d<f32>;
@group(1) @binding(4) var glow_b: texture_2d<f32>;
@group(1) @binding(5) var glow_out: texture_storage_2d<rgba16float, write>;

const COMIC: u32 = 3u;
const NONE: f32 = -10000.0;
// What a pixel shows.
const SKY: u32 = 0u;
const LAND: u32 = 1u;
const THING: u32 = 2u;
const LEAF: u32 = 3u;
const WATER: u32 = 4u;
const LAMP: u32 = 5u;

// ---- small tools ------------------------------------------------------------

fn hash2(p: vec2<i32>) -> f32 {
    return f32(pcg((bitcast<u32>(p.x) * 73856093u) ^ (bitcast<u32>(p.y) * 83492791u)) >> 8u) / 16777216.0;
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2<i32>(1, 0)), u.x), mix(hash2(i + vec2<i32>(0, 1)), hash2(i + vec2<i32>(1, 1)), u.x), u.y);
}

fn fbm2(p: vec2<f32>, octaves: i32) -> f32 {
    var q = p;
    var a = 0.5;
    var s = 0.0;
    var w = 0.0;
    for (var k = 0; k < octaves; k++) {
        s += a * noise2(q);
        w += a;
        q = vec2<f32>(1.6 * q.x + 1.2 * q.y, -1.2 * q.x + 1.6 * q.y) + 17.3;
        a *= 0.5;
    }
    return s / w;
}

fn fbm3(p: vec3<f32>, octaves: i32) -> f32 {
    var q = p;
    var a = 0.5;
    var s = 0.0;
    var w = 0.0;
    for (var k = 0; k < octaves; k++) {
        s += a * value_noise(q);
        w += a;
        q = q.yzx * 2.03 + 11.7;
        a *= 0.5;
    }
    return s / w;
}

fn hex(c: u32) -> vec3<f32> {
    return vec3<f32>(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0;
}

// 1 up to `lo`, 0 from `hi` on.
fn fall(lo: f32, hi: f32, x: f32) -> f32 {
    return 1.0 - smoothstep(lo, hi, x);
}

// The image's height over the one the widths below are given for.
fn unit_px() -> f32 {
    return f32(P.size.y) / 900.0;
}

// How wide a pixel is a block away. (P.up.w is that of an image 900 rows
// high, here: how much of a texture is seen, and so the holes of leaves,
// are the same at any size.)
fn pixel_wide() -> f32 {
    return P.up.w / unit_px();
}

// A line `half` pixels to each side of where `d` (pixels) is 0.
fn stroke(d: f32, half: f32) -> f32 {
    return clamp(half + 0.5 - abs(d), 0.0, 1.0) * min(1.0, half * 2.0);
}

// How far the value `v`, that changes by `dv` a pixel, is from the nearest
// multiple of `s`, in pixels.
fn off_line(v: f32, s: f32, dv: f32) -> f32 {
    let x = v / s;
    return abs(x - round(x)) * s / max(dv, 1e-6);
}

// The ray through a point of the image, in pixels: not of length 1.
fn eye_ray(px: vec2<f32>) -> vec3<f32> {
    let ndc = px / vec2<f32>(P.size.xy) * 2.0 - 1.0;
    return P.forward.xyz + P.right.xyz * (ndc.x * P.eye.w * P.right.w) - P.up.xyz * (ndc.y * P.eye.w);
}

// Where in its pixel this sample looks: the middle first, then all over it.
fn sample_at() -> vec2<f32> {
    return fract(vec2<f32>(0.5) + f32(P.size.w) * vec2<f32>(0.7548777, 0.5698403));
}

// Toward the light things are shaded by: the sun's (or the moon's), kept
// some way over the horizon.
fn key_light() -> vec3<f32> {
    let s = P.sun.xyz;
    let y = max(s.y, 0.3);
    let flat_dir = s.xz / max(length(s.xz), 1e-4);
    return vec3<f32>(flat_dir.x * sqrt(1.0 - y * y), y, flat_dir.y * sqrt(1.0 - y * y));
}

// ---- the ground's map -------------------------------------------------------

@compute @workgroup_size(8, 8)
fn ground_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = vec2<u32>(gid.x, gid.y + u32(P.lens.w));
    if (c.x >= K.ground.x || c.y >= K.ground.y) { return; }
    SHARP = false;
    LOD_U = 0.5;
    var o = vec3<f32>((f32(c.x) + 0.5) * K.texel, f32(P.grid.z) + 1.0, (f32(c.y) + 0.5) * K.texel);
    // Down through leaves, roofs and water to natural ground; the first
    // whole block met where there is none.
    var first = NONE;
    var found = NONE;
    // (Leaning a hair: `trace` steps back along an axis of exactly 0.)
    let down = vec3<f32>(1e-6, -1.0, 1e-6);
    for (var i = 0; i < 32; i++) {
        let h = trace(o, down, 1e30, UNDER_WATER);
        if (!h.found) { break; }
        // The block whose top is met, or the one under a shaped block (its
        // faces are inside its cell). The next ray starts at its foot: a
        // ray does not see the whole block it starts in.
        let below = i32(floor(o.y - h.t + 0.01)) - 1;
        if (below < 0) { break; }
        let y = f32(below) + 1.0;
        let mat = material_at(vec3<i32>(i32(floor(o.x)), below, i32(floor(o.z))));
        if (mat != 0u) {
            if ((materials[mat * 3u + 2u].z & 4u) != 0u) {
                found = y;
                break;
            }
            if (first == NONE && class_of(materials[mat * 3u]) == 1u) { first = y; }
        }
        if (first != NONE && y < first - 24.0) { break; }
        o.y = f32(below) + 0.001;
    }
    if (found == NONE) { found = first; }
    textureStore(ground_out, vec2<i32>(c), vec4<f32>(found, found, 0.0, 0.0));
}

fn smooth_along(c: vec2<i32>, dir: vec2<i32>) {
    let size = vec2<i32>(K.ground);
    // Contours follow the first, the lie of the land the second.
    let s1 = max(2.6 / K.texel, 0.7);
    let s2 = max(7.0 / K.texel, 1.0);
    let n = min(i32(ceil(s2 * 2.2)), 16);
    var sum = vec2<f32>(0.0);
    var w = vec2<f32>(0.0);
    for (var k = -n; k <= n; k++) {
        let q = c + dir * k;
        if (any(q < vec2<i32>(0)) || any(q >= size)) { continue; }
        let h = textureLoad(ground_in, q, 0).xy;
        if (h.x <= NONE + 1.0) { continue; }
        let x = f32(k * k);
        let g = exp(-0.5 * x / vec2<f32>(s1 * s1, s2 * s2));
        sum += h * g;
        w += g;
    }
    textureStore(ground_out, c, vec4<f32>(select(vec2<f32>(NONE), sum / max(w, vec2<f32>(1e-9)), w > vec2<f32>(1e-5)), 0.0, 0.0));
}

@compute @workgroup_size(8, 8)
fn smooth_x(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = vec2<u32>(gid.x, gid.y + u32(P.lens.w));
    if (c.x >= K.ground.x || c.y >= K.ground.y) { return; }
    smooth_along(vec2<i32>(c), vec2<i32>(1, 0));
}

@compute @workgroup_size(8, 8)
fn smooth_z(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = vec2<u32>(gid.x, gid.y + u32(P.lens.w));
    if (c.x >= K.ground.x || c.y >= K.ground.y) { return; }
    smooth_along(vec2<i32>(c), vec2<i32>(0, 1));
}

// The ground under (x, z), smoothed: its height and slopes for contours
// (xyz), and the lie of the land's slopes (`wide`).
struct Ground {
    known: bool,
    h: f32,
    slope: vec2<f32>,
    wide: vec2<f32>,
}

fn ground_at(p: vec2<f32>) -> Ground {
    var g: Ground;
    let u = p / K.texel - 0.5;
    let i = vec2<i32>(floor(u));
    let f = u - floor(u);
    let most = vec2<i32>(K.ground) - 1;
    // A quadratic spline over 3 × 3: smooth slopes too.
    let c = vec2<i32>(floor(u + 0.5));
    let d = u - vec2<f32>(c);
    let wx = vec3<f32>(0.5 * (0.5 - d.x) * (0.5 - d.x), 0.75 - d.x * d.x, 0.5 * (0.5 + d.x) * (0.5 + d.x));
    let wy = vec3<f32>(0.5 * (0.5 - d.y) * (0.5 - d.y), 0.75 - d.y * d.y, 0.5 * (0.5 + d.y) * (0.5 + d.y));
    let gx = vec3<f32>(d.x - 0.5, -2.0 * d.x, d.x + 0.5);
    let gy = vec3<f32>(d.y - 0.5, -2.0 * d.y, d.y + 0.5);
    let middle = textureLoad(ground_in, clamp(c, vec2<i32>(0), most), 0).xy;
    if (middle.x <= NONE + 1.0 || any(p < vec2<f32>(0.0)) || any(p > vec2<f32>(K.ground) * K.texel)) {
        return g;
    }
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 3; x++) {
            var h = textureLoad(ground_in, clamp(c + vec2<i32>(x - 1, y - 1), vec2<i32>(0), most), 0).xy;
            if (h.x <= NONE + 1.0) { h = middle; }
            g.h += h.x * wx[x] * wy[y];
            g.slope += h.x * vec2<f32>(gx[x] * wy[y], wx[x] * gy[y]);
            g.wide += h.y * vec2<f32>(gx[x] * wy[y], wx[x] * gy[y]);
        }
    }
    g.slope /= K.texel;
    g.wide /= K.texel;
    g.known = true;
    return g;
}

// ---- what a pixel sees ------------------------------------------------------

struct Seen {
    kind: u32,
    p: vec3<f32>,
    n: vec3<f32>,
    t: f32,
    // How large a pixel is there, in blocks, for an image 900 rows high.
    size: f32,
    // Where the next pixels across and down see the same surface.
    dx: vec3<f32>,
    dy: vec3<f32>,
    // Its texture averaged (sRGB), and how light this spot of it is
    // against that.
    base: vec3<f32>,
    detail: f32,
    g: Ground,
    lit: bool,
    // Glowing: its colour and level.
    glow: vec3<f32>,
    level: f32,
    depth: f32,
    leaf_up: f32,
    // A low plant: grass, a flower, a crop.
    plant: bool,
    // A window's glass, its holes too.
    window: bool,
    // How far along the ray the smoothed ground is from what was hit.
    slide: f32,
    // How far over or under it that was.
    step: f32,
}

// The mean colour of a layer and the light of its texture at uv.
fn texel_of(uvl: vec3<f32>, tint: vec3<f32>, lod: f32, s: ptr<function, Seen>) {
    let mean = textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), 4.0);
    let tex = textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), min(lod, 4.0));
    (*s).base = pow(clamp(mean.rgb * tint, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    (*s).detail = pow((luminance(tex.rgb) + 0.004) / (luminance(mean.rgb) + 0.004), 0.45);
}

fn see(hit: Hit, ro: vec3<f32>, rd: vec3<f32>) -> Seen {
    var s: Seen;
    s.t = hit.t;
    s.p = ro + rd * hit.t;
    s.size = hit.t * P.up.w;
    let m = materials[hit.mat * 3u];
    let look = materials[hit.mat * 3u + 2u];
    let glow = materials[hit.mat * 3u + 1u].x;
    let natural = (look.z & 4u) != 0u;
    s.kind = select(THING, LAND, natural);
    let lod = texture_lod(hit.t, 1.0);
    if (hit.axis == -2) {
        // A blade of grass.
        s.n = vec3<f32>(0.0, 1.0, 0.0);
        s.base = pow(unpack_rgb(m.z) , vec3<f32>(1.0 / 2.2));
        s.detail = 0.8 + 0.4 * hit.up;
        s.kind = LAND;
        s.leaf_up = hit.up;
    } else if (hit.axis >= 0) {
        s.n = select(vec3<f32>(0.0), -sign(rd), vec3<i32>(0, 1, 2) == vec3<i32>(hit.axis));
        let uvl = face_uv(m, s.p, hit.axis, rd);
        let top = hit.axis == 1 && rd.y < 0.0;
        texel_of(uvl, unpack_rgb(select(m.w, m.z, top)), lod, &s);
        if (natural && !top) {
            // Far off, ground is the colour of its top all over: its
            // blocks' sides would be stripes.
            let far = smoothstep(0.12, 0.3, s.size);
            let mean = textureSampleLevel(atlas, atlas_sampler, vec2<f32>(0.5), i32(m.x & 0xffffu), 4.0).rgb * unpack_rgb(m.z);
            s.base = mix(s.base, pow(clamp(mean, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), far);
        }
        let leaf = (look.z & 8u) != 0u;
        if (class_of(m) == CLASS_WATER) {
            s.kind = WATER;
        } else if (leaf) {
            s.kind = LEAF;
        }
    } else {
        let q = quad_at(materials[hit.mat * 3u + 1u].y + hit.quad);
        s.n = normalize(cross(q.u, q.v));
        if (dot(s.n, rd) > 0.0) { s.n = -s.n; }
        let ab = clamp(quad_coords(q, s.p - vec3<f32>(hit.cell)), vec2<f32>(0.0), vec2<f32>(1.0));
        let uv = quad_uv(q, ab);
        let tint = select(vec3<f32>(1.0), unpack_rgb(m.z), q.tinted);
        if (q.fine) {
            let mean = textureSampleLevel(fine_atlas, atlas_sampler, uv, i32(q.layer), 6.0).rgb;
            let tex = textureSampleLevel(fine_atlas, atlas_sampler, uv, i32(q.layer), fine_lod(hit.t, 1.0)).rgb;
            s.base = pow(clamp(mean * tint, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
            s.detail = pow((luminance(tex) + 0.004) / (luminance(mean) + 0.004), 0.45);
        } else {
            texel_of(vec3<f32>(uv, f32(q.layer)), tint, lod, &s);
        }
        // Leaves and plants: what the biome tints, or lets light through.
        if ((look.z & 8u) != 0u || (q.holes && q.tinted)) { s.kind = LEAF; }
        s.plant = (look.z & 16u) != 0u;
        if (s.plant) {
            // (Farther off, one with the ground it covers.)
            s.kind = select(LEAF, LAND, s.size > 0.05);
            s.n = vec3<f32>(0.0, 1.0, 0.0);
            if (!q.tinted && s.size > 0.12 && !(s.base.r > 0.5 && s.base.b < 0.45)) { s.base = vec3<f32>(0.44, 0.60, 0.29); }
        }
    }
    if (((m.y >> 21u) & 1u) != 0u) {
        s.level = f32(glow >> 24u) / 15.0;
        s.glow = unpack_rgb(glow);
        // Its bright pixels glow: a torch's flame, not its stick.
        let bright = luminance(pow(s.base, vec3<f32>(2.2))) * pow(s.detail, 2.2);
        s.level *= smoothstep(0.12, 0.35, bright);
        if (s.level > 0.05) { s.kind = LAMP; }
    }
    return s;
}

// Where the rays of the pixels beside meet the plane through s.p of normal
// n, from s.p.
fn spread(s: ptr<function, Seen>, n: vec3<f32>, px: vec2<f32>) {
    let eye = P.eye.xyz;
    let k = dot(n, (*s).p - eye);
    let most = (*s).t * pixel_wide() * 40.0;
    let a = eye_ray(px + vec2<f32>(1.0, 0.0));
    let b = eye_ray(px + vec2<f32>(0.0, 1.0));
    let da = dot(n, a);
    let db = dot(n, b);
    let xa = eye + a * (k / select(da, -1e-6, abs(da) < 1e-6)) - (*s).p;
    let xb = eye + b * (k / select(db, -1e-6, abs(db) < 1e-6)) - (*s).p;
    (*s).dx = xa * min(1.0, most / max(length(xa), 1e-9));
    (*s).dy = xb * min(1.0, most / max(length(xb), 1e-9));
}

// How much a value of gradient g (over x, z) changes from a pixel to the
// next.
fn per_px(s: Seen, g: vec2<f32>) -> f32 {
    return length(vec2<f32>(dot(g, s.dx.xz), dot(g, s.dy.xz)));
}

fn per_px3(s: Seen, g: vec3<f32>) -> f32 {
    return length(vec2<f32>(dot(g, s.dx), dot(g, s.dy)));
}

// ---- Comic ------------------------------------------------------------------

const INK: vec3<f32> = vec3<f32>(0.055, 0.04, 0.10);

// The four inks a colour of the game is printed in: in full light, plain,
// turned away, in a shadow.
struct Inks {
    light: vec3<f32>,
    plain: vec3<f32>,
    dark: vec3<f32>,
    shadow: vec3<f32>,
}

fn inks(light: u32, plain: u32, dark: u32, shadow: u32) -> Inks {
    return Inks(hex(light), hex(plain), hex(dark), hex(shadow));
}

// How unlike two colours are, their hue more than their light.
fn unlike(c: vec3<f32>, k: u32) -> f32 {
    let d = c - hex(k);
    let v = vec3<f32>((d.r + d.g + d.b) * 0.58, (d.r - d.g) * 2.2, ((d.r + d.g) * 0.5 - d.b) * 1.8);
    return dot(v, v);
}

// `far`: ground far off, whose stones are one: mixed blocks would be a
// speckle.
fn comic_inks(c: vec3<f32>, far: bool) -> Inks {
    var keys = array<u32, 14>(0x6f9a4a, 0xdbd3a0, 0x866043, 0x7d7d7d, 0x464649, 0xf4f8f8, 0xa8885a, 0x4a3018, 0xb0552f, 0x3a4aa0, 0x9a40a0, 0xf2c93a, 0x4a6a38, 0x9ea4b4);
    var best = 1e9;
    var k = 0;
    for (var i = 0; i < 14; i++) {
        let d = unlike(c, keys[i]);
        if (d < best) { best = d; k = i; }
    }
    if (far && (k == 4 || k == 13)) { k = 3; }
    switch (k) {
        // Grass: turquoise, plum where it turns away.
        case 0: { return inks(0x6fd8d2, 0x14a5b8, 0x5f2f58, 0x0c2350); }
        // Sand, birch.
        case 1: { return inks(0xfff0a6, 0xffc933, 0xf2703a, 0x6b2150); }
        // Earth, wood.
        case 2: { return inks(0xff9a4a, 0xf4582e, 0x9c2748, 0x3a1747); }
        // Stone.
        case 3: { return inks(0xe9b7a0, 0xb0607a, 0x6a3a6e, 0x2a1b52); }
        // Dark stone.
        case 4: { return inks(0x8f7fc4, 0x54479a, 0x352a6b, 0x161542); }
        // Snow, quartz.
        case 5: { return inks(0xfffbe6, 0xffe9b8, 0xf59a86, 0x6a4aa8); }
        // Planks.
        case 6: { return inks(0xffe07a, 0xf6a52c, 0xc9502e, 0x551c4c); }
        // Dark wood.
        case 7: { return inks(0xd9663a, 0x96343c, 0x5c1f43, 0x2a1238); }
        // Bricks, terracotta.
        case 8: { return inks(0xff8a5a, 0xef3b3a, 0x9a1f4e, 0x3d1246); }
        case 9: { return inks(0x5aa8ff, 0x2456d6, 0x1c2f8f, 0x0d1a52); }
        case 10: { return inks(0xff8ad0, 0xd6329a, 0x7a1f7e, 0x35124f); }
        case 11: { return inks(0xfff2a0, 0xffd21f, 0xf08a24, 0x7a2a3c); }
        // Dark green.
        case 12: { return inks(0x4cc79a, 0x0f7f86, 0x14406e, 0x0b1d48); }
        // Pale stone.
        default: { return inks(0xf6d6c6, 0xd68f9a, 0x8a5590, 0x332560); }
    }
}

// The inks of leaves: by the place, woods in patches of red, orange, pink
// and yellow over the turquoise of the grass; dark ones blue.
fn leaf_inks(c: vec3<f32>, p: vec3<f32>) -> Inks {
    let place = noise2(p.xz / 37.0) + 0.25 * noise2(p.xz / 9.0 + 5.0);
    if (luminance(c) < 0.33) {
        if (place < 0.62) { return inks(0x3f8fd8, 0x1f4fae, 0x1b2a78, 0x0c1440); }
        return inks(0xb765d8, 0x7a2f9e, 0x451a6e, 0x1d0f40);
    }
    if (place < 0.5) { return inks(0xff8f3f, 0xf0452f, 0x9b1f48, 0x3d1246); }
    if (place < 0.68) { return inks(0xffd84a, 0xff9a26, 0xd44a30, 0x5e1c46); }
    if (place < 0.84) { return inks(0xff8fa8, 0xe8336a, 0x8e1c5e, 0x38124a); }
    return inks(0xfff08a, 0xffc71f, 0xe8742c, 0x6b2348);
}

// The inks of low plants: the meadow's own, a little lighter, with drifts
// of orange and pink through it; flowers and crops their colours.
fn plant_inks(s: Seen) -> Inks {
    var ink = comic_inks(s.base, false);
    let green = s.base.g > s.base.r * 1.04 && s.base.g > s.base.b;
    if (green) {
        ink = inks(0x8ae6c0, 0x2bbfae, 0x12708e, 0x0f3560);
        let place = noise2(s.p.xz / 33.0 + 31.0) * 0.75 + 0.25 * noise2(s.p.xz / 7.0 + 3.0);
        if (place > 0.74) { ink = inks(0xffb04a, 0xff7a34, 0xb8304a, 0x43164a); }
    }
    return ink;
}

// Hatching: straight lines fixed to the world, as near each other on the
// image whatever the distance, the ones between fading in nearer.
fn hatch(s: Seen, dir: vec3<f32>, apart: f32, half: f32) -> f32 {
    let u = unit_px();
    let level = log2(max(apart * s.size, 1e-5));
    let k = floor(level);
    let f = level - k;
    let gap = exp2(k);
    let v = dot(s.p, dir);
    let dv = per_px3(s, dir);
    let fine = stroke(off_line(v, gap, dv), half * u);
    let coarse = stroke(off_line(v, gap * 2.0, dv), half * u);
    // (Where they would touch, seen from the side, none.)
    let open = smoothstep(2.5, 5.0, gap / max(dv, 1e-6) / u);
    return max(coarse, fine * (1.0 - f)) * open;
}

// The contours of the land: how far on one of those `every` blocks apart
// this is, their half width in pixels.
fn contour(s: Seen, every: f32, half: f32) -> f32 {
    let dv = per_px(s, s.g.slope);
    let steep = length(s.g.slope);
    let gap = every / max(dv, 1e-6) / unit_px();
    // (None where the ground steps away from its smoothed self, at the foot
    // of a house: the line would be drawn out into a pool.)
    let thin = fall(0.8, 1.3, s.step / (1.0 + 0.7 * steep));
    return stroke(off_line(s.g.h - 0.5, every, dv), half * unit_px()) * thin * smoothstep(0.07, 0.16, steep) * smoothstep(3.0, 7.0, gap);
}

// A set of contours the finer the nearer, fading from one step to the
// next; `apart`: the pixels between two on a middling slope.
fn contours(s: Seen, apart: f32, half: f32, least: f32) -> f32 {
    let level = max(log2(apart * s.size * 0.5 / least), 0.0);
    let k = floor(level);
    let f = level - k;
    let gap = least * exp2(k);
    return max(contour(s, gap * 2.0, half), contour(s, gap, half) * (1.0 - f));
}

fn comic_land(s: Seen, L: vec3<f32>) -> vec3<f32> {
    if (s.window) {
        // Lit from inside once the sun is low, the sky's by day.
        let pale = select(0.0, 1.0, fract(s.p.y * 0.5 + (s.p.x + s.p.z) * 0.25) < 0.3);
        if (P.sun.y < 0.42) { return mix(hex(0xffd21f), hex(0xfff2a0), pale); }
        return mix(hex(0x5ab8f0), hex(0xc8f0ff), pale);
    }
    let u = unit_px();
    var ink: Inks;
    if (s.plant) { ink = plant_inks(s); } else if (s.kind == LEAF) { ink = leaf_inks(s.base, s.p); } else { ink = comic_inks(s.base, s.kind == LAND && s.size > 0.14); }
    var level = 1.0;
    let near = 1.0 - smoothstep(0.12, 0.3, s.size);
    var on_ground = s.kind == LAND && s.g.known && abs(s.p.y - s.g.h) < 7.0;
    if (on_ground) {
        // The lie of the land in flat patches, their edges a little unsteady.
        let n = normalize(vec3<f32>(-s.g.wide.x, 1.0, -s.g.wide.y));
        let wobble = (noise2(s.p.xz / 17.0) - 0.5) * 0.12 + (noise2(s.p.xz / 5.0) - 0.5) * 0.04;
        let t = dot(n, L) - L.y + wobble;
        let patches = noise2(s.p.xz / 44.0 + 9.0) * 0.7 + noise2(s.p.xz / 15.0) * 0.3;
        if (t < -0.10) { level = 2.0; } else if (t > 0.10 || (patches > 0.62 && t > -0.03)) { level = 0.0; }
        // Up close, the sides of the blocks away from the light.
        if (s.n.y < 0.5 && s.size < 0.06 && dot(s.n, L) < 0.1) { level = min(level + 1.0, 2.0); }
    } else {
        let t = dot(s.n, L);
        if (t < 0.05) { level = 2.0; } else if (t > 0.62) { level = 0.0; }
        if (s.kind == LEAF && s.n.y > 0.5) { level = select(1.0, 0.0, s.size < 0.10); }
    }
    // The game's texture: its dark pixels a step darker, up close.
    let texture_on = 1.0 - smoothstep(0.03, 0.07, s.size);
    let dark_spot = fall(0.82, 0.90, s.detail) * texture_on;
    let light_spot = smoothstep(1.10, 1.18, s.detail) * texture_on;
    var steps = array<vec3<f32>, 4>(ink.light, ink.plain, ink.dark, ink.shadow);
    var k = i32(level);
    if (!s.lit) { k = 3; }
    var col = steps[k];
    col = mix(col, mix(col, steps[min(k + 1, 3)], 0.55), dark_spot);
    if (k > 0) { col = mix(col, mix(col, steps[k - 1], 0.45), light_spot); }
    if (k == 3) { col = mix(col, INK, dark_spot * 0.4); }

    // Shade hatched.
    let far = 1.0 - smoothstep(0.9, 1.8, s.size);
    var across = normalize(vec3<f32>(1.0, 0.0, -1.0));
    if (abs(s.n.y) < 0.5) { across = normalize(vec3<f32>(0.6 * s.n.z, 1.0, 0.6 * s.n.x)); }
    if (k == 2 && s.kind != LEAF) {
        col = mix(col, INK, hatch(s, across, 8.0, 0.55) * 0.75 * far);
    } else if (k == 3 && s.kind != LEAF) {
        col = mix(col, INK, hatch(s, across, 7.0, 0.5) * 0.55 * far);
    }
    // Contours: thin dark ones, and every so often a bright yellow one.
    if (on_ground) {
        let fine = contours(s, 11.0, 0.45, 1.0) * (1.0 - 0.6 * near);
        col = mix(col, mix(col * 0.25, INK, 0.5), fine * 0.6);
        let wide = 1.0 + 0.55 * noise2(s.p.xz / 21.0);
        let bold = contours(s, 62.0, 1.15 * wide, 4.0);
        col = mix(col, select(hex(0xffd60a), hex(0xd98a1c), k == 3), bold);
    }
    return col;
}

// Water that falls, a fountain's or a cascade's: strands down it, white
// ones among the blues, and foam in rounded heaps where it lands.
fn comic_fall(s: Seen) -> vec3<f32> {
    let along = dot(s.p, vec3<f32>(abs(s.n.z), 0.0, abs(s.n.x)));
    let sway = (noise2(vec2<f32>(along * 1.7, s.p.y * 0.5)) - 0.5) * 0.22;
    let strand = noise2(vec2<f32>((along + sway) * 7.0, s.p.y * 0.55 + P.water.z * 0.8));
    var col = hex(0x1f6fe0);
    if (strand > 0.42) { col = hex(0x46c9ea); }
    if (strand > 0.66) { col = hex(0xe9fbff); }
    if (strand < 0.22) { col = hex(0x1a3fae); }
    // Where it lands: over the first block, or water, in front of its foot.
    let foot = vec3<i32>(floor(s.p + s.n * 0.4)) - vec3<i32>(0, 1, 0);
    let up = select(9.0, fract(s.p.y), material_at(foot) != 0u);
    let heap = 0.12 + 0.20 * abs(sin(along * 5.3 + 1.3 * noise2(vec2<f32>(along * 1.1, 4.0))));
    if (up < heap + 0.06) { col = INK; }
    if (up < heap) { col = hex(0xf4fdff); }
    if (!s.lit) { col = mix(col, hex(0x0c1440), 0.30); }
    return col;
}

fn comic_water(s: Seen, L: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    let u = unit_px();
    // Flat steps by its depth, their edges following the shore.
    if (abs(s.n.y) < 0.5) { return comic_fall(s); }
    let deep = s.depth + (noise2(s.p.xz / 13.0) - 0.5) * 0.9;
    var col = hex(0x121d6b);
    if (deep < 0.9) { col = hex(0xd8f7e0); } else if (deep < 2.6) { col = hex(0x46c9ea); } else if (deep < 6.5) { col = hex(0x1f6fe0); } else if (deep < 13.0) { col = hex(0x1a3fae); }
    // Paler in flat bands toward the horizon.
    let off = log2(max(s.t, 1.0) / 700.0) + (noise2(s.p.xz / 160.0) - 0.5) * 0.35;
    if (deep >= 6.5) {
        if (off > 0.0) { col = hex(0x1a3fae); }
        if (off > 1.2) { col = hex(0x1f6fe0); }
        if (off > 2.4) { col = hex(0x2fb0d8); }
        if (off > 3.8) { col = hex(0x9fe3c8); }
    }
    if (!s.lit) { col = mix(col, hex(0x0c1440), 0.6); }
    // Ripples: the crests of a drawn-out noise, thin and broken.
    let level = max(log2(max(s.size * 14.0, 1e-4)), -2.0);
    let k = floor(level);
    let f = level - k;
    var crest = 0.0;
    for (var i = 0; i < 2; i++) {
        let w = 5.0 * exp2(k + f32(i));
        let q = s.p.xz / w + vec2<f32>(0.0, P.water.z * 0.05);
        let e = 0.06;
        let warp = (noise2(q * 0.7 + 3.0) - 0.5) * 1.6;
        let v = q.y * 1.3 + q.x * 0.22 + warp;
        let g = vec2<f32>(0.22 + (noise2((q + vec2<f32>(e, 0.0)) * 0.7 + 3.0) - 0.5) * 1.6 / e - warp / e, 1.3 + (noise2((q + vec2<f32>(0.0, e)) * 0.7 + 3.0) - 0.5) * 1.6 / e - warp / e) / w;
        let gap = noise2(q * vec2<f32>(0.55, 1.7) + 31.0);
        let open = smoothstep(4.0, 9.0, 1.0 / max(per_px(s, g), 1e-6) / u);
        crest = max(crest, stroke(off_line(v, 1.0, per_px(s, g)), 0.8 * u * smoothstep(0.52, 0.72, gap)) * step(0.52, gap) * open * select(1.0, 1.0 - f, i == 0));
    }
    col = mix(col, hex(0xc9f3ff), crest * 0.85);
    // The sun on it, in flat patches toward it.
    let half_way = normalize(L - rd);
    let gleam = noise2(s.p.xz * vec2<f32>(0.21, 0.21) / max(exp2(k), 1.0)) * 0.5 + noise2(s.p.xz * 0.09 / max(exp2(k), 1.0) + 7.0) * 0.5;
    let toward = smoothstep(0.80, 0.995, half_way.y);
    if (gleam + toward * 0.62 > 1.12) { col = hex(0xffd23f); }
    if (gleam + toward * 0.62 > 1.22) { col = hex(0xfff6c8); }
    return col;
}

// A cloud's shape in the sky's own coordinates (its turn round the horizon,
// its height over it): over 0 inside it. Row 0 is the bank along the
// horizon, row 1 a few loose ones higher up.
fn cloud_shape(a: f32, e: f32, k: f32) -> f32 {
    let q = vec2<f32>(a, e) + vec2<f32>(k * 13.7, k * 5.1);
    // Bent a little by a noise, so that no side of a heap is straight.
    let w = vec2<f32>(noise2(q * 21.0), noise2(q * 21.0 + 40.0)) - 0.5;
    let x = a + w.x * 0.05;
    let base = 0.030 + 0.150 * k + 0.030 * (noise2(vec2<f32>(a * 4.0, k * 9.0 + 2.0)) - 0.5) + w.y * 0.018;
    let heap = fbm2(vec2<f32>(x * mix(4.4, 2.6, k) + k * 31.0, k * 7.0 + 0.5), 2) - mix(0.36, 0.56, k);
    let tall = max(heap, 0.0) * mix(0.42, 0.34, k);
    let up = (e - base) / (0.012 + tall);
    let billow = fbm2(q * vec2<f32>(15.0, 24.0), 4) - 0.5;
    let fine = noise2(q * vec2<f32>(70.0, 95.0)) - 0.5;
    let body = select(1.0 - up * up, 1.0 + up * 3.2, up < 0.0);
    return min(body * 0.40, heap * 5.0 + 0.10) + billow * 1.25 + fine * 0.22 - 0.06;
}

fn comic_sky(rd: vec3<f32>) -> vec3<f32> {
    let u = unit_px();
    let px = pixel_wide();
    let e = asin(clamp(rd.y, -1.0, 1.0));
    let a = atan2(rd.x, -rd.z);
    // Flat bands that sway round the sky (a whole number of turns: no seam).
    let sway = 0.030 * sin(a * 2.0 + 0.6) + 0.018 * sin(a * 5.0 + 2.1) + 0.0055 * sin(a * 13.0 + 1.0) + 0.0022 * sin(a * 31.0);
    let lift = smoothstep(0.0, 0.12, e);
    let v = e + sway * lift * (0.6 + 1.6 * smoothstep(0.1, 0.6, e));
    var bands = array<vec3<f32>, 6>(hex(0xfdeb9a), hex(0xffc233), hex(0xff8b2c), hex(0xf23a38), hex(0x7b1070), hex(0x191a63));
    if (P.history.w != 0u) {
        bands = array<vec3<f32>, 6>(hex(0xffa53a), hex(0xef3f4a), hex(0xa61a72), hex(0x5a1580), hex(0x261a78), hex(0x0f1448));
    }
    var edges = array<f32, 5>(0.055, 0.135, 0.245, 0.42, 0.78);
    var k = 0;
    for (var i = 0; i < 5; i++) { if (v > edges[i]) { k = i + 1; } }
    var col = bands[k];
    // Thin lines beside each edge, of the band across it.
    for (var i = 0; i < 5; i++) {
        let d = v - edges[i];
        for (var j = 1; j < 4; j++) {
            let at = f32(j) * (0.0085 + 0.002 * f32(i));
            let wide = (0.0021 - 0.0004 * f32(j)) / px;
            col = mix(col, bands[i], stroke((d - at) / px, wide));
            col = mix(col, bands[i + 1], stroke((d + at) / px, wide * 0.8));
        }
    }
    // Stars, small crosses, where it is dark.
    if (e > 0.2) {
        let q = vec2<f32>(a * cos(e) * 26.0, e * 26.0);
        let c = vec2<i32>(floor(q));
        let h = hash2(c + 91);
        if (h > 0.66) {
            let o = (fract(q) - 0.5 - 0.5 * (vec2<f32>(hash2(c + 7), hash2(c + 23)) - 0.5)) / 26.0 / px / u;
            let r = 2.0 + 5.0 * (h - 0.66) * 2.9;
            let arm = max(1.0 - abs(o.x) / r - abs(o.y) * 0.9, 1.0 - abs(o.y) / r - abs(o.x) * 0.9);
            col = mix(col, hex(0xfff0dc), clamp(arm * 1.6, 0.0, 1.0) * smoothstep(0.24, 0.42, v));
        }
    }
    // The sun: a face of flat waves in rings, dashes all round.
    let S = P.sun.xyz;
    let facing = dot(S, P.forward.xyz);
    if (dot(rd, S) > 0.8 && facing > 0.05) {
        // (Measured on the image's plane, not round the sun: a circle on the
        // image wherever it stands, where a wide view would draw it out.)
        let d = rd / dot(rd, P.forward.xyz) - S / facing;
        let q = vec2<f32>(dot(d, P.right.xyz), dot(d, P.up.xyz));
        let r = length(q);
        let R = 0.115;
        let line = px;
        if (r < R * 1.42) { col = hex(0xffb347); }
        if (r < R * 1.18) { col = hex(0xfff0a8); }
        if (r < R) {
            let y = q.y / R + 0.07 * sin(q.x / R * 3.2 + 0.5) + 0.03 * sin(q.x / R * 7.0);
            col = hex(0xfff6d6);
            if (y < 0.42) { col = hex(0xffcf14); }
            if (y < -0.02) { col = hex(0xff8f34); }
            if (y < -0.42) { col = hex(0xf4502c); }
            // Lines of heat across its foot, closer and closer.
            let foot = -q.y / R;
            if (foot > 0.05) {
                let n = pow(foot, 0.72) * 9.0;
                let dn = 9.0 * 0.72 * pow(foot, -0.28) / R * px;
                let reach = 0.35 + 0.65 * hash2(vec2<i32>(i32(round(n)), 3));
                let side = select(1.0, -1.0, (i32(round(n)) & 1) == 0);
                col = mix(col, INK, stroke(off_line(n, 1.0, dn), 0.8 * u) * step(q.x * side / R, reach * 1.1 - 0.25));
            }
        }
        col = mix(col, INK, stroke((r - R) / line, 1.9 * u));
        col = mix(col, INK, stroke((r - R * 1.18) / line, 0.7 * u));
        let turn = atan2(q.y, q.x) / 6.2831853;
        let dash = step(fract(turn * 22.0), 0.86);
        col = mix(col, INK, stroke((r - R * 1.42) / line, 0.8 * u) * dash);
        let ray = abs(fract(turn * 44.0) - 0.5) * 6.2831853 / 44.0 * r;
        let long = R * (0.13 + 0.05 * hash2(vec2<i32>(i32(floor(turn * 44.0)), 5)));
        let bar = min(clamp((R * 0.034 - ray) / line + 0.5, 0.0, 1.0), clamp((long - abs(r - R * 1.63)) / line + 0.5, 0.0, 1.0));
        col = mix(col, INK, bar);
    }
    // Clouds, cut out of paper: white, lit orange inside, a line round them.
    if (e > -0.02 && e < 0.45) {
        for (var i = 1; i >= 0; i--) {
            let far = f32(i);
            // (A seam where the turn starts over: behind the sun's back.)
            let sun_a = atan2(S.x, -S.z);
            var b = a - sun_a;
            b = b - 6.2831853 * round(b / 6.2831853);
            let more0 = -0.10 + 0.24 * P.clouds.x;
            // (Open sky there: no cloud is cut in two.)
            // (Nor the sun's face covered: they stand at its foot.)
            let up_sun = vec2<f32>(b, max(e - S.y, 0.0) * 1.6 + max(S.y - e, 0.0) * 0.9);
            let more = more0 - 0.7 * smoothstep(2.1, 3.05, abs(b)) - 0.95 * (1.0 - smoothstep(0.13, 0.32, length(up_sun)));
            let c = cloud_shape(b, e, far) + more;
            let d = 0.35 * px * max(u, 1.0) + 1e-5;
            let g = vec2<f32>(cloud_shape(b + d, e, far) + more - c, cloud_shape(b, e + d, far) + more - c) / d;
            let off = c / max(length(g) * px, 1e-6);
            if (c > 0.0) {
                let inner = fbm2(vec2<f32>(b * 26.0, e * 44.0) + far * 5.0, 3);
                let body = c + (inner - 0.5) * 0.5;
                col = hex(0xfffaf0);
                if (body > 0.17) { col = hex(0xffc27a); }
                if (body > 0.235) { col = hex(0xff6a45); }
                if (body > 0.36 && inner > 0.58) { col = hex(0xe23a4a); }
            }
            col = mix(col, INK, stroke(off, 0.95 * u));
        }
    }
    return col;
}

fn comic(s: Seen, L: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    if (s.kind == SKY) { return comic_sky(rd); }
    var col: vec3<f32>;
    if (s.kind == LAMP) {
        col = mix(hex(0xffd60a), hex(0xfffbe0), smoothstep(0.95, 1.1, s.detail));
    } else if (s.kind == WATER) {
        col = comic_water(s, L, rd);
    } else {
        col = comic_land(s, L);
    }
    if (s.kind == WATER) { return col; }
    // Far off, everything pales toward the foot of the sky.
    let away = 1.0 - exp(-pow(s.t / 1800.0, 1.4));
    let pale = select(hex(0xb8455a), hex(0xbfe0a0), P.history.w == 0u);
    return mix(col, pale, 0.62 * away);
}

// ---- Neon (linear light, brighter than white where it glows) ----------------

// Fine lines where a noise crosses its middle: veins of light.
fn veins(p: vec2<f32>, wide: f32) -> f32 {
    let w = vec2<f32>(noise2(p * 0.9 + 3.1), noise2(p * 0.9 + 17.7)) * 1.6;
    let a = abs(noise2(p + w) - 0.5);
    let b = abs(noise2(p * 2.1 - w + 40.0) - 0.5);
    return max(1.0 - a / wide, 0.0) + 0.45 * max(1.0 - b / wide, 0.0);
}

fn neon_haze(rd: vec3<f32>) -> vec3<f32> {
    let S = P.sun.xyz;
    let flat_s = normalize(vec2<f32>(S.x, S.z) + 1e-5);
    let flat_d = normalize(rd.xz + 1e-6);
    let toward = 0.5 + 0.5 * dot(flat_s, flat_d);
    return mix(vec3<f32>(0.003, 0.022, 0.24), vec3<f32>(0.10, 0.22, 0.95), pow(toward, 4.0));
}

fn neon_sky(rd: vec3<f32>) -> vec3<f32> {
    let px = pixel_wide();
    let e = max(rd.y, 0.0);
    let S = P.sun.xyz;
    let flat_s = normalize(vec2<f32>(S.x, S.z) + 1e-5);
    // Where the nebula is brightest: low, over where the sun is.
    let heart = normalize(vec3<f32>(flat_s.x, 0.16, flat_s.y));
    let near = max(dot(normalize(rd * vec3<f32>(1.0, 1.7, 1.0)), heart), 0.0);
    let w = vec3<f32>(fbm3(rd * 2.3 + 4.0, 3), fbm3(rd * 2.3 + 19.0, 3), fbm3(rd * 2.3 + 37.0, 3)) - 0.5;
    let a = fbm3(rd * 2.6 + w * 2.4, 5);
    let b = fbm3(rd * 3.4 - w * 2.0 + 60.0, 5);
    let lanes = smoothstep(0.42, 0.66, fbm3(rd * 3.0 + w * 3.0 + 90.0, 4));
    var col = mix(vec3<f32>(0.0015, 0.003, 0.03), vec3<f32>(0.004, 0.03, 0.30), smoothstep(0.30, 0.72, a));
    col += vec3<f32>(0.02, 0.16, 0.95) * pow(smoothstep(0.46, 0.84, a), 1.6) * 0.9;
    col += vec3<f32>(0.55, 0.03, 0.75) * pow(smoothstep(0.46, 0.78, b), 1.6) * (0.45 + 0.50 * near * near);
    col += vec3<f32>(1.0, 0.12, 0.85) * pow(smoothstep(0.60, 0.90, b + 0.08 * near), 2.0) * 0.55;
    // Its heart, white and lilac, in filaments.
    let core = pow(near, 22.0);
    let threads = pow(smoothstep(0.35, 0.75, a), 1.3);
    col += (vec3<f32>(0.22, 0.42, 1.9) * core * 0.85 + vec3<f32>(1.25, 1.35, 2.3) * pow(near, 130.0) * 1.1) * (0.12 + 1.4 * threads);
    col *= mix(1.0, 0.12, lanes * (1.0 - 0.6 * core));
    // A line of light along the horizon.
    let edge = exp(-e / 0.045);
    col += neon_haze(rd) * edge * 1.25 + vec3<f32>(0.25, 0.85, 1.5) * exp(-e / 0.007) * 0.45;
    // Stars, in the squares of a cube round the eyes: many small, few large.
    let m = abs(rd);
    let far = max(m.x, max(m.y, m.z));
    var face = 0;
    var uv = rd.yz / rd.x;
    if (m.y >= far) { face = 1; uv = rd.xz / rd.y; } else if (m.z >= far) { face = 2; uv = rd.xy / rd.z; }
    if (rd[face] < 0.0) { face += 3; }
    for (var i = 0; i < 2; i++) {
        let n = 26.0 + 23.0 * f32(i);
        let q = uv * n;
        let c = vec2<i32>(floor(q));
        let k = c + vec2<i32>(face * 211, i * 97);
        let h = hash2(k);
        if (h > 0.72) {
            let o = (q - vec2<f32>(c) - 0.3 - 0.4 * vec2<f32>(hash2(k + 1013), hash2(k + 2027))) / n * far / (px * unit_px());
            let big = pow((h - 0.72) / 0.28, 18.0);
            let r = 0.62 + 1.25 * big;
            let bright = 0.12 + 1.5 * pow(hash2(k + 3041), 3.0) + 5.0 * big;
            let tint = mix(vec3<f32>(0.6, 0.8, 1.5), vec3<f32>(1.5, 0.9, 1.3), hash2(k + 4057));
            col += tint * bright * exp(-dot(o, o) / (r * r)) * smoothstep(0.0, 0.08, e) * (1.0 - 0.8 * lanes);
        }
    }
    return col;
}

// The light of the glowing blocks around, each as far as it reaches; the
// strongest one's shadow.
fn neon_lamps(s: Seen) -> vec3<f32> {
    let c = clamp(vec2<i32>(floor(s.p.xz / 16.0)), vec2<i32>(0), vec2<i32>(P.grid.x - 1, P.grid.y - 1));
    let cell = u32(c.y * P.grid.x + c.x) * 2u;
    let count = min(lights[cell + 1u], 96u);
    if (count == 0u || P.media.z <= 0.0) { return vec3<f32>(0.0); }
    let step = max(lights[cell + 1u] / 96u, 1u);
    // The three strongest here, brightest first, each with its shadow.
    var best = vec3<f32>(0.0);
    var tops: array<vec3<f32>, 3>;
    var ways: array<vec3<f32>, 3>;
    for (var i = 0u; i < count; i++) {
        let at = u32(P.grid.x * P.grid.y) * 2u + (lights[cell] + i * step) * 4u;
        let to = vec3<f32>(f32(lights[at]), f32(lights[at + 1u]), f32(lights[at + 2u])) + 0.5 - s.p;
        let d2 = dot(to, to);
        if (d2 > 400.0) { continue; }
        let glow = materials[lights[at + 3u] * 3u + 1u].x;
        let level = f32(glow >> 24u) / 15.0;
        let d = sqrt(d2);
        let fade = max(1.0 - d / (20.0 * level), 0.0);
        let k = level * fade * fade / (0.6 + 0.10 * d2) * max(dot(s.n, to / max(d, 1e-3)), select(0.0, 0.3, s.kind == LEAF));
        if (k <= best.z) { continue; }
        var j = 2;
        if (k > best.x) { j = 0; } else if (k > best.y) { j = 1; }
        for (var l = 2; l > j; l--) {
            best[l] = best[l - 1];
            tops[l] = tops[l - 1];
            ways[l] = ways[l - 1];
        }
        best[j] = k;
        tops[j] = unpack_rgb(glow) * k;
        ways[j] = to;
    }
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 3; j++) {
        if (best[j] < 0.004) { break; }
        let d = length(ways[j]);
        if (!trace(s.p + s.n * 0.02, ways[j] / max(d, 1e-3), max(d - 0.9, 0.0), SHADOW).found) { sum += tops[j]; }
    }
    return sum * P.media.z;
}

fn neon(s: Seen, L: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    if (s.kind == SKY) { return neon_sky(rd); }
    let u = unit_px();
    var col: vec3<f32>;
    let q = s.p.xz;
    if (s.kind == LAMP) {
        return s.glow * (1.2 + 5.0 * s.level) * clamp(s.detail, 0.6, 1.3) * max(P.media.z, 0.15);
    }
    if (s.window) {
        // Lamplight behind the panes, warmer or colder from house to house.
        let house = noise2(q / 7.0 + 40.0);
        return mix(vec3<f32>(2.4, 1.15, 0.30), vec3<f32>(2.2, 0.55, 1.1), smoothstep(0.60, 0.68, house)) * (0.75 + 0.5 * fract(s.p.y)) * clamp(P.media.z, 0.15, 1.6);
    }
    if (s.kind == WATER) {
        // Light in the water: veins over a blue glow, brightest at the shore.
        let level = max(log2(max(s.size * 9.0, 1e-4)), 0.0);
        let k = floor(level);
        let f = level - k;
        let drift = vec2<f32>(P.water.z * 0.06, 0.0);
        let web = mix(veins(q / (4.5 * exp2(k)) + drift, 0.07), veins(q / (9.0 * exp2(k)) + drift, 0.07), f);
        let shore = exp(-max(s.depth, 0.0) / 1.6);
        let broad = fbm2(q / 46.0 + 5.0, 3);
        col = mix(vec3<f32>(0.002, 0.012, 0.16), vec3<f32>(0.006, 0.13, 0.60), smoothstep(0.38, 0.7, broad));
        col += vec3<f32>(0.10, 0.85, 1.25) * web * (0.10 + 0.85 * smoothstep(0.42, 0.7, broad) + shore);
        col += vec3<f32>(0.35, 1.35, 1.6) * shore * 0.75;
        // The nebula's heart mirrored toward the eyes.
        let r = reflect(rd, vec3<f32>(0.0, 1.0, 0.0));
        let flat_s = normalize(P.sun.xz + 1e-5);
        let path = pow(max(dot(normalize(r), normalize(vec3<f32>(flat_s.x, 0.2, flat_s.y))), 0.0), 10.0);
        // (Broken up by the waves, in strokes across the way to it.)
        let along = vec2<f32>(-flat_s.y, flat_s.x);
        let w = q / (1.6 * exp2(k));
        let waves = noise2(vec2<f32>(dot(w, along) * 0.35, dot(w, flat_s) * 1.3) + drift) * 0.6 + 0.4 * noise2(vec2<f32>(dot(w, along) * 0.8, dot(w, flat_s) * 2.9) + 9.0);
        col += vec3<f32>(0.55, 0.85, 1.6) * path * (0.10 + 2.2 * smoothstep(0.50, 0.66, waves));
        col += neon_lamps(s) * 0.25;
    } else {
        let albedo = clamp(pow(s.base, vec3<f32>(2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
        var grey = clamp(pow(luminance(albedo), 0.55) * mix(1.0, s.detail, 1.0 - smoothstep(0.05, 0.12, s.size)), 0.0, 1.3);
        var n = s.n;
        if (s.kind == LAND) { grey = mix(grey, 0.62, 0.75 * smoothstep(0.08, 0.25, s.size)); }
        if (s.kind == LAND && s.g.known) {
            let wide = normalize(vec3<f32>(-s.g.wide.x, 1.0, -s.g.wide.y));
            n = normalize(mix(n, wide * 1.4, smoothstep(0.08, 0.35, s.size)));
        }
        let facing = max(dot(n, L), 0.0) * select(0.22, 1.0, s.lit);
        let sky_side = 0.5 + 0.5 * n.y;
        // Ultramarine, darker away from the light.
        let murk = 0.30 + 1.0 * smoothstep(0.30, 0.68, fbm2(q / vec2<f32>(33.0, 21.0) + 90.0, 4));
        let tone_ = grey * (0.06 + 0.22 * sky_side * sky_side + 0.85 * facing) * mix(murk, 1.0, 0.35 * f32(s.kind != LAND));
        col = vec3<f32>(0.012, 0.022, 0.50) * tone_ + vec3<f32>(0.02, 0.17, 0.85) * tone_ * tone_ * 0.9;
        // Magenta drifting over it in patches and wisps.
        let warp = vec2<f32>(noise2(q / 29.0), noise2(q / 29.0 + 50.0)) * 1.5;
        let drift = fbm2(q / 58.0 + warp, 4);
        let wisps = fbm2(q / vec2<f32>(15.0, 9.0) + warp * 2.0, 3);
        var rose = smoothstep(0.50, 0.68, drift) * (0.15 + 1.1 * smoothstep(0.40, 0.68, wisps));
        if (s.kind == LEAF) {
            // Woods glow more, some pink, some blue.
            let crown = noise2(q / 23.0 + 8.0);
            let hue = mix(vec3<f32>(0.03, 0.30, 1.05), vec3<f32>(0.95, 0.05, 0.75), smoothstep(0.46, 0.58, crown));
            col += hue * tone_ * (0.35 + 0.6 * max(s.n.y, 0.0));
            rose *= 0.4;
        } else if (s.kind == THING) {
            // What is built keeps some of its own colour.
            // Walls and roofs stand out of the night, violet, bluer above.
            col += (albedo * vec3<f32>(0.8, 0.45, 1.0)) * tone_ * 0.55;
            col += mix(vec3<f32>(0.16, 0.040, 0.42), vec3<f32>(0.030, 0.075, 0.46), smoothstep(0.2, 0.9, n.y)) * (0.12 + grey) * (0.45 + 0.55 * sky_side) * (0.75 + 0.5 * f32(abs(n.x) > 0.7));
            rose *= 0.35;
        }
        if (s.plant) {
            // Tips lit in drifts, the rest of the field dark.
            let drifts = smoothstep(0.46, 0.70, noise2(q / 13.0 + 20.0) * 0.65 + noise2(q / 4.0) * 0.35);
            col *= 0.35 + 1.1 * drifts;
            rose *= 0.25 + 0.75 * drifts;
        }
        col += vec3<f32>(0.85, 0.008, 0.42) * rose * (0.05 + 1.2 * tone_);
        col += vec3<f32>(0.02, 0.28, 1.0) * smoothstep(0.55, 0.75, fbm2(q / vec2<f32>(11.0, 17.0) - warp * 2.0 + 70.0, 3)) * tone_ * 0.7;
        // Contours of light running over the hills, in and out.
        if (s.kind == LAND && s.g.known && abs(s.p.y - s.g.h) < 7.0) {
            let where_ = smoothstep(0.45, 0.72, noise2(q / 61.0 + 3.0) * 0.7 + noise2(q / 19.0) * 0.3);
            let ring = contours(s, 74.0, 0.6, 4.0);
            col += mix(vec3<f32>(0.05, 0.75, 1.5), vec3<f32>(1.4, 0.10, 1.0), smoothstep(0.5, 0.62, drift)) * ring * (0.04 + 0.75 * where_);
        }
        col += neon_lamps(s) * (albedo * 0.9 + 0.12) * 2.6;
    }
    let away = 1.0 - exp(-pow(s.t / 1500.0, 1.3));
    return mix(col, neon_haze(rd) * 0.6, away * 0.8);
}

// ---- the passes over the image ------------------------------------------------

// A colour of up to 16 in ten bits a channel, finer in the dark.
fn pack_color(c: vec3<f32>) -> u32 {
    let v = vec3<u32>(round(pow(clamp(c / 16.0, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 3.0)) * 1023.0));
    return v.x | (v.y << 10u) | (v.z << 20u);
}

fn unpack_color(u: u32) -> vec3<f32> {
    let v = vec3<f32>(f32(u & 1023u), f32((u >> 10u) & 1023u), f32((u >> 20u) & 1023u)) / 1023.0;
    return v * v * v * 16.0;
}

// The window the ray went through on the last blocks before t1, -1 if
// none: the game's glass is all holes, and a drawn house needs its panes.
// Its side (an axis) in `axis`.
fn window_before(ro: vec3<f32>, rd: vec3<f32>, t1: f32, axis: ptr<function, i32>) -> f32 {
    let inv = 1.0 / select(rd, select(vec3<f32>(-1e-9), vec3<f32>(1e-9), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-9));
    var t = max(t1 - 14.0, 0.0);
    for (var i = 0; i < 48 && t < t1; i++) {
        let cell = vec3<i32>(floor(ro + rd * (t + 1e-3)));
        let mat = material_at(cell);
        if (mat != 0u && (materials[mat * 3u + 2u].z & 32u) != 0u) {
            // A pane is as thin as its model's box.
            var lo = vec3<f32>(cell);
            var hi = lo + 1.0;
            if (class_of(materials[mat * 3u]) == CLASS_SHAPED) {
                let b = materials[mat * 3u + 1u].w;
                hi = lo + vec3<f32>(f32((b >> 15u) & 31u), f32((b >> 20u) & 31u), f32((b >> 25u) & 31u)) / 16.0;
                lo += vec3<f32>(f32(b & 31u), f32((b >> 5u) & 31u), f32((b >> 10u) & 31u)) / 16.0;
            }
            let ta = min((lo - ro) * inv, (hi - ro) * inv);
            let tb = max((lo - ro) * inv, (hi - ro) * inv);
            let near = max(max(ta.x, ta.y), ta.z);
            if (near < min(min(tb.x, tb.y), tb.z) && near < t1 && near > 0.0) {
                *axis = select(select(2, 1, ta.y >= ta.z), 0, ta.x >= max(ta.y, ta.z));
                return near;
            }
        }
        let bound = select(vec3<f32>(cell), vec3<f32>(cell) + 1.0, rd > vec3<f32>(0.0));
        let next = (bound - ro) * inv;
        t = max(min(min(next.x, next.y), next.z), t + 1e-3);
    }
    return -1.0;
}

@compute @workgroup_size(8, 8)
fn look_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = vec2<u32>(gid.x, gid.y + u32(P.lens.w));
    if (id.x >= P.size.x || id.y >= P.size.y) { return; }
    let px = vec2<f32>(id) + sample_at();
    let ro = P.eye.xyz;
    let rd = normalize(eye_ray(px));
    LOD_U = fract(0.5 + f32(P.size.w) * 0.6180340);
    SHARP = true;
    let L = key_light();
    let hit = trace(ro, rd, 1e30, SEE);
    var s: Seen;
    s.kind = SKY;
    s.t = 1e6;
    if (hit.found) {
        s = see(hit, ro, rd);
        if (s.kind == THING && s.size < 0.5) {
            var axis = 0;
            let own = (materials[hit.mat * 3u + 2u].z & 32u) != 0u;
            let t = window_before(ro, rd, s.t + select(0.0, 1e-3, own), &axis);
            if (t > 0.0) {
                s.t = t;
                s.p = ro + rd * t;
                s.size = t * P.up.w;
                s.n = select(vec3<f32>(0.0), -sign(rd), vec3<i32>(0, 1, 2) == vec3<i32>(axis));
            }
            s.window = own || t > 0.0;
        }
        s.g = ground_at(s.p.xz);
        if (s.kind == LAND) {
            s.step = abs(s.p.y - s.g.h);
            // Where the ray meets the smoothed ground, not the step of the
            // block: contours and patches run over the blocks' edges.
            for (var i = 0; i < 2 && s.g.known; i++) {
                let q = ro + rd * s.t + rd * s.slide;
                let to = (s.g.h - q.y) / min(rd.y - dot(s.g.slope, rd.xz), -0.12);
                let slide = clamp(s.slide + to, -5.0, 5.0);
                let g = ground_at((ro + rd * (s.t + slide)).xz);
                if (!g.known) { break; }
                s.slide = slide;
                s.g = g;
            }
        }
    } else if (P.lens.y > 0.5 && rd.y < -1e-4 && P.media.y < ro.y) {
        // The sea around the map.
        s.kind = WATER;
        s.t = (P.media.y - ro.y) / rd.y;
        s.p = ro + rd * s.t;
        s.n = vec3<f32>(0.0, 1.0, 0.0);
        s.size = s.t * P.up.w;
        s.lit = true;
        s.depth = 30.0;
    }
    if (s.kind != SKY) {
        var n = s.n;
        if (s.kind == LAND && s.g.known) {
            n = normalize(mix(n, normalize(vec3<f32>(-s.g.slope.x, 1.0, -s.g.slope.y)), 0.999));
            if (dot(n, rd) > -0.02) { n = normalize(n - rd * (dot(n, rd) + 0.02)); }
        }
        spread(&s, n, px);
        if (s.kind == WATER && hit.found) {
            s.depth = select(8.0, s.p.y - s.g.h, s.g.known);
        }
        if (hit.found) {
            // Farther off, hills and trees no longer shade themselves block by
            // block: a speckle there.
            let past = select(0.0, 2.5 * smoothstep(0.05, 0.16, s.size), s.kind == LAND || s.kind == LEAF);
            s.lit = dot(s.n, L) > 0.0 && !trace(s.p + s.n * max(EPS, s.t * 2e-5) + L * past, L, 1e30, SHADOW).found;
            // (What faces away is dark by its side, not a shadow's.)
            if (dot(s.n, L) <= 0.0) { s.lit = STYLED || K.style == COMIC || (s.kind == LAND && s.size > 0.1); }
        }
    }
    var col: vec3<f32>;
    if (STYLED) { col = picture(s, L, rd, px); } else if (K.style == COMIC) { col = comic(s, L, rd); } else { col = neon(s, L, rd); }
    let i = (id.y * P.size.x + id.x) * 2u + 1u;
    let o = pack4x8snorm(vec4<f32>(oct_encode(select(s.n, vec3<f32>(0.0, 1.0, 0.0), s.kind == SKY)), 0.0, 0.0)) & 0xffffu;
    accum[i] = tagged(vec4<u32>(pack_color(col), bitcast<u32>(s.t), o | (s.kind << 16u), u32(s.plant)));
}

fn oct_open(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        n = vec3<f32>((1.0 - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0)), n.z);
    }
    return normalize(n);
}

// The lines at a pixel: x where what is seen lies apart (an outline), y
// where it bends or becomes something else.
fn lines(id: vec2<i32>, me: vec4<u32>, px: vec2<f32>) -> vec2<f32> {
    let u = unit_px();
    let t = bitcast<f32>(me.y);
    let kind = me.z >> 16u;
    let n = oct_open(unpack4x8snorm(me.z & 0xffffu).xy);
    let ray = normalize(eye_ray(px));
    let size = t * P.up.w;
    let p = P.eye.xyz + ray * min(t, 1e5);
    // As a pen's: wider and narrower along the way, thinner far off; the
    // part of a pixel over shared out between the samples.
    let sway = select(noise2(p.xz / max(size * 90.0, 0.5) + p.y * 0.07), 0.5, kind == SKY);
    let share = fract(f32(P.size.w) * 0.6180340 + 0.5);
    let wide = LINE * (0.85 + 1.15 * sway) * mix(1.0, 0.55, smoothstep(0.12, 0.5, size) * f32(kind != SKY)) * u;
    let r_out = max(floor(wide + share), 1.0);
    let r_in = max(floor(0.75 * u + share), 1.0);
    var dirs = array<vec2<f32>, 8>(vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0), vec2<f32>(0.71, 0.71), vec2<f32>(-0.71, 0.71), vec2<f32>(0.71, -0.71), vec2<f32>(-0.71, -0.71));
    var out = 0.0;
    var bend = 0.0;
    let most = vec2<i32>(P.size.xy) - 1;
    for (var i = 0; i < 8; i++) {
        for (var ring = 0; ring < 2; ring++) {
            if (ring == 1 && i >= 4) { continue; }
            let o = vec2<i32>(round(dirs[i] * select(r_out, r_in, ring == 1)));
            let c = clamp(id + o, vec2<i32>(0), most);
            let g = accum[(u32(c.y) * P.size.x + u32(c.x)) * 2u + 1u];
            let k2 = g.z >> 16u;
            let t2 = bitcast<f32>(g.y);
            if (kind == SKY && k2 == SKY) { continue; }
            if (kind == SKY || k2 == SKY) {
                // Against the sky; what is far has a thinner one.
                if (ring == 0) { out = max(out, 1.0); }
                continue;
            }
            let n2 = oct_open(unpack4x8snorm(g.z & 0xffffu).xy);
            let p2 = P.eye.xyz + normalize(eye_ray(px + vec2<f32>(c - id))) * t2;
            let d = p2 - p;
            // How far apart the two surfaces are, not along either.
            let gap = min(abs(dot(n, d)), abs(dot(n2, d)));
            let near = min(size, t2 * P.up.w);
            let leaves = kind == LEAF && k2 == LEAF;
            // (Hills far off are not outlined step by step.)
            let steps = f32(kind == LAND && k2 == LAND) * smoothstep(0.06, 0.14, near);
            let least = select(0.35, 2.6, leaves) + near * select(5.0, 9.0, leaves) + steps * (1.3 + near * 8.0);
            if (ring == 0) {
                // (Between two trees, only as long as each is some size.)
                let small = select(fall(0.7, 1.6, near * 0.6), fall(0.10, 0.42, near) * 0.9, leaves);
                out = max(out, smoothstep(least, least * 1.6, gap) * small);
            } else if (!leaves) {
                bend = max(bend, fall(0.6, 0.9, dot(n, n2)) * fall(0.03, 0.075, near));
                let other = (kind == WATER) != (k2 == WATER);
                bend = max(bend, select(0.0, 0.9 * fall(0.8, 1.6, near), other));
                bend = max(bend, select(0.0, fall(0.06, 0.12, near), kind != k2));
            }
        }
    }
    return vec2<f32>(out * min(wide * 1.25, 1.0), bend * min(0.95 * u, 1.0));
}

@compute @workgroup_size(8, 8)
fn ink_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = vec2<u32>(gid.x, gid.y + u32(P.lens.w));
    if (id.x >= P.size.x || id.y >= P.size.y) { return; }
    let i = (id.y * P.size.x + id.x) * 2u;
    let me = accum[i + 1u];
    let px = vec2<f32>(id) + sample_at();
    var l = vec2<f32>(0.0);
    if (lined()) { l = lines(vec2<i32>(id), me, px); }
    var col = unpack_color(me.x);
    let t = bitcast<f32>(me.y);
    if (STYLED) {
        col = drawn_over(col, vec2<i32>(id), me, px, l, t);
    } else if (K.style == COMIC) {
        col = mix(col, INK, max(l.x, l.y * 0.85));
    } else {
        // Edges of light, cyan to white, dimmer with distance.
        let far = exp(-min(t, 1e5) / 700.0);
        let hue = mix(vec3<f32>(0.10, 0.75, 1.5), vec3<f32>(0.95, 0.25, 1.4), smoothstep(0.45, 0.62, noise2((P.eye.xyz + eye_ray(px) * min(t, 1e5)).xz / 70.0)));
        if ((me.z >> 16u) != SKY && (me.z >> 16u) != LAMP) {
            // Woods glow at their tops against what is behind, no more.
            // (The meadow's plants, near, less still.)
            let soft = select(1.0, mix(0.16, 0.45, smoothstep(0.03, 0.055, t * P.up.w)), (me.z >> 16u) == LEAF);
            // Thinner far off, trees' the most: a wood is not a net.
            let size = t * P.up.w;
            let wood = select(1.0, mix(1.0, 0.22, smoothstep(0.07, 0.24, size)), (me.z >> 16u) == LEAF);
            let field = select(1.0, 0.45, (me.w & 1u) != 0u);
            col += hue * (l.x * (0.12 + 0.75 * far) * soft * wood * field + l.y * 0.17 * far);
        }
    }
    var sum = vec4<f32>(col, 1.0);
    if (P.size.w != 0u) {
        var before = bitcast<vec4<f32>>(accum[i]);
        let cap = f32(P.history.x);
        if (cap > 0.0 && before.w >= cap) { before *= (cap - 1.0) / before.w; }
        sum += before;
    }
    accum[i] = bitcast<vec4<u32>>(sum);
}

// ---- glow and the image shown -----------------------------------------------

fn added(q: vec2<i32>) -> vec3<f32> {
    let c = clamp(q, vec2<i32>(0), vec2<i32>(P.size.xy) - 1);
    let a = bitcast<vec4<f32>>(accum[(u32(c.y) * P.size.x + u32(c.x)) * 2u]);
    return a.rgb / max(a.w, 1.0);
}

// What is brighter than plain colours, at some 270 rows whatever the size.
@compute @workgroup_size(8, 8)
fn bright_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(glow_out);
    if (any(id.xy >= size)) { return; }
    let lo = vec2<i32>(id.xy * P.size.xy / size);
    let hi = max(vec2<i32>((id.xy + 1u) * P.size.xy / size), lo + 1);
    var sum = vec3<f32>(0.0);
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            let c = added(vec2<i32>(x, y));
            let b = max(c.r, max(c.g, c.b));
            sum += c * smoothstep(0.45, 1.6, b);
        }
    }
    let n = (hi - lo).x * (hi - lo).y;
    textureStore(glow_out, vec2<i32>(id.xy), vec4<f32>(sum / f32(n), 1.0));
}

@compute @workgroup_size(8, 8)
fn half_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(glow_out);
    if (any(id.xy >= size)) { return; }
    let whole = textureDimensions(glow_a);
    var sum = vec3<f32>(0.0);
    for (var y = 0u; y < 4u; y++) {
        for (var x = 0u; x < 4u; x++) {
            sum += textureLoad(glow_a, vec2<i32>(min(id.xy * 4u + vec2<u32>(x, y), whole - 1u)), 0).rgb;
        }
    }
    textureStore(glow_out, vec2<i32>(id.xy), vec4<f32>(sum / 16.0, 1.0));
}

fn blurred(id: vec2<u32>, dir: vec2<i32>) {
    let size = vec2<i32>(textureDimensions(glow_out));
    if (any(vec2<i32>(id) >= size)) { return; }
    var sum = vec3<f32>(0.0);
    var w = 0.0;
    for (var k = -9; k <= 9; k++) {
        let g = exp(-f32(k * k) / 24.0);
        sum += textureLoad(glow_a, clamp(vec2<i32>(id) + dir * k, vec2<i32>(0), size - 1), 0).rgb * g;
        w += g;
    }
    textureStore(glow_out, vec2<i32>(id), vec4<f32>(sum / w, 1.0));
}

@compute @workgroup_size(8, 8)
fn blur_x(@builtin(global_invocation_id) id: vec3<u32>) {
    blurred(id.xy, vec2<i32>(1, 0));
}

@compute @workgroup_size(8, 8)
fn blur_y(@builtin(global_invocation_id) id: vec3<u32>) {
    blurred(id.xy, vec2<i32>(0, 1));
}

@compute @workgroup_size(8, 8)
fn show_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= P.size.x || id.y >= P.size.y) { return; }
    var c = added(vec2<i32>(id.xy));
    if (STYLED) {
        c = finished(c, vec2<f32>(id.xy) + 0.5);
    } else if (K.style != COMIC) {
        let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(P.size.xy);
        c += textureSampleLevel(glow_a, lut_sampler, uv, 0.0).rgb * 0.40;
        c += textureSampleLevel(glow_b, lut_sampler, uv, 0.0).rgb * 0.38;
        // Bright light runs to white by its channels; plain colours stay.
        // (A film's curve: the deep blues stay deep.)
        c = pow(srgb_encode(1.0 - exp(-c * 1.3)), vec3<f32>(1.35));
    }
    textureStore(out_image, vec2<i32>(id.xy), vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
