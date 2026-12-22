// The light back on the textures and through the air (`compose`), then the
// samples gathered into the image shown (`resolve`): over what the frames
// before showed there while the view moves, all added up while it stays.

@group(1) @binding(2) var seen: texture_2d<u32>;
@group(1) @binding(3) var direct_in: texture_2d<f32>;
@group(1) @binding(4) var indirect_in: texture_2d<f32>;
@group(1) @binding(5) var direct_raw: texture_2d<f32>;
@group(1) @binding(6) var indirect_raw: texture_2d<f32>;
@group(1) @binding(7) var colour_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(8) var raw_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(9) var colour_in: texture_2d<f32>;
@group(1) @binding(10) var raw_in: texture_2d<f32>;
@group(1) @binding(11) var shown_before: texture_2d<f32>;
@group(1) @binding(12) var shown_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(13) var image_out: texture_storage_2d<rgba8unorm, write>;
@group(1) @binding(14) var<storage, read_write> settled: array<vec4<f32>>;
// The light found so far and its square's mean, not smoothed.
@group(1) @binding(15) var direct_mean: texture_2d<f32>;
@group(1) @binding(16) var indirect_mean: texture_2d<f32>;
// The samples the light was found for; `seen` are those shown.
@group(1) @binding(17) var seen_lit: texture_2d<u32>;

fn lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

struct Air2 {
    through: vec3<f32>,
    light: vec3<f32>,
}

// The air, the haze and the fog between the eyes and t blocks along rd:
// worked out in steps, without chance (`all`: a ray out of the scene has
// the air and the haze in the sky already).
fn air_between(rd: vec3<f32>, t_end: f32, all: bool) -> Air2 {
    var o: Air2;
    o.through = vec3<f32>(1.0);
    o.light = vec3<f32>(0.0);
    if (!all && P.fog.x <= 0.0) {
        return o;
    }
    let c = dot(rd, P.sun.xyz);
    let more = multi_scattering();
    let steps = 8;
    var before = 0.0;
    var depth = vec3<f32>(0.0);
    for (var i = 1; i <= steps; i++) {
        let f = f32(i) / f32(steps);
        let t = t_end * f * f;
        let y = P.eye.y + rd.y * (before + t) * 0.5;
        var ext = vec3<f32>(0.0);
        var into = vec3<f32>(0.0);
        let sun = sun_at(y);
        for (var k = select(2, 0, all); k < 3; k++) {
            if (medium_on(k)) {
                let rho = density(k, y);
                ext += medium_extinction(k) * rho;
                into += medium_scattering(k) * rho * (medium_phase(k, c) * sun + more);
            }
        }
        let dt = t - before;
        let step_depth = ext * dt;
        o.light += exp(-depth) * into * (vec3<f32>(1.0) - exp(-step_depth)) / max(ext, vec3<f32>(1e-12));
        depth += step_depth;
        before = t;
    }
    o.through = exp(-depth);
    return o;
}

@compute @workgroup_size(8, 8)
fn compose(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    let px = vec2<i32>(id);
    if (any(id >= F.size.zw)) {
        return;
    }
    let g = textureLoad(seen, px, 0);
    let along = ray_of(vec2<f32>(id) + F.jitter.xy, vec2<f32>(F.size.zw));
    let rd = normalize(along);
    if (g.x == 0u) {
        var s = sky(rd);
        if (dot(rd, P.sun.xyz) > P.sun.w) {
            s += sun_at(P.eye.y) * 40.0;
        }
        let a = air_between(rd, 30000.0, false);
        let c = vec4<f32>(s * a.through + a.light, 0.0);
        textureStore(colour_out, px, c);
        textureStore(raw_out, px, c);
        return;
    }
    let e = unpack_seen(g);
    let a = air_between(rd, e.z * length(along), true);
    let glow = e.albedo * (e.glow * 8.0 * GLOW * P.media.z);
    let plain = plain_colour(e.albedo, e.metal);
    // The light of the samples around it on the same surface; its own when
    // light was found for each.
    var near = px;
    var light = vec3<f32>(0.0);
    var raw = vec3<f32>(0.0);
    if (all(F.size.xy == F.size.zw)) {
        light = textureLoad(direct_in, px, 0).rgb + textureLoad(indirect_in, px, 0).rgb;
        raw = textureLoad(direct_raw, px, 0).rgb + textureLoad(indirect_raw, px, 0).rgb * f32(F.options.w);
    } else {
        let size = vec2<f32>(F.size.zw);
        let p = plane_at(px, g, size);
        let at = (vec2<f32>(id) + F.jitter.xy) / size * vec2<f32>(F.size.xy) - F.jitter.xy;
        near = clamp(vec2<i32>(round(at)), vec2<i32>(0), vec2<i32>(F.size.xy) - 1);
        var total = 0.0;
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let q = clamp(near + vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(F.size.xy) - 1);
                let o = textureLoad(seen_lit, q, 0);
                if (o.x == 0u) {
                    continue;
                }
                let away = vec2<f32>(q) - at;
                // (Where none is on the same surface, a blade of grass, the
                // nearest will do.)
                let w = exp(-dot(away, away) * 1.5) * (same(p, q, o, 2.0) + 1e-4);
                light += w * (textureLoad(direct_in, q, 0).rgb + textureLoad(indirect_in, q, 0).rgb);
                raw += w * (textureLoad(direct_raw, q, 0).rgb + textureLoad(indirect_raw, q, 0).rgb * f32(F.options.w));
                total += w;
            }
        }
        light /= max(total, 1e-9);
        raw /= max(total, 1e-9);
    }
    textureStore(colour_out, px, vec4<f32>((plain * light + glow) * a.through + a.light, e.z));
    // Beside it, how much one sample's light strays from the mean.
    let d = textureLoad(direct_mean, near, 0);
    let i = textureLoad(indirect_mean, near, 0);
    let ld = lum(d.rgb);
    let li = lum(i.rgb);
    let strays = sqrt(max(d.w - ld * ld, 0.0) + max(i.w - li * li, 0.0)) / max(ld + li, 1e-4);
    textureStore(raw_out, px, vec4<f32>((plain * raw + glow) * a.through + a.light, strays));
}

// Bright pixels held down while they are averaged, not to flicker.
fn held(c: vec3<f32>) -> vec3<f32> {
    return c / (1.0 + max(c.r, max(c.g, c.b)) * P.forward.w);
}

fn let_go(c: vec3<f32>) -> vec3<f32> {
    return c / max(1.0 - max(c.r, max(c.g, c.b)) * P.forward.w, 1e-3);
}

// The image before between its pixels (Catmull-Rom), still sharp.
fn before_at(at: vec2<f32>) -> vec4<f32> {
    let q = at - 0.5;
    let i = floor(q);
    let f = q - i;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let wx = vec4<f32>(w0.x, w1.x, w2.x, w3.x);
    let wy = vec4<f32>(w0.y, w1.y, w2.y, w3.y);
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let p = clamp(vec2<i32>(i) + vec2<i32>(x - 1, y - 1), vec2<i32>(0), vec2<i32>(F.size.zw) - 1);
            let c = textureLoad(shown_before, p, 0);
            sum += wx[x] * wy[y] * c;
        }
    }
    return vec4<f32>(max(sum.rgb, vec3<f32>(0.0)), max(sum.w, 0.0));
}

@compute @workgroup_size(8, 8)
fn resolve(@builtin(global_invocation_id) gid: vec3<u32>) {
    let id = placed(gid);
    let px = vec2<i32>(id);
    if (any(id >= F.size.zw)) {
        return;
    }
    let shown = vec2<f32>(F.size.zw);
    let centre = vec2<f32>(id) + 0.5;
    let near = px;
    var sum = vec3<f32>(0.0);
    var raw = vec3<f32>(0.0);
    var weight = 0.0;
    var fine = 0.0;
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    var z = 1e30;
    var strays = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let p = clamp(near + vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(F.size.zw) - 1);
            let d = vec2<f32>(p) + F.jitter.xy - centre;
            let c = textureLoad(colour_in, p, 0);
            let h = held(c.rgb);
            let r = textureLoad(raw_in, p, 0);
            strays += r.w / 9.0;
            let w = exp(-dot(d, d) * 2.0);
            sum += w * c.rgb;
            weight += w;
            m1 += h;
            m2 += h * h;
            if (c.w > 0.0) {
                z = min(z, c.w);
            }
            // The settled image's filter: a Gaussian of half a pixel, cut
            // at a pixel and a half.
            if (all(abs(d) <= vec2<f32>(1.5))) {
                let s = exp(-dot(d, d) * 2.0);
                raw += s * r.rgb;
                fine += s;
            }
        }
    }
    let now = sum / max(weight, 1e-6);
    m1 /= 9.0;
    let dev = sqrt(max(m2 / 9.0 - m1 * m1, vec3<f32>(0.0)));
    let i = id.y * F.size.z + id.x;
    var out = vec4<f32>(now, 1.0);
    let still = F.counts.y;
    if (F.counts.w == 1u) {
        var at = vec3<f32>(centre, 1.0);
        if (still == 0u) {
            let depth = select(z, 1e5, z > 1e29);
            at = place_before(P.eye.xyz + ray_of(centre, shown) * depth, shown);
        }
        if (at.z > 0.0 && all(at.xy >= vec2<f32>(0.0)) && all(at.xy < shown)) {
            var old: vec4<f32>;
            if (still == 0u) {
                old = before_at(at.xy);
                old = vec4<f32>(clamp(old.rgb, m1 - 1.25 * dev, m1 + 1.25 * dev), min(old.w, 8.0));
            } else {
                // What was shown before the view stopped was read between its
                // pixels many times over: it counts for little.
                old = textureLoad(shown_before, px, 0);
                old.w = min(old.w, select(128.0, 1.0, still == 1u));
            }
            // A frame's say: as much as its samples are near this pixel.
            let say = clamp(weight, 0.05, 1.0);
            // (The mean of the light, not of what is held: edges and leaves
            // would come out darker than they are.)
            out = vec4<f32>(mix(let_go(old.rgb), now, say / (old.w + say)), old.w + say);
        }
    }
    textureStore(shown_out, px, vec4<f32>(held(out.rgb), out.w));
    var image = out.rgb;
    var total = vec4<f32>(raw, fine);
    if (still > 0u) {
        total += settled[i];
    }
    settled[i] = total;
    // Once the plain mean has little noise left it is nearer the truth than
    // anything smoothed: soon in the sun, late in a dark hall; and it is all
    // there is where nothing is smoothed.
    let noise = strays / sqrt(max(total.w, 1.0));
    let sure = smoothstep(3.0, 5.0, log2(f32(still) + 1.0));
    let share = select(sure * (1.0 - smoothstep(0.04, 0.12, noise)), 1.0, F.options.y == 0u);
    if (share > 0.0 && total.w > 0.0) {
        image = mix(image, total.rgb / total.w, share);
    }
    textureStore(image_out, px, vec4<f32>(tone(image, P.forward.w), 1.0));
}
