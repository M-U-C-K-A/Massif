//! A map with a mod's blocks loaded, as a user sees it: the Alpine range
//! sample opened from the home screen with Conquest Reforged read, then
//! populated, looked at in the 3D View and in the Render.

use super::tests::harness_with;
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

/// Step until no job runs and no sample is being made.
fn settle(h: &mut Harness<'_, MassifApp>) {
    let started = std::time::Instant::now();
    loop {
        h.step();
        if h.state().jobs.is_empty() && h.state().sample.is_none() {
            break;
        }
        assert!(started.elapsed().as_secs() < 300, "still working");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
}

/// The Alpine range sample with Conquest Reforged's blocks read
/// (MASSIF_CONQUEST_DIR, its instance), populated from the menu's dialog:
/// every tree is the mod's. With MASSIF_SNAPSHOT_DIR, the 3D View over a
/// wood and in it, and the Render of the same place (mod-look-*).
#[test]
fn a_populated_sample_shows_the_mods_blocks() {
    let Some(dir) = std::env::var_os("MASSIF_CONQUEST_DIR").map(PathBuf::from) else {
        eprintln!("needs MASSIF_CONQUEST_DIR=<a Conquest Reforged instance>: skipping");
        return;
    };
    let Some(instance) = massif_assets::instance::with_mod_in(&dir, "conquest").into_iter().next() else {
        eprintln!("no Conquest Reforged in {}: skipping", dir.display());
        return;
    };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    // The mod's files as the settings keep them, read as the app starts.
    let ctx = h.ctx.clone();
    h.state_mut().settings.mod_jars = instance.files();
    h.state_mut().blocks.load(&ctx, None, instance.files());
    h.state_mut().has_map = false;
    h.state_mut().open_home(crate::home::Page::NewMap);
    h.run_steps(3);
    h.get_by_label("Alpine range").click();
    h.run_steps(2);
    settle(&mut h);
    let started = std::time::Instant::now();
    while h.state().blocks.is_loading() || h.state().blocks.catalogue.is_none() {
        assert!(started.elapsed().as_secs() < 180, "the blocks did not load: {:?}", h.state().blocks.error);
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(crate::grow_trees::conquest_loaded(h.state().blocks.catalogue.as_deref()));
    let cat = h.state().blocks.catalogue.clone().unwrap();
    let started = std::time::Instant::now();
    crate::view3d_models::read(&cat, None);
    eprintln!("models read in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
    h.state_mut().layout.show_side(crate::layout::Side::World);
    h.run_steps(3);
    h.state_mut().command(&ctx, Command::Populate);
    h.run_steps(3);
    let Some(Dialog::Populate(form)) = &mut h.state_mut().dialog else { panic!("the dialog opens") };
    form.settings.villages.on = false;
    h.run_steps(10);
    h.get_by_label("Populate").click();
    h.run_steps(2);
    settle(&mut h);
    let reg = &h.state().doc.world.registry;
    let mut kinds: std::collections::BTreeMap<&str, usize> = Default::default();
    for l in reg.object_layers.iter().filter(|l| !l.removed) {
        eprintln!("{}: {} objects", l.name, l.objects.len());
        for &(k, _) in &l.objects {
            let o = &reg.objects[k as usize];
            for &b in o.blocks.iter().filter(|&&b| b != 0) {
                *kinds.entry(o.palette[b as usize].split('[').next().unwrap_or("")).or_default() += 1;
            }
        }
    }
    eprintln!("blocks of the trees: {kinds:?}");
    assert!(!kinds.is_empty(), "trees");
    let game: Vec<_> = kinds.iter().filter(|(k, _)| k.starts_with("minecraft:") && (k.ends_with("_log") || k.ends_with("_leaves"))).collect();
    assert!(game.is_empty(), "the game's own: {game:?}");
    let Some(out) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&out).unwrap();
    // The first trees in from the middle of the map.
    let at = {
        let dim = h.state().doc.dimension();
        let mut all: Vec<(i32, i32)> = dim.ground().positions().flat_map(|p| {
            let t = dim.ground().view(p).unwrap();
            (0..massif_core::coords::TILE_AREA).filter(|&i| t.objects.get(i) != 0).map(|i| (p.x * 128 + (i % 128) as i32, p.z * 128 + (i / 128) as i32)).collect::<Vec<_>>()
        }).collect();
        all.sort_by_key(|&(x, z)| (x - 40) * (x - 40) + (z - 150) * (z - 150));
        *all.first().expect("a tree")
    };
    if let Some(&id) = h.state().maps.keys().next() {
        h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
        app.view3d.mode = crate::map_render::MapMode::TrueColour;
    }
    h.run_steps(5);
    let (x, z) = (at.0 as f64, at.1 as f64);
    super::view3d_structure_shots::shot_over(&mut h, &out, "mod-look-3d-near", (x, z), 5.0, 0.7, 0.18, 26.0);
    super::view3d_structure_shots::shot_over(&mut h, &out, "mod-look-3d-wood", (x, z), 6.0, 0.7, 0.4, 70.0);
    super::view3d_structure_shots::shot_over(&mut h, &out, "mod-look-3d-far", (x, z), 6.0, 0.7, 0.45, 260.0);
    let ground = massif_core::ops::height_at(h.state().doc.dimension(), 0, at.0, at.1, massif_core::ops::Surface::Top).unwrap_or(64.0) as f64;
    h.state_mut().layout.show_side(crate::layout::Side::Render);
    h.state_mut().doc.world.meta.render_traced = true;
    h.run_steps(3);
    for _ in 0..2 {
        h.state_mut().render_side.set_view([x + 17.0, ground + 9.0, z + 19.0], [x, ground + 4.0, z]);
        h.run_steps(3);
        let started = std::time::Instant::now();
        while h.state().render_side.building() && started.elapsed().as_secs() < 300 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    h.state_mut().render_side.save_still(out.join("mod-look-render.png"), [1600, 900], 32);
    let started = std::time::Instant::now();
    while h.state().render_side.saving() && started.elapsed().as_secs() < 600 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Populate waits for the mods' blocks: pressed while they were read, it
/// laid the game's trees. With no mod to read, it does not wait.
#[test]
fn populate_waits_for_the_mods_blocks() {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    let ctx = h.ctx.clone();
    let _reading = h.state_mut().blocks.hold_loading();
    h.state_mut().command(&ctx, Command::Populate);
    h.run_steps(3);
    let disabled = |h: &Harness<'_, MassifApp>| h.get_by_role_and_label(egui::accesskit::Role::Button, "Populate").accesskit_node().is_disabled();
    assert!(!disabled(&h), "no mod: at once");
    h.state_mut().settings.mod_jars = vec!["a mod.jar".into()];
    h.run_steps(3);
    assert!(disabled(&h), "it waits");
    h.get_by_label_contains("Reading your mods' blocks");
    h.state_mut().settings.mod_jars.clear();
    h.run_steps(3);
    assert!(!disabled(&h) && h.query_by_label_contains("Reading your mods' blocks").is_none());
}

/// A map whose trees are the game's, grown before Conquest Reforged was
/// loaded: a layer of them grown again in the mod's blocks where it stands,
/// the others as they were, and Undo gives them back.
#[test]
fn a_layer_of_the_games_trees_takes_the_mods_blocks() {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    let doc = &mut h.state_mut().doc;
    let reg = &mut doc.world.registry;
    let install = |reg: &mut massif_core::registry::Registry, name: &str| {
        let s = massif_core::species::find(&reg.species, name).unwrap();
        massif_core::species::install(&s, reg) as usize - 1
    };
    let (oaks, spruces) = (install(reg, "big_oaks"), install(reg, "spruce"));
    let before = reg.objects.clone();
    let layer = reg.object_layers[oaks].clone();
    assert!(crate::populate_ui::in_game_blocks(reg, oaks) && crate::populate_ui::in_game_blocks(reg, spruces));
    let n = crate::populate_ui::conquest_layer(doc, oaks);
    let reg = &doc.world.registry;
    assert_eq!(n, layer.objects.len());
    assert!(!crate::populate_ui::in_game_blocks(reg, oaks), "the oaks are the mod's");
    assert!(crate::populate_ui::in_game_blocks(reg, spruces), "the others stay the game's");
    // The same objects, so that what is painted stands where it did.
    assert_eq!((reg.object_layers[oaks].objects.clone(), reg.objects.len()), (layer.objects.clone(), before.len()));
    let log = |k: u32| reg.objects[k as usize].palette.iter().any(|b| b.starts_with("minecraft:oak_"));
    assert!(layer.objects.iter().all(|o| !log(o.0)), "none of the game's oak");
    let doc = &mut h.state_mut().doc;
    doc.history.undo(&mut doc.world);
    assert_eq!(doc.world.registry.objects[layer.objects[0].0 as usize].palette, before[layer.objects[0].0 as usize].palette);
}

/// What a dense forest of Conquest Reforged costs the 3D View (MASSIF_PERF,
/// MASSIF_CONQUEST_DIR): in it, over it, and flown over, at one and two
/// pixels a point. The best and the middle of the frames: the interface's
/// time, then the graphics card's.
#[test]
fn a_dense_forest_costs() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some(dir) = std::env::var_os("MASSIF_CONQUEST_DIR").map(PathBuf::from) else { return };
    let Some(instance) = massif_assets::instance::with_mod_in(&dir, "conquest").into_iter().next() else { return };
    let out = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let jar = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()).or_else(|| massif_assets::find_jars().into_iter().next()).expect("the game");
    let cat = std::sync::Arc::new(massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap());
    // Woods over all of 1,536 blocks, spruces in the middle, on grass.
    let mut world = generate(&GenParams { tiles_x: 12, tiles_z: 12, landform: massif_core::generate::Landform::Hills, seed: 5, ..GenParams::default() });
    massif_assets::apply_colors(&mut world.registry, &cat);
    let settings = massif_core::populate::Settings { replace: true, ..Default::default() };
    let done = crate::populate_ui::populate(&mut world, 0, &settings, &Default::default(), None, &[], Some(&cat), &Default::default()).expect("populated");
    if let Some(reg) = done.registry {
        world.registry = reg;
    }
    let oaks = world.registry.object_layers.iter().position(|l| l.name == "Oak and birch forest").expect("woods") as u16 + 1;
    let spruce = massif_core::species::find(&world.registry.species, "spruce").expect("a spruce");
    let spruces = massif_core::species::install(&spruce, &mut world.registry);
    let (lo, hi) = world.dims[0].bounds().unwrap();
    let mid = (((lo.x + hi.x + 1) * 64) as f32, ((lo.z + hi.z + 1) * 64) as f32);
    let mut history = massif_core::history::History::new(1);
    history.begin("woods", 0);
    let brush = |radius: f32| massif_core::Brush { radius, profile: massif_core::Profile::Constant, strength: 1.0, ..Default::default() };
    massif_core::ops::paint_objects(&mut history.edit(&mut world, 0), &brush(1200.0), mid.0, mid.1, oaks, 1);
    massif_core::ops::paint_objects(&mut history.edit(&mut world, 0), &brush(300.0), mid.0 + 300.0, mid.1, spruces, 1);
    history.commit();
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.0;
    let say = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        if v.is_empty() { "none".to_owned() } else { format!("{:.1} best, {:.1} middle, {:.1} most", v[0], v[v.len() / 2], v[v.len() - 1]) }
    };
    for ppp in std::env::var("MASSIF_PERF_PPP").map_or(vec![1.0f32, 2.0], |v| vec![v.parse().unwrap()]) {
        let map = world.clone();
        let mut h: Harness<'static, MassifApp> = Harness::builder().with_size(egui::vec2(1600.0, 900.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_eframe(move |cc| {
            theme::install(&cc.egui_ctx);
            MassifApp::for_tests(map)
        });
        h.state_mut().blocks.catalogue = Some(cat.clone());
        h.run_steps(2);
        crate::view3d_models::read(&cat, None);
        h.state_mut().layout.show_side(crate::layout::Side::World);
        h.state_mut().layout.activate(0);
        h.run_steps(2);
        let id = *h.state().maps.keys().next().expect("a map");
        {
            let app = h.state_mut();
            let ws = app.layout.current_mut();
            ws.root.set_editor(id, crate::layout::EditorKind::View3d);
            ws.maximized = Some(id);
        }
        h.run_steps(3);
        h.state_mut().slot3d(id).mode = crate::map_render::MapMode::Terrain;
        h.state_mut().slot3d(id).reduce_while_moving = true;
        h.run_steps(3);
        let ground = massif_core::ops::height_at(h.state().doc.dimension(), 0, mid.0 as i32, mid.1 as i32, massif_core::ops::Surface::Top).unwrap_or(64.0) as f64;
        // Flown over the woods while they are built, models and textures met
        // as they come.
        let built = std::time::Instant::now();
        let mut done = built.elapsed();
        let mut moving = Vec::new();
        for k in 0.. {
            if k < 300 {
                let x = mid.0 as f64 - 450.0 + 3.0 * k as f64;
                h.state_mut().slot3d(id).place(crate::view3d::Camera { target: [x, ground + 12.0, mid.1 as f64], yaw: 0.6, pitch: 0.25, distance: 40.0 });
            }
            let t = std::time::Instant::now();
            h.step();
            if k < 300 {
                moving.push(ms(t));
            }
            let v = h.state_mut().slot3d(id);
            v.wait_frame();
            if v.pending() != 0 || v.is_building() {
                done = built.elapsed();
            } else if k >= 300 && (built.elapsed() - done).as_millis() > 500 {
                break;
            }
            assert!(built.elapsed().as_secs() < 300, "still building");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let over = moving.iter().filter(|t| **t > 16.0).count();
        eprintln!("{ppp}x flown over while built: interface {} ms ({over} frames over 16 ms)", say(&mut moving));
        eprintln!("{ppp}x: whole map built in {:.2} s, {:.0} MB on the graphics card", done.as_secs_f64(), h.state_mut().slot3d(id).gpu_bytes() as f64 / 1e6);
        for (name, target, yaw, pitch, distance) in [
            ("in it", [mid.0 as f64, ground + 9.0, mid.1 as f64], 0.6f32, 0.05f32, 14.0f32),
            ("in the spruces", [mid.0 as f64 + 300.0, ground + 9.0, mid.1 as f64], 0.6, 0.05, 14.0),
            ("over it", [mid.0 as f64, ground + 10.0, mid.1 as f64], 0.6, 0.5, 110.0),
            ("over the spruces", [mid.0 as f64 + 300.0, ground + 10.0, mid.1 as f64], 0.6, 0.5, 110.0),
            ("from high", [mid.0 as f64, ground, mid.1 as f64], 0.6, 0.8, 420.0),
        ] {
            h.state_mut().slot3d(id).place(crate::view3d::Camera { target, yaw, pitch, distance });
            // Still, then sharp again.
            let still = std::time::Instant::now();
            while still.elapsed().as_millis() < 700 {
                h.step();
                h.state_mut().slot3d(id).wait_frame();
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            let (mut cpu, mut gpu) = (Vec::new(), Vec::new());
            for _ in 0..60 {
                h.state_mut().slot3d(id).draw_again();
                let t = std::time::Instant::now();
                h.step();
                cpu.push(ms(t));
                gpu.extend(h.state_mut().slot3d(id).wait_frame());
            }
            eprintln!("{ppp}x {name}: interface {} ms; graphics card {} ms", say(&mut cpu), say(&mut gpu));
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).unwrap();
                let near = h.render().unwrap();
                near.save(dir.join(format!("forest-{}-{ppp}x.png", name.replace(' ', "-")))).unwrap();
                // The same as whole cubes: their mean colour is the models'.
                crate::view3d_cells::ONLY_CUBES.store(true, std::sync::atomic::Ordering::Relaxed);
                h.state_mut().slot3d(id).draw_again();
                h.run_steps(2);
                let far = h.render().unwrap();
                crate::view3d_cells::ONLY_CUBES.store(false, std::sync::atomic::Ordering::Relaxed);
                far.save(dir.join(format!("forest-{}-{ppp}x-cubes.png", name.replace(' ', "-")))).unwrap();
                h.state_mut().slot3d(id).draw_again();
                h.run_steps(2);
                let mean = |img: &image::RgbaImage| {
                    let (w, h) = img.dimensions();
                    let (mut sum, mut n) = ([0.0f64; 3], 0.0);
                    for y in h / 2..h * 9 / 10 {
                        for x in w / 10..w * 9 / 10 {
                            let p = img.get_pixel(x, y);
                            for k in 0..3 {
                                sum[k] += (p[k] as f64 / 255.0).powf(2.2);
                            }
                            n += 1.0;
                        }
                    }
                    sum.map(|s| ((s / n).powf(1.0 / 2.2) * 2550.0).round() / 10.0)
                };
                eprintln!("{ppp}x {name}: mean colour near {:?}, as cubes {:?}", mean(&near), mean(&far));
            }
        }
        // A chunk of the woods changed: built again and drawn, on the
        // interface's thread, as under a brush.
        let mut again = Vec::new();
        for k in 0..12 {
            let tile = massif_core::TilePos::new((mid.0 as i32).div_euclid(128) - 1 - k % 3, (mid.1 as i32).div_euclid(128) - k / 3 % 2);
            h.state_mut().slot3d(id).invalidate(&[tile]);
            let t = std::time::Instant::now();
            h.step();
            again.push(ms(t));
            h.run_steps(3);
        }
        eprintln!("{ppp}x a chunk changed: interface {} ms", say(&mut again));
        // Flown over the woods, low, 3 blocks a frame, from edge to edge.
        let (mut cpu, mut gpu) = (Vec::new(), Vec::new());
        for k in 0..400 {
            let x = mid.0 as f64 - 600.0 + 3.0 * k as f64;
            h.state_mut().slot3d(id).place(crate::view3d::Camera { target: [x, ground + 12.0, mid.1 as f64], yaw: 0.6, pitch: 0.25, distance: 40.0 });
            let t = std::time::Instant::now();
            h.step();
            cpu.push(ms(t));
            gpu.extend(h.state_mut().slot3d(id).wait_frame());
        }
        let over = cpu.iter().filter(|t| **t > 16.0).count();
        eprintln!("{ppp}x flown over: interface {} ms ({over} frames over 16 ms); graphics card {} ms", say(&mut cpu), say(&mut gpu));
    }
}
