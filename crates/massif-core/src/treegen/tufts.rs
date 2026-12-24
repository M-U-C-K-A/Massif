//! The leaves of a smooth tree ([`habit`](super::habit)) over its wood laid
//! in a mod's own pieces ([`pieces`](super::pieces)). The mod's leaves are
//! tufts two blocks wide: as a builder of the mod sets them, they stand
//! apart, none against another's face, over the outside of each mass first.
//! A pine's needles fill flat pads instead, a willow's hang in strands, and
//! a conifer's boughs are long sprays at their ends with flat pads and
//! tufts nearer the trunk.

use super::habit::{GOLD, Mass, Stem};
use super::pieces::{Kind, Section, Tree, Wood};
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
    /// The lowest level they are at: one walks under a crown that does not
    /// hang to the ground.
    low: i32,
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
        self.crowd(k, 0)
    }
    /// The same where it stands against `most` others.
    fn crowd(&mut self, k: Key, most: usize) -> bool {
        let room = k.2 >= self.low && self.free(k) && self.faces(k) <= most;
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
    if t.plan.bare {
        return Vec::new();
    }
    let (plan, kd) = (t.plan, &t.plan.habit);
    let (h, seed) = (plan.height, plan.seed);
    let pads = t.kit.tubes.needles.iter().find(|n| n.leaves == look.leaves);
    let low = ((kd.clear(h) - if kd.strand > 0.0 { 1.4 } else { 0.5 }).ceil() as i32).max(1);
    let mut tufts = Tufts { tree: t, got: HashSet::new(), low };
    // One over the end of each stem.
    let over = |s: &[Section]| s.last().map(|e| (e.over().0, e.over().1, s.len() as i32));
    tufts.got.extend(t.stems.iter().filter_map(|s| over(s)).filter(|&k| k.2 >= low && t.free(k)));
    for (i, m) in plan.masses.iter().enumerate() {
        let hollow = HOLLOW * cl((m.wide - 1.2) / 0.8, 0.0, 1.0);
        let uneven = if m.crest { 0.0 } else { 1.7 * cl(m.wide - 0.6, 0.0, 1.0) };
        // Where its leaves may be, the outside and the top of it first.
        let mut spots: Vec<(f64, Key)> = Vec::new();
        for (x, y) in m.columns() {
            let up = plan.ruffle(i, x, y, uneven);
            for k in m.levels().map(|z| (x, y, z)).filter(|&k| k.2 >= low && t.free(k)) {
                let v = middle(k);
                let e = m.depth(kd, [v[0], v[1], v[2] - up], -0.12) + plan.grain(k) + plan.bulge(i, k);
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
        // (Those of a column stand close.)
        let most = if kd.column() { 2 } else { 0 };
        for &(_, k) in &spots {
            tufts.crowd(k, most);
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
    // The tip of a column is no mast: leaves stand there one on the other in
    // the wood's place, as far down as few stand beside it.
    for s in t.stems.iter().filter(|_| kd.column()) {
        let n = s.len() as i32;
        for z in (low.max(n - 1 - n / 3) + 1..n).rev() {
            let q = &s[z as usize];
            let k = (q.at.0, q.at.1, z);
            if q.four() || around(k, 1).filter(|c| c.2 == z && tufts.got.contains(c)).count() >= 3 {
                break;
            }
            tufts.got.insert(k);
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
    let from = |st: &Stem, tall: f64, small: f64| (((kd.bole + if h > 14.0 { tall } else { small }) * st.height) as i32).max(low);
    let most = lerp(0.95, 0.3, cl((h - 12.0) / 9.0, 0.0, 1.0));
    for (i, (st, s)) in plan.stems.iter().zip(&t.stems).enumerate() {
        for z in (from(st, 0.12, 0.04)..s.len() as i32).rev() {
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
        for z in (from(st, 0.1, 0.02)..s.len() as i32).rev() {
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
    // Strands under the lowest leaves. Those of a weeping crown hang side by
    // side, a curtain, but none goes down in front of leaves.
    if kd.weep > 0.0 {
        let curtain = kd.strand > 0.0;
        let own = if curtain { tufts.got.clone() } else { HashSet::new() };
        let mut all: Vec<Key> = tufts.got.iter().copied().collect();
        all.sort_unstable();
        for k in all {
            if !tufts.free(step(k, (0, 0, -1))) {
                continue;
            }
            for j in 1..=plan.strand(k, 0.4) {
                let c = (k.0, k.1, k.2 - j);
                let beside = |got: &HashSet<Key>, up: i32| FACES[..4].iter().any(|&d| got.contains(&step(c, (d.0, d.1, up))));
                if !tufts.free(c) || (c.2 as f64) < plan.lowest() || if curtain { j > 1 && beside(&own, 1) } else { beside(&tufts.got, 0) } {
                    break;
                }
                tufts.got.insert(c);
            }
        }
    }
    dress(&mut tufts);
    hide(&mut tufts);
    neck(&mut tufts);
    taper(&mut tufts);
    cover(&mut tufts);
    tufts.hold();
    // What each is laid in.
    let got = &tufts.got;
    let mut leaves: Vec<Key> = got.iter().copied().collect();
    leaves.sort_unstable();
    let far = tubes::distances(&leaves, &|k| !t.free(k) && !got.contains(&k));
    let top = leaves.iter().map(|k| k.2).max().unwrap_or(0);
    let strands = t.kit.tubes.strands.iter().find(|s| s.leaves == look.leaves);
    let state = |k: Key| {
        let has = |d: i32| got.contains(&(k.0, k.1, k.2 + d));
        if let Some(pads) = pads
            && let Some(state) = pad(&tufts, pads, k, top)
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
        let e = cell(l.end);
        if c.2 >= tufts.low && tufts.free(c) {
            tufts.got.insert(c);
        } else if !around(e, 1).any(|k| tufts.got.contains(&k) && dist(middle(k), l.end) <= 0.95) {
            // (Its own wood fills that block: over the nearest free one, but
            // none that makes the crown's top flatter.)
            let top = tufts.got.iter().map(|k| k.2).max().unwrap_or(0);
            let on = add(l.end, mul(l.way, 0.5));
            let mut spots: Vec<(f64, Key)> = around(e, 1).filter(|k| k.2 >= tufts.low).map(|k| (dist(middle(k), on), k)).filter(|s| s.0 <= 1.2).collect();
            in_order(&mut spots);
            if let Some(&(_, c)) = spots.iter().find(|&&(_, c)| tufts.free(c) && tufts.faces(c) <= if c.2 < top { 2 } else { 0 }) {
                tufts.got.insert(c);
            }
        }
        let mut n = around(e, 2).filter(|k| tufts.got.contains(k) && dist(middle(*k), l.end) < 1.7).count();
        if n >= 3 {
            continue;
        }
        let mut spots: Vec<(f64, Key)> = around(e, 1).filter(|k| k.2 >= tufts.low).map(|k| (dist(middle(k), l.end) + 0.6 * chance(k, seed ^ 0x3C1), k)).collect();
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

/// The sprays of twigs, each with where its fans stand.
fn twigs(t: &Tree) -> Vec<(Key, Vec<P3>)> {
    let fans = |k: Key, w: &Wood| t.kit.fans.get(w.block.as_str()).map(|f| f.iter().map(|&e| of(k, e)).collect());
    let mut tips: Vec<(Key, Vec<P3>)> = t.put.iter().filter(|(_, w)| w.kind == Kind::Tip).filter_map(|(&k, w)| Some((k, fans(k, w)?))).collect();
    tips.sort_unstable_by_key(|q| q.0);
    tips
}

/// Whether a fan of twigs shows: no tuft stands right over it, nor two
/// beside it.
fn shows(fan: P3, leaf: impl Fn(Key) -> bool) -> bool {
    let near: Vec<f64> = around(cell(fan), 1).filter(|&c| leaf(c)).map(|c| dist(middle(c), fan)).collect();
    near.iter().all(|&d| d > 0.8) && near.iter().filter(|&&d| d < 1.25).count() < 2
}

/// Leaves over the fans of each spray of twigs that are within the crown.
fn hide(tufts: &mut Tufts) {
    let t = tufts.tree;
    for fan in twigs(t).into_iter().flat_map(|q| q.1) {
        let c = cell(fan);
        if shows(fan, |c| tufts.got.contains(&c)) && c.2 >= tufts.low && tufts.free(c) && tufts.faces(c) <= 2 && t.plan.depth(middle(c), 0.35) <= 1.0 {
            tufts.got.insert(c);
        }
    }
}

/// A crown widens from its top down: no neck of bare wood between that and
/// the rest. (A pine's is a bunch on its bare stem.)
fn neck(tufts: &mut Tufts) {
    let (plan, kd) = (tufts.tree.plan, &tufts.tree.plan.habit);
    if plan.height <= 6.5 || kd.column() || kd.strand > 0.0 || kd.stem > 0.0 && kd.stem <= 1.5 {
        return;
    }
    let side = |[x, y]: [f64; 2], k: Key| flat(k.0 as f64 + 0.5 - x, k.1 as f64 + 0.5 - y);
    for m in plan.masses.iter().filter(|m| m.top == 1) {
        let st = &plan.stems[m.stem];
        let top = tufts.got.iter().filter(|&&k| by(side([m.at[0], m.at[1]], k), m.wide + 1.5).is_le()).map(|k| k.2).max().unwrap_or(0);
        let low = tufts.low.max((kd.bole * st.height) as i32).max(top - 7);
        for (z, want) in (low + 1..top).rev().zip([1, 2, 3, 3, 3, 3]) {
            let [x, y] = st.at(z as f64 + 0.5);
            let mut on: Vec<Key> = tufts.got.iter().copied().filter(|&k| k.2 == z && by(side([x, y], k), 2.6).is_le()).collect();
            if on.len() > 3 {
                break;
            }
            let c = cell([x, y, z as f64]);
            let round: Vec<Key> = around(c, 1).filter(|&k| k.2 == z && k != c).collect();
            for most in 0..=1 {
                while on.len() < want {
                    // (Away from the others of its level.)
                    let apart = |k: Key| on.iter().map(|o| flat((k.0 - o.0) as f64, (k.1 - o.1) as f64)).fold(3.0, f64::min);
                    let mut free: Vec<(f64, Key)> = round.iter().filter(|&&k| tufts.free(k) && tufts.faces(k) <= most).map(|&k| (0.5 * chance(k, plan.seed ^ 0x3D5) - apart(k), k)).collect();
                    in_order(&mut free);
                    let Some(&(_, k)) = free.first() else { break };
                    tufts.got.insert(k);
                    on.push(k);
                }
            }
        }
    }
}

/// The tip of a crown that ends in one is no lump on a neck: neither of its
/// two highest levels has more tufts than the one under it. Of a clump each
/// stem's tip keeps to its own tufts, and none goes that a log would be bare
/// without.
fn taper(tufts: &mut Tufts) {
    let tree = tufts.tree;
    let tips: Vec<&Mass> = tree.plan.masses.iter().filter(|m| m.tip).collect();
    let side = |m: &Mass, k: Key| flat(k.0 as f64 + 0.5 - m.at[0], k.1 as f64 + 0.5 - m.at[1]);
    // The nine blocks one level over (`up` 1) or under `k`, and those two away.
    let nine = |k: Key, up: i32| (0..18).map(move |i| step(k, (i % 3 - 1, i / 3 % 3 - 1, up * (i / 9 + 1))));
    for &m in &tips {
        let own = |k: Key| side(m, k) <= m.wide + 1.5 && tips.iter().all(|o| by(side(o, k), side(m, k)).is_ge());
        let mut near: Vec<(f64, Key)> = tufts.got.iter().filter(|&&k| own(k)).map(|&k| (side(m, k), k)).collect();
        in_order(&mut near);
        let top = near.iter().map(|s| s.1.2).max().unwrap_or(0);
        for z in [top - 1, top] {
            let under = near.iter().filter(|s| s.1.2 == z - 1 && tufts.got.contains(&s.1)).count().max(1);
            let mut left = near.iter().filter(|s| s.1.2 == z).count();
            // (The farthest first; where one covers a log, a nearer one goes
            // in its place.)
            for &(_, k) in near.iter().rev().filter(|s| s.1.2 == z) {
                if left <= under {
                    break;
                }
                tufts.got.remove(&k);
                let covered = |c: Key| nine(c, 1).any(|o| tufts.got.contains(&o) || tree.put.contains_key(&o));
                if nine(k, -1).any(|c| tree.put.get(&c).is_some_and(|w| w.block.contains("_log")) && !covered(c)) {
                    tufts.got.insert(k);
                } else {
                    left -= 1;
                }
            }
        }
    }
}

/// No limb lies bare on the leaves that it comes out of: a tuft stands on it
/// where nothing else is over it.
fn cover(tufts: &mut Tufts) {
    let t = tufts.tree;
    let gone: HashSet<Key> = unhidden(t, &tufts.got).into_iter().collect();
    let kept: Vec<(&Key, &Wood)> = t.put.iter().filter(|(k, _)| !gone.contains(k)).collect();
    let mut high: HashMap<(i32, i32), i32> = HashMap::new();
    for k in tufts.got.iter().chain(kept.iter().map(|q| q.0)) {
        let top = high.entry((k.0, k.1)).or_insert(k.2);
        *top = k.2.max(*top);
    }
    let most = tufts.got.iter().map(|k| k.2).max().unwrap_or(0);
    let mut limbs: Vec<Key> = kept.iter().filter(|(_, w)| matches!(w.kind, Kind::Limb | Kind::Tip)).map(|q| *q.0).collect();
    limbs.sort_unstable();
    for k in limbs {
        let over = step(k, FACES[4]);
        // The nine blocks round it at each of two levels, the lower one
        // `from` over it.
        let leaves = |from: i32| (0..18).any(|i| tufts.got.contains(&step(k, (i % 3 - 1, i / 3 % 3 - 1, from + i / 9))));
        if high[&(k.0, k.1)] == k.2 && over.2 >= tufts.low && over.2 <= most && !leaves(1) && leaves(-1) {
            tufts.got.insert(over);
            high.insert((k.0, k.1), over.2);
        }
    }
}

/// The sprays of twigs that would stick out bare: there was no room for
/// leaves over a fan of theirs.
pub(super) fn bare_twigs(t: &Tree, leaves: &[(Key, String)]) -> Vec<Key> {
    unhidden(t, &leaves.iter().map(|q| q.0).collect())
}

/// The same, by where the leaves stand.
fn unhidden(t: &Tree, got: &HashSet<Key>) -> Vec<Key> {
    twigs(t).into_iter().filter(|(_, fans)| fans.iter().any(|&e| shows(e, |c| got.contains(&c)))).map(|q| q.0).collect()
}

/// A block of a pine's pad: shoots that stand up on its top, fringes at its
/// rim that face out from the middle of the pad, a thicker clump here and
/// there within. None for the plain needles in between. The tree's highest
/// are at the level `top`.
fn pad(tufts: &Tufts, needles: &Needles, k: Key, top: i32) -> Option<String> {
    let q = chance(k, tufts.tree.plan.seed ^ 0x611);
    let one = |of: &[String], q: f64| of.get(q as usize % of.len().max(1)).cloned();
    if tufts.free(step(k, FACES[4])) && (q < 0.62 || k.2 == top) {
        // (Under open sky a pointed one, the first: the others are cut level
        // at their tops.)
        let under = around(k, 1).any(|c| c.2 > k.2 && tufts.got.contains(&c));
        return one(&needles.top, if under { q * 50.0 } else { 0.0 });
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

/// The sprays of a conifer's leaves, of one kind or two mixed. (Leaves
/// without any are laid as they are.)
fn plates<'a>(t: &Tree<'a>, look: &Look) -> Vec<&'a Plates> {
    let names = if look.sprays.is_empty() { std::slice::from_ref(&look.leaves) } else { &look.sprays };
    names.iter().filter_map(|l| t.kit.tubes.plates.iter().find(|q| q.leaves == *l)).collect()
}

/// A spray's block, the way it faces, in the form asked for, high in its
/// block or low. None where the set has none.
fn spray(state: &str, out: (i8, i8), form: u8, high: bool) -> Option<String> {
    let state = state.replace("{facing}", facing_name(out.0, out.1)).replace("{toggle}", &form.to_string()).replace("{type}", if high { "top" } else { "bottom" });
    Some(state).filter(|s| !s.is_empty())
}

/// The dry twigs a dead conifer keeps, on the faces of its trunk.
pub(super) fn dry(t: &Tree, look: &Look) -> Vec<(Key, String)> {
    let (Some(&kind), Some(s)) = (plates(t, look).first(), t.stems.first()) else { return Vec::new() };
    let mut out: HashMap<Key, String> = HashMap::new();
    for b in &t.plan.boughs {
        let Some(at) = s.get(b.at[2].max(0.0) as usize) else { continue };
        let ((x, y), way) = (at.mid(), facing(b.way.cos(), b.way.sin()));
        let k = (x + way.0 as i32, y + way.1 as i32, b.at[2] as i32);
        let (state, forms) = if b.length > 1.1 { (&kind.dead_long, 3.0) } else { (&kind.dead, 4.0) };
        if k.2 >= 1 && t.free(k) && let Some(state) = spray(state, way, 1 + (b.chance * forms) as u8, false) {
            out.insert(k, state);
        }
    }
    out.into_iter().collect()
}

/// The boughs of a conifer, whose trunk is laid.
pub(super) fn boughs(t: &Tree, look: &Look, set: &Resolved, p: &TreeParams) -> Vec<(Key, String)> {
    let (plan, kd) = (t.plan, &t.plan.habit);
    let (h, seed) = (plan.height, plan.seed);
    let Some(s) = t.stems.first().filter(|s| !s.is_empty()) else { return Vec::new() };
    let mut claims = Claims { tree: t, got: HashMap::new() };
    // The block the trunk is in at the level `z`, its end over that.
    let trunk = |z: usize| {
        let [x, y] = s[z.min(s.len() - 1)].low;
        (x.floor() as i32, y.floor() as i32)
    };
    // (A young one is a cone like any other.)
    let snug = if kd.close < 1.0 { cl((h - 11.0) / 5.0, 0.0, 1.0) } else { 0.0 };
    let close = lerp(1.0, kd.close, snug);
    // The tip: a spike over needles alone, shorter on a small tree.
    let end = s.len() as i32;
    let top = end.max((h - lerp(1.7, 2.4, cl((h - 4.0) / 8.0, 0.0, 1.0))).round_ties_even() as i32);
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
            let k = (x + dx as i32, y + dy as i32, z.floor() as i32);
            // (Those of a close spire are bushy here and there, fewer of them
            // towards its tip: its trunk would show through.)
            if chance(k, seed ^ 0x5D8) < 0.4 * snug * cl(2.3 - 2.7 * k.2 as f64 / h, 0.0, 1.0) {
                claims.ask(k, 5.0, Sprig::Tuft);
            } else {
                claims.spray(k, [dx as f64, dy as f64], 5.0, b.length < 1.2, b.chance);
            }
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
    let (tall, wide) = (h - low, kd.reach(h));
    // (On a small one from the ground up, its tufts low down only: a cone.)
    let (small, grown) = (h < 15.0, cl((h - 8.0) / 6.0, 0.0, 1.0));
    let thick = lerp(1.15, 0.75, grown);
    let body = if small { thick - 0.05 } else { 1.25 };
    for z in ((low + tall * if h > 15.0 { 0.45 } else { 0.3 * grown }) as i32).max(1)..top {
        let r = wide * (1.0 - cl((z as f64 + 0.5 - low) / tall, 0.0, 1.0)).powf(kd.full);
        // (Tufts come little by little as it widens, fewer still round the
        // trunk's end, where the tip goes on one block wide: all round at one
        // level they are a shoulder, and a small tree is a post.)
        let last = cl((end - z) as f64 / 4.0, 0.2, 1.0);
        let some = lerp(1.0, cl((r - 1.25 * close) / 0.9 + 0.15, 0.0, 1.0), snug);
        let few = cl((r - thick) / 0.9 + 0.2, 0.0, 1.0);
        let share = if small { few } else { some * if snug > 0.5 { last } else { 1.0 } };
        let (x, y) = trunk(z as usize);
        let mut have = sides.iter().filter(|d| claims.got.contains_key(&(x + d.0, y + d.1, z))).count();
        for (i, (dx, dy)) in sides.into_iter().enumerate() {
            let k = (x + dx, y + dy, z);
            let q = chance((dx + 3, dy + 5, z), seed ^ 0x5D5);
            if small && r > thick && q < 0.45 * few {
                claims.ask(k, 6.0, Sprig::Tuft);
            } else if claims.got.contains_key(&k) {
                continue;
            } else if r > body * close && ((z + i as i32) % 2 == 0 || snug > 0.5) && q < 0.75 * share {
                // (A tuft gives the top its body, the sprays its edge.)
                claims.ask(k, 1.6, Sprig::Tuft);
            } else if have < 3 || q < 0.35 {
                claims.spray(k, [dx as f64, dy as f64], 1.5, r < 1.0 || q < 0.4, (q * 3.0).fract());
            } else {
                continue;
            }
            have += 1;
        }
        // (Needles that close round a trunk of several blocks lie on every
        // face of it.)
        if snug > 0.5 && sides.iter().any(|d| !t.free((x + d.0, y + d.1, z))) {
            for c in (-2..=2).flat_map(|a| (-2..=2).map(move |b| (x + a, y + b, z))).filter(|&c| !t.free(c)) {
                for (dx, dy) in sides {
                    let k = step(c, (dx, dy, 0));
                    if !t.free(k) || claims.got.contains_key(&k) {
                        continue;
                    }
                    let q = chance(k, seed ^ 0x5D7);
                    if r > 1.25 * close && q < 0.6 * some * last {
                        claims.ask(k, 1.6, if q < 0.4 * some * last { Sprig::Tuft } else { Sprig::Dark });
                    } else if q < 0.9 {
                        claims.spray(k, [dx as f64, dy as f64], 1.5, r < 1.3 || last < 1.0 || q < 0.6, (q * 3.0).fract());
                    }
                }
            }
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
    let kinds = plates(t, look);
    let mut sprigs: Vec<(Key, Sprig)> = claims.got.into_iter().map(|(k, (_, s))| (k, s)).collect();
    sprigs.sort_unstable_by_key(|q| q.0);
    let far = tubes::distances(&sprigs.iter().map(|q| q.0).collect::<Vec<_>>(), &|k| !t.free(k));
    let state = |k: Key, s: Sprig| {
        let own = || leaf(look, set, p, k, far.get(&k).copied().unwrap_or(7));
        let Some(&first) = kinds.first() else { return own() };
        let kind = if chance(k, seed ^ 0x5D6) < look.light as f64 { kinds.get(1).copied().unwrap_or(first) } else { first };
        match s {
            Sprig::Tuft => own(),
            Sprig::Dark => Some(first.core.clone()),
            Sprig::Spike => Some(first.top.clone()),
            Sprig::Pad(high) => kind.pad.as_ref().map_or_else(own, |pad| spray(pad, (0, 0), 0, high)),
            Sprig::Short(out, form) => spray(&kind.short, out, form, false),
            Sprig::Long(out, form, high) => spray(&kind.long, out, form, high),
            Sprig::Dry(out, form) => spray(&first.dead, out, form, false),
            Sprig::DryLong(out, form) => spray(&first.dead_long, out, form, false),
        }
    };
    sprigs.into_iter().filter_map(|(k, s)| Some((k, state(k, s)?))).collect()
}
