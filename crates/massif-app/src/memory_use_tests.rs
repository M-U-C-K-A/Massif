//! The memory the app takes through a session, and what it gives back
//! (MASSIF_MEMORY_USE names what is done, MASSIF_MEMORY_DIR a folder for
//! the maps, made by the first of them):
//!
//! - `make`: the maps, of 16, 32, 64 and 128 tiles a side;
//! - `session`: the map of MASSIF_MEMORY_TILES opened, drawn, its 3D View
//!   (around, then whole), the Render, 50 large strokes, a save, then a
//!   small map in its place;
//! - `apply`: a terrain graph applied ten times (three, past 16 tiles);
//! - `maps`: ten maps opened one after the other;
//! - `viewer`: the Generator Viewer from 1K to 8K, then left;
//! - `idle`: an hour, a frame a second, the map changed and not saved;
//! - `trees`: Grow trees, each kind drawn;
//! - `render`: the Render side on a map of MASSIF_MEMORY_TILES with trees,
//!   water and caves: its scene built (around the view, then whole), stills
//!   up to 8K (as large as the card binds), animations, its looks, 60 edits, the map opened again.
//!
//! After each step: resident and proportional memory (the footprint on a
//! Mac), the most since the step before, what the allocator has in use and
//! what it holds free. Run each in a process of its own:
//! `MASSIF_MEMORY_USE=session MASSIF_MEMORY_DIR=<dir> cargo test -p massif-app memory_through -- --nocapture`.

use super::*;
use egui_kittest::Harness;
use massif_core::generate::Landform;

type H = Harness<'static, MassifApp>;

/// Resident, proportional, most resident, the allocator's in use and free, MB.
fn memory() -> [f64; 5] {
    #[cfg(target_os = "linux")]
    {
        let read = |file: &str, name: &str| -> f64 {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            text.lines().find_map(|l| l.strip_prefix(name)).and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
        };
        let (rss, peak, pss) = (read("/proc/self/status", "VmRSS:"), read("/proc/self/status", "VmHWM:"), read("/proc/self/smaps_rollup", "Pss:"));
        // The most starts again from now.
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        #[cfg(target_env = "gnu")]
        let (used, free) = {
            let m = unsafe { libc::mallinfo2() };
            ((m.uordblks + m.hblkhd) as f64 / 1048576.0, m.fordblks as f64 / 1048576.0)
        };
        #[cfg(not(target_env = "gnu"))]
        let (used, free) = (0.0, 0.0);
        [rss, pss, peak, used, free]
    }
    #[cfg(not(target_os = "linux"))]
    {
        let (now, most) = crate::memory_tests::resident();
        [now, now, most, 0.0, 0.0]
    }
}

fn say(what: &str) {
    let [rss, pss, peak, used, free] = memory();
    println!("MEM {what:<46} | {rss:>7.0} | {pss:>7.0} | {peak:>7.0} | {used:>7.0} | {free:>7.0}");
}

fn say_trimmed(what: &str) {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
    say(what);
}

fn harness(dt: f32) -> H {
    let mut h = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .with_step_dt(dt)
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(move |cc| {
            theme::install(&cc.egui_ctx);
            cc.egui_ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            MassifApp::for_tests(generate(&GenParams { tiles_x: 2, tiles_z: 2, ..GenParams::default() }))
        });
    h.run_steps(3);
    let _ = h.render();
    h
}

/// Frames, drawn, until `done` and ten more.
fn until(h: &mut H, cap: f32, done: &dyn Fn(&MassifApp) -> bool) {
    let started = std::time::Instant::now();
    let mut k = 0;
    while k < 5 || (!done(h.state()) && started.elapsed().as_secs_f32() < cap) {
        h.step();
        k += 1;
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    if started.elapsed().as_secs_f32() >= cap {
        println!("    (not done after {cap} s)");
    }
    h.run_steps(10);
    let _ = h.render();
}

fn open(h: &mut H, path: PathBuf) {
    let ctx = h.ctx.clone();
    h.state_mut().jobs.push(Job::open(&ctx, path));
    while !h.state().jobs.is_empty() {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.state_mut().dialog = None;
}

/// The workspace with both views, and the one with the map alone.
fn workspaces(h: &H) -> (usize, usize) {
    let spaces = &h.state().layout.workspaces;
    let both = spaces.iter().position(|w| w.root.shows(EditorKind::Map) && w.root.shows(EditorKind::View3d)).unwrap();
    let alone = spaces.iter().position(|w| w.root.shows(EditorKind::Map) && !w.root.shows(EditorKind::View3d) && !w.root.shows(EditorKind::Sculpt3d)).unwrap();
    (both, alone)
}

fn set_whole(h: &mut H, whole: bool) {
    h.state_mut().settings.load_whole = whole;
    crate::graphics::set_loading(crate::graphics::Loading { whole, distance: h.state().settings.view_distance });
}

/// `seconds` of the interface's own time.
fn pass(h: &mut H, seconds: f64) {
    let now = |h: &H| h.ctx.input(|i| i.time);
    let from = now(h);
    while now(h) - from < seconds {
        h.step();
    }
}

/// A stroke of Raise / Lower from (x, z), a step to undo.
fn stroke(h: &mut H, x: f32, z: f32, radius: f32) {
    let mut tools = h.state().tools.clone();
    tools.tool = Tool::Raise;
    tools.brush.radius = radius;
    let doc = &mut h.state_mut().doc;
    let (Some(mut stroke), _) = crate::tools::begin_stroke(doc, &tools, (x, z), false, false) else { return };
    for s in 1..10 {
        crate::tools::continue_stroke(doc, &tools, &mut stroke, (x + 40.0 * s as f32, z + 25.0 * s as f32), 0.05);
    }
    crate::tools::end_stroke(doc, stroke);
    doc.commit();
}

const RANGE: &str = r#"{ "nodes": {
    "m": { "type": "mountain.range", "params": { "height": 220 } },
    "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } },
    "c": { "type": "color.satmap", "inputs": { "height": "e.height", "flow": "e.flow", "wear": "e.wear" } },
    "out": { "type": "output.map", "inputs": { "height": "e.height", "albedo": "c.color" } } } }"#;

/// A map with trees over its hills, a sea, and caves as the game's.
fn wooded(tiles: i32) -> massif_core::World {
    use massif_core::treepack::TreeKind;
    let mut world = generate(&GenParams { tiles_x: tiles, tiles_z: tiles, landform: Landform::Hills, ..GenParams::default() });
    let sea = world.meta.sea_level as f32;
    let kinds = [TreeKind::TallSpruce.install(&mut world.registry), TreeKind::BigOak.install(&mut world.registry)];
    let positions: Vec<massif_core::TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let (ox, oz) = pos.origin();
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
            let wood = ((x as f32 * 0.021).sin() + (z as f32 * 0.017).cos() + ((x + z) as f32 * 0.009).sin()) / 3.0;
            if tile.top.get(i) > sea + 1.0 && wood > -0.2 {
                tile.objects.set(i, kinds[(wood > 0.4) as usize]);
            }
        }
    }
    let (min_y, max_y) = (world.dims[0].min_y, world.dims[0].max_y);
    let caves = massif_core::caves::CaveDef::vanilla("Caves", 1, min_y, max_y, world.meta.sea_level);
    let mut history = massif_core::History::new(1);
    history.begin("Caves", 0);
    {
        let mut edit = history.edit(&mut world, 0);
        edit.set_caves(massif_core::caves::CaveLayers::new(vec![caves]));
        massif_core::ops::fill_caves(&mut edit, 1);
    }
    history.commit();
    world.meta.render_traced = true;
    world
}

/// The resident memory every half a second, said with what is done.
#[cfg(target_os = "linux")]
fn watch() {
    let t = std::time::Instant::now();
    std::thread::spawn(move || {
        loop {
            let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
            let rss = text.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024;
            println!("RSS {:.1} {rss}", t.elapsed().as_secs_f32());
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

fn render(h: &mut H, tiles: i32, dir: &std::path::Path) {
    #[cfg(target_os = "linux")]
    watch();
    let path = dir.join(format!("wooded-{tiles}.massif"));
    if !path.exists() {
        std::fs::create_dir_all(dir).unwrap();
        massif_format::save(&wooded(tiles).snapshot(), &path).unwrap();
    }
    say("the map made");
    open(h, path.clone());
    until(h, 120.0, &|a| !a.map_cache.busy());
    say("opened");
    let some = |h: &mut H, n: u32| {
        for _ in 0..n {
            h.step();
            let _ = h.render();
        }
    };
    let built = |a: &MassifApp| !a.render_side.building();
    let scene = |h: &H| format!("{:?}", h.state().render_side.memory().map(|m| (m.scene >> 20, m.textures >> 20, m.image >> 20)));
    h.state_mut().layout.show_side(crate::layout::Side::Render);
    until(h, 900.0, &built);
    some(h, 5);
    say(&format!("Render around the view {}", scene(h)));
    set_whole(h, true);
    h.run_steps(3);
    until(h, 1800.0, &built);
    some(h, 5);
    say(&format!("Render, whole map {}", scene(h)));
    say_trimmed("the same, trimmed");
    let still = |h: &mut H, size: [u32; 2], samples: u32, ext: &str| {
        let out = dir.join(format!("still-{}.{ext}", size[0]));
        let t = std::time::Instant::now();
        h.state_mut().render_side.save_still(out, size, samples);
        while h.state().render_side.saving() && t.elapsed().as_secs() < 1500 {
            h.step();
        }
        println!("    {:?} in {:.0} s", h.state().render_side.saved(), t.elapsed().as_secs_f32());
        say(&format!("still {}x{}, {samples} samples, {ext}", size[0], size[1]));
    };
    for k in 0..3 {
        still(h, [1920, 1080], 2 << (2 * k), "png");
    }
    // (Mesa's software card binds 128 MB, 2560 × 1440 at most.)
    let sizes: Vec<[u32; 2]> = [[1920, 1080], [2560, 1440], [3840, 2160], [7680, 4320]].into_iter().filter(|s| h.state().render_side.fits(*s)).collect();
    for &size in &sizes[1..] {
        still(h, size, 1, "png");
        still(h, size, 1, "exr");
    }
    some(h, 5);
    say("back to the view");
    let pose = h.state().render_side.pose_now().unwrap();
    let mut anim = massif_core::animation::Animation { fps: 12, duration: 1.0, ..Default::default() };
    let mut end = pose;
    end.eye[0] += 60.0;
    anim.keys.push(massif_core::animation::Key { time: 0.0, pose });
    anim.keys.push(massif_core::animation::Key { time: 1.0, pose: end });
    for size in sizes {
        let frames = dir.join(format!("frames-{}", size[0]));
        let _ = std::fs::create_dir_all(&frames);
        if size[0] > 4000 {
            anim.fps = 6;
        }
        let t = std::time::Instant::now();
        h.state_mut().render_side.render_movie(anim.clone(), frames.clone(), true, size, 1);
        while h.state().render_side.movie_state().0 && t.elapsed().as_secs() < 1500 {
            h.step();
        }
        println!("    {:?} in {:.0} s", h.state().render_side.movie_state().1, t.elapsed().as_secs_f32());
        say(&format!("animation {}x{}, {} frames", size[0], size[1], anim.frames()));
        let _ = std::fs::remove_dir_all(&frames);
    }
    for style in [3, 4, 5, 6, 7, 0] {
        let app = h.state_mut();
        app.render_side.set_style(&mut app.doc, style);
        some(h, 20);
    }
    say("each look drawn");
    let lo = h.state().doc.dimension().bounds().unwrap().0;
    for k in 0..60 {
        let w = tiles * 128;
        stroke(h, (lo.x * 128 + (k * 7919) % w) as f32, (lo.z * 128 + (k * 104_729) % w) as f32, 300.0);
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < 300 {
            h.step();
        }
    }
    say(&format!("60 edits, one each 0.3 s (undo: {} MB)", h.state().doc.history.bytes() >> 20));
    until(h, 900.0, &built);
    say(&format!("built again {}", scene(h)));
    for k in 0..6 {
        open(h, path.clone());
        let t = std::time::Instant::now();
        while t.elapsed().as_secs() < 3 {
            h.step();
        }
        say(&format!("the map opened again, {}", k + 1));
    }
    until(h, 900.0, &built);
    say(&format!("built again {}", scene(h)));
}

#[test]
fn memory_through_a_session() {
    let Ok(what) = std::env::var("MASSIF_MEMORY_USE") else { return };
    let dir = std::env::var_os("MASSIF_MEMORY_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let tiles: i32 = std::env::var("MASSIF_MEMORY_TILES").ok().and_then(|v| v.parse().ok()).unwrap_or(64);
    let map = |n: i32| dir.join(format!("map-{n}.massif"));
    println!("MEM {what} {tiles}: MB                               | resident | proport. | the most | in use  | free");
    if what == "make" {
        std::fs::create_dir_all(&dir).unwrap();
        for n in [16, 32, 64, 128] {
            let mut world = generate(&GenParams { tiles_x: n, tiles_z: n, landform: Landform::Mountains, ..GenParams::default() });
            massif_format::save(&world.snapshot(), &map(n)).unwrap();
        }
        return;
    }
    say("before the window");
    let mut h = harness(if what == "idle" { 1.0 } else { 0.05 });
    let (both, alone) = workspaces(&h);
    h.state_mut().layout.active = alone;
    until(&mut h, 60.0, &|a| !a.map_cache.busy());
    say("started, a map of 256 blocks");
    let built = |a: &MassifApp| a.view3d.pending() == 0 && !a.view3d.building() && !a.map_cache.busy();
    match what.as_str() {
        "session" => {
            open(&mut h, map(tiles));
            say("opened");
            until(&mut h, 120.0, &|a| !a.map_cache.busy());
            say("the map drawn");
            set_whole(&mut h, false);
            h.state_mut().layout.active = both;
            until(&mut h, 120.0, &built);
            say("3D View, around the camera");
            set_whole(&mut h, true);
            until(&mut h, 400.0, &built);
            say(&format!("3D View, whole map (card: {} MB)", h.state().view3d.gpu_bytes() >> 20));
            set_whole(&mut h, false);
            h.state_mut().layout.active = alone;
            pass(&mut h, 25.0);
            say("3D View closed 25 s");
            h.state_mut().layout.show_side(crate::layout::Side::Render);
            until(&mut h, 200.0, &|a| !a.render_side.building());
            for _ in 0..4 {
                h.step();
                let _ = h.render();
            }
            say("Render, built and drawing");
            h.state_mut().layout.show_side(crate::layout::Side::World);
            h.state_mut().layout.active = alone;
            pass(&mut h, 25.0);
            say("Render closed 25 s");
            let lo = h.state().doc.dimension().bounds().unwrap().0;
            for k in 0..50 {
                let w = tiles * 128;
                stroke(&mut h, (lo.x * 128 + (k * 7919) % w) as f32, (lo.z * 128 + (k * 104_729) % w) as f32, 300.0);
            }
            until(&mut h, 60.0, &|a| !a.map_cache.busy());
            say(&format!("50 strokes 600 wide (undo: {} MB)", h.state().doc.history.bytes() >> 20));
            let snapshot = h.state_mut().doc.world.snapshot();
            massif_format::save(&snapshot, &dir.join(format!("saved-{}.massif", std::process::id()))).unwrap();
            drop(snapshot);
            say("saved");
            open(&mut h, map(16));
            until(&mut h, 60.0, &|a| !a.map_cache.busy());
            pass(&mut h, 25.0);
            say("the map of 2,048 blocks in its place");
        }
        "maps" => {
            for k in 0..10 {
                open(&mut h, map([32, 64, 16][k % 3]));
                h.state_mut().layout.active = both;
                until(&mut h, 120.0, &built);
                say(&format!("map {} open, {} tiles a side, with its 3D View", k + 1, [32, 64, 16][k % 3]));
            }
        }
        "apply" => {
            let world = generate(&GenParams { tiles_x: tiles, tiles_z: tiles, landform: Landform::Flat, ..GenParams::default() });
            h.state_mut().doc = Document::new(world, None, 77);
            let engine = std::sync::Arc::new(massif_terrain::engine::Engine::new(Default::default()));
            say("the map to apply on");
            for k in 0..if tiles > 16 { 3 } else { 10 } {
                let mut graph = massif_terrain::model::Graph::from_json(RANGE).unwrap();
                // Another height each time, as when a graph is worked on.
                graph.nodes.get_mut("m").unwrap().params.insert("height".into(), serde_json::json!(200 + k));
                let mut p = crate::terrain::TerrainPanel::with_graph(engine.clone(), graph);
                p.apply_asked = true;
                h.state_mut().terrain_panel = Some(p);
                let t = std::time::Instant::now();
                while h.state().terrain_panel.as_ref().is_some_and(|p| p.applying.is_some() || p.apply_asked) {
                    h.step();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                assert!(h.state().doc.history.undo_count() > k, "applied");
                let held = h.state().doc.history.bytes() >> 20;
                let took = t.elapsed().as_secs_f32();
                // As left for a moment, before the next change.
                pass(&mut h, 3.0);
                std::thread::sleep(std::time::Duration::from_secs(1));
                say(&format!("Apply {} in {:.0} s (cache {}, undo {held} MB)", k + 1, took, engine.cache_bytes() >> 20));
            }
            engine.clear();
            say("the engine's cache cleared");
        }
        "viewer" => {
            // The app's own panel and engine, on a map of 8,192 blocks.
            let mut world = generate(&GenParams { tiles_x: 64, tiles_z: 64, landform: Landform::Flat, ..GenParams::default() });
            world.meta.terrain_graph = serde_json::from_str(RANGE).ok();
            h.state_mut().doc = Document::new(world, None, 77);
            h.state_mut().layout.show_side(crate::layout::Side::Terrain);
            h.run_steps(6);
            for resolution in [1024, 2048, 4096, 8192] {
                let p = h.state_mut().terrain_panel.as_mut().expect("the terrain side's panel");
                p.look.three_d = true;
                p.look.resolution = resolution;
                h.run_steps(5);
                let t = std::time::Instant::now();
                until(&mut h, 600.0, &|a| a.terrain_panel.as_ref().is_some_and(|p| p.previews_idle() && !p.status().busy && p.viewer3d.as_ref().is_some_and(|v| v.sharp)));
                let cache = h.state().terrain_panel.as_ref().unwrap().status().cache_mb;
                say(&format!("viewer at {resolution} in {:.0} s (cache {cache:.0} MB)", t.elapsed().as_secs_f32()));
            }
            h.state_mut().layout.show_side(crate::layout::Side::World);
            h.state_mut().layout.active = alone;
            pass(&mut h, 25.0);
            say("left 25 s");
        }
        "idle" => {
            open(&mut h, map(tiles));
            h.state_mut().layout.active = both;
            until(&mut h, 120.0, &built);
            for k in 0..=4 {
                say(&format!("{} minutes", k * 15));
                for _ in 0..15 {
                    stroke(&mut h, k as f32 * 40.0, 0.0, 20.0);
                    pass(&mut h, 60.0);
                }
            }
        }
        "trees" => {
            h.state_mut().tools.grow_trees = true;
            h.run_steps(20);
            say("Grow trees");
            for round in 0..2 {
                for s in massif_core::species::builtin() {
                    if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
                        f.pick(&s);
                    }
                    h.run_steps(4);
                    let _ = h.render();
                }
                say(&format!("every kind drawn, {} time(s)", round + 1));
            }
            h.state_mut().dialog = None;
            pass(&mut h, 25.0);
            say("closed");
        }
        "render" => render(&mut h, tiles, &dir),
        "start" => {}
        other => panic!("{other}?"),
    }
    say_trimmed("after malloc_trim");
    drop(h);
    say_trimmed("the window closed, malloc_trim");
}
