//! A Scots pine laid in a mod's needles ([`Fans`]), as its builders lay one
//! by hand: a trunk grey at its foot and orange up high, on a foot of
//! quarter logs when old, forking into two or three leaders on a big tree;
//! limbs of pieces of branch out of the leaders through the crown, each
//! ending in a pad (a block of needles, clumps on and round it, rims at its
//! edge); sprays of needles hanging from the wood, short over medium over
//! long, each facing out from what holds it; a young pine a low, bushy cone
//! of sprays round its stem. The crown's shape (a cone when young, broad
//! and flat when old), its leaders, limbs and pads come from the species'
//! settings and the seed, so no two trees are the same.

use super::plates::facing;
use super::tubes::{self, Kind, Key, Put};
use super::*;
use crate::blockset::{Fans, Needles, Resolved, Tubes};
use std::f32::consts::TAU;

/// The four ways out of a block (x east, y south).
const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Lay a pine of `p` in the needles `kit` (laid with `fans`) and the pieces
/// `t` of `set`.
pub(super) fn lay(p: &TreeParams, set: &Resolved, t: &Tubes, kit: &Needles, fans: &Fans, name: &str) -> ObjectDef {
    let mut rng = Rng(p.seed ^ 0x9113_5EED);
    let h = (p.height * (0.92 + 0.16 * rng.f())).max(4.0);
    // How old it looks: 0 a sapling, 1 a veteran.
    let age = ((h - 6.0) / 16.0).clamp(0.0, 1.0);
    // (Its leaders' logs end a block and a half under the end of their
    // line, which is left to twigs, so that its crest tops it at `h`; a
    // sapling's a block higher, three logs under its crest.)
    let top = h - 0.5 + 0.8 * (1.0 - age / 0.15).clamp(0.0, 1.0);
    // (A young pine's trunk as thin as the builders draw it, one width up
    // to its crown; from sixteen blocks a thick old bole.)
    let thick = 0.06 + 0.012 * h + 0.015 * (h - 16.0).max(0.0);
    // Where its crown starts: low on a young tree, a third up an old one
    // (dense from two fifths up, where its parasol widens).
    let zc = h * (0.3 + 0.04 * age);
    // Its leaders: the trunk, plumb under the crown and leaning a little in
    // it, and on a big tree one or two more forking from it in the crown,
    // leaning out and a little shorter, the trunk bending away from them.
    // (A pine from ten blocks or so to twenty mostly parts at two fifths of
    // its height into two or three leaders rising outwards, as the builders
    // draw their middling pines, broad and their wood seen in the crown; an
    // old giant's forks higher, in its dome.)
    let lean = rng.f() * TAU;
    let slope = 0.01 + 0.03 * rng.f() + 0.04 * p.crook.clamp(0.0, 1.0);
    let mid = (10.5..21.0).contains(&h);
    let forks = if mid {
        if rng.f() < 0.85 { 1 + (rng.f() < 0.5) as usize } else { 0 }
    } else if h >= 11.0 && rng.f() < 0.2 + 0.65 * age {
        1 + (h >= 19.0 && rng.f() < 0.35) as usize
    } else {
        0
    };
    let mut zf = if mid { h * (0.36 + 0.08 * rng.f()) } else { zc + (0.1 + 0.3 * rng.f()) * (top - zc) };
    let ways: Vec<f32> = {
        let a = rng.f() * TAU;
        (0..forks).map(|i| a + i as f32 * 2.1).collect()
    };
    // (The way the trunk bends over the fork, away from the others.)
    let away = ways.first().map_or(lean, |w| w + PI + (forks.max(1) - 1) as f32 * 1.05);
    // An old one stands on quarter logs round a corner of its block up
    // into its crown, where its leaves hide the step to the pillars over
    // them: a foot spread on one side, a bole a block wide. A young one
    // on one column of pillars, laid on into its crown so that the trunk
    // over it, which leaves its last block and a half to twigs, joins it.
    let old = !t.quarters.is_empty() && h >= 14.0 && (rng.f() < 0.2 + 0.8 * age || h >= 16.0);
    let corner = ((rng.f() < 0.5) as i32, (rng.f() < 0.5) as i32);
    // (A middling one's bole of quarter logs up to its fork.)
    let zq = if mid && forks > 0 { (zf - 1.0).floor() as i32 } else { (zc + 0.4 * (top - zc)).round() as i32 };
    if old {
        zf = zf.max(zq as f32 + 1.5);
    }
    let bole = line([0.5, 0.5, 0.0], lean, 0.0, 0.0, zc.max(1.0) + 1.6, thick, top);
    // (The leader over the bole stands in the middle of the bole's block
    // it leans to.)
    let (at, r) = if old {
        ([corner.0 as f32 + 0.5 * lean.cos().signum(), corner.1 as f32 + 0.5 * lean.sin().signum(), zq as f32 + 1.0], thick)
    } else {
        bole.iter().rev().find(|q| q.0[2] <= zc.max(1.0)).copied().unwrap_or(([0.5, 0.5, 0.0], thick))
    };
    let mut stems: Vec<Vec<(V, f32)>> = Vec::new();
    let mut trunk = line(add(at, [0.0, 0.0, 0.2]), lean, slope, slope, if forks > 0 { zf } else { top }, r, top);
    if forks > 0 {
        let (at, r) = *trunk.last().unwrap_or(&(at, r));
        // (A middling one's leaders lean out further, the crown 6 to 7
        // blocks across at their height.)
        let s0 = if mid { 0.75 } else { 0.6 };
        trunk.extend(line(add(at, [0.0, 0.0, 0.2]), away, if mid { 0.45 } else { 0.35 }, slope, top, r, top));
        for &a in &ways {
            let end = top - 0.5 - 2.0 * rng.f();
            stems.push(line(at, a, s0, 0.08 + 0.06 * rng.f() + 0.05 * (mid && h < 15.0) as u8 as f32, end, r * 0.8, end));
        }
    }
    stems.insert(0, trunk);
    let mut put: HashMap<Key, Put> = HashMap::new();
    // (Its logs laid without their bark, which is laid on them all below.)
    let plain = Tubes { bark: Vec::new(), ..t.clone() };
    if old {
        // (Its foot spread on one side, as the builders spread one, never a
        // box: a quarter log three quarters wide up to `ft`, the one beside
        // it half as high, the others half a block wide, and a thinner one
        // now and then up the bole.)
        let ft = ((0.1 + 0.1 * rng.f()) * h).round().max(2.0) as i32;
        let side = (hash3(corner.0, corner.1, 0, p.seed ^ 0xF007) * 4.0) as usize % 4;
        for z in 0..=zq {
            let w: [f32; 4] = std::array::from_fn(|i| match (i + 4 - side) % 4 {
                0 if z < ft => 0.75,
                1 if z <= ft / 2 => 0.75,
                j if z > ft && hash3(j as i32, z, 0, p.seed ^ 0x7417) < 0.12 => 0.375,
                _ => 0.5,
            });
            ring(corner, z, w, p, t, &mut put);
        }
    } else {
        tubes::trunk(&bole, thick, 0.55 * h, true, p, &plain, &mut put);
    }
    // (Its bark grey at its foot only, orange above, as on the pines of the
    // north: the trunk's bark laid as on a tree of 0.55 its height; round
    // a bole of quarter logs the change ragged, as the builders lay it,
    // each column turning at its own height, give or take a block and a
    // half, and a block here and there out of turn: never a line drawn
    // round the trunk.)
    for (i, stem) in stems.iter().enumerate() {
        tubes::trunk(stem, if i == 0 { thick } else { thick * 0.8 }, 0.55 * h, false, p, &plain, &mut put);
    }
    for (k, q) in put.iter_mut().filter(|(_, q)| q.kind == Kind::Trunk) {
        let ragged = if q.block.contains("_quarter") { 3.0 * (hash3(k.0, k.1, 0, p.seed ^ 0xBA2C) - 0.5) + 1.2 * (hash3(k.0, k.1, k.2, p.seed ^ 0xBA2D) - 0.5) } else { 0.0 };
        let z = k.2 as f32 + ragged;
        if let Some(b) = t.bark.iter().find(|b| z / h < b.below * 0.55) {
            q.block = q.block.replace(&b.from, &b.to);
        }
    }
    // The crown: on a young tree a narrow spire of sprays round its stem;
    // limbs from ten blocks high or so, reaching further the older it is,
    // and on an old tree a dome on the top two thirds of its crown, flat on
    // top, a few long branches under it.
    let spread = p.length.clamp(0.05, 0.6) / 0.2 * (0.85 + 0.3 * rng.f());
    let most = spread * (0.9 + 0.3 * (h - 9.0).clamp(0.0, 3.0) + 0.1 * (h - 12.0).max(0.0) + 0.6 * ((h - 14.0) / 8.0).clamp(0.0, 1.0));
    // (A spire up to eight blocks high or so; from twelve an upright crown
    // of limbs, shorter at its foot; from fourteen to twenty-two more and
    // more a parasol.)
    let (shape, parasol) = (((h - 8.5) / 4.0).clamp(0.0, 1.0), ((h - 14.0) / 8.0).clamp(0.0, 1.0));
    let reach = |u: f32| {
        let cone = 1.0 - 0.8 * u;
        let even = 0.5 + 0.5 * (u / 0.55).min(1.0) - 0.4 * ((u - 0.8) / 0.2).max(0.0);
        let flat = if u < 0.3 { 0.75 } else if u < 0.7 { 0.85 + 0.15 * (u - 0.3) / 0.4 } else { 1.0 - 0.45 * (u - 0.7) / 0.3 };
        let young = cone + (even - cone) * shape;
        most * (young + (flat - young) * parasol)
    };
    // (Medium sprays low on a young tree's spire, short ones up it.)
    let up = |z: f32| ((z - zc) / (top - zc).max(1.0)).clamp(0.0, 1.0);
    // (A sapling's fans mostly short, as the builders draw them, clumps
    // filling it out.)
    let sapling = ((0.2 - age) / 0.2).clamp(0.0, 1.0);
    // (A young pine past a sapling finer still: short sprays and upward
    // branches more than medium sprays and clumps, as on the builders'.)
    let finer = if age > 0.0 { sapling } else { 0.0 };
    let size = |z: f32| (0.1 + 0.75 * age + 0.6 * (1.0 - up(z)).powi(2) * (1.0 - age)).min(0.9) * (1.0 - 0.5 * sapling - 0.1 * finer);
    // How open its crown is: a tree between young and old shows its limbs
    // through clumps of needles and a few fans, as the builders draw one,
    // and an old one its leaders; a giant's dome is dense.
    let open = ((age - 0.15) / 0.2).clamp(0.0, 1.0) * (1.0 - ((age - 0.85) / 0.15).clamp(0.0, 1.0));
    // (A limb out of a trunk of quarter logs joins it at the side of their
    // blocks, a block from its axis.)
    for q in put.values_mut().filter(|q| q.kind == Kind::Trunk && q.block.contains("_quarter")) {
        q.r = q.r.max(1.0);
    }
    let crown = tubes::Crown::open();
    let mut twigs: HashMap<Key, f32> = HashMap::new();
    // (Where each limb ends and the way it reaches, pads by the stem, and
    // sprays on it.)
    let mut ends: Vec<(V, [f32; 2], f32)> = Vec::new();
    let mut sprays: Vec<(Key, (i32, i32))> = Vec::new();
    let mut az = rng.f() * TAU;
    for (si, stem) in stems.iter().enumerate() {
        let (z0, z1) = (stem[0].0[2], stem[stem.len() - 1].0[2]);
        let mut z = if si == 0 { zc.max(1.0) } else { (z0 + 1.0).max(zc) };
        while z < z1 - 0.8 {
            let u = ((z - zc) / (top - zc).max(1.0)).clamp(0.0, 1.0);
            // (More limbs a height on an old tree, fewer on each of its
            // leaders.)
            let many = (0.75 + 0.2 * age) / (1.0 + 0.5 * forks as f32) * (1.0 - 0.4 * parasol * (u < 0.3) as u8 as f32);
            for _ in 0..many.floor() as usize + (rng.f() < many.fract()) as usize {
                az += 2.39996 + rng.s() * 0.5;
                // (Over the fork, each leader's limbs reach out on its side,
                // the middle of the crown left to the wood.)
                let a = if si > 0 { ways[si - 1] + rng.s() * 1.4 } else if forks > 0 && mid && z > zf { away + rng.s() * 1.6 } else { az };
                let len = reach(u) * (0.55 + 0.45 * rng.f());
                // (From the bole of quarter logs, a block from its axis; from
                // a pillar, half a block.)
                let bole = old && si == 0 && z < (zq + 1) as f32;
                let at = if bole { [corner.0 as f32, corner.1 as f32, z] } else { stem.iter().min_by(|x, y| (x.0[2] - z).abs().total_cmp(&(y.0[2] - z).abs())).map_or([0.5, 0.5, z], |s| s.0) };
                let half = if bole { 1.0 } else { 0.5 };
                let dir = [a.cos(), a.sin()];
                if len < 1.0 {
                    let out = if dir[0].abs() > dir[1].abs() { (dir[0].signum() as i32, 0) } else { (0, dir[1].signum() as i32) };
                    sprays.push((cell(add(at, [out.0 as f32 * (half + 0.5), out.1 as f32 * (half + 0.5), 0.0])), out));
                } else if len < 1.4 {
                    ends.push((add(at, [dir[0] * (half + 0.5), dir[1] * (half + 0.5), 0.0]), dir, len));
                } else {
                    let at = add(at, [dir[0] * (half - 0.5), dir[1] * (half - 0.5), 0.0]);
                    let n = (len / 0.2).ceil() as usize;
                    let r0 = (0.1 + 0.025 * len).min(0.22);
                    let s: Vec<(V, f32)> = (0..=n)
                        .map(|i| {
                            let f = i as f32 / n as f32;
                            (add(at, [dir[0] * len * f, dir[1] * len * f, len * (0.1 * f + (0.2 + 0.4 * u * age) * f * f)]), r0 * (1.0 - f) + 0.035 * f)
                        })
                        .collect();
                    tubes::limb(&s, &crown, p, t, &mut put, &mut twigs);
                    ends.push((s[n].0, dir, len));
                }
            }
            z += 1.0;
        }
    }
    tubes::joined(&mut put);
    // (Its sprays all green or all sunlit, as a builder picks them.)
    let mut w = Pine { put: &put, more: HashMap::new(), kit, fans, lit: (rng.f() < 0.5) as usize, age, open };
    // (On an open crown a clump by the leader as often as a spray.)
    for &(k, out) in &sprays {
        if open > 0.0 && rng.f() < 0.5 * open && !kit.pad.is_empty() && w.free(k) {
            w.more.insert(k, kit.pad[(rng.f() * kit.pad.len() as f32) as usize % kit.pad.len()].clone());
        } else {
            w.fan(k, out, size(k.2 as f32), &mut rng);
        }
    }
    // A pad at each limb's end (two blocks of needles at the end of a long
    // limb of an old tree) and over each leader's top.
    for &(end, dir, len) in &ends {
        let out = if dir[0].abs() > dir[1].abs() { (dir[0].signum() as i32, 0) } else { (0, dir[1].signum() as i32) };
        w.pad(cell(end), 1 + (len >= 2.8 && age > 0.3) as usize, out, &mut rng);
    }
    // A crest over each leader's last log.
    for stem in &stems {
        let e = cell(stem[stem.len() - 1].0);
        if let Some(k) = put.iter().filter(|(k, q)| q.kind == Kind::Trunk && (k.0 - e.0).abs() <= 1 && (k.1 - e.1).abs() <= 1 && k.2 <= e.2 + 1).map(|(k, _)| *k).max_by_key(|k| (k.2, -(k.0 - e.0).abs() - (k.1 - e.1).abs(), k.0, k.1)) {
            w.crest(k, age, &mut rng);
        }
    }
    // Sprays hanging from the wood, facing out from it: all along the limbs
    // in the crown, and from the leaders, more of them on a young tree,
    // whose stem they clothe; now and then a branch standing up out of the
    // trunk under a clump.
    let mut wood: Vec<(Key, Kind)> = put.iter().filter(|(k, _)| k.2 as f32 >= zc).map(|(k, q)| (*k, q.kind)).collect();
    wood.sort_unstable_by_key(|(k, _)| *k);
    let young = 1.0 - age;
    // (A sapling's crown starts in a whorl of fans round its stem, its
    // cone's base, as the builders draw a young pine's lowest tier; fans
    // all up its stem, and clumps among them, as on theirs.)
    let foot = zc.max(1.0).floor() as i32;
    if let Some(k) = put.iter().filter(|(k, q)| sapling > 0.0 && k.2 == foot && q.kind == Kind::Trunk).map(|(k, _)| *k).min() {
        for (dx, dy) in SIDES {
            let n = (k.0 + dx, k.1 + dy, foot);
            if w.free(n) && rng.f() < 0.5 + 0.35 * sapling {
                w.fan(n, (dx, dy), 0.4 - 0.15 * finer, &mut rng);
            }
        }
    }
    // (And clumps in the corners round its stem, which fill it out.)
    let mut stem: Vec<Key> = put.iter().filter(|(k, q)| sapling > 0.0 && k.2 >= foot && q.kind == Kind::Trunk).map(|(k, _)| *k).collect();
    stem.sort_unstable();
    for k in stem {
        for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let n = (k.0 + dx, k.1 + dy, k.2);
            if w.free(n) && rng.f() < 0.2 * sapling - 0.05 * finer && !kit.pad.is_empty() {
                w.more.insert(n, kit.pad[(rng.f() * kit.pad.len() as f32) as usize % kit.pad.len()].clone());
            }
        }
    }
    for (k, kind) in wood {
        for (dx, dy) in SIDES {
            let n = (k.0 + dx, k.1 + dy, k.2);
            if !w.free(n) {
                continue;
            }
            let roll = rng.f();
            if kind == Kind::Trunk {
                // (On a young stem fans all round, clumps between them.)
                let fan = (0.1 + 0.22 * young) * (1.0 + young * (0.25 - 0.6 * up(n.2 as f32))) * (1.0 + 0.3 * sapling) * (1.0 - 0.85 * open);
                let (stand, clump) = (0.04 + 0.05 * sapling + 0.07 * finer + 0.03 * open, 0.08 * young * (1.0 - 0.5 * open) + 0.1 * sapling);
                if roll < fan {
                    w.fan(n, (dx, dy), size(n.2 as f32), &mut rng);
                } else if roll < fan + stand && w.free((n.0, n.1, n.2 + 1)) {
                    let up = fill(&fans.upward[(rng.f() * fans.upward.len() as f32) as usize % fans.upward.len()], facing(dx, dy), 1 + (rng.f() * 4.0) as u8);
                    w.more.insert(n, up);
                    w.more.insert((n.0, n.1, n.2 + 1), kit.pad[(rng.f() * kit.pad.len() as f32) as usize % kit.pad.len()].clone());
                } else if roll < fan + stand + clump && !kit.pad.is_empty() {
                    w.more.insert(n, kit.pad[(rng.f() * kit.pad.len() as f32) as usize % kit.pad.len()].clone());
                }
            } else if roll < 0.18 * (1.0 - 0.6 * open) {
                w.fan(n, (dx, dy), 0.8, &mut rng);
            }
        }
    }
    let mut more: Vec<(Key, String)> = w.more.into_iter().collect();
    more.sort_unstable();
    tubes::write(&put, &[], more, p, set, name)
}

/// Four quarter logs round the corner `v` of a block at height `z`, going
/// round it, as wide as `w` from it: an old pine's bole and foot.
fn ring(v: (i32, i32), z: i32, w: [f32; 4], p: &TreeParams, t: &Tubes, put: &mut HashMap<Key, Put>) {
    for (k, want) in [[-1, -1], [1, -1], [1, 1], [-1, 1]].into_iter().zip(w) {
        let (x, y) = (if k[0] == 1 { v.0 - 1 } else { v.0 }, if k[1] == 1 { v.1 - 1 } else { v.1 });
        let Some(q) = t.quarters.iter().filter(|q| q.corner == k).min_by(|a, b| (a.half - want).abs().total_cmp(&(b.half - want).abs())) else { continue };
        let at = [v.0 as f32, v.1 as f32, z as f32];
        let moss = q.mossy.as_ref().filter(|_| z < 3 && hash3(x, y, z, p.seed ^ 0x7B0) < 0.55 - 0.2 * z as f32);
        put.insert((x, y, z), Put { block: moss.unwrap_or(&q.block).clone(), kind: Kind::Trunk, ends: [at, add(at, [0.0, 0.0, 1.0])], r: q.half });
    }
}

/// A leader from `from`, out along `az` as it rises, leaning `s0` blocks a
/// block at first and `s1` later, to height `end`, `r0` thick at its foot
/// and thinning up to the tree's `top`.
fn line(from: V, az: f32, s0: f32, s1: f32, end: f32, r0: f32, top: f32) -> Vec<(V, f32)> {
    let mut out = Vec::new();
    let (mut x, mut y, z0) = (from[0], from[1], from[2]);
    let mut z = z0;
    while z <= end {
        let k = (z - z0) / (top - z0).max(1.0);
        out.push(([x, y, z], (r0 * (1.0 - 0.7 * k)).max(0.05)));
        let s = s1 + (s0 - s1) * (-(z - z0) / 2.5).exp();
        x += az.cos() * s * 0.2;
        y += az.sin() * s * 0.2;
        z += 0.2;
    }
    out
}

fn cell(v: V) -> Key {
    (v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32)
}

/// `t` with its facing and toggle filled in.
fn fill(t: &str, facing: &str, toggle: u8) -> String {
    t.replace("{facing}", facing).replace("{toggle}", &toggle.to_string())
}

/// What a pine's needles are laid among: its wood (`put`), the needles
/// laid so far (`more`), and what they are laid with.
struct Pine<'a> {
    put: &'a HashMap<Key, Put>,
    more: HashMap<Key, String>,
    kit: &'a Needles,
    fans: &'a Fans,
    /// Its sprays' kind: green (0) or sunlit (1).
    lit: usize,
    /// How old it looks (0 to 1): long sprays hang from an old tree.
    age: f32,
    /// How open its crown is (0 to 1): fewer fans, its limbs seen.
    open: f32,
}

impl Pine<'_> {
    fn free(&self, k: Key) -> bool {
        k.2 >= 1 && !self.put.contains_key(&k) && !self.more.contains_key(&k)
    }

    fn pick<'b>(list: &'b [String], rng: &mut Rng) -> &'b str {
        &list[(rng.f() * list.len() as f32) as usize % list.len().max(1)]
    }

    /// A fan of sprays at `k`, held by what is beside it and facing `out`
    /// away from it: a medium one (`size` the chance), often with a long
    /// one under it and now and then a short one over it, or else a short
    /// one alone, as a young tree has them.
    fn fan(&mut self, k: Key, out: (i32, i32), size: f32, rng: &mut Rng) {
        if self.fans.short.is_empty() || !self.free(k) {
            return;
        }
        let f = facing(out.0, out.1);
        let lit = if rng.f() < 0.05 { 1 - self.lit } else { self.lit };
        let of = |list: &[String]| list[lit.min(list.len().saturating_sub(1))].clone();
        if rng.f() >= size || self.fans.medium.is_empty() {
            self.more.insert(k, fill(&of(&self.fans.short), f, 1 + (rng.f() * 4.0) as u8));
            return;
        }
        self.more.insert(k, fill(&of(&self.fans.medium), f, 1 + (rng.f() * 4.0) as u8));
        let below = (k.0, k.1, k.2 - 1);
        // (An open crown's medium sprays mostly over long ones.)
        if rng.f() < (0.65 * size * self.age).max(0.55 * self.open) && !self.fans.long.is_empty() && self.free(below) {
            self.more.insert(below, fill(&of(&self.fans.long), f, 1 + (rng.f() * 4.0) as u8));
        }
        let above = (k.0, k.1, k.2 + 1);
        if rng.f() < 0.35 * (1.0 - 0.6 * self.open) && self.free(above) {
            self.more.insert(above, fill(&of(&self.fans.short), f, 1 + (rng.f() * 4.0) as u8));
        }
    }

    /// The crest of a leader whose last log is `k`: on an old tree a clump
    /// over it, most often, with a top over that, or a top alone; on a
    /// young one (of `age` 0) a top, pointed, as the builders end nearly
    /// all their young pines; fans round its last two logs, fewer on a
    /// young tree past a sapling.
    fn crest(&mut self, k: Key, age: f32, rng: &mut Rng) {
        let mut c = (k.0, k.1, k.2 + 1);
        while !self.free(c) && c.2 < k.2 + 3 {
            c.2 += 1;
        }
        if self.free(c) {
            if rng.f() < 0.15 + 0.55 * ((age - 0.15) / 0.25).clamp(0.0, 1.0) && !self.kit.pad.is_empty() {
                let clump = Self::pick(&self.kit.pad, rng).to_owned();
                self.more.insert(c, clump);
                let over = (c.0, c.1, c.2 + 1);
                if self.free(over) && rng.f() < 0.6 && !self.kit.top.is_empty() {
                    let top = Self::pick(&self.kit.top, rng).to_owned();
                    self.more.insert(over, top);
                }
            } else if !self.kit.top.is_empty() {
                let top = Self::pick(&self.kit.top, rng).to_owned();
                self.more.insert(c, top);
            }
        }
        for dz in [0, -1] {
            for (dx, dy) in SIDES {
                // (A sapling's crest is all its crown.)
                if rng.f() < if dz == 0 { 0.45 } else { 0.4 } * if k.2 < 4 { 1.0 } else { 0.55 + 0.45 * (age / 0.3).min(1.0) } * (1.0 - 0.8 * self.open) {
                    self.fan((k.0 + dx, k.1 + dy, k.2 + dz), (dx, dy), 0.15 + 0.6 * age, rng);
                }
            }
        }
    }

    /// A pad of needles at `k` (or over it, where its wood is): a block of
    /// needles (`size` of them, the second out along `out` or over the
    /// first), a clump over each and now and then a top over that, and
    /// round each clumps, rims facing out and fans hanging from it.
    fn pad(&mut self, k: Key, size: usize, out: (i32, i32), rng: &mut Rng) {
        let k = if self.free(k) { k } else { (k.0, k.1, k.2 + 1) };
        if !self.free(k) {
            return;
        }
        let mut cores = vec![k];
        if rng.f() < 0.3 * self.open && !self.kit.pad.is_empty() {
            let clump = Self::pick(&self.kit.pad, rng).to_owned();
            self.more.insert(k, clump);
        } else {
            self.more.insert(k, self.fans.core.clone());
        }
        if size >= 2 {
            let next = if rng.f() < 0.5 { (k.0 + out.0, k.1 + out.1, k.2) } else { (k.0, k.1, k.2 + 1) };
            if self.free(next) {
                self.more.insert(next, self.fans.core.clone());
                cores.push(next);
            }
        }
        for c in cores {
            let above = (c.0, c.1, c.2 + 1);
            if self.free(above) && rng.f() < 0.3 * (1.0 - 0.5 * self.open) && !self.kit.pad.is_empty() {
                let clump = Self::pick(&self.kit.pad, rng).to_owned();
                self.more.insert(above, clump);
                let over = (c.0, c.1, c.2 + 2);
                if self.free(over) && rng.f() < 0.25 && !self.kit.top.is_empty() {
                    let top = Self::pick(&self.kit.top, rng).to_owned();
                    self.more.insert(over, top);
                }
            }
            for (dx, dy) in SIDES {
                let n = (c.0 + dx, c.1 + dy, c.2);
                if !self.free(n) {
                    continue;
                }
                // (On an open crown fewer fans.)
                let roll = rng.f();
                if roll < 0.1 && !self.kit.pad.is_empty() {
                    let clump = Self::pick(&self.kit.pad, rng).to_owned();
                    self.more.insert(n, clump);
                } else if roll < 0.3 && !self.fans.sprig.is_empty() && roll >= 0.2 {
                    let sprig = fill(Self::pick(&self.fans.sprig, rng), facing(dx, dy), 1 + (rng.f() < 0.35) as u8);
                    self.more.insert(n, sprig);
                } else if roll < 0.2 {
                    if let Some(rim) = self.kit.rim.iter().filter(|r| r.out == [dx as i8, dy as i8]).nth((rng.f() * 2.0) as usize % 2).or_else(|| self.kit.rim.iter().find(|r| r.out == [dx as i8, dy as i8])) {
                        self.more.insert(n, rim.block.clone());
                    }
                } else if roll < 0.58 - 0.1 * self.open {
                    self.fan(n, (dx, dy), 0.8, rng);
                }
            }
        }
    }
}
