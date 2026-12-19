//! Populate on a map with a built village, as the user does it: the trees
//! keep a few blocks from its buildings, roads and square, and the forest
//! comes up to the village rather than leaving a wide empty disc round it.

use super::tests::harness_with;
use super::*;
use egui::PointerButton;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};

fn zoom(h: &mut Harness<'_, MassifApp>, zoom: f32, centre: [f64; 2]) {
    for _ in 0..2 {
        let m = h.state_mut().maps.values_mut().next().unwrap();
        m.zoom = zoom;
        m.center = centre;
        h.run_steps(2);
    }
}

fn click(h: &mut Harness<'_, MassifApp>, x: f64, z: f64) {
    let p = h.state().maps.values().next().expect("a map").screen_of(x, z);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    super::tests::click_on(h, p, PointerButton::Primary);
    h.run_steps(2);
}

fn save(h: &mut Harness<'_, MassifApp>, name: &str) {
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("populate-village")) {
        std::fs::create_dir_all(&dir).unwrap();
        h.render().unwrap().save(dir.join(format!("{name}{}.png", std::env::var("MASSIF_SHOT_TAG").unwrap_or_default()))).unwrap();
    }
}

/// A built Medieval village in a forest, then Populate whole map: trees
/// between its houses and up to its edge (with MASSIF_SNAPSHOT_DIR, the
/// map and the 3D View from high above).
#[test]
fn populate_leaves_no_empty_disc_round_a_built_village() {
    let dir = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: every test that sets it sets it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &dir) };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let mut world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, seed: 7, ..GenParams::default() });
        // A forest all over, as the user's map is.
        let forest = world.registry.biome_by_id("minecraft:forest").expect("the forest biome");
        let tiles: Vec<_> = world.dims[0].ground().positions().collect();
        for t in tiles {
            let tile = world.dims[0].ground_mut().tile_mut(t).unwrap();
            for i in 0..128 * 128 {
                tile.biome.set(i, forest.0);
            }
        }
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Structure);
    }
    h.run_steps(5);
    // A Medieval village, built.
    h.state_mut().tools.settle.open_panel = true;
    h.run_steps(3);
    h.get_by_label_contains("New village").scroll_to_me();
    h.run_steps(30);
    h.get_by_label_contains("New village").click();
    h.run_steps(2);
    h.get_by_label_contains("Medieval").scroll_to_me();
    h.run_steps(30);
    h.get_by_label_contains("Medieval").click();
    h.run_steps(3);
    zoom(&mut h, 1.6, [230.0, 250.0]);
    click(&mut h, 230.0, 250.0);
    let vid = h.state().doc.dimension().settlements.villages[0].id;
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    let started = std::time::Instant::now();
    while (!h.state().jobs.is_empty() || h.state().tools.village.rt.is_busy()) && started.elapsed().as_secs() < 120 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
    // Then Populate whole map, as it comes.
    {
        let app = h.state_mut();
        let doc = &mut app.doc;
        let reg = doc.world.registry.clone();
        let sea = doc.world.meta.sea_level;
        let settings = massif_core::populate::Settings { keep_away: Some(massif_core::keep_away::KeepAway { near: vec![massif_core::keep_away::Near::Structures], ..Default::default() }), ..Default::default() };
        doc.history.begin("Populate", doc.dim);
        let laid = massif_core::populate::lay(&mut doc.history.edit(&mut doc.world, 0), &reg, &massif_core::auto::AutoRules::default(), sea, &settings, None, &Default::default());
        doc.commit();
        if let Some(r) = laid.registry {
            doc.world.registry = r;
        }
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    h.run_steps(4);
    let dim = h.state().doc.dimension();
    let s = &dim.settlements;
    let v = &s.villages[0];
    let (x0, z0, x1, z1) = v.outline.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |a, p| (a.0.min(p[0]), a.1.min(p[1]), a.2.max(p[0]), a.3.max(p[1])));
    eprintln!("village outline {x0},{z0} – {x1},{z1}, {} buildings", s.buildings.len());
    // Trees by distance from the village's middle, in rings of 16.
    let (cx, cz) = ((x0 + x1) / 2, (z0 + z1) / 2);
    let mut rings = vec![(0usize, 0usize); 20];
    for pos in dim.ground().positions() {
        let tile = dim.ground().view(pos).unwrap();
        let (ox, oz) = pos.origin();
        for i in 0..128 * 128 {
            let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
            let d = (((x - cx).pow(2) + (z - cz).pow(2)) as f32).sqrt() as usize / 16;
            if d < rings.len() {
                rings[d].0 += 1;
                if tile.objects.get(i) != 0 {
                    rings[d].1 += 1;
                }
            }
        }
    }
    for (k, (n, t)) in rings.iter().enumerate() {
        eprintln!("{:>3}–{:>3}: trees painted on {:.1} %", k * 16, k * 16 + 16, 100.0 * *t as f32 / (*n).max(1) as f32);
    }
    // The village's own structure (its roads, square and fences) spans
    // its whole site: its bounds once kept every tree out of it. Within
    // 32 blocks of the middle its rows of houses, their gardens and its
    // streets leave no room for one; further out, still inside it, trees
    // stand between them.
    let near = rings[2].1 as f32 / rings[2].0.max(1) as f32;
    assert!(near > 0.05, "trees between the houses, 32 to 48 blocks from the middle: {:.1} %", near * 100.0);
    h.state_mut().tools.select(Tool::Selection);
    for m in h.state_mut().maps.values_mut() {
        m.mode = crate::map_render::MapMode::TrueColour;
    }
    zoom(&mut h, 0.8, [cx as f64, cz as f64]);
    h.run_steps(8);
    save(&mut h, "map");
    // From high above, in the 3D View.
    {
        let app = h.state_mut();
        let id = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        let doc = &app.doc;
        for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
            v.mode = crate::map_render::MapMode::TrueColour;
            v.invalidate_all();
            v.go_to(doc, cx as f64 - 20.0, cz as f64, false);
            v.camera.distance = 330.0;
            v.camera.pitch = 1.1;
        }
    }
    for _ in 0..300 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(&mut h, "top");
}
