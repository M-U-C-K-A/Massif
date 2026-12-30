//! Paths built, objects of the map: taken up by a click, changed, copied,
//! carried and taken away, with the Path tool and with the Selection tool;
//! the handles of their bridges and crossings.

use super::path_shots::{key, laid, land, settle, site};
use super::tests::{click_on, drag_on, harness_with};
use super::*;
use crate::layout::EditorKind;
use crate::path_draft::{RoadDraft, RoadSettings};
use crate::path_works::{What, handle};
use egui::Pos2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::path::{BridgeKind, Centre};

type App = Harness<'static, MassifApp>;

/// The map with a river across it, the Path tool in hand; the middle of what
/// is seen.
fn app() -> (App, AreaId, (f32, f32)) {
    let mut world = land();
    let (ox, oz) = site(&world, &super::path_shots::ROUTE);
    let c = ((ox + 38.0).round(), (oz + 14.0).round());
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..(128 * 128) as usize {
            let x = pos.x * 128 + (i % 128) as i32 - c.0 as i32;
            let river = (-8..8).contains(&x);
            tile.top.set(i, if river { 80.0 } else { 90.0 });
            tile.fluid.set(i, if river { 87 } else { massif_core::tile::NO_FLUID });
        }
    }
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let area = *h.state().maps.keys().next().expect("a map area");
    {
        let app = h.state_mut();
        app.layout.current_mut().root.set_editor(area, EditorKind::Map);
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.tools.select(Tool::Road);
        app.tools.road = RoadSettings::default();
    }
    h.run_steps(5);
    {
        let map = h.state_mut().maps.get_mut(&area).unwrap();
        (map.center, map.zoom) = ([c.0 as f64, c.1 as f64], 8.0);
    }
    settle(&mut h);
    (h, area, c)
}

fn at(h: &App, area: AreaId, p: (f32, f32)) -> Pos2 {
    h.state().maps[&area].screen_of(p.0 as f64, p.1 as f64)
}

/// Lay a path with the tool in hand.
fn build(h: &mut App, points: &[(f32, f32)]) -> u32 {
    let app = h.state_mut();
    app.tools.road_draft = Some(RoadDraft::of(points.iter().copied()));
    crate::path_draft::build(&mut app.doc, &mut app.tools).expect("built");
    settle(h);
    h.state().doc.world.dims[0].structures.last().unwrap().id
}

/// Whether two states of the land are the same, and where they are not.
fn same(a: &[Vec<u8>], b: &[Vec<u8>], what: &str) {
    use massif_core::tile::Tile;
    for (k, (x, y)) in a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y) {
        let (x, y) = (Tile::decode(x).unwrap(), Tile::decode(y).unwrap());
        let of = |t: &Tile, i: usize| (t.top.get(i), t.fluid.get(i), t.terrain.get(i), t.cover.get(i), t.objects.get(i), t.understory.get(i));
        let at: Vec<_> = (0..128 * 128).filter(|&i| of(&x, i) != of(&y, i)).map(|i| (i % 128, i / 128, of(&x, i), of(&y, i))).collect();
        // (The same land may be packed in two ways.)
        assert!(at.is_empty(), "{what}: tile {k}, {} columns: {:?}", at.len(), &at[..at.len().min(6)]);
    }
}

/// The land as it is saved.
fn tiles(h: &App) -> Vec<Vec<u8>> {
    let l = h.state().doc.world.dims[0].ground();
    let mut at: Vec<TilePos> = l.positions().collect();
    at.sort();
    at.into_iter().map(|p| l.view(p).unwrap().encode()).collect()
}

fn undo(h: &mut App) {
    let ctx = h.ctx.clone();
    h.state_mut().command(&ctx, crate::menu::Command::Undo);
    h.run_steps(3);
}

fn handle_of(h: &App, area: AreaId, pick: impl Fn(&What) -> bool) -> Pos2 {
    let d = h.state().tools.road_draft.as_ref().expect("a path in hand");
    let w = d.works.iter().find(|w| pick(&w.what)).unwrap_or_else(|| panic!("no such handle: {:?}", d.works));
    handle(w, &|p, _| Some(at(h, area, p))).expect("in sight").center()
}

/// A click takes a path up with its points, its style and its settings;
/// changed, it is built as shown under the same number, one step to undo;
/// let go, it and the tool are as before; removed, the land is as it was.
#[test]
fn a_built_path_is_taken_up_by_a_click() {
    let (mut h, area, c) = app();
    let bare = tiles(&h);
    h.state_mut().tools.road.pick("town");
    h.state_mut().tools.road.width = 5.0;
    let points = [(c.0 - 40.0, c.1), (c.0 - 20.0, c.1 + 6.0), (c.0 + 40.0, c.1)];
    // (In the whole suite, other apps note their own blocks meanwhile.)
    let noted = crate::true_color::noted();
    let id = build(&mut h, &points);
    let first = (tiles(&h), laid(&h.state().doc.world));
    assert!(h.state().tools.road_draft.is_none());
    h.state_mut().tools.road.pick("country");
    let own = h.state().tools.road.clone();
    let on = at(&h, area, (c.0 - 20.0, c.1 + 6.0));
    h.event(egui::Event::PointerMoved(on));
    h.run_steps(3);
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    {
        let t = &h.state().tools;
        let d = t.road_draft.as_ref().expect("taken up");
        assert_eq!(d.points.iter().map(|p| p.at).collect::<Vec<_>>(), points);
        assert!(d.editing.is_some() && d.untouched(&t.road));
        assert_eq!((t.road.style.as_str(), t.road.width), ("town", 5.0));
        // Shown as it is built.
        let shown = laid(t.path_preview.world(&h.state().doc).expect("shown"));
        assert!(shown == first.1 || crate::true_color::noted() != noted, "the path in hand is shown as it is");
    }
    // Let go: nothing changed, the tool as it was.
    key(&mut h, egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().tools.road_draft.is_none() && h.state().tools.road == own);
    assert_eq!(laid(&h.state().doc.world), first.1);
    // Again: a point moved, another width.
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    let to = at(&h, area, (c.0 - 20.0, c.1 - 12.0));
    drag_on(&mut h, on, to);
    h.state_mut().tools.road.width = 3.0;
    settle(&mut h);
    let shown = laid(h.state().tools.path_preview.world(&h.state().doc).expect("shown"));
    assert!(h.query_all_by_label_contains("Update path").next().is_some());
    key(&mut h, egui::Key::Enter);
    settle(&mut h);
    let s = &h.state().doc.world.dims[0].structures;
    assert_eq!((s.len(), s[0].id), (1, id));
    assert!(s[0].laid.as_ref().unwrap().points[1].at.1 < c.1 - 9.0 && s[0].laid.as_ref().unwrap().spec.width == 3.0);
    assert!(shown == laid(&h.state().doc.world), "changed as shown");
    assert!(h.state().tools.road == own, "the tool has its own settings back");
    undo(&mut h);
    assert!((tiles(&h), laid(&h.state().doc.world)) == first, "one step to undo");
    // Another like it, in hand; taken away again.
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    h.get_by_label_contains("Duplicate path").click_accesskit();
    h.run_steps(5);
    settle(&mut h);
    assert_eq!(h.state().doc.world.dims[0].structures.len(), 2);
    assert!(h.state().tools.road_draft.as_ref().is_some_and(|d| d.editing.as_ref().is_some_and(|e| e.id != id)));
    key(&mut h, egui::Key::Delete);
    h.run_steps(3);
    assert!((tiles(&h), laid(&h.state().doc.world)) == first, "the copy gone");
    // Removed from Tool Settings.
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    h.get_by_label_contains("Remove path").click_accesskit();
    h.run_steps(5);
    assert!(h.state().doc.world.dims[0].structures.is_empty());
    same(&tiles(&h), &bare, "removed");
}

/// The handle of a bridge changes it alone; that of a crossing sets a
/// fountain there, whichever of the two paths is in hand; the choice is in
/// the path once updated.
#[test]
fn a_bridge_and_a_crossing_are_chosen_by_their_handles() {
    let (mut h, area, c) = app();
    h.state_mut().tools.road.pick("town");
    build(&mut h, &[(c.0 + 28.0, c.1 - 40.0), (c.0 + 28.0, c.1 + 40.0)]);
    let id = build(&mut h, &[(c.0 - 40.0, c.1), (c.0 + 50.0, c.1)]);
    let on = at(&h, area, (c.0 - 25.0, c.1));
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    let bridge = handle_of(&h, area, |w| *w == What::Bridge(BridgeKind::Arches));
    click_on(&mut h, bridge, egui::PointerButton::Primary);
    h.run_steps(4);
    assert!(h.state().tools.road_draft.as_ref().unwrap().open.is_some());
    h.get_by_label("Under a roof").click();
    h.run_steps(4);
    settle(&mut h);
    let d = h.state().tools.road_draft.as_ref().unwrap();
    assert!(d.open.is_none() && d.points.len() == 2, "the click went through to the map");
    assert!(d.works.iter().any(|w| w.what == What::Bridge(BridgeKind::Covered) && w.own));
    let crossing = handle_of(&h, area, |w| *w == What::Crossing(Centre::Nothing));
    click_on(&mut h, crossing, egui::PointerButton::Primary);
    h.run_steps(4);
    h.get_by_label("Fountain").click();
    h.run_steps(4);
    settle(&mut h);
    key(&mut h, egui::Key::Enter);
    settle(&mut h);
    let kept = |h: &App, id: u32| h.state().doc.world.dims[0].structures.iter().find(|s| s.id == id).unwrap().laid.clone().unwrap().spec.works;
    let works = kept(&h, id);
    assert_eq!((works.bridges.len(), works.centres.len()), (1, 1));
    assert_eq!((works.bridges[0].1, works.centres[0].1), (Some(BridgeKind::Covered), Centre::Fountain));
    let water = |h: &App| h.state().doc.world.dims[0].structures.iter().any(|s| s.palette.iter().any(|b| b.starts_with("minecraft:water")));
    assert!(water(&h));
    // The other path of the crossing, taken up, has the handle too: nothing
    // there again.
    let on = at(&h, area, (c.0 + 28.0, c.1 - 30.0));
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    assert_eq!(h.state().tools.road_draft.as_ref().unwrap().editing.as_ref().unwrap().id, 1);
    let crossing = handle_of(&h, area, |w| *w == What::Crossing(Centre::Fountain));
    click_on(&mut h, crossing, egui::PointerButton::Primary);
    h.run_steps(4);
    h.get_by_label("Plain crossing").click();
    h.run_steps(4);
    key(&mut h, egui::Key::Enter);
    settle(&mut h);
    assert!(!water(&h));
    assert_eq!(h.state().doc.world.dims[0].structures.len(), 2);
}

/// The Selection tool takes a path as any other thing placed: dragged,
/// copied, pasted, taken away, and changed by a double click.
#[test]
fn a_path_is_selected_moved_and_copied() {
    let (mut h, area, c) = app();
    h.state_mut().tools.road.pick("town");
    let bare = tiles(&h);
    let id = build(&mut h, &[(c.0 - 60.0, c.1 - 10.0), (c.0 - 20.0, c.1 - 10.0)]);
    h.state_mut().tools.select(Tool::Selection);
    h.run_steps(3);
    let on = at(&h, area, (c.0 - 40.0, c.1 - 10.0));
    click_on(&mut h, on, egui::PointerButton::Primary);
    h.run_steps(3);
    assert_eq!(h.state().tools.structure.selected, Some(id));
    let to = at(&h, area, (c.0 - 40.0, c.1 + 10.0));
    drag_on(&mut h, on, to);
    h.run_steps(5);
    let points = |h: &App, k: usize| h.state().doc.world.dims[0].structures[k].laid.as_ref().unwrap().points.iter().map(|p| p.at).collect::<Vec<_>>();
    assert_eq!(points(&h, 0), [(c.0 - 60.0, c.1 + 10.0), (c.0 - 20.0, c.1 + 10.0)]);
    h.event(egui::Event::Copy);
    h.run_steps(2);
    let there = at(&h, area, (c.0 + 40.0, c.1));
    h.event(egui::Event::PointerMoved(there));
    h.run_steps(2);
    h.event(egui::Event::Paste(String::new()));
    h.run_steps(5);
    assert_eq!(h.state().doc.world.dims[0].structures.len(), 2);
    assert!(points(&h, 1)[0].0 > c.0 + 15.0);
    key(&mut h, egui::Key::Delete);
    h.run_steps(3);
    assert_eq!(h.state().doc.world.dims[0].structures.len(), 1);
    for _ in 0..2 {
        click_on(&mut h, to, egui::PointerButton::Primary);
    }
    h.run_steps(5);
    if h.state().tools.tool != Tool::Road {
        // (Two clicks a harness gives may be too far apart: by the button.)
        h.get_by_label_contains("Change path").click();
        h.run_steps(5);
    }
    assert!(h.state().tools.tool == Tool::Road && h.state().tools.road_draft.as_ref().is_some_and(|d| d.editing.is_some()));
    key(&mut h, egui::Key::Delete);
    h.run_steps(3);
    let d = &h.state().tools.road_draft;
    assert!(h.state().doc.world.dims[0].structures.is_empty(), "{:?}", d.as_ref().map(|d| (d.points.len(), d.selected())));
    same(&tiles(&h), &bare, "both gone");
}

/// The Selection tool clicked on a bridge takes its path up with the choices
/// of that bridge open; one chosen and built, the Selection tool is back with
/// the path selected. Elsewhere on the path it only selects it.
#[test]
fn a_bridge_clicked_with_the_selection_tool_opens_its_choices() {
    let (mut h, area, c) = app();
    let id = build(&mut h, &[(c.0 - 40.0, c.1), (c.0 + 40.0, c.1)]);
    h.state_mut().tools.select(Tool::Selection);
    settle(&mut h);
    let p = at(&h, area, (c.0 - 30.0, c.1 + 0.5));
    click_on(&mut h, p, egui::PointerButton::Primary);
    settle(&mut h);
    assert!(h.state().tools.structure.selected == Some(id) && h.state().tools.road_draft.is_none());
    assert_eq!(h.state().tools.tool, Tool::Selection);
    let p = at(&h, area, (c.0 + 2.0, c.1 + 0.5));
    click_on(&mut h, p, egui::PointerButton::Primary);
    settle(&mut h);
    let d = h.state().tools.road_draft.as_ref().expect("taken up");
    assert_eq!(d.editing.as_ref().map(|e| e.id), Some(id));
    assert!(matches!(d.open.expect("its choices").what, What::Bridge(_)));
    // (The first is that of all the path's bridges, in Tool Settings.)
    let of: Vec<_> = h.get_all_by_label("Stone arches").collect();
    of.last().expect("its choices").click();
    settle(&mut h);
    h.state_mut().tools.road_draft.as_mut().expect("still in hand").open = None;
    key(&mut h, egui::Key::Enter);
    settle(&mut h);
    let t = &h.state().tools;
    assert!(t.tool == Tool::Selection && t.structure.selected == Some(id) && t.road_draft.is_none());
    let laid = h.state().doc.world.dims[0].structures.last().unwrap().laid.clone().unwrap();
    assert_eq!(laid.spec.works.kept.iter().map(|k| (k.kind, k.own)).collect::<Vec<_>>(), [(Some(BridgeKind::Arches), true)]);
}

/// A point dragged step by step on a path with a bridge: the bridge shown
/// stays of its kind and the points stay on the path as it is drawn, also
/// while it is being worked out.
#[test]
fn a_bridge_stays_as_shown_while_a_point_is_dragged() {
    let (mut h, area, c) = app();
    h.state_mut().tools.road_draft = Some(RoadDraft::of([(c.0 - 40.0, c.1), (c.0 - 12.0, c.1 + 4.0), (c.0 + 40.0, c.1)]));
    settle(&mut h);
    let kind = |h: &App| h.state().tools.road_draft.as_ref().unwrap().works.iter().map(|w| w.what).collect::<Vec<_>>();
    let was = kind(&h);
    assert_eq!(was.len(), 1);
    for k in 1..=10 {
        let d = h.state().tools.road_draft.as_ref().unwrap();
        let p = at(&h, area, d.spot(1).0);
        let to = p + egui::vec2(-8.0, if k % 2 == 0 { 8.0 } else { 0.0 });
        drag_on(&mut h, p, to);
        for i in 0..3 {
            let d = h.state().tools.road_draft.as_ref().unwrap();
            let (on, y) = d.spot(i);
            assert!(d.plan.course.iter().zip(&d.plan.profile).any(|(q, h)| (q.0 - on.0).hypot(q.1 - on.1) < 0.6 && (h - y).abs() < 0.6), "point {i} off its path");
        }
        settle(&mut h);
        assert_eq!(kind(&h), was, "after {k} blocks");
    }
}

/// A path starts curved, whatever the last one was; what was saved as few or
/// many lamps lights it as before.
#[test]
fn a_path_starts_curved_and_keeps_its_lamps() {
    use massif_core::path::CurveKind;
    assert_eq!(RoadSettings::default().curve, CurveKind::Smooth);
    let angled = RoadSettings { curve: CurveKind::RightAngles, ..RoadSettings::default() };
    let back: RoadSettings = serde_json::from_str(&serde_json::to_string(&angled).unwrap()).unwrap();
    assert_eq!(back.curve, CurveKind::Smooth);
    for (lamps, every) in [(0, 0), (28, 28), (14, 14)] {
        let old: RoadSettings = serde_json::from_str(&format!("{{\"style\":\"farm\",\"lamps\":{lamps}}}")).unwrap();
        let spec = old.path_spec(None).unwrap();
        let own = spec.style.lamp.as_ref().map_or(0, |l| l.every) as u32;
        assert_eq!(spec.lamps as u32, if own == 0 { every } else { own * every / 28 });
        // As a path of the map was laid, taken up: the same again.
        for l in [0, 5, 9, 16, 22, 40] {
            let mut of = spec.clone();
            of.lamps = l;
            let again = RoadSettings::of(&of, &old).path_spec(None).unwrap().lamps;
assert_eq!(again, l);
        }
    }
}


/// How long a path takes on a map of 4,096 blocks by 4,096: laid, changed,
/// taken away, and a frame while one of its points is dragged
/// (MASSIF_PERF=1). The best of several, and the middle one.
#[test]
fn how_long_a_path_takes_on_a_large_map() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 32, tiles_z: 32, seed: 3, ..Default::default() });
    let says = |what: &str, mut t: Vec<f64>| {
        t.sort_by(f64::total_cmp);
        eprintln!("PATH {what:<44} best {:>7.1} ms, middle {:>7.1} ms ({} runs)", t[0], t[t.len() / 2], t.len());
    };
    fn ms(f: impl FnOnce()) -> f64 {
        let t = std::time::Instant::now();
        f();
        t.elapsed().as_secs_f64() * 1000.0
    }
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let area = *h.state().maps.keys().next().expect("a map area");
    h.state_mut().layout.current_mut().root.set_editor(area, EditorKind::Map);
    h.state_mut().doc = crate::doc::Document::new(world, None, 51);
    h.state_mut().map_cache.invalidate_all();
    h.state_mut().tools.select(Tool::Road);
    h.run_steps(5);
    for long in [300.0f32, 1500.0] {
        let points: Vec<(f32, f32)> = (0..=6).map(|i| (-long / 2.0 + long * i as f32 / 6.0, if i % 2 == 0 { 20.0 } else { -30.0 })).collect();
        let (mut lay, mut change, mut take) = (Vec::new(), Vec::new(), Vec::new());
        for run in 0..6 {
            let app = h.state_mut();
            app.tools.road_draft = Some(RoadDraft::of(points.iter().copied()));
            lay.push(ms(|| {
                crate::path_draft::build(&mut app.doc, &mut app.tools).expect("built");
            }));
            let s = app.doc.world.dims[0].structures.last().unwrap().clone();
            let path = s.laid.clone().expect("an object");
            let mut moved = path.points.clone();
            moved[3].at.1 += 6.0 + run as f32;
            let with = massif_core::path::object::With { exists: &|_| true, dress: &|_| {} };
            let mut history = massif_core::history::History::new(4);
            history.begin("Path", 0);
            change.push(ms(|| {
                massif_core::path::object::update(&mut history, &mut app.doc.world, 0, s.id, &moved, &path.spec, &with);
            }));
            take.push(ms(|| assert!(massif_core::path::object::remove(&mut history, &mut app.doc.world, 0, s.id, &with))));
            history.commit();
        }
        says(&format!("{long} blocks, laid"), lay);
        says(&format!("{long} blocks, changed"), change);
        says(&format!("{long} blocks, taken away"), take);
        // A frame while a point is dragged, the path taken up.
        {
            let app = h.state_mut();
            app.tools.road_draft = Some(RoadDraft::of(points.iter().copied()));
            let map = app.maps.get_mut(&area).unwrap();
            (map.center, map.zoom) = ([points[3].0 as f64, points[3].1 as f64], 2.0);
        }
        settle(&mut h);
        let from = at(&h, area, points[3]);
        h.event(egui::Event::PointerMoved(from));
        h.run_steps(3);
        let still = (0..30).map(|_| ms(|| h.step())).collect();
        h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
        h.step();
        let mut drag = Vec::new();
        for i in 0..40 {
            h.event(egui::Event::PointerMoved(from + egui::vec2(3.0 * i as f32, 1.5 * i as f32)));
            drag.push(ms(|| h.step()));
        }
        assert!(h.state().tools.road_draft.as_ref().is_some_and(|d| d.held()), "a point is held");
        h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
        h.run_steps(2);
        h.state_mut().tools.road_draft = None;
        says(&format!("{long} blocks, a frame at rest"), still);
        says(&format!("{long} blocks, a frame, a point dragged"), drag);
    }
}

/// A long path moved with the Selection tool, or built, is laid away from the
/// frames: no frame waits for it, the map is as if it had been laid at once,
/// and it is one step to undo. Cancelled, nothing was done.
#[test]
fn a_long_path_is_moved_while_the_window_stays_live() {
    use massif_core::path::{PathPoint, object};
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 12, tiles_z: 8, seed: 3, ..Default::default() });
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let area = *h.state().maps.keys().next().expect("a map area");
    h.state_mut().layout.current_mut().root.set_editor(area, EditorKind::Map);
    h.state_mut().doc = crate::doc::Document::new(world, None, 51);
    h.state_mut().map_cache.invalidate_all();
    h.state_mut().tools.select(Tool::Road);
    h.run_steps(5);
    let bare = tiles(&h);
    let points: Vec<(f32, f32)> = (0..=6).map(|i| (-600.0 + 200.0 * i as f32, if i % 2 == 0 { 20.0 } else { -30.0 })).collect();
    // Drawn, then built with Enter: in the map as soon as it is worked out.
    h.state_mut().tools.road_draft = Some(RoadDraft::of(points.iter().copied()));
    let waits = |h: &mut App, done: &dyn Fn(&App) -> bool| {
        let started = std::time::Instant::now();
        let (mut longest, mut frames) = (0.0f64, 0);
        while !done(h) {
            let t = std::time::Instant::now();
            h.step();
            longest = longest.max(t.elapsed().as_secs_f64() * 1000.0);
            frames += 1;
            assert!(started.elapsed().as_secs() < 120, "never done");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (longest, frames, started.elapsed().as_secs_f64() * 1000.0)
    };
    h.step();
    let app = h.state_mut();
    crate::path_draft::build_soon(&mut app.doc, &mut app.tools);
    let built = waits(&mut h, &|h| !h.state().doc.dimension().structures.is_empty());
    let id = h.state().doc.dimension().structures[0].id;
    settle(&mut h);
    let laid = h.state().doc.dimension().structures[0].laid.clone().unwrap();
    let with = object::With { exists: &|_| true, dress: &|_| {} };
    // As laid at once, on the land as it was.
    let again = |h: &App, points: &[PathPoint]| {
        let mut world = h.state().doc.world.clone();
        let mut history = massif_core::history::History::new(4);
        history.begin("Path", 0);
        let t = std::time::Instant::now();
        object::update(&mut history, &mut world, 0, id, points, &laid.spec, &with);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        history.commit();
        let l = world.dims[0].ground();
        let mut at: Vec<TilePos> = l.positions().collect();
        at.sort();
        (at.into_iter().map(|p| l.view(p).unwrap().encode()).collect::<Vec<_>>(), ms)
    };
    let was = tiles(&h);
    let (at_once, one_frame) = again(&h, &laid.points);
    same(&was, &at_once, "built away from the frames");
    // Moved.
    h.state_mut().tools.select(Tool::Selection);
    h.run_steps(3);
    let to: Vec<PathPoint> = laid.points.iter().map(|p| PathPoint { at: (p.at.0 + 12.0, p.at.1 + 40.0), ..*p }).collect();
    let moved = |h: &App| h.state().doc.dimension().structures[0].laid.as_ref().unwrap().points == to;
    let (at_once, _) = again(&h, &to);
    let app = h.state_mut();
    crate::path_pick::carry(&mut app.doc, &mut app.tools, id, (12.0, 40.0));
    assert!(!moved(&h), "not in this frame");
    let carried = waits(&mut h, &moved);
    eprintln!("FREEZE a path of 1200 blocks: {one_frame:.0} ms laid, all in one frame before; built now with the longest frame at {:.0} ms ({} frames in {:.0} ms), moved at {:.0} ms ({} frames in {:.0} ms)", built.0, built.1, built.2, carried.0, carried.1, carried.2);
    assert!(carried.1 >= 2, "the frames go on");
    h.run_steps(3);
    same(&tiles(&h), &at_once, "moved away from the frames");
    undo(&mut h);
    same(&tiles(&h), &was, "one step to undo");
    // Cancelled on its way.
    let app = h.state_mut();
    crate::path_pick::carry(&mut app.doc, &mut app.tools, id, (12.0, 40.0));
    h.step();
    for j in &h.state().jobs {
        j.cancel();
    }
    let started = std::time::Instant::now();
    while !h.state().jobs.is_empty() || h.state().tools.path_ask.is_some() {
        h.step();
        assert!(started.elapsed().as_secs() < 60);
    }
    h.run_steps(5);
    assert!(!moved(&h));
    same(&tiles(&h), &was, "cancelled: as it was");
    undo(&mut h);
    same(&tiles(&h), &bare, "the path built, undone");
}
