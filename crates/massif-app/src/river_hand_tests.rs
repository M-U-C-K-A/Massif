//! The River tool by hand, driven as a user drives it, on the map and in
//! 3D; and, with MASSIF_SNAPSHOT_DIR and the game's jar, pictures of it.
//! MASSIF_RIVER_LOOKS names the looks to draw (`meadow,canal`), all by
//! default.

use super::path_shots::{key, land, large, settle, textured, turn_wheel};
use super::tests::{click_on, drag_on, harness_with};
use super::view3d_structure_shots::shot_over;
use super::*;
use crate::layout::EditorKind;
use crate::river_hand::{HandDraft, Laid};
use egui::{Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::hydro::look::looks;
use massif_core::path::PathPoint;
use massif_core::tile::{NO_FLUID, Tile};
use massif_core::{BlockRect, World};
use std::collections::HashMap;

type App = Harness<'static, MassifApp>;

/// A map of 6 × 4 tiles of grass and flowers, its corner at (0, 0): `height`
/// at each column, the sea at 62 in what lies under it.
fn shaped(height: impl Fn(f32, f32) -> f32, ground: &str) -> World {
    let mut world = land();
    let grass = world.registry.terrain_by_name(ground).expect("a terrain").0;
    let cover = |name: &str| world.registry.covers.iter().position(|c| c.name == name).map_or(0, |k| k as u16 + 1);
    // Grass and flowers in patches of no shape.
    let (tufts, flowers) = if ground == "Grass" { (cover("Grass"), cover("Flowers")) } else { (0, 0) };
    let grows = |x: f32, z: f32| {
        let v = (x * 0.11 + 3.0 * (z * 0.05).sin()).sin() * (z * 0.13 + 2.0 * (x * 0.04).sin()).cos() + 0.4 * (x * 0.31 + z * 0.23).sin();
        if v > 0.45 { tufts } else if v < -0.95 { flowers } else { 0 }
    };
    let old: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for p in old {
        world.dims[0].ground_mut().remove(p);
    }
    let sea = world.meta.sea_level as i16;
    for pos in BlockRect::new(0, 0, 768, 512).tiles() {
        let mut t = Tile::ground(0.0, grass, NO_FLUID);
        let r = pos.rect();
        for (x, z) in (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))) {
            let i = massif_core::coords::local_index(x, z);
            let h = (height(x as f32 + 0.5, z as f32 + 0.5) * 256.0).round() / 256.0;
            t.top.set(i, h);
            if (h + 0.5).floor() < sea as f32 {
                t.fluid.set(i, sea);
            } else {
                t.cover.set(i, grows(x as f32, z as f32));
            }
        }
        t.compact();
        world.dims[0].ground_mut().insert(pos, t);
    }
    world
}

fn soft(x: f32, z: f32) -> f32 {
    2.2 * ((x * 0.043).sin() * (z * 0.037).cos()) + 1.2 * ((x * 0.021 + 1.0).cos() + (z * 0.027).sin())
}

/// Down to the east, a hill in the way at (384, 256).
fn hill(x: f32, z: f32) -> f32 {
    98.0 - 0.045 * x + soft(x, z) + 15.0 * (-(((x - 384.0) / 52.0).powi(2) + ((z - 256.0) / 60.0).powi(2))).exp()
}

/// The River tool in hand over `world` in a view of `kind`, looking at `at`.
fn app(world: World, kind: EditorKind, at: (f64, f64), zoom: f32, pictures: bool) -> (App, AreaId) {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(vec2(1600.0, 900.0));
    h.run_steps(3);
    if pictures {
        textured(&mut h);
    }
    let area = *h.state().maps.keys().next().expect("a map area");
    {
        let app = h.state_mut();
        app.layout.current_mut().root.set_editor(area, kind);
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::River);
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        let doc = &app.doc;
        for v in std::iter::once(&mut app.view3d).chain(&mut app.extra3d).filter(|_| kind != EditorKind::Map) {
            v.go_to(doc, at.0, at.1, false);
            (v.camera.yaw, v.camera.pitch, v.camera.distance) = (0.3, 1.0, 210.0);
        }
        if let Some(map) = app.maps.get_mut(&area) {
            (map.center, map.zoom) = ([at.0, at.1], zoom);
        }
    }
    settle(&mut h);
    (h, area)
}

fn draft(h: &App) -> &HandDraft {
    h.state().tools.river_hand.as_ref().expect("a river being laid")
}

fn screen(h: &App, kind: EditorKind, area: AreaId, p: (f32, f32)) -> Pos2 {
    match kind {
        EditorKind::Map => h.state().maps[&area].screen_of(p.0 as f64, p.1 as f64),
        _ => {
            let q = crate::tools::probe(&h.state().doc, p.0.floor() as i32, p.1.floor() as i32).expect("land");
            large(h.state(), kind, area).seen.expect("the view was drawn").screen(p, q.height.max(if q.fluid == NO_FLUID { f32::MIN } else { q.fluid as f32 })).expect("in sight")
        }
    }
}

fn columns(doc: &crate::doc::Document) -> Vec<(u32, i16, u16, u16, u16)> {
    let l = doc.dimension().ground();
    let mut at: Vec<_> = l.positions().collect();
    at.sort_unstable();
    at.into_iter()
        .flat_map(|p| {
            let t = l.view(p).unwrap();
            (0..massif_core::coords::TILE_AREA).map(|k| (t.top.get(k).to_bits(), t.fluid.get(k), t.terrain.get(k), t.biome.get(k), t.cover.get(k))).collect::<Vec<_>>()
        })
        .collect()
}

fn wet(h: &App, p: (f32, f32)) -> bool {
    crate::tools::probe(&h.state().doc, p.0.floor() as i32, p.1.floor() as i32).is_some_and(|q| q.fluid != NO_FLUID && q.fluid as f32 > q.height)
}

/// The points placed are where the river goes; pulled, bent, widened and
/// taken off as a path's, each change undone and done again; dug as shown;
/// taken up again, changed, and taken away with nothing left.
#[test]
fn a_river_is_laid_by_hand_on_the_map_and_in_3d() {
    let base = shaped(hill, "Grass");
    for kind in [EditorKind::Map, EditorKind::View3d] {
        let (mut h, area) = app(base.clone(), kind, (380.0, 170.0), 2.4, false);
        let before = columns(&h.state().doc);
        let places = [(290.0, 150.0), (380.0, 190.0), (465.0, 160.0)];
        for p in places {
            let at = screen(&h, kind, area, p);
            click_on(&mut h, at, PointerButton::Primary);
            settle(&mut h);
        }
        let at = |h: &App| draft(h).road.points.iter().map(|p| p.at).collect::<Vec<_>>();
        assert!(at(&h).len() == 3 && at(&h).iter().zip(places).all(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1) < 2.5), "{kind:?}: {:?}", at(&h));
        // Through each of them, and nowhere past the last.
        let line = draft(&h).road.plan.course.clone();
        assert!((line[0].0 - places[0].0).abs() < 2.5 && (line[line.len() - 1].0 - places[2].0).abs() < 2.5, "{kind:?}");
        assert!(draft(&h).plan.trouble.is_empty() && h.state().tools.path_preview.shows(), "{kind:?}: {:?}", draft(&h).plan.trouble);
        assert_eq!(columns(&h.state().doc), before, "nothing is dug yet");
        // Pulled between two points: a point more, there.
        let i = line.len() / 4;
        let from = screen(&h, kind, area, line[i]);
        drag_on(&mut h, from, from + vec2(6.0, 60.0));
        h.run_steps(20);
        settle(&mut h);
        assert_eq!(at(&h).len(), 4, "{kind:?}");
        let pulled = at(&h)[1];
        assert!((pulled.0 - line[i].0).hypot(pulled.1 - line[i].1) > 10.0, "{kind:?}: {pulled:?}");
        // The wheel over a point bends it, with Alt it is wider there.
        let p = screen(&h, kind, area, at(&h)[2]);
        h.event(egui::Event::PointerMoved(p));
        h.step();
        turn_wheel(&mut h, 60.0);
        assert!(draft(&h).road.points[2].bend.is_some(), "{kind:?}");
        settle(&mut h);
        h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
        h.step();
        turn_wheel(&mut h, 80.0);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        settle(&mut h);
        let wide = draft(&h).road.points[2].width.expect("a width of its own");
        assert!(wide > h.state().tools.river.width + 1.5, "{kind:?}: {wide}");
        // Undone one at a time, and done again.
        let ctx = h.ctx.clone();
        let all = draft(&h).road.points.clone();
        h.state_mut().undo(&ctx);
        h.run_steps(2);
        assert_eq!(draft(&h).road.points[2].width, None, "{kind:?}");
        // (A wheel turned slowly, as in a view slow to draw, is several.)
        for _ in 0..4 {
            if draft(&h).road.points[2].bend.is_some() {
                h.state_mut().undo(&ctx);
                h.run_steps(2);
            }
        }
        assert_eq!(draft(&h).road.points[2].bend, None, "{kind:?}");
        h.state_mut().undo(&ctx);
        h.run_steps(2);
        assert_eq!(at(&h).len(), 3, "{kind:?}");
        for _ in 0..6 {
            h.state_mut().redo(&ctx);
            h.run_steps(2);
        }
        assert_eq!(draft(&h).road.points, all, "{kind:?}");
        // The right button takes a point off.
        let p = screen(&h, kind, area, at(&h)[1]);
        click_on(&mut h, p, PointerButton::Secondary);
        settle(&mut h);
        assert_eq!(at(&h).len(), 3, "{kind:?}");
        // Dug as shown.
        let ghost = h.state().tools.path_preview.world(&h.state().doc).expect("its blocks shown").dims[0].rivers[0].course.clone();
        let points = at(&h);
        key(&mut h, egui::Key::Enter);
        h.run_steps(5);
        let doc = &h.state().doc;
        assert!(doc.history.undo_label() == Some("River") && doc.dimension().rivers.len() == 1 && h.state().tools.river_hand.is_none(), "{kind:?}: {:?}", h.state().tools.river_note);
        assert_eq!(doc.dimension().rivers[0].course, ghost, "{kind:?}");
        assert!(points.iter().all(|&p| wet(&h, p)), "{kind:?}: water at each point");
        let dug = columns(&h.state().doc);
        // Clicked: in hand again, its points and its settings with it.
        settle(&mut h);
        let p = screen(&h, kind, area, points[1]);
        h.state_mut().tools.river.width = 30.0;
        click_on(&mut h, p, PointerButton::Primary);
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            h.step();
        }
        assert!(draft(&h).editing.is_some() && at(&h) == points && h.state().tools.river.width == 6.0, "{kind:?}");
        h.state_mut().tools.river.look = "canal".into();
        settle(&mut h);
        key(&mut h, egui::Key::Enter);
        h.run_steps(5);
        assert_eq!(h.state().doc.dimension().rivers.len(), 1, "{kind:?}: changed, not another one");
        assert!(columns(&h.state().doc) != dug, "{kind:?}");
        settle(&mut h);
        let p = screen(&h, kind, area, points[1]);
        click_on(&mut h, p, PointerButton::Primary);
        h.run_steps(5);
        {
            let app = h.state_mut();
            crate::tools::remove_river(&mut app.doc, &mut app.tools);
        }
        h.run_steps(5);
        assert!(h.state().doc.dimension().rivers.is_empty() && h.state().doc.dimension().structures.is_empty(), "{kind:?}");
        assert!(columns(&h.state().doc) == before, "{kind:?}: the land is as it was");
    }
}

/// Where the line would cut too deep, it says so, between which points, and
/// is not dug; allowed to cut deeper, it is.
#[test]
fn a_river_says_where_it_cannot_run() {
    let (mut h, area) = app(shaped(hill, "Grass"), EditorKind::Map, (384.0, 256.0), 2.4, false);
    h.state_mut().tools.river.deepest = 5.0;
    for p in [(230.0, 256.0), (300.0, 256.0), (470.0, 256.0), (560.0, 256.0)] {
        let at = screen(&h, EditorKind::Map, area, p);
        click_on(&mut h, at, PointerButton::Primary);
    }
    settle(&mut h);
    let says = draft(&h).summary(&h.state().tools.river);
    assert!(says.contains("between points 2 and 3") && says.contains("5 at most"), "{says}");
    let revision = h.state().doc.revision;
    key(&mut h, egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().doc.revision == revision && h.state().tools.river_hand.is_some());
    h.state_mut().tools.river.deepest = 24.0;
    settle(&mut h);
    key(&mut h, egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().doc.dimension().rivers.len(), 1, "{:?}", h.state().tools.river_note);
}

/// The first and the last point are pulled wider by their edges with neither
/// picked, past the 64 blocks of a path; the bar warns of a source wider than
/// the rest and says what the river ends in; and it runs on to water.
#[test]
fn its_ends_are_pulled_wide_and_it_runs_on_to_water() {
    for kind in [EditorKind::Map, EditorKind::View3d] {
        // Down to the sea past x = 600.
        let (mut h, area) = app(shaped(|x, z| 92.0 - 0.02 * x + 0.5 * soft(x, z) - (x - 600.0).max(0.0) * 0.8, "Grass"), kind, (384.0, 256.0), 1.6, false);
        for p in [(280.0, 250.0), (380.0, 262.0), (480.0, 250.0)] {
            let at = screen(&h, kind, area, p);
            click_on(&mut h, at, PointerButton::Primary);
            settle(&mut h);
        }
        let says = |h: &App| draft(h).summary(&h.state().tools.river);
        assert!(says(&h).contains("ends in a pond") && !says(&h).contains("source"), "{kind:?}: {}", says(&h));
        // The middle one picked: the ends' handles are there all the same.
        h.state_mut().tools.river_hand.as_mut().unwrap().road.picked = Some(1);
        h.run_steps(2);
        for k in [0usize, 2] {
            let p = draft(&h).road.points[k].at;
            let (middle, aside) = (screen(&h, kind, area, p), screen(&h, kind, area, (p.0, p.1 + 40.0)));
            let d = (aside - middle).normalized();
            let handle = middle + d * 26.0;
            let to = if k == 0 { screen(&h, kind, area, (p.0, p.1 + 48.0)) + d * 10.0 } else { handle + d * 30.0 };
            drag_on(&mut h, handle, to);
            h.run_steps(5);
            settle(&mut h);
            let wide = draft(&h).road.points[k].width.unwrap_or_default();
            assert!(wide > if k == 0 { 64.0 } else { 12.0 }, "{kind:?}: point {k} {wide} wide");
        }
        assert!(draft(&h).road.points[1].width.is_none() && draft(&h).road.points.len() == 3, "{kind:?}");
        assert!(says(&h).contains("wider at its source than below") && draft(&h).plan.trouble.is_empty(), "{kind:?}: {}", says(&h));
        {
            let app = h.state_mut();
            assert_eq!(crate::river_hand::run_on(&app.doc, &mut app.tools), None, "{kind:?}");
        }
        settle(&mut h);
        assert!(draft(&h).road.points.len() == 4 && draft(&h).plan.joins && !says(&h).contains("pond"), "{kind:?}: {}", says(&h));
        key(&mut h, egui::Key::Enter);
        h.run_steps(5);
        assert_eq!(h.state().doc.dimension().rivers.len(), 1, "{kind:?}: {:?}", h.state().tools.river_note);
    }
}

/// The first click of a river on a path built is where the river starts: the
/// Path tool alone takes the path up by it.
#[test]
fn a_river_starts_on_a_path_built() {
    for kind in [EditorKind::Map, EditorKind::View3d] {
        let (mut h, area) = app(shaped(hill, "Grass"), kind, (290.0, 170.0), 2.4, false);
        let path = [(250.0, 170.0), (290.0, 172.0), (330.0, 170.0)];
        {
            let app = h.state_mut();
            app.tools.road_draft = Some(crate::path_draft::RoadDraft::of(path));
            crate::path_draft::build(&mut app.doc, &mut app.tools).expect("built");
        }
        settle(&mut h);
        let built = h.state().doc.dimension().structures.last().expect("a path").clone();
        let own = h.state().tools.road.clone();
        let on = screen(&h, kind, area, path[1]);
        if kind == EditorKind::Map {
            let doc = &h.state().doc;
            let map = &h.state().maps[&area];
            assert_eq!(crate::path_pick::hit(doc, &|p, _| Some(map.screen_of(p.0 as f64, p.1 as f64)), on), Some(built.id), "the click is on the path");
        }
        for (n, p) in [(1, path[1]), (2, (300.0, 200.0))] {
            let at = screen(&h, kind, area, p);
            click_on(&mut h, at, PointerButton::Primary);
            settle(&mut h);
            let q = draft(&h).road.points.last().expect("a point").at;
            assert!(draft(&h).road.points.len() == n && (q.0 - p.0).hypot(q.1 - p.1) < 3.0, "{kind:?}: click {n} at {q:?}");
        }
        let t = &h.state().tools;
        assert!(t.tool == Tool::River && t.road_draft.is_none() && t.road == own, "{kind:?}: the path is left alone");
        assert!(h.state().doc.dimension().structures.iter().any(|s| std::sync::Arc::ptr_eq(s, &built)), "{kind:?}");
    }
}

/// The River tool's three ways, one of them the brush that was a tool of its
/// own: a workspace that had it in hand still opens on it.
#[test]
fn the_river_tool_has_three_ways() {
    assert_eq!(serde_json::from_str::<Tool>("\"Stream\"").unwrap(), Tool::Stream);
    let (mut h, _) = app(shaped(hill, "Grass"), EditorKind::Map, (384.0, 256.0), 2.4, false);
    let pick = |h: &mut App, name: &str| {
        // (The one of the three beside each other.)
        let row = h.get_by_label("Follow the land").rect().center().y;
        h.get_all_by_label(name).find(|n| (n.rect().center().y - row).abs() < 4.0).expect("a way").click();
        h.run_steps(3);
        (h.state().tools.tool, crate::river_hand::active(&h.state().tools))
    };
    assert_eq!(pick(&mut h, "Brush"), (Tool::Stream, false));
    assert_eq!(pick(&mut h, "Follow the land"), (Tool::River, false));
    assert_eq!(pick(&mut h, "Draw"), (Tool::River, true));
    assert_eq!(pick(&mut h, "Brush"), (Tool::Stream, false));
    assert_eq!(pick(&mut h, "Draw"), (Tool::River, true));
}

/// A river saved before there was a way by hand opens in the way it was made
/// and is laid again just the same; and the two ways change into each other
/// with the river in hand.
#[test]
fn rivers_of_before_are_as_they_were() {
    let mut doc = crate::doc::Document::new(shaped(hill, "Grass"), None, 51);
    let mut tools = crate::tools::ToolState::default();
    tools.select(Tool::River);
    tools.river.follow_land = true;
    assert!(crate::tools::start_river(&doc, &mut tools, 250.0, 150.0).is_none());
    tools.river_draft.as_mut().unwrap().layout.end = Some((600.0, 220.0));
    let bare = columns(&doc);
    let settings = tools.river.clone();
    tools.river_draft.as_mut().unwrap().finish(&doc, &settings);
    let found = tools.river_draft.as_ref().unwrap().found();
    crate::tools::dig_draft(&mut doc, &mut tools);
    // As a map of then has it.
    {
        let made = doc.dimension_mut().rivers.last_mut().expect("dug");
        let mut old = (**made).clone();
        let kept = old.settings["settings"].as_object_mut().unwrap();
        for new in ["follow_land", "look", "deepest", "plants", "rocks", "islands"] {
            assert!(kept.remove(new).is_some());
        }
        *made = std::sync::Arc::new(old);
    }
    let was = columns(&doc);
    tools.river = Default::default();
    let mid = { let c = &doc.dimension().rivers[0].course; c[c.len() / 2] };
    assert!(crate::tools::take_up_river(&doc, &mut tools, mid, 2.0) && tools.river_draft.is_some() && tools.river_hand.is_none() && tools.river.follow_land);
    {
        let mut draft = tools.river_draft.clone().unwrap();
        let without = draft.base(&doc).expect("the map without it");
        let mut without = crate::doc::Document::new((*without).clone(), None, 51);
        without.dim = 0;
        assert!(columns(&without) == bare, "taken off, the land is as it was");
        assert_eq!(format!("{:?}", tools.river), format!("{settings:?}"));
        draft.finish(&doc, &tools.river);
        let again = draft.found();
        let differs = again.found.iter().zip(&found.found).position(|(a, b)| a != b);
        assert!(again.pins == found.pins && differs.is_none() && again.found.len() == found.found.len() && again.wide == found.wide && again.pond == found.pond && again.to_sea == found.to_sea, "{:?} {:?} of {} {}, wide {:?} {:?}, {differs:?}", again.pins, found.pins, again.found.len(), found.found.len(), again.wide, found.wide);
    }
    crate::tools::dig_draft(&mut doc, &mut tools);
    let now = columns(&doc);
    let changed: Vec<_> = was.iter().zip(&now).enumerate().filter(|(_, (a, b))| a != b).collect();
    assert!(changed.is_empty(), "{} columns changed: {:?}", changed.len(), &changed[..changed.len().min(6)]);
    // In hand, from one way to the other and back.
    assert!(crate::tools::take_up_river(&doc, &mut tools, mid, 2.0));
    crate::river_hand::change_way(&doc, &mut tools, false);
    let hand = tools.river_hand.as_ref().expect("by hand now");
    assert!(hand.editing.is_some() && hand.road.points.len() >= 2 && tools.river_draft.is_none());
    crate::river_hand::change_way(&doc, &mut tools, true);
    assert!(tools.river_draft.as_ref().is_some_and(|d| d.editing.is_some() && d.layout.end.is_some()) && tools.river_hand.is_none());
}

// ------------------------------------------------------------- pictures --

fn pictures() -> Option<PathBuf> {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("riviere"))?;
    std::fs::create_dir_all(&dir).unwrap();
    (!massif_assets::find_jars().is_empty()).then_some(dir)
}

fn save(h: &mut App, dir: &std::path::Path, name: &str) {
    h.run_steps(4);
    h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
}

/// The tool in hand on the map and in 3D, and where it cannot run.
#[test]
fn pictures_of_the_tool_in_hand() {
    let Some(dir) = pictures() else { return };
    for (kind, name) in [(EditorKind::Map, "tool-map"), (EditorKind::View3d, "tool-3d")] {
        let (mut h, area) = app(shaped(hill, "Grass"), kind, (400.0, 190.0), 3.0, true);
        for p in [(270.0, 130.0), (350.0, 205.0), (430.0, 150.0), (520.0, 215.0)] {
            let at = screen(&h, kind, area, p);
            click_on(&mut h, at, PointerButton::Primary);
            settle(&mut h);
        }
        let at = screen(&h, kind, area, (350.0, 205.0));
        click_on(&mut h, at, PointerButton::Primary);
        settle(&mut h);
        save(&mut h, &dir, name);
        // Pulled: the line alone, as it is while the hand moves.
        if kind == EditorKind::Map {
            h.state_mut().tools.river.deepest = 6.0;
            let at = screen(&h, kind, area, (430.0, 150.0));
            let to = screen(&h, kind, area, (400.0, 262.0));
            drag_on(&mut h, at, to);
            settle(&mut h);
            save(&mut h, &dir, "tool-too-deep");
        }
        // The looks to choose from.
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Look: Meadow").click();
        h.run_steps(8);
        save(&mut h, &dir, &format!("{name}-looks"));
    }
}

/// A river laid straight in a map, its points given.
fn laid(world: &mut World, points: &[(f32, f32, Option<f32>)], settings: crate::tools::RiverSettings, cat: Option<&massif_assets::Catalogue>) -> massif_core::hydro::hand::Plan {
    let points = points.iter().map(|p| PathPoint { width: p.2, ..PathPoint::new((p.0, p.1)) }).collect();
    let mut history = massif_core::history::History::new(2);
    history.begin("River", 0);
    let plan = Laid { points, settings, editing: None }.lay(&mut history, world, 0, cat);
    history.commit();
    plan.expect("it can run there")
}

/// One app filled by the 3D view, the game's textures on it.
fn scene() -> App {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(vec2(1920.0, 1080.0));
    h.run_steps(3);
    textured(&mut h);
    let app = h.state_mut();
    let id = *app.maps.keys().next().expect("a map area");
    app.layout.current_mut().root.set_editor(id, EditorKind::View3d);
    app.layout.current_mut().maximized = Some(id);
    h.run_steps(3);
    h
}

fn put(h: &mut App, world: World) {
    let app = h.state_mut();
    app.doc = crate::doc::Document::new(world, None, 51);
    app.map_cache.invalidate_all();
    app.view3d.invalidate_all();
    for v in &mut app.extra3d {
        v.invalidate_all();
    }
    let areas: Vec<_> = app.slots3d.keys().copied().collect();
    for id in areas {
        app.slot3d(id).invalidate_all();
        app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
        app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
    }
    h.run_steps(3);
}

/// Trees of `kinds` here and there, in woods away from `line`.
fn wooded(world: &mut World, kinds: &[&str], line: &[(f32, f32)], every: usize) {
    let reg = &mut world.registry;
    let first = reg.objects.len() as u32;
    for k in 0..3 * kinds.len() {
        let sp = massif_core::species::find(&[], kinds[k % kinds.len()]).expect("a species");
        reg.objects.push(sp.grow(&massif_core::species::Origin { species: sp.id.clone(), variant: 0, scale: 0.8 + 0.15 * (k % 3) as f32, shrink: 1.0, seed: k as u64 + 1 }));
    }
    let all: Vec<u32> = (0..3 * kinds.len() as u32).map(|k| first + k).collect();
    let layer = massif_core::objects::ObjectLayerDef::new("Woods", &all, reg);
    let layer = reg.add_object_layer(layer);
    let draw = |x: i32, z: i32, salt: u64| (massif_core::compose::hash2(x, z, salt) % 1000) as f32 / 1000.0;
    let mut trees = Vec::new();
    for (i, j) in (0..768 / every as i32).flat_map(|i| (0..512 / every as i32).map(move |j| (i, j))) {
        let e = every as f32;
        let (x, z) = ((i as f32 + draw(i, j, 1)) * e, (j as f32 + draw(i, j, 2)) * e);
        let away = line.windows(2).map(|w| {
            let (u, v) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let t = (((x - w[0].0) * u + (z - w[0].1) * v) / (u * u + v * v)).clamp(0.0, 1.0);
            (x - w[0].0 - t * u).hypot(z - w[0].1 - t * v)
        }).fold(f32::MAX, f32::min);
        let wood = (x * 0.043 + 2.0 * (z * 0.021).sin()).sin() + (z * 0.057 + (x * 0.03).cos()).cos();
        if away < 12.0 || draw(i, j, 3) > 0.16 + 0.5 * wood.max(0.0) + if away > 45.0 { 0.3 } else { 0.0 } {
            continue;
        }
        trees.push(massif_core::forest::Tree { x: x as i32, z: z as i32, object: all[(draw(i, j, 4) * all.len() as f32) as usize], layer, turn: (draw(i, j, 5) * 4.0) as u8, mirror: false });
    }
    world.dims[0].forest = std::sync::Arc::new(massif_core::forest::Forest::new(trees));
}

const BENDS: [(f32, f32, Option<f32>); 5] = [(262.0, 222.0, None), (322.0, 274.0, None), (385.0, 218.0, None), (440.0, 272.0, None), (505.0, 232.0, None)];

/// A valley down to the east, its sides `rise` high.
fn valley(x: f32, z: f32, rise: f32) -> f32 {
    let off = ((z - 246.0).abs() - 34.0).max(0.0) / 60.0;
    let t = off.min(1.0);
    84.0 - 0.02 * x + soft(x, z) + rise * t * t * (3.0 - 2.0 * t) * (1.0 + 0.35 * (x * 0.03 + z * 0.012).sin())
}

#[test]
fn pictures_of_each_look() {
    let Some(dir) = pictures() else { return };
    let only = std::env::var("MASSIF_RIVER_LOOKS").ok();
    for look in looks().iter().filter(|l| only.as_ref().is_none_or(|o| o.split(',').any(|o| o == l.id))) {
        let mut h = scene();
        let cat = h.state().blocks.catalogue.clone();
        let (ground, trees, every, rise): (_, &[&str], _, _) = match look.id {
            "oasis" => ("Sand", &["palm"], 18, 16.0),
            "snow" => ("Snow", &["spruce"], 9, 26.0),
            "torrent" => ("Grass", &["spruce"], 9, 44.0),
            "forest" => ("Grass", &["oak", "spruce", "birch"], 7, 18.0),
            "gravel" => ("Grass", &["spruce", "birch"], 11, 30.0),
            "marsh" => ("Grass", &["willow", "oak"], 13, 6.0),
            _ => ("Grass", &["oak", "birch"], 14, 16.0),
        };
        let steep = if look.id == "torrent" { 0.15 } else { 0.0 };
        let mut world = shaped(|x, z| valley(x, z, rise) + steep * (450.0 - x), ground);
        wooded(&mut world, trees, &BENDS.map(|p| (p.0, p.1)), every);
        let set = crate::tools::RiverSettings { width: match look.id { "torrent" => 7.0, "canal" => 8.0, "marsh" | "gravel" => 13.0, _ => 10.0 }, look: look.id.into(), islands: if look.islands > 0.0 { 1.0 } else { 0.0 }, plants: 0.6, ..Default::default() };
        let plan = laid(&mut world, &BENDS, set, cat.as_deref());
        let bend = plan.net.rivers[0].knots.iter().map(|k| k.bend.abs()).fold(0.0f32, f32::max);
        eprintln!("{}: {} falls, {:?}, bends {bend:.2}, {} blocks", look.id, plan.falls, plan.levels, world.dims[0].structures.iter().map(|s| s.sections.iter().map(|x| x.blocks.len()).sum::<usize>()).sum::<usize>());
        put(&mut h, world);
        shot_over(&mut h, &dir, &format!("look-{}", look.id), (385.0, 240.0), 1.0, 1.25, 0.36, 74.0);
        shot_over(&mut h, &dir, &format!("look-{}-high", look.id), (385.0, 246.0), 1.0, 0.3, 0.75, 95.0);
    }
}

/// How a river starts, and how it ends in a lake, in the sea and in another
/// river; and one made wider at a point.
#[test]
fn pictures_of_its_ends() {
    let Some(dir) = pictures() else { return };
    let only = std::env::var("MASSIF_RIVER_ENDS").ok();
    let set = crate::tools::RiverSettings { width: 9.0, plants: 0.6, ..Default::default() };
    let wide = [(250.0, 230.0, None), (320.0, 262.0, None), (385.0, 232.0, Some(24.0)), (450.0, 258.0, None), (520.0, 236.0, None)];
    for name in ["spring", "lake", "sea", "river", "wide"] {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let mut h = scene();
        let cat = h.state().blocks.catalogue.clone();
        let shore = |x: f32, z: f32| match name {
            "lake" => -9.0 * (1.0 - ((x - 440.0).hypot((z - 246.0) * 0.8) / 46.0).powi(4)).clamp(0.0, 1.0).sqrt(),
            "sea" => (-0.0016 * (x - 330.0).max(0.0).powi(2)).max(-24.0) - 8.0,
            _ => 0.0,
        };
        let mut world = shaped(|x, z| valley(x, z, 16.0) + shore(x, z), "Grass");
        if name == "lake" {
            for pos in BlockRect::new(0, 0, 768, 512).tiles() {
                let r = pos.rect();
                let t = world.dims[0].ground_mut().tile_mut(pos).unwrap();
                for (x, z) in (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))) {
                    let i = massif_core::coords::local_index(x, z);
                    if (x as f32 - 440.0).hypot(z as f32 - 246.0) < 70.0 && t.top.get(i) < 71.5 {
                        t.fluid.set(i, 72);
                        t.cover.set(i, 0);
                    }
                }
            }
        }
        let line: Vec<(f32, f32, Option<f32>)> = match name {
            "spring" => vec![(360.0, 226.0, None), (400.0, 262.0, None), (450.0, 236.0, None), (520.0, 250.0, None)],
            "lake" => vec![(262.0, 222.0, None), (330.0, 266.0, None), (400.0, 240.0, None)],
            "sea" => vec![(262.0, 222.0, None), (320.0, 270.0, None), (400.0, 236.0, None), (450.0, 246.0, None)],
            _ => wide.iter().map(|p| (p.0, p.1, if name == "wide" { p.2 } else { None })).collect(),
        };
        wooded(&mut world, &["oak", "birch"], &line.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), 14);
        let plan = laid(&mut world, &line, set.clone(), cat.as_deref());
        eprintln!("{name}: {:?}, joins {}", plan.levels, plan.joins);
        if name == "river" {
            // One that runs into it.
            let plan = laid(&mut world, &[(330.0, 320.0, None), (362.0, 290.0, None), (385.0, 244.0, None)], crate::tools::RiverSettings { width: 6.0, ..set.clone() }, cat.as_deref());
            eprintln!("river: {:?}, joins {}", plan.levels, plan.joins);
        }
        let held = massif_core::water::check(&world.dims[0]);
        assert_eq!((held.spills, held.floating), (0, 0), "{name}: {held:?}");
        put(&mut h, world);
        let (at, yaw, pitch, far) = match name {
            "spring" => ((374.0, 238.0), 1.0, 0.42, 44.0),
            "lake" => ((402.0, 242.0), 0.6, 0.45, 80.0),
            "sea" => ((400.0, 242.0), 0.6, 0.45, 90.0),
            "river" => ((382.0, 246.0), 0.5, 0.5, 62.0),
            _ => ((385.0, 244.0), 0.4, 0.55, 95.0),
        };
        shot_over(&mut h, &dir, &format!("end-{name}"), at, 1.0, yaw, pitch, far);
    }
    if only.is_some() {
        return;
    }
    // A point of it made wider in the tool, on the map.
    let (mut h, area) = app(shaped(|x, z| valley(x, z, 16.0), "Grass"), EditorKind::Map, (385.0, 246.0), 3.0, true);
    for p in wide {
        let at = screen(&h, EditorKind::Map, area, (p.0, p.1));
        click_on(&mut h, at, PointerButton::Primary);
    }
    let at = screen(&h, EditorKind::Map, area, (385.0, 232.0));
    click_on(&mut h, at, PointerButton::Primary);
    settle(&mut h);
    h.state_mut().tools.river_hand.as_mut().unwrap().road.points[2].width = Some(24.0);
    turn_wheel(&mut h, 40.0);
    settle(&mut h);
    save(&mut h, &dir, "tool-wide");
}

/// A wide and deep river from under its surface and from above, and its ends
/// on dry land.
#[test]
fn pictures_of_wide_rivers_and_dry_ends() {
    let Some(dir) = pictures() else { return };
    let only = std::env::var("MASSIF_RIVER_WIDE").ok();
    let tag = std::env::var("MASSIF_RIVER_TAG").unwrap_or_default();
    let flat = |x: f32, z: f32| 90.0 - 0.012 * x + 0.6 * soft(x, z);
    for (name, look, width) in [("deep", "forest", 64.0), ("deep-meadow", "meadow", 64.0), ("pond", "meadow", 60.0), ("pond-small", "forest", 12.0), ("marsh", "marsh", 26.0), ("gravel", "gravel", 40.0), ("source", "meadow", 14.0), ("great", "meadow", 200.0)] {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let mut h = scene();
        let cat = h.state().blocks.catalogue.clone();
        let mut world = shaped(flat, "Grass");
        let line: Vec<(f32, f32, Option<f32>)> = match name {
            "deep" | "deep-meadow" => vec![(60.0, 230.0, None), (270.0, 275.0, None), (460.0, 235.0, None), (700.0, 260.0, None)],
            "great" => vec![(20.0, 250.0, None), (384.0, 262.0, None), (750.0, 250.0, None)],
            "source" => vec![(300.0, 246.0, Some(44.0)), (380.0, 262.0, None), (470.0, 236.0, None), (600.0, 250.0, None)],
            _ => vec![(120.0, 230.0, None), (260.0, 268.0, None), (400.0, 246.0, None)],
        };
        wooded(&mut world, &["oak", "birch"], &line.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), 13);
        let set = crate::tools::RiverSettings { width, depth: crate::river_hand::depth_for(width), look: look.into(), plants: 0.6, ..Default::default() };
        let plan = laid(&mut world, &line, set, cat.as_deref());
        eprintln!("{name}: {:?}, {:?}", plan.levels, plan.ends);
        put(&mut h, world);
        let name = format!("{name}{tag}");
        if name.starts_with("deep") || name.starts_with("great") {
            shot_over(&mut h, &dir, &name, (384.0, 256.0), 1.0, 0.5, 0.75, if width > 100.0 { 260.0 } else { 95.0 });
            shot_over(&mut h, &dir, &format!("{name}-near"), (372.0, 256.0), -3.0, 0.9, 0.3, 34.0);
        } else {
            let far = (2.4 * width).clamp(52.0, 130.0) * if name.starts_with("source") { 1.6 } else { 1.0 };
            let at = if name.starts_with("source") { (320.0, 250.0) } else { (392.0, 248.0) };
            shot_over(&mut h, &dir, &format!("dry-{name}"), at, 1.0, 0.5, 0.7, far);
        }
    }
}

/// One line bent three ways through a hill, and a fall.
#[test]
fn pictures_of_a_hill_and_of_a_fall() {
    let Some(dir) = pictures() else { return };
    for (name, middle) in [("hill-round", (380.0, 150.0)), ("hill-side", (384.0, 205.0)), ("hill-through", (384.0, 258.0))] {
        let mut h = scene();
        let cat = h.state().blocks.catalogue.clone();
        let mut world = shaped(|x, z| hill(x, z) + 9.0 * (-(((x - 384.0) / 44.0).powi(2) + ((z - 256.0) / 50.0).powi(2))).exp(), "Grass");
        wooded(&mut world, &["oak", "birch"], &[(250.0, 250.0), middle, (520.0, 250.0)], 15);
        let set = crate::tools::RiverSettings { width: 9.0, deepest: 30.0, ..Default::default() };
        let plan = laid(&mut world, &[(250.0, 250.0, None), (middle.0, middle.1, None), (520.0, 250.0, None)], set, cat.as_deref());
        eprintln!("{name}: cut {:.0} deep, {:?}", plan.cut, plan.levels);
        put(&mut h, world);
        shot_over(&mut h, &dir, name, (384.0, 218.0), 4.0, 0.7, 0.62, 128.0);
    }
    let mut h = scene();
    let cat = h.state().blocks.catalogue.clone();
    let mut world = shaped(|x, z| 78.0 + soft(x, z) + 20.0 / (1.0 + ((x - 384.0 - 6.0 * (z * 0.05).sin()) / 2.5).exp()), "Grass");
    wooded(&mut world, &["spruce", "oak"], &[(270.0, 230.0), (350.0, 262.0), (420.0, 246.0), (500.0, 270.0)], 10);
    let set = crate::tools::RiverSettings { width: 9.0, look: "forest".into(), ..Default::default() };
    let plan = laid(&mut world, &[(270.0, 230.0, None), (350.0, 262.0, None), (420.0, 246.0, Some(14.0)), (500.0, 270.0, None)], set, cat.as_deref());
    eprintln!("fall: {} falls, the highest {}, {:?}", plan.falls, plan.highest, plan.levels);
    put(&mut h, world);
    shot_over(&mut h, &dir, "fall", (392.0, 252.0), 6.0, 1.2, 0.4, 62.0);
}

/// Water going down, from over it and from its shore: a fall, a stream
/// stepping down a slope, and the steps of a wide river, near and far.
#[test]
fn pictures_of_water_going_down() {
    let Some(dir) = pictures() else { return };
    // (The tracer's shaders as they are saved, without a build.)
    if let Some(shaders) = std::env::var_os("MASSIF_RIVER_SHADERS") {
        massif_render::shaders::read_from(shaders.into());
    }
    let tag = std::env::var("MASSIF_RIVER_TAG").unwrap_or_default();
    let (only, render) = (std::env::var("MASSIF_RIVER_WIDE").ok(), std::env::var_os("MASSIF_RIVER_RENDER").is_some());
    for name in ["fall", "stream", "small", "broad", "wide", "great"] {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let mut h = scene();
        let cat = h.state().blocks.catalogue.clone();
        let mut world = shaped(
            |x, z| match name {
                "fall" => 78.0 + soft(x, z) + 20.0 / (1.0 + ((x - 384.0 - 6.0 * (z * 0.05).sin()) / 2.5).exp()),
                "stream" => 92.0 - 0.07 * (x - 270.0) + soft(x, z),
                _ => 90.0 - 0.012 * x + 0.6 * soft(x, z),
            },
            "Grass",
        );
        let (width, line): (f32, &[(f32, f32)]) = match name {
            "small" | "broad" | "wide" | "great" => (match name { "small" => 12.0, "broad" => 40.0, "wide" => 64.0, _ => 200.0 }, &[(60.0, 230.0), (270.0, 275.0), (460.0, 235.0), (700.0, 260.0)]),
            "fall" => (12.0, &[(270.0, 230.0), (350.0, 262.0), (420.0, 246.0), (500.0, 270.0)]),
            _ => (6.0, &[(270.0, 230.0), (350.0, 262.0), (420.0, 246.0), (500.0, 270.0)]),
        };
        wooded(&mut world, &["oak", "birch"], line, 12);
        let set = crate::tools::RiverSettings { width, depth: crate::river_hand::depth_for(width), look: "forest".into(), ..Default::default() };
        laid(&mut world, &line.iter().map(|p| (p.0, p.1, None)).collect::<Vec<_>>(), set, cat.as_deref());
        // The middle of the step nearest the middle of the map.
        let mut steps: HashMap<i16, (f64, f64, f64)> = HashMap::new();
        let level = world.dims[0].ground();
        for pos in level.positions() {
            let (t, r) = (level.view(pos).unwrap(), pos.rect());
            for (x, z) in (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))) {
                let i = massif_core::coords::local_index(x, z);
                let f = t.fluid.get(i);
                let below = |x: i32, z: i32| level.view(massif_core::TilePos::containing(x, z)).is_some_and(|t| t.fluid.get(massif_core::coords::local_index(x, z)) == f - 1);
                if f != massif_core::tile::NO_FLUID && (below(x + 1, z) || below(x, z + 1) || below(x, z - 1)) {
                    let s = steps.entry(f).or_default();
                    *s = (s.0 + x as f64, s.1 + z as f64, s.2 + 1.0);
                }
            }
        }
        let step = steps.values().map(|s| (s.0 / s.2, s.1 / s.2)).min_by_key(|s| (s.0 - 384.0).abs() as i64);
        eprintln!("{name}: steps {steps:?}, near {step:?}");
        put(&mut h, world);
        let far = if name == "stream" { 26.0 } else { 40.0 };
        for (view, lift, pitch, k) in [("above", 0.0, 0.95, 1.2), ("shore", 1.0, 0.13, 1.0), ("shore-far", 2.0, 0.09, 2.6)] {
            shot_over(&mut h, &dir, &format!("down-{name}-{view}{tag}"), (394.0, 252.0), lift, 1.45, pitch, far * k);
        }
        // (Elsewhere for a picture of it before: `x,z`.)
        let told = std::env::var("MASSIF_RIVER_AT").ok().and_then(|p| p.split_once(',').map(|(x, z)| (x.parse().unwrap(), z.parse().unwrap())));
        let Some(step) = told.or(step) else { continue };
        let k = (width as f64 / 12.0).sqrt().max(1.0) as f32;
        for (view, lift, yaw, pitch, far) in [("step-above", 0.0, 1.2, 0.9, 26.0 * k), ("step-shore", 1.0, 0.6, 0.3, 20.0 * k), ("step-low", 1.0, 1.45, 0.16, 24.0 * k)] {
            shot_over(&mut h, &dir, &format!("down-{name}-{view}{tag}"), step, lift, yaw, pitch, far);
        }
        if !render {
            continue;
        }
        h.state_mut().layout.current_mut().maximized = None;
        h.state_mut().layout.show_side(crate::layout::Side::Render);
        h.run_steps(3);
        // (By its water: its bed is not as high before as after.)
        let y = {
            let (x, z) = (step.0 as i32, step.1 as i32);
            let t = h.state().doc.dimension().ground().view(massif_core::TilePos::containing(x, z)).unwrap();
            t.fluid.get(massif_core::coords::local_index(x, z)) as f64
        };
        let k = k as f64;
        h.state_mut().render_side.set_view([step.0 + 15.0 * k, y + 7.0 * k, step.1 + 9.0 * k], [step.0 - 2.0, y + 0.5, step.1]);
        h.state_mut().render_side.set_look(|_| {}, 10.0, 55.0);
        let started = std::time::Instant::now();
        while h.state().render_side.building() && started.elapsed().as_secs() < 300 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let out = dir.join(format!("down-{name}-render{tag}.png"));
        let _ = std::fs::remove_file(&out);
        h.state_mut().render_side.save_still(out, [1600, 900], 64);
        let started = std::time::Instant::now();
        while h.state().render_side.saving() && started.elapsed().as_secs() < 300 {
            h.step();
        }
        eprintln!("{:?}", h.state().render_side.saved());
    }
}

/// The rivers of the graphs one starts from, opened and applied as the user
/// does: where their water steps down the most, from over it.
#[test]
fn pictures_of_the_templates_rivers() {
    let Some(dir) = pictures() else { return };
    let tag = std::env::var("MASSIF_RIVER_TAG").unwrap_or_default();
    let (only, places) = (std::env::var("MASSIF_RIVER_WIDE").ok(), std::env::var("MASSIF_RIVER_AT").unwrap_or_default());
    for (which, name) in ["canyon-country", "river-valley", "alpine-massif"].into_iter().enumerate() {
        if only.as_ref().is_some_and(|o| o != name) {
            continue;
        }
        let json = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../massif-terrain/examples/graphs/{name}.terrain.json"))).unwrap();
        let mut graph = massif_terrain::model::Graph::from_json(&json).unwrap();
        massif_terrain::update::all(&mut graph);
        let mut h = scene();
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 16, tiles_z: 16, landform: massif_core::generate::Landform::Flat, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 9);
        super::apply_rivers_tests::apply(&mut doc, &graph);
        // Every 64 blocks, the levels of water within 48 of it.
        let sea = doc.world.meta.sea_level as i16;
        let mut near: HashMap<(i32, i32), HashMap<i16, usize>> = HashMap::new();
        let level = doc.dimension().ground();
        for pos in level.positions() {
            let (t, r) = (level.view(pos).unwrap(), pos.rect());
            for (x, z) in (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))) {
                let i = massif_core::coords::local_index(x, z);
                let f = t.fluid.get(i);
                if f != NO_FLUID && f != sea && f as f32 > t.top.get(i) + 0.3 {
                    *near.entry((x.div_euclid(96), z.div_euclid(96))).or_default().entry(f).or_default() += 1;
                }
            }
        }
        eprintln!("{name}: {:?}", near.iter().map(|n| (n.0, n.1.values().sum::<usize>())).max_by_key(|n| n.1));
        let place = places.split(';').nth(which).filter(|p| !p.is_empty()).map(|p| p.split_once(',').unwrap()).map(|(x, z)| (x.parse().unwrap(), z.parse().unwrap())).unwrap_or_else(|| {
            let best = near.iter().filter(|n| n.1.values().sum::<usize>() > 300).max_by_key(|n| (n.1.values().filter(|&&c| c > 12).count(), n.0.0)).expect("water").0;
            (best.0 as f64 * 96.0 + 48.0, best.1 as f64 * 96.0 + 48.0)
        });
        eprintln!("{name}: at {place:?}, {} columns of water over the sea", near.values().flat_map(|n| n.values()).sum::<usize>());
        put(&mut h, doc.world.clone());
        shot_over(&mut h, &dir, &format!("template-{name}{tag}"), place, 2.0, 0.8, 0.75, 95.0);
    }
}
