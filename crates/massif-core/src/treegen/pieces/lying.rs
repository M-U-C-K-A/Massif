//! A tree that fell, in a mod's pieces of wood. Its stump stands as that of a
//! tree cut down does. Before it lies its trunk, in whole logs side by side
//! and over each other as far as it is that thick, then in bars of a part of
//! a log; from its sides and its top go the limbs that it has left.

use super::*;
use crate::treegen::withered::{FROM, Fallen};

/// What lies across a fallen trunk's way, by its half width: on the ground,
/// then over that, each two blocks wide, in quarters of a block. 4 is a whole
/// log, 3 to 1 a bar as wide and as high as that. The second is in the
/// trunk's own row.
const ACROSS: [(f64, [usize; 2], [usize; 2]); 11] = [
    (1.0, [4, 4], [4, 4]),
    (0.94, [4, 4], [3, 3]),
    (0.875, [4, 4], [2, 2]),
    (0.81, [4, 4], [2, 1]),
    (0.75, [4, 4], [0, 0]),
    (0.69, [3, 4], [0, 0]),
    (0.625, [2, 4], [0, 0]),
    (0.56, [1, 4], [0, 0]),
    (0.5, [0, 4], [0, 0]),
    (0.375, [0, 3], [0, 0]),
    (0.25, [0, 2], [0, 0]),
];

/// Wood that a limb may go out from: its middle, and how far it goes to each
/// side of that, across the trunk's way and up.
struct Side {
    at: P3,
    wide: f64,
    high: f64,
}

impl<'a> Tree<'a> {
    /// Lay the trunk and the limbs of a tree that fell beside its stump.
    pub(super) fn lie(&mut self, fallen: &Fallen) {
        let row = fallen.row;
        // (No root of the stump in the trunk's way.)
        self.put.retain(|k, w| w.kind != Kind::Root || k.0 < FROM - 1 || (k.1 - row).abs() > 1);
        let trunk = self.trunk(fallen);
        // The wood of each limb laid, for those that fork from it.
        let mut wood: Vec<Vec<Side>> = fallen.limbs.iter().map(|_| Vec::new()).collect();
        let long = |l: &Limb| dist(point(&l.line[0]), point(&l.line[l.line.len() - 1]));
        let mut order: Vec<usize> = (0..fallen.limbs.len()).collect();
        order.sort_by(|&a, &b| {
            let (p, q) = (&fallen.limbs[a], &fallen.limbs[b]);
            p.of.is_some().cmp(&q.of.is_some()).then(by(long(q), long(p))).then(a.cmp(&b))
        });
        for i in order {
            let l = &fallen.limbs[i];
            let held = l.of.map(|o| &wood[o]).filter(|w| !w.is_empty()).unwrap_or(&trunk);
            let Some(Found { reached, pieces, .. }) = self.out_of(held, l) else { continue };
            for (_, w, _) in &pieces[..(pieces.len() - 1).max(1)] {
                let [u, v] = w.ends;
                wood[i].extend([lerp3(u, v, 0.6), v].map(|at| Side { at, wide: 0.17, high: 0.17 }));
            }
            self.put.extend(pieces.into_iter().map(|(k, w, _)| (k, w)));
            if let Some((_, k, block)) = self.kit.spray(reached.end, reached.way, &|k| self.free(k))
                && k.2 >= 0
            {
                self.put.insert(k, Wood { block: block.to_owned(), kind: Kind::Tip, ends: [reached.end, middle(k)], r: 0.1, quarter: None });
            }
        }
    }

    /// The trunk: at each block of its way what is nearest to as thick as it
    /// is there, never more than before. Its first logs show where it broke;
    /// there is bark on the others' ends.
    fn trunk(&mut self, fallen: &Fallen) -> Vec<Side> {
        let (plan, row) = (self.plan, fallen.row as f64 + 0.5);
        // The side the second block is on, and the one a lone bar keeps to.
        let hug = if chance((1, 2, 9), plan.seed ^ 0x900C) < 0.5 { 1 } else { -1 };
        let end = fallen.line.last().map_or(0.0, |q| q[0]);
        let mut across: Vec<usize> = Vec::new();
        for x in (FROM..).map(|x| x as f64 + 0.5).take_while(|&x| x < end) {
            let off = |i: usize| (ACROSS[i].0 - Fallen::girth(plan, x)).abs();
            let nearest = (1..ACROSS.len()).fold(0, |b, i| if by(off(i), off(b)).is_lt() { i } else { b });
            across.push(nearest.max(across.last().copied().unwrap_or(0)));
        }
        let mut wood = Vec::new();
        for (i, &n) in across.iter().enumerate() {
            let (x, (half, low, high)) = (FROM + i as i32, ACROSS[n]);
            let to = |quarters: f64| row + (quarters / 4.0) * hug as f64;
            let line = if low[0] == 4 { to(-2.0) } else { row };
            for (z, sizes) in [low, high].into_iter().enumerate().filter(|s| s.1[1] > 0) {
                for (j, size) in sizes.into_iter().enumerate().filter(|s| s.1 > 0) {
                    let whole = |closed: bool| {
                        let bark = &self.kit.barks[0];
                        with(bark.rind.as_ref().filter(|_| closed).unwrap_or(&bark.log), "axis", "x")
                    };
                    // (Two abreast lie against each other.)
                    let side = if j == 0 || sizes[0] == 0 { hug } else { -hug };
                    let bar = || faced(self.kit.tubes.roots.as_ref()?.steps.get(size - 1)?, (0, -side));
                    let block = match size {
                        4 => Some(whole(across.get(i + 1).is_none_or(|&n| [ACROSS[n].1, ACROSS[n].2][z][j] < 4))),
                        _ => bar().or_else(|| (sizes[0] == 0).then(|| whole(true))),
                    };
                    let ends = [x, x + 1].map(|x| [x as f64, line, z as f64 + 0.5]);
                    if let Some(block) = block {
                        self.put.insert((x, fallen.row - (1 - j as i32) * hug, z as i32), Wood { block, kind: Kind::Log, ends, r: half, quarter: None });
                    }
                }
                // Its wood across, from one side to the other.
                let [a, b] = if sizes[0] > 0 { [to(-2.0 - sizes[0] as f64), to(sizes[1] as f64 - 2.0)] } else { [to(2.0 - sizes[1] as f64), to(2.0)] };
                let high = sizes[1] as f64 / 8.0;
                wood.extend([0.25, 0.75].map(|f| Side { at: [x as f64 + f, (a + b) / 2.0, z as f64 + high], wide: (b - a).abs() / 2.0, high }));
            }
        }
        wood
    }

    /// The limb `l` out of the wood `from`: a first piece whose root stands in
    /// that, then the chain that follows the bend to its end, or that piece
    /// alone where the limb is a stub. (As [`Tree::reach`] does for a tree
    /// that stands; one that lies is seen from close, from above and from
    /// every side, so that its joints are tighter.)
    fn out_of(&self, from: &[Side], l: &Limb) -> Option<Found<'a>> {
        struct Start {
            cost: f64,
            at: Key,
            bit: usize,
            root: Option<u8>,
            ends: [P3; 2],
        }
        let last = l.line.len() - 1;
        let (p0, to, r0) = (point(&l.line[0]), point(&l.line[last]), l.line[0][3]);
        let far = dist(p0, to);
        if far < 0.7 {
            return None;
        }
        let want = norm(sub(point(&l.line[last.min(3)]), p0));
        let goal = norm(sub(to, point(&l.line[last.saturating_sub(3)])));
        let mut starts: Vec<Start> = Vec::new();
        for (bit, b) in self.kit.bits.iter().enumerate() {
            let along = dot(b.way, want);
            if along < 0.5 {
                continue;
            }
            // (Its root goes on level from its foot, past the side of its
            // block, and further past a corner.)
            let root = b.root();
            let a = if root.is_some() {
                let out = flat(b.way[0], b.way[1]).max(0.01);
                let (u, v) = (b.way[0] / out, b.way[1] / out);
                let back = if u.abs().min(v.abs()) > 0.3 { 0.66 } else { 0.42 };
                [b.a[0] - u * back, b.a[1] - v * back, b.a[2] - 0.04]
            } else {
                b.a
            };
            for s in from {
                let [x, y, z] = s.at;
                if (x - p0[0]).abs() > 2.2 || b.r > s.wide.max(s.high) + 0.13 || b.r > 0.2 && far < 2.6 {
                    continue;
                }
                // The side of the wood that it goes out by.
                let out = flat(b.way[1], b.way[2]).max(0.3);
                let side = [x, y + b.way[1] / out * (s.wide - 0.2).max(0.0), z + b.way[2] / out * (s.high - 0.2).max(0.0)];
                let first = cell(sub(side, a));
                for n in 0..8 {
                    let at = step(first, (n & 1, n >> 1 & 1, n >> 2));
                    let f = of(at, a);
                    let gap = dist(f, side);
                    if gap > 0.75 || at.2 < 0 || !self.free(at) || (f[0] - x).abs() > 0.36 || (f[1] - y).abs() > s.wide + 0.09 || (f[2] - z).abs() > s.high + 0.09 {
                        continue;
                    }
                    let end = of(at, b.b);
                    let left = dist(end, to);
                    if end[2] < 0.0 || left > far + 0.4 || dot(b.way, norm(sub(to, f))) < 0.4 {
                        continue;
                    }
                    let mut cost = (1.0 - along) * 4.0 + (x - p0[0]).abs() * 0.6 + (b.r - r0.max(0.17)).abs() * 3.0 + gap * 1.2;
                    if left > 0.9 {
                        cost += (1.0 - dot(b.way, norm(sub(to, end)))) * 2.2;
                    }
                    starts.push(Start { cost, at, bit, root, ends: [f, end] });
                }
            }
        }
        starts.sort_by(|a, b| by(a.cost, b.cost).then(a.at.cmp(&b.at)));
        let mut seen: HashSet<(Key, usize)> = HashSet::new();
        let mut best: Option<(f64, Found)> = None;
        for s in &starts {
            let bit = &self.kit.bits[s.bit];
            if !seen.insert((s.at, bit.id)) {
                continue;
            }
            if seen.len() > 18 {
                break;
            }
            let q = s.ends[1];
            let mut pieces = vec![(s.at, Wood { block: bit.first(s.root, &s.ends), kind: Kind::Limb, ends: s.ends, r: bit.r, quarter: None }, bit.form)];
            let (mut end, mut way) = (q, bit.way);
            let mut cost = s.cost + 2.0 * dist(q, to);
            if dist(q, to) >= 0.8 {
                let line = curve(q, bit.way, to, goal, (r0 * 0.8).max(0.1), 0.1);
                let upright = to[2] - q[2] > 2.2 * flat(to[0] - q[0], to[1] - q[1]);
                match self.chain(&marks(&line), s.at, upright, 0.24).filter(|c| dist(c[c.len() - 1].1.ends[1], to) <= 1.6) {
                    Some(more) => {
                        let [u, v] = more[more.len() - 1].1.ends;
                        (end, way) = (v, norm(sub(v, u)));
                        cost = s.cost + 2.0 * dist(end, to);
                        pieces.extend(more);
                    }
                    None if dist(q, to) <= 1.7 => cost += 1.0,
                    None => continue,
                }
            }
            if best.as_ref().is_none_or(|b| by(cost, b.0).is_lt()) {
                best = Some((cost, Found { reached: Reached { end, way, cells: pieces.iter().map(|c| c.0).collect() }, pieces, collar: None }));
            }
            if best.as_ref().is_some_and(|b| b.0 < s.cost + 0.9) || seen.len() > 11 {
                break;
            }
        }
        best.map(|b| b.1)
    }
}
