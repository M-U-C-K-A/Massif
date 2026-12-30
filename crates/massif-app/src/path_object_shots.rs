//! Pictures of the bridges of a path, of its crossings and of a path taken
//! up again, in the game's textures: 1920 × 1080, written with
//! MASSIF_SNAPSHOT_DIR (needs the game's jar). MASSIF_PATH_SHOTS names those
//! to draw (`arches,fountain,heights,selected`), all by default.

use super::path_shots::{ROUTE, land, settle, site, textured};
use super::tests::{click_on, harness_with};
use super::view3d_structure_shots::shot_over;
use super::*;
use crate::layout::EditorKind;
use crate::path_draft::RoadSettings;
use egui_kittest::Harness;
use massif_core::path::{self, BridgeKind, Centre, CurveKind, PathPoint, PathSpec, object};

type App = Harness<'static, MassifApp>;

/// The 3D view alone, over `world`.
fn app(world: massif_core::World, alone: bool) -> (App, AreaId) {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(3);
    if !massif_assets::find_jars().is_empty() {
        textured(&mut h);
    }
    let area = *h.state().maps.keys().next().expect("a map area");
    {
        let app = h.state_mut();
        app.layout.current_mut().root.set_editor(area, EditorKind::View3d);
        app.layout.current_mut().maximized = alone.then_some(area);
    }
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        for id in app.slots3d.keys().copied().collect::<Vec<_>>() {
            app.slot3d(id).invalidate_all();
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
    }
    h.run_steps(3);
    (h, area)
}

/// What there is to draw, and where, or nothing without the game.
fn asked(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-objects"))?;
    if std::env::var("MASSIF_PATH_SHOTS").is_ok_and(|o| !o.split(',').any(|o| o == name)) {
        return None;
    }
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return None;
    }
    std::fs::create_dir_all(&dir).unwrap();
    Some(dir)
}

/// The land with a river (or a dry ravine) winding from north to south
/// through `(cx, cz)`, `wide` blocks across and `deep` under its banks,
/// these rising gently on both sides.
fn valley(world: &mut massif_core::World, (cx, cz): (f32, f32), wide: f32, deep: f32, dry: bool) -> f32 {
    let at = |w: &massif_core::World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).map(|v| v.top.get(massif_core::coords::local_index(x, z)));
    let level = at(world, cx as i32, cz as i32).expect("on the map").floor().max(70.0);
    let of = |n: &str| world.registry.terrain_by_name(n).map_or(0, |t| t.0);
    let (gravel, stone) = (of("Gravel"), of("Stone"));
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..(128 * 128) as usize {
            let (x, z) = ((pos.x * 128 + (i % 128) as i32) as f32 - cx, (pos.z * 128 + (i / 128) as i32) as f32 - cz);
            // (Straight where the path crosses it.)
            let bend = (z / 34.0).sin() * 9.0 * ((z.abs() - 8.0) / 30.0).clamp(0.0, 1.0);
            let half = wide / 2.0 + (z / 11.0).sin() * 1.2 + (z / 4.3 + 1.0).sin() * 0.5;
            let out = (x - bend).abs() - half;
            let was = tile.top.get(i);
            let t = ((out - 14.0) / 44.0).clamp(0.0, 1.0);
            let s = t * t * (3.0 - 2.0 * t);
            let bank = level + (x * 0.13 + z * 0.09).sin() * 0.7;
            let mut top = bank + (was - bank) * s;
            if out < 0.0 {
                let into = (-out / if dry { 3.5 } else { 5.0 }).min(1.0);
                top = level - if dry { deep * into.powf(0.6) } else { 1.0 + (deep - 1.0) * into };
                tile.terrain.set(i, if dry { stone } else { gravel });
                tile.cover.set(i, 0);
            } else if out < 3.0 && !dry {
                top -= (3.0 - out) * 0.35;
            }
            tile.top.set(i, massif_core::codec::snap_height(top));
            tile.fluid.set(i, if out < 0.0 && !dry { level as i16 - 1 } else { massif_core::tile::NO_FLUID });
        }
    }
    level
}

fn spec(style: &str, width: f32) -> PathSpec {
    let style = path::style(style).expect("a style");
    PathSpec { style: style.resolved(&|b| known(b)), width, curve: CurveKind::Smooth, edges: style.edges.min(0.5), decoration: 0.6, lamps: 22, bridges: true, avoid_trees: true, banks: 5.0, grade: 0.4, seed: 11, works: Default::default() }
}

fn known(b: &str) -> bool {
    massif_anvil::version::Target::release("1.21.5").expect("a release").has_block(b.trim_start_matches("minecraft:"))
}

fn lay(h: &App, world: &mut massif_core::World, points: &[(f32, f32)], spec: &PathSpec) {
    let catalogue = h.state().blocks.catalogue.clone();
    let mut history = massif_core::history::History::new(4);
    history.begin("Path", 0);
    let points: Vec<PathPoint> = points.iter().map(|&p| PathPoint::new(p)).collect();
    object::lay_as(&mut history, world, 0, &points, spec, None, &object::With { exists: &known, dress: &|s| crate::structure_tool::colors_of(s, catalogue.as_deref()) });
    history.commit();
}

fn show(h: &mut App, world: massif_core::World) {
    let app = h.state_mut();
    app.doc = crate::doc::Document::new(world, None, 51);
    app.view3d.invalidate_all();
    for v in &mut app.extra3d {
        v.invalidate_all();
    }
}

/// Each kind of bridge, from beside it and as one comes to it on foot.
#[test]
fn each_kind_of_bridge_in_pictures() {
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let c = (ox + 38.0, oz + 14.0);
    for (kind, name, style, width, wide, deep, dry) in [
        (BridgeKind::Arches, "arches", "town", 5.0, 24.0, 7.0, false),
        (BridgeKind::Towers, "towers", "stone", 5.0, 38.0, 8.0, false),
        (BridgeKind::Monumental, "monumental", "royal", 9.0, 46.0, 9.0, false),
        (BridgeKind::Humpback, "humpback", "japanese", 3.0, 12.0, 5.0, false),
        (BridgeKind::Flat, "flat", "seaside", 4.0, 26.0, 6.0, false),
        (BridgeKind::Covered, "covered", "country", 4.0, 17.0, 6.0, false),
        (BridgeKind::Rope, "rope", "mountain", 3.0, 28.0, 22.0, true),
    ] {
        let Some(dir) = asked(name) else { continue };
        let mut world = base.clone();
        valley(&mut world, c, wide, deep, dry);
        let (mut h, _) = app(base.clone(), true);
        let mut s = spec(style, width);
        s.works.bridge = Some(kind);
        lay(&h, &mut world, &[(c.0 - 62.0, c.1 + 10.0), (c.0 - 26.0, c.1), (c.0 + 26.0, c.1 + 1.0), (c.0 + 60.0, c.1 - 12.0)], &s);
        show(&mut h, world);
        let at = (c.0 as f64, c.1 as f64);
        let far = wide * 0.75 + 20.0;
        // (On foot: how high the deck is there, over the ground.)
        let (side, eyes, back) = match kind {
            BridgeKind::Arches => (0.0, 6.0, 15.0),
            BridgeKind::Towers => (2.0, 6.6, 15.0),
            BridgeKind::Monumental => (-4.0, 8.5, 18.0),
            BridgeKind::Rope => (-4.0, 3.4, 13.0),
            _ => (2.0, 2.6, 15.0),
        };
        let far = if kind == BridgeKind::Towers { far * 1.2 } else { far };
        shot_over(&mut h, &dir, &format!("bridge-{name}"), at, deep as f64 - 2.0, 0.42, 0.19, far * 0.9);
        shot_over(&mut h, &dir, &format!("bridge-{name}-water"), at, deep as f64 - 3.0, 0.12, 0.09, far * 0.8);
        shot_over(&mut h, &dir, &format!("bridge-{name}-foot"), (at.0 - wide as f64 / 2.0 + side, at.1 + 0.5), eyes, 1.42, 0.12, back);
        if kind == BridgeKind::Towers {
            // Its gate, as one comes to it.
            shot_over(&mut h, &dir, "bridge-towers-gate", (at.0 - wide as f64 / 2.0 - 3.0, at.1), 5.0, 1.42 + std::f32::consts::PI, 0.08, 20.0);
        }
    }
}

/// Two paths that cross, with each thing that can stand there.
#[test]
fn each_crossing_in_pictures() {
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let c = (ox + 38.0, oz + 14.0);
    for (centre, name, style) in [
        (Centre::Nothing, "plain", "town"),
        (Centre::Fountain, "fountain", "town"),
        (Centre::Tree, "tree", "country"),
        (Centre::Lamp, "lamp", "stone"),
        (Centre::Monument, "monument", "royal"),
        (Centre::Garden, "garden", "country"),
        (Centre::Well, "well", "country"),
        (Centre::Signpost, "signpost", "country"),
    ] {
        let Some(dir) = asked(name) else { continue };
        let mut world = base.clone();
        let (mut h, _) = app(base.clone(), true);
        let mut s = spec(style, 4.0);
        lay(&h, &mut world, &[(c.0 - 44.0, c.1 + 6.0), (c.0, c.1), (c.0 + 44.0, c.1 + 5.0)], &s);
        s.works.centre = centre;
        lay(&h, &mut world, &[(c.0 - 6.0, c.1 - 40.0), (c.0, c.1), (c.0 + 8.0, c.1 + 40.0)], &s);
        show(&mut h, world);
        let at = (c.0 as f64, c.1 as f64);
        shot_over(&mut h, &dir, &format!("crossing-{name}"), at, 2.0, 0.55, 0.5, 26.0);
        shot_over(&mut h, &dir, &format!("crossing-{name}-foot"), at, 2.8, 0.2, 0.13, 13.0);
    }
}

/// A path on a causeway reached by steps, and a bridge over a path in a dry
/// ravine.
#[test]
fn two_heights_in_pictures() {
    let Some(dir) = asked("heights") else { return };
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let c = (ox + 38.0, oz + 14.0);
    let mut world = base.clone();
    let level = valley(&mut world, c, 34.0, 13.0, true);
    let (mut h, _) = app(base.clone(), true);
    let mut s = spec("town", 5.0);
    s.works.bridge = Some(BridgeKind::Arches);
    lay(&h, &mut world, &[(c.0 - 60.0, c.1 + 6.0), (c.0 - 26.0, c.1), (c.0 + 26.0, c.1), (c.0 + 60.0, c.1 - 6.0)], &s);
    lay(&h, &mut world, &[(c.0 - 5.0, c.1 - 60.0), (c.0 + 1.0, c.1), (c.0 + 4.0, c.1 + 60.0)], &spec("country", 3.0));
    show(&mut h, world);
    let at = (c.0 as f64, c.1 as f64);
    shot_over(&mut h, &dir, "heights-under", at, 8.0, 0.5, 0.32, 48.0);
    shot_over(&mut h, &dir, "heights-under-foot", at, 3.5, 0.05, 0.1, 22.0);

    let grass = base.registry.terrain_by_name("Grass").map_or(0, |t| t.0);
    // A terrace nine blocks high, its street along the edge.
    let mut world = base.clone();
    valley(&mut world, (c.0, c.1), 1.0, 1.0, true);
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..(128 * 128) as usize {
            let (x, z) = ((pos.x * 128 + (i % 128) as i32) as f32 - c.0, (pos.z * 128 + (i / 128) as i32) as f32 - c.1);
            if x.abs() < 70.0 && z.abs() < 50.0 {
                let up = ((-z - 2.0 + (x / 9.0).sin()) / 4.0).clamp(0.0, 1.0);
                tile.top.set(i, massif_core::codec::snap_height(level + 7.0 * up * up * (3.0 - 2.0 * up)));
                tile.terrain.set(i, grass);
            }
        }
    }
    lay(&h, &mut world, &[(c.0 - 60.0, c.1 - 12.0), (c.0 + 60.0, c.1 - 12.0)], &spec("town", 5.0));
    lay(&h, &mut world, &[(c.0 + 2.0, c.1 + 44.0), (c.0, c.1 + 8.0), (c.0, c.1 - 12.0)], &spec("town", 4.0));
    show(&mut h, world);
    let at = (at.0, at.1 - 3.0);
    shot_over(&mut h, &dir, "heights-steps", at, 4.0, 0.5, 0.42, 34.0);
    shot_over(&mut h, &dir, "heights-steps-foot", (at.0, at.1 + 4.0), 3.0, 0.12, 0.08, 16.0);
}

/// A path taken up again, its points and its handles, the choices of a
/// bridge and of a crossing open; then the same selected with the Selection
/// tool.
#[test]
fn a_path_taken_up_in_pictures() {
    let Some(dir) = asked("selected") else { return };
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let c = (ox + 38.0, oz + 14.0);
    let mut world = base.clone();
    valley(&mut world, c, 20.0, 7.0, false);
    let (mut h, area) = app(base.clone(), false);
    lay(&h, &mut world, &[(c.0 + 28.0, c.1 - 30.0), (c.0 + 30.0, c.1 + 34.0)], &spec("country", 3.0));
    lay(&h, &mut world, &[(c.0 - 46.0, c.1 + 14.0), (c.0 - 16.0, c.1), (c.0 + 16.0, c.1), (c.0 + 46.0, c.1 - 8.0)], &spec("town", 5.0));
    show(&mut h, world);
    {
        let app = h.state_mut();
        app.tools.select(Tool::Road);
        app.tools.road = RoadSettings::default();
    }
    let at = (c.0 as f64 + 6.0, c.1 as f64);
    shot_over(&mut h, &dir, "selected-before", at, 1.0, 0.35, 0.62, 62.0);
    let screen = |h: &App, p: (f32, f32), up: f32| {
        let app = h.state();
        let y = app.doc.dimension().ground().view(TilePos::containing(p.0 as i32, p.1 as i32)).unwrap().top.get(massif_core::coords::local_index(p.0 as i32, p.1 as i32));
        super::path_shots::large(app, EditorKind::View3d, area).seen.expect("drawn").screen(p, y + up).expect("in sight")
    };
    let on = screen(&h, (c.0 - 24.0, c.1 + 3.0), 0.0);
    h.event(egui::Event::PointerMoved(on));
    h.run_steps(5);
    h.render().unwrap().save(dir.join("selected-hover.png")).unwrap();
    click_on(&mut h, on, egui::PointerButton::Primary);
    settle(&mut h);
    let works = h.state().tools.road_draft.as_ref().expect("taken up").works.clone();
    eprintln!("{works:?}");
    h.render().unwrap().save(dir.join("selected.png")).unwrap();
    for (k, w) in works.iter().enumerate() {
        h.state_mut().tools.road_draft.as_mut().unwrap().open = Some(*w);
        h.run_steps(5);
        // (Their pictures are made away from the frames.)
        std::thread::sleep(std::time::Duration::from_secs(6));
        h.run_steps(5);
        h.render().unwrap().save(dir.join(format!("selected-open-{k}.png"))).unwrap();
    }
    // The bar at the foot keeps clear of the way round the view, however
    // narrow the window.
    h.state_mut().tools.road_draft.as_mut().unwrap().open = None;
    for wide in [760.0, 1100.0, 1400.0] {
        h.set_size(egui::vec2(wide, 700.0));
        settle(&mut h);
        h.render().unwrap().save(dir.join(format!("selected-wide-{wide}.png"))).unwrap();
    }
}

/// How high the slope over the river is `out` blocks from it, at `(x, z)`:
/// spurs and gullies, a steep side and a gentle one.
fn slope(x: f32, z: f32, out: f32, west: bool) -> f32 {
    let far = (out / 26.0).min(1.0);
    let spurs = ((z + 0.35 * x) / 21.0).sin() * 7.0 + ((z - 0.6 * x) / 9.5 + 1.3).sin() * 2.2 + ((x + 0.2 * z) / 6.0).sin() * 0.7;
    (if west { 0.62 } else { 0.36 }) * out + spurs * far + 1.0
}

/// A mountainside of grass and stone, a river at its foot winding from
/// north to south.
fn mountainside(world: &mut massif_core::World) {
    let of = |n: &str| world.registry.terrain_by_name(n).map_or(0, |t| t.0);
    let (grass, gravel, stone) = (of("Grass"), of("Gravel"), of("Stone"));
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..(128 * 128) as usize {
            let (x, z) = ((pos.x * 128 + (i % 128) as i32) as f32, (pos.z * 128 + (i / 128) as i32) as f32);
            let river = (z / 43.0).sin() * 24.0 + (z / 17.0).sin() * 4.0;
            let out = (x - river).abs() - 9.0 - (z / 13.0).sin() * 1.5;
            let (h, t) = if out < 0.0 { (72.0 - 1.0 - (-out / 4.0).min(1.0) * 5.0, gravel) } else { (72.0 + slope(x, z, out, x < river), if (x + z * 0.7).sin() + (x / 9.0).cos() > 1.75 { stone } else { grass }) };
            tile.top.set(i, massif_core::codec::snap_height(h));
            tile.terrain.set(i, t);
            tile.fluid.set(i, if out < 0.0 { 72 } else { massif_core::tile::NO_FLUID });
            if out < 2.0 {
                tile.cover.set(i, 0);
            }
        }
    }
}

/// A path of a town over a mountainside with a river, as wide banks as can
/// be: how much of it is on bridges, how high it cuts, from the side; then a
/// point of it moved by a few blocks, and a bridge where the path widens.
#[test]
fn a_mountainside_in_pictures() {
    let Some(dir) = asked("mountain") else { return };
    let mut base = land();
    mountainside(&mut base);
    let long = [(-190.0, -215.0), (-120.0, -120.0), (-75.0, -30.0), (-34.0, 20.0), (70.0, 45.0), (150.0, -40.0), (95.0, 110.0), (10.0, 150.0), (-110.0, 205.0)];
    let mut s = spec("town", 5.0);
    s.banks = 64.0;
    let measure = |world: &massif_core::World, points: &[PathPoint], s: &PathSpec, name: &str| {
        let plan = path::plan_path(world, 0, points, s);
        eprintln!("{name}: {:.0} blocks, {:.0} on bridges", plan.road.length(), plan.road.bridged());
        for b in &plan.spans {
            eprintln!("  {:?} at {:?}, {:.0} blocks over {:.0}, {} wide, {}", b.kind, b.at, (b.to - b.from) as f32 * 0.5, b.length(), plan.road.half(b.from, s.width) * 2.0, if b.water.is_some() { "water" } else { "dry" });
        }
        plan
    };
    let (mut h, _) = app(base.clone(), true);
    // The same with one point moved, as the tool lays it: each bridge as it was.
    for (name, by) in [("town", 0.0), ("town-moved", 7.0)] {
        let mut points = long.map(PathPoint::new);
        points[3].at.0 += by;
        points[3].at.1 += by * 0.5;
        let plan = measure(&base, &points, &s, name);
        let mut world = base.clone();
        lay(&h, &mut world, &points.map(|p| p.at), &s);
        path::Works::keep(&mut s.works.kept, None, &plan.spans);
        show(&mut h, world);
        shot_over(&mut h, &dir, &format!("mountain-{name}"), (0.0, 30.0), 14.0, 0.7, 0.55, 190.0);
        shot_over(&mut h, &dir, &format!("mountain-{name}-near"), (10.0, 32.0), 4.0, 0.35, 0.3, 62.0);
        shot_over(&mut h, &dir, &format!("mountain-{name}-flank"), (-95.0, -75.0), 4.0, -0.9, 0.4, 90.0);
    }
    // One of the country, wide at one end of its bridge.
    let mut s = spec("country", 9.0);
    s.banks = 64.0;
    let mut points = [(-70.0, -8.0), (-18.0, 8.0), (30.0, 22.0), (90.0, 30.0)].map(PathPoint::new);
    points[1].width = Some(27.0);
    measure(&base, &points, &s, "wide");
    let mut world = base.clone();
    let catalogue = h.state().blocks.catalogue.clone();
    let mut history = massif_core::history::History::new(4);
    history.begin("Path", 0);
    object::lay_as(&mut history, &mut world, 0, &points, &s, None, &object::With { exists: &known, dress: &|s| crate::structure_tool::colors_of(s, catalogue.as_deref()) });
    history.commit();
    show(&mut h, world);
    shot_over(&mut h, &dir, "mountain-wide", (4.0, 14.0), 4.0, 0.3, 0.55, 58.0);
    shot_over(&mut h, &dir, "mountain-wide-low", (4.0, 14.0), 4.0, 0.15, 0.2, 48.0);
}

/// With MASSIF_SNAPSHOT_DIR (and no game: in the colours of the blocks), the
/// heights of a bridge from beside it, its choices open beside it, and the
/// land a path changes, seen from above: what is raised in orange, what is
/// cut in blue (`fix-*`).
#[test]
fn a_bridge_s_heights_and_its_land_in_pictures() {
    use massif_core::path::Height;
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-objects")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let c = (ox + 38.0, oz + 14.0);
    let route = [(c.0 - 62.0, c.1 + 10.0), (c.0 - 26.0, c.1), (c.0 + 26.0, c.1 + 1.0), (c.0 + 60.0, c.1 - 12.0)];
    let mut dug = base.clone();
    valley(&mut dug, c, 24.0, 7.0, false);
    let (mut h, _) = app(base.clone(), true);
    let at = (c.0 as f64, c.1 as f64);
    for (name, height, tall) in [("before", None, true), ("auto", None, false), ("lower", Some(Height::Lower), false), ("higher", Some(Height::Higher), false)] {
        let mut s = spec("town", 5.0);
        s.works.bridge = Some(BridgeKind::Arches);
        s.works.tall = tall;
        let points: Vec<PathPoint> = route.iter().map(|&p| PathPoint::new(p)).collect();
        let b = path::plan_path(&dug, 0, &points, &s).spans[0];
        if let Some(height) = height {
            s.works.set_height(b.at, height);
        }
        let mut world = dug.clone();
        lay(&h, &mut world, &route, &s);
        show(&mut h, world);
        shot_over(&mut h, &dir, &format!("fix-height-{name}"), at, 4.0, 0.42, 0.19, 34.0);
    }
    // The land it changes: 3 pixels a block.
    let draw = |name: &str, was: &massif_core::World, now: &massif_core::World, mid: (f32, f32), half: i32| {
        let top = |w: &massif_core::World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).map_or(0.0, |v| v.top.get(massif_core::coords::local_index(x, z)));
        let s = now.dims[0].structures.last().expect("a path");
        let way: std::collections::HashSet<(i32, i32)> = s.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))).collect();
        let mut n = 0;
        let mut img = image::RgbaImage::new(half as u32 * 6, half as u32 * 6);
        for z in 0..2 * half {
            for x in 0..2 * half {
                let (bx, bz) = (mid.0 as i32 - half + x, mid.1 as i32 - half + z);
                let (a, b) = (top(was, bx, bz), top(now, bx, bz));
                let line = |w: &massif_core::World| [(1, 0), (0, 1)].iter().any(|d| top(w, bx, bz).floor() != top(w, bx + d.0, bz + d.1).floor());
                let mut rgb = if way.contains(&(bx, bz)) { [230.0f32, 225.0, 210.0] } else { [70.0, 74.0, 78.0] };
                if a != b && !way.contains(&(bx, bz)) {
                    n += 1;
                    let k = 0.35 + ((b - a).abs() / 2.0).min(1.0) * 0.65;
                    let to = if b > a { [255.0, 140.0, 40.0] } else { [70.0, 150.0, 255.0] };
                    rgb = [0, 1, 2].map(|i| rgb[i] + (to[i] - rgb[i]) * k);
                }
                if line(now) {
                    rgb = rgb.map(|v| v * 0.6);
                }
                for (i, j) in (0..3).flat_map(|i| (0..3).map(move |j| (i, j))) {
                    img.put_pixel(x as u32 * 3 + i, z as u32 * 3 + j, image::Rgba([rgb[0] as u8, rgb[1] as u8, rgb[2] as u8, 255]));
                }
            }
        }
        img.save(dir.join(format!("fix-land-{name}.png"))).unwrap();
        eprintln!("LAND {name}: {n} columns changed beside the way, for {} of way", way.len());
    };
    for (name, banks) in [("river", 5.0), ("river-wide-banks", 24.0)] {
        let mut world = dug.clone();
        lay(&h, &mut world, &route, &PathSpec { banks, ..spec("town", 5.0) });
        draw(name, &dug, &world, c, 80);
    }
    let mut hills = base.clone();
    mountainside(&mut hills);
    let mut world = hills.clone();
    let over = [(c.0 - 90.0, c.1 - 60.0), (c.0 - 20.0, c.1 - 40.0), (c.0 + 30.0, c.1 + 20.0), (c.0 + 90.0, c.1 + 60.0)];
    lay(&h, &mut world, &over, &spec("town", 5.0));
    draw("mountainside", &hills, &world, c, 110);

    // Its choices, open beside it.
    let mut world = dug.clone();
    lay(&h, &mut world, &route, &spec("town", 5.0));
    let (mut h, area) = app(base, false);
    show(&mut h, world);
    h.state_mut().tools.select(Tool::Selection);
    shot_over(&mut h, &dir, "fix-choices-closed", at, 2.0, 0.42, 0.5, 60.0);
    let id = h.state().doc.dimension().structures[0].id;
    {
        let app = h.state_mut();
        app.tools.select(Tool::Road);
        crate::path_draft::take_up(&app.doc, &mut app.tools, id, egui::Id::NULL);
    }
    settle(&mut h);
    let d = h.state_mut().tools.road_draft.as_mut().expect("in hand");
    d.open = d.works.first().copied();
    assert!(d.open.is_some());
    let _ = area;
    h.run_steps(5);
    std::thread::sleep(std::time::Duration::from_secs(4));
    h.run_steps(8);
    h.render().unwrap().save(dir.join("fix-choices-open.png")).unwrap();
    // Another kind chosen: how long until it is shown.
    let kind = |h: &App| match h.state().tools.road_draft.as_ref().and_then(|d| d.works.first()).map(|w| w.what) {
        Some(crate::path_works::What::Bridge(k)) => Some(k),
        _ => None,
    };
    for k in [BridgeKind::Flat, BridgeKind::Arches, BridgeKind::Covered] {
        let app = h.state_mut();
        let w = app.tools.road_draft.as_ref().unwrap().works[0];
        app.tools.road.works.set_bridge(w.at, Some(k));
        let t = std::time::Instant::now();
        let (mut longest, mut worked) = (0.0f64, None);
        loop {
            let f = std::time::Instant::now();
            h.step();
            longest = longest.max(f.elapsed().as_secs_f64() * 1000.0);
            let app = h.state();
            if worked.is_none() && kind(&h) == Some(k) && !app.tools.path_preview.busy() {
                worked = Some(t.elapsed().as_secs_f64() * 1000.0);
            }
            if worked.is_some() && ![&app.view3d].into_iter().chain(&app.extra3d).any(|v| v.pending() > 0 || v.building()) {
                break;
            }
            assert!(t.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        eprintln!("KIND {k:?}: worked out in {:.0} ms, drawn in {:.0} ms, the longest frame {longest:.0} ms", worked.unwrap(), t.elapsed().as_secs_f64() * 1000.0);
    }
}
