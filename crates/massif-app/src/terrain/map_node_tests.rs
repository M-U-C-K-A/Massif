//! The Map node in the generator: the map shows as soon as the node is
//! there, another map when another is open; and a made-up map of 44,544 ×
//! 33,536 blocks measured and drawn at each resolution.

use super::tests::PanelApp;
use massif_core::{Dimension, NO_FLUID, Tile, TilePos, World};
use massif_terrain::engine::Engine;
use massif_terrain::model::Graph;
use rayon::prelude::*;
use std::sync::Arc;

/// Even noise of 0 to 1, features `size` blocks wide.
fn noise(x: f32, z: f32, size: f32, seed: u32) -> f32 {
    let at = |i: i32, j: i32| {
        let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        (h ^ (h >> 15)) as f32 / u32::MAX as f32
    };
    let (u, v) = (x / size, z / size);
    let (i, j) = (u.floor(), v.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (ease(u - i), ease(v - j));
    let (i, j) = (i as i32, j as i32);
    let (n, s) = (at(i, j) * (1.0 - a) + at(i + 1, j) * a, at(i, j + 1) * (1.0 - a) + at(i + 1, j + 1) * a);
    n * (1.0 - b) + s * b
}

/// A made-up map of `w` × `h` tiles, longer than wide: ranges, plains that
/// reach its northern and southern edges, seas at 63.
pub(super) fn made_up(w: i32, h: i32) -> World {
    let mut world = World::new(massif_core::WorldMeta { sea_level: 63, ..Default::default() });
    let id = |name: &str| world.registry.terrain_by_name(name).map_or(0, |t| t.0);
    let (grass, sand, rock, snow) = (id("Grass"), id("Sand"), id("Rock"), id("Snow"));
    let tiles: Vec<(TilePos, massif_core::level::Blob)> = (0..w * h)
        .into_par_iter()
        .map(|k| {
            let pos = TilePos::new(k % w, k / w);
            let (ox, oz) = pos.origin();
            let mut t = Tile::ground(64.0, grass, NO_FLUID);
            let (top, terrain, fluid) = (t.top.dense_mut(), t.terrain.dense_mut(), t.fluid.dense_mut());
            for i in 0..128 * 128 {
                let (x, z) = ((ox + i % 128) as f32, (oz + i / 128) as f32);
                let land = noise(x, z, 9000.0, 1) * 0.7 + noise(x, z, 3600.0, 2) * 0.3;
                let peaks = 1.0 - (noise(x, z, 2600.0, 3) * 2.0 - 1.0).abs();
                let y = 63.0 + (land - 0.42) * 190.0 + peaks.powi(3) * (land - 0.3).max(0.0) * 420.0 + (noise(x, z, 240.0, 4) - 0.5) * 24.0 + noise(x, z, 34.0, 5) * 5.0;
                let i = i as usize;
                top[i] = y;
                terrain[i] = if y < 66.0 { sand } else if y > 205.0 { snow } else if y > 140.0 { rock } else { grass };
                fluid[i] = if y < 63.0 { 63 } else { NO_FLUID };
            }
            t.compact();
            (pos, t.encode().into())
        })
        .collect();
    let mut dim = Dimension::new(massif_core::world::DimensionKind::Overworld, -64, 320);
    for (pos, blob) in tiles {
        dim.ground_mut().insert_blob(pos, blob);
    }
    world.dims = vec![dim];
    world
}

/// The graph of a map of `side` blocks shown as it is, a block a sample at
/// most: `kind` its Map node.
fn map_graph(kind: &str, side: u32) -> Graph {
    Graph::from_json(&format!(
        r#"{{ "terrain": {{ "size": {side} }}, "nodes": {{
            "map": {{ "type": "{kind}" }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "map", "water": "map.level", "albedo": "map.color" }} }}
        }} }}"#
    ))
    .unwrap()
}

/// This process' memory from /proc, in MB: `VmRSS` now, `VmHWM` at most.
fn memory(what: &str) -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines().find(|l| l.starts_with(what)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
}

/// The viewer over a made-up map of 348 × 262 tiles, 44,544 blocks long, at
/// MASSIF_MAP_NODE's resolution (0: Auto): the first picture, the sharp
/// one, the most memory, and with MASSIF_SNAPSHOT_DIR what it shows after a
/// second and at the end, from above and in 3D. Linux's figures.
#[test]
fn a_large_map_in_the_viewer() {
    let Some(res) = std::env::var("MASSIF_MAP_NODE").ok().and_then(|v| v.parse::<u32>().ok()) else { return };
    let tag = std::env::var("MASSIF_MAP_NODE_TAG").unwrap_or_default();
    let kind = if massif_terrain::registry::spec("input.map@2").is_some() { "input.map@2" } else { "input.map" };
    let mut world = made_up(348, 262);
    world.meta.terrain_graph = serde_json::to_value(map_graph(kind, 44_544)).ok();
    let mut doc = crate::doc::Document::new(world, None, 1);
    let engine = Arc::new(Engine::new(Default::default()));
    let mut panel = super::TerrainPanel::new(engine);
    panel.sync(&mut doc);
    panel.look.resolution = res;
    panel.look.three_d = false;
    panel.split = 0.78;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    let shot = |h: &mut egui_kittest::Harness<PanelApp>, name: &str| {
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR") {
            h.render().unwrap().save(std::path::Path::new(&dir).join(format!("map-node-{tag}-{res}-{name}.png"))).unwrap();
        }
    };
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let before = memory("VmRSS");
    let t0 = std::time::Instant::now();
    let (mut first, mut sharp, mut early) = (None, None, false);
    h.run_steps(2);
    while t0.elapsed().as_secs() < 900 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(25));
        let p = &h.state().panel;
        let t = t0.elapsed().as_secs_f64();
        if p.viewer.is_some() && first.is_none() {
            first = Some(t);
        }
        if p.viewer.as_ref().is_some_and(|v| v.1.sharp) && sharp.is_none() {
            sharp = Some(t);
        }
        let idle = p.previews_idle();
        if !early && t > 1.0 {
            early = true;
            shot(&mut h, "after-1s");
        }
        if idle && sharp.is_some() {
            break;
        }
    }
    let all = t0.elapsed().as_secs_f64();
    let made = h.state().panel.viewer.as_ref().map(|v| v.1.made);
    println!("{tag} {res}: made {made:?}, first picture {first:.1?} s, sharp {sharp:.1?} s, thumbnails too {all:.1} s, {before:.0} MB before, {:.0} MB at most", memory("VmHWM"));
    h.run_steps(5);
    shot(&mut h, "2d");
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    h.state_mut().panel.look.three_d = true;
    let t0 = std::time::Instant::now();
    h.run_steps(3);
    while !(h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp)) && t0.elapsed().as_secs() < 600 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    println!("{tag} {res} in 3D: {:.1} s more, {:.0} MB at most", t0.elapsed().as_secs_f64(), memory("VmHWM"));
    for _ in 0..30 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    shot(&mut h, "3d");
}
