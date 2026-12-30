//! The profile of rivers: their width, depth, bends, and the level of
//! their water; how they join, and part before the sea.

use super::course::{self, P, Room, dist};
use super::network::{End, Way};
use super::{Heights, Knot, Lake, Relief, River, Style, ease, mix};
use crate::noise::Noise;
use std::collections::HashMap;

/// Rivers laid out, ready to be laid ([`super::lay`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Net {
    pub rivers: Vec<River>,
    pub lakes: Vec<Lake>,
    pub style: Style,
}

const CELL: f32 = 32.0;

/// Where the rivers laid out so far run.
#[derive(Default)]
struct Near {
    cells: HashMap<(i32, i32), Vec<(u32, u32)>>,
    widest: f32,
}

impl Near {
    fn add(&mut self, id: u32, r: &River) {
        for (k, p) in r.knots.iter().enumerate() {
            self.widest = self.widest.max(p.half);
            self.cells.entry(((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)).or_default().push((id, k as u32));
        }
    }

    /// The river whose water comes nearest a place, within `reach` blocks
    /// of its edge: the river, its knot, and how far.
    fn edge(&self, rivers: &[River], p: P, reach: f32) -> Option<(u32, u32, f32)> {
        let r = ((reach + self.widest) / CELL).ceil() as i32;
        let (cx, cz) = ((p.0 / CELL).floor() as i32, (p.1 / CELL).floor() as i32);
        let mut best: Option<(u32, u32, f32)> = None;
        for z in cz - r..=cz + r {
            for x in cx - r..=cx + r {
                for &(id, k) in self.cells.get(&(x, z)).into_iter().flatten() {
                    let q = &rivers[id as usize].knots[k as usize];
                    let e = dist(p, (q.x, q.z)) - q.half;
                    if e <= reach && best.is_none_or(|b| e < b.2) {
                        best = Some((id, k, e));
                    }
                }
            }
        }
        best
    }
}

/// Half the width and the depth of a river that has `share` of the largest
/// one's water.
pub fn size(style: &Style, share: f32) -> (f32, f32) {
    let share = share.clamp(0.0, 1.0);
    let half = 0.5 * style.width * share.sqrt().max(0.16);
    (half.max(1.2), (style.depth * share.powf(0.4)).max(1.4).min(1.0 + 1.1 * half))
}

/// Lay out rivers over a relief. `natural` false keeps the ways as they
/// are given (drawn by hand, and wanted so).
pub fn lay_out(land: &Relief, ways: &[Way], lakes: Vec<Lake>, style: &Style, natural: bool, stop: &dyn Fn() -> bool) -> Option<Net> {
    let mut net = Net { rivers: Vec::with_capacity(ways.len()), lakes, style: *style };
    let mut near = Near::default();
    let most = ways.iter().filter_map(|w| w.flow.last()).fold(1.0f32, |a, b| a.max(*b));
    // The place of each way among the rivers.
    let mut place: Vec<Option<u32>> = Vec::with_capacity(ways.len());
    let mut arms = Vec::new();
    for (n, way) in ways.iter().enumerate() {
        if stop() {
            return None;
        }
        let made = one(land, way, &mut net, &near, &place, most, natural, n as u64);
        place.push(made.map(|r| {
            let id = net.rivers.len() as u32;
            near.add(id, &r);
            if way.end == End::Sea && r.joins.is_none() {
                arms.push(id);
            }
            net.rivers.push(r);
            id
        }));
    }
    for id in arms {
        delta(land, &mut net, &mut near, id);
    }
    Some(net)
}

#[allow(clippy::too_many_arguments)]
fn one(land: &Relief, way: &Way, net: &mut Net, near: &Near, place: &[Option<u32>], most: f32, natural: bool, n: u64) -> Option<River> {
    let style = net.style;
    let mut line = way.line.clone();
    if line.len() < 2 {
        return None;
    }
    let wanted = match way.end {
        // What it joined is not there: nor is it.
        End::Joins(p) => Some((*place.get(p as usize)?)?),
        _ => None,
    };
    let last = line.len() - 1;
    if let Some(id) = wanted {
        // It ends on the river as it now runs.
        let p = line[last];
        let q = net.rivers[id as usize].knots.iter().min_by(|a, b| dist(p, (a.x, a.z)).total_cmp(&dist(p, (b.x, b.z))))?;
        line[last] = (q.x, q.z);
    }
    // How its water grows along it, by share of its length.
    let run: Vec<f32> = std::iter::once(0.0)
        .chain(line.windows(2).scan(0.0, |s, w| {
            *s += dist(w[0], w[1]);
            Some(*s)
        }))
        .collect();
    let total = run[last].max(1e-3);
    let flow = |t: f32| -> f32 {
        let k = run.partition_point(|r| *r < t * total).clamp(1, last);
        let u = ((t * total - run[k - 1]) / (run[k] - run[k - 1]).max(1e-3)).clamp(0.0, 1.0);
        mix(way.flow[k - 1], way.flow[k], u) / most
    };
    let half = |t: f32| size(&style, flow(t)).0;
    let (mut line, at) = if natural { course::natural(&line, &way.pins, &Room { land, half: &half, bends: style.bends, seed: style.seed.wrapping_add(n.wrapping_mul(0x9e37_79b9)) }) } else { (line, way.pins.clone()) };
    let gap = (0.5 * half(1.0)).clamp(1.0, 3.0);
    let pins;
    (line, pins) = course::resample(&line, &at, gap);
    course::smooth(&mut line, &pins, 1, 2);
    // Where it first comes to another river's water, it joins it, a little
    // further down, leaning into its way.
    let full = line.len();
    let mut joins = None;
    // How much of its end lies in or right beside the water it joins.
    let mut beside = 0usize;
    if !near.cells.is_empty() {
        let mut found = None;
        for (k, p) in line.iter().enumerate() {
            let own = half(k as f32 / full as f32);
            if let Some((id, knot, _)) = near.edge(&net.rivers, *p, 1.5 * own + 2.0) {
                found = Some((k, id, knot));
                break;
            }
        }
        if let Some((k, id, knot)) = found {
            let other = &net.rivers[id as usize].knots;
            let own = half(k as f32 / full as f32);
            // Back far enough for the turn.
            let from = k.saturating_sub((2.5 * own / gap) as usize);
            line.truncate(from + 1);
            if line.len() < 6 {
                return None;
            }
            let o = &other[knot as usize];
            let want = o.s + 1.2 * (o.half + own);
            let mut j = knot as usize;
            while j + 1 < other.len() && other[j].s < want {
                j += 1;
            }
            let e = &other[j];
            let (a, b) = (line[from.min(line.len() - 1)], (e.x, e.z));
            let back = line[line.len().saturating_sub(4)];
            let l = dist(a, b).max(1.0);
            let unit = |x: f32, z: f32| {
                let m = x.hypot(z).max(1e-6);
                (x / m, z / m)
            };
            let ta = unit(a.0 - back.0, a.1 - back.1);
            let (f, g) = (&other[j.saturating_sub(2)], &other[(j + 2).min(other.len() - 1)]);
            let along = unit(g.x - f.x, g.z - f.z);
            let across = unit(b.0 - a.0, b.1 - a.1);
            let tb = unit(along.0 + 0.7 * across.0, along.1 + 0.7 * across.1);
            let steps = (l / gap).ceil().max(2.0) as usize;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let (t2, t3) = (t * t, t * t * t);
                let (h0, h1, h2, h3) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
                line.push((h0 * a.0 + h1 * l * ta.0 + h2 * b.0 + h3 * l * tb.0, h0 * a.1 + h1 * l * ta.1 + h2 * b.1 + h3 * l * tb.1));
            }
            joins = Some((id, e.level));
            beside = line.iter().rev().take_while(|p| near.edge(&net.rivers, **p, 1.6 * own + 5.0).is_some_and(|n| n.0 == id)).count();
        }
    }
    let end = joins.map(|j| j.1);
    let m = line.len();
    let knots: Vec<Knot> = line
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let (half, depth) = size(&style, flow(k as f32 / (m.max(full) - 1).max(1) as f32));
            // It rises from nothing: a spring.
            let spring = if land.wet(line[0].0, line[0].1).is_some() { 1.0 } else { ease(-4.0, 10.0 * half, k as f32 * gap) };
            Knot { x: p.0, z: p.1, half: mix(1.0, half, spring), depth: mix(1.4, depth, spring), ..Knot::default() }
        })
        .collect();
    let mut river = River { knots, joins: joins.map(|j| j.0) };
    let to_sea = way.end == End::Sea && joins.is_none();
    if to_sea && let Some(sea) = style.sea {
        // (Where it was told to end, it ends.)
        out_to_sea(land, &mut river.knots, sea, gap, way.pins.last() == Some(&last));
    }
    let pond = if way.end == End::Pond && joins.is_none() { pond(&mut river.knots, gap) } else { m };
    narrow(land, &mut river.knots, pond, gap);
    profile(land, &mut river.knots, &net.lakes, &style, end.map(|e| (e, beside)), pond, gap);
    Some(river)
}

/// The pond a river ends in: its last stretch, swollen. Where it begins.
fn pond(knots: &mut [Knot], gap: f32) -> usize {
    let n = knots.len();
    let full = n as f32 * gap;
    let last = knots[n - 1];
    let r = (1.6 * last.half + 4.0).max(5.0).min(full / 5.0).max(2.0);
    let long = ((2.6 * r / gap).ceil() as usize).min(n / 2);
    // Curved along its middle, and wider at one end than the other: no plain
    // round.
    let line: Vec<P> = knots.iter().map(|k| (k.x, k.z)).collect();
    let side = if last.x.floor() as i32 & 1 == 0 { 1.0 } else { -1.0 };
    for (i, q) in knots[n - long..].iter_mut().enumerate() {
        let t = (i + 1) as f32 / long as f32;
        let round = r * (std::f32::consts::FRAC_PI_2 * (t / 0.55).min(1.0)).sin().powf(0.7) * (0.9 + 0.22 * (4.4 * t + 0.6).cos());
        let (nx, nz) = course::normal(&line, n - long + i);
        let aside = side * 0.55 * r * (std::f32::consts::PI * t).sin().powi(2);
        (q.x, q.z) = (q.x + nx * aside, q.z + nz * aside);
        q.half = if t < 0.5 { q.half.max(round) } else { round.max(1.0) };
        q.depth = mix(q.depth, (0.5 * r).clamp(2.0, 5.0), ease(0.0, 0.5, t));
    }
    n - long
}

/// On a steep slope the same water runs fast in a narrow bed: down to a
/// third of its width, spreading again little by little where it slows. Up
/// to knot `until`.
fn narrow(land: &Relief, knots: &mut [Knot], until: usize, gap: f32) {
    let n = knots.len();
    let ground: Vec<f32> = knots.iter().map(|k| land.at(k.x, k.z).unwrap_or(f32::NAN)).collect();
    #[allow(clippy::needless_range_loop)]
    for k in 0..until.min(n) {
        let r = ((2.0 * knots[k].half).max(10.0) / gap).ceil() as usize;
        let (a, b) = (k.saturating_sub(r), (k + r).min(n - 1));
        let grade = (ground[a] - ground[b]) / ((b - a).max(1) as f32 * gap);
        if grade > 0.0 {
            let steep = ease(0.06, 0.32, grade);
            knots[k].half = (knots[k].half * (1.0 - 0.66 * steep)).max(knots[k].half.min(1.5));
            knots[k].depth = (knots[k].depth * (1.0 - 0.4 * steep)).max(1.4);
        }
    }
    for k in 1..n {
        knots[k].half = knots[k].half.min(knots[k - 1].half + if k < until { 0.1 } else { 0.8 } * gap);
    }
    for k in (0..until.min(n - 1)).rev() {
        knots[k].half = knots[k].half.min(knots[k + 1].half + 0.25 * gap);
    }
}

/// Its channel goes on over the sea's floor until it has faded into it.
fn out_to_sea(land: &Relief, knots: &mut Vec<Knot>, sea: f32, gap: f32, ends: bool) {
    // It starts to fade where it reaches the sea.
    let n = knots.len();
    let shore = (0..n).rev().take_while(|&k| land.at(knots[k].x, knots[k].z).is_none_or(|h| h < sea - 0.5)).last().unwrap_or(n);
    let last = knots[n - 1];
    let back = knots[n.saturating_sub(6)];
    let (mut hx, mut hz) = (last.x - back.x, last.z - back.z);
    let l = hx.hypot(hz).max(1e-3);
    (hx, hz) = (hx / l, hz / l);
    let long = (9.0 * last.half).clamp(20.0, 120.0);
    let mut p = last;
    let mut run = 0.0;
    while run < long && !ends {
        let mut best = (f32::MAX, hx, hz);
        for a in [-0.4f32, -0.2, 0.0, 0.2, 0.4] {
            let (s, c) = a.sin_cos();
            let (dx, dz) = (hx * c - hz * s, hx * s + hz * c);
            if let Some(h) = land.at(p.x + 6.0 * dx, p.z + 6.0 * dz)
                && h + a.abs() < best.0
            {
                best = (h + a.abs(), dx, dz);
            }
        }
        if best.0 == f32::MAX {
            break;
        }
        (hx, hz) = (0.8 * hx + 0.2 * best.1, 0.8 * hz + 0.2 * best.2);
        let l = hx.hypot(hz).max(1e-6);
        (hx, hz) = (hx / l, hz / l);
        p.x += hx * gap;
        p.z += hz * gap;
        run += gap;
        if land.at(p.x, p.z).is_none_or(|h| h > sea + 0.5) {
            break;
        }
        knots.push(p);
    }
    let m = knots.len();
    if shore < m {
        for (k, q) in knots[shore..].iter_mut().enumerate() {
            let t = k as f32 / (m - shore).max(1) as f32;
            q.under = t.max(1e-3);
            // It spreads as it slows.
            q.half *= 1.0 + 0.8 * t;
        }
    }
}

/// The level of the water and what follows from it.
pub(super) fn profile(land: &impl Heights, knots: &mut [Knot], lakes: &[Lake], style: &Style, end: Option<(i16, usize)>, pond: usize, gap: f32) {
    let n = knots.len();
    let line: Vec<P> = knots.iter().map(|k| (k.x, k.z)).collect();
    let mut s = 0.0;
    for k in 0..n {
        if k > 0 {
            s += dist(line[k - 1], line[k]);
        }
        knots[k].s = s;
    }
    let wide = 2.0 * knots[pond.min(n) - 1].half;
    // The lowest ground across it, where its water must not stand over its
    // banks; and the water it goes through.
    let mut held: Vec<Option<i16>> = vec![None; n];
    let mut lake_at: Vec<Option<usize>> = vec![None; n];
    let mut shore = vec![false; n];
    let mut low: Vec<f32> = (0..n)
        .map(|k| {
            let (nx, nz) = course::normal(&line, k);
            let r = knots[k].half + 1.0;
            let mut g = f32::MAX;
            for t in [-1.0f32, -0.6, 0.0, 0.6, 1.0] {
                if let Some(h) = land.at(line[k].0 + nx * r * t, line[k].1 + nz * r * t) {
                    g = g.min(h);
                }
            }
            if g == f32::MAX { land.at(line[k].0, line[k].1).unwrap_or(0.0) } else { g }
        })
        .collect();
    for k in 0..n {
        let (x, z) = line[k];
        if knots[k].under > 0.0 {
            held[k] = style.sea.map(|s| s.round() as i16);
        } else if let Some(w) = land.wet(x, z) {
            held[k] = Some(w.round() as i16);
        } else if let Some(l) = lakes.iter().position(|l| l.holds(x, z) && land.at(x, z).is_some_and(|h| h < l.level as f32 - 0.5)) {
            held[k] = Some(lakes[l].level);
            lake_at[k] = Some(l);
        }
    }
    if let Some((e, beside)) = end {
        for h in held.iter_mut().rev().take(beside.max(1)) {
            *h = Some(e);
        }
    }
    // Whether a lower lake lies beside it: it falls into that one before it
    // runs along it.
    let lower = |k: usize, level: i16| {
        let (nx, nz) = course::normal(&line, k);
        let r = knots[k].half;
        lakes.iter().filter(|l| l.level < level).any(|l| {
            [-r - 7.0, -r - 3.0, -r, 0.0, r, r + 3.0, r + 7.0].iter().any(|s| {
                let (x, z) = (line[k].0 + nx * s, line[k].1 + nz * s);
                l.holds(x, z) && land.at(x, z).is_some_and(|h| h < l.level as f32 + 0.5)
            })
        })
    };
    // A lake's level goes on a little past its edges, up its river and down
    // it: no fall stands in its shore.
    for k in 0..n {
        let Some(l) = lake_at[k] else { continue };
        let long = ((2.0 * knots[k].half + 6.0) / gap).ceil() as usize;
        for j in k.saturating_sub(long)..(k + long + 1).min(n) {
            if j > k && held[j].is_none() && lower(j, lakes[l].level) {
                break;
            }
            if held[j].is_none() {
                held[j] = Some(lakes[l].level);
                shore[j] = true;
            }
        }
    }
    // Nor beside it: as long as it runs along the shore of a lake it has
    // left, it stays at its level.
    for k in 1..n {
        if held[k].is_some() || !shore[k - 1] {
            continue;
        }
        let Some(level) = held[k - 1].filter(|l| !lower(k, *l)) else { continue };
        let (nx, nz) = course::normal(&line, k);
        let wet = |s: f32| {
            let (x, z) = (line[k].0 + nx * s, line[k].1 + nz * s);
            lakes.iter().any(|l| l.level == level && l.holds(x, z)) && land.at(x, z).is_some_and(|h| h < level as f32 + 0.5)
        };
        let r = knots[k].half;
        if [-1.0f32, 1.0].iter().any(|s| wet(s * r) || wet(s * (r + 3.0)) || wet(s * (r + 7.0))) {
            (held[k], shore[k]) = (Some(level), true);
        }
    }
    // Never up again: the least so far, evened out over some three widths
    // (which only digs more, and keeps it going down).
    let mut run = f32::MAX;
    for g in &mut low {
        run = run.min(*g);
        *g = run;
    }
    // Its pond is level, under all its shores.
    if pond < n {
        let least = low[n - 1];
        low[pond..].fill(least);
    }
    let reach = ((3.0 * wide / gap).ceil() as usize).max(3);
    let mut sums = vec![0.0f64; n + 1];
    for k in 0..n {
        sums[k + 1] = sums[k] + low[k] as f64;
    }
    let even: Vec<f32> = (0..n)
        .map(|k| {
            let r = reach.min(k).min(n - 1 - k);
            ((sums[k + r + 1] - sums[k - r]) / (2 * r + 1) as f64) as f32
        })
        .collect();
    let sea = style.sea.map_or(f32::MIN, |s| s.round());
    let mut level: Vec<f32> = (0..n).map(|k| ((even[k].min(low[k] + 0.4) + 0.5).floor() - 1.0).max(sea)).collect();
    if let Some((e, beside)) = end {
        // It comes down to the river it joins over its last stretch, not
        // at its bank.
        let last = n - beside.clamp(1, n);
        for k in 0..last {
            level[k] = level[k].min(e as f32 + ((knots[last].s - knots[k].s) / 5.0).floor());
        }
        level[n - 1] = e as f32;
    }
    // Water there already keeps its level: above it the river is no lower,
    // below it no higher.
    let mut floor = f32::MIN;
    for k in (0..n).rev() {
        if let Some(h) = held[k] {
            level[k] = h as f32;
            floor = floor.max(h as f32);
        }
        level[k] = level[k].max(floor);
    }
    if pond < n {
        let l = level[n - 1];
        level[pond..].fill(l);
        // By hand it comes down to its pond a block at a time too, where
        // that is not a true fall.
        if style.by_hand && level[pond - 1] - l <= 4.0 {
            let every = (0.5 * wide).clamp(8.0, 60.0);
            for k in (0..pond).rev() {
                if held[k].is_some() {
                    break;
                }
                level[k] = level[k].min(l + ((knots[pond].s - knots[k].s) / every).ceil().max(1.0));
            }
        }
    }
    let mut run = f32::MAX;
    for l in &mut level {
        run = run.min(*l);
        *l = run;
    }
    let smooth: Vec<f32> = (0..n).map(|k| even[k].min(low[k] + 0.4) - 0.5).collect();
    let halves: Vec<f32> = knots.iter().map(|k| k.half).collect();
    // (High falls and long pools: a slope is a few places to look at, not a
    // flight of steps.)
    let plunge = crate::river::pools_and_falls_by(&mut level, gap, &|k| halves[k], &|k| held[k].is_some() || k >= pond, 0.62, 10);
    // How steep it is, over some eight widths.
    let span = ((4.0 * wide / gap).ceil() as usize).clamp(8, 200);
    let turn = course::turns(&line);
    let noise = Noise::new(style.seed ^ 0x77aa);
    let mut felt = 0.0f32;
    let mut slope = f32::MIN;
    for k in 0..n {
        let (a, b) = (k.saturating_sub(span), (k + span).min(n - 1));
        let grade = (smooth[a] - smooth[b]).max(0.0) / (knots[b].s - knots[a].s).max(1.0);
        let q = &mut knots[k];
        q.level = level[k] as i16;
        slope = level[k].max(slope - 0.22 * if k > 0 { dist(line[k - 1], line[k]) } else { 0.0 });
        q.floor = slope;
        q.gentle = 1.0 - ease(0.006, 0.07, grade);
        let w = 2.0 * q.half;
        let keep = (-gap / (1.2 * w)).exp();
        felt = felt * keep + turn[k] * w * (1.0 - keep);
        q.bend = (felt / 0.38).clamp(-1.0, 1.0);
        q.depth += plunge[k];
        // Bars where it is wide, neither steep nor still, here and there.
        let some = noise.fbm(q.x as f64 / (14.0 * w as f64).max(60.0), q.z as f64 / (14.0 * w as f64).max(60.0), 2, 2.0, 0.5) as f32;
        let place = ease(0.002, 0.008, grade) * (1.0 - ease(0.03, 0.06, grade)) * ease(4.0, 8.0, q.half) * ease(-0.1, 0.25, some + 0.6 * (style.braids - 0.5));
        q.braids = (place * style.braids * 2.0).min(1.0) * (1.0 - q.bend.abs()) * if q.under > 0.0 { 0.0 } else { 1.0 };
        q.half *= 1.0 + 0.7 * q.braids;
        q.depth *= 1.0 - 0.35 * q.braids;
        // (Not where it joins a river, which is no still water.)
        let joined = end.is_some_and(|e| k + e.1.max(1) >= n) && lake_at[k].is_none();
        if held[k].is_some() && q.under == 0.0 && !shore[k] && !joined {
            q.under = 1.0;
        }
    }
    // In and out of a lake its channel fades over a width.
    let fade = ((wide / gap).ceil() as usize).max(1);
    let under: Vec<f32> = knots.iter().map(|k| k.under).collect();
    for k in 0..n {
        if under[k] == 1.0 {
            let away = (1..=fade).find(|r| k >= *r && under[k - r] < 1.0 || k + r < n && under[k + r] < 1.0).unwrap_or(fade);
            knots[k].under = away as f32 / fade as f32;
        }
    }
}

/// Arms of a river that reaches the sea over low land.
fn delta(land: &Relief, net: &mut Net, near: &mut Near, id: u32) {
    let style = net.style;
    let Some(sea) = style.sea else { return };
    let main = &net.rivers[id as usize].knots;
    let Some(shore) = main.iter().position(|k| k.under > 0.0) else { return };
    let m = main[shore];
    if style.delta < 0.05 || m.half < 4.0 {
        return;
    }
    // From where the land is at most three blocks over the sea, some ten
    // widths up at most.
    let up = main[..shore].iter().rposition(|k| m.s - k.s > 24.0 * m.half * style.delta.max(0.3) || land.at(k.x, k.z).is_none_or(|h| h > sea + 3.5)).map_or(0, |k| k + 1);
    let long = m.s - main[up].s;
    if long < 6.0 * m.half {
        return;
    }
    let main = main.clone();
    let gap = (main[1].s - main[0].s).clamp(1.0, 3.0);
    let mut arms: Vec<(usize, f32)> = vec![(up, 1.0), (up, -1.0)];
    if long > 14.0 * m.half {
        arms[1].0 = up + (shore - up) / 3;
    }
    let noise = Noise::new(style.seed ^ 0xde17a);
    for (k, side) in arms {
        let from = main[k];
        let to = main[(k + 6).min(main.len() - 1)];
        let heading = (to.z - from.z).atan2(to.x - from.x);
        let half = from.half * 0.62;
        let mut p = (from.x, from.z);
        let mut line = vec![p];
        let mut run = 0.0f32;
        let mut wet = false;
        while run < 3.0 * long {
            let swing = side * (0.95 - 0.35 * ease(0.0, long, run)) + 0.5 * noise.fbm((run / (7.0 * half)) as f64, (side * 9.0) as f64, 2, 2.0, 0.5) as f32;
            let a = heading + swing;
            p = (p.0 + a.cos() * gap, p.1 + a.sin() * gap);
            run += gap;
            let Some(h) = land.at(p.0, p.1) else { break };
            // Into higher land: no arm this way.
            if h > sea + 4.5 {
                break;
            }
            line.push(p);
            if h < sea - 0.5 {
                wet = true;
                break;
            }
        }
        // Nor one that runs into another river.
        let clear = 2.2 * from.half;
        let free = line.iter().all(|p| dist(*p, line[0]) < clear * 2.5 || near.edge(&net.rivers, *p, half + 4.0).is_none());
        if !wet || !free || run < 4.0 * half {
            continue;
        }
        let mut knots: Vec<Knot> = line.iter().map(|p| Knot { x: p.0, z: p.1, half, depth: (0.7 * from.depth).max(1.6), ..Knot::default() }).collect();
        out_to_sea(land, &mut knots, sea, gap, false);
        profile(land, &mut knots, &net.lakes, &style, None, usize::MAX, gap);
        // It leaves at the river's own level, and only goes down.
        let mut run = from.level;
        for q in &mut knots {
            run = run.min(q.level.max(sea.round() as i16));
            q.level = run;
        }
        let first = (from.half / gap) as usize;
        for q in knots.iter_mut().take(first) {
            q.level = from.level;
        }
        let r = River { knots, joins: Some(id) };
        near.add(net.rivers.len() as u32, &r);
        net.rivers.push(r);
    }
}
