// Ukiyo-e: a Japanese woodblock print, in many inks wiped into each other and
// no lines, or in one ink from paper to near black, with fine lines (`K.ink`).

const LINE: f32 = 0.55;
fn lined() -> bool { return K.ink != 0u; }

const KEY: vec3<f32> = vec3<f32>(0.13, 0.16, 0.25);

fn paper() -> vec3<f32> { return hex(0xf0e2c2); }

fn print_ink(k: i32) -> vec3<f32> {
    // (Six inks for all there is: green, straw, brown, slate, paper, red.)
    var c = array<u32, 14>(0x86a06e, 0xdcb977, 0x8f6248, 0x8b9aa0, 0x47647c, 0xf6eeda, 0xdcb977, 0x8f6248, 0xbf5540, 0x47647c, 0xbf5540, 0xdcb977, 0x4d7568, 0xf6eeda);
    return hex(c[k]);
}

// A bank of cloud in flat bars with round ends, level on the image: over 0
// inside, as far as the edge.
fn cloud_bars(rd: vec3<f32>, from_: f32) -> f32 {
    let a = atan2(rd.x, -rd.z) - from_;
    var best = -1.0;
    for (var row = 0; row < 4; row++) {
        let r = f32(row);
        let turns = floor(6.2831853 / (1.15 + 0.2 * r));
        let w = 6.2831853 / turns;
        let c0 = floor(a / w + 0.37 * r);
        for (var n = -1; n <= 1; n++) {
            let c = c0 + f32(n);
            let cell = i32(c - floor(c / turns) * turns);
            let id = vec2<i32>(cell, row * 7);
            if (hash2(id + 300) < 0.25) { continue; }
            let y = 0.085 + r * 0.080 + 0.03 * (hash2(id + 41) - 0.5);
            let o = flat_from(rd, heading((c - 0.37 * r + 0.3 + 0.4 * hash2(id + 11)) * w + from_, y));
            if (abs(o.y) > 0.06) { continue; }
            for (var j = 0; j < 3; j++) {
                let own = id + vec2<i32>(0, j);
                let half = w * (0.05 + 0.13 * hash2(own + 23));
                let h = 0.0100 + 0.0035 * hash2(own + 5);
                let q = vec2<f32>(o.x - (hash2(own + 71) - 0.5) * 0.26 * w, o.y - (f32(j) - 1.0) * 0.0165);
                best = max(best, h - length(vec2<f32>(max(abs(q.x) - half, 0.0) * 0.8, q.y)));
            }
        }
    }
    return best;
}

fn drawn_sky(rd: vec3<f32>) -> vec3<f32> {
    let px = pixel_wide();
    let u = unit_px();
    let e = asin(clamp(rd.y, -1.0, 1.0));
    let a = atan2(rd.x, -rd.z);
    let night = P.history.w != 0u;
    var col = paper();
    let low = low_sun();
    // Wiped colour: red at the foot, blue at the top, paper between.
    let foot = select(mix(hex(0xb9d2cc), hex(0xe2734d), low), hex(0x54708c), night);
    col = mix(col, foot, 0.92 * pow(fall(-0.02, 0.26, e), 1.2));
    col = mix(col, mix(hex(0xf0c987), col, 0.35), low * smoothstep(0.10, 0.2, e) * fall(0.2, 0.36, e) * 0.6);
    let top = 0.25 + 0.012 * sin(a * 2.0 + 1.0);
    col = mix(col, hex(0x86a9b3), smoothstep(top - 0.12, top + 0.10, e) * 0.85);
    col = mix(col, hex(0x1f4670), smoothstep(top + 0.02, top + 0.26, e));
    if (night) { col = mix(col, hex(0x1b3254), 0.72); }
    // The sun, whole and red, wiped lighter at its foot.
    let S = P.sun.xyz;
    let disc = flat_from(rd, S);
    let off = length(disc);
    let R = 0.078;
    let face = mix(hex(0xc93a2b), hex(0xe8744a), smoothstep(0.4, -1.0, disc.y / R));
    col = mix(col, select(face, paper(), night), clamp((R - off) / px + 0.5, 0.0, 1.0));
    // Bars of cloud.
    let c = cloud_bars(rd, atan2(S.x, -S.z) - 0.6);
    let cloud = mix(hex(0xf7ecd4), foot, 0.10 + 0.25 * fall(0.0, 0.25, e));
    col = mix(col, cloud, clamp(c / px + 0.5, 0.0, 1.0));
    col = mix(col, KEY, stroke(c / px, 0.42 * u) * 0.30);
    // The plank's grain in the wiped colour.
    let knot = 0.02 * sin(a * 3.0) + 0.008 * sin(a * 7.0 + 1.0);
    let rings = noise2(vec2<f32>((e + knot) * 210.0, a * 5.0)) - 0.5;
    return col * (1.0 + rings * 0.075);
}

fn drawn_water(s: Seen, rd: vec3<f32>) -> vec3<f32> {
    let u = unit_px();
    if (abs(s.n.y) < 0.5) {
        let along = dot(s.p, vec3<f32>(abs(s.n.z), 0.0, abs(s.n.x)));
        let strand = noise2(vec2<f32>(along * 7.0, s.p.y * 0.3));
        return select(select(hex(0x5f93ab), hex(0xf3ead2), strand > 0.55), hex(0x2f5f88), strand < 0.3);
    }
    // Pale at the shore, then blue wiped deeper; the far water darkest.
    let deep = max(s.depth, 0.0);
    var col = mix(hex(0xbfd3c4), hex(0x6d9fb0), smoothstep(0.2, 2.2, deep));
    col = mix(col, hex(0x2d608c), smoothstep(1.5, 7.0, deep));
    col = mix(col, hex(0x1c4470), smoothstep(6.0, 22.0, deep) * 0.7);
    col = mix(col, hex(0x1b3f69), smoothstep(300.0, 2500.0, s.t) * 0.85);
    // Waves: scales of three arcs, in drifts; the crests of some of paper.
    let level = max(log2(max(s.size * 9.0 / max(abs(rd.y), 0.045), 1e-4)), 0.0);
    let k = floor(level);
    let f = level - k;
    for (var i = 0; i < 2; i++) {
        let w = 2.0 * exp2(k + f32(i));
        let on = select(f, 1.0 - f, i == 0);
        // (Longer across the view than toward it, whatever the turn.)
        let q0 = s.p.xz / w;
        let q = vec2<f32>(q0.x * 0.8 + q0.y * 0.6, -q0.x * 0.6 + q0.y * 0.8) + (vec2<f32>(noise2(q0 * 0.21), noise2(q0 * 0.21 + 9.0)) - 0.5) * 1.6;
        let dq = max(per_px(s, vec2<f32>(0.8, 0.6) / w), per_px(s, vec2<f32>(-0.6, 0.8) / w));
        let drift = noise2(q0 * vec2<f32>(0.13, 0.17) + 4.0) * 0.65 + noise2(q0 * 0.41 + 11.0) * 0.35;
        let open = smoothstep(0.30, 0.42, drift) * on * smoothstep(0.42, 0.20, dq);
        if (open <= 0.0) { continue; }
        // The scales of the rows in front lie over those behind.
        var line = 0.0;
        var crest = 0.0;
        for (var j = 0; j < 3; j++) {
            let row = floor(q.y * 2.0) + f32(j);
            let o = vec2<f32>(fract(q.x + select(0.0, 0.5, (i32(row) & 1) == 0)) - 0.5, q.y - row * 0.5 + 0.5);
            let r = length(o);
            if (j == 0 || r < 0.5) { line = 0.0; crest = 0.0; }
            if (r > 0.52) { continue; }
            line = max(max(stroke((r - 0.49) / dq, 0.55 * u), stroke((r - 0.35) / dq, 0.40 * u)), stroke((r - 0.21) / dq, 0.40 * u));
            crest = smoothstep(0.40, 0.43, r) * step(0.56, drift) * step(r, 0.49);
        }
        col = mix(col, hex(0xf1e8d0), crest * open * 0.9);
        col = mix(col, hex(0xe6e4cf), line * open * 0.72);
    }
    // Foam, a scalloped edge along the shore.
    let lap = 0.22 + 0.16 * abs(sin(s.p.x * 1.1 + 2.0 * noise2(s.p.xz * 0.3))) + 0.16 * abs(sin(s.p.z * 1.3));
    if (deep < lap && s.size < 0.6) { col = hex(0xf6eed8); }
    return col;
}

fn picture(s0: Seen, L: vec3<f32>, rd: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    var s = s0;
    var col: vec3<f32>;
    let u = unit_px();
    if (s.kind == SKY) {
        col = drawn_sky(rd);
    } else if (s.kind == WATER) {
        col = drawn_water(s, rd);
    } else if (s.kind == LAMP || s.window) {
        col = select(hex(0xf6e6b4), hex(0xf2b648), low_sun() > 0.3 || s.kind == LAMP);
    } else {
        let over = s.p.y - P.media.y;
        if (s.kind == LEAF && !s.plant) {
            // Woods: one ink a stand, wiped dark at its foot.
            let of_ = stand(s.p.xz, 13.0);
            TAG = u32(of_.z);
            col = mix(hex(0x3f6a66), hex(0x5f8a6c), step(0.5, hash2(vec2<i32>(i32(of_.z), 3))));
            col = mix(col, hex(0x24475c), 0.55 * fall(0.0, 11.0, s.p.y - s.g.h) * f32(s.g.known));
            if (s.n.y > 0.5 && K.ink > 0u) { col = mix(col, hex(0xa9b06c), 0.30 * fall(0.05, 0.14, s.size)); }
            if (K.ink == 0u) {
                // Wiped from a lit crest to a deep foot, no edge to it.
                let up = clamp((s.p.y - s.g.h) / 16.0, 0.0, 1.0);
                col = mix(hex(0x1f3d50), mix(hex(0x4a7a72), hex(0xa9b87e), hash2(vec2<i32>(i32(of_.z), 3)) * 0.6), smoothstep(0.0, 1.0, up));
            }
        } else {
            var k = kind_of(s.base);
            if (k == 4 || k == 9) { k = built_kind(s); }
            col = print_ink(k);
            // (Snow strewn over far rock is a paler rock, not specks.)
            if (k == 5 && s.kind == LAND) { col = mix(col, print_ink(3), 1.0 * smoothstep(0.12, 0.3, s.size)); }
            if (laid(s) || s.plant) {
                if (!is_ground(s) && !s.plant) { col = print_ink(3); }
                if (k == 0 || k == 12 || s.plant) {
                    let place = noise2(s.p.xz / 47.0 + 3.0) * 0.7 + noise2(s.p.xz / 13.0) * 0.3;
                    col = mix(hex(0xa9ad70), hex(0x82996b), smoothstep(0.42, 0.52, place));
                    if (s.plant && !(s.base.g > s.base.r * 1.04)) { col = select(hex(0xd9b25c), hex(0xc2503a), s.base.r > s.base.g * 1.5); }
                    if (s.plant && s.detail < 0.86 && s.size < 0.06) { col *= 0.82; }
                }
                if (s.g.known) {
                    // Hills wiped from a dark crest to a pale foot.
                    let n = lie_of(s);
                    let away = smoothstep(0.04, -0.25, dot(n, L) - L.y + 0.05 * (noise2(s.p.xz / 9.0) - 0.5));
                    col = mix(col, hex(0x5d7f6f), away * 0.55);
                    let high = smoothstep(14.0, 95.0, over + 8.0 * noise2(s.p.xz / 25.0));
                    col = mix(col, hex(0x3b6678), high * 0.75);
                    if (K.ink == 0u) { col = mix(mix(col, hex(0xb9bfae), 0.30 * high * (1.0 - away)), hex(0x24405a), away * 0.6); }
                }
            } else {
                // What is built: a flat colour for each side.
                if (abs(s.n.x) > 0.5) { col = mix(col, hex(0x5a5d78), 0.16); } else if (abs(s.n.z) > 0.5) { col = mix(col, hex(0x43507a), 0.34); }
                if (dot(s.n, L) > 0.1 && s.lit) { col = mix(col, paper(), 0.14); }
                col = mix(col, KEY, fall(0.70, 0.86, s.detail) * fall(0.03, 0.06, s.size) * 0.45);
            }
        }
        if (!s.lit && s.kind != LEAF) { col = mix(col, hex(0x4d6480), 0.26); }
        // Mist between the hills, wiped upward from their feet, in tongues.
        let tongue = 26.0 * (noise2(vec2<f32>(s.p.x + s.p.z, s.p.x - s.p.z) / vec2<f32>(260.0, 90.0)) - 0.35);
        let mist = smoothstep(90.0, 420.0, s.t) * fall(0.0, 34.0, over - tongue);
        let far = 1.0 - exp(-pow(s.t / 1500.0, 1.5));
        col = mix(col, hex(0x6f95a6), far * 0.75);
        col = mix(col, mix(paper(), hex(0xeeb48c), low_sun() * 0.45), mist * 0.92);
        if (K.ink == 0u) {
            // The evening over all of it, deeper toward the feet of things.
            let dusk = fall(-4.0, 24.0, over);
            col = mix(col, col * vec3<f32>(1.10, 0.98, 0.86), low_sun() * (1.0 - dusk));
            col = mix(col, col * vec3<f32>(0.62, 0.74, 0.98), (0.35 + 0.4 * low_sun()) * dusk);
        }
    }
    if (K.ink > 0u) { col = one_ink(col, s, rd); }
    // The ink a little uneven, the paper's fibres through it.
    let g = grain_of(s, rd, 2.2) - 0.5;
    let wide = grain_of(s, rd, 60.0) - 0.5;
    return mix(col, paper(), clamp(g * 0.24 + wide * 0.10, 0.0, 0.3)) * (1.0 + g * 0.05);
}

// Printed in one ink alone, from paper to its darkest, but for the sun and
// the lights, in another.
struct Ink {
    tones: array<u32, 5>,
    other: u32,
}

fn ink_of(k: u32) -> Ink {
    switch (k) {
        // Sumi: soot black, a vermilion seal.
        case 2u: { return Ink(array<u32, 5>(0x17171a, 0x3f3e40, 0x7f7c78, 0xc3bcae, 0xf4ebd4), 0xc4402f); }
        // Indigo steeped long: dark, the lights in gold.
        case 3u: { return Ink(array<u32, 5>(0x0a1026, 0x17224a, 0x33457a, 0x7f8fb0, 0xe9e3d2), 0xe3a43c); }
        // Vermilion, the lights in gold.
        case 4u: { return Ink(array<u32, 5>(0x3d1016, 0x8c2a22, 0xcf5b3e, 0xecb08c, 0xf8ecd2), 0xe8b04a); }
        // Moss, a plum red.
        case 5u: { return Ink(array<u32, 5>(0x142a1f, 0x355a3a, 0x71905a, 0xbfcb9c, 0xf4ecd0), 0xc2503a); }
        // Prussian blue, a red sun.
        default: { return Ink(array<u32, 5>(0x10233f, 0x1f4a7c, 0x5a87ae, 0xaec6d0, 0xf4ebd4), 0xc4402f); }
    }
}

fn one_ink(c: vec3<f32>, s: Seen, rd: vec3<f32>) -> vec3<f32> {
    let ink = ink_of(K.ink);
    let night = P.history.w != 0u;
    var v = luminance(c);
    if (s.kind == SKY) {
        let e = asin(clamp(rd.y, -1.0, 1.0));
        v = mix(0.96, 0.50, smoothstep(0.05, 0.42, e)) - 0.16 * fall(-0.02, 0.10, e);
        if (night) { v = mix(0.46, 0.20, smoothstep(-0.02, 0.30, e)); }
        if (cloud_bars(rd, atan2(P.sun.x, -P.sun.z) - 0.6) > 0.0) { return mix(hex(ink.tones[4]), hex(ink.tones[3]), f32(night) * 0.7); }
        if (length(flat_from(rd, P.sun.xyz)) < 0.0785) { return select(hex(ink.other), hex(ink.tones[4]), night); }
    } else if (s.kind == LAMP || s.window) { return mix(hex(ink.other), vec3<f32>(1.0, 0.72, 0.42), 0.16); }
    v = clamp((v - 0.12) * 1.28, 0.0, 1.0);
    // (By night, pale walls a tone above the meadow they stand on.)
    if (night && s.kind != SKY) { v = v * 0.80 + 0.17 * f32(s.kind == THING && !laid(s)) * smoothstep(0.40, 0.50, v); }
    var t = ink.tones;
    let y = v * 3.999;
    let k = i32(y);
    // (Blocks of ink, wiped a little into each other.)
    return mix(hex(t[k]), hex(t[k + 1]), smoothstep(0.25, 0.75, fract(y)));
}

fn drawn_over(col: vec3<f32>, id: vec2<i32>, me: vec4<u32>, px: vec2<f32>, l: vec2<f32>, t: f32) -> vec3<f32> {
    let far = exp(-min(t, 1e5) / 900.0);
    let kind = me.z >> 16u;
    let size = t * P.up.w;
    let cell = in_crown(id, me, t);
    let base = select(col, unpack_color(cell.x), cell.y != me.y);
    if (cell.y == me.y) {
        let rim = rounded(id, me);
        if (rim.d < 90.0) {
            let c = select(col, unpack_color(rim.cell.x), rim.cell.y != me.y || rim.cell.z != me.z);
            let line = stroke(rim.d / unit_px(), 0.75) * 0.75;
            if (K.ink == 0u) { return c; }
            return mix(c, hex(ink_of(K.ink).tones[0]), min(line, 0.95));
        }
    }
    // Without lines in many inks, with fine ones in one.
    if (K.ink == 0u || cell.y != me.y) { return base; }
    var ink = max(l.x * (0.45 + 0.4 * far), l.y * 0.45 * far) * select(1.0, 0.4, (me.w & 1u) == 1u);
    if (kind == LAND && size > 0.05) { ink = ends(id, me, t, unit_px(), 5.0 + 30.0 * size) * 0.7; }
    if (kind == LEAF) { ink = ends(id, me, t, unit_px(), 3.0 + 5.0 * size) * 0.75 * fall(0.5, 1.6, size); }
    return mix(base, hex(ink_of(K.ink).tones[0]), ink);
}

fn finished(c: vec3<f32>, px: vec2<f32>) -> vec3<f32> { return c; }
