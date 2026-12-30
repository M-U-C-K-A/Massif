//! The towns of `village_cultures_tests` on foot, as a player finds them:
//! the houses entered from the street, the floor free behind their doors,
//! their upper floors, the streets' width, what floats and what is cut. It
//! prints what it finds, and fails where a town falls under what these have
//! reached. Run by hand, on the processor alone: `MASSIF_AUDIT=<maps, by commas>
//! MASSIF_CONQUEST_DIR=<an instance> cargo test -p massif-app
//! towns_on_foot -- --nocapture`. The blocks stop the player as the mod's
//! models are drawn, at the middle of each column.

use crate::player::{Blocks, MapBlocks};
use massif_core::settlements::Item;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

type P = [i32; 3];

struct Town {
    lo: P,
    size: P,
    /// 0: air, 1: the land, 2: water, then the states.
    ids: Vec<u16>,
    states: Vec<String>,
    /// What of a block stands in the player's way, in eighths.
    stops: Vec<Option<[i32; 2]>>,
}

impl Town {
    fn index(&self, p: P) -> Option<usize> {
        let q = [p[0] - self.lo[0], p[1] - self.lo[1], p[2] - self.lo[2]];
        (0..3).all(|a| (0..self.size[a]).contains(&q[a])).then(|| ((q[1] * self.size[2] + q[2]) * self.size[0] + q[0]) as usize)
    }
    fn at(&self, p: P) -> u16 {
        self.index(p).map_or(0, |i| self.ids[i])
    }
    /// Nothing in the column between two heights, in eighths.
    fn free(&self, x: i32, z: i32, a: i32, b: i32) -> bool {
        (a.div_euclid(8)..=(b - 1).div_euclid(8)).all(|y| self.stops[self.at([x, y, z]) as usize].is_none_or(|s| y * 8 + s[1] <= a || y * 8 + s[0] >= b))
    }
    /// The height a player stands at with the feet in block `y`.
    fn floor(&self, x: i32, y: i32, z: i32) -> Option<i32> {
        let stop = |y: i32| self.stops[self.at([x, y, z]) as usize];
        let here = stop(y).filter(|s| s[1] < 8).map(|s| y * 8 + s[1]);
        let under = stop(y - 1).filter(|s| s[1] == 8).map(|_| y * 8);
        here.into_iter().chain(under).find(|&h| self.free(x, z, h, h + 15))
    }
}

/// Everything reached from `from` by steps of a block at most, on ways two
/// wide where `wide`.
fn walk(t: &Town, from: impl IntoIterator<Item = P>, wide: bool, within: &dyn Fn(P) -> bool) -> HashSet<P> {
    let room = |p: P, h: i32| !wide || [(0, 0), (-1, 0), (0, -1), (-1, -1)].iter().any(|(a, b)| (0..4).all(|k| {
        let (x, z) = (p[0] + a + k % 2, p[2] + b + k / 2);
        (p[1] - 1..=p[1] + 1).any(|y| t.floor(x, y, z).is_some_and(|g| (g - h).abs() <= 8))
    }));
    let mut next: VecDeque<P> = from.into_iter().filter(|p| t.floor(p[0], p[1], p[2]).is_some_and(|h| room(*p, h))).collect();
    let mut seen: HashSet<P> = next.iter().copied().collect();
    while let Some([x, y, z]) = next.pop_front() {
        let Some(h) = t.floor(x, y, z) else { continue };
        // Up a ladder, and off it at its head.
        let rung = |y: i32| t.states[t.at([x, y, z]) as usize].contains("ladder[");
        if rung(y) && let Some(top) = (y + 1..y + 12).find(|&y| !rung(y)).filter(|&y| t.free(x, z, h, y * 8 + 15)) {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let p = [x + dx, top, z + dz];
                if !seen.contains(&p) && within(p) && t.floor(p[0], top, p[2]) == Some(top * 8) {
                    seen.insert(p);
                    next.push_back(p);
                }
            }
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for v in y - 1..=y + 1 {
                let p = [x + dx, v, z + dz];
                if seen.contains(&p) || !within(p) {
                    continue;
                }
                let Some(g) = t.floor(p[0], v, p[2]) else { continue };
                if (g - h).abs() <= 8 && t.free(x, z, h, h.max(g) + 15) && t.free(p[0], p[2], g, h.max(g) + 15) && room(p, g) {
                    seen.insert(p);
                    next.push_back(p);
                }
            }
        }
    }
    seen
}

fn soft(name: &str) -> bool {
    const SOFT: [&str; 35] = ["_door", "leaves", "branch", "needles", "frond", "flower", "fern", "meadow", "bush", "vine", "ivy", "ladder", "torch", "curtain", "carpet", "wheat", "crop", "reed", "daisy", "lobelia", "plant", "sapling", "cobweb", "chain", "rope", "tall_grass", "lush_grass", "short_grass", "carrot", "potato", "beetroot", "cactus_flower", "petal", "allium", "blossom"];
    name != "minecraft:grass_block" && !name.contains("plank") && SOFT.iter().any(|s| name.contains(s)) || name.ends_with("_grass") && !name.contains("taiga_grass")
}

fn pc(n: usize, of: usize) -> String {
    format!("{n}/{of} ({:.0} %)", n as f64 * 100.0 / of.max(1) as f64)
}

#[test]
fn towns_on_foot() {
    let (Some(maps), Some(dir)) = (std::env::var_os("MASSIF_AUDIT"), std::env::var_os("MASSIF_CONQUEST_DIR")) else { return };
    let files = massif_assets::instance::with_mod_in(std::path::Path::new(&dir), "conquest").into_iter().next().unwrap().files();
    let jar = massif_assets::find_jars().into_iter().next().unwrap();
    let paths: Vec<_> = files.iter().rev().map(|p| p.as_path()).chain([jar.path.as_path()]).collect();
    let lib = massif_render::models::Library::open(paths.into_iter());
    let mut met: BTreeMap<String, Option<[i32; 2]>> = BTreeMap::new();
    for map in std::env::split_paths(&maps) {
        let world = massif_format::load(&map).unwrap();
        let dim = &world.dims[0];
        let mut bare = dim.clone();
        bare.structures = Default::default();
        let mut land = MapBlocks::new(&bare);
        for v in &dim.settlements.villages {
            let own: Vec<_> = dim.settlements.buildings.iter().filter(|b| b.village == Some(v.id)).collect();
            let of_it: Vec<_> = dim.structures.iter().filter(|s| s.owner == Some(Item::Village(v.id)) || own.iter().any(|b| s.owner == Some(Item::Building(b.id)))).collect();
            let lo: P = std::array::from_fn(|a| of_it.iter().map(|s| s.min[a]).min().unwrap() - 4);
            let hi: P = std::array::from_fn(|a| of_it.iter().map(|s| s.max[a]).max().unwrap() + 4);
            let size: P = std::array::from_fn(|a| hi[a] - lo[a] + 1);
            let mut t = Town { lo, size, ids: vec![0; size.iter().map(|s| *s as usize).product()], states: vec!["air".into(), "land".into(), "water".into()], stops: vec![None, Some([0, 8]), None] };
            for i in 0..t.ids.len() as i32 {
                let p = [lo[0] + i % size[0], lo[1] + i / size[0] / size[2], lo[2] + i / size[0] % size[2]];
                t.ids[i as usize] = if land.solid(p[0], p[1], p[2]) { 1 } else if land.fluid(p[0], p[1], p[2]) { 2 } else { 0 };
            }
            let mut known: HashMap<String, u16> = HashMap::new();
            for s in &dim.structures {
                for c in s.sections.iter() {
                    for b in c.blocks.iter() {
                        let Some(i) = t.index(c.block(b.0)) else { continue };
                        if s.is_air(b.1) {
                            t.ids[i] = 0;
                            continue;
                        }
                        let state = &s.palette[b.1 as usize];
                        t.ids[i] = *known.entry(state.clone()).or_insert_with(|| {
                            let stop = *met.entry(state.clone()).or_insert_with(|| {
                                let (name, rest) = state.split_once('[').unwrap_or((state, ""));
                                if soft(name) || name.ends_with("water") {
                                    return None;
                                }
                                let props: Vec<_> = rest.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).collect();
                                let quads = lib.quads(name, &props);
                                if quads.is_empty() {
                                    return Some([0, 8]);
                                }
                                let (mut a, mut b) = (f32::MAX, f32::MIN);
                                for q in &quads {
                                    let c = q.corners();
                                    let span = |k: usize| c.iter().fold((f32::MAX, f32::MIN), |s, p| (s.0.min(p[k]), s.1.max(p[k])));
                                    if [0, 2].iter().all(|&k| span(k).0 < 0.75 && span(k).1 > 0.25) {
                                        (a, b) = (a.min(span(1).0), b.max(span(1).1));
                                    }
                                }
                                // (Less than a sixteenth is walked on as nothing.)
                                (b > a.max(0.0) && b > 0.07).then(|| [(a.max(0.0) * 8.0).floor() as i32, ((b.min(1.0) * 8.0).ceil() as i32).clamp(1, 8)]).filter(|s| s[0] < s[1])
                            });
                            t.states.push(state.clone());
                            t.stops.push(stop);
                            t.states.len() as u16 - 1
                        });
                    }
                }
            }
            // The export keeps the land out of the houses.
            for p in own.iter().flat_map(|b| b.inside(&b.world_blocks())) {
                if let Some(i) = t.index(p).filter(|&i| t.ids[i] == 1) { t.ids[i] = 0 }
            }
            println!("\n== {} of {}: {} houses, {} other buildings", v.name, map.display(), own.iter().filter(|b| b.model.is_none()).count(), own.iter().filter(|b| b.model.is_some()).count());

            let towers: Vec<_> = own.iter().filter(|b| b.params.get(massif_core::facade_house::RULE).is_some_and(|r| *r as u32 & massif_core::facade::homes::WIND != 0)).map(|b| (b.footprint().min, b.world_blocks().iter().map(|p| p.0[1]).max().unwrap_or(0) - b.floor_y())).collect();
            println!("wind towers (corner, height of the house): {towers:?}");
            // The streets: their middle lines, on the land.
            let ground = |land: &mut MapBlocks, x: i32, z: i32| (lo[1]..hi[1]).rev().find(|&y| land.solid(x, y, z)).map_or(lo[1], |y| y + 1);
            let ways: Vec<([i32; 2], Option<P>)> = v.streets.iter().map(|&[x, z]| {
                let g = ground(&mut land, x, z);
                ([x, z], [0, 1, -1, 2, -2, 3].iter().map(|d| [x, g + d, z]).find(|p| t.floor(p[0], p[1], p[2]).is_some()))
            }).collect();
            let lane: HashSet<[i32; 2]> = v.streets.iter().flat_map(|p| (-3..=3).flat_map(move |a| (-3..=3).map(move |b| [p[0] + a, p[1] + b]))).collect();
            let on_lane = |p: P| lane.contains(&[p[0], p[2]]);
            let stands: Vec<P> = ways.iter().filter_map(|w| w.1).collect();
            let near = |of: &HashSet<P>, w: P| of.contains(&w) || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| (-1..=1).any(|v| of.contains(&[w[0] + d.0, w[1] + v, w[2] + d.1])));
            let parts = |wide: bool| {
                let mut left: Vec<P> = stands.clone();
                let mut parts: Vec<(usize, P)> = Vec::new();
                let mut main = HashSet::new();
                while let Some(&p) = left.first() {
                    let set = walk(&t, [p], wide, &on_lane);
                    let set = if set.is_empty() { walk(&t, [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().flat_map(|d| (-1..=1).map(move |v| [p[0] + d[0], p[1] + v, p[2] + d[1]])).collect::<Vec<_>>(), wide, &on_lane) } else { set };
                    let before = left.len();
                    left.retain(|q| *q != p && !near(&set, *q));
                    let n = if set.is_empty() { 0 } else { before - left.len() };
                    if n > parts.iter().map(|p| p.0).max().unwrap_or(0) { main = set }
                    parts.push((n, p));
                }
                parts.sort_by_key(|p| std::cmp::Reverse(p.0));
                (main, parts)
            };
            let (one, ones) = parts(false);
            let (two, twos) = parts(true);
            let on = |of: &HashSet<P>| ways.iter().filter(|w| w.1.is_some_and(|p| near(of, p))).count();
            println!("streets: {} columns; stood on {}, joined one wide {}, joined two wide {}", ways.len(), pc(stands.len(), ways.len()), pc(on(&one), ways.len()), pc(on(&two), ways.len()));
            println!("  pieces one wide {:?}\n  pieces two wide {:?}; too narrow: {:?}", &ones[..ones.len().min(5)], twos.iter().filter(|p| p.0 > 0).take(5).collect::<Vec<_>>(), twos.iter().filter(|p| p.0 == 0).map(|p| p.1).take(8).collect::<Vec<_>>());
            println!("  not stood on: {:?}", ways.iter().filter(|w| w.1.is_none()).map(|w| w.0).take(8).collect::<Vec<_>>());

            let state = |p: P| t.states[t.at(p) as usize].split('[').next().unwrap();

            // The houses, entered from the streets (by the gardens as well).
            let all = walk(&t, one.iter().copied(), false, &|_| true);
            println!("  reached from there over any ground: {}", pc(on(&all), ways.len()));
            // The smaller pieces: where they come nearest to the main one.
            for (n, p) in ones.iter().skip(1).take(4) {
                let set = walk(&t, [*p], false, &on_lane);
                if let Some((a, b)) = set.iter().flat_map(|a| one.iter().map(move |b| (a, b))).min_by_key(|(a, b)| (a[0] - b[0]).abs() + (a[2] - b[2]).abs()) {
                    println!("    piece of {n} at {p:?}: {a:?} by {b:?}, over any ground {}; of {:?}", near(&all, *p), set.iter().map(|p| state([p[0], p[1] - 1, p[2]])).fold(BTreeMap::new(), |mut m, s| { *m.entry(s).or_insert(0) += 1; m }));
                }
            }
            // Beside a lane: a drop or a bank of more than a block, bare (the
            // sloped foot of a wall is none).
            let paved: BTreeMap<[i32; 2], P> = ways.iter().filter_map(|w| w.1).flat_map(|p| (-3..=3).flat_map(move |a| (-3..=3).map(move |b| [p[0] + a, p[1], p[2] + b]))).filter_map(|p| {
                let y = (p[1] - 1..=p[1] + 1).find(|&y| t.floor(p[0], y, p[2]).is_some())?;
                let of = [state([p[0], y, p[2]]), state([p[0], y - 1, p[2]])];
                of.iter().any(|s| massif_core::settlements::street_kind(s) == 1).then_some(([p[0], p[2]], [p[0], y, p[2]]))
            }).collect();
            let (mut drops, mut banks) = (Vec::new(), Vec::new());
            for (c, p) in &paved {
                let h = t.floor(p[0], p[1], p[2]).unwrap();
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (x, z) = (c[0] + a, c[1] + b);
                    if t.free(x, z, h, h + 15) {
                        if (1..=8).all(|k| t.free(x, z, h - k, h + 1)) && t.at([x, p[1] - 1, z]) != 2 && t.at([x, p[1] - 2, z]) != 2 && t.free(x, z, h - 9, h + 1) && t.free(x + a, z + b, h, h + 15) { drops.push([x, p[1], z]) }
                    } else if t.at([x, p[1], z]) == 1 && t.at([x, p[1] + 1, z]) == 1 {
                        banks.push([x, p[1], z]);
                    }
                }
            }
            println!("beside the lanes ({} columns): bare drops of more than a block {}, bare banks of two or more {}\n  drops {:?}\n  banks {:?}", paved.len(), drops.len(), banks.len(), drops.iter().step_by(drops.len() / 8 + 1).collect::<Vec<_>>(), banks.iter().step_by(banks.len() / 8 + 1).collect::<Vec<_>>());
            // Strips of one or two left between two houses.
            let at_foot: HashMap<[i32; 2], usize> = own.iter().enumerate().flat_map(|(k, b)| { let y = b.floor_y(); b.world_blocks().into_iter().filter(move |(p, s)| (y + 1..=y + 2).contains(&p[1]) && !s.is_empty() && !s.ends_with("air") && !soft(s.split('[').next().unwrap())).map(move |(p, _)| ([p[0], p[2]], k)) }).collect();
            let boxed = |x: i32, z: i32| own.iter().any(|b| { let f = b.footprint(); x >= f.min[0] && x <= f.max[0] && z >= f.min[1] && z <= f.max[1] });
            let mut strips: BTreeMap<(usize, usize), Vec<[i32; 2]>> = BTreeMap::new();
            for (&[x, z], &k) in &at_foot {
                for (a, b) in [(1, 0), (0, 1)] {
                    let Some((n, o)) = (1..=3).find_map(|n| at_foot.get(&[x + a * n, z + b * n]).map(|o| (n, *o))) else { continue };
                    if n > 1 && o != k && (1..n).all(|m| !boxed(x + a * m, z + b * m)) {
                        strips.entry((k.min(o), k.max(o))).or_default().push([x + a, z + b]);
                    }
                }
            }
            strips.retain(|_, c| c.len() >= 3);
            println!("strips of one or two columns left between two houses: {}, {:?}", strips.len(), strips.values().map(|c| c.iter().min().unwrap()).take(12).collect::<Vec<_>>());

            let (mut entered, mut room, mut tall, mut up, mut cut, mut doors, mut ladders) = (0, 0, 0, 0, 0, 0, 0);
            let mut areas: Vec<(usize, usize, P, bool)> = Vec::new();
            let houses: Vec<_> = own.iter().filter(|b| b.model.is_none()).collect();
            let (mut falls, mut steps): (Vec<P>, Vec<_>) = Default::default();
            let (mut no_way, mut no_up, mut worst_cut) = (Vec::new(), Vec::new(), (0, [0; 3]));
            for b in &houses {
                let blocks = b.world_blocks();
                let inside: HashSet<P> = b.inside(&blocks).into_iter().collect();
                let at = [(b.footprint().min[0] + b.footprint().max[0]) / 2, b.floor_y() + 1, (b.footprint().min[1] + b.footprint().max[1]) / 2];
                let has = blocks.iter().any(|(p, s)| s.contains("_door[") && t.states[t.at(*p) as usize].contains("_door["));
                doors += usize::from(has);
                let high = b.floor_y() + b.cell[1];
                let low: HashSet<[i32; 2]> = inside.iter().filter(|p| p[1] < high && all.contains(*p)).map(|p| [p[0], p[2]]).collect();
                let of: HashSet<[i32; 2]> = inside.iter().filter(|p| p[1] < high).map(|p| [p[0], p[2]]).collect();
                entered += usize::from(!low.is_empty());
                room += usize::from(low.len() >= 9);
                areas.push((low.len(), of.len(), at, has));
                if low.is_empty() {
                    // The walls round it, a man high, from its front's middle.
                    no_way.push(at);
                    let f = b.footprint();
                    // From the middle of each side outwards: the floor, whether
                    // it is reached, the block it is of.
                    for (from, d) in [([at[0], f.min[1]], [0, -1]), ([at[0], f.max[1]], [0, 1]), ([f.min[0], at[2]], [-1, 0]), ([f.max[0], at[2]], [1, 0])] {
                        println!("      out by {d:?}: {}", (-3..9).map(|k| {
                            let (x, z) = (from[0] + d[0] * k, from[1] + d[1] * k);
                            (at[1] - 5..at[1] + 5).rev().find_map(|y| t.floor(x, y, z).filter(|_| y < at[1] + 3).map(|h| format!("{}{} ", h as f32 / 8.0, if all.contains(&[x, y, z]) { "o" } else { "" }))).unwrap_or("# ".into())
                        }).collect::<String>());
                    }
                    if has {
                        let over: Vec<_> = blocks.iter().filter(|(p, _)| (p[0] - at[0]).abs() < 2 && p[2] >= f.max[1] - 1 && (at[1]..at[1] + 4).contains(&p[1])).collect();
                        println!("      by its front: {over:?}");
                    }
                    // (A house on a veranda is a block higher; `has`: with a door leaf.)
                    println!("    not entered {at:?}, turned {}, o reached, . free, - over a step, # shut:", b.turns);
                    if let Some((d, _)) = blocks.iter().find(|(_, s)| s.contains("_door[") && s.contains("half=lower")) {
                        println!("      door at {d:?}; floors round it {:?}", [[0, 1], [0, 2], [0, 3], [0, -1], [0, -2], [0, -3], [1, 0], [2, 0], [3, 0], [-1, 0], [-2, 0], [-3, 0]].map(|o| (o, (d[1] - 5..d[1] + 4).rev().find_map(|y| t.floor(d[0] + o[0], y, d[2] + o[1])).map(|h| h as f32 / 8.0))));
                    }
                    for z in f.min[1] - 2..=f.max[1] + 2 {
                        println!("      {}", (f.min[0] - 2..=f.max[0] + 2).map(|x| { let y = b.floor_y() + 1 + i32::from(!has); if (y - 1..=y + 2).any(|y| all.contains(&[x, y, z])) { 'o' } else if t.free(x, z, y * 8, y * 8 + 15) { '.' } else if t.free(x, z, y * 8 + 8, y * 8 + 23) { '-' } else { '#' } }).collect::<String>());
                    }
                }
                // Its ways in: two columns of ground before each, a step apart
                // at most.
                let leaves: Vec<P> = blocks.iter().filter(|(p, s)| s.contains("_door[") && s.contains("half=lower") && p[1] < high).map(|(p, _)| *p).collect();
                // (A veranda is open all round.)
                let ways_in: Vec<P> = if has { leaves } else if b.params.get(massif_core::facade_house::RULE).is_some_and(|r| *r as u32 & massif_core::facade::homes::VERANDA != 0) { Vec::new() } else { inside.iter().filter(|p| p[1] < high && all.contains(*p)).copied().collect() };
                for p in ways_in {
                    for (a, c) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        // (Not the room it opens on.)
                        if (1..=2).any(|n| (-1..=1).any(|v| inside.contains(&[p[0] + a * n, p[1] + v, p[2] + c * n]))) || !t.free(p[0] + a, p[2] + c, p[1] * 8 + 8, p[1] * 8 + 15) || (has && blocks.iter().any(|(q, s)| *q == [p[0] + a, p[1], p[2] + c] && !soft(s))) {
                            continue;
                        }
                        let mut h = t.floor(p[0], p[1], p[2]).unwrap_or(p[1] * 8);
                        for n in 1..=3 {
                            let (x, z) = (p[0] + a * n, p[2] + c * n);
                            let y = h.div_euclid(8);
                            match (y - 1..=y + 1).rev().find_map(|y| t.floor(x, y, z).filter(|g| (g - h).abs() <= 8)) {
                                Some(g) => h = g,
                                // (Shut in further on is a street's other side.)
                                None if t.free(x, z, h, h + 15) => { falls.push([x, y, z]); break }
                                None => break,
                            }
                        }
                    }
                }
                if let Some((p, s)) = blocks.iter().filter(|(p, s)| p[1] < high && s.contains("plank_stairs[") && s.contains("half=bottom")).min_by_key(|(p, _)| p[1]) {
                    steps.push((*p, s.split("facing=").nth(1).map(|s| s.split([',', ']']).next().unwrap().to_owned()).unwrap_or_default(), b.footprint()));
                }
                ladders += usize::from(blocks.iter().any(|(_, s)| s.contains("ladder[")));
                if b.cells.iter().any(|c| c.at[1] > 0 && c.kind == massif_core::settlements::CellKind::Room) {
                    tall += 1;
                    if inside.iter().any(|p| p[1] >= high && all.contains(p)) { up += 1 } else { no_up.push(at) }
                }
                let base = |s: &str| s.split('[').next().unwrap().to_owned();
                let solid: Vec<_> = blocks.iter().filter(|(p, s)| p[1] >= b.floor_y() && !s.is_empty() && !s.ends_with("air") && !soft(&base(s))).collect();
                let gone = solid.iter().filter(|(p, s)| base(&t.states[t.at(*p) as usize]) != base(s)).count();
                cut += usize::from(gone * 100 > solid.len() * 3);
                if gone > worst_cut.0 { worst_cut = (gone, at) }
            }
            areas.sort();
            println!("houses: {}; with a door leaf {doors}, entered from the street {}, 9 free or more behind the door {}; upper floors reached {}; cut by more than 3 % {}; with a ladder {ladders}", houses.len(), pc(entered, houses.len()), pc(room, houses.len()), pc(up, tall), pc(cut, houses.len()));
            println!("  free floor reached (of what is empty on the ground floor): median {:?}, least {:?}, most {:?}", areas[areas.len() / 2], &areas[..3.min(areas.len())], areas.last().unwrap());
            println!("  inside steps: {}, from {:?}", steps.len(), &steps[..steps.len().min(6)]);
            println!("  doors on a drop: {} {:?}", falls.len(), &falls[..falls.len().min(8)]);
            println!("  not entered at {no_way:?}\n  no way up at {:?}\n  most cut: {} blocks at {:?}", &no_up[..no_up.len().min(6)], worst_cut.0, worst_cut.1);

            // What nothing holds: not joined to the land block by block.
            let solid = |i: usize| t.ids[i] != 0 && t.ids[i] != 2;
            let step = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
            let place = |i: usize| { let i = i as i32; [lo[0] + i % size[0], lo[1] + i / size[0] / size[2], lo[2] + i / size[0] % size[2]] };
            let mut held: Vec<bool> = t.ids.iter().map(|&k| k == 1).collect();
            let grow = |held: &mut Vec<bool>, mut next: Vec<usize>| {
                let mut n = next.clone();
                while let Some(i) = next.pop() {
                    let p = place(i);
                    for d in step {
                        if let Some(j) = t.index([p[0] + d[0], p[1] + d[1], p[2] + d[2]]).filter(|&j| solid(j) && !held[j]) {
                            held[j] = true;
                            next.push(j);
                            n.push(j);
                        }
                    }
                }
                n
            };
            let from: Vec<usize> = (0..held.len()).filter(|&i| held[i]).collect();
            grow(&mut held, from);
            let mut loose: Vec<(usize, P, String)> = Vec::new();
            for i in 0..held.len() {
                if solid(i) && !held[i] {
                    held[i] = true;
                    let piece = grow(&mut held, vec![i]);
                    let hard: Vec<usize> = piece.into_iter().filter(|&j| { let s = &t.states[t.ids[j] as usize]; !soft(s.split('[').next().unwrap()) && !["log", "wood", "trunk", "bark"].iter().any(|k| s.split('[').next().unwrap().ends_with(k)) }).collect();
                    if !hard.is_empty() { loose.push((hard.len(), place(hard[0]), t.states[t.ids[hard[0]] as usize].clone())) }
                }
            }
            loose.sort_by_key(|l| std::cmp::Reverse(l.0));
            println!("floating: {} pieces, {} blocks (leaves and trunks apart); the largest {:?}", loose.len(), loose.iter().map(|l| l.0).sum::<usize>(), &loose[..loose.len().min(4)]);

            // What these towns keep, whatever is changed in them.
            let share = |n: usize, of: usize| n as f64 / of.max(1) as f64;
            let mut broken = Vec::new();
            for (what, holds) in [
                ("a house is not entered from the street", entered == houses.len() && room == houses.len()),
                ("a door gives on a drop", falls.is_empty()),
                ("streets one cannot stand on", share(stands.len(), ways.len()) >= 0.98),
                ("streets one does not reach", share(on(&all), ways.len()) >= 0.98),
                ("streets in pieces", share(on(&one), ways.len()) >= 0.93 && share(on(&two), ways.len()) >= 0.91),
                ("a ditch along a lane", share(drops.len() + banks.len(), paved.len()) <= 0.004),
                ("an upper floor one does not get to", share(up, tall) >= 0.9 || tall == 0),
                ("something floats", loose.is_empty()),
                ("a house is cut by another", cut == 0),
            ] {
                if !holds { broken.push(what) }
            }
            assert!(broken.is_empty(), "{} of {}: {broken:?}", v.name, map.display());
        }
    }
    let list: Vec<_> = met.iter().filter(|m| m.1.is_none()).map(|m| m.0.split('[').next().unwrap()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    println!("\nwalked through: {list:?}");
}
