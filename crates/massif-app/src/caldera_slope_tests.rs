//! The user's Caldera in the 3D View beside the Generator Viewer.

use super::tests::harness_with;
use super::*;
use crate::layout::{Dir, EditorKind, Node};

/// The Alpine range sample's graph, its range replaced by a Caldera (Size
/// 0.61, Depth 0.24), applied to a map of 768 blocks: the World's 3D View
/// beside the Generator Viewer, both seen from the same side, as the sample
/// laid it (World range) and in Keep proportions. MASSIF_SNAPSHOT_DIR keeps
/// both, and each view alone, wide; nothing is drawn without it.
#[test]
fn a_caldera_on_the_map_and_in_the_viewer() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(vec2(1600.0, 900.0));
    h.run_steps(3);
    for heights in ["range", "proportions"] {
        let mut g = massif_terrain::model::Graph::from_json(
            r#"{ "nodes": {
                "range": { "type": "massif:alpine-range" },
                "sat": { "type": "color.satmap", "params": { "palette": "alpine" }, "inputs": { "height": "range.height", "flow": "range.flow", "wear": "range.wear", "deposition": "range.deposition", "scree": "range.scree" } },
                "out": { "type": "output.map", "inputs": { "height": "range.height", "albedo": "sat", "mask.flow": "range.flow" } } } }"#,
        )
        .unwrap();
        massif_terrain::update::all(&mut g);
        g.components = massif_terrain::model::Graph::from_json(include_str!("../tests/data/caldera-1.1.1.terrain.json")).unwrap().components;
        let mut caldera = massif_terrain::model::Node::new("project:caldera");
        caldera.params.insert("size".into(), 0.61.into());
        caldera.params.insert("depth".into(), 98.into());
        g.nodes.insert("range".into(), caldera);
        let out = g.nodes.get_mut("out").unwrap();
        out.params.insert("heights".into(), heights.into());
        {
            let app = h.state_mut();
            let world = generate(&GenParams { tiles_x: 6, tiles_z: 6, landform: massif_core::generate::Landform::Flat, ..GenParams::default() });
            app.doc = Document::new(world, None, 51);
            app.map_cache.invalidate_all();
            app.view3d.invalidate_all();
            app.start_terrain(massif_core::graph::Template::Alpine);
            app.doc.world.meta.terrain_graph = serde_json::to_value(&g).ok();
            app.layout.current_mut().root = Node::Split { dir: Dir::Row, ratio: 0.5, a: Box::new(Node::Area { id: 901, editor: EditorKind::View3d }), b: Box::new(Node::Area { id: 902, editor: EditorKind::GenViewer }) };
        }
        let started = std::time::Instant::now();
        h.run_steps(2);
        while h.state().applying_terrain() {
            assert!(started.elapsed().as_secs() < 1200, "Apply never finished");
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let look = |app: &mut MassifApp| {
            app.view3d.place(crate::view3d::Camera { target: [0.0, 80.0, 0.0], yaw: 0.65, pitch: 0.42, distance: 760.0 });
            let p = app.terrain_panel.as_mut().unwrap();
            p.look.three_d = true;
            p.look.resolution = 1024;
            p.view3d.render.clouds = false;
            p.viewed = None;
            p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.65, pitch: 0.42, distance: 1.0, target: [0.0, 0.0, 0.0] };
        };
        look(h.state_mut());
        let started = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            let app = h.state();
            let p = app.terrain_panel.as_ref().unwrap();
            if p.viewer3d.as_ref().is_some_and(|v| v.sharp) && p.previews_idle() && app.view3d.pending() == 0 && started.elapsed().as_secs() > 3 {
                break;
            }
            assert!(started.elapsed().as_secs() < 900, "the views never finished");
        }
        look(h.state_mut());
        h.run_steps(20);
        h.render().unwrap().save(dir.join(format!("caldera-768-{heights}.png"))).unwrap();
        for (id, editor, name) in [(901, EditorKind::View3d, "map"), (902, EditorKind::GenViewer, "viewer")] {
            h.state_mut().layout.current_mut().root = Node::Area { id, editor };
            h.run_steps(3);
            look(h.state_mut());
            let started = std::time::Instant::now();
            loop {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(20));
                let app = h.state();
                let ready = if id == 901 { app.view3d.pending() == 0 } else { app.terrain_panel.as_ref().is_some_and(|p| p.viewer3d.as_ref().is_some_and(|v| v.sharp) && p.previews_idle()) };
                if ready && started.elapsed().as_secs() > 3 {
                    break;
                }
                assert!(started.elapsed().as_secs() < 900, "{name} never finished");
            }
            look(h.state_mut());
            h.run_steps(20);
            h.render().unwrap().save(dir.join(format!("caldera-768-{heights}-{name}.png"))).unwrap();
        }
    }
}
