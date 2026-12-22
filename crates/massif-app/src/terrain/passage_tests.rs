//! From the graph to the map: what the viewer holds of a terrain against
//! what Apply lays, column by column, for every kind of output, over maps
//! of several sizes, in a graph area and at its own scale. MASSIF_AUDIT
//! runs it over what Massif ships (`starts`, `shapes`, `caldera`), a row of
//! numbers each, as laid now and as Massif 1.5 did.
//!
//! The ordinary run keeps small terrains and the cases that were wrong; the
//! sweep over every placement takes minutes:
//! `cargo test -p massif-app the_viewer_holds -- --ignored --nocapture`.

use super::eval::viewed_in_3d;
use super::steepness_tests::flat;
use massif_core::{TILE_SIZE, TilePos};
use massif_terrain::engine::Engine;
use massif_terrain::model::Graph;
use massif_terrain::space::{Space, WET};
use std::sync::Arc;

/// Hills cut by shallow rivers, painted by a SatMap, a climate over them and
/// a forest that keeps off slopes over 38°: a little of each output.
fn probe(heights: &str) -> Graph {
    probe_of(heights, 2048)
}

/// [`probe`] on a terrain of `size` blocks: 1,024 makes it four times
/// quicker, for the ordinary run of the tests.
fn probe_of(heights: &str, size: u32) -> Graph {
    Graph::from_json(&format!(
        r#"{{ "terrain": {{ "size": {size}, "seed": 12, "sea": false }}, "nodes": {{
        "hills": {{ "type": "noise.fbm", "params": {{ "scale": 700, "height": 150, "base": 70 }} }},
        "rivers": {{ "type": "water.rivers", "params": {{ "threshold": 0.45, "width": 24, "depth": 4 }}, "inputs": {{ "height": "hills" }} }},
        "sat": {{ "type": "color.satmap", "params": {{ "palette": "alpine" }}, "inputs": {{ "height": "rivers.height" }} }},
        "warm": {{ "type": "climate.temperature", "inputs": {{ "height": "rivers.height" }} }},
        "wet": {{ "type": "climate.humidity", "inputs": {{ "height": "rivers.height" }} }},
        "trees": {{ "type": "points.forest", "params": {{ "spacing": 6, "grows_on": "any", "undergrowth": 0, "bushes": 0 }}, "inputs": {{ "height": "rivers.height" }} }},
        "out": {{ "type": "output.map", "params": {{ "heights": "{heights}" }}, "inputs": {{ "height": "rivers.height", "water": "rivers.water", "albedo": "sat", "temperature": "warm", "humidity": "wet", "forest": "trees" }} }} }} }}"#
    ))
    .unwrap()
}

/// What Apply laid against what the viewer holds, over the map's middle.
#[derive(Debug)]
struct Passage {
    /// The map's height less the viewer's laid on the map: mean and 95 % of
    /// the columns, in blocks.
    off: (f64, f64),
    /// The place, in blocks east and south, that fits the viewer's best.
    shift: (i32, i32),
    /// Slopes on the map over those the viewer draws, over 1/64 of the side.
    slope: f64,
    /// Lowest and highest: the viewer's, laid on the map; the map's.
    y: [f64; 4],
    /// Share of the columns under water: the viewer's, the map's.
    wet: (f64, f64),
    /// Their level, the map's less the viewer's, where both have water.
    level: f64,
    /// Share of the columns whose terrain is the graph's there.
    terrain: Option<f64>,
    /// Trees per 10,000 blocks of the map whose slope the Forest allows, and
    /// the share of the ground that is.
    trees: Option<(f64, f64)>,
}

fn passage(name: &str, doc: crate::doc::Document, graph: &Graph, area: Option<u32>) -> Passage {
    passage_at(name, doc, graph, area, 1024)
}

/// [`passage`], the viewer at a Resolution of `res` samples a side (1K
/// unless chosen; Apply's simulations are at 4,096 at most).
fn passage_at(name: &str, mut doc: crate::doc::Document, graph: &Graph, area: Option<u32>, res: u32) -> Passage {
    doc.world.meta.terrain_graph = Some(serde_json::to_value(graph).unwrap());
    doc.active_area = area;
    let engine = Arc::new(Engine::new(Default::default()));
    let placed = super::apply::space_for(&doc, graph, area);
    let (c, _) = massif_terrain::compile::compile_in(graph, placed, 4096, Arc::new(massif_terrain::kernel::NoEnv));
    let space: Space = c.space;
    let stand = if massif_terrain::compile::world_range(graph) { space.steeper() } else { 1.0 };
    let view = viewed_in_3d(&engine, graph, placed, stand, res);
    super::tests::apply_on(&engine, &mut doc, graph, area);

    // The columns compared: the middle of the terrain, 128 blocks deep, away
    // from an area's border.
    let side = space.world_side();
    let step = view.size as f64 / view.n as f64;
    let margin = if area.is_some() { side * 0.15 } else { 4.0 };
    let (x0, x1) = ((space.x0 as f64 + margin) as i32, (space.x0 as f64 + side - margin) as i32);
    let mid = space.z0 + (side / 2.0) as i32;
    let top = mid.div_euclid(TILE_SIZE) * TILE_SIZE;
    let cells: Vec<(i32, i32)> = (top + 4..top + TILE_SIZE - 4).step_by(3).flat_map(|z| (x0..x1).step_by(3).map(move |x| (x, z))).filter(|&(x, z)| doc.dimension().ground().contains(TilePos::containing(x, z))).collect();
    let at = |plane: &[f32], x: f64, z: f64| -> f64 {
        let (u, v) = space.terrain(x + 0.5, z + 0.5);
        let (u, v) = ((u / step).clamp(0.0, view.n as f64 - 1.001), (v / step).clamp(0.0, view.n as f64 - 1.001));
        let (i, k, fu, fv) = (u as usize, v as usize, u.fract(), v.fract());
        let p = |i: usize, k: usize| plane[k * view.n + i] as f64;
        (p(i, k) * (1.0 - fu) + p(i + 1, k) * fu) * (1.0 - fv) + (p(i, k + 1) * (1.0 - fu) + p(i + 1, k + 1) * fu) * fv
    };
    let near = |plane: &[f32], x: i32, z: i32| -> f32 {
        let (u, v) = space.terrain(x as f64 + 0.5, z as f64 + 0.5);
        plane[((v / step).round() as usize).min(view.n - 1) * view.n + ((u / step).round() as usize).min(view.n - 1)]
    };
    let laid = |x: i32, z: i32| super::tests::ground_at(&doc, x, z) as f64;
    // Dry columns: a river's bed may be dug to hold its water.
    let dry: Vec<(i32, i32)> = cells.iter().copied().filter(|&(x, z)| view.water.is_empty() || near(&view.water, x, z) <= near(&view.heights, x, z)).collect();
    let seen = |x: f64, z: f64| (space.world_y(at(&view.heights, x, z) as f32) as f64).clamp(doc.dimension().min_y as f64, doc.dimension().max_y as f64 - 1.0);
    let mut off: Vec<f64> = dry.iter().map(|&(x, z)| (laid(x, z) - seen(x as f64, z as f64)).abs()).collect();
    off.sort_by(f64::total_cmp);
    let mut shift = ((0, 0), f64::MAX);
    for dz in -3..=3 {
        for dx in -3..=3 {
            let e = dry.iter().step_by(7).map(|&(x, z)| (laid(x, z) - seen((x + dx) as f64, (z + dz) as f64)).abs()).sum::<f64>();
            if e < shift.1 - 1e-6 {
                shift = ((dx, dz), e);
            }
        }
    }
    // Slopes along the middle, over dry ground at both ends.
    let is_dry = |x: i32| massif_core::ops::water_at(doc.dimension(), x, mid).is_none() && (view.water.is_empty() || near(&view.water, x, mid) <= near(&view.heights, x, mid));
    let reach = (side / 64.0).max(2.0) as i32;
    let along: Vec<i32> = (x0..x1 - reach).step_by(reach as usize).filter(|&x| is_dry(x) && is_dry(x + reach)).collect();
    let map: f64 = along.iter().map(|&x| (laid(x + reach, mid) - laid(x, mid)).abs()).sum::<f64>() / reach as f64;
    let drawn: f64 = along.iter().map(|&x| (at(&view.heights, (x + reach) as f64, mid as f64) - at(&view.heights, x as f64, mid as f64)).abs()).sum::<f64>() * stand as f64 / (reach as f64 / space.scale);
    // Water, the sea's and the graph's.
    let sea = space.sea_level;
    let level = |x: i32, z: i32| -> Option<f64> {
        let ground = near(&view.heights, x, z);
        let own = if view.water.is_empty() { f32::MIN } else { near(&view.water, x, z) };
        let l = if own > ground + WET { own } else if space.has_sea() { sea } else { f32::MIN };
        (l > ground + WET).then(|| space.world_y(l) as f64)
    };
    let (mut held, mut had, mut both, mut apart) = (0usize, 0usize, 0usize, 0.0f64);
    for &(x, z) in &cells {
        let (a, b) = (level(x, z), massif_core::ops::water_at(doc.dimension(), x, z));
        held += a.is_some() as usize;
        had += b.is_some() as usize;
        if let (Some(a), Some(b)) = (a, b) {
            both += 1;
            apart += b as f64 - a;
        }
    }
    let n = cells.len() as f64;
    // Terrains, where the graph names them. A SatMap's are the game's
    // blocks, given their numbers as Apply lays them: compared by the one
    // each most often becomes.
    let terrain = massif_terrain::world::terrain_source(&c).map(|(src, _)| {
        let lod = space.apply_lod().max(0);
        let g = engine.whole(&c, src, lod, &|| false).unwrap();
        let s = Space::spacing(lod);
        let mut seen: std::collections::HashMap<u16, std::collections::HashMap<u16, usize>> = Default::default();
        for &(x, z) in &cells {
            let (u, v) = space.terrain(x as f64 + 0.5, z as f64 + 0.5);
            let laid = doc.dimension().ground().view(TilePos::containing(x, z)).unwrap().terrain.get(massif_core::coords::local_index(x, z));
            // The nearest sample; of two as near, the first, as Apply.
            let nearest = |a: f64, n: u32| ((a / s - 1e-3).round() as i32).min(n as i32 - 1);
            let (i, k) = (nearest(u, g.rect.w), nearest(v, g.rect.h));
            *seen.entry(g.at(i, k) as u16).or_default().entry(laid).or_default() += 1;
        }
        let share = seen.values().map(|m| m.values().max().copied().unwrap_or(0)).sum::<usize>() as f64 / n;
        if share < 0.9 {
            println!("{name}: each terrain of the graph, and those laid there: {seen:?}");
        }
        share
    });
    // The Forest's trees on ground no steeper than its 38° on the map.
    let trees = c.output("forest").map(|_| {
        let gentle = |x: i32, z: i32| {
            let r = (2.0 * space.scale).max(2.0) as i32;
            let (dx, dz) = ((laid(x + r, z) - laid(x - r, z)) / (2 * r) as f64, (laid(x, z + r) - laid(x, z - r)) / (2 * r) as f64);
            (dx * dx + dz * dz).sqrt() <= 38f64.to_radians().tan()
        };
        let inner = |x: i32, z: i32| x >= x0 + 8 && x < x1 - 8 && z >= top + 8 && z < top + TILE_SIZE - 8;
        let (all, ok) = cells.iter().filter(|c| inner(c.0, c.1)).fold((0usize, 0usize), |a, &(x, z)| (a.0 + 1, a.1 + (gentle(x, z) && massif_core::ops::water_at(doc.dimension(), x, z).is_none()) as usize));
        let stood = doc.dimension().forest.trees().filter(|t| inner(t.x, t.z)).count();
        (stood as f64 / (ok.max(1) as f64 * 9.0) * 1e4, ok as f64 / all.max(1) as f64)
    });
    let span = |f: &dyn Fn(i32, i32) -> f64| dry.iter().map(|&(x, z)| f(x, z)).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
    let (a, b) = (span(&|x, z| seen(x as f64, z as f64)), span(&laid));
    let p = Passage {
        off: (off.iter().sum::<f64>() / off.len().max(1) as f64, off.get(off.len() * 95 / 100).copied().unwrap_or(0.0)),
        shift: shift.0,
        slope: map / drawn.max(1e-9),
        y: [a.0, a.1, b.0, b.1],
        wet: (held as f64 / n, had as f64 / n),
        level: apart / both.max(1) as f64,
        terrain,
        trees,
    };
    println!(
        "| {name} | {} | ×{:.3} | {:.2} / {:.2} | {},{} | {:.2} | {:.0}..{:.0} / {:.0}..{:.0} | {:.1} % / {:.1} % | {:+.2} | {} | {} |",
        if graph.laid_as_before() { "1.5" } else { "now" },
        space.scale,
        p.off.0,
        p.off.1,
        p.shift.0,
        p.shift.1,
        p.slope,
        p.y[0],
        p.y[1],
        p.y[2],
        p.y[3],
        p.wet.0 * 100.0,
        p.wet.1 * 100.0,
        p.level,
        p.terrain.map_or("-".into(), |t| format!("{:.1} %", t * 100.0)),
        p.trees.map_or("-".into(), |t| format!("{:.1} on {:.0} %", t.0, t.1 * 100.0)),
    );
    p
}

/// A graph area of 768 blocks in the middle of a map of 2,048.
fn with_area() -> crate::doc::Document {
    use massif_core::areas::{AreaShape, GraphArea};
    let mut doc = flat(16, 16);
    let mut area = GraphArea::new(1, "Area", AreaShape::Rect(massif_core::BlockRect::new(-384, -384, 384, 384)));
    (area.border, area.erode) = (16, false);
    let dim = doc.dim;
    doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area)]);
    doc
}

/// Holds for every output but the slopes, said by the note beside Apply.
fn agrees(name: &str, p: &Passage) {
    assert!(p.off.0 < 1.0, "{name}: heights {p:?}");
    assert_eq!(p.shift, (0, 0), "{name}: {p:?}");
    assert!((p.slope - 1.0).abs() < 0.12, "{name}: slopes {p:?}");
    assert!(p.level.abs() < 0.6, "{name}: water {p:?}");
    assert!(p.wet.1 > p.wet.0 * 0.75 && p.wet.1 < p.wet.0 * 1.4 + 0.01, "{name}: water {p:?}");
    assert!(p.terrain.is_none_or(|t| t > 0.9), "{name}: terrains {p:?}");
}

/// Trees on gentle ground: as thick as at the terrain's own scale (152 per
/// 10,000 blocks), within a quarter.
fn as_wooded(name: &str, p: &Passage) {
    let trees = p.trees.unwrap().0;
    assert!((120.0..190.0).contains(&trees), "{name}: {trees} trees against 152");
}

/// Every output of the probe passes to the map as the viewer holds it, a
/// block a block.
#[test]
#[ignore = "minutes of simulations"]
fn the_viewer_holds_what_apply_lays_at_its_own_scale() {
    let mut own = probe("proportions");
    own.terrain.at_scale = true;
    let p = passage_at("probe, own scale", flat(6, 6), &own, None, 2048);
    agrees("own scale", &p);
    as_wooded("own scale", &p);
}

/// And to a map smaller than the terrain, its rivers keeping their water.
#[test]
#[ignore = "minutes of simulations"]
fn the_viewer_holds_what_apply_lays_in_keep_proportions() {
    for (name, doc, area) in [("768 blocks", flat(6, 6), None), ("an area of 768", with_area(), Some(1))] {
        let name = format!("probe, proportions, {name}");
        let p = passage_at(&name, doc, &probe("proportions"), area, 2048);
        agrees(&name, &p);
        as_wooded(&name, &p);
    }
}

#[test]
#[ignore = "minutes of simulations"]
fn the_viewer_holds_what_apply_lays_in_world_range() {
    let p = passage_at("probe, range, 768 blocks", flat(6, 6), &probe("range"), None, 2048);
    agrees("range", &p);
    as_wooded("range", &p);
}

/// A village of the graph stands on the ground Apply lays, on a map smaller
/// than the terrain, in both Heights: each piece's lowest block near the
/// ground around it.
#[test]
fn villages_of_the_graph_stand_on_the_ground_laid() {
    let pack = super::tests::test_pack("passage");
    for heights in ["proportions", "range"] {
        let g = Graph::from_json(&format!(
            r#"{{ "terrain": {{ "size": 2048, "sea": false }}, "nodes": {{
            "land": {{ "type": "noise.fbm", "params": {{ "scale": 1600, "height": 60, "base": 90 }} }},
            "village": {{ "type": "massif:village-generator", "inputs": {{ "height": "land" }}, "params": {{ "pack": {pack}, "houses": 18 }} }},
            "out": {{ "type": "output.map", "params": {{ "heights": "{heights}" }}, "inputs": {{ "height": "village.height", "structures": "village.structures", "roads": "village.roads" }} }} }} }}"#,
            pack = serde_json::to_string(&pack.to_string_lossy()).unwrap()
        ))
        .unwrap();
        let mut doc = flat(6, 6);
        let done = super::tests::apply_on(&Arc::new(Engine::new(Default::default())), &mut doc, &g, None);
        assert_eq!(done.villages, 1, "{heights}: {:?}", done.notes);
        let mut off: Vec<i32> = Vec::new();
        for p in doc.dimension().structures.iter().filter(|s| !s.source.is_user()).flat_map(|s| s.pieces.iter()) {
            let around = [(p.min[0] - 1, p.min[2] - 1), (p.max[0] + 1, p.min[2] - 1), (p.min[0] - 1, p.max[2] + 1), (p.max[0] + 1, p.max[2] + 1)];
            let mut ground = around.map(|(x, z)| super::tests::ground_at(&doc, x, z).floor() as i32);
            ground.sort_unstable();
            off.push(p.min[1] - ground[1]);
        }
        off.sort_unstable();
        println!("village, {heights}, 768 blocks: {} pieces, lowest block over the ground {off:?}", off.len());
        assert!(off.len() > 5, "{heights}: {off:?}");
        assert!(off.iter().filter(|o| o.abs() <= 4).count() * 10 >= off.len() * 9, "{heights}: {off:?}");
    }
    let _ = std::fs::remove_dir_all(pack.parent().unwrap());
}

/// The tiles Live makes for the map are the heights Apply lays there.
#[test]
fn live_makes_the_heights_apply_lays() {
    use massif_terrain::live::{Live, Mode, Settings};
    let heights = "proportions";
    let g = probe_of(heights, 1024);
    let mut doc = flat(3, 3);
    let placed = super::apply::space_for(&doc, &g, None);
    let engine = Arc::new(Engine::new(Default::default()));
    let live = Live::new(engine.clone(), Settings { mode: Mode::Visible, ..Default::default() });
    crate::terrain_live::LiveOverlay::follow(&live, &placed, [-192.0, -192.0, 192.0, 192.0], 1.0, 1.0);
    live.set_graph(&g, placed, Arc::new(massif_terrain::kernel::NoEnv), 1);
    assert!(live.wait_idle(std::time::Duration::from_secs(300)));
    let space = live.compiled().unwrap().space;
    super::tests::apply_on(&engine, &mut doc, &g, None);
    let mut off: Vec<f64> = Vec::new();
    for r in live.tiles_ready().iter().filter(|r| r.exact && r.phase == massif_terrain::live::Phase::Visible) {
        let step = 2f64.powi(r.key.lod as i32) * space.scale;
        let side = massif_terrain::space::TILE as usize;
        for (i, h) in r.tile.values().unwrap().iter().enumerate().step_by(37) {
            let (u, v) = ((r.key.x as f64 * side as f64 + (i % side) as f64) * step, (r.key.z as f64 * side as f64 + (i / side) as f64) * step);
            if u > 4.0 && v > 4.0 && u < 380.0 && v < 380.0 {
                let (x, z) = ((space.x0 as f64 + u).floor() as i32, (space.z0 as f64 + v).floor() as i32);
                if massif_core::ops::water_at(doc.dimension(), x, z).is_none() {
                    off.push((super::tests::ground_at(&doc, x, z) as f64 - space.world_y(*h) as f64).abs());
                }
            }
        }
    }
    off.sort_by(f64::total_cmp);
    assert!(off.len() > 1000, "{} heights", off.len());
    let (mean, most) = (off.iter().sum::<f64>() / off.len() as f64, off[off.len() * 95 / 100]);
    println!("Live, {heights}, 384 blocks: {mean:.2} / {most:.2} off over {} columns", off.len());
    assert!(mean < 1.0, "{heights}: {mean} / {most}");
}

/// The biomes read the sea where it stands in the world, as the heights
/// beside it, whatever the range the heights are laid in.
#[test]
fn biomes_read_the_sea_in_the_world() {
    let mut g = probe_of("range", 1024);
    g.terrain.sea = true;
    g.set("out", "y_min", 0);
    g.set("out", "y_max", 160);
    let doc = flat(3, 3);
    let placed = super::apply::space_for(&doc, &g, None);
    let (c, _) = massif_terrain::compile::compile_in(&g, placed, 1024, Arc::new(massif_terrain::kernel::NoEnv));
    assert!((c.space.ground.1 - 1.0).abs() > 0.1, "{:?}", c.space.ground);
    let (_, out) = massif_terrain::world::outputs(&Engine::new(Default::default()), &c, c.space.apply_lod(), &|| false).unwrap();
    let sea = out.biomes.expect("a climate").sea;
    assert!((sea - doc.world.meta.sea_level as f32).abs() < 0.51, "{sea} against {}", doc.world.meta.sea_level);
}

/// The panel gives the viewer, the thumbnails and Live a space it settled
/// for the graph: compiled again it stays what Apply compiles, the sea off,
/// at a level of its own or the world's, in both Heights.
#[test]
fn the_panels_space_is_the_one_apply_compiles() {
    let doc = flat(6, 6);
    for heights in ["proportions", "range"] {
        for (sea, level) in [(false, None), (true, None), (true, Some(40.0))] {
            let mut g = probe(heights);
            (g.terrain.sea, g.terrain.sea_level) = (sea, level);
            if heights == "range" {
                g.set("out", "y_min", 20);
                g.set("out", "y_max", 200);
            }
            let compiled = |s: Space| massif_terrain::compile::compile_in(&g, s, 1024, Arc::new(massif_terrain::kernel::NoEnv)).0.space;
            let apply = compiled(super::apply::space_for(&doc, &g, None));
            let mut panel = super::apply::space_for(&doc, &g, None);
            let world = panel.sea_level;
            panel.sea_level = g.terrain.sea_in(world);
            massif_terrain::compile::settle_ground(&g, &mut panel, world);
            assert_eq!(compiled(panel), apply, "{heights}, sea {sea} {level:?}");
            assert_eq!(compiled(compiled(panel)), apply, "{heights}, sea {sea} {level:?}, once more");
            if heights == "proportions" {
                assert!((apply.world_y(world) - world).abs() < 0.01, "shrunk about the world's sea: {}", apply.world_y(world));
            }
        }
    }
}

/// A graph saved with 1.5 is laid as 1.5 laid it, its heights not chosen
/// again: its rivers and its trees, whatever was wrong with them.
#[test]
fn a_graph_of_1_5_is_laid_as_it_was() {
    let mut old = serde_json::to_value(probe_of("proportions", 1024)).unwrap();
    old["version"] = 6.into();
    let old = Graph::from_json(&old.to_string()).unwrap();
    assert!(old.version == 6 && Graph::from_json(&old.to_json()).unwrap().laid_as_before(), "kept as it is, for 1.5 to read too");
    let before = passage("probe of 1.5, 384 blocks", flat(3, 3), &old, None);
    let mut chosen = old.clone();
    massif_terrain::format::apply(&mut chosen, &massif_terrain::format::Op::Set { node: "out".into(), param: "heights".into(), value: "proportions".into() }).unwrap();
    assert!(!chosen.laid_as_before());
    let now = passage("probe, chosen again, 384 blocks", flat(3, 3), &chosen, None);
    agrees("chosen again", &now);
    assert!(before.wet.1 < now.wet.1 * 0.7 && before.trees.unwrap().0 < now.trees.unwrap().0 * 0.9, "{before:?} {now:?}");
    // Its Forest keeps growing on soil only, as a new one of 1.5.
    let forest = Graph::from_json(r#"{ "version": 6, "nodes": { "f": { "type": "points.forest" } } }"#).unwrap();
    assert!(!forest.nodes["f"].params.contains_key("grows_on"));
}

/// What Massif ships, over every map: MASSIF_AUDIT says which.
#[test]
fn the_passage_of_what_massif_ships() {
    let Ok(asked) = std::env::var("MASSIF_AUDIT") else { return };
    println!("| graph | laid | scale | height off, mean / 95 % | shift | slope map / viewer | Y viewer / map | water viewer / map | level | terrain | trees per 10,000 on gentle ground |");
    for what in asked.split(',') {
        audit(what);
    }
}

fn audit(what: &str) {
    let mut graphs: Vec<(String, Graph)> = Vec::new();
    // The shapes at a terrain of 1,024 over maps as much smaller: the same
    // passage, sixteen times quicker.
    let small = what == "shapes";
    match what {
        "shapes" => {
            for kind in ["massif:alpine-range", "massif:eroded-massif", "massif:canyon-lands", "massif:mountain", "mountain.single", "mountain.volcano", "mountain.range", "mountain.peaks", "mountain.rounded", "mountain.alpine", "mountain.full_range", "plateau.mesa", "coast.island", "coast.archipelago", "coast.coastline", "land.dunes", "land.karst", "crater.field", "valley.canyon", "valley.glacial"] {
                match Graph::from_json(&format!(r#"{{ "terrain": {{ "size": 1024, "sea": false }}, "nodes": {{ "s": {{ "type": "{kind}" }}, "out": {{ "type": "output.map", "inputs": {{ "height": "s" }} }} }} }}"#)) {
                    Ok(mut g) => {
                        massif_terrain::update::all(&mut g);
                        graphs.push((kind.to_owned(), g));
                    }
                    Err(e) => println!("{kind}: {e}"),
                }
            }
        }
        "samples" | "small" => {
            // The home screen's, as a map of each size starts from them.
            for tiles in if what == "small" { vec![6] } else { vec![6, 32, 94] } {
                for t in crate::home::SAMPLES {
                    // The converted ones are the map's own size: over 4,096
                    // blocks a side they pass the test machine's memory.
                    if tiles > 32 && t != massif_core::graph::Template::Alpine {
                        continue;
                    }
                    let mut doc = flat(tiles, 1);
                    crate::app::sample_terrain(&mut doc.world, t);
                    let (g, _) = massif_terrain::world::graph_of(&doc.world).unwrap();
                    assert!(!massif_terrain::compile::world_range(&g) || g.terrain.size as i32 == tiles * TILE_SIZE, "{}", t.label());
                    passage(&format!("sample {}, {}", t.label(), tiles * TILE_SIZE), doc, &g, None);
                }
            }
            return;
        }
        "caldera" => graphs.push(("Caldera of the user".into(), super::steepness_tests::users_graph("range"))),
        "sample" => graphs.push(("Alpine range sample".into(), massif_terrain::world::alpine_sample(768))),
        id => graphs.push((id.to_owned(), super::library::started(super::library::quick_starts().iter().find(|e| e.id == id).expect("a quick start").json).unwrap())),
    }
    let sizes: [(i32, &str); 3] = if small { [(2, "256"), (8, "1,024"), (24, "3,072")] } else { [(6, "768"), (32, "4,096"), (94, "12,032")] };
    for (name, graph) in &graphs {
        for heights in ["proportions", "range"] {
            let mut g = graph.clone();
            for n in g.nodes.values_mut().filter(|n| n.kind == "output.map") {
                n.params.insert("heights".into(), heights.into());
            }
            for (tiles, side) in sizes {
                // No smaller than the terrain, both Heights lay it alike.
                if heights == "proportions" && side != sizes[0].1 {
                    continue;
                }
                for before in [false, true] {
                    // The heights a unit a block pass alike.
                    if before && (heights == "range" || side != sizes[0].1) {
                        continue;
                    }
                    g.version = if before { 6 } else { massif_terrain::model::VERSION };
                    let deep = if tiles <= 6 { tiles } else { 1 };
                    passage(&format!("{name}, {heights}, {side}"), flat(tiles, deep), &g, None);
                    if heights == "range" && !small && tiles <= 32 {
                        passage_at(&format!("{name}, {heights}, {side}, viewer at 4K"), flat(tiles, deep), &g, None, 4096);
                    }
                }
            }
            if small {
                continue;
            }
            g.version = massif_terrain::model::VERSION;
            passage(&format!("{name}, {heights}, area of 768"), with_area(), &g, Some(1));
            if heights == "proportions" {
                continue;
            }
            g.terrain.at_scale = true;
            passage(&format!("{name}, {heights}, own scale"), flat(6, 6), &g, None);
        }
    }
}
