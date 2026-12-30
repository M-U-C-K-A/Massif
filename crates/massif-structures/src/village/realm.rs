//! The villages of one map together: the land each has in its sway, the
//! fashion a larger one passes to a smaller, and the roads between them.
//!
//! Nothing here is a template. A village's land is what one walks to from its
//! square, up its slopes and over its waters; two villages are neighbours
//! where their lands touch; a road is there because people go from one to the
//! other, runs where that costs them least, takes the roads there are when
//! that is shorter, and is as wide as it is used.

use super::survey::Neighbour;
use crate::ground::Ground;
use massif_core::local_materials::{Fashion, Palette};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

/// The side of the squares a village's land is measured in.
pub const CELL: i32 = 8;
/// The side of the squares a road is sought in.
const FINE: i32 = 2;
/// What a block of a road costs to walk, the open land's being 1.
const ON_ROAD: f32 = 0.35;
/// Fewer trips than this between two villages lay no road.
pub const TRIPS: f32 = 5.0;

type Cell = (i32, i32);
const AROUND: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

/// A village as its neighbours see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub id: u32,
    /// Its square.
    pub at: [i32; 2],
    /// How many houses it has: what draws people to it.
    pub houses: u32,
}

impl Seat {
    fn draw(&self) -> f32 {
        (self.houses.max(1) as f32).sqrt()
    }

    /// How far its land goes, in blocks of flat ground walked: 440 for 30
    /// houses, 180 for five.
    pub fn reach(&self) -> f32 {
        80.0 * self.draw()
    }
}

/// The lands of the villages of a map.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Realms {
    /// Whose each square of [`CELL`] blocks is, by its place among the
    /// seats, and what it costs to walk there from its square.
    pub cells: BTreeMap<Cell, (usize, f32)>,
    /// The pairs whose lands touch, with what it costs to walk from one
    /// square to the other.
    pub neighbours: Vec<(usize, usize, f32)>,
}

impl Realms {
    /// The village (by its place among the seats) column `x`, `z` belongs to.
    pub fn owner(&self, x: i32, z: i32) -> Option<usize> {
        self.cells.get(&(x.div_euclid(CELL), z.div_euclid(CELL))).map(|c| c.0)
    }

    /// How many squares of [`CELL`] blocks village `k` has.
    pub fn size(&self, k: usize) -> usize {
        self.cells.values().filter(|c| c.0 == k).count()
    }
}

/// The land's height over squares of `side` blocks, the middle of a few
/// columns so that a single step of the land is no cliff; none where there
/// is no land. Water costs what swimming or a bridge does.
struct Relief<'a> {
    ground: &'a dyn Ground,
    side: i32,
    known: HashMap<Cell, Option<(f32, bool)>>,
}

impl<'a> Relief<'a> {
    fn new(ground: &'a dyn Ground, side: i32) -> Relief<'a> {
        Relief { ground, side, known: HashMap::new() }
    }

    fn at(&mut self, c: Cell) -> Option<(f32, bool)> {
        let (g, s) = (self.ground, self.side);
        *self.known.entry(c).or_insert_with(|| {
            let (x, z) = (c.0 * s + s / 2, c.1 * s + s / 2);
            let mut sum = 0.0;
            for (dx, dz) in [(0, 0), (3, 3), (3, -3), (-3, 3), (-3, -3)] {
                let y = g.floor(x + dx, z + dz);
                if y <= g.min_y() {
                    return None;
                }
                sum += y.max(g.surface(x + dx, z + dz)) as f32;
            }
            Some((sum / 5.0, g.surface(x, z) > g.floor(x, z)))
        })
    }

    /// What it costs to walk from square `a` to `b` beside it, in blocks of
    /// flat ground: a third more up or down one in ten, twice as much one in
    /// four, and a block of water as five.
    fn step(&mut self, a: Cell, b: Cell) -> Option<f32> {
        let ((ha, _), (hb, wet)) = (self.at(a)?, self.at(b)?);
        let run = self.side as f32 * if a.0 != b.0 && a.1 != b.1 { std::f32::consts::SQRT_2 } else { 1.0 };
        let slope = (hb - ha).abs() / run;
        Some(run * (1.0 + 2.0 * slope + 12.0 * slope * slope) * if wet { 5.0 } else { 1.0 })
    }
}

/// A cost in the heap: thousandths of a block, whole so that it has an order.
fn key(v: f32) -> u64 {
    (v * 1000.0) as u64
}

/// What it costs to walk from column `at` to every square of [`CELL`] within
/// `reach`.
fn spread(relief: &mut Relief, at: [i32; 2], reach: f32) -> HashMap<Cell, f32> {
    let start = (at[0].div_euclid(relief.side), at[1].div_euclid(relief.side));
    let mut cost = HashMap::from([(start, 0.0f32)]);
    let mut heap = BinaryHeap::from([Reverse((0u64, start))]);
    while let Some(Reverse((k, c))) = heap.pop() {
        let here = cost[&c];
        if k > key(here) {
            continue;
        }
        for d in AROUND {
            let n = (c.0 + d.0, c.1 + d.1);
            let Some(s) = relief.step(c, n) else { continue };
            let total = here + s;
            if total <= reach && cost.get(&n).is_none_or(|&o| total < o) {
                cost.insert(n, total);
                heap.push(Reverse((key(total), n)));
            }
        }
    }
    cost
}

/// The lands of `seats`: each square goes to the village one gets to most
/// cheaply for its size (what it costs, over the square root of its houses:
/// where the sway of two towns balances), within the reach of each.
pub fn realms(ground: &dyn Ground, seats: &[Seat]) -> Realms {
    let mut relief = Relief::new(ground, CELL);
    let walks: Vec<HashMap<Cell, f32>> = seats.iter().map(|s| spread(&mut relief, s.at, s.reach())).collect();
    let mut cells: BTreeMap<Cell, (usize, f32)> = BTreeMap::new();
    for (k, walk) in walks.iter().enumerate() {
        for (&c, &cost) in walk {
            let better = cells.get(&c).is_none_or(|&(o, other)| (cost / seats[k].draw(), k) < (other / seats[o].draw(), o));
            if better {
                cells.insert(c, (k, cost));
            }
        }
    }
    // Where two lands touch, and the cheapest way across.
    let mut touch: BTreeMap<(usize, usize), f32> = BTreeMap::new();
    for (&c, &(k, cost)) in &cells {
        for d in [(1, 0), (0, 1)] {
            let n = (c.0 + d.0, c.1 + d.1);
            if let Some(&(o, other)) = cells.get(&n)
                && o != k
                && let Some(s) = relief.step(c, n)
            {
                let e = touch.entry((k.min(o), k.max(o))).or_insert(f32::MAX);
                *e = e.min(cost + s + other);
            }
        }
    }
    Realms { cells, neighbours: touch.into_iter().map(|((a, b), c)| (a, b, c)).collect() }
}

/// The trips between two villages `cost` apart: the more houses at both ends
/// and the nearer, the more.
pub fn trips(a: &Seat, b: &Seat, cost: f32) -> f32 {
    (a.houses * b.houses) as f32 / (cost / 100.0).max(1.0).powi(2)
}

/// The fashion that reaches a village of `houses` houses round `centre`: that
/// of the larger village of `others` whose pull is strongest, the more so the
/// larger and the nearer it is, seven houses in ten at most.
pub fn fashion(ground: &dyn Ground, centre: [i32; 2], houses: u32, others: &[Neighbour]) -> Option<Box<Fashion>> {
    let me = Seat { id: 0, at: centre, houses };
    let larger: Vec<&Neighbour> = others.iter().filter(|o| o.houses * 4 > houses * 5).collect();
    if larger.is_empty() {
        return None;
    }
    let reach = |o: &Neighbour| Seat { id: o.id, at: o.at, houses: o.houses }.reach() + me.reach();
    let far = larger.iter().map(|o| reach(o)).fold(0.0, f32::max);
    let walk = spread(&mut Relief::new(ground, CELL), centre, far);
    let pull = |o: &Neighbour| {
        let cost = *walk.get(&(o.at[0].div_euclid(CELL), o.at[1].div_euclid(CELL)))?;
        let near = 1.0 - cost / reach(o);
        let size = 1.0 - houses as f32 / o.houses as f32;
        Some((near.max(0.0) * size * 1.6).min(0.7))
    };
    let (o, share) = larger.into_iter().filter_map(|o| Some((o, pull(o)?))).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.id.cmp(&a.0.id)))?;
    // (By steps: a path trodden since between the two changes nothing.)
    let share = (share * 20.0).round() / 20.0;
    // (What it took from a larger one yet goes no further.)
    (share >= 0.05).then(|| Box::new(Fashion { from: o.id, share, palette: Palette { fashion: None, ..o.palette.clone() } }))
}

/// What stands on the land already, by columns.
#[derive(Debug, Clone, Default)]
pub struct Standing {
    /// Where one walks: the streets of the villages, the paths of the map.
    pub ways: HashSet<Cell>,
    /// Where no road goes: houses, gardens, fields.
    pub taken: HashSet<Cell>,
}

/// A road between villages, or the part of one no road was there for.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// The villages it was laid for, by their places among the seats.
    pub between: (usize, usize),
    /// Its middle line, a point every few blocks, from a street, a road or a
    /// square to another.
    pub line: Vec<[i32; 2]>,
    /// The trips that take it, those of other villages with them.
    pub trips: f32,
}

impl Link {
    /// How wide it is: a footpath two blocks wide, a highway five.
    pub fn width(&self) -> i32 {
        match self.trips {
            t if t < 12.0 => 2,
            t if t < 30.0 => 3,
            t if t < 70.0 => 4,
            _ => 5,
        }
    }
}

/// The way from `a` to `b` that costs least, in squares of [`FINE`] blocks.
fn way(relief: &mut Relief, a: Cell, b: Cell, ways: &HashSet<Cell>, taken: &HashSet<Cell>) -> Option<Vec<Cell>> {
    let far = |c: Cell| {
        let (x, z) = ((c.0 - b.0).abs() as f32, (c.1 - b.1).abs() as f32);
        FINE as f32 * ON_ROAD * (x.max(z) + (std::f32::consts::SQRT_2 - 1.0) * x.min(z))
    };
    // Room to go round: past the two ends by their distance.
    let span = (a.0 - b.0).abs().max((a.1 - b.1).abs()).max(64);
    let (lo, hi) = ((a.0.min(b.0) - span, a.1.min(b.1) - span), (a.0.max(b.0) + span, a.1.max(b.1) + span));
    let mut cost = HashMap::from([(a, 0.0f32)]);
    let mut came: HashMap<Cell, Cell> = HashMap::new();
    let mut done: HashSet<Cell> = HashSet::new();
    let mut heap = BinaryHeap::from([Reverse((key(far(a)), a))]);
    while let Some(Reverse((_, c))) = heap.pop() {
        if c == b {
            let mut out = vec![b];
            while let Some(&p) = came.get(out.last().expect("one")) {
                out.push(p);
            }
            out.reverse();
            return Some(out);
        }
        if !done.insert(c) {
            continue;
        }
        let here = cost[&c];
        for d in AROUND {
            let n = (c.0 + d.0, c.1 + d.1);
            if n.0 < lo.0 || n.1 < lo.1 || n.0 > hi.0 || n.1 > hi.1 || taken.contains(&n) && n != b {
                continue;
            }
            // (Not between two houses touching corner to corner.)
            if d.0 != 0 && d.1 != 0 && taken.contains(&(c.0 + d.0, c.1)) && taken.contains(&(c.0, c.1 + d.1)) {
                continue;
            }
            let Some(s) = relief.step(c, n) else { continue };
            // On a road, the slope is its own, eased when it was laid.
            let s = if ways.contains(&n) { FINE as f32 * ON_ROAD * if d.0 != 0 && d.1 != 0 { std::f32::consts::SQRT_2 } else { 1.0 } } else { s };
            let total = here + s;
            if cost.get(&n).is_none_or(|&o| total < o) {
                cost.insert(n, total);
                came.insert(n, c);
                heap.push(Reverse((key(total + far(n)), n)));
            }
        }
    }
    None
}

/// Line `line` with fewer points, none of them moved, never `far` blocks or
/// more from where it went, nor across what is `taken`.
fn eased(line: &[Cell], far: f32, taken: &HashSet<Cell>) -> Vec<Cell> {
    let (Some(&a), Some(&b)) = (line.first(), line.last()) else { return Vec::new() };
    if line.len() < 3 {
        return line.to_vec();
    }
    let off = |p: Cell| {
        let (dx, dz) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
        let l = dx.hypot(dz).max(1e-3);
        ((p.0 - a.0) as f32 * dz - (p.1 - a.1) as f32 * dx).abs() / l
    };
    let (k, d) = line.iter().enumerate().skip(1).take(line.len() - 2).map(|(k, p)| (k, off(*p))).fold((line.len() / 2, 0.0), |m, v| if v.1 > m.1 { v } else { m });
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    let clear = (0..=n).all(|i| {
        let t = i as f32 / n as f32;
        !taken.contains(&((a.0 as f32 + (b.0 - a.0) as f32 * t).round() as i32, (a.1 as f32 + (b.1 - a.1) as f32 * t).round() as i32))
    });
    // (A point now and then on a long straight, for the land's heights.)
    if d * (FINE as f32) < far && clear && line.len() < 40 {
        return vec![a, b];
    }
    let mut out = eased(&line[..=k], far, taken);
    out.extend(eased(&line[k..], far, taken).into_iter().skip(1));
    out
}

/// The roads between `seats`, whose lands are `realms`, over what is
/// `standing`: the pairs with most trips first, each on the way that costs
/// least, along the roads there are where that is no longer. Only what is
/// new is given.
pub fn links(ground: &dyn Ground, seats: &[Seat], realms: &Realms, standing: &Standing) -> Vec<Link> {
    let fine = |c: Cell| (c.0.div_euclid(FINE), c.1.div_euclid(FINE));
    let mut ways: HashSet<Cell> = standing.ways.iter().map(|c| fine(*c)).collect();
    // (A street between two houses is a street, however near they stand.)
    let taken: HashSet<Cell> = standing.taken.iter().map(|c| fine(*c)).filter(|c| !ways.contains(c)).collect();
    let mut relief = Relief::new(ground, FINE);
    let mut pairs: Vec<(usize, usize, f32)> = realms.neighbours.iter().map(|&(a, b, c)| (a, b, trips(&seats[a], &seats[b], c))).filter(|p| p.2 >= TRIPS).collect();
    pairs.sort_by(|a, b| b.2.total_cmp(&a.2).then((a.0, a.1).cmp(&(b.0, b.1))));
    let mut out: Vec<Link> = Vec::new();
    // Which road each square is of.
    let mut of: HashMap<Cell, usize> = HashMap::new();
    for (a, b, t) in pairs {
        let Some(line) = way(&mut relief, fine(seats[a].at.into()), fine(seats[b].at.into()), &ways, &taken) else { continue };
        // The roads it takes, each used by its trips once.
        let used: HashSet<usize> = line.iter().filter_map(|c| of.get(c).copied()).collect();
        for k in used {
            out[k].trips += t;
        }
        // The parts where there is none, from the last square of a road to
        // the first of the next.
        //
        // A few squares of a street it only crosses are no part of the way
        // walked before: the road goes on, not a stub past them.
        let mut old: Vec<bool> = line.iter().map(|c| ways.contains(c)).collect();
        let runs: Vec<(usize, usize, bool)> = {
            let mut out: Vec<(usize, usize, bool)> = Vec::new();
            for (k, &o) in old.iter().enumerate() {
                match out.last_mut() {
                    Some(r) if r.2 == o => r.1 = k + 1,
                    _ => out.push((k, k + 1, o)),
                }
            }
            out
        };
        for w in runs.windows(3) {
            if w[1].2 && w[1].1 - w[1].0 < 12 && w[0].1 - w[0].0 >= 6 && w[2].1 - w[2].0 >= 3 {
                old[w[1].0..w[1].1].fill(false);
            }
        }
        let mut from = 0;
        while from < line.len() {
            if old[from] {
                from += 1;
                continue;
            }
            let end = (from..line.len()).find(|&k| old[k]).unwrap_or(line.len());
            let (i, j) = (from.saturating_sub(1), end.min(line.len() - 1));
            // (A gap of a few blocks between two streets is a corner cut.)
            if j - i >= 6 {
                let k = out.len();
                let points = eased(&line[i..=j], 3.0, &taken);
                out.push(Link { between: (a, b), line: points.iter().map(|c| [c.0 * FINE + FINE / 2, c.1 * FINE + FINE / 2]).collect(), trips: t });
                for &c in &line[from..end] {
                    of.insert(c, k);
                }
            }
            from = end;
        }
        ways.extend(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::{Flat, WorldBlock};
    use massif_core::local_materials::Stone;

    /// Flat land at 64 but for a ridge along x = 200, 40 high, with a pass at
    /// z = 150.
    struct Ridge;

    impl Ground for Ridge {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            self.floor(x, z)
        }
        fn floor(&self, x: i32, z: i32) -> i32 {
            let wall = (40 - (x - 200).abs()).max(0);
            64 + wall * ((z - 150).abs() - 12).clamp(0, 20) / 20
        }
        fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
            if y < self.floor(x, z) { WorldBlock::Solid("minecraft:stone".into()) } else { WorldBlock::Air }
        }
    }

    const FLAT: Flat = Flat { height: 64, water: None };

    fn seat(id: u32, x: i32, z: i32, houses: u32) -> Seat {
        Seat { id, at: [x, z], houses }
    }

    #[test]
    fn a_larger_village_has_more_land_and_a_ridge_ends_it() {
        let seats = [seat(1, 0, 0, 36), seat(2, 300, 0, 9)];
        let r = realms(&FLAT, &seats);
        assert!(r.size(0) > 3 * r.size(1), "{} {}", r.size(0), r.size(1));
        // Between them, two thirds of the way to the smaller.
        assert_eq!((r.owner(180, 0), r.owner(230, 0)), (Some(0), Some(1)));
        assert_eq!(r.neighbours.len(), 1);
        assert!((r.neighbours[0].2 - 300.0).abs() < 20.0, "{:?}", r.neighbours);
        // The same land with a ridge across: less of it beyond.
        let alone = [seat(1, 0, 0, 30)];
        let (open, shut) = (realms(&FLAT, &alone), realms(&Ridge, &alone));
        let beyond = |r: &Realms| r.cells.keys().filter(|c| c.0 * CELL > 240).count();
        assert!(beyond(&shut) * 2 < beyond(&open), "{} of {}", beyond(&shut), beyond(&open));
        // Not a circle: further through the pass than over the crest.
        let pass = shut.cells.get(&(26, 18)).expect("through the pass").1;
        assert!(shut.cells.get(&(26, -10)).is_none_or(|crest| pass < crest.1));
    }

    #[test]
    fn a_road_goes_by_the_pass_and_others_join_it() {
        let seats = [seat(1, 40, 0, 30), seat(2, 360, 0, 30), seat(3, 40, 260, 12)];
        let r = realms(&Ridge, &seats);
        let roads = links(&Ridge, &seats, &r, &Standing::default());
        assert!(!roads.is_empty());
        let first = &roads[0];
        // Across the ridge in the pass, every road of them.
        for l in &roads {
            for w in l.line.windows(2).filter(|w| (w[0][0] < 200) != (w[1][0] < 200)) {
                let t = (200 - w[0][0]) as f32 / (w[1][0] - w[0][0]) as f32;
                let z = w[0][1] as f32 + (w[1][1] - w[0][1]) as f32 * t;
                assert!((z - 150.0).abs() < 34.0, "over the ridge at z = {z}: {:?}", l.line);
            }
        }
        assert!(first.trips >= TRIPS);
        assert_eq!(links(&Ridge, &seats, &r, &Standing::default()), roads, "the same each time");
    }

    #[test]
    fn a_shared_road_is_wider_and_no_house_is_crossed() {
        // Two hamlets past each other on one side, a town on the other.
        let seats = [seat(1, 0, 0, 40), seat(2, 260, 10, 12), seat(3, 420, 0, 12)];
        let r = realms(&FLAT, &seats);
        let mut standing = Standing::default();
        standing.taken.extend((100..130).flat_map(|x| (-20..30).map(move |z| (x, z))));
        let roads = links(&FLAT, &seats, &r, &standing);
        for l in &roads {
            for w in l.line.windows(2) {
                let n = (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs()).max(1);
                for i in 0..=n {
                    let c = (w[0][0] + (w[1][0] - w[0][0]) * i / n, w[0][1] + (w[1][1] - w[0][1]) * i / n);
                    assert!(!(c.0 > 101 && c.0 < 128 && c.1 > -19 && c.1 < 28), "through the houses at {c:?}");
                }
            }
        }
        // No road beside another: the far hamlet's goes by the near one.
        assert_eq!(roads.len(), 2, "{roads:?}");
    }

    #[test]
    fn too_far_or_too_small_no_road() {
        let far = [seat(1, 0, 0, 30), seat(2, 900, 0, 30)];
        let r = realms(&FLAT, &far);
        assert!(r.neighbours.is_empty() && links(&FLAT, &far, &r, &Standing::default()).is_empty());
        let small = [seat(1, 0, 0, 3), seat(2, 200, 0, 3)];
        let r = realms(&FLAT, &small);
        assert_eq!(r.neighbours.len(), 1);
        assert!(links(&FLAT, &small, &r, &Standing::default()).is_empty());
    }

    #[test]
    fn fashion_goes_from_the_larger_to_the_smaller() {
        let palette = Palette { stone: Some(Stone::Granite), wood: Some("spruce".into()), ..Palette::default() };
        let town = |x: i32| Neighbour { id: 9, at: [x, 0], houses: 40, palette: palette.clone() };
        let near = fashion(&FLAT, [0, 0], 10, &[town(200)]).expect("a town near");
        let farther = fashion(&FLAT, [0, 0], 10, &[town(450)]).expect("a town");
        assert!(near.share > farther.share && near.from == 9 && near.share <= 0.7);
        assert!(fashion(&FLAT, [0, 0], 40, &[town(200)]).is_none(), "none from one no larger");
        assert!(fashion(&FLAT, [0, 0], 10, &[town(2000)]).is_none(), "none from afar");
        // A ridge between them: less of it.
        assert!(fashion(&Ridge, [0, -100], 10, &[Neighbour { at: [300, -100], ..town(0) }]).is_none_or(|f| f.share < fashion(&FLAT, [0, -100], 10, &[Neighbour { at: [300, -100], ..town(0) }]).unwrap().share));
    }
}
