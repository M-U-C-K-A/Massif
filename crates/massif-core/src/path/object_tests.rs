use super::bridge::BridgeKind;
use super::cross::Centre;
use super::lay::tests::{ROUTE, blocks, land, lay, lay_points, spec};
use super::lay::{Cell, PathSpec, SIDES};
use super::object::{With, remove, update};
use super::plan::{Height, How, Works};
use super::{CurveKind, PathPoint};
use crate::coords::{BlockRect, TilePos, local_index};
use crate::compose::block_top;
use crate::forest::{Forest, Tree};
use crate::history::History;
use crate::layer_stack::{Entry, Kind};
use crate::river::Ground;
use crate::selection::Selection;
use crate::structures::Structure;
use crate::tile::NO_FLUID;
use crate::world::World;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const WITH: With = With { exists: &|_| true, dress: &|_| {} };

fn step(w: &mut World, f: impl FnOnce(&mut History, &mut World)) -> History {
    let mut h = History::new(10);
    h.begin("Path", 0);
    f(&mut h, w);
    h.commit();
    h
}

/// The land as it is saved, tile by tile.
fn tiles(w: &World) -> Vec<Vec<u8>> {
    (0..6).map(|n| w.dims[0].ground().view(TilePos::new(n % 3, n / 3)).expect("land").encode()).collect()
}

/// The land with something growing on it, and trees standing by themselves.
fn grown() -> World {
    let mut w = land();
    for n in 0..6 {
        let pos = TilePos::new(n % 3, n / 3);
        let mut t = w.dims[0].ground().view(pos).unwrap().clone();
        for i in 0..128 * 128 {
            if t.fluid.get(i) == NO_FLUID {
                t.cover.set(i, (i % 3) as u16);
                t.objects.set(i, (i / 5 % 2) as u16);
                t.understory.set(i, (i / 7 % 2) as u16);
                if i % 11 == 0 {
                    t.cover.set(i, 1);
                    t.stacked.add(i, Entry::new(Kind::Cover, 3, 200));
                    t.objects.set(i, 1);
                    t.stacked.add(i, Entry::new(Kind::Objects, 4, 255));
                }
            }
        }
        t.compact();
        w.dims[0].ground_mut().insert(pos, t);
    }
    w.dims[0].forest = Arc::new(Forest::new((0..900).map(|k| Tree { x: 5 + k % 60 * 6, z: 40 + k / 60 * 5, object: 0, layer: 0, turn: (k % 4) as u8, mirror: false })));
    w
}

fn again(points: &[(f32, f32)]) -> Vec<PathPoint> {
    points.iter().map(|&p| PathPoint::new(p)).collect()
}

/// A path is taken up as it was drawn, after the map was saved too; changed,
/// then taken away, the land, its water, its plants and its trees are as
/// they were, to the last column. Each is one step to undo.
#[test]
fn a_path_changed_then_removed_gives_all_back() {
    for id in ["country", "town", "forest"] {
        let mut w = grown();
        let (was, trees) = (tiles(&w), w.dims[0].forest.clone());
        lay(&mut w, &ROUTE, &spec(id));
        assert!(tiles(&w) != was && w.dims[0].forest != trees);
        // As a map's file and a shared map hold it.
        let s: Structure = serde_json::from_str(&serde_json::to_string(&*w.dims[0].structures[0]).unwrap()).unwrap();
        assert_eq!(s, *w.dims[0].structures[0]);
        let mut laid = s.laid.clone().expect("what it was drawn with");
        assert_eq!(laid.spec.works.kept.len(), 1, "its bridge as it was");
        laid.spec.works.kept.clear();
        assert_eq!((laid.points, laid.spec), (again(&ROUTE), spec(id)));
        w.dims[0].structures[0] = Arc::new(s);
        let (built, first) = (tiles(&w), w.dims[0].structures.clone());
        // Built again as it is, it is the same.
        step(&mut w, |h, w| {
            assert_eq!(update(h, w, 0, 1, &again(&ROUTE), &spec(id), &WITH).id, 1);
        });
        assert!(tiles(&w) == built && w.dims[0].structures == first, "{id}: another path");
        // Moved, it is what it would be on bare land.
        let other = [(20.0, 90.0), (130.0, 60.0), (370.0, 40.0)];
        let mut h = step(&mut w, |h, w| {
            update(h, w, 0, 1, &again(&other), &spec(id), &WITH);
        });
        let mut fresh = grown();
        lay(&mut fresh, &other, &spec(id));
        assert!(tiles(&w) == tiles(&fresh), "{id}: moved, the land");
        let (x, y) = (&w.dims[0].structures[0], &fresh.dims[0].structures[0]);
        assert!(x.palette == y.palette && x.sections == y.sections && x.pieces == y.pieces, "{id}: moved, its blocks");
        assert_eq!(x.laid, y.laid, "{id}: moved, what it keeps");
        assert_eq!(x, y);
        h.undo(&mut w);
        assert!(tiles(&w) == built && w.dims[0].structures == first, "{id}: undone");
        h.redo(&mut w);
        let mut h = step(&mut w, |h, w| assert!(remove(h, w, 0, 1, &WITH)));
        assert!(w.dims[0].structures.is_empty());
        assert!(tiles(&w) == was, "{id}: the land");
        // (Those that came back are listed after the others.)
        let sorted = |f: &Forest| { let mut t: Vec<_> = f.trees().map(|t| (t.x, t.z, t.object, t.layer, t.turn, t.mirror)).collect(); t.sort_unstable(); t };
        assert!(sorted(&w.dims[0].forest) == sorted(&trees), "{id}: the trees");
        h.undo(&mut w);
        assert_eq!(w.dims[0].structures.len(), 1);
    }
}

/// What was sculpted or painted since a path was built stays when it goes.
#[test]
fn what_was_done_since_stays() {
    let mut w = grown();
    let before = w.dims[0].ground().view(TilePos::new(0, 0)).unwrap().clone();
    lay(&mut w, &[(10.0, 60.0), (110.0, 60.0)], &spec("country"));
    let (hill, painted) = (local_index(50, 60), local_index(70, 60));
    let mut t = w.dims[0].ground().view(TilePos::new(0, 0)).unwrap().clone();
    t.top.set(hill, t.top.get(hill) + 6.0);
    t.cover.set(painted, 9);
    w.dims[0].ground_mut().insert(TilePos::new(0, 0), t);
    step(&mut w, |h, w| assert!(remove(h, w, 0, 1, &WITH)));
    let now = w.dims[0].ground().view(TilePos::new(0, 0)).unwrap();
    assert!((now.top.get(hill) - before.top.get(hill) - 6.0).abs() < 0.02);
    assert_eq!(now.cover.get(painted), 9);
    let other = (0..128 * 128).filter(|&i| i != hill && i != painted && (now.top.get(i) != before.top.get(i) || now.cover.get(i) != before.cover.get(i))).count();
    assert_eq!(other, 0);
}

/// Of paths over one another, any is taken away or changed: the others are
/// what they would be had it never been there, under the same numbers.
#[test]
fn paths_over_one_another_come_apart() {
    let (a, b, c) = ([(10.0, 60.0), (110.0, 64.0)], [(50.0, 20.0), (52.0, 110.0)], [(20.0, 90.0), (100.0, 92.0)]);
    let mut w = grown();
    let was = tiles(&w);
    for (p, id) in [(&a, "town"), (&b, "country"), (&c, "royal")] {
        lay(&mut w, p, &spec(id));
    }
    let all = (tiles(&w), w.dims[0].structures.clone());
    let mut h = step(&mut w, |h, w| assert!(remove(h, w, 0, 1, &WITH)));
    let mut alone = grown();
    lay(&mut alone, &b, &spec("country"));
    lay(&mut alone, &c, &spec("royal"));
    assert!(tiles(&w) == tiles(&alone), "{}", unlike(&w, &alone));
    for (x, y) in w.dims[0].structures.iter().zip(&alone.dims[0].structures) {
        assert!(x.sections == y.sections && x.palette == y.palette && x.way == y.way);
    }
    assert_eq!(w.dims[0].structures.iter().map(|s| s.id).collect::<Vec<_>>(), [2, 3]);
    h.undo(&mut w);
    assert!(tiles(&w) == all.0 && w.dims[0].structures == all.1);
    for id in [2, 1, 3] {
        step(&mut w, |h, w| assert!(remove(h, w, 0, id, &WITH)));
    }
    assert!(tiles(&w) == was && w.dims[0].structures.is_empty(), "{}", unlike(&w, &grown()));
}

/// The columns that differ from one map to another, the first of them told.
fn unlike(a: &World, b: &World) -> String {
    let of = |w: &World, x: i32, z: i32| {
        let v = w.dims[0].ground().view(TilePos::containing(x, z)).expect("land");
        let i = local_index(x, z);
        (v.top.get(i), v.fluid.get(i), v.terrain.get(i), v.cover.get(i), v.objects.get(i), v.understory.get(i), v.stacked.entries(i).collect::<Vec<_>>())
    };
    let all: Vec<(i32, i32)> = (0..256).flat_map(|z| (0..384).map(move |x| (x, z))).filter(|&(x, z)| of(a, x, z) != of(b, x, z)).collect();
    let said: Vec<String> = all.iter().take(8).map(|&(x, z)| format!("({x}, {z}): {:?} for {:?}", of(a, x, z), of(b, x, z))).collect();
    format!("{} columns: {}", all.len(), said.join("\n"))
}

/// What a path took of a village comes back with it gone.
#[test]
fn a_village_has_its_plants_back() {
    use crate::settlements::{Item, structure_of};
    let mut w = land();
    let mut list: Vec<([i32; 3], &str)> = Vec::new();
    {
        let mut g = Ground::new(w.dims[0].ground());
        for z in 30..90 {
            for x in 20..50 {
                let y = block_top(g.at(x, z).unwrap().0);
                list.push(([x, y - 1, z], "minecraft:coarse_dirt"));
                list.push(([x, y, z], "minecraft:tall_grass[half=lower]"));
            }
        }
    }
    let mut village = structure_of(1, "Village", Item::Village(1), &list);
    village.wild = (30..90).map(|z| [20, z, 30]).collect();
    w.dims[0].structures.push(Arc::new(village));
    let before = blocks(&w);
    lay(&mut w, &[(10.0, 60.0), (60.0, 60.0)], &spec("town"));
    assert_ne!(blocks(&w), before);
    step(&mut w, |h, w| assert!(remove(h, w, 0, 2, &WITH)));
    assert_eq!(blocks(&w), before);
}

/// How high one stands in a column on block `y` of it.
fn stands(b: &HashMap<[i32; 3], String>, x: i32, y: i32, z: i32) -> Option<f32> {
    let s = b.get(&[x, y, z])?;
    let n = s.split('[').next().unwrap();
    if n.ends_with("water") || n.ends_with("lantern") || n.ends_with("_sign") || n.ends_with("rose_bush") {
        return None;
    }
    Some(if n.ends_with("_wall") || n.ends_with("_fence") { y as f32 + 1.5 } else if s.contains("type=bottom") || n.ends_with("_stairs") && s.contains("half=bottom") { y as f32 + 0.5 } else { y as f32 + 1.0 })
}

/// Everything a world's paths set holds to the land, block by block.
pub fn nothing_floats(w: &World, what: &str) {
    let b = blocks(w);
    let mut g = Ground::new(w.dims[0].ground());
    let mut held: HashSet<[i32; 3]> = b.keys().copied().filter(|p| p[1] <= block_top(g.at(p[0], p[2]).unwrap().0)).collect();
    let mut next: Vec<[i32; 3]> = held.iter().copied().collect();
    while let Some(p) = next.pop() {
        for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if b.contains_key(&q) && held.insert(q) {
                next.push(q);
            }
        }
    }
    // (By a corner, as a railing round a bend: held by what is under it.)
    let loose: Vec<_> = b.iter().filter(|(p, _)| !held.contains(*p)).collect();
    assert!(loose.is_empty(), "{what}: {} blocks float: {:?}", loose.len(), &loose[..loose.len().min(6)]);
}

/// One walks from a column of the ways to all of them, no step over a block
/// and two blocks of air over each: returns those not reached.
fn unreached(w: &World, from: Cell) -> Vec<Cell> {
    let b = blocks(w);
    let mut g = Ground::new(w.dims[0].ground());
    let mut at: HashMap<Cell, f32> = HashMap::new();
    for s in &w.dims[0].structures {
        for (c, h) in s.walked().expect("kept") {
            // (Over one another, the later one is looked at.)
            at.insert(c, h);
        }
    }
    let real: HashMap<Cell, f32> = at
        .iter()
        .filter_map(|(&c, &h)| {
            let y = (h.ceil() as i32 - 2..=h.ceil() as i32).rev().find_map(|y| stands(&b, c.0, y, c.1).or_else(|| g.at(c.0, c.1).filter(|g| block_top(g.0) == y + 1).map(|_| y as f32 + 1.0)))?;
            let clear = (y.ceil() as i32..=(y + 1.7) as i32).all(|q| stands(&b, c.0, q, c.1).is_none_or(|t| t <= y));
            clear.then_some((c, y))
        })
        .collect();
    let mut seen: HashSet<Cell> = [from].into();
    let mut next = vec![from];
    while let Some(c) = next.pop() {
        for d in SIDES {
            let o = (c.0 + d.0, c.1 + d.1);
            if let (Some(p), Some(q)) = (real.get(&c), real.get(&o))
                && (p - q).abs() <= 1.0
                && seen.insert(o)
            {
                next.push(o);
            }
        }
    }
    at.keys().copied().filter(|c| !seen.contains(c)).collect()
}

fn lake(w: &World) -> Vec<i16> {
    (0..6).flat_map(|n| {
        let t = w.dims[0].ground().view(TilePos::new(n % 3, n / 3)).unwrap();
        (0..128 * 128).map(move |i| t.fluid.get(i))
    }).collect()
}

/// Flat land with a gap `wide` blocks across from x = 60, `deep` under it,
/// wet or dry.
fn gap(wide: i32, deep: f32, water: bool) -> World {
    let mut w = land();
    for n in 0..6 {
        let pos = TilePos::new(n % 3, n / 3);
        let mut t = w.dims[0].ground().view(pos).unwrap().clone();
        for z in 0..128 {
            for x in 0..128 {
                let (bx, i) = (pos.x * 128 + x, local_index(x, z));
                let inside = (60..60 + wide).contains(&bx);
                // Its banks a little uneven, its shore not straight.
                let bend = ((pos.z * 128 + z) as f32 / 9.0).sin() * 2.0;
                let inside = inside && bx as f32 >= 60.0 + bend.max(0.0) && (bx as f32) < (60 + wide) as f32 - bend.abs();
                t.top.set(i, if inside { 70.0 - deep } else { 70.0 });
                t.fluid.set(i, if inside && water { 68 } else { NO_FLUID });
            }
        }
        t.compact();
        w.dims[0].ground_mut().insert(pos, t);
    }
    w
}

/// Cases of one test: all are run, and those that fail told together.
#[derive(Default)]
struct Cases(Vec<String>);

impl Cases {
    fn case(&mut self, f: impl FnOnce()) {
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            self.0.push(e.downcast_ref::<String>().cloned().unwrap_or_else(|| "?".into()));
        }
    }
}

impl Drop for Cases {
    fn drop(&mut self) {
        if !self.0.is_empty() && !std::thread::panicking() {
            panic!("{} cases fail:\n{}", self.0.len(), self.0.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
        }
    }
}

/// Every kind of bridge, short, medium and long, narrow and wide, straight,
/// aslant and round a bend, over water and over a ravine: one walks over it
/// from end to end, nothing of it floats, its water runs on under it, and a
/// railing keeps each side of it.
#[test]
fn every_bridge_is_whole() {
    let routes: [&[(f32, f32)]; 3] = [&[(30.0, 64.0), (160.0, 64.0)], &[(30.0, 30.0), (160.0, 110.0)], &[(30.0, 30.0), (75.0, 60.0), (85.0, 110.0), (160.0, 118.0)]];
    let mut all = Cases::default();
    for kind in BridgeKind::ALL {
        for (wide, deep, water) in [(7, 6.0, true), (22, 8.0, true), (52, 9.0, true), (24, 22.0, false)] {
            for (r, route) in routes.iter().enumerate() {
                for (id, width) in [("country", 3.0), ("town", 5.0), ("country", 9.0)] {
                    all.case(|| {
                        let what = format!("{kind:?} {wide} {water} route {r} {id} {width}");
                        let mut w = gap(wide, deep, water);
                        let was = lake(&w);
                        let mut s = PathSpec { width, edges: 0.3, decoration: 0.5, ..spec(id) };
                        s.works.bridge = Some(kind);
                        let (plan, report) = lay(&mut w, route, &s);
                        assert_eq!(plan.spans.len(), 1, "{what}: {:?}", plan.spans);
                        assert!(plan.spans[0].kind == kind && report.deck > 0, "{what}");
                        let gone: Vec<Cell> = lake(&w).iter().zip(&was).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| ((i / 16384 % 3 * 128 + i % 128) as i32, (i / 16384 / 3 * 128 + i % 16384 / 128) as i32)).collect();
                        assert!(gone.is_empty(), "{what}: water lost: {gone:?}, {:?}", plan.spans);
                        nothing_floats(&w, &what);
                        let first = plan.road.course[4];
                        let lost = unreached(&w, (first.0.floor() as i32, first.1.floor() as i32));
                        assert!(lost.is_empty(), "{what}: {} columns not reached: {:?}", lost.len(), &lost[..lost.len().min(5)]);
                        // No side of its deck is open.
                        let walk = w.dims[0].structures[0].walked().unwrap();
                        let b = blocks(&w);
                        let mut g = Ground::new(w.dims[0].ground());
                        for (&c, &h) in walk.iter().filter(|c| (60..60 + wide).contains(&c.0.0)) {
                            for d in SIDES {
                                let o = (c.0 + d.0, c.1 + d.1);
                                let land = g.at(o.0, o.1).unwrap().0;
                                if walk.contains_key(&o) || land > h - 2.0 {
                                    continue;
                                }
                                let rail = (h.floor() as i32..=h.ceil() as i32 + 1).any(|y| b.contains_key(&[o.0, y, o.1]));
                                assert!(rail, "{what}: no railing at {o:?} by {c:?}, {h}; {:?}, near {:?}", plan.spans[0], plan.road.course.iter().enumerate().map(|(k, p)| ((p.0 - o.0 as f32 - 0.5).hypot(p.1 - o.1 as f32 - 0.5), k, plan.road.profile[k])).min_by(|a, b| a.0.total_cmp(&b.0)));
                            }
                        }
                        step(&mut w, |h, w| assert!(remove(h, w, 0, 1, &WITH)));
                        assert!(tiles(&w) == tiles(&gap(wide, deep, water)), "{what}: the land after it");
                    });
                }
            }
        }
    }
}

/// A bridge is of the kind chosen for it, the others stay as they were.
#[test]
fn a_bridge_is_chosen_alone() {
    let mut w = gap(20, 8.0, true);
    let mut s = spec("town");
    let route = [(30.0, 64.0), (340.0, 64.0)];
    for x in 200..214 {
        for z in 0..256 {
            let pos = TilePos::containing(x, z);
            let mut t = w.dims[0].ground().view(pos).unwrap().clone();
            t.top.set(local_index(x, z), 60.0);
            t.fluid.set(local_index(x, z), 68);
            w.dims[0].ground_mut().insert(pos, t);
        }
    }
    let plan = super::plan_path(&w, 0, &again(&route), &s);
    assert_eq!(plan.spans.iter().map(|s| (s.kind, s.own)).collect::<Vec<_>>(), [(BridgeKind::Arches, false); 2]);
    s.works.set_bridge(plan.spans[1].at, Some(BridgeKind::Covered));
    let plan = super::plan_path(&w, 0, &again(&route), &s);
    assert_eq!(plan.spans.iter().map(|s| (s.kind, s.own)).collect::<Vec<_>>(), [(BridgeKind::Arches, false), (BridgeKind::Covered, true)]);
    lay(&mut w, &route, &s);
    nothing_floats(&w, "two bridges");
}

/// Two paths that cross are one surface, with each thing that can stand in
/// the middle: all of both is walked, nothing floats, and both gone the land
/// is as it was.
#[test]
fn a_crossing_is_walked_whatever_stands_in_it() {
    let mut all = Cases::default();
    for centre in Centre::ALL {
        for (id, other) in [("country", "town"), ("royal", "country"), ("town", "roman")] {
            for (n, second) in [[(60.0, 15.0), (62.0, 110.0)], [(25.0, 25.0), (100.0, 100.0)], [(60.0, 15.0), (60.0, 60.0)]].iter().enumerate() {
                all.case(|| {
                    let what = format!("{centre:?} {id} over {other}, {n}");
                    let mut w = land();
                    let was = tiles(&w);
                    lay(&mut w, &[(10.0, 60.0), (115.0, 62.0)], &PathSpec { width: 5.0, ..spec(other) });
                    let mut s = PathSpec { width: 3.0, ..spec(id) };
                    s.works.centre = centre;
                    let (plan, _) = lay(&mut w, second, &s);
                    assert_eq!(plan.crossings.len(), 1, "{what}: {:?}", plan.crossings);
                    assert!(plan.crossings[0].how == How::Join && (plan.crossings[0].radius > 0.0) == (centre != Centre::Nothing), "{what}");
                    nothing_floats(&w, &what);
                    // (What stands in its middle is not walked on.)
                    let mid = plan.crossings[0].at;
                    let lost: Vec<Cell> = unreached(&w, (14, 60)).into_iter().filter(|c| (c.0 as f32 + 0.5 - mid.0).hypot(c.1 as f32 + 0.5 - mid.1) > 4.2).collect();
                    assert!(lost.is_empty(), "{what}: {} columns not reached: {:?}", lost.len(), &lost[..lost.len().min(5)]);
                    step(&mut w, |h, w| assert!(remove(h, w, 0, 2, &WITH) && remove(h, w, 0, 1, &WITH)));
                    assert!(tiles(&w) == was, "{what}: the land after");
                });
            }
        }
    }
}

/// What stands at a crossing keeps to the selection, as the path does: where
/// it would reach out of it there is none, and nothing out there changes.
#[test]
fn a_crossing_keeps_to_the_selection() {
    let mut w = land();
    lay(&mut w, &[(10.0, 60.0), (115.0, 62.0)], &PathSpec { width: 5.0, ..spec("town") });
    // Its middle and what is west of it alone.
    let edge = 62;
    w.dims[0].selection = Some(Arc::new(Selection::rasterize(BlockRect::new(0, 0, edge, 128), |_, _, row| row.fill(255))));
    let out = |w: &World| -> (Vec<Option<f32>>, HashMap<[i32; 3], String>) {
        let g = w.dims[0].ground();
        let tops = (0..128).flat_map(|z| (edge..128).map(move |x| (x, z))).map(|(x, z)| g.view(TilePos::containing(x, z)).map(|v| v.top.get(local_index(x, z)))).collect();
        (tops, blocks(w).into_iter().filter(|b| b.0[0] >= edge).collect())
    };
    let was = out(&w);
    let mut s = PathSpec { width: 3.0, ..spec("country") };
    s.works.centre = Centre::Fountain;
    let (plan, _) = lay(&mut w, &[(60.0, 15.0), (62.0, 110.0)], &s);
    assert!(plan.crossings.len() == 1 && plan.crossings[0].radius > 0.0);
    assert!(out(&w) == was, "land or blocks out of the selection");
}

/// A path comes to one on a bank several blocks over it by steps, and one in
/// a ravine passes under a bridge.
#[test]
fn two_paths_at_two_heights() {
    // A causeway six blocks high, a path on it.
    let mut w = land();
    for n in 0..6 {
        let pos = TilePos::new(n % 3, n / 3);
        let mut t = w.dims[0].ground().view(pos).unwrap().clone();
        for i in 0..128 * 128 {
            let z = (i / 128) as i32 + pos.z * 128;
            t.top.set(i, if (56..68).contains(&z) { 76.0 } else { 70.0 });
            t.fluid.set(i, NO_FLUID);
        }
        w.dims[0].ground_mut().insert(pos, t);
    }
    lay(&mut w, &[(10.0, 62.0), (120.0, 62.0)], &PathSpec { width: 5.0, ..spec("town") });
    let (plan, _) = lay(&mut w, &[(60.0, 10.0), (60.0, 120.0)], &spec("town"));
    assert!(plan.crossings.len() == 1 && plan.crossings[0].how == How::Join);
    assert!((plan.crossings[0].level - 76.0).abs() < 1.0, "{:?}", plan.crossings);
    let lost = unreached(&w, (14, 62));
    assert!(lost.is_empty(), "{} not reached: {:?}", lost.len(), &lost[..lost.len().min(5)]);
    nothing_floats(&w, "a causeway");

    for (over_first, kind) in [(true, BridgeKind::Arches), (false, BridgeKind::Arches), (true, BridgeKind::Flat), (false, BridgeKind::Towers)] {
        let what = format!("{kind:?}, the bridge first: {over_first}");
        let mut w = gap(30, 14.0, false);
        let mut s = PathSpec { width: 5.0, ..spec("town") };
        s.works.bridge = Some(kind);
        let (over, under) = ([(20.0, 64.0), (140.0, 64.0)], [(75.0, 10.0), (75.0, 120.0)]);
        let plans = if over_first { (lay(&mut w, &over, &s).0, lay(&mut w, &under, &spec("country")).0) } else { (lay(&mut w, &under, &spec("country")).0, lay(&mut w, &over, &s).0) };
        let how = if over_first { How::Under } else { How::Over };
        assert_eq!(plans.1.crossings.iter().map(|c| c.how).collect::<Vec<_>>(), [how], "{what}");
        nothing_floats(&w, &what);
        // Both are walked, each by itself.
        let b = blocks(&w);
        for s in &w.dims[0].structures {
            let walk = s.walked().unwrap();
            for (&c, &h) in walk.iter().filter(|c| (68..82).contains(&c.0.0) && (57..71).contains(&c.0.1)) {
                let feet = h.ceil() as i32;
                assert!((feet..feet + 2).all(|y| stands(&b, c.0, y, c.1).is_none_or(|t| t <= h + 0.6)), "{what}: {} blocked at {c:?}, {h}", s.name);
            }
        }
    }
}

/// Built over the hill and the lake as the user draws, in every curve.
#[test]
fn a_long_path_is_walked_from_end_to_end() {
    for curve in CurveKind::ALL {
        for id in ["country", "town", "stone", "japanese"] {
            let mut w = land();
            let (plan, _) = lay_points(&mut w, &again(&ROUTE), &PathSpec { curve, ..spec(id) });
            nothing_floats(&w, id);
            let first = plan.road.course[4];
            let lost = unreached(&w, (first.0.floor() as i32, first.1.floor() as i32));
            assert!(lost.len() < 4, "{id} {curve:?}: {} not reached: {:?}", lost.len(), &lost[..lost.len().min(5)]);
        }
    }
}

/// A mountainside of 4 × 4 tiles, spurs and gullies on it, a river winding
/// at its foot from north to south, its water at 72.
fn mountainside() -> World {
    let mut w = land();
    let grass = w.registry.terrain_by_name("Grass").unwrap().0;
    let dim = &mut w.dims[0];
    for n in 0..16 {
        let pos = TilePos::new(n % 4, n / 4);
        let mut t = crate::tile::Tile::ground(70.0, grass, NO_FLUID);
        for i in 0..128 * 128usize {
            let (x, z) = ((pos.x * 128 + (i % 128) as i32) as f32, (pos.z * 128 + (i / 128) as i32) as f32);
            let river = 256.0 + (z / 43.0).sin() * 24.0;
            let out = (x - river).abs() - 9.0;
            let spurs = ((z + 0.35 * x) / 21.0).sin() * 7.0 + ((z - 0.6 * x) / 9.5).sin() * 2.2;
            let h = if out < 0.0 { 66.0 } else { 73.0 + if x < river { 0.62 } else { 0.36 } * out + spurs * (out / 26.0).min(1.0) };
            t.top.set(i, crate::codec::snap_height(h));
            t.fluid.set(i, if out < 0.0 { 72 } else { NO_FLUID });
        }
        dim.ground_mut().insert(pos, t);
    }
    w
}

/// A path of a town some 1,000 blocks long over it, as a user drew one.
const OVER: [(f32, f32); 9] = [(66.0, 41.0), (136.0, 136.0), (181.0, 226.0), (222.0, 276.0), (326.0, 301.0), (406.0, 216.0), (351.0, 366.0), (266.0, 406.0), (146.0, 461.0)];

/// On a mountainside a path follows the ground, cutting and filling: it is on
/// a bridge over its river and nowhere else, and nothing beside it is a wall
/// the mountain did not have.
#[test]
fn a_mountainside_is_followed() {
    for (style, width, banks) in [("town", 5.0, 5.0), ("town", 5.0, 64.0), ("country", 9.0, 64.0)] {
        let what = format!("{style} {width} {banks}");
        let mut w = mountainside();
        let was = w.clone();
        let s = PathSpec { width, banks, grade: 0.4, ..spec(style) };
        let (plan, _) = lay_points(&mut w, &again(&OVER), &s);
        let (all, bridged) = (plan.road.length(), plan.road.bridged());
        eprintln!("{what}: {bridged:.0} of {all:.0} blocks on {} bridges", plan.spans.len());
        assert!(plan.spans.iter().all(|s| s.water.is_some()) && bridged < 0.2 * all, "{what}: {:?}", plan.spans);
        nothing_floats(&w, &what);
        let way: std::collections::HashSet<Cell> = w.dims[0].structures[0].walked().unwrap().into_keys().collect();
        let (mut now, mut old) = (Ground::new(w.dims[0].ground()), Ground::new(was.dims[0].ground()));
        let mut worst = (0.0f32, (0, 0));
        for z in 1..510 {
            for x in 1..510 {
                let (Some(a), Some(p)) = (now.at(x, z), old.at(x, z)) else { continue };
                for d in [(1, 0), (0, 1)] {
                    let o = (x + d.0, z + d.1);
                    let (Some(b), Some(q)) = (now.at(o.0, o.1), old.at(o.0, o.1)) else { continue };
                    // (Of the quays by the water and the bridges' ends, no.)
                    if a.1.is_some() || b.1.is_some() || way.contains(&(x, z)) || way.contains(&o) {
                        continue;
                    }
                    let more = (a.0 - b.0).abs() - (p.0 - q.0).abs();
                    if more > worst.0 {
                        worst = (more, (x, z));
                    }
                }
            }
        }
        eprintln!("  the highest step made in the land: {:.1} at {:?}", worst.0, worst.1);
        assert!(worst.0 <= 4.0, "{what}: a wall {:.1} high at {:?}", worst.0, worst.1);
    }
}

/// A point of a path moved by one to ten blocks, step after step: each of its
/// bridges stays of its kind, with as many gates, however long it becomes; and
/// so does what was chosen for one alone.
#[test]
fn a_bridge_stays_of_its_kind_while_a_point_moves() {
    let w = mountainside();
    for style in ["country", "town", "stone", "japanese", "royal"] {
        let mut s = PathSpec { width: 5.0, banks: 64.0, grade: 0.4, ..spec(style) };
        let first = super::plan_path(&w, 0, &again(&OVER), &s);
        assert!(!first.spans.is_empty());
        s.works.set_bridge(first.spans[0].at, Some(BridgeKind::Covered));
        let first = super::plan_path(&w, 0, &again(&OVER), &s);
        for (dx, dz) in [(1.0, 0.5), (-1.0, 0.3), (0.2, 1.0), (0.0, -1.0)] {
            let mut s = s.clone();
            Works::keep(&mut s.works.kept, None, &first.spans);
            for by in 1..=10 {
                let mut p = again(&OVER);
                p[3].at = (p[3].at.0 + dx * by as f32, p[3].at.1 + dz * by as f32);
                let plan = super::plan_path(&w, 0, &p, &s);
                for a in &plan.spans {
                    let Some(b) = first.spans.iter().find(|b| (b.at.0 - a.at.0).hypot(b.at.1 - a.at.1) < 24.0) else { continue };
                    assert_eq!((a.kind, a.own, a.gates), (b.kind, b.own, b.gates), "{style}, {by} blocks to {dx}, {dz}: {a:?}, was {b:?}");
                }
                Works::keep(&mut s.works.kept, None, &plan.spans);
            }
        }
    }
}

/// A kind with no room any more gives way, says so, and is back once there is.
#[test]
fn a_bridge_with_no_room_says_so() {
    let mut s = PathSpec { width: 5.0, ..spec("stone") };
    let route = again(&[(30.0, 64.0), (160.0, 64.0)]);
    let wide = super::plan_path(&gap(40, 8.0, true), 0, &route, &s);
    assert_eq!((wide.spans[0].kind, wide.spans[0].instead), (BridgeKind::Towers, None));
    Works::keep(&mut s.works.kept, None, &wide.spans);
    let short = super::plan_path(&gap(6, 8.0, true), 0, &route, &s);
    assert_eq!((short.spans[0].kind, short.spans[0].instead), (BridgeKind::Arches, Some(BridgeKind::Towers)));
    Works::keep(&mut s.works.kept, None, &short.spans);
    let wide = super::plan_path(&gap(40, 8.0, true), 0, &route, &s);
    assert_eq!((wide.spans[0].kind, wide.spans[0].instead), (BridgeKind::Towers, None));
}

/// A path wide at a point beside a river: its bridge is as wide as its
/// narrower end all along, and the path flares on land.
#[test]
fn a_bridge_keeps_one_width() {
    for wide in [27.0, 41.0] {
        let mut w = gap(24, 8.0, true);
        let mut p = again(&[(20.0, 64.0), (56.0, 64.0), (110.0, 66.0), (150.0, 70.0)]);
        p[1].width = Some(wide);
        let s = PathSpec { width: 9.0, ..spec("country") };
        let (plan, _) = lay_points(&mut w, &p, &s);
        assert_eq!(plan.spans.len(), 1);
        let b = plan.spans[0];
        let of = &plan.road.widths;
        assert!(of[b.from..=b.to].iter().all(|v| *v == of[b.from]), "{:?}", &of[b.from..=b.to]);
        // (The path narrows from one point to the next: at the other bank.)
        assert!(of[b.from] < 0.7 * wide, "as its narrower end: {}", of[b.from]);
        assert!(of.iter().fold(0.0f32, |a, b| a.max(*b)) > of[b.from] + 2.0, "wider on land");
        nothing_floats(&w, "a wide path");
    }
}

/// The columns beside the way of path `s` whose height it changed: how many,
/// and how far the farthest is from the middle of the path.
fn regraded(was: &World, now: &World, course: &[(f32, f32)]) -> (usize, f32) {
    let s = now.dims[0].structures.last().expect("a path");
    let way: HashSet<Cell> = s.walked().expect("a way").into_keys().collect();
    let (mut a, mut b) = (Ground::new(was.dims[0].ground()), Ground::new(now.dims[0].ground()));
    let (mut n, mut far) = (0, 0.0f32);
    for z in 0..512 {
        for x in 0..512 {
            let (Some(p), Some(q)) = (a.at(x, z), b.at(x, z)) else { continue };
            if p.0 != q.0 && !way.contains(&(x, z)) {
                n += 1;
                far = far.max(course.iter().map(|c| (c.0 - x as f32 - 0.5).hypot(c.1 - z as f32 - 0.5)).fold(f32::MAX, f32::min));
            }
        }
    }
    (n, far)
}

/// A path changes the land beside it no further than it has to: none of flat
/// land, by a bridge's ends neither; on a slope, less of it the less the path
/// is above or under it, however wide its banks may be.
#[test]
fn the_land_beside_a_path_is_changed_where_it_must() {
    let s = |banks: f32| PathSpec { width: 5.0, banks, ..spec("town") };
    let mut w = gap(24, 8.0, true);
    let was = w.clone();
    let (plan, _) = lay_points(&mut w, &again(&[(20.0, 64.0), (150.0, 66.0)]), &s(5.0));
    let (n, far) = regraded(&was, &w, &plan.road.course);
    eprintln!("REGRADE flat land and a bridge: {n} columns beside the way, as far as {far:.1}");
    assert!(far <= 7.0, "{n} columns, as far as {far}");
    // A gentle slope across the path, as long as it.
    let mut hill = land();
    for n in 0..6 {
        let pos = TilePos::new(n % 3, n / 3);
        let mut t = hill.dims[0].ground().view(pos).unwrap().clone();
        for i in 0..128 * 128 {
            let (x, z) = ((pos.x * 128) as f32 + (i % 128) as f32, (pos.z * 128) as f32 + (i / 128) as f32);
            t.top.set(i, crate::codec::snap_height(80.0 + z * 0.22 + (x / 17.0).sin() * 1.5 + (z / 23.0).sin()));
            t.fluid.set(i, NO_FLUID);
        }
        hill.dims[0].ground_mut().insert(pos, t);
    }
    for (what, land, route, banks, most) in [("a gentle slope", &hill, &[(20.0, 100.0), (180.0, 110.0), (340.0, 96.0)][..], 5.0, 12.0), ("a gentle slope", &hill, &[(20.0, 100.0), (180.0, 110.0), (340.0, 96.0)][..], 48.0, 14.0), ("a mountainside", &mountainside(), &OVER[..], 5.0, 52.0)] {
        let mut w = land.clone();
        let (plan, _) = lay_points(&mut w, &again(route), &s(banks));
        let (n, far) = regraded(land, &w, &plan.road.course);
        eprintln!("REGRADE {what}, banks {banks}: {n} columns beside the way, as far as {far:.1}, for {:.0} blocks", plan.road.length());
        assert!(far <= most, "{what}, banks {banks}: {n} columns, as far as {far}");
    }
}

/// A bridge stands lower of itself than it did, and lower or higher when that
/// is chosen; one laid before that could be chosen stays as it was until it
/// is, and one over another path keeps its height.
#[test]
fn a_bridge_is_as_high_as_chosen() {
    let route = again(&[(20.0, 64.0), (150.0, 66.0)]);
    let top = |w: &World, s: &PathSpec| {
        let plan = super::plan_path(w, 0, &route, s);
        let b = plan.spans[0];
        (plan.road.profile[b.from..=b.to].iter().copied().fold(f32::MIN, f32::max), b)
    };
    for (kind, wide) in [(BridgeKind::Arches, 24), (BridgeKind::Towers, 38), (BridgeKind::Monumental, 46), (BridgeKind::Humpback, 12), (BridgeKind::Flat, 24)] {
        let w = gap(wide, 6.0, true);
        let mut s = PathSpec { width: 5.0, ..spec("town") };
        s.works.bridge = Some(kind);
        let (auto, b) = top(&w, &s);
        assert_eq!((b.kind, b.height), (kind, None));
        let of = |height: Option<Height>, tall: bool| {
            let mut s = s.clone();
            s.works.tall = tall;
            if let Some(h) = height {
                s.works.set_height(b.at, h);
            }
            top(&w, &s).0
        };
        let (tall, low, high) = (of(None, true), of(Some(Height::Lower), false), of(Some(Height::Higher), false));
        eprintln!("HEIGHT {kind:?} over {wide} blocks, its banks at 70: {tall:.1} before, now {auto:.1}; {low:.1} lower, {high:.1} higher");
        assert!(low <= auto && auto <= tall && high > auto + 0.9, "{kind:?}: {low} {auto} {tall} {high}");
        if matches!(kind, BridgeKind::Arches | BridgeKind::Towers | BridgeKind::Monumental) {
            assert!(auto < tall - 0.9, "{kind:?}: {auto}, {tall} before");
        }
        assert_eq!(of(Some(Height::Auto), true), auto, "chosen automatic: as a new one");
    }
    // Saved before: as it was. New, saved and read: as it is.
    let mut s = PathSpec { width: 5.0, ..spec("town") };
    s.works.bridge = Some(BridgeKind::Arches);
    let mut json = serde_json::to_value(&s).unwrap();
    assert_eq!(serde_json::from_value::<PathSpec>(json.clone()).unwrap(), s);
    json["works"].as_object_mut().unwrap().remove("tall");
    assert!(serde_json::from_value::<PathSpec>(json.clone()).unwrap().works.tall);
    json.as_object_mut().unwrap().remove("works");
    assert!(serde_json::from_value::<PathSpec>(json).unwrap().works.tall);
}
