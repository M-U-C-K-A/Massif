//! How steep a terrain stands on the map against how steep the viewer draws
//! it: the user's Caldera, put in the Alpine range sample's graph in place
//! of its range, over maps of several sizes, a graph area and at its own
//! scale.

use super::eval::viewed_in_3d;
use massif_terrain::engine::Engine;
use massif_terrain::model::{Graph, Node};
use std::sync::Arc;

/// The user's graph: the sample, its range replaced by their Caldera (Size
/// 0.61, Depth 0.24 of a tenth of the side), `heights` its Map Output's.
pub(super) fn users_graph(heights: &str) -> Graph {
    let mut g = massif_terrain::world::alpine_sample(4096);
    assert!(!massif_terrain::compile::world_range(&g), "the sample keeps its proportions");
    // As the app reads the package: brought up to this version.
    g.components = Graph::from_json(include_str!("../../tests/data/caldera-1.1.1.terrain.json")).unwrap().components;
    let mut caldera = Node::new("project:caldera");
    for (name, value) in [("size", 0.61), ("depth", 98.0)] {
        caldera.params.insert(name.into(), value.into());
    }
    g.nodes.insert("range".into(), caldera);
    let out = g.nodes.get_mut("out").unwrap();
    out.inputs.remove("mask.snow");
    out.params.insert("heights".into(), heights.into());
    g
}

/// [`users_graph`], its relief alone: what is measured.
fn relief_alone(heights: &str) -> Graph {
    let mut g = users_graph(heights);
    g.nodes.remove("sat");
    g.nodes.get_mut("out").unwrap().inputs.retain(|name, _| name == "height");
    g
}

/// A flat map of `x` × `z` tiles.
pub(super) fn flat(x: i32, z: i32) -> crate::doc::Document {
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: x, tiles_z: z, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    crate::doc::Document::new(world, None, 1)
}

/// The places measured: along the middle of the terrain, west to east, 64
/// to its side.
const PLACES: usize = 64;

/// The mean slope between the places `from..to` (rise over run) and the
/// steepest, their heights `h` a step of `run` apart.
fn slope(h: &[f64], run: f64) -> (f64, f64) {
    let steps: Vec<f64> = h.windows(2).map(|w| (w[1] - w[0]).abs() / run).collect();
    (steps.iter().sum::<f64>() / steps.len() as f64, steps.iter().copied().fold(0.0, f64::max))
}

/// What was measured, slopes as rise over run (mean, steepest).
struct Measured {
    /// On the map, once applied.
    map: (f64, f64),
    /// Drawn by the viewer, its own exaggeration of low reliefs undone (what
    /// its Relief field says over 1×).
    viewer: (f64, f64),
    /// In the terrain itself: what the viewer drew before.
    terrain: (f64, f64),
    /// What the note beside Apply says.
    steeper: f64,
    /// The map's lowest and highest places measured.
    y: (f64, f64),
}

/// Applies `graph` to `doc` (its area `area`), and measures it there and in
/// the viewer at the same places.
fn measure(name: &str, mut doc: crate::doc::Document, graph: &Graph, area: Option<u32>) -> Measured {
    doc.world.meta.terrain_graph = Some(serde_json::to_value(graph).unwrap());
    doc.active_area = area;
    let engine = Arc::new(Engine::new(Default::default()));
    let mut p = super::TerrainPanel::with_graph(engine.clone(), Graph::default());
    p.sync(&mut doc);
    assert_eq!(p.graph.nodes["out"].params, graph.nodes["out"].params);
    let stand = p.stand();
    let mut space = super::apply::space_for(&doc, graph, area);
    let sea = space.sea_level;
    space.sea_level = graph.terrain.sea_in(sea);
    massif_terrain::compile::settle_ground(graph, &mut space, sea);
    assert_eq!((space.ground, space.scale), (p.space.ground, p.space.scale), "the panel knows where Apply lays it");
    // Away from an area's border, blended into the map.
    let places: Vec<f64> = (0..PLACES).map(|k| (k as f64 + 0.5) / PLACES as f64).filter(|u| area.is_none() || (0.15..0.85).contains(u)).collect();

    let view = viewed_in_3d(&engine, graph, super::apply::space_for(&doc, graph, area), stand, 1024);
    let row = view.n / 2;
    let own: Vec<f64> = places.iter().map(|u| view.heights[row * view.n + (u * view.n as f64) as usize] as f64).collect();
    let drawn: Vec<f64> = own.iter().map(|h| h * view.exaggeration as f64).collect();
    let run = view.size as f64 / PLACES as f64;
    let low = view.exaggeration as f64 / stand as f64;
    let (mean, most) = slope(&drawn, run);

    super::tests::apply_on(&engine, &mut doc, graph, area);
    let side = space.world_side();
    let z = space.z0 + (side / 2.0) as i32;
    let laid: Vec<f64> = places.iter().map(|u| super::tests::ground_at(&doc, space.x0 + (u * side) as i32, z) as f64).collect();
    let m = Measured {
        map: slope(&laid, side / PLACES as f64),
        viewer: (mean / low, most / low),
        terrain: slope(&own, run),
        steeper: massif_terrain::compile::steeper(space.ground, space.scale) as f64,
        y: laid.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v))),
    };
    let deg = |s: (f64, f64)| format!("{:.3} mean, {:.3} steepest ({:.0}°)", s.0, s.1, s.1.atan().to_degrees());
    println!("{name}: ×{:.3}, y {:.0}..{:.0} · map {} · viewer {} · viewer before {} · note {:.2}× · Relief {low:.2}×", space.scale, m.y.0, m.y.1, deg(m.map), deg(m.viewer), deg(m.terrain), m.steeper);
    m
}

/// The Caldera applied to `doc` in both Heights: in World range the viewer
/// draws it as steep as the map has it; in Keep proportions it draws the
/// terrain's own slopes, and the map has them times what the note says,
/// which is 1 on any map no larger than the terrain.
fn stands_as_seen(name: &str, doc: impl Fn() -> crate::doc::Document, tweak: impl Fn(&mut Graph), area: Option<u32>) -> (Measured, Measured) {
    let near = |a: f64, b: f64| (a / b - 1.0).abs() < 0.1;
    let [range, kept] = ["range", "proportions"].map(|heights| {
        let mut g = relief_alone(heights);
        tweak(&mut g);
        measure(&format!("{name}, {heights}"), doc(), &g, area)
    });
    assert!(near(range.viewer.0, range.map.0), "{name}, World range: drawn {} against {} on the map", range.viewer.0, range.map.0);
    assert!(near(range.map.0, range.terrain.0 * range.steeper), "{name}, World range: the note");
    assert!(near(kept.viewer.0, kept.terrain.0), "{name}: in Keep proportions the terrain is its own, whatever the map");
    assert!(near(kept.map.0, kept.viewer.0 * kept.steeper), "{name}, Keep proportions: {} on the map against {} drawn, {}× said", kept.map.0, kept.viewer.0, kept.steeper);
    (range, kept)
}

/// On maps smaller, as large and larger than the terrain, and at its own
/// scale, by a small graph with no simulation: the slopes the viewer draws,
/// or says, are the map's. The Caldera itself, over the maps users make, takes
/// minutes: `cargo test -p massif-app a_caldera_stands -- --ignored --nocapture`.
#[test]
fn slopes_stand_as_seen_on_any_map() {
    let near = |a: f64, b: f64| (a / b - 1.0).abs() < 0.1;
    for heights in ["range", "proportions"] {
        for (name, tiles, at_scale) in [("256 blocks", 2, false), ("512 blocks", 4, false), ("1,536 blocks", 12, false), ("its own scale", 2, true)] {
            let mut g = Graph::from_json(&format!(
                r#"{{ "terrain": {{ "size": 512, "sea": false }}, "nodes": {{
                "land": {{ "type": "noise.fbm", "params": {{ "scale": 400, "height": 120, "base": 80 }} }},
                "out": {{ "type": "output.map", "params": {{ "heights": "{heights}" }}, "inputs": {{ "height": "land" }} }} }} }}"#
            ))
            .unwrap();
            g.terrain.at_scale = at_scale;
            let m = measure(&format!("{name}, {heights}"), flat(tiles, tiles), &g, None);
            let drawn = if heights == "range" { m.viewer.0 } else { m.viewer.0 * m.steeper };
            assert!(near(drawn, m.map.0), "{name}, {heights}: {drawn} against {} on the map", m.map.0);
        }
    }
}

/// The Caldera on a map its terrain is neither shrunk nor stretched over:
/// both Heights lay it alike, so one is measured.
fn stands_as_it_is(name: &str, doc: crate::doc::Document, tweak: impl Fn(&mut Graph)) {
    let mut g = relief_alone("proportions");
    tweak(&mut g);
    let m = measure(name, doc, &g, None);
    assert!((m.steeper - 1.0).abs() < 1e-3);
    assert!((m.viewer.0 / m.map.0 - 1.0).abs() < 0.1, "{name}: drawn {} against {} on the map", m.viewer.0, m.map.0);
}

/// The user's map, 768 blocks a side: in World range the walls stand 5.3
/// times steeper than the terrain's, which the viewer did not show.
#[test]
fn a_caldera_stands_as_seen_on_768_blocks() {
    let (range, kept) = stands_as_seen("768 blocks", || flat(6, 1), |_| {}, None);
    assert!((range.steeper - 4096.0 / 768.0).abs() < 0.01 && range.map.0 > 4.5 * range.terrain.0, "the cliffs the user saw: {} against {}", range.map.0, range.terrain.0);
    assert!((kept.steeper - 1.0).abs() < 1e-3);
}

#[test]
#[ignore = "minutes of simulations"]
fn a_caldera_stands_as_seen_on_4096_blocks() {
    stands_as_it_is("4,096 blocks", flat(32, 1), |_| {});
}

/// Some 12,000 blocks (94 tiles): never stretched taller, the slopes are
/// gentler in both.
#[test]
#[ignore = "minutes of simulations"]
fn a_caldera_stands_as_seen_on_12000_blocks() {
    let (range, kept) = stands_as_seen("12,032 blocks", || flat(94, 1), |_| {}, None);
    assert!((range.steeper - 4096.0 / 12032.0).abs() < 0.01 && range.steeper == kept.steeper);
}

/// At its own scale, a block of the terrain a block of the map, on a map of
/// 768 blocks.
#[test]
#[ignore = "minutes of simulations"]
fn a_caldera_stands_as_seen_at_its_own_scale() {
    stands_as_it_is("At its scale", flat(6, 6), |g| g.terrain.at_scale = true);
}

/// In a graph area of 768 blocks on a map of 2,048.
#[test]
#[ignore = "minutes of simulations"]
fn a_caldera_stands_as_seen_in_an_area() {
    use massif_core::areas::{AreaShape, GraphArea};
    let doc = || {
        let mut doc = flat(16, 16);
        let mut area = GraphArea::new(1, "Caldera", AreaShape::Rect(massif_core::BlockRect::new(-384, -384, 384, 384)));
        (area.border, area.erode) = (16, false);
        let dim = doc.dim;
        doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area)]);
        doc
    };
    let (range, kept) = stands_as_seen("An area of 768 blocks", doc, |_| {}, Some(1));
    assert!(range.steeper > 4.0 && (kept.steeper - 1.0).abs() < 1e-3);
}

/// An example starts a new graph, which keeps proportions whatever version
/// wrote it; the same file opened as a graph saved before stays in World
/// range, applied as it was.
#[test]
fn an_example_starts_in_keep_proportions() {
    let heights = |g: &Graph| massif_terrain::compile::world_range(g);
    let mut old = 0;
    for e in super::library::quick_starts() {
        assert!(!heights(&super::library::started(e.json).unwrap()), "{}", e.id);
        old += heights(&Graph::from_json(e.json).unwrap()) as usize;
    }
    assert!(old >= 8, "their files are of before Keep proportions: {old}");
    // A package's graph, started from the same list.
    let caldera = include_str!("../../tests/data/caldera-1.1.1.terrain.json");
    assert!(!heights(&super::library::started(caldera).unwrap()) && heights(&Graph::from_json(caldera).unwrap()));
    // One that says World range keeps it.
    let said = r#"{ "version": 5, "nodes": { "out": { "type": "output.map", "params": { "heights": "range" } } } }"#;
    assert!(heights(&super::library::started(said).unwrap()));
    assert!(!heights(&super::TerrainPanel::starter()), "a new graph");
}

/// A graph saved before: where its heights stand is as it was, on any map.
#[test]
fn a_graph_of_before_stands_where_it_did() {
    let old = Graph::from_json(r#"{ "version": 5, "nodes": { "out": { "type": "output.map" } } }"#).unwrap();
    let kept = Graph::from_json(r#"{ "nodes": { "out": { "type": "output.map" } } }"#).unwrap();
    for scale in [0.1875, 1.0, 2.9375] {
        assert_eq!(massif_terrain::compile::ground_range(&old, scale, 63.0), (0.0, 1.0));
        let gain = scale.min(1.0) as f32;
        assert_eq!(massif_terrain::compile::ground_range(&kept, scale, 63.0), (63.0 * (1.0 - gain), gain));
    }
}

/// The note beside Apply, on the user's map: it says how high and how much
/// steeper the terrain will stand, and one click keeps the proportions, in
/// one step to undo; it then says that the slopes are kept.
#[test]
fn the_viewer_says_how_the_terrain_will_stand() {
    use egui_kittest::kittest::Queryable;
    let Some(gpu) = massif_terrain::gpu::Gpu::headless() else { return };
    let graph = Graph::from_json(r#"{ "nodes": {
        "m": { "type": "mountain.single", "params": { "height": 200, "base": 0 } },
        "out": { "type": "output.map", "params": { "heights": "range" }, "inputs": { "height": "m.height" } } },
      "ui": { "m": { "pos": [0, 40] }, "out": { "pos": [300, 40] } } }"#)
    .unwrap();
    let mut doc = flat(6, 6);
    doc.world.meta.terrain_graph = Some(serde_json::to_value(&graph).unwrap());
    let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::with_gpu(gpu, Default::default())), Graph::default());
    panel.sync(&mut doc);
    assert!((panel.stand() - 4096.0 / 768.0).abs() < 1e-3);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            p.ui(ui);
        },
        panel,
    );
    // The finest picture there: the coarse one that comes first misses the
    // summit, a block lower.
    let made = |h: &mut egui_kittest::Harness<super::TerrainPanel>| {
        let t0 = std::time::Instant::now();
        while h.state().on_map(true).is_none() || !h.state().previews_idle() {
            assert!(t0.elapsed().as_secs() < 120, "the previews never came");
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(3);
    };
    made(&mut h);
    let (range, kept) = (h.state().on_map(true).unwrap(), h.state().on_map(false).unwrap());
    println!("World range: {} · Keep proportions: {}", range.text(), kept.text());
    assert!(range.text().contains("5.3× steeper") && kept.text().ends_with("slopes kept"));
    assert!(kept.high < range.high && kept.high - 62 < (range.high - 62) / 4, "{kept:?} {range:?}");
    h.get_by_label(&format!("On this map · {}", range.text()));
    h.get_by_label("Keep proportions").click();
    h.run_steps(3);
    made(&mut h);
    // (Without the app, the panel keeps the map's square it was given.)
    assert!(!massif_terrain::compile::world_range(&h.state().graph) && h.state().stand() == 1.0);
    h.get_by_label(&format!("On this map · {}", kept.text()));
    h.get_by_label("World range");
    h.state_mut().undo();
    assert!(massif_terrain::compile::world_range(&h.state().graph), "one step to undo");
}
