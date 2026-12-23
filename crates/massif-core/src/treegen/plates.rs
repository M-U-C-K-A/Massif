//! A spruce or a larch laid in a mod's sprays of needles ([`Plates`]), as a
//! builder of the mod lays one by hand: a trunk as thin as theirs, one
//! pillar (four quarter logs round a corner on a tall one), and round it,
//! block after block up the tree, a spray in each block beside it facing
//! out, short near the top, long lower down, the longest carried out on a
//! piece of branch; needles on the trunk between the sprays, a spike over
//! the top and bare dead twigs under the crown. The tiers, their reach and
//! the gaps between them come from the species' settings (height, where
//! the crown starts, its width, how many limbs, how they droop, how full)
//! and the seed, so no two trees are the same.

use super::tubes::{self, Kind, Key, Put};
use super::*;
use crate::blockset::{Plates, Resolved, Tubes};
use std::f32::consts::TAU;

/// The four ways a spray faces, as the game names them, and their step
/// (x east, y south).
const FACINGS: [(&str, i32, i32); 4] = [("north", 0, -1), ("east", 1, 0), ("south", 0, 1), ("west", -1, 0)];

pub(super) fn facing(dx: i32, dy: i32) -> &'static str {
    FACINGS.iter().find(|f| f.1 == dx && f.2 == dy).map_or("north", |f| f.0)
}

/// Lay a tree of `p` in the sprays `kit` and the pieces `t` of `set`.
pub(super) fn lay(p: &TreeParams, set: &Resolved, t: &Tubes, kit: &Plates, name: &str) -> ObjectDef {
    let rings = kit.rings;
    let mut rng = Rng(p.seed ^ 0x9A7E_5EED);
    let h = (p.height * (0.92 + 0.16 * rng.f())).max(3.0);
    // The highest block of the trunk: the spike over it reaches up two
    // more.
    let zt = ((h - 1.6).round() as i32).max(2);
    // Where the crown starts: higher on a big tree, which has shed its
    // lowest limbs in the shade (a spruce more than a larch).
    let start = p.start.clamp(0.0, 0.8) + if rings { 0.002 } else { 0.008 } * (h - 8.0).max(0.0);
    // A young tree of nine to thirteen blocks or so is a full cone from
    // near its foot (`cone`), as the mod's builders draw one.
    let cone = h >= 9.0 && h < 13.0 + 3.0 * hash3(0, 0, 0, p.seed ^ 0xC04E);
    let start = if cone { 0.18 } else { start.min(0.45) };
    let zb = ((start * h).round() as i32).clamp(1, (zt - 1).max(1));
    // The trunk: as thin as a hand-built one, a pillar a quarter of a block
    // wide on a tree 7 high, half a block on one 25 high, its axis wandering
    // a little, from the middle of its block to a corner and back.
    let thick = (0.05 + 0.0085 * h) * if p.trunk >= 2.0 { 1.25 } else { 1.0 };
    let amp = (0.12 + p.crook * 0.8 + 0.006 * h).min(0.45);
    let (f1, f2) = (rng.f() * TAU, rng.f() * TAU);
    let drift = |z: f32| -> [f32; 2] {
        let s = (z / h).clamp(0.0, 1.0).sqrt();
        [0.5 + amp * s * (z * 0.19 + f1).sin(), 0.5 + amp * s * (z * 0.23 + f2).sin()]
    };
    let mut samples: Vec<(V, f32)> = Vec::new();
    let mut z = 0.0f32;
    while z <= zt as f32 + 2.2 {
        let [x, y] = drift(z);
        samples.push(([x, y, z], (thick * (1.0 - 0.75 * z / h)).max(0.05)));
        z += 0.2;
    }
    let mut put: HashMap<Key, Put> = HashMap::new();
    tubes::trunk(&samples, thick, h, false, p, t, &mut put);
    // Now and then an old tree's foot: four quarter logs round a corner of
    // its block, then two, then one, before its pillar stands alone.
    if !t.quarters.is_empty() && h >= 17.0 && rng.f() < ((h - 16.0) / 10.0).min(0.7) {
        let top = ((0.12 + 0.08 * rng.f()) * h).round() as i32;
        foot(&mut put, t, p, top, [0.3, 0.2, 0.25], &mut rng);
    }
    // Where the trunk stands at each height: the middle of its blocks and
    // how far they reach from it (half a block, or a block for four
    // quarter logs).
    let mut at: HashMap<i32, ([f32; 2], f32)> = HashMap::new();
    for z in 0..=zt + 1 {
        let cells: Vec<Key> = put.iter().filter(|(k, q)| k.2 == z && q.kind == Kind::Trunk).map(|(k, _)| *k).collect();
        let here = if cells.is_empty() {
            let [x, y] = drift(z as f32);
            ([x.floor() + 0.5, y.floor() + 0.5], 0.5)
        } else {
            let n = cells.len() as f32;
            ([cells.iter().map(|k| k.0 as f32 + 0.5).sum::<f32>() / n, cells.iter().map(|k| k.1 as f32 + 0.5).sum::<f32>() / n], if cells.len() >= 4 { 1.0 } else { 0.5 })
        };
        at.insert(z, here);
    }
    let mut more: HashMap<Key, String> = HashMap::new();
    let free = |k: Key, put: &HashMap<Key, Put>, more: &HashMap<Key, String>| !put.contains_key(&k) && !more.contains_key(&k);
    // A spruce's crown: its widest reach, near its foot, and how it narrows
    // up the tree, slowly and then to a point.
    let rmax = (p.length.clamp(0.05, 0.6) * h + 0.5).max(1.0);
    let span = (zt - zb).max(1) as f32;
    let profile = |z: i32| -> f32 {
        let u = ((z - zb) as f32 / span).clamp(0.0, 1.0);
        rmax * (1.0 - u).powf(0.85) * (0.9 + 0.1 * (u / 0.1).min(1.0))
    };
    let density = (p.branches as f32 / 24.0).clamp(0.4, 1.6);
    let full = p.leaf_density.clamp(0.3, 1.0);
    let mut azimuth = rng.f() * TAU;
    if cone {
        young(&mut Crown { put: &mut put, more: &mut more, kit, t }, &at, (zb, zt), h, p, &mut rng);
    } else if rings {
        larch(&mut Crown { put: &mut put, more: &mut more, kit, t }, &at, (zb, zt), h, p, &mut rng);
    }
    for z in (zb..=zt).filter(|_| !rings && !cone) {
        let (c, half) = at[&z];
        let u = ((z - zb) as f32 / span).clamp(0.0, 1.0);
        // A spruce has sprays at every height, more on a taller tree and
        // where its crown is wide, their reach rising and falling up the
        // trunk in tiers that are never as even as a comb.
        let reach = profile(z) * (0.75 + 0.5 * vnoise(0.0, 0.0, z as f32 * 0.45, p.seed ^ 0x71E4));
        let bottom = |rng: &mut Rng| rng.f() < 0.3 + 0.35 * (1.0 - u) + 0.25 * p.gravity.clamp(0.0, 1.0);
        let n = ((1.2 + h / 8.0 + 1.4 * (rng.f() - 0.5)) * density * (0.65 + 0.2 * profile(z))).round().clamp(2.0, 9.0) as usize;
        for _ in 0..n {
            azimuth += 2.39996 + rng.s() * 0.35;
            if rng.f() > full {
                continue;
            }
            // (Its side uneven: longer limbs on one side here, shorter on
            // another there.)
            let patch = vnoise(azimuth.cos() * 1.6 + 7.0, azimuth.sin() * 1.6, z as f32 * 0.35, p.seed ^ 0x9A71);
            let r = reach * (0.35 + 1.0 * patch) * (0.6 + 0.6 * rng.f());
            let b = bottom(&mut rng);
            spray(&mut put, &mut more, kit, t, &free, (c, half, z), azimuth, r, b, &mut rng);
        }
    }
    // Needles on the trunk between the sprays, more of them up the tree.
    let mut bare = 0;
    for z in zb + 1..=zt {
        let (c, _) = at[&z];
        let k = (c[0].floor() as i32, c[1].floor() as i32, z);
        let u = (z - zb) as f32 / span;
        match put.get(&k) {
            Some(q) if q.kind == Kind::Trunk && q.block.contains("_pillar") => {
                if bare < 2 && rng.f() < ((u - 0.25) * 1.5).clamp(0.05, 0.8) {
                    put.remove(&k);
                    more.insert(k, kit.core.clone());
                    bare += 1;
                } else {
                    bare = 0;
                }
            }
            Some(_) => bare = 0,
            None => {
                more.entry(k).or_insert_with(|| kit.core.clone());
            }
        }
    }
    // Over the top, the spike, and short sprays round it.
    let (c, _) = at[&zt];
    let tip = (c[0].floor() as i32, c[1].floor() as i32);
    more.insert((tip.0, tip.1, zt + 1), kit.top.clone());
    for &(f, dx, dy) in &FACINGS {
        let k = (tip.0 + dx, tip.1 + dy, zt);
        if rng.f() < 0.7 && free(k, &put, &more) {
            more.insert(k, fill(&kit.short, f, 1 + (rng.f() * 2.0) as u8, "bottom"));
        }
    }
    // Dead twigs on the bare trunk under the crown, and now and then among
    // the sprays.
    for z in 1..zt - 1 {
        let chance = if z < zb { 0.5 } else if cone { 0.04 } else if rings { 0.06 } else { 0.35 };
        if rng.f() > chance {
            continue;
        }
        let (c, half) = at[&z];
        let (f, dx, dy) = FACINGS[(rng.f() * 4.0) as usize % 4];
        let k = ((c[0] + dx as f32 * (half + 0.5)).floor() as i32, (c[1] + dy as f32 * (half + 0.5) + if half > 0.6 { rng.s() * 0.5 } else { 0.0 }).floor() as i32, z);
        if free(k, &put, &more) {
            let s = if rng.f() < 0.35 { fill(&kit.dead_long, f, 1 + (rng.f() * 3.0) as u8, "") } else { fill(&kit.dead, f, 1 + (rng.f() * 4.0) as u8, "") };
            more.insert(k, s);
        }
    }
    let mut more: Vec<(Key, String)> = more.into_iter().collect();
    more.sort_unstable();
    tubes::write(&put, &[], more, p, set, name)
}

/// An old tree's foot under the trunk laid in `put`: four quarter logs
/// round a corner of its block up to `top`, as wide as `widths[0]` at the
/// ground and `widths[1]` at `top`, then two, then one (`widths[2]` wide),
/// before its column stands alone.
pub(super) fn foot(put: &mut HashMap<Key, Put>, t: &Tubes, p: &TreeParams, top: i32, widths: [f32; 3], rng: &mut Rng) {
    let Some(&(tx, ty, _)) = put.iter().filter(|(k, q)| q.kind == Kind::Trunk && k.2 == top + 2).map(|(k, _)| k).min() else { return };
    let (vx, vy) = (tx + (rng.f() < 0.5) as i32, ty + (rng.f() < 0.5) as i32);
    let beside = if rng.f() < 0.5 { (2 * vx - 1 - tx, ty) } else { (tx, 2 * vy - 1 - ty) };
    for z in 0..top + 2 {
        put.retain(|k, q| !(k.2 == z && q.kind == Kind::Trunk));
        if z < top {
            tubes::quarters((vx, vy), z, widths[0] + (widths[1] - widths[0]) * z as f32 / top.max(1) as f32, None, p, t, put);
            continue;
        }
        for (x, y) in if z == top { vec![(tx, ty), beside] } else { vec![(tx, ty)] } {
            let corner = [if x < vx { 1 } else { -1 }, if y < vy { 1 } else { -1 }];
            let Some(q) = t.quarters.iter().filter(|q| q.corner == corner).min_by(|a, b| (a.half - widths[2]).abs().total_cmp(&(b.half - widths[2]).abs())) else { continue };
            let at = [vx as f32, vy as f32, z as f32];
            put.insert((x, y, z), Put { block: q.block.clone(), kind: Kind::Trunk, ends: [at, add(at, [0.0, 0.0, 1.0])], r: q.half });
        }
    }
}

/// What a crown is laid into: the blocks with a shape (`put`), the plain
/// ones (`more`), and the sprays and pieces of branch it is laid with.
struct Crown<'a> {
    put: &'a mut HashMap<Key, Put>,
    more: &'a mut HashMap<Key, String>,
    kit: &'a Plates,
    t: &'a Tubes,
}

impl Crown<'_> {
    fn free(&self, k: Key) -> bool {
        !self.put.contains_key(&k) && !self.more.contains_key(&k)
    }

    /// Whether a block of needles is in one of the 26 blocks round `k`.
    fn near_core(&self, k: Key) -> bool {
        (-1..=1).any(|dx| (-1..=1).any(|dy| (-1..=1).any(|dz| (dx, dy, dz) != (0, 0, 0) && self.more.get(&(k.0 + dx, k.1 + dy, k.2 + dz)).is_some_and(|b| *b == self.kit.core))))
    }

    /// A spray at `k`, held by the block `from` beside it and facing away
    /// from it; one held from a corner swings out of its block facing
    /// forward and to the left of it (a long one) or to the right (a short
    /// one), as the mod draws them.
    fn spray(&mut self, k: Key, from: Key, long: bool, bottom: bool, rng: &mut Rng) {
        if !self.free(k) {
            return;
        }
        let (sx, sy) = ((k.0 - from.0).signum(), (k.1 - from.1).signum());
        let corner = sx != 0 && sy != 0;
        let s = if long {
            let kind = if bottom { "bottom" } else { "top" };
            if corner { fill(&self.kit.long, facing((sx - sy) / 2, (sx + sy) / 2), 4, kind) } else { fill(&self.kit.long, facing(sx, sy), [1, 1, 1, 2, 2, 3][(rng.f() * 6.0) as usize % 6], kind) }
        } else if corner {
            fill(&self.kit.short, facing((sx + sy) / 2, (sy - sx) / 2), 3, "bottom")
        } else {
            fill(&self.kit.short, facing(sx, sy), [1, 1, 1, 1, 2, 2, 3][(rng.f() * 7.0) as usize % 7], "bottom")
        };
        self.more.insert(k, s);
    }

    /// A limb at height `z` from the trunk standing at `c` (`half` its
    /// blocks' reach from it), out along `azimuth` for `len` blocks: blocks
    /// of needles (a share `needles` of them; short sprays the others, and on
    /// a `wood` limb a bare piece of branch first), short sprays along their
    /// sides, and at its end a long spray, hanging (`hang` the chance) or
    /// raised, and now and then another hanging under it.
    #[allow(clippy::too_many_arguments)]
    fn limb(&mut self, (c, half, z): ([f32; 2], f32, i32), azimuth: f32, len: f32, wood: bool, needles: f32, hang: f32, rng: &mut Rng) {
        // (Out a block at a time along its longer step, so its blocks touch.)
        let (ca, sa) = (azimuth.cos(), azimuth.sin());
        let step = ca.abs().max(sa.abs());
        let cell = |d: f32| -> Key { ((c[0] + (half - 0.5 + d) * ca / step).floor() as i32, (c[1] + (half - 0.5 + d) * sa / step).floor() as i32, z) };
        let n = (len * step).round() as i32;
        let mut from = cell(0.0);
        if len < 0.8 || n < 1 {
            self.spray(cell(1.0), from, false, false, rng);
            return;
        }
        for d in 1..n {
            let k = cell(d as f32);
            if self.free(k) {
                let piece = (wood && d == 1).then(|| {
                    let way = [ca, sa];
                    self.t.tips.iter().filter(|q| !q.block.contains("down=true")).max_by(|a, b| {
                        let s = |q: &crate::blockset::Tip| (q.reach[0] * way[0] + q.reach[1] * way[1]) / q.reach[0].hypot(q.reach[1]).max(1e-3);
                        s(a).total_cmp(&s(b))
                    })
                });
                if let Some(Some(piece)) = piece {
                    let at = [k.0 as f32 + 0.5, k.1 as f32 + 0.5, z as f32 + 0.5];
                    self.put.insert(k, Put { block: piece.block.clone(), kind: Kind::Tip, ends: [at, add(at, [ca * 0.5, sa * 0.5, 0.0])], r: 0.1 });
                } else if d == 1 && rng.f() < needles && !self.near_core(k) {
                    // (Only by the trunk, as the builders lay them, and never
                    // touching another: further out, or in a knot, a block
                    // of needles shows through the sprays as a dark lump.)
                    self.more.insert(k, self.kit.core.clone());
                    // (Sprays out from it, but on the way the limb came and
                    // goes on, and a soft top: never a block of needles bare,
                    // its limb straight or slanting. Long ones, hanging or
                    // raised, as the builders lay them round needles, a
                    // short one now and then: short ones all round make a
                    // ball.)
                    let ahead = cell(d as f32 + 1.0);
                    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                        let side = (k.0 + dx, k.1 + dy, z);
                        if side != from && side != ahead && rng.f() < 0.75 {
                            let (long, bottom) = (rng.f() < 0.75, rng.f() < hang);
                            self.spray(side, k, long, bottom, rng);
                        }
                    }
                    if let Some(slab) = self.kit.slab.as_ref().filter(|_| rng.f() < 0.07)
                        && self.free((k.0, k.1, z + 1))
                    {
                        self.more.insert((k.0, k.1, z + 1), slab.clone());
                    }
                } else {
                    self.spray(k, from, false, false, rng);
                }
            }
            from = k;
        }
        let tip = cell(n as f32);
        let bottom = rng.f() < hang;
        self.spray(tip, from, true, bottom, rng);
        if n >= 3 && rng.f() < 0.3 {
            self.spray((tip.0, tip.1, z - 1), from, true, true, rng);
        }
    }
}

/// A larch's crown, as builders of the mod lay one: tiers of limbs a block
/// or two apart, each limb a few blocks of needles out from the trunk with
/// a long spray at its end, hanging or raised, and short ones along it; the
/// widest tiers at the foot of a young tree's crown, a quarter of the way up
/// a tall one's, which has a few tufts on bare branches under them, mostly
/// on one side; between the tiers and up the spire, sprays round the trunk.
fn larch(w: &mut Crown, at: &HashMap<i32, ([f32; 2], f32)>, (zb, zt): (i32, i32), h: f32, p: &TreeParams, rng: &mut Rng) {
    let span = (zt - zb).max(1) as f32;
    let wide = (p.length.clamp(0.05, 0.6) * (0.8 * h.min(20.0) + 0.5 * (h - 20.0).max(0.0)) + 0.5).max(0.9) * (1.0 + 0.1 * ((h - 15.0) / 5.0).clamp(0.0, 1.0));
    let uw = ((h - 10.0) / 80.0).clamp(0.0, 0.12);
    let reach = |u: f32| if u < uw { wide * (0.6 + 0.4 * u / uw) } else { wide * (1.0 - 0.72 * ((u - uw) / (1.0 - uw)).powf(1.1)) };
    // (Its crown fuller on one side.)
    let lean = rng.f() * TAU;
    // How many of a limb's blocks are needles, the rest short sprays: few on
    // a young tree, most on an old one.
    let needles = ((h - 15.0) / 20.0).clamp(0.12, 0.25);
    let full = p.leaf_density.clamp(0.3, 1.0);
    let density = (p.branches as f32 / 24.0).clamp(0.4, 1.6) * if h < 9.0 { 0.8 } else { 1.0 };
    let mut next = zb;
    for z in zb..=zt {
        let here = (at[&z].0, at[&z].1, z);
        let u = (z - zb) as f32 / span;
        let r = reach(u);
        let hang = 0.35 + 0.3 * (1.0 - u) + 0.2 * p.gravity.clamp(0.0, 1.0);
        if u < uw - 0.03 && h >= 15.0 {
            // Under the widest tiers, a tuft or two, now and then on a bare
            // branch.
            if rng.f() < 0.8 {
                let two = rng.f() < 0.3;
                for i in 0..1 + two as usize {
                    let a = lean + rng.s() * 1.2 + i as f32 * PI;
                    w.limb(here, a, r * (0.8 + 0.4 * rng.f()), rng.f() < 0.3, needles, hang, rng);
                }
            }
            continue;
        }
        if z >= next {
            // A tier: limbs all round, of uneven lengths, longer on one side.
            let n = if h >= 15.0 { (3.5 + 2.5 * rng.f() + (h - 15.0) / 5.0) * density } else { (4.0 + 3.0 * rng.f()) * density }.round().clamp(3.0, 10.0) as usize;
            let (a0, tier) = (rng.f() * TAU, 0.9 + 0.2 * rng.f());
            for i in 0..n {
                if rng.f() > full + 0.05 {
                    continue;
                }
                let a = a0 + TAU * i as f32 / n as f32 + rng.s() * 0.35;
                w.limb(here, a, r * (0.7 + 0.45 * rng.f()) * (1.0 + 0.15 * (a - lean).cos()) * tier, false, needles, hang, rng);
            }
            let gap = rng.f();
            next = z + if h >= 15.0 { if gap < 0.6 { 2 } else { 3 } } else if gap < 0.45 { 1 } else { 2 };
        } else {
            // Between them, sprays round the trunk, now and then needles.
            let n = (if h >= 15.0 { 1.5 + 2.0 * rng.f() } else { 2.5 + 2.5 * rng.f() } * density).round().clamp(1.0, 6.0) as usize;
            for _ in 0..n {
                let a = rng.f() * TAU;
                let roll = rng.f();
                if roll < 0.15 && h >= 12.0 {
                    // (A block of needles by the trunk, sprays round it.)
                    w.limb(here, a, 1.6, false, 1.0, hang, rng);
                } else {
                    w.limb(here, a, if roll < 0.4 { 0.6 } else { 1.0 }, false, needles, hang, rng);
                }
            }
        }
    }
}

/// A young tree's crown (spruce or larch alike, as the mod's builders draw
/// them): a full, smooth cone from near its foot, a dense skirt an eighth of
/// the way up, limbs all round at every height, blocks of needles by the
/// trunk low in it with sprays round them, long sprays out at the ends.
fn young(w: &mut Crown, at: &HashMap<i32, ([f32; 2], f32)>, (zb, zt): (i32, i32), h: f32, p: &TreeParams, rng: &mut Rng) {
    let span = (zt - zb).max(1) as f32;
    // (Its reach at its skirt, under a third of its height.)
    let rmax = (p.length.clamp(0.05, 0.6) * 1.4 * h + 0.6).clamp(1.0, 0.3 * h);
    let density = (p.branches as f32 / 24.0).clamp(0.4, 1.6);
    let full = p.leaf_density.clamp(0.3, 1.0);
    let mut az = rng.f() * TAU;
    for z in zb..=zt {
        let here = (at[&z].0, at[&z].1, z);
        let u = (z - zb) as f32 / span;
        // (A smooth cone: a full skirt just over the foot of the crown, its
        // limbs shortening fast above it to a spire, all much as long at a
        // height.)
        // (A spruce full up its middle as on the builders' young trees, its
        // spire thinning only near the top; a larch's cone slimmer.)
        let spruce = !w.kit.rings;
        let r = rmax * if u < 0.12 { 0.5 + 0.5 * u / 0.12 } else { (0.33 + 0.67 * (-(u - 0.12) / if spruce { 0.34 } else { 0.28 }).exp()) * (1.0 - 0.4 * ((u - 0.8) / 0.2).max(0.0)) };
        // (Denser in its skirt.)
        let skirt = if u > 0.05 && u < 0.3 { 1.3 } else if u < 0.75 && spruce { 1.2 } else { 1.0 };
        let hang = 0.35 + 0.3 * (1.0 - u) + 0.2 * p.gravity.clamp(0.0, 1.0);
        // (Fewer limbs a layer where they reach far: each carries more
        // sprays.)
        let n = ((3.0 + 2.0 * rng.f()) * skirt * density.sqrt() * (3.2 / rmax).clamp(0.6, 1.0)).round().clamp(2.0, 7.0) as usize;
        for _ in 0..n {
            az += 2.39996 + rng.s() * 0.4;
            if rng.f() > full + 0.05 {
                continue;
            }
            w.limb(here, az, r * (0.75 + 0.3 * rng.f()), false, if u < 0.65 { 0.3 } else { 0.08 }, hang, rng);
        }
    }
}

/// `t` with its facing, toggle and type filled in.
fn fill(t: &str, facing: &str, toggle: u8, kind: &str) -> String {
    t.replace("{facing}", facing).replace("{toggle}", &toggle.to_string()).replace("{type}", kind)
}

/// Whether a block is free, given the blocks laid so far.
type Free = dyn Fn(Key, &HashMap<Key, Put>, &HashMap<Key, String>) -> bool;

/// One limb at height `z` round the trunk standing at `c` (`half` its
/// blocks' reach from it), out along `azimuth`, reaching `r` blocks past
/// the trunk: a short spray beside the trunk, a long one, or a piece of
/// branch carrying a long spray (and a short one past it) out further.
#[allow(clippy::too_many_arguments)]
fn spray(put: &mut HashMap<Key, Put>, more: &mut HashMap<Key, String>, kit: &Plates, t: &Tubes, free: &Free, (c, half, z): ([f32; 2], f32, i32), azimuth: f32, r: f32, bottom: bool, rng: &mut Rng) {
    // Its way out: one of the eight round the trunk.
    let oct = ((azimuth / (PI / 4.0)).round() as i32).rem_euclid(8);
    let (dx, dy): (i32, i32) = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)][oct as usize];
    let diagonal = dx != 0 && dy != 0;
    // The block `k` blocks out (on a trunk of four quarter logs, beside
    // one of them).
    let side = if half > 0.6 && !diagonal { rng.s() * 0.5 } else { 0.0 };
    let cell = |k: f32| -> Key {
        let o = half + k - 0.5;
        ((c[0] + dx as f32 * o + dy.abs() as f32 * side).floor() as i32, (c[1] + dy as f32 * o + dx.abs() as f32 * side).floor() as i32, z)
    };
    let kind = if bottom { "bottom" } else { "top" };
    // A spray at a corner of the trunk swings out of the block facing
    // forward and to the left of it.
    let (f, toggle) = if diagonal { (facing((dx - dy) / 2, (dx + dy) / 2), 4) } else { (facing(dx, dy), [1, 1, 1, 2, 2, 3][(rng.f() * 6.0) as usize % 6]) };
    let card = if diagonal {
        // (A short spray at a corner faces the nearer side.)
        if (azimuth - oct as f32 * PI / 4.0).sin() >= 0.0 { facing(0, dy) } else { facing(dx, 0) }
    } else {
        f
    };
    if r < 0.75 {
        let k = if diagonal {
            let n = cell(1.0);
            if card == facing(0, dy) { (n.0 - dx, n.1, z) } else { (n.0, n.1 - dy, z) }
        } else {
            cell(1.0)
        };
        if free(k, put, more) {
            more.insert(k, fill(&kit.short, card, 1 + (rng.f() * 4.0) as u8, kind));
        }
        return;
    }
    // A long spray beside the trunk, and further out on a long limb more
    // of them, each from the end of the one before: now and then the first
    // a bare piece of branch carrying the rest.
    let k1 = cell(1.0);
    if !free(k1, put, more) {
        return;
    }
    let way = norm([dx as f32, dy as f32, 0.0]);
    let piece = (r >= 2.0 && rng.f() < 0.04).then(|| {
        t.tips.iter().filter(|q| !q.block.contains("down=true")).max_by(|a, b| {
            let s = |q: &crate::blockset::Tip| (q.reach[0] * way[0] + q.reach[1] * way[1]) / q.reach[0].hypot(q.reach[1]).max(1e-3);
            s(a).total_cmp(&s(b))
        })
    });
    if let Some(Some(piece)) = piece {
        let at = [k1.0 as f32 + 0.5, k1.1 as f32 + 0.5, z as f32 + 0.5];
        put.insert(k1, Put { block: piece.block.clone(), kind: Kind::Tip, ends: [at, add(at, [way[0] * 0.5, way[1] * 0.5, 0.0])], r: 0.1 });
    } else if r >= 1.6 && !diagonal && rng.f() < 0.45 {
        // (Or a short one beside the trunk holding the long one out.)
        more.insert(k1, fill(&kit.short, f, 1 + (rng.f() * 2.0) as u8, kind));
    } else {
        more.insert(k1, fill(&kit.long, f, toggle, kind));
    }
    if r >= 2.2 {
        let k2 = cell(2.0);
        if free(k2, put, more) {
            more.insert(k2, fill(&kit.long, f, if diagonal { 4 } else { 1 + (rng.f() * 2.0) as u8 }, kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spruce(height: f32, leaves: &str, wood: &str, seed: u64) -> TreeParams {
        let set: BlockSet = serde_json::from_str(include_str!("../../../massif-app/assets/workshop/conquest_trees.json")).unwrap();
        TreeParams { height, seed, wood: wood.into(), leaves: leaves.into(), block_set: Some(Box::new(set)), survival: false, ..TreePreset::Spruce.params_at(TreeScale::Game) }
    }

    /// A spruce in the mod's sprays is as sparse and as thin as a
    /// hand-built one: one column of trunk, sprays facing out round it, a
    /// spike on top, and about as many blocks for its height.
    #[test]
    fn a_conquest_spruce_is_laid_in_sprays_round_one_column() {
        for (h, most) in [(7.0, 45), (12.0, 90), (18.0, 160), (25.0, 260)] {
            let def = grow(&spruce(h, "conquest:dark_spruce_needles", "norway_spruce", 3), "spruce");
            let (height, width) = crate::tree_class::measure(&def);
            let blocks = def.blocks.iter().filter(|&&b| b != 0).count();
            let names: Vec<&str> = def.palette.iter().map(String::as_str).collect();
            assert!(names.iter().any(|n| n.starts_with("conquest:spruce_leaf_top")), "{names:?}");
            assert!(names.iter().any(|n| n.starts_with("conquest:spruce_leaf_long_branch")), "{names:?}");
            assert!(names.iter().any(|n| n.starts_with("conquest:norway_spruce_log_")), "{names:?}");
            assert!(!names.iter().any(|n| n.contains("_log[") || n.ends_with("_log")), "{names:?}");
            assert!((height - h).abs() <= h * 0.2 + 1.0, "{h}: {height}");
            assert!(width <= h * 0.5 + 3.0, "{h}: {width} wide");
            assert!(blocks <= most, "{h}: {blocks} blocks");
        }
    }

    /// The Conquest species' trees at each size: their height, width and
    /// blocks by kind, to set beside hand-built ones (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn conquest_species_measured() {
        let set: BlockSet = serde_json::from_str(include_str!("../../../massif-app/assets/workshop/conquest_trees.json")).unwrap();
        // (With MASSIF_TREE_DUMP=<dir>, the trees of the tree sheet, one file
        // each of lines of x, y (up), z and block.)
        if let Some(dir) = std::env::var_os("MASSIF_TREE_DUMP") {
            for s in crate::species::conquest(&set) {
                let full = s.recipe.clone().grown().map_or(1.0, |p| p.height);
                for (k, h) in [3.8f32, 7.5, 12.0, 18.0, 25.0].iter().enumerate() {
                    let grow = |seed: u64| s.grow(&crate::species::Origin { species: s.id.clone(), variant: k as u16, scale: h / full, shrink: 1.0, seed });
                    let def = (0..8u64).map(|n| grow(11 + k as u64 + 100 * n)).find(|d| crate::tree_class::class(d) == k as u8 + 1).unwrap_or_else(|| grow(11 + k as u64));
                    let (w, l) = (def.size[0] as usize, def.size[2] as usize);
                    let mut out = String::new();
                    for (i, &b) in def.blocks.iter().enumerate().filter(|(_, b)| **b != 0) {
                        out += &format!("{} {} {} {}\n", i % w, i / (w * l), i / w % l, def.palette[b as usize]);
                    }
                    std::fs::write(std::path::Path::new(&dir).join(format!("{}_{k}.txt", s.id)), out).unwrap();
                }
            }
        }
        for s in crate::species::conquest(&set) {
            let Some(p) = s.recipe.clone().grown() else { continue };
            for h in [3.8, 7.5, 12.0, 18.0, 25.0] {
                let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
                let (mut n, mut hs, mut ws) = (0, 0.0, 0.0);
                for seed in 1..=6u64 {
                    let def = grow(&TreeParams { height: h, seed, ..p.clone() }, "t");
                    let (hh, ww) = crate::tree_class::measure(&def);
                    hs += hh / 6.0;
                    ws += ww / 6.0;
                    for &b in def.blocks.iter().filter(|&&b| b != 0) {
                        n += 1;
                        let name = def.palette[b as usize].as_str();
                        let kind = if name.contains("long_branch[") && !name.contains("dead") { "long" } else if name.contains("leaf_branch") { "short" } else if name.contains("dead_") { "dead" } else if name.contains("leaf_top") { "top" } else if name.contains("needles") { "needles" } else if name.contains("_log_") { "log" } else { "wood" };
                        *counts.entry(kind).or_default() += 1;
                    }
                }
                let per: Vec<String> = counts.iter().map(|(k, v)| format!("{k} {:.1}", *v as f32 / 6.0)).collect();
                eprintln!("{} {h}: {:.1} high, {:.1} wide, {:.1} blocks: {}", s.name, hs, ws, n as f32 / 6.0, per.join(", "));
            }
        }
    }
}
