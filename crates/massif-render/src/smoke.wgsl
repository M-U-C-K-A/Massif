// The smoke of the lit campfires (smoke.rs lists them): a plume over each, a
// real volume. A ray steps through the plumes it meets, which gives how much
// of what lies behind gets through, smooth from the first sample, and picks
// one point of its way in proportion to the light sent back there: the sun is
// looked for from that one alone.
//
// Everything in it moves with one clock, P.smoke.y, which goes from 0 to 1
// each ten seconds and starts again: every wave and every step through the
// noise is a whole number of turns of it, so ten seconds of smoke loop.
//
// (SMOKE, a constant put before these texts: whether they are compiled for a
// scene with smoke. Without it nothing here is called.)

// The extinction of a block of it as it leaves the fire.
const SMOKE_THICK: f32 = 1.5;
const SMOKE_ALBEDO: vec3<f32> = vec3<f32>(0.74, 0.765, 0.8);

struct Plume {
    at: vec3<f32>,
    tall: f32,
    // Its half width at the fire, and how much it grows a block of height.
    wide: f32,
    spread: f32,
    // How far the wind takes it a block of height, halfway up: less below,
    // more above.
    lean: vec2<f32>,
    // How much of it the fire gives.
    strong: f32,
    // Four numbers of its own, 0 to 1.
    own: vec4<f32>,
    // Blocks free over the fire before a roof (63: none).
    open: f32,
    soul: bool,
}

fn plume_at(k: u32) -> Plume {
    var q: Plume;
    let w = lights[k + 3u];
    let seed = pcg(w & 0xffffu);
    let more = pcg(seed);
    q.own = vec4<f32>(unit(seed), unit(seed >> 16u), unit(more), unit(more >> 16u));
    q.at = vec3<f32>(f32(lights[k]) + 0.5, f32(lights[k + 1u]) + 0.55, f32(lights[k + 2u]) + 0.5);
    q.tall = f32((w >> 16u) & 255u) * 0.25 * (0.8 + 0.4 * P.smoke.x);
    q.open = f32((w >> 24u) & 63u);
    q.soul = (w >> 31u) == 1u;
    // A third of the fires are nearly out, a third burn low.
    q.strong = select(select(0.95 + 0.4 * q.own.y, 0.4 + 0.2 * q.own.y, q.own.w < 0.67), 0.12 + 0.1 * q.own.y, q.own.w < 0.34);
    // (A thread when there is little of it.)
    q.wide = (0.26 + 0.08 * q.own.x) * (0.5 + 0.5 * smoothstep(0.0, 0.5, P.smoke.x));
    q.spread = 0.09 + 0.06 * q.own.y;
    // The one wind, a little its own way.
    let turn = (q.own.z - 0.5) * 0.9;
    let lean = P.smoke.zw * (0.6 + 0.6 * q.own.w);
    q.lean = vec2<f32>(lean.x * cos(turn) - lean.y * sin(turn), lean.x * sin(turn) + lean.y * cos(turn));
    return q;
}

// Turns of the noise from the fire to h blocks over it. An eddy is as tall as
// it is wide, so longer the higher it is, where it rises faster: half a block
// a second at the fire, some two and a half at the top.
fn smoke_turns(q: Plume, h: f32) -> f32 {
    return 0.13 / q.spread * log(1.0 + q.spread * h / (q.wide + 0.5));
}

// Where the middle of the plume is at h blocks over the fire, but for its
// meander: bent by the wind.
fn smoke_line(q: Plume, h: f32) -> vec2<f32> {
    return q.lean * h * (0.45 + 1.1 * h / q.tall);
}

// The smoke's extinction at x (`fine`: with its small eddies, which a shadow
// does without).
fn smoke_density(q: Plume, x: vec3<f32>, fine: bool) -> f32 {
    let h = x.y - q.at.y;
    if (h <= 0.0 || h >= q.tall || h > q.open) {
        return 0.0;
    }
    let u = h / q.tall;
    let clock = 6.2831853 * P.smoke.y;
    // How far along the plume's waves this height is: they go up with it.
    let turns = smoke_turns(q, h);
    let up = 6.2831853 * turns - clock;
    let own = q.own * 6.2831853;
    let bend = vec2<f32>(sin(up + own.x) + 0.55 * sin(2.0 * up + own.y), cos(up + own.z) + 0.55 * sin(3.0 * up + own.w));
    let r = q.wide + q.spread * h;
    var d = (x.xz - q.at.xz - smoke_line(q, h) - bend * (0.02 + (0.03 + 0.05 * q.own.x) * h)) / r;
    if (dot(d, d) > 1.96) {
        return 0.0;
    }
    // Eddies as wide as the plume, small at its foot and large at its top,
    // rising with it. The noise repeats after 1, and so does the clock.
    let rise = turns - P.smoke.y;
    let a = textureSampleLevel(cloud_noise, cloud_sampler, vec3<f32>(d.x * 0.13 + q.own.x, rise + q.own.y, d.y * 0.13 + q.own.z), 0.0);
    d += (a.gb - vec2<f32>(0.42, 0.42)) * (0.6 + 1.3 * u);
    let inside = 1.0 - dot(d, d);
    if (inside <= 0.0) {
        return 0.0;
    }
    var small = 0.45;
    if (fine) {
        let e = textureSampleLevel(cloud_noise, cloud_sampler, vec3<f32>(d.x * 0.42 + q.own.z, 4.0 * rise + q.own.w, d.y * 0.42 + q.own.y), 0.0);
        small = e.g * 0.4 + e.b * 0.36 + e.a * 0.24;
    }
    // Worn into billows from its sides, and into shreds as it goes.
    let billow = a.r * 0.4 + small * 0.78;
    let worn = mix(0.8, 1.75, smoothstep(0.0, 0.9, u));
    let full = remap01(inside, min((1.0 - billow) * worn * 1.12, 0.96), 1.0);
    let shape = full * full * (3.0 - 2.0 * full) * 1.15;
    // It comes out in breaths.
    let breath = 1.0 + 0.4 * sin(3.0 * up + own.y) + 0.22 * sin(5.0 * up + own.x);
    let fade = smoothstep(0.0, 0.5, h) * (1.0 - smoothstep(0.3, 1.0, u)) * (1.0 - smoothstep(q.open - 1.4, q.open - 0.2, h) * select(1.0, 0.0, q.open > 62.0));
    let thin = pow(q.wide / r, 1.15);
    return SMOKE_THICK * 2.0 * P.smoke.x * q.strong * shape * breath * fade * thin;
}

// Where along a ray, between `span`, it is in a cone that leans: its middle
// at `foot` + `lean` × height, `r0` + `grow` × height wide. The end before the
// start: nowhere. (o: the ray's start from the fire.)
fn cone_span(o3: vec3<f32>, rd: vec3<f32>, span: vec2<f32>, foot: vec2<f32>, lean: vec2<f32>, wide: f32, grow: f32) -> vec2<f32> {
    let none = vec2<f32>(1.0, 0.0);
    let o = o3.xz - foot - lean * o3.y;
    let d = rd.xz - lean * rd.y;
    let r0 = wide + grow * o3.y;
    let r1 = grow * rd.y;
    var a = dot(d, d) - r1 * r1;
    if (abs(a) < 1e-6) {
        a = 1e-6;
    }
    let b = dot(o, d) - r0 * r1;
    let c = dot(o, o) - r0 * r0;
    let disc = b * b - a * c;
    if (disc <= 0.0) {
        if (a > 0.0) {
            return none;
        }
        return span;
    }
    let s = sqrt(disc);
    let lo = min((-b - s) / a, (-b + s) / a);
    let hi = max((-b - s) / a, (-b + s) / a);
    if (a > 0.0) {
        return vec2<f32>(max(span.x, lo), min(span.y, hi));
    }
    // Steeper than the cone's side: in it past one of the two.
    if (r1 > 0.0) {
        return vec2<f32>(max(span.x, hi), span.y);
    }
    return vec2<f32>(span.x, min(span.y, lo));
}

// Where along a ray (from `from_` to `to`) the plume may be: first in a
// straight cone round the whole of it, then in the one that follows its bend
// at the height the ray meets it.
fn plume_span(q: Plume, ro: vec3<f32>, rd: vec3<f32>, from_: f32, to: f32) -> vec2<f32> {
    let o = ro - q.at;
    let top = min(q.tall, q.open);
    var span = vec2<f32>(from_, to);
    if (abs(rd.y) > 1e-5) {
        let a = -o.y / rd.y;
        let b = (top - o.y) / rd.y;
        span = vec2<f32>(max(from_, min(a, b)), min(to, max(a, b)));
    } else if (o.y <= 0.0 || o.y >= top) {
        return vec2<f32>(1.0, 0.0);
    }
    if (span.y <= span.x) {
        return span;
    }
    let grow = 1.4 * q.spread + 0.18;
    let wide = 1.4 * q.wide + 0.08;
    // The bend is a parabola: never more than this off the line between.
    let off = length(q.lean) * 1.1 * q.tall * 0.125;
    span = cone_span(o, rd, span, q.lean * (-1.1 * 0.125 * q.tall), q.lean * 1.55, wide + off, grow);
    if (span.y <= span.x) {
        return span;
    }
    let h = clamp(o.y + rd.y * 0.5 * (span.x + span.y), 0.0, q.tall);
    let half = 0.5 * abs(rd.y) * (span.y - span.x);
    let bend = 1.1 / q.tall;
    return cone_span(o, rd, span, q.lean * (-bend * h * h), q.lean * (0.45 + 2.0 * bend * h), wide + length(q.lean) * bend * half * half, grow);
}

struct Smoke {
    // How much of what is behind gets through.
    left: f32,
    // How far the point picked is, and the fire under it.
    t: f32,
    fire: vec3<f32>,
    soul: bool,
}

// How far smoke is drawn: to where a plume is a pixel or two wide.
fn smoke_far() -> f32 {
    return min(0.9 / P.up.w, 3000.0);
}

// The smoke along a ray up to `end`, a plume in `steps` steps at most. From
// chunk to chunk: each has the list of the plumes that may come into it, and
// each takes the part of the ray in it.
fn smoke_along(ro: vec3<f32>, rd: vec3<f32>, end: f32, steps: i32, seed: ptr<function, u32>) -> Smoke {
    var out: Smoke;
    out.left = 1.0;
    out.t = 0.0;
    out.fire = vec3<f32>(0.0);
    out.soul = false;
    let safe = select(rd, select(vec3<f32>(-1e-9), vec3<f32>(1e-9), rd >= vec3<f32>(0.0)), abs(rd) < vec3<f32>(1e-9));
    let inv = 1.0 / safe;
    let lo = vec3<f32>(0.0, bitcast<f32>(P.hearths.y), 0.0);
    let hi = vec3<f32>(f32(P.grid.x) * 16.0, bitcast<f32>(P.hearths.z), f32(P.grid.y) * 16.0);
    let ta = (lo - ro) * inv;
    let tb = (hi - ro) * inv;
    let near = min(ta, tb);
    let away = max(ta, tb);
    let start = max(max(near.x, near.y), max(near.z, 0.0));
    let far = smoke_far();
    let stop = min(min(min(away.x, away.y), away.z), min(end, far));
    if (stop <= start) {
        return out;
    }
    let first = ro.xz + rd.xz * start;
    var cell = clamp(vec2<i32>(floor(first / 16.0)), vec2<i32>(0), vec2<i32>(P.grid.x - 1, P.grid.y - 1));
    let go = select(vec2<i32>(-1), vec2<i32>(1), rd.xz >= vec2<f32>(0.0));
    let across = 16.0 * abs(inv.xz);
    var next = ((vec2<f32>(cell) + select(vec2<f32>(0.0), vec2<f32>(1.0), go > vec2<i32>(0))) * 16.0 - ro.xz) * inv.xz;
    var t = start;
    var total = 0.0;
    for (var i = 0; i < 400; i++) {
        let leave = min(min(next.x, next.y), stop);
        let at = P.hearths.x + u32(cell.y * P.grid.x + cell.x) * 4u;
        var count = min(lights[at + 1u], 512u);
        // (None where the ray is over or under all the smoke of the chunk.)
        let y0 = ro.y + rd.y * t;
        let y1 = ro.y + rd.y * leave;
        if (max(y0, y1) < bitcast<f32>(lights[at + 2u]) || min(y0, y1) > bitcast<f32>(lights[at + 3u])) {
            count = 0u;
        }
        let list = lights[at];
        for (var j = 0u; j < count; j++) {
            let q = plume_at(list + j * 4u);
            let span = plume_span(q, ro, rd, start, stop);
            // The part of it in this chunk: the others have it in their
            // lists too.
            let from_ = max(span.x, t);
            let part = min(span.y, leave) - from_;
            if (part <= 0.0) {
                continue;
            }
            let long = span.y - span.x;
            let r = q.wide + q.spread * clamp(ro.y + rd.y * 0.5 * (span.x + span.y) - q.at.y, 0.0, q.tall);
            let n = clamp(i32(ceil(long / max(0.3 * r, 2.0 * P.up.w * span.x))), 3, steps);
            let count_here = clamp(i32(ceil(part * f32(n) / long)), 1, n);
            let dt = part / f32(count_here);
            let j0 = rand(seed);
            let shown = 1.0 - smoothstep(0.7 * far, far, span.x);
            for (var k = 0; k < count_here; k++) {
                let tk = from_ + (f32(k) + j0) * dt;
                let much = smoke_density(q, ro + rd * tk, steps > 5) * shown;
                if (much <= 0.0) {
                    continue;
                }
                let through = exp(-much * dt);
                let w = out.left * (1.0 - through);
                out.left *= through;
                total += w;
                if (rand(seed) * total < w) {
                    out.t = tk;
                    out.fire = q.at;
                    out.soul = q.soul;
                }
            }
        }
        if (leave >= stop || out.left < 0.004) {
            break;
        }
        t = leave;
        if (next.x < next.y) {
            cell.x += go.x;
            next.x += across.x;
        } else {
            cell.y += go.y;
            next.y += across.y;
        }
        if (any(cell < vec2<i32>(0)) || cell.x >= P.grid.x || cell.y >= P.grid.y) {
            break;
        }
    }
    return out;
}

// How much of the sun gets through the smoke to p.
fn smoke_shadow(p: vec3<f32>, seed: ptr<function, u32>) -> f32 {
    if (P.sun.y <= 0.0) {
        return 1.0;
    }
    return smoke_along(p, P.sun.xyz, 96.0, 4, seed).left;
}

// The light the smoke sends back along rd from the point picked: the sun's,
// straight and scattered on within it, the sky's, the land's, and the fire's
// under it.
fn smoke_light(s: Smoke, ro: vec3<f32>, rd: vec3<f32>, seed: ptr<function, u32>) -> vec3<f32> {
    let x = ro + rd * s.t;
    var light = vec3<f32>(0.0);
    var open = 1.0;
    // The sun is looked for less often through thin smoke, and counts more.
    let often = clamp(2.5 * (1.0 - s.left), 0.15, 1.0);
    if (P.sun.y > -0.05 && rand(seed) < often) {
        let through = smoke_shadow(x, seed);
        open = 0.55 + 0.45 * sqrt(through);
        if (!trace(x, sun_sample(seed), 1e30, SHADOW).found) {
            let mu = dot(rd, P.sun.xyz);
            let phase = 0.42 * hg_phase(mu, 0.72) + 0.38 * hg_phase(mu, 0.25) + 0.2 * hg_phase(mu, -0.3);
            // Scattered on, light goes deeper and forgets where it came from.
            let on = (0.55 * pow(through, 0.4) + 0.3 * pow(through, 0.12)) / (4.0 * PI);
            light += SUN_LIGHT * sun_through_media(x.y) * cloud_shadow(x, seed) * (phase * through + on) / often;
        }
    }
    let above = sky(vec3<f32>(0.0, 1.0, 0.0));
    let round = 0.5 * (sky(normalize(vec3<f32>(rd.x, 0.25, rd.z) + vec3<f32>(1e-4, 0.0, 0.0))) + sky(normalize(vec3<f32>(-rd.x, 0.25, -rd.z) + vec3<f32>(1e-4, 0.0, 0.0))));
    let land = 0.2 * (SUN_LIGHT * max(P.sun.y, 0.0) / PI + above);
    // (Fine smoke sends blue back best: seen where the sun does not reach it.)
    light += (0.35 * above + 0.35 * round + 0.3 * land) * open * vec3<f32>(0.82, 0.96, 1.14);
    let d = x - s.fire;
    let flame = select(vec3<f32>(1.0, 0.5, 0.18), vec3<f32>(0.14, 0.42, 0.45), s.soul);
    light += flame * (24.0 * GLOW * P.media.z / (4.0 * PI) / (dot(d, d) + 0.35));
    return light * SMOKE_ALBEDO;
}

// How much of a ray's light gets through the air, the haze and the fog over
// its first t blocks (`all`: the air and the haze too).
fn air_through(ro: vec3<f32>, rd: vec3<f32>, t: f32, all: bool) -> vec3<f32> {
    var depth = vec3<f32>(0.0);
    for (var k = select(2, 0, all); k < 3; k++) {
        if (medium_on(k)) {
            depth += medium_extinction(k) * depth_along(k, ro.y, rd.y, t);
        }
    }
    return exp(-depth);
}
