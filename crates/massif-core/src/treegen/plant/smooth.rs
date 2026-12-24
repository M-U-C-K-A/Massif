//! The tree of a species that has a [habit](crate::treegen::habit), as fine
//! as a picture needs it: the very plan its blocks are laid along, so that
//! the picture and the blocks, the game's or a mod's, are one tree.
//!
//! - Its wood is as thick as it is, whatever the thinnest block there is:
//!   a stem runs from under the ground to its tip and thins all the way, a
//!   limb starts in the middle of the wood it leaves, a third as thick as it
//!   at most, and thins to its end. (The laying in blocks rounds both up.)
//! - Fine branches fan out from a limb's end into its mass of leaves, to
//!   just under its edge, and carry the shoots, the twigs and the leaves. A
//!   weeping species' let their strands hang from there.
//! - A conifer's boughs carry flat sprays of needles to both sides all along
//!   them, from the stem to their tip, and its stem carries some between
//!   them. A pine's needles stand all round their shoots.
//! - A dead tree keeps some of its twigs, and a fallen one lies before its
//!   stump, on the ground.

use super::*;
use crate::treegen::habit::{Limb, Mass, Plan, Stem};
use crate::treegen::withered::Fallen;

type P3 = [f64; 3];

/// The golden angle.
const GOLD: f64 = 2.399_963;

fn v(p: P3) -> V {
    p.map(|c| c as f32)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// How a species with a habit is drawn: its leaves' kind by its boughs and
/// the names of its wood and leaves.
pub(super) fn leaf(p: &TreeParams, plan: &Plan) -> Leaf {
    let has = |names: &[&str]| names.iter().any(|n| p.habit.contains(n));
    match () {
        _ if has(&["pine"]) => Leaf::Pine,
        _ if plan.habit.whorl > 0.0 || has(&["cedar", "juniper", "yew"]) => Leaf::Spruce,
        _ if has(&["birch", "aspen", "poplar", "cottonwood"]) => Leaf::Birch,
        _ if has(&["willow"]) => Leaf::Willow,
        _ if has(&["maple"]) => Leaf::Maple,
        _ if has(&["oak", "hawthorn"]) => Leaf::Oak,
        _ => Leaf::Beech,
    }
}

/// How thick its wood is against the plan's, as thick as a tree that tall
/// has it: a spruce of 8 blocks a quarter of a block at its foot. (The plan
/// is laid in blocks, whose thinnest piece already is wider than a twig.)
pub(super) fn slim(plan: &Plan) -> f64 {
    lerp(0.6, 0.78, ((plan.height - 8.0) / 22.0).clamp(0.0, 1.0))
}

/// The half width of stem `s` at the height `z`, down to a point at `tip`.
pub(super) fn girth(plan: &Plan, s: &Stem, z: f64, tip: f64) -> f64 {
    (slim(plan) * s.radius(z)).min(0.012 + 0.06 * (tip - z).max(0.0))
}

/// How high a stem's wood goes in the picture: a conifer's to its tip.
pub(super) fn tip(plan: &Plan, s: &Stem) -> f64 {
    let whole = if plan.habit.conifer() { s.height - 0.2 } else { s.end };
    plan.cut.map_or(whole, |c| c.min(whole))
}

/// How thick a limb is halfway along, where others leave it.
fn middle(line: &[(V, f32)]) -> f64 {
    line[line.len() / 2].1 as f64
}

/// `line` closed beyond its end, where that shows.
fn closed(mut line: Vec<(V, f32)>) -> Vec<(V, f32)> {
    if let [.., (b, _), (a, _)] = line[..] {
        line.push((add(a, mul(norm(sub(a, b)), 0.03)), 0.004));
    }
    line
}

/// The line of a limb whose foot is at most `most` thick, as the picture has
/// it.
fn drawn(plan: &Plan, l: &Limb, most: f64) -> Vec<(V, f32)> {
    let k = (most / l.line[0][3]).min(slim(plan));
    let line = l.line.iter().map(|q| (v([q[0], q[1], q[2]]), (q[3] * k).max(0.012) as f32)).collect();
    if plan.bare { closed(line) } else { line }
}

/// What lies on the ground of a tree that fell: its trunk, then its limbs,
/// each after the one it forks from.
fn lying(plan: &Plan, fallen: &Fallen) -> Vec<Vec<(V, f32)>> {
    let k = slim(plan);
    let mut trunk: Vec<(V, f32)> = fallen.line.iter().map(|q| (v([q[0], q[1], k * q[2]]), (k * q[3]) as f32)).collect();
    trunk.reverse();
    let mut trunk = closed(trunk);
    trunk.reverse();
    let mut out = vec![closed(trunk)];
    let end = fallen.line.last().map_or(0.0, |q| q[0]);
    // (Thinner than the plan has it, the trunk lies lower, and its limbs with
    // it.)
    let mut lower: Vec<f64> = Vec::with_capacity(fallen.limbs.len());
    for l in &fallen.limbs {
        let r = Fallen::girth(plan, l.line[0][0].min(end));
        // (The limbs at its end are what the trunk goes on in.)
        let most = match l.of {
            Some(o) => 0.55 * middle(&out[1 + o]),
            None if l.line[0][0] > end - 0.6 => 0.8 * k * r,
            None => k * r / 3.0,
        };
        let by = l.of.map_or((1.0 - k) * r, |o| lower[o]) as f32;
        lower.push(by as f64);
        out.push(drawn(plan, l, most).into_iter().map(|(at, r)| ([at[0], at[1], (at[2] - by).max(r)], r)).collect());
    }
    out
}

/// The plan's wood: its stems, the first the tallest, then the trunk that
/// fell off them, then its limbs, then its boughs, each a line of points and
/// half widths from its foot.
pub(super) fn wood(plan: &Plan) -> Vec<Vec<(V, f32)>> {
    let mut out = Vec::with_capacity(plan.stems.len() + plan.limbs.len() + plan.boughs.len());
    for s in &plan.stems {
        let top = tip(plan, s);
        let n = ((top + 0.6) / 0.35).ceil().max(2.0) as usize;
        let at = |i: usize| lerp(-0.6, top, i as f64 / n as f64);
        // (A broken one is as thick up to there, and closed.)
        let to = if plan.cut.is_some() { f64::INFINITY } else { top };
        let mut line: Vec<(V, f32)> = (0..=n).map(|i| (v(s.point(at(i))), girth(plan, s, at(i), to) as f32)).collect();
        if plan.cut.is_some() {
            line.push((v(s.point(top + 0.03)), 0.005));
        }
        out.push(line);
    }
    if let Some(fallen) = &plan.fallen {
        out.extend(lying(plan, fallen));
    }
    for l in &plan.limbs {
        let first = l.line[0];
        // (The topmost limbs are what the stem parts into, near as thick,
        // and one that leaves another halfway is half of it.)
        let most = match l.of {
            Some(o) => 0.55 * middle(&out[plan.stems.len() + o]),
            None if plan.masses[l.mass].top > 0 => 0.8 * slim(plan) * plan.stems[l.stem].radius(first[2]),
            None => slim(plan) * plan.stems[l.stem].radius(first[2]) / 3.0,
        };
        out.push(drawn(plan, l, most));
    }
    for b in &plan.boughs {
        let from = slim(plan) * plan.stems[0].radius(b.at[2]);
        let r = (0.014 + 0.014 * b.length).min(from / 3.0);
        let n = (b.length / 0.3).ceil().max(3.0) as usize;
        out.push(
            (0..=n)
                .map(|i| {
                    let t = i as f64 / n as f64;
                    (v(b.point(t * b.length)), lerp(r, 0.008, t) as f32)
                })
                .collect(),
        );
    }
    out
}

/// The buttresses of the plan, each to where its blocks end.
fn buttresses(plan: &Plan) -> Vec<Buttress> {
    let from = slim(plan) * plan.stems[0].radius(0.3);
    plan.fins
        .iter()
        .map(|f| {
            let (x, y) = (f.way.0 as f64, f.way.1 as f64);
            let (east, south) = (x * (from + f.reach) + y.abs() * f.across, y * (from + f.reach) + x.abs() * f.across);
            Buttress { way: south.atan2(east) as f32, height: f.height as f32, half: 0.25 * slim(plan) as f32, from: from as f32, to: east.hypot(south) as f32 }
        })
        .collect()
}

/// The roots stem `s` stands on, uneven, down into the ground, or the ridges
/// of its buttresses: none under a slip of a tree.
fn roots(plan: &Plan, s: &Stem, rng: &mut Rng) -> Vec<Vec<(V, f32)>> {
    if !plan.fins.is_empty() {
        let foot = v(s.point(0.0));
        let ridge = |b: Buttress| -> Vec<(V, f32)> {
            let at = |out: f32, z: f32| add(foot, [b.way.cos() * out, b.way.sin() * out, z]);
            let down = (0..4).map(|i| b.height * (1.0 - i as f32 / 4.0)).map(|z| (at(b.out(z), z), 0.6 * b.half));
            std::iter::once((at(0.3 * b.from, b.height), b.half)).chain(down).chain([(at(b.to, -0.3), 0.3 * b.half)]).collect()
        };
        return buttresses(plan).into_iter().map(ridge).collect();
    }
    let r = slim(plan) * s.radius(0.3);
    if r < 0.1 {
        return Vec::new();
    }
    let n = if r < 0.2 { 3 } else { 4 + (rng.f() * 2.0) as usize };
    let mut round = hash3(s.foot.0, s.foot.1, 7, plan.seed) * TAU;
    let foot = v(s.point(0.0));
    let r = r as f32;
    (0..n)
        .map(|_| {
            round += TAU / n as f32 * (0.75 + 0.5 * rng.f());
            let (out, long) = ([round.cos(), round.sin(), 0.0], r * (1.5 + 1.6 * rng.f()));
            let side = mul([-out[1], out[0], 0.0], rng.s() * 0.25 * long);
            let p = |k: f32, z: f32| add(foot, add(mul(out, k), [0.0, 0.0, z]));
            vec![
                (p(r * 0.25, r * 1.5), r * 0.55),
                (p(r * 0.8, r * 0.55), r * 0.45),
                (add(p(r + long * 0.4, 0.06), mul(side, 0.4)), r * 0.28),
                (add(p(r + long, -0.3), side), r * 0.08),
            ]
        })
        .collect()
}

/// How far from the middle of mass `m` its edge lies along `way`, were it at
/// the share `part` of the way there.
fn edge(plan: &Plan, m: &Mass, way: P3, part: f64) -> P3 {
    let at = |t: f64| [0, 1, 2].map(|i| m.at[i] + way[i] * t);
    let (mut lo, mut hi) = (0.0, 2.5 * m.wide.max(m.up).max(m.down));
    for _ in 0..14 {
        let mid = (lo + hi) / 2.0;
        if m.depth(&plan.habit, at(mid), 0.0) < part { lo = mid } else { hi = mid }
    }
    at(lo)
}

/// The fine branches of mass `m`, each from where it leaves its limb (or
/// the stem, for the body round its top) to just under the mass's edge, a
/// line and the way it goes on from its end.
fn branches(plan: &Plan, m: &Mass, rng: &mut Rng) -> Vec<Vec<(V, f32)>> {
    let (a, c) = (m.wide.powf(1.6), ((m.up + m.down) / 2.0).powf(1.6));
    let area = 4.0 * std::f64::consts::PI * ((a * a + 2.0 * a * c) / 3.0).powf(1.0 / 1.6);
    let n = (area / 3.6 * plan.habit.dense).round().clamp(4.0, 40.0) as usize;
    let mut round = rng.f() as f64 * std::f64::consts::TAU;
    let stem = &plan.stems[m.stem];
    let limb = m.limb.map(|l| &plan.limbs[l].line);
    (0..n)
        .map(|i| {
            // (All round but for the underside, evenly.)
            let z = 1.0 - 1.45 * (i as f64 + 0.5) / n as f64;
            round += GOLD;
            let flat = (1.0 - z * z).max(0.0).sqrt();
            let way = [flat * round.cos(), flat * round.sin(), z];
            let end = edge(plan, m, way, 0.8 + 0.12 * rng.s() as f64);
            let (hub, on, r) = match limb {
                // The nearer the stem it grows, the lower down the limb.
                Some(l) => {
                    let (q, first) = (l[l.len() - 1], l[0]);
                    let out = [q[0] - first[0], q[1] - first[1]];
                    let far = (out[0] * out[0] + out[1] * out[1]).sqrt().max(1e-3);
                    let along = (way[0] * out[0] + way[1] * out[1]) / far;
                    let f = lerp(0.62, 1.0, (0.5 + 0.5 * along + 0.25 * rng.s() as f64).clamp(0.0, 1.0));
                    let k = ((l.len() - 1) as f64 * f).round() as usize;
                    let (p, o) = (l[k], l[k.max(1) - 1]);
                    ([p[0], p[1], p[2]], [p[0] - o[0], p[1] - o[1], p[2] - o[2]], p[3])
                }
                None => {
                    let h = (end[2] - (0.45 + 0.35 * rng.f() as f64) * ((end[0] - m.at[0]).hypot(end[1] - m.at[1]) + 0.3)).min(tip(plan, stem) - 0.1).max(m.at[2] - m.down);
                    (stem.point(h), [0.0, 0.0, 1.0], stem.radius(h))
                }
            };
            let (hub, end) = (v(hub), v(end));
            let d = sub(end, hub);
            let len = dot(d, d).sqrt().max(0.05);
            let r = (0.02 + 0.012 * len).min((r / 2.5) as f32).max(0.011);
            // It leaves along its limb, then turns out to its place.
            let from = norm(add(mul(norm(v(on)), 0.5), norm(d)));
            let bend = add(hub, mul(from, len * 0.45));
            let rise = add(end, [0.0, 0.0, -0.06 * len]);
            (0..=6)
                .map(|k| {
                    let t = k as f32 / 6.0;
                    let u = 1.0 - t;
                    let p = add(add(mul(hub, u * u), mul(bend, 2.0 * u * t)), mul(rise, t * t));
                    (p, r + (0.01 - r) * t)
                })
                .collect()
        })
        .collect()
}

impl Sprout<'_> {
    /// A flat spray of needles from `at` along `way`, `size` blocks long, its
    /// face up.
    fn spray(&mut self, at: V, way: V, size: f32) {
        let up = sub([0.0, 0.0, 1.0], mul(way, way[2]));
        let up = if dot(up, up) < 0.05 { turn(way, PI / 2.0, self.rng.f() * TAU) } else { norm(up) };
        let tip = 0.35 * self.rng.s();
        let face = norm(add(mul(up, tip.cos()), mul(cross(way, up), tip.sin())));
        self.cards.push(Card { at: sub(at, mul(way, 0.08 * size)), along: way, face, size, light: 1.0, variant: (self.rng.f() * 4.0) as u8 & 3, tone: self.rng.s() });
    }
}

/// The tree of `plan`, grown from `p`, as fine as a picture needs.
pub(super) fn of(p: &TreeParams, plan: &Plan) -> Plant {
    let leaf = leaf(p, plan);
    let h = habit(leaf);
    let height = plan.height as f32;
    let mut rng = Rng(plan.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x91A_4757);
    let mut limbs = wood(plan);
    for s in &plan.stems {
        limbs.extend(roots(plan, s, &mut rng));
    }
    let weeping = plan.habit.strand > 0.0;
    let (leaves, alive) = (!plan.bare, p.form.is_alive());
    let shoot = (0.3 + height * 0.022).clamp(0.35, 0.9) * (p.leaf_size / 2.0).clamp(0.7, 1.3);
    let fine: Vec<(&Mass, Vec<(V, f32)>)> = plan.masses.iter().filter(|_| alive).flat_map(|m| branches(plan, m, &mut rng).into_iter().map(move |b| (m, b))).collect();
    let foot = v(plan.stems[0].point(0.0));
    let mut g = Sprout { h: &h, rng: &mut rng, twigs: Vec::new(), cards: Vec::new(), foot, sun: p.sun, gravity: p.gravity, leaves, size: shoot * h.card, shoot };
    for (m, line) in &fine {
        let (end, last) = (line[6].0, line[5].0);
        let way = norm(sub(end, last));
        if weeping {
            // Its strands hang as low as those of its blocks over there, a
            // curtain, but for those of the middle of a mass.
            for k in 0..2 {
                let at = line[6 - 2 * k].0;
                let low = plan.hangs(at[0] as f64, at[1] as f64) as f32;
                let inner = m.wide * 0.4 > ((at[0] as f64 - m.at[0]).powi(2) + (at[1] as f64 - m.at[1]).powi(2)).sqrt();
                let fall = ((at[2] - low) * if inner { 0.2 } else { 0.7 + 0.3 * g.rng.f() }).clamp(0.5, 0.95 * at[2].max(0.6));
                g.whip(at, way, fall);
            }
            let l = shoot * (0.7 + 0.4 * g.rng.f());
            g.shoot(end, way, l, 0.014);
        } else {
            let l = shoot * (1.1 + 0.7 * g.rng.f());
            g.branchlet(end, way, l, 0.014);
            let (round, l) = (g.rng.f() * TAU, shoot * (0.9 + 0.6 * g.rng.f()));
            let side = turn(way, h.angle, round);
            g.branchlet(line[4].0, side, l, 0.013);
        }
    }
    // A limb is leafy on its way out, where the shade of the crown ends, not
    // at its end alone.
    for l in plan.limbs.iter().filter(|_| leaves && alive) {
        for k in l.line.len() * 2 / 5..l.line.len() {
            let at = |k: usize| v([l.line[k][0], l.line[k][1], l.line[k][2]]);
            let (on, before) = (at(k), at(k.max(1) - 1));
            let leafy = g.cards.iter().any(|c| {
                let d = sub(add(c.at, mul(c.along, 0.5 * c.size)), on);
                dot(d, d) < 0.8
            });
            if !leafy {
                let (round, l) = (g.rng.f() * TAU, shoot * (1.0 + 0.6 * g.rng.f()));
                g.branchlet(on, turn(norm(sub(on, before)), h.angle, round), l, 0.013);
            }
        }
    }
    if !alive {
        // A dead one keeps some twigs on the outer part of what is left of
        // each limb, and goes on at the end of one that has not broken.
        let (first, count) = plan.fallen.as_ref().map_or((plan.stems.len(), plan.limbs.len()), |f| (plan.stems.len() + 1, f.limbs.len()));
        for line in &limbs[first..first + count] {
            // (Its last point only closes it.)
            let end = line.len() - 2;
            for k in (end * 2 / 5).max(1)..=end {
                let ((on, r), before) = (line[k], line[k - 1].0);
                let way = norm(sub(on, before));
                if k == end && r < 0.05 {
                    let l = shoot * (1.0 + 0.6 * g.rng.f());
                    g.branchlet(on, way, l, r.min(0.014));
                } else if g.rng.f() < 0.55 {
                    let (round, l) = (g.rng.f() * TAU, shoot * (0.8 + 0.7 * g.rng.f()));
                    g.branchlet(on, turn(way, h.angle, round), l, (0.6 * r).min(0.013));
                }
            }
        }
    }
    for b in &plan.boughs {
        // Sprays to both sides from the stem out, as wide as the bough's fan
        // is there, one that hangs here and there; its tip goes on. (Bare
        // twigs on a dead one.)
        let ahead = [b.way.cos(), b.way.sin()];
        let step = (0.2 + 0.02 * b.length).min(0.34) * if leaves { 1.0 } else { 1.7 };
        let mut d = 0.15 + 0.15 * g.rng.f() as f64;
        let mut side = if g.rng.f() < 0.5 { 1.0 } else { -1.0 };
        while d < b.length {
            let at = v(b.point(d));
            let wide = (1.25 * b.half(d)).max(0.35 + 0.22 * (b.length - d).min(1.5)) as f32;
            let open = 0.85 + 0.2 * g.rng.f() as f64;
            let (c, s) = (open.cos(), open.sin() * side);
            let way = norm([(ahead[0] * c - ahead[1] * s) as f32, (ahead[1] * c + ahead[0] * s) as f32, -0.26 - 0.18 * g.rng.f()]);
            if leaves {
                let parts = (wide / 1.6).ceil().max(1.0);
                let size = (wide / parts).max(0.45);
                for k in 0..parts as usize {
                    g.spray(add(at, mul(way, 0.85 * size * k as f32)), way, size);
                }
                if side > 0.0 {
                    let size = 0.4 + 0.2 * g.rng.f();
                    g.spray(at, norm([0.5 * ahead[0] as f32, 0.5 * ahead[1] as f32, -1.0]), size);
                }
            } else {
                g.shoot(at, way, (0.7 * wide).max(0.3), 0.01);
            }
            side = -side;
            d += step * (0.7 + 0.6 * g.rng.f() as f64);
        }
        let (end, before) = (v(b.point(b.length)), v(b.point(b.length - 0.3)));
        let (on, size) = (norm(sub(end, before)), 0.6 + 0.3 * g.rng.f());
        if leaves {
            g.spray(sub(end, mul(on, 0.3 * size)), on, size);
        } else {
            g.shoot(end, on, 0.5 * size, 0.009);
        }
    }
    if !plan.boughs.is_empty() && leaves && alive {
        // Needles round its stem between them, closer and shorter further
        // up, to the young shoot at its tip.
        let s = &plan.stems[0];
        let (low, end) = (plan.boughs[0].at[2], tip(plan, s));
        let (mut z, mut round) = (low + 0.2, g.rng.f() as f64 * std::f64::consts::TAU);
        while z < end {
            let up = (z - low) / (end - low);
            let size = lerp(0.95, 0.4, up) as f32 * (0.85 + 0.3 * g.rng.f());
            g.spray(v(s.point(z)), norm([round.cos() as f32, round.sin() as f32, lerp(-0.15, 0.9, up * up) as f32]), size);
            round += GOLD;
            z += lerp(0.3, 0.14, up);
        }
        for k in 0..2 {
            g.spray(v(s.point(end - 0.15)), turn([0.0, 0.0, 1.0], 0.08, k as f32 * 1.6), 0.4);
        }
    }
    if leaf == Leaf::Pine {
        // Small fans, another across each.
        let across: Vec<Card> = g.cards.iter().map(|c| Card { face: cross(c.along, c.face), variant: c.variant ^ 1, ..*c }).collect();
        g.cards.extend(across);
        for c in &mut g.cards {
            c.size *= 0.72;
        }
    }
    let (twigs, cards) = (std::mem::take(&mut g.twigs), std::mem::take(&mut g.cards));
    limbs.extend(fine.into_iter().map(|f| f.1));
    Plant { fins: buttresses(plan), ..lit(limbs, twigs, cards, shoot, plan.seed, leaf, height, weeping) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::species::of_habit;
    use crate::treegen::habit::{NAMES, plan_of, sizes};

    fn trees() -> impl Iterator<Item = (&'static str, f32, TreeParams, Plan)> {
        NAMES.into_iter().flat_map(|name| {
            sizes(name).iter().flat_map(move |&height| {
                (0..3).map(move |seed| {
                    let p = TreeParams { seed, ..of_habit(name, height, None).expect("a habit") };
                    let plan = plan_of(&p).expect("a plan");
                    (name, height, p, plan)
                })
            })
        })
    }

    fn near(p: V, cards: &[Card], within: f32) -> bool {
        cards.iter().any(|c| {
            let mid = add(c.at, mul(c.along, 0.5 * c.size));
            let d = sub(mid, p);
            dot(d, d) < within * within
        })
    }

    /// Notes what is wrong and goes on: one run tells every fault.
    macro_rules! check {
        ($faults:ident, $fine:expr, $($what:tt)+) => {{
            let fine: bool = $fine;
            if !fine {
                $faults.push(format!($($what)+));
            }
        }};
    }

    #[test]
    fn its_wood_has_its_true_girth_and_runs_to_a_point() {
        let mut faults = Vec::new();
        for (name, height, _, plan) in trees() {
            let wood = wood(&plan);
            for (s, line) in plan.stems.iter().zip(&wood) {
                let foot = 2.0 * girth(&plan, s, 0.5, tip(&plan, s)) / s.height;
                check!(faults, (0.008..0.075).contains(&foot), "{name} {height}: {foot} of its height across");
                let (_, end) = line[line.len() - 1];
                check!(faults, end <= 0.05, "{name} {height}: cut off {end} wide at its tip");
                check!(faults, line.windows(2).all(|w| w[1].1 <= w[0].1 + 1e-4), "{name} {height}: thicker further up");
            }
            // Limbs start in the wood they leave, a third as thick at most,
            // but for those that leave another.
            for (l, line) in plan.limbs.iter().zip(&wood[plan.stems.len()..]) {
                let (at, r) = line[0];
                let (from, most) = match l.of {
                    Some(o) => (middle(&wood[plan.stems.len() + o]), 0.56),
                    None => (slim(&plan) * plan.stems[l.stem].radius(at[2] as f64), if plan.masses[l.mass].top > 0 { 0.81 } else { 0.34 }),
                };
                check!(faults, r as f64 <= (most * from).max(0.0125), "{name} {height}: a limb of {r} off wood of {from}");
                check!(faults, line.last().unwrap().1 <= r, "{name} {height}: a limb thickens");
                if l.of.is_none() {
                    let on = plan.stems[l.stem].at(at[2] as f64);
                    let off = (at[0] as f64 - on[0]).hypot(at[1] as f64 - on[1]);
                    check!(faults, off <= from.max(0.05), "{name} {height}: a limb starts {off} from its stem's middle");
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
        let p = of_habit("spruce", 8.0, None).unwrap();
        let plan = plan_of(&p).unwrap();
        let across = 2.0 * girth(&plan, &plan.stems[0], 0.3, 7.8);
        assert!((0.18..0.34).contains(&across), "a spruce of 8 blocks {across} across");
    }

    #[test]
    fn a_fallen_tree_lies_on_the_ground_before_its_stump() {
        let mut faults = Vec::new();
        for (name, height, p, _) in trees() {
            let p = TreeParams { form: Form::Fallen, ..p };
            let plan = plan_of(&p).expect("a plan");
            let fallen = plan.fallen.as_ref().expect("a tree that fell");
            let wood = wood(&plan);
            let (stump, lies) = wood.split_at(plan.stems.len());
            let top = stump.iter().flatten().map(|q| q.0[2]).fold(0.0, f32::max);
            check!(faults, top < 4.5, "{name} {height}: a stump {top} blocks tall");
            // It rests on the ground, no part of it in it, and starts clear
            // of its stump.
            let trunk = &lies[0];
            check!(faults, trunk.iter().all(|&(q, r)| (q[2] - r).abs() < 0.01 || r < 0.01), "{name} {height}: its trunk hangs over the ground or lies in it");
            check!(faults, trunk[0].0[0] > 1.9 && trunk.windows(2).all(|w| w[1].0[0] > w[0].0[0]), "{name} {height}: its trunk from {:?}", trunk[0]);
            check!(faults, lies.iter().flatten().all(|&(q, r)| q[2] >= r - 0.01), "{name} {height}: a limb in the ground");
            // Each limb starts inside the wood it leaves.
            for (l, line) in fallen.limbs.iter().zip(&lies[1..]) {
                let (on, at) = (l.of.map_or(trunk, |o| &lies[1 + o]), line[0].0);
                let apart = |w: &[(V, f32)]| {
                    let d = sub(w[1].0, w[0].0);
                    let t = (dot(sub(at, w[0].0), d) / dot(d, d).max(1e-9)).clamp(0.0, 1.0);
                    let q = sub(at, add(w[0].0, mul(d, t)));
                    dot(q, q).sqrt() - w[0].1.max(w[1].1)
                };
                let gap = on.windows(2).map(apart).fold(f32::MAX, f32::min);
                check!(faults, gap < 0.3, "{name} {height}: a limb at {at:?}, {gap} from the wood it leaves");
            }
            let plant = of(&p, &plan);
            check!(faults, plant.cards.is_empty(), "{name} {height}: leaves on it");
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn its_leaves_grow_all_along_its_branches() {
        let mut faults = Vec::new();
        for (name, height, p, plan) in trees() {
            let plant = of(&p, &plan);
            check!(faults, !plant.cards.is_empty(), "{name} {height}: no leaves");
            let (mut with, mut all) = (0, 0);
            for b in &plan.boughs {
                let n = (b.length / 0.4) as usize;
                for i in 1..=n {
                    all += 1;
                    with += near(v(b.point(i as f64 * 0.4)), &plant.cards, 0.75) as usize;
                }
            }
            for l in &plan.limbs {
                // (Bare where it leaves the stem.)
                for q in &l.line[l.line.len() * 3 / 5..] {
                    all += 1;
                    with += near([q[0] as f32, q[1] as f32, q[2] as f32], &plant.cards, 1.5) as usize;
                }
            }
            let share = with as f64 / all.max(1) as f64;
            // (A kapok's limbs are the ribs of an umbrella, a great pine's
            // bare up to their pads.)
            check!(faults, all == 0 || share > if name == "kapok" || height > 40.0 { 0.6 } else { 0.75 }, "{name} {height}: leaves along {share} of its branches");
            let low = plant.cards.iter().map(|c| c.at[2]).fold(f32::MAX, f32::min) / height;
            match name {
                "spruce" => check!(faults, low < 0.24, "{name} {height}: boughs from {low} of its height only"),
                // (A young one has none to the ground yet.)
                "willow" => check!(faults, low < if height < 6.0 { 0.45 } else { 0.3 }, "{name} {height}: strands down to {low} of its height only"),
                _ => {}
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }
}
