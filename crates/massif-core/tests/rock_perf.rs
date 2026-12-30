//! What shapes of rock cost, by size. One size a run, so that the peak
//! memory of the process is that size's:
//!
//! `MASSIF_ROCK_SIZE=300 /usr/bin/time -l <this test's binary> --ignored --nocapture`
//!
//! (MASSIF_ROCK_KIND: `arch`, `hoodoo` or `block`, a cliff as thick as it is
//! high, the most a shape of that size can hold; `none` for the map alone.)

use massif_core::generate::{GenParams, Landform, generate};
use massif_core::history::History;
use massif_core::rock::cave::{self, CaveShape};
use massif_core::rock::field::Field;
use massif_core::rock::stone::Stone;
use massif_core::rock::{Handle, RockShape, Scree, Sweep, voxels};
use std::time::Instant;

#[test]
#[ignore = "timings, one size a run"]
fn a_shape_by_size() {
    let size: f32 = std::env::var("MASSIF_ROCK_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(100.0);
    let kind = std::env::var("MASSIF_ROCK_KIND").unwrap_or_else(|_| "arch".into());
    let mut world = generate(&GenParams { tiles_x: 6, tiles_z: 6, landform: Landform::Hills, seed: 3, relief: 50.0, max_y: 512, ..GenParams::default() });
    if kind == "none" {
        return;
    }
    let stone = Stone::red_sandstone(&mut world.registry);
    let mut shape = match kind.as_str() {
        "hoodoo" => RockShape::hoodoo(8, size, stone.beds),
        "block" => {
            let mut s = RockShape::column(8, size, size / 2.0, stone.beds);
            s.parts = vec![Sweep { handles: vec![Handle::new([0.0, -10.0, 0.0], [size / 2.0; 2]), Handle::new([0.0, size, 0.0], [size / 2.0; 2])], side: [1.0, 0.0, 0.0], closed: false, square: 8.0 }];
            s
        }
        _ => RockShape::arch(8, size, size * 0.8, stone.beds),
    };
    shape.streaks = Some(stone.streaks);
    shape.scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 15.0, boulders: 3.0, fallen: 0.5 });
    let mut best = [f64::INFINITY; 4];
    let mut last = (0, 0, 0);
    for _ in 0..5 {
        let mut history = History::new(4);
        history.begin("Rock", 0);
        let mut edit = history.edit(&mut world, 0);
        let (min_y, max_y) = (edit.dim().min_y, edit.dim().max_y);
        let mut t = Instant::now();
        let mut lap = |k: usize| {
            best[k] = best[k].min(t.elapsed().as_secs_f64() * 1000.0);
            t = Instant::now();
        };
        let (at, land) = voxels::land_under(&edit, &shape, 0, 0);
        let field = Field::new(&shape, at, land);
        lap(0);
        let rock = voxels::make(&field, at, min_y, max_y);
        lap(1);
        rock.write(&mut edit);
        lap(2);
        last = (rock.solid_count(), rock.chunks.len(), rock.crumbs);
        drop(rock);
        history.commit();
        lap(3);
        history.undo(&mut world);
    }
    let kept = last.1 as f64 * 12.0 / 1024.0;
    eprintln!("{kind} {size}: {} blocks, {} chunks ({kept:.1} MB), {} crumbs; best of 5: land {:.0} ms, blocks {:.0} ms, written {:.0} ms", last.0, last.1, last.2, best[0], best[1], best[2]);
}

/// A cave with two ways in, a chamber, a chimney and a branch, `MASSIF_ROCK_SIZE`
/// blocks from its mouth to the end of its chamber.
#[test]
#[ignore = "timings, one size a run"]
fn a_cave_by_size() {
    let size: f32 = std::env::var("MASSIF_ROCK_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(100.0);
    let mut world = generate(&GenParams { tiles_x: 6, tiles_z: 6, landform: Landform::Hills, seed: 3, relief: 50.0, level: Some(200.0), max_y: 512, ..GenParams::default() });
    let stone = Stone::red_sandstone(&mut world.registry);
    let k = size / 100.0;
    let p = |x: f32, y: f32, z: f32| [x * k, y, z * k];
    let wide = 13.0 * k.sqrt();
    let c = CaveShape::new(6, wide, stone.beds, stone.scree)
        .gallery(&[p(0.0, 6.0, 0.0), p(-7.0, 7.0, -32.0), p(3.0, 8.5, -54.0), p(6.0, 9.5, -66.0)], wide, wide)
        .chamber([10.0 * k, 13.0 * k.sqrt(), -84.0 * k], [33.0 * k, 15.0 * k.sqrt(), 22.0 * k])
        .chimney([17.0 * k, 20.0 * k.sqrt(), -86.0 * k], [20.0 * k, 120.0, -92.0 * k], 6.0)
        .gallery(&[p(-62.0, 6.0, 0.0), p(-46.0, 7.0, -36.0), p(-12.0, 9.0, -78.0)], wide * 0.8, wide * 0.8)
        .gallery(&[p(34.0, 9.0, -88.0), p(62.0, 11.0, -126.0), p(48.0, 13.0, -150.0)], wide * 0.8, wide * 0.7);
    let (mut best, mut last) = (f64::INFINITY, cave::Cut::default());
    for _ in 0..5 {
        let mut history = History::new(4);
        history.begin("Cave", 0);
        let t = Instant::now();
        last = cave::cut(&mut history.edit(&mut world, 0), &c, [0, 110, 40]);
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        history.commit();
        history.undo(&mut world);
    }
    eprintln!("cave {size}: {last:?}; best of 5: {best:.0} ms");
}
