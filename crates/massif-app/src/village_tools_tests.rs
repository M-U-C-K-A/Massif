//! The tools for what is built — Structures, Villages, Selection — with
//! all their settings in Tool Settings, as a user drives them; rendered
//! with MASSIF_SNAPSHOT_DIR on a wooded map in the game's own textures,
//! 16:9 (MASSIF_SNAPSHOT_LANG=fr for another language).

use super::settlements_tests::{app, builtin_packs_dir, click, new_village_of, settle_jobs, settlements, zoom};
use super::*;
use crate::tools::Tool;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::settlements::Item;

fn shots() -> Option<PathBuf> {
    std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("village-tools"))
}

fn save(h: &mut Harness<'_, MassifApp>, name: &str) {
    let Some(dir) = shots() else { return };
    // The previews and the 3D View's tiles are drawn off the interface's
    // thread: some time to come.
    for _ in 0..120 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    std::fs::create_dir_all(&dir).unwrap();
    h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
}

/// A map of wooded hills in True Colour, the blocks of the game read.
pub(super) fn wooded(size: egui::Vec2) -> Harness<'static, MassifApp> {
    builtin_packs_dir();
    if std::env::var("MASSIF_SNAPSHOT_LANG").is_ok_and(|l| l == "fr") {
        crate::i18n::set_language(crate::i18n::Language::French);
    }
    let mut h = app(Tool::PaintTerrain);
    h.set_size(size);
    if shots().is_some() {
        let ctx = h.ctx.clone();
        h.state_mut().blocks.load(&ctx, None, Vec::new());
        let started = std::time::Instant::now();
        while h.state().blocks.catalogue.is_none() {
            assert!(started.elapsed().as_secs() < 90, "the blocks did not load: {:?}", h.state().blocks.error);
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, relief: 120.0, feature_size: 90.0, seed: 7, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        let doc = &mut app.doc;
        let reg = doc.world.registry.clone();
        let sea = doc.world.meta.sea_level;
        doc.history.begin("Populate", doc.dim);
        let laid = massif_core::populate::lay(&mut doc.history.edit(&mut doc.world, 0), &reg, &massif_core::auto::AutoRules::default(), sea, &massif_core::populate::Settings::default(), None, &Default::default());
        doc.commit();
        if let Some(r) = laid.registry {
            doc.world.registry = r;
        }
        for m in app.maps.values_mut() {
            m.mode = crate::map_render::MapMode::TrueColour;
        }
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    h.run_steps(5);
    zoom(&mut h, 2.4, [230.0, 250.0]);
    h
}

/// The Villages tool taken on a plain map, as a user has it: "Build as you
/// draw" on.
fn ready() -> Harness<'static, MassifApp> {
    builtin_packs_dir();
    let mut h = app(Tool::PaintTerrain);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.state_mut().tools.settle.live = true;
    h.state_mut().tools.select(Tool::Villages);
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h
}

fn undo(h: &mut Harness<'_, MassifApp>) {
    let app = h.state_mut();
    app.doc.undo();
    h.run_steps(3);
}

fn standing(h: &Harness<'_, MassifApp>) -> usize {
    h.state().doc.dimension().structures.len()
}

/// The tool taken, one click on the map: a village stands. The click and
/// its build are one step to undo; nothing is left in hand, so that the
/// next click draws nothing.
#[test]
fn a_click_on_the_map_builds_a_village() {
    let mut h = ready();
    assert_eq!(h.state().tools.settle.step.as_deref(), Some("square"), "the pack's first step in hand");
    assert!(settlements(&h).villages.is_empty());
    click(&mut h, 230.0, 250.0);
    settle_jobs(&mut h, 120);
    let s = settlements(&h);
    let v = &s.villages[0];
    assert!(v.built && !v.to_rebuild());
    assert!(s.buildings.iter().filter(|b| b.village == Some(v.id)).count() >= 5, "{} buildings", s.buildings.len());
    assert_eq!((h.state().tools.settle.active, h.state().tools.settle.step.clone()), (Some(v.id), None));
    // A click on free land draws nothing.
    let marks = v.marks.clone();
    click(&mut h, 40.0, 40.0);
    assert_eq!((settlements(&h).villages.len(), settlements(&h).villages[0].marks.clone()), (1, marks));
    undo(&mut h);
    assert!(settlements(&h).villages.is_empty() && standing(&h) == 0, "one step to undo");
    settle_jobs(&mut h, 30);
    assert_eq!(standing(&h), 0, "and not built again");
    assert_eq!(h.state().tools.settle.step.as_deref(), Some("square"), "ready for another");
}

/// A setting changed in Tool Settings builds the village again, one step to
/// undo with it; with "Build as you draw" off it waits for the button.
#[test]
fn a_setting_changed_builds_the_village_again() {
    let mut h = ready();
    click(&mut h, 230.0, 250.0);
    settle_jobs(&mut h, 120);
    let wealth = |h: &Harness<'_, MassifApp>| settlements(h).villages[0].settings.wealth;
    let rich = tr!("Rich");
    let of = settlements(&h).villages[0].palette.clone();
    assert!(of.is_some());
    let built = standing(&h);
    h.get_by_label(rich).scroll_to_me();
    h.run_steps(30);
    h.get_by_label(rich).click();
    h.run_steps(3);
    settle_jobs(&mut h, 120);
    assert_eq!(wealth(&h), Some(0.7));
    assert_eq!(settlements(&h).villages[0].palette, of, "its land has the stone it had");
    assert!(!settlements(&h).villages[0].to_rebuild(), "built again");
    undo(&mut h);
    assert_eq!(wealth(&h), None);
    assert!(settlements(&h).villages[0].built && !settlements(&h).villages[0].to_rebuild(), "as it was built");
    assert_eq!(standing(&h), built);
    h.state_mut().tools.settle.live = false;
    h.get_by_label(rich).click();
    h.run_steps(3);
    settle_jobs(&mut h, 30);
    assert!(settlements(&h).villages[0].to_rebuild(), "waits for Build");
}

/// With no step in hand, a click on a village makes it the one worked on;
/// Esc puts a step down.
#[test]
fn a_click_on_a_village_works_on_it() {
    let mut h = ready();
    h.state_mut().tools.settle.live = false;
    zoom(&mut h, 1.0, [260.0, 260.0]);
    click(&mut h, 130.0, 250.0);
    new_village_of(&mut h, "Japanese");
    click(&mut h, 390.0, 250.0);
    h.run_steps(3);
    let ids: Vec<_> = settlements(&h).villages.iter().map(|v| v.id).collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(h.state().tools.settle.active, Some(ids[1]));
    assert!(h.state().tools.settle.step.is_some(), "with the build by hand, the next step is in hand");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.step, None);
    click(&mut h, 130.0, 250.0);
    assert_eq!(h.state().tools.settle.active, Some(ids[0]));
    assert_eq!(h.state().tools.settle.village_pack, crate::settlements_ui::MEDIEVAL_PACK);
}

/// Structures, Villages and Selection stand together in the Tools panel,
/// once each; the tools before them lead to them.
#[test]
fn three_tools_for_what_is_built() {
    let group = Tool::GROUPS.iter().find(|g| g.0 == "Buildings").unwrap();
    assert_eq!(group.2, [Tool::Structure, Tool::Villages, Tool::Selection]);
    let all: Vec<Tool> = Tool::GROUPS.iter().flat_map(|g| g.2.iter().copied()).collect();
    for t in group.2 {
        assert_eq!(all.iter().filter(|a| *a == t).count(), 1, "{t:?}");
    }
    assert!(!all.contains(&Tool::Building));
    let mut tools = crate::tools::ToolState::default();
    for (old, new) in [(Tool::Building, Tool::Selection), (Tool::BuildingPlace, Tool::Selection), (Tool::VillagePlan, Tool::Villages), (Tool::Village, Tool::Structure)] {
        tools.select(old);
        assert_eq!(tools.tool, new, "{old:?}");
    }
}

/// With nothing selected, the Selection tool lists what stands on the map:
/// a village folded over its buildings.
#[test]
fn the_selection_tool_lists_what_stands_on_the_map() {
    let mut h = ready();
    click(&mut h, 230.0, 250.0);
    settle_jobs(&mut h, 120);
    let v = settlements(&h).villages[0].clone();
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    h.run_steps(3);
    let church = settlements(&h).buildings.iter().find(|b| b.village == Some(v.id) && !b.name.is_empty()).unwrap().name.clone();
    assert_eq!(h.query_all_by_label(&church).count(), 0, "folded");
    let row = h.get_by_label(&v.name).rect();
    super::tests::click_on(&mut h, row.left_center() + egui::vec2(10.0, 0.0), egui::PointerButton::Primary);
    h.run_steps(3);
    assert!(h.query_all_by_label(&church).count() > 0, "unfolded");
    assert!(h.state().tools.settle.selected.is_empty());
    h.get_by_label(&v.name).click();
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.selected, vec![Item::Village(v.id)]);
}

/// The three tools in pictures.
#[test]
fn the_tools_in_pictures() {
    if shots().is_none() {
        return;
    }
    let mut h = wooded(egui::vec2(1600.0, 900.0));
    h.state_mut().tools.settle.live = true;
    h.state_mut().tools.select(Tool::Structure);
    h.run_steps(5);
    save(&mut h, "after-1-structures");
    h.state_mut().tools.select(Tool::Villages);
    h.run_steps(5);
    save(&mut h, "after-2-villages-new");
    zoom(&mut h, 2.4, [230.0, 250.0]);
    click(&mut h, 230.0, 250.0);
    settle_jobs(&mut h, 120);
    let vid = settlements(&h).villages[0].id;
    save(&mut h, "after-3-village-built");
    // A road being drawn: its step in hand, two points clicked.
    h.state_mut().tools.settle.step = Some("main_road".into());
    h.run_steps(2);
    click(&mut h, 130.0, 290.0);
    click(&mut h, 200.0, 262.0);
    let at = h.state().maps.values().next().unwrap().screen_of(300.0, 230.0);
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(3);
    save(&mut h, "after-4-road-being-drawn");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    h.run_steps(3);
    // An igloo beside the village, placed as one structure, and the village
    // unfolded.
    h.state_mut().tools.select(Tool::Structure);
    h.state_mut().tools.structure.kind = "igloo".into();
    h.run_steps(2);
    click(&mut h, 345.0, 205.0);
    settle_jobs(&mut h, 60);
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.structure.selected = None;
    h.state_mut().tools.settle.selected.clear();
    h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("village unfolded", vid)), true));
    h.run_steps(3);
    save(&mut h, "after-5-selection-list");
    let b = settlements(&h).buildings.iter().find(|b| b.village == Some(vid) && b.model.is_none()).map(|b| b.id).expect("a house of cells");
    h.state_mut().tools.settle.selected = vec![Item::Building(b)];
    h.run_steps(3);
    save(&mut h, "after-6-building-selected");
    if let Some(b) = settlements(&h).buildings.iter().find(|b| b.village == Some(vid) && b.model.is_some() && !b.name.is_empty()).map(|b| b.id) {
        h.state_mut().tools.settle.selected = vec![Item::Building(b)];
        h.run_steps(3);
        save(&mut h, "after-12-hand-built");
    }
    h.state_mut().tools.select(Tool::Villages);
    h.state_mut().tools.settle.active = Some(vid);
    h.event(egui::Event::PointerGone);
    h.set_size(egui::vec2(1120.0, 630.0));
    h.run_steps(5);
    save(&mut h, "after-7-narrow");
}

/// The walls drawn on the map, for a pack whose layout has them: the Walls
/// setting says so.
#[test]
fn drawn_walls_in_pictures() {
    use massif_core::settlements::{Mark, Shape};
    let mut h = if shots().is_some() { wooded(egui::vec2(1600.0, 900.0)) } else { ready() };
    h.state_mut().tools.settle.live = false;
    h.state_mut().tools.select(Tool::Villages);
    let dir = std::env::temp_dir().join(format!("massif-drawn-walls-{}", std::process::id()));
    let pack = format!("folder:{}", massif_structures::village::testpack::write_example_pack(&dir).unwrap().display());
    crate::settlements_ui::theme_of(&mut h.state_mut().tools, &pack);
    zoom(&mut h, 2.4, [230.0, 250.0]);
    click(&mut h, 200.0, 250.0);
    let mut s = settlements(&h);
    let id = s.villages[0].id;
    s.villages[0].pack = Some(pack);
    s.villages[0].marks = vec![Mark { step: "main_roads".into(), shape: Shape::Line(vec![[150, 262], [230, 250], [320, 240]]) }, Mark { step: "walls".into(), shape: Shape::Line(vec![[165, 195], [290, 190], [312, 250], [285, 312], [175, 306], [148, 250]]) }];
    crate::settlements_ui::commit(&mut h.state_mut().doc, "marks", s);
    h.state_mut().tools.settle.active = Some(id);
    h.state_mut().tools.settle.step = None;
    h.run_steps(5);
    let walls = tr!("Drawn on the map");
    assert!(h.query_by_label(walls).is_some(), "{:?}", settlements(&h).villages[0]);
    h.get_by_label(walls).scroll_to_me();
    h.run_steps(30);
    if shots().is_some() {
        save(&mut h, "after-13-drawn-walls");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same village poor and rich, from the same draw, in the 3D View.
#[test]
fn wealth_in_pictures() {
    if shots().is_none() {
        return;
    }
    let mut h = ready();
    let ctx = h.ctx.clone();
    h.set_size(egui::vec2(1600.0, 900.0));
    h.state_mut().blocks.load(&ctx, None, Vec::new());
    let started = std::time::Instant::now();
    while h.state().blocks.catalogue.is_none() {
        assert!(started.elapsed().as_secs() < 90, "the blocks did not load");
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    crate::view3d_models::read(&h.state().blocks.catalogue.clone().unwrap(), None);
    h.state_mut().tools.settle.live = false;
    click(&mut h, 230.0, 250.0);
    h.event(egui::Event::PointerGone);
    h.run_steps(3);
    for (wealth, name) in [(-0.7, "poor"), (0.7, "rich")] {
        let mut s = settlements(&h);
        s.villages[0].settings.wealth = Some(wealth);
        s.villages[0].settings.buildings = Some(24);
        let id = s.villages[0].id;
        crate::settlements_ui::commit(&mut h.state_mut().doc, "wealth", s);
        super::village_links_tests::build_all(&mut h, Some(crate::settlements_ui::LAND), &[id]);
        let s = settlements(&h);
        let own: Vec<_> = s.buildings.iter().filter(|b| b.village == Some(id) && !b.cells.is_empty()).collect();
        let ground: usize = own.iter().map(|b| b.cells.iter().filter(|c| c.at[1] == 0).count()).sum();
        eprintln!("{name}: {} houses, {ground} cells on the ground, {} with a storey", own.len(), own.iter().filter(|b| b.cells.iter().any(|c| c.at[1] == 1)).count());
        for _ in 0..2 {
            super::village_links_tests::look(&mut h, [252.0, 292.0], 6.0, 62.0, 0.42, 2.6, &format!("wealth-{name}"));
        }
    }
}

/// The new village's page and a village's settings with Conquest Reforged
/// read (`MASSIF_CONQUEST_DIR`).
#[test]
fn a_mods_villages_in_pictures() {
    let Some(files) = std::env::var_os("MASSIF_CONQUEST_DIR").and_then(|d| Some(massif_assets::instance::with_mod_in(std::path::Path::new(&d), "conquest").into_iter().next()?.files())) else {
        eprintln!("needs MASSIF_CONQUEST_DIR=<a Conquest Reforged instance>: skipping");
        return;
    };
    let mut h = wooded(egui::vec2(1600.0, 900.0));
    let ctx = h.ctx.clone();
    h.state_mut().settings.mod_jars = files.clone();
    h.state_mut().blocks.load(&ctx, None, files);
    let started = std::time::Instant::now();
    h.step();
    while h.state().blocks.is_loading() {
        assert!(started.elapsed().as_secs() < 180, "the blocks did not load: {:?}", h.state().blocks.error);
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.state_mut().tools.settle.live = true;
    h.state_mut().tools.select(Tool::Villages);
    h.run_steps(5);
    h.state_mut().tools.settle.modded = Some("conquest".into());
    h.run_steps(20);
    if shots().is_some() {
        save(&mut h, "after-8-conquest-new");
    }
    new_village_of(&mut h, tr!("Desert"));
    h.run_steps(20);
    if shots().is_some() {
        save(&mut h, "after-9-desert-new");
    }
    zoom(&mut h, 2.4, [230.0, 250.0]);
    click(&mut h, 230.0, 250.0);
    settle_jobs(&mut h, 240);
    let s = settlements(&h);
    let v = &s.villages[0];
    assert!(v.built && v.settings.modded.as_deref() == Some("conquest") && v.settings.materials.is_some());
    assert!(s.buildings.iter().filter(|b| massif_core::facade_house::style(b).is_some()).count() > 5);
    let whole = s.buildings.iter().find(|b| crate::designer_blocks::drawn_whole(b)).map(|b| b.id);
    if shots().is_some() {
        save(&mut h, "after-10-desert-built");
        if let Some(b) = whole {
            h.state_mut().tools.select(Tool::Selection);
            h.state_mut().tools.settle.selected = vec![Item::Building(b)];
            h.run_steps(5);
            save(&mut h, "after-11-drawn-whole");
        }
    }
}
