//! Dress a cave as a user does it: the tool in hand, a click on a cave the
//! app's own cave layer made, its look shown, changed, then put in the map,
//! undone, changed again. The pictures with MASSIF_SNAPSHOT_DIR, and there
//! `cave-dressed.massif`, the map, for a render of its inside.

use super::tests::{click_on, harness};
use super::*;
use crate::cave_dress::Water;
use egui::PointerButton;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn settle(h: &mut Harness<'_, MassifApp>) {
    let started = std::time::Instant::now();
    let mut calm = 0;
    while calm < 6 {
        h.step();
        let app = h.state();
        calm = if app.tools.cave_dress.busy() || app.tools.cave_dress.plans_busy() || app.view3d.pending() > 0 || app.map_cache.busy() { 0 } else { calm + 1 };
        assert!(started.elapsed().as_secs() < 90, "not settled: {:?}", app.tools.cave_dress);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
}

/// The middle of the largest hall there is, well inside the map: that with the most air within 20 blocks.
fn hall(world: &massif_core::World) -> [i32; 3] {
    let dim = &world.dims[0];
    let mut runs = std::collections::HashMap::<(i32, i32), Vec<(i32, i32)>>::new();
    for t in dim.ground().positions() {
        let Some(stack) = massif_core::TileStack::new(dim, t, false) else { continue };
        let Some(caves) = stack.caves() else { continue };
        let (x, z) = t.origin();
        for c in (0..massif_core::TILE_AREA).filter(|c| c % 4 == 0 && c / 128 % 4 == 0) {
            let air = caves.column(c).iter().filter(|r| r.fill == massif_core::caves::Fill::Air && (r.y1 as f32) < stack.ground().top.get(c) - 6.0);
            runs.insert((x + (c % 128) as i32, z + (c / 128) as i32), air.map(|r| (r.y0 as i32, r.y1 as i32)).collect());
        }
    }
    let mut best = (0, [0; 3]);
    for (&(x, z), here) in runs.iter().filter(|((x, z), _)| (100..412).contains(x) && (100..412).contains(z)) {
        for &(y0, y1) in here {
            let near = (-5..=5).flat_map(|i| (-5..=5).map(move |j| (x + i * 4, z + j * 4)));
            let air = near.filter_map(|p| runs.get(&p)).flatten().map(|r| (r.1.min(y1) - r.0.max(y0)).max(0)).sum::<i32>();
            best = best.max((air, [x, (y0 + y1) / 2, z]));
        }
    }
    best.1
}

#[test]
fn a_cave_picked_is_dressed_shown_first_and_changed() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let mut h = harness(ThemeChoice::Dark);
    h.run_steps(5);
    // (In the game's textures, for the pictures alone.)
    if dir.is_some() && let Some(Ok(cat)) = massif_assets::load_newest() {
        h.state_mut().blocks.catalogue = Some(std::sync::Arc::new(cat));
    }
    let ctx = h.ctx.clone();
    let def = crate::caves::vanilla_layer(&h.state().doc);
    h.state_mut().paint_caves(&ctx, None, def);
    let at = hall(&h.state().doc.world);
    h.state_mut().tools.select(Tool::DressCave);
    let id = h.state().active_map.or_else(|| h.state().maps.keys().next().copied()).expect("a map view");
    {
        let view = h.state_mut().maps.get_mut(&id).unwrap();
        (view.center, view.zoom) = ([at[0] as f64 + 0.5, at[2] as f64 + 0.5], 5.0);
    }
    settle(&mut h);
    assert!(h.state().maps[&id].cut.is_none(), "the caves through the ground, the map not cut");
    if let Some(dir) = &dir {
        h.state_mut().maps.get_mut(&id).unwrap().zoom = 1.4;
        settle(&mut h);
        h.render().unwrap().save(dir.join("cave-dress-bare.png")).unwrap();
        h.state_mut().maps.get_mut(&id).unwrap().zoom = 5.0;
        settle(&mut h);
    }
    let middle = h.state().maps[&id].screen_of(at[0] as f64 + 0.5, at[2] as f64 + 0.5);
    click_on(&mut h, middle, PointerButton::Primary);
    settle(&mut h);
    let shown = |h: &Harness<'_, MassifApp>| h.state().tools.cave_dress.world(&h.state().doc).map(|w| w.dims[0].structures.last().unwrap().clone());
    assert_eq!(h.state().maps[&id].cut, Some(h.state().tools.layer_y), "cut at the cave picked");
    let first = shown(&h).expect("the cave shown dressed");
    assert!(h.state().doc.dimension().structures.is_empty(), "not in the map yet");
    assert!(first.dresses() && first.block_count() > 500);
    // A setting changed: shown so.
    h.state_mut().tools.cave_dress.how.water = Water::Lake;
    settle(&mut h);
    let lake = shown(&h).expect("shown again");
    assert_ne!(lake.sections, first.sections);
    if let Some(dir) = &dir {
        h.render().unwrap().save(dir.join("cave-dress-shown.png")).unwrap();
    }
    // Seen from inside, and left.
    h.get_by_label_contains("See it in 3D").click();
    settle(&mut h);
    assert!(h.state().view3d.walking());
    if let Some(dir) = &dir {
        h.render().unwrap().save(dir.join("cave-dress-in-3d.png")).unwrap();
        if let Some((w, hgt, rgba)) = h.state().view3d.read_back() {
            image::save_buffer(dir.join("cave-in-view.png"), &rgba, w, hgt, image::ColorType::Rgba8).unwrap();
        }
    }
    h.get_by_label_contains("Leave the cave").click();
    settle(&mut h);
    assert!(!h.state().view3d.walking());
    h.get_by_label("Dress it").click();
    settle(&mut h);
    let dressed = h.state().doc.dimension().structures.clone();
    assert_eq!((dressed.len(), &dressed[0].sections), (1, &lake.sections), "what was shown is what is done");
    assert_eq!(h.state().doc.history.undo_label(), Some("Dress a cave"));
    let save = |h: &mut Harness<'_, MassifApp>, name: &str| {
        if let Some(dir) = &dir {
            massif_format::save(&h.state_mut().doc.world.snapshot(), &dir.join(name)).unwrap();
        }
    };
    save(&mut h, "cave-dressed.massif");
    // Saved and opened again: the same blocks, and the settings with them.
    let file = std::env::temp_dir().join(format!("massif-cave-dressed-{}.massif", std::process::id()));
    massif_format::save(&h.state_mut().doc.world.snapshot(), &file).unwrap();
    let opened = massif_format::load(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(opened.dims[0].structures, dressed);
    assert!(opened.dims[0].structures[0].dresses() && opened.dims[0].structures[0].recipe.is_some());
    // Changed: the same cave, still dressed once.
    h.state_mut().tools.cave_dress.how.look = "dripstone".into();
    settle(&mut h);
    h.get_by_label("Dress it again").click();
    settle(&mut h);
    let changed = h.state().doc.dimension().structures.clone();
    assert_eq!((changed.len(), changed[0].name.as_str()), (1, "Dripstone cave"));
    save(&mut h, "cave-dripstone.massif");
    // Another click in it, another tool in between: its settings come back.
    h.state_mut().tools.select(Tool::Raise);
    h.run_steps(3);
    h.state_mut().tools.cave_dress.how = Default::default();
    h.state_mut().tools.select(Tool::DressCave);
    h.run_steps(3);
    click_on(&mut h, middle, PointerButton::Primary);
    settle(&mut h);
    assert_eq!((h.state().tools.cave_dress.how.look.as_str(), h.state().tools.cave_dress.how.water), ("dripstone", Water::Lake));
    assert!(shown(&h).is_none(), "nothing to show: it is so already");
    // One undo each.
    h.state_mut().undo(&ctx);
    h.run_steps(3);
    assert_eq!(h.state().doc.dimension().structures[0].name, "Lush cave");
    h.state_mut().undo(&ctx);
    h.run_steps(3);
    assert!(h.state().doc.dimension().structures.is_empty());
}
