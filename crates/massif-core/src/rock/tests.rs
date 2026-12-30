use super::field::{Field, Land, footprint};
use super::voxels::{Rock, chunk, make, place, reached};
use super::*;
use crate::generate::{GenParams, Landform, generate};
use crate::history::History;
use crate::voxel::ChunkPos;
use std::collections::{HashSet, VecDeque};

fn beds() -> Beds {
    let bed = |t: u16, a: f32, b: f32, hard: f32| Bed { terrain: TerrainId(t), thick: (a, b), hard };
    Beds { beds: vec![bed(1, 3.0, 5.0, 0.9), bed(2, 2.0, 3.0, 0.2), bed(3, 4.0, 6.0, 0.6)], dip: [0.08, 0.03], waver: 1.0, round: 1.0, from: None, seed: None }
}

fn hills(shape: &RockShape) -> Land {
    let (x, z) = footprint(shape);
    Land::from_fn(x, z, |x, z| 4.0 * (x as f32 / 23.0).sin() + 3.0 * (z as f32 / 17.0).cos() - 3.0)
}

fn made(shape: &RockShape) -> Rock {
    make(&Field::new(shape, [0, 64, 0], hills(shape)), [0, 64, 0], -64, 320)
}

fn all() -> Vec<(&'static str, RockShape)> {
    let scree = Scree { terrain: TerrainId(9), height: 4.0, reach: 12.0, boulders: 2.5, fallen: 0.4 };
    let mut v = vec![
        ("arch", RockShape::arch(5, 90.0, 70.0, beds())),
        ("hoodoo", RockShape::hoodoo(5, 60.0, beds())),
        ("column", RockShape::column(5, 50.0, 9.0, beds())),
        ("ribbon", RockShape::ribbon(5, &[[-50.0, 0.0], [-15.0, 12.0], [20.0, -4.0], [55.0, 6.0]], 40.0, 14.0, 8.0, beds())),
        ("ring", RockShape::ring(5, 45.0, 26.0, 16.0, beds())),
        ("chimney", RockShape::chimney(5, 60.0, 10.0, 120.0, beds())),
    ];
    for (_, s) in &mut v {
        s.scree = Some(scree);
    }
    v
}

/// The solid voxels, and the box one block larger than they fill.
fn voxels(r: &Rock) -> (HashSet<[i32; 3]>, [i32; 3], [i32; 3]) {
    let mut set = HashSet::new();
    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for (p, c) in &r.chunks {
        let o = p.origin();
        for i in 0..4096 {
            let (x, z, y) = (i & 15, i >> 4 & 15, i >> 8);
            if c.solid(x, y, z) {
                let v = [o.0 + x, o.1 + y, o.2 + z];
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k] - 1);
                    hi[k] = hi[k].max(v[k] + 1);
                }
                set.insert(v);
            }
        }
    }
    (set, lo, hi)
}

fn flood(from: Vec<[i32; 3]>, ok: impl Fn([i32; 3]) -> bool) -> HashSet<[i32; 3]> {
    let mut seen: HashSet<[i32; 3]> = from.iter().copied().collect();
    let mut queue: VecDeque<[i32; 3]> = from.into();
    while let Some(v) = queue.pop_front() {
        for (k, s) in [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
            let mut n = v;
            n[k] += s;
            if ok(n) && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    seen
}

#[test]
fn every_shape_is_closed_and_holds_to_the_land() {
    for (name, shape) in all() {
        let land = hills(&shape);
        let rock = made(&shape);
        let (set, lo, hi) = voxels(&rock);
        assert!(set.len() > 3000, "{name}: {} blocks", set.len());
        // It ends within its box: no face of the volume left open at the
        // edge of what was sampled.
        let field = Field::new(&shape, [0, 64, 0], land.clone());
        let at = |k: usize| rock.at[k] as f32;
        for k in [0, 2] {
            assert!(lo[k] as f32 >= field.lo[k].floor() + at(k) - 1.0 && hi[k] as f32 <= field.hi[k].ceil() + at(k) + 1.0, "{name}: cut on axis {k}");
        }
        assert!((hi[1] as f32) < field.hi[1] + at(1) + 1.0, "{name}: cut at its top");
        // Every block joined to the land by blocks.
        let ground = |v: [i32; 3]| land.at(v[0], v[2]) + 64.0;
        let feet: Vec<[i32; 3]> = set.iter().copied().filter(|v| v[1] as f32 + 0.5 - ground(*v) < 1.0).collect();
        assert_eq!(flood(feet, |v| set.contains(&v)).len(), set.len(), "{name}: floating pieces");
        // No sealed pocket: all the air of the box is one with the sky.
        let inside = |v: [i32; 3]| (0..3).all(|k| (lo[k]..=hi[k]).contains(&v[k]));
        let air = |v: [i32; 3]| inside(v) && !set.contains(&v) && v[1] as f32 + 0.5 >= ground(v);
        let mut total = 0;
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    total += air([x, y, z]) as usize;
                }
            }
        }
        let open = flood(vec![[lo[0], hi[1], lo[2]]], air).len();
        assert!(total - open <= total / 20_000, "{name}: {} of {total} air blocks sealed", total - open);
    }
}

#[test]
fn chunks_are_the_same_in_any_order() {
    let shape = &all()[0].1;
    let field = Field::new(shape, [0, 64, 0], hills(shape));
    let at = [0, 64, 0];
    let mut order = reached(&field, at, -64, 320);
    let first: Vec<_> = order.iter().map(|p| (*p, chunk(&field, at, *p))).collect();
    order.reverse();
    let again: std::collections::HashMap<ChunkPos, _> = order.iter().map(|p| (*p, chunk(&field, at, *p))).collect();
    assert!(first.iter().all(|(p, c)| again[p] == *c));
    // And the whole, on one thread or on all.
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap().install(|| made(shape));
    let many = made(shape);
    assert!(one.chunks == many.chunks && one.crumbs == many.crumbs);
}

/// The chunks skipped or filled without sampling every voxel are what
/// sampling would have given.
#[test]
fn plain_chunks_are_as_sampled() {
    for (name, shape) in all() {
        let mut field = Field::new(&shape, [0, 64, 0], hills(&shape));
        let at = [0, 64, 0];
        let quick: Vec<_> = reached(&field, at, -64, 320).into_iter().map(|p| (p, chunk(&field, at, p))).collect();
        field.sample_all = true;
        for (p, c) in quick {
            let full = chunk(&field, at, p);
            for i in 0..4096 {
                let (x, z, y) = (i & 15, i >> 4 & 15, i >> 8);
                let of = |c: &Option<voxels::RockChunk>| c.as_ref().is_some_and(|c| c.solid(x, y, z));
                assert_eq!(of(&c), of(&full), "{name}: {p:?} {x} {y} {z}");
            }
        }
    }
}

#[test]
fn a_seed_gives_one_shape() {
    let shape = |seed| RockShape::hoodoo(seed, 60.0, beds());
    assert!(made(&shape(3)).chunks == made(&shape(3)).chunks);
    assert!(made(&shape(3)).chunks != made(&shape(4)).chunks);
}

/// The beds run through the shape: far apart along one plane, one bed.
#[test]
fn beds_run_from_one_foot_to_the_other() {
    let mut shape = RockShape::arch(5, 90.0, 70.0, beds());
    shape.beds.waver = 0.0;
    let field = Field::new(&shape, [0, 64, 0], hills(&shape));
    let dip = shape.beds.dip;
    for y in [10.0, 25.0, 40.0] {
        let k = field.bed([0.0, y, 0.0]);
        for x in [-40.0, 37.0] {
            assert_eq!(field.bed([x, y + dip[0] * x, 0.0]), k);
        }
    }
    // Pulled higher, the shape keeps the beds it had.
    let mut tall = shape.clone();
    tall.parts[0].pull(5, [0.0, 30.0, 0.0], 40.0);
    let taller = Field::new(&tall, [0, 64, 0], hills(&tall));
    assert_eq!(field.bed([0.0, 20.0, 0.0]), taller.bed([0.0, 20.0, 0.0]));
}

/// An arch is an overhang: air between its feet, rock over it.
#[test]
fn an_arch_has_air_under_its_span() {
    let rock = made(&RockShape::arch(5, 90.0, 70.0, beds()));
    let column: Vec<bool> = (64..64 + 80).map(|y| rock.solid(0, y, 0)).collect();
    let first = column.iter().position(|&s| s).expect("a span");
    assert!(first > 30, "air up to {first}");
    assert!(column[first..].iter().any(|&s| !s), "sky over it");
}

#[test]
fn soft_selection_moves_near_handles_less_than_the_one_held() {
    let mut s = RockShape::column(1, 50.0, 8.0, beds()).parts.remove(0);
    let was = s.clone();
    s.pull(3, [10.0, 0.0, 0.0], 30.0);
    let moved = |k: usize| s.handles[k].at[0] - was.handles[k].at[0];
    assert_eq!(moved(3), 10.0);
    assert!(moved(2) > 1.0 && moved(2) < 10.0);
    assert_eq!(moved(0), 0.0);
    s.swell(3, 2.0, 1.0);
    assert_eq!(s.handles[3].half[0], was.handles[3].half[0] * 2.0);
}

#[test]
fn a_dent_and_a_window_change_the_blocks_near_them_only() {
    let shape = RockShape::column(1, 60.0, 14.0, beds());
    let plain = made(&shape);
    let mut dented = shape.clone();
    dented.pulls.push(Pull { at: [14.0, 30.0, 0.0], by: [10.0, 0.0, 0.0], radius: 14.0 });
    let drawn = made(&dented);
    let reach = |r: &Rock| (0..60).rev().find(|&x| r.solid(x, 94, 0)).unwrap();
    assert!(reach(&drawn) >= reach(&plain) + 5);
    assert!((64..74).all(|y| (-20..20).all(|z| plain.solid(5, y, z) == drawn.solid(5, y, z))));
    let mut window = shape.clone();
    window.hollows.push(Sweep { handles: vec![Handle::new([-30.0, 30.0, 0.0], [5.0; 2]), Handle::new([30.0, 30.0, 0.0], [5.0; 2])], side: [0.0, 1.0, 0.0], closed: false, square: 2.0 });
    let through = made(&window);
    assert!(plain.solid(0, 94, 0) && (-20..20).all(|x| !through.solid(x, 94, 0)));
}

#[test]
fn floating_pieces_stay_only_when_asked() {
    let mut shape = RockShape::column(1, 30.0, 8.0, beds());
    shape.parts.push(Sweep { handles: vec![Handle::new([0.0, 60.0, 0.0], [8.0; 2]), Handle::new([0.0, 75.0, 0.0], [6.0; 2])], side: [1.0, 0.0, 0.0], closed: false, square: 2.0 });
    let kept = made(&shape);
    assert!(!kept.solid(0, 64 + 67, 0) && kept.crumbs > 500);
    shape.floating = true;
    assert!(made(&shape).solid(0, 64 + 67, 0));
}

#[test]
fn snow_lies_on_flat_tops_and_not_on_walls() {
    let mut shape = RockShape::hoodoo(5, 60.0, beds());
    shape.covers.push(Cover { terrain: TerrainId(40), from: 20.0, flat: 0.75 });
    let rock = made(&shape);
    let (set, ..) = voxels(&rock);
    let snow: Vec<_> = set.iter().filter(|v| rock.terrain(v[0], v[1], v[2]) == Some(TerrainId(40))).collect();
    assert!(snow.len() > 20, "{}", snow.len());
    assert!(snow.iter().all(|v| v[1] >= 84 && !set.contains(&[v[0], v[1] + 1, v[2]])));
}

/// Placed on a map, a shape shows in its columns and undo takes it away.
#[test]
fn placed_on_a_map_and_undone() {
    let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    let mut shape = RockShape::arch(5, 90.0, 60.0, beds());
    shape.scree = Some(Scree { terrain: TerrainId(9), height: 4.0, reach: 12.0, boulders: 2.0, fallen: 0.4 });
    let mut history = History::new(10);
    history.begin("Rock", 0);
    let rock = {
        let mut edit = history.edit(&mut world, 0);
        place(&mut edit, &shape, 10, -20)
    };
    history.commit();
    let dim = &world.dims[0];
    let runs = |dim: &crate::world::Dimension| {
        let stack = crate::compose::TileStack::new(dim, crate::TilePos::containing(10, -20), false).unwrap();
        let mut spans = Vec::new();
        stack.spans(crate::coords::local_index(10, -20), &mut spans);
        spans.iter().zip(spans.iter().skip(1)).filter(|(a, b)| a.y1 < b.y0).count()
    };
    assert!(rock.solid_count() > 5000);
    assert_eq!(runs(dim), 1, "one gap under the span");
    assert!(history.undo(&mut world).is_some());
    assert!(world.dims[0].voxels.is_empty());
    assert_eq!(runs(&world.dims[0]), 0);
}
