//! Meshes shaped by hand: a relief made a sheet, grabbed up into a peak and
//! pulled sideways over the void, brought back as ground and a level of
//! rock; the same graph always gives the same result, saved and loaded too,
//! and the strokes play again when what comes before them changes.

use massif_terrain::compile::{Severity, compile};
use massif_terrain::engine::{Engine, never};
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};

/// A grab up at the middle (60 high, 40 blocks round), then the peak's
/// top pulled 50 blocks west.
const STROKES: &str = r#"[
    { "x": 0.5, "z": 0.5, "tool": 0, "radius": 40, "dx": 0, "dy": 60, "dz": 0, "strength": 0 },
    { "x": 0.5, "z": 0.5, "tool": 0, "radius": 24, "dx": -50, "dy": 0, "dz": 0, "strength": 0 },
    { "x": 0.3, "z": 0.3, "tool": 1, "radius": 30, "dx": 0, "dy": 0, "dz": 0, "strength": 0.5 }
]"#;

fn graph(height: f64) -> Graph {
    let text = format!(
        r#"{{ "nodes": {{
        "land": {{ "type": "noise.fbm", "params": {{ "scale": 300, "height": {height}, "base": 70 }} }},
        "sheet": {{ "type": "mesh.from_height", "inputs": {{ "height": "land" }} }},
        "shaped": {{ "type": "mesh.sculpt", "inputs": {{ "mesh": "sheet" }}, "params": {{ "strokes": {STROKES} }} }},
        "back": {{ "type": "mesh.to_height", "inputs": {{ "mesh": "shaped", "detail": "land" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "back.height", "level.1.top": "back.top", "level.1.bottom": "back.bottom" }} }}
    }} }}"#
    );
    Graph::from_json(&text).unwrap()
}

/// The ground, level top and level bottom over the whole terrain, 256
/// samples a side.
fn made(g: &Graph) -> [Vec<f32>; 3] {
    let (c, d) = compile(g, Space::new(512), 512);
    assert!(d.iter().all(|d| d.severity != Severity::Error), "{d:#?}");
    let e = Engine::new(Default::default());
    let lod = c.space.lod_for(256);
    let rect = Rect::new(0, 0, 256, 256);
    ["height", "level.1.top", "level.1.bottom"].map(|o| e.region(&c, c.output(o).unwrap(), lod, rect, &never).unwrap().data)
}

#[test]
fn a_grab_pulled_sideways_holds_rock_over_the_void() {
    let [ground, top, bottom] = made(&graph(20.0));
    let over: Vec<usize> = (0..ground.len()).filter(|&k| top[k] - bottom[k] > 1.0 && bottom[k] > ground[k] + 1.0).collect();
    assert!(over.len() > 20, "{} columns with rock over the void", over.len());
    // West of the middle, where the peak was pulled.
    assert!(over.iter().all(|&k| (k % 256) < 140), "the overhang leans west");
    let peak = ground.iter().chain(&top).copied().fold(f32::MIN, f32::max);
    assert!(peak > 120.0, "the grab raised a peak: {peak}");
}

#[test]
fn the_same_graph_gives_the_same_result() {
    let g = graph(20.0);
    assert_eq!(made(&g), made(&g));
}

#[test]
fn strokes_survive_saving_and_loading() {
    let g = graph(20.0);
    let again = Graph::from_json(&g.to_json()).unwrap();
    assert_eq!(again, g);
    assert_eq!(made(&again), made(&g));
}

#[test]
fn strokes_play_again_over_a_changed_relief() {
    let [g1, ..] = made(&graph(20.0));
    let [g2, t2, b2] = made(&graph(35.0));
    assert_ne!(g1, g2, "the relief changed");
    // The grab still lifts the middle and the pull still overhangs.
    assert!(g2[128 * 256 + 128] > 110.0 || t2[128 * 256 + 128] > 110.0);
    assert!((0..g2.len()).any(|k| t2[k] - b2[k] > 1.0));
}

/// MASSIF_MESH_DUMP=<graph.json>: the ground, level top and bottom along
/// the row through the terrain's middle, for looking at an overhang's
/// profile.
#[test]
fn dump_a_row() {
    let Ok(path) = std::env::var("MASSIF_MESH_DUMP") else { return };
    let g = Graph::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let (c, _) = compile(&g, Space::new(g.terrain.size), 1024);
    let e = Engine::new(Default::default());
    let lod = c.space.lod_for(1024);
    let row: i32 = std::env::var("MASSIF_MESH_ROW").ok().and_then(|v| v.parse().ok()).unwrap_or(512);
    let rect = Rect::new(380, row, 160, 1);
    let [ground, top, bottom] = ["height", "level.1.top", "level.1.bottom"].map(|o| e.region(&c, c.output(o).unwrap(), lod, rect, &never).unwrap().data);
    for i in 0..160 {
        println!("{:4} {:7.1} {:7.1} {:7.1}", 380 + i, ground[i], top[i], bottom[i]);
    }
}
