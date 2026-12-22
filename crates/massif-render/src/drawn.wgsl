// What the drawn styles Old Map, Paper Cut and Ukiyo-e share. Each is a file
// of its own after this one, look.wgsl before them, with what look.wgsl calls:
// `picture`, the colour of what a pixel sees; `drawn_over`, its lines and
// shadows from the pixels around it; `finished`, the whole image's own last
// touch; `lined`, whether `drawn_over` asks for the lines of `lines`; and
// LINE, how wide those are.

const STYLED: bool = true;

// A noise fixed to the world (or to the sky's directions), its grains some
// `wide` pixels whatever the distance; `size`: blocks a pixel.
fn grain_at(p: vec3<f32>, size: f32, wide: f32) -> f32 {
    let level = log2(max(size * wide, 1e-6));
    let k = floor(level);
    let a = exp2(k);
    return mix(value_noise(p / a), value_noise(p / (a * 2.0) + 7.3), level - k);
}

fn grain_of(s: Seen, rd: vec3<f32>, wide: f32) -> f32 {
    if (s.kind == SKY) { return grain_at(rd * 512.0, 512.0 * P.up.w, wide); }
    return grain_at(s.p, s.size, wide);
}

fn is_ground(s: Seen) -> bool {
    return s.kind == LAND && s.g.known && abs(s.p.y - s.g.h) < 7.0;
}

fn lie_of(s: Seen) -> vec3<f32> {
    return normalize(vec3<f32>(-s.g.wide.x, 1.0, -s.g.wide.y));
}

// Which of the usual kinds of colour a block's is (see `comic_inks`).
fn kind_of(c: vec3<f32>) -> i32 {
    var keys = array<u32, 14>(0x6f9a4a, 0xdbd3a0, 0x866043, 0x7d7d7d, 0x464649, 0xf4f8f8, 0xa8885a, 0x4a3018, 0xb0552f, 0x3a4aa0, 0x9a40a0, 0xf2c93a, 0x4a6a38, 0x9ea4b4);
    var best = 1e9;
    var k = 0;
    for (var i = 0; i < 14; i++) {
        let d = unlike(c, keys[i]);
        if (d < best) { best = d; k = i; }
    }
    return k;
}

fn low_sun() -> f32 {
    return fall(0.25, 0.5, P.sun.y);
}

// What the next pass must know of this pixel: which stand of trees it is of.
var<private> TAG: u32 = 0u;

// A direction from another on the image's own plane, so that what is drawn
// about it is round and level wherever it is seen; far out of it, behind.
fn flat_from(rd: vec3<f32>, c: vec3<f32>) -> vec2<f32> {
    let z = dot(c, P.forward.xyz);
    if (z < 0.05) { return vec2<f32>(99.0); }
    let a = rd / dot(rd, P.forward.xyz);
    let b = c / z;
    return vec2<f32>(dot(a - b, P.right.xyz), dot(a - b, P.up.xyz));
}

fn heading(a: f32, e: f32) -> vec3<f32> {
    return vec3<f32>(sin(a) * cos(e), sin(e), -cos(a) * cos(e));
}

// The stand of trees a place is in, some `w` blocks wide: its middle, and its
// number.
fn stand(xz: vec2<f32>, w: f32) -> vec3<f32> {
    let c = floor(xz / w);
    var best = 1e9;
    var out = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let k = c + vec2<f32>(f32(x), f32(y));
            let id = vec2<i32>(k);
            let m = (k + 0.5 + 0.8 * (vec2<f32>(hash2(id + 211), hash2(id + 97)) - 0.5)) * w;
            let d = distance(m, xz);
            if (d < best) { best = d; out = vec3<f32>(m, floor(hash2(id + 7) * 65535.0) + 1.0); }
        }
    }
    return out;
}

// Ground, or what lies on it like a sheet of snow, seen from some way off.
fn laid(s: Seen) -> bool {
    return is_ground(s) || (s.g.known && (s.plant || (s.kind == THING && s.size > 0.40 && abs(s.p.y - s.g.h) < 2.5)));
}

fn cell_at(q: vec2<i32>) -> vec4<u32> {
    let c = clamp(q, vec2<i32>(0), vec2<i32>(P.size.xy) - 1);
    return accum[(u32(c.y) * P.size.x + u32(c.x)) * 2u + 1u];
}

// A trunk's end in its own crown is of the crown: the crown's cell.
fn in_crown(id: vec2<i32>, me: vec4<u32>, t: f32) -> vec4<u32> {
    if ((me.z >> 16u) != THING || t * P.up.w < 0.06) { return me; }
    let r = clamp(2.4 / (t * P.up.w), 2.0, 24.0) * unit_px();
    var way = array<vec2<f32>, 6>(vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0), vec2<f32>(0.7, 0.7), vec2<f32>(-0.7, 0.7));
    var n = 0;
    var found = me;
    for (var i = 0; i < 6; i++) {
        let g = cell_at(id + vec2<i32>(round(way[i] * r)));
        if ((g.z >> 16u) == LEAF && abs(bitcast<f32>(g.y) - t) < 16.0) { n++; found = g; }
    }
    if (n >= 2) { return found; }
    return me;
}

// Whether what is here ends, before something farther by `least` or, among
// trees, before another stand. `r`: pixels.
fn ends(id: vec2<i32>, me: vec4<u32>, t: f32, r: f32, least: f32) -> f32 {
    let kind = me.z >> 16u;
    var way = array<vec2<f32>, 8>(vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0), vec2<f32>(0.7, 0.7), vec2<f32>(-0.7, 0.7), vec2<f32>(0.7, -0.7), vec2<f32>(-0.7, -0.7));
    var out = 0.0;
    for (var i = 0; i < 8; i++) {
        let g = cell_at(id + vec2<i32>(round(way[i] * r)));
        let k2 = g.z >> 16u;
        let t2 = bitcast<f32>(g.y);
        if (k2 == SKY) { out = 1.0; continue; }
        if (kind == LEAF && k2 == THING) { continue; }
        if (kind == LEAF && k2 == LEAF && (g.w >> 1u) == (me.w >> 1u)) { continue; }
        out = max(out, smoothstep(least, least * 1.6, t2 - t));
    }
    return out;
}

// Drawn trees over a wood, one to a cell of the ground, each a shape of its
// own on the image, the nearer before the farther.
struct Tree {
    // Across and up, in trees' heights, from its foot.
    o: vec2<f32>,
    // To its edge, pixels, and to the edge of the nearest one in front of it.
    d: f32,
    front: f32,
    id: f32,
    far: f32,
    high: f32,
};

fn tree_edge(o: vec2<f32>, pointed: bool) -> f32 {
    if (pointed) {
        let v = clamp(1.0 - (o.y - 0.10) / 0.90, 0.0, 1.0);
        return min((0.27 * pow(v, 0.85) - abs(o.x)) * 0.92, o.y - 0.10);
    }
    let q = vec2<f32>(o.x, o.y - 0.60);
    let a = atan2(q.x, q.y);
    return 0.36 + 0.022 * cos(a * 7.0) - length(q * vec2<f32>(1.0, 1.05));
}

// One of them, from this pixel: across, up, height in pixels, how far.
fn tree_of(k: vec2<f32>, px: vec2<f32>, w: f32, tall: f32) -> vec4<f32> {
    let id = vec2<i32>(k);
    let m = (k + 0.5 + 0.7 * (vec2<f32>(hash2(id + 211), hash2(id + 97)) - 0.5)) * w;
    let g = ground_at(m);
    let at3 = vec3<f32>(m.x, g.h, m.y);
    let far = dot(at3 - P.eye.xyz, P.forward.xyz);
    if (!g.known || far < 1.0) { return vec4<f32>(9.0, 9.0, 1.0, 1e9); }
    let high = tall * (0.8 + 0.5 * hash2(id + 5)) / (far * pixel_wide());
    let o = (px - seen_at(at3)) / high;
    return vec4<f32>(o.x, -o.y, high, far);
}

fn tree_at(s: Seen, px: vec2<f32>, w: f32, tall: f32, pointed: bool, slip: vec2<f32>) -> Tree {
    let c = floor(s.p.xz / w);
    var out = Tree(vec2<f32>(0.0), -99.0, -99.0, 0.0, 1e9, 1.0);
    for (var i = 0; i < 25; i++) {
        let k = c + vec2<f32>(f32(i % 5) - 2.0, f32(i / 5) - 2.0);
        let r = tree_of(k, px, w, tall);
        let d = tree_edge(r.xy, pointed) * r.z;
        if (d > 0.0 && r.w < out.far) { out = Tree(r.xy, d, -99.0, floor(hash2(vec2<i32>(k) + 7) * 65535.0), r.w, r.z); }
    }
    if (slip.y != 0.0) {
        for (var i = 0; i < 25; i++) {
            let k = c + vec2<f32>(f32(i % 5) - 2.0, f32(i / 5) - 2.0);
            let r = tree_of(k, px, w, tall);
            if (r.w < out.far) { out.front = max(out.front, tree_edge(r.xy - vec2<f32>(slip.x, -slip.y) / r.z, pointed) * r.z); }
        }
    }
    if (out.d <= 0.0) { out.far = s.t; }
    return out;
}

// Where on the image a place is.
fn seen_at(p: vec3<f32>) -> vec2<f32> {
    let d = p - P.eye.xyz;
    let z = max(dot(d, P.forward.xyz), 1e-3);
    let ndc = vec2<f32>(dot(d, P.right.xyz) / (z * P.eye.w * P.right.w), -dot(d, P.up.xyz) / (z * P.eye.w));
    return (ndc + 1.0) * 0.5 * vec2<f32>(P.size.xy);
}

fn is_pointed(s: Seen) -> bool { return s.base.b > s.base.g * 0.45; }
fn is_roof(k: i32) -> bool { return k == 4 || k == 9 || k == 6 || k == 1 || k == 11 || k == 8; }

fn meets(o: vec3<f32>, d: vec3<f32>, most: f32) -> bool {
    // (Never along an axis: the walk through the blocks loses itself there.)
    let h = trace(o, normalize(d + vec3<f32>(0.0031, 0.0023, 0.0017)), most, SEE);
    return h.found && h.t < most;
}

// Whether an upright face of colour `k` is a wall's, not a step of a roof: a
// roof goes back above and comes forward below. Stone, by either; the rest
// only where it is plain, as gables are of what roofs are of.
fn sheer(s: Seen, k: i32) -> bool {
    if (s.kind != THING || abs(s.n.y) > 0.5 || s.size > 0.5) { return false; }
    let o = s.p + s.n * 0.6;
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let stone = k == 4 || k == 9;
    let one = meets(o + up * 1.3, -s.n, 0.75);
    if (one && !stone && meets(o + up * 2.3, -s.n, 0.75)) { return true; }
    if (meets(s.p + s.n * 0.3, -up, 2.6)) { return stone && one && meets(o + up * 2.3, -s.n, 0.75); }
    if (stone) { return one || meets(o + up * 2.3, -s.n, 0.75) || meets(o - up * 1.3, -s.n, 0.75) || meets(o - up * 2.3, -s.n, 0.75); }
    let d = normalize(-s.n + vec3<f32>(0.0031, 0.0023, 0.0017));
    let h = trace(o - up * 2.3, d, 0.75, SEE);
    return h.found && h.t < 0.75 && kind_of(see(h, o - up * 2.3, d).base) == k;
}

// Which kind of colour what is built has: a wall of slate is a wall of stone.
fn built_kind(s: Seen) -> i32 {
    let k = kind_of(s.base);
    if (!is_roof(k) || !sheer(s, k)) { return k; }
    if (k == 4 || k == 9) { return 3; }
    return select(13, 2, k == 8);
}

// What the next pass takes this pixel to be instead: ground, this far off.
var<private> OVER_T: f32 = 0.0;

// What the next pass is told of a pixel (see `look_main`), with both.
fn tagged(cell: vec4<u32>) -> vec4<u32> {
    var out = cell;
    out.w |= TAG << 1u;
    if (OVER_T > 0.0) {
        out.y = bitcast<u32>(OVER_T);
        out.z = (pack4x8snorm(vec4<f32>(oct_encode(vec3<f32>(0.0, 1.0, 0.0)), 0.0, 0.0)) & 0xffffu) | (LAND << 16u);
    }
    return out;
}

// The crop a near pixel is of, its plants or the tilled ground between them:
// its colour (w: 0 when it is of none).
fn crop_of(s: Seen) -> vec4<f32> {
    if (s.size > 0.14) { return vec4<f32>(0.0); }
    if (s.plant) {
        let d = vec3<f32>(0.001, -1.0, 0.001);
        let h = trace(s.p, d, 1.6, SEE);
        if (!h.found || h.t > 1.6) { return vec4<f32>(0.0); }
        let k = kind_of(see(h, s.p, d).base);
        return vec4<f32>(s.base, f32(k == 2 || k == 7));
    }
    let k = kind_of(s.base);
    if (s.kind != LAND || !(k == 2 || k == 7)) { return vec4<f32>(0.0); }
    for (var i = 0; i < 3; i++) {
        let a = f32(i) * 2.1 + 0.4;
        let d = normalize(vec3<f32>(cos(a), 0.55, sin(a)));
        let o = s.p + vec3<f32>(0.0, 0.05, 0.0);
        let h = trace(o, d, 1.3, SEE);
        if (!h.found || h.t > 1.3) { continue; }
        let q = see(h, o, d);
        if (q.plant) { return vec4<f32>(q.base, 1.0); }
    }
    return vec4<f32>(0.0);
}

// The outline of the trees, rounded off: which cell a pixel is of once their
// blocks' corners are, and how far it is from that outline, pixels.
struct Rim {
    cell: vec4<u32>,
    d: f32,
};

fn rounded(id: vec2<i32>, me: vec4<u32>) -> Rim {
    let u = unit_px();
    var near = 1e9;
    let tree = (me.z >> 16u) == LEAF && (me.w & 1u) == 0u;
    if (tree) { near = bitcast<f32>(me.y); }
    for (var i = 0; i < 16; i++) {
        let a = f32(i) * 2.399963;
        let g = cell_at(id + vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * sqrt((f32(i) + 0.5) / 16.0) * 12.0 * u)));
        if ((g.z >> 16u) == LEAF && (g.w & 1u) == 0u) { near = min(near, bitcast<f32>(g.y)); }
    }
    if (near > 1e8 || near * P.up.w > 0.55) { return Rim(me, 99.0); }
    let R = clamp(1.25 / (near * P.up.w), 1.6, 12.0) * u;
    var front = 0.0;
    var back = 0.0;
    var fore = me;
    var behind = me;
    var f1 = 1e9;
    var b1 = 1e9;
    for (var i = 0; i < 44; i++) {
        let a = f32(i) * 2.399963;
        let r = sqrt((f32(i) + 0.5) / 44.0);
        let g = cell_at(id + vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * r * R)));
        let k = g.z >> 16u;
        let t2 = bitcast<f32>(g.y);
        if (k == LEAF && (g.w & 1u) == 0u && t2 < near + 10.0) {
            front += 1.0;
            if (r < f1) { f1 = r; fore = g; }
        } else if (k == SKY || k == LEAF || t2 > near + 14.0) {
            back += 1.0;
            if (r < b1) { b1 = r; behind = g; }
        }
    }
    if (front < 5.0 || back < 5.0 || front + back < 30.0) { return Rim(me, 99.0); }
    let d = (front / (front + back) - 0.5) * R * 1.5;
    let t = bitcast<f32>(me.y);
    let in_front = tree && t < near + 10.0;
    let in_back = (me.z >> 16u) == SKY || (tree && !in_front) || t > near + 14.0;
    if (in_back && d > 0.0) { return Rim(fore, d); }
    if (in_front && d <= 0.0) { return Rim(behind, d); }
    if (!in_front && !in_back) { return Rim(me, 99.0); }
    return Rim(me, d);
}
