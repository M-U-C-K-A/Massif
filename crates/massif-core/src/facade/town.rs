//! A town laid along lanes that someone else drew: the land beside them cut
//! into lots, one at a time, each against its neighbours where it can be, and
//! the houses of a culture raised on them. The land, its lanes and its square
//! come from the village generator; nothing here moves a road.

use super::Dir;
use super::Site;
use std::collections::BTreeSet;
use super::homes::{EAST, Home, SOUTH, WEST, turned_from};

/// What a column of the land is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// Water, or land that is not the town's to take.
    Out,
    Free,
    Lane,
    /// A lane that leads somewhere whether anyone lives by it or not.
    Main,
    Square,
}

impl Use {
    pub fn road(self) -> bool {
        matches!(self, Use::Lane | Use::Main | Use::Square)
    }
}

/// The land a town is laid on, column by column (z, then x).
pub struct Land {
    pub at: [i32; 2],
    pub size: [i32; 2],
    /// The first free block of each column.
    pub floor: Vec<i32>,
    pub uses: Vec<Use>,
    pub centre: [i32; 2],
}

pub struct Ask {
    pub seed: u64,
    pub houses: usize,
    /// The mean means of its people, 0 to 1.
    pub wealth: f64,
    /// The most a lot's land may fall, in blocks.
    pub slope: i32,
}

impl Ask {
    /// How far its people's means are from those of any town: 0 about the
    /// middle, down to -1 where all are poor, up to 1 where all are rich.
    pub fn lean(&self) -> f64 {
        let off = self.wealth.clamp(0.0, 1.0) * 2.0 - 1.0;
        off.signum() * ((off.abs() - 0.3) / 0.7).max(0.0)
    }

    /// A town whose plans are the poor's: low, plain, no works but its church.
    pub fn poor(&self) -> bool {
        self.lean() < -0.4
    }

    /// One whose plans are the rich's: higher, in dressed stone, walled.
    pub fn rich(&self) -> bool {
        self.lean() > 0.4
    }
}

pub struct Lot {
    pub rect: [i32; 4],
    pub front: Dir,
    /// What stands there: `house`, `caravanserai`…
    pub kind: &'static str,
    /// 0 to 2.
    pub wealth: i32,
    /// Its floor's first free block.
    pub ground: i32,
}

/// A town laid: its blocks, its lots, the height the land is brought to
/// under them and under its lanes (the first free block of each column).
pub struct Town {
    pub site: Site,
    pub lots: Vec<Lot>,
    pub floors: Vec<([i32; 2], i32)>,
    /// The houses that are plans of cells: their blocks are not in `site`.
    pub homes: Vec<Home>,
}

/// `homes` in the order they are to be drawn in: where the eaves of two meet,
/// the last one's stand, and that is the one whose lantern hangs from them.
pub(super) fn drawn_in_order(homes: Vec<Home>) -> Vec<Home> {
    let drawn: Vec<_> = homes.iter().map(Home::blocks).collect();
    let mut order: Vec<usize> = (0..homes.len()).collect();
    for _ in 0..8 {
        let mut last: std::collections::HashMap<[i32; 3], usize> = std::collections::HashMap::new();
        for (rank, &k) in order.iter().enumerate() {
            last.extend(drawn[k].keys().map(|p| (*p, rank)));
        }
        let robbed = order.iter().enumerate().find_map(|(rank, &k)| {
            let mine = &drawn[k];
            let over = mine.iter().filter(|(_, s)| s.contains("hanging=true") || s.contains("paper_lantern")).map(|(p, _)| [p[0], p[1] + 1, p[2]]);
            over.filter(|q| mine.contains_key(q)).map(|q| last[&q]).filter(|&by| by > rank).max().map(|by| (rank, by))
        });
        let Some((rank, by)) = robbed else { break };
        let k = order.remove(rank);
        order.insert(by, k);
    }
    let mut homes: Vec<Option<Home>> = homes.into_iter().map(Some).collect();
    order.into_iter().filter_map(|k| homes[k].take()).collect()
}

impl Town {
    /// All its blocks, its houses' over the town's own.
    pub fn blocks(&self) -> std::collections::BTreeMap<[i32; 3], String> {
        let mut all = self.site.blocks.clone();
        for h in &self.homes {
            all.extend(h.blocks());
        }
        all
    }

    /// On its land, from the land's corner, to be looked at.
    pub fn shown(&self, land: &Land) -> super::Scene {
        let mut blocks = self.blocks();
        let heights: std::collections::BTreeMap<[i32; 2], i32> = self.floors.iter().copied().collect();
        let (low, [w, d]) = (land.floor.iter().min().unwrap() - 12, land.size);
        for (x, z) in (0..w).flat_map(|x| (0..d).map(move |z| (x, z))) {
            let c = [land.at[0] + x, land.at[1] + z];
            let h = heights.get(&c).copied().unwrap_or(land.floor[(z * w + x) as usize]);
            for y in low..h {
                blocks.entry([c[0], y, c[1]]).or_insert_with(|| if y == h - 1 { "minecraft:grass_block[snowy=false]" } else { "minecraft:dirt" }.to_owned());
            }
        }
        let blocks = blocks.into_iter().map(|(p, s)| ([p[0] - land.at[0], p[1] - low, p[2] - land.at[1]], s)).filter(|(p, _): &([i32; 3], _)| p.iter().all(|v| *v >= 0)).collect();
        let c = [(land.centre[0] - land.at[0]) as f64, (land.floor[0] - low) as f64, (land.centre[1] - land.at[1]) as f64];
        let at = |a: f64, b: f64, e: f64| [c[0] + a, c[1] + b, c[2] + e];
        super::Scene { blocks, views: vec![("t-air".into(), at(-70.0, 48.0, 70.0), at(0.0, 0.0, 2.0), 52.0), ("t-top".into(), at(0.5, 170.0, 1.0), at(0.0, 0.0, 0.0), 58.0), ("t-square".into(), at(-9.0, 2.6, 9.0), at(6.0, 5.0, -12.0), 74.0), ("t-street".into(), at(-40.0, 4.0, 2.0), at(-10.0, 4.0, 0.0), 70.0)] }
    }
}

/// What a lot is looked for with.
pub(super) struct Want<'a> {
    pub wide: &'a [i32],
    pub deep: &'a [i32],
    /// How much of its front must lie on a road, 0 to 1.
    pub front: f64,
    /// Blocks kept clear round it.
    pub apart: i32,
    pub slope: i32,
    /// How much it is drawn to the square, and to the walls of others.
    pub near: f64,
    pub shared: f64,
}

/// The land while it is cut up.
pub(super) struct Cut {
    pub land: Land,
    /// The ground, smoothed, in eighths of a block.
    pub ground: Vec<i32>,
    pub taken: Vec<bool>,
    pub level: Site,
    /// The land beside its lanes that was brought to their level.
    pub banks: Vec<([i32; 2], i32)>,
}

pub(super) struct Streets {
    at: [i32; 2],
    size: [i32; 2],
    ground: Vec<i32>,
}

impl Streets {
    pub fn at(&self, x: i32, z: i32) -> (i32, i32) {
        let (x, z) = ((x - self.at[0]).clamp(0, self.size[0] - 1), (z - self.at[1]).clamp(0, self.size[1] - 1));
        let h = self.ground[(z * self.size[0] + x) as usize];
        match h.rem_euclid(8) {
            0 => (h.div_euclid(8), 8),
            part => (h.div_euclid(8) + 1, part),
        }
    }
}

/// Sums over rectangles.
struct Sums(Vec<i32>, i32);

impl Sums {
    fn of([w, h]: [i32; 2], is: impl Fn(usize) -> bool) -> Sums {
        let mut s = vec![0; ((w + 1) * (h + 1)) as usize];
        for z in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += i32::from(is((z * w + x) as usize));
                s[((z + 1) * (w + 1) + x + 1) as usize] = s[(z * (w + 1) + x + 1) as usize] + row;
            }
        }
        Sums(s, w + 1)
    }

    /// Over local columns `r`, both ends in.
    fn over(&self, r: [i32; 4]) -> i32 {
        let s = |x: i32, z: i32| self.0[(z * self.1 + x) as usize];
        s(r[2] + 1, r[3] + 1) - s(r[0], r[3] + 1) - s(r[2] + 1, r[1]) + s(r[0], r[1])
    }
}

/// The strip `n` deep before side `d` of `r`.
fn before(r: [i32; 4], d: Dir, n: i32) -> [i32; 4] {
    match d {
        Dir::South => [r[0], r[3] + 1, r[2], r[3] + n],
        Dir::North => [r[0], r[1] - n, r[2], r[1] - 1],
        Dir::East => [r[2] + 1, r[1], r[2] + n, r[3]],
        Dir::West => [r[0] - n, r[1], r[0] - 1, r[3]],
    }
}

/// A side of `r` moved out by `n`.
fn pushed(mut r: [i32; 4], d: Dir, n: i32) -> [i32; 4] {
    match d {
        Dir::South => r[3] += n,
        Dir::North => r[1] -= n,
        Dir::East => r[2] += n,
        Dir::West => r[0] -= n,
    }
    r
}

impl Cut {
    pub fn new(land: Land, seed: u64) -> Cut {
        let [w, h] = land.size;
        // The lie of the land, its single steps smoothed out: lanes climb in
        // broad worn steps of half a block.
        let mut g: Vec<f32> = land.floor.iter().map(|&f| f as f32).collect();
        // (A square is made level, but for what is left of its slope.)
        let square: Vec<usize> = (0..land.uses.len()).filter(|&k| land.uses[k] == Use::Square).collect();
        if !square.is_empty() {
            let mean = square.iter().map(|&k| g[k]).sum::<f32>() / square.len() as f32;
            for &k in &square {
                g[k] = mean.round() + (g[k] - mean).clamp(-3.0, 3.0) * 0.15;
            }
        }
        for _ in 0..3 {
            for along in [1, w] {
                let was = g.clone();
                for z in 0..h {
                    for x in 0..w {
                        let k = z * w + x;
                        let (at, end) = if along == 1 { (x, w) } else { (z, h) };
                        let (a, b) = ((at - 2).max(0), (at + 2).min(end - 1));
                        g[k as usize] = (a..=b).map(|q| was[(k + (q - at) * along) as usize]).sum::<f32>() / (b - a + 1) as f32;
                    }
                }
            }
        }
        let mut ground: Vec<i32> = g.iter().map(|v| (v * 2.0).round() as i32 * 4).collect();
        // Steps run on in lines: a column is as most round it are.
        for _ in 0..2 {
            let was = ground.clone();
            for z in 2..h - 2 {
                for x in 2..w - 2 {
                    let mut near: Vec<i32> = (z - 2..=z + 2).flat_map(|z| (x - 2..=x + 2).map(move |x| (z * w + x) as usize)).map(|k| was[k]).collect();
                    near.sort_unstable();
                    ground[(z * w + x) as usize] = near[12];
                }
            }
        }
        let taken = vec![false; (w * h) as usize];
        Cut { land, ground, taken, level: Site { seed, ..Site::default() }, banks: Vec::new() }
    }

    pub fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (i, j) = (x - self.land.at[0], z - self.land.at[1]);
        (i >= 0 && j >= 0 && i < self.land.size[0] && j < self.land.size[1]).then(|| (j * self.land.size[0] + i) as usize)
    }

    pub fn usage(&self, x: i32, z: i32) -> Use {
        self.index(x, z).map_or(Use::Out, |k| self.land.uses[k])
    }

    pub fn built(&self, x: i32, z: i32) -> bool {
        self.index(x, z).is_some_and(|k| self.taken[k])
    }

    pub fn eighths(&self, x: i32, z: i32) -> i32 {
        let [w, h] = self.land.size;
        let (x, z) = ((x - self.land.at[0]).clamp(0, w - 1), (z - self.land.at[1]).clamp(0, h - 1));
        self.ground[(z * w + x) as usize]
    }

    /// The first air over a column, and how much of the block under it the
    /// ground fills.
    pub fn street(&self, x: i32, z: i32) -> (i32, i32) {
        let h = self.eighths(x, z);
        match h.rem_euclid(8) {
            0 => (h.div_euclid(8), 8),
            part => (h.div_euclid(8) + 1, part),
        }
    }

    /// The heights of its ground alone, to look at while it is cut up.
    pub fn streets(&self) -> Streets {
        Streets { at: self.land.at, size: self.land.size, ground: self.ground.clone() }
    }

    pub fn cols(&self) -> impl Iterator<Item = [i32; 2]> + use<> {
        let ([x0, z0], [w, h]) = (self.land.at, self.land.size);
        (0..h).flat_map(move |z| (0..w).map(move |x| [x0 + x, z0 + z]))
    }

    /// Whether a column is of the town's own ground: its lanes, and what is
    /// left between them and its walls.
    pub fn within(&self, x: i32, z: i32) -> bool {
        if self.built(x, z) || self.usage(x, z) == Use::Out {
            return false;
        }
        // (Trodden further from the walls here than there.)
        let far = 1 + (self.level.patch([x, 0, z], 5.0, 701) * 5.0) as i32;
        self.usage(x, z).road() || (-far..=far).any(|a| (-far..=far).any(|b| self.built(x + a, z + b)))
    }

    /// The best free lot by a road for `want`, and its front. `salt` draws
    /// between those as good.
    pub fn find(&self, want: &Want, salt: u64) -> Option<([i32; 4], Dir)> {
        let [w, h] = self.land.size;
        let bad = Sums::of([w, h], |k| self.taken[k] || self.land.uses[k] != Use::Free);
        let taken = Sums::of([w, h], |k| self.taken[k]);
        let road = Sums::of([w, h], |k| self.land.uses[k].road() && !self.taken[k]);
        let c = [self.land.centre[0] - self.land.at[0], self.land.centre[1] - self.land.at[1]];
        let mut best: Option<(f64, [i32; 4], Dir)> = None;
        let edge = 5 + want.apart;
        for z in edge..h - edge {
            for x in edge..w - edge {
                if self.taken[(z * w + x) as usize] || self.land.uses[(z * w + x) as usize] != Use::Free {
                    continue;
                }
                for (&a, &b) in want.wide.iter().flat_map(|a| want.deep.iter().map(move |b| (a, b))) {
                    for d in Dir::ALL {
                        let (sx, sz) = if d.axis() == "x" { (b, a) } else { (a, b) };
                        let r = [x, z, x + sx - 1, z + sz - 1];
                        if r[2] >= w - edge || r[3] >= h - edge {
                            continue;
                        }
                        let k = want.apart;
                        if bad.over(r) > 0 || k > 0 && taken.over([r[0] - k, r[1] - k, r[2] + k, r[3] + k]) > 0 {
                            continue;
                        }
                        if road.over(before(r, d, 1)) == 0 {
                            continue;
                        }
                        // (Of a lane that runs askew, a corner of earth is
                        // left before the door.)
                        let front = (road.over(before(r, d, 3)) as f64 / (1.8 * a as f64)).min(1.0);
                        if front < want.front {
                            continue;
                        }
                        // Walls it would share, and the cracks it would
                        // leave no one could walk through.
                        let ring = |n: i32| taken.over([r[0] - n, r[1] - n, r[2] + n, r[3] + n]);
                        let touch = ring(1);
                        let cracks = (ring(2) - 2 * touch).max(0) + (ring(3) - ring(2) - touch).max(0) / 2;
                        let round = 2.0 * (a + b) as f64;
                        let far = (((r[0] + r[2]) as f64 / 2.0 - c[0] as f64).hypot((r[1] + r[3]) as f64 / 2.0 - c[1] as f64)) / 40.0;
                        let score = 0.7 * front - want.near * far + want.shared * (touch as f64 - 1.5 * cracks as f64) / round + 0.35 * self.level.chance([x, salt as i32, z], 700 + d as u64);
                        if best.as_ref().is_none_or(|b| score > b.0) && self.falls(r) <= want.slope * 8 {
                            best = Some((score, r, d));
                        }
                    }
                }
            }
        }
        best.map(|(_, r, d)| ([r[0] + self.land.at[0], r[1] + self.land.at[1], r[2] + self.land.at[0], r[3] + self.land.at[1]], d))
    }

    /// How far the ground falls over local columns `r`, in eighths.
    fn falls(&self, r: [i32; 4]) -> i32 {
        let all = || (r[1]..=r[3]).flat_map(|z| (r[0]..=r[2]).map(move |x| (z * self.land.size[0] + x) as usize)).map(|k| self.ground[k]);
        all().max().unwrap() - all().min().unwrap()
    }

    /// The same over columns `r` of the land.
    pub fn fall(&self, r: [i32; 4]) -> i32 {
        if self.index(r[0], r[1]).is_none() || self.index(r[2], r[3]).is_none() {
            return i32::MAX;
        }
        self.falls([r[0] - self.land.at[0], r[1] - self.land.at[1], r[2] - self.land.at[0], r[3] - self.land.at[1]])
    }

    /// Whether columns `r` are all free land.
    pub fn vacant(&self, r: [i32; 4]) -> bool {
        (r[1]..=r[3]).all(|z| (r[0]..=r[2]).all(|x| self.usage(x, z) == Use::Free && !self.built(x, z)))
    }

    /// Lot `r` drawn out to its neighbours' walls and to its lane, where
    /// little is left between: no side by more than `most`, none longer than
    /// `long`.
    pub fn close(&self, mut r: [i32; 4], front: Dir, most: i32, long: i32) -> [i32; 4] {
        for d in Dir::ALL {
            let size = if d.axis() == "x" { r[2] - r[0] } else { r[3] - r[1] } + 1;
            for n in 0..=most.min(long - size) {
                if n > 0 && !self.vacant(before(r, d, n)) {
                    break;
                }
                let s = before(pushed(r, d, n), d, 1);
                let of = |f: &dyn Fn(i32, i32) -> bool| (s[1]..=s[3]).flat_map(|z| (s[0]..=s[2]).map(move |x| (x, z))).filter(|c| f(c.0, c.1)).count() as i32;
                let along = (s[2] - s[0] + 1).max(s[3] - s[1] + 1);
                let meets = of(&|x, z| self.built(x, z)) * 3 >= along || d == front && of(&|x, z| self.usage(x, z).road()) * 2 >= along;
                if meets {
                    r = pushed(r, d, n);
                    break;
                }
            }
        }
        r
    }

    /// The sides of a house on `r` that look on open ground, as a plan has
    /// them: those no neighbour stands against.
    pub fn sides(&self, r: [i32; 4], front: Dir) -> u32 {
        let mut out = 0;
        for d in Dir::ALL.into_iter().filter(|d| *d != front) {
            let near = (1..=2).any(|n| {
                let s = before(pushed(r, d, n - 1), d, 1);
                let all = (s[2] - s[0] + 1) * (s[3] - s[1] + 1);
                (s[1]..=s[3]).flat_map(|z| (s[0]..=s[2]).map(move |x| (x, z))).filter(|c| self.built(c.0, c.1)).count() as i32 * 5 >= all
            });
            if !near {
                out |= match turned_from(d, front) { Dir::West => WEST, Dir::East => EAST, Dir::South => SOUTH, Dir::North => 0 };
            }
        }
        out
    }

    /// The part of `r` a plan of cells covers, as large as it can be, by its
    /// front and against the neighbour it has on one of its sides: with how
    /// many cells across and deep, and their sizes.
    pub fn fitted(&self, r: [i32; 4], front: Dir, sizes: std::ops::RangeInclusive<i32>) -> Option<([i32; 4], [i32; 2], [i32; 2])> {
        let w = super::desert::side(r, front);
        let deep = if front.axis() == "x" { r[2] - r[0] + 1 } else { r[3] - r[1] + 1 };
        let ((nx, px), (nz, pz)) = (super::homes::cells_of(w.width, sizes.clone())?, super::homes::cells_of(deep, sizes)?);
        let (wide, long) = (nx * (px - 1) + 1, nz * (pz - 1) + 1);
        let beside = |i: i32| (0..deep).filter(|&d| { let p = w.at(i, 0, -d); self.built(p[0], p[2]) }).count();
        let from = if beside(w.width) > beside(-1) { w.width - wide } else { 0 };
        let (a, b) = (w.at(from, 0, 0), w.at(from + wide - 1, 0, 1 - long));
        Some(([a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])], [nx, nz], [px, pz]))
    }

    /// The lowest ground of columns `r` and of those round them that are not
    /// built on.
    pub fn lowest(&self, r: [i32; 4]) -> i32 {
        (r[0] - 1..=r[2] + 1).flat_map(|x| (r[1] - 1..=r[3] + 1).map(move |z| (x, z))).filter(|&(x, z)| { let on = x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3]; on || !self.built(x, z) }).map(|(x, z)| self.street(x, z).0.min(self.index(x, z).map_or(i32::MAX, |k| self.land.floor[k]))).min().unwrap()
    }

    pub fn take(&mut self, r: [i32; 4]) {
        for z in r[1]..=r[3] {
            for x in r[0]..=r[2] {
                if let Some(k) = self.index(x, z) {
                    self.taken[k] = true;
                }
            }
        }
    }

    /// The way from a door at `p` straight out to its lane kept open, if
    /// there is one within `most`.
    pub fn open(&mut self, p: [i32; 2], out: Dir, most: i32) -> bool {
        let at = |n: i32| [p[0] + n * out.step()[0], p[1] + n * out.step()[1]];
        let Some(n) = (0..=most).find(|&n| self.usage(at(n)[0], at(n)[1]).road() || self.built(at(n)[0], at(n)[1])) else { return false };
        if !self.usage(at(n)[0], at(n)[1]).road() || self.built(at(n)[0], at(n)[1]) {
            return false;
        }
        for q in 0..n {
            for side in -1..=1 {
                let s = out.right().step();
                if let Some(k) = self.index(at(q)[0] + side * s[0], at(q)[1] + side * s[1]).filter(|&k| self.land.uses[k] == Use::Free && !self.taken[k]) {
                    self.land.uses[k] = Use::Lane;
                }
            }
        }
        true
    }

    /// Every door of `doors` (the column before it, the way it looks, its
    /// floor) is joined to the square: by the lanes there are, else by one
    /// trodden there, the easiest way over free ground.
    pub fn join(&mut self, doors: &[([i32; 2], Dir, i32)]) {
        let [w, h] = self.land.size;
        let round = |k: usize| {
            let (x, z) = (k as i32 % w, k as i32 / w);
            [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().filter(move |(a, b)| (0..w).contains(&(x + a)) && (0..h).contains(&(z + b))).map(move |(a, b)| ((z + b) * w + x + a) as usize)
        };
        for (p, ..) in doors {
            let Some(from) = self.index(p[0], p[1]) else { continue };
            // (Clear of the walls where it can, never up a bank.)
            let tight = Sums::of([w, h], |k| self.taken[k] || self.land.uses[k] == Use::Out);
            let cost = |a: usize, b: usize| -> Option<u32> {
                if self.taken[b] || self.land.uses[b] == Use::Out {
                    return None;
                }
                let (x, z) = (b as i32 % w, b as i32 / w);
                let close = tight.over([(x - 1).max(0), (z - 1).max(0), (x + 1).min(w - 1), (z + 1).min(h - 1)]) as u32;
                Some(if self.land.uses[b].road() { 2 } else { 9 } + 3 * close + (self.ground[a] - self.ground[b]).unsigned_abs())
            };
            let mut best: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
            let mut open = BTreeSet::from([(0u32, from, from)]);
            let mut end = None;
            while let Some((c, k, back)) = open.pop_first() {
                if best.contains_key(&k) {
                    continue;
                }
                best.insert(k, back);
                if self.land.uses[k] == Use::Square {
                    end = Some(k);
                    break;
                }
                open.extend(round(k).filter(|m| !best.contains_key(m)).filter_map(|m| cost(k, m).map(|d| (c + d, m, k))));
            }
            let Some(mut k) = end else { continue };
            while k != from {
                k = best[&k];
                if self.land.uses[k].road() {
                    continue;
                }
                let (x, z) = (k as i32 % w, k as i32 / w);
                for (x, z) in (x - 1..=x + 1).flat_map(|x| (z - 1..=z + 1).map(move |z| (x, z))).filter(|&(x, z)| (0..w).contains(&x) && (0..h).contains(&z)) {
                    let m = (z * w + x) as usize;
                    if self.land.uses[m] == Use::Free && !self.taken[m] {
                        self.land.uses[m] = Use::Lane;
                    }
                }
            }
        }
    }

    /// The town's own ground is made one can walk: level before each of
    /// `doors`, no step of more than half a block where the land lets it, and
    /// never of more than one.
    pub fn grade(&mut self, doors: &[([i32; 2], Dir, i32)]) {
        let [w, h] = self.land.size;
        let [x0, z0] = self.land.at;
        let close = |x: i32, z: i32| (-2..=2).any(|a| (-2..=2).any(|b| self.built(x + a, z + b)));
        let ours: Vec<bool> = self.cols().map(|[x, z]| self.within(x, z) || !self.built(x, z) && self.usage(x, z) == Use::Free && close(x, z)).collect();
        let mut pins: Vec<(usize, i32)> = Vec::new();
        for (p, out, g) in doors {
            let (s, r) = (out.step(), out.right().step());
            for (n, side) in (0..3).flat_map(|n| (-1..=1).map(move |side| (n, side))) {
                let (x, z) = (p[0] + n * s[0] + side * r[0], p[1] + n * s[1] + side * r[1]);
                if (n < 2 || side == 0) && let Some(k) = self.index(x, z).filter(|&k| ours[k]) {
                    pins.push((k, g * 8));
                }
            }
        }
        // The highest and the lowest it may be, `by` a column from what
        // stands: spread from each column to those round it.
        let spread = |mut of: Vec<i32>, by: i32| -> Vec<i32> {
            let mut open: std::collections::BinaryHeap<(i32, usize)> = (0..of.len()).filter(|&k| ours[k] && of[k] > i32::MIN / 2).map(|k| (of[k], k)).collect();
            while let Some((v, k)) = open.pop() {
                if v < of[k] {
                    continue;
                }
                let (x, z) = (k as i32 % w, k as i32 / w);
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (x, z) = (x + a, z + b);
                    if (0..w).contains(&x) && (0..h).contains(&z) {
                        let m = (z * w + x) as usize;
                        if ours[m] && of[m] < v - by {
                            of[m] = v - by;
                            open.push((v - by, m));
                        }
                    }
                }
            }
            of
        };
        let eased = |was: &[i32], by: i32| -> Vec<i32> {
            let (mut low, mut high) = (vec![i32::MIN; was.len()], vec![i32::MIN; was.len()]);
            for &(k, g) in &pins {
                (low[k], high[k]) = (low[k].max(g), high[k].max(-g));
            }
            let (low, high) = (spread(low, by), spread(high, by));
            let held: Vec<i32> = (0..was.len()).map(|k| if low[k] == i32::MIN { was[k] } else if low[k] > -high[k] { (low[k] - high[k]).div_euclid(8) * 4 } else { was[k].clamp(low[k], -high[k]) }).collect();
            let (up, down) = (spread(held.clone(), by), spread(held.iter().map(|v| -v).collect(), by));
            (0..was.len()).map(|k| if ours[k] { (up[k] - down[k]).div_euclid(8) * 4 } else { was[k] }).collect()
        };
        let was = self.ground.clone();
        let gentle: Vec<i32> = eased(&was, 4).iter().zip(&was).map(|(a, b)| (*a).clamp(b - 8, b + 8)).collect();
        self.ground = eased(&gentle, 8);
        // The land beside it comes to its level in a bank, no cliff nor
        // ditch along it.
        let mut near: Vec<Option<(i32, i32)>> = (0..was.len()).map(|k| ours[k].then(|| { let g = self.ground[k].div_euclid(8); (g, g) })).collect();
        for _ in 0..9 {
            let last = near.clone();
            for k in 0..near.len() {
                let (x, z) = (k as i32 % w, k as i32 / w);
                if last[k].is_some() || self.land.uses[k] != Use::Free || self.built(x + x0, z + z0) {
                    continue;
                }
                let by = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().filter(|(a, b)| (0..w).contains(&(x + a)) && (0..h).contains(&(z + b))).filter_map(|(a, b)| last[((z + b) * w + x + a) as usize]);
                near[k] = by.reduce(|a, b| (a.0.max(b.0), a.1.min(b.1))).map(|(low, high)| if low - 1 > high + 1 { ((low + high) / 2, (low + high) / 2) } else { (low - 1, high + 1) });
            }
        }
        for k in 0..near.len() {
            if let Some((low, high)) = near[k].filter(|_| !ours[k]) {
                let to = self.land.floor[k].clamp(low, high);
                if to != self.land.floor[k] {
                    self.land.floor[k] = to;
                    self.ground[k] = to * 8;
                    self.banks.push(([x0 + k as i32 % w, z0 + k as i32 / w], to));
                }
            }
        }
    }

    /// Lanes no one lives by go: what stays leads from a lot's front, or a
    /// main road, to the square.
    pub fn forget(&mut self, fronts: &[([i32; 4], Dir)]) {
        let [w, h] = self.land.size;
        let n = (w * h) as usize;
        let mut back = vec![usize::MAX; n];
        let mut queue: std::collections::VecDeque<usize> = (0..n).filter(|&k| self.land.uses[k] == Use::Square).collect();
        for &k in &queue {
            back[k] = k;
        }
        let round = |k: usize| {
            let (x, z) = (k as i32 % w, k as i32 / w);
            [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().filter(move |(a, b)| (0..w).contains(&(x + a)) && (0..h).contains(&(z + b))).map(move |(a, b)| ((z + b) * w + x + a) as usize)
        };
        while let Some(k) = queue.pop_front() {
            for m in round(k) {
                if back[m] == usize::MAX && self.land.uses[m].road() && !self.taken[m] {
                    back[m] = k;
                    queue.push_back(m);
                }
            }
        }
        let mut keep = vec![false; n];
        for (r, d) in fronts {
            let s = before(*r, *d, 3);
            for (x, z) in (s[1]..=s[3]).flat_map(|z| (s[0]..=s[2]).map(move |x| (x, z))) {
                let Some(mut k) = self.index(x, z).filter(|&k| back[k] != usize::MAX) else { continue };
                while !keep[k] {
                    keep[k] = true;
                    k = back[k];
                }
            }
        }
        let wide: Vec<bool> = (0..n).map(|k| {
            let (x, z) = (k as i32 % w, k as i32 / w);
            (-1..=1).any(|a| (-1..=1).any(|b| (0..w).contains(&(x + a)) && (0..h).contains(&(z + b)) && keep[((z + b) * w + x + a) as usize]))
        }).collect();
        for (of, wide) in self.land.uses.iter_mut().zip(wide) {
            if *of == Use::Lane && !wide {
                *of = Use::Free;
            }
        }
    }
}

/// Rolling land with lanes across it and a square in its middle, to try a
/// town on.
pub fn trial() -> Land {
    let size = [190, 190];
    let mut uses = vec![Use::Free; 190 * 190];
    let mut floor = Vec::new();
    for z in 0..190 {
        for x in 0..190 {
            floor.push(70 + (3.0 * (x as f64 / 31.0).sin() + 3.0 * (z as f64 / 27.0).cos()).round() as i32);
        }
    }
    let mut lay = |x: f64, z: f64, of: Use| {
        for a in -1..=1 {
            for b in -1..=1 {
                let k = ((z as i32 + b) * 190 + x as i32 + a) as usize;
                if uses[k] != Use::Square {
                    uses[k] = of;
                }
            }
        }
    };
    for t in 0..340 {
        let t = t as f64 / 2.0;
        lay(10.0 + t, 95.0 + 9.0 * (t / 17.0).sin(), Use::Main);
        if t > 20.0 && t < 150.0 {
            lay(95.0 + 7.0 * (t / 13.0).sin(), 15.0 + t, Use::Lane);
            lay(20.0 + t, 60.0 + 5.0 * (t / 11.0).sin(), Use::Lane);
            lay(20.0 + t, 130.0 + 5.0 * (t / 9.0).cos(), Use::Lane);
        }
    }
    for x in 84..107 {
        for z in 84..107 {
            uses[z * 190 + x] = Use::Square;
        }
    }
    Land { at: [-100, 300], size, floor, uses, centre: [-5, 395] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};

    /// From the square one walks to every door by steps of a block at most,
    /// and each stands level with the ground before it, on even land and on
    /// a hillside.
    #[test]
    fn one_walks_to_every_door() {
        for (seed, steep) in [(1, 0.0), (2, 0.0), (3, 0.22), (4, 0.3)] {
            for build in [crate::facade::medieval_town_on, crate::facade::desert_town_on, crate::facade::japanese_town_on] {
                for wealth in [0.0, 1.0] {
                    let mut land = trial();
                    let wide = land.size[0];
                    for (k, f) in land.floor.iter_mut().enumerate() {
                        *f += ((k as i32 % wide) as f64 * steep) as i32;
                    }
                    let centre = land.centre;
                    let t = build(land, &Ask { seed, houses: 30, wealth, slope: 5 });
                    let floors: HashMap<[i32; 2], i32> = t.floors.iter().copied().collect();
                    let built = |c: [i32; 2]| t.lots.iter().any(|l| c[0] >= l.rect[0] && c[0] <= l.rect[2] && c[1] >= l.rect[1] && c[1] <= l.rect[3]);
                    let mut seen = std::collections::HashSet::from([centre]);
                    let mut open = VecDeque::from([centre]);
                    while let Some(c) = open.pop_front() {
                        for s in Dir::ALL.map(Dir::step) {
                            let q = [c[0] + s[0], c[1] + s[1]];
                            if floors.get(&q).is_some_and(|h| (h - floors[&c]).abs() <= 1) && !built(q) && seen.insert(q) {
                                open.push_back(q);
                            }
                        }
                    }
                    let mut lost = Vec::new();
                    for h in t.homes.iter().filter(|h| h.cells.rule & super::super::homes::VERANDA == 0) {
                        let p = h.door();
                        if !seen.contains(&p) || (floors[&p] - h.origin[1] - 1).abs() > 1 {
                            lost.push((p, floors.get(&p).copied(), h.origin[1] + 1));
                        }
                    }
                    assert!(lost.is_empty(), "seed {seed}, slope {steep}, wealth {wealth}, style {}: {lost:?}", t.homes[0].cells.style);
                }
            }
        }
    }
}
