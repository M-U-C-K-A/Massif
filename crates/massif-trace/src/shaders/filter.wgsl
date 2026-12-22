// The light smoothed over the surfaces it lies on, as much as its noise
// asks for: `spread` measures the noise, `smooth_pass` averages wider at
// each pass (an à-trous wavelet) neighbours on the same plane whose light
// differs by no more than the noise. As the frames add up the noise falls,
// and with it the smoothing.

struct Pass {
    step: i32,
    direct_strength: f32,
    indirect_strength: f32,
    unused: f32,
}

@group(1) @binding(2) var seen: texture_2d<u32>;
@group(1) @binding(3) var direct_in: texture_2d<f32>;
@group(1) @binding(4) var indirect_in: texture_2d<f32>;
@group(1) @binding(5) var counts: texture_2d<f32>;
@group(1) @binding(6) var direct_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(7) var indirect_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(8) var<uniform> W: Pass;

fn lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// The plane of the surface at a pixel, to weigh the others' depth by.
struct Plane {
    n: vec3<f32>,
    x: vec3<f32>,
    leaf: bool,
    water: bool,
    foot: f32,
}

fn plane_at(px: vec2<i32>, g: vec4<u32>) -> Plane {
    var p: Plane;
    let z = bitcast<f32>(g.x);
    p.n = oct_decode(unpack2x16snorm(g.y));
    p.x = ray_of(vec2<f32>(px) + F.jitter.xy, vec2<f32>(F.size.xy)) * z;
    p.leaf = (g.w >> 31u) == 1u;
    p.water = is_water(g);
    p.foot = z * P.eye.w * 2.0 / f32(F.size.y);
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

@compute @workgroup_size(8, 8)
fn spread(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    let px = vec2<i32>(id);
    if (any(id >= F.size.xy)) {
        return;
    }
    let g = textureLoad(seen, px, 0);
    var d = textureLoad(direct_in, px, 0);
    var i = textureLoad(indirect_in, px, 0);
    let n = textureLoad(counts, px, 0).xy;
    if (g.x == 0u) {
        textureStore(direct_out, px, vec4<f32>(0.0));
        textureStore(indirect_out, px, vec4<f32>(0.0));
        return;
    }
    var vd = max(d.w - lum(d.rgb) * lum(d.rgb), 0.0);
    var vi = max(i.w - lum(i.rgb) * lum(i.rgb), 0.0);
    // Too few frames to tell the noise by: what the neighbours show.
    if (min(n.x, n.y) < 32.0) {
        let p = plane_at(px, g);
        var sd = vec4<f32>(0.0);
        var si = vec4<f32>(0.0);
        var wd = 0.0;
        var wi = 0.0;
        for (var y = -2; y <= 2; y++) {
            for (var x = -2; x <= 2; x++) {
                let q = px + vec2<i32>(x, y);
                if (any(q < vec2<i32>(0)) || any(q >= vec2<i32>(F.size.xy))) {
                    continue;
                }
                let w = same(p, q, textureLoad(seen, q, 0), 2.0);
                let nq = textureLoad(counts, q, 0).y;
                sd += w * textureLoad(direct_in, q, 0);
                wd += w;
                si += w * min(nq, 1.0) * textureLoad(indirect_in, q, 0);
                wi += w * min(nq, 1.0);
            }
        }
        if (n.x < 8.0) {
            sd /= max(wd, 1e-4);
            vd = max(vd, max(sd.w - lum(sd.rgb) * lum(sd.rgb), 0.0));
        }
        if (n.y < 32.0) {
            si /= max(wi, 1e-4);
            vi = max(vi, max(si.w - lum(si.rgb) * lum(si.rgb), 0.0));
        }
    }
    if (n.y < 0.5) {
        // No ray of its own yet: anything near is better.
        i = vec4<f32>(0.0);
        vi = -1.0;
    } else {
        vi /= max(n.y, 1.0);
    }
    textureStore(direct_out, px, vec4<f32>(d.rgb, vd / max(n.x, 1.0)));
    textureStore(indirect_out, px, vec4<f32>(i.rgb, vi));
}

@compute @workgroup_size(8, 8)
fn smooth_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    let px = vec2<i32>(id);
    if (any(id >= F.size.xy)) {
        return;
    }
    let g = textureLoad(seen, px, 0);
    if (g.x == 0u) {
        textureStore(direct_out, px, vec4<f32>(0.0));
        textureStore(indirect_out, px, vec4<f32>(0.0));
        return;
    }
    let p = plane_at(px, g);
    let d0 = textureLoad(direct_in, px, 0);
    let i0 = textureLoad(indirect_in, px, 0);
    // The noise around, steadier than the pixel's own.
    var vd = 0.0;
    var vi = 0.0;
    var vw = 0.0;
    // Their light come off the land too: weighed against its own alone, a pixel no bright ray
    // has reached yet would refuse those that one has, and dark halls would
    // stay darker than they are.
    var li = 0.0;
    var ln = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(px + vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(F.size.xy) - 1);
            let w = f32((2 - abs(x)) * (2 - abs(y)));
            let d = textureLoad(direct_in, q, 0);
            let i = textureLoad(indirect_in, q, 0);
            vd += w * d.w;
            vi += w * max(i.w, 0.0);
            vw += w;
            let s = w * same(p, q, textureLoad(seen, q, 0), 1.0);
            if (i.w >= 0.0) {
                li += s * lum(i.rgb);
                ln += s;
            }
        }
    }
    let kd = 1.0 / (W.direct_strength * sqrt(max(vd / vw, 0.0)) + 1e-4);
    // (What water mirrors and shows has edges of its own: smoothed less.)
    let ki = 1.0 / (select(W.indirect_strength, W.direct_strength, p.water) * sqrt(max(vi / vw, 0.0)) + 1e-4);
    let ld = lum(d0.rgb);
    li /= max(ln, 1e-4);
    let blind = i0.w < 0.0;
    var sd = d0;
    var wd = 1.0;
    var si = vec4<f32>(i0.rgb, max(i0.w, 0.0));
    var wi = 1.0;
    if (blind) {
        si = vec4<f32>(0.0);
        wi = 0.0;
    }
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            if (x == 0 && y == 0) {
                continue;
            }
            let q = px + vec2<i32>(x, y) * W.step;
            if (any(q < vec2<i32>(0)) || any(q >= vec2<i32>(F.size.xy))) {
                continue;
            }
            var w = same(p, q, textureLoad(seen, q, 0), f32(W.step) * max(abs(f32(x)), abs(f32(y))));
            if (w < 1e-3) {
                continue;
            }
            // The B3 spline's weights, the middle's one.
            var kernel = array<f32, 3>(1.0, 0.6667, 0.1667);
            w *= kernel[abs(x)] * kernel[abs(y)];
            let d = textureLoad(direct_in, q, 0);
            let i = textureLoad(indirect_in, q, 0);
            let a = w * exp(-abs(lum(d.rgb) - ld) * kd);
            sd += vec4<f32>(a * d.rgb, a * a * d.w);
            wd += a;
            if (i.w >= 0.0) {
                let b = w * select(exp(-abs(lum(i.rgb) - li) * ki), 1.0, blind);
                si += vec4<f32>(b * i.rgb, b * b * i.w);
                wi += b;
            }
        }
    }
    textureStore(direct_out, px, sd / vec4<f32>(vec3<f32>(wd), wd * wd));
    if (wi <= 0.0) {
        textureStore(indirect_out, px, vec4<f32>(0.0, 0.0, 0.0, -1.0));
    } else {
        textureStore(indirect_out, px, si / vec4<f32>(vec3<f32>(wi), wi * wi));
    }
}
