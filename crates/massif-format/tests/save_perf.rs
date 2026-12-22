//! An hour's work on a large made-up map, saved every five minutes: how
//! long each save takes and what it writes.
//!
//! `MASSIF_SAVE_DIR=<a folder> cargo test --release -p massif-format --test
//! save_perf -- --ignored --nocapture`; `MASSIF_SAVE_TILES=348x262` (the
//! default, a tester's map: 44,544 × 33,536 blocks, some 1 GB).

use massif_core::generate::{GenParams, Landform, generate};
use massif_core::versions::SavePoint;
use massif_core::{TilePos, World};
use massif_format::{Held, How};
use std::path::PathBuf;
use std::time::Instant;

/// Change `n` tiles in a square of the map, never twice the same way.
fn work(w: &mut World, n: i32, k: i32) {
    let (lo, hi) = w.dims[0].bounds().unwrap();
    let side = (n as f64).sqrt().ceil() as i32;
    let (x0, z0) = (lo.x + (k * 7919) % (hi.x - lo.x + 1 - side).max(1), lo.z + (k * 104_729) % (hi.z - lo.z + 1 - side).max(1));
    for i in 0..n {
        if let Some(tile) = w.dims[0].ground_mut().tile_mut(TilePos::new(x0 + i % side, z0 + i / side)) {
            for c in 0..128 * 128 {
                tile.top.set(c, tile.top.get(c) + ((c as i32 * 31 + k) % 97) as f32 * 0.05);
            }
        }
    }
}

#[test]
#[ignore]
fn an_hour_of_saves() {
    let Some(dir) = std::env::var_os("MASSIF_SAVE_DIR").map(PathBuf::from) else { return };
    let tiles = std::env::var("MASSIF_SAVE_TILES").unwrap_or("348x262".into());
    let (x, z) = tiles.split_once('x').unwrap();
    let mut w = generate(&GenParams { tiles_x: x.parse().unwrap(), tiles_z: z.parse().unwrap(), landform: Landform::Mountains, ..GenParams::default() });
    let (path, other) = (dir.join("large.massif"), dir.join("backup.massif"));
    let mb = |n: u64| n as f64 / 1048576.0;
    let t = Instant::now();
    let first = massif_format::save(&w.snapshot(), &path).unwrap();
    println!("{} tiles, {:.0} MB, first saved in {:.2} s", first.tiles, mb(first.file_len), t.elapsed().as_secs_f64());
    let t = Instant::now();
    w = massif_format::load(&path).unwrap();
    let mut held = Held::of(&path, &w.snapshot());
    println!("opened in {:.2} s", t.elapsed().as_secs_f64());
    for k in 1..=14 {
        work(&mut w, 300, k);
        // Every quarter of an hour, then, after an hour, a lot of them.
        for _ in 0..if k == 12 { 20 } else { (k % 3 == 0) as i32 } {
            let p = SavePoint::new(&mut w, format!("point {k}"), k as u64);
            w.points.push(p);
        }
        let snapshot = w.snapshot();
        let t = Instant::now();
        massif_format::write(&snapshot, std::io::sink()).unwrap();
        let laid = t.elapsed();
        let t = Instant::now();
        // As after a failed save, at the 7th: what the file holds is not
        // known, and every tile is read back.
        let known: Vec<&Held> = held.iter().filter(|_| k != 7).collect();
        let s = massif_format::save_how(&snapshot, &path, How { held: &known, ..Default::default() }).unwrap();
        println!("after {:>2} min, {} save points: {:>6.2} s, {:>7.1} MB written of {:.0} ({:.2} s to make the whole file, not written)", k * 5, w.points.len(), t.elapsed().as_secs_f64(), mb(s.written), mb(s.file_len), laid.as_secs_f64());
        held = Held::of(&path, &snapshot);
    }
    let mut backed: Option<Held> = None;
    // A save while a backup is written, as when both came at once.
    for k in 15..=17 {
        work(&mut w, 300, k);
        let snapshot = w.snapshot();
        std::thread::scope(|s| {
            let backup = s.spawn(|| massif_format::save_how(&snapshot, &other, How { held: &backed.iter().collect::<Vec<_>>(), again: true, ..Default::default() }).unwrap());
            let t = Instant::now();
            let stats = massif_format::save_how(&snapshot, &path, How { held: &held.iter().collect::<Vec<_>>(), ..Default::default() }).unwrap();
            println!("beside a backup: {:.2} s, {:.1} MB written; the backup {:.1} MB", t.elapsed().as_secs_f64(), mb(stats.written), mb(backup.join().unwrap().written));
        });
        (held, backed) = (Held::of(&path, &snapshot), Held::of(&other, &snapshot));
    }
    let _ = std::fs::remove_file(&other);
    if std::env::var_os("MASSIF_SAVE_KEEP").is_none() {
        let _ = std::fs::remove_file(&path);
    }
}
