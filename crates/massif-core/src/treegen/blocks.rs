//! A smooth tree ([`habit`](super::habit)) laid in blocks as the game has
//! them: logs up its stems, wood along the limbs that reach out, and whole
//! masses of leaves with sky between them. A conifer's trunk goes straight
//! up to under its tip, each bough a flat fan of leaves.
//!
//! No leaves stand apart from the wood by a face, and no log from the foot
//! by a corner.

use super::habit::Plan;
use super::space::*;
use super::{Rng, TreeParams, hash3, tubes, tufts};
use crate::blockset::{Cell, Look, Resolved, Role};
use crate::objects::ObjectDef;
use std::collections::{HashMap, HashSet};

/// The four ways a root may go.
const OUT: [Key; 4] = [(1, 0, 0), (0, 1, 0), (-1, 0, 0), (0, -1, 0)];
/// The three blocks that a trunk two blocks wide has beside the one its line
/// is in.
const BESIDE: [Key; 3] = [(-1, 0, 0), (0, -1, 0), (-1, -1, 0)];

/// The blocks laid so far: logs, each with its axis (0 east, 1 south, 2 up),
/// and leaves.
#[derive(Default)]
struct Laid {
    logs: HashMap<Key, u8>,
    leaves: HashSet<Key>,
}

impl Laid {
    /// A log, where there is none yet.
    fn log(&mut self, k: Key, axis: u8) {
        if k.2 >= 0 {
            self.logs.entry(k).or_insert(axis);
        }
    }
    fn leaf(&mut self, k: Key) {
        if k.2 >= 1 && !self.logs.contains_key(&k) {
            self.leaves.insert(k);
        }
    }

    /// Roots along the ground beside the foot at (x, y), two or three.
    fn roots(&mut self, plan: &Plan, (x, y): (i32, i32), stands: bool) {
        if plan.height < 16.0 {
            return;
        }
        let first = (Rng(plan.seed ^ 0x900E).f() * 4.0) as usize;
        let many = if plan.height < 24.0 { 2 } else { 3 };
        for j in 0..many {
            let d = OUT[(first + j) % 4];
            let k = step((x, y, 0), d);
            self.log(k, if d.0 != 0 { 0 } else { 1 });
            // (That of an old tree stands two blocks tall.)
            if stands && plan.height >= 24.0 && j == 0 {
                self.log(step(k, (0, 0, 1)), 2);
            }
        }
    }

    /// Drop the logs that no corner of another joins to the foot, and have
    /// one on the block the tree is planted at.
    fn hold(&mut self) {
        let mut next: Vec<Key> = self.logs.keys().copied().filter(|k| k.2 == 0).collect();
        let mut held: HashSet<Key> = next.iter().copied().collect();
        while let Some(k) = next.pop() {
            for n in around(k, 1) {
                if self.logs.contains_key(&n) && held.insert(n) {
                    next.push(n);
                }
            }
        }
        self.logs.retain(|k, _| held.contains(k));
        self.log((0, 0, 0), 2);
    }

    /// Drop the leaves that no run of leaves, face to face, joins to the
    /// wood.
    fn shed(&mut self) {
        let mut next: Vec<Key> = self.logs.keys().copied().collect();
        let mut held = HashSet::new();
        while let Some(k) = next.pop() {
            for d in FACES {
                let n = step(k, d);
                if self.leaves.contains(&n) && held.insert(n) {
                    next.push(n);
                }
            }
        }
        self.leaves = held;
    }
}

/// Lay a smooth tree in the logs and leaves of `set`, which are those of its
/// `look`.
pub(super) fn lay(plan: &Plan, look: &Look, set: &Resolved, p: &TreeParams, name: &str) -> ObjectDef {
    let conifer = plan.habit.conifer();
    let mut t = if conifer { tiers(plan) } else { masses(plan) };
    t.shed();
    if p.leaf_density <= 0.0 {
        t.leaves.clear();
    }
    // (The second bark that the settings name: up a stem that runs to the
    // top from its middle, in patches a log or two long on another.)
    let second = (!p.bark2.is_empty()).then(|| p.blocks().resolve(&p.bark2, &p.leaves));
    let peels = |k: Key| if conifer { k.2 as f64 >= plan.height * 0.42 } else { hash3(k.0.div_euclid(2), k.1.div_euclid(2), k.2.div_euclid(2), p.seed ^ 0xBA4C) < 0.11 };
    let none = |_: usize| None;
    let mut states: Vec<(Key, String)> = Vec::new();
    for (&k, &axis) in &t.logs {
        let of = second.as_ref().filter(|_| peels(k)).unwrap_or(set);
        // A log whose cut end would show is wood with bark on every side,
        // its grain along the limb.
        let whole = axis == 2 && [1, -1].iter().all(|&d| k.2 + d < 0 || t.logs.contains_key(&step(k, (0, 0, d))));
        let cell = Cell { axis, ..Cell::default() };
        let state = if whole { of.state(Role::Trunk, cell, &none, false) } else { of.state(Role::Bark, cell, &none, false).map(|s| s.replace("axis=y", ["axis=x", "axis=z", "axis=y"][axis as usize])) };
        states.extend(state.map(|s| (k, s)));
    }
    let mut leaves: Vec<Key> = t.leaves.iter().copied().collect();
    leaves.sort_unstable();
    let far = tubes::distances(&leaves, &|k| t.logs.contains_key(&k));
    states.extend(leaves.iter().filter_map(|&k| Some((k, tufts::leaf(look, set, p, k, far.get(&k).copied().unwrap_or(7))?))));
    tubes::object(states, name)
}

/// The blocks along a line, each touching the one before by a face.
fn faces(line: impl Iterator<Item = P3>) -> Vec<Key> {
    let mut out: Vec<Key> = Vec::new();
    for q in line {
        let k = cell(q);
        let mut l = *out.last().unwrap_or(&k);
        if out.is_empty() {
            out.push(k);
        }
        while l != k {
            let d = (k.0 - l.0, k.1 - l.1, k.2 - l.2);
            // (Up or down first, then the longer way.)
            l = if d.2.abs() >= d.0.abs().max(d.1.abs()) {
                (l.0, l.1, l.2 + d.2.signum())
            } else if d.0.abs() >= d.1.abs() {
                (l.0 + d.0.signum(), l.1, l.2)
            } else {
                (l.0, l.1 + d.1.signum(), l.2)
            };
            out.push(l);
        }
    }
    out
}

/// A broadleaf or a pine: its stems, its limbs and its masses of leaves.
fn masses(plan: &Plan) -> Laid {
    let (h, seed, kd) = (plan.height, plan.seed, &plan.habit);
    let mut t = Laid::default();
    // The stems, block over block: the column each is in at every level.
    let mut ways: Vec<Vec<(i32, i32)>> = Vec::new();
    for (i, st) in plan.stems.iter().enumerate() {
        let (mut x, mut y) = st.foot;
        let low = kd.bole * st.height;
        let top = if st.split { lerp(low, st.fork, 0.85) } else { plan.masses.iter().find(|m| m.crest && m.stem == i).map_or(st.end, |m| m.at[2] + 0.1 * m.up) };
        let mut way: Vec<(i32, i32)> = Vec::new();
        for z in 0..(top as i32).max(2) {
            let [a, b] = st.at(z as f64 + 0.5);
            let (ox, oy) = (a - x as f64 - 0.5, b - y as f64 - 0.5);
            // One step at a time, east or south first, and the two never at
            // one height.
            let n = way.len();
            if ox.abs().max(oy.abs()) > 0.55 && z > 1 && way[n - 1] == way[n - 2] {
                t.log((x, y, z), 2);
                if ox.abs() >= oy.abs() { x += if ox > 0.0 { 1 } else { -1 } } else { y += if oy > 0.0 { 1 } else { -1 } }
            }
            t.log((x, y, z), 2);
            way.push((x, y));
            // (A great trunk is two blocks wide low down.)
            if st.great() && (z as f64) < lerp(low, st.fork, 0.25) {
                for d in BESIDE {
                    t.log(step((x, y, z), d), 2);
                }
            }
        }
        ways.push(way);
    }
    if let [a, b] = &plan.stems[..] {
        t.log((a.foot.0, b.foot.1, 0), 2);
    }
    t.roots(plan, plan.stems[0].foot, true);
    // The limbs that reach out far enough for their wood to show, halfway
    // to their leaves.
    for l in &plan.limbs {
        let last = l.line.len() - 1;
        let (a, b, way) = (point(&l.line[0]), point(&l.line[last]), &ways[l.stem]);
        // (From the block of the stem that the limb leaves.)
        let from = if l.of.is_some() {
            [a[0], a[1]]
        } else {
            let (x, y) = way[(a[2] as usize).min(way.len() - 1)];
            [x as f64 + 0.5, y as f64 + 0.5]
        };
        if flat(b[0] - from[0], b[1] - from[1]) < 2.9 {
            continue;
        }
        let mut before: Option<Key> = None;
        for i in 0..=12 {
            let f = i as f64 / 24.0;
            let j = f * last as f64;
            let (q, r, g) = (l.line[j as usize], l.line[(j as usize + 1).min(last)], j - j.floor());
            let k = cell([lerp(q[0], r[0], g) + (from[0] - a[0]) * (1.0 - f), lerp(q[1], r[1], g) + (from[1] - a[1]) * (1.0 - f), lerp(q[2], r[2], g)]);
            if before == Some(k) {
                continue;
            }
            if let Some(c) = before {
                let d = [(k.0 - c.0).abs(), (k.1 - c.1).abs(), (k.2 - c.2).abs()];
                t.log(k, if d[2] >= d[0].max(d[1]) { 2 } else if d[0] >= d[1] { 0 } else { 1 });
            }
            before = Some(k);
        }
    }
    t.hold();
    for (i, m) in plan.masses.iter().enumerate() {
        let uneven = if m.crest { 0.0 } else { 1.3 * cl(m.wide - 0.6, 0.0, 1.0) };
        for (x, y) in m.columns() {
            let up = plan.ruffle(i, x, y, uneven);
            for k in m.levels().map(|z| (x, y, z)) {
                let v = middle(k);
                if m.depth(kd, [v[0], v[1], v[2] - up], 0.18) + plan.grain(k) < 1.0 {
                    t.leaf(k);
                }
            }
        }
    }
    // Leaves over most of the limbs' wood.
    for l in &plan.limbs {
        for k in l.line.iter().skip(l.line.len() / 5).map(|q| cell(point(q))).filter(|k| t.logs.contains_key(k)).collect::<Vec<_>>() {
            for d in FACES {
                let c = step(k, d);
                if chance(c, seed ^ 0x3A8) < if d.2 >= 0 { 0.85 } else { 0.3 } {
                    t.leaf(c);
                }
            }
        }
    }
    // What the logs leave out, the leaves lead on to: no mass of them stands
    // apart from the wood.
    let low = ((0.8 * kd.bole * h) as i32).max(1);
    let mut leads: Vec<Key> = Vec::new();
    for (st, way) in plan.stems.iter().zip(&ways).filter(|q| q.0.split) {
        let from = way.len() as f64;
        leads.extend(faces((0..((st.fork - from) / 0.4) as i32 + 1).map(|i| st.point(from + i as f64 * 0.4))));
    }
    for l in &plan.limbs {
        leads.extend(faces(l.line.iter().map(point)));
    }
    for k in leads.into_iter().filter(|k| k.2 >= low) {
        t.leaf(k);
    }
    // Leaves round the stem inside the crown, more of them higher up.
    for (st, way) in plan.stems.iter().zip(&ways) {
        let (low, top) = (((kd.bole * st.height) as i32).max(2), way.len() as i32);
        for z in low..top {
            let (x, y) = way[z as usize];
            for &d in &FACES[..4] {
                let c = step((x, y, z), d);
                let share = lerp(0.42, 1.0, cl((z - low) as f64 / (0.55 * (top - low) as f64).max(1.0), 0.0, 1.0));
                if z >= top - 2 || noise(c.0 as f64 * 0.7, c.1 as f64 * 0.7, z as f64 * 0.55, seed ^ 0x3AA) < share {
                    t.leaf(c);
                }
            }
        }
        let (x, y) = way[way.len() - 1];
        t.leaf((x, y, top));
    }
    // Strands under the lowest leaves.
    if kd.weep > 0.0 {
        let mut all: Vec<Key> = t.leaves.iter().copied().collect();
        all.sort_unstable();
        for k in all {
            let under = step(k, (0, 0, -1));
            if t.leaves.contains(&under) || t.logs.contains_key(&under) {
                continue;
            }
            // (Every other long one ends early, so that they hang apart.)
            let short = kd.strand > 0.0 && (k.0 + k.1).rem_euclid(2) == 1 && chance((k.0, k.1, 1), seed ^ 0x3B5) < 0.8;
            let long = plan.strand(k);
            for j in 1..=if short { long.min(1) } else { long } {
                let c = (k.0, k.1, k.2 - j);
                if t.logs.contains_key(&c) || (c.2 as f64) < plan.lowest(c.0, c.1) {
                    break;
                }
                t.leaf(c);
            }
        }
    }
    t
}

/// A conifer: a straight trunk to under the tip, each bough a flat fan of
/// leaves that thickens towards it.
fn tiers(plan: &Plan) -> Laid {
    let (h, kd, st) = (plan.height, &plan.habit, &plan.stems[0]);
    let mut t = Laid::default();
    let column = |z: f64| {
        let [x, y] = st.at(z + 0.5);
        (x.floor() as i32, y.floor() as i32)
    };
    let top = ((h - 2.4).round_ties_even() as i32).max(2);
    for z in 0..top {
        let (x, y) = column(z as f64);
        t.log((x, y, z), 2);
        if st.great() && (z as f64) < 0.42 * h {
            for d in BESIDE {
                t.log(step((x, y, z), d), 2);
            }
        }
    }
    t.roots(plan, column(0.0), false);
    let low = (h * kd.bole).max(1.0);
    for b in &plan.boughs {
        let (ca, sa) = (b.way.cos(), b.way.sin());
        let n = (b.length / 0.4) as i32 + 1;
        for i in 0..=n {
            let d = b.length * i as f64 / n as f64;
            let [x, y, z] = b.point(d);
            let side = (b.half(d) / 0.6 + 0.5) as i32;
            for g in (-side..=side).map(f64::from) {
                t.leaf(cell([x - sa * g * 0.6, y + ca * g * 0.6, z - 0.1 * g.abs()]));
            }
            // (Two blocks thick near the trunk.)
            let under = (x.floor() as i32, y.floor() as i32, z.floor() as i32 - 1);
            if d < 0.45 * b.length && b.up < 0.8 && under.2 as f64 >= low - 0.5 {
                t.leaf(under);
            }
        }
    }
    // Leaves on the trunk's faces, fewer of them where it is slim, and the
    // tip.
    let wide = (h * kd.wide).max(1.2);
    for z in low as i32..top + 3 {
        let (x, y) = column(z.min(top) as f64);
        let r = wide * (1.0 - cl((z as f64 + 0.5 - low) / (h - low), 0.0, 1.0)).powf(kd.full);
        if z >= top && z < h.round_ties_even() as i32 {
            t.leaf((x, y, z));
        }
        for (j, d) in OUT.into_iter().enumerate() {
            let q = chance((d.0 + 3, d.1 + 5, z), plan.seed ^ 0x5D7);
            if z < top && (r > 1.4 || (z + j as i32) % 2 == 0 || q < 0.3) || z == top && q < 0.5 {
                t.leaf(step((x, y, z), d));
            }
        }
    }
    t
}
