//! The Village, Building and Selection tools (1.6, a preview), as a user
//! drives them: a village drawn with its districts, buildings placed and
//! walls laid, a selection moved, turned, spread, copied, pasted and
//! deleted, each as one step to undo; the Building Designer, the Asset
//! Library's Villages tab and the 3D view's volumes. With
//! MASSIF_SNAPSHOT_DIR, each is rendered (MASSIF_SNAPSHOT_PPP=2 for a
//! Retina screen).

use super::tests::harness_with;
use super::*;
use egui::{Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::settlements::Item;

fn ppp() -> f32 {
    std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0)
}

fn save(h: &mut Harness<'_, MassifApp>, name: &str) {
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("villages-ui")) {
        std::fs::create_dir_all(&dir).unwrap();
        let ppp = h.ctx.pixels_per_point();
        h.render().unwrap().save(dir.join(format!("{name}-{ppp}x.png"))).unwrap();
    }
}

/// The whole app on a map of gentle hills, `tool` in hand, the map at
/// `(200, 200)`.
pub(super) fn app(tool: Tool) -> Harness<'static, MassifApp> {
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(tool);
        // Built when a test asks for it (`village_tools_tests` has Build as
        // you draw).
        app.tools.settle.live = false;
        // The Village and Building tools' gestures, under the hood: the
        // Tools panel no longer shows them, but they still make the
        // villages, districts and buildings these tests start from.
        if matches!(tool, Tool::VillagePlan | Tool::BuildingPlace) {
            app.tools.tool = tool;
        }
    }
    h.run_steps(5);
    zoom(&mut h, 3.0, [200.0, 200.0]);
    h
}

/// The map at `zoom`, centred on `centre`.
pub(super) fn zoom(h: &mut Harness<'_, MassifApp>, zoom: f32, centre: [f64; 2]) {
    for _ in 0..2 {
        let m = h.state_mut().maps.values_mut().next().unwrap();
        m.zoom = zoom;
        m.center = centre;
        h.run_steps(2);
    }
}

fn screen_of(h: &Harness<'_, MassifApp>, x: f64, z: f64) -> Pos2 {
    h.state().maps.values().next().expect("a map").screen_of(x, z)
}

fn press(h: &mut Harness<'_, MassifApp>, p: Pos2, pressed: bool, modifiers: Modifiers) {
    h.event(egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers });
    h.step();
}

/// A drag on the map from `(x0, z0)` to `(x1, z1)`.
pub(super) fn drag(h: &mut Harness<'_, MassifApp>, from: (f64, f64), to: (f64, f64)) {
    let a = screen_of(h, from.0, from.1);
    h.event(egui::Event::PointerMoved(a));
    h.step();
    press(h, a, true, Modifiers::NONE);
    for k in 1..=6 {
        let t = k as f64 / 6.0;
        h.event(egui::Event::PointerMoved(screen_of(h, from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)));
        h.step();
    }
    let b = screen_of(h, to.0, to.1);
    press(h, b, false, Modifiers::NONE);
    h.run_steps(2);
}

pub(super) fn click(h: &mut Harness<'_, MassifApp>, x: f64, z: f64) {
    let p = screen_of(h, x, z);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    super::tests::click_on(h, p, PointerButton::Primary);
    h.run_steps(2);
}

pub(super) fn key(h: &mut Harness<'_, MassifApp>, k: egui::Key) {
    h.event(egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.event(egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

pub(super) fn settlements(h: &Harness<'_, MassifApp>) -> massif_core::settlements::Settlements {
    (*h.state().doc.dimension().settlements).clone()
}

/// A village of `(150, 150)`–`(250, 250)` with a district in its north
/// west quarter, drawn with the Village tool.
fn village(h: &mut Harness<'_, MassifApp>) {
    h.state_mut().tools.tool = Tool::VillagePlan;
    h.step();
    drag(h, (150.0, 150.0), (250.0, 250.0));
    h.state_mut().tools.settle.draws = crate::settlements_ui::Draws::District;
    drag(h, (155.0, 155.0), (198.0, 198.0));
}

#[test]
fn a_village_its_district_and_its_buildings_make_a_tree() {
    let mut h = app(Tool::VillagePlan);
    let steps = h.state().doc.history.undo_count();
    village(&mut h);
    let s = settlements(&h);
    assert_eq!(s.villages.len(), 1, "one village drawn");
    assert_eq!(s.villages[0].districts.len(), 1, "one district in it");
    assert_eq!(h.state().doc.history.undo_count(), steps + 2, "a step each");
    // Buildings: one in the district, one elsewhere in the village, one
    // outside it.
    h.state_mut().tools.tool = Tool::BuildingPlace;
    h.step();
    click(&mut h, 175.0, 175.0);
    click(&mut h, 225.0, 225.0);
    click(&mut h, 300.0, 200.0);
    let s = settlements(&h);
    assert_eq!(s.buildings.len(), 3);
    let (v, d) = (s.villages[0].id, s.villages[0].districts[0].id);
    assert_eq!((s.buildings[0].village, s.buildings[0].district), (Some(v), Some(d)), "in the district");
    assert_eq!((s.buildings[1].village, s.buildings[1].district), (Some(v), None), "in the village");
    assert_eq!(s.buildings[2].village, None, "on its own");
    // Their blocks are structures the building owns.
    let owned = h.state().doc.dimension().structures.iter().filter(|st| matches!(st.owner, Some(Item::Building(_)))).count();
    assert_eq!(owned, 3);
    // Filled: more buildings, none overlapping.
    let vid = v;
    {
        let app = h.state_mut();
        crate::settlements_ui::fill_village(&mut app.doc, &mut app.tools, vid);
    }
    let s = settlements(&h);
    assert!(s.buildings.len() > 10, "filled ({})", s.buildings.len());
    for (i, a) in s.buildings.iter().enumerate() {
        for b in &s.buildings[i + 1..] {
            assert!(!a.footprint().overlaps(&b.footprint()), "{} and {} overlap", a.id, b.id);
        }
    }
    h.state_mut().tools.tool = Tool::VillagePlan;
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    zoom(&mut h, 5.0, [200.0, 200.0]);
    save(&mut h, "village-tool");
}

#[test]
fn the_building_tool_previews_turns_and_lays_walls() {
    let mut h = app(Tool::BuildingPlace);
    h.state_mut().tools.settle.across = 3;
    let p = screen_of(&h, 200.0, 200.0);
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(3);
    save(&mut h, "building-tool-preview");
    key(&mut h, egui::Key::R);
    assert_eq!(h.state().tools.settle.turns, 1, "R turns the building in hand");
    click(&mut h, 200.0, 200.0);
    let s = settlements(&h);
    assert_eq!(s.buildings.len(), 1);
    let f = s.buildings[0].footprint();
    assert_eq!((f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1), (5, 13), "turned: 3 cells deep now, sharing their walls");
    // A building on another is refused.
    click(&mut h, 201.0, 201.0);
    assert_eq!(settlements(&h).buildings.len(), 1, "no overlap");
    // Random types from a list.
    {
        let st = &mut h.state_mut().tools.settle;
        st.random = true;
        st.styles = vec!["Tower".into(), "Market stall".into()];
        st.turns = 0;
    }
    for k in 0..4 {
        click(&mut h, 240.0 + 20.0 * k as f64, 160.0);
    }
    let s = settlements(&h);
    assert!(s.buildings[1..].iter().all(|b| matches!(b.source.label(), "Tower" | "Market stall")), "types of the list");
    // A wall: three points and Enter.
    h.state_mut().tools.settle.places = crate::settlements_ui::Places::Wall;
    for (x, z) in [(150.0, 240.0), (190.0, 240.0), (190.0, 270.0)] {
        click(&mut h, x, z);
    }
    key(&mut h, egui::Key::Enter);
    let s = settlements(&h);
    assert_eq!(s.walls.len(), 1, "a wall laid");
    assert!(s.walls[0].columns().len() >= 70, "along its line ({})", s.walls[0].columns().len());
    let p = screen_of(&h, 170.0, 200.0);
    h.event(egui::Event::PointerMoved(p));
    h.state_mut().tools.settle.places = crate::settlements_ui::Places::Building;
    h.run_steps(3);
    save(&mut h, "building-tool");
}

#[test]
fn a_selection_moves_turns_spreads_copies_and_deletes_as_steps() {
    let mut h = app(Tool::BuildingPlace);
    for (x, z) in [(180.0, 190.0), (210.0, 190.0), (195.0, 215.0)] {
        click(&mut h, x, z);
    }
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    h.step();
    // A box round all three.
    drag(&mut h, (160.0, 170.0), (235.0, 235.0));
    assert_eq!(h.state().tools.settle.selected.len(), 3, "the box picks the three");
    save(&mut h, "selection-box");
    let steps = h.state().doc.history.undo_count();
    let before = settlements(&h);
    // Dragged by one of them: all three move together, one step.
    let c = before.buildings[0].footprint().centre();
    drag(&mut h, (c[0], c[1]), (c[0] + 20.0, c[1] + 10.0));
    let after = settlements(&h);
    assert_eq!(h.state().doc.history.undo_count(), steps + 1, "one step for the move");
    for (a, b) in before.buildings.iter().zip(&after.buildings) {
        assert_eq!((b.origin[0] - a.origin[0], b.origin[2] - a.origin[2]), (20, 10), "moved together");
    }
    // R turns the group a quarter.
    key(&mut h, egui::Key::R);
    assert_eq!(h.state().doc.history.undo_count(), steps + 2);
    assert!(settlements(&h).buildings.iter().all(|b| b.turns == 1));
    // Spread from a corner of the box: further apart.
    let f = crate::settlements_ui::selection_bounds(&settlements(&h), &h.state().tools.settle.selected).unwrap();
    let mid = f.centre();
    let spread = |s: &massif_core::settlements::Settlements| s.buildings.iter().map(|b| (b.footprint().centre()[0] - mid[0]).abs()).sum::<f64>();
    let was = spread(&settlements(&h));
    // The corner as the box is drawn: 4 points out from the footprints.
    let corner = screen_of(&h, (f.max[0] + 1) as f64, (f.max[1] + 1) as f64) + egui::vec2(4.0, 4.0);
    let far = screen_of(&h, (f.max[0] + 1) as f64 + 30.0, (f.max[1] + 1) as f64 + 30.0);
    h.event(egui::Event::PointerMoved(corner));
    h.step();
    press(&mut h, corner, true, Modifiers::NONE);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(corner + (far - corner) * (k as f32 / 5.0)));
        h.step();
    }
    save(&mut h, "selection-spread");
    press(&mut h, far, false, Modifiers::NONE);
    h.run_steps(2);
    assert!(spread(&settlements(&h)) > was * 1.3, "spread out: {} → {}", was, spread(&settlements(&h)));
    // Copy and paste: three more, selected.
    h.event(egui::Event::Copy);
    h.step();
    let p = screen_of(&h, 300.0, 300.0);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    h.event(egui::Event::Paste(String::new()));
    h.run_steps(2);
    assert_eq!(settlements(&h).buildings.len(), 6, "pasted");
    // Delete takes the pasted ones; Undo brings them back.
    key(&mut h, egui::Key::Delete);
    assert_eq!(settlements(&h).buildings.len(), 3, "deleted");
    h.state_mut().doc.undo();
    assert_eq!(settlements(&h).buildings.len(), 6, "undone");
    // One selected: its settings in Tool Settings.
    let id = settlements(&h).buildings[0].id;
    h.state_mut().tools.settle.selected = vec![Item::Building(id)];
    let c = settlements(&h).buildings[0].footprint().centre();
    zoom(&mut h, 6.0, c);
    save(&mut h, "selection-one");
}

#[test]
fn the_building_designer_edits_one_building() {
    let mut h = app(Tool::BuildingPlace);
    click(&mut h, 200.0, 200.0);
    let s = settlements(&h);
    let id = s.buildings[0].id;
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected = vec![Item::Building(id)];
    h.state_mut().tools.settle.open_designer = Some(id);
    h.run_steps(4);
    assert!(matches!(h.state().dialog, Some(Dialog::BuildingDesigner(_))), "the Designer opened");
    // A floor more over the first room, then applied.
    let mut d = crate::settlements_ui::Designer::new(s.buildings[0].clone());
    d.building.cells.push(massif_core::settlements::Cell { at: [0, 1, 0], kind: massif_core::settlements::CellKind::Room });
    d.building.cells.push(massif_core::settlements::Cell { at: [1, 0, 1], kind: massif_core::settlements::CellKind::Garden });
    h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(crate::settlements_ui::Designer::new(d.building.clone()))));
    h.run_steps(4);
    save(&mut h, "building-designer");
    let steps = h.state().doc.history.undo_count();
    let app = h.state_mut();
    crate::settlements_ui::apply_designer(&mut app.doc, &d).unwrap();
    let s = settlements(&h);
    assert_eq!(s.buildings[0].cells.len(), 4);
    assert_eq!(h.state().doc.history.undo_count(), steps + 1);
    let st = h.state().doc.dimension().structures.iter().find(|st| st.owner == Some(Item::Building(id))).unwrap();
    assert!(st.max[1] - st.min[1] >= 10, "two floors high");
}

#[test]
fn the_asset_library_lists_village_and_architecture_packs() {
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.open_library = Some(crate::asset_library::Tab::Villages);
    h.run_steps(5);
    assert_eq!(h.state().tools.library_tab, crate::asset_library::Tab::Villages);
    let assets = crate::settlements_ui::assets();
    assert!(assets.iter().any(|(t, _, e)| *t == "Architecture Packs" && e.iter().any(|e| e.name == "Massif Preview")));
    save(&mut h, "asset-library-villages");
}

#[test]
fn apply_keeps_the_land_of_placed_buildings() {
    let mut h = app(Tool::BuildingPlace);
    click(&mut h, 200.0, 200.0);
    let doc = &h.state().doc;
    let w = crate::terrain::apply::kept(doc, 0).expect("buildings keep their land");
    let f = doc.dimension().settlements.buildings[0].footprint();
    assert!(w.get(f.min[0], f.min[1]) > 0.99, "its footprint whole");
    assert!(w.get(f.max[0] + 3, f.min[1]) > 0.0, "a fade round it");
    assert_eq!(w.get(f.max[0] + 40, f.min[1]), 0.0, "the land away from it is Apply's");
}

#[test]
fn the_3d_view_shows_the_buildings_volumes() {
    let mut h = app(Tool::BuildingPlace);
    h.state_mut().tools.settle.floors = 2;
    for (x, z) in [(190.0, 190.0), (215.0, 195.0), (200.0, 215.0)] {
        click(&mut h, x, z);
    }
    {
        let app = h.state_mut();
        let id = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
        let doc = &app.doc;
        app.view3d.go_to(doc, 202.0, 202.0, false);
        app.view3d.camera.distance = 70.0;
        app.view3d.camera.pitch = 0.6;
    }
    for _ in 0..120 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(&mut h, "view3d-buildings");
}

/// Step until no job is running and no village is being built (at most
/// `secs`).
pub(super) fn settle_jobs(h: &mut Harness<'_, MassifApp>, secs: u64) {
    let started = std::time::Instant::now();
    loop {
        h.step();
        let busy = !h.state().jobs.is_empty() || h.state().tools.village.rt.is_busy();
        if !busy || started.elapsed().as_secs() > secs {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
}

/// The structure village `vid` built, if any.
fn built_of(h: &Harness<'_, MassifApp>, vid: u32) -> Vec<std::sync::Arc<massif_core::structures::Structure>> {
    h.state().doc.dimension().structures.iter().filter(|st| st.owner == Some(Item::Village(vid))).cloned().collect()
}

/// The share of a structure's columns inside `outline`.
fn share_inside(st: &massif_core::structures::Structure, outline: &[[i32; 2]]) -> f64 {
    let (mut n, mut inside) = (0usize, 0usize);
    for (x, z) in st.tops().into_keys() {
        n += 1;
        if massif_core::settlements::inside(outline, x as f64 + 0.5, z as f64 + 0.5) {
            inside += 1;
        }
    }
    inside as f64 / n.max(1) as f64
}

/// The Village tool builds a village from its pack inside its outline (a
/// rectangle, then an L drawn freehand): roads, buildings and props as a
/// structure the village owns, the land levelled; built again it replaces
/// it, undone it goes, deleted with the village it gives the land back.
/// With the game installed, the game's Plains village is built too and
/// rendered on the map and in the 3D view (MASSIF_SNAPSHOT_DIR).
#[test]
fn a_village_is_built_from_its_pack_inside_its_outline() {
    let dir = std::env::temp_dir().join(format!("massif-village-build-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    massif_structures::village::testpack::write_pack(&dir).unwrap();
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.settle.village_pack = format!("folder:{}", dir.display());
    drag(&mut h, (120.0, 120.0), (280.0, 280.0));
    let s = settlements(&h);
    assert_eq!(s.villages.len(), 1);
    let vid = s.villages[0].id;
    let outline = s.villages[0].outline.clone();
    let heights = |h: &Harness<'_, MassifApp>| -> Vec<i32> { (120..280).step_by(7).flat_map(|z| (120..280).step_by(7).map(move |x| (x, z))).map(|(x, z)| massif_core::ops::height_at(h.state().doc.dimension(), 0, x, z, massif_core::ops::Surface::Top).map_or(-999, |y| (y * 16.0).round() as i32)).collect() };
    let land = heights(&h);
    let steps = h.state().doc.history.undo_count();
    // Built from the Village tool's panel.
    h.get_by_label(&crate::theme::with_icon(crate::theme::Icon::House, "Build the village")).click();
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let built = built_of(&h, vid);
    assert_eq!(built.len(), 1, "one structure the village owns: {:?}", h.state().tools.village.rt.notes());
    let first = built[0].clone();
    // Its buildings are the map's, its props the structure's pieces.
    let houses = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).count();
    assert!(houses >= 5 && !first.pieces.is_empty(), "buildings ({houses}), props ({})", first.pieces.len());
    let share = share_inside(&first, &outline);
    assert!(share > 0.995, "inside the outline ({share:.4})");
    assert!(settlements(&h).villages[0].built, "marked built");
    // Its buildings are the map's, one by one: out of the village's
    // structure, each a structure of its own, selected with a click.
    let s = settlements(&h);
    let houses: Vec<massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid) && b.model.is_some()).cloned().collect();
    assert!(houses.len() >= 5, "buildings of the village ({})", houses.len());
    assert!(first.pieces.iter().all(|p| p.template.starts_with("prop:") || p.template.is_empty()), "no building left in the village's structure");
    for b in &houses {
        assert!(h.state().doc.dimension().structures.iter().any(|st| st.owner == Some(Item::Building(b.id)) && st.block_count() > 20), "{} built", b.name);
    }
    let one = houses[0].clone();
    let c = one.footprint().centre();
    assert_eq!(s.hit(c[0] + 0.5, c[1] + 0.5), Some(Item::Building(one.id)), "a click selects it");
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.translate(&[Item::Building(one.id)], 3, 0);
        s.rotate(&[one.id], 1);
        crate::settlements_ui::commit(&mut app.doc, "move", s);
    }
    h.run_steps(2);
    let moved = h.state().doc.dimension().structures.iter().find(|st| st.owner == Some(Item::Building(one.id))).cloned().unwrap();
    let was = one.model_structure(0, "").unwrap();
    assert_eq!(moved.block_count(), was.block_count(), "the same blocks, moved and turned");
    assert_eq!((moved.max[0] - moved.min[0], moved.max[2] - moved.min[2]), (was.max[2] - was.min[2], was.max[0] - was.min[0]), "turned a quarter");
    h.state_mut().doc.undo();
    h.run_steps(2);
    assert!(h.state().doc.dimension().settlements.protects(200, 200, 0), "Apply keeps a built village");
    assert_eq!(h.state().doc.history.undo_count(), steps + 1, "one step");
    // Built again (another draw): one structure still, in place of the first.
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.village_mut(vid).unwrap().seed = 77;
        crate::settlements_ui::commit(&mut app.doc, "seed", s);
        let said = crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        assert!(said.is_some_and(|m| m.contains("Building")));
    }
    settle_jobs(&mut h, 120);
    let again = built_of(&h, vid);
    assert_eq!(again.len(), 1, "replaced, not added");
    assert_ne!(again[0].block_count(), 0);
    assert_ne!(again[0].id, first.id);
    // Undone: the first again.
    h.state_mut().doc.undo();
    h.run_steps(2);
    assert_eq!(built_of(&h, vid)[0].id, first.id, "undone");
    // Deleted with its village: no structure left, the land as it was.
    {
        let app = h.state_mut();
        app.tools.settle.selected = vec![Item::Village(vid)];
        crate::settlements_ui::delete(&mut app.doc, &mut app.tools);
    }
    h.run_steps(2);
    assert!(built_of(&h, vid).is_empty(), "gone with its village");
    assert!(settlements(&h).buildings.iter().all(|b| b.model.is_none()), "its buildings with it");
    assert_eq!(heights(&h), land, "the land given back");
    // An L drawn freehand: nothing built outside it.
    let l = vec![[400, 120], [600, 120], [600, 220], [500, 220], [500, 320], [400, 320]];
    let vid = {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        let id = s.take_id();
        s.villages.push(massif_core::settlements::Village { id, name: "Ell".into(), outline: l.clone(), districts: Vec::new(), pack: Some(format!("folder:{}", dir.display())), seed: 5, locked: false, built: false, streets: Vec::new(), walls: None, marks: Vec::new(), settings: Default::default(), built_with: None, built_marks: None, built_as: None, cut_off: 0, palette: None, frame: None });
        crate::settlements_ui::commit(&mut app.doc, "L", s);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, id);
        id
    };
    settle_jobs(&mut h, 120);
    let ell = built_of(&h, vid);
    assert_eq!(ell.len(), 1, "the L built: {:?}", h.state().tools.village.rt.notes());
    let share = share_inside(&ell[0], &l);
    assert!(share > 0.995, "inside the L ({share:.4})");
    let _ = std::fs::remove_dir_all(&dir);
    // The game's Plains village, rendered on the map and in 3D.
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() || massif_assets::find_jars().is_empty() {
        return;
    }
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.settle.village_pack = "Plains".into();
    drag(&mut h, (120.0, 120.0), (280.0, 280.0));
    let vid = settlements(&h).villages[0].id;
    h.get_by_label(&crate::theme::with_icon(crate::theme::Icon::House, "Build the village")).click();
    h.run_steps(2);
    settle_jobs(&mut h, 300);
    let plains = built_of(&h, vid);
    assert_eq!(plains.len(), 1, "the game's Plains village: {:?}", h.state().tools.village.rt.notes());
    let share = share_inside(&plains[0], &settlements(&h).villages[0].outline);
    let houses = settlements(&h).buildings.iter().filter(|b| b.model.is_some()).count();
    let streets = settlements(&h).villages[0].streets.len();
    eprintln!("Plains: {houses} buildings, {} other pieces, {} blocks left to the village, {:.4} inside, {streets} street cells", plains[0].pieces.len(), plains[0].block_count(), share);
    assert!(streets > 50, "the streets' middle lines kept for the map");
    let mut tops: std::collections::BTreeMap<String, usize> = Default::default();
    for (_, (_, k)) in plains[0].tops() {
        *tops.entry(plains[0].palette[k as usize].split('[').next().unwrap().to_owned()).or_default() += 1;
    }
    let mut tops: Vec<(String, usize)> = tops.into_iter().collect();
    tops.sort_by_key(|t| std::cmp::Reverse(t.1));
    eprintln!("the village's tops: {:?}", &tops[..tops.len().min(10)]);
    zoom(&mut h, 4.0, [200.0, 200.0]);
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    h.run_steps(4);
    save(&mut h, "village-built-panel");
    h.state_mut().tools.settle.selected.clear();
    h.run_steps(4);
    save(&mut h, "village-built-map");
    {
        let app = h.state_mut();
        let id = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    {
        // Every 3D view framed on the village (the map's area is a view of
        // its own).
        let app = h.state_mut();
        let doc = &app.doc;
        for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
            v.go_to(doc, 200.0, 200.0, false);
            v.camera.distance = 90.0;
            v.camera.pitch = 0.5;
        }
    }
    for _ in 0..200 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(&mut h, "village-built-3d");
}

/// A district of a pack of its own is built with its village, in the same
/// step, as a structure of its own, and taken away when it no longer has
/// one; walls run round what the village built; a building moved by hand
/// stays where it is when its village is built again, and nothing is
/// built on it. With the game installed, a Plains village with a Desert
/// district in a wooden fence is rendered (MASSIF_SNAPSHOT_DIR).
#[test]
fn a_village_builds_its_districts_and_walls_and_keeps_what_was_moved() {
    let dir = std::env::temp_dir().join(format!("massif-village-districts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    massif_structures::village::testpack::write_pack(&dir).unwrap();
    let pack = format!("folder:{}", dir.display());
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.settle.village_pack = pack.clone();
    drag(&mut h, (120.0, 120.0), (280.0, 280.0));
    let vid = settlements(&h).villages[0].id;
    let west = vec![[120, 120], [200, 120], [200, 280], [120, 280]];
    let east = vec![[200, 120], [280, 120], [280, 280], [200, 280]];
    let district = |h: &mut Harness<'_, MassifApp>, pack: Option<String>, walls: Option<&str>| {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        let v = s.village_mut(vid).unwrap();
        v.walls = walls.map(str::to_owned);
        if let Some(d) = v.districts.first_mut() {
            d.pack = pack;
        } else {
            let mut d = massif_core::settlements::District::new(9000, "East".into(), east.clone());
            (d.pack, d.density) = (pack, Some(0.9));
            v.districts.push(d);
        }
        crate::settlements_ui::commit(&mut app.doc, "district", s);
    };
    district(&mut h, Some(pack.clone()), Some("wooden-fence"));
    let did = settlements(&h).villages[0].districts[0].id;
    let owned = |h: &Harness<'_, MassifApp>, item: Item| -> Vec<massif_core::structures::Structure> { h.state().doc.dimension().structures.iter().filter(|st| st.owner == Some(item)).map(|st| (**st).clone()).collect() };
    let steps = h.state().doc.history.undo_count();
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    settle_jobs(&mut h, 120);
    assert_eq!(h.state().doc.history.undo_count(), steps + 1, "one step: {:?}", h.state().tools.village.rt.notes());
    let main = owned(&h, Item::Village(vid));
    let part = owned(&h, Item::District(did));
    assert_eq!((main.len(), part.len()), (1, 1), "the village and its district, apart");
    let (in_west, in_east) = (share_inside(&main[0], &west), share_inside(&part[0], &east));
    eprintln!("village {in_west:.4} in the west, district {in_east:.4} in the east");
    assert!(in_west > 0.97 && in_east > 0.995, "each in its own part");
    let fences = |st: &massif_core::structures::Structure| -> usize { st.sections.iter().map(|sec| sec.blocks.iter().filter(|b| st.palette[b.1 as usize].starts_with("minecraft:oak_fence")).count()).sum() };
    let walled = fences(&main[0]);
    let s = settlements(&h);
    assert!(s.buildings.iter().any(|b| b.district == Some(did) && b.model.is_some()), "the district's buildings are its own");
    assert!(!s.villages[0].districts[0].streets.is_empty() || part[0].pieces.is_empty(), "its streets kept for the map");
    // A building moved by hand is kept where it is, built again.
    let one = s.buildings.iter().find(|b| b.village == Some(vid) && b.model.is_some() && b.district != Some(did)).cloned().unwrap();
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.translate(&[Item::Building(one.id)], 2, 0);
        crate::settlements_ui::commit(&mut app.doc, "move", s);
    }
    let moved = settlements(&h).building(one.id).cloned().unwrap();
    assert!(moved.moved, "marked moved");
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.village_mut(vid).unwrap().seed = 41;
        crate::settlements_ui::commit(&mut app.doc, "seed", s);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    settle_jobs(&mut h, 120);
    let s = settlements(&h);
    let kept = s.building(one.id).expect("kept");
    assert_eq!(kept.origin, moved.origin, "where it was moved");
    let f = kept.footprint();
    assert!(s.buildings.iter().filter(|b| b.id != one.id && b.village == Some(vid)).all(|b| !b.footprint().overlaps(&f)), "nothing built on it");
    // The district without a pack of its own: what it built goes.
    district(&mut h, None, None);
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    settle_jobs(&mut h, 120);
    assert!(owned(&h, Item::District(did)).is_empty(), "the district's own part taken away");
    let bare = fences(&owned(&h, Item::Village(vid))[0]);
    eprintln!("fence blocks: {walled} with walls, {bare} without");
    assert!(walled > bare + 60, "a wooden fence ran round the village, none now");
    let _ = std::fs::remove_dir_all(&dir);
    // The game's Plains village with a Desert district, in a wooden fence.
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() || massif_assets::find_jars().is_empty() {
        return;
    }
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.settle.village_pack = "Plains".into();
    drag(&mut h, (120.0, 120.0), (280.0, 280.0));
    let vid = settlements(&h).villages[0].id;
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        let id = s.take_id();
        let v = s.village_mut(vid).unwrap();
        v.walls = Some("wooden-fence".into());
        let mut d = massif_core::settlements::District::new(id, "Desert quarter".into(), vec![[205, 125], [278, 125], [278, 210], [205, 210]]);
        d.pack = Some("Desert".into());
        v.districts.push(d);
        crate::settlements_ui::commit(&mut app.doc, "district", s);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    settle_jobs(&mut h, 300);
    let s = settlements(&h);
    let did = s.villages[0].districts[0].id;
    eprintln!("Plains with a Desert quarter: {} buildings, {} in the quarter; {:?}", s.buildings.iter().filter(|b| b.model.is_some()).count(), s.buildings.iter().filter(|b| b.district == Some(did)).count(), h.state().tools.village.rt.notes());
    assert_eq!(owned(&h, Item::District(did)).len(), 1, "the quarter built");
    zoom(&mut h, 4.0, [200.0, 200.0]);
    h.state_mut().tools.settle.selected = vec![Item::District(did)];
    h.run_steps(4);
    save(&mut h, "village-district-panel");
    h.state_mut().tools.settle.selected.clear();
    h.run_steps(4);
    save(&mut h, "village-district-map");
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
            v.go_to(doc, 210.0, 190.0, false);
            v.camera.distance = 110.0;
            v.camera.pitch = 0.55;
        }
    }
    for _ in 0..200 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(&mut h, "village-district-3d");
}

/// A village of the example pack, which declares the steps of its layout:
/// the Village tool's panel lists them as a checklist (red while the main
/// roads, required, are not drawn; Build waits), the marks drawn for them
/// show on the map in the steps' colours, and the Structure tool lists the
/// pack on top. Rendered with MASSIF_SNAPSHOT_DIR.
#[test]
fn a_pack_with_layout_steps_lists_them_as_a_checklist() {
    use massif_core::settlements::{Mark, Shape};
    use massif_structures::village::layout::{Note, State, buildable, check, check_on};
    let dir = std::env::temp_dir().join(format!("massif-village-steps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = massif_structures::village::testpack::write_example_pack(&dir).unwrap();
    let pack = format!("folder:{}", root.display());
    let mut h = app(Tool::Structure);
    // Tall enough for the whole checklist in Tool Settings.
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(2);
    // The pack picked in the Villages tool: nothing drawn yet.
    h.state_mut().tools.village.packs = vec![root.clone()];
    crate::settlements_ui::start_village(&mut h.state_mut().tools, &pack);
    zoom(&mut h, 2.6, [220.0, 205.0]);
    h.run_steps(3);
    let layout = crate::settlements_ui::layout_in(&h.state().tools, &pack).expect("the pack's layout read");
    let checks = check(&layout, &[], &[]);
    assert_eq!(checks[0].state, State::Missing, "main roads required");
    assert!(settlements(&h).villages.is_empty(), "no village before a step is drawn");
    assert!(!buildable(&checks));
    save(&mut h, "village-steps-empty");
    // Main roads (two of them too close), lanes, a rich district, a
    // harbour, walls and a square.
    let line = |step: &str, ps: &[[i32; 2]]| Mark { step: step.into(), shape: Shape::Line(ps.to_vec()) };
    // A zone painted with a brush 22 blocks across along a stroke, in cells
    // of four blocks.
    let cells = |stroke: &[[f64; 2]]| -> Vec<[i32; 2]> {
        let mut out = std::collections::BTreeSet::new();
        for w in stroke.windows(2) {
            for k in 0..=20 {
                let t = k as f64 / 20.0;
                let c = [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
                for x in ((c[0] - 11.0) / 4.0).floor() as i32..=((c[0] + 11.0) / 4.0) as i32 {
                    for z in ((c[1] - 11.0) / 4.0).floor() as i32..=((c[1] + 11.0) / 4.0) as i32 {
                        if ((x as f64 * 4.0 + 2.0 - c[0]).powi(2) + (z as f64 * 4.0 + 2.0 - c[1]).powi(2)).sqrt() <= 11.0 {
                            out.insert([x, z]);
                        }
                    }
                }
            }
        }
        out.into_iter().collect()
    };
    let marks = vec![
        line("main_roads", &[[118, 200], [170, 196], [220, 205], [322, 198]]),
        line("main_roads", &[[220, 118], [214, 160], [220, 205], [230, 292]]),
        line("main_roads", &[[150, 222], [205, 226]]),
        line("secondary_roads", &[[170, 196], [168, 140], [200, 128]]),
        line("secondary_roads", &[[270, 201], [276, 250], [300, 270]]),
        line("secondary_roads", &[[230, 250], [180, 262]]),
        Mark { step: "rich".into(), shape: Shape::Cells { size: 4, cells: cells(&[[238.0, 140.0], [262.0, 146.0], [258.0, 168.0], [236.0, 172.0], [246.0, 156.0]]) } },
        Mark { step: "harbour".into(), shape: Shape::Cells { size: 4, cells: cells(&[[124.0, 286.0], [150.0, 262.0], [176.0, 276.0], [200.0, 286.0]]) } },
        line("walls", &[[116, 116], [326, 116], [326, 296], [116, 296]]),
        Mark { step: "square".into(), shape: Shape::Point([220, 205]) },
    ];
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        let id = s.take_id();
        s.villages.push(massif_core::settlements::Village { id, name: "Village 1".into(), outline: vec![[110, 110], [331, 110], [331, 301], [110, 301]], districts: Vec::new(), pack: Some(pack.clone()), seed: 1, locked: false, built: false, streets: Vec::new(), walls: None, marks, settings: Default::default(), built_with: None, built_marks: None, built_as: None, cut_off: 0, palette: None, frame: None });
        crate::settlements_ui::commit(&mut app.doc, "layout", s);
        app.tools.settle.selected = vec![Item::Village(id)];
        app.tools.settle.step = Some("rich".into());
    }
    h.run_steps(3);
    let v = settlements(&h).villages[0].clone();
    let dim = h.state().doc.dimension();
    let checks = check_on(&layout, &v.marks, &v.outline, &|x, z| massif_core::ops::water_at(dim, x, z).is_some());
    let states: Vec<(&str, State)> = layout.steps.iter().zip(&checks).map(|(s, c)| (s.id.as_str(), c.state)).collect();
    eprintln!("{states:?}");
    assert!(buildable(&checks));
    assert_eq!(checks[0].state, State::Off, "two main roads too close: {:?}", checks[0].notes);
    assert!(checks[0].notes.iter().any(|n| matches!(n, Note::OverWater { .. })), "the road across the lake said: {:?}", checks[0].notes);
    for k in [1, 2, 4, 6, 8] {
        assert!(matches!(checks[k].state, State::Done | State::Off), "{} drawn: {:?}", layout.steps[k].id, checks[k]);
    }
    assert_eq!((checks[3].state, checks[9].state), (State::Optional, State::Optional), "inner walls and gates not added");
    save(&mut h, "village-steps-drawn");
    // The Structures tool lays nothing out.
    h.state_mut().tools.select(Tool::Structure);
    assert!(!crate::settlements_ui::laying(&h.state().tools));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The steps of a pack's layout drawn with the Structures tool, the pack
/// picked and no outline drawn first: a main road clicked point by point
/// and ended with Enter (it starts the village), a lane that joins it, a
/// district painted and rubbed out, walls clicked round and closed on
/// their first point, a square placed, each a step to undo; the village
/// spreads over what is drawn.
#[test]
fn the_steps_of_a_layout_are_drawn_on_the_map() {
    use massif_core::settlements::Shape;
    let dir = std::env::temp_dir().join(format!("massif-village-tools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = massif_structures::village::testpack::write_example_pack(&dir).unwrap();
    let pack = format!("folder:{}", root.display());
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(2);
    h.state_mut().tools.village.packs = vec![root.clone()];
    // The pack picked in the Structures tool's list.
    h.run_steps(3);
    new_village_of(&mut h, "Hautbourg (example)");
    h.run_steps(3);
    assert!(crate::settlements_ui::laying(&h.state().tools), "the pack picked lays a village out");
    zoom(&mut h, 2.6, [220.0, 205.0]);
    h.run_steps(3);
    let marks = |h: &Harness<'_, MassifApp>, step: &str| settlements(h).villages.first().map(|v| v.marks.iter().filter(|m| m.step == step).cloned().collect::<Vec<_>>()).unwrap_or_default();
    // A main road: three points, Enter.
    h.state_mut().tools.settle.step = Some("main_roads".into());
    for p in [(120.0, 200.0), (220.0, 206.0), (322.0, 198.0)] {
        click(&mut h, p.0, p.1);
    }
    assert_eq!(h.state().tools.settle.line.len(), 3);
    key(&mut h, egui::Key::Enter);
    let roads = marks(&h, "main_roads");
    assert_eq!(roads.len(), 1, "a main road drawn");
    assert_eq!(settlements(&h).villages.len(), 1, "the first step drawn starts the village");
    let v = settlements(&h).villages[0].clone();
    assert_eq!(v.pack.as_deref(), Some(pack.as_str()));
    let b = massif_core::settlements::bounds(&v.outline).expect("an outline fitted round the road");
    assert!(b.min[0] <= 120 - 16 && b.max[0] >= 322 + 16, "{b:?}");
    let Shape::Line(road) = &roads[0].shape else { panic!("a line") };
    assert_eq!(road.len(), 3);
    // A lane started three blocks off the road's middle point joins it;
    // a click on its last point ends it.
    h.state_mut().tools.settle.step = Some("secondary_roads".into());
    click(&mut h, 222.0, 209.0);
    click(&mut h, 230.0, 280.0);
    click(&mut h, 230.0, 280.0);
    let lanes = marks(&h, "secondary_roads");
    assert_eq!(lanes.len(), 1, "a lane drawn");
    let Shape::Line(lane) = &lanes[0].shape else { panic!("a line") };
    assert_eq!(lane[0], road[1], "the lane joins the main road");
    // A rich district painted with two strokes, a part rubbed out with
    // Shift.
    h.state_mut().tools.settle.step = Some("rich".into());
    h.state_mut().tools.settle.zone_radius = 10.0;
    drag(&mut h, (240.0, 140.0), (262.0, 150.0));
    drag(&mut h, (250.0, 160.0), (240.0, 170.0));
    let cells = |h: &Harness<'_, MassifApp>| match marks(h, "rich").first().map(|m| m.shape.clone()) {
        Some(Shape::Cells { cells, .. }) => cells.len(),
        _ => 0,
    };
    let painted = cells(&h);
    assert!(painted > 40, "the district painted: {painted} cells");
    assert_eq!(marks(&h, "rich").len(), 1, "one mark for the district");
    // A harbour being painted: the stroke under way shows before it is let
    // go.
    h.state_mut().tools.settle.step = Some("harbour".into());
    h.run_steps(2);
    let from = screen_of(&h, 130.0, 280.0);
    h.event(egui::Event::PointerMoved(from));
    h.step();
    press(&mut h, from, true, Modifiers::NONE);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(screen_of(&h, 130.0 + k as f64 * 12.0, 280.0 - k as f64 * 4.0)));
        h.step();
    }
    h.run_steps(2);
    save(&mut h, "structures-laying");
    let to = screen_of(&h, 190.0, 260.0);
    press(&mut h, to, false, Modifiers::NONE);
    h.run_steps(2);
    assert!(!marks(&h, "harbour").is_empty(), "the harbour painted");
    h.state_mut().tools.settle.step = Some("rich".into());
    let a = screen_of(&h, 262.0, 150.0);
    h.event(egui::Event::PointerMoved(a));
    h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
    h.step();
    press(&mut h, a, true, Modifiers::SHIFT);
    press(&mut h, a, false, Modifiers::SHIFT);
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    assert!(cells(&h) < painted, "rubbed out: {} of {painted}", cells(&h));
    // Walls: four corners, then a click on the first closes them.
    h.state_mut().tools.settle.step = Some("walls".into());
    for p in [(116.0, 116.0), (326.0, 116.0), (326.0, 296.0), (116.0, 296.0), (116.0, 116.0)] {
        click(&mut h, p.0, p.1);
    }
    let walls = marks(&h, "walls");
    assert_eq!(walls.len(), 1, "walls drawn");
    let Shape::Line(wall) = &walls[0].shape else { panic!("a line") };
    assert_eq!(wall.len(), 4, "closed on its first point: {wall:?}");
    // A square on the main road's middle.
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 221.0, 207.0);
    assert_eq!(marks(&h, "square").first().map(|m| m.shape.clone()), Some(Shape::Point(road[1])));
    h.state_mut().tools.settle.step = Some("secondary_roads".into());
    let p = screen_of(&h, 230.0, 250.0);
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(3);
    save(&mut h, "village-tools-drawn");
    // Each a step of its own: undone, the square goes first.
    h.state_mut().doc.undo();
    h.run_steps(2);
    assert!(marks(&h, "square").is_empty());
    assert_eq!(marks(&h, "walls").len(), 1);
    // Built, then the Selection tool: a click takes one house, a
    // double-click the whole village.
    let vid = settlements(&h).villages[0].id;
    h.get_by_label_contains("Build the village").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Build the village").click();
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let houses: Vec<_> = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).cloned().collect();
    assert!(!houses.is_empty(), "the village built: {:?}, {} structures, {:?}", h.state().tools.village.rt.notes(), h.state().doc.dimension().structures.len(), settlements(&h).villages[0].built);
    // Built from what was drawn: houses along the lane as well as the main
    // road, the harbour's own houses (their roofs of dark prismarine) in
    // the harbour.
    let line_of = |m: &[massif_core::settlements::Mark]| match m.first().map(|m| &m.shape) {
        Some(Shape::Line(ps)) => massif_structures::village::plan::blocks(ps),
        _ => Vec::new(),
    };
    let (main_line, lane_line) = (line_of(&marks(&h, "main_roads")), line_of(&marks(&h, "secondary_roads")));
    let gap = |c: [f64; 2], l: &[[i32; 2]]| l.iter().map(|p| (p[0] as f64 - c[0]).abs().max((p[1] as f64 - c[1]).abs())).fold(f64::MAX, f64::min);
    let on_lane = houses.iter().filter(|b| {
        let c = b.footprint().centre();
        gap(c, &lane_line) <= 16.0 && gap(c, &main_line) > 16.0
    }).count();
    let in_cells = |c: [f64; 2], step: &str| marks(&h, step).iter().any(|m| matches!(&m.shape, Shape::Cells { size, cells } if cells.iter().any(|q| (c[0] - (q[0] * size + size / 2) as f64).abs() <= 12.0 && (c[1] - (q[1] * size + size / 2) as f64).abs() <= 12.0)));
    let harbour: Vec<_> = houses.iter().filter(|b| b.model.as_ref().is_some_and(|m| m.palette.iter().any(|p| p.contains("dark_prismarine")))).collect();
    eprintln!("{} houses: {on_lane} along the lane, {} of the harbour", houses.len(), harbour.len());
    assert!(on_lane >= 2, "{on_lane} houses along the lane");
    assert!(!harbour.is_empty() && harbour.iter().all(|b| in_cells(b.footprint().centre(), "harbour")), "the harbour's houses in the harbour");
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    h.run_steps(3);
    let c = houses[0].footprint().centre();
    let at = screen_of(&h, c[0], c[1]);
    h.event(egui::Event::PointerMoved(at));
    h.step();
    super::tests::click_on(&mut h, at, PointerButton::Primary);
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.selected, vec![Item::Building(houses[0].id)], "one house");
    save(&mut h, "selection-house");
    h.run_steps(4);
    super::tests::double_click_on(&mut h, at);
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.selected, vec![Item::Village(vid)], "the whole village");
    save(&mut h, "selection-village");
    // The village built from its steps, on the map and in 3D.
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        h.state_mut().tools.settle.selected.clear();
        h.run_steps(4);
        save(&mut h, "village-built-map");
        let b = massif_core::settlements::bounds(&settlements(&h).villages[0].outline).unwrap();
        let (cx, cz) = (((b.min[0] + b.max[0]) / 2) as f64, ((b.min[1] + b.max[1]) / 2) as f64);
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
                v.go_to(doc, cx, cz, false);
                v.camera.distance = 170.0;
                v.camera.pitch = 0.6;
            }
        }
        for _ in 0..200 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        save(&mut h, "village-built-3d");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pack that asks for a rallying point alone: one click on the map lays
/// the village out, as far round it as the pack says, and Build grows it
/// round the square, its church and town hall on it, lanes winding out.
/// Rendered on the map and in 3D with MASSIF_SNAPSHOT_DIR.
#[test]
fn a_village_grows_round_the_rallying_point_placed() {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(5);
    new_village_of(&mut h, "Bourg (example)");
    h.run_steps(3);
    assert!(crate::settlements_ui::laying(&h.state().tools));
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 230.0, 250.0);
    h.run_steps(2);
    let v = settlements(&h).villages[0].clone();
    let b = massif_core::settlements::bounds(&v.outline).unwrap();
    assert!(b.max[0] - b.min[0] >= 150, "the village reaches 80 blocks round its point: {b:?}");
    h.get_by_label_contains("Build the village").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Build the village").click();
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let s = settlements(&h);
    let houses: Vec<_> = s.buildings.iter().filter(|b| b.village == Some(v.id)).collect();
    eprintln!("{} buildings round the rallying point: {:?}", houses.len(), houses.iter().map(|b| b.name.clone()).collect::<Vec<_>>());
    assert!(houses.len() >= 15, "{} buildings", houses.len());
    assert!(houses.iter().any(|b| b.name.to_lowercase().contains("church")) && houses.iter().any(|b| b.name.to_lowercase().contains("town")), "church and town hall");
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        h.state_mut().tools.select(Tool::Selection);
        h.state_mut().tools.settle.selected.clear();
        h.run_steps(4);
        save(&mut h, "village-centre-map");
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
                v.go_to(doc, 230.0, 250.0, false);
                v.camera.distance = 190.0;
                v.camera.pitch = 0.7;
            }
        }
        for _ in 0..200 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        save(&mut h, "village-centre-3d");
        // Close, from above: the lanes out of the square.
        {
            let app = h.state_mut();
            let doc = &app.doc;
            for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                v.go_to(doc, 230.0, 250.0, false);
                v.camera.distance = 80.0;
                v.camera.pitch = 1.1;
            }
        }
        for _ in 0..200 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        save(&mut h, "village-centre-3d-close");
    }
}

/// Massif's own example pack, as a user who has installed nothing finds
/// it: listed first under Village Packs in the Structures tool; one click
/// picks it, one on the map places its rallying point, Build grows the
/// village. Rendered with MASSIF_SNAPSHOT_DIR.
#[test]
fn the_example_pack_comes_with_massif() {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(4);
    let packs = crate::settlements_ui::village_packs(&h.state().tools);
    assert_eq!(packs.iter().take(3).map(|p| p.0.as_str()).collect::<Vec<_>>(), [crate::settlements_ui::MEDIEVAL_PACK, crate::settlements_ui::JAPANESE_PACK, crate::settlements_ui::EXAMPLE_PACK]);
    save(&mut h, "structures-example-pack");
    new_village_of(&mut h, "Bourg (example)");
    h.run_steps(3);
    assert!(crate::settlements_ui::laying(&h.state().tools));
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    assert_eq!(settlements(&h).villages.len(), 1, "one click places the rallying point");
    save(&mut h, "structures-example-pack-placed");
    h.get_by_label_contains("Build the village").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Build the village").click();
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let vid = settlements(&h).villages[0].id;
    let n = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).count();
    assert!(n >= 15, "{n} buildings");
    // Listed once, though its folder is now read.
    let packs = crate::settlements_ui::village_packs(&h.state().tools);
    assert_eq!(packs.iter().filter(|p| p.1.contains("Bourg")).count(), 1, "{packs:?}");
    h.run_steps(3);
    save(&mut h, "structures-example-pack-built");
}

/// Massif's own packs written into a folder of the tests' rather than the
/// user's: the same for every test of the run.
pub(super) fn builtin_packs_dir() {
    let dir = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: every test that sets it sets it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &dir) };
}

/// Houses of cells as the house grammar lays them: two cells along, an L,
/// one of two storeys, a rich one under a stone roof, side by side;
/// rendered close in 3D and in the Building Designer with
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn houses_of_cells_have_framed_walls_and_pitched_roofs() {
    use massif_core::settlements::{Cell, CellKind};
    let mut h = app(Tool::BuildingPlace);
    h.set_size(egui::vec2(1920.0, 1080.0));
    let shapes: [&[[i32; 3]]; 4] = [
        &[[0, 0, 0], [1, 0, 0]],
        &[[0, 0, 0], [1, 0, 0], [0, 0, 1]],
        &[[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 1, 0], [1, 1, 0]],
        &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [1, 0, 1]],
    ];
    for (k, _) in shapes.iter().enumerate() {
        click(&mut h, 170.0 + k as f64 * 22.0, 200.0);
    }
    let ids: Vec<_> = settlements(&h).buildings.iter().map(|b| b.id).collect();
    assert_eq!(ids.len(), 4);
    for (k, id) in ids.iter().enumerate() {
        let b = settlements(&h).building(*id).unwrap().clone();
        let mut d = crate::settlements_ui::Designer::new(b);
        d.building.cells = shapes[k].iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
        d.building.params.insert("wealth".into(), if k == 3 { 4.0 } else { 2.0 });
        d.building.seed = k as u64 * 5 + 1;
        crate::settlements_ui::apply_designer(&mut h.state_mut().doc, &d).unwrap();
    }
    h.run_steps(4);
    let st = h.state().doc.dimension().structures.iter().filter(|s| matches!(s.owner, Some(Item::Building(_)))).count();
    assert_eq!(st, 4, "each house laid");
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        let f = settlements(&h).building(ids[1]).unwrap().footprint();
        let (cx, cz) = (((f.min[0] + f.max[0]) / 2) as f64 + 20.0, ((f.min[1] + f.max[1]) / 2) as f64);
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
                v.go_to(doc, cx, cz, false);
                v.camera.distance = 55.0;
                v.camera.pitch = 0.5;
            }
        }
        for _ in 0..200 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        save(&mut h, "houses-of-cells-3d");
        h.state_mut().tools.settle.open_designer = Some(ids[2]);
        h.state_mut().tools.select(Tool::Selection);
        h.state_mut().tools.settle.selected = vec![Item::Building(ids[2])];
        h.run_steps(4);
        save(&mut h, "houses-of-cells-designer");
    }
}

/// A village built and another laid out after New village, each with its
/// own steps (a point drawn for the second never counts for the first); the
/// menu of the Villages tool goes from one to the other. Rendered with
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn the_villages_tool_keeps_each_village_s_steps_apart() {
    builtin_packs_dir();
    let mut h = app(Tool::Villages);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(4);
    new_village_of(&mut h, "Bourg (example)");
    zoom(&mut h, 1.2, [260.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 200.0, 250.0);
    h.run_steps(3);
    let a = settlements(&h).villages[0].id;
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, a);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    // A second one, from its button.
    h.get_by_label("New village").click();
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.active, None);
    assert_eq!(settlements(&h).villages.len(), 1, "nothing on the map before a step is drawn");
    click(&mut h, 330.0, 250.0);
    h.run_steps(3);
    let b = settlements(&h).villages.iter().map(|v| v.id).find(|v| *v != a).expect("a new village");
    assert_eq!(h.state().tools.settle.active, Some(b));
    let marks = |h: &Harness<'_, MassifApp>, v| settlements(h).village(v).map(|v| v.marks.len()).unwrap_or(0);
    assert_eq!((marks(&h, a), marks(&h, b)), (1, 1), "each its own rallying point");
    save(&mut h, "villages-tool");
    // The first, picked in the menu of villages.
    let (first, second) = (settlements(&h).village(a).unwrap().name.clone(), settlements(&h).village(b).unwrap().name.clone());
    let menu = h.get_all_by_role(egui::accesskit::Role::ComboBox).find(|n| n.value().is_some_and(|v| v.contains(&second))).expect("the menu of villages");
    menu.click();
    h.run_steps(3);
    let rows: Vec<_> = h.get_all_by_label(&first).collect();
    rows.last().expect("the first village").click();
    drop(rows);
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.active, Some(a));
    save(&mut h, "villages-tool-first");
}

/// The Villages tool about to start a village of Village Pack `pack` (its
/// name), as its card does: the pack's first step in hand.
pub(super) fn new_village_of(h: &mut Harness<'_, MassifApp>, pack: &str) {
    let tools = &mut h.state_mut().tools;
    let id = crate::settlements_ui::village_packs(tools).into_iter().find(|p| p.1 == pack).unwrap_or_else(|| panic!("no pack {pack}")).0;
    crate::settlements_ui::start_village(tools, &id);
    h.run_steps(3);
}

/// Massif's Medieval pack, built from one rallying point: its church (one
/// of two) facing the square, the town hall beside it, stalls round the
/// square. Rendered close in True Colour, on the map and in 3D, with
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn an_old_project_s_village_rebuilds_with_the_current_medieval_pack() {
    // The settings of an earlier Massif list its own copy of Medieval, of
    // the same names (its houses boxes): the current one is built.
    builtin_packs_dir();
    let dir = std::path::PathBuf::from(std::env::var_os("MASSIF_BUILTIN_PACKS_DIR").unwrap());
    let old = massif_structures::village::medieval::write_medieval_pack(&dir.join("medieval-1")).unwrap();
    assert!(crate::settlements_ui::is_stale_builtin(&old));
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.state_mut().tools.village.packs = vec![old.clone()];
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    // Its rallying point is in hand at once; placed, the main road next.
    assert_eq!(h.state().tools.settle.step.as_deref(), Some("square"));
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.step.as_deref(), Some("main_road"));
    let vid = settlements(&h).villages[0].id;
    // Picked again and clicked elsewhere, the rallying point moves there.
    let point = |h: &Harness<'_, MassifApp>| -> Vec<[i32; 2]> { settlements(h).villages[0].marks.iter().filter(|m| m.step == "square").filter_map(|m| if let massif_core::settlements::Shape::Point(q) = m.shape { Some(q) } else { None }).collect() };
    let before = point(&h);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 240.0, 255.0);
    h.run_steps(3);
    let after = point(&h);
    assert_eq!(after.len(), 1, "still one rallying point: {after:?}");
    assert_ne!(after, before, "moved");
    // Selected with the Selection tool and dragged: moved again.
    h.state_mut().tools.select(Tool::Selection);
    h.run_steps(2);
    drag(&mut h, (after[0][0] as f64 + 0.5, after[0][1] as f64 + 0.5), (after[0][0] as f64 + 8.5, after[0][1] as f64 + 0.5));
    h.run_steps(3);
    let dragged = point(&h);
    assert_eq!(dragged, vec![[after[0][0] + 8, after[0][1]]], "dragged");
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        save(&mut h, "rallying-point-dragged");
    }
    h.state_mut().tools.select(Tool::Structure);
    h.run_steps(2);
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let tools = &h.state().tools;
    assert!(!tools.village.packs.contains(&old), "{:?}", tools.village.packs);
    let theme = tools.village.theme_named("Medieval", "Medieval").expect("the Medieval theme");
    assert!(!theme.dir.starts_with(dir.join("medieval-1")), "{:?}", theme.dir);
    assert!(settlements(&h).buildings.iter().filter(|b| b.village == Some(vid) && b.name == "House").count() >= 5);
}

/// A Medieval village on steep hills, as the user's maps are: its square
/// graded at the land's height and paved, its stalls on the edges, off
/// the lanes, every door on a path; from its rallying point alone, or with
/// a main road drawn through it (`road`). Seen from above, then low round
/// the square and the church (with MASSIF_SNAPSHOT_DIR).
fn medieval_village_on_steep_hills(road: bool) {
    village_on_wooded_hills("Medieval", road);
}

/// A village built again through its panel's settings, as the user does:
/// more Buildings give more buildings, and a higher Density stands them
/// closer, a Japanese village along a sandō drawn by hand as a Medieval
/// one grown from its rallying point alone.
#[test]
fn buildings_and_density_change_a_village_built_again() {
    builtin_packs_dir();
    for pack in ["Japanese", "Medieval"] {
        let mut h = app(Tool::Structure);
        h.set_size(egui::vec2(1920.0, 1080.0));
        {
            let app = h.state_mut();
            let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Plains, relief: 120.0, seed: 3, ..GenParams::default() });
            app.doc = crate::doc::Document::new(world, None, 51);
        }
        h.run_steps(4);
        new_village_of(&mut h, pack);
        zoom(&mut h, 1.6, [230.0, 250.0]);
        h.run_steps(3);
        click(&mut h, 230.0, 250.0);
        h.run_steps(3);
        let vid = settlements(&h).villages[0].id;
        if pack == "Japanese" {
            let app = h.state_mut();
            let mut s = (*app.doc.dimension().settlements).clone();
            let v = s.villages.iter_mut().find(|v| v.id == vid).expect("the village");
            v.marks.push(massif_core::settlements::Mark { step: "main_road".into(), shape: massif_core::settlements::Shape::Line(vec![[168, 230], [205, 240], [262, 262], [292, 270]]) });
            crate::settlements_ui::commit(&mut app.doc, "Draw the sandō", s);
        }
        // Its houses, and how far each stands from the nearest other
        // building, on average.
        let mut build = |buildings: Option<u32>, density: Option<f32>| -> (usize, f64) {
            {
                let app = h.state_mut();
                let mut st = (*app.doc.dimension().settlements).clone();
                let v = st.villages.iter_mut().find(|v| v.id == vid).unwrap();
                (v.settings.buildings, v.settings.density) = (buildings, density);
                crate::settlements_ui::commit(&mut app.doc, "Settings", st);
                crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
            }
            h.run_steps(2);
            settle_jobs(&mut h, 120);
            let s = settlements(&h);
            let own: Vec<massif_core::settlements::Footprint> = s.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.footprint()).collect();
            let gap = |a: &massif_core::settlements::Footprint, b: &massif_core::settlements::Footprint| (a.min[0] - b.max[0]).max(b.min[0] - a.max[0]).max(a.min[1] - b.max[1]).max(b.min[1] - a.max[1]).max(0);
            let near: Vec<i32> = own.iter().enumerate().filter_map(|(i, a)| own.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, b)| gap(a, b)).min()).collect();
            (own.len(), near.iter().sum::<i32>() as f64 / near.len().max(1) as f64)
        };
        let few = build(Some(15), None);
        let some = build(Some(40), None);
        let many = build(Some(80), None);
        let sparse = build(None, Some(0.25));
        let tight = build(None, Some(1.0));
        eprintln!("{pack}: Buildings 15 → {few:?}, 40 → {some:?}, 80 → {many:?}; Density 25 % → {sparse:?}, 100 % → {tight:?}");
        assert!(few.0 < some.0 && some.0 < many.0 && few.0 <= 24, "{pack}: Buildings 15, 40, 80 give {}, {}, {} buildings", few.0, some.0, many.0);
        assert!(tight.0 > sparse.0 && tight.1 + 2.5 < sparse.1, "{pack}: Density 25 % gives {sparse:?}, 100 % {tight:?} (buildings, mean gap)");
    }
}

/// A Japanese village whose area is painted in an L, as the user does with
/// its Area step: its outline follows the L, and it grows in it alone,
/// along both its arms; the square box it had before is gone.
#[test]
fn a_japanese_village_grows_in_its_painted_area() {
    builtin_packs_dir();
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    let mut h = app(Tool::Structure);
    if shots {
        h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    }
    h.set_size(egui::vec2(1920.0, 1080.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Plains, relief: 120.0, seed: 3, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    new_village_of(&mut h, "Japanese");
    zoom(&mut h, 1.2, [250.0, 280.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    let square = settlements(&h).village(vid).unwrap().outline.clone();
    assert_eq!(square.len(), 4, "a square box at first");
    // Its Area painted in an L: along a row from the west, then down.
    h.state_mut().tools.settle.step = Some(massif_structures::village::layout::AREA.into());
    h.state_mut().tools.settle.zone_radius = 22.0;
    let (a, b, c) = (screen_of(&h, 120.0, 250.0), screen_of(&h, 250.0, 250.0), screen_of(&h, 250.0, 400.0));
    drag_screen(&mut h, a, b, None);
    drag_screen(&mut h, b, c, None);
    let outline = settlements(&h).village(vid).unwrap().outline.clone();
    assert!(outline.len() >= 6, "its outline follows the L: {outline:?}");
    assert!(massif_core::settlements::inside(&outline, 130.0, 250.0) && massif_core::settlements::inside(&outline, 250.0, 390.0) && !massif_core::settlements::inside(&outline, 150.0, 390.0), "{outline:?}");
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let s = settlements(&h);
    let own: Vec<&massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid)).collect();
    let outside: Vec<[i32; 2]> = own.iter().filter(|b| {
        let f = b.footprint();
        [[f.min[0], f.min[1]], [f.max[0], f.min[1]], [f.min[0], f.max[1]], [f.max[0], f.max[1]]].iter().any(|c| !massif_core::settlements::inside(&outline, c[0] as f64 + 0.5, c[1] as f64 + 0.5))
    }).map(|b| [b.origin[0], b.origin[2]]).collect();
    let west = own.iter().filter(|b| b.footprint().centre()[0] < 200.0).count();
    let south = own.iter().filter(|b| b.footprint().centre()[1] > 310.0).count();
    eprintln!("{} buildings in the L: {west} along its western arm, {south} along its southern one, {} out of it", own.len(), outside.len());
    assert!(own.len() >= 12 && outside.is_empty() && west >= 2 && south >= 2, "{} buildings, {west} west, {south} south, out of it: {outside:?}", own.len());
    if shots {
        h.state_mut().tools.select(Tool::Selection);
        h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
        for m in h.state_mut().maps.values_mut() {
            m.mode = crate::map_render::MapMode::TrueColour;
        }
        zoom(&mut h, 1.6, [215.0, 300.0]);
        h.run_steps(6);
        save(&mut h, "painted-area-map");
        h.state_mut().tools.settle.selected.clear();
        let y = own.first().map_or(64, |b| b.origin[1]) as f64;
        shot3d(&mut h, [196.0, y, 300.0], 185.0, 1.15, 0.35, "painted-area-top");
    }
}

/// The sandō of `a_wide_japanese_village`, turning sharply at its third
/// point.
const WIDE_SANDO: [[i32; 2]; 4] = [[200, 290], [150, 350], [120, 410], [175, 420]];

/// A Japanese village not built yet, its Area painted wide, as the user
/// did: round its temple forecourt, then down to a large lobe to the
/// south-west, a sandō drawn through the lobe.
fn a_wide_japanese_village() -> (Harness<'static, MassifApp>, massif_core::settlements::Id) {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    }
    h.set_size(egui::vec2(1920.0, 1080.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Plains, relief: 100.0, seed: 3, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    new_village_of(&mut h, "Japanese");
    zoom(&mut h, 0.9, [200.0, 310.0]);
    h.run_steps(3);
    click(&mut h, 250.0, 240.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    h.state_mut().tools.settle.step = Some(massif_structures::village::layout::AREA.into());
    h.state_mut().tools.settle.zone_radius = 40.0;
    for (a, b) in [((210.0, 230.0), (290.0, 250.0)), ((250.0, 250.0), (170.0, 330.0)), ((170.0, 330.0), (120.0, 400.0)), ((140.0, 360.0), (190.0, 400.0))] {
        let (pa, pb) = (screen_of(&h, a.0, a.1), screen_of(&h, b.0, b.1));
        drag_screen(&mut h, pa, pb, None);
    }
    let app = h.state_mut();
    let mut s = (*app.doc.dimension().settlements).clone();
    s.village_mut(vid).unwrap().marks.push(massif_core::settlements::Mark { step: "main_road".into(), shape: massif_core::settlements::Shape::Line(WIDE_SANDO.to_vec()) });
    crate::settlements_ui::commit(&mut app.doc, "Draw the sandō", s);
    (h, vid)
}

/// Village `vid` built with its Curves at `curves`.
fn build_with_curves(h: &mut Harness<'_, MassifApp>, vid: massif_core::settlements::Id, curves: f32) {
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.village_mut(vid).unwrap().settings.curves = Some(curves);
        crate::settlements_ui::commit(&mut app.doc, "Curves", s);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(h, 240);
}

/// A Japanese village whose Area is painted wide, as the user did: round
/// its temple forecourt and in a large lobe to the south-west, a sandō
/// drawn by hand through the lobe. It grows over the whole Area, denser
/// near the forecourt: houses in the lobe too, along its sandō, none out
/// of the Area. With MASSIF_SNAPSHOT_DIR, the map with the Area and a
/// textured view (`area-fill-map`, `area-fill-3d`).
#[test]
fn a_village_fills_its_whole_painted_area() {
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    let sando = WIDE_SANDO;
    let (mut h, vid) = a_wide_japanese_village();
    build_with_curves(&mut h, vid, 0.5);
    let s = settlements(&h);
    let outline = s.village(vid).unwrap().outline.clone();
    let own: Vec<&massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid)).collect();
    let centre = |b: &massif_core::settlements::Building| b.footprint().centre();
    let lobe = own.iter().filter(|b| { let c = centre(b); c[0] < 195.0 && c[1] > 330.0 }).count();
    let far = own.iter().map(|b| { let c = centre(b); ((c[0] - 250.0).powi(2) + (c[1] - 240.0).powi(2)).sqrt() }).fold(0.0, f64::max);
    let near_sando = own.iter().filter(|b| { let c = centre(b); c[1] > 330.0 && sando.windows(2).any(|w| seg_dist([c[0], c[1]], w[0], w[1]) < 16.0) }).count();
    let out = own.iter().filter(|b| { let f = b.footprint(); [[f.min[0], f.min[1]], [f.max[0], f.max[1]], [f.min[0], f.max[1]], [f.max[0], f.min[1]]].iter().any(|c| !massif_core::settlements::inside(&outline, c[0] as f64 + 0.5, c[1] as f64 + 0.5)) }).count();
    eprintln!("{} buildings, {lobe} in the lobe, {near_sando} by its sandō, the farthest {far:.0} blocks from the forecourt, {out} out of the Area", own.len());
    let (n, ok) = (own.len(), out == 0 && lobe >= 6 && near_sando >= 3 && far > 140.0);
    // Its Area painted further once built: the panel says it is to build
    // again (it was not, its steps not being compared).
    assert!(!settlements(&h).village(vid).unwrap().to_rebuild());
    let (pa, pb) = (screen_of(&h, 300.0, 230.0), screen_of(&h, 330.0, 230.0));
    drag_screen(&mut h, pa, pb, None);
    assert!(settlements(&h).village(vid).unwrap().to_rebuild(), "painted otherwise since it was built");
    if shots {
        h.state_mut().tools.select(Tool::Selection);
        h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
        for m in h.state_mut().maps.values_mut() {
            m.mode = crate::map_render::MapMode::TrueColour;
        }
        h.run_steps(6);
        save(&mut h, "area-fill-map");
        h.state_mut().tools.settle.selected.clear();
        let y = own.first().map_or(64, |b| b.origin[1]) as f64;
        shot3d(&mut h, [205.0, y, 320.0], 230.0, 1.05, 0.35, "area-fill-3d");
    }
    assert!(ok, "{n} buildings, {lobe} in the lobe, {near_sando} by its sandō, the farthest {far:.0}, {out} out");
}

/// The sandō of a village, drawn with a sharp corner, at Curves 0, at a new
/// village's 50 % and at 100 %: its corner is road at 0 and further from it
/// the higher they are, the map shows it where it is built, a click on its
/// bend picks it, houses stand along the bend and none on it. A village
/// saved before Curves has none. With MASSIF_SNAPSHOT_DIR, each from above,
/// wide and near the bend (`curves-<n>-map`, `-wide`, `-near`).
#[test]
fn the_corners_of_a_village_s_sando_round_by_its_curves() {
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    let old: massif_core::settlements::Settings = serde_json::from_str("{\"density\":0.6}").unwrap();
    assert_eq!(old.curves, None, "a village saved before: as drawn");
    let (mut h, vid) = a_wide_japanese_village();
    assert_eq!(settlements(&h).village(vid).unwrap().settings.curves, Some(0.5), "a new village's Curves");
    // Its panel shows them among its settings.
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    h.run_steps(3);
    h.get_by_label_contains("More settings").scroll_to_me();
    h.run_steps(30);
    h.get_by_label_contains("More settings").click();
    h.run_steps(30);
    h.get_by_label("Curves").scroll_to_me();
    h.run_steps(30);
    if shots {
        save(&mut h, "curves-panel");
    }
    h.state_mut().tools.settle.selected.clear();
    let k = settlements(&h).village(vid).unwrap().marks.iter().position(|m| m.step == "main_road").expect("drawn");
    let layout = crate::settlements_ui::layout_in(&h.state().tools, settlements(&h).village(vid).unwrap().pack.as_deref().unwrap()).unwrap();
    let corner = WIDE_SANDO[2];
    let away = |p: [f64; 2]| (p[0] - corner[0] as f64).hypot(p[1] - corner[1] as f64);
    let mut off = Vec::new();
    for curves in [0.0f32, 0.5, 1.0] {
        build_with_curves(&mut h, vid, curves);
        let s = settlements(&h);
        // Its paving (gravel, and stone of several kinds, slabs where the
        // land steps down), and the line shown round the corner.
        let st = structure_of(&h, vid).expect("built");
        let paved: Vec<bool> = st.palette.iter().map(|p| ["gravel", "stone", "andesite"].iter().any(|n| p.contains(n))).collect();
        let road: Vec<[f64; 2]> = st.tops().into_iter().filter(|(_, (_, k))| paved[*k as usize]).map(|((x, z), _)| [x as f64, z as f64]).collect();
        let line: Vec<[f64; 2]> = crate::layout_ui::shown_roads(s.village(vid).unwrap(), &layout).remove(&k).unwrap().iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let bend = line.iter().copied().min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap();
        let shown = away(bend);
        let near: Vec<[f64; 2]> = line.windows(2).flat_map(|w| (0..=8).map(|t| [w[0][0] + (w[1][0] - w[0][0]) * t as f64 / 8.0, w[0][1] + (w[1][1] - w[0][1]) * t as f64 / 8.0]).collect::<Vec<_>>()).filter(|p| away(*p) < 40.0).collect();
        let to_line = |p: [f64; 2]| near.iter().map(|q| (q[0] - p[0]).hypot(q[1] - p[1])).fold(f64::INFINITY, f64::min);
        let laid = near.iter().filter(|p| road.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= 1.0)).count() as f64 / near.len() as f64;
        // The buildings by the bend, and those the road would run into.
        let own: Vec<_> = s.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.footprint()).collect();
        let by = own.iter().filter(|f| to_line(f.centre()) < 20.0).count();
        let on = own.iter().filter(|f| near.iter().any(|p| p[0] >= f.min[0] as f64 && p[0] <= f.max[0] as f64 && p[1] >= f.min[1] as f64 && p[1] <= f.max[1] as f64)).count();
        let picked = crate::layout_ui::mark_at(s.village(vid).unwrap(), Some(&layout), [bend[0] + 0.5, bend[1] + 0.5], 3.0);
        eprintln!("Curves {:.0} %: the sandō {shown:.1} blocks from its corner, paved along {:.0} % of the line shown, {by} buildings by its bend, {on} on it, {} in all", curves * 100.0, laid * 100.0, own.len());
        off.push((shown, laid, by, on, picked));
        if shots {
            h.state_mut().tools.select(Tool::Selection);
            h.state_mut().tools.settle.selected.clear();
            h.state_mut().tools.settle.mark = Some((vid, k));
            for m in h.state_mut().maps.values_mut() {
                m.mode = crate::map_render::MapMode::TrueColour;
            }
            h.event(egui::Event::PointerGone);
            h.run_steps(6);
            save(&mut h, &format!("curves-{:.0}-map", curves * 100.0));
            h.state_mut().tools.settle.mark = None;
        }
    }
    for (n, curves) in [0.0f32, 0.0, 0.5, 1.0].into_iter().enumerate().filter(|_| shots) {
        build_with_curves(&mut h, vid, curves);
        let y = settlements(&h).buildings.iter().find(|b| b.village == Some(vid)).map_or(64, |b| b.origin[1]) as f64;
        shot3d(&mut h, [150.0, y, 392.0], 105.0, 0.85, 0.35, &format!("curves-{:.0}-near", curves * 100.0));
        // (The first is taken again: the 3D view opens in its own mode.)
        if n > 0 {
            shot3d(&mut h, [205.0, y, 320.0], 230.0, 1.05, 0.35, &format!("curves-{:.0}-wide", curves * 100.0));
        }
    }
    assert!(off.iter().all(|o| o.1 >= 0.95 && o.4 == Some(k)), "built where it is shown, and picked by a click there: {off:?}");
    assert!(off.iter().all(|o| o.2 >= 3 && o.3 == 0), "houses along the bend, none on it: {off:?}");
    assert!(off[0].0 < 1.0 && off[1].0 >= 4.0 && off[2].0 >= off[1].0 + 3.0, "its corner as drawn at 0, rounded at 50 %, more at 100 %: {off:?}");
}

/// A Medieval village of houses of cells grown round its rallying point,
/// built: its id.
fn a_built_medieval_village(h: &mut Harness<'_, MassifApp>) -> massif_core::settlements::Id {
    builtin_packs_dir();
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(4);
    new_village_of(h, "Medieval");
    zoom(h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(h).villages[0].id;
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(h, 240);
    vid
}

/// Built again, a village takes back the houses of cells it built but
/// those changed by hand: one of another type, one of another wealth and
/// one of another seed stay as they are.
#[test]
fn houses_of_a_village_changed_by_hand_are_kept_when_it_is_built_again() {
    let mut h = app(Tool::Structure);
    let vid = a_built_medieval_village(&mut h);
    let s = settlements(&h);
    let houses: Vec<massif_core::settlements::Id> = s.buildings.iter().filter(|b| b.village == Some(vid) && b.model.is_none() && b.params.contains_key("pack house")).map(|b| b.id).collect();
    assert!(houses.len() >= 6, "{} houses of cells", houses.len());
    let (retyped, richer, reseeded, left) = (houses[0], houses[1], houses[2], houses[3]);
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        let b = s.building_mut(retyped).unwrap();
        b.cells = crate::settlements_ui::style_cells("Tower", 1, 1, 1);
        let w = s.building(richer).unwrap().params.get("wealth").copied().unwrap_or(2.0);
        s.building_mut(richer).unwrap().params.insert("wealth".into(), if w >= 3.0 { 1.0 } else { 3.0 });
        s.building_mut(reseeded).unwrap().seed ^= 0x5eed;
        crate::settlements_ui::commit(&mut app.doc, "by hand", s);
    }
    let changed: Vec<massif_core::settlements::Building> = [retyped, richer, reseeded].iter().map(|id| settlements(&h).building(*id).cloned().unwrap()).collect();
    assert!(changed.iter().all(|b| !b.params.contains_key("pack house")), "houses of their own");
    assert!(settlements(&h).building(left).unwrap().params.contains_key("pack house"), "the others still the village's");
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.village_mut(vid).unwrap().seed = 41;
        crate::settlements_ui::commit(&mut app.doc, "seed", s);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 240);
    let s = settlements(&h);
    for b in &changed {
        assert_eq!(s.building(b.id), Some(b), "kept as it was changed");
    }
    assert!(s.building(left).is_none(), "the others built again");
}

/// A path of the Path tool in the style `id` between two points, laid on
/// the map: its structure's number (0: none).
fn a_path(h: &mut Harness<'_, MassifApp>, id: &str, points: [(f32, f32); 2]) -> u32 {
    use massif_core::path::{CurveKind, PathPoint, PathSpec, plan_path, style};
    let doc = &mut h.state_mut().doc;
    let spec = PathSpec { style: style(id).unwrap().resolved(&|b| crate::path_draft::has_block(None, b)), width: 3.0, curve: CurveKind::Smooth, edges: 0.5, decoration: 1.0, lamps: 16, bridges: true, avoid_trees: false, banks: 5.0, grade: 0.4, seed: 7, works: Default::default() };
    let plan = plan_path(&doc.world, doc.dim, &points.map(PathPoint::new), &spec);
    doc.history.begin("Path", doc.dim);
    let laid = crate::path_draft::lay(&mut doc.history, &mut doc.world, doc.dim, &plan, &spec, None);
    doc.commit();
    h.run_steps(2);
    laid.id
}

/// The paths of the Path tool across a village stay as they lie each time
/// it is built: the one it is built over, and one laid through it since.
/// Their blocks do not change, nor the land under them; nothing of the
/// village nor of its houses takes their place; and its own roads come out
/// on the first.
#[test]
fn a_village_built_again_keeps_the_paths_across_it() {
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;
    // A path, and the height of the land in each of its columns.
    type Lain = (Arc<massif_core::structures::Structure>, HashMap<(i32, i32), f32>);
    let lie = |h: &Harness<'_, MassifApp>, id: u32| -> Lain {
        let dim = h.state().doc.dimension();
        let path = dim.structures.iter().find(|s| s.id == id).expect("the path").clone();
        let way = path.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z)));
        let land = path.tops().into_keys().chain(way).filter_map(|c| massif_core::ops::height_at(dim, 0, c.0, c.1, massif_core::ops::Surface::Top).map(|y| (c, y))).collect();
        (path, land)
    };
    let check = |h: &Harness<'_, MassifApp>, was: &Lain, when: &str| {
        let (path, land) = lie(h, was.0.id);
        assert!(path.sections == was.0.sections && path.palette == was.0.palette && path.way == was.0.way, "{when}: the path's blocks");
        assert!(land == was.1, "{when}: the land under the path");
        let tops = path.tops();
        for st in h.state().doc.dimension().structures.iter().filter(|s| !s.is_path()) {
            let house = matches!(st.owner, Some(Item::Building(_)));
            for sec in &st.sections {
                for &(i, k) in &sec.blocks {
                    let [x, y, z] = sec.block(i);
                    let Some(ground) = land.get(&(x, z)) else { continue };
                    let top = tops.get(&(x, z)).map_or((ground + 0.5).floor() as i32 - 1, |t| t.0);
                    assert!(!house && y > top + 3, "{when}: {} of {} at {x}, {y}, {z}, on a path", st.palette[k as usize], st.name);
                }
            }
        }
    };
    let mut h = app(Tool::Structure);
    let first = a_path(&mut h, "town", [(110.0, 222.0), (350.0, 234.0)]);
    let lain = lie(&h, first);
    let vid = a_built_medieval_village(&mut h);
    check(&h, &lain, "built over it");
    // It lies along it, and its roads come out on it.
    let st = structure_of(&h, vid).expect("built");
    let street: Vec<bool> = st.palette.iter().map(|p| massif_core::settlements::street_kind(p) == 1).collect();
    let way: HashSet<(i32, i32)> = lain.0.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))).collect();
    let near = |c: (i32, i32), r: i32| (-r..=r).any(|dz| (-r..=r).any(|dx| way.contains(&(c.0 + dx, c.1 + dz))));
    let tops = st.tops();
    let along = tops.keys().filter(|c| near(**c, 4)).count();
    let meet = tops.iter().filter(|(c, t)| street[t.1 as usize] && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| way.contains(&(c.0 + d.0, c.1 + d.1)))).count();
    eprintln!("{along} columns of the village within 4 blocks of the path, {meet} of its roads against it");
    assert!(along > 100 && meet > 0, "{along} columns of the village along the path, {meet} of its roads against it");
    // Another through the village as it stands, then the village again.
    let second = a_path(&mut h, "country", [(206.0, 150.0), (214.0, 350.0)]);
    let lain = [lie(&h, first), lie(&h, second)];
    for when in ["built again", "built once more"] {
        let before = built_of(&h, vid);
        {
            let app = h.state_mut();
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        }
        h.run_steps(2);
        settle_jobs(&mut h, 240);
        let now = built_of(&h, vid);
        assert!(!now.is_empty() && !now.iter().any(|s| before.iter().any(|b| Arc::ptr_eq(s, b))), "{when}: not built");
        for p in &lain {
            check(&h, p, when);
        }
        let houses = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).count();
        assert!(houses >= 6, "{when}: {houses} houses");
    }
}

/// Two villages of the test pack side by side, the first twice as wide as
/// deep, built (both asked for at once, built in turn): the harness, the
/// pack's folder and their ids.
fn two_built_villages(name: &str) -> (Harness<'static, MassifApp>, std::path::PathBuf, Vec<massif_core::settlements::Id>) {
    let dir = std::env::temp_dir().join(format!("massif-village-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    massif_structures::village::testpack::write_pack(&dir).unwrap();
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.settle.village_pack = format!("folder:{}", dir.display());
    drag(&mut h, (100.0, 100.0), (280.0, 190.0));
    drag(&mut h, (320.0, 100.0), (440.0, 220.0));
    let ids: Vec<massif_core::settlements::Id> = settlements(&h).villages.iter().map(|v| v.id).collect();
    assert_eq!(ids.len(), 2);
    {
        let app = h.state_mut();
        for &v in &ids {
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, v);
        }
        assert_eq!(app.tools.village.rt.queued(), ids.iter().map(|v| Some(*v)).collect::<Vec<_>>(), "both asked for, in turn");
    }
    settle_jobs(&mut h, 240);
    (h, dir, ids)
}

/// The structure village `v` built, if any.
fn structure_of(h: &Harness<'_, MassifApp>, v: massif_core::settlements::Id) -> Option<massif_core::structures::Structure> {
    h.state().doc.dimension().structures.iter().find(|st| st.owner == Some(Item::Village(v))).map(|st| (**st).clone())
}

/// Each of villages `ids` built again (its structure no longer `first`)
/// inside its outline as it now is.
fn built_again_where_they_are(h: &Harness<'_, MassifApp>, ids: &[massif_core::settlements::Id], first: &[u32]) {
    let s = settlements(h);
    for (k, v) in ids.iter().enumerate() {
        let st = structure_of(h, *v).expect("built again");
        let inside = share_inside(&st, &s.village(*v).unwrap().outline);
        eprintln!("village {v}: structure {} → {}, {inside:.3} inside its outline", first[k], st.id);
        assert!(st.id != first[k] && inside > 0.97, "village {v} built again where it now is");
    }
}

/// Two built villages moved together are both built again where they now
/// are, in the step of the move: one step to undo.
#[test]
fn villages_moved_together_are_all_built_again() {
    let (mut h, dir, ids) = two_built_villages("pair");
    let first: Vec<u32> = ids.iter().map(|v| structure_of(&h, *v).expect("built").id).collect();
    let steps = h.state().doc.history.undo_count();
    {
        let app = h.state_mut();
        app.tools.select(Tool::Selection);
        app.tools.settle.selected = ids.iter().map(|v| Item::Village(*v)).collect();
        app.tools.settle.gesture = Some(crate::settlements_ui::Gesture::Move { from: [100.0, 100.0], to: [100.0, 160.0] });
        crate::settlements_ui::release(&mut app.doc, &mut app.tools);
    }
    settle_jobs(&mut h, 240);
    built_again_where_they_are(&h, &ids, &first);
    assert_eq!(h.state().doc.history.undo_count(), steps + 1, "one step");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A village turned with R, and villages spread with the Spread button,
/// turn and spread as with the box's handles: their outlines and steps,
/// built again where they now are (only their houses turned or spread
/// before, their outlines left as they were).
#[test]
fn villages_turned_by_key_or_spread_by_button_are_built_again() {
    let (mut h, dir, ids) = two_built_villages("turned");
    let outline = |h: &Harness<'_, MassifApp>, v| settlements(h).village(v).unwrap().outline.clone();
    let wide = |o: &[[i32; 2]]| o.iter().map(|p| p[0]).max().unwrap() - o.iter().map(|p| p[0]).min().unwrap();
    let o0 = outline(&h, ids[0]);
    let first: Vec<u32> = ids.iter().map(|v| structure_of(&h, *v).expect("built").id).collect();
    // R over the map, the first selected.
    {
        let app = h.state_mut();
        app.tools.select(Tool::Selection);
        app.tools.settle.selected = vec![Item::Village(ids[0])];
    }
    h.run_steps(2);
    let p = screen_of(&h, 190.0, 145.0);
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(2);
    key(&mut h, egui::Key::R);
    h.run_steps(2);
    settle_jobs(&mut h, 240);
    let turned = outline(&h, ids[0]);
    eprintln!("turned with R: {} → {} blocks across", wide(&o0), wide(&turned));
    assert!(wide(&turned) + 60 < wide(&o0), "its outline turned");
    built_again_where_they_are(&h, &ids[..1], &first[..1]);
    // Both, spread with the button.
    let first: Vec<u32> = ids.iter().map(|v| structure_of(&h, *v).expect("built").id).collect();
    let (o0, o1) = (outline(&h, ids[0]), outline(&h, ids[1]));
    h.state_mut().tools.settle.selected = ids.iter().map(|v| Item::Village(*v)).collect();
    h.run_steps(3);
    h.get_by_label_contains("Spread").scroll_to_me();
    h.run_steps(30);
    h.get_by_label_contains("Spread").click();
    h.run_steps(2);
    settle_jobs(&mut h, 240);
    for (v, o) in ids.iter().zip([&o0, &o1]) {
        let now = outline(&h, *v);
        eprintln!("village {v}: {} → {} blocks across", wide(o), wide(&now));
        assert!(wide(&now) > wide(o) + 10, "its outline spread");
    }
    built_again_where_they_are(&h, &ids, &first);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rallying point of a built village moved with the Selection tool
/// takes its outline with it, and the village is built again round it
/// there (its outline stayed where it was); that of a locked village does
/// not move.
#[test]
fn a_rallying_point_moved_takes_its_village_s_outline_with_it() {
    let mut h = app(Tool::Structure);
    let vid = a_built_medieval_village(&mut h);
    let k = settlements(&h).village(vid).unwrap().marks.iter().position(|m| m.step == "square").unwrap();
    let point = |h: &Harness<'_, MassifApp>| match settlements(h).village(vid).unwrap().marks[k].shape {
        massif_core::settlements::Shape::Point(q) => q,
        _ => unreachable!(),
    };
    let at = point(&h);
    let first = structure_of(&h, vid).expect("built").id;
    let mv = |h: &mut Harness<'_, MassifApp>| {
        let app = h.state_mut();
        app.tools.select(Tool::Selection);
        // (Picked alone, as a click on it picks it.)
        app.tools.settle.selected.clear();
        app.tools.settle.mark = Some((vid, k));
        app.tools.settle.gesture = Some(crate::settlements_ui::Gesture::Move { from: [at[0] as f64 + 0.5, at[1] as f64 + 0.5], to: [at[0] as f64 + 120.5, at[1] as f64 + 0.5] });
        crate::settlements_ui::release(&mut app.doc, &mut app.tools);
    };
    mv(&mut h);
    settle_jobs(&mut h, 240);
    let now = point(&h);
    assert_eq!(now, [at[0] + 120, at[1]], "moved");
    let outline = settlements(&h).village(vid).unwrap().outline.clone();
    let (x0, x1) = (outline.iter().map(|p| p[0]).min().unwrap(), outline.iter().map(|p| p[0]).max().unwrap());
    eprintln!("rallying point at {now:?}, outline from x {x0} to {x1}");
    assert!(massif_core::settlements::inside(&outline, now[0] as f64 + 0.5, now[1] as f64 + 0.5) && ((x0 + x1) / 2 - now[0]).abs() <= 2, "its outline round it");
    let st = structure_of(&h, vid).expect("built again");
    assert!(st.id != first && share_inside(&st, &outline) > 0.97, "built again there");
    // Locked, it stays.
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.village_mut(vid).unwrap().locked = true;
        crate::settlements_ui::commit(&mut app.doc, "Lock", s);
    }
    let at = point(&h);
    mv(&mut h);
    assert_eq!(point(&h), at, "a locked village's rallying point stays");
}

/// The Building Designer applied after its village was built again under
/// it (its house gone, another built in its place) lays the design where
/// the house stood, a house of the user's in place of the village's, kept
/// when the village is built again (the work was lost, the window closed
/// with nothing said).
#[test]
fn a_design_applied_after_its_village_was_built_again_is_laid_where_its_house_stood() {
    let mut h = app(Tool::Structure);
    let vid = a_built_medieval_village(&mut h);
    let house = settlements(&h).buildings.iter().find(|b| b.village == Some(vid) && b.model.is_none() && b.params.contains_key("pack house")).cloned().unwrap();
    let mut d = crate::settlements_ui::Designer::new(house.clone());
    d.building.seed ^= 0xd5;
    let rebuild = |h: &mut Harness<'_, MassifApp>| {
        {
            let app = h.state_mut();
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        }
        h.run_steps(2);
        settle_jobs(h, 240);
    };
    rebuild(&mut h);
    assert!(settlements(&h).building(house.id).is_none(), "its house built anew");
    let said = crate::settlements_ui::apply_designer(&mut h.state_mut().doc, &d).expect("applied");
    eprintln!("{said:?}");
    let s = settlements(&h);
    let laid = s.buildings.iter().find(|b| b.seed == d.building.seed).cloned().expect("the design laid");
    assert_eq!((laid.cells.clone(), [laid.origin[0], laid.origin[2]]), (d.building.cells.clone(), [house.origin[0], house.origin[2]]), "where it stood");
    assert!(laid.moved && !laid.params.contains_key("pack house") && s.clash(laid.id).is_none(), "the user's, alone there");
    rebuild(&mut h);
    assert_eq!(settlements(&h).building(laid.id).map(|b| b.seed), Some(d.building.seed), "kept when its village is built again");
}

/// The distance from `p` to the segment `a`–`b`.
fn seg_dist(p: [f64; 2], a: [i32; 2], b: [i32; 2]) -> f64 {
    let (a, b) = ([a[0] as f64, a[1] as f64], [b[0] as f64, b[1] as f64]);
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dz)
}

/// Village `vid`'s buildings as the export lays them, over land Populate
/// covered before they were built: in each column of a floor, from the
/// floor up to the roof, only the building's own blocks and air (no
/// ground, grass, flower nor tree), its floor its own block; and no tree's
/// trunk in any of its columns, its eaves' included.
fn nothing_grows_inside(h: &mut Harness<'_, MassifApp>, vid: massif_core::settlements::Id) {
    use massif_anvil::extract::{Bottom, ExtractOptions, extract};
    let s = settlements(h);
    let own: Vec<&massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid)).collect();
    let feet: Vec<massif_core::settlements::Footprint> = own.iter().map(|b| b.footprint().grown(2)).collect();
    let rect = massif_core::coords::BlockRect::new(feet.iter().map(|f| f.min[0]).min().unwrap(), feet.iter().map(|f| f.min[1]).min().unwrap(), feet.iter().map(|f| f.max[0]).max().unwrap() + 1, feet.iter().map(|f| f.max[1]).max().unwrap() + 1);
    let selection = massif_core::selection::Selection::shape(&massif_core::selection::Shape::Rect(rect));
    let dim = h.state().doc.dim;
    let options = ExtractOptions { dimension: dim, target: massif_anvil::Target::release("1.21.11").unwrap(), mod_blocks: Default::default(), families: Default::default(), bottom: Bottom::BelowGround(4), objects: true, structures: true, biomes: false };
    let world = h.state_mut().doc.world.snapshot();
    let got = extract(&world, &selection, &options, &massif_anvil::Progress::default()).unwrap();
    let v = &got.volume;
    let [sw, sh, sl] = v.size.map(|n| n as i32);
    let at = |x: i32, y: i32, z: i32| -> &str {
        let (lx, ly, lz) = (x - got.corner[0], y - got.corner[1], z - got.corner[2]);
        if lx < 0 || ly < 0 || lz < 0 || lx >= sw || ly >= sh || lz >= sl {
            return "minecraft:air";
        }
        let state = &v.palette[v.blocks[(lx + lz * sw + ly * sw * sl) as usize] as usize];
        state.split('[').next().unwrap_or(state)
    };
    let mut wrong: Vec<String> = Vec::new();
    let mut rooms = 0;
    for b in &own {
        let blocks: Vec<([i32; 3], String)> = match &b.model {
            Some(m) => m.blocks.iter().map(|q| { let [x, z] = b.to_world(q[0] as i32, q[2] as i32); ([x, b.origin[1] + q[1] as i32, z], m.palette[q[3] as usize].clone()) }).collect(),
            None => b.world_blocks(),
        };
        let mine: std::collections::HashMap<[i32; 3], &str> = blocks.iter().filter(|(_, st)| !massif_core::objects::is_nothing(st)).map(|(p, st)| (*p, st.split('[').next().unwrap_or(st))).collect();
        let floor = b.floor_y();
        let mut tops: std::collections::HashMap<(i32, i32), i32> = std::collections::HashMap::new();
        for p in mine.keys() {
            let t = tops.entry((p[0], p[2])).or_insert(p[1]);
            *t = (*t).max(p[1]);
        }
        let label = if b.name.is_empty() { b.source.label().to_owned() } else { b.name.clone() };
        for (&(x, z), &top) in &tops {
            let floored = mine.contains_key(&[x, floor, z]);
            for y in floor..=top + 6 {
                let here = at(x, y, z);
                if let Some(own) = mine.get(&[x, y, z]) {
                    if y == floor && here != *own {
                        wrong.push(format!("{label}: floor at {:?} is {here}, not its {own}", [x, y, z]));
                    }
                    continue;
                }
                if floored && y > floor && y < top {
                    rooms += 1;
                    if here != "minecraft:air" && here != "minecraft:cave_air" {
                        wrong.push(format!("{label}: {here} inside at {:?}", [x, y, z]));
                    }
                } else if y > floor && (here.ends_with("_log") || here.ends_with("_wood") || here.ends_with("_stem")) {
                    wrong.push(format!("{label}: a trunk ({here}) in its columns at {:?}", [x, y, z]));
                }
            }
        }
    }
    eprintln!("{} buildings, {rooms} blocks of their rooms looked at, {} wrong", own.len(), wrong.len());
    assert!(rooms > 0 && wrong.is_empty(), "{} wrong: {:#?}", wrong.len(), &wrong[..wrong.len().min(30)]);
}

/// A village of pack `pack` (its name in the list) on steep wooded hills:
/// Populate's trees laid first, as on the user's maps.
fn village_on_wooded_hills(pack: &str, road: bool) {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, relief: 250.0, feature_size: 70.0, seed: 7, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        // A forest over the hills: Edit ▸ Populate whole map as it comes.
        let doc = &mut app.doc;
        let reg = doc.world.registry.clone();
        let sea = doc.world.meta.sea_level;
        doc.history.begin("Populate", doc.dim);
        let laid = massif_core::populate::lay(&mut doc.history.edit(&mut doc.world, 0), &reg, &massif_core::auto::AutoRules::default(), sea, &massif_core::populate::Settings::default(), None, &Default::default());
        doc.commit();
        if let Some(r) = laid.registry {
            doc.world.registry = r;
        }
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    h.run_steps(4);
    new_village_of(&mut h, pack);
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    if road {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        let v = s.villages.iter_mut().find(|v| v.id == vid).expect("the village");
        v.marks.push(massif_core::settlements::Mark { step: "main_road".into(), shape: massif_core::settlements::Shape::Line(vec![[168, 230], [205, 240], [262, 262], [292, 270]]) });
        crate::settlements_ui::commit(&mut app.doc, "Draw the main road", s);
    }
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let all = settlements(&h);
    let names: Vec<String> = all.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.name.clone()).collect();
    eprintln!("{} buildings on the hills: {names:?}", names.len());
    let japanese = pack == "Japanese";
    if !japanese {
        // (The church's and the town hall's streets to the square may take
        // the room of a stall.)
        assert!(names.iter().any(|n| n.as_str() == "Market"), "{names:?}");
    }
    let temple = if japanese { "Temple" } else { "Church" };
    assert!(names.iter().any(|n| n == temple), "{names:?}");
    nothing_grows_inside(&mut h, vid);
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        let tag = format!("{}-hills{}", pack.to_lowercase(), if road { "-road" } else { "" });
        h.state_mut().tools.select(Tool::Selection);
        for m in h.state_mut().maps.values_mut() {
            m.mode = crate::map_render::MapMode::TrueColour;
        }
        zoom(&mut h, 3.0, [230.0, 250.0]);
        h.run_steps(6);
        save(&mut h, &format!("{tag}-map"));
        // The church: the building of that name nearest the square.
        let church = all.buildings.iter().filter(|b| b.village == Some(vid) && b.name == temple).map(|b| [b.origin[0], b.origin[2]]).next();
        {
            let app = h.state_mut();
            let id = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
            // Alone in the window: the shots 16:9.
            app.layout.current_mut().maximized = Some(id);
        }
        h.run_steps(5);
        // (name, what it looks at, distance, pitch, yaw: turned from the
        // view's own, or set when `true`).
        let mut shots: Vec<(String, [f64; 2], f32, f32, f32, bool)> = vec![(format!("{tag}-top"), [230.0, 250.0], 150.0, 1.35, 0.0, false)];
        let streets = all.villages.iter().find(|v| v.id == vid).map(|v| v.streets.clone()).unwrap_or_default();
        // The top of the land or of the village's blocks on it.
        let ground = |x: f64, z: f64| {
            let (x, z) = (x.floor() as i32, z.floor() as i32);
            let doc = &h.state().doc;
            let mut col = Vec::new();
            let built = doc.dimension().structures.iter().filter_map(|s| {
                col.clear();
                s.column(x, z, &mut col);
                col.iter().filter(|(_, k)| !s.palette[*k as usize].ends_with(":air")).map(|(y, _)| *y + 1).max()
            }).max();
            crate::tools::probe(doc, x, z).map_or(64.0, |p| p.height as f64).max(built.map_or(f64::MIN, f64::from))
        };
        // Down a street, from 8 blocks over it, along it: the eye above one
        // of its middle line, looking at one 24 further on, every column
        // between within a block of that line (its columns are a set) and
        // a block clear of every building, rising four blocks at most.
        let cells: std::collections::HashSet<[i32; 2]> = streets.iter().copied().collect();
        let feet: Vec<massif_core::settlements::Footprint> = all.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.footprint().grown(1)).collect();
        let on = |x: f64, z: f64| {
            let (x, z) = (x.floor() as i32, z.floor() as i32);
            (-1..=1).any(|i| (-1..=1).any(|j| cells.contains(&[x + i, z + j]))) && !feet.iter().any(|f| x >= f.min[0] && x <= f.max[0] && z >= f.min[1] && z <= f.max[1])
        };
        let mut taken: Vec<(f64, f64)> = Vec::new();
        let mut sorted = streets.clone();
        sorted.sort_by_key(|p| (((p[0] - 230).pow(2) + (p[1] - 250).pow(2)) as f64).sqrt() as i32 / 6);
        'shots: for a in sorted.iter().step_by(3) {
            let away = ((a[0] - 230) as f64).hypot((a[1] - 250) as f64);
            if !(14.0..=70.0).contains(&away) {
                continue;
            }
            for k in 0..16 {
                let t = k as f64 * std::f64::consts::TAU / 16.0;
                let (sx, sz) = (t.sin(), t.cos());
                let (ax, az) = (a[0] as f64 + 0.5, a[1] as f64 + 0.5);
                if taken.iter().any(|q| ((q.1 - t + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs() < 0.9 || (q.0 - ax).hypot(0.0) < 0.0)
                    || !(0..=24).all(|d| on(ax + sx * d as f64, az + sz * d as f64))
                    || (ground(ax, az) - ground(ax + sx * 24.0, az + sz * 24.0)).abs() > 4.0
                {
                    continue;
                }
                taken.push((ax, t));
                let (bx, bz) = (ax + sx * 24.0, az + sz * 24.0);
                let up = (ground(ax, az) + 8.0 - ground(bx, bz)) as f32;
                shots.push((format!("{tag}-street-{}", taken.len() - 1), [bx, bz], 24f32.hypot(up), up.atan2(24.0), (-sx).atan2(-sz) as f32, true));
                if taken.len() == 4 {
                    break 'shots;
                }
                break;
            }
        }
        // The square from 9 blocks over its four ways in, 14 out.
        for k in 0..4 {
            let t = k as f32 * std::f32::consts::FRAC_PI_2 + 0.3;
            let (ex, ez) = (230.0 + 14.0 * t.sin() as f64, 250.0 + 14.0 * t.cos() as f64);
            let up = (ground(ex, ez) + 9.0 - ground(230.0, 250.0)) as f32;
            shots.push((format!("{tag}-square-{k}"), [230.0, 250.0], 14f32.hypot(up), up.atan2(14.0), t, true));
        }
        if let Some(c) = church {
            for k in 0..2 {
                shots.push((format!("{tag}-church-{k}"), [(c[0] as f64 + 230.0) / 2.0, (c[1] as f64 + 250.0) / 2.0], 75.0, 0.45, k as f32 * std::f32::consts::PI, false));
            }
        }
        for (name, at, distance, pitch, yaw, set) in shots {
            let mut before = Vec::new();
            {
                let app = h.state_mut();
                let doc = &app.doc;
                for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                    v.mode = crate::map_render::MapMode::TrueColour;
                    v.invalidate_all();
                    v.go_to(doc, at[0], at[1], false);
                    v.camera.distance = distance;
                    v.camera.pitch = pitch;
                    before.push(v.camera.yaw);
                    v.camera.yaw = if set { yaw } else { v.camera.yaw + yaw };
                }
            }
            for _ in 0..200 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            save(&mut h, &name);
            let app = h.state_mut();
            for (v, y) in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()).zip(before) {
                v.camera.yaw = y;
            }
        }
    }
}

#[test]
fn a_medieval_village_on_steep_hills() {
    medieval_village_on_steep_hills(false);
}

#[test]
fn a_medieval_village_on_steep_hills_with_a_main_road() {
    medieval_village_on_steep_hills(true);
}

#[test]
fn a_japanese_village_on_steep_wooded_hills() {
    village_on_wooded_hills("Japanese", false);
}

#[test]
fn a_japanese_village_on_steep_wooded_hills_with_a_sando() {
    village_on_wooded_hills("Japanese", true);
}

#[test]
fn a_medieval_village_grows_round_its_square() {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let s = settlements(&h);
    let names: Vec<String> = s.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.name.clone()).collect();
    eprintln!("{} buildings: {names:?}", names.len());
    let count = |k: &str| names.iter().filter(|n| n.to_lowercase().contains(k)).count();
    assert_eq!(count("church"), 1, "one church");
    assert_eq!(count("town"), 1, "one town hall");
    assert!(count("market") >= 1, "stalls round the square");
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        h.state_mut().tools.select(Tool::Selection);
        h.state_mut().tools.settle.selected.clear();
        for m in h.state_mut().maps.values_mut() {
            m.mode = crate::map_render::MapMode::TrueColour;
        }
        zoom(&mut h, 3.0, [230.0, 250.0]);
        h.run_steps(6);
        save(&mut h, "medieval-village-map");
        {
            let app = h.state_mut();
            let id = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
        }
        h.run_steps(5);
        // The largest house near the square: an L or a T, often with a porch.
        let house = settlements(&h)
            .buildings
            .iter()
            .filter(|b| b.village == Some(vid) && b.name == "House" && ((b.origin[0] - 230) as f64).hypot((b.origin[2] - 250) as f64) < 45.0)
            .max_by_key(|b| {
                let s = b.size();
                s[0] * s[2]
            })
            .map(|b| {
                let s = b.size();
                [b.origin[0] as f64 + s[0] as f64 / 2.0, b.origin[2] as f64 + s[2] as f64 / 2.0]
            })
            .unwrap_or([230.0, 250.0]);
        let well = settlements(&h).buildings.iter().find(|b| b.village == Some(vid) && b.name == "Well").map_or([230.0, 250.0], |b| [b.origin[0] as f64 + 3.5, b.origin[2] as f64 + 3.5]);
        // A house of each wealth, close: its roof's edges and windows.
        // Told by their palettes: deepslate tiles (rich), oak tiles over
        // stone bricks (the middle), oak over cobblestone (poor).
        let wealth = |b: &massif_core::settlements::Building| -> &str {
            let p = b.model.as_ref().map(|m| m.palette.clone()).unwrap_or_default();
            if p.iter().any(|s| s.starts_with("minecraft:deepslate_tile_stairs")) {
                "_w3"
            } else if p.iter().any(|s| s == "minecraft:stone_bricks") {
                "_w2"
            } else {
                "_w1"
            }
        };
        let tier = |w: &str| {
            settlements(&h)
                .buildings
                .iter()
                .filter(|b| b.village == Some(vid) && b.name == "House" && wealth(b) == w)
                .min_by_key(|b| (b.origin[0] - 230).abs() + (b.origin[2] - 250).abs())
                .map(|b| {
                    let s = b.model.as_ref().map_or(b.size(), |m| m.size);
                    [b.origin[0] as f64 + s[0] as f64 / 2.0, b.origin[2] as f64 + s[2] as f64 / 2.0]
                })
        };
        let mut shots: Vec<(String, [f64; 2], f32, f32)> = [("medieval-village-well", well, 16.0, 0.35), ("medieval-village-3d", [230.0, 250.0], 110.0, 0.6), ("medieval-village-3d-close", [230.0, 250.0], 55.0, 0.45), ("medieval-village-house", house, 26.0, 0.32), ("medieval-village-square", [230.0, 250.0], 42.0, 1.05), ("medieval-village-square-top", [230.0, 250.0], 48.0, 1.5), ("medieval-village-square-low", [230.0, 250.0], 40.0, 0.38)].into_iter().map(|(n, a, d, p)| (n.to_owned(), a, d, p)).collect();
        for (w, name) in [("_w3", "rich"), ("_w2", "middle"), ("_w1", "poor")] {
            if let Some(at) = tier(w) {
                shots.push((format!("medieval-house-{name}"), at, 24.0, 0.45));
            }
        }
        for (name, at, distance, pitch) in shots {
            {
                let app = h.state_mut();
                let doc = &app.doc;
                for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                    v.mode = crate::map_render::MapMode::TrueColour;
                    v.invalidate_all();
                    v.go_to(doc, at[0], at[1], false);
                    v.camera.distance = distance;
                    v.camera.pitch = pitch;
                    // The low shot looks across the square from the side
                    // away from the church.
                    if name.ends_with("-low") {
                        v.camera.yaw += std::f32::consts::FRAC_PI_2;
                    }
                }
            }
            for _ in 0..200 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            save(&mut h, &name);
        }
    }
}

#[test]
fn village_controls_round_trip_and_move_a_single_point() {
    builtin_packs_dir();
    let mut h = app(Tool::Villages);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(3);
    new_village_of(&mut h, "Bourg (example)");
    zoom(&mut h, 1.2, [260.0, 250.0]);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 200.0, 250.0);
    h.run_steps(3);
    let first = settlements(&h).villages[0].marks.clone();
    h.get_by_label("Rallying point").click();
    h.run_steps(3);
    assert_eq!(h.state().tools.settle.step.as_deref(), Some("square"));
    click(&mut h, 230.0, 270.0);
    h.run_steps(3);
    let v = &settlements(&h).villages[0];
    assert_eq!(v.marks.len(), 1);
    assert_ne!(v.marks, first);
    let mut s = settlements(&h);
    s.villages[0].settings = massif_core::settlements::Settings { density: Some(0.9), buildings: Some(31), wealth: Some(0.6), road_width: Some(4), curves: Some(0.25), gardens: Some(false), fields: Some(0.3), houses: None, materials: None, modded: None };
    let text = serde_json::to_string(&s).unwrap();
    let again: massif_core::settlements::Settlements = serde_json::from_str(&text).unwrap();
    assert_eq!(s, again);
    crate::settlements_ui::commit(&mut h.state_mut().doc, "settings", again);
    h.run_steps(3);
    save(&mut h, "village-manual");
    h.state_mut().doc.undo();
    // (A new village's own: its Curves, and the materials of its land.)
    assert_eq!(settlements(&h).villages[0].settings, massif_core::settlements::Settings { curves: Some(0.5), materials: Some("land".into()), ..Default::default() });
    h.state_mut().tools.select(Tool::Structure);
    h.run_steps(3);
    assert!(!crate::settlements_ui::laying(&h.state().tools));
}

/// Enlarging the plan on a negative side keeps the old bays at their map coordinates.
#[test]
fn the_building_designer_grows_round_its_rooms() {
    use massif_core::settlements::{Cell, CellKind};
    let mut h = app(Tool::BuildingPlace);
    h.set_size(egui::vec2(1520.0, 960.0));
    click(&mut h, 200.0, 200.0);
    let initial = settlements(&h).buildings[0].clone();
    assert_eq!(initial.size(), [9, 5, 5]);
    for t in 0..4 {
        let mut b = initial.clone();
        b.turns = t;
        let mut s = settlements(&h);
        *s.building_mut(b.id).unwrap() = b.clone();
        crate::settlements_ui::commit(&mut h.state_mut().doc, "Orientation", s);
        let mut d = crate::settlements_ui::Designer::new(b.clone());
        d.building.cells.push(Cell { at: [-1, 0, 0], kind: CellKind::Room });
        d.building.cells.push(Cell { at: [0, 0, -1], kind: CellKind::Room });
        crate::settlements_ui::apply_designer(&mut h.state_mut().doc, &d).unwrap();
        let new = settlements(&h).buildings[0].clone();
        assert_eq!(new.to_world(4, 4), b.to_world(0, 0));
    }
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        let previous = crate::i18n::chosen();
        crate::i18n::set_language(crate::i18n::Language::French);
        let mut d = crate::settlements_ui::Designer::new(initial);
        d.building.seed = 2;
        d.building.params.insert("wealth".into(), 3.0);
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(crate::settlements_ui::Designer::new(d.building.clone()))));
        h.run_steps(5);
        save(&mut h, "designer-grow-1");
        d.building.cells.push(Cell { at: [1, 1, 0], kind: CellKind::Room });
        d.building.cells.push(Cell { at: [0, 1, 0], kind: CellKind::Terrace });
        d.selected = Some([1, 1, 0]);
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(d)));
        h.run_steps(5);
        save(&mut h, "designer-grow-2");
        crate::i18n::set_language(previous);
    }
}

/// The user's case: a Medieval village on wooded hills, built, then built
/// again. Its streets stay (on the map and as blocks), and its houses
/// stand in the ground, a course of foundation at most above it.
#[test]
fn a_medieval_village_built_again_keeps_its_streets() {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, relief: 250.0, feature_size: 70.0, seed: 7, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    let streets_of = |h: &Harness<'_, MassifApp>| {
        let doc = &h.state().doc;
        let v = doc.dimension().settlements.village(vid).cloned().unwrap();
        let mut col = Vec::new();
        let mut paths = 0;
        for s in doc.dimension().structures.iter().filter(|s| s.owner == Some(Item::Village(vid))) {
            for &[x, z] in &v.streets {
                col.clear();
                s.column(x, z, &mut col);
                paths += col.iter().any(|(_, k)| { let p = &s.palette[*k as usize]; p.contains("dirt_path") || p.contains("coarse_dirt") || p.contains("gravel") || p.contains("cobble") || p.contains("stone_bricks") || p.contains("andesite") }) as usize;
            }
        }
        (v.streets.len(), paths)
    };
    // Built, built again, then built again denser and with 48 buildings
    // asked for (the user's village), then with wider roads.
    for round in 0..4 {
        if round >= 2 {
            let app = h.state_mut();
            let mut st = (*app.doc.dimension().settlements).clone();
            let v = st.villages.iter_mut().find(|v| v.id == vid).unwrap();
            v.settings.density = Some(1.0);
            v.settings.buildings = Some(48);
            if round == 3 {
                v.settings.road_width = Some(5);
            }
            crate::settlements_ui::commit(&mut app.doc, "Settings", st);
        }
        {
            let app = h.state_mut();
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        }
        h.run_steps(2);
        settle_jobs(&mut h, 120);
        let n = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).count();
        let (streets, paved) = streets_of(&h);
        // Houses with no path within 3 blocks of any side.
        let orphans: Vec<[i32; 2]> = {
            let doc = &h.state().doc;
            let mut path = std::collections::HashSet::new();
            for st in doc.dimension().structures.iter().filter(|s| s.owner == Some(Item::Village(vid))) {
                for (c, (_, k)) in st.tops() {
                    let b = &st.palette[k as usize];
                    if b.contains("dirt_path") || b.contains("gravel") || b.contains("cobble") || b.contains("stone_bricks") || b.contains("andesite") || b.contains("_planks") {
                        path.insert(c);
                    }
                }
            }
            settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).filter(|b| {
                let f = b.footprint();
                !(f.min[0] - 3..=f.max[0] + 3).any(|x| (f.min[1] - 3..=f.max[1] + 3).any(|z| (x < f.min[0] || x > f.max[0] || z < f.min[1] || z > f.max[1]) && path.contains(&(x, z))))
            }).map(|b| { let f = b.footprint(); [f.min[0], f.min[1]] }).collect()
        };
        eprintln!("round {round}: {n} buildings, {streets} street cells, {paved} with a path block, {} with no path beside: {orphans:?}", orphans.len());
        if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
            for m in h.state_mut().maps.values_mut() {
                m.mode = crate::map_render::MapMode::TrueColour;
            }
            zoom(&mut h, 3.0, [230.0, 250.0]);
            h.run_steps(6);
            save(&mut h, &format!("rebuilt-{round}-map"));
        }
        assert!(streets > 150 && paved * 10 > streets * 7, "round {round}: {streets} street cells, {paved} paved");
    }
    aerial(&mut h, vid, "hills-aerial");
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        // Three houses near the square, from 16 blocks out and a little
        // over them: their foundations against the slope.
        let mut houses: Vec<[i32; 2]> = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid) && b.name.starts_with("House")).map(|b| { let f = b.footprint(); [(f.min[0] + f.max[0]) / 2, (f.min[1] + f.max[1]) / 2] }).collect();
        houses.sort_by_key(|c| (c[0] - 230).pow(2) + (c[1] - 250).pow(2));
        {
            let app = h.state_mut();
            app.tools.select(Tool::Selection);
            let id = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
            app.layout.current_mut().maximized = Some(id);
        }
        h.run_steps(5);
        for (k, c) in houses.iter().take(3).enumerate() {
            {
                let app = h.state_mut();
                let doc = &app.doc;
                for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                    v.mode = crate::map_render::MapMode::TrueColour;
                    v.invalidate_all();
                    v.go_to(doc, c[0] as f64, c[1] as f64, false);
                    v.camera.distance = 30.0;
                    v.camera.pitch = 0.32;
                    v.camera.yaw = 0.7 + k as f32 * 2.1;
                }
            }
            for _ in 0..200 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            save(&mut h, &format!("rebuilt-house-{k}"));
        }
    }
}

/// A pointer drag on the screen from `a` to `b`, a shot named `mid` taken
/// halfway if given.
fn drag_screen(h: &mut Harness<'_, MassifApp>, a: Pos2, b: Pos2, mid: Option<&str>) {
    h.event(egui::Event::PointerMoved(a));
    h.step();
    press(h, a, true, Modifiers::NONE);
    for k in 1..=8 {
        let t = k as f32 / 8.0;
        h.event(egui::Event::PointerMoved(a + (b - a) * t));
        h.step();
        if k == 5
            && let Some(name) = mid
            && std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some()
        {
            save(h, name);
        }
    }
    press(h, b, false, Modifiers::NONE);
    h.run_steps(2);
}

/// A whole village with the Selection tool: its name grabbed and dragged
/// moves it, built again where it lands; a corner of its box grows it; the
/// handle over its box turns it, its frame shown turned while turning;
/// each one step to undo.
#[test]
fn a_whole_village_moves_grows_and_turns() {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, relief: 120.0, feature_size: 90.0, seed: 7, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    {
        // Its houses the pack's hand-built ones, sunk in the land by their
        // foundations (houses of cells stand on theirs where they are put).
        let app = h.state_mut();
        let mut st = (*app.doc.dimension().settlements).clone();
        st.villages.iter_mut().find(|v| v.id == vid).unwrap().settings.houses = Some("hand-built".into());
        crate::settlements_ui::commit(&mut app.doc, "Settings", st);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    h.state_mut().tools.select(Tool::Selection);
    for m in h.state_mut().maps.values_mut() {
        m.mode = crate::map_render::MapMode::TrueColour;
    }
    zoom(&mut h, 1.1, [250.0, 250.0]);
    h.run_steps(4);
    let outline = |h: &Harness<'_, MassifApp>| settlements(h).village(vid).unwrap().outline.clone();
    let centre = |h: &Harness<'_, MassifApp>| {
        let f = massif_core::settlements::bounds(&outline(h)).unwrap();
        f.centre()
    };
    let houses = |h: &Harness<'_, MassifApp>| settlements(h).buildings.iter().filter(|b| b.village == Some(vid)).count();
    let before = outline(&h);
    let n0 = houses(&h);
    save(&mut h, "village-move-0");
    // The user's case as 1.6.0 left it: the corner handle spread the
    // village's houses apart, its outline as it was; each was then kept
    // as moved by hand, and built again the village had no street between
    // them.
    let at_first = h.state().doc.history.undo_count();
    {
        let app = h.state_mut();
        let mut st = (*app.doc.dimension().settlements).clone();
        let ids: Vec<_> = st.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.id).collect();
        st.spread(&ids, 1.5);
        crate::settlements_ui::commit(&mut app.doc, "Spread", st);
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let kept = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid) && b.moved).count();
    eprintln!("1.6.0's spread: {kept} buildings kept as moved by hand");
    save(&mut h, "user-case-before");
    for _ in at_first..h.state().doc.history.undo_count() {
        h.state_mut().doc.undo();
    }
    h.run_steps(2);
    assert_eq!(outline(&h), before);
    // The name over the outline, grabbed and dragged 40 blocks east.
    let top = before.iter().map(|p| screen_of(&h, p[0] as f64, p[1] as f64)).min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap()).unwrap();
    let grab = top + egui::vec2(20.0, -13.0);
    let steps = h.state().doc.history.undo_count();
    let shift = screen_of(&h, 40.0, 0.0) - screen_of(&h, 0.0, 0.0);
    drag_screen(&mut h, grab, grab + shift, Some("village-move-dragging"));
    settle_jobs(&mut h, 120);
    let after = outline(&h);
    assert_eq!(after.iter().zip(&before).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect::<Vec<_>>(), vec![[40, 0]; before.len()], "moved 40 east");
    let n1 = houses(&h);
    eprintln!("moved: {n0} then {n1} buildings, {} steps", h.state().doc.history.undo_count() - steps);
    assert!(n1 * 10 >= n0 * 7, "built again where it landed: {n0} then {n1}");
    save(&mut h, "village-move-1");
    // A corner of the box dragged out: the village grows.
    let f = massif_core::settlements::bounds(&outline(&h)).unwrap();
    let corner = screen_of(&h, f.max[0] as f64 + 1.0, f.max[1] as f64 + 1.0) + egui::vec2(4.0, 4.0);
    let c = centre(&h);
    let out = (corner - screen_of(&h, c[0], c[1])) * 0.25;
    drag_screen(&mut h, corner, corner + out, Some("village-grow-dragging"));
    settle_jobs(&mut h, 120);
    let g = massif_core::settlements::bounds(&outline(&h)).unwrap();
    eprintln!("grown: {:?} to {:?}", f, g);
    assert!(g.max[0] - g.min[0] > f.max[0] - f.min[0] + 20, "grown: {f:?} to {g:?}");
    save(&mut h, "village-grow-1");
    // The handle over the box: a quarter turn.
    let g = massif_core::settlements::bounds(&outline(&h)).unwrap();
    let r = egui::Rect::from_two_pos(screen_of(&h, g.min[0] as f64, g.min[1] as f64), screen_of(&h, g.max[0] as f64 + 1.0, g.max[1] as f64 + 1.0)).expand(4.0);
    let handle = r.center_top() - egui::vec2(0.0, 22.0);
    let c = screen_of(&h, (g.min[0] + g.max[0]) as f64 / 2.0, (g.min[1] + g.max[1]) as f64 / 2.0);
    let radius = handle.distance(c);
    let turned = c + egui::vec2(radius, 0.0);
    let marks_before = settlements(&h).village(vid).unwrap().marks.clone();
    drag_screen(&mut h, handle, turned, Some("village-turn-dragging"));
    settle_jobs(&mut h, 120);
    let marks_after = settlements(&h).village(vid).unwrap().marks.clone();
    assert_ne!(marks_before, marks_after, "its steps turned");
    save(&mut h, "village-turn-1");
    // Each one step to undo, the rebuild included.
    let total = h.state().doc.history.undo_count() - steps;
    eprintln!("{total} steps for move, grow and turn");
    assert_eq!(total, 3, "one step each, the rebuild with it");
    for _ in 0..total {
        h.state_mut().doc.undo();
    }
    h.run_steps(2);
    assert_eq!(outline(&h), before, "all undone");
    // One house moved: its foundation stays in the ground (1.6.0 set it
    // on the land, its foundation over it).
    let house = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid) && b.name.starts_with("House") && b.model.as_ref().is_some_and(|m| m.sunk > 0)).map(|b| (b.id, b.footprint())).next().expect("a house with a foundation");
    let (id, f) = house;
    let c = f.centre();
    let sunk = settlements(&h).building(id).unwrap().model.as_ref().unwrap().sunk;
    let steps = h.state().doc.history.undo_count();
    {
        let app = h.state_mut();
        let mut st = (*app.doc.dimension().settlements).clone();
        let b = st.building_mut(id).unwrap();
        b.origin[0] += 6;
        b.origin[1] = crate::settlements_ui::ground(&app.doc, c[0] as i32 + 6, c[1] as i32);
        crate::settlements_ui::commit(&mut app.doc, "Move", st);
    }
    h.run_steps(3);
    for _ in steps..h.state().doc.history.undo_count() {
        h.state_mut().doc.undo();
    }
    h.run_steps(3);
    zoom(&mut h, 3.0, [c[0], c[1]]);
    h.state_mut().tools.settle.selected.clear();
    click(&mut h, c[0], c[1]);
    drag(&mut h, (c[0], c[1]), (c[0] + 6.0, c[1]));
    let b = settlements(&h).building(id).unwrap().clone();
    let land = crate::settlements_ui::ground(&h.state().doc, b.footprint().centre()[0] as i32, b.footprint().centre()[1] as i32);
    eprintln!("moved house: origin y {}, land {land}, sunk {sunk}", b.origin[1]);
    assert_eq!(b.origin[1], land - sunk, "its foundation in the ground");
}

/// The buildings of village `vid` with doors, and those none of whose
/// doors a path joins to its streets: for each door, the cells either side
/// of it out of its building's footprint and up to 3 blocks on, a path
/// block within a block of them joined, path to path, to a street.
fn doors_off_the_streets(h: &Harness<'_, MassifApp>, vid: massif_core::settlements::Id) -> (usize, Vec<[i32; 2]>) {
    use std::collections::{HashSet, VecDeque};
    let doc = &h.state().doc;
    let v = doc.dimension().settlements.village(vid).cloned().unwrap();
    // A column with a path block in it (a lantern or a flower may stand
    // on it).
    let mut path = HashSet::new();
    let mut col = Vec::new();
    // The village's structure, and its buildings' (a building's box may
    // take in the path at its door).
    let models: Vec<massif_core::structures::Structure> = doc.dimension().settlements.buildings.iter().filter(|b| b.village == Some(vid)).filter_map(|b| b.model_structure(0, "")).collect();
    for st in doc.dimension().structures.iter().filter(|s| s.owner == Some(Item::Village(vid))).map(|s| &**s).chain(models.iter()) {
        for (c, _) in st.tops() {
            col.clear();
            st.column(c.0, c.1, &mut col);
            if col.iter().any(|(_, k)| { let b = &st.palette[*k as usize]; ["dirt_path", "gravel", "cobble", "stone_brick", "andesite", "coarse_dirt", "mud_brick", "packed_mud", "_slab", "_stairs"].iter().any(|p| b.contains(p)) }) {
                path.insert([c.0, c.1]);
            }
        }
    }
    let mut reached: HashSet<[i32; 2]> = HashSet::new();
    let mut queue: VecDeque<[i32; 2]> = v.streets.iter().copied().collect();
    reached.extend(v.streets.iter().copied());
    while let Some([x, z]) = queue.pop_front() {
        for d in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let n = [x + d[0], z + d[1]];
            if path.contains(&n) && reached.insert(n) {
                queue.push_back(n);
            }
        }
    }
    let mut doors = 0;
    let mut off = Vec::new();
    for b in doc.dimension().settlements.buildings.iter().filter(|b| b.village == Some(vid) && b.model.is_some()) {
        let f = b.footprint();
        let inside = |c: [i32; 2]| c[0] >= f.min[0] && c[0] <= f.max[0] && c[1] >= f.min[1] && c[1] <= f.max[1];
        let mut seen = HashSet::new();
        let Some(st) = b.model_structure(0, "") else { continue };
        let mut found = Vec::new();
        for x in f.min[0]..=f.max[0] {
            for z in f.min[1]..=f.max[1] {
                col.clear();
                st.column(x, z, &mut col);
                if col.iter().any(|(_, k)| { let s = &st.palette[*k as usize]; s.contains("_door") && !s.contains("trapdoor") }) {
                    found.push([x, 0, z]);
                }
            }
        }
        found.retain(|p| seen.insert([p[0], p[2]]));
        if found.is_empty() {
            continue;
        }
        doors += 1;
        // Out of its footprint (a porch, a recess), then up to 3 blocks on.
        let ok = found.iter().any(|p| [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| {
            let Some(k) = (1..=24).find(|k| !inside([p[0] + d[0] * k, p[2] + d[1] * k])) else { return false };
            (k..k + 3).map(|k| [p[0] + d[0] * k, p[2] + d[1] * k]).any(|c| (-1..=1).any(|dx| (-1..=1).any(|dz| reached.contains(&[c[0] + dx, c[1] + dz]))))
        }));
        if !ok {
            // The paths joined to its doors, how many and how far from a street.
            let mut comp: HashSet<[i32; 2]> = HashSet::new();
            let mut q: VecDeque<[i32; 2]> = found.iter().flat_map(|p| (-4..=4).flat_map(move |dx| (-4..=4).map(move |dz| [p[0] + dx, p[2] + dz]))).filter(|c| path.contains(c)).collect();
            comp.extend(q.iter().copied());
            while let Some([x, z]) = q.pop_front() {
                for d in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                    let n = [x + d[0], z + d[1]];
                    if path.contains(&n) && comp.insert(n) {
                        q.push_back(n);
                    }
                }
            }
            let near = comp.iter().flat_map(|c| v.streets.iter().map(move |s| (s[0] - c[0]).abs().max((s[1] - c[1]).abs()))).min();
            eprintln!("  {} at {:?}: doors {:?}; {} path cells joined, {near:?} from a street line", b.name, f, found.iter().map(|p| [p[0], p[2]]).collect::<Vec<_>>(), comp.len());
            off.push([found[0][0], found[0][2]]);
        }
    }
    (doors, off)
}

/// A 16:9 view of village `vid` from above and aside, named `name`, then
/// the map back: how its streets, houses and gardens sit together.
fn aerial(h: &mut Harness<'_, MassifApp>, vid: massif_core::settlements::Id, name: &str) {
    {
        let doc = &h.state().doc;
        let gates: usize = doc.dimension().structures.iter().filter(|s| s.owner == Some(Item::Village(vid))).map(|s| s.palette.iter().enumerate().filter(|(_, p)| p.contains("spruce_fence_gate")).map(|(k, _)| s.sections.iter().map(|sec| sec.blocks.iter().filter(|b| b.1 as usize == k).count()).sum::<usize>()).sum::<usize>()).sum();
        let s = &doc.dimension().settlements;
        let streets = &s.village(vid).unwrap().streets;
        let houses: Vec<_> = s.buildings.iter().filter(|b| b.village == Some(vid) && b.name.starts_with("House")).collect();
        // On the street line: its walls a block at most from a street 3
        // wide (3 from its middle line).
        let lined = houses.iter().filter(|b| b.model_structure(0, "").is_some_and(|st| st.tops().keys().any(|c| streets.iter().any(|p| (p[0] - c.0).abs().max((p[1] - c.1).abs()) <= 3)))).count();
        eprintln!("{name}: {gates} gardens for {} houses ({}%), {lined} on the street line ({}%)", houses.len(), gates * 100 / houses.len().max(1), lined * 100 / houses.len().max(1));
    }
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() {
        return;
    }
    let c = settlements(h).bounds_of(Item::Village(vid)).map(|f| f.centre()).unwrap();
    // Round its square, where the houses are.
    let c = settlements(h).village(vid).unwrap().marks.iter().find_map(|m| match &m.shape { massif_core::settlements::Shape::Point(p) => Some([p[0] as f64, p[1] as f64]), _ => None }).unwrap_or(c);
    {
        let app = h.state_mut();
        app.tools.settle.selected.clear();
        app.doc.world.meta.fly.entry("3d".into()).or_default().through = true;
        let mid = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(mid, crate::layout::EditorKind::View3d);
        app.layout.current_mut().maximized = Some(mid);
        let doc = &app.doc;
        for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
            v.mode = crate::map_render::MapMode::TrueColour;
            v.invalidate_all();
            v.go_to(doc, c[0], c[1], false);
            v.camera.distance = 95.0;
            v.camera.pitch = 0.62;
            v.camera.yaw = 0.8;
            v.through_blocks = true;
        }
    }
    for _ in 0..240 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(h, name);
    let app = h.state_mut();
    let mid = *app.maps.keys().next().expect("a map area");
    app.layout.current_mut().maximized = None;
    app.layout.current_mut().root.set_editor(mid, crate::layout::EditorKind::Map);
    h.run_steps(3);
}

/// The steps in the land round village `vid`, out of its buildings: the
/// columns whose ground is 2 blocks or more off a neighbour's, within its
/// bounds and 12 blocks round. Those between two levelled columns are
/// counted (terraces between plots); those at the edge of the land
/// levelled, where `natural` still holds, listed, the worst first
/// (`(drop, [x, z])`).
fn land_steps(h: &Harness<'_, MassifApp>, vid: massif_core::settlements::Id, natural: &std::collections::HashMap<[i32; 2], i32>) -> (usize, Vec<(i32, [i32; 2])>) {
    let doc = &h.state().doc;
    let s = &doc.dimension().settlements;
    let f = s.bounds_of(Item::Village(vid)).unwrap().grown(12);
    let under: Vec<massif_core::settlements::Footprint> = s.buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.footprint().grown(1)).collect();
    let free = |x: i32, z: i32| !under.iter().any(|u| x >= u.min[0] && x <= u.max[0] && z >= u.min[1] && z <= u.max[1]);
    let g = |x: i32, z: i32| crate::settlements_ui::ground(doc, x, z);
    let mut out = Vec::new();
    let mut inner = 0;
    for x in f.min[0]..f.max[0] {
        for z in f.min[1]..f.max[1] {
            if !free(x, z) {
                continue;
            }
            let here = g(x, z);
            for (a, b) in [(x + 1, z), (x, z + 1)] {
                let d = (g(a, b) - here).abs();
                if !free(a, b) || d < 2 {
                    continue;
                }
                // At the edge of the land levelled: one side as it was.
                let kept = |x: i32, z: i32, h: i32| natural.get(&[x, z]) == Some(&h);
                if kept(x, z, here) || kept(a, b, g(a, b)) {
                    out.push((d, [x, z]));
                } else {
                    inner += 1;
                }
            }
        }
    }
    out.sort_by(|a, b| b.cmp(a));
    (inner, out)
}

/// The user's case: the Alpine range sample, a Medieval village with no
/// main road, its frame grown from a corner, then built again. Every door
/// reaches a street.
#[test]
fn an_alpine_village_grown_and_built_again_reaches_every_door() {
    builtin_packs_dir();
    let world = {
        let mut s = harness_with(ThemeChoice::Dark, 1.0);
        s.run_steps(3);
        s.state_mut().has_map = false;
        s.state_mut().open_home(crate::home::Page::NewMap);
        s.run_steps(3);
        let started = std::time::Instant::now();
        s.get_by_label("Alpine range").click();
        s.run_steps(2);
        while s.state().sample.is_some() || !s.state().jobs.is_empty() {
            assert!(started.elapsed().as_secs() < 180, "the sample was not made");
            s.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        s.state().doc.world.clone()
    };
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    // Where the user put theirs.
    let at = [150.0, -100.0];
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    h.run_steps(4);
    let natural: std::collections::HashMap<[i32; 2], i32> = {
        let doc = &h.state().doc;
        (-180..180).flat_map(|i| (-180..180).map(move |j| [at[0] as i32 + i, at[1] as i32 + j])).map(|c| (c, crate::settlements_ui::ground(doc, c[0], c[1]))).collect()
    };
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, at);
    h.run_steps(3);
    click(&mut h, at[0], at[1]);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    assert!(settlements(&h).village(vid).unwrap().marks.iter().all(|m| !matches!(m.shape, massif_core::settlements::Shape::Line(_))), "no main road");
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    h.state_mut().tools.select(Tool::Selection);
    for m in h.state_mut().maps.values_mut() {
        m.mode = crate::map_render::MapMode::TrueColour;
    }
    zoom(&mut h, 1.1, at);
    h.run_steps(4);
    let (doors, off) = doors_off_the_streets(&h, vid);
    eprintln!("built: {doors} buildings with doors, {} off the streets: {off:?}", off.len());
    save(&mut h, "alpine-built");
    // The frame grown from its corner by half, as the user did.
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    h.run_steps(2);
    let f = massif_core::settlements::bounds(&settlements(&h).village(vid).unwrap().outline).unwrap();
    let corner = screen_of(&h, f.max[0] as f64 + 1.0, f.max[1] as f64 + 1.0) + egui::vec2(4.0, 4.0);
    let c = [(f.min[0] + f.max[0]) as f64 / 2.0, (f.min[1] + f.max[1]) as f64 / 2.0];
    let out = (corner - screen_of(&h, c[0], c[1])) * 0.5;
    drag_screen(&mut h, corner, corner + out, None);
    settle_jobs(&mut h, 120);
    let g = massif_core::settlements::bounds(&settlements(&h).village(vid).unwrap().outline).unwrap();
    assert!(g.max[0] - g.min[0] > f.max[0] - f.min[0] + 30, "grown: {f:?} to {g:?}");
    // Then Build it again.
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let n = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid) && b.model.is_some()).count();
    let streets = settlements(&h).village(vid).unwrap().streets.len();
    let (doors, off) = doors_off_the_streets(&h, vid);
    let (inner, steps) = land_steps(&h, vid, &natural);
    eprintln!("land steps of 2+ blocks: {inner} between plots, {} at the edge of the land levelled (worst {:?})", steps.len(), &steps[..steps.len().min(8)]);
    eprintln!("grown and built again: {n} buildings, {streets} street cells, {doors} buildings with doors, {} off the streets: {off:?}", off.len());
    zoom(&mut h, 0.9, at);
    h.run_steps(6);
    save(&mut h, "alpine-grown-built-again");
    aerial(&mut h, vid, "alpine-aerial");
    for (k, p) in off.iter().enumerate() {
        zoom(&mut h, 4.0, [p[0] as f64, p[1] as f64]);
        h.run_steps(6);
        save(&mut h, &format!("alpine-off-door-{k}"));
    }
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        // Three houses on the steepest land, from their side at the height
        // of a player: their foundations against the slope, as built, then
        // as 1.6.0 set a house it moved (on the land, its foundation over it).
        let mut houses: Vec<(i32, massif_core::settlements::Id, [i32; 2], u8)> = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid) && b.name.starts_with("House") && b.model.as_ref().is_some_and(|m| m.sunk > 0)).map(|b| {
            let f = b.footprint();
            let doc = &h.state().doc;
            let g = |x, z| crate::settlements_ui::ground(doc, x, z);
            let drop = [g(f.min[0] - 2, f.min[1] - 2), g(f.max[0] + 2, f.min[1] - 2), g(f.min[0] - 2, f.max[1] + 2), g(f.max[0] + 2, f.max[1] + 2)];
            (drop.iter().max().unwrap() - drop.iter().min().unwrap(), b.id, f.centre().map(|v| v as i32), ((f.max[0] - f.min[0]).max(f.max[1] - f.min[1]) / 2) as u8)
        }).collect();
        houses.sort_by_key(|h| std::cmp::Reverse(h.0));
        houses.truncate(3);
        eprintln!("houses on the steepest land: {:?}", houses.iter().map(|h| (h.0, h.2)).collect::<Vec<_>>());
        let side = |h: &mut Harness<'_, MassifApp>, name: &str| {
            {
                let app = h.state_mut();
                app.tools.settle.selected.clear();
                let mid = *app.maps.keys().next().expect("a map area");
                app.layout.current_mut().root.set_editor(mid, crate::layout::EditorKind::View3d);
                app.layout.current_mut().maximized = Some(mid);
            }
            for (k, (_, _, c, half)) in houses.iter().enumerate() {
                {
                    let app = h.state_mut();
                    app.doc.world.meta.fly.entry("3d".into()).or_default().through = true;
                    let doc = &app.doc;
                    // From down the slope, a little to the side.
                    let g = |x: i32, z: i32| crate::settlements_ui::ground(doc, x, z) as f32;
                    let down = [g(c[0] - 10, c[1]) - g(c[0] + 10, c[1]), g(c[0], c[1] - 10) - g(c[0], c[1] + 10)];
                    let yaw = down[0].atan2(down[1]) + 0.45;
                    // Aimed at the foot of its downhill wall.
                    let len = (down[0] * down[0] + down[1] * down[1]).sqrt().max(1e-3);
                    let r = *half as f32 + 1.0;
                    let foot = [c[0] as f32 + down[0] / len * r, c[1] as f32 + down[1] / len * r];
                    let y = g(foot[0] as i32, foot[1] as i32) as f64 + 2.0;
                    for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                        v.mode = crate::map_render::MapMode::TrueColour;
                        v.invalidate_all();
                        v.go_to(doc, c[0] as f64, c[1] as f64, false);
                        v.camera.target = [foot[0] as f64, y, foot[1] as f64];
                        v.camera.distance = 20.0;
                        v.camera.pitch = 0.16;
                        v.camera.yaw = yaw;
                        v.through_blocks = true;
                    }
                }
                for _ in 0..200 {
                    h.step();
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                save(h, &format!("{name}-{k}"));
            }
            let app = h.state_mut();
            let mid = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().maximized = None;
            app.layout.current_mut().root.set_editor(mid, crate::layout::EditorKind::Map);
        };
        side(&mut h, "foundations-after");
        let steps = h.state().doc.history.undo_count();
        {
            let app = h.state_mut();
            let mut st = (*app.doc.dimension().settlements).clone();
            for (_, id, _, _) in &houses {
                let b = st.building_mut(*id).unwrap();
                let sunk = b.model.as_ref().map_or(0, |m| m.sunk);
                b.origin[1] += sunk;
                b.moved = true;
            }
            crate::settlements_ui::commit(&mut app.doc, "Move", st);
        }
        h.run_steps(3);
        side(&mut h, "foundations-before");
        for _ in steps..h.state().doc.history.undo_count() {
            h.state_mut().doc.undo();
        }
    }
    // (196 on the Alpine range sample of three nodes, steeper than the
    // converted graph it replaced, where it laid over 200.)
    assert!(streets > 150, "{streets} street cells");
    assert!(off.is_empty(), "doors off the streets: {off:?}");
}

/// The Medieval pack's houses, editable by default: those of its grammar
/// laid as houses of cells (the Building Designer opens on them), the
/// same blocks as its models; built by hand or mixed when the village is
/// set so. With MASSIF_SNAPSHOT_DIR, a house built by hand beside a house
/// of cells of about its size, small, medium and large, 16:9.
#[test]
fn medieval_houses_are_cells_by_default() {
    builtin_packs_dir();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    // (Its renders in the game's textures.)
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() {
        h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    }
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Flat, seed: 3, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    let count = |h: &Harness<'_, MassifApp>| {
        let s = settlements(h);
        let houses: Vec<&massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid) && (b.params.contains_key("pack house") || b.model.is_some() && matches!(&b.source, massif_core::settlements::BuildingSource::Structure { asset } if asset == "house"))).collect();
        (houses.iter().filter(|b| b.model.is_none()).count(), houses.iter().filter(|b| b.model.is_some()).count())
    };
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let (cells, models) = count(&h);
    eprintln!("editable: {cells} houses of cells, {models} built by hand; {} buildings: {:?}", settlements(&h).buildings.len(), settlements(&h).buildings.iter().take(12).map(|b| (b.name.clone(), b.source.label().to_owned(), b.model.is_some())).collect::<Vec<_>>());
    assert!(cells >= 10 && models == 0, "editable by default: {cells} of cells, {models} built by hand");
    // Their blocks laid: each house of cells has a door and a roof.
    assert!(settlements(&h).buildings.iter().filter(|b| b.params.contains_key("pack house")).all(|b| { let w = b.world_blocks(); w.iter().any(|(_, s)| s.contains("_door")) && w.iter().any(|(_, s)| s.contains("_stairs")) }));
    let snap = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    // Small, medium and large: the houses of cells of fewest and most
    // cells and one of 4 in between, then the hand-built ones smallest,
    // middling and largest on the ground.
    let pick = |h: &Harness<'_, MassifApp>, cells: bool| -> Vec<massif_core::settlements::Id> {
        let s = settlements(h);
        let area = |b: &massif_core::settlements::Building| { let f = b.footprint(); (f.max[0] - f.min[0] + 1) * (f.max[1] - f.min[1] + 1) };
        let mut v: Vec<&massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid) && if cells { b.params.contains_key("pack house") } else { b.model.is_some() && matches!(&b.source, massif_core::settlements::BuildingSource::Structure { asset } if asset == "house") }).collect();
        if cells {
            v.sort_by_key(|b| (b.cells.len(), area(b)));
            let mid = v.iter().position(|b| b.cells.len() == 4 && b.cells.iter().all(|c| c.at[1] == 0)).unwrap_or(v.len() / 2);
            vec![v[0].id, v[mid].id, v[v.len() - 1].id]
        } else {
            v.sort_by_key(|b| area(b));
            vec![v[0].id, v[v.len() / 2].id, v[v.len() - 1].id]
        }
    };
    let alone = |h: &mut Harness<'_, MassifApp>, id: massif_core::settlements::Id| -> image::RgbaImage {
        let kept = h.state().doc.world.dims[0].structures.clone();
        {
            let app = h.state_mut();
            let b = app.doc.dimension().settlements.building(id).cloned().unwrap();
            let streets = app.doc.dimension().settlements.village(vid).unwrap().streets.clone();
            app.doc.world.dims[0].structures.retain(|s| s.owner == Some(Item::Building(id)));
            app.tools.settle.selected.clear();
            app.doc.world.meta.fly.entry("3d".into()).or_default().through = true;
            let mid = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().root.set_editor(mid, crate::layout::EditorKind::View3d);
            app.layout.current_mut().maximized = Some(mid);
            let f = b.footprint();
            let c = f.centre();
            // Its door's side: towards the nearest street.
            let near = streets.iter().min_by_key(|p| ((p[0] as f64 - c[0]).powi(2) + (p[1] as f64 - c[1]).powi(2)) as i64).copied().unwrap_or([c[0] as i32, c[1] as i32 + 10]);
            let (dx, dz) = (near[0] as f64 - c[0], near[1] as f64 - c[1]);
            let dir = if dx.abs() > dz.abs() { [dx.signum(), 0.0] } else { [0.0, dz.signum()] };
            let high = b.model.as_ref().map_or(16, |m| m.size[1]) as f64;
            let r = (((f.max[0] - f.min[0]) as f64).hypot((f.max[1] - f.min[1]) as f64) / 2.0).max(high / 2.0);
            let doc = &app.doc;
            for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                v.mode = crate::map_render::MapMode::TrueColour;
                v.invalidate_all();
                v.go_to(doc, c[0], c[1], false);
                v.camera.target = [c[0], b.origin[1] as f64 + high * 0.35, c[1]];
                v.camera.distance = (r * 3.0 + 6.0) as f32;
                v.camera.pitch = 0.32;
                // Three quarters before its front.
                v.camera.yaw = dir[0].atan2(dir[1]) as f32 + 0.62;
                v.through_blocks = true;
            }
        }
        for _ in 0..220 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let img = h.render().unwrap();
        let app = h.state_mut();
        app.doc.world.dims[0].structures = kept;
        app.view3d.invalidate_all();
        img
    };
    let ours: Vec<image::RgbaImage> = if snap { pick(&h, true).into_iter().map(|id| alone(&mut h, id)).collect() } else { Vec::new() };
    let mut theirs: Vec<image::RgbaImage> = Vec::new();
    for (mode, want_cells, want_models) in [("hand-built", false, true), ("mixed", true, true)] {
        {
            let app = h.state_mut();
            let mut st = (*app.doc.dimension().settlements).clone();
            st.villages.iter_mut().find(|v| v.id == vid).unwrap().settings.houses = Some(mode.into());
            crate::settlements_ui::commit(&mut app.doc, "Settings", st);
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        }
        h.run_steps(2);
        settle_jobs(&mut h, 120);
        let (cells, models) = count(&h);
        eprintln!("{mode}: {cells} houses of cells, {models} built by hand");
        assert_eq!((cells > 0, models > 0), (want_cells, want_models), "{mode}: {cells} of cells, {models} built by hand");
        if snap && mode == "hand-built" {
            theirs = pick(&h, false).into_iter().map(|id| alone(&mut h, id)).collect();
        }
    }
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("villages-ui")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    // The hand-built house on the left, the house of cells on the right:
    // the middle half of each, 16:9 as each was.
    for (k, (a, b)) in theirs.iter().zip(&ours).enumerate() {
        let (w, ht) = (a.width(), a.height());
        let mut out = image::RgbaImage::new(w, ht);
        for (i, img) in [a, b].iter().enumerate() {
            for y in 0..ht {
                for x in 0..w / 2 {
                    out.put_pixel(i as u32 * (w / 2) + x, y, *img.get_pixel(w / 4 + x, y));
                }
            }
        }
        out.save(dir.join(format!("houses-model-vs-cells-{}.png", ["small", "medium", "large"][k]))).unwrap();
    }
}

/// Ten Medieval villages as the user makes them (a click on the map, then
/// Build), on as many maps: other seeds, reliefs, sizes, wealths and
/// densities. Each one's houses are of cells (editable); with
/// MASSIF_SNAPSHOT_DIR, each seen from above, 16:9 (`iter-<k>`).
/// Houses of cells two storeys high as the Building tool lays them, rich
/// and poor, one deep and two deep: one beam between their storeys, no
/// post splitting their fronts, windows two wide. With
/// MASSIF_SNAPSHOT_DIR, seen close in the game's textures, 16:9
/// (`cell-houses-two-storeys`).
#[test]
fn cell_houses_of_two_storeys() {
    use massif_core::settlements::{Building, BuildingSource};
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    if shots {
        h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    }
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, seed: 3, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    let y = crate::settlements_ui::ground(&h.state().doc, 64, 64);
    let mut s = (*h.state().doc.dimension().settlements).clone();
    for (k, (across, deep, wealth, seed)) in [(2, 2, 3.0, 4u64), (2, 1, 1.5, 7), (3, 2, 2.0, 10)].into_iter().enumerate() {
        let mut b = Building::new(k as u32 + 1, [40 + 18 * k as i32, y, 60], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        b.cells = crate::settlements_ui::style_cells("House", across, deep, 2);
        b.seed = seed;
        b.params.insert("wealth".into(), wealth);
        s.buildings.push(b);
    }
    // A chapel and a tower behind them, for their render.
    for (k, (style, across, deep, floors, at)) in [("Chapel", 1, 3, 1, [46, 92]), ("Tower", 1, 1, 2, [64, 96])].into_iter().enumerate() {
        let mut b = Building::new(k as u32 + 4, [at[0], y, at[1]], BuildingSource::Architecture { pack: String::new(), style: style.into() });
        b.cells = crate::settlements_ui::style_cells(style, across, deep, floors);
        b.params.insert("wealth".into(), 2.0);
        s.buildings.push(b);
    }
    crate::settlements_ui::commit(&mut h.state_mut().doc, "Houses", s);
    h.run_steps(2);
    for b in &settlements(&h).buildings {
        let w: std::collections::HashMap<[i32; 3], String> = b.world_blocks().into_iter().collect();
        // No two rows of logs lying on top of each other in their walls.
        let lying = |st: &str| st.contains("_log[axis=x]") || st.contains("_log[axis=z]");
        let banded = w.iter().filter(|(p, st)| lying(st) && w.get(&[p[0], p[1] + 1, p[2]]).is_some_and(|u| lying(u))).count();
        assert_eq!(banded, 0, "house {}: two rows of logs on top of each other", b.id);
        assert!(w.values().any(|st| st.contains("_door[")) && !w.values().any(|st| st.contains("white_concrete") || st.contains("moss_block")), "house {}", b.id);
    }
    if shots {
        shot3d(&mut h, [66.0, y as f64 + 5.0, 62.0], 46.0, 0.28, 0.5 + std::f32::consts::PI, "cell-houses-two-storeys");
        shot3d(&mut h, [56.0, y as f64 + 6.0, 96.0], 34.0, 0.3, 0.5 + std::f32::consts::PI, "chapel-and-tower");
    }
}

/// A chapel and a tower laid with the Building tool are built by their own
/// grammar, not a house's: of stone, without chimney, shutters, flower
/// boxes or beds; the chapel's door on its gable end, benches and an
/// altar in its nave, a bell in the open top of its tower.
#[test]
fn a_chapel_and_a_tower_are_not_houses() {
    use massif_core::settlements::{Building, BuildingSource};
    for (style, across, deep, floors) in [("Chapel", 1, 3, 1), ("Tower", 1, 1, 2)] {
        let mut b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: String::new(), style: style.into() });
        b.cells = crate::settlements_ui::style_cells(style, across, deep, floors);
        let w: std::collections::HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
        let any = |word: &str| w.values().any(|st| st.contains(word));
        assert!(!any("bricks\"") && !any("minecraft:bricks") && !any("campfire") && !any("_trapdoor") && !any("_bed[") && !any("coarse_dirt") && !any("calcite") && !any("terracotta"), "{style}: a house's");
        assert!(!w.iter().any(|(p, st)| p[1] > 0 && st.contains("_log")), "{style}: timber walls");
        if style == "Chapel" {
            let f = b.footprint();
            let door = w.iter().find(|(_, st)| st.contains("_door[half=lower")).map(|(p, _)| *p).expect("a door");
            // On its narrow end, its front: the nave runs away from it.
            assert!(f.max[1] - f.min[1] > f.max[0] - f.min[0] && door[2] == 0, "{door:?} on {f:?}");
            assert!(any("minecraft:bell[") && any("spruce_stairs[facing=north") && any("candle"), "its bell, benches and altar");
        }
    }
}

/// A house whose type is changed to a chapel, longer than it, next to
/// another house: the change would run into it, and is refused.
#[test]
fn a_house_changed_into_a_chapel_does_not_run_into_its_neighbour() {
    use massif_core::settlements::{Building, BuildingSource, Settlements};
    let mut before = Settlements::default();
    let mut a = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
    a.cells = crate::settlements_ui::style_cells("House", 2, 2, 1);
    let f = a.footprint();
    let mut b = a.clone();
    b.id = 2;
    b.origin[2] = f.max[1] + 4;
    before.buildings = vec![a, b];
    assert_eq!(before.clash(1), None);
    let mut after = before.clone();
    let x = after.building_mut(1).unwrap();
    x.source = BuildingSource::Architecture { pack: String::new(), style: "Chapel".into() };
    x.cells = crate::settlements_ui::style_cells("Chapel", 2, 2, 1);
    assert_eq!(crate::settlements_ui::runs_into(&before, &after), Some((1, 2)));
    // Turned back, it fits again.
    assert_eq!(crate::settlements_ui::runs_into(&before, &before.clone()), None);
}

#[test]
fn ten_medieval_villages() {
    // (Their renders with MASSIF_SNAPSHOT_DIR only.)
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    builtin_packs_dir();
    // Landform, seed, relief, buildings, wealth, density.
    type Map = (Landform, u64, f32, Option<u32>, Option<f32>, Option<f32>);
    let maps: [Map; 10] = [
        (Landform::Plains, 1, 120.0, None, None, None),
        (Landform::Plains, 2, 120.0, Some(20), None, None),
        (Landform::Hills, 3, 150.0, None, None, None),
        (Landform::Hills, 4, 250.0, Some(48), None, Some(1.0)),
        (Landform::Mountains, 5, 300.0, None, None, None),
        (Landform::Flat, 6, 0.0, Some(60), None, None),
        (Landform::Plains, 7, 160.0, None, Some(1.0), None),
        (Landform::Hills, 8, 200.0, Some(15), Some(-1.0), None),
        (Landform::Plains, 9, 120.0, None, None, Some(0.3)),
        (Landform::Hills, 10, 180.0, Some(40), Some(0.4), Some(0.9)),
    ];
    // The game's own textures, from the Minecraft on this machine.
    let cat = if shots { massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new) } else { None };
    if shots && cat.is_none() {
        eprintln!("Minecraft is not installed here: flat colours");
    }
    for (k, (landform, seed, relief, buildings, wealth, density)) in maps.into_iter().enumerate() {
        let mut h = app(Tool::Structure);
        h.state_mut().blocks.catalogue = cat.clone();
        h.set_size(egui::vec2(1920.0, 1080.0));
        {
            let app = h.state_mut();
            let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform, relief, seed: seed as i64, ..GenParams::default() });
            app.doc = crate::doc::Document::new(world, None, 51);
        }
        h.run_steps(4);
        new_village_of(&mut h, "Medieval");
        zoom(&mut h, 1.6, [230.0, 250.0]);
        h.run_steps(3);
        click(&mut h, 230.0, 250.0);
        h.run_steps(3);
        let vid = settlements(&h).villages[0].id;
        {
            let app = h.state_mut();
            let mut st = (*app.doc.dimension().settlements).clone();
            let v = st.villages.iter_mut().find(|v| v.id == vid).unwrap();
            v.settings.buildings = buildings;
            v.settings.wealth = wealth;
            v.settings.density = density;
            crate::settlements_ui::commit(&mut app.doc, "Settings", st);
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        }
        h.run_steps(2);
        settle_jobs(&mut h, 120);
        let s = settlements(&h);
        let cells = s.buildings.iter().filter(|b| b.village == Some(vid) && b.params.contains_key("pack house")).count();
        let models = s.buildings.iter().filter(|b| b.village == Some(vid) && b.model.is_some() && matches!(&b.source, massif_core::settlements::BuildingSource::Structure { asset } if asset == "house")).count();
        eprintln!("iter-{k} ({landform:?}, seed {seed}): {} buildings, {cells} houses of cells, {models} built by hand", s.buildings.len());
        assert!(cells > 0 && models == 0, "iter-{k}: editable houses, {cells} of cells, {models} built by hand");
        // No building in another: the columns of their blocks (a model's,
        // a house of cells' with its roof's eaves) apart.
        let own: Vec<&massif_core::settlements::Building> = s.buildings.iter().filter(|b| b.village == Some(vid)).collect();
        // Every building but its houses stands as its own kind's model,
        // named for it: a chapel as the pack's chapel, not as a house.
        for b in own.iter().filter(|b| !b.params.contains_key("pack house")) {
            let kind = b.source.label().to_owned();
            assert!(b.model.is_some() && kind != "house", "iter-{k}: {} ({kind}) is not its kind's own model", b.name);
            assert!(b.name.to_lowercase().replace(' ', "_").starts_with(&kind), "iter-{k}: {} built as a {kind}", b.name);
        }
        let columns: Vec<std::collections::HashSet<(i32, i32)>> = own
            .iter()
            .map(|b| match &b.model {
                Some(m) => m.blocks.iter().map(|q| { let [x, z] = b.to_world(q[0] as i32, q[2] as i32); (x, z) }).collect(),
                None => b.world_blocks().into_iter().map(|(p, _)| (p[0], p[2])).collect(),
            })
            .collect();
        let name = |b: &massif_core::settlements::Building| if b.name.is_empty() { b.source.label().to_owned() } else { b.name.clone() };
        let mut clashes = Vec::new();
        for i in 0..own.len() {
            for j in i + 1..own.len() {
                let n = columns[i].intersection(&columns[j]).count();
                if n > 0 {
                    clashes.push(format!("{} at {:?} and {} at {:?}: {n} columns", name(own[i]), own[i].origin, name(own[j]), own[j].origin));
                }
            }
        }
        assert!(clashes.is_empty(), "iter-{k}: buildings in one another: {clashes:#?}");
        if !shots {
            continue;
        }
        if k == 0 {
            // A house selected: the Building panel with the Designer and Reroll.
            let house = s.buildings.iter().find(|b| b.village == Some(vid) && b.params.contains_key("pack house")).unwrap();
            let c = house.footprint().centre();
            h.state_mut().tools.select(Tool::Selection);
            h.state_mut().tools.settle.selected = vec![Item::Building(house.id)];
            zoom(&mut h, 6.0, c);
            h.run_steps(4);
            let _ = h.get_by_label_contains("Building Designer");
            let _ = h.get_by_label_contains("Another draw");
            save(&mut h, "close-panel");
        }
        if [0, 2, 5, 8].contains(&k) {
            // The map from above: its streets and the rows along them.
            h.state_mut().tools.settle.selected.clear();
            let c = settlements(&h).village(vid).map(|v| v.outline.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] as f64, a[1] + p[1] as f64])).map(|[x, z]| { let n = settlements(&h).village(vid).unwrap().outline.len().max(1) as f64; [x / n, z / n] }).unwrap();
            let y = settlements(&h).buildings.iter().find(|b| b.village == Some(vid)).map_or(64, |b| b.origin[1]) as f64;
            shot3d(&mut h, [c[0], y, c[1]], 150.0, 1.2, 0.3, &format!("close-map-{k}"));
            // The church and the town hall, their doors and the path.
            let s = settlements(&h);
            let find = |n: &str| s.buildings.iter().find(|b| b.village == Some(vid) && b.name.starts_with(n)).map(|b| b.footprint().centre());
            if k == 0
                && let (Some(a), Some(b)) = (find("Church"), find("Town hall"))
            {
                let y = settlements(&h).buildings.iter().find(|b| b.village == Some(vid)).map_or(64, |b| b.origin[1]) as f64;
                shot3d(&mut h, [(a[0] + b[0]) / 2.0, y, (a[1] + b[1]) / 2.0], 70.0, 1.15, 0.3, "close-centre-0");
            }
        }
        aerial(&mut h, vid, &format!("iter-{k}"));
        if [0, 2, 5, 8].contains(&k) {
            // Down the main street: where gravel lies thickest, looking along it.
            let (gravel, lights) = {
                let doc = &h.state().doc;
                let mut g: Vec<[i32; 3]> = Vec::new();
                let mut l: Vec<[i32; 3]> = Vec::new();
                for st in doc.dimension().structures.iter().filter(|s| s.owner == Some(Item::Village(vid))) {
                    for sec in &st.sections {
                        for &(at, b) in &sec.blocks {
                            let name = &st.palette[b as usize];
                            let p = [sec.pos[0] * 16 + (at & 15) as i32, sec.pos[1] * 16 + (at >> 8) as i32, sec.pos[2] * 16 + ((at >> 4) & 15) as i32];
                            if name.starts_with("minecraft:gravel") {
                                g.push(p);
                            } else if name.contains("lantern") {
                                l.push(p);
                            }
                        }
                    }
                }
                (g, l)
            };
            let near = |p: &[i32; 3], r: i32| gravel.iter().filter(|q| (q[0] - p[0]).abs() <= r && (q[2] - p[2]).abs() <= r).count();
            // A lantern on the street with the most gravel round it, else the thickest gravel.
            let at = lights.iter().max_by_key(|p| near(p, 6)).filter(|p| near(p, 6) > 20).copied().or_else(|| gravel.iter().max_by_key(|p| near(p, 5)).copied());
            if let Some(at) = at {
                let around: Vec<&[i32; 3]> = gravel.iter().filter(|q| (q[0] - at[0]).abs() <= 10 && (q[2] - at[2]).abs() <= 10).collect();
                let spread = |i: usize| { let (lo, hi) = around.iter().fold((i32::MAX, i32::MIN), |(lo, hi), q| (lo.min(q[i]), hi.max(q[i]))); hi - lo };
                let yaw = if spread(0) > spread(2) { std::f32::consts::FRAC_PI_2 } else { 0.0 };
                shot3d(&mut h, [at[0] as f64, at[1] as f64 + 1.0, at[2] as f64], 24.0, 0.62, yaw + 0.2, &format!("close-street-{k}"));
            }
        }
        {
            // The church and the town hall where they stand side by side,
            // the path between them.
            let s = settlements(&h);
            let find = |n: &str| s.buildings.iter().find(|b| b.village == Some(vid) && b.name.starts_with(n)).map(|b| (b.footprint(), b.origin[1]));
            let pair = (find("Church"), find("Town hall"));
            let gap = |a: &massif_core::settlements::Footprint, b: &massif_core::settlements::Footprint| (a.min[0] - b.max[0]).max(b.min[0] - a.max[0]).max(a.min[1] - b.max[1]).max(b.min[1] - a.max[1]);
            if let (Some((a, _)), Some((b, _))) = &pair {
                eprintln!("iter-{k}: church and town hall {} blocks apart", gap(a, b));
            }
            if let (Some((a, y)), Some((b, _))) = pair
                && gap(&a, &b) <= 14
            {
                let (ca, cb) = (a.centre(), b.centre());
                let mid = [(ca[0] + cb[0]) / 2.0, y as f64 + 3.0, (ca[1] + cb[1]) / 2.0];
                let d = (cb[0] - ca[0]).hypot(cb[1] - ca[1]);
                let yaw = ((cb[0] - ca[0]).atan2(cb[1] - ca[1]) + std::f64::consts::FRAC_PI_2) as f32;
                shot3d(&mut h, mid, (d * 0.9 + 24.0) as f32, 0.95, yaw, &format!("close-church-town-hall-{k}"));
            }
        }
    }
}

/// The 3D view, alone in the window, on `target` from `distance` blocks,
/// saved as `name`.
pub(super) fn shot3d(h: &mut Harness<'_, MassifApp>, target: [f64; 3], distance: f32, pitch: f32, yaw: f32, name: &str) {
    {
        let app = h.state_mut();
        app.tools.settle.selected.clear();
        let mid = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(mid, crate::layout::EditorKind::View3d);
        app.layout.current_mut().maximized = Some(mid);
        let doc = &app.doc;
        for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
            v.mode = crate::map_render::MapMode::TrueColour;
            v.invalidate_all();
            v.go_to(doc, target[0], target[2], false);
            v.camera.target = target;
            v.camera.distance = distance;
            v.camera.pitch = pitch;
            v.camera.yaw = yaw;
        }
    }
    for _ in 0..220 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(h, name);
}

/// A Medieval village built on the Alpine range sample over a forest
/// painted under it, as the user did: the forest opens round the village
/// (no tree among its houses, its gardens and its fields, fewer at their
/// edge), the church and the town hall reach the square. With
/// MASSIF_SNAPSHOT_DIR, textured views: `forest-*`.
#[test]
fn an_alpine_village_in_a_forest() {
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() {
        return;
    }
    builtin_packs_dir();
    let world = {
        let mut s = harness_with(ThemeChoice::Dark, 1.0);
        s.run_steps(3);
        s.state_mut().has_map = false;
        s.state_mut().open_home(crate::home::Page::NewMap);
        s.run_steps(3);
        let started = std::time::Instant::now();
        s.get_by_label("Alpine range").click();
        s.run_steps(2);
        while s.state().sample.is_some() || !s.state().jobs.is_empty() {
            assert!(started.elapsed().as_secs() < 180, "the sample was not made");
            s.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        s.state().doc.world.clone()
    };
    let mut h = app(Tool::Structure);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    let at = [150.0f32, -100.0];
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(world, None, 51);
        let w = &mut app.doc.world;
        let palette = vec!["minecraft:air".to_owned(), "minecraft:spruce_log[axis=y]".to_owned(), "minecraft:spruce_leaves[distance=1,persistent=true,waterlogged=false]".to_owned()];
        let mut blocks = vec![0u16; 5 * 9 * 5];
        for y in 0..9 {
            for z in 0..5 {
                for x in 0..5 {
                    let r = (x as i32 - 2).abs() + (z as i32 - 2).abs();
                    blocks[x + z * 5 + y * 25] = if x == 2 && z == 2 && y < 6 { 1 } else if y >= 2 && r <= (8 - y as i32) / 2 { 2 } else { 0 };
                }
            }
        }
        let k = w.registry.objects.len() as u32;
        w.registry.objects.push(massif_core::objects::ObjectDef::new("Spruce", [5, 9, 5], palette, blocks));
        let mut def = massif_core::objects::ObjectLayerDef::new("Forest", &[k], &w.registry);
        def.spacing = 3;
        def.density = 1.0;
        def.soil_only = false;
        let layer = w.registry.add_object_layer(def);
        let dim = app.doc.dim;
        app.doc.history.begin("forest", dim);
        {
            let brush = massif_core::Brush { radius: 200.0, ..massif_core::Brush::default() };
            let mut e = app.doc.history.edit(&mut app.doc.world, 0);
            massif_core::ops::paint_objects(&mut e, &brush, at[0], at[1], layer, 1);
        }
        app.doc.commit();
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [at[0] as f64, at[1] as f64]);
    h.run_steps(3);
    click(&mut h, at[0] as f64, at[1] as f64);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let s = settlements(&h);
    let v = s.village(vid).unwrap();
    let n = v.outline.len().max(1) as f64;
    let c = v.outline.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] as f64 / n, a[1] + p[1] as f64 / n]);
    let lo = v.outline.iter().fold([i32::MAX; 2], |a, p| [a[0].min(p[0]), a[1].min(p[1])]);
    let y = s.buildings.iter().find(|b| b.village == Some(vid)).map_or(64, |b| b.origin[1]) as f64;
    let find = |n: &str| s.buildings.iter().find(|b| b.village == Some(vid) && b.name.starts_with(n)).map(|b| b.footprint().centre());
    let (church, hall) = (find("Church"), find("Town hall"));
    eprintln!("forest village: {} buildings", s.buildings.len());
    shot3d(&mut h, [c[0], y, c[1]], 190.0, 0.85, 0.4, "forest-aerial");
    shot3d(&mut h, [lo[0] as f64 + 10.0, y, c[1]], 60.0, 0.55, -std::f32::consts::FRAC_PI_2 + 0.4, "forest-edge");
    // Each one's door, and what lies out of it: the top block of every
    // structure, for 10 blocks.
    let door_of = |name: &str| -> Option<([i32; 3], [i32; 2])> {
        let doc = &h.state().doc;
        let s = &doc.dimension().settlements;
        let b = s.buildings.iter().find(|b| b.village == Some(vid) && b.name.starts_with(name))?;
        let st = doc.dimension().structures.iter().find(|st| st.owner == Some(Item::Building(b.id)))?;
        let mut doors: Vec<[i32; 3]> = Vec::new();
        for sec in &st.sections {
            for &(at, bl) in &sec.blocks {
                if st.palette[bl as usize].contains("_door") {
                    doors.push([sec.pos[0] * 16 + (at & 15) as i32, sec.pos[1] * 16 + (at >> 8) as i32, sec.pos[2] * 16 + ((at >> 4) & 15) as i32]);
                }
            }
        }
        let f = b.footprint();
        // The door on the box's edge, lowest first.
        doors.sort_by_key(|d| (d[1], -((d[0] - f.min[0]).min(f.max[0] - d[0]).min(d[2] - f.min[1]).min(f.max[1] - d[2])).abs()));
        let d = *doors.iter().min_by_key(|d| ((d[0] - f.min[0]).min(f.max[0] - d[0]).min(d[2] - f.min[1]).min(f.max[1] - d[2]), d[1]))?;
        let dir = [(d[0] == f.max[0]) as i32 - (d[0] == f.min[0]) as i32, (d[2] == f.max[1]) as i32 - (d[2] == f.min[1]) as i32];
        let dir = if dir == [0, 0] { let c = f.centre(); if (d[0] as f64 - c[0]).abs() > (d[2] as f64 - c[1]).abs() { [(d[0] as f64 - c[0]).signum() as i32, 0] } else { [0, (d[2] as f64 - c[1]).signum() as i32] } } else { dir };
        Some((d, dir))
    };
    let doors: Vec<([i32; 3], [i32; 2])> = ["Church", "Town hall"].iter().filter_map(|n| door_of(n)).collect();
    {
        let doc = &h.state().doc;
        for (k, (d, dir)) in doors.iter().enumerate() {
            let line: Vec<String> = (1..=10).map(|i| {
                let (x, z) = (d[0] + dir[0] * i, d[2] + dir[1] * i);
                let mut best: Option<(i32, String)> = None;
                for st in doc.dimension().structures.iter() {
                    for sec in st.sections.iter().filter(|sec| sec.pos[0] == x >> 4 && sec.pos[2] == z >> 4) {
                        for &(at, bl) in &sec.blocks {
                            let (bx, by, bz) = (sec.pos[0] * 16 + (at & 15) as i32, sec.pos[1] * 16 + (at >> 8) as i32, sec.pos[2] * 16 + ((at >> 4) & 15) as i32);
                            let name = st.palette[bl as usize].split('[').next().unwrap().replace("minecraft:", "");
                            if bx == x && bz == z && by < d[1] + 1 && name != "air" && best.as_ref().is_none_or(|b| by > b.0) {
                                best = Some((by, name));
                            }
                        }
                    }
                }
                best.map_or("-".into(), |b| b.1)
            }).collect();
            eprintln!("{} door {:?} facing {:?}: {}", ["church", "town hall"][k], d, dir, line.join(" "));
        }
    }
    if let (Some(a), Some(b)) = (church, hall) {
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let yaw = (dx.atan2(dz) + std::f64::consts::FRAC_PI_2) as f32;
        shot3d(&mut h, [(a[0] + b[0]) / 2.0, y, (a[1] + b[1]) / 2.0], (dx.hypot(dz) * 1.2 + 20.0) as f32, 1.05, yaw, "forest-civic-above");
    }
    if let [(a, _), (b, _)] = doors.as_slice() {
        let (dx, dz) = ((b[0] - a[0]) as f64, (b[2] - a[2]) as f64);
        let yaw = (dx.atan2(dz) + std::f64::consts::FRAC_PI_2) as f32;
        shot3d(&mut h, [(a[0] + b[0]) as f64 / 2.0, a[1] as f64, (a[2] + b[2]) as f64 / 2.0], (dx.hypot(dz) * 1.1 + 18.0) as f32, 0.95, yaw, "forest-church-town-hall");
    }
    // Down the main road, by its lanterns; and a lane, where earth lies thickest.
    let (gravel, lights, dirt) = {
        let doc = &h.state().doc;
        let (mut g, mut l, mut d) = (Vec::new(), Vec::new(), Vec::new());
        for st in doc.dimension().structures.iter().filter(|s| s.owner == Some(Item::Village(vid))) {
            for sec in &st.sections {
                for &(at, b) in &sec.blocks {
                    let name = &st.palette[b as usize];
                    let p = [sec.pos[0] * 16 + (at & 15) as i32, sec.pos[1] * 16 + (at >> 8) as i32, sec.pos[2] * 16 + ((at >> 4) & 15) as i32];
                    if name.starts_with("minecraft:gravel") {
                        g.push(p);
                    } else if name.starts_with("minecraft:dirt_path") || name.starts_with("minecraft:coarse_dirt") {
                        d.push(p);
                    } else if name.contains("lantern") {
                        l.push(p);
                    }
                }
            }
        }
        (g, l, d)
    };
    let count = |v: &Vec<[i32; 3]>, p: &[i32; 3], r: i32| v.iter().filter(|q| (q[0] - p[0]).abs() <= r && (q[2] - p[2]).abs() <= r).count() as i64;
    if let Some(at) = lights.iter().max_by_key(|p| count(&gravel, p, 6)).copied() {
        shot3d(&mut h, [at[0] as f64, at[1] as f64 + 1.0, at[2] as f64], 24.0, 0.6, 0.2, "forest-main-road");
    }
    if let Some(at) = dirt.iter().max_by_key(|p| count(&dirt, p, 5) - 3 * count(&gravel, p, 5)).copied() {
        shot3d(&mut h, [at[0] as f64, at[1] as f64 + 1.0, at[2] as f64], 20.0, 0.6, 0.5, "forest-lane");
    }
}

/// The Building Designer as the user opens it on a house of a fresh
/// Medieval village (the Building panel's button): a click on a roof adds
/// a storey, a room like the one under it; Select, a click on that room
/// and its Roof's Front gable turn its ridge; Apply puts the house on the
/// map. With MASSIF_SNAPSHOT_DIR, the window at each step (`designer-*`),
/// in the game's textures if Minecraft is installed.
#[test]
fn building_designer_on_a_village_house() {
    use massif_core::settlements::CellKind;
    builtin_packs_dir();
    let cat = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    let mut h = app(Tool::Structure);
    h.state_mut().blocks.catalogue = cat;
    h.set_size(egui::vec2(1600.0, 900.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Plains, relief: 120.0, seed: 1, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
    }
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    }
    h.run_steps(2);
    settle_jobs(&mut h, 120);
    let house = settlements(&h).buildings.iter().find(|b| b.village == Some(vid) && b.params.contains_key("pack house")).expect("a house of cells").clone();
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected = vec![Item::Building(house.id)];
    zoom(&mut h, 6.0, house.footprint().centre());
    h.run_steps(4);
    // (Tool Settings scrolled down to the button, as the user would.)
    h.get_by_label_contains("Building Designer").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Building Designer").click();
    h.run_steps(6);
    assert!(h.state_mut().designer_for_tests().is_some(), "the Designer is open");
    save(&mut h, "designer-open");
    // Where cell `at`'s roof shows; a click there.
    let roof = |h: &mut Harness<'_, MassifApp>, at: [i32; 3]| {
        let d = h.state_mut().designer_for_tests().unwrap();
        d.screen_of(d.roof_of(at)).expect("the roof on screen")
    };
    let click_at = |h: &mut Harness<'_, MassifApp>, p: Pos2| {
        h.event(egui::Event::PointerMoved(p));
        h.step();
        super::tests::click_on(h, p, PointerButton::Primary);
        h.run_steps(4);
    };
    let top = house.cells.iter().filter(|c| c.kind == CellKind::Room && !house.cells.iter().any(|o| o.at == [c.at[0], c.at[1] + 1, c.at[2]])).map(|c| c.at).max_by_key(|a| (a[1], a[0] + a[2])).unwrap();
    let p = roof(&mut h, top);
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(2);
    save(&mut h, "designer-hover");
    click_at(&mut h, p);
    let d = h.state_mut().designer_for_tests().unwrap();
    assert_eq!(d.building.cells.len(), house.cells.len() + 1, "a click on a roof adds a storey");
    let new = *d.building.cells.iter().find(|c| !house.cells.iter().any(|o| o.at == c.at)).unwrap();
    assert_eq!(new.kind, CellKind::Room);
    assert!(new.at[1] > 0 && d.building.cells.iter().any(|c| c.at == [new.at[0], new.at[1] - 1, new.at[2]] && c.kind == CellKind::Room), "over a room: {new:?}");
    save(&mut h, "designer-storey");
    // The view stayed where it was: the whole house again, then the new
    // room picked by its roof.
    h.key_press(egui::Key::F);
    h.run_steps(120);
    h.state_mut().designer_for_tests().unwrap().tool = crate::settlements_ui::DesignTool::Select;
    h.run_steps(2);
    let p = roof(&mut h, new.at);
    click_at(&mut h, p);
    assert_eq!(h.state_mut().designer_for_tests().unwrap().selected, Some(new.at), "the room picked");
    // Its ridge from the front to the back (Auto: along the front).
    let before = h.state_mut().designer_for_tests().unwrap().building.blocks();
    h.get_by_label("Front gable").click();
    h.run_steps(4);
    let key = massif_core::house::rule_key(new.at, "roof");
    let d = h.state_mut().designer_for_tests().unwrap();
    assert_eq!(d.building.params.get(&key), Some(&2.0));
    assert_ne!(d.building.blocks(), before, "another roof");
    save(&mut h, "designer-roof");
    h.get_by_label("Apply to the building").click();
    h.run_steps(4);
    assert!(h.state_mut().designer_for_tests().is_none(), "closed");
    let applied = settlements(&h).building(house.id).unwrap().clone();
    assert_eq!(applied.cells.len(), house.cells.len() + 1);
    assert_eq!(applied.params.get(&key), Some(&2.0));
    assert!(!applied.params.contains_key("pack house"), "the user's now");
}

/// The Building Designer under a hand: every gesture on the view with the
/// pointer's own events, then parts over the void in each situation. With
/// MASSIF_SNAPSHOT_DIR, a picture of each (`designer-*`), in the game's
/// textures if Minecraft is installed.
#[test]
fn building_designer_turns_moves_and_builds_over_the_void() {
    use crate::settlements_ui::{DesignTool, Designer};
    use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
    use massif_core::supports::{self, Support};
    let mut h = app(Tool::Structure);
    h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    h.set_size(egui::vec2(1600.0, 900.0));
    let house = |cells: &[[i32; 3]]| {
        let mut b = Building::new(9, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        b.cells = cells.iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
        b
    };
    let open = |h: &mut Harness<'_, MassifApp>, b: Building| {
        h.event(egui::Event::PointerMoved(pos2(4.0, 4.0)));
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(Designer::new(b))));
        h.run_steps(5);
    };
    fn d<'a>(h: &'a mut Harness<'_, MassifApp>) -> &'a mut Designer {
        h.state_mut().designer_for_tests().expect("open")
    }
    let to = |h: &mut Harness<'_, MassifApp>, p: Pos2| {
        h.event(egui::Event::PointerMoved(p));
        h.step();
    };
    let press = |h: &mut Harness<'_, MassifApp>, p: Pos2, button: PointerButton, pressed: bool| {
        h.event(egui::Event::PointerButton { pos: p, button, pressed, modifiers: Default::default() });
        h.step();
    };
    let drag = |h: &mut Harness<'_, MassifApp>, from: Pos2, by: egui::Vec2, button: PointerButton| {
        to(h, from);
        press(h, from, button, true);
        for k in 1..=10 {
            to(h, from + by * (k as f32 / 10.0));
        }
        press(h, from + by, button, false);
    };
    // The middle of the side `out` of the part at `at`, on the screen.
    let side = |h: &mut Harness<'_, MassifApp>, at: [i32; 3], out: [i32; 3]| {
        let (lo, hi) = d(h).box_of(at);
        let p = [0, 1, 2].map(|k| [lo[k], (lo[k] + hi[k]) / 2.0, hi[k]][(out[k] + 1) as usize]);
        d(h).screen_of(p).expect("on the screen")
    };
    let base = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]];
    open(&mut h, house(&base));
    save(&mut h, "designer-first-look");
    let start = d(&mut h).camera();
    let view = d(&mut h).shown();
    let empty = view.left_center() + egui::vec2(40.0, 60.0);

    // The background dragged, or any button but the left anywhere, turns.
    drag(&mut h, empty, egui::vec2(80.0, 0.0), PointerButton::Primary);
    let turned = d(&mut h).camera();
    assert!(turned.yaw != start.yaw && d(&mut h).building.cells.len() == 4);
    h.run_steps(20);
    assert_eq!(d(&mut h).camera(), turned, "it stops with the hand");
    let on_house = side(&mut h, [0, 0, 0], [0, 0, -1]);
    drag(&mut h, on_house, egui::vec2(-80.0, 0.0), PointerButton::Secondary);
    assert!((d(&mut h).camera().yaw - start.yaw).abs() < 0.02, "and back");
    assert_eq!(d(&mut h).building.cells.len(), 4, "a right drag takes nothing away");
    let click = |h: &mut Harness<'_, MassifApp>, p: Pos2, button: PointerButton, keys: egui::Modifiers| {
        to(h, p);
        h.event(egui::Event::ModifiersChanged(keys));
        h.step();
        press(h, p, button, true);
        press(h, p, button, false);
        h.event(egui::Event::ModifiersChanged(Default::default()));
        h.run_steps(3);
    };
    let has = |h: &mut Harness<'_, MassifApp>, at: [i32; 3]| d(h).building.cells.iter().any(|c| c.at == at);
    // (What Ctrl or Cmd is to egui: on a Mac, Ctrl is not the command key.)
    let ctrl_mac = egui::Modifiers { ctrl: true, ..Default::default() };
    // With Ctrl (Cmd on a Mac) held, a right click takes the part away,
    // whatever the tool, in one step; a right drag does not.
    for tool in [DesignTool::Build, DesignTool::Select, DesignTool::Erase] {
        d(&mut h).tool = tool;
        let p = side(&mut h, [1, 1, 0], [0, 0, -1]);
        click(&mut h, p, PointerButton::Secondary, egui::Modifiers::COMMAND);
        assert!(!has(&mut h, [1, 1, 0]), "{tool:?}");
        assert_eq!((d(&mut h).building.cells.len(), d(&mut h).undo.len()), (3, 1), "{tool:?}");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(2);
        assert_eq!((d(&mut h).building.cells.len(), d(&mut h).undo.len()), (4, 0), "{tool:?}");
        // A bare right click, or Ctrl and either button on a Mac, opens the
        // part's menu and changes nothing.
        for (button, keys) in [(PointerButton::Secondary, egui::Modifiers::NONE), (PointerButton::Secondary, ctrl_mac), (PointerButton::Primary, ctrl_mac)] {
            click(&mut h, p, button, keys);
            assert!(egui::Popup::is_any_open(&h.ctx), "{tool:?} {button:?}");
            assert_eq!((d(&mut h).building.cells.len(), d(&mut h).undo.len()), (4, 0), "{tool:?} {button:?}");
            // Escape closes the menu alone.
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
            assert!(!egui::Popup::is_any_open(&h.ctx) && h.state_mut().designer_for_tests().is_some());
        }
    }
    d(&mut h).tool = DesignTool::Build;
    d(&mut h).redo.clear();
    let p = side(&mut h, [1, 1, 0], [0, 0, -1]);
    to(&mut h, p);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::COMMAND));
    h.run_steps(3);
    save(&mut h, "designer-key-held");
    // (The key held, the left button adds nothing: the part is lit to go.)
    press(&mut h, p, PointerButton::Primary, true);
    press(&mut h, p, PointerButton::Primary, false);
    drag(&mut h, on_house, egui::vec2(80.0, 0.0), PointerButton::Secondary);
    h.event(egui::Event::ModifiersChanged(Default::default()));
    drag(&mut h, on_house, egui::vec2(-80.0, 0.0), PointerButton::Secondary);
    assert!(d(&mut h).undo.is_empty() && !egui::Popup::is_any_open(&h.ctx), "a right drag opens no menu");
    // The menu: a click off it closes it and does no more, a right click on
    // another part opens that one's, and its two entries.
    click(&mut h, p, PointerButton::Secondary, Default::default());
    let q = side(&mut h, [0, 0, 0], [0, 0, -1]);
    click(&mut h, q, PointerButton::Primary, Default::default());
    assert!(d(&mut h).undo.is_empty() && !egui::Popup::is_any_open(&h.ctx));
    click(&mut h, q, PointerButton::Secondary, Default::default());
    click(&mut h, p, PointerButton::Secondary, Default::default());
    assert!(egui::Popup::is_any_open(&h.ctx));
    let entry = |h: &Harness<'_, MassifApp>, name: &str| h.get_all_by(|n| n.label().is_some_and(|l| l.starts_with(name))).last().expect("in the menu").rect().center();
    let at = entry(&h, &crate::theme::with_icon(crate::theme::Icon::Trash2, "Take away"));
    to(&mut h, at);
    h.run_steps(3);
    save(&mut h, "designer-menu");
    press(&mut h, at, PointerButton::Primary, true);
    press(&mut h, at, PointerButton::Primary, false);
    h.run_steps(3);
    assert!(!has(&mut h, [1, 1, 0]) && d(&mut h).undo.len() == 1 && !egui::Popup::is_any_open(&h.ctx));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert!(has(&mut h, [1, 1, 0]));
    click(&mut h, p, PointerButton::Secondary, Default::default());
    let at = entry(&h, &crate::theme::with_icon(crate::theme::Icon::MousePointer2, "Change"));
    to(&mut h, at);
    press(&mut h, at, PointerButton::Primary, true);
    press(&mut h, at, PointerButton::Primary, false);
    h.run_steps(3);
    assert!(d(&mut h).tool == DesignTool::Select && d(&mut h).selected == Some([1, 1, 0]));
    // The background right-clicked: nothing. The last room stays, and says why.
    open(&mut h, house(&base));
    click(&mut h, empty, PointerButton::Secondary, Default::default());
    click(&mut h, empty, PointerButton::Secondary, egui::Modifiers::COMMAND);
    assert!(d(&mut h).undo.is_empty() && !egui::Popup::is_any_open(&h.ctx));
    open(&mut h, house(&[[0, 0, 0]]));
    let p = side(&mut h, [0, 0, 0], [0, 0, -1]);
    click(&mut h, p, PointerButton::Secondary, egui::Modifiers::COMMAND);
    assert!(d(&mut h).building.cells.len() == 1 && d(&mut h).undo.is_empty(), "a house keeps a room");
    save(&mut h, "designer-last-room");
    open(&mut h, house(&base));
    drag(&mut h, empty, egui::vec2(80.0, 0.0), PointerButton::Primary);
    drag(&mut h, on_house, egui::vec2(-80.0, 0.0), PointerButton::Secondary);
    // Far down: never under the ground.
    drag(&mut h, empty, egui::vec2(0.0, -600.0), PointerButton::Middle);
    assert!(d(&mut h).camera().eye()[1] > 1.0);
    // A mouse wheel comes nearer; two fingers move without coming nearer.
    let wheel = |h: &mut Harness<'_, MassifApp>, unit, source, delta| {
        h.event(egui::Event::MouseWheel { unit, delta, phase: egui::TouchPhase::Move, source, modifiers: Default::default() });
        h.run_steps(12);
    };
    let at = side(&mut h, [0, 1, 0], [0, 0, -1]);
    to(&mut h, at);
    let far = d(&mut h).camera().distance;
    let eye = d(&mut h).camera().eye();
    wheel(&mut h, egui::MouseWheelUnit::Line, egui::MouseWheelSource::Wheel, egui::vec2(0.0, 2.0));
    let near = d(&mut h).camera().eye();
    assert_ne!(eye, near);
    let _ = far;
    let yaw = d(&mut h).camera().yaw;
    wheel(&mut h, egui::MouseWheelUnit::Point, egui::MouseWheelSource::Trackpad, egui::vec2(30.0, 0.0));
    let slid = d(&mut h).camera();
    assert!(slid.yaw == yaw && slid.eye() != near, "two fingers move the view");
    // F: the whole house again.
    h.key_press(egui::Key::F);
    h.run_steps(120);
    assert!(view.contains(side(&mut h, [0, 0, 0], [0, 0, 0])) && view.contains(side(&mut h, [1, 1, 0], [0, 1, 0])));
    h.get_by_label("Three quarters").click();
    h.run_steps(120);

    // A press held long that slips by four points is a click, and a part
    // added leaves the camera where it is.
    let p = side(&mut h, [1, 1, 0], [0, 1, 0]);
    let was = d(&mut h).camera();
    to(&mut h, p);
    press(&mut h, p, PointerButton::Primary, true);
    h.run_steps(90);
    to(&mut h, p + egui::vec2(3.0, 2.0));
    press(&mut h, p + egui::vec2(3.0, 2.0), PointerButton::Primary, false);
    assert_eq!(d(&mut h).building.cells.len(), 5, "a slow click that slips");
    h.run_steps(30);
    assert_eq!(d(&mut h).camera(), was);
    d(&mut h).undo.clear();

    // The faces to the eye, as the house opens: the north and the west or
    // the east, whichever shows.
    let sees = |h: &mut Harness<'_, MassifApp>, at: [i32; 3], out: [i32; 3]| {
        let p = side(h, at, out);
        to(h, p);
        h.run_steps(2);
        p
    };
    // Hanging from a wall: shown before the click, then laid.
    open(&mut h, house(&base));
    let eye = d(&mut h).camera().eye();
    let (lo, _) = d(&mut h).box_of([0, 0, 0]);
    let way = if (eye[0] as f32) < lo[0] { -1 } else { 1 };
    let edge = if way < 0 { 0 } else { 1 };
    let p = sees(&mut h, [edge, 1, 0], [way, 0, 0]);
    save(&mut h, "designer-void-before-click");
    press(&mut h, p, PointerButton::Primary, true);
    press(&mut h, p, PointerButton::Primary, false);
    let hung = [edge + way, 1, 0];
    assert_eq!(supports::held(&d(&mut h).building, hung).map(|s| s.support), Some(Support::Brackets));
    // A side pulled: several, then back.
    let p = side(&mut h, hung, [way, 0, 0]);
    let q = side(&mut h, [hung[0] + 2 * way, 1, 0], [way, 0, 0]);
    to(&mut h, p);
    press(&mut h, p, PointerButton::Primary, true);
    for k in 1..=10 {
        to(&mut h, p + (q - p) * (k as f32 / 10.0));
    }
    assert!(d(&mut h).building.cells.len() > 6, "pulled");
    for k in (0..10).rev() {
        to(&mut h, p + (q - p) * (k as f32 / 10.0));
    }
    press(&mut h, p, PointerButton::Primary, false);
    assert_eq!(d(&mut h).building.cells.len(), 5, "and pushed back");
    // Its settings, and its support changed.
    h.get_by_label("Change").click();
    h.run_steps(2);
    let p = side(&mut h, hung, [way, 0, 0]);
    to(&mut h, p);
    press(&mut h, p, PointerButton::Primary, true);
    press(&mut h, p, PointerButton::Primary, false);
    h.run_steps(2);
    assert_eq!(d(&mut h).selected, Some(hung));
    save(&mut h, "designer-support-choice");
    h.get_by_label("Posts").click();
    h.run_steps(2);
    assert_eq!(supports::held(&d(&mut h).building, hung).map(|s| s.support), Some(Support::Posts));
    // The eraser.
    h.get_by_label("Eraser").click();
    h.run_steps(2);
    let p = sees(&mut h, hung, [way, 0, 0]);
    save(&mut h, "designer-eraser");
    press(&mut h, p, PointerButton::Primary, true);
    press(&mut h, p, PointerButton::Primary, false);
    assert_eq!(d(&mut h).building.cells.len(), 4);
    assert_eq!(d(&mut h).tool, DesignTool::Erase);

    // Each situation, from three quarters, nothing under the pointer.
    for (name, cells) in [
        ("hanging", &[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [-1, 1, 0]][..]),
        ("bridge", &[[0, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0], [2, 0, 0]]),
        ("street", &[[0, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0], [3, 1, 0], [3, 0, 0]]),
        ("alone", &[[0, 0, 0], [1, 0, 0], [-2, 1, 0]]),
        ("deep", &[[0, 0, 0], [0, 0, 1], [0, 1, 0], [0, 1, 1], [-1, 1, 0], [-1, 1, 1], [-2, 1, 0]]),
    ] {
        let mut b = house(cells);
        supports::mark(&mut b);
        open(&mut h, b);
        d(&mut h).tool = DesignTool::Select;
        h.run_steps(3);
        save(&mut h, &format!("designer-{name}"));
    }
    // Opened at its first floor.
    d(&mut h).storey = Some(0);
    h.run_steps(3);
    save(&mut h, "designer-ground-storey");
    // From above and from each side, the grid behind it; then in the other
    // themes.
    open(&mut h, house(&base));
    for name in ["Top", "Side", "Front"] {
        h.get_by_label(name).click();
        h.run_steps(120);
        save(&mut h, &format!("designer-view-{}", name.to_lowercase()));
    }
    h.get_by_label("Three quarters").click();
    h.run_steps(120);
    for (name, theme, high) in [("light", egui::ThemePreference::Light, false), ("light-high", egui::ThemePreference::Light, true), ("dark-high", egui::ThemePreference::Dark, true)] {
        h.state_mut().settings.high_contrast = if high { crate::access::Follow::On } else { crate::access::Follow::Off };
        h.ctx.set_theme(theme);
        h.run_steps(6);
        save(&mut h, &format!("designer-{name}"));
    }
    // Without a graphics card: the same grid, drawn by lines.
    h.state_mut().settings.high_contrast = crate::access::Follow::Off;
    h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique("no graphics card"), true));
    open(&mut h, house(&base));
    save(&mut h, "designer-no-card");
}

/// The studio's grid is even: a line for each block and none stronger, for
/// each size of a house's cells and whatever its shape; the edges of every
/// cell fall on them, and as much is free on its four sides. With MASSIF_SNAPSHOT_DIR, pictures of it
/// (`designer-grid-*`).
#[test]
fn the_designers_grid_is_even() {
    use crate::settlements_ui::Designer;
    use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
    let house = |size: i32, cells: &[[i32; 3]]| {
        let mut b = Building::new(9, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        (b.cell[0], b.cell[2]) = (size, size);
        b.cells = cells.iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
        b
    };
    let small: &[[i32; 3]] = &[[0, 0, 0]];
    let long: &[[i32; 3]] = &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0], [1, 1, 0], [2, 1, 0]];
    let corner: &[[i32; 3]] = &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 0, 1], [0, 0, 2], [0, 1, 0], [1, 1, 0], [0, 1, 1]];
    let over: &[[i32; 3]] = &[[0, 0, 0], [0, 1, 0], [0, 1, -1]];
    // Whether `v` is one of the lines.
    let on = |lines: &[f32], v: f32| lines.iter().any(|l| (l - v).abs() < 1e-3);
    for size in 5..=8 {
        for cells in [small, long, corner, over] {
            let mut d = Designer::new(house(size, cells));
            // One more on a side that had none, as a click adds it.
            for grown in [false, true] {
                if grown {
                    d.building.cells.push(Cell { at: [-1, 0, 0], kind: CellKind::Room });
                }
                let st = d.studio();
                let step = size as f32;
                assert_eq!((st.cell, st.strong), ([1.0; 3], st.fine), "no line stronger than the next");
                let boxes: Vec<_> = d.building.cells.iter().map(|c| d.box_of(c.at)).collect();
                for (way, k) in [(0, 0), (1, 2)] {
                    let lines = st.lines(way);
                    let (from, to) = (st.walls[2 * way], st.walls[2 * way + 1]);
                    let lo = boxes.iter().map(|b| b.0[k]).fold(f32::MAX, f32::min);
                    let hi = boxes.iter().map(|b| b.1[k]).fold(f32::MIN, f32::max);
                    assert!(lines.windows(2).all(|w| (w[1] - w[0] - 1.0).abs() < 1e-3), "a line every block: {lines:?}");
                    assert_eq!((lines[0], lines[lines.len() - 1]), (from, to));
                    assert!(boxes.iter().all(|b| on(&lines, b.0[k]) && on(&lines, b.1[k])), "{size}: the walls stand on the lines");
                    assert_eq!((lo - from, to - hi), (2.0 * step, 2.0 * step), "{size}: as much free on both sides");
                }
            }
        }
    }
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() {
        return;
    }
    let mut h = app(Tool::Structure);
    h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    h.set_size(egui::vec2(1600.0, 900.0));
    let open = |h: &mut Harness<'_, MassifApp>, b: Building| {
        h.event(egui::Event::PointerMoved(pos2(4.0, 4.0)));
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(Designer::new(b))));
        h.run_steps(5);
    };
    for size in [5, 8] {
        for (name, cells) in [("small", small), ("long", long), ("corner", corner)] {
            open(&mut h, house(size, cells));
            save(&mut h, &format!("designer-grid-{size}-{name}"));
        }
    }
    open(&mut h, house(5, corner));
    for name in ["Front", "Side", "Top"] {
        h.get_by_label(name).click();
        h.run_steps(120);
        save(&mut h, &format!("designer-grid-view-{}", name.to_lowercase()));
    }
    // A cell about to be added.
    open(&mut h, house(5, long));
    let d = h.state_mut().designer_for_tests().expect("open");
    let (lo, hi) = d.box_of([0, 0, 0]);
    let p = d.screen_of([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]]).expect("on the screen");
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(4);
    save(&mut h, "designer-grid-hover");
    for (name, theme, high) in [("light", egui::ThemePreference::Light, false), ("light-high", egui::ThemePreference::Light, true), ("dark-high", egui::ThemePreference::Dark, true)] {
        h.state_mut().settings.high_contrast = if high { crate::access::Follow::On } else { crate::access::Follow::Off };
        h.ctx.set_theme(theme);
        open(&mut h, house(5, long));
        save(&mut h, &format!("designer-grid-{name}"));
    }
    h.state_mut().settings.high_contrast = crate::access::Follow::Off;
    h.ctx.set_theme(egui::ThemePreference::Dark);
    h.ctx.data_mut(|m| m.insert_temp(egui::Id::unique("no graphics card"), true));
    open(&mut h, house(5, long));
    save(&mut h, "designer-grid-no-card");
}

/// Pictures (MASSIF_SNAPSHOT_DIR, `designer-roofs-*`): two roofs side by side,
/// from over their valley, and gardens and terraces side by side.
#[test]
fn the_designer_closes_valleys_and_joins_gardens() {
    use crate::settlements_ui::Designer;
    use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
    use std::f32::consts::FRAC_PI_2;
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() {
        return;
    }
    let mut h = app(Tool::Structure);
    h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    h.set_size(egui::vec2(1600.0, 900.0));
    let mut show = |name: &str, size: i32, wealth: f32, cells: &[([i32; 3], CellKind)], views: &[(f32, f32)]| {
        let mut b = Building::new(9, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        (b.cell[0], b.cell[2]) = (size, size);
        b.cells = cells.iter().map(|&(at, kind)| Cell { at, kind }).collect();
        b.params.insert("wealth".into(), wealth);
        massif_core::supports::mark(&mut b);
        h.event(egui::Event::PointerMoved(pos2(4.0, 4.0)));
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(Designer::new(b))));
        h.run_steps(5);
        for (k, &(yaw, pitch)) in views.iter().enumerate() {
            h.state_mut().designer_for_tests().expect("open").look(yaw, pitch);
            h.run_steps(4);
            save(&mut h, &format!("designer-roofs-{name}-{k}"));
        }
    };
    use CellKind::{Garden, Room, Terrace};
    let room = |at: &[[i32; 3]]| at.iter().map(|&a| (a, Room)).collect::<Vec<_>>();
    let above = [(-FRAC_PI_2 - 0.35, 0.8), (FRAC_PI_2 + 0.35, 0.7), (-0.6, 0.6)];
    let rows = room(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0], [1, 0, 1], [2, 0, 1], [3, 0, 1]]);
    show("rows", 7, 1.0, &rows, &above);
    show("rows-small", 5, 1.0, &rows, &above);
    show("rows-rich", 6, 3.0, &rows, &above);
    show("corner", 6, 1.0, &room(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 0, 1], [0, 0, 2]]), &above);
    show("dormer", 8, 3.0, &room(&[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]]), &above);
    let mut yards = room(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 1, 0], [1, 1, 0]]);
    yards.extend([[1, 0, 1], [2, 0, 1], [1, 0, 2], [2, 0, 2]].map(|a| (a, Garden)));
    show("gardens", 5, 1.0, &yards, &[(0.7, 0.75), (0.7, 0.35)]);
    let mut decks = room(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 0, 1], [1, 0, 1], [2, 0, 1], [0, 1, 0]]);
    decks.extend([[1, 1, 0], [2, 1, 0], [1, 1, 1], [2, 1, 1]].map(|a| (a, Terrace)));
    show("terraces", 5, 1.0, &decks, &[(0.7, 0.75)]);
}

/// While a village is built the window draws on, and Cancel leaves it at once
/// with the map as it was.
#[test]
fn the_window_stays_live_while_a_village_is_built() {
    let mut h = app(Tool::Structure);
    builtin_packs_dir();
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.6, [230.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 230.0, 250.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    let frame = |h: &mut Harness<'_, MassifApp>| {
        let t = std::time::Instant::now();
        h.step();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let rest = (0..20).map(|_| frame(&mut h)).fold(0.0, f64::max);
    let ask = |h: &mut Harness<'_, MassifApp>| {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        h.step();
        h.step();
        assert!(h.state().tools.village.rt.is_busy());
    };
    // Cancelled while it is built.
    let steps = h.state().doc.history.undo_count();
    ask(&mut h);
    h.run_steps(3);
    assert_eq!(h.state().jobs.len(), 1);
    let t = std::time::Instant::now();
    h.state().jobs[0].cancel();
    while h.state().tools.village.rt.is_busy() {
        h.step();
        assert!(t.elapsed().as_secs() < 5, "Cancel waits for the village");
    }
    let left = t.elapsed().as_secs_f64() * 1000.0;
    h.run_steps(10);
    assert!(built_of(&h, vid).is_empty() && h.state().doc.history.undo_count() == steps, "nothing was built");
    // Built.
    ask(&mut h);
    let (mut longest, mut frames, t) = (0.0f64, 0, std::time::Instant::now());
    while h.state().tools.village.rt.is_busy() {
        longest = longest.max(frame(&mut h));
        frames += 1;
        assert!(t.elapsed().as_secs() < 240);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!built_of(&h, vid).is_empty());
    let laid = crate::village_lay::TOOK.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!("FREEZE a village of {} houses in {:.0} ms: laid in {laid} ms, all in one frame before; the longest frame now {longest:.0} ms of {frames}, {rest:.0} ms at rest; Cancel left it in {left:.0} ms", settlements(&h).buildings.len(), t.elapsed().as_secs_f64() * 1000.0);
    assert!(frames >= 5, "the window draws on: {frames} frames");
}

/// A village with a painted Area carried with the Selection tool, by its
/// roads as well: its Area, its square and its roads go with it, the town is
/// gone from where it was at once, its houses are built again inside its
/// Area, and all that is one step to undo. It is framed as large as it is
/// built, not as far as it may reach.
#[test]
fn a_painted_village_is_moved_whole() {
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some();
    let mut h = app(Tool::Structure);
    builtin_packs_dir();
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(4);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 1.2, [250.0, 250.0]);
    h.run_steps(3);
    click(&mut h, 200.0, 230.0);
    h.run_steps(3);
    let vid = settlements(&h).villages[0].id;
    let build = |h: &mut Harness<'_, MassifApp>| {
        let app = h.state_mut();
        crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        h.run_steps(2);
        settle_jobs(h, 240);
    };
    // Built with no Area: its frame is the town's.
    build(&mut h);
    let s = settlements(&h);
    let (v, f) = (s.village(vid).unwrap(), s.bounds_of(Item::Village(vid)).unwrap());
    let o = massif_core::settlements::bounds(&v.outline).unwrap();
    let side = |f: &massif_core::settlements::Footprint| (f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1);
    eprintln!("FRAME {:?} blocks, it was {:?}", side(&f), side(&o));
    assert!((0..2).all(|k| f.min[k] >= o.min[k] && f.max[k] <= o.max[k]));
    for b in s.buildings.iter().filter(|b| b.village == Some(vid)) {
        let b = b.footprint();
        assert!((0..2).all(|k| b.min[k] >= f.min[k] && b.max[k] <= f.max[k]), "a house out of the frame: {b:?} {f:?}");
    }
    // Its Area painted in an L, and built again.
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some(massif_structures::village::layout::AREA.into());
    h.state_mut().tools.settle.zone_radius = 30.0;
    let (a, b, c) = (screen_of(&h, 150.0, 230.0), screen_of(&h, 250.0, 230.0), screen_of(&h, 250.0, 350.0));
    drag_screen(&mut h, a, b, None);
    drag_screen(&mut h, b, c, None);
    let cells = |s: &massif_core::settlements::Settlements| s.village(vid).unwrap().marks.iter().find_map(|m| match &m.shape { massif_core::settlements::Shape::Cells { size, cells } => Some((*size, cells.clone())), _ => None });
    assert!(cells(&settlements(&h)).is_some(), "its Area is painted");
    build(&mut h);
    let (before, steps) = (settlements(&h), h.state().doc.history.undo_count());
    let first = structure_of(&h, vid).expect("built");
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    h.run_steps(3);
    // By a road of it that no house stands on.
    let v = before.village(vid).unwrap().clone();
    let on = v.streets.iter().find(|p| !before.buildings.iter().any(|b| { let f = b.footprint(); (0..2).all(|k| (f.min[k] - 2..=f.max[k] + 2).contains(&p[k])) }) && massif_core::settlements::inside(&v.outline, p[0] as f64, p[1] as f64)).copied().expect("a road");
    let picture = |h: &mut Harness<'_, MassifApp>, name: &str| {
        if shots {
            h.run_steps(4);
            save(h, name);
        }
    };
    picture(&mut h, "move-1-before");
    let from = (on[0] as f64 + 0.5, on[1] as f64 + 0.5);
    drag(&mut h, from, (from.0 + 61.0, from.1 - 50.0));
    let now = settlements(&h);
    let (size, was) = cells(&before).unwrap();
    let (_, is) = cells(&now).unwrap();
    let by = [now.village(vid).unwrap().outline[0][0] - v.outline[0][0], now.village(vid).unwrap().outline[0][1] - v.outline[0][1]];
    assert!((by[0] - 61).abs() <= size && (by[1] + 50).abs() <= size && by.iter().all(|b| b % size == 0), "by whole cells: {by:?}");
    let shift = |c: &[i32; 2]| [c[0] + by[0] / size, c[1] + by[1] / size];
    assert_eq!(is.len(), was.len());
    assert!(was.iter().all(|c| is.contains(&shift(c))), "its Area goes with it");
    // At once, what it left is gone, and its houses are where it goes.
    assert!(structure_of(&h, vid).is_none_or(|s| s.id != first.id || s.sections.is_empty()), "the old roads are gone at once");
    picture(&mut h, "move-2-dropped");
    settle_jobs(&mut h, 240);
    picture(&mut h, "move-3-built");
    let after = settlements(&h);
    let area: std::collections::HashSet<[i32; 2]> = is.iter().copied().collect();
    let own: Vec<_> = after.buildings.iter().filter(|b| b.village == Some(vid)).collect();
    let out = own.iter().filter(|b| { let c = b.footprint().centre(); !area.contains(&[(c[0] as i32).div_euclid(size), (c[1] as i32).div_euclid(size)]) }).count();
    assert!(own.len() >= 3 && out == 0, "{out} of {} houses out of the Area", own.len());
    let point = |s: &massif_core::settlements::Settlements| s.village(vid).unwrap().marks.iter().find_map(|m| match m.shape { massif_core::settlements::Shape::Point(p) => Some(p), _ => None }).expect("a square");
    assert_eq!(point(&after), [point(&before)[0] + by[0], point(&before)[1] + by[1]]);
    assert_eq!(built_of(&h, vid).len(), 1, "one town");
    assert_eq!(h.state().doc.history.undo_count(), steps + 1, "one step");
    let ctx = h.ctx.clone();
    h.state_mut().command(&ctx, crate::menu::Command::Undo);
    h.run_steps(3);
    assert_eq!(settlements(&h), before);
    assert_eq!(structure_of(&h, vid).map(|s| (s.id, s.block_count())), Some((first.id, first.block_count())), "as it was built");
}

/// With MASSIF_SNAPSHOT_DIR, pictures of the Building Designer: two joined
/// wings opened at the ground floor, of equal heights and not; a tower on
/// posts and a room about to go at its foot, then there (`fix-*`).
#[test]
fn the_designer_s_wings_and_posts_in_pictures() {
    use crate::settlements_ui::Designer;
    use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_none() {
        return;
    }
    let mut h = app(Tool::Structure);
    h.state_mut().blocks.catalogue = massif_assets::load_newest().and_then(|c| c.ok()).map(std::sync::Arc::new);
    h.set_size(egui::vec2(1600.0, 900.0));
    let house = |cells: &[[i32; 3]]| {
        let mut b = Building::new(9, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        b.cells = cells.iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
        b
    };
    let open = |h: &mut Harness<'_, MassifApp>, b: Building, storey: Option<i32>| {
        h.event(egui::Event::PointerMoved(pos2(4.0, 4.0)));
        let mut d = Designer::new(b);
        d.storey = storey;
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(d)));
        h.run_steps(5);
    };
    let equal: &[[i32; 3]] = &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 0, 1], [0, 0, 2]];
    let uneven: &[[i32; 3]] = &[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1], [0, 0, 2]];
    for (name, cells) in [("equal", equal), ("uneven", uneven)] {
        open(&mut h, house(cells), None);
        save(&mut h, &format!("fix-wings-{name}"));
        open(&mut h, house(cells), Some(0));
        save(&mut h, &format!("fix-wings-{name}-ground"));
    }
    let tower: &[[i32; 3]] = &[[0, 2, 0], [0, 3, 0], [2, 0, 0], [3, 0, 0]];
    open(&mut h, house(tower), None);
    save(&mut h, "fix-tower-1");
    let d = h.state_mut().designer_for_tests().expect("open");
    let (lo, hi) = d.box_of([0, 0, 1]);
    let p = d.screen_of([(lo[0] + hi[0]) / 2.0, 0.0, (lo[2] + hi[2]) / 2.0]).expect("on the screen");
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(4);
    save(&mut h, "fix-tower-2-aimed");
    super::tests::click_on(&mut h, p, PointerButton::Primary);
    h.run_steps(4);
    let cells = &h.state_mut().designer_for_tests().expect("open").building.cells;
    assert!(cells.iter().any(|c| c.at == [0, 0, 1]), "a room at its foot: {cells:?}");
    save(&mut h, "fix-tower-3-added");
    // The wooden band between two storeys, as it is.
    open(&mut h, house(&[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]]), None);
    save(&mut h, "fix-band");
}

/// Maps with what 1.6 adds, exported for tools/ingame_check.py to open in
/// Minecraft itself: with MASSIF_INGAME_MAPS (a folder), a map for each of
/// Massif's packs, its village built with a path of the Path tool across
/// it, every style of path beside it over a river (steps, a bridge, lamps,
/// a point wider than the others), Smooth terrain on, and Populate's plants
/// over ten biomes, twice as thick as the game's. Each is written for the
/// versions of MASSIF_INGAME_VERSIONS (`26.3,1.20.1` by default).
#[test]
fn maps_to_check_in_the_game() {
    use massif_core::path::{CurveKind, PathPoint, PathSpec, plan_path, styles};
    let Some(dir) = std::env::var_os("MASSIF_INGAME_MAPS").map(PathBuf::from) else { return };
    let versions = std::env::var("MASSIF_INGAME_VERSIONS").unwrap_or_else(|_| "26.3,1.20.1".into());
    std::fs::create_dir_all(&dir).unwrap();
    builtin_packs_dir();
    // The lanes of the paths, from north to south, and the river they cross.
    let lane = |k: usize| -345.0 + 70.0 * k as f32;
    const RIVER: std::ops::Range<i32> = -205..-191;
    const BIOMES: [(&str, &str); 10] = [("plains", "Grass"), ("forest", "Grass"), ("taiga", "Grass"), ("snowy_plains", "Snow"), ("jungle", "Grass"), ("swamp", "Grass"), ("savanna", "Grass"), ("desert", "Sand"), ("badlands", "Red Sand"), ("cherry_grove", "Grass")];
    for pack in ["Medieval", "Japanese"] {
        let mut h = app(Tool::Structure);
        h.set_size(egui::vec2(1920.0, 1080.0));
        {
            let app = h.state_mut();
            let mut world = generate(&GenParams { tiles_x: 6, tiles_z: 6, landform: Landform::Hills, relief: 120.0, seed: 7, ..GenParams::default() });
            world.meta.smooth.on = true;
            let terrain = |n: &str| world.registry.terrain_by_name(n).unwrap_or_else(|| panic!("no terrain {n}")).0;
            let biomes = BIOMES.map(|(b, t)| (world.registry.biome_by_id(&format!("minecraft:{b}")).unwrap_or_else(|| panic!("no biome {b}")).0, terrain(t)));
            let (stone, sand, snow) = (terrain("Stone"), terrain("Sand"), terrain("Snow"));
            let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
            for pos in positions {
                let (ox, oz) = pos.origin();
                let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
                for i in 0..massif_core::TILE_AREA {
                    let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
                    if x < 76 && z >= 60 {
                        let k = ((x + 384) / 92).min(4) + if z >= 222 { 5 } else { 0 };
                        tile.biome.set(i, biomes[k as usize].0);
                        tile.terrain.set(i, biomes[k as usize].1);
                    } else if z < 0 {
                        let k = ((x + 380) / 70).max(0) as usize;
                        match styles().get(k).map(|s| s.id.as_str()) {
                            Some("desert") => tile.terrain.set(i, sand),
                            Some("snow") => tile.terrain.set(i, snow),
                            Some("stone" | "royal") => tile.terrain.set(i, stone),
                            _ => {}
                        }
                        if RIVER.contains(&z) {
                            tile.top.set(i, 56.0);
                            tile.fluid.set(i, 62);
                        }
                    }
                }
            }
            app.doc = crate::doc::Document::new(world, None, 51);
            let doc = &mut app.doc;
            let reg = doc.world.registry.clone();
            let sea = doc.world.meta.sea_level;
            let mut settings = massif_core::populate::Settings::default();
            settings.plants.density = massif_core::populate::MAX_DENSITY;
            doc.history.begin("Populate", doc.dim);
            let laid = massif_core::populate::lay(&mut doc.history.edit(&mut doc.world, 0), &reg, &massif_core::auto::AutoRules::default(), sea, &settings, None, &Default::default());
            doc.commit();
            if let Some(r) = laid.registry {
                doc.world.registry = r;
            }
            for (k, style) in styles().iter().enumerate().take(11) {
                let spec = PathSpec { style: style.resolved(&|b| crate::path_draft::has_block(None, b)), width: style.width, curve: CurveKind::Smooth, edges: style.edges, decoration: 1.0, lamps: 12, bridges: true, avoid_trees: false, banks: 5.0, grade: 0.4, seed: 11 + k as u64, works: Default::default() };
                let x = lane(k);
                let mut points = [(x, -360.0), (x + 18.0, -280.0), (x, -198.0), (x + 18.0, -110.0), (x, -30.0)].map(PathPoint::new);
                points[1].width = Some(style.width + 6.0);
                let plan = plan_path(&doc.world, doc.dim, &points, &spec);
                doc.history.begin("Path", doc.dim);
                let laid = crate::path_draft::lay(&mut doc.history, &mut doc.world, doc.dim, &plan, &spec, None);
                doc.commit();
                eprintln!("{pack}: path {} at x {x}: {laid:?}", style.id);
                assert!(laid.id != 0 && laid.deck > 0, "{}: no bridge", style.id);
            }
            app.map_cache.invalidate_all();
            app.view3d.invalidate_all();
        }
        h.run_steps(4);
        a_path(&mut h, "town", [(110.0, 222.0), (350.0, 234.0)]);
        new_village_of(&mut h, pack);
        zoom(&mut h, 1.6, [230.0, 250.0]);
        h.run_steps(3);
        click(&mut h, 230.0, 250.0);
        h.run_steps(3);
        let vid = settlements(&h).villages[0].id;
        {
            let app = h.state_mut();
            crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
        }
        h.run_steps(2);
        settle_jobs(&mut h, 300);
        let names: Vec<String> = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).map(|b| b.name.clone()).collect();
        eprintln!("{pack}: {} buildings: {names:?}", names.len());
        assert!(names.len() >= 6, "{pack}: the village was not built");
        let world = h.state_mut().doc.world.snapshot();
        let name = pack.to_lowercase();
        massif_format::save(&world, &dir.join(format!("{name}.massif"))).unwrap();
        for version in versions.split(',') {
            let options = massif_anvil::ExportOptions { target: massif_anvil::Target::release(version).expect("a version Massif exports to"), surroundings: massif_anvil::level_dat::Surroundings::Void, overwrite: true, ..Default::default() };
            let stats = massif_anvil::export(&world, &dir.join(format!("{name}-{version}")), &options, &massif_anvil::Progress::default()).unwrap();
            eprintln!("{pack} for {version}: {} chunks", stats.chunks);
        }
    }
}
