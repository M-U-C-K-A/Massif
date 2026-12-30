// The rain's drops, over the image once it is denoised, which would take
// them for grain (after params.wgsl, tone.wgsl, ground.wgsl and trace.wgsl,
// whose rays through the scene they use): streaks at every distance, hidden
// by what is nearer, lit by the sky, the sun and the lamps; splashes; drops
// falling from the edges of leaves and roofs; drops on the lens. `rain_main`
// makes a layer of them, which goes over the image (rain_over.wgsl).
//
// A drop is where its column, the time and the wind put it, and nothing is
// drawn at random by the frame: a film shows each one fall.

// A pixel of the layer: its colour and how much it hides (premultiplied, as
// the display's values), and how far off the image behind is seen (a drop on
// the lens turns it over), in shares of the image's height.
@group(1) @binding(0) var layer_out: texture_storage_2d<rg32uint, write>;

// Blocks a second. A streak is what a drop goes through while the shutter
// is open, a little more than the time from one frame of a film to the next:
// from one to the next they join.
const FALLS: f32 = 11.0;

struct Layer {
    // What the drops so far let through of those behind, and their colour.
    left: f32,
    color: vec3<f32>,
}
var<private> LAYER: Layer;
// The light all drops have of the sky, once a pixel.
var<private> DROP_SKY: vec3<f32>;
// Rays left to look for the light and the cover of this pixel's drops.
var<private> LOOKS: i32;

// The lamps' light on a drop at x: those of its chunk and around, the same
// ones every frame, a few at most.
fn lamps_at(x: vec3<f32>) -> vec3<f32> {
    if (P.media.z <= 0.0) {
        return vec3<f32>(0.0);
    }
    let c = clamp(vec2<i32>(floor(x.xz / 16.0)), vec2<i32>(0), vec2<i32>(P.grid.x - 1, P.grid.y - 1));
    let cell = u32(c.y * P.grid.x + c.x) * 2u;
    let count = lights[cell + 1u];
    var sum = vec3<f32>(0.0);
    let step = count / 48u + 1u;
    for (var j = 0u; j < min(count, 48u * step); j += step) {
        let at = u32(P.grid.x * P.grid.y) * 2u + (lights[cell] + j) * 4u;
        let to = vec3<f32>(f32(lights[at]), f32(lights[at + 1u]), f32(lights[at + 2u])) + 0.5 - x;
        let d2 = dot(to, to);
        if (d2 > 144.0) {
            continue;
        }
        let glow = materials[lights[at + 3u] * 3u + 1u].x;
        let level = f32(glow >> 24u) / 15.0;
        sum += unpack_rgb(glow) * (level * level / max(d2, 0.35) * (1.0 - d2 / 144.0) * f32(step));
    }
    // (A drop throws the lamp behind it at the eyes, small and bright.)
    return sum * (24.0 * GLOW * P.media.z * 0.16);
}

// The light a drop at x sends along -rd: it bends the light of the whole
// sky and, near its way, the sun's.
fn drop_light(x: vec3<f32>, rd: vec3<f32>) -> vec3<f32> {
    var light = DROP_SKY + lamps_at(x);
    if (P.sun.y > 0.0 && LOOKS > 0) {
        LOOKS -= 1;
        if (!trace(x, P.sun.xyz, 1e30, SHADOW).found) {
            light += SUN_LIGHT * sun_through_media(x.y) * (0.05 + 1.3 * hg_phase(dot(rd, P.sun.xyz), 0.72));
        }
    }
    return light;
}

// A drop over what is behind those before it: `much` hidden, of light `l`.
fn over(l: vec3<f32>, much: f32) {
    let a = clamp(much, 0.0, 1.0) * LAYER.left;
    LAYER.color += tone(l, P.forward.w) * a;
    LAYER.left -= a;
}

// Half the width a thing `r` wide looks at `t`, a pixel and the lens's blur
// in it: soft edges, and as faint as it is widened.
fn spread_of(r: f32, t: f32) -> f32 {
    let pixel = 0.75 * P.up.w * t;
    let blur = P.media.w * abs(t / P.lens.x - 1.0);
    return sqrt(r * r + pixel * pixel + blur * blur);
}

// The streaks between `near` and `far` along the ray. Leaned back upright
// (`wind` taken off each block of height), drops fall straight down columns,
// one a cell of `side`, `apart` one under the other: the ray goes from cell
// to cell, and is seen how near it passes to each one's line.
fn streaks(ro: vec3<f32>, rd: vec3<f32>, end: f32, near: f32, far: f32, side: f32, apart: f32, r: f32, salt: u32) {
    let wind = P.rain.zw;
    let s0 = ro.xz + wind * ro.y;
    let sd = rd.xz + wind * rd.y;
    let flat = dot(sd, sd);
    // Along the rain itself, a drop is a dot.
    if (flat < 1e-4 || near >= end) {
        return;
    }
    let fall = vec3<f32>(wind.x, -1.0, wind.y);
    let across = cross(rd, fall);
    let inv_across = 1.0 / max(length(across), 1e-5);
    let last = min(end, far);
    var cell = vec2<i32>(floor((s0 + sd * near) / side));
    let safe = select(sd, vec2<f32>(1e-9), abs(sd) < vec2<f32>(1e-9));
    let go = select(vec2<i32>(-1), vec2<i32>(1), safe > vec2<f32>(0.0));
    let delta = side / abs(safe);
    var next = ((vec2<f32>(cell) + select(vec2<f32>(0.0), vec2<f32>(1.0), safe > vec2<f32>(0.0))) * side - s0) / safe;
    let time = P.water.z;
    for (var i = 0; i < 64; i++) {
        let h = pcg((bitcast<u32>(cell.x) * 73856093u) ^ (bitcast<u32>(cell.y) * 19349663u) ^ salt);
        let v = FALLS * (0.86 + 0.28 * unit(h));
        let t0 = dot((vec2<f32>(cell) + 0.5) * side - s0, sd) / flat;
        let lane = (v * time) / apart + unit(h >> 16u) * 7.0;
        let k = floor((ro.y + rd.y * t0) / apart + lane);
        let hk = pcg(h ^ (bitcast<u32>(i32(k)) * 0x9e3779b9u));
        // As many as it rains.
        if (unit(hk) < P.rain.x * 0.85 + 0.08) {
            let h2 = pcg(hk);
            let c = (vec2<f32>(cell) + 0.1 + 0.8 * vec2<f32>(unit(h2), unit(h2 >> 16u))) * side - s0;
            let t = dot(c, sd) / flat;
            if (t > near && t < last) {
                let off = abs(c.x * across.x + c.y * across.z) * inv_across;
                // (No wider than some two thousandths of the view, up close.)
                let thin = min(r, 0.0017 * t);
                let half = spread_of(thin, t);
                if (off < half * 2.2) {
                    let size = unit(hk >> 8u);
                    let long = 0.5 + 0.55 * size + 0.25 * P.rain.x;
                    let y = (ro.y + rd.y * t) / apart + lane - k;
                    let along = (y - 0.2) * apart / long;
                    if (along > 0.0 && along < 1.0) {
                        let d = off / half;
                        // Fading up from where the drop is.
                        let ends = smoothstep(0.0, 0.12, along) * (1.0 - smoothstep(0.35, 1.0, along) * 0.85) * (1.0 - smoothstep(0.93, 1.0, along));
                        let shown = smoothstep(near, near * 1.35, t) * (1.0 - smoothstep(far * 0.72, far, t));
                        let air = exp(-P.fog.x * density(2, ro.y) * t);
                        let a = thin / half * (0.45 + 0.55 * smoothstep(1.0, 5.0, t)) * exp(-d * d) * ends * shown * air * (0.45 + 0.5 * size);
                        if (a > 0.004 && LOOKS > 0) {
                            let x = ro + rd * t;
                            LOOKS -= 1;
                            if (!trace(x, rain_from(), 1e30, SHADOW).found) {
                                over(drop_light(x, rd), a);
                            }
                        }
                    }
                }
            }
        }
        var gone = next.x;
        if (next.x < next.y) {
            next.x += delta.x;
            cell.x += go.x;
        } else {
            gone = next.y;
            next.y += delta.y;
            cell.y += go.y;
        }
        if (gone >= last) {
            break;
        }
    }
}

// Drops falling from the edges of leaves and of roofs: a column near a side
// of a block, where nothing stands beside what is over it.
fn drips(ro: vec3<f32>, rd: vec3<f32>, end: f32) {
    let flat = dot(rd.xz, rd.xz);
    if (flat < 1e-4) {
        return;
    }
    let last = min(end, 22.0);
    let across = cross(rd, vec3<f32>(0.0, -1.0, 0.0));
    let inv_across = 1.0 / max(length(across), 1e-5);
    let sd = select(rd.xz, vec2<f32>(1e-9), abs(rd.xz) < vec2<f32>(1e-9));
    var cell = vec2<i32>(floor(ro.xz));
    let go = select(vec2<i32>(-1), vec2<i32>(1), sd > vec2<f32>(0.0));
    let delta = 1.0 / abs(sd);
    var next = (vec2<f32>(cell) + select(vec2<f32>(0.0), vec2<f32>(1.0), sd > vec2<f32>(0.0)) - ro.xz) / sd;
    for (var i = 0; i < 40; i++) {
        let h = pcg((bitcast<u32>(cell.x) * 83492791u) ^ (bitcast<u32>(cell.y) * 73856093u) ^ 0x51ab3u);
        let turn = (h >> 3u) & 3u;
        let out = select(select(vec2<i32>(0, 1), vec2<i32>(0, -1), turn == 2u), select(vec2<i32>(1, 0), vec2<i32>(-1, 0), turn == 1u), turn < 2u);
        let aside = vec2<f32>(f32(out.y), f32(out.x)) * (unit(h >> 8u) - 0.5) * 0.9;
        let c = vec2<f32>(cell) + 0.5 + vec2<f32>(out) * 0.46 + aside - ro.xz;
        let t = dot(c, rd.xz) / flat;
        if (t > 2.5 && t < last && unit(h >> 14u) < 0.6) {
            let r = 0.0065;
            let off = abs(c.x * across.x + c.y * across.z) * inv_across;
            let half = spread_of(r, t);
            if (off < half * 2.2 && LOOKS > 0) {
                let x = ro + rd * t;
                LOOKS -= 1;
                let up = trace(x, UPRIGHT, 6.0, SEE);
                if (up.found) {
                    let over_ = vec3<i32>(floor(x + vec3<f32>(0.0, up.t + 0.02, 0.0)));
                    if (material_at(over_ + vec3<i32>(out.x, 0, out.y)) == 0u && material_at(over_ + vec3<i32>(out.x, -1, out.y)) == 0u) {
                        // Hanging, then falling ever faster.
                        let every = 0.9 + 1.6 * unit(h >> 12u);
                        let beat = P.water.z / every + unit(h >> 5u) + 0.37 * f32(over_.y);
                        let tau = max(fract(beat) * every - 0.25, 0.0);
                        let down = 9.0 * tau * tau;
                        let long = clamp(18.0 * tau / 60.0, 0.03, 0.22);
                        let d = abs(up.t - down) / (0.5 * long);
                        if (d < 1.0) {
                            let q = off / half;
                            over(drop_light(x, rd) * 1.1, r / half * exp(-q * q) * (1.0 - d * d) * 0.95);
                        }
                    }
                }
            }
        }
        var gone = next.x;
        if (next.x < next.y) {
            next.x += delta.x;
            cell.x += go.x;
        } else {
            gone = next.y;
            next.y += delta.y;
            cell.y += go.y;
        }
        if (gone >= last) {
            break;
        }
    }
}

// How sharp the edge of a thing is drawn: 1 at `d` inside it, 0 outside, over
// a pixel `px` wide.
fn edge(d: f32, px: f32) -> f32 {
    return smoothstep(px, -px, d);
}

// The water where a drop lands, thrown up: a crown that opens, a column that
// rises in the middle and falls back, with a drop at its head, and a few drops
// on their arcs. The ray meets them on the last of its way to the flat ground
// or water at `end`, at the height floor_y. `scale`: less on stone than on
// water. Up close only.
fn splashes(ro: vec3<f32>, rd: vec3<f32>, end: f32, floor_y: f32, scale: f32) {
    let reach = 14.0;
    let first = max(0.5, (floor_y + 0.45 - ro.y) / min(rd.y, -1e-4));
    let last = min(end + 0.2, reach);
    if (first >= last) {
        return;
    }
    // Along the longest of x and z, a cell after the other; across, the one
    // the ray is in and those beside.
    let major = select(1, 0, abs(rd.x) > abs(rd.z));
    let minor = 1 - major;
    for (var k = 0; k < ring_grids(); k++) {
        let q0 = (ro.xz + rd.xz * first) / RING_SIDE + ring_shift(k);
        let q1 = (ro.xz + rd.xz * last) / RING_SIDE + ring_shift(k);
        let go = select(-1, 1, q1[major] > q0[major]);
        let from_ = i32(floor(q0[major])) - go;
        let count = min(abs(i32(floor(q1[major])) - from_) + 2, 26);
        let lean = (q1[minor] - q0[minor]) / select(q1[major] - q0[major], 1e-4, abs(q1[major] - q0[major]) < 1e-4);
        for (var i = 0; i < count; i++) {
            let a = from_ + go * i;
            let b = i32(floor(q0[minor] + (f32(a) + 0.5 - q0[major]) * lean));
            for (var j = -1; j <= 1; j++) {
                var c = vec2<i32>(0);
                c[major] = a;
                c[minor] = b + j;
                let l = landing(c, k);
                if (l.ago < 0.0 || l.ago > 0.62) {
                    continue;
                }
                let base = l.at - ro.xz;
                let t = dot(base, rd.xz) / max(dot(rd.xz, rd.xz), 1e-6);
                if (t < 0.5 || t > last) {
                    continue;
                }
                let across = (base.x * rd.z - base.y * rd.x) / length(rd.xz);
                if (abs(across) > 0.45) {
                    continue;
                }
                splash(ro, rd, t, across, l, floor_y, scale);
            }
        }
    }
}

fn splash(ro: vec3<f32>, rd: vec3<f32>, t: f32, across: f32, l: Landing, floor_y: f32, scale: f32) {
    let s = l.size * scale;
    let px = 0.8 * P.up.w * t;
    let y = ro.y + rd.y * t - floor_y;
    var lit = 0.0;
    // The crown: a thin wall of water, its rim in points.
    let open = l.ago / (0.13 + 0.1 * s);
    if (open < 1.0) {
        let r = (0.015 + 0.075 * sqrt(open)) * s;
        let tall = 0.062 * s * (0.6 + 0.6 * unit(l.seed >> 9u)) * 4.0 * open * (1.0 - open) + 0.002;
        if (abs(across) < r + px) {
            // Its far side and its near one.
            let half = sqrt(max(r * r - across * across, 0.0)) / length(rd.xz);
            for (var side = -1.0; side < 2.0; side += 2.0) {
                let yy = y + rd.y * half * side;
                let turn = atan2(across, side * half) * 1.0 + f32(l.seed & 7u);
                let rim = tall * (0.62 + 0.2 * sin(turn * 5.0) + 0.18 * sin(turn * 11.0 + 1.7));
                let wall = 0.1 + 0.45 * smoothstep(0.5, 1.0, yy / max(rim, 1e-4)) + 0.25 * smoothstep(0.8, 1.0, abs(across) / r);
                lit = max(lit, edge(-yy, px) * edge(yy - rim, px) * wall * (1.0 - open * open));
            }
        }
    }
    // The column and the drop at its head.
    let tall = column_height(l) * scale;
    if (tall > 0.01) {
        let up = clamp(y / tall, 0.0, 1.0);
        let foot = (1.0 - up) * (1.0 - up);
        let r = s * (0.03 * foot * foot + 0.0065 + 0.003 * sin(up * 9.0 + f32(l.seed & 7u)));
        // Light on one side and at its edges, the water behind through it.
        let side = 0.16 + 0.5 * smoothstep(0.1, 0.9, across / r) + 0.25 * smoothstep(0.6, 1.0, abs(across) / r);
        lit = max(lit, edge(abs(across) - r, px) * edge(-y, px) * edge(y - tall, px) * side * min(r / px, 1.0));
        let head = length(vec2<f32>(across, (y - tall) * length(rd.xz)));
        let bead = 0.0125 * s;
        lit = max(lit, edge(head - bead, px) * (0.4 + 0.45 * smoothstep(-0.3, 0.8, (across + y - tall) / bead)) * min(bead / px, 1.0));
    }
    // The drops on their arcs.
    let many = select(1u + (l.seed >> 13u & 1u), 5u, l.size > 0.75);
    for (var j = 0u; j < many; j++) {
        let v = thrown(l, j);
        let z = v.y * l.ago - 0.5 * THROW_G * l.ago * l.ago;
        if (z < 0.0) {
            continue;
        }
        let x = vec3<f32>(l.at.x + v.x * l.ago, floor_y + z * scale, l.at.y + v.z * l.ago) - ro;
        let off = length(x - rd * dot(x, rd));
        let r = (0.0045 + 0.006 * unit(pcg(l.seed + j))) * sqrt(s);
        lit = max(lit, edge(off - r, px) * min(r / px, 1.0) * (0.65 + 0.35 * smoothstep(0.0, 1.0, 1.0 - off / r)));
    }
    // Gone with the distance, before it is smaller than the pixels.
    lit *= 1.0 - smoothstep(6.0, 13.0, t);
    if (lit < 0.015 || LOOKS <= 0) {
        return;
    }
    LOOKS -= 1;
    let x = vec3<f32>(l.at.x, floor_y + 0.04, l.at.y);
    if (!trace(x, UPRIGHT, 1e30, SHADOW).found) {
        over(drop_light(x + vec3<f32>(0.0, 0.05, 0.0), rd) * 0.95, lit * 0.85);
    }
}

// Drops on the lens, at q (shares of the image's height): how far off the
// image is seen through them (xy), and how dark their rim is (z), bright
// their top (w). They come, stay and dry; some run down.
fn on_lens(q: vec2<f32>) -> vec4<f32> {
    var best = vec4<f32>(0.0);
    for (var k = 0; k < 2; k++) {
        let side = select(0.17, 0.075, k == 1);
        let p = q / side + vec2<f32>(0.31, 0.77) * f32(k);
        let cell = vec2<i32>(floor(p));
        for (var j = 0; j < 9; j++) {
            let c = cell + vec2<i32>(j % 3 - 1, j / 3 - 1);
            let h = pcg((bitcast<u32>(c.x) * 73856093u) ^ (bitcast<u32>(c.y) * 83492791u) ^ (u32(k) * 0x9e3779b9u));
            let life = 5.0 + 6.0 * unit(h);
            let beat = P.water.z / life + unit(h >> 16u);
            let turn = floor(beat);
            let g = pcg(h ^ (bitcast<u32>(i32(turn)) * 0x85ebca6bu));
            if (unit(g) > P.rain.y * 0.55) {
                continue;
            }
            let age = beat - turn;
            let g2 = pcg(g);
            var at = vec2<f32>(c) + vec2<f32>(unit(g2), unit(g2 >> 16u));
            // One in five lets go at last.
            let run = select(0.0, smoothstep(0.55, 1.0, age), (g & 0xf0000u) < 0x30000u);
            at.y += run * run * 1.0;
            let size = (0.1 + 0.2 * unit(g2 >> 8u)) * smoothstep(0.0, 0.015, age) * (1.0 - smoothstep(0.75, 1.0, age));
            var d = p - at;
            // Not quite round: heavier below.
            d.y *= select(1.0, 0.8, d.y < 0.0);
            d.x *= 1.0 + 0.1 * sin(f32(g & 63u) + d.y * 9.0);
            let r = length(d) / max(size, 1e-4);
            if (r < 1.0) {
                let round = sqrt(1.0 - r * r);
                best = vec4<f32>(-d * side * (2.2 + 2.5 * round), smoothstep(0.7, 1.0, r) * 0.32, smoothstep(0.35, 0.0, length(d / max(size, 1e-4) - vec2<f32>(-0.3, -0.42))) * 0.5);
            }
        }
    }
    return best;
}

// The rings on the water and the puddles seen at `end`, drawn thin and sharp
// over what the samples made of them, which blurs: a crest turned to the sky
// is light, its back dark.
fn crests(ro: vec3<f32>, rd: vec3<f32>, end: f32, water: bool) {
    let p = ro + rd * end;
    // (Thinner than the pixels, they fade into an even sheen.)
    let near = 1.0 - smoothstep(0.012, 0.055, footprint(end, rd));
    var much = 1.0;
    if (!water) {
        much = 0.05 + 0.6 * rain_puddle(p, vec3<f32>(0.0, 1.0, 0.0), false);
    }
    var s = vec2<f32>(0.0);
    if (near > 0.0) {
        s = ring_slope(p.xz);
    }
    let up = dot(s, normalize(rd.xz + vec2<f32>(1e-6, 0.0)));
    let light = mix(0.05 * P.rain.x, smoothstep(0.06, 0.6, up) * 0.55 + smoothstep(0.1, 0.6, length(s)) * 0.1, near);
    let dark = smoothstep(0.08, 0.6, -up) * 0.32 * near;
    if (max(light, dark) * much < 0.008) {
        return;
    }
    if (trace(p + vec3<f32>(0.0, 0.02, 0.0), UPRIGHT, 1e30, SHADOW).found) {
        return;
    }
    // (The mist before them.)
    let k = much * exp(-P.fog.x * density(2, ro.y) * end);
    over(DROP_SKY * 0.75 + lamps_at(p + vec3<f32>(0.0, 0.1, 0.0)) * 0.6, light * k);
    over(vec3<f32>(0.0), dark * k);
}

fn normal_of(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        n = vec3<f32>((1.0 - abs(n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), n.xy >= vec2<f32>(0.0)), n.z);
    }
    return normalize(n);
}

@compute @workgroup_size(8, 8)
fn rain_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = P.size.x;
    let h = P.size.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    SUN_LIGHT = sun_through_air();
    rain_sky();
    LOD_U = 0.37;
    SHARP = false;
    LOOKS = 24;
    LAYER.left = 1.0;
    LAYER.color = vec3<f32>(0.0);
    // The sky a drop gathers: from above for the most part.
    DROP_SKY = (sky(vec3<f32>(0.0, 1.0, 0.0)) + sky(normalize(vec3<f32>(P.sun.x, 0.5, P.sun.z)))) * 0.62;
    let px = vec2<f32>(gid.xy) + 0.5;
    var bent = vec4<f32>(0.0);
    if (P.rain.y > 0.0) {
        bent = on_lens(px / f32(h));
    }
    let seen = px + bent.xy * f32(h);
    let ndc = seen / vec2<f32>(f32(w), f32(h)) * 2.0 - 1.0;
    let rd = normalize(P.forward.xyz + P.right.xyz * (ndc.x * P.eye.w * P.right.w) - P.up.xyz * (ndc.y * P.eye.w));
    let ro = P.eye.xyz;
    let q = clamp(vec2<i32>(floor(seen)), vec2<i32>(0), vec2<i32>(i32(w) - 1, i32(h) - 1));
    let g = accum[(u32(q.y) * w + u32(q.x)) * 2u + 1u];
    let end = unpack2x16float(g.y).y;
    streaks(ro, rd, end, 0.7, 9.0, 0.75, 2.1, 0.005, 0x1d3fu);
    drips(ro, rd, end);
    streaks(ro, rd, end, 6.5, 32.0, 1.5, 2.3, 0.0095, 0x77a1u);
    let water = min(unpack2x16float(g.x).x, min(unpack2x16float(g.x).y, unpack2x16float(g.y).x)) > 0.98;
    let level = normal_of(unpack2x16snorm(g.w)).y > 0.75;
    if (rd.y < -0.01 && end < 26.0) {
        let p = ro + rd * end;
        if (level) {
            splashes(ro, rd, end, p.y, select(0.55, 1.0, water));
        } else if (end < 14.0) {
            // Before the foot of a wall or a bank: the floor or the water
            // under where the ray ends, if it is near enough to be over it.
            let back = p - rd * 0.06;
            let under = trace(back, vec3<f32>(1.1e-4, -1.0, 0.7e-4), 0.45, SEE);
            if (under.found && under.axis == 1) {
                splashes(ro, rd, end, back.y - under.t, 0.7);
            }
        }
    }
    streaks(ro, rd, end, 23.0, 95.0, 3.6, 4.0, 0.026, 0xc3e5u);
    if (end < 60.0 && rd.y < -0.01 && level) {
        crests(ro, rd, end, water);
    }
    // The drops on the lens: a dark rim, the sky's light in their top.
    var color = LAYER.color;
    var left = LAYER.left;
    if (bent.z + bent.w > 0.0) {
        color = color * (1.0 - bent.z) * (1.0 - bent.w) + tone(DROP_SKY * 1.6, P.forward.w) * bent.w;
        left *= (1.0 - bent.z) * (1.0 - bent.w);
    }
    textureStore(layer_out, vec2<i32>(gid.xy), vec4<u32>(pack4x8unorm(vec4<f32>(color, 1.0 - left)), pack2x16snorm(bent.xy), 0u, 0u));
}
