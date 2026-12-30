//! A village stays in the Area painted for it, however it was drawn: in
//! strokes that follow each other faster than it is built, rubbed out,
//! its settings changed meanwhile, its houses clicked. With
//! MASSIF_SNAPSHOT_DIR, the map and the 3D View, 16:9 (`village-area/`).

use super::settlements_tests::{app, builtin_packs_dir, click, new_village_of, settle_jobs, settlements, zoom};
use super::village_tools_tests::wooded;
use super::*;
use crate::settlements_ui::{Gesture, press, release};
use crate::tools::Tool;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::settlements::{Building, Id, Shape};

const AREA: &str = massif_structures::village::layout::AREA;
/// The square of every village here.
const SQUARE: [f64; 2] = [230.0, 250.0];

/// Medieval's square placed on a map of hills, "Build as you draw" on, the
/// village built.
fn placed(relief: f32, seed: i64) -> (Harness<'static, MassifApp>, Id) {
    builtin_packs_dir();
    let mut h = app(Tool::PaintTerrain);
    h.set_size(egui::vec2(1920.0, 1080.0));
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, relief, feature_size: 90.0, seed, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools.settle.live = true;
    }
    h.run_steps(3);
    new_village_of(&mut h, "Medieval");
    zoom(&mut h, 2.4, SQUARE);
    click(&mut h, SQUARE[0], SQUARE[1]);
    settle_jobs(&mut h, 240);
    let vid = settlements(&h).villages[0].id;
    (h, vid)
}

/// A stroke of the Area's brush let go, `radius` wide, through `points`;
/// no frame goes by.
fn stroke(h: &mut Harness<'_, MassifApp>, radius: f32, points: &[[f64; 2]], erase: bool) {
    let app = h.state_mut();
    app.tools.select(Tool::Villages);
    app.tools.settle.step = Some(AREA.into());
    app.tools.settle.zone_radius = radius;
    app.tools.settle.gesture = Some(Gesture::Paint { erase, cells: crate::layout_ui::disc(points[0], radius as f64).into_iter().collect(), last: points[0] });
    for p in points {
        crate::settlements_ui::drag(&mut app.tools, (p[0], p[1]));
    }
    release(&mut app.doc, &mut app.tools);
}

/// Frames until a build is under way: what is drawn next comes while it
/// runs.
fn building(h: &mut Harness<'_, MassifApp>) {
    for _ in 0..20 {
        if !h.state().jobs.is_empty() {
            return;
        }
        h.step();
    }
    panic!("no build began");
}

fn set_buildings(h: &mut Harness<'_, MassifApp>, vid: Id, n: u32) {
    let app = h.state_mut();
    let mut s = (*app.doc.dimension().settlements).clone();
    s.village_mut(vid).unwrap().settings.buildings = Some(n);
    crate::settlements_ui::commit(&mut app.doc, "Buildings", s);
    crate::settlements_ui::ask_build(&app.doc, &mut app.tools, vid);
}

fn build_again(h: &mut Harness<'_, MassifApp>, vid: Id) {
    let app = h.state_mut();
    crate::settlements_ui::build_village(&app.doc, &mut app.tools, vid);
    settle_jobs(h, 240);
}

/// The buildings, of village `vid` or of none, with a column out of its
/// Area as painted.
fn outside(h: &Harness<'_, MassifApp>, vid: Id) -> Vec<Building> {
    let s = settlements(h);
    let v = s.village(vid).unwrap();
    let Some((size, cells)) = v.marks.iter().find(|m| m.step == AREA).and_then(|m| match &m.shape {
        Shape::Cells { size, cells } => Some((*size, cells.iter().copied().collect::<std::collections::HashSet<[i32; 2]>>())),
        _ => None,
    }) else {
        return Vec::new();
    };
    s.buildings.iter().filter(|b| {
        let f = b.footprint();
        (f.min[0]..=f.max[0]).any(|x| (f.min[1]..=f.max[1]).any(|z| !cells.contains(&[x.div_euclid(size), z.div_euclid(size)])))
    }).cloned().collect()
}

fn count(h: &Harness<'_, MassifApp>, vid: Id) -> usize {
    settlements(h).buildings.iter().filter(|b| b.village == Some(vid)).count()
}

/// The user's C: a thick ring open to the south, its middle rubbed out
/// while the ring is being built.
#[test]
fn an_area_changed_while_its_village_is_built_is_built_again() {
    let (mut h, vid) = placed(120.0, 7);
    stroke(&mut h, 40.0, &[SQUARE, [190.0, 260.0]], false);
    building(&mut h);
    set_buildings(&mut h, vid, 29);
    stroke(&mut h, 24.0, &[[190.0, 300.0]], false);
    stroke(&mut h, 16.0, &[[195.0, 260.0], [195.0, 330.0]], true);
    settle_jobs(&mut h, 240);
    let s = settlements(&h);
    let out = outside(&h, vid);
    eprintln!("{} buildings, {} out of the Area, to rebuild {}", count(&h, vid), out.len(), s.village(vid).unwrap().to_rebuild());
    build_again(&mut h, vid);
    eprintln!("built again: {} buildings, {} out of the Area", count(&h, vid), outside(&h, vid).len());
    assert!(out.is_empty(), "{:?}", out.iter().map(|b| (b.name.clone(), b.footprint())).collect::<Vec<_>>());
    assert!(!s.village(vid).unwrap().to_rebuild());
    // Its streets on the map, one whole.
    let on: std::collections::HashSet<[i32; 2]> = settlements(&h).village(vid).unwrap().streets.iter().copied().collect();
    let mut met = std::collections::HashSet::new();
    let mut todo: Vec<[i32; 2]> = on.iter().copied().take(1).collect();
    while let Some(c) = todo.pop() {
        if on.contains(&c) && met.insert(c) {
            todo.extend((-1..=1).flat_map(|dx| (-1..=1).map(move |dz| [c[0] + dx, c[1] + dz])));
        }
    }
    assert!(met.len() == on.len() && on.len() > 20, "{} of {} columns of street joined", met.len(), on.len());
}

/// Press and release on the middle of each of `all` with the Selection
/// tool, the pointer still; or let go `by` blocks further east.
fn click_each(h: &mut Harness<'_, MassifApp>, all: &[Building], by: f64) {
    let app = h.state_mut();
    app.tools.select(Tool::Selection);
    for b in all {
        let c = b.footprint().centre();
        app.tools.settle.selected.clear();
        let screen = |x: f64, z: f64| egui::pos2(x as f32 * 4.0, z as f32 * 4.0);
        press(&mut app.doc, &mut app.tools, (c[0], c[1]), screen(c[0], c[1]), &screen, false, false);
        if by != 0.0 {
            crate::settlements_ui::drag(&mut app.tools, (c[0] + by, c[1]));
        }
        release(&mut app.doc, &mut app.tools);
    }
}

/// The panel's button that gives the buildings moved back to the village,
/// pressed; built.
fn let_it_move_them(h: &mut Harness<'_, MassifApp>) {
    h.state_mut().tools.select(Tool::Villages);
    h.run_steps(5);
    h.get_by_label_contains(tr!("Let the village move them")).scroll_to_me();
    h.run_steps(30);
    h.get_by_label_contains(tr!("Let the village move them")).click();
    h.run_steps(3);
    settle_jobs(h, 240);
}

/// A house of a village clicked with the Selection tool, and let go where
/// it was, is still its village's: not one moved by hand, kept from then
/// on wherever the village goes.
#[test]
fn a_house_only_clicked_is_not_moved() {
    let (mut h, vid) = placed(120.0, 7);
    let before = settlements(&h);
    let all: Vec<Building> = before.buildings.iter().filter(|b| b.village == Some(vid)).cloned().collect();
    click_each(&mut h, &all, 0.0);
    let kept: Vec<_> = all.iter().filter_map(|b| settlements(&h).building(b.id).filter(|n| n.moved || n.origin != b.origin).map(|n| (b.name.clone(), b.origin, n.origin))).collect();
    let same = settlements(&h) == before;
    eprintln!("{} of {} houses clicked are kept as moved: {kept:?}", kept.len(), all.len());
    // The Area then painted away from them.
    stroke(&mut h, 34.0, &[SQUARE], false);
    settle_jobs(&mut h, 240);
    let first = outside(&h, vid);
    build_again(&mut h, vid);
    let out = outside(&h, vid);
    eprintln!("{} out of the Area, {} built again", first.len(), out.len());
    assert!(same && kept.is_empty() && out.is_empty() && first.is_empty(), "{:?}", out.iter().map(|b| (b.name.clone(), b.footprint(), b.moved)).collect::<Vec<_>>());
}

/// A house moved by hand is kept by every build, the Area painted away from
/// it or not: the panel says so, and the village takes it back on one
/// click, one step to undo.
#[test]
fn a_house_moved_is_kept_until_given_back() {
    let (mut h, vid) = placed(120.0, 7);
    let house = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).max_by_key(|b| b.footprint().min[0]).unwrap().clone();
    click_each(&mut h, std::slice::from_ref(&house), 30.0);
    assert!(settlements(&h).building(house.id).unwrap().moved);
    stroke(&mut h, 40.0, &[SQUARE], false);
    settle_jobs(&mut h, 240);
    build_again(&mut h, vid);
    assert_eq!(outside(&h, vid).iter().map(|b| b.id).collect::<Vec<_>>(), [house.id], "the one moved, alone");
    h.state_mut().tools.select(Tool::Villages);
    h.run_steps(5);
    h.get_by_label_contains(&trn!("{n} building moved by hand stays in place", "{n} buildings moved by hand stay in place", n = 1));
    h.get_by_label_contains(&tr!("Outside the Area: {n}", n = 1));
    let_it_move_them(&mut h);
    assert!(outside(&h, vid).is_empty() && settlements(&h).buildings.iter().all(|b| !b.moved));
    assert!(!settlements(&h).village(vid).unwrap().to_rebuild());
    h.state_mut().doc.undo();
    assert!(settlements(&h).building(house.id).is_some_and(|b| b.moved), "one step to undo");
}

/// A project saved before a click left its house alone: houses marked as
/// moved by a mere click, a block up or down, the Area painted away from
/// them. Opened, one press of the panel's button leaves none outside.
#[test]
fn a_project_saved_with_houses_only_clicked_is_repaired() {
    let (mut h, vid) = placed(120.0, 7);
    // As a click left them.
    {
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        // (Some out of the outline of then: of no village any more.)
        for (k, b) in s.buildings.iter_mut().filter(|b| b.village == Some(vid)).step_by(3).enumerate() {
            b.origin[1] += 1;
            (b.moved, b.village) = if k % 4 == 3 { (false, None) } else { (true, b.village) };
        }
        let dim = app.doc.dim;
        app.doc.history.begin("Move", dim);
        app.doc.history.edit(&mut app.doc.world, 0).set_settlements(s);
        app.doc.commit();
    }
    stroke(&mut h, 34.0, &[SQUARE], false);
    settle_jobs(&mut h, 240);
    {
        // What that version did not write.
        let app = h.state_mut();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.village_mut(vid).unwrap().built_as = None;
        crate::settlements_ui::commit(&mut app.doc, "Save", s);
        let mut file = Vec::new();
        massif_format::write(&app.doc.world.snapshot(), &mut file).unwrap();
        app.doc = crate::doc::Document::new(massif_format::read(&file).unwrap(), None, 52);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools.settle.active = Some(vid);
    }
    h.run_steps(5);
    let before = outside(&h, vid).len();
    build_again(&mut h, vid);
    let again = outside(&h, vid).len();
    let_it_move_them(&mut h);
    let after = outside(&h, vid).len();
    eprintln!("saved: {before} outside the Area; built again: {again}; let the village move them: {after}, {} buildings", count(&h, vid));
    assert!(before > 0 && again == before && after == 0);
    assert!(count(&h, vid) > 3 && !settlements(&h).village(vid).unwrap().to_rebuild());
}

/// The user's: a house clicked, then a C painted and its notch rubbed out
/// while it is built. With MASSIF_SNAPSHOT_DIR, the map and the 3D View.
#[test]
fn pictures_of_an_area_changed_while_it_is_built() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("village-area")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = wooded(egui::vec2(1920.0, 1080.0));
    h.state_mut().tools.settle.live = true;
    new_village_of(&mut h, "Medieval");
    click(&mut h, SQUARE[0], SQUARE[1]);
    settle_jobs(&mut h, 240);
    let vid = settlements(&h).villages[0].id;
    let all: Vec<Building> = settlements(&h).buildings.iter().filter(|b| b.village == Some(vid)).cloned().collect();
    click_each(&mut h, &all, 0.0);
    stroke(&mut h, 34.0, &[SQUARE, [215.0, 195.0], [160.0, 180.0], [115.0, 215.0], [110.0, 280.0]], false);
    building(&mut h);
    set_buildings(&mut h, vid, 29);
    stroke(&mut h, 22.0, &[[165.0, 245.0], [165.0, 330.0]], true);
    settle_jobs(&mut h, 240);
    eprintln!("{} buildings, {} out of the Area", count(&h, vid), outside(&h, vid).len());
    h.state_mut().tools.select(Tool::Villages);
    h.state_mut().tools.settle.step = Some(AREA.into());
    zoom(&mut h, 3.2, [170.0, 240.0]);
    let save = |h: &mut Harness<'_, MassifApp>, name: &str| {
        for _ in 0..220 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
    };
    save(&mut h, "map");
    super::settlements_tests::shot3d(&mut h, [170.0, 70.0, 235.0], 190.0, 0.95, 0.0, "area-3d");
    save(&mut h, "view3d");
}
