//! A path wider in some places than in others: its points picked, one or
//! several, made wider by Tool Settings, by the wheel and by the handles of
//! its edges, on the map and in 3D, undone step by step; and, with
//! MASSIF_SNAPSHOT_DIR, pictures of it.

use super::path_shots::{ROUTE, key, laid, land, large, settle, site, textured, turn_wheel};
use super::tests::{click_on, drag_on, harness_with};
use super::view3d_structure_shots::{shapes_house, shot_over};
use super::*;
use crate::layout::EditorKind;
use crate::path_draft::{PAINTED, RoadDraft, RoadHit, RoadSettings, build};
use crate::path_styles as own;
use egui::{Modifiers, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::path::PathPoint;

type App = Harness<'static, MassifApp>;

/// The Path tool in hand over `world`, in a view of `kind`, looking at `at`.
fn app(world: massif_core::World, kind: EditorKind, at: (f64, f64)) -> (App, AreaId) {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    if std::env::var_os("MASSIF_SNAPSHOT_DIR").is_some() && !massif_assets::find_jars().is_empty() {
        textured(&mut h);
    }
    let area = *h.state().maps.keys().next().expect("a map area");
    {
        let app = h.state_mut();
        let mut areas = Vec::new();
        app.layout.current().root.areas(&mut areas);
        for (id, _) in areas.iter().filter(|a| a.1 == EditorKind::BrushSettings) {
            app.layout.current_mut().root.remove(*id);
        }
        app.layout.current_mut().root.set_editor(area, kind);
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools.select(Tool::Road);
        app.tools.road = RoadSettings::default();
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        let doc = &app.doc;
        // (Only where it is the view worked in: the map has a handle where
        // a 3D view looks.)
        for v in std::iter::once(&mut app.view3d).chain(&mut app.extra3d).filter(|_| kind != EditorKind::Map) {
            v.go_to(doc, at.0, at.1, false);
            (v.camera.yaw, v.camera.pitch, v.camera.distance) = (0.3, 0.95, 70.0);
        }
        if let Some(map) = app.maps.get_mut(&area) {
            (map.center, map.zoom) = ([at.0, at.1], 9.0);
        }
    }
    settle(&mut h);
    (h, area)
}

fn draft(h: &App) -> &RoadDraft {
    h.state().tools.road_draft.as_ref().expect("a path being laid out")
}

/// Where a place of the map shows.
fn screen(h: &App, kind: EditorKind, area: AreaId, p: (f32, f32), y: f32) -> Option<Pos2> {
    match kind {
        EditorKind::Map => Some(h.state().maps[&area].screen_of(p.0 as f64, p.1 as f64)),
        _ => large(h.state(), kind, area).seen.expect("the view was drawn").screen(p, y),
    }
}

fn shift_click(h: &mut App, p: Pos2) {
    h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
    h.event(egui::Event::PointerMoved(p));
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT });
        h.step();
    }
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(3);
}

fn widths(h: &App) -> Vec<Option<f32>> {
    draft(h).points.iter().map(|p| p.width).collect()
}

/// A click picks a point and leaves it where it is, Shift + click more of
/// them; Alt and the wheel, a handle dragged and Tool Settings make the way
/// wider there alone; each is undone and done again on its own; it is built
/// as shown.
#[test]
fn a_path_is_made_wider_at_its_points() {
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let world_at = |p: (f32, f32)| (p.0 + ox, p.1 + oz);
    let at = (ox as f64 + 38.0, oz as f64 + 14.0);
    for kind in [EditorKind::Map, EditorKind::View3d] {
        let (mut h, area) = app(base.clone(), kind, at);
        let points = [(10.0, 10.0), (38.0, 14.0), (64.0, 16.0)].map(world_at);
        h.state_mut().tools.road_draft = Some(RoadDraft::of(points));
        settle(&mut h);
        let on = |h: &App, k: usize| { let (at, y) = draft(h).spot(k); screen(h, kind, area, at, y) }.expect("in sight");
        // Picked by a click a few pixels off it, which does not move it.
        let p = on(&h, 1);
        click_on(&mut h, p + egui::vec2(5.0, 4.0), egui::PointerButton::Primary);
        let at = draft(&h).points[1].at;
        assert!((at.0 - points[1].0).hypot(at.1 - points[1].1) < 0.01, "{kind:?}: {at:?}");
        assert_eq!(draft(&h).selected(), [1], "{kind:?}");
        assert!(h.query_by_label("Point 2 of 3").is_some(), "{kind:?}");
        // Alt and the wheel: wider, a step to undo.
        h.event(egui::Event::PointerMoved(p));
        h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
        h.step();
        let view = large(h.state(), EditorKind::View3d, area).camera.distance;
        turn_wheel(&mut h, 80.0);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(20);
        let path = h.state().tools.road.width;
        let turned = draft(&h).points[1].width.expect("a width of its own");
        assert!(turned >= path + 2.0 && turned <= path + 4.0, "{kind:?}: {turned}");
        assert_eq!(draft(&h).points[1].bend, None, "{kind:?}");
        assert_eq!(large(h.state(), EditorKind::View3d, area).camera.distance, view, "{kind:?}");
        settle(&mut h);
        // An edge pulled three blocks out: wider by as much on both sides.
        let edge = |h: &App, k: usize, right: bool| draft(h).edge(&|p, y| screen(h, kind, area, p, y), k, right).expect("a handle");
        let (a, b) = (edge(&h, 1, true), edge(&h, 1, false));
        let on_edge = draft(&h).hit(&|p, y| screen(&h, kind, area, p, y), 0.0, a);
        assert_eq!(on_edge, Some(RoadHit::Edge(1, true)), "{kind:?}");
        drag_on(&mut h, a, a + (a - b) / turned * 3.0);
        h.run_steps(20);
        let pulled = draft(&h).points[1].width.unwrap();
        assert!((pulled - turned - 6.0).abs() <= 2.0, "{kind:?}: from {turned} to {pulled}");
        assert_eq!(draft(&h).points[1].at, points[1], "{kind:?}");
        // Two at once.
        let p = on(&h, 2);
        shift_click(&mut h, p);
        assert_eq!(draft(&h).selected(), [1, 2], "{kind:?}");
        assert!(h.query_by_label("2 points of 3").is_some(), "{kind:?}");
        h.state_mut().tools.road_draft.as_mut().unwrap().widen(Some(9.0));
        h.run_steps(20);
        assert_eq!(widths(&h), [None, Some(9.0), Some(9.0)], "{kind:?}");
        // The path's own width moves the others.
        settle(&mut h);
        let road = &draft(&h).plan;
        assert_eq!((road.half(0, path), road.half(draft(&h).stops[1], path)), (path / 2.0, 4.5), "{kind:?}");
        // Given back the path's.
        h.get_by_label("As wide as the path").click();
        h.run_steps(20);
        assert_eq!(widths(&h), [None; 3], "{kind:?}");
        // Undone one by one, and done again.
        let ctx = h.ctx.clone();
        let steps = [vec![None, Some(9.0), Some(9.0)], vec![None, Some(pulled), None], vec![None, Some(turned), None], vec![None; 3]];
        for want in &steps {
            h.state_mut().command(&ctx, crate::menu::Command::Undo);
            h.run_steps(3);
            assert_eq!(&widths(&h), want, "{kind:?}");
        }
        for want in steps.iter().rev().skip(1) {
            h.state_mut().command(&ctx, crate::menu::Command::Redo);
            h.run_steps(3);
            assert_eq!(&widths(&h), want, "{kind:?}");
        }
        assert!(!h.state().doc.history.can_undo(), "{kind:?}: the map is as it was");
        // A style made since is undone first.
        {
            let app = h.state_mut();
            own::duplicate(&mut app.tools, &mut app.doc);
        }
        h.run_steps(3);
        assert!(h.state().doc.history.can_undo());
        h.state_mut().command(&ctx, crate::menu::Command::Undo);
        h.run_steps(3);
        assert_eq!((h.state().doc.history.can_undo(), widths(&h)), (false, steps[0].clone()), "{kind:?}");
        // Built as shown (unless another test has read other blocks since:
        // they are the same for all the tests of a run).
        let noted = crate::true_color::noted();
        settle(&mut h);
        let shown = laid(h.state().tools.path_preview.world(&h.state().doc).expect("shown"));
        key(&mut h, egui::Key::Enter);
        settle(&mut h);
        assert!(!shown.is_empty() && (shown == laid(&h.state().doc.world) || crate::true_color::noted() != noted), "{kind:?}: built as shown");
    }
}

/// A painted road is as wide as its points say too.
#[test]
fn a_painted_road_is_wider_at_a_point() {
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let (mut h, _) = app(base, EditorKind::Map, (ox as f64 + 38.0, oz as f64 + 14.0));
    let app = h.state_mut();
    app.tools.road = RoadSettings { style: PAINTED.into(), width: 3.0, banks: 2.0, ..RoadSettings::default() };
    let mut d = RoadDraft::of([(0.0, 14.0), (40.0, 14.0), (80.0, 14.0)].map(|p| (p.0 + ox, p.1 + oz)));
    d.points[1].width = Some(11.0);
    app.tools.road_draft = Some(d);
    let before = app.doc.world.clone();
    build(&mut app.doc, &mut app.tools).expect("built");
    let across = |x: f32| {
        let x = (x + ox) as i32;
        (-20..20)
            .filter(|dz| {
                let z = oz as i32 + 14 + dz;
                let of = |w: &massif_core::World| w.dims[0].ground().view(TilePos::containing(x, z)).unwrap().terrain.get(massif_core::coords::local_index(x, z));
                of(&before) != of(&app.doc.world)
            })
            .count()
    };
    assert_eq!((across(2.0), across(40.0), across(77.0)), (3, 11, 3));
}

/// The land levelled round `(x, z)`, eased back over a few blocks.
fn levelled(world: &mut massif_core::World, (cx, cz): (f32, f32)) {
    let at = |w: &massif_core::World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).map(|v| v.top.get(massif_core::coords::local_index(x, z)));
    let level = at(world, cx as i32, cz as i32).expect("on the map").floor();
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..(128 * 128) as usize {
            let (x, z) = ((pos.x * 128 + (i % 128) as i32) as f32 - cx, (pos.z * 128 + (i / 128) as i32) as f32 - cz);
            let t = ((x.hypot(z) - 38.0) / 26.0).clamp(0.0, 1.0);
            if t < 1.0 {
                let was = tile.top.get(i);
                tile.top.set(i, (level + (was - level) * t * t * (3.0 - 2.0 * t)).round());
            }
        }
    }
}

fn point(at: (f32, f32), width: Option<f32>) -> PathPoint {
    PathPoint { width, ..PathPoint::new(at) }
}

/// A path of three widths, narrower between two houses then opening into a
/// square, a square with a street at each side, and
/// the handles in 3D: 1600 × 900, in the game's textures.
#[test]
fn widths_of_a_path_in_pictures() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-widths")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let mut base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let (cx, cz) = (ox + 38.0, oz + 14.0);
    levelled(&mut base, (cx, cz));
    let to = |p: (f32, f32)| (p.0 + cx, p.1 + cz);
    let mut houses = base.clone();
    for (k, x) in [-17, 3].into_iter().enumerate() {
        let mut s = shapes_house(&houses.dims[0], cx as i32 + x, cz as i32 - 6);
        s.id = k as u32 + 1;
        houses.dims[0].structures.push(std::sync::Arc::new(s));
    }
    let three = [((-5.0, -38.0), 5.0), ((0.5, -10.0), 2.0), ((0.5, 6.0), 2.0), ((1.0, 13.0), 5.0), ((1.0, 19.0), 15.0), ((2.0, 29.0), 15.0), ((3.0, 35.0), 5.0), ((8.0, 48.0), 5.0)].map(|(p, w)| point(to(p), Some(w)));
    let square = [((-38.0, 6.0), None), ((-16.0, 1.0), None), ((-8.0, 0.0), Some(17.0)), ((8.0, 0.0), Some(17.0)), ((16.0, -1.0), None), ((38.0, -5.0), None)].map(|(p, w)| point(to(p), w));
    let at = (cx as f64, cz as f64);
    for (name, world, points, style, yaw, distance) in [("1-three-widths", &houses, three.to_vec(), "town", 0.3, 58.0), ("2-square", &base, square.to_vec(), "country", 0.45, 46.0)] {
        let (mut h, area) = app(world.clone(), EditorKind::View3d, at);
        {
            let app = h.state_mut();
            for id in app.slots3d.keys().copied().collect::<Vec<_>>() {
                app.slot3d(id).invalidate_all();
                app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
                app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
            }
            app.tools.road.pick(style);
            app.tools.road.width = 4.0;
            app.tools.road.edges = if style == "town" { 0.0 } else { 0.35 };
            app.tools.road.lights = 0.5;
            let mut d = RoadDraft::of([]);
            d.points = points;
            (d.picked, d.also) = (Some(2), [3].into());
            app.tools.road_draft = Some(d);
        }
        settle(&mut h);
        shot_over(&mut h, &dir, &format!("{name}-handles"), at, 1.0, yaw, 0.75, distance * 1.15);
        // The pointer on a handle: how wide it is there.
        let p = draft(&h).edge(&|p, y| screen(&h, EditorKind::View3d, area, p, y), 2, true).expect("a handle");
        h.event(egui::Event::PointerMoved(p));
        h.run_steps(4);
        h.render().unwrap().save(dir.join(format!("{name}-handle.png"))).unwrap();
        h.event(egui::Event::PointerGone);
        {
            let app = h.state_mut();
            build(&mut app.doc, &mut app.tools).expect("built");
            app.layout.current_mut().maximized = Some(area);
            app.view3d.invalidate_all();
        }
        h.run_steps(4);
        shot_over(&mut h, &dir, name, at, 1.0, yaw, 0.62, distance);
    }
    // On the map: a painted road, its band as wide as it will be.
    let (mut h, _) = app(base, EditorKind::Map, at);
    {
        let app = h.state_mut();
        app.tools.road = RoadSettings { style: PAINTED.into(), width: 4.0, ..RoadSettings::default() };
        let mut d = RoadDraft::of([]);
        d.points = square.to_vec();
        d.picked = Some(2);
        app.tools.road_draft = Some(d);
    }
    settle(&mut h);
    h.render().unwrap().save(dir.join("3-map-painted.png")).unwrap();
}
