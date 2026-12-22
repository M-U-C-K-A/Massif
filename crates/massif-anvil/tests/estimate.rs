//! The estimate the export dialog shows, against the export itself.

use massif_anvil::estimate::estimate;
use massif_anvil::{ExportError, ExportOptions, Progress, Target, export};
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::objects::{ObjectDef, ObjectLayerDef};
use massif_core::{Brush, BrushShape, Profile, World, ops};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("massif-estimate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A map `side` tiles a side, forest over its western half with `trees`.
fn map(landform: Landform, side: i32, trees: bool) -> World {
    let mut w = generate(&GenParams { tiles_x: side, tiles_z: side, landform, seed: 11, ..GenParams::default() });
    if trees {
        let first = w.registry.objects.len() as u32;
        // A crown of leaves on a trunk.
        let cells = (0..7 * 7 * 9).map(|k| if k / 49 >= 4 { 2 } else if k % 49 == 24 { 1 } else { 0 }).collect();
        w.registry.objects.push(ObjectDef::new("Oak", [7, 9, 7], vec!["minecraft:air".into(), "minecraft:oak_log[axis=y]".into(), "minecraft:oak_leaves[distance=1,persistent=true,waterlogged=false]".into()], cells));
        let mut layer = ObjectLayerDef::new("Oaks", &[first], &w.registry);
        (layer.density, layer.spacing) = (1.0, 7);
        let layer = w.registry.add_object_layer(layer);
        let mut h = massif_core::history::History::default();
        h.begin("forest", 0);
        let half = side as f32 * 32.0;
        let brush = Brush { shape: BrushShape::Square, radius: half * 2.0, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
        ops::paint_objects(&mut h.edit(&mut w, 0), &brush, -half * 2.0, 0.0, layer, 1);
        h.commit();
    }
    w
}

/// The chunks and region files are counted, the size is near the export's
/// own, and nothing of the measure stays, ended or cancelled.
#[test]
fn an_estimate_is_near_the_export() {
    let options = ExportOptions { target: Target::release("1.21.11").unwrap(), ..ExportOptions::default() };
    for (name, world) in [("small", map(Landform::Hills, 3, false)), ("islands", map(Landform::Islands, 12, true))] {
        let (dir, scratch) = (temp_dir(name), temp_dir(&format!("{name}-scratch")));
        let e = estimate(&world, &options, &scratch, &Progress::default()).unwrap();
        assert!(!scratch.exists(), "nothing of the measure stays");
        let stats = export(&world, &dir, &options, &Progress::default()).unwrap();
        assert_eq!((e.chunks, e.regions), (stats.chunks, stats.regions), "{name}");
        let ratio = e.bytes as f64 / stats.bytes as f64;
        println!("{name}: {} of {} tiles, size × {ratio:.3}, time {:?} for {:?}", e.measured, e.tiles, e.time, stats.elapsed);
        assert!((0.8..1.25).contains(&ratio), "{name}: {} bytes for {}", e.bytes, stats.bytes);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let world = map(Landform::Hills, 3, false);
    let (progress, scratch) = (Progress::default(), temp_dir("cancelled"));
    progress.cancel.store(true, Ordering::Relaxed);
    assert!(matches!(estimate(&world, &options, &scratch, &progress), Err(ExportError::Cancelled)));
    assert!(!scratch.exists());
}

/// How near the estimate is on larger maps, by hand:
/// `cargo test -p massif-anvil --release --test estimate -- --ignored --nocapture`.
#[test]
#[ignore]
fn estimates_of_larger_maps() {
    for (name, landform, side, trees) in [("islands", Landform::Islands, 32, false), ("islands half forest", Landform::Islands, 32, true), ("mountains", Landform::Mountains, 32, false), ("mountains half forest", Landform::Mountains, 48, true)] {
        let world = map(landform, side, trees);
        for version in ["1.21.11", "1.12.2"] {
            let options = ExportOptions { target: Target::release(version).unwrap(), ..ExportOptions::default() };
            let (dir, scratch) = (temp_dir("large"), temp_dir("large-scratch"));
            let t = std::time::Instant::now();
            let e = estimate(&world, &options, &scratch, &Progress::default()).unwrap();
            let took = t.elapsed();
            let stats = export(&world, &dir, &options, &Progress::default()).unwrap();
            println!(
                "{name}, {side} × {side} tiles, {version}: size {:.1} MB for {:.1} (× {:.2}), time {:.1} s for {:.1} (× {:.2}), known in {:.2} s from {} tiles",
                e.bytes as f64 / 1e6,
                stats.bytes as f64 / 1e6,
                e.bytes as f64 / stats.bytes as f64,
                e.time.as_secs_f64(),
                stats.elapsed.as_secs_f64(),
                e.time.as_secs_f64() / stats.elapsed.as_secs_f64(),
                took.as_secs_f64(),
                e.measured
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
