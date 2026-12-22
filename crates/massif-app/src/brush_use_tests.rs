//! The brushes and the selection tools used as a map maker does: at the
//! map's corner and off it, over the borders of tiles, on steep land and in
//! water, with a wide brush, from both buttons, with half of the land
//! selected. Whatever the tool, a stroke is one step, undone and redone
//! exactly, touches nothing out of the selection or of the brush's reach,
//! and leaves the land within the world's height.

use super::tests::harness_with;
use super::*;
use crate::tools::{ToolState, begin_stroke, continue_stroke, finish_stroke};
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::selection::{Combine, Selection, Shape};
use massif_core::{BlockRect, TILE_SIZE, TilePos};

fn map(landform: Landform, tiles: i32) -> Document {
    Document::new(generate(&GenParams { tiles_x: tiles, tiles_z: tiles, landform, seed: 3, ..GenParams::default() }), None, 1)
}

/// The tiles of every level, and the sculpted chunks, as they are held.
type Whole = (Vec<Vec<(TilePos, massif_core::Tile)>>, Vec<(massif_core::voxel::ChunkPos, std::sync::Arc<massif_core::voxel::VoxelChunk>)>);

fn whole(d: &Document) -> Whole {
    let dim = d.dimension();
    let levels = dim
        .levels
        .iter()
        .map(|l| {
            let mut tiles: Vec<_> = l.positions().map(|p| (p, (*l.view(p).unwrap()).clone())).collect();
            tiles.sort_by_key(|t| (t.0.x, t.0.z));
            tiles
        })
        .collect();
    let mut voxels: Vec<_> = dim.voxels.iter().map(|(p, c)| (p, c.clone())).collect();
    voxels.sort_by_key(|v| v.0);
    (levels, voxels)
}

/// The same content, however the planes are kept.
fn same(a: &Whole, b: &Whole) -> bool {
    let encoded = |t: &massif_core::Tile| {
        let mut t = t.clone();
        t.compact();
        t.encode()
    };
    a.1 == b.1 && a.0.len() == b.0.len() && a.0.iter().zip(&b.0).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|((p, s), (q, t))| p == q && encoded(s) == encoded(t)))
}

/// The columns that differ between two states of a map.
fn changed(a: &Whole, b: &Whole) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut compare = |a: &[(TilePos, massif_core::Tile)], b: &[(TilePos, massif_core::Tile)], both: bool| {
        for (p, s) in a {
            let (ox, oz) = p.origin();
            // A tile of a level erased whole is taken away, a new one put
            // there: the columns it holds are those that changed.
            let Some((_, t)) = b.iter().find(|(q, _)| p == q) else {
                let holds = |x: i32, z: i32| s.bottom.as_ref().is_none_or(|b| s.top.get(massif_core::coords::local_index(x, z)) > b.get(massif_core::coords::local_index(x, z)));
                out.extend((oz..oz + TILE_SIZE).flat_map(|z| (ox..ox + TILE_SIZE).map(move |x| (x, z))).filter(|&(x, z)| holds(x, z)));
                continue;
            };
            if !both {
                continue;
            }
            for z in oz..oz + TILE_SIZE {
                for x in ox..ox + TILE_SIZE {
                    let i = massif_core::coords::local_index(x, z);
                    let planes = [(&s.terrain, &t.terrain), (&s.biome, &t.biome), (&s.cover, &t.cover), (&s.objects, &t.objects), (&s.annotations, &t.annotations), (&s.understory, &t.understory), (&s.sizes, &t.sizes), (&s.pockets, &t.pockets), (&s.slabs, &t.slabs), (&s.caves, &t.caves)];
                    if s.top.get(i) != t.top.get(i) || s.fluid.get(i) != t.fluid.get(i) || planes.iter().any(|(s, t)| s.get(i) != t.get(i)) {
                        out.push((x, z));
                    }
                }
            }
        }
    };
    for (a, b) in a.0.iter().zip(&b.0) {
        compare(a, b, true);
        compare(b, a, false);
    }
    out
}

/// Where to use the brush: the steepest column of the land, and one under
/// water.
fn steep_and_wet(d: &Document) -> ((i32, i32), (i32, i32)) {
    let dim = d.dimension();
    let (lo, hi) = dim.bounds().unwrap();
    let rect = BlockRect::new(lo.x * TILE_SIZE, lo.z * TILE_SIZE, (hi.x + 1) * TILE_SIZE, (hi.z + 1) * TILE_SIZE).expand(-30);
    let (_, slopes) = massif_core::filter::heights_and_slopes(dim, rect, true);
    let at = |k: usize| (rect.x0 + (k % rect.width() as usize) as i32, rect.z0 + (k / rect.width() as usize) as i32);
    let steep = (0..slopes.len()).filter(|&k| !slopes[k].is_nan()).max_by(|&a, &b| slopes[a].total_cmp(&slopes[b])).map(at).expect("land");
    // (The slope is NaN under water.)
    let wet = (0..slopes.len()).filter(|&k| slopes[k].is_nan()).map(at).nth(slopes.iter().filter(|s| s.is_nan()).count() / 2).unwrap_or(steep);
    (steep, wet)
}

/// The tools of the brush, those that sculpt in 3D too.
fn brushes() -> Vec<Tool> {
    let mut all: Vec<Tool> = Tool::GROUPS.iter().flat_map(|g| g.2.iter().copied()).filter(|t| t.uses_brush() && *t != Tool::SelectBrush).collect();
    all.extend([Tool::Build, Tool::Dig, Tool::Smooth3d]);
    all
}

/// A stroke of six steps from `at`, as the map view gives them; `None`: the
/// tool said no.
fn stroke(d: &mut Document, tools: &ToolState, at: (f32, f32), inverse: bool) -> Option<()> {
    let (s, _) = begin_stroke(d, tools, at, inverse, inverse);
    let mut s = s?;
    for k in 0..6 {
        continue_stroke(d, tools, &mut s, (at.0 + k as f32 * 3.0, at.1 + k as f32), 0.05);
    }
    finish_stroke(d, tools, s);
    Some(())
}

#[test]
fn every_brush_everywhere_keeps_its_place_and_undoes() {
    let mut faults = Vec::new();
    let mut strokes = 0;
    for landform in [Landform::Mountains, Landform::Islands] {
        let mut d = map(landform, 4);
        // Room for every step: the oldest go past the usual limit.
        d.history = massif_core::History::new(100_000);
        let (steep, wet) = steep_and_wet(&d);
        let edge = 2.0 * TILE_SIZE as f32;
        let places = [
            ("the corner", (-edge + 2.5, -edge + 2.5), 14.0),
            ("off the map", (edge + 9.5, 20.5), 14.0),
            ("a border of tiles", (-6.5, -3.5), 14.0),
            ("steep land", (steep.0 as f32 + 0.5, steep.1 as f32 + 0.5), 14.0),
            ("water", (wet.0 as f32 + 0.5, wet.1 as f32 + 0.5), 14.0),
            ("one block", (-0.5, 0.5), 0.5),
            ("all of the map", (0.5, 0.5), 300.0),
        ];
        let (min_y, max_y) = (d.dimension().min_y as f32, d.dimension().max_y as f32);
        for tool in brushes() {
            if tool.needs_slab_level() {
                if d.dimension().levels.len() == 1 {
                    d.add_level(massif_core::level::LevelKind::Solid);
                }
                d.active_level = 1;
            } else {
                d.active_level = 0;
            }
            let mut tools = ToolState::default();
            tools.select(tool);
            tools.brush.strength = 1.0;
            tools.cover = 1;
            for (place, at, radius) in places {
                // The widest brush on one of the maps: it is the slowest.
                if radius > 100.0 && landform == Landform::Islands {
                    continue;
                }
                tools.brush.radius = radius;
                for inverse in [false, true] {
                    // Half of the brush selected, over a border of tiles.
                    for selected in [false, true] {
                        let half = selected.then(|| Selection::shape(&Shape::Rect(BlockRect::new(at.0 as i32 - 400, at.1 as i32 - 400, at.0 as i32 + 1, at.1 as i32 + 400))));
                        d.select("Select", half.clone());
                        let steps = d.history.undo_count();
                        let before = whole(&d);
                        let name = format!("{tool:?}{} at {place} ({landform:?}{})", if inverse { ", right" } else { "" }, if selected { ", half selected" } else { "" });
                        if stroke(&mut d, &tools, at, inverse).is_none() {
                            continue;
                        }
                        strokes += 1;
                        let after = whole(&d);
                        let made = d.history.undo_count() - steps;
                        if made > 1 || made == 0 && !same(&before, &after) {
                            faults.push(format!("{name}: {made} steps"));
                        }
                        let cols = changed(&before, &after);
                        if let Some(sel) = &half
                            && let out = cols.iter().filter(|c| sel.get(c.0, c.1) == 0).count()
                            && out > 0
                        {
                            faults.push(format!("{name}: {out} columns out of the selection"));
                        }
                        // The brush, the way of the stroke, and a block.
                        let reach = BlockRect::around(at.0, at.1, tools.brush.reach() + 17.0);
                        let out = cols.iter().filter(|c| c.0 < reach.x0 || c.0 >= reach.x1 || c.1 < reach.z0 || c.1 >= reach.z1).count();
                        if out > 0 {
                            faults.push(format!("{name}: {out} columns out of its reach"));
                        }
                        let ground = &after.0[0];
                        if ground.len() != 16 {
                            faults.push(format!("{name}: {} tiles", ground.len()));
                        }
                        let wild = ground.iter().flat_map(|(_, t)| t.top.dense().to_vec()).filter(|h| !(min_y..=max_y).contains(h)).count();
                        if wild > 0 {
                            faults.push(format!("{name}: {wild} heights out of the world"));
                        }
                        if made == 1 {
                            d.undo();
                            if !same(&whole(&d), &before) {
                                faults.push(format!("{name}: not undone exactly"));
                            }
                            d.redo();
                            if !same(&whole(&d), &after) {
                                faults.push(format!("{name}: not redone exactly"));
                            }
                            d.undo();
                        }
                    }
                }
            }
        }
    }
    eprintln!("{strokes} strokes");
    assert!(faults.is_empty(), "{} faults of {strokes} strokes:\n{}", faults.len(), faults.join("\n"));
}

/// The selection tools drawn over the map's corner, a border of tiles, out
/// of the map, backwards and as thin as can be: the columns taken are those
/// of the shape, each a step to undo, inverted twice the same.
#[test]
fn every_selection_tool_everywhere() {
    use crate::select::SelectView;
    use massif_core::filter::Filter;
    let mut d = map(Landform::Hills, 4);
    let edge = 2.0 * TILE_SIZE as f64;
    let brush = massif_core::Brush { radius: 20.0, profile: massif_core::Profile::Constant, ..Default::default() };
    let drags = [("the corner", (-edge - 30.0, -edge - 30.0), (-edge + 50.0, -edge + 40.0)), ("backwards", (40.2, 30.7), (-25.4, -20.1)), ("one column wide", (10.2, 10.0), (10.9, 90.0)), ("across the map", (-edge, 0.0), (edge, 60.0))];
    for tool in [Tool::SelectRect, Tool::SelectEllipse, Tool::SelectLasso, Tool::SelectBrush] {
        for (place, a, b) in drags {
            d.select("Deselect", None);
            let steps = d.history.undo_count();
            let mut view = SelectView::default();
            view.begin(tool, a, Combine::Replace, false, &brush);
            if tool == Tool::SelectLasso {
                view.update((b.0, a.1), 2.0, &brush);
            }
            for k in 1..=20 {
                let t = k as f64 / 20.0;
                view.update((if tool == Tool::SelectLasso { b.0 } else { a.0 + (b.0 - a.0) * t }, a.1 + (b.1 - a.1) * t), 2.0, &brush);
            }
            if tool == Tool::SelectLasso {
                view.update((a.0, b.1), 2.0, &brush);
            }
            view.finish(&mut d, 0, &Filter::default());
            let name = format!("{tool:?} {place}");
            let sel = d.selection().cloned().unwrap_or_else(|| panic!("{name}: nothing selected"));
            assert_eq!(d.history.undo_count(), steps + 1, "{name}: one step");
            let (x0, x1) = (a.0.min(b.0).floor() as i32, a.0.max(b.0).ceil() as i32);
            let (z0, z1) = (a.1.min(b.1).floor() as i32, a.1.max(b.1).ceil() as i32);
            let columns = ((x1 - x0) as f64, (z1 - z0) as f64);
            match tool {
                Tool::SelectRect => assert_eq!(sel.area(), columns.0 * columns.1, "{name}"),
                Tool::SelectEllipse => assert!((sel.area() / (columns.0 * columns.1) - std::f64::consts::FRAC_PI_4).abs() < 0.25, "{name}: {}", sel.area()),
                Tool::SelectLasso if columns.0 > 1.0 => assert!((sel.area() / (columns.0 * columns.1) - 1.0).abs() < 0.12, "{name}: {}", sel.area()),
                _ => assert!(sel.area() > 0.0, "{name}"),
            }
            // What the panel says is selected lies on the map.
            let land = (0..512).flat_map(|z| (0..512).map(move |x| (x - 256, z - 256))).map(|(x, z)| sel.weight(x, z) as f64).sum::<f64>();
            assert!((crate::select::selected_area(&d) - land).abs() < 0.01 * land.max(1.0), "{name}: {} columns said, {land} on the map", crate::select::selected_area(&d));
            let mask = |d: &Document| d.selection().map(|s| s.weights(BlockRect::new(-256, -256, 256, 256)).unwrap_or_default());
            let was = mask(&d);
            assert!(crate::select::invert(&mut d) && crate::select::invert(&mut d), "{name}");
            assert_eq!(mask(&d), was, "{name}: inverted twice");
            d.undo();
            d.undo();
            d.undo();
            assert!(d.selection().is_none(), "{name}: undone");
            d.redo();
            assert_eq!(d.selection().map(|s| s.encode()), Some(sel.encode()), "{name}: redone");
        }
    }
}

/// How smooth a stroke stays with the brush's options on: the time of each
/// step of a stroke across steep land, the best of five strokes. `cargo
/// test --release -p massif-app -- --ignored --nocapture
/// filtered_stroke_timings`.
#[test]
#[ignore]
fn filtered_stroke_timings() {
    use massif_core::filter::Filter;
    let mut d = map(Landform::Mountains, 32);
    let slope = |reach| Filter { slope_above: true, slope: 30.0, slope_reach: reach, ..Default::default() };
    for radius in [32.0, 128.0, 512.0] {
        for (name, filter) in [("no filter", Filter::default()), ("slope detail 1", slope(1)), ("slope detail 4 (before)", slope(4)), ("slope detail 8", slope(8))] {
            for tool in [Tool::PaintTerrain, Tool::Raise, Tool::Smooth] {
                let mut tools = ToolState::default();
                tools.select(tool);
                tools.brush.radius = radius;
                tools.filter = filter.clone();
                let mut best = (f32::MAX, f32::MAX);
                for _ in 0..5 {
                    let (s, _) = begin_stroke(&mut d, &tools, (-600.0, 0.5), false, false);
                    let mut s = s.unwrap();
                    let mut times = Vec::new();
                    for k in 0..40 {
                        let t = std::time::Instant::now();
                        continue_stroke(&mut d, &tools, &mut s, (-600.0 + k as f32 * 30.0, 0.5), 1.0 / 60.0);
                        times.push(t.elapsed().as_secs_f32() * 1000.0);
                    }
                    finish_stroke(&mut d, &tools, s);
                    d.undo();
                    times.sort_by(f32::total_cmp);
                    best = (best.0.min(times[20]), best.1.min(times[39]));
                }
                eprintln!("r {radius} {tool:?}, {name}: median {:.2} ms, worst {:.2} ms", best.0, best.1);
            }
        }
    }
    // The selection brush, wide and fast.
    for radius in [32.0, 256.0, 1024.0] {
        let brush = massif_core::Brush { radius, ..Default::default() };
        let mut best = (f32::MAX, f32::MAX);
        for _ in 0..5 {
            let mut view = crate::select::SelectView::default();
            view.begin(Tool::SelectBrush, (-1500.0, 0.0), Combine::Replace, false, &brush);
            let mut times: Vec<f32> = (1..=40)
                .map(|k| {
                    let t = std::time::Instant::now();
                    view.update((-1500.0 + k as f64 * 75.0, 0.0), 0.3, &brush);
                    t.elapsed().as_secs_f32() * 1000.0
                })
                .collect();
            times.sort_by(f32::total_cmp);
            best = (best.0.min(times[20]), best.1.min(times[39]));
        }
        eprintln!("selection brush r {radius}: median {:.2} ms, worst {:.2} ms", best.0, best.1);
    }
}

/// Show on the map: what the options let through is shaded once a brush is
/// in hand, follows the options and the view, and goes with the box
/// unticked. With MASSIF_SNAPSHOT_DIR, the window at a slope detail of 1
/// and of 4, and the selection's settings with sculpted blocks on the map.
#[test]
fn the_filter_is_shown_on_the_map() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from);
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(vec2(1600.0, 900.0));
    h.run_steps(5);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Mountains, seed: 3, ..GenParams::default() });
        app.doc = Document::new(world, None, app.next_generation);
        app.next_generation += 1;
        app.tools.select(Tool::PaintTerrain);
        app.tools.show_filter = true;
    }
    h.run_steps(5);
    let shaded = |h: &egui_kittest::Harness<'_, MassifApp>| h.state().maps.values().any(|m| m.filter_shaded());
    assert!(!shaded(&h), "no option on: nothing to show");
    for reach in [1, 4] {
        {
            let app = h.state_mut();
            app.tools.filter = massif_core::filter::Filter { slope_above: true, slope: 35.0, slope_reach: reach, ..Default::default() };
            for m in app.maps.values_mut() {
                (m.center, m.zoom) = ([60.0, 40.0], 2.0);
            }
        }
        let mut frames = 0;
        h.run_steps(2);
        while !shaded(&h) || h.state().map_cache.busy() || frames < 8 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            h.step();
            frames += 1;
            assert!(frames < 3000, "never shaded");
        }
        h.get_by_label("Slope detail").scroll_to_me();
        h.run_steps(6);
        if let Some(dir) = &dir {
            h.render().unwrap().save(dir.join(format!("filter-shown-{reach}.png"))).unwrap();
        }
    }
    h.state_mut().tools.show_filter = false;
    h.run_steps(2);
    assert!(!shaded(&h), "unticked");
    // Sculpted blocks: a bump, then the selection's settings.
    {
        let app = h.state_mut();
        app.doc.history.begin("Build", 0);
        let y = crate::tools::probe(&app.doc, 40, 40).unwrap().height;
        let ball = massif_core::Brush { radius: 9.0, profile: massif_core::Profile::Constant, strength: 1.0, ..Default::default() };
        massif_core::voxel::sculpt(&mut app.doc.history.edit(&mut app.doc.world, 0), &ball, [40.5, y + 12.0, 40.5], 1.0, massif_core::voxel::SculptMode::Add);
        app.doc.commit();
        app.doc.select("Select", Some(Selection::shape(&Shape::Rect(BlockRect::new(0, 0, 120, 90)))));
        app.tools.select(Tool::SelectRect);
    }
    h.run_steps(20);
    h.get_by_label_contains("Remove in the selection").scroll_to_me();
    h.run_steps(5);
    if let Some(dir) = &dir {
        h.render().unwrap().save(dir.join("sculpted-blocks.png")).unwrap();
    }
    h.get_by_label_contains("Remove in the selection").click();
    h.run_steps(3);
    assert!(h.state().doc.dimension().voxels.is_empty(), "the bump is gone");
    h.state_mut().doc.undo();
    assert!(!h.state().doc.dimension().voxels.is_empty());
}
