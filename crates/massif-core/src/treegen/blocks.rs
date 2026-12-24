//! A smooth tree ([`habit`](super::habit)) laid in blocks as the game has
//! them: logs up its stems, wood along the limbs that reach out, and whole
//! masses of leaves with sky between them. A conifer's trunk goes straight
//! up to under its tip, each bough a flat fan of leaves. A fallen one's lies
//! before its stump, a few stubs of its limbs on it.
//!
//! No leaves stand apart from the wood by a face, and no log from the foot
//! by a corner.

use super::habit::Plan;
use super::space::*;
use super::withered::{FROM, Fallen};
use super::{Rng, TreeParams, standing, tubes, tufts, under};
use crate::blockset::{Cell, Look, Resolved, Role};
use crate::objects::ObjectDef;
use std::collections::{HashMap, HashSet};

/// The four ways a root may go.
const OUT: [Key; 4] = [(1, 0, 0), (0, 1, 0), (-1, 0, 0), (0, -1, 0)];
/// And those round a great trunk of four logs, that stands on the corner where
/// they meet: its eight sides, one after the other.
const GREAT_OUT: [Key; 8] = [(1, 0, 0), (0, 1, 0), (-1, 1, 0), (-2, 0, 0), (-2, -1, 0), (-1, -2, 0), (0, -2, 0), (1, -1, 0)];
/// The three blocks that a trunk two blocks wide has beside the one its line
/// is in.
const BESIDE: [Key; 3] = [(-1, 0, 0), (0, -1, 0), (-1, -1, 0)];

/// The blocks laid so far: logs, each with its axis (0 east, 1 south, 2 up),
/// those among them that lie before a stump, and leaves.
#[derive(Default)]
struct Laid {
    logs: HashMap<Key, u8>,
    fallen: HashSet<Key>,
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

    /// Roots along the ground beside the foot at (x, y), two or three, or its
    /// buttresses: walls that go down by blocks.
    fn roots(&mut self, plan: &Plan, (x, y): (i32, i32), stands: bool) {
        if plan.height < 16.0 {
            return;
        }
        for fin in &plan.fins {
            let [x, y] = fin.foot(&plan.stems[0]);
            let d = (fin.way.0, fin.way.1, 0);
            let mut k = cell([x, y, 0.0]);
            while self.logs.contains_key(&step(k, d)) {
                k = step(k, d);
            }
            for high in fin.blocks() {
                k = step(k, d);
                (0..high).for_each(|z| self.log(step(k, (0, 0, z)), 2));
            }
        }
        if !plan.fins.is_empty() {
            return;
        }
        let first = (Rng(plan.seed ^ 0x900E).f() * 4.0) as usize;
        let old = [24.0, 34.0].iter().filter(|h| plan.height >= **h).count();
        // The sides of one log, or of the four of a great trunk.
        let sides: Vec<Key> = if plan.stems[0].great() {
            [&[0, 3][..], &[0, 3, 5], &[0, 2, 5, 6]][old].iter().map(|j| GREAT_OUT[(2 * first + j) % 8]).collect()
        } else {
            (0..[2, 3, 3][old]).map(|j| OUT[(first + j) % 4]).collect()
        };
        for (j, d) in sides.into_iter().enumerate() {
            let k = step((x, y, 0), d);
            self.log(k, if matches!((d.0, d.1), (1 | -2, _) | (-1, 0)) { 0 } else { 1 });
            // (That of an old tree stands two blocks tall.)
            if stands && plan.height >= 24.0 && j == 0 {
                self.log(step(k, (0, 0, 1)), 2);
            }
        }
    }

    /// The trunk of a tree that fell and the longest of its limbs, none close
    /// to another, broken short: stubs of wood, not twigs.
    fn lie(&mut self, plan: &Plan, fallen: &Fallen) {
        // (No root of the stump in the trunk's way.)
        let row = fallen.row;
        self.logs.retain(|k, _| k.0 < FROM - 1 || (k.1 - row).abs() > 1 || k.2 > 1);
        let stands: HashSet<Key> = self.logs.keys().copied().collect();
        let hug = if chance((1, 2, 9), plan.seed ^ 0x900C) < 0.5 { 1 } else { -1 };
        let end = fallen.line.last().map_or(0.0, |q| q[0]);
        for x in (FROM..).take_while(|&x| (x as f64 + 0.5) < end) {
            let r = Fallen::girth(plan, x as f64 + 0.5);
            let (wide, high) = (if r > 0.62 { 2 } else { 1 }, if r > 0.8 { 2 } else { 1 });
            for y in [row, row - hug].into_iter().take(wide) {
                for z in 0..high {
                    self.log((x, y, z), 0);
                }
            }
        }
        let middle = [row as f64 + 0.5, 0.5];
        let ends = |i: usize| {
            let l = &fallen.limbs[i].line;
            (point(&l[0]), point(&l[l.len() - 1]))
        };
        let long = |i: usize| {
            let (a, b) = ends(i);
            dist(a, b)
        };
        let mut order: Vec<usize> = (0..fallen.limbs.len()).filter(|&i| fallen.limbs[i].of.is_none()).collect();
        order.sort_by(|&i, &j| by(long(j), long(i)).then(i.cmp(&j)));
        // (A conifer's boughs are shorter, and more of them are left.)
        let (least, apart) = if plan.habit.conifer() { (1.2, 4.0) } else { (1.9, 5.0) };
        let mut had: Vec<(f64, P3)> = Vec::new();
        for i in order {
            let (a, b) = ends(i);
            let way = norm(sub(b, a));
            if flat(b[1] - middle[0], b[2] - middle[1]) < least || had.len() as f64 >= 1.0 + (end - FROM as f64) / apart || had.iter().any(|&(x, w)| (a[0] - x).abs() < 2.6 && dot(way, w) > 0.5) {
                continue;
            }
            let (line, from) = (&fallen.limbs[i].line, [a[0], middle[0], middle[1]]);
            let last = line.len() - 1;
            let most = (2.6 / long(i)).clamp(0.55, 1.0);
            let mut before: Option<Key> = None;
            let mut own = false;
            for g in (0..=60).map(|g| g as f64 / 60.0 * most) {
                let j = g * last as f64;
                let on = lerp3(point(&line[j as usize]), point(&line[(j as usize + 1).min(last)]), j - j.floor());
                let (x, y, z) = cell(add(on, mul(sub(from, a), 1.0 - g)));
                let k = (x, y, z.max(0));
                if before == Some(k) {
                    continue;
                }
                if !self.logs.contains_key(&k) {
                    let d = before.map_or([1, 0, 0], |c| [(k.0 - c.0).abs(), (k.1 - c.1).abs(), (k.2 - c.2).abs()]);
                    // (Two logs share an edge at the least.)
                    if let Some(c) = before.filter(|_| d.iter().sum::<i32>() > 2) {
                        self.log((k.0, k.1, c.2), if way[0].abs() >= way[1].abs() { 0 } else { 1 });
                    }
                    self.log(k, if d[2] >= d[0].max(d[1]) { 2 } else if d[0] >= d[1] { 0 } else { 1 });
                    own = true;
                }
                before = Some(k);
            }
            if own {
                had.push((a[0], way));
            }
        }
        self.hold();
        self.fallen = self.logs.keys().copied().filter(|k| !stands.contains(k)).collect();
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
    /// No wood in the crown is open to the sky: leaves lie over it.
    fn cover(&mut self) {
        let mut tops: HashMap<(i32, i32), i32> = HashMap::new();
        for k in self.logs.keys().chain(&self.leaves) {
            let top = tops.entry((k.0, k.1)).or_insert(k.2);
            *top = k.2.max(*top);
        }
        let open: Vec<Key> = self.logs.keys().copied().filter(|k| k.2 >= 2 && tops[&(k.0, k.1)] == k.2).collect();
        for k in open {
            self.leaf(step(k, FACES[4]));
        }
    }
}

/// Lay a smooth tree in the logs and leaves of `set`, which are those of its
/// `look`.
pub(super) fn lay(plan: &Plan, look: &Look, set: &Resolved, p: &TreeParams, name: &str) -> ObjectDef {
    let conifer = plan.habit.conifer();
    let mut t = if conifer { tiers(plan) } else { masses(plan, &p.wood) };
    if let Some(fallen) = &plan.fallen {
        t.lie(plan, fallen);
    }
    t.shed();
    if !conifer {
        t.cover();
    }
    if plan.bare {
        t.leaves.clear();
    }
    let none = |_: usize| None;
    // (A stump's rings show, and those of a fallen trunk where it broke.)
    let sawn = plan.sawn();
    let mut states: Vec<(Key, String)> = Vec::new();
    for (&k, &axis) in &t.logs {
        // A log whose cut end would show is wood with bark on every side,
        // its grain along the limb.
        let lies = t.fallen.contains(&k);
        let on = |d: i32| {
            let next = step(k, [(d, 0, 0), (0, d, 0), (0, 0, d)][axis as usize]);
            next.2 < 0 || t.logs.contains_key(&next)
        };
        let whole = if lies { axis == 0 && k.0 == FROM || on(1) && on(-1) } else { axis == 2 && (k.2 >= sawn || on(1)) && on(-1) };
        let cell = Cell { axis, ..Cell::default() };
        let state = if whole { set.state(Role::Trunk, cell, &none, false) } else { set.state(Role::Bark, cell, &none, false).map(|s| s.replace("axis=y", ["axis=x", "axis=z", "axis=y"][axis as usize])) };
        states.extend(state.map(|s| (k, s)));
        // (Its foot goes on down, for ground that falls away.)
        if k.2 == 0 && !lies {
            let post = set.state(Role::Trunk, Cell { axis: 2, ..Cell::default() }, &none, false);
            states.extend(post.into_iter().flat_map(|s| under(k).map(move |k| (k, s.clone()))));
        }
    }
    let mut leaves: Vec<Key> = t.leaves.iter().copied().collect();
    leaves.sort_unstable();
    states.extend(snow(&t, set, p));
    let far = tubes::distances(&leaves, &|k| t.logs.contains_key(&k));
    states.extend(leaves.iter().filter_map(|&k| Some((k, tufts::leaf(look, set, p, k, far.get(&k).copied().unwrap_or(7))?))));
    standing(states, name)
}

/// Snow on what is open to the sky: on more of it the more there is, deeper
/// the higher up, 1 to 3 layers.
fn snow(t: &Laid, set: &Resolved, p: &TreeParams) -> Vec<(Key, String)> {
    if p.snow <= 0.0 {
        return Vec::new();
    }
    let mut tops: HashMap<(i32, i32), i32> = HashMap::new();
    for k in t.logs.keys().chain(&t.leaves) {
        let top = tops.entry((k.0, k.1)).or_insert(k.2);
        *top = k.2.max(*top);
    }
    let (share, tall) = (p.snow as f64, tops.values().max().map_or(1, |z| z + 1) as f64);
    tops.retain(|&(x, y), z| *z >= 1 && chance((x, y, *z), p.seed ^ 0x5_0A0) < share * 1.2);
    let on = |((x, y), z): ((i32, i32), i32)| {
        let deep = 1 + (share * (1.0 + z as f64 / tall) * chance((x, y, z), p.seed ^ 0x5_0A1) * 1.6) as u8;
        Some(((x, y, z + 1), set.state(Role::Snow, Cell { count: deep.min(3), ..Cell::default() }, &|_| None, false)?))
    };
    tops.into_iter().filter_map(on).collect()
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
fn masses(plan: &Plan, wood: &str) -> Laid {
    let (h, seed, kd) = (plan.height, plan.seed, &plan.habit);
    // (Bark so light that it shines through the leaves ends sooner.)
    let pale = matches!(wood, "birch" | "pale_oak") && !plan.bare;
    let mut t = Laid::default();
    // The stems, block over block: the column each is in at every level.
    let mut ways: Vec<Vec<(i32, i32)>> = Vec::new();
    for (i, st) in plan.stems.iter().enumerate() {
        let (mut x, mut y) = st.foot;
        let low = kd.bole * st.height;
        let top = match () {
            _ if st.split => lerp(low, st.fork, if pale { 0.6 } else { 0.85 }),
            _ if plan.bare => st.end,
            _ => plan.masses.iter().find(|m| m.crest && m.stem == i).map_or(st.end, |m| m.at[2] + 0.1 * m.up),
        };
        // (A dead one's to where the last of its limbs leaves it: there are no
        // leaves to hide a gap.)
        let top = plan.limbs.iter().filter(|l| plan.bare && l.of.is_none() && l.stem == i).map(|l| l.line[0][2].floor() + 1.0).fold(top, f64::max);
        let (top, least) = plan.cut.map_or((top, 2), |c| (top.min(c.round()), 1));
        let mut way: Vec<(i32, i32)> = Vec::new();
        for z in 0..(top as i32).max(least) {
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
    // to their leaves, or to their end where they have none.
    let (least, steps, count) = if plan.bare { (1.6, 30.0, 30) } else { (2.9, 24.0, if pale { 6 } else { 12 }) };
    let mut order: Vec<usize> = (0..plan.limbs.len()).collect();
    // Of a dead tree first the limb that goes highest and those it grows
    // from, which make it as tall as it was, then the longest ones.
    let mut high = HashSet::new();
    if plan.bare {
        let end = |i: usize| point(plan.limbs[i].line.last().unwrap());
        let long = |i: usize| dist(point(&plan.limbs[i].line[0]), end(i));
        let mut up = order.iter().copied().reduce(|a, b| if by(end(a)[2], end(b)[2]).is_lt() { b } else { a });
        while let Some(i) = up {
            high.insert(i);
            up = plan.limbs[i].of;
        }
        let forks = |i: usize| plan.limbs[i].of.is_some();
        order.sort_by(|&a, &b| match (forks(a), forks(b)) {
            (false, false) => high.contains(&b).cmp(&high.contains(&a)).then(by(long(b), long(a))),
            (a, b) => a.cmp(&b),
        });
    }
    let (mut own, mut done, mut leave) = (HashSet::new(), HashSet::new(), Vec::<(f64, [f64; 2])>::new());
    for i in order {
        let l = &plan.limbs[i];
        if plan.bare && l.of.is_some_and(|o| !done.contains(&o)) {
            continue;
        }
        let last = l.line.len() - 1;
        let (a, b, way) = (point(&l.line[0]), point(&l.line[last]), &ways[l.stem]);
        // (From the block of the stem that the limb leaves.)
        let from = if l.of.is_some() {
            [a[0], a[1]]
        } else {
            let (x, y) = way[(a[2] as usize).min(way.len() - 1)];
            [x as f64 + 0.5, y as f64 + 0.5]
        };
        // (A dead one shows all of the limb that its trunk goes on in.)
        let leads = plan.bare && (plan.masses[l.mass].top == 1 || high.contains(&i));
        let (out, far) = ([b[0] - from[0], b[1] - from[1]], flat(b[0] - from[0], b[1] - from[1]));
        if !leads && far < least {
            continue;
        }
        // The blocks it goes through, each with the way its grain runs.
        let mut cells: Vec<(Key, u8)> = Vec::new();
        for i in 0..=count {
            let f = i as f64 / steps;
            let j = f * last as f64;
            let (q, r, g) = (l.line[j as usize], l.line[(j as usize + 1).min(last)], j - j.floor());
            let k = cell([lerp(q[0], r[0], g) + (from[0] - a[0]) * (1.0 - f), lerp(q[1], r[1], g) + (from[1] - a[1]) * (1.0 - f), lerp(q[2], r[2], g)]);
            let axis = cells.last().map_or(2, |&(c, _)| {
                let d = [(k.0 - c.0).abs(), (k.1 - c.1).abs(), (k.2 - c.2).abs()];
                if d[2] >= d[0].max(d[1]) { 2 } else if d[0] >= d[1] { 0 } else { 1 }
            });
            if cells.last().is_none_or(|c| c.0 != k) {
                cells.push((k, axis));
            }
        }
        if plan.bare {
            // No leaves hide a dead one's: of those that would leave the
            // trunk beside one another, or lie against each other, only the
            // first is laid. All of them would be one lump.
            let to = out.map(|v| v / far.max(0.01));
            let apart = |k: &Key| {
                let (x, y) = way[(k.2.max(0) as usize).min(way.len() - 1)];
                (k.0 - x).abs().max((k.1 - y).abs()) > 1
            };
            let free: Vec<Key> = cells.iter().map(|c| c.0).filter(apart).skip(l.of.is_some() as usize).collect();
            let beside = l.of.is_none() && leave.iter().any(|(z, w)| (z - a[2]).abs() < 1.7 && w[0] * to[0] + w[1] * to[1] > 0.2);
            let against = free.iter().filter(|&&k| around(k, 1).any(|c| own.contains(&c))).count();
            if !leads && (beside || against as f64 > 0.25 * free.len().max(1) as f64) {
                continue;
            }
            // (One that stands on the trunk as its next length is beside none.)
            if l.of.is_none() && far > 0.6 * (b[2] - a[2]) {
                leave.push((a[2], to));
            }
            own.extend(cells.iter().map(|c| c.0));
            done.insert(i);
        }
        // (Its first block is the trunk's: laid for one that ends under it,
        // where no leaves hide that.)
        for (k, axis) in cells.into_iter().skip(!plan.bare as usize) {
            t.log(k, axis);
        }
    }
    t.hold();
    for (i, m) in plan.masses.iter().enumerate() {
        let uneven = if m.crest { 0.0 } else { 1.3 * cl(m.wide - 0.6, 0.0, 1.0) };
        // (Narrower, not lower: a lump, not a shelf.)
        let more = 0.18 - kd.sky * cl((m.wide - 1.3) / 1.1, 0.0, 1.0);
        for (x, y) in m.columns() {
            let up = plan.ruffle(i, x, y, uneven);
            for k in m.levels().map(|z| (x, y, z)) {
                let v = middle(k);
                if m.inside(kd, [v[0], v[1], v[2] - up], more, 0.25) + plan.grain(k) * (1.0 + 1.5 * kd.sky) < 1.0 {
                    t.leaf(k);
                }
            }
        }
    }
    // Leaves over most of the limbs' wood, but for what is low on the trunk.
    let bare = (kd.clear(h) - 0.5).max(1.0);
    for l in &plan.limbs {
        for k in l.line.iter().skip(l.line.len() / 5).map(|q| cell(point(q))).filter(|k| t.logs.contains_key(k)).collect::<Vec<_>>() {
            for d in FACES {
                let c = step(k, d);
                if c.2 as f64 >= bare && chance(c, seed ^ 0x3A8) < if d.2 >= 0 { 0.85 } else { 0.3 } {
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
                let share = lerp(0.5, 1.0, cl((z - low) as f64 / (0.42 * (top - low) as f64).max(1.0), 0.0, 1.0));
                if z >= top - 2 || noise(c.0 as f64 * 0.7, c.1 as f64 * 0.7, z as f64 * 0.55, seed ^ 0x3AA) < share {
                    t.leaf(c);
                }
            }
        }
        let (x, y) = way[way.len() - 1];
        t.leaf((x, y, top));
    }
    // No crown ends in a mast of single leaves: more stand at their sides,
    // but for the last one's.
    for m in plan.masses.iter().filter(|m| m.crest) {
        let mut tip: Vec<Key> = t.leaves.iter().copied().filter(|&k| k.2 as f64 > m.at[2] && flat(k.0 as f64 + 0.5 - m.at[0], k.1 as f64 + 0.5 - m.at[1]) < 2.5).collect();
        tip.sort_unstable();
        let end = tip.iter().map(|k| k.2).max().unwrap_or(0);
        for k in tip.into_iter().filter(|k| k.2 < end) {
            let sides = [0, 1, 2, 3].map(|i| step(k, FACES[i]));
            if sides.iter().any(|c| t.leaves.contains(c) || t.logs.contains_key(c)) {
                continue;
            }
            for c in sides {
                if chance(c, seed ^ 0x3AC) < if k.2 == end - 1 { 0.5 } else { 0.8 } {
                    t.leaf(c);
                }
            }
        }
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
            for j in 1..=plan.strand(k, 0.7) {
                let c = (k.0, k.1, k.2 - j);
                if t.logs.contains_key(&c) || kd.strand > 0.0 && t.leaves.contains(&c) || (c.2 as f64) < plan.lowest() {
                    break;
                }
                t.leaf(c);
            }
        }
    }
    // (None hangs lower than its species lets it.)
    if kd.strand <= 0.0 {
        let low = kd.clear(h) - 0.5;
        t.leaves.retain(|k| k.2 as f64 >= low);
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
    let top = ((h - 2.4).round_ties_even() as i32).max(2).min(plan.cut.map_or(i32::MAX, |c| c.round() as i32));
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
    // A dead one keeps the stubs of some of its boughs.
    let mut stubs: Vec<i32> = Vec::new();
    for b in plan.boughs.iter().filter(|b| plan.bare && b.length >= 1.5) {
        let z = b.at[2] as i32;
        if z < 2 || stubs.iter().any(|s| (s - z).abs() < 2) {
            continue;
        }
        stubs.push(z);
        let out = (b.length - 0.5).clamp(1.0, 2.3);
        let way = faces((0..=8).map(|i| b.point(out * i as f64 / 8.0)));
        for w in way.windows(2) {
            t.log(w[1], if w[0].2 != w[1].2 { 2 } else if w[0].0 != w[1].0 { 0 } else { 1 });
        }
    }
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
    let wide = kd.reach(h);
    for z in low as i32..top + 3 {
        let (x, y) = column(z.min(top) as f64);
        let r = wide * (1.0 - cl((z as f64 + 0.5 - low) / (h - low), 0.0, 1.0)).powf(kd.full);
        if z >= top && z < h.round_ties_even() as i32 {
            t.leaf((x, y, z));
        }
        for (j, d) in OUT.into_iter().enumerate() {
            let q = chance((d.0 + 3, d.1 + 5, z), plan.seed ^ 0x5D7);
            if z < top && (r > 1.4 || (z + j as i32) % 2 == 0 || q < 0.75) || z == top && q < 0.5 {
                t.leaf(step((x, y, z), d));
            }
        }
    }
    t
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::HashSet;

    pub type At = [i32; 3];

    /// A tree's blocks: where each is from its foot (x, up, z), and its state.
    pub fn blocks(def: &ObjectDef) -> HashMap<At, &str> {
        let [w, h, l] = def.size.map(|v| v as usize);
        let foot = def.anchor.map(|v| v as i32);
        let mut at = HashMap::new();
        for (x, y, z) in (0..h).flat_map(|y| (0..l).flat_map(move |z| (0..w).map(move |x| (x, y, z)))) {
            let k = def.at(x, y, z) as usize;
            if k != 0 {
                at.insert([x as i32 - foot[0], y as i32 - foot[1], z as i32 - foot[2]], def.palette[k].as_str());
            }
        }
        at
    }

    /// Those `next` leads to, from one to the next by `steps`, of the places
    /// `is` holds true for.
    pub fn reached(mut next: Vec<At>, steps: &[At], is: impl Fn(&At) -> bool) -> HashSet<At> {
        let mut held: HashSet<At> = next.iter().copied().collect();
        while let Some(k) = next.pop() {
            for d in steps {
                let n = [k[0] + d[0], k[1] + d[1], k[2] + d[2]];
                if is(&n) && held.insert(n) {
                    next.push(n);
                }
            }
        }
        held
    }

    /// Fails unless a tree of the game's logs and leaves holds together.
    pub fn whole(what: &str, def: &ObjectDef) {
        let faces: Vec<At> = (0..3).flat_map(|a| [-1, 1].map(|s| [0, 1, 2].map(|k| if k == a { s } else { 0 }))).collect();
        let corners: Vec<At> = (0..27).map(|i| [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1]).filter(|d| *d != [0; 3]).collect();
        let at = blocks(def);
        for b in at.values() {
            assert!(["_log[axis=", "_wood[axis=", "_leaves["].iter().any(|s| b.contains(s)), "{what}: {b} is neither wood nor leaves");
        }
        let wood = |k: &At| at.get(k).is_some_and(|b| !b.contains("_leaves"));
        assert!(wood(&[0; 3]), "{what}: no wood at its foot");
        // Its wood holds to the ground, by a corner at least, and its leaves
        // to the wood, face to face.
        let held = reached(at.keys().copied().filter(|k| k[1] == 0 && wood(k)).collect(), &corners, wood);
        let logs = at.keys().filter(|k| wood(k)).count();
        assert_eq!(held.len(), logs, "{what}: wood that holds to nothing");
        let all = reached(held.into_iter().collect(), &faces, |k| at.contains_key(k));
        assert_eq!(all.len(), at.len(), "{what}: leaves that hold to nothing");
        // No log shows its cut end.
        for (k, b) in &at {
            let Some(axis) = b.split("_log[axis=").nth(1) else { continue };
            let a = ["x", "y", "z"].iter().position(|v| axis.starts_with(v)).unwrap();
            for s in [-1, 1] {
                let mut n = *k;
                n[a] += s;
                assert!(wood(&n) || n[1] < 0, "{what}: the cut end of the log at {k:?} shows");
            }
        }
    }
}
