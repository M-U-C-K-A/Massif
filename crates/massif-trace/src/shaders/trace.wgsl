// The rays of a frame: `primary`, what each sample sees; `direct`, the sun
// and the glowing blocks on it; `indirect`, the light that comes by the
// sky and off the land.

@group(1) @binding(2) var seen_out: texture_storage_2d<rgba32uint, write>;
@group(1) @binding(3) var seen: texture_2d<u32>;
@group(1) @binding(4) var light_out: texture_storage_2d<rgba16float, write>;

const LEAF_THROUGH: f32 = 0.18;

@compute @workgroup_size(8, 8)
fn primary(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    if (any(id >= F.size.xy)) {
        return;
    }
    start(id);
    LOD_U = pair(0u).x;
    let along = ray_of(vec2<f32>(id) + F.jitter.xy, vec2<f32>(F.size.xy));
    let rd = normalize(along);
    let h = walk(P.eye.xyz, rd, 1e30);
    if (!h.found) {
        textureStore(seen_out, id, vec4<u32>(0u));
        return;
    }
    let s = surface(h, P.eye.xyz, rd);
    textureStore(seen_out, id, pack_seen(h.t / length(along), s));
}

struct Lit {
    albedo: vec3<f32>,
    n: vec3<f32>,
    f0: vec3<f32>,
    alpha: f32,
    // The diffuse light sent back, and let through.
    back: vec3<f32>,
    through: vec3<f32>,
}

fn lit(albedo: vec3<f32>, n: vec3<f32>, rough: f32, metal: f32, leaf: bool) -> Lit {
    var s: Lit;
    s.albedo = albedo;
    s.n = n;
    s.f0 = mix(vec3<f32>(0.04), albedo, metal);
    s.alpha = max(rough * rough, 0.002);
    let t = select(0.0, LEAF_THROUGH, leaf);
    s.back = albedo * (1.0 - metal) * (1.0 - t);
    s.through = albedo * albedo * t;
    return s;
}

// The light sent toward v of light coming along l, the cosine in it.
fn bsdf(s: Lit, v: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let nl = dot(s.n, l);
    let nv = max(dot(s.n, v), 1e-4);
    if (nl <= 0.0) {
        return s.through * -nl / PI;
    }
    let h = normalize(v + l);
    let f = schlick(s.f0, dot(v, h));
    let a2 = s.alpha * s.alpha;
    let spec = f * ggx_d(max(dot(s.n, h), 0.0), a2) * smith_g1(nl, a2) * smith_g1(nv, a2) / (4.0 * nl * nv);
    return (s.back * (vec3<f32>(1.0) - f) / PI + spec) * nl;
}

fn cone(d: vec3<f32>, cos_radius: f32, u: vec2<f32>) -> vec3<f32> {
    let c = 1.0 - u.x * (1.0 - cos_radius);
    let s = sqrt(max(1.0 - c * c, 0.0));
    let phi = 2.0 * PI * u.y;
    return normalize(basis(d) * vec3<f32>(s * cos(phi), s * sin(phi), c));
}

fn lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// The sun at x on surface s seen from v.
fn sun_on(x: vec3<f32>, s: Lit, v: vec3<f32>, u: vec2<f32>) -> vec3<f32> {
    let l = cone(P.sun.xyz, P.sun.w, u);
    let f = bsdf(s, v, l);
    if (P.sun.y < -0.05 || lum(f) <= 0.0) {
        return vec3<f32>(0.0);
    }
    let light = sun_at(x.y);
    if (lum(light) <= 0.0) {
        return vec3<f32>(0.0);
    }
    let side = select(-1.0, 1.0, dot(s.n, l) > 0.0);
    if (walk(x + s.n * side * off(x), l, 1e30).found) {
        return vec3<f32>(0.0);
    }
    return f * light;
}

// The glowing blocks near x: a few drawn among them, one kept in
// proportion to the light it would bring (resampled importance sampling),
// one shadow ray for it.
fn blocks_on(x: vec3<f32>, s: Lit, v: vec3<f32>, tries: u32) -> vec3<f32> {
    let c = clamp(vec2<i32>(floor(x.xz / 16.0)), vec2<i32>(0), P.grid.xy - 1);
    let cell = u32(c.y * P.grid.x + c.x) * 2u;
    let count = lights[cell + 1u];
    if (count == 0u || P.media.z <= 0.0) {
        return vec3<f32>(0.0);
    }
    let first = u32(P.grid.x * P.grid.y) * 2u + lights[cell] * 4u;
    let n = min(tries, count);
    var total = 0.0;
    var kept_light = vec3<f32>(0.0);
    var kept_weight = 0.0;
    var kept_l = vec3<f32>(0.0);
    var kept_d = 0.0;
    for (var i = 0u; i < n; i++) {
        // One in each n-th of the list: none twice.
        let k = min(u32((f32(i) + chance()) / f32(n) * f32(count)), count - 1u);
        let at = first + k * 4u;
        let jitter = vec3<f32>(chance(), chance(), chance()) * 0.5 + 0.25;
        let to = vec3<f32>(f32(lights[at]), f32(lights[at + 1u]), f32(lights[at + 2u])) + jitter - x;
        let d2 = dot(to, to);
        let l = to * inverseSqrt(max(d2, 1e-8));
        let glow = materials[lights[at + 3u] * 3u + 1u].x;
        let level = f32(glow >> 24u) / 15.0;
        let light = bsdf(s, v, l) * unpack_rgb(glow) * (level * level * 24.0 * GLOW * P.media.z / max(d2, 0.25));
        let w = lum(light);
        total += w;
        if (w > 0.0 && chance() * total < w) {
            kept_light = light;
            kept_weight = w;
            kept_l = l;
            let inside = select(vec3<f32>(1.0) - jitter, jitter, l > vec3<f32>(0.0)) / max(abs(l), vec3<f32>(1e-7));
            kept_d = sqrt(d2) - min(inside.x, min(inside.y, inside.z)) - EPS;
        }
    }
    if (kept_weight <= 0.0) {
        return vec3<f32>(0.0);
    }
    let side = select(-1.0, 1.0, dot(s.n, kept_l) > 0.0);
    if (walk(x + s.n * side * off(x), kept_l, max(kept_d, 0.0)).found) {
        return vec3<f32>(0.0);
    }
    return kept_light * (total / kept_weight) * (f32(count) / f32(n));
}

struct Next {
    d: vec3<f32>,
    weight: vec3<f32>,
}

// A direction to go on from s, and what of its light comes to v.
fn next(s: Lit, v: vec3<f32>, u: vec2<f32>, pick: vec2<f32>) -> Next {
    var o: Next;
    let nv = max(dot(s.n, v), 1e-4);
    let f = schlick(s.f0, nv);
    let ws = lum(f);
    let wb = lum(s.back);
    let wt = lum(s.through);
    let total = max(ws + wb + wt, 1e-6);
    let frame = basis(s.n);
    if (pick.x * total < ws) {
        let hm = frame * sample_vndf(transpose(frame) * v, s.alpha, u.x, u.y);
        o.d = reflect(-v, hm);
        let nl = dot(s.n, o.d);
        if (nl <= 0.0) {
            return o;
        }
        o.weight = schlick(s.f0, dot(v, hm)) * smith_g1(nl, s.alpha * s.alpha) * total / ws;
        return o;
    }
    let r = sqrt(u.x);
    let phi = 2.0 * PI * u.y;
    var d = vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(1.0 - u.x, 0.0)));
    if (pick.x * total < ws + wt) {
        d.z = -d.z;
        o.d = normalize(frame * d);
        o.weight = s.through * total / wt;
        return o;
    }
    o.d = normalize(frame * d);
    o.weight = s.back * (vec3<f32>(1.0) - schlick(s.f0, dot(v, normalize(v + o.d)))) * total / wb;
    return o;
}

fn sound(c: vec3<f32>, plain: vec3<f32>) -> vec4<f32> {
    var l = max(c / plain, vec3<f32>(0.0));
    let bits = bitcast<vec3<u32>>(l) & vec3<u32>(0x7f800000u);
    if (any(bits == vec3<u32>(0x7f800000u))) {
        l = vec3<f32>(0.0);
    }
    // In live view rare bright paths are held back; the settled image
    // takes them whole.
    let most = select(2000.0, 24.0, F.options.z == 1u);
    let m = max(l.r, max(l.g, l.b));
    return vec4<f32>(l * min(1.0, most / max(m, 1e-9)), 1.0);
}

@compute @workgroup_size(8, 8)
fn direct(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    if (any(id >= F.size.xy)) {
        return;
    }
    let g = textureLoad(seen, id, 0);
    if (g.x == 0u) {
        textureStore(light_out, id, vec4<f32>(0.0));
        return;
    }
    start(id);
    LOD_U = pair(0u).x;
    let e = unpack_seen(g);
    let along = ray_of(vec2<f32>(id) + F.jitter.xy, vec2<f32>(F.size.xy));
    let x = P.eye.xyz + along * e.z;
    let v = -normalize(along);
    let s = lit(e.albedo, e.n, e.rough, e.metal, e.leaf);
    let c = sun_on(x, s, v, pair(1u)) + blocks_on(x, s, v, 8u);
    textureStore(light_out, id, sound(c, plain_colour(e.albedo, e.metal)));
}

@compute @workgroup_size(8, 8)
fn indirect(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    if (any(id >= F.size.xy)) {
        return;
    }
    let g = textureLoad(seen, id, 0);
    // One pixel in each small square a frame, each in its turn.
    let side = F.options.w;
    if (g.x == 0u || (side > 1u && (id.x + id.y + F.counts.x) % side != 0u)) {
        textureStore(light_out, id, vec4<f32>(0.0));
        return;
    }
    start(id);
    LOD_U = pair(0u).x;
    let e = unpack_seen(g);
    let along = ray_of(vec2<f32>(id) + F.jitter.xy, vec2<f32>(F.size.xy));
    var x = P.eye.xyz + along * e.z;
    var v = -normalize(along);
    var s = lit(e.albedo, e.n, e.rough, e.metal, e.leaf);
    var through = vec3<f32>(1.0);
    var sum = vec3<f32>(0.0);
    for (var b = 0u; b < F.options.x; b++) {
        let k = 3u + b * 4u;
        let pick = pair(k + 1u);
        let n = next(s, v, pair(k), pick);
        if (lum(n.weight) <= 0.0) {
            break;
        }
        through *= n.weight;
        if (b > 1u) {
            let q = clamp(max(through.r, max(through.g, through.b)), 0.05, 1.0);
            if (pick.y > q) {
                break;
            }
            through /= q;
        }
        let away = select(-1.0, 1.0, dot(s.n, n.d) > 0.0);
        let ro = x + s.n * away * off(x);
        let h = walk(ro, n.d, 1e30);
        if (!h.found) {
            sum += through * sky(n.d);
            break;
        }
        let m = surface(h, ro, n.d);
        let last = floor(x.xz / 16.0);
        x = ro + n.d * h.t;
        if (m.glows && any(abs(floor(x.xz / 16.0) - last) > vec2<f32>(1.0))) {
            // Too far for the lights drawn there to count it.
            sum += through * m.emission;
        }
        v = -n.d;
        s = lit(m.albedo, m.n, select(m.rough, max(m.rough, 0.3), F.options.z == 1u), m.metal, m.leaf);
        sum += through * (sun_on(x, s, v, pair(k + 2u)) + blocks_on(x, s, v, 4u));
    }
    textureStore(light_out, id, sound(sum, plain_colour(e.albedo, e.metal)));
}
