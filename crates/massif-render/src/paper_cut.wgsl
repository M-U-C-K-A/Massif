// Paper Cut: sheets of coloured paper one behind the other, a light behind
// them. Hills in height bands, each tree a folded shape with its shadow.

const LINE: f32 = 1.0;
fn lined() -> bool { return false; }

// The papers from the front (0) to the light (1).
fn sheet(x: f32) -> vec3<f32> {
    var c = array<vec3<f32>, 7>(hex(0x12283f), hex(0x1b4a5c), hex(0x347a76), hex(0x7fae88), hex(0xcfcf97), hex(0xf2dba6), hex(0xfbecc8));
    let y = clamp(x, 0.0, 1.0) * 5.999;
    let k = i32(y);
    return mix(c[k], c[k + 1], fract(y));
}

// The sky's papers, from the edge (0) to the light (1): coral by a low sun,
// blue by day, violet at night.
fn sky_sheet(x: f32) -> vec3<f32> {
    var c = array<vec3<f32>, 5>(hex(0xb8403f), hex(0xdf6447), hex(0xf08e58), hex(0xf8ba78), hex(0xfde3ac));
    var d = array<vec3<f32>, 5>(hex(0x2f6f9f), hex(0x5597bb), hex(0x86bccb), hex(0xb9dbd6), hex(0xf0efd4));
    if (P.history.w != 0u) { d = array<vec3<f32>, 5>(hex(0x17173a), hex(0x26285a), hex(0x3d4280), hex(0x666ba6), hex(0xb4b6d6)); }
    let y = clamp(x, 0.0, 1.0) * 3.999;
    let k = i32(y);
    return mix(mix(d[k], d[k + 1], fract(y)), mix(c[k], c[k + 1], fract(y)), smoothstep(0.03, 0.12, low_sun()) * f32(P.history.w == 0u));
}

fn drawn_sky(rd: vec3<f32>) -> vec3<f32> {
    let px = pixel_wide();
    let S = P.sun.xyz;
    let low = normalize(vec3<f32>(S.x, max(S.y, 0.05), S.z));
    // (Behind the back, by its angle; about the light, round on the image.)
    let o = flat_from(rd, low);
    let ahead = dot(low, P.forward.xyz);
    let r0 = select(3.0, length(o), ahead > 0.05);
    let turn = atan2(o.y, o.x);
    // Holes cut round the light, one behind the other, each sheet darker
    // than the one behind and casting its shadow on it.
    var col = hex(0xfff3cf);
    for (var i = 0; i < 7; i++) {
        let k = f32(i);
        let wave = 0.055 * sin(turn * 3.0 + k * 1.9) + 0.035 * sin(turn * 5.0 - k * 2.7) + 0.016 * sin(turn * 11.0 + k * 4.1);
        let R = (0.085 + 0.105 * k + 0.016 * k * k) * (1.0 + wave * smoothstep(-0.5, 1.5, k));
        let d = r0 - R;
        if (d > 0.0) {
            col = sky_sheet(1.0 - 0.165 * k);
            col = mix(col, vec3<f32>(1.0, 0.93, 0.78), 0.55 * fall(0.0, 1.6, d / px));
        } else {
            // The shadow of the sheet in front, softer the deeper.
            col *= mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.48, 0.60), 0.75 * exp(d / (0.012 + 0.004 * k)));
        }
    }
    // Clouds, strips of paper hung lower in front, level on the image.
    let from_ = atan2(S.x, -S.z);
    let b = atan2(rd.x, -rd.z) - from_;
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let turns = 11.0 - k;
        let w = 6.2831853 / turns;
        let c0 = floor(b / w + 0.4 * k);
        for (var n = -1; n <= 1; n++) {
            let c = c0 + f32(n);
            let id = vec2<i32>(i32(c - floor(c / turns) * turns), 40 + i);
            if (hash2(id) < 0.38) { continue; }
            let y0 = 0.10 + 0.085 * k + 0.05 * hash2(id + 3);
            let q = flat_from(rd, heading((c - 0.4 * k + 0.3 + 0.4 * hash2(id + 9)) * w + from_, y0));
            if (abs(q.x) > 0.2 || q.y > 0.12 || q.y < -0.05) { continue; }
            let big = 0.7 + 0.6 * hash2(id + 17);
            let side = select(-1.0, 1.0, hash2(id + 29) > 0.5);
            var best = -1.0;
            for (var j = 0; j < 4; j++) {
                let r = (0.024 + 0.020 * hash2(id + vec2<i32>(j * 13, 5))) * (1.0 - 0.24 * abs(f32(j) - 1.5)) * big;
                best = max(best, r - length(vec2<f32>(q.x * side - (f32(j) - 1.5) * 0.036 * big, max(q.y, 0.0))));
            }
            let d = min(best, q.y + 0.004);
            // Its shadow, then the sheet.
            col *= mix(vec3<f32>(1.0), vec3<f32>(0.60, 0.45, 0.58), 0.55 * smoothstep(-0.016, 0.0, min(best - 0.002, q.y + 0.012)) * step(d, 0.0));
            if (d > 0.0) {
                col = mix(sky_sheet(0.80 - 0.16 * k), vec3<f32>(1.0, 0.95, 0.86), 0.62);
                col = mix(col, vec3<f32>(1.0, 0.96, 0.86), 0.6 * fall(0.0, 1.5, d / px));
            }
        }
    }
    return col;
}

// A hill's sheets, one every `every` blocks: the shadow of the one above, the
// light along its cut edge, and how much lighter it is than its neighbours.
fn terrace(s: Seen, every: f32) -> vec3<f32> {
    let bend = (noise2(s.p.xz / 34.0) - 0.5) * 7.0;
    let v = (s.g.h + bend) / every;
    let k = floor(v);
    let f = v - k;
    let steep = max(length(s.g.slope), 0.02);
    let dv = per_px(s, s.g.slope) / every;
    let under = (1.0 - f) * every / steep;
    let deep = clamp(1.4 + s.size * 5.0, 1.4, 9.0);
    let shade = 0.80 * exp(-under / deep) * smoothstep(0.03, 0.10, steep) * fall(0.12, 0.4, dv);
    let cut = stroke(f / max(dv, 1e-5), 0.75 * unit_px()) * smoothstep(0.05, 0.12, steep) * fall(0.10, 0.3, dv);
    return vec3<f32>(shade, cut, 0.05 * (f32(i32(k) & 1) - 0.5));
}

// A sheet of the water's at `v` across them: its tint, the shadow of the one
// before, the light along its cut edge.
fn tissue(v: f32, dv: f32, level: i32) -> vec3<f32> {
    let k = floor(v);
    let f = v - k;
    let edge = stroke((1.0 - f) / max(dv, 1e-5), 0.7 * unit_px()) * fall(0.10, 0.3, dv);
    return vec3<f32>(hash2(vec2<i32>(i32(k), 77 + level)), exp(-f / 0.16) * fall(0.10, 0.35, dv), edge);
}

// The sheets that stand one behind the other toward the light: which one a
// place is of, how far into it (0 at the side of the eye), blocks a sheet.
fn picture(s: Seen, L: vec3<f32>, rd: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    let g = grain_of(s, rd, 1.8) - 0.5;
    let fibre = grain_of(s, rd, 9.0) - 0.5;
    var c: vec3<f32>;
    let S = normalize(vec3<f32>(P.sun.x, 0.05, P.sun.z));
    if (s.kind == SKY) {
        c = drawn_sky(rd);
    } else {
        // The farther, the nearer the light: paler and warmer, toward the
        // sun most.
        let toward = 0.5 + 0.5 * dot(normalize(rd * vec3<f32>(1.0, 0.3, 1.0)), S);
        var x = clamp(log2(max(s.t, 8.0) / 22.0) * 0.125, 0.0, 0.88) * (0.72 + 0.40 * toward);
        let foot = s.p.y - P.media.y;
        let crop = crop_of(s);
        if (s.kind == LAMP || s.window) {
            c = mix(hex(0xffd98a), hex(0xfff2c8), 0.4);
        } else if (s.kind == WATER) {
            // Sheets of tissue, laid in long waves.
            let q = s.p.xz;
            // (Twice as wide twice as far: the sheets go two by two into one,
            // every other edge fading.)
            let level = log2(max(s.size * 22.0, 1.0));
            let w = exp2(floor(level)) * 4.0;
            let bend = 5.0 * noise2(q / 13.0) + 18.0 * noise2(q / 53.0) + 66.0 * noise2(q / 211.0) + 1.0 * sin(q.x * 0.42);
            let v = (q.y * 0.9 + q.x * 0.25 + bend) / w;
            let dv = per_px(s, vec2<f32>(0.25, 0.9) / w) * 1.3;
            let of_ = mix(tissue(v, dv, i32(floor(level))), tissue(v * 0.5, dv * 0.5, i32(floor(level)) + 1), smoothstep(0.25, 1.0, fract(level)));
            c = sheet(x + 0.16 + 0.10 * of_.x);
            c = mix(c, mix(hex(0x2f7f9f), hex(0x9fd0d0), clamp(x * 1.4, 0.0, 1.0)), 0.72);
            c *= mix(vec3<f32>(1.0), vec3<f32>(0.60, 0.50, 0.66), 0.6 * of_.y);
            c = mix(c, vec3<f32>(1.0, 0.93, 0.8), 0.5 * of_.z);
            let path = pow(max(dot(normalize(vec3<f32>(rd.x, 0.0, rd.z)), S), 0.0), 60.0);
            c = mix(c, hex(0xfff0c0), path * 0.55);
        } else if (crop.w > 0.5) {
            // A field: one sheet for its crop, cut in long waved strips, on
            // the level of its tops whatever the plants between.
            let top = s.g.h + 0.9;
            var t = (top - P.eye.y) / min(rd.y, -0.02);
            if (!s.g.known || abs(t - s.t) > 12.0) { t = s.t; }
            OVER_T = t;
            TAG = 9999u;
            let q = P.eye.xyz + rd * t;
            let gold = crop.r > crop.g * 0.98;
            let v = (q.x + 0.42 * sin(q.z * 1.15 + 1.7 * floor(q.x / 3.0)) + 0.2 * sin(q.z * 0.31)) / 3.0;
            let k = floor(v);
            let f = v - k;
            let dv = max(length(vec2<f32>(P.right.x, 0.3)) * t * P.up.w / 3.0, 1e-5);
            let y = x + select(0.10, 0.20, gold) + 0.035 * (2.0 * f32(i32(k) & 1) - 1.0);
            c = mix(sheet(y), select(hex(0x6fa468), hex(0xeab458), gold), select(0.42, 0.66, gold));
            c *= mix(vec3<f32>(1.0), vec3<f32>(0.50, 0.50, 0.62), 0.62 * exp(-f / 0.16) * fall(0.15, 0.5, dv));
            c = mix(c, vec3<f32>(1.0, 0.95, 0.82), 0.55 * stroke((1.0 - f) / dv, 0.8 * unit_px()) * fall(0.10, 0.4, dv));
            if (meets(q + vec3<f32>(0.0, 1.3, 0.0), L, 400.0)) { c *= vec3<f32>(0.80, 0.82, 0.90); }
        } else if (laid(s)) {
            // Hills in sheets, one every few blocks up, each lying on the one
            // below: its cut edge light, its shadow under it.
            // (Fewer of them with the distance.)
            let level = max(log2(max(s.size * 7.0, 1e-4)), 0.0);
            let e = floor(level);
            let one = terrace(s, 7.0 * exp2(e));
            let two = terrace(s, 14.0 * exp2(e));
            let f = smoothstep(0.35, 0.65, level - e);
            c = sheet(x + 0.0022 * foot + mix(one.z, two.z, f));
            c *= mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.44, 0.58), mix(one.x, two.x, f));
            c = mix(c, mix(c, vec3<f32>(1.0, 0.95, 0.84), 0.62), mix(one.y, two.y, f));
            if (s.plant) { c = mix(c, sheet(x + 0.05 + 0.10 * step(s.base.g * 0.98, s.base.r)), 0.6); }
            // (Steps shade each other on a slope: only the shadows on flat ground.)
            if (!s.lit) { c *= mix(vec3<f32>(1.0), vec3<f32>(0.60, 0.74, 0.84), fall(0.25, 0.6, length(s.g.wide)) * fall(0.09, 0.2, s.size)); }
        } else {
            var y = x;
            if (s.kind == LEAF) {
                // Each tree one flat sheet.
                let of_ = stand(s.p.xz, 27.0);
                TAG = u32(of_.z);
                let there = distance(P.eye.xyz, vec3<f32>(of_.x, s.g.h, of_.y));
                y = clamp(log2(max(there, 8.0) / 22.0) * 0.125, 0.0, 0.88) * (0.72 + 0.40 * toward) - 0.07 + 0.12 * hash2(vec2<i32>(i32(of_.z), 8));
                c = sheet(y);
                if (s.size > 0.05) {
                    // Every tree cut out by itself, over the one behind.
                    TAG = 1u;
                    let u = unit_px();
                    let pointed = is_pointed(s);
                    let r = tree_at(s, px, select(10.0, 8.5, pointed), select(15.0, 26.0, pointed), pointed, vec2<f32>(2.5, 4.0) * u);
                    y = clamp(log2(max(r.far, 8.0) / 22.0) * 0.125, 0.0, 0.88) * (0.72 + 0.40 * toward) - 0.08 + 0.13 * r.id / 65535.0;
                    c = sheet(y);
                    if (r.d <= 0.0) { c = sheet(x - 0.02 + 0.10 * hash2(vec2<i32>(i32(stand(s.p.xz, 12.0).z), 4))); }
                    else {
                        c = mix(c, mix(c, vec3<f32>(1.0, 0.94, 0.80), 0.55), fall(0.6, 1.6, r.d / u) * smoothstep(8.0, 24.0, r.high / u));
                        // (A fold down the middle.)
                        if (r.o.x > 0.0) { c *= vec3<f32>(0.88, 0.92, 0.94); }
                    }
                    if (r.d <= 0.0) { return c; }
                    let deep = clamp(r.high * 0.10, 1.5, 9.0 * u);
                    c *= mix(vec3<f32>(1.0), vec3<f32>(0.45, 0.50, 0.62), 0.70 * smoothstep(-deep, deep * 0.4, r.front));
                }
                if (s.n.y > 0.5) { c = mix(c, vec3<f32>(1.0, 0.86, 0.66), 0.10 * fall(0.04, 0.10, s.size)); }
            } else {
                if (s.n.y > 0.5) { y += 0.13; } else if (abs(s.n.x) > 0.5) { y += 0.03; } else { y -= 0.05; }
                y += 0.20 * (luminance(s.base) - 0.45);
                c = mix(sheet(y), sky_sheet(0.15 + y), 0.62);
                if (!s.lit) { c *= vec3<f32>(0.80, 0.72, 0.84); }
            }
        }
    }
    return c * (1.0 + g * 0.055 + fibre * 0.045);
}

fn drawn_over(col: vec3<f32>, id: vec2<i32>, me: vec4<u32>, px: vec2<f32>, l: vec2<f32>, t0: f32) -> vec3<f32> {
    let u = unit_px();
    var own = in_crown(id, me, t0);
    var rim = Rim(own, 99.0);
    if (own.y == me.y) { rim = rounded(id, me); own = rim.cell; }
    let t = bitcast<f32>(own.y);
    var c = select(col, unpack_color(own.x), own.y != me.y || own.z != me.z);
    let kind = own.z >> 16u;
    let size = t * P.up.w;
    // (How much nearer another sheet is: more on far ground, all steps.)
    let least = select(select(1.0, 1.0 + 26.0 * size, kind == LAND), 0.8, kind == LEAF);
    // The soft shadow of what stands in front, cast down and to the side.
    let most = vec2<i32>(P.size.xy) - 1;
    let L = P.sun.xyz;
    let side = clamp(-dot(L, P.right.xyz) * 1.5, -1.0, 1.0);
    var shade = 0.0;
    var all = 0.0;
    for (var i = 0; i < 20; i++) {
        let a = f32(i) * 2.399963;
        let r = sqrt((f32(i) + 0.5) / 20.0);
        let o = (vec2<f32>(cos(a), sin(a)) * r * 9.0 + vec2<f32>(-side * 4.0, -5.0)) * u;
        let q = clamp(id + vec2<i32>(round(o)), vec2<i32>(0), most);
        let g = accum[(u32(q.y) * P.size.x + u32(q.x)) * 2u + 1u];
        let t2 = bitcast<f32>(g.y);
        let w = 1.0 - 0.6 * r;
        all += w;
        if ((g.z >> 16u) == SKY) { continue; }
        // (How much nearer it stands, against how far both are.)
        let same_ = (g.w >> 1u) == (own.w >> 1u);
        if (kind == LEAF && (g.z >> 16u) == LEAF && same_) { continue; }
        if (kind == LEAF && (g.z >> 16u) == THING && size > 0.06) { continue; }
        let gap = (min(t, 1e5) - t2) / ((0.6 + 0.02 * t2) * least);
        shade += w * smoothstep(1.0, 4.0, gap);
    }
    shade /= all;
    c *= mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.34, 0.52), shade * select(0.95, 0.55, kind == SKY));
    // The sheet's thickness: a light edge where it is cut.
    if (kind != SKY) {
        let g = cell_at(id - vec2<i32>(0, i32(max(round(1.3 * u), 1.0))));
        let gap = (bitcast<f32>(g.y) - t) / ((0.6 + 0.02 * t) * least);
        let same = kind == LEAF && (((g.z >> 16u) == LEAF && (g.w >> 1u) == (own.w >> 1u)) || ((g.z >> 16u) == THING && size > 0.06));
        if (rim.d < 90.0 && kind == LEAF) { c = mix(c, mix(c, vec3<f32>(1.0, 0.90, 0.74), 0.60), fall(0.4, 1.3, rim.d / u) * fall(0.05, 0.10, size)); }
        else if (!same) { c = mix(c, mix(c, vec3<f32>(1.0, 0.90, 0.74), 0.60), smoothstep(1.0, 3.0, gap) * fall(0.7, 2.0, size)); }
    }
    return c;
}

fn finished(c: vec3<f32>, px: vec2<f32>) -> vec3<f32> { return c; }
