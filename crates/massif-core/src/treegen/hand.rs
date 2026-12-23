//! A tree laid block by block in logs and leaves alone, as a builder lays a
//! survival tree by hand ([`Engine::Hand`]).
//!
//! A conifer (its trunk to the top) is a straight column of logs, two wide
//! low on an old one, bare below its crown but for a few dead stubs. Up it
//! go tiers of two to four boughs, a few blocks apart so that the trunk shows
//! between them: each bough two or three rows of leaves three to five across,
//! out from one side of the trunk at a height of its own, one row a step
//! longer than the other and its end a row lower where it droops; a cedar's
//! hang in steps. They are longest a little over the crown's foot, and a
//! spike of leaves ends it. A young tree has a few plates of leaves, each out
//! to one side, a seedling a small pyramid, and a high-mountain pine one
//! dense crown of slabs.
//!
//! A broadleaf (its trunk ending in limbs) forks into limbs of logs climbing
//! out corner to corner, the first up to the top on one side, the second
//! across from it, the others lower round them, some forking again; each
//! ends in a clump of leaves of its own, apart from the next on a spreading
//! crown, its columns creased and ending at heights of their own, some of
//! the wood let show between them. A slim one, as a birch, goes up near
//! straight, a step of a block or two over all its height, no wood to be seen
//! in its crown, and may grow two or three stems from feet of their own. A
//! cottonwood's tall crown is masses of leaves one over another, a shrub
//! upright lobes that lean out from a narrow foot.
//!
//! A log whose cut end would show is wood with bark on every side, no leaves
//! hang by an edge, and none leave a pit a block wide. The shape comes from
//! the species' settings and the seed, so no two trees are the same.

use super::tubes::{self, Key, Kind, Put};
use super::*;
use crate::blockset::{Cell, Role};
use std::f32::consts::TAU;

/// The four ways out of a column (x east, y south).
const SIDES4: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// The blocks laid so far: logs with their axis (0 x, 1 y, 2 up), and
/// leaves. A log takes the place of leaves, never the other way round.
#[derive(Default)]
struct Laid {
    wood: HashMap<Key, u8>,
    leaves: HashSet<Key>,
}

impl Laid {
    fn log(&mut self, k: Key, axis: u8) {
        self.leaves.remove(&k);
        self.wood.insert(k, axis);
    }
    fn leaf(&mut self, k: Key) {
        if !self.wood.contains_key(&k) {
            self.leaves.insert(k);
        }
    }
    /// Fill the lone pits in the leaves, a block with leaves or wood on five
    /// of its sides: one in a crown's side looks like an eye.
    fn fill(&mut self) {
        for _ in 0..2 {
            let mut pits: HashMap<Key, u8> = HashMap::new();
            for &(x, y, z) in self.leaves.iter().chain(self.wood.keys()) {
                for k in [(x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z), (x, y, z + 1), (x, y, z - 1)] {
                    if !self.leaves.contains(&k) && !self.wood.contains_key(&k) {
                        *pits.entry(k).or_default() += 1;
                    }
                }
            }
            self.leaves.extend(pits.into_iter().filter(|(_, n)| *n >= 5).map(|(k, _)| k));
        }
    }
    /// Drop the leaves no run of leaves, face to face, joins to the wood: a
    /// builder leaves none hanging by an edge. How many they were.
    fn shed(&mut self) -> usize {
        let mut next: Vec<Key> = self.wood.keys().copied().collect();
        let mut held = HashSet::new();
        while let Some((x, y, z)) = next.pop() {
            for k in [(x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z), (x, y, z + 1), (x, y, z - 1)] {
                if self.leaves.contains(&k) && held.insert(k) {
                    next.push(k);
                }
            }
        }
        let lost = self.leaves.len() - held.len();
        self.leaves = held;
        lost
    }
}

/// Lay a tree of `p` by hand in the game's logs and leaves.
pub(super) fn lay(p: &TreeParams, name: &str) -> ObjectDef {
    let set = p.blocks().resolve(&p.wood, &p.leaves);
    let second = (!p.bark2.is_empty()).then(|| p.blocks().resolve(&p.bark2, &p.leaves));
    let (h, mut t, lost) = laid(p, false);
    // (A small broadleaf is laid without its twigs, lost in its leaves, but
    // where these would then hold to nothing.)
    if h < 10.0 && lost * 10 > t.leaves.len() {
        t = laid(p, true).1;
    }
    let none = |_: usize| None;
    let put: HashMap<Key, Put> = t
        .wood
        .iter()
        .filter_map(|(&k, &axis)| {
            // The second bark: up a conifer's trunk from the middle, in
            // patches a log or two long on a broadleaf's.
            let peels = hash3(k.0.div_euclid(2), k.1.div_euclid(2), k.2.div_euclid(2), p.seed ^ 0xBA4C) < 0.11;
            let of = second.as_ref().filter(|_| if p.trunk_share >= 0.9 { k.2 as f32 >= h * 0.42 } else { peels }).unwrap_or(&set);
            // A log whose cut end would show is wood with bark on every
            // side, its grain along the limb, as a builder takes for one.
            let d = [(1, 0, 0), (0, 1, 0), (0, 0, 1)][axis as usize % 3];
            let whole = [1, -1].into_iter().all(|s| k.2 + s * d.2 < 0 || t.wood.contains_key(&(k.0 + s * d.0, k.1 + s * d.1, k.2 + s * d.2)));
            let block = if whole {
                of.state(Role::Trunk, Cell { axis, ..Cell::default() }, &none, false)?
            } else {
                of.state(Role::Bark, Cell { axis, ..Cell::default() }, &none, false)?.replace("axis=y", ["axis=x", "axis=z", "axis=y"][axis as usize % 3])
            };
            Some((k, Put { block, kind: Kind::Trunk, ends: [[0.0; 3]; 2], r: 0.5 }))
        })
        .collect();
    let mut leaves: Vec<Key> = t.leaves.into_iter().collect();
    leaves.sort_unstable();
    tubes::write(&put, &leaves, Vec::new(), p, &set, name)
}

/// The blocks of a tree of `p`: how tall it is, they, and how many leaves
/// were dropped as they held to nothing. `twigs`: a small broadleaf's too.
fn laid(p: &TreeParams, twigs: bool) -> (f32, Laid, usize) {
    let mut rng = Rng(p.seed ^ 0x4A2D_1A1D);
    let h = (p.height * (0.95 + 0.1 * rng.f())).max(2.0);
    let mut t = Laid::default();
    let stems = p.stems.max(1) as usize;
    if p.trunk_share >= 0.9 {
        // Stems of a conifer rise from one foot, the first the tallest: the
        // others step out from it a block up.
        let a0 = rng.f() * TAU;
        for s in 0..stems {
            let a = a0 + s as f32 * TAU / stems as f32;
            let d = if s == 0 { 0.0 } else if h > 12.0 { 4.0 } else { 2.0 };
            let foot = ((a.cos() * d).round() as i32, (a.sin() * d).round() as i32);
            let tall = if s == 0 { h } else { h * (0.8 + 0.15 * rng.f()) };
            // (Each has its leaves out away from the others.)
            conifer(p, tall, foot, if s == 0 { a + PI } else { a }, &mut rng, &mut t);
            if s > 0 {
                t.wood.remove(&(foot.0, foot.1, 0));
                for x in foot.0.min(0)..=foot.0.max(0) {
                    t.log((x, 0, 1), 0);
                }
                for y in foot.1.min(0)..=foot.1.max(0) {
                    t.log((foot.0, y, 1), 1);
                }
                t.log((0, 0, 1), 2);
                t.log((foot.0, foot.1, 1), 2);
            }
        }
        t.fill();
    } else {
        broadleaf(p, h, stems, twigs, &mut rng, &mut t);
    }
    let lost = t.shed();
    (h, t, lost)
}

// ------------------------------------------------------------- conifers --

/// How far a conifer's limbs reach at `u` (0 at the crown's foot, 1 at its
/// top), as a share of the longest.
fn spread(crown: Crown, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    // Widest a fifth of the way up, closing slowly at first, then faster.
    let bell = |most: f32| if u < 0.2 { 0.93 + 0.35 * u } else { 1.0 - most * ((u - 0.2) / 0.8).powf(2.05) };
    match crown {
        Crown::Cone | Crown::Umbrella | Crown::Palm => bell(0.776),
        // Rounder over, as a pine.
        Crown::Round => bell(0.6),
        // A slim column.
        Crown::Weeping => 1.0 - 0.16 * u - 0.5 * u.powi(3),
    }
}

/// Whether a conifer `h` tall is young enough for a full crown, its limbs
/// thicker and closer: not one that droops or stands in the shade, nor the
/// slimmest.
fn young(p: &TreeParams, h: f32) -> bool {
    h < 34.0 && p.gravity < 0.45 && p.start < 0.4 && p.length > 0.03
}

/// A conifer of height `h` standing on the column `foot`; `out`, the way
/// round that is away from its other stems.
fn conifer(p: &TreeParams, h: f32, foot: (i32, i32), out: f32, rng: &mut Rng, t: &mut Laid) {
    // How far its longest limbs reach from its bark: a block or two on a
    // young tree, and a share of its height more.
    let reach = 1.4 + p.length * h;
    if h < 6.5 {
        return sapling(p, h, reach, foot, rng, t);
    }
    let (fx, fy) = foot;
    let dome = p.crown == Crown::Umbrella;
    // The trunk's highest block: leaves go on over it.
    let spike = if dome { 0 } else if h > 20.0 && rng.f() < 0.6 { 2 } else { 1 };
    let zt = (h.round() as i32 - 1 - spike).max(2);
    // An old tree has shed its low limbs in the shade: its bare bole is a
    // little longer for its height the taller it is.
    let start = p.start.clamp(0.0, 0.85) * (0.6 + 0.4 * h / 45.0).min(1.0);
    let zb = ((start * h).round() as i32).clamp(1, (zt - 3).max(1));
    // Two logs wide up most of an old one.
    let z2 = if p.trunk >= 1.75 { (h * (0.6 + 0.12 * rng.f())) as i32 } else { 0 };
    let (sx, sy) = (if rng.f() < 0.5 { 0 } else { 1 }, if rng.f() < 0.5 { 0 } else { 1 });
    for z in 0..=zt - dome as i32 {
        if z < z2 {
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                t.log((fx + dx, fy + dy, z), 2);
            }
        } else if z2 > 0 {
            t.log((fx + sx, fy + sy, z), 2);
        } else {
            t.log((fx, fy, z), 2);
        }
    }
    // (Above the thick part the trunk goes on over one of its four.)
    let at = |z: i32| if z2 > 0 && z >= z2 { ((fx + sx, fy + sy), 1) } else if z2 > 0 { (foot, 2) } else { (foot, 1) };
    if dome {
        // (A bushy pine's crown is one dense mass; a small one's of several
        // stems, a stack of slabs.)
        if p.stems > 1 && h < 12.0 {
            return slabs(foot, (zb, zt), reach, out, rng, t);
        }
        if p.branches >= 6 {
            return bush(foot, zb, zt, reach, rng, t);
        }
        // (A juniper's is a ball, hanging lower on one side.)
        let c = [fx as f32 + 0.5, fy as f32 + 0.5];
        let half = (zt + 2 - zb) as f32 * 0.5;
        clump(p, [c[0], c[1], zb as f32 + half - 0.4], reach * 0.8, half * 0.92, rng, t);
        let side = if rng.f() < 0.5 { 1.0 } else { -1.0 };
        clump(p, [c[0] + side * reach * 0.6, c[1] + rng.s(), zb as f32 + half * 0.75], reach * 0.5 + 0.3, half * 0.55, rng, t);
        return;
    }
    // Tiers of limbs a few blocks apart, from the crown's foot to near the
    // top.
    let span = (zt - 1 - zb).max(1) as f32;
    // (A crooked one, as a yew, has its uneven limbs from the start.)
    let uneven = p.crook >= 0.3;
    if h < 17.0 && !uneven {
        // (Wider on a species that stays small.)
        let most = if p.length < 0.1 || p.gravity >= 0.45 { 2.2 } else { 3.3 };
        return plates(p, h, (zb, zt, spike), reach.min(most), foot, rng, t);
    }
    // (A slim spruce's or a yew's limbs are lumps against its trunk, the
    // others' boughs.)
    let lumps = uneven || p.crown == Crown::Weeping;
    // (As far apart as the species' on a full-grown tree, closer on a
    // younger one.)
    let full = p.height.max(h);
    let step = if uneven { 4.6 } else { 3.3 + ((1.0 - p.start) * full / p.branches.max(1) as f32 - 3.3) * ((h - 15.0) / 40.0).clamp(0.0, 1.0) };
    let step = if lumps { step } else { step.min(if young(p, h) { 3.8 } else { 4.4 }) };
    let mut z = zb as f32;
    let mut side = if uneven { 1 + 2 * (rng.f() < 0.5) as usize } else { (rng.f() * 4.0) as usize };
    while z < zt as f32 - 1.5 {
        let zi = z.round() as i32;
        let u = (z - zb as f32) / span;
        let r = reach * spread(p.crown, u);
        let (c, w) = at(zi);
        if lumps {
            tier(p, zi, r, step, (c, w), side, h, h >= 30.0 && u < 0.35, rng, t);
        } else {
            whorl(p, zi, r, u, (c, w), side, h, rng, t);
        }
        // (A crooked one's long limbs go one way, then the other.)
        side += if uneven { 2 } else { 1 + (rng.f() * 2.0) as usize };
        // (Closer towards the top.)
        z += step * (0.75 + 0.5 * rng.f()) * (1.12 - if lumps { 0.42 } else { 0.17 } * u);
    }
    // The top.
    let ((cx, cy), _) = at(zt);
    if uneven {
        // (Rounded over.)
        shelf(p, zt - 1, 2.3, (cx, cy), rng, t);
        for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            if (dx, dy) == (0, 0) || rng.f() < 0.7 {
                t.leaf((cx + dx, cy + dy, zt + 1));
            }
        }
    } else {
        cap(zt, spike, (cx, cy), rng, t);
        if p.crown == Crown::Round {
            crest(zt, (cx, cy), reach, rng, t);
        }
    }
    // Now and then a dead stub on a long bare bole, a log out from it.
    for z in 4..zb - 3 {
        if rng.f() < 0.035 {
            let ((cx, cy), w) = at(z);
            let (dx, dy) = SIDES4[(rng.f() * 4.0) as usize % 4];
            let (ox, oy) = (if dx > 0 { w - 1 + dx } else { dx }, if dy > 0 { w - 1 + dy } else { dy });
            t.log((cx + ox, cy + oy, z), if dx != 0 { 0 } else { 1 });
        }
    }
}

/// A young conifer's crown, from `zb` to its trunk's top `zt` and `spike`
/// over it: a few plates of leaves a block or two thick, the lowest the
/// widest, each out to one side of the trunk and the next to the other, the
/// trunk bare between them, and a small cap.
fn plates(p: &TreeParams, h: f32, (zb, zt, spike): (i32, i32, i32), reach: f32, foot: (i32, i32), rng: &mut Rng, t: &mut Laid) {
    // (A lodgepole pine's is one slim clump.)
    let slim = p.crown == Crown::Weeping && p.start > 0.3;
    // (A cedar's or a small pine's are up to three thick, a block apart, as
    // those of the slimmest spruce.)
    let full = (p.length >= 0.1 && h >= 8.5) || p.length <= 0.015;
    let span = (zt - zb).max(1) as f32;
    let mut z = zb;
    let mut first = true;
    let mut way = rng.f() * TAU;
    while z < zt - if first { 0 } else if full { 1 } else { 2 } {
        let u = (z - zb) as f32 / span;
        let r = (reach * (1.0 - if full { 0.6 } else { 0.75 } * u) + 0.35 * rng.s()).max(1.0);
        let thick = if full { 2 + (rng.f() < 0.7) as i32 } else if slim || first || rng.f() < 0.7 { 2 } else { 1 };
        // A side of it missing now and then, an edge a leaf farther out.
        let sparse = p.leaf_density <= 0.92;
        let gone = (rng.f() < if sparse { 0.6 } else { 0.35 } * if first { 0.5 } else { 1.0 }).then(|| rng.f() * TAU);
        let far = rng.f() * TAU;
        way += PI * (0.7 + 0.6 * rng.f());
        let off = if slim { 0.0 } else { (0.35 + 0.55 * rng.f()).min(r - 0.9) };
        for l in 0..thick {
            let rl = r - if l > 0 && rng.f() < 0.5 { 0.55 * l as f32 } else { 0.0 };
            // (Its rows a little aside of one another too.)
            let c = if slim { [0.0; 2] } else { [way.cos() * off + 0.3 * rng.s(), way.sin() * off + 0.3 * rng.s()] };
            for x in -5i32..=5 {
                for y in -5i32..=5 {
                    let (dx, dy) = (x as f32 - c[0], y as f32 - c[1]);
                    let d = (dx * dx + dy * dy).sqrt();
                    let th = dy.atan2(dx);
                    let out = 0.45 * (th - far).cos();
                    if d > rl + 0.35 + out.max(0.0) || gone.is_some_and(|g| d > 0.5 && (th - g).cos() > 0.45) {
                        continue;
                    }
                    t.leaf((foot.0 + x, foot.1 + y, z + l));
                }
            }
        }
        first = false;
        // (A cedar's close up into a column now and then.)
        z += thick + if slim || (full && p.gravity >= 0.45 && rng.f() < 0.6) { 0 } else { 1 + (!full && h > 12.0 && rng.f() < 0.35) as i32 };
    }
    cap(zt, spike, foot, rng, t);
}

/// A seedling up to six blocks tall: a log or two, and a small pyramid of
/// leaves from the first block up.
fn sapling(p: &TreeParams, h: f32, reach: f32, foot: (i32, i32), rng: &mut Rng, t: &mut Laid) {
    let top = (h.round() as i32 - 1).max(1);
    for z in 0..top {
        t.log((foot.0, foot.1, z), 2);
    }
    if p.crook >= 0.1 && top > 2 {
        // (A cedar's or a yew's is a lopsided sprig.)
        let d = SIDES4[if rng.f() < 0.5 { 1 } else { 3 }];
        for z in 1..=top {
            let (a, b) = if z * 2 > top { (d, z > 1) } else { ((-d.0, -d.1), z == 1) };
            if b {
                t.leaf((foot.0 + a.0, foot.1 + a.1, z));
            }
            if rng.f() < 0.4 {
                t.leaf((foot.0 + d.1, foot.1 + d.0, z));
            }
        }
        t.leaf((foot.0, foot.1, top));
        t.leaf((foot.0 + d.0, foot.1 + d.1, top));
        return;
    }
    let lean = [rng.s() * 0.4, rng.s() * 0.4];
    for z in 1..=top {
        // (Five across at its foot, then three, then one.)
        let s = (top - z) as f32;
        let r = if top == 1 { 2.2 } else { (0.35 + s * if top > 3 { 0.72 } else { 0.95 }).min(reach.min(2.0) + 0.4) };
        for x in -3i32..=3 {
            for y in -3i32..=3 {
                let d = ((x as f32 - lean[0]).powi(2) + (y as f32 - lean[1]).powi(2)).sqrt();
                if d <= r * (0.93 + 0.14 * rng.f()) {
                    t.leaf((foot.0 + x, foot.1 + y, z));
                }
            }
        }
    }
    t.leaf((foot.0, foot.1, top));
}

/// The tip of a conifer whose trunk's highest block is at `zt`: leaves round
/// its last logs and `spike` over it, sometimes longer down one side.
fn cap(zt: i32, spike: i32, (cx, cy): (i32, i32), rng: &mut Rng, t: &mut Laid) {
    for z in 1..=spike {
        t.leaf((cx, cy, zt + z));
    }
    let side = (rng.f() * 4.0) as usize % 4;
    let lopsided = rng.f() < 0.35;
    for (k, (dx, dy)) in SIDES4.into_iter().enumerate() {
        // (As far all round, or down one side and a neighbour, its highest log
        // alone covered on the others.)
        let (hi, lo) = if !lopsided { (zt - (rng.f() < 0.25) as i32, zt - 1 - (rng.f() < 0.35) as i32) } else if k == side { (zt + 1, zt - 2) } else if k == (side + 1) % 4 { (zt, zt - 1) } else { (zt, zt - (rng.f() < 0.5) as i32) };
        for z in lo..=hi {
            t.leaf((cx + dx, cy + dy, z));
        }
    }
    if rng.f() < 0.5 {
        let (dx, dy) = [(1, 1), (1, -1), (-1, 1), (-1, -1)][side];
        t.leaf((cx + dx, cy + dy, zt - 1));
        t.leaf((cx + dx, cy + dy, zt));
    }
}

/// Two pads of leaves just under the tip of a pine whose trunk's highest
/// block is at `zt`, one out to each side: longer on one with long limbs.
fn crest(zt: i32, c: (i32, i32), reach: f32, rng: &mut Rng, t: &mut Laid) {
    let way = (rng.f() * 4.0) as usize;
    let r = if reach >= 4.5 { 2 } else { 1 };
    for l in 0..2 {
        let d = SIDES4[(way + 2 * l) % 4];
        let z = zt - 1 - 2 * l as i32;
        for a in -1..=r {
            for b in -1..=1 {
                if b != 0 && (a == r || a == -1) && rng.f() < 0.5 {
                    continue;
                }
                let (x, y) = side_cell(c, 1, d, a, b);
                t.leaf((x, y, z));
                if rng.f() < 0.8 {
                    t.leaf((x, y, z + 1));
                }
            }
        }
    }
}

/// A collar of leaves round a trunk `w` logs wide at `foot`, against each of
/// its sides, one or two high at `z` and three on a `full` crown, a block
/// farther out on its longest `side`.
fn collar(z: i32, r: f32, (foot, w): ((i32, i32), i32), side: usize, full: bool, rng: &mut Rng, t: &mut Laid) {
    for (k, d) in SIDES4.into_iter().enumerate() {
        let main = k == side % 4;
        if !main && rng.f() < 0.22 {
            continue;
        }
        let up = z + (rng.f() < 0.25) as i32;
        let two = main || rng.f() < 0.5;
        for b in 0..w {
            let (x, y) = side_cell(foot, w, d, 1, b);
            t.leaf((x, y, up));
            if two {
                t.leaf((x, y, up + 1));
            }
            if two && full {
                t.leaf((x, y, up - 1));
            }
            if main && rng.f() < r - 0.6 {
                let (x, y) = side_cell(foot, w, d, 2, b);
                t.leaf((x, y, up));
            }
        }
    }
}

/// One tier of a conifer's crown at height `z`, `u` of the way up it: two to
/// four boughs out from the trunk at `foot`, `w` logs wide, the longest `r`
/// blocks out on side `side`, the next across from it, those between
/// shorter, each at a height of its own, so that the tier is lopsided and
/// the trunk shows round it. They are level and thick towards the top and on
/// a young tree (`h` tall); a drooping species' long ones hang.
#[allow(clippy::too_many_arguments)]
fn whorl(p: &TreeParams, z: i32, r: f32, u: f32, (foot, w): ((i32, i32), i32), side: usize, h: f32, rng: &mut Rng, t: &mut Laid) {
    let full = young(p, h);
    if r < 1.5 {
        return collar(z, r, (foot, w), side, full, rng, t);
    }
    let ways = [0, 2, 1, 3].map(|o| SIDES4[(side + o) % 4]);
    if p.gravity >= 0.5 && r >= 4.0 {
        for (k, d) in ways.into_iter().enumerate() {
            if k == 3 && rng.f() < 0.35 {
                continue;
            }
            let len = r * if k == 0 { 0.95 + 0.25 * rng.f() } else { 0.6 + 0.45 * rng.f() };
            let dz = if k == 0 { 0 } else { (rng.s() * 1.6).round() as i32 };
            skirt(z + 1 + dz, (foot, w), d, (len.round() as i32).max(2), rng, t);
        }
        return;
    }
    let top = u > 0.45;
    // (A pine's or a Douglas-fir's are longer, and level.)
    let pine = p.crown == Crown::Round;
    let thick = rng.f() < if full { 0.9 } else if top { 0.75 } else if h >= 30.0 { 0.5 } else { 0.2 };
    let third = if rng.f() < 0.5 { 2 } else { -1 };
    // (Some tiers are shorter than others, never the lowest.)
    let r = r * if pine { 1.25 } else { 1.12 } * if u > 0.12 { 0.78 + 0.32 * rng.f() } else { 1.05 };
    let heights: &[i32] = if top || full { &[0, 0, 0, 1] } else if pine { &[0, 0, 0, 1, -1, 1] } else { &[-2, -1, -1, 0, 0, 1, 1, 2] };
    for (k, d) in ways.into_iter().enumerate() {
        let none = if full { 0.05 } else if k == 2 { if top { 0.05 } else { 0.15 } } else if top { 0.1 } else { 0.4 };
        if k >= 2 && rng.f() < none {
            continue;
        }
        let len = r * match k { 0 => 0.95 + 0.25 * rng.f(), 1 => 0.75 + 0.4 * rng.f(), _ => 0.5 + 0.45 * rng.f() } - 0.2;
        let dz = if k == 0 { 0 } else { heights[(rng.f() * heights.len() as f32) as usize % heights.len()] };
        let more = thick && rng.f() < if k < 2 && top { 1.0 } else if k < 2 || full { 0.88 } else { 0.6 };
        bough(p, z + dz, (foot, w), d, (len.round() as i32).max(1), if more { third } else { 0 }, rng, t);
    }
}

/// A bough as a builder lays one: out from side `d` of the trunk, `len`
/// blocks past its bark, two rows of leaves three to five blocks across, one
/// a step short of the other: over it where it droops, its end a row lower
/// still; or hung under it; or a pad. A third row goes `third` rows from it
/// (0: none), and a log inside a long one.
#[allow(clippy::too_many_arguments)]
fn bough(p: &TreeParams, z: i32, (foot, w): ((i32, i32), i32), d: (i32, i32), len: i32, third: i32, rng: &mut Rng, t: &mut Laid) {
    let half = if len >= 6 || (len >= 5 && rng.f() < 0.45) { 2 } else { 1 };
    // (An edge of it drawn in now and then.)
    let (mut b0, mut b1) = (-half, w - 1 + half);
    if rng.f() < 0.45 {
        if rng.f() < 0.5 {
            b0 += 1;
        } else {
            b1 -= 1;
        }
    }
    let row = |z: i32, from: i32, to: i32, slim: bool, rng: &mut Rng, t: &mut Laid| {
        if z < 1 {
            return;
        }
        let (mut lo, mut hi) = (b0, b1);
        if slim && hi - lo >= 2 && rng.f() < 0.6 {
            if rng.f() < 0.5 {
                lo += 1;
            } else {
                hi -= 1;
            }
        }
        for a in from..=to {
            for b in lo..=hi {
                // (Its outer corners cut.)
                if a == to && to >= 3 && hi - lo >= 2 && (b == lo || b == hi) && rng.f() < 0.45 {
                    continue;
                }
                let (x, y) = side_cell(foot, w, d, a, b);
                t.leaf((x, y, z));
            }
        }
    };
    // (Its leaves come round beside a thick trunk.)
    let near = if w > 1 && rng.f() < 0.5 { 1 - w } else { 1 };
    let droops = 0.2 + p.gravity;
    let kind = rng.f();
    let step = if len < 4 || rng.f() < 0.6 { 1 } else { 2 };
    if len <= 1 {
        row(z, near, 1, false, rng, t);
        let over = if rng.f() < 0.5 { 1 } else { -1 };
        row(z + over, 1, 1, true, rng, t);
    } else if kind < droops {
        let tip = len >= 4 && rng.f() < 0.45;
        row(z + 1, near, len - step - tip as i32, true, rng, t);
        row(z, 1, len - tip as i32, false, rng, t);
        if tip {
            let from = len - 1 - (rng.f() < 0.4) as i32;
            row(z - 1, from, len, true, rng, t);
        }
    } else if kind < droops + (1.0 - droops) * 0.5 {
        row(z, near, len, false, rng, t);
        let from = (1 + (rng.f() * 2.0) as i32).min(len - step);
        row(z - 1, from, len - step, true, rng, t);
    } else {
        row(z, near, len, false, rng, t);
        let to = len - (rng.f() < 0.6) as i32;
        row(z + 1, near, to, true, rng, t);
    }
    if third != 0 {
        let to = (len - 1 - (rng.f() < 0.5) as i32).max(1);
        row(z + third, near, to, true, rng, t);
    }
    // A leaf standing out of it.
    if rng.f() < 0.2 {
        let a = 1 + (rng.f() * len as f32) as i32;
        let b = b0 + (rng.f() * (b1 - b0 + 1) as f32) as i32;
        let up = z + if rng.f() < 0.5 { 2 } else { -1 };
        if up >= 1 {
            let (x, y) = side_cell(foot, w, d, a, b);
            t.leaf((x, y, up));
        }
    }
    // (Only where leaves hide it on both sides.)
    if z >= 1 && len >= 3 && b0 < 0 && b1 > w - 1 && rng.f() < 0.7 {
        for a in 1..=(len + 1) / 2 {
            let (x, y) = side_cell(foot, w, d, a, 0);
            t.log((x, y, z), if d.0 != 0 { 0 } else { 1 });
        }
    }
}

/// A long limb that hangs, as an old cedar's: from `z` down in steps, out
/// from side `d` of the trunk and `len` blocks past its bark, three to five
/// across and two or three rows of leaves thick, its end ragged, with a log
/// inside.
fn skirt(z: i32, (foot, w): ((i32, i32), i32), d: (i32, i32), len: i32, rng: &mut Rng, t: &mut Laid) {
    let slope = 0.25 + 0.35 * rng.f();
    let half = if len >= 5 && rng.f() < 0.6 { 2 } else { 1 };
    let (mut b0, mut b1) = (-half, w - 1 + half);
    if rng.f() < 0.5 {
        if rng.f() < 0.5 {
            b0 += 1;
        } else {
            b1 -= 1;
        }
    }
    let drop = |a: i32| ((a - 1) as f32 * slope) as i32;
    let ends: Vec<i32> = (b0..=b1).map(|b| len - if b == b0 || b == b1 { (rng.f() * 2.4) as i32 } else { 0 }).collect();
    for (b, end) in (b0..=b1).zip(ends) {
        for a in 1..=end {
            let thick = 2 + (a * 4 > len && rng.f() < if len >= 6 { 0.65 } else { 0.4 }) as i32;
            let (x, y) = side_cell(foot, w, d, a, b);
            for z in (z - drop(a) - thick + 1).max(1)..=z - drop(a) {
                t.leaf((x, y, z));
            }
        }
    }
    if rng.f() < 0.6 {
        for a in 1..=(len + 1) / 2 {
            let (x, y) = side_cell(foot, w, d, a, 0);
            t.log((x, y, z - 1 - drop(a)), if d.0 != 0 { 0 } else { 1 });
        }
    }
}

/// One tier of a slim spruce's crown or a yew's at height `z`, its longest
/// limb `r` blocks out from the trunk at `foot`, `w` logs wide: two to four
/// limbs out from its sides, most at one height, thicker on a young tree (`h`
/// tall). `step` blocks to the next tier; `side` the way its longest limb
/// points; `low`, on an old tree, more of them hanging.
#[allow(clippy::too_many_arguments)]
fn tier(p: &TreeParams, z: i32, r: f32, step: f32, (foot, w): ((i32, i32), i32), side: usize, h: f32, low: bool, rng: &mut Rng, t: &mut Laid) {
    let full = young(p, h);
    if r < 1.5 {
        return collar(z, r, (foot, w), side, full, rng, t);
    }
    // (Two on a crooked tree, as a yew.)
    let loose = p.crook >= 0.3;
    let n = if loose { 2 } else { 3 + (rng.f() < 0.4) as usize - (step >= 3.6 && rng.f() < 0.35) as usize };
    // The longest, the one across from it, then those between.
    let order = if rng.f() < 0.8 { [0, 2, 1, 3] } else { [0, 1, 3, 2] };
    for (k, o) in order.into_iter().take(n).enumerate() {
        let len = r * if loose { if k == 0 { 1.15 + 0.25 * rng.f() } else { 0.3 + 0.25 * rng.f() } } else if k == 0 { 0.95 + 0.25 * rng.f() } else { 0.55 + 0.5 * rng.f() };
        let dz = if loose {
            if k == 0 { 0 } else { [-2, 2, -1][(rng.f() * 3.0) as usize % 3] }
        } else if k == 0 || rng.f() < if step < 4.0 { 0.7 } else { 0.4 } {
            0
        } else {
            let far = 1 + (step >= 4.8 && rng.f() < 0.5) as i32;
            if rng.f() < 0.55 { far } else { -far }
        };
        let hangs = p.gravity >= 0.45 || (low && rng.f() < 0.6);
        let layers = if p.leaf_size >= 1.6 || (full && rng.f() < 0.65) { 3 } else { 2 };
        limb(p, z + dz, (foot, w), SIDES4[(side + o) % 4], (len.round() as i32).max(1), hangs, layers, rng, t);
    }
    // A wide tier fills out between its limbs.
    if r >= 3.0 {
        for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            if rng.f() < 0.45 {
                let k = ((r * (0.45 + 0.2 * rng.f())).round() as i32).max(1);
                let zz = z + (rng.f() * 2.0) as i32;
                for a in 1..=k {
                    for b in 1..=k {
                        if a + b > k + 1 + k / 2 {
                            continue;
                        }
                        let (x, y) = (if dx > 0 { foot.0 + w - 1 + a } else { foot.0 - a }, if dy > 0 { foot.1 + w - 1 + b } else { foot.1 - b });
                        t.leaf((x, y, zz));
                        if a < k && b < k {
                            t.leaf((x, y, zz + 1));
                        }
                    }
                }
            }
        }
    }
}

/// The column `a` blocks out from side `d` of a trunk `w` wide at `foot`
/// (0 and under: beside it), `b` blocks along that side.
fn side_cell(foot: (i32, i32), w: i32, d: (i32, i32), a: i32, b: i32) -> (i32, i32) {
    match d {
        (1, _) => (foot.0 + w - 1 + a, foot.1 + b),
        (-1, _) => (foot.0 - a, foot.1 + b),
        (_, 1) => (foot.0 + b, foot.1 + w - 1 + a),
        _ => (foot.0 + b, foot.1 - a),
    }
}

/// A limb of such a tier: out from side `d` of the trunk, `len` blocks past
/// its bark, a slab of leaves three to five blocks across with its outer
/// corners cut, a second a step shorter over it (and a third, of three
/// `layers`), its tip drooping, all of it where it `hangs`, a leaf standing
/// out of it here and there, and a log inside a long one.
#[allow(clippy::too_many_arguments)]
fn limb(p: &TreeParams, z: i32, (foot, w): ((i32, i32), i32), d: (i32, i32), len: i32, hangs: bool, layers: usize, rng: &mut Rng, t: &mut Laid) {
    let half = if len >= 6 || (len >= 4 && rng.f() < 0.55) { 2 } else { 1 };
    // Its edges along the trunk's side, one drawn in now and then.
    let (mut b0, mut b1) = (-half, w - 1 + half);
    if rng.f() < 0.5 {
        if rng.f() < 0.5 {
            b0 += 1;
        } else {
            b1 -= 1;
        }
    }
    // (Its leaves come round beside the trunk, sometimes behind it.)
    let a0 = if rng.f() < 0.65 { 1 - w } else { 1 };
    let axis = if d.0 != 0 { 0 } else { 1 };
    let put = |a: i32, b: i32, z: i32, t: &mut Laid| {
        let (x, y) = side_cell(foot, w, d, a, b);
        t.leaf((x, y, z));
    };
    let loose = (1.0 - p.leaf_density).max(0.0) * 0.3;
    // (A long limb that hangs comes down in steps.)
    let sag = if hangs && len >= 4 { 2 + (rng.f() * 2.0) as i32 + (len >= 5) as i32 } else { 99 };
    // Its layers, each ending a step short of the other or level with it.
    let mut ends = [len; 3];
    ends[1] -= if rng.f() < 0.45 { 0 } else if len < 4 || rng.f() < 0.65 { 1 } else { 2 };
    if rng.f() < 0.25 {
        ends.swap(0, 1);
    }
    ends[2] = ends[1] - (rng.f() < 0.6) as i32;
    let (mut lo, mut hi) = (b0, b1);
    for (l, &end) in ends.iter().enumerate().take(layers) {
        for a in a0..=end {
            for b in lo..=hi {
                let corner = a == end && (b == lo || b == hi) && hi > lo + 1;
                let rim = a == end || b == lo || b == hi;
                if (corner && rng.f() < 0.4) || (rim && a > 1 && rng.f() < loose) {
                    continue;
                }
                put(a, b, z + l as i32 - (a - 1).max(0) / sag, t);
            }
        }
        // (The one over it narrower at one side now and then.)
        if hi - lo >= 2 && rng.f() < 0.45 {
            if rng.f() < 0.5 {
                lo += 1;
            } else {
                hi -= 1;
            }
        }
    }
    // The tip drooping under it, a block or two of it.
    if len >= 3 && rng.f() < p.gravity {
        let from = len - (rng.f() < 0.5) as i32;
        let (l, h) = if b1 - b0 >= 2 && rng.f() < 0.6 { (b0 + 1, b1 - (rng.f() < 0.4) as i32) } else { (b0, b1 - 1) };
        for a in from..=len {
            for b in l..=h {
                put(a, b, z - 1 - (a - 1).max(0) / sag, t);
            }
        }
    }
    // A leaf standing out of it.
    if rng.f() < 0.25 {
        let b = b0 + (rng.f() * (b1 - b0 + 1) as f32) as i32;
        if rng.f() < 0.6 {
            put(len + 1, b, z, t);
        } else {
            let a = 1 + (rng.f() * len as f32) as i32;
            put(a, if rng.f() < 0.5 { b0 - 1 } else { b1 + 1 }, z, t);
        }
    }
    if len >= 3 && rng.f() < 0.8 {
        for a in 1..=(len + 1) / 2 {
            let (x, y) = side_cell(foot, w, d, a, 0);
            t.log((x, y, z - (a - 1) / sag), axis);
        }
    }
}

/// A pad of a mountain pine's crown: a rounded slab of leaves round `c`, `q`
/// blocks out and `thick` rows from `z0` up, its top row, and the foot of a
/// thick one, up to a step in.
fn pad(c: (f32, f32), z0: i32, thick: i32, q: f32, rng: &mut Rng, t: &mut Laid) {
    let n = q.ceil() as i32 + 1;
    let (a, b) = (rng.f() * TAU, 0.05 + 0.09 * rng.f());
    let (over, under) = (0.9 * rng.f(), 1.1 * rng.f());
    let (x0, y0) = (c.0.round() as i32, c.1.round() as i32);
    for l in 0..thick {
        let r = q - if l == thick - 1 { over } else { 0.0 } - if l == 0 && thick > 2 { under } else { 0.0 };
        for x in x0 - n..=x0 + n {
            for y in y0 - n..=y0 + n {
                let (dx, dy) = (x as f32 - c.0, y as f32 - c.1);
                let rim = r * (1.0 + b * (2.0 * dy.atan2(dx) - a).cos());
                if (dx.abs().powf(2.4) + dy.abs().powf(2.4)).powf(1.0 / 2.4) <= rim {
                    t.leaf((x, y, z0 + l));
                }
            }
        }
    }
}

/// The crown of a bushy high-mountain pine from `zb` to over the trunk's top
/// `zt`, `reach` blocks out from its bark: a thick core, and all round it
/// pads of leaves one to four rows high, each at a height of its own and some
/// farther out, so that its sides are ledges with the dark between them; a
/// small cap over it, off the middle.
fn bush(foot: (i32, i32), zb: i32, zt: i32, reach: f32, rng: &mut Rng, t: &mut Laid) {
    let tall = (zt + 1 - zb).max(1) as f32;
    let wide = reach + 0.5;
    let body = |u: f32| if u < 0.32 { 0.6 + 0.4 * u / 0.32 } else { 1.0 - 0.4 * ((u - 0.7) / 0.3).max(0.0).powi(2) };
    let at = |a: f32, d: f32| (foot.0 as f32 + a.cos() * d, foot.1 as f32 + a.sin() * d);
    for z in zb..zt {
        let r = wide * body(((z - zb) as f32 + 0.5) / tall) * 0.56;
        let n = r.ceil() as i32;
        for x in -n..=n {
            for y in -n..=n {
                if ((x * x + y * y) as f32).sqrt() <= r {
                    t.leaf((foot.0 + x, foot.1 + y, z));
                }
            }
        }
    }
    let n = ((tall * 1.1).round() as usize).max(5);
    let mut way = rng.f() * TAU;
    for k in 0..n {
        let u = (k as f32 + 0.5) / n as f32;
        let z = zb as f32 + (tall - 1.5) * u + 0.6 * rng.s();
        let r = wide * body(u);
        let q = r * (0.5 + 0.17 * rng.f());
        let thick = [1, 2, 2, 2, 3, 3, 4][(rng.f() * 7.0) as usize % 7];
        let d = r - q + if rng.f() < 0.35 { 1.7 } else { 0.0 } - 0.7 * rng.f();
        pad(at(way, d), (z.floor() as i32).min(zt + 1 - thick).max(zb), thick, q, rng, t);
        way += 2.4 + 0.55 * rng.s();
    }
    let a = rng.f() * TAU;
    let q = wide * (0.42 + 0.12 * rng.f());
    pad(at(a, 1.1), zt - 1, 2, q, rng, t);
}

/// The crown of a small mountain pine of several stems, from `zb` to over the
/// stem's top `zt`: slabs of leaves two rows high, a row of bare stem between
/// them, each out to one side of the stem and more or less the way `out`,
/// and a small cap.
fn slabs(foot: (i32, i32), (zb, zt): (i32, i32), reach: f32, out: f32, rng: &mut Rng, t: &mut Laid) {
    let span = (zt - zb).max(1) as f32;
    let at = |a: f32, d: f32| (foot.0 as f32 + a.cos() * d, foot.1 as f32 + a.sin() * d);
    let (mut z, mut side) = (zb as f32, -1.2);
    while z < zt as f32 - 1.4 {
        let r = ((reach + 0.4) * (1.0 - 0.32 * (z - zb as f32) / span)).max(2.0);
        let a = out + side + 0.5 * rng.s();
        let d = r * (0.3 + 0.25 * rng.f());
        pad(at(a, d), z.round() as i32, 2, r, rng, t);
        z += 3.0 + 0.35 * rng.s();
        side = -side;
    }
    let a = out + PI * rng.f();
    pad(at(a, 0.8), zt - 1, 2, (reach * 0.6).max(1.8), rng, t);
}

/// The round top of a yew: leaves all round the trunk, two high, its rim
/// lobed and its upper layer a step in.
fn shelf(p: &TreeParams, z: i32, r: f32, foot: (i32, i32), rng: &mut Rng, t: &mut Laid) {
    let (a1, a2) = (rng.f() * TAU, rng.f() * TAU);
    let (k1, k2) = (0.08 + 0.12 * rng.f(), 0.06 + 0.08 * rng.f());
    let inset = 0.3 + 0.8 * rng.f();
    let n = r.ceil() as i32 + 2;
    for x in -n..=n {
        for y in -n..=n {
            let (dx, dy) = (x as f32, y as f32);
            let d = (dx * dx + dy * dy).sqrt();
            let th = dy.atan2(dx);
            let rim = (r + 0.5) * (1.0 + k1 * (th - a1).cos() + k2 * (2.0 * th - a2).cos());
            let loose = d > rim - 1.0 && rng.f() > p.leaf_density;
            if d <= rim && !loose {
                t.leaf((foot.0 + x, foot.1 + y, z));
            }
            if d <= rim - inset && !loose {
                t.leaf((foot.0 + x, foot.1 + y, z + 1));
            }
        }
    }
}

// ------------------------------------------------------------ broadleaf --

/// Logs from `a` to `b`, one a step, corner to corner where they climb out,
/// as a builder lays a limb; `stout`, each touching the one before by a
/// face, for a heavier one.
fn branch(a: V, b: V, stout: bool, t: &mut Laid) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let n = d.iter().fold(0.0f32, |m, v| m.max(v.abs())).ceil().max(1.0) as i32;
    let at = |s: f32| [0, 1, 2].map(|k| (a[k] + d[k] * s).floor() as i32);
    // Along the way it goes most: up, unless it lies nearly flat.
    let main = if d[2].abs() * 1.6 >= d[0].abs().max(d[1].abs()) { 2 } else if d[0].abs() >= d[1].abs() { 0 } else { 1 };
    let mut cur = at(0.0);
    t.log((cur[0], cur[1], cur[2]), main);
    for i in 1..=n {
        let k = at(i as f32 / n as f32);
        if stout {
            // (Up first, then out, the way a limb rises from what holds it.)
            for ax in [2usize, 0, 1] {
                while cur[ax] != k[ax] {
                    cur[ax] += (k[ax] - cur[ax]).signum();
                    t.log((cur[0], cur[1], cur[2]), main);
                }
            }
        } else {
            cur = k;
            t.log((k[0], k[1], k[2]), main);
        }
    }
}

/// Leaves round the logs from `z0` up: against most of their sides, over some
/// of their edges, so that the wood shows between them. `thick`, how many.
fn clad(z0: i32, thick: f32, seed: u64, t: &mut Laid) {
    let logs: Vec<Key> = t.wood.keys().copied().filter(|k| k.2 >= z0).collect();
    for (x, y, z) in logs {
        for dx in -1i32..=1 {
            for dy in -1i32..=1 {
                for dz in -1i32..=1 {
                    let share = match dx.abs() + dy.abs() + dz.abs() {
                        1 => if dz < 0 { 0.4 } else { 0.85 },
                        2 => 0.42,
                        _ => 0.0,
                    };
                    let k = (x + dx, y + dy, z + dz);
                    if hash3(k.0, k.1, k.2, seed ^ 0xC1AD) < share * thick {
                        t.leaf(k);
                    }
                }
            }
        }
    }
}

/// Some of the limbs' wood from `z0` up uncovered, the leaves drawn aside
/// where they lie at most `most` deep over it: a builder lets it show.
fn uncover(z0: i32, most: i32, seed: u64, t: &mut Laid) {
    let mut logs: Vec<Key> = t.wood.keys().copied().filter(|k| k.2 >= z0).collect();
    logs.sort_unstable();
    for k in logs {
        if hash3(k.0.div_euclid(2), k.1.div_euclid(2), k.2.div_euclid(2), seed ^ 0x0FE2) > 0.36 {
            continue;
        }
        for (dx, dy) in SIDES4 {
            let at = |i: i32| (k.0 + dx * i, k.1 + dy * i, k.2);
            let deep = (1..=4).take_while(|&i| t.leaves.contains(&at(i))).count() as i32;
            if (1..=most).contains(&deep) && !t.wood.contains_key(&at(deep + 1)) {
                for i in 1..=deep {
                    t.leaves.remove(&at(i));
                }
            }
        }
    }
}

/// No wood to be seen in a crown from `z0` up: its logs covered on every side,
/// those over `z0` less than two leaves deep leaves too, and so are any then
/// cut off from the trunk.
fn bury(z0: i32, t: &mut Laid) {
    let logs: Vec<Key> = t.wood.keys().copied().filter(|k| k.2 >= z0).collect();
    for &(x, y, z) in &logs {
        for k in [(x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z), (x, y, z + 1), (x, y, z - 1)] {
            if k.2 >= z0 {
                t.leaf(k);
            }
        }
    }
    let full: HashSet<Key> = t.wood.keys().chain(&t.leaves).copied().collect();
    let deep = |(x, y, z): Key| (-2i32..=2).all(|dx| (-2i32..=2).all(|dy| (-2i32..=2).all(|dz| dx.abs() + dy.abs() + dz.abs() > 2 || full.contains(&(x + dx, y + dy, z + dz)))));
    t.wood.retain(|k, _| k.2 <= z0 || deep(*k));
    // (Each holds to the next by a corner at least.)
    let mut next: Vec<Key> = t.wood.keys().copied().filter(|k| k.2 <= z0).collect();
    let mut held: HashSet<Key> = next.iter().copied().collect();
    while let Some((x, y, z)) = next.pop() {
        for k in (0..27).map(|i| (x + i % 3 - 1, y + i / 3 % 3 - 1, z + i / 9 - 1)) {
            if t.wood.contains_key(&k) && held.insert(k) {
                next.push(k);
            }
        }
    }
    t.wood.retain(|k, _| held.contains(k));
    for k in logs {
        t.leaf(k);
    }
}

/// The edge of a crown from `z0` up frayed, more on a species of thin leaves:
/// some of its corners gone, sprays of a leaf or two hanging from its rim, a
/// leaf standing out of its side here and there.
fn fray(p: &TreeParams, z0: i32, t: &mut Laid) {
    let (seed, much) = (p.seed ^ 0xF4A7, (1.0 - p.leaf_density) * 3.6);
    let old = t.leaves.clone();
    let mut keys: Vec<Key> = old.iter().copied().filter(|k| k.2 >= z0).collect();
    keys.sort_unstable();
    for (x, y, z) in keys {
        let bare = |k: Key| !old.contains(&k) && !t.wood.contains_key(&k);
        let sides: Vec<(i32, i32)> = SIDES4.into_iter().filter(|d| bare((x + d.0, y + d.1, z))).collect();
        let (over, under) = (bare((x, y, z + 1)), bare((x, y, z - 1)));
        let v = hash3(x, y, z, seed);
        if sides.len() >= 2 && (over || under) && v < much * 1.5 {
            t.leaves.remove(&(x, y, z));
        } else if !sides.is_empty() && under {
            let w = hash3(x, y, z, seed ^ 0x51);
            for (l, share) in [(1, 1.1), (2, 0.4)] {
                if w < much * share {
                    t.leaf((x, y, z - l));
                }
            }
        } else if !sides.is_empty() && v > 1.0 - much * 0.3 {
            t.leaf((x + sides[0].0, y + sides[0].1, z));
        }
    }
}

/// A clump of leaves round `c`, `r` blocks out and `tall` up and down: a
/// rounded block with steep sides and a flat top and foot, lumpy as a
/// builder rounds one off, without stray holes.
fn clump(p: &TreeParams, c: V, r: f32, tall: f32, rng: &mut Rng, t: &mut Laid) {
    let seed = p.seed ^ (rng.f().to_bits() as u64) << 8;
    let (a1, a2) = (rng.f() * TAU, rng.f() * TAU);
    let (k1, k2) = (0.05 + 0.1 * rng.f(), 0.05 + 0.1 * rng.f());
    let (n, m) = (r.ceil() as i32 + 2, tall.ceil() as i32 + 1);
    let (cx, cy, cz) = (c[0].floor() as i32, c[1].floor() as i32, c[2].floor() as i32);
    for z in cz - m..=cz + m {
        let fz = ((z as f32 + 0.5 - c[2]) / tall).abs();
        if fz >= 1.0 {
            continue;
        }
        // (Its rim comes in at the top and the foot.)
        let level = (1.0 - fz.powf(2.6)).powf(0.55);
        let up = z as f32 + 0.5 > c[2];
        for x in cx - n..=cx + n {
            for y in cy - n..=cy + n {
                let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
                let th = dy.atan2(dx);
                let lump = 1.05 + 0.75 * (vnoise(x as f32 * 0.42, y as f32 * 0.42, z as f32 * 0.42, seed) - 0.5) + 0.6 * (vnoise(x as f32 * 0.95, y as f32 * 0.95, z as f32 * 0.3, seed ^ 0x57EA) - 0.5);
                // (Its columns stand out from one another by a block or so,
                // creased from top to foot.)
                let crease = (r * 0.5).min(1.7) * (hash3(x, y, z.div_euclid(5), seed ^ 0xC4EA) - 0.5);
                let rim = r * level * lump * (1.0 + k1 * (th - a1).cos() + k2 * (2.0 * th - a2).cos()) + crease;
                let d = (dx.abs().powf(2.15) + dy.abs().powf(2.15)).powf(1.0 / 2.15);
                // (Its columns end at heights of their own, over it and
                // under it.)
                let end = 0.94 + 0.95 * (vnoise(x as f32 * 0.8, y as f32 * 0.8, if up { 7.5 } else { 31.5 }, seed ^ 0xC01) - 0.5);
                if d > rim + 0.15 || fz > end.max(0.5 - d) {
                    continue;
                }
                // (Stray holes on a species of thin leaves alone.)
                if d > rim - 1.2 && hash3(x, y, z, seed ^ 0x6A95) < (0.88 - p.leaf_density) * 2.5 {
                    continue;
                }
                t.leaf((x, y, z));
            }
        }
    }
}

/// Whether a broadleaf is slim, its crown high on a bare stem: a birch, an
/// aspen, an alder, a poplar, a small cherry.
fn slim(p: &TreeParams) -> bool {
    p.crown != Crown::Umbrella && p.start >= 0.55
}

/// Whether a broadleaf `h` tall has the tall crown of a cottonwood.
fn towers(p: &TreeParams, h: f32) -> bool {
    p.crown == Crown::Umbrella && p.start >= 0.3 && (6..=8).contains(&p.branches) && h >= 18.0
}

/// A broadleaf `h` tall, of `stems` stems side by side; `twigs`, a small
/// one's wood in its leaves too.
fn broadleaf(p: &TreeParams, h: f32, stems: usize, twigs: bool, rng: &mut Rng, t: &mut Laid) {
    // (A vine maple forks at the ground, one lobe tall and one low; it is a
    // shrub while small.)
    if p.crook >= 0.25 && (0.6..0.7).contains(&p.length) {
        return if h >= 6.0 { fork(p, h, rng, t) } else { thicket(p, h, rng, t) };
    }
    if p.start < 0.3 && (0.45..0.6).contains(&p.length) && p.crook < 0.25 && h < 10.0 && stems == 1 {
        return thicket(p, h, rng, t);
    }
    if h < if p.crook >= 0.3 && p.trunk < 1.4 { 5.6 } else { 6.5 } && stems == 1 {
        return sprig(p, h, rng, t);
    }
    let turn = rng.s();
    // Where the crown starts, and how tall it is.
    let crown = if stems > 1 { stand(p, h, stems, turn, rng, t) } else { stem(p, h, twigs, rng, t) };
    t.fill();
    if h < 10.0 && stems == 1 {
        let forked = p.crook >= 0.3 && p.start >= 0.2;
        ruffle(p.length >= 0.28, forked, forked && p.start < 0.4, rng, t);
    }
    // Thin leaves: all along the limbs, the wood showing between them. Dense
    // ones: over all of a slim tree's, drawn aside from some of another grown
    // one's.
    let (zf, tall) = crown;
    if p.leaf_density < 0.87 {
        let heavy = p.trunk >= 1.4 && p.trunk < 1.75;
        if heavy && h >= 15.0 {
            return;
        }
        let (from, thick) = if heavy { (zf + tall * 0.35, 0.6) } else if p.branches > 8 && h >= 15.0 { (zf + tall * 0.2 + 1.0, 0.66) } else { (zf + 1.0, 0.66) };
        clad(from as i32, thick, p.seed, t);
    } else if slim(p) {
        if h >= 11.0 {
            fray(p, zf as i32 - 1, t);
        }
        bury(zf as i32 + 1, t);
    } else if towers(p, h) {
        fray(p, zf as i32 - 1, t);
    } else if h >= 15.0 {
        uncover((zf + tall * 0.2) as i32, if p.crown == Crown::Umbrella || stems > 1 { 3 } else { 2 }, p.seed, t);
    }
}

/// The crown of a small broadleaf, of a few blocks each way, made less of a
/// box: its top row left over one side alone, its foot drawn in on the other,
/// and on a `wide` one an arm of leaves a block or two out between them. The
/// lobes of a `forked` one stand out over its foot, and all of it may `lean`
/// towards the taller one, a block each two rows.
fn ruffle(wide: bool, forked: bool, lean: bool, rng: &mut Rng, t: &mut Laid) {
    let (lo, hi) = t.leaves.iter().fold((i32::MAX, i32::MIN), |m, k| (m.0.min(k.2), m.1.max(k.2)));
    if t.leaves.is_empty() || hi - lo < 2 {
        return;
    }
    let n = t.leaves.len() as f32;
    let (cx, cy) = (t.leaves.iter().map(|k| k.0 as f32).sum::<f32>() / n, t.leaves.iter().map(|k| k.1 as f32).sum::<f32>() / n);
    let a = rng.s() * 0.6 + if rng.f() < 0.5 { 0.0 } else { PI };
    let side = |k: &Key, a: f32| (k.0 as f32 - cx) * a.cos() + (k.1 as f32 - cy) * a.sin();
    let (over, under, turn) = (0.2 + 0.6 * rng.f(), 0.6 + 0.8 * rng.f(), 0.5 * rng.s());
    t.leaves.retain(|k| if k.2 == hi { side(k, a) > over } else { k.2 > lo || side(k, a + turn) < under });
    if forked {
        t.leaves.retain(|k| k.2 > lo + 1 || (k.0 as f32).hypot(k.1 as f32) < 1.5 + 0.8 * (k.2 - lo) as f32);
    }
    if lean {
        let way = if t.leaves.iter().filter(|k| k.2 == hi).map(|k| k.0).sum::<i32>() > 0 { 1 } else { -1 };
        let leaning = t.leaves.iter().map(|&(x, y, z)| (x + way * ((z - lo) / 2), y, z)).filter(|k| !t.wood.contains_key(k)).collect();
        t.leaves = leaning;
    }
    // The arm, from the leaves farthest out on the side the top row left.
    let (z, b) = (lo + 1 + (rng.f() * (hi - lo - 1) as f32) as i32, a + PI);
    let tip = t.leaves.iter().copied().filter(|k| k.2 == z).max_by(|k, l| side(k, b).total_cmp(&side(l, b)).then(k.cmp(l)));
    if let Some((x, y, _)) = tip.filter(|_| wide) {
        let dx = b.cos().signum() as i32;
        for i in 1..=1 + (rng.f() < 0.5) as i32 {
            t.leaf((x + dx * i, y, z));
            t.leaf((x + dx * (i - 1), y + if y as f32 > cy { -1 } else { 1 }, z));
        }
    }
}

/// A seedling up to six blocks tall: a log or two and one clump, wide and
/// low on a species that stays small.
fn sprig(p: &TreeParams, h: f32, rng: &mut Rng, t: &mut Laid) {
    let top = (h.round() as i32 - 1).max(1);
    let bare = if h >= 4.6 && p.start >= 0.45 { 2 } else { 1 }.min(top);
    for z in 0..top {
        t.log((0, 0, z), 2);
    }
    // (A seedling of a slender tree: a cross of leaves low on its stem, and
    // one block of them over another above.)
    if p.start <= 0.52 && p.length <= 0.26 && p.leaf_size < 2.5 {
        for (dx, dy) in SIDES4 {
            t.leaf((dx, dy, 1));
            if h >= 4.6 && rng.f() < 0.6 {
                t.leaf((dx, dy, 2));
            }
        }
        t.wood.remove(&(0, 0, top - 1));
        t.leaf((0, 0, top - 1));
        t.leaf((0, 0, top));
        return;
    }
    let small = p.height <= 11.0;
    let r = (p.length * h).max(p.leaf_size * 0.75).clamp(if small { 2.5 } else { 1.9 }, 3.4);
    let lean = [0.5 + rng.s() * 0.7, 0.5 + rng.s() * 0.7];
    for z in bare..=top {
        let s = (z - bare) as f32 / (top - bare).max(1) as f32;
        let r = r * (1.0 - 0.55 * (s - 0.5).max(0.0) / 0.5 - if small { 1.0 } else { 0.45 } * (0.35 - s).max(0.0));
        for x in -4i32..=4 {
            for y in -4i32..=4 {
                let d = ((x as f32 + 0.5 - lean[0]).powi(2) + (y as f32 + 0.5 - lean[1]).powi(2)).sqrt();
                if d <= r + 0.15 && (d < r - 0.7 || rng.f() < 0.85) {
                    t.leaf((x, y, z));
                }
            }
        }
    }
    t.leaf((0, 0, top));
}

/// Where a slim stem `h` long steps aside, and how: a block at a time, the way
/// it leans, `way` round, twice at most over its height and not low.
fn bends(h: f32, way: f32, many: bool, rng: &mut Rng) -> Vec<(i32, (i32, i32))> {
    let n = if h >= 25.0 { 1 + (rng.f() < 0.5) as usize } else { (rng.f() < if many && h >= 15.0 { 1.0 } else { 0.5 }) as usize };
    let (c, s) = (way.cos(), way.sin());
    let step = |i: usize| {
        // (The second along the other axis where it leans between the two.)
        let along = (c.abs() >= s.abs()) == (i == 0 || c.abs().min(s.abs()) < 0.38);
        let u = if n == 1 { 0.48 + 0.24 * rng.f() } else { 0.34 + 0.12 * rng.f() + 0.32 * i as f32 };
        ((h * u) as i32, if along { (c.signum() as i32, 0) } else { (0, s.signum() as i32) })
    };
    (0..n).map(step).collect()
}

/// A stem's log at the height `z`, on the column `at`, or aside of it from
/// there up where one of its `bends` is: the two side by side.
fn rise(at: &mut (i32, i32), z: i32, bends: &[(i32, (i32, i32))], t: &mut Laid) {
    for &(_, (dx, dy)) in bends.iter().filter(|b| b.0 == z && z > 0) {
        t.log((at.0, at.1, z), 2);
        *at = (at.0 + dx, at.1 + dy);
    }
    t.log((at.0, at.1, z), 2);
}

/// Several slim stems, `h` tall: from feet of their own two to four blocks
/// apart, each near straight, leaning out from the others, the first the
/// tallest, a crown of its own over each. Where the crowns start, and how tall
/// they are.
fn stand(p: &TreeParams, h: f32, stems: usize, turn: f32, rng: &mut Rng, t: &mut Laid) -> (f32, f32) {
    let top = h.round() - 1.0;
    let zf = (p.start.clamp(0.05, 0.85) * (0.75 + 0.25 * h / 25.0).min(1.0) * h).round().clamp(2.0, (top - 2.0).max(2.0));
    let crown = top + 1.0 - zf;
    let a0 = turn * 0.35 + if rng.f() < 0.5 { 0.0 } else { PI };
    let wide = (p.length * h).max(2.0).min(1.2 + h * 0.11);
    let grown = h >= 15.0;
    for s in 0..stems {
        let way = a0 + s as f32 * TAU / stems as f32 + if s == 0 { 0.0 } else { 0.3 * rng.s() };
        let foot = if s == 0 { 0.0 } else if grown { 2.6 + 1.3 * rng.f() } else { 1.6 + 0.6 * rng.f() };
        let high = if s == 0 { 1.0 } else { 0.7 + 0.2 * rng.f() };
        // (The others' crowns start a block lower or higher.)
        let zs = zf + if s == 0 || !grown { 0.0 } else { (2.4 * rng.f() - 0.9).round() };
        let tall = zf + crown * high - zs;
        let steps = bends(h * high, way, true, rng);
        let mut at = ((way.cos() * foot).round() as i32, (way.sin() * foot).round() as i32);
        for z in 0..=(zs + tall * 0.6) as i32 {
            rise(&mut at, z, &steps, t);
        }
        // Its crown, out over its side.
        let r = wide * if h < 25.0 { 0.86 } else { 0.8 } * (0.9 + 0.24 * rng.f());
        let aside = r * if grown { 0.4 } else { 0.15 };
        let c = [at.0 as f32 + 0.5 + way.cos() * aside, at.1 as f32 + 0.5 + way.sin() * aside];
        if h < 18.0 {
            clump(p, [c[0], c[1], zs + tall * 0.5], r, (tall * 0.5).max(1.6), rng, t);
            continue;
        }
        lobes(p, c, r * if h < 25.0 { 1.08 } else { 1.0 }, (zs, tall), way, rng, t);
        // A limb out of it to a lobe of its own, low to one side.
        let az = way + (0.8 + 1.1 * rng.f()) * if rng.f() < 0.5 { 1.0 } else { -1.0 };
        let q = r * (0.5 + 0.15 * rng.f());
        let d = r * (1.05 + 0.25 * rng.f());
        let end = [c[0] + az.cos() * d, c[1] + az.sin() * d, zs + q * 0.8 + tall * (0.05 + 0.3 * rng.f())];
        branch([at.0 as f32 + 0.5, at.1 as f32 + 0.5, zs + 1.0], end, false, t);
        clump(p, end, q, (q * (0.8 + 0.4 * rng.f())).max(1.2), rng, t);
    }
    (zf, crown)
}

/// The crown of one slim stem round `c`, `r` blocks out, `tall` over `foot`,
/// in three lobes one over another, each out to a side of its own.
fn lobes(p: &TreeParams, c: [f32; 2], r: f32, (foot, tall): (f32, f32), way: f32, rng: &mut Rng, t: &mut Laid) {
    let first = way + PI + 0.8 * rng.s();
    let round = if rng.f() < 0.5 { 1.0 } else { -1.0 };
    for (k, (share, out)) in [(0.92, 0.2), (0.74, 0.5), (0.6, 0.5)].into_iter().enumerate() {
        let q = r * share * (0.88 + 0.24 * rng.f());
        let d = r * out * (0.7 + 0.6 * rng.f());
        let az = first + round * k as f32 * 2.1 + 0.5 * rng.s();
        let half = (tall / 6.0 * (1.25 + 0.35 * rng.f())).max(1.5);
        let z = foot + tall * (k as f32 + 0.5) / 3.0 + 0.5 * rng.s();
        // (The last up to the top.)
        let z = if k == 2 { foot + tall - half } else { z };
        clump(p, [c[0] + az.cos() * d, c[1] + az.sin() * d, z.max(foot + half * 0.8)], q, half, rng, t);
    }
}

/// The tall crown of a cottonwood, `crown` tall over `base`: masses of leaves
/// one over another round its limbs, each at a limb's end, the highest near
/// the middle.
fn tower(p: &TreeParams, h: f32, base: V, crown: f32, rng: &mut Rng, t: &mut Laid) {
    // The way round of each, how far out of the crown's reach and how far up
    // it, how wide of that reach, and half its height of the crown's.
    const MASSES: [[f32; 5]; 10] = [
        [0.0, 0.0, 0.44, 0.36, 0.33],
        [0.1, 0.14, 0.87, 0.32, 0.13],
        [0.58, 0.45, 0.78, 0.32, 0.14],
        [0.95, 0.57, 0.65, 0.33, 0.14],
        [0.33, 0.52, 0.57, 0.36, 0.15],
        [0.7, 0.6, 0.5, 0.36, 0.15],
        [0.12, 0.56, 0.38, 0.35, 0.15],
        [0.47, 0.64, 0.3, 0.32, 0.13],
        [0.83, 0.48, 0.19, 0.34, 0.14],
        [0.27, 0.4, 0.1, 0.27, 0.1],
    ];
    let reach = p.length * h;
    let a0 = rng.s() * 0.4 + if rng.f() < 0.5 { 0.0 } else { PI };
    let lead = [base[0] + 0.9 * rng.s(), base[1] + 0.9 * rng.s(), base[2] + crown * 0.6];
    branch(base, lead, true, t);
    for [way, out, up, wide, half] in MASSES {
        let az = a0 + way * TAU + 0.25 * rng.s();
        let d = reach * out * (0.9 + 0.2 * rng.f());
        let q = (reach * wide * (0.9 + 0.2 * rng.f())).max(1.5);
        let tall = (crown * half * (0.9 + 0.25 * rng.f())).max(1.4);
        let c = [base[0] + az.cos() * d, base[1] + az.sin() * d, base[2] + crown * (up + 0.04 * rng.s())];
        if out > 0.3 {
            branch([base[0], base[1], base[2] + crown * (up - 0.4).max(0.0)], [c[0], c[1], c[2] - tall * 0.2], up > 0.5, t);
        }
        clump(p, c, q * 0.82, tall * 0.9, rng, t);
        // (Two lumps on it, one over its middle and one under.)
        let b = rng.f() * TAU;
        for (e, z) in [(b, 0.45), (b + 2.4, -0.4)] {
            clump(p, [c[0] + e.cos() * q * 0.5, c[1] + e.sin() * q * 0.5, c[2] + tall * z], q * 0.58, tall * 0.55, rng, t);
        }
    }
}

/// The crown of an old crooked tree, `crown` tall over `base`: heavy limbs
/// from low on its trunk, their bark in sight most of their way out and up,
/// the first with a large clump of leaves at its end, the second nearly
/// upright, the others lower round them; flat tufts of leaves along them, and
/// twigs that end in one.
fn heavy(p: &TreeParams, h: f32, base: V, crown: f32, rng: &mut Rng, t: &mut Laid) {
    // (Each one's knee, how far out and up, its end, which way round, and its
    // clump's size and how tall for it; then what of it is two logs thick: 1
    // the start of one that leans, 2 the lower half of an upright one.)
    const LIMBS: [([f32; 7], u8); 6] = [
        ([0.62, 0.3, 1.0, 0.6, 0.0, 1.4, 1.3], 1),
        ([-0.06, 0.5, -0.02, 0.93, 0.0, 0.55, 0.5], 2),
        ([0.2, 0.42, 0.72, 0.66, 0.47, 1.0, 0.75], 0),
        ([0.2, 0.36, 0.48, 0.46, 0.08, 0.62, 1.5], 0),
        ([0.26, 0.3, 0.6, 0.46, 0.3, 0.7, 0.9], 0),
        ([0.22, 0.36, 0.5, 0.56, 0.72, 0.65, 0.9], 0),
    ];
    let (reach, r) = (p.length * h, p.leaf_size * (0.55 + h / 50.0));
    let a0 = rng.s() * 0.35 + if rng.f() < 0.5 { 0.0 } else { PI };
    let thin = TreeParams { leaf_density: 0.74, ..p.clone() };
    for (k, ([o1, u1, o2, u2, way, q, tall], thick)) in LIMBS.into_iter().enumerate() {
        // (A younger one has every other of them.)
        if h < 23.0 && k % 2 == 1 {
            continue;
        }
        let az = a0 + way * TAU + 0.2 * rng.s();
        let (w, q) = ([az.cos(), az.sin()], q * r);
        let (tall, aside) = (tall * q, 0.9 * rng.s());
        let knee = [base[0] + w[0] * reach * o1 - w[1] * aside, base[1] + w[1] * reach * o1 + w[0] * aside, base[2] + crown * (u1 + 0.05 * rng.s())];
        let d = reach * o2 - q * 0.5;
        let end = [base[0] + w[0] * d, base[1] + w[1] * d, base[2] + crown * u2];
        branch(base, knee, true, t);
        branch(knee, end, true, t);
        if thick > 0 && h >= 23.0 {
            let (far, by) = match thick {
                1 => (0.5, [0.0, 0.0, 2.0]),
                _ if w[0].abs() > w[1].abs() => (1.0, [w[0].signum(), 0.0, 0.0]),
                _ => (1.0, [0.0, w[1].signum(), 0.0]),
            };
            branch([0, 1, 2].map(|i| base[i] + by[i]), [0, 1, 2].map(|i| base[i] + (knee[i] - base[i]) * far + by[i]), true, t);
        }
        clump(&thin, [end[0] + w[0] * q * 0.3, end[1] + w[1] * q * 0.3, end[2] + tall * 0.35], q, tall, rng, t);
        let on = |s: f32| if s < 0.5 { [0, 1, 2].map(|i| base[i] + (knee[i] - base[i]) * s * 2.0) } else { [0, 1, 2].map(|i| knee[i] + (end[i] - knee[i]) * (s * 2.0 - 1.0)) };
        // Tufts to one side then the other, from its middle up.
        let many = ((end[2] - base[2]).max(d) * 0.58 / 2.0) as i32;
        for i in 0..many {
            let m = on(0.42 + 0.56 * (i as f32 + 0.6 * rng.f()) / many as f32);
            let to = az + (1.3 + 0.6 * rng.s()) * if (i + k as i32) % 2 == 0 { 1.0 } else { -1.0 };
            tuft([m[0] + to.cos() * 1.3, m[1] + to.sin() * 1.3, m[2]], 0.9 + 0.7 * rng.f(), rng, t);
        }
        for _ in 0..if k < 3 { 2 } else { 1 } {
            let m = on(0.5 + 0.4 * rng.f());
            let to = az + (0.5 + 0.7 * rng.f()) * if rng.f() < 0.5 { 1.0 } else { -1.0 };
            let d = 2.2 + reach * 0.18 * rng.f();
            let e = [m[0] + to.cos() * d, m[1] + to.sin() * d, m[2] + d * (0.2 + 0.6 * rng.f())];
            branch(m, e, false, t);
            tuft([e[0], e[1], e[2] + 0.6], 1.4 + 0.8 * rng.f(), rng, t);
            tuft([e[0], e[1], e[2] - 0.4], 0.9 + 0.7 * rng.f(), rng, t);
        }
    }
    // A leaf or two here and there against the bark.
    clad((base[2] + crown * 0.12) as i32, 0.17, p.seed, t);
}

/// A flat tuft of leaves round `c`, `r` blocks out: one layer, some of it
/// two.
fn tuft(c: V, r: f32, rng: &mut Rng, t: &mut Laid) {
    let (x0, y0, z) = (c[0].floor() as i32, c[1].floor() as i32, c[2].floor() as i32);
    let two = rng.f() < 0.45;
    for x in x0 - 3..=x0 + 3 {
        for y in y0 - 3..=y0 + 3 {
            let d = (x as f32 + 0.5 - c[0]).hypot(y as f32 + 0.5 - c[1]);
            if d <= r + 0.25 * rng.s() {
                t.leaf((x, y, z));
                if two && d < r * 0.7 {
                    t.leaf((x, y, z + 1));
                }
            }
        }
    }
}

/// A shrub `h` tall, as wide: upright lobes of leaves that lean out from a
/// narrow foot, one the highest, the others round it, no wood in sight but at
/// its foot.
fn thicket(p: &TreeParams, h: f32, rng: &mut Rng, t: &mut Laid) {
    let top = (h.round() as i32 - 1).max(2);
    let r = (p.length * h).max(3.3);
    let a = rng.f() * TAU;
    let foot = (p.start * h) as i32;
    // A lobe `q` blocks out from its middle, itself `d` out at its top.
    let lobe = |az: f32, d: f32, q: f32, (z0, z1): (i32, i32), t: &mut Laid| {
        for z in z0..=z1 {
            let u = (z - z0) as f32 / (z1 - z0).max(1) as f32;
            let rim = q * (0.62 + 0.38 * ((u + 0.12) / 0.4).min(1.0)) * (1.0 - 0.45 * ((u - 0.72) / 0.28).max(0.0));
            let out = d * (0.45 + 0.55 * (u / 0.7).min(1.0));
            let (cx, cy) = (0.5 + az.cos() * out, 0.5 + az.sin() * out);
            let (x0, y0, m) = (cx.floor() as i32, cy.floor() as i32, rim.ceil() as i32 + 1);
            for x in x0 - m..=x0 + m {
                for y in y0 - m..=y0 + m {
                    let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                    if d <= rim + 0.9 * (hash3(x, y, z.div_euclid(2), p.seed ^ 0x7C1) - 0.5) {
                        t.leaf((x, y, z));
                    }
                }
            }
        }
    };
    if h < 6.0 {
        for k in 0..3 {
            let az = a + k as f32 * TAU / 3.0 + 0.5 * rng.s();
            let d = r * (0.6 + 0.16 * rng.f());
            lobe(az, d, r * 0.52, (foot + k.min(1), top - k.min(1)), t);
        }
        lobe(0.0, 0.0, r * 0.62, (foot, top - 1), t);
    } else {
        let (az, d) = (rng.f() * TAU, 0.7 * rng.f());
        lobe(az, d, r * 0.52, (foot, top), t);
        for k in 0..5 {
            let az = a + k as f32 * TAU / 5.0 + 0.35 * rng.s();
            let d = r * (0.66 + 0.16 * rng.f());
            let high = (top as f32 * (0.66 + 0.3 * rng.f())).round() as i32;
            let q = r * (0.36 + 0.1 * rng.f());
            lobe(az, d, q, (foot + k % 2, high.max(foot + 2)), t);
        }
    }
    for z in 0..=((top as f32 * 0.5).round() as i32).max(foot) {
        t.log((0, 0, z), 2);
    }
    t.fill();
    bury(foot.max(1), t);
}

/// A small tree `h` tall that forks at the ground, as a vine maple: a tall
/// lobe of leaves one way, a low one that spreads farther the other, a third
/// between the two, and leaves over the fork.
fn fork(p: &TreeParams, h: f32, rng: &mut Rng, t: &mut Laid) {
    let (w, top) = (p.length * h, h.round() - 1.0);
    let a = rng.s() * 0.5 + if rng.f() < 0.5 { 0.0 } else { PI };
    t.log((0, 0, 0), 2);
    clump(p, [0.5, 0.5, 2.2], w * 0.42, 1.5, rng, t);
    // The way round of each, how far out, from where to where up, how wide.
    let tall = (0.15 * rng.s(), 0.5, 1.7, top + 1.0, 0.5);
    let low = (PI + 0.4 * rng.s(), 0.68, 2.0, top * 0.68, 0.4);
    let third = (if rng.f() < 0.5 { 0.5 * PI } else { -0.5 * PI }, 0.48, 1.5, top * 0.8, 0.42);
    for (turn, out, z0, z1, wide) in [tall, low, third] {
        let az = a + turn;
        let q = w * wide * (1.0 + 0.12 * rng.s());
        let c = [0.5 + az.cos() * w * out, 0.5 + az.sin() * w * out, (z0 + z1) * 0.5];
        branch([0.5, 0.5, 1.0], c, false, t);
        clump(p, c, q, (z1 - z0) * 0.5, rng, t);
    }
    t.fill();
    bury(1, t);
}

/// The stem of a tree `h` tall, and its crown. Where the crown starts, and how
/// tall it is.
fn stem(p: &TreeParams, h: f32, twigs: bool, rng: &mut Rng, t: &mut Laid) -> (f32, f32) {
    let top = h.round() - 1.0;
    // Where the crown starts: the trunk bare below it, longer for its
    // height the taller it is.
    let zf = (p.start.clamp(0.05, 0.85) * (0.75 + 0.25 * h / 25.0).min(1.0) * h).round().clamp(1.0, (top - 2.0).max(1.0));
    let stout = p.trunk >= 1.4 && p.trunk < 1.75;
    let mut at = (0, 0);
    // Straight up but for a jog of a block or two; a slim one leans.
    let leans = slim(p) && h >= 11.0;
    let way = if leans { rng.f() * TAU } else { 0.0 };
    let steps = if leans { bends(zf * 1.1, way, false, rng) } else { Vec::new() };
    let jogs = if leans { 0 } else { (p.crook * 4.0 + rng.f() * 0.8) as usize };
    let jogs: Vec<i32> = (0..jogs).map(|_| 1 + (zf * (0.2 + 0.8 * rng.f())) as i32).collect();
    for z in 0..=zf as i32 {
        if jogs.contains(&z) {
            t.log((at.0, at.1, z), 2);
            let (dx, dy) = SIDES4[(rng.f() * 4.0) as usize % 4];
            at = (at.0 + dx, at.1 + dy);
        }
        rise(&mut at, z, &steps, t);
    }
    // An old giant's foot, a log thicker on each side.
    if p.trunk >= 1.75 {
        for z in 0..(h * 0.25) as i32 {
            for (dx, dy) in SIDES4 {
                t.log((dx, dy, z), 2);
            }
        }
    }
    // Leaves along the bare trunk, where moss and ferns grow on it.
    if p.moss > 0.0 && h >= 16.0 {
        let (lo, n) = (if h < 26.0 { h * 0.28 } else { h * 0.21 }, ((h - 20.0) * 0.5).clamp(1.0, 8.0));
        let (lo, n) = (lo as i32, n as i32);
        for z in lo..lo + n {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                if dx == 0 || dy == 0 || rng.f() < 0.6 {
                    t.leaf((at.0 + dx, at.1 + dy, z));
                }
            }
        }
    }
    let crown = top + 1.0 - zf;
    let reach = (p.length * h).max(2.0);
    // The clumps: as large as the species', on a small tree as its crown
    // allows.
    let open = p.crown == Crown::Umbrella;
    // A small crooked tree is two lobes from its fork up, one taller.
    let vee = h < 10.0 && p.crook >= 0.3;
    let r = (p.leaf_size * if open { 0.4 + h / 65.0 } else { 0.55 + h / 45.0 }.min(1.0)).min(reach * 0.8).min(crown * 0.42).max(1.25);
    let n = (p.branches as f32 * (crown / 13.0).clamp(0.4, 1.2)).round().clamp(2.0, if p.branches > 8 { 24.0 } else { 8.0 }) as usize;
    // (A small one of few limbs is two lobes, the fork bare between them.)
    let apart = open && !stout && p.branches <= 5 && h < 15.0;
    let n = if apart { 2 } else { n };
    let base = [at.0 as f32 + 0.5, at.1 as f32 + 0.5, zf];
    if stout && h >= 15.0 {
        heavy(p, h, base, crown, rng, t);
        return (zf, crown);
    }
    if towers(p, h) {
        tower(p, h, base, crown, rng, t);
        return (zf, crown);
    }
    // The trunk goes on into the crown's middle, and ends there in a clump
    // of its own, but in the fork of two or three limbs.
    let mid = crown * if vee { 0.25 } else if open { 0.4 } else { 0.52 };
    let lead = [base[0] + rng.s() * p.crook * 2.5, base[1] + rng.s() * p.crook * 2.5, zf + mid];
    if !open || n > 3 {
        branch(base, lead, stout, t);
        let rr = r * if vee { 0.9 } else if h < 10.0 { 1.15 } else if open { 0.95 } else { 1.0 };
        // (Heavy limbs fork from near the ground, the middle open.)
        if !stout {
            // (A small tree's fills its crown from the fork to the top, and is
            // as wide on a slim one.)
            // (A dense one's is one mass, the limbs' clumps standing a block
            // or two out of it.)
            let mass = !open && h >= 15.0 && p.leaf_density >= 0.925 && p.start >= 0.55;
            let little = slim(p) && h < 15.0;
            let rr = if mass { rr.max(reach * 0.74) } else if little { rr.max(reach * 0.8 + 0.6) } else { rr };
            let (up, tall) = if h < 10.0 && !vee && !open || mass || little { (crown * 0.5 - mid, crown * if mass { 0.46 } else { 0.5 }) } else if open { (0.0, rr * 0.85) } else { (0.3, (crown * 0.4).min(rr * 1.15)) };
            clump(p, [lead[0], lead[1], lead[2] + up], rr, tall, rng, t);
        }
    }
    // The limbs: the first up to the top on one side, the second across from
    // it nearly as high, the others lower round them; each ends in a clump,
    // apart from the next where the clumps are small for the crown.
    const WAYS: [(f32, f32); 8] = [(0.0, 1.0), (0.5, 0.86), (0.27, 0.62), (0.74, 0.76), (0.1, 0.4), (0.6, 0.5), (0.36, 0.33), (0.88, 0.58)];
    let a0 = rng.s() * 0.5 + if rng.f() < 0.5 { 0.0 } else { PI };
    let mut limbs: Vec<(V, V)> = Vec::new();
    for k in 0..n {
        // (Of many limbs, the first end round the rim of a wide flat top, but
        // for one in four, the others lower, near the trunk and far from it.)
        let many = p.branches > 8 && h >= 10.0;
        let (way, high) = if many { (k as f32 * 0.382, 1.0 - 0.62 * (k as f32 / n as f32).powi(2)) } else { WAYS[k % WAYS.len()] };
        let az = a0 + way * TAU + 0.35 * rng.s();
        let high = if stout { 0.42 + 0.58 * high } else { high };
        let f = if k == 0 { 1.0 } else { (high * if vee { 0.68 } else { 1.0 } + if many { 0.05 } else { 0.09 } * rng.s()).clamp(0.28, 1.0) };
        // (A spreading crown is widest near its top, a round one in its
        // middle.)
        let wide = match p.crown {
            Crown::Umbrella if many => 0.75 + 0.25 * f,
            Crown::Umbrella => 0.45 + 0.55 * f,
            Crown::Cone => 1.05 - 0.75 * f,
            _ => 0.62 + 0.38 * (PI * f.min(0.92)).sin(),
        } * (0.85 + 0.25 * rng.f());
        let rr = (r * (0.78 + 0.34 * rng.f())).max(1.2);
        // (A spreading crown's clumps are taller than they are wide.)
        let tall = if vee { (crown * f * 0.5).max(1.1) } else { (rr * if open { 1.0 + 0.35 * rng.f() } else { 0.85 + 0.3 * rng.f() }).max(1.1) };
        // (One of a tall spreading crown reaches out past it.)
        let far = k == 0 && open && h >= 18.0 && !stout;
        let near = if !many || far { 1.0 } else if k * 9 >= n * 4 { 0.55 + 0.45 * rng.f().sqrt() } else if k % 4 == 3 { 0.35 } else { 0.8 + 0.2 * rng.f() };
        let d = (reach * wide * near * if far { 1.25 } else { 1.0 } - rr * 0.75).max(0.5) + if apart { 1.2 } else { 0.0 };
        let zc = (zf + crown * f - tall).max(zf + tall * if vee { 0.9 } else { 0.55 });
        let from = [base[0], base[1], zf + (crown * 0.45 * (k / 2) as f32 / n as f32).floor().min(mid - 1.0).max(0.0)];
        let end = [from[0] + az.cos() * d, from[1] + az.sin() * d, zc + tall * if h >= 15.0 { 0.35 } else if p.leaf_density < 0.85 { 0.9 } else { -0.25 }];
        // (Past the first five, they fork off the nearest of those.)
        let from = if k < 5 {
            from
        } else {
            let far = |l: &(V, V)| (l.1[0] - end[0]).powi(2) + (l.1[1] - end[1]).powi(2);
            limbs.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(from, |l| [0, 1, 2].map(|i| l.0[i] + (l.1[i] - l.0[i]) * 0.5))
        };
        if k < 5 {
            limbs.push((from, end));
        }
        // (A small tree's twigs are lost in its leaves.)
        if h >= 10.0 || p.leaf_density < 0.89 || twigs {
            branch(from, end, stout, t);
        }
        clump(p, [end[0], end[1], zc], rr, tall, rng, t);
        let on = |s: f32| [0, 1, 2].map(|i| from[i] + (end[i] - from[i]) * s);
        // A second clump along a long one, and a twig off it with its own.
        if d > rr * 1.7 {
            let m = on(if stout { 0.7 } else { 0.5 } + 0.15 * rng.f());
            let q = rr * (0.55 + 0.2 * rng.f());
            clump(p, [m[0], m[1], m[2] + q * 0.4], q.max(1.2), (q * 0.9).max(1.0), rng, t);
        }
        if h >= 18.0 && d > rr * 1.2 && rng.f() < 0.75 {
            let from = on(0.35 + 0.3 * rng.f());
            let az = az + (0.7 + 0.5 * rng.f()) * if rng.f() < 0.5 { 1.0 } else { -1.0 };
            let (d, q) = (d * (0.45 + 0.25 * rng.f()) + 1.0, (rr * (0.6 + 0.2 * rng.f())).max(1.2));
            let end = [from[0] + az.cos() * d, from[1] + az.sin() * d, (from[2] + d * (0.2 + 0.6 * rng.f())).min(top - q)];
            branch(from, end, false, t);
            clump(p, [end[0], end[1], end[2] + q * 0.3], q, (q * 0.95).max(1.0), rng, t);
        }
    }
    // (That flat top is one wide clump, and none stands over it but the first
    // limb's; its foot is level too, the fork bare under it.)
    if p.branches > 8 && h >= 15.0 {
        let (flat, end) = (top as i32 - 1, limbs[0].1);
        clump(p, [lead[0], lead[1], flat as f32 - 1.6], reach * 0.76, 1.8, rng, t);
        let low = (zf + crown * 0.2) as i32;
        t.leaves.retain(|k| (k.2 >= low || k.2 < zf as i32 - 1) && (k.2 < flat || (k.0 as f32 + 0.5 - end[0]).hypot(k.1 as f32 + 0.5 - end[1]) < r + 1.5));
    }
    (zf, crown)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::species::{british_columbia, british_columbia_trees};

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

    #[test]
    fn every_hand_laid_tree_holds_together() {
        let trees = british_columbia_trees(&[], 0);
        assert_eq!(trees.len(), 147);
        for (name, def) in &trees {
            whole(&format!("{name} {}", def.name), def);
        }
    }

    #[test]
    fn hand_laid_trees_are_as_tall_as_asked_and_none_alike() {
        for s in british_columbia() {
            let p = s.recipe.clone().grown().unwrap();
            for (h, seed) in [4.0f32, 6.0, 7.0, 8.0, 9.0, 11.0, 14.0, 20.0, 28.0, 40.0, 60.0].into_iter().flat_map(|h| (0..6).map(move |s| (h, s))) {
                let tall = grow(&TreeParams { height: h, seed, ..p.clone() }, "").size[1] as f32;
                assert!((tall - h).abs() <= 0.05 * h + 2.0, "{}: {tall} blocks tall for {h} asked (seed {seed})", s.name);
            }
        }
        // The same tree each time it is grown, and no two of a sheet alike
        // (seedlings aside, of a few blocks each).
        let (one, two) = (british_columbia_trees(&[], 0), british_columbia_trees(&[], 0));
        assert!(one.iter().zip(&two).all(|((_, a), (_, b))| a.size == b.size && a.palette == b.palette && a.blocks == b.blocks));
        let grown: Vec<_> = one.iter().filter(|(_, d)| d.size[1] >= 8).map(|(_, d)| (d.size, &d.blocks)).collect();
        assert_eq!(grown.iter().collect::<HashSet<_>>().len(), grown.len(), "two trees alike");
    }
}
