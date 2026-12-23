//! The leaves of a smooth tree ([`habit`](super::habit)) over its wood laid
//! in a mod's own pieces ([`pieces`](super::pieces)). The mod's leaves are
//! tufts two blocks wide: as a builder of the mod sets them, they stand
//! apart, none against another's face, over the outside of each mass first.
//! A pine's needles fill flat pads instead, a willow's hang in strands, and
//! a conifer's boughs are long sprays at their ends with flat pads and
//! tufts nearer the trunk.

use super::habit::{GOLD, Stem};
use super::pieces::{Kind, Section, Tree};
use super::space::*;
use super::{TreeParams, tubes};
use crate::blockset::{Look, Needles, Plates, Resolved, facing_name};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// How deep inside a mass its leaves are left out, 0 its middle and 1 its
/// edge: nobody sees them there.
const HOLLOW: f64 = 0.62;

/// The state of a block of plain leaves at `k`, `far` blocks from wood: of
/// the second kind that the look mixes in, or of the warmer or darker kind
/// that the settings ask for in patches.
pub(super) fn leaf(look: &Look, set: &Resolved, p: &TreeParams, k: Key, far: u8) -> Option<String> {
    let tone = tubes::tone(p, k);
    let second = tone == 0 && !look.second.is_empty() && chance(k, p.seed ^ 0x3A9) < look.share as f64;
    let block = if second { Some(look.second.as_str()) } else { set.leaves(tone) };
    block.map(|b| set.leaf(b, far))
}

/// The tufts set so far.
struct Tufts<'a> {
    tree: &'a Tree<'a>,
    got: HashSet<Key>,
}

impl Tufts<'_> {
    fn free(&self, k: Key) -> bool {
        self.tree.free(k) && !self.got.contains(&k)
    }
    /// How many of them stand against the faces of `k`.
    fn faces(&self, k: Key) -> usize {
        FACES.iter().filter(|&&d| self.got.contains(&step(k, d))).count()
    }
    /// Set one at `k`, where it stands against none: whether it was.
    fn set(&mut self, k: Key) -> bool {
        let room = k.2 >= 1 && self.free(k) && self.faces(k) == 0;
        if room {
            self.got.insert(k);
        }
        room
    }
    /// Drop those that nothing holds: no wood, nor another that is held,
    /// within two blocks. (A tuft is two blocks wide.)
    fn hold(&mut self) {
        let mut next: Vec<Key> = self.tree.put.keys().copied().collect();
        let mut held = HashSet::new();
        while let Some(k) = next.pop() {
            for n in around(k, 2) {
                if self.got.contains(&n) && held.insert(n) {
                    next.push(n);
                }
            }
        }
        self.got = held;
    }
}

/// The leaves of a broadleaf or a pine, whose wood is all laid.
pub(super) fn masses(t: &Tree, look: &Look, set: &Resolved, p: &TreeParams) -> Vec<(Key, String)> {
    if p.leaf_density <= 0.0 {
        return Vec::new();
    }
    let (plan, kd) = (t.plan, &t.plan.habit);
    let (h, seed) = (plan.height, plan.seed);
    let pads = t.kit.tubes.needles.iter().find(|n| n.leaves == look.leaves);
    let mut tufts = Tufts { tree: t, got: HashSet::new() };
    // One over the end of each stem.
    let over = |s: &[Section]| s.last().map(|e| (e.over().0, e.over().1, s.len() as i32));
    tufts.got.extend(t.stems.iter().filter_map(|s| over(s)).filter(|&k| t.free(k)));
    for (i, m) in plan.masses.iter().enumerate() {
        let hollow = HOLLOW * cl((m.wide - 1.2) / 0.8, 0.0, 1.0);
        let uneven = if m.crest { 0.0 } else { 1.7 * cl(m.wide - 0.6, 0.0, 1.0) };
        // Where its leaves may be, the outside and the top of it first.
        let mut spots: Vec<(f64, Key)> = Vec::new();
        for (x, y) in m.columns() {
            let up = plan.ruffle(i, x, y, uneven);
            for k in m.levels().map(|z| (x, y, z)).filter(|&k| k.2 >= 1 && t.free(k)) {
                let v = middle(k);
                let e = m.depth(kd, [v[0], v[1], v[2] - up], -0.12) + plan.grain(k);
                if e > 1.0 || e < hollow && chance(k, seed ^ 0x3A4) < 0.8 {
                    continue;
                }
                // (Each belongs to the mass that it is deepest in.)
                let own = m.depth(kd, v, 0.0);
                if plan.masses.iter().enumerate().any(|(j, o)| j != i && o.depth(kd, v, 0.0) < own) {
                    continue;
                }
                spots.push((chance(k, seed ^ 0x3A2) * 0.8 - 0.5 * e - 0.12 * (k.2 as f64 - m.at[2]) / m.wide, k));
            }
        }
        in_order(&mut spots);
        if pads.is_some() {
            tufts.got.extend(spots.iter().map(|s| s.1));
            continue;
        }
        let before = tufts.got.len();
        for &(_, k) in &spots {
            tufts.set(k);
        }
        // (Never a limb without leaves: those left out for a neighbour's
        // face come back, against one at most.)
        let want = ((0.2 * 4.19 * m.wide * m.wide * (m.up + m.down) * 0.5) as usize).max(3);
        for &(_, k) in &spots {
            if tufts.got.len() - before >= want {
                break;
            }
            if tufts.faces(k) <= 1 {
                tufts.got.insert(k);
            }
        }
    }
    sprays(&mut tufts);
    // What stands beside and over a stem's end is taken away where that end
    // is a tip by itself, but for another stem's leaves.
    let apart = |a: Key, b: Key| (a.0 - b.0).abs().max((a.1 - b.1).abs());
    for (i, (st, s)) in plan.stems.iter().zip(&t.stems).enumerate() {
        let Some(k) = over(s).filter(|k| !st.split && tufts.got.contains(k)) else { continue };
        let others: Vec<Key> = t.stems.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, s)| over(s)).collect();
        tufts.got.retain(|&c| c == k || c.2 < k.2 || apart(c, k) > 2 || others.iter().any(|&o| o.2 >= c.2 && apart(c, o) <= 3));
    }
    // Leaves against the stem inside the crown, on one side then the other,
    // most on a small tree.
    let low = |st: &Stem, tall: f64, small: f64| (((kd.bole + if h > 14.0 { tall } else { small }) * st.height) as i32).max(1);
    let most = lerp(0.95, 0.3, cl((h - 12.0) / 9.0, 0.0, 1.0));
    for (i, (st, s)) in plan.stems.iter().zip(&t.stems).enumerate() {
        for z in (low(st, 0.12, 0.04)..s.len() as i32).rev() {
            let (x, y) = s[z as usize].mid();
            let turned = (z + (chance((i as i32, z, 7), seed ^ 0x3D2) * 2.0) as i32) % 2 == 1;
            for &d in if turned { &FACES[2..4] } else { &FACES[..2] } {
                let c = step((x, y, z), d);
                if chance(c, seed ^ 0x3D3) <= most {
                    tufts.set(c);
                }
            }
        }
    }
    // No long bare stretch of a stem inside the crown: a sprig here and
    // there, turning round it.
    let levels = if h > 14.0 { 1 } else { 0 };
    for (i, (st, s)) in plan.stems.iter().zip(&t.stems).enumerate() {
        let mut turn = chance((i as i32, 3, 5), seed ^ 0x3D1) * TAU;
        for z in (low(st, 0.1, 0.02)..s.len() as i32).rev() {
            let (x, y) = s[z as usize].mid();
            if around((x, y, z), 1).any(|n| (n.2 - z).abs() <= levels && tufts.got.contains(&n)) {
                continue;
            }
            turn += GOLD;
            for aside in [0.0, 0.8, -0.8, 2.2] {
                let a = turn + aside;
                let side = |v: f64| (v + 0.5).floor() as i32;
                if tufts.set((x + side(a.cos()), y + side(a.sin()), z)) {
                    break;
                }
            }
        }
    }
    // Strands under the lowest leaves.
    if kd.weep > 0.0 {
        let mut all: Vec<Key> = tufts.got.iter().copied().collect();
        all.sort_unstable();
        for k in all {
            if !tufts.free(step(k, (0, 0, -1))) {
                continue;
            }
            for j in 1..=plan.strand(k) {
                let c = (k.0, k.1, k.2 - j);
                if !tufts.free(c) || (c.2 as f64) < plan.lowest(c.0, c.1) || FACES[..4].iter().any(|&d| tufts.got.contains(&step(c, d))) {
                    break;
                }
                tufts.got.insert(c);
            }
        }
    }
    dress(&mut tufts);
    tufts.hold();
    // What each is laid in.
    let got = &tufts.got;
    let mut leaves: Vec<Key> = got.iter().copied().collect();
    leaves.sort_unstable();
    let far = tubes::distances(&leaves, &|k| !t.free(k));
    let strands = t.kit.tubes.strands.iter().find(|s| s.leaves == look.leaves);
    let state = |k: Key| {
        let has = |d: i32| got.contains(&(k.0, k.1, k.2 + d));
        if let Some(pads) = pads
            && let Some(state) = pad(&tufts, pads, k)
        {
            return Some(state);
        }
        if let Some(s) = strands {
            let over = s.over.as_ref().filter(|_| !has(1));
            return Some(over.unwrap_or(if has(-1) { &s.held } else { &s.last }).clone());
        }
        leaf(look, set, p, k, far.get(&k).copied().unwrap_or(7))
    };
    leaves.iter().filter_map(|&k| Some((k, state(k)?))).collect()
}

/// Sort places by how much they are wanted, the least number first.
fn in_order(spots: &mut [(f64, Key)]) {
    spots.sort_by(|a, b| by(a.0, b.0).then(a.1.cmp(&b.1)));
}

/// Tufts round each spray of twigs that ends a limb, up to four: ahead of
/// it, over it and at its sides.
fn sprays(tufts: &mut Tufts) {
    let t = tufts.tree;
    let mut tips: Vec<(Key, [P3; 2])> = t.put.iter().filter(|(_, w)| w.kind == Kind::Tip).map(|(&k, w)| (k, w.ends)).collect();
    tips.sort_unstable_by_key(|q| q.0);
    for (k, [a, b]) in tips {
        let mut n = around(k, 1).filter(|c| tufts.got.contains(c)).count();
        let ahead = |d: Key| d.0 as f64 * (b[0] - a[0]) + d.1 as f64 * (b[1] - a[1]);
        let mut sides = [FACES[0], FACES[1], FACES[2], FACES[3]];
        sides.sort_by(|&p, &q| by(-ahead(p), -ahead(q)));
        let [on, beside, other, _] = sides;
        for d in [on, FACES[4], beside, step(on, FACES[4]), step(on, FACES[5]), other] {
            if n >= 4 {
                break;
            }
            let c = step(k, d);
            if t.plan.depth(middle(c), 0.3) <= 1.0 && tufts.set(c) {
                n += 1;
            }
        }
    }
}

/// Tufts at the end of each limb, and beside its thin pieces that would show
/// bare.
fn dress(tufts: &mut Tufts) {
    let (t, seed) = (tufts.tree, tufts.tree.plan.seed);
    for l in t.limbs.values() {
        let c = cell(add(l.end, mul(l.way, 0.3)));
        if c.2 >= 1 && tufts.free(c) {
            tufts.got.insert(c);
        }
        let e = cell(l.end);
        let mut n = around(e, 2).filter(|k| tufts.got.contains(k) && dist(middle(*k), l.end) < 1.7).count();
        if n >= 3 {
            continue;
        }
        let mut spots: Vec<(f64, Key)> = around(e, 1).filter(|k| k.2 >= 1).map(|k| (dist(middle(k), l.end) + 0.6 * chance(k, seed ^ 0x3C1), k)).collect();
        in_order(&mut spots);
        for (_, c) in spots {
            if n >= 4 {
                break;
            }
            if tufts.set(c) {
                n += 1;
            }
        }
    }
    let bare = 0.8 * t.plan.habit.bole * t.plan.height;
    for &c in t.limbs.values().flat_map(|l| l.cells.iter().skip(1)) {
        if (c.2 as f64) < bare || t.put.get(&c).is_none_or(|w| w.r >= 0.2) || around(c, 1).any(|k| tufts.got.contains(&k)) {
            continue;
        }
        for d in [FACES[4], FACES[0], FACES[1], FACES[2], FACES[3], FACES[5]] {
            if tufts.set(step(c, d)) {
                break;
            }
        }
    }
}

/// A block of a pine's pad: shoots that stand up on its top, fringes at its
/// rim that face out from the middle of the pad, a thicker clump here and
/// there within. None for the plain needles in between.
fn pad(tufts: &Tufts, needles: &Needles, k: Key) -> Option<String> {
    let q = chance(k, tufts.tree.plan.seed ^ 0x611);
    let one = |of: &[String], q: f64| of.get(q as usize % of.len().max(1)).cloned();
    if tufts.free(step(k, FACES[4])) && q < 0.62 {
        return one(&needles.top, q * 50.0);
    }
    let sides: Vec<Key> = [FACES[3], FACES[0], FACES[2], FACES[1]].into_iter().filter(|&d| tufts.free(step(k, d))).collect();
    if (sides.len() == 1 || sides.len() == 2) && q < 0.8 {
        let v = middle(k);
        let far = |c: P3| sq(c[0] - k.0 as f64 - 0.5) + sq(c[1] - k.1 as f64 - 0.5) + sq(c[2] - k.2 as f64 - 0.5);
        let m = tufts.tree.plan.masses.iter().min_by(|a, b| by(far(a.at), far(b.at)))?;
        let out = |d: Key| d.0 as f64 * (v[0] - m.at[0]) + d.1 as f64 * (v[1] - m.at[1]);
        let d = sides.iter().copied().reduce(|a, b| if out(b) > out(a) { b } else { a })?;
        let rims: Vec<&str> = needles.rim.iter().filter(|r| (r.out[0] as i32, r.out[1] as i32) == (d.0, d.1)).map(|r| r.block.as_str()).collect();
        return rims.get((q * 50.0) as usize % rims.len().max(1)).map(|r| (*r).to_owned());
    }
    if q > 0.86 { one(&needles.pad, q * 90.0) } else { None }
}

/// What a block of a conifer's boughs is laid in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sprig {
    /// A tuft of its own leaves, or of the darker ones round the trunk.
    Tuft,
    Dark,
    /// The spike over the top.
    Spike,
    /// A flat pad, high in its block or low.
    Pad(bool),
    /// A short spray, the way it faces and its form; a long one, high in its
    /// block or low.
    Short((i8, i8), u8),
    Long((i8, i8), u8, bool),
    /// Dry twigs, short or long.
    Dry((i8, i8), u8),
    DryLong((i8, i8), u8),
}

/// The blocks the boughs ask for, each with the strength it is asked with:
/// what several want goes to the strongest.
struct Claims<'a> {
    tree: &'a Tree<'a>,
    got: HashMap<Key, (f64, Sprig)>,
}

impl Claims<'_> {
    fn ask(&mut self, k: Key, strength: f64, s: Sprig) {
        if k.2 >= 1 && self.tree.free(k) && self.got.get(&k).is_none_or(|c| c.0 < strength) {
            self.got.insert(k, (strength, s));
        }
    }
    /// A tuft with the strength it is given, or a pad with that and no more.
    fn body(&mut self, k: Key, z: f64, strength: f64, tuft: bool) {
        self.ask(k, strength + if tuft { 1.0 } else { 0.0 }, if tuft { Sprig::Tuft } else { Sprig::Pad(z - z.floor() > 0.5) });
    }
    /// A spray that goes the way (`dx`, `dy`), `q` saying which of its forms.
    fn spray(&mut self, k: Key, [dx, dy]: [f64; 2], strength: f64, short: bool, q: f64) {
        let one = |v: f64| if v > 0.0 { 1 } else { -1 };
        let s = if short {
            Sprig::Short(facing(dx, dy), 1 + (q * 2.0) as u8 % 2)
        } else if dx.abs().min(dy.abs()) > 0.42 * dx.abs().max(dy.abs()) {
            // (The fourth form swings forward and to the left of its
            // facing, out from a corner.)
            let corner = match (one(dx), one(dy)) {
                (-1, -1) => (0, -1),
                (1, -1) => (1, 0),
                (1, _) => (0, 1),
                _ => (-1, 0),
            };
            Sprig::Long(corner, 4, q > 0.5)
        } else {
            Sprig::Long(facing(dx, dy), 1 + (q * 37.0) as u8 % 3, q > 0.5)
        };
        self.ask(k, strength, s);
    }
}

/// The one of the four ways nearest to (`dx`, `dy`).
fn facing(dx: f64, dy: f64) -> (i8, i8) {
    if dx.abs() >= dy.abs() { (if dx > 0.0 { 1 } else { -1 }, 0) } else { (0, if dy > 0.0 { 1 } else { -1 }) }
}

/// The boughs of a conifer, whose trunk is laid.
pub(super) fn boughs(t: &Tree, look: &Look, set: &Resolved, p: &TreeParams) -> Vec<(Key, String)> {
    let (plan, kd) = (t.plan, &t.plan.habit);
    let (h, seed) = (plan.height, plan.seed);
    let Some(s) = t.stems.first().filter(|s| !s.is_empty() && p.leaf_density > 0.0) else { return Vec::new() };
    let mut claims = Claims { tree: t, got: HashMap::new() };
    // The block the trunk is in at the level `z`, its end over that.
    let trunk = |z: usize| {
        let [x, y] = s[z.min(s.len() - 1)].low;
        (x.floor() as i32, y.floor() as i32)
    };
    // The tip: a spike over needles alone.
    let end = s.len() as i32;
    let top = end.max((h - 2.4).round_ties_even() as i32);
    let (x, y) = s[s.len() - 1].over();
    claims.ask((x, y, top), 9.0, Sprig::Spike);
    for z in end..top {
        claims.ask((x, y, z), 8.0, if (top - z) % 2 == 0 || z == end { Sprig::Tuft } else { Sprig::Dark });
    }
    for b in &plan.boughs {
        let way = [b.way.cos(), b.way.sin()];
        if b.length < 1.75 {
            // (One spray, on a face of the trunk.)
            let z = b.point(1.0)[2] + 0.1;
            let ((x, y), (dx, dy)) = (trunk(z.max(0.0) as usize), facing(way[0], way[1]));
            claims.spray((x + dx as i32, y + dy as i32, z.floor() as i32), [dx as f64, dy as f64], 5.0, b.length < 1.2, b.chance);
            continue;
        }
        let n = (b.length / 0.5) as i32 + 1;
        let mut seen: HashSet<Key> = HashSet::new();
        for i in 1..=n {
            let d = b.length * i as f64 / n as f64;
            if d < 0.85 {
                continue;
            }
            let v = b.point(d);
            let (k, wide) = (cell(v), b.half(d));
            if d / b.length > 0.86 || d > b.length - 0.7 {
                // Long sprays at its end.
                if seen.insert(k) {
                    claims.spray(k, way, 4.0, false, if chance(k, seed ^ 0x5D2) < 0.7 { v[2] - v[2].floor() } else { b.chance });
                }
                continue;
            }
            if seen.insert(k) {
                let q = chance(k, seed ^ 0x5D3);
                if d >= 1.6 {
                    claims.body(k, v[2], 3.0, q < 0.62);
                } else if q < 0.55 {
                    claims.ask(k, 2.2, if h > 15.0 { Sprig::Dark } else { Sprig::Tuft });
                } else {
                    claims.spray(k, way, 2.0, false, q);
                }
            }
            if wide <= 0.55 {
                continue;
            }
            // The twigs at its sides, a little lower, sprays at their ends.
            for side in [-1.0, 1.0] {
                let mut m = 1.0;
                while m - 0.45 <= wide {
                    let v = [v[0] - way[1] * side * m, v[1] + way[0] * side * m, v[2] - 0.16 * m - 0.05];
                    let k = cell(v);
                    let q = chance(k, seed ^ 0x5D4);
                    if !seen.contains(&k) {
                        if m + 0.55 <= wide {
                            claims.body(k, v[2], 2.4, q < 0.4);
                        } else if q < 0.8 {
                            claims.spray(k, [way[0] - way[1] * side * 0.9, way[1] + way[0] * side * 0.9], 2.6, false, v[2] - v[2].floor());
                        }
                    }
                    m += 1.0;
                }
            }
        }
    }
    // The young top: sprays on the faces of every block, by turns, so that
    // no bare rod shows.
    let sides = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let low = (h * kd.bole).max(1.0);
    let (tall, wide) = (h - low, (h * kd.wide).max(1.2));
    let (small, body) = (h < 15.0, if h < 15.0 { 0.7 } else { 1.25 });
    for z in ((low + tall * if h > 15.0 { 0.45 } else { 0.3 }) as i32).max(1)..top {
        let r = wide * (1.0 - cl((z as f64 + 0.5 - low) / tall, 0.0, 1.0)).powf(kd.full);
        let (x, y) = trunk(z as usize);
        let mut have = sides.iter().filter(|d| claims.got.contains_key(&(x + d.0, y + d.1, z))).count();
        for (i, (dx, dy)) in sides.into_iter().enumerate() {
            let k = (x + dx, y + dy, z);
            let q = chance((dx + 3, dy + 5, z), seed ^ 0x5D5);
            if small && r > 0.75 && q < 0.45 {
                claims.ask(k, 6.0, Sprig::Tuft);
            } else if claims.got.contains_key(&k) {
                continue;
            } else if r > body && (z + i as i32) % 2 == 0 && q < 0.75 {
                // (A tuft gives the top its body, the sprays its edge.)
                claims.ask(k, 1.6, Sprig::Tuft);
            } else if have < 3 || q < 0.35 {
                claims.spray(k, [dx as f64, dy as f64], 1.5, r < 1.0 || q < 0.4, (q * 3.0).fract());
            } else {
                continue;
            }
            have += 1;
        }
    }
    // Dry twigs on the bare trunk under the crown.
    if kd.twigs > 0.0 && low > 2.0 {
        for z in 1..(low as usize).min(s.len()) {
            let (x, y) = trunk(z);
            for (dx, dy) in sides {
                let q = chance((dx + 7, dy + 9, z as i32), seed ^ 0x5D1);
                if q < kd.twigs {
                    let (out, form) = (facing(dx as f64, dy as f64), (q * 90.0) as u8);
                    claims.ask((x + dx, y + dy, z as i32), 1.0, if q < 0.4 * kd.twigs { Sprig::DryLong(out, 1 + form % 3) } else { Sprig::Dry(out, 1 + form % 4) });
                }
            }
        }
    }
    // The sprays of its leaves, of one kind or two mixed. (Leaves without
    // any are laid as they are.)
    let names = if look.sprays.is_empty() { std::slice::from_ref(&look.leaves) } else { &look.sprays };
    let kinds: Vec<&Plates> = names.iter().filter_map(|l| t.kit.tubes.plates.iter().find(|q| q.leaves == *l)).collect();
    let mut sprigs: Vec<(Key, Sprig)> = claims.got.into_iter().map(|(k, (_, s))| (k, s)).collect();
    sprigs.sort_unstable_by_key(|q| q.0);
    let far = tubes::distances(&sprigs.iter().map(|q| q.0).collect::<Vec<_>>(), &|k| !t.free(k));
    let state = |k: Key, s: Sprig| {
        let own = || leaf(look, set, p, k, far.get(&k).copied().unwrap_or(7));
        let Some(&first) = kinds.first() else { return own() };
        let kind = if chance(k, seed ^ 0x5D6) < look.light as f64 { kinds.get(1).copied().unwrap_or(first) } else { first };
        let fill = |state: &str, out: (i8, i8), form: u8, high: bool| {
            let state = state.replace("{facing}", facing_name(out.0, out.1)).replace("{toggle}", &form.to_string()).replace("{type}", if high { "top" } else { "bottom" });
            Some(state).filter(|s| !s.is_empty())
        };
        match s {
            Sprig::Tuft => own(),
            Sprig::Dark => Some(first.core.clone()),
            Sprig::Spike => Some(first.top.clone()),
            Sprig::Pad(high) => kind.pad.as_ref().map_or_else(own, |pad| fill(pad, (0, 0), 0, high)),
            Sprig::Short(out, form) => fill(&kind.short, out, form, false),
            Sprig::Long(out, form, high) => fill(&kind.long, out, form, high),
            Sprig::Dry(out, form) => fill(&first.dead, out, form, false),
            Sprig::DryLong(out, form) => fill(&first.dead_long, out, form, false),
        }
    };
    sprigs.into_iter().filter_map(|(k, s)| Some((k, state(k, s)?))).collect()
}
