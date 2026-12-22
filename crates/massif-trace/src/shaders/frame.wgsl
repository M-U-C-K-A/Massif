// What a frame of the engine shares with the ones around it.

struct Frame {
    // The camera of the frame before, as Params has this one's.
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // Where in their pixels the samples of this frame and of the last lie.
    jitter: vec4<f32>,
    // The samples' image, and the one shown.
    size: vec4<u32>,
    // Frames since the start, frames the view has stood still, the most
    // frames a history counts, whether histories stand (1).
    counts: vec4<u32>,
    // Bounces at most, the filter's passes, clamp the live light (1), one
    // indirect ray for this many pixels a side.
    options: vec4<u32>,
    // The points of the frame: two pairs in each, the same for every
    // pixel, turned there by blue noise.
    points: array<vec4<f32>, 16>,
}

@group(1) @binding(0) var<uniform> F: Frame;
@group(1) @binding(1) var<storage, read> blue: array<f32>;

// The first row of the band this job draws.
@group(2) @binding(0) var<uniform> BAND: vec4<u32>;

fn placed(gid: vec3<u32>) -> vec2<u32> {
    return vec2<u32>(gid.x, gid.y + BAND.x);
}

const NOISE: u32 = 64u;

var<private> PX: vec2<u32>;
var<private> SEED: u32;

fn start(px: vec2<u32>) {
    PX = px;
    SEED = pcg(px.x * 1973u + pcg(px.y * 9277u + pcg(F.counts.x)));
}

fn blue_at(px: vec2<u32>, k: u32) -> f32 {
    // Each number its own shift of the tile, far from the others'.
    let s = vec2<u32>(k * 48u + (k >> 2u) * 5u, k * 36u + (k >> 3u) * 11u);
    let q = (px + s) % NOISE;
    return blue[q.y * NOISE + q.x];
}

fn chance() -> f32 {
    SEED = pcg(SEED);
    return f32(SEED >> 8u) / 16777216.0;
}

// The k-th pair of random numbers of the pixel this frame: a point of a
// scrambled Sobol sequence over the frames, moved by blue noise.
fn pair(k: u32) -> vec2<f32> {
    if (k >= 32u) {
        return vec2<f32>(chance(), chance());
    }
    let two = F.points[k >> 1u];
    let p = select(two.xy, two.zw, (k & 1u) == 1u);
    return fract(p + vec2<f32>(blue_at(PX, 2u * k), blue_at(PX, 2u * k + 1u)));
}

// A sample's place in the image, from 0 to 1, and its ray (not of length
// one: a step along it is a step in depth).
fn ray_of(px: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let ndc = px / size * 2.0 - 1.0;
    return P.forward.xyz + P.right.xyz * (ndc.x * P.eye.w * P.right.w) - P.up.xyz * (ndc.y * P.eye.w);
}

fn ray_before(px: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let ndc = px / size * 2.0 - 1.0;
    return F.forward.xyz + F.right.xyz * (ndc.x * F.eye.w * F.right.w) - F.up.xyz * (ndc.y * F.eye.w);
}

// Where a point of the scene was in the image before, and its depth.
fn place_before(x: vec3<f32>, size: vec2<f32>) -> vec3<f32> {
    let d = x - F.eye.xyz;
    let z = dot(d, F.forward.xyz);
    let ndc = vec2<f32>(dot(d, F.right.xyz) / (F.eye.w * F.right.w), -dot(d, F.up.xyz) / F.eye.w) / max(z, 1e-6);
    return vec3<f32>((ndc * 0.5 + 0.5) * size, z);
}

// What a sample met first: its depth (0: the sky), its normal, its colour,
// its shine.
struct Seen {
    z: f32,
    n: vec3<f32>,
    albedo: vec3<f32>,
    rough: f32,
    metal: f32,
    glow: f32,
    leaf: bool,
    water: bool,
}

// A quarter: the second highest bit of the sample's last number, as leaves
// have the highest.
const WATER_MARK: f32 = 64.0 / 255.0;

fn is_water(g: vec4<u32>) -> bool {
    return (g.w >> 30u) == 1u;
}

fn pack_seen(z: f32, s: Surface) -> vec4<u32> {
    let a = vec3<u32>(round(sqrt(clamp(s.albedo, vec3<f32>(0.0), vec3<f32>(1.0))) * vec3<f32>(2047.0, 2047.0, 1023.0)));
    let most = max(s.albedo.r, max(s.albedo.g, s.albedo.b)) * 8.0 * GLOW * P.media.z;
    let glow = select(0.0, max(s.emission.r, max(s.emission.g, s.emission.b)) / max(most, 1e-9), s.glows);
    let w = pack4x8unorm(vec4<f32>(s.rough, s.metal, glow, select(select(0.0, WATER_MARK, s.water), 1.0, s.leaf)));
    return vec4<u32>(bitcast<u32>(z), pack2x16snorm(oct_encode(s.n)), a.x | (a.y << 11u) | (a.z << 22u), w);
}

fn unpack_seen(g: vec4<u32>) -> Seen {
    var s: Seen;
    s.z = bitcast<f32>(g.x);
    s.n = oct_decode(unpack2x16snorm(g.y));
    let a = vec3<f32>(f32(g.z & 2047u) / 2047.0, f32((g.z >> 11u) & 2047u) / 2047.0, f32(g.z >> 22u) / 1023.0);
    s.albedo = a * a;
    let w = unpack4x8unorm(g.w);
    s.rough = w.x;
    s.metal = w.y;
    s.glow = w.z;
    s.leaf = w.w > 0.5;
    s.water = is_water(g);
    return s;
}

// What the light is divided by to be smoothed apart from the textures.
fn plain_colour(albedo: vec3<f32>, metal: f32) -> vec3<f32> {
    return max(albedo + 0.04 * (1.0 - metal), vec3<f32>(0.02));
}

// The plane of the surface at a pixel, to weigh the others' depth by.
struct Plane {
    n: vec3<f32>,
    x: vec3<f32>,
    leaf: bool,
    water: bool,
    foot: f32,
}

fn plane_at(px: vec2<i32>, g: vec4<u32>, size: vec2<f32>) -> Plane {
    var p: Plane;
    let z = bitcast<f32>(g.x);
    p.n = oct_decode(unpack2x16snorm(g.y));
    p.x = ray_of(vec2<f32>(px) + F.jitter.xy, size) * z;
    p.leaf = (g.w >> 31u) == 1u;
    p.water = is_water(g);
    p.foot = z * P.eye.w * 2.0 / size.y;
    return p;
}

fn same(p: Plane, q: vec2<i32>, g: vec4<u32>, step: f32) -> f32 {
    if (g.x == 0u) {
        return 0.0;
    }
    let x = ray_of(vec2<f32>(q) + F.jitter.xy, vec2<f32>(F.size.xy)) * bitcast<f32>(g.x);
    let leaf = (g.w >> 31u) == 1u;
    if (p.leaf != leaf || p.water != is_water(g)) {
        return 0.0;
    }
    if (leaf) {
        // Leaves face every way: near ones count, however they face.
        let d = distance(x, p.x) / (0.5 + 4.0 * p.foot * step);
        return exp(-d * d);
    }
    let n = oct_decode(unpack2x16snorm(g.y));
    let c = max(dot(n, p.n), 0.0);
    // A step of one block apart counts far off, where it is a pixel.
    let away = abs(dot(p.n, x - p.x)) / (0.03 + 1.5 * p.foot * step);
    return pow(c, 32.0) * exp(-away);
}
