//! Dressing a cave of a map picked by one of its blocks, whatever made it: a
//! cave layer, a terrain graph, a brush.
//!
//! The caves of a map join into one another for thousands of blocks, so a
//! part of them is dressed: what one can walk or swim to from the block
//! picked without going farther from it than a reach, nor out of the columns
//! allowed. Where the cave goes on past it, what covers it thins out, and no
//! water is laid that would run on.
//!
//! The map is only read: what comes out is a structure to add to it.

use super::*;

/// What to dress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    /// A block of the cave's air, or of its water.
    pub at: [i32; 3],
    /// How far from it, in blocks.
    pub reach: i32,
}

/// The nearest and the farthest a part of a cave reaches.
pub const REACH: (i32, i32) = (16, 160);

/// Leaves out every structure.
const EVERY: u32 = u32::MAX;

/// Why a cave was not dressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Not {
    /// No cave there.
    NoCave,
    /// It was told to stop.
    Stopped,
}

/// A part of a cave dressed.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub did: Dressed,
    /// To add to the map (its number is 0, its colours are not worked out).
    pub structure: Structure,
    /// How many blocks of air and water it is of.
    pub size: usize,
}

/// The block of cave of column `(x, z)` nearest to height `y`: its air, or
/// its water. With it, the structure that dresses the cave there already.
pub fn nearest(dim: &Dimension, x: i32, y: i32, z: i32) -> Option<([i32; 3], Option<u32>)> {
    let cave = |r: &Room, k: i32| r.hollow([x, k, z]);
    let find = |r: &Room| (dim.min_y..dim.max_y).filter(|&k| cave(r, k)).min_by_key(|k| ((k - y).abs(), *k)).map(|k| [x, k, z]);
    let bare = Room::read(dim, ([x, dim.min_y, z], [x + 1, dim.max_y, z + 1]), 0, Some(EVERY));
    let at = find(&bare)?;
    // From its floor to its roof there.
    let end = |way: i32| (1..).find(|k| !cave(&bare, at[1] + way * k)).unwrap_or(0) * way + at[1];
    let (floor, roof) = (end(-1), end(1));
    let mut blocks = Vec::new();
    let of = |s: &&Arc<Structure>| {
        (-2..=2).any(|dx| {
            (-2..=2).any(|dz| {
                s.column(x + dx, z + dz, &mut blocks);
                blocks.iter().any(|b| floor - 1 <= b.0 && b.0 <= roof + 1)
            })
        })
    };
    let near = crate::coords::BlockRect::new(x - 2, z - 2, x + 3, z + 3);
    Some((at, dim.structures.iter().rev().filter(|s| s.dresses() && !s.columns().intersect(&near).is_empty()).find(of).map(|s| s.id)))
}

/// The tallest cave of column `(x, z)`, by a block in the middle of it; of
/// the nearest column that has one, up to `about` blocks away, when it has
/// none a player could stand in.
pub fn tallest(dim: &Dimension, x: i32, z: i32, about: i32) -> Option<[i32; 3]> {
    let r = Room::read(dim, ([x - about, dim.min_y, z - about], [x + about + 1, dim.max_y, z + about + 1]), 0, Some(EVERY));
    let mut columns: Vec<[i32; 2]> = (-about..=about).flat_map(|i| (-about..=about).map(move |j| [i, j])).filter(|[i, j]| i * i + j * j <= about * about).collect();
    columns.sort_by_key(|[i, j]| (i * i + j * j, *i, *j));
    columns.into_iter().map(|[i, j]| (x + i, z + j)).find_map(|(x, z)| r.tallest(x, z).filter(|t| t.0 > 1).map(|(_, y)| [x, y, z]))
}

/// The block of a cave nearest to `p`, up to `about` blocks away: that of the
/// cave whose wall was pointed at.
pub fn beside(dim: &Dimension, p: [i32; 3], about: i32) -> Option<[i32; 3]> {
    let lo = [p[0] - about, (p[1] - about).max(dim.min_y), p[2] - about];
    let hi = [p[0] + about + 1, (p[1] + about + 1).min(dim.max_y), p[2] + about + 1];
    if lo[1] >= hi[1] {
        return None;
    }
    let r = Room::read(dim, (lo, hi), 0, Some(EVERY));
    let all = (lo[1]..hi[1]).flat_map(|y| (lo[2]..hi[2]).flat_map(move |z| (lo[0]..hi[0]).map(move |x| [x, y, z])));
    all.filter(|&q| r.hollow(q)).min_by_key(|q| ((0..3).map(|k| (q[k] - p[k]).pow(2)).sum::<i32>(), *q))
}

/// The caves of a tile as seen from over the land: for each column, how tall
/// its tallest is (0: none) and the height of the middle of it.
pub fn plan(dim: &Dimension, tile: TilePos) -> Vec<(u16, i16)> {
    let (x, z) = tile.origin();
    let r = Room::read(dim, ([x, dim.min_y, z], [x + 128, dim.max_y, z + 128]), 0, Some(EVERY));
    (0..TILE_AREA).map(|c| r.tallest(x + (c % 128) as i32, z + (c / 128) as i32).map_or((0, 0), |(tall, y)| (tall as u16, y as i16))).collect()
}

/// Dresses the cave at `spot`, in the columns `within` only. Structure
/// `without` of the map, dressing it before, is taken as not there.
pub fn dress_here(dim: &Dimension, spot: Spot, within: impl Fn(i32, i32) -> bool, dressing: &Dressing, without: Option<u32>, stop: &AtomicBool) -> Result<Part, Not> {
    let far = spot.reach.clamp(REACH.0, REACH.1);
    let at = spot.at;
    let box_of = |lo: P, hi: P| (lo, [hi[0], hi[1].min(dim.max_y), hi[2]]);
    let (lo, hi) = box_of([at[0] - far - 2, (at[1] - far - 2).max(dim.min_y), at[2] - far - 2], add(at, [far + 3; 3]));
    if lo[1] >= hi[1] {
        return Err(Not::NoCave);
    }
    let mut r = Room::read(dim, (lo, hi), dressing.seed, without);
    if stop.load(Ordering::Relaxed) {
        return Err(Not::Stopped);
    }
    // What one can get to. (From the map's last column, of what is beside.)
    let at = (-1..=1).flat_map(|i| (-1..=1).map(move |k| [i, 0, k])).map(|d| (d[0] * d[0] + d[2] * d[2], add(at, d))).filter(|p| r.hollow(p.1)).min().ok_or(Not::NoCave)?.1;
    let start = r.at(at).ok_or(Not::NoCave)?;
    let mut seen = vec![false; r.kind.len()];
    seen[start] = true;
    let mut way = VecDeque::from([at]);
    let (mut size, mut goes_on) = (0, false);
    let (mut low, mut high) = (at, at);
    while let Some(p) = way.pop_front() {
        size += 1;
        for k in 0..3 {
            (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
        }
        for q in SIDES.into_iter().chain([[0, -1, 0], [0, 1, 0]]).map(|d| add(p, d)) {
            let Some(i) = r.at(q).filter(|&i| r.hollow(q) && !seen[i]) else { continue };
            if !within(q[0], q[2]) {
                continue;
            }
            if (0..3).map(|k| (q[k] - at[k]).pow(2)).sum::<i32>() > far * far {
                goes_on = true;
                continue;
            }
            seen[i] = true;
            way.push_back(q);
        }
    }
    // The rest is not its to dress, nor to let water into.
    for (kind, _) in r.kind.iter_mut().zip(&seen).filter(|(k, s)| matches!(**k, CAVE | WET) && !**s) {
        *kind = OPEN;
    }
    drop(seen);
    // (The land over it is, where trees of the look stand on it.)
    let trees = dressing.look.growths.iter().any(|g| g.place == Place::Land);
    let top = if trees { r.top.iter().copied().max().unwrap_or(high[1]).max(high[1]) + 14 } else { high[1] + 4 };
    r = r.cut_to([low[0] - 4, low[1] - 4, low[2] - 4], [high[0] + 5, top, high[2] + 5]);
    if dressing.look.lava {
        r.with_lava(dim.kind == DimensionKind::Nether);
    }
    r.edge = goes_on.then_some((at, far as f32));
    match clothe(r, dressing, at, None, stop) {
        Some((did, structure)) => Ok(Part { did, structure, size }),
        None if stop.load(Ordering::Relaxed) => Err(Not::Stopped),
        None => Err(Not::NoCave),
    }
}

impl Inside {
    /// What one can get to from `spot`, with what dresses it.
    pub fn here(dim: &Dimension, spot: Spot) -> Option<Self> {
        let far = spot.reach;
        let lo = add(spot.at, [-far - 2; 3]);
        let mut r = Room::read(dim, ([lo[0], lo[1].max(dim.min_y), lo[2]], add(spot.at, [far + 3; 3])), 0, None);
        let mut seen = vec![false; r.kind.len()];
        let mut way = vec![spot.at];
        seen[r.at(spot.at)?] = true;
        while let Some(p) = way.pop() {
            for q in SIDES.into_iter().chain([[0, -1, 0], [0, 1, 0]]).map(|d| add(p, d)) {
                if let Some(i) = r.at(q).filter(|&i| r.kind[i] != ROCK && r.kind[i] != OPEN && !seen[i]) {
                    seen[i] = true;
                    way.push(q);
                }
            }
        }
        r.kind.iter_mut().zip(&seen).filter(|(k, s)| !**s && **k != ROCK).for_each(|(k, _)| *k = OPEN);
        Some(Inside(r))
    }

    /// Whether a block is air of the cave, not of what is out of reach.
    pub fn cave(&self, p: [i32; 3]) -> bool {
        self.0.of(p) == CAVE
    }

    /// The places to see it from within `near` blocks of `at`, `n` of them at
    /// the most, the best first and none like another: an eye, and which way
    /// it looks.
    pub fn views(&self, at: [i32; 3], near: i32, n: usize) -> Vec<([f32; 3], [f32; 3])> {
        // How far one sees from `e` toward `d`.
        let ray = |e: [f32; 3], d: [f32; 3], most: f32| (1..(most * 2.0) as i32).take_while(|&s| self.cave([0, 1, 2].map(|k| (e[k] + d[k] * s as f32 * 0.5).floor() as i32))).count() as f32 * 0.5;
        let off = |p: P| (0..3).map(|k| (p[k] - at[k]).pow(2)).sum::<i32>();
        let mut all: Vec<(f32, [f32; 3], [f32; 3])> = Vec::new();
        for p in self.air().into_iter().filter(|&p| (0..3).all(|k| p[k] % 3 == 0) && off(p) < near * near) {
            let e = p.map(|v| v as f32 + 0.5);
            for (turn, tilt) in (0..16).flat_map(|t| [-0.22f32, 0.0].map(move |v| (t as f32 * std::f32::consts::TAU / 16.0, v))) {
                let d = |a: f32, b: f32| [(turn + a).sin() * (tilt + b).cos(), (tilt + b).sin(), -(turn + a).cos() * (tilt + b).cos()];
                let around = [(-0.75, 0.0), (0.75, 0.0), (0.0, 0.42), (0.0, -0.42), (0.5, 0.3), (-0.5, 0.3), (0.5, -0.3), (-0.5, -0.3)].map(|(a, b)| ray(e, d(a, b), 24.0));
                let ahead = [(0.0, 0.0), (0.25, 0.0), (-0.25, 0.0), (0.0, -0.15)].map(|(a, b)| ray(e, d(a, b), 48.0));
                all.push((ahead.iter().sum::<f32>() / 4.0 + around.iter().sum::<f32>() / 8.0 + 3.0 * around.iter().copied().fold(5.0, f32::min), e, d(0.0, 0.0)));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut kept: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for (_, e, d) in all {
            let apart = |o: &([f32; 3], [f32; 3])| (0..3).map(|k| (e[k] - o.0[k]).powi(2)).sum::<f32>() > 400.0 || (0..3).map(|k| d[k] * o.1[k]).sum::<f32>() < 0.2;
            if kept.len() < n && kept.iter().all(apart) {
                kept.push((e, d));
            }
        }
        kept
    }

    /// Every block of air of the cave.
    pub fn air(&self) -> Vec<[i32; 3]> {
        self.0.cells().filter(|&p| self.0.of(p) == CAVE).collect()
    }
}

impl Room {
    /// Whether a block is of a cave: its air, or its water, which that of the
    /// seas and lakes over the land is not.
    fn hollow(&self, p: P) -> bool {
        match self.of(p) {
            CAVE => true,
            WET => p[1] < self.top[self.column(p[0], p[2])],
            _ => false,
        }
    }

    /// The tallest cave of a column: how tall, and the height of its middle.
    fn tallest(&self, x: i32, z: i32) -> Option<(i32, i32)> {
        let (mut best, mut from) = (None::<(i32, i32)>, None);
        for y in self.lo[1]..=self.lo[1] + self.size[1] {
            match (self.hollow([x, y, z]), from) {
                (true, None) => from = Some(y),
                (false, Some(y0)) => {
                    if best.is_none_or(|b| y - y0 > b.0) {
                        best = Some((y - y0, (y0 + y) / 2));
                    }
                    from = None;
                }
                _ => {}
            }
        }
        best
    }

    /// The part of it in the box `lo..hi`.
    fn cut_to(self, lo: P, hi: P) -> Room {
        let lo = [0, 1, 2].map(|k| lo[k].max(self.lo[k]));
        let size = [0, 1, 2].map(|k| hi[k].min(self.lo[k] + self.size[k]) - lo[k]);
        let (all, area) = ((size[0] * size[1] * size[2]) as usize, (size[0] * size[2]) as usize);
        let mut out = Room { edge: self.edge, lo, size, kind: Vec::with_capacity(all), set: vec![0; all], held: Vec::with_capacity(all), palette: Vec::new(), numbers: HashMap::new(), top: Vec::with_capacity(area), sky: vec![u16::MAX; area], tier: vec![(0, 0); area], seed: self.seed, fluid: self.fluid, thins: self.thins };
        for y in lo[1]..lo[1] + size[1] {
            for z in lo[2]..lo[2] + size[2] {
                let i = self.at([lo[0], y, z]).expect("in the box");
                out.kind.extend_from_slice(&self.kind[i..i + size[0] as usize]);
                out.held.extend_from_slice(&self.held[i..i + size[0] as usize]);
            }
        }
        for z in lo[2]..lo[2] + size[2] {
            let c = self.column(lo[0], z);
            out.top.extend_from_slice(&self.top[c..c + size[0] as usize]);
        }
        out
    }
}
