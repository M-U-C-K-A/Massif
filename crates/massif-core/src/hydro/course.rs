//! The way of a river: from the way found over a grid to a line that winds
//! as rivers do.
//!
//! Its bends grow as in nature (Ikeda, Parker and Sawai's model, as Howard
//! and Knutson simplified it): the bank wears where the water is thrown
//! against it, which is a little downstream of where the river turns. Bends
//! so lean downstream, are never twice the same, and where one nearly
//! closes the river cuts through its neck.

use super::{Relief, ease, mix};
use crate::noise::Noise;
use std::collections::HashMap;

pub type P = (f32, f32);

pub(crate) fn dist(a: P, b: P) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The length of a line.
pub fn length(line: &[P]) -> f32 {
    line.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Points `gap` blocks apart along `line`, the points `pins` names kept
/// where they are. Returns the pins' new places.
pub fn resample(line: &[P], pins: &[usize], gap: f32) -> (Vec<P>, Vec<usize>) {
    if line.len() < 2 {
        return (line.to_vec(), pins.iter().map(|_| 0).collect());
    }
    let mut cuts: Vec<usize> = std::iter::once(0).chain(pins.iter().copied()).chain(std::iter::once(line.len() - 1)).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = vec![line[0]];
    let mut place = HashMap::from([(0usize, 0usize)]);
    for w in cuts.windows(2) {
        let part = &line[w[0]..=w[1]];
        let total = length(part);
        let n = ((total / gap).round() as usize).max(1);
        let (mut k, mut done) = (0, 0.0);
        for i in 1..n {
            let want = total * i as f32 / n as f32;
            while k + 2 < part.len() && done + dist(part[k], part[k + 1]) < want {
                done += dist(part[k], part[k + 1]);
                k += 1;
            }
            let l = dist(part[k], part[k + 1]).max(1e-6);
            let t = ((want - done) / l).clamp(0.0, 1.0);
            out.push((part[k].0 + (part[k + 1].0 - part[k].0) * t, part[k].1 + (part[k + 1].1 - part[k].1) * t));
        }
        out.push(part[part.len() - 1]);
        place.insert(w[1], out.len() - 1);
    }
    let at = pins.iter().map(|p| place.get(p).copied().unwrap_or(0)).collect();
    (out, at)
}

/// A mean of each point and those `reach` points either side, `times`
/// over, ends and pins held, never reaching across a pin.
pub fn smooth(line: &mut [P], pins: &[usize], reach: usize, times: usize) {
    let n = line.len();
    if n < 3 || reach == 0 {
        return;
    }
    // How far each point is from the nearest held one.
    let mut room = vec![usize::MAX; n];
    let held: Vec<bool> = (0..n).map(|k| k == 0 || k == n - 1 || pins.contains(&k)).collect();
    let mut from = 0usize;
    for k in 0..n {
        from = if held[k] { 0 } else { from + 1 };
        room[k] = from;
    }
    for k in (0..n).rev() {
        from = if held[k] { 0 } else { from + 1 };
        room[k] = room[k].min(from);
    }
    let mut sums = vec![(0.0f64, 0.0f64); n + 1];
    for _ in 0..times {
        for k in 0..n {
            sums[k + 1] = (sums[k].0 + line[k].0 as f64, sums[k].1 + line[k].1 as f64);
        }
        for k in 0..n {
            let r = room[k].min(reach);
            if r > 0 {
                let (a, b, m) = (sums[k - r], sums[k + r + 1], (2 * r + 1) as f64);
                line[k] = (((b.0 - a.0) / m) as f32, ((b.1 - a.1) / m) as f32);
            }
        }
    }
}

/// The unit normal of a line at point `k`, to its left as it runs.
pub(crate) fn normal(line: &[P], k: usize) -> P {
    let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)]);
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let l = dx.hypot(dz).max(1e-6);
    (dz / l, -dx / l)
}

/// The turn of a line at each point, in radians a block, positive to its
/// left ([`normal`]'s side).
pub(crate) fn turns(line: &[P]) -> Vec<f32> {
    let n = line.len();
    let mut out = vec![0.0; n];
    for k in 1..n.saturating_sub(1) {
        let (a, b, c) = (line[k - 1], line[k], line[k + 1]);
        let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
        let angle = (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
        out[k] = -angle / (0.5 * (dist(a, b) + dist(b, c))).max(1e-3);
    }
    out
}

/// What gives a river room to bend.
pub struct Room<'a> {
    pub land: &'a Relief<'a>,
    /// Half its width at a share of its length.
    pub half: &'a dyn Fn(f32) -> f32,
    /// How much it bends, 0 to 1.
    pub bends: f32,
    pub seed: u64,
}

/// The way of a river from `found` (over a grid, from its source), passing
/// the points `pins` names. Returns it, points about a third of its width
/// apart, and its pins' places.
pub fn natural(found: &[P], pins: &[usize], room: &Room) -> (Vec<P>, Vec<usize>) {
    let full = length(found);
    let wide = 2.0 * (room.half)(1.0).max(1.0);
    if found.len() < 3 || full < 2.0 * wide.min(12.0) {
        return (found.to_vec(), pins.to_vec());
    }
    let gap = (0.3 * wide).clamp(1.5, 12.0);
    let (mut line, mut at) = resample(found, pins, gap);
    // The steps from cell to cell, gone over some two widths; then back to
    // the bottom of its valley, smooth.
    let reach = ((1.4 * wide.max(room.land.step * 2.5)) / gap).ceil() as usize;
    smooth(&mut line, &at, reach, 2);
    settle(&mut line, &at, room, gap);
    let straight = line.clone();
    let straight_at = at.clone();
    if room.bends > 0.01 {
        (line, at) = wind(line, at, room, gap);
    }
    // Never quite straight, on a slope either.
    if room.bends > 0.01 {
        let noise = Noise::new(room.seed ^ 0x51a7);
        let (n, was) = (line.len(), line.clone());
        for k in 1..n.saturating_sub(1) {
            let w = 2.0 * (room.half)(k as f32 / n as f32).max(1.5);
            let free = at.iter().chain([&0, &(n - 1)]).map(|p| p.abs_diff(k)).min().unwrap_or(0) as f32 * gap;
            let push = 1.1 * w * room.bends.min(1.0).sqrt() * noise.fbm((k as f32 * gap / (4.5 * w)) as f64, 4.1, 2, 2.0, 0.5) as f32 * ease(0.0, 3.0 * w, free);
            let (nx, nz) = normal(&was, k);
            line[k] = (was[k].0 + nx * push, was[k].1 + nz * push);
        }
        sway(&mut line, &at, room, gap);
    }
    smooth(&mut line, &at, 1, 2);
    round_pins(&mut line, &at, wide, gap);
    // Bends that came to touch are cut through, as a river does.
    for near in [0.7, 1.0, 1.5] {
        if !crosses(&line) {
            return (line, at);
        }
        (line, at) = without_loops(&line, &at, near * wide);
        smooth(&mut line, &at, 1, 1);
    }
    if crosses(&line) { (straight, straight_at) } else { (line, at) }
}

/// A river too short for bends to have grown swings from side to side all the
/// same where the land is flat, some eleven widths from one bend to the next
/// but one.
fn sway(line: &mut [P], pins: &[usize], room: &Room, gap: f32) {
    let n = line.len();
    let (a, b) = (line[0], line[n - 1]);
    let little = 1.0 - ease(1.06, 1.2, length(line) / dist(a, b).max(1.0));
    if little <= 0.0 || n < 4 {
        return;
    }
    let was = line.to_vec();
    let ground: Vec<f32> = was.iter().map(|p| room.land.at(p.0, p.1).unwrap_or(0.0)).collect();
    let side = if room.seed.count_ones().is_multiple_of(2) { 1.0 } else { -1.0 };
    let mut turn = 0.0f32;
    for k in 1..n - 1 {
        let w = 2.0 * (room.half)(k as f32 / n as f32).max(1.5);
        let span = (2.0 * w / gap).ceil() as usize;
        let (i, j) = (k.saturating_sub(span), (k + span).min(n - 1));
        let flat = 1.0 - ease(0.03, 0.15, (ground[i] - ground[j]).abs() / ((j - i) as f32 * gap));
        // (It sets out from where the land is flat.)
        turn += std::f32::consts::TAU * gap / (11.0 * w) * flat;
        let free = pins.iter().chain([&0, &(n - 1)]).map(|p| p.abs_diff(k)).min().unwrap_or(0) as f32 * gap;
        let mut push = side * 1.5 * w * room.bends.min(1.0).sqrt() * little * flat * turn.sin() * ease(0.0, 3.0 * w, free);
        let (nx, nz) = normal(&was, k);
        let over = room.land.at(was[k].0 + nx * push, was[k].1 + nz * push).map_or(f32::MAX, |g| g - ground[k]);
        push *= 1.0 - ease(1.0, 4.0, over);
        line[k] = (was[k].0 + nx * push, was[k].1 + nz * push);
    }
}

/// A line bent through its pins rather than broken at them: evened out
/// around each, then brought back to pass by it.
fn round_pins(line: &mut [P], pins: &[usize], wide: f32, gap: f32) {
    let n = line.len();
    let reach = (1.5 * wide / gap).ceil().max(2.0);
    let mut even = line.to_vec();
    smooth(&mut even, &[], reach as usize, 2);
    let was = line.to_vec();
    for &p in pins.iter().filter(|p| **p > 0 && **p + 1 < n) {
        let off = (was[p].0 - even[p].0, was[p].1 - even[p].1);
        // As far as halfway to the next pin.
        let room = pins.iter().chain([&0, &(n - 1)]).filter(|q| **q != p).map(|q| q.abs_diff(p)).min().unwrap_or(n) as f32 * 0.5;
        let far = (3.0 * reach).min(room).max(1.0);
        for k in p.saturating_sub(far as usize)..=(p + far as usize).min(n - 1) {
            let u = 1.0 - ease(0.3 * far, far, p.abs_diff(k) as f32);
            line[k] = (mix(was[k].0, even[k].0 + off.0, u), mix(was[k].1, even[k].1 + off.1, u));
        }
    }
}

/// Bring a line to the bottom of its valley: each point towards the lower
/// of the grounds on its two sides, little by little, the line smoothed as
/// it goes.
fn settle(line: &mut Vec<P>, pins: &[usize], room: &Room, gap: f32) {
    let n = line.len();
    for turn in 0..10 {
        let mut next = line.clone();
        for k in 1..n - 1 {
            if pins.contains(&k) {
                continue;
            }
            let r = (room.half)(k as f32 / n as f32).max(1.5 * room.land.step).max(2.0) * if turn < 5 { 1.6 } else { 0.8 };
            let (nx, nz) = normal(line, k);
            let p = line[k];
            let side = |s: f32| room.land.at(p.0 + nx * r * s, p.1 + nz * r * s);
            if let (Some(a), Some(b)) = (side(1.0), side(-1.0)) {
                // Towards the lower side, at most a third of the way.
                let go = 0.33 * r * ((b - a) / (0.35 * r)).clamp(-1.0, 1.0);
                next[k] = (p.0 + nx * go, p.1 + nz * go);
            }
        }
        *line = next;
        smooth(line, pins, ((2.0 * (room.half)(0.5)) / gap).ceil().clamp(1.0, 4.0) as usize, 1);
    }
}

/// Let a line wear its bends.
fn wind(mut line: Vec<P>, mut pins: Vec<usize>, room: &Room, gap: f32) -> (Vec<P>, Vec<usize>) {
    let noise = Noise::new(room.seed ^ 0x3ea7_d3e2);
    let n = line.len();
    // Where each point set out from: it strays only so far.
    let mut home = line.clone();
    // The land's fall along it, over some ten widths.
    let wide = 2.0 * (room.half)(1.0);
    let span = ((5.0 * wide / gap).ceil() as usize).max(4);
    let ground: Vec<f32> = line.iter().map(|p| room.land.at(p.0, p.1).unwrap_or(0.0)).collect();
    let slack: Vec<f32> = (0..n)
        .map(|k| {
            let (a, b) = (k.saturating_sub(span), (k + span).min(n - 1));
            let grade = (ground[a] - ground[b]).max(0.0) / ((b - a).max(1) as f32 * gap);
            // Free under two blocks in a hundred, little over twelve.
            1.0 - 0.72 * ease(0.02, 0.12, grade)
        })
        .collect();
    // The level of its valley at each point: what lies well over it holds
    // the river in.
    // (Where it is led over a rise, the rise is its floor: it has to cut
    // through it anyway.)
    let floor: Vec<f32> = {
        let mut sums = vec![0.0f32; n + 1];
        for k in 0..n {
            sums[k + 1] = sums[k] + ground[k];
        }
        (0..n)
            .map(|k| {
                let (a, b) = (k.saturating_sub(span), (k + span).min(n - 1));
                (sums[b + 1] - sums[a]) / (b + 1 - a) as f32
            })
            .collect()
    };
    let total = length(&line).max(1.0);
    // Carried along with each point: its slack and its floor, by how far
    // along the first line it lay.
    let look = |v: &[f32], t: f32| v[((t * (v.len() - 1) as f32).round() as usize).min(v.len() - 1)];
    let mut t: Vec<f32> = (0..n).map(|k| k as f32 / (n - 1) as f32).collect();
    // A first unevenness to grow from.
    for k in 1..n - 1 {
        let w = 2.0 * (room.half)(t[k]);
        let push = 0.8 * w * noise.fbm((t[k] * total / (3.5 * w)) as f64, 0.37, 2, 2.0, 0.5) as f32 * slack[k];
        let (nx, nz) = normal(&home, k);
        if !pins.contains(&k) {
            line[k] = (home[k].0 + nx * push, home[k].1 + nz * push);
        }
    }
    let rounds = (100.0 + 320.0 * room.bends) as usize;
    let straight = total;
    for round in 0..rounds {
        let n = line.len();
        let turn = turns(&line);
        // Blocks along to the nearest end or pin.
        let mut free = vec![0.0f32; n];
        let mut from = 0.0;
        #[allow(clippy::needless_range_loop)]
        for k in 0..n {
            from = if k == 0 || pins.contains(&k) { 0.0 } else { from + gap };
            free[k] = from;
        }
        for k in (0..n).rev() {
            from = if k == n - 1 || pins.contains(&k) { 0.0 } else { from + gap };
            free[k] = free[k].min(from);
        }
        let mut felt = 0.0f32;
        let mut next = line.clone();
        for k in 0..n {
            let w = 2.0 * (room.half)(t[k]);
            // How sharp the turn is for its width, and what the water
            // brings of the turns upstream.
            let sharp = (turn[k] * w).clamp(-0.7, 0.7);
            let keep = (-gap / (1.7 * w)).exp();
            felt = felt * keep + sharp * (1.0 - keep);
            if free[k] <= 0.0 {
                continue;
            }
            let push = -sharp + 2.6 * felt;
            let (nx, nz) = normal(&line, k);
            // Outwards: away from the side it turns to.
            let mut go = -0.16 * w * push * look(&slack, t[k]) * ease(0.0, 2.5 * w, free[k]);
            // Only so far from where it set out.
            let (dx, dz) = (line[k].0 - home[k].0, line[k].1 - home[k].1);
            let off = dx.hypot(dz) / ((0.8 + 3.4 * room.bends) * w).max(1.0);
            if (dx * nx + dz * nz) * go > 0.0 {
                go *= (1.0 - off * off).max(0.0);
            }
            // Nor into the land over its valley's floor, nor off the map.
            let ahead = 0.5 * w + 3.0;
            let sign = go.signum();
            match room.land.at(line[k].0 + nx * sign * ahead, line[k].1 + nz * sign * ahead) {
                Some(g) => go *= 1.0 - ease(0.12 * w + 1.0, 0.35 * w + 5.0, g - look(&floor, t[k])),
                None => go = 0.0,
            }
            next[k] = (line[k].0 + nx * go, line[k].1 + nz * go);
        }
        line = next;
        smooth(&mut line, &pins, 1, 1);
        if round % 4 == 3 {
            // Points evenly apart again, each with what it carries.
            (line, home, t, pins) = even(&line, &home, &t, &pins, gap);
            cut_necks(&mut line, &mut home, &mut t, &mut pins, &|t| 2.0 * (room.half)(t), gap);
        }
        if length(&line) > straight * (1.0 + 1.1 * room.bends) {
            break;
        }
    }
    let (line, _, _, pins) = even(&line, &home, &t, &pins, gap);
    (line, pins)
}

/// What [`wind`] carries: the line, where its points set out from, how far
/// along they lay, and its pins.
type Carried = (Vec<P>, Vec<P>, Vec<f32>, Vec<usize>);

/// [`resample`], with what each point carries.
fn even(line: &[P], home: &[P], t: &[f32], pins: &[usize], gap: f32) -> Carried {
    let mut cuts: Vec<usize> = std::iter::once(0).chain(pins.iter().copied()).chain(std::iter::once(line.len() - 1)).collect();
    cuts.dedup();
    let (mut l, mut h, mut a) = (vec![line[0]], vec![home[0]], vec![t[0]]);
    let mut at = Vec::new();
    for w in cuts.windows(2) {
        let total = length(&line[w[0]..=w[1]]);
        let n = ((total / gap).round() as usize).max(1);
        let (mut k, mut done) = (w[0], 0.0);
        for i in 1..=n {
            let want = total * i as f32 / n as f32;
            while k + 1 < w[1] && done + dist(line[k], line[k + 1]) < want {
                done += dist(line[k], line[k + 1]);
                k += 1;
            }
            let u = if i == n { 1.0 } else { ((want - done) / dist(line[k], line[k + 1]).max(1e-6)).clamp(0.0, 1.0) };
            let k1 = if i == n { w[1] } else { k + 1 };
            let k0 = if i == n { w[1] } else { k };
            let lerp = |a: P, b: P| (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            l.push(lerp(line[k0], line[k1]));
            h.push(lerp(home[k0], home[k1]));
            a.push(t[k0] + (t[k1] - t[k0]) * u);
        }
        if pins.contains(&w[1]) {
            at.push(l.len() - 1);
        }
    }
    (l, h, a, at)
}

/// Where a bend has nearly closed, straight across its neck.
fn cut_necks(line: &mut Vec<P>, home: &mut Vec<P>, t: &mut Vec<f32>, pins: &mut [usize], wide: &dyn Fn(f32) -> f32, gap: f32) {
    let most = wide(1.0).max(1.0) * 1.7;
    let key = |p: P| ((p.0 / most).floor() as i32, (p.1 / most).floor() as i32);
    let n = line.len();
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    let mut gone = vec![false; n];
    let mut k = 0;
    while k < n {
        let (cx, cz) = key(line[k]);
        let w = wide(t[k]);
        let mut back: Option<usize> = None;
        for dz in -1..=1 {
            for dx in -1..=1 {
                for &j in cells.get(&(cx + dx, cz + dz)).into_iter().flatten() {
                    if !gone[j] && (k - j) as f32 * gap > 3.2 * w && dist(line[j], line[k]) < 1.6 * w && !pins.iter().any(|&p| p > j && p < k) {
                        back = Some(back.map_or(j, |b| b.min(j)));
                    }
                }
            }
        }
        if let Some(j) = back {
            for g in &mut gone[j + 1..k] {
                *g = true;
            }
        }
        cells.entry(key(line[k])).or_default().push(k);
        k += 1;
    }
    if !gone.iter().any(|g| *g) {
        return;
    }
    let mut place = vec![0; n];
    let mut kept = 0;
    for k in 0..n {
        place[k] = kept;
        if !gone[k] {
            (line[kept], home[kept], t[kept]) = (line[k], home[k], t[k]);
            kept += 1;
        }
    }
    line.truncate(kept);
    home.truncate(kept);
    t.truncate(kept);
    for p in pins.iter_mut() {
        *p = place[*p];
    }
    smooth(line, pins, 2, 2);
}

/// Whether a line crosses itself.
pub fn crosses(line: &[P]) -> bool {
    let cell = 16.0f32;
    let key = |p: P| ((p.0 / cell).floor() as i32, (p.1 / cell).floor() as i32);
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    let side = |p: P, q: P, r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    for k in 0..line.len().saturating_sub(1) {
        let (a, b) = (line[k], line[k + 1]);
        let (ka, kb) = (key(a), key(b));
        for j in ka.1.min(kb.1)..=ka.1.max(kb.1) {
            for i in ka.0.min(kb.0)..=ka.0.max(kb.0) {
                let list = cells.entry((i, j)).or_default();
                for &m in list.iter() {
                    if m + 1 < k {
                        let (c, d) = (line[m], line[m + 1]);
                        if side(c, d, a) * side(c, d, b) < 0.0 && side(a, b, c) * side(a, b, d) < 0.0 {
                            return true;
                        }
                    }
                }
                list.push(k);
            }
        }
    }
    false
}

/// A line without its loops: where it comes back within `near` blocks of a
/// place it left, what lies between is dropped, unless a pin does. For ways
/// found over a grid, which wander round hollows and step back on
/// themselves.
pub fn without_loops(line: &[P], pins: &[usize], near: f32) -> (Vec<P>, Vec<usize>) {
    let key = |p: P| ((p.0 / near).floor() as i32, (p.1 / near).floor() as i32);
    let mut kept: Vec<usize> = Vec::with_capacity(line.len());
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    let mut run = vec![0.0f32; line.len()];
    let mut floor = 0;
    for (k, &p) in line.iter().enumerate() {
        if k > 0 {
            run[k] = run[k - 1] + dist(line[k - 1], p);
        }
        let (cx, cz) = key(p);
        let mut back: Option<usize> = None;
        for dz in -1..=1 {
            for dx in -1..=1 {
                for &j in cells.get(&(cx + dx, cz + dz)).into_iter().flatten() {
                    // (Kept still: `kept` is in order.)
                    if let Ok(place) = kept.binary_search(&j)
                        && place >= floor
                        && run[k] - run[j] > 3.0 * near
                        && dist(line[j], p) < near
                    {
                        back = Some(back.map_or(place, |b| b.min(place)));
                    }
                }
            }
        }
        if let Some(place) = back {
            kept.truncate(place + 1);
        }
        kept.push(k);
        cells.entry(key(p)).or_default().push(k);
        if pins.contains(&k) {
            floor = kept.len() - 1;
        }
    }
    let at = pins.iter().map(|p| kept.binary_search(p).unwrap_or(0)).collect();
    (kept.iter().map(|&k| line[k]).collect(), at)
}
