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
        calm = if app.tools.cave_dress.busy() || app.tools.cave_dress.plans_busy() || app.layout.current().shows(EditorKind::View3d) && app.view3d.pending() > 0 || app.map_cache.busy() { 0 } else { calm + 1 };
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
    assert!(h.state().maps[&id].cut.is_none(), "the land still in sight around it");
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
    h.get_by_label("Put it in the map").click();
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

/// Dry land far from the edges, with land around it.
fn dry_land(h: &Harness<'_, MassifApp>) -> (i32, i32) {
    let doc = &h.state().doc;
    let high = |x: i32, z: i32| crate::tools::probe(doc, x, z).filter(|p| p.fluid == massif_core::NO_FLUID).map_or(0.0, |p| p.height);
    let all = (-200..200).step_by(16).flat_map(|x| (-200..200).step_by(16).map(move |z| (x, z)));
    all.max_by_key(|&(x, z)| ([(0, 0), (30, 0), (-30, 0), (0, 30), (0, -30)].iter().map(|d| high(x + d.0, z + d.1) as i32).min(), x, z)).unwrap()
}

fn workspace(h: &mut Harness<'_, MassifApp>, name: &str) {
    let k = h.state().layout.workspaces.iter().position(|w| w.name == name).expect("the workspace");
    h.state_mut().layout.activate(k);
}

fn textures(h: &mut Harness<'_, MassifApp>, dir: &Option<PathBuf>) {
    if dir.is_some() && let Some(Ok(cat)) = massif_assets::load_newest() {
        h.state_mut().blocks.catalogue = Some(std::sync::Arc::new(cat));
    }
}

fn said(h: &Harness<'_, MassifApp>) -> String {
    h.state().status.as_ref().map(|s| s.text.clone()).unwrap_or_default()
}

/// A map without a cave, as a new user has it: the tool says so under the
/// pointer, a click makes one, its size and its look change it, a 3D view
/// opens to see it where there was none, and it goes into the map with what
/// dresses it in one step to undo.
#[test]
fn a_map_without_caves_gets_one_from_a_click() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let mut h = harness(ThemeChoice::Dark);
    h.set_size(vec2(1600.0, 900.0));
    h.run_steps(5);
    textures(&mut h, &dir);
    let ctx = h.ctx.clone();
    workspace(&mut h, "Painting");
    h.state_mut().tools.select(Tool::DressCave);
    h.run_steps(5);
    let at = dry_land(&h);
    let id = h.state().active_map.filter(|id| h.state().layout.current().root.editor_of(*id) == Some(EditorKind::Map)).or_else(|| {
        let mut areas = Vec::new();
        h.state().layout.current().root.areas(&mut areas);
        areas.iter().find(|a| a.1 == EditorKind::Map).map(|a| a.0)
    }).expect("a map view");
    {
        let view = h.state_mut().maps.get_mut(&id).unwrap();
        (view.center, view.zoom) = ([at.0 as f64 + 0.5, at.1 as f64 + 0.5], 3.0);
    }
    let shot = |h: &mut Harness<'_, MassifApp>, name: &str| {
        if let Some(dir) = &dir {
            h.render().unwrap().save(dir.join(format!("cave-steps-{name}.png"))).unwrap();
        }
    };
    settle(&mut h);
    let middle = h.state().maps[&id].screen_of(at.0 as f64 + 0.5, at.1 as f64 + 0.5);
    h.event(egui::Event::PointerMoved(middle));
    settle(&mut h);
    assert_eq!(h.state().tools.cave_dress.click_does((at.0, at.1)), Some("No cave here. Click: make one"));
    shot(&mut h, "1-pick");
    let beside = |h: &mut Harness<'_, MassifApp>| {
        let p = h.state().maps[&id].screen_of(at.0 as f64 - 60.0, at.1 as f64 + 0.5) * h.ctx.pixels_per_point();
        h.render().unwrap().get_pixel(p.x as u32, p.y as u32).0
    };
    let light = |c: [u8; 4]| c[..3].iter().map(|&v| v as u32).sum::<u32>();
    let land = beside(&mut h);
    // Told not to, it makes none and says how to have one.
    h.state_mut().tools.cave_dress.making.on = false;
    click_on(&mut h, middle, PointerButton::Primary);
    settle(&mut h);
    assert!(!h.state().tools.cave_dress.picked() && said(&h).contains("Make one where there is none"), "{}", said(&h));
    h.state_mut().tools.cave_dress.making.on = true;
    // One is made.
    click_on(&mut h, middle, PointerButton::Primary);
    settle(&mut h);
    assert!(said(&h).contains("A new cave under here"), "{}", said(&h));
    let shown = |h: &Harness<'_, MassifApp>| h.state().tools.cave_dress.world(&h.state().doc).map(|w| (w.dims[0].structures.last().unwrap().clone(), w.dims[0].voxels.encode()));
    let first = shown(&h).expect("the cave shown");
    let bare = h.state().doc.dimension().voxels.encode();
    assert!(first.0.block_count() > 1000 && first.1 != bare, "dug and dressed");
    assert!(h.state().doc.dimension().structures.is_empty() && h.state().doc.history.undo_label().is_none(), "not in the map yet");
    assert!(h.state().maps[&id].cut.is_none(), "the land still in sight around it");
    // The land beside it is dimmed, not gone.
    let dimmed = beside(&mut h);
    assert!(dimmed[1] > dimmed[2] + 10 && light(dimmed) < light(land) * 3 / 4 && light(dimmed) > light(land) / 4, "{land:?} then {dimmed:?}");
    shot(&mut h, "2-made");
    // Larger, by the panel: another cave under the same point.
    h.get_by_label("Large").click();
    settle(&mut h);
    let large = shown(&h).expect("the large one");
    assert!(large.0.block_count() > first.0.block_count() * 3 / 2, "{} and {}", large.0.block_count(), first.0.block_count());
    h.get_by_label("Medium").click();
    settle(&mut h);
    h.get_by_label("Dripstone").click();
    settle(&mut h);
    shot(&mut h, "3-dripstone");
    h.get_by_label("Lush").click();
    // The rest is folded.
    assert!(h.query_by_label("Lake").is_none());
    h.get_by_label("More").click();
    settle(&mut h);
    shot(&mut h, "3-more");
    h.get_by_label("Lake").click();
    settle(&mut h);
    h.get_by_label("More").click();
    settle(&mut h);
    let wanted = shown(&h).expect("with a lake");
    shot(&mut h, "3-look");
    // Seen in 3D, in a workspace that has no 3D view.
    assert!(!h.state().layout.current().shows(EditorKind::View3d));
    h.get_by_label_contains("See it in 3D").click();
    settle(&mut h);
    assert!(h.state().layout.current().shows(EditorKind::View3d) && h.state().tools.cave_dress.inside, "a 3D view opened in it");
    shot(&mut h, "4-in-3d");
    if let Some(dir) = &dir
        && let Some((w, hgt, rgba)) = h.state().view3d.read_back()
    {
        image::save_buffer(dir.join("cave-steps-4-view.png"), &rgba, w, hgt, image::ColorType::Rgba8).unwrap();
    }
    h.get_by_label_contains("Leave the cave").click();
    settle(&mut h);
    assert!(!h.state().tools.cave_dress.inside);
    // In the map as shown, in one step.
    h.get_by_label("Put it in the map").click();
    settle(&mut h);
    let now = |h: &Harness<'_, MassifApp>| (h.state().doc.dimension().structures.len(), h.state().doc.dimension().voxels.encode());
    assert_eq!(now(&h), (1, wanted.1.clone()), "the cave shown is the one dug");
    assert_eq!(h.state().doc.dimension().structures[0].sections, wanted.0.sections);
    assert_eq!(h.state().doc.history.undo_label(), Some("Make a cave"));
    shot(&mut h, "5-done");
    assert!(h.query_by_label_contains("dig an entrance").is_some(), "how to get in");
    let after = beside(&mut h);
    assert!(light(after) > light(dimmed) * 5 / 4, "the map as it was: {after:?}");
    if let Some(dir) = &dir {
        massif_format::save(&h.state_mut().doc.world.snapshot(), &dir.join("cave-made.massif")).unwrap();
    }
    h.state_mut().undo(&ctx);
    h.run_steps(3);
    assert_eq!(now(&h), (0, bare), "one undo takes it all back");
    assert!(h.state().doc.history.undo_label().is_none());
    // At the very edge of the map there is no room: said, not made.
    let b = h.state().doc.dimension().ground().bounds().unwrap();
    let edge = b.0.origin();
    let doc = &h.state().doc;
    let mut tools = crate::tools::ToolState::default();
    let why = crate::cave_dress::click(doc, &mut tools, edge.0, edge.1, false);
    assert!(why.is_some_and(|w| w.contains("edge of the map")) && !tools.cave_dress.picked());
}

/// In 3D Sculpt a click on the land makes a cave under it as on the map, the
/// right button lets it go, both say so; and the Caves tool, which painted
/// nothing with no layer chosen, makes its first layer.
#[test]
fn the_cave_tools_work_in_3d_sculpt() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let mut h = harness(ThemeChoice::Dark);
    h.set_size(vec2(1600.0, 900.0));
    h.run_steps(5);
    textures(&mut h, &dir);
    workspace(&mut h, "3D Sculpt");
    h.state_mut().tools.select(Tool::DressCave);
    h.run_steps(5);
    let at = dry_land(&h);
    let top = crate::tools::probe(&h.state().doc, at.0, at.1).unwrap().height as f64;
    h.state_mut().sculpt3d.camera = crate::view3d::Camera { target: [at.0 as f64 + 0.5, top, at.1 as f64 + 0.5], yaw: 0.65, pitch: 0.7, distance: 120.0 };
    let settled = |h: &mut Harness<'_, MassifApp>| {
        for _ in 0..400 {
            h.step();
            if h.state().sculpt3d.pending() == 0 && !h.state().tools.cave_dress.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        h.run_steps(5);
    };
    settled(&mut h);
    let areas: Vec<(AreaId, Rect)> = h.ctx.data(|d| d.get_temp(Id::unique("massif areas"))).unwrap();
    let view = areas.into_iter().find(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(EditorKind::Sculpt3d)).map(|(_, r)| r).unwrap();
    // The right button first: why nothing comes of it.
    click_on(&mut h, view.center(), PointerButton::Secondary);
    assert!(said(&h).contains("The left button picks a cave"), "{}", said(&h));
    click_on(&mut h, view.center(), PointerButton::Primary);
    settled(&mut h);
    assert!(said(&h).contains("A new cave under here"), "{}", said(&h));
    assert!(h.state().tools.cave_dress.world(&h.state().doc).is_some(), "shown");
    if let Some(dir) = &dir {
        h.render().unwrap().save(dir.join("cave-steps-sculpt-1.png")).unwrap();
    }
    h.get_by_label_contains("See it in 3D").click();
    settled(&mut h);
    assert!(h.state().sculpt3d.walking(), "in it, in the view that is there");
    if let Some(dir) = &dir {
        h.render().unwrap().save(dir.join("cave-steps-sculpt-2.png")).unwrap();
    }
    h.get_by_label("Put it in the map").click();
    settled(&mut h);
    assert_eq!(h.state().doc.dimension().structures.len(), 1);
    // Its wall pointed at from inside: that cave, to change it.
    let mut tools = crate::tools::ToolState::default();
    let doc = &h.state().doc;
    let s = doc.dimension().structures[0].clone();
    let air = massif_core::rock::dress::here::tallest(doc.dimension(), (s.min[0] + s.max[0]) / 2, (s.min[2] + s.max[2]) / 2, 8).unwrap();
    let wall = (1..80).find(|k| massif_core::rock::dress::here::beside(doc.dimension(), [air[0] + k, air[1], air[2]], 0).is_none()).unwrap();
    let note = crate::cave_dress::click_3d(doc, &mut tools, [(air[0] + wall) as f32 + 0.5, air[1] as f32 + 0.5, air[2] as f32 + 0.5], false);
    assert!(tools.cave_dress.picked() && note.is_some_and(|n| n.contains("Cave picked")));
    h.get_by_label_contains("Leave the cave").click();
    settled(&mut h);
    // The Caves tool with no layer: it painted nothing and said nothing.
    h.state_mut().sculpt3d.camera = crate::view3d::Camera { target: [at.0 as f64 + 0.5, top, at.1 as f64 + 0.5], yaw: 0.65, pitch: 0.7, distance: 120.0 };
    h.state_mut().tools.select(Tool::Caves);
    settled(&mut h);
    assert_eq!((h.state().tools.cave_layer, h.state().doc.dimension().caves.defs().len()), (0, 0));
    click_on(&mut h, view.center(), PointerButton::Primary);
    settled(&mut h);
    assert!(said(&h).contains("A cave layer made"), "{}", said(&h));
    let ground = h.state().doc.dimension().ground();
    let painted: usize = ground.positions().filter_map(|t| ground.view(t)).map(|t| (0..massif_core::TILE_AREA).filter(|&c| t.caves.get(c) == 1).count()).sum();
    assert!(painted > 20, "{painted} columns painted");
}
