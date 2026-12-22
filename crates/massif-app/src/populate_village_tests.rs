//! Populate on a map with a built village, as the user does it: the trees
//! keep a few blocks from its buildings, its roads, its gardens and its
//! fields, and the forest fills the ground these leave rather than keeping
//! out of a wide empty disc round the village.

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

/// A built Medieval village in a forest, then Populate whole map: in the
/// village's Area, larger than what it builds, the ground no house, road,
/// garden nor field uses is as wooded as the forest round it, and its trees
/// stand there; none among the houses, the gardens and the fields (with
/// MASSIF_SNAPSHOT_DIR, the map and the 3D View from high above).
///
/// (Before villages had gardens and fields of their own, the ground between
/// the houses, 32 to 48 blocks from the middle, was bare and trees stood on
/// it: the share of them there was the measure.)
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
        let mut s = (*app.doc.dimension().settlements).clone();
        s.villages[0].outline = vec![[90, 110], [370, 110], [370, 390], [90, 390]];
        crate::settlements_ui::commit(&mut app.doc, "Village area", s);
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
    // What the village uses: every column its structures set a block in but
    // the ground they leave wild. How far each column is from that, and from
    // a house; where a tree is painted, and where one stands.
    let r = massif_core::BlockRect::new(x0 - 64, z0 - 64, x1 + 65, z1 + 65);
    let w = r.width() as usize;
    let cell = |x: i32, z: i32| (z - r.z0) as usize * w + (x - r.x0) as usize;
    let none = vec![false; w * r.depth() as usize];
    let (mut used, mut house, mut painted, mut standing) = (none.clone(), none.clone(), none.clone(), none);
    for s in &dim.structures {
        let wild = s.wild_in(r);
        for (x, z) in s.tops().into_keys().filter(|&(x, z)| r.contains(x, z)) {
            let c = cell(x, z);
            if wild.get(c) != Some(&true) {
                used[c] = true;
                house[c] |= matches!(s.owner, Some(massif_core::settlements::Item::Building(_)));
            }
        }
    }
    let distance = |to: &[bool]| -> Vec<f32> { massif_core::keep_away::distance_squared(to, w, to.len() / w).into_iter().map(f32::sqrt).collect() };
    let (far, off_house) = (distance(&used), distance(&house));
    {
        let world = &h.state().doc.world;
        let mat = massif_core::compose::Materializer::new(&world.registry, world.meta.seed, dim.min_y);
        for pos in r.tiles() {
            let (Some(tile), Some(stack)) = (dim.ground().view(pos), massif_core::TileStack::new(dim, pos, false)) else { continue };
            let part = pos.rect().intersect(&r);
            for (x, z) in (part.z0..part.z1).flat_map(|z| (part.x0..part.x1).map(move |x| (x, z))) {
                painted[cell(x, z)] = tile.objects.get(massif_core::coords::local_index(x, z)) != 0;
            }
            for p in massif_core::objects::tile_placements(&world.registry, &mat, world.meta.seed as u64, false, &stack, pos).iter().filter(|p| !p.under && r.contains(p.x, p.z)) {
                standing[cell(p.x, p.z)] = true;
            }
        }
    }
    // How many blocks out of the Area a column is (0 inside it).
    let out = |x: i32, z: i32| (x0 - x).max(x - x1).max(z0 - z).max(z - z1).max(0);
    // How many columns there are of a kind, and the share of them that `on` says.
    let share = |on: &[bool], of: &dyn Fn(i32, usize) -> bool| -> (usize, f32) {
        let found: Vec<bool> = (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))).filter(|&(x, z)| of(out(x, z), cell(x, z))).map(|(x, z)| on[cell(x, z)]).collect();
        (found.len(), found.iter().filter(|o| **o).count() as f32 / found.len().max(1) as f32)
    };
    let forest = |out: i32, _: usize| (16..48).contains(&out);
    // Populate keeps 5 blocks from what is built.
    let (n, wooded) = share(&painted, &|out: i32, c: usize| out == 0 && far[c] > 6.0);
    let (_, woods) = share(&painted, &forest);
    eprintln!("{n} columns of its area left free: trees painted on {:.1} % of them, on {:.1} % of the forest round it", wooded * 100.0, woods * 100.0);
    assert!(n > 2000, "{n} columns of its area left free");
    // (89.6 % and 89.3 % when it was written.)
    assert!(wooded > woods * 0.85, "trees painted on {:.1} % of the ground left free, on {:.1} % of the forest", wooded * 100.0, woods * 100.0);
    // Its trees stand there, thinner over the last blocks before the village
    // (0.36 and 0.48 when it was written).
    let (n, trees) = share(&standing, &|out: i32, c: usize| out == 0 && far[c] > 9.0 && off_house[c] > 14.0);
    let (_, wood) = share(&standing, &forest);
    eprintln!("{n} columns of it further from the village: {:.2} trees standing per 100, {:.2} in the forest", trees * 100.0, wood * 100.0);
    assert!(n > 1000 && trees > wood * 0.55, "{n} columns, {:.2} trees standing per 100, {:.2} in the forest", trees * 100.0, wood * 100.0);
    // None on what the village uses, nor against it.
    let close = |on: &[bool], room: f32, house_room: f32| (0..on.len()).filter(|&c| on[c] && (far[c] <= room || off_house[c] <= house_room)).count();
    assert_eq!((close(&painted, 2.0, 2.0), close(&standing, 3.0, 8.0)), (0, 0), "trees painted, and standing, among the houses, the gardens and the fields");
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
