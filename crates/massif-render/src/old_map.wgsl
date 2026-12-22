// Old Map: an engraved map on parchment, tinted by hand. Houses in white
// paper and close hatching, woods in four washes, slopes in hachures.

const LINE: f32 = 1.0;
fn lined() -> bool { return true; }

const SEPIA: vec3<f32> = vec3<f32>(0.24, 0.135, 0.075);

fn parchment(s: Seen, rd: vec3<f32>) -> vec3<f32> {
    let g = grain_of(s, rd, 3.0) - 0.5;
    let blot = grain_of(s, rd, 150.0);
    let stain = grain_of(s, rd, 420.0);
    var c = mix(hex(0xe9d6a8), hex(0xd8bc86), smoothstep(0.35, 0.8, blot) * 0.7);
    c = mix(c, hex(0xc09a62), smoothstep(0.62, 0.86, stain) * 0.45);
    return c * (1.0 + g * 0.07);
}

// Strokes laid down the slope, one to a cell of the ground, thicker the
// steeper and on the side away from the light.
fn hachures(s: Seen, L: vec3<f32>, w: f32, u: f32) -> f32 {
    let c0 = floor(s.p.xz / w);
    var ink = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = c0 + vec2<f32>(f32(x), f32(y));
            let id = vec2<i32>(c);
            let mid = (c + 0.5 + 0.7 * (vec2<f32>(hash2(id + 17), hash2(id + 53)) - 0.5)) * w;
            let g = ground_at(mid);
            if (!g.known) { continue; }
            let steep = length(g.wide);
            if (steep < 0.10) { continue; }
            let dir = g.wide / steep;
            let o = s.p.xz - mid;
            let along = dot(o, dir) / w;
            let bend = 0.06 * w * sin(along * 3.0 + hash2(id + 5) * 6.0);
            let across = dot(o, vec2<f32>(-dir.y, dir.x)) + bend;
            let long = 0.62 + 0.45 * hash2(id + 91);
            let shade = clamp(0.5 - 1.2 * dot(normalize(vec3<f32>(-g.wide.x, 1.0, -g.wide.y)) - vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(L.x, 0.0, L.z)), 0.12, 1.0);
            // Thick at the top of the slope, drawn out to nothing below.
            let taper = clamp(0.35 + along / long * 0.65 + 0.3, 0.0, 1.0) * step(abs(along), long);
            let half = (0.25 + 1.5 * smoothstep(0.10, 0.9, steep) * shade) * taper * u;
            let d = per_px(s, vec2<f32>(-dir.y, dir.x));
            ink = max(ink, stroke(across / max(d, 1e-6), half) * step(0.02, taper));
        }
    }
    return ink;
}

fn strokes(v: f32, dv: f32, half: f32) -> f32 {
    return stroke(off_line(v, 1.0, dv), half) * smoothstep(2.2, 4.5, 1.0 / max(dv, 1e-6) / unit_px());
}

// How much of a pixel is bright by night: the moon and the stars.
var<private> BRIGHT: f32 = 0.0;

fn night() -> bool { return P.history.w != 0u; }

// Stars of eight points, one half of each cut dark: x the ink, y how much of
// one is here, z the bare paper round them.
fn stars(rd: vec3<f32>, b: f32, e: f32, from_: f32) -> vec3<f32> {
    let u = unit_px();
    let px = pixel_wide();
    let w = 6.2831853 / 24.0;
    let tall = 0.17;
    let c0 = vec2<f32>(floor(b / w), floor(e / tall));
    var out = vec3<f32>(0.0);
    for (var i = 0; i < 9; i++) {
        let c = c0 + vec2<f32>(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let id = vec2<i32>(i32(c.x - 24.0 * floor(c.x / 24.0)), i32(c.y) + 60);
        if (c.y < 0.0 || hash2(id) < 0.30) { continue; }
        let q = flat_from(rd, heading((c.x + 0.2 + 0.6 * hash2(id + 3)) * w + from_, (c.y + 0.3 + 0.5 * hash2(id + 9)) * tall));
        let big = 0.0075 + 0.013 * pow(hash2(id + 21), 2.0);
        let r = length(q);
        if (r > big * 2.0) { continue; }
        let long = abs(q);
        let slant = abs(vec2<f32>(q.x + q.y, q.x - q.y)) * 0.7071;
        // To the edge of its four long points, or of the four between them.
        let four = big - min(long.x * 4.2 + long.y, long.y * 4.2 + long.x);
        let more = big * 0.62 - min(slant.x * 3.4 + slant.y, slant.y * 3.4 + slant.x);
        let d = max(four * 0.23, more * 0.28) / px;
        out.z = max(out.z, fall(1.1, 1.9, r / big));
        out.y = max(out.y, clamp(d + 0.5, 0.0, 1.0));
        out.x = max(out.x, stroke(d, 0.5 * u));
        let cut = select(q.x * q.y > 0.0, long.y > long.x, more > four);
        if (d > 0.0 && cut) { out.x = max(out.x, 0.55 * smoothstep(2.0, 5.0, big / px)); }
    }
    return out;
}

// The moon, a crescent with a face in it looking over the rest of the disc:
// x the ink, y how much of the crescent is here, z of the disc.
fn moon(q: vec2<f32>, R: f32) -> vec3<f32> {
    let u = unit_px();
    let px = pixel_wide() / R;
    let p = q / R;
    let r = length(p);
    if (r > 1.75) { return vec3<f32>(0.0); }
    let y = p.y;
    // Brow, nose, lips and chin along the inner edge.
    var edge = -0.50 * sqrt(max(1.0 - y * y, 0.0)) + 0.10;
    edge += 0.30 * smoothstep(0.42, 0.02, y) * smoothstep(-0.07, 0.02, y);
    edge += 0.05 * exp(-pow((y - 0.48) / 0.12, 2.0));
    edge += 0.13 * exp(-pow((y + 0.21) / 0.055, 2.0)) + 0.11 * exp(-pow((y + 0.35) / 0.055, 2.0));
    edge += 0.20 * exp(-pow((y + 0.60) / 0.13, 2.0));
    let inside = min(1.0 - r, (edge - p.x) * 0.85) / px;
    let disc = (1.0 - r) / px;
    var ink = 0.0;
    if (inside > 0.0) {
        // An eye, its brow, the corner of the mouth, the cheek's strokes.
        let eye = p - vec2<f32>(-0.42, 0.20);
        ink = max(ink, stroke((length(eye * vec2<f32>(1.0, 1.5)) - 0.12) / px, 0.6 * u) * step(-0.02, eye.y + 0.35 * eye.x));
        ink = max(ink, clamp((0.045 - length(eye - vec2<f32>(0.03, 0.02))) / px + 0.5, 0.0, 1.0));
        ink = max(ink, stroke((length(eye * vec2<f32>(1.0, 1.2) + vec2<f32>(0.0, 0.06)) - 0.26) / px, 0.7 * u) * step(0.12, eye.y) * step(abs(eye.x), 0.17));
        ink = max(ink, stroke((y + 0.285 - 0.10 * pow(p.x - edge, 2.0)) / px, 0.6 * u) * step(-0.24, p.x - edge));
        let back = smoothstep(0.62, 0.98, r) * step(p.x, -0.1);
        ink = max(ink, stroke(off_line((p.x + p.y) * 9.0, 1.0, 12.7 * px), 0.4 * u) * back);
    } else if (disc > 0.0) {
        ink = stroke(off_line((p.x - p.y) * 9.0, 1.0, 12.7 * px), 0.55 * u);
    } else {
        // Short rays all round.
        let turn = atan2(p.y, p.x) / 6.2831853 * 40.0;
        let side = (turn - round(turn)) / 40.0 * 6.2831853 * r;
        let long = select(1.34, 1.58, (i32(round(turn)) & 1) == 0);
        ink = stroke(side / px, 0.55 * u) * step(1.14, r) * step(r, long);
    }
    ink = max(ink, max(stroke(inside, 0.8 * u) * step(r, 1.0), stroke(disc, 0.7 * u)));
    return vec3<f32>(ink, clamp(inside + 0.5, 0.0, 1.0), clamp(disc + 0.5, 0.0, 1.0));
}

fn drawn_sky(s: Seen, rd: vec3<f32>) -> vec3<f32> {
    let u = unit_px();
    let px = pixel_wide();
    var c = parchment(s, rd);
    let e = asin(clamp(rd.y, -1.0, 1.0));
    let S = P.sun.xyz;
    var b = atan2(rd.x, -rd.z) - atan2(S.x, -S.z);
    b = b - 6.2831853 * round(b / 6.2831853);
    let o_sun = flat_from(rd, S);
    let off = length(o_sun);
    // The burin's lines, level, closer toward the top; none by the sun.
    let R = 0.062;
    // (What wavers is level right behind, where the bearing starts again.)
    let behind = smoothstep(2.5, 3.05, abs(b));
    let v = pow(max(e, 0.0) + 0.02, 0.8) * 118.0 + 0.5 * mix(noise2(vec2<f32>(b * 7.0, e * 9.0)), 0.5, behind);
    let dv = 118.0 * 0.8 * pow(max(e, 0.0) + 0.02, -0.2) * px;
    let thick = 0.12 + 0.75 * smoothstep(0.12, 0.62, e + 0.10 * (noise2(vec2<f32>(b * 3.0, e * 6.0)) - 0.5) * (1.0 - behind));
    var ink = strokes(v, dv, thick * u) * smoothstep(R * 2.7, R * 4.6, off) * smoothstep(0.06, 0.16, e);
    if (night()) {
        // Close lines down to the hills, and others across them higher up.
        ink = strokes(v, dv, (0.55 + 0.45 * smoothstep(0.0, 0.5, e)) * u);
        ink = max(ink, strokes(b * 104.0 + e * 130.0, 166.0 * px, 0.45 * u) * smoothstep(0.10, 0.34, e + 0.08 * (noise2(vec2<f32>(b * 4.0, e * 5.0)) - 0.5) * (1.0 - behind)));
        ink *= smoothstep(R * 1.7, R * 2.3, off);
        let star = stars(rd, b, e, atan2(S.x, -S.z)) * smoothstep(R * 2.4, R * 2.8, off);
        BRIGHT = star.y;
        c = mix(c, hex(0xf6e8bd), star.y);
        ink = max(ink * (1.0 - star.z), star.x);
    }
    // Clouds in heaps of curls, their undersides hatched.
    let more = -0.09 + 0.16 * P.clouds.x - 0.6 * smoothstep(2.1, 3.05, abs(b)) - 0.8 * fall(0.16, 0.36, length(vec2<f32>(b, max(e - S.y, 0.0) * 1.5)));
    for (var i = 1; i >= 0; i--) {
        let far = f32(i);
        let q = cloud_shape(b, e, far) + more;
        let d = 0.35 * px * max(u, 1.0) + 1e-5;
        let g = vec2<f32>(cloud_shape(b + d, e, far) + more - q, cloud_shape(b, e + d, far) + more - q) / d;
        let away = q / max(length(g) * px, 1e-6);
        if (q > 0.0) {
            ink = 0.0;
            BRIGHT = 0.0;
            c = mix(c, hex(0xf0e0b8), 0.55);
            let turn = (b * 1.0 - e * 1.6) * 95.0;
            ink = strokes(turn, 95.0 * 1.9 * px, 0.42 * u) * smoothstep(0.05, 0.24, q - 0.9 * g.y * 0.02) * step(0.0, g.y + 2.0);
            ink = max(ink, stroke((q - 0.13) / max(length(g) * px, 1e-6), 0.5 * u) * step(0.5, noise2(vec2<f32>(b, e) * 40.0)));
        }
        ink = max(ink, stroke(away, 0.85 * u));
    }
    if (night()) {
        let m = moon(o_sun, R * 1.12);
        c = mix(c, hex(0xf6e8bd), m.y);
        BRIGHT = max(BRIGHT * (1.0 - m.z), m.y);
        ink = max(ink * (1.0 - m.z), m.x);
    } else if (off < 0.5) {
        // The sun: a ring, rays straight and waved in turn.
        let o = o_sun;
        let r = length(o);
        let turn = atan2(o.y, o.x) / 6.2831853 * 32.0;
        let n = i32(floor(turn + 0.5));
        let waved = (n & 1) == 0;
        let side = (turn - round(turn)) / 32.0 * 6.2831853 * r + select(0.0, 0.0045 * sin(r / R * 9.0), waved);
        let long = select(2.0, 2.55, waved) * R;
        let half = R * 0.10 * clamp((long - r) / (long - R), 0.0, 1.0);
        if (r < long * 1.02) {
            if (r > R * 1.12) {
                let edge = (half - abs(side)) / px;
                if (edge > 0.0 && waved) { c = mix(c, hex(0xc9713a), 0.6); }
                ink = max(ink * step(edge, 0.0), stroke(edge, 0.55 * u) * step(r, long));
            } else {
                c = mix(c, hex(0xe0a04c), 0.75);
                ink = strokes((o.x + o.y) / R * 7.0, 9.9 / R * px, 0.35 * u) * step(0.15 * R, o.x - o.y);
            }
            ink = max(ink, max(stroke((r - R) / px, 0.9 * u), stroke((r - R * 1.12) / px, 0.5 * u)));
        }
    }
    return mix(c, SEPIA, ink * 0.85);
}

fn drawn_water(s: Seen, rd: vec3<f32>) -> vec3<f32> {
    let u = unit_px();
    var c = mix(parchment(s, rd), hex(0x9fb4a0), 0.34);
    if (abs(s.n.y) < 0.5) { return mix(c, SEPIA, 0.6 * step(0.62, noise2(vec2<f32>((s.p.x + s.p.z) * 7.0, s.p.y * 0.2)))); }
    let deep = max(s.depth, 0.0);
    c = mix(c, hex(0x7fa09a), 0.55 * fall(0.3, 5.0, deep));
    // Lines along the shore, wider apart the farther out.
    let slope = s.g.slope;
    let v = sqrt(deep + 0.05) * 3.4;
    let dv = max(per_px(s, slope), 1e-5) * 3.4 * 0.5 / sqrt(deep + 0.05);
    var ink = strokes(v, dv, (0.75 - 0.10 * min(v, 5.0)) * u) * fall(5.0, 8.0, v) * f32(s.g.known) * smoothstep(0.02, 0.08, length(slope));
    // Out at sea, the level strokes of the burin, swelling and broken.
    let level = max(log2(max(s.size * 7.0, 1e-4)), -2.0);
    let k = floor(level);
    let f = level - k;
    for (var i = 0; i < 2; i++) {
        let w = exp2(k + f32(i));
        let q = s.p.xz / w;
        let turn = vec2<f32>(0.28, 0.96);
        let sway = 0.35 * sin(dot(q, vec2<f32>(0.96, -0.28)) * 0.55 + 4.0 * noise2(q * 0.09));
        let y = dot(q, turn) + sway;
        let dy = per_px(s, turn / w) * 1.15;
        let swell = noise2(vec2<f32>(dot(q, vec2<f32>(0.96, -0.28)) * 0.11, floor(y + 0.5) * 7.7));
        let line = strokes(y, dy, 0.8 * smoothstep(0.34, 0.8, swell) * u) * step(0.34, swell);
        ink = max(ink, line * select(f, 1.0 - f, i == 0) * smoothstep(2.0, 7.0, deep));
    }
    return mix(c, SEPIA, ink * 0.72);
}

fn picture(s: Seen, L: vec3<f32>, rd: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    let c = by_day(s, L, rd, px);
    if (!night() || s.kind == LAMP || s.window) { return c; }
    // By night, the sheet steeped in tea.
    return mix(c * vec3<f32>(0.56, 0.47, 0.40), c, BRIGHT);
}

fn by_day(s: Seen, L: vec3<f32>, rd: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    if (s.kind == SKY) { return drawn_sky(s, rd); }
    if (s.kind == WATER) { return drawn_water(s, rd); }
    let u = unit_px();
    var c = parchment(s, rd);
    var ink = 0.0;
    let far = fall(0.5, 1.4, s.size);
    let away = exp(-s.t / 1300.0);
    if (s.kind == LAMP) { return mix(c, hex(0xe0a04c), 0.8); }
    if (s.window) { return mix(c, select(SEPIA, hex(0xf6bf4a), night()), 0.85); }
    var across = normalize(vec3<f32>(1.0, 0.0, -1.0));
    if (abs(s.n.y) < 0.5) { across = normalize(vec3<f32>(0.5 * s.n.z, 1.0, 0.5 * s.n.x)); }
    if (laid(s)) {
        // Tinted by hand: green low down, ochre above.
        let over = s.p.y - P.media.y;
        let tint = mix(hex(0xb9b877), hex(0xd6a566), smoothstep(8.0, 60.0, over + 14.0 * noise2(s.p.xz / 40.0)));
        c = mix(c, tint, 0.42 * (0.6 + 0.8 * noise2(s.p.xz / 23.0)) );
        let level = max(log2(max(s.size * 15.0, 1e-4)), 0.5);
        let k = floor(level);
        let f = level - k;
        ink = hachures(s, L, exp2(k), u) * (1.0 - f);
        ink = max(ink, hachures(s, L, exp2(k + 1.0), u) * f);
        ink *= 0.35 + 0.65 * away;
        // Tufts of the meadow and rows of the fields, a few strokes.
        if (s.plant) {
            let crop = s.base.r > s.base.g * 0.98;
            c = mix(c, select(hex(0xa9ab6a), hex(0xd2963a), crop), select(0.45, 0.62, crop));
            ink = max(ink, fall(0.80, 0.92, s.detail) * fall(0.035, 0.09, s.size) * 0.65);
        }
        if (!s.lit) { ink = max(ink, hatch(s, across, 5.5, 0.38) * 0.55 * far); }
    } else if (s.kind == LEAF) {
        // Each stand its own wash, wet at the foot, and no line in it.
        let of_ = stand(s.p.xz, 15.0);
        TAG = u32(of_.z);
        var wash = array<vec3<f32>, 4>(hex(0x7f9150), hex(0x5c7f63), hex(0xb39a4c), hex(0x4f6b4a));
        let pick = hash2(vec2<i32>(i32(of_.z), 5));
        c = mix(c, wash[i32(pick * 3.999)], 0.72);
        if (s.g.known) { c = mix(c, hex(0x33422c), 0.55 * fall(0.0, 10.0, s.p.y - s.g.h)); }
        if (s.n.y > 0.5) { c = mix(c, hex(0xe9d6a8), 0.16 * fall(0.05, 0.14, s.size)); }
    } else {
        let k = built_kind(s);
        let turned = dot(s.n, L) < 0.12;
        let roof = is_roof(k);
        // Walls left as white paper, roofs and timber cut close.
        if (roof) {
            ink = hatch(s, across, 3.4, 0.80);
            c = mix(c, SEPIA, select(0.16, 0.40, turned));
        } else if (k == 2 || k == 7) {
            c = mix(c, SEPIA, select(0.52, 0.72, turned));
        } else {
            c = mix(c, hex(0xfbf1d6), 0.88);
            if (turned) { ink = hatch(s, across, 5.0, 0.40) * 0.6 * far; }
        }
        if (!s.lit && !roof) { ink = max(ink, hatch(s, normalize(across.zyx * vec3<f32>(1.0, 1.0, -1.0) + vec3<f32>(0.0, 0.3, 0.0)), 5.0, 0.4) * 0.7 * far); }
        ink = max(ink, fall(0.68, 0.86, s.detail) * fall(0.03, 0.07, s.size) * 0.55);
    }
    let pale = 1.0 - away;
    return mix(mix(c, parchment(s, rd), 0.35 * pale), SEPIA, clamp(ink, 0.0, 1.0) * 0.86);
}

fn drawn_over(col: vec3<f32>, id: vec2<i32>, me: vec4<u32>, px: vec2<f32>, l: vec2<f32>, t: f32) -> vec3<f32> {
    let far = exp(-min(t, 1e5) / 1300.0);
    let size = t * P.up.w;
    let cell = in_crown(id, me, t);
    if (cell.y != me.y) { return unpack_color(cell.x); }
    let rim = rounded(id, me);
    if (rim.d < 90.0) {
        let there = exp(-min(bitcast<f32>(select(rim.cell.y, me.y, rim.d > 0.0)), 1e5) / 1300.0);
        let line = stroke(rim.d / unit_px(), 0.85) * 0.45 * (0.45 + 0.5 * there);
        return mix(select(col, unpack_color(rim.cell.x), rim.cell.y != me.y || rim.cell.z != me.z), SEPIA, line);
    }
    if ((me.z >> 16u) == LEAF && size > 0.10) { return mix(col, SEPIA, 0.45 * ends(id, me, t, 1.4 * unit_px(), 3.0 + 4.0 * size) * (0.35 + 0.5 * far) * fall(0.8, 2.2, size)); }
    return mix(col, SEPIA, max(l.x * (0.45 + 0.5 * far), l.y * 0.78 * far) * select(1.0, 0.6, (me.w & 1u) == 1u));
}

fn finished(c0: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    // The sheet darker toward its edges, and a double rule round it.
    let q = px / f32(P.size.y);
    let wide = f32(P.size.x) / f32(P.size.y);
    let e = min(min(q.x, wide - q.x), min(q.y, 1.0 - q.y));
    let h = f32(P.size.y);
    let u = unit_px();
    var c = c0 * mix(vec3<f32>(0.80, 0.70, 0.55), vec3<f32>(1.0), smoothstep(-0.02, 0.17, e + 0.05 * (fbm2(q * 5.0, 3) - 0.5)));
    let plain = hex(0xd9c08c) * select(vec3<f32>(1.0), vec3<f32>(0.56, 0.47, 0.40), night()) * (0.86 + 0.10 * fbm2(q * 9.0, 4));
    if (e < 0.030) {
        // A scale of degrees between the rules.
        let along = select(q.x, q.y, min(q.x, wide - q.x) < min(q.y, 1.0 - q.y));
        let tick = fract(along * 12.0) < 0.5;
        c = plain;
        if (e > 0.0165 && e < 0.0235 && tick) { c = mix(plain, SEPIA, 0.82); }
    }
    let rule = max(stroke((e - 0.030) * h, 1.0 * u), max(stroke((e - 0.0235) * h, 0.5 * u), stroke((e - 0.0165) * h, 0.5 * u)));
    return mix(c, SEPIA, rule * 0.85);
}
