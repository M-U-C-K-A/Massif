//! The generator over a map that changes: the Map node shows the map open,
//! as it is, and says how far its pictures are.

use super::map_node_tests::made_up;
use massif_core::{Dimension, NO_FLUID, Tile, TilePos};
use massif_terrain::engine::Engine;
use std::sync::Arc;

/// The heights of the world the panel's Map node gives at `p.env`, on `engine`.
fn heights(p: &super::TerrainPanel, engine: &Engine) -> Vec<f32> {
    let (c, _) = massif_terrain::compile::compile_in(&p.graph, p.space, 256, p.env.clone());
    let id = p.graph.nodes.iter().find(|(_, n)| n.kind.starts_with("input.map")).expect("a Map node").0;
    engine.whole(&c, c.source(id, None).unwrap(), c.space.lod_for(256), &massif_terrain::engine::never).unwrap().data.into_iter().map(|h| c.space.world_y(h)).collect()
}

fn spread(h: &[f32]) -> f32 {
    h.iter().fold(f32::MIN, |a, b| a.max(*b)) - h.iter().fold(f32::MAX, |a, b| a.min(*b))
}

/// The Map node added to a map just opened, and previewed in the frame
/// before the panel has read the map: the flat ground that shows then is
/// not what it shows once it has. The same when another map, or another
/// dimension, is opened at the same revision.
#[test]
fn the_map_shows_as_soon_as_the_node_is_there() {
    let engine = Arc::new(Engine::new(Default::default()));
    let mut doc = crate::doc::Document::new(made_up(6, 4), None, 1);
    let mut p = super::TerrainPanel::new(engine.clone());
    p.sync(&mut doc);
    p.add_node("input.map@2", [0.0, 0.0]);
    assert_eq!(spread(&heights(&p, &engine)), 0.0, "no map read yet");
    p.commit(&mut doc);
    p.sync(&mut doc);
    let first = heights(&p, &engine);
    assert!(spread(&first) > 5.0, "the land shows");
    // Another map, of the same size and revision.
    let mut other = made_up(6, 4);
    for t in other.dims[0].ground().positions().collect::<Vec<_>>() {
        other.dims[0].ground_mut().insert(t, Tile::ground(200.0, 0, NO_FLUID));
    }
    other.meta.terrain_graph = doc.world.meta.terrain_graph.clone();
    let mut two = crate::doc::Document::new(other, None, 2);
    two.revision = doc.revision;
    p.sync(&mut two);
    assert!(heights(&p, &engine).iter().all(|h| (h - 200.0).abs() < 0.01), "the other map");
    // A dimension of its own.
    let mut nether = Dimension::new(massif_core::world::DimensionKind::Nether, 0, 128);
    for x in 0..6 {
        for z in 0..4 {
            nether.ground_mut().insert(TilePos::new(x, z), Tile::ground(40.0, 0, NO_FLUID));
        }
    }
    two.world.dims.push(nether);
    two.dim = 1;
    p.sync(&mut two);
    std::thread::sleep(std::time::Duration::from_millis(300));
    p.sync(&mut two);
    assert!(heights(&p, &engine).iter().all(|h| (h - 40.0).abs() < 0.01), "the other dimension");
}

/// A change of the map made while the panel writes its graph is still seen.
#[test]
fn a_change_of_the_map_is_not_lost_to_an_edit_of_the_graph() {
    let mut doc = crate::doc::Document::new(made_up(2, 2), None, 1);
    let mut p = super::TerrainPanel::new(Arc::new(Engine::new(Default::default())));
    p.sync(&mut doc);
    p.add_node("input.map@2", [0.0, 0.0]);
    p.commit(&mut doc);
    p.sync(&mut doc);
    let at = p.map_revision;
    doc.mark_changed();
    p.add_node("noise.fbm", [0.0, 0.0]);
    p.commit(&mut doc);
    p.sync(&mut doc);
    assert_eq!(p.map_revision, at + 1);
    p.add_node("noise.fbm", [0.0, 0.0]);
    p.commit(&mut doc);
    p.sync(&mut doc);
    assert_eq!(p.map_revision, at + 1, "the graph's own edit is no change of the map");
}

/// How far a picture is: of its regions, and of the one being made.
#[test]
fn progress_counts_the_regions() {
    use std::sync::atomic::Ordering;
    let meter = Arc::new(massif_terrain::engine::Meter::default());
    let mut s = super::eval::Status::default();
    assert_eq!((s.done(), s.progress()), (None, None));
    s.meter = Some(meter.clone());
    assert_eq!(s.progress(), None, "nothing planned yet");
    meter.total.store(200, Ordering::Relaxed);
    meter.done.store(100, Ordering::Relaxed);
    assert_eq!(s.progress().as_deref(), Some("50 %"));
    s.regions = Some((18, 36));
    assert_eq!(s.progress().as_deref(), Some("region 19 of 36 · 51 %"));
}
