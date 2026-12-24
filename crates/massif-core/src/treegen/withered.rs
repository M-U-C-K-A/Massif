//! A tree of a [`habit`](super::habit) that no longer lives: dead where it
//! stands, cut down to its stump, or lying before it. Each is what is left
//! of the very tree that these settings grow alive.

use super::habit::{Limb, Mass, Plan, Stem};
use super::space::*;
use super::Rng;
use std::f64::consts::TAU;

/// How many blocks east of its foot a fallen trunk starts: past its stump,
/// a block of air between them.
pub(super) const FROM: i32 = 2;

/// What lies on the ground of a tree that fell towards the east, its stump
/// standing on its foot.
#[derive(Debug, Clone, PartialEq)]
pub struct Fallen {
    /// The row of blocks its trunk lies along.
    pub row: i32,
    /// The middle of the trunk, from where it broke to its other end, and
    /// its half width there.
    pub line: Vec<[f64; 4]>,
    /// Its limbs, broken short, each after the one it forks from.
    pub limbs: Vec<Limb>,
}

impl Fallen {
    /// How thick the trunk of `plan` is where it lies at `x`: as it was that
    /// far over its break.
    pub(super) fn girth(plan: &Plan, x: f64) -> f64 {
        plan.stems[0].radius(plan.cut.unwrap_or(0.0) + x - FROM as f64)
    }
}

/// Which limbs lead to the highest leaves of a stem. Without them a trunk
/// that parts low would be all there is of a dead tree.
fn leads(plan: &Plan) -> Vec<bool> {
    let mut leads = vec![false; plan.limbs.len()];
    for m in plan.masses.iter().filter(|m| m.top == 1) {
        let mut up = m.limb;
        while let Some(i) = up {
            leads[i] = true;
            up = plan.limbs[i].of;
        }
    }
    leads
}

/// `plan` dead: its leaves gone, its top broken off more often than not, and
/// the most part of its limbs left, each broken somewhere along it.
pub(super) fn dead(plan: &mut Plan) {
    let (h, seed) = (plan.height, plan.seed);
    let mut rng = Rng(seed ^ 0xDEAD_7EE5);
    plan.bare = true;
    if rng.f() < 0.65 {
        plan.cut = Some((h * (0.52 + 0.34 * rng.f() as f64)).max(2.0));
    }
    let cut = plan.cut.unwrap_or(h);
    let share = |i: usize, n: i32| chance((i as i32, n, 3), seed ^ 0xB4A);
    let mut i = 0;
    plan.boughs.retain(|b| {
        i += 1;
        b.at[2] < cut - 0.5 && share(i, 2) < 0.6
    });
    for (i, b) in plan.boughs.iter_mut().enumerate() {
        b.length *= 0.4 + 0.45 * share(i, 4);
    }
    let leads = leads(plan);
    // A limb goes with the one it forks from.
    let mut place: Vec<Option<usize>> = Vec::new();
    let mut left: Vec<Limb> = Vec::new();
    for (i, l) in std::mem::take(&mut plan.limbs).into_iter().enumerate() {
        let from = point(&l.line[0]);
        let of = l.of.and_then(|o| place[o]);
        let held = l.of.is_none() || of.is_some_and(|o| left[o].line.iter().any(|q| dist(point(q), from) < 0.6));
        if !held || from[2] > cut - 0.6 || share(i, 0) > 0.78 && !leads[i] {
            place.push(None);
            continue;
        }
        let n = l.line.len();
        let most = if leads[i] { 1.0 } else { 0.5 + 0.6 * share(i, 1) };
        let line = l.line[..((n as f64 * most) as usize).clamp(n.min(3), n)].to_vec();
        place.push(Some(left.len()));
        left.push(Limb { line, of, ..l });
    }
    plan.limbs = left;
    for m in &mut plan.masses {
        m.limb = m.limb.and_then(|l| place[l]);
    }
}

/// A dead conifer as a mod's pieces lay it: its longer boughs are limbs like
/// any others, each with room at its end for a spray of twigs.
pub(super) fn snag(plan: &Plan) -> Plan {
    let mut p = plan.clone();
    for b in plan.boughs.iter().filter(|b| b.length >= 1.4) {
        let line = (0..=4).map(|i| {
            let f = i as f64 / 4.0;
            let [x, y, z] = b.point(b.length * f);
            [x, y, z, lerp(0.09, 0.04, f)]
        });
        p.limbs.push(Limb { line: line.collect(), mass: p.masses.len(), stem: 0, of: None, forks: 0 });
        p.masses.push(Mass { at: b.point(b.length), wide: 1.0, up: 1.0, down: 1.0, stem: 0, limb: Some(p.limbs.len() - 1), crest: false, top: 0, tip: false });
    }
    p
}

/// `plan` cut down: its foot, a block or three of it.
pub(super) fn stump(plan: &mut Plan) {
    let more = Rng(plan.seed ^ 0xDEAD_7EE5).f() as f64;
    plan.bare = true;
    let cut = (0.8 + plan.stems[0].girth + 1.3 * more).min(0.5 * plan.height).max(1.0);
    plan.cut = Some(cut);
    for f in &mut plan.fins {
        f.height = f.height.min(0.8 * cut.round());
    }
    plan.limbs.clear();
    plan.masses.clear();
    plan.boughs.clear();
}

/// `plan` fallen: broken a block or three over its foot, which still stands.
/// The rest lies before it, on the side that keeps most of its limbs from
/// under it, and those are broken short, as a dead tree's are.
pub(super) fn fallen(plan: &mut Plan) {
    const GOLD: f64 = 2.399_963;
    let (h, seed, conifer) = (plan.height, plan.seed, plan.habit.conifer());
    let share = |i: usize, n: i32| chance((i as i32, n, 3), seed ^ 0xB4A);
    let leads = leads(plan);
    let (limbs, boughs) = (std::mem::take(&mut plan.limbs), std::mem::take(&mut plan.boughs));
    stump(plan);
    let cut = plan.cut.unwrap_or(1.0).round();
    plan.cut = Some(cut);
    // (None of its stump's buttresses reaches as far as what lies before it.)
    for f in plan.fins.iter_mut().filter(|f| f.way.0 > 0) {
        f.reach = f.reach.min(FROM as f64 - 0.8);
    }
    let st: &Stem = &plan.stems[0];
    let mut rng = Rng(seed ^ 0xA11E_17EE);
    let mut draw = || rng.f() as f64;
    let end = match () {
        _ if st.split => st.fork,
        _ if conifer => lerp(0.6, 0.78, draw()) * st.height,
        _ => lerp(0.8, 0.95, draw()) * st.height,
    };
    let end = end.max(cut + 2.0);
    let row = if h >= 9.0 { (draw() * 3.0) as i32 - 1 } else { 0 };

    // What its limbs were while it stood: each its line, the one it forks
    // from and whether it led to the top. A conifer's boughs broke off short
    // and straight, and a bare pole keeps a few stubs. (Of several stems the
    // tallest fell: the limbs of the others have no line here.)
    let stub = |at: P3, round: f64, rise: f64, long: f64, r: [f64; 2]| -> Vec<[f64; 4]> {
        let out = long * rise.cos();
        (0..=4).map(|i| i as f64 / 4.0).map(|f| [at[0] + round.cos() * out * f, at[1] + round.sin() * out * f, at[2] + long * rise.sin() * f, lerp(r[0], r[1], f)]).collect()
    };
    let mut was: Vec<(Vec<[f64; 4]>, Option<usize>, bool)> = Vec::new();
    let some = lerp(0.9, 0.45, cl((h - 12.0) / 12.0, 0.0, 1.0)).min(24.0 / boughs.len().max(1) as f64);
    for (i, b) in boughs.iter().enumerate() {
        if share(i, 2) < some && b.at[2] < end - 0.5 && b.at[2] > cut + 0.8 && b.length >= 1.2 {
            let long = (b.length * (0.3 + 0.5 * share(i, 4))).clamp(1.35, 3.4);
            was.push((stub(b.at, b.way, 0.15 + 0.45 * share(i, 5), long, [0.12, 0.04]), None, false));
        }
    }
    was.extend(limbs.into_iter().zip(leads).map(|(l, lead)| (if l.stem == 0 { l.line } else { Vec::new() }, l.of, lead)));
    let own = was.iter().filter(|w| !w.0.is_empty()).count();
    let short = !boughs.is_empty() || own < 4;
    let lack = 4 - own.min(4);
    for j in 0..lack {
        let z = lerp(cut, end, 0.25 + 0.65 * (j as f64 + draw()) / lack as f64);
        let (round, long, rise) = (j as f64 * GOLD + 2.0 * draw(), 1.35 + 0.9 * draw(), 0.2 + 0.4 * draw());
        was.push((stub(st.point(z), round, rise, long, [0.12, 0.05]), None, true));
    }

    // Those that are left, each with how high its root left the trunk.
    struct Kept {
        line: Vec<[f64; 4]>,
        of: Option<usize>,
        from: f64,
    }
    let mut place: Vec<Option<usize>> = Vec::new();
    let mut kept: Vec<Kept> = Vec::new();
    for (i, (line, of, lead)) in was.into_iter().enumerate() {
        let Some(from) = line.first().map(point) else {
            place.push(None);
            continue;
        };
        let on = of.and_then(|o| place[o]);
        let held = of.is_none() || on.is_some_and(|o| kept[o].line.iter().any(|q| dist(point(q), from) < 0.6));
        if !held || from[2] < cut + 0.3 || from[2] > end + 0.2 || share(i, 0) > 0.82 && !lead {
            place.push(None);
            continue;
        }
        let n = line.len();
        let most = if short { 1.0 } else if lead { 0.9 } else { 0.42 + 0.5 * share(i, 1) };
        let from = on.map_or(from[2], |o| kept[o].from);
        place.push(Some(kept.len()));
        kept.push(Kept { line: line[..((n as f64 * most) as usize).clamp(n.min(3), n)].to_vec(), of: on, from });
    }

    // Where a point of a limb came to lie, the trunk turned by `roll` on its
    // way down.
    let lies = |q: &[f64; 4], from: f64, roll: f64| -> P3 {
        let ([x, y], c, s) = (st.at(from), roll.cos(), roll.sin());
        let (u, v) = (q[0] - x, q[1] - y);
        [FROM as f64 + q[2] - cut, 0.5 + row as f64 + (u * c + v * s), st.radius(from.min(end)) + (v * c - u * s)]
    };
    let mut roll = (f64::INFINITY, 0.0);
    for k in 0..16 {
        let to = TAU * k as f64 / 16.0;
        let under: f64 = kept.iter().map(|k| k.line.iter().map(|q| (0.1 - lies(q, k.from, to)[2]).max(0.0) * q[3]).sum::<f64>()).sum();
        if by(under, roll.0).is_lt() {
            roll = (under, to);
        }
    }
    let roll = roll.1;
    let line = (0..=24).map(|i| cut + (end - cut) * i as f64 / 24.0).map(|z| [FROM as f64 + z - cut, 0.5 + row as f64, st.radius(z), st.radius(z)]).collect();
    let mut place: Vec<Option<usize>> = Vec::new();
    let mut limbs: Vec<Limb> = Vec::new();
    for k in &kept {
        let on = k.of.map(|o| place[o]);
        let (a, b) = (lies(&k.line[0], k.from, roll), lies(&k.line[k.line.len() - 1], k.from, roll));
        // (One right under it broke off as it fell.)
        if on == Some(None) || b[2] < -0.35 * dist(a, b) {
            place.push(None);
            continue;
        }
        let of = on.flatten();
        let rest = |q: &[f64; 4], p: P3| [p[0], p[1], p[2].max(0.8 * q[3]), q[3]];
        let mut line: Vec<[f64; 4]> = k.line.iter().map(|q| rest(q, lies(q, k.from, roll))).collect();
        if let Some(o) = of {
            // It goes on from where the one it forks from lies.
            let from = point(&line[0]);
            let mut on = (f64::INFINITY, from);
            for q in &limbs[o].line {
                let far = dist(point(q), from);
                if by(far, on.0).is_lt() {
                    on = (far, point(q));
                }
            }
            let (off, last) = (sub(on.1, from), (line.len() - 1).max(1) as f64);
            for (i, q) in line.iter_mut().enumerate() {
                let at = *q;
                *q = rest(&at, add(point(&at), mul(off, 1.0 - i as f64 / last)));
            }
        }
        place.push(Some(limbs.len()));
        limbs.push(Limb { line, mass: 0, stem: 0, of, forks: 0 });
    }
    // Where all of them stayed on the stump, or lay under the trunk, it still
    // shows three stubs, one side after the other.
    let lack = 3 - limbs.iter().filter(|l| dist(point(&l.line[0]), point(&l.line[l.line.len() - 1])) >= 1.0).count().min(3);
    for j in 0..lack {
        let z = lerp(cut, end, 0.35 + 0.5 * (j as f64 + 0.5) / lack as f64);
        let to = if (j % 2 == 0) == (share(0, 6) < 0.5) { 0.62 } else { -0.62 };
        let long = 1.5 + 0.8 * share(j, 7);
        let line = (0..=4).map(|i| long * i as f64 / 4.0).map(|d| [FROM as f64 + z - cut + 0.5 * d, 0.5 + row as f64 + to * d, st.radius(z) + 0.6 * d, lerp(0.12, 0.05, d / long)]).collect();
        limbs.push(Limb { line, mass: 0, stem: 0, of: None, forks: 0 });
    }
    plan.fallen = Some(Fallen { row, line, limbs });
}
