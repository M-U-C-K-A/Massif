//! Renders of paths up close, in the game's textures: each style on the
//! same land. Written with MASSIF_SNAPSHOT_DIR (needs the game's jar);
//! MASSIF_PATH_STYLES names the styles to draw (`country,town`), all by
//! default.

use super::tests::{click_on, drag_on, harness_with};
use super::view3d_structure_shots::shot_over;
use super::*;
use egui_kittest::Harness;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::path::{self, CurveKind, PathPoint, PathSpec};

/// Hills of grass and flowers.
pub(super) fn land() -> massif_core::World {
    let mut world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Hills, ..GenParams::default() });
    let cover = |name: &str| world.registry.covers.iter().position(|c| c.name == name).map_or(0, |k| k as u16 + 1);
    let kinds = [cover("Grass"), 0, 0, cover("Flowers"), 0, 0];
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..(128 * 128) as usize {
            let (x, z) = (pos.x * 128 + (i % 128) as i32, pos.z * 128 + (i / 128) as i32);
            tile.cover.set(i, kinds[((x.div_euclid(11) * 7 + z.div_euclid(9) * 13).rem_euclid(6)) as usize]);
        }
    }
    world
}

/// The route each style is laid along: an S of some 90 blocks.
pub(super) const ROUTE: [(f32, f32); 4] = [(0.0, 4.0), (24.0, 26.0), (48.0, 4.0), (78.0, 20.0)];

/// Where to lay `route` on `world`: over dry grass, up and down a few
/// blocks.
pub(super) fn site(world: &massif_core::World, route: &[(f32, f32)]) -> (f32, f32) {
    let grass = world.registry.terrain_by_name("Grass").map(|t| t.0);
    let at = |x: f32, z: f32| {
        let v = world.dims[0].ground().view(TilePos::containing(x as i32, z as i32))?;
        let i = massif_core::coords::local_index(x as i32, z as i32);
        (Some(v.terrain.get(i)) == grass).then(|| v.top.get(i))
    };
    let mut best = (f32::MAX, (0.0, 0.0));
    for oz in (-190..150).step_by(6) {
        for ox in (-190..100).step_by(6) {
            let (ox, oz) = (ox as f32, oz as f32);
            let heights: Option<Vec<f32>> = route.windows(2).flat_map(|w| (0..12).map(move |k| k as f32 / 12.0).map(move |t| (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t))).flat_map(|(x, z)| [(x, z), (x + 10.0, z + 14.0), (x - 6.0, z - 12.0)]).map(|(x, z)| at(x + ox, z + oz)).collect();
            let Some(h) = heights else { continue };
            let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |a, &h| (a.0.min(h), a.1.max(h)));
            let score = (hi - lo - 9.0).abs();
            if score < best.0 {
                best = (score, (ox, oz));
            }
        }
    }
    best.1
}

pub(super) fn textured(h: &mut Harness<'_, MassifApp>) {
    let ctx = h.ctx.clone();
    h.state_mut().blocks.load(&ctx, None, Vec::new());
    let started = std::time::Instant::now();
    while h.state().blocks.catalogue.is_none() {
        assert!(started.elapsed().as_secs() < 90, "the blocks did not load: {:?}", h.state().blocks.error);
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn every_style_of_path_up_close() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("paths")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    eprintln!("at {ox}, {oz}");
    let only = std::env::var("MASSIF_PATH_STYLES").ok();
    for style in path::styles().iter().filter(|s| only.as_ref().is_none_or(|o| o.split(',').any(|o| o == s.id))) {
        // (An app of its own for each: the same light and colours.)
        let mut h = harness_with(ThemeChoice::Dark, 1.0);
        h.set_size(egui::vec2(1920.0, 1080.0));
        h.run_steps(3);
        textured(&mut h);
        {
            let app = h.state_mut();
            let id = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
            app.layout.current_mut().maximized = Some(id);
        }
        h.run_steps(3);
        let mut world = base.clone();
        if let Some(ground) = match style.id.as_str() {
            "desert" | "seaside" => Some("Sand"),
            "badlands" => Some("Red Sand"),
            "snow" => Some("Snow"),
            "nether" => Some("Netherrack"),
            "end" => Some("End Stone"),
            _ => None,
        }
        .and_then(|n| world.registry.terrain_by_name(n))
        {
            let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
            for pos in positions {
                let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
                tile.terrain = massif_core::plane::Plane::Uniform(ground.0);
                tile.cover = massif_core::plane::Plane::Uniform(0);
            }
        }
        let target = massif_anvil::version::Target::release("1.21.5").expect("a release");
        let exists = |b: &str| target.has_block(b.trim_start_matches("minecraft:"));
        let spec = PathSpec { style: style.resolved(&exists), width: style.width, curve: CurveKind::Smooth, edges: style.edges, decoration: 0.75, lamps: 18, bridges: true, avoid_trees: true, banks: 5.0, grade: 0.4, seed: 11, works: Default::default() };
        let points: Vec<PathPoint> = ROUTE.iter().map(|p| PathPoint::new((p.0 + ox, p.1 + oz))).collect();
        let started = std::time::Instant::now();
        let plan = path::plan_path(&world, 0, &points, &spec);
        let planned = started.elapsed();
        let mut history = massif_core::history::History::new(4);
        history.begin("Path", 0);
        let catalogue = h.state().blocks.catalogue.clone();
        let report = path::build_path(&mut history, &mut world, 0, &plan, &spec, &exists, &|s| crate::structure_tool::colors_of(s, catalogue.as_deref()));
        history.commit();
        if std::env::var_os("MASSIF_PATH_BLOCKS").is_some() {
            for s in &world.dims[0].structures {
                eprintln!("{}: {}", style.id, s.palette.join(" "));
            }
        }
        eprintln!("{}: {report:?}, planned in {planned:.1?}, laid in {:.1?}", style.id, started.elapsed() - planned);
        {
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
        }
        h.run_steps(3);
        shot_over(&mut h, &dir, &style.id, (ox as f64 + 34.0, oz as f64 + 14.0), 1.0, 0.35, 0.62, 44.0);
        shot_over(&mut h, &dir, &format!("{}-near", style.id), (ox as f64 + 20.0, oz as f64 + 20.0), 1.0, 2.0, 0.42, 19.0);
    }
}

/// Step until the path shown is the one laid out, and the views drew it.
pub(super) fn settle(h: &mut Harness<'_, MassifApp>) {
    let started = std::time::Instant::now();
    loop {
        h.step();
        let app = h.state();
        let views = [&app.view3d, &app.sculpt3d].into_iter().chain(&app.extra3d).any(|v| v.pending() > 0 || v.building());
        if !app.tools.path_preview.busy() && app.tools.path_ask.is_none() && app.jobs.is_empty() && !views && started.elapsed().as_millis() > 400 {
            break;
        }
        assert!(started.elapsed().as_secs() < 60, "the path is not shown");
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    h.run_steps(4);
}

pub(super) fn key(h: &mut Harness<'_, MassifApp>, key: egui::Key) {
    h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    h.step();
}

pub(super) fn turn_wheel(h: &mut Harness<'_, MassifApp>, dy: f32) {
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE });
    h.run_steps(20);
}

/// The blocks of the structures of a map.
pub(super) fn laid(world: &massif_core::World) -> Vec<String> {
    world.dims[0].structures.iter().map(|s| format!("{s:?}")).collect()
}

/// The 3D view of the large area.
pub(super) fn large(app: &MassifApp, kind: crate::layout::EditorKind, area: AreaId) -> &View3d {
    match app.slots3d.get(&area).copied().unwrap_or(0) {
        _ if kind == crate::layout::EditorKind::Sculpt3d => &app.sculpt3d,
        0 => &app.view3d,
        k => &app.extra3d[k - 1],
    }
}

/// The Path tool as it is used, on the map and in both 3D views: points
/// clicked, the path pulled, a point moved, bent with the wheel and taken
/// off, the blocks shown while nothing is placed, then built as they were
/// shown and undone at once.
#[test]
fn a_path_is_drawn_and_pulled_on_the_map_and_in_3d() {
    use crate::layout::EditorKind;
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-tool"));
    if let Some(d) = &dir {
        std::fs::create_dir_all(d).unwrap();
    }
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let world_at = |p: (f32, f32)| (p.0 + ox, p.1 + oz);
    for kind in [EditorKind::Map, EditorKind::View3d, EditorKind::Sculpt3d] {
        let mut h = harness_with(ThemeChoice::Dark, 1.0);
        h.set_size(egui::vec2(1920.0, 1080.0));
        h.run_steps(3);
        if dir.is_some() && !massif_assets::find_jars().is_empty() {
            textured(&mut h);
        }
        let area = *h.state().maps.keys().next().expect("a map area");
        {
            let app = h.state_mut();
            app.layout.current_mut().root.set_editor(area, kind);
            app.doc = crate::doc::Document::new(base.clone(), None, 51);
            app.map_cache.invalidate_all();
            app.view3d.invalidate_all();
            app.sculpt3d.invalidate_all();
            app.tools.select(Tool::Road);
            app.tools.road = crate::path_draft::RoadSettings::default();
        }
        h.run_steps(5);
        let three = kind != EditorKind::Map;
        {
            let app = h.state_mut();
            let at = (ox as f64 + 38.0, oz as f64 + 14.0);
            if three {
                let doc = &app.doc;
                for v in std::iter::once(&mut app.view3d).chain(&mut app.extra3d).chain([&mut app.sculpt3d]) {
                    v.go_to(doc, at.0, at.1, false);
                    (v.camera.yaw, v.camera.pitch, v.camera.distance) = (0.3, 0.85, 105.0);
                }
            } else {
                let map = app.maps.get_mut(&area).unwrap();
                (map.center, map.zoom) = ([at.0, at.1], 11.0);
            }
        }
        // The game's blocks as read before anything is shown: another test
        // may read another version of the game at any time from here on, and
        // this one's be noted again: they are counted, not compared.
        let noted = crate::true_color::noted();
        settle(&mut h);
        let screen = |h: &Harness<'_, MassifApp>, p: (f32, f32)| {
            let app = h.state();
            match kind {
                EditorKind::Map => app.maps[&area].screen_of(p.0 as f64, p.1 as f64),
                _ => {
                    let (x, z) = (p.0.floor() as i32, p.1.floor() as i32);
                    let y = app.doc.dimension().ground().view(TilePos::containing(x, z)).unwrap().top.get(massif_core::coords::local_index(x, z));
                    let v = large(app, kind, area);
                    v.seen.expect("the view was drawn").screen(p, y).expect("in sight")
                }
            }
        };
        let camera = |h: &Harness<'_, MassifApp>| large(h.state(), kind, area).camera;
        let points = |h: &Harness<'_, MassifApp>| h.state().tools.road_draft.as_ref().map_or(0, |d| d.points.len());
        let save = |h: &mut Harness<'_, MassifApp>, name: &str| {
            if let Some(d) = &dir {
                h.render().unwrap().save(d.join(format!("{kind:?}-{name}.png"))).unwrap();
            }
        };
        let view = camera(&h);
        // A start and an end: the path shows, and nothing is placed.
        for p in [(0.0, 10.0), (78.0, 16.0)] {
            let p = screen(&h, world_at(p));
            click_on(&mut h, p, egui::PointerButton::Primary);
        }
        settle(&mut h);
        assert_eq!(points(&h), 2, "{kind:?}");
        assert!(h.state().tools.path_preview.shows(), "{kind:?}");
        assert!(h.state().doc.world.dims[0].structures.is_empty() && !h.state().doc.history.can_undo());
        save(&mut h, "1-two-points");
        // Pulled in its middle, then another way further on.
        let course = |h: &Harness<'_, MassifApp>, t: f32| {
            let plan = &h.state().tools.road_draft.as_ref().unwrap().plan;
            plan.course[(plan.course.len() as f32 * t) as usize]
        };
        for (t, by) in [(0.33, (0.0, 17.0)), (0.7, (0.0, -13.0))] {
            let from = course(&h, t);
            let (a, b) = (screen(&h, from), screen(&h, (from.0 + by.0, from.1 + by.1)));
            drag_on(&mut h, a, b);
        }
        settle(&mut h);
        assert_eq!(points(&h), 4, "{kind:?}");
        let pulled = h.state().tools.road_draft.as_ref().unwrap().points[1].at;
        assert!((pulled.1 - oz - 10.0).abs() > 10.0, "pulled to {pulled:?}");
        assert_eq!(camera(&h), view, "the view turned with the path held");
        save(&mut h, "2-pulled");
        // The wheel over a point bends it and leaves the view alone; over
        // the land it zooms.
        let zoom = |h: &Harness<'_, MassifApp>| if three { camera(h).distance } else { h.state().maps[&area].zoom };
        let was = zoom(&h);
        let at = screen(&h, pulled);
        h.event(egui::Event::PointerMoved(at));
        h.step();
        turn_wheel(&mut h, -400.0);
        let bent = h.state().tools.road_draft.as_ref().unwrap().points[1].bend;
        assert!(bent.is_some_and(|b| b < 0.2), "{kind:?}: {bent:?}");
        assert_eq!(zoom(&h), was, "{kind:?}");
        settle(&mut h);
        save(&mut h, "3-sharper");
        turn_wheel(&mut h, 400.0);
        // Its picker: every style with its picture, one clicked taken.
        if kind == EditorKind::Map {
            use egui_kittest::kittest::Queryable;
            h.get_by_label("Style: Country").click();
            h.run_steps(6);
            save(&mut h, "picker");
            // (It is also among the first of them, under the picker.)
            let wide = |n: &egui_kittest::Node| n.rect().width();
            let of = h.get_all_by_label("Royal").max_by(|a, b| wide(a).total_cmp(&wide(b)));
            of.expect("in the picker").click();
            h.run_steps(6);
            assert_eq!(h.state().tools.road.style, "royal");
            assert_eq!(h.state().tools.road.width, 7.0);
            h.state_mut().tools.road.pick("country");
        }
        // Taken off, and put back by pulling.
        let end = screen(&h, h.state().tools.road_draft.as_ref().unwrap().points[2].at);
        click_on(&mut h, end, egui::PointerButton::Secondary);
        assert_eq!(points(&h), 3, "{kind:?}");
        let from = course(&h, 0.75);
        let (a, b) = (screen(&h, from), screen(&h, (from.0, from.1 - 12.0)));
        drag_on(&mut h, a, b);
        assert_eq!(points(&h), 4, "{kind:?}");
        // Another style, lamps and the shuffle show at once.
        h.state_mut().tools.road.pick("town");
        h.state_mut().tools.road.lights = 1.0;
        settle(&mut h);
        h.event(egui::Event::PointerMoved(at + egui::vec2(0.0, -160.0)));
        settle(&mut h);
        save(&mut h, "4-town");
        eprintln!("{kind:?}: laid away from the frames in {:.1?}", h.state().tools.path_preview.took);
        // Built: the very blocks shown.
        let shown = laid(h.state().tools.path_preview.world(&h.state().doc).expect("shown"));
        assert!(!shown.is_empty());
        key(&mut h, egui::Key::Enter);
        settle(&mut h);
        assert!(h.state().tools.road_draft.is_none() && !h.state().tools.path_preview.shows());
        // (Unless another test has read another version of the game since.)
        assert!(shown == laid(&h.state().doc.world) || crate::true_color::noted() != noted, "{kind:?}: built as shown");
        assert_eq!(h.state().doc.history.undo_label(), Some("Path"));
        save(&mut h, "5-built");
        h.state_mut().doc.undo();
        settle(&mut h);
        assert!(h.state().doc.world.dims[0].structures.is_empty() && !h.state().doc.history.can_undo());
        // The wheel over the land still zooms (on the map, with Command).
        let modifiers = if three { egui::Modifiers::NONE } else { egui::Modifiers::COMMAND };
        h.event(egui::Event::ModifiersChanged(modifiers));
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 120.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers });
        h.run_steps(20);
        assert_ne!(zoom(&h), was, "{kind:?}");
    }
}

/// The Road tool's settings saved before it was the Path tool: those left
/// as they came take the new tool's, a surface of the user's own is still
/// painted as it was.
#[test]
fn settings_of_the_road_tool_are_kept() {
    use crate::path_draft::{PAINTED, RoadSettings, RoadSurface};
    let old = r#"{"width":5.0,"banks":6.0,"slope":12.0,"surface":{"Terrain":"Trodden path"},"bridges":true,"deck":"Wooden deck"}"#;
    assert_eq!(serde_json::from_str::<RoadSettings>(old).unwrap(), RoadSettings::default());
    let own = r#"{"width":5.0,"banks":9.0,"slope":12.0,"surface":{"Terrain":"Stone bricks"},"bridges":false,"deck":"Stone bricks"}"#;
    let r: RoadSettings = serde_json::from_str(own).unwrap();
    assert_eq!((r.style.as_str(), r.width, r.banks, r.slope, r.bridges), (PAINTED, 5.0, 9.0, 12.0, false));
    assert_eq!(r.surface, RoadSurface::Terrain("Stone bricks".into()));
    let again: RoadSettings = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(again, r);
}

/// The land of [`every_setting_of_a_path`]: what the route goes over.
#[derive(Clone, Copy, PartialEq)]
enum Over {
    Hills,
    Slope,
    River,
    Trees,
}

/// The settings one by one, on the same land: the curves, each setting low
/// and high, a slope climbed, a river crossed, trees gone round.
#[test]
fn every_setting_of_a_path() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-settings")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    use crate::path_draft::RoadSettings;
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let of = |id: &str| {
        let mut r = RoadSettings { lights: 0.0, ..RoadSettings::default() };
        r.pick(id);
        r
    };
    let town = of("town");
    let country = of("country");
    let cases: Vec<(&str, RoadSettings, Over)> = vec![
        ("curves-right-angles", RoadSettings { curve: CurveKind::RightAngles, ..town.clone() }, Over::Hills),
        ("curves-straight", RoadSettings { curve: CurveKind::Straight, ..town.clone() }, Over::Hills),
        ("curves-smooth", town.clone(), Over::Hills),
        ("width-2", RoadSettings { width: 2.0, ..town.clone() }, Over::Hills),
        ("width-9", RoadSettings { width: 9.0, ..town.clone() }, Over::Hills),
        ("edges-clean", RoadSettings { edges: 0.0, ..country.clone() }, Over::Hills),
        ("edges-natural", RoadSettings { edges: 0.75, ..country.clone() }, Over::Hills),
        ("decoration-none", RoadSettings { decoration: 0.0, ..country.clone() }, Over::Hills),
        ("decoration-a-lot", RoadSettings { decoration: 1.0, ..country.clone() }, Over::Hills),
        ("lights-few", RoadSettings { lights: 0.5, ..town.clone() }, Over::Hills),
        ("lights-many", RoadSettings { lights: 1.0, ..town.clone() }, Over::Hills),
        ("slope", town.clone(), Over::Slope),
        ("bridge", country.clone(), Over::River),
        ("bridge-royal", of("royal"), Over::River),
        ("bridges-off", RoadSettings { bridges: false, ..country.clone() }, Over::River),
        ("trees-round", country.clone(), Over::Trees),
        ("trees-through", RoadSettings { avoid_trees: false, ..country.clone() }, Over::Trees),
    ];
    for (name, settings, over) in cases {
        let mut h = harness_with(ThemeChoice::Dark, 1.0);
        h.set_size(egui::vec2(1920.0, 1080.0));
        h.run_steps(3);
        textured(&mut h);
        {
            let app = h.state_mut();
            let id = *app.maps.keys().next().expect("a map area");
            app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
            app.layout.current_mut().maximized = Some(id);
        }
        h.run_steps(3);
        let mut world = base.clone();
        let first = world.registry.objects.len() as u32;
        world.registry.objects.push(super::doc_captures_tests::tree("Oak, small", 4, 2));
        world.registry.objects.push(super::doc_captures_tests::tree("Oak, tall", 6, 3));
        let mut wood = massif_core::objects::ObjectLayerDef::new("Oak wood", &[first, first + 1], &world.registry);
        (wood.spacing, wood.density) = (11, 0.6);
        let oak = world.registry.add_object_layer(wood);
        let level = world.dims[0].ground().view(TilePos::containing(ox as i32 + 40, oz as i32 + 14)).unwrap().top.get(massif_core::coords::local_index(ox as i32 + 40, oz as i32 + 14)).floor();
        let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..(128 * 128) as usize {
                let (x, z) = ((pos.x * 128 + (i % 128) as i32) as f32 - ox, (pos.z * 128 + (i / 128) as i32) as f32 - oz);
                match over {
                    Over::Hills => {}
                    Over::Slope => tile.top.set(i, level + ((x - 14.0) * 0.42).clamp(0.0, 21.0).round()),
                    Over::River => {
                        let off = (x - 40.0 - (z * 0.11).sin() * 4.0).abs();
                        let bank = level + ((off - 11.0) * 0.5).clamp(-7.0, 1.0);
                        tile.top.set(i, bank);
                        if off < 11.0 {
                            tile.fluid.set(i, level as i16 - 1);
                            tile.cover.set(i, 0);
                        }
                    }
                    Over::Trees => {
                        tile.top.set(i, level);
                        if (-20.0..100.0).contains(&x) && (-30.0..60.0).contains(&z) {
                            tile.objects.set(i, oak);
                        }
                    }
                }
            }
        }
        // As the tool lays it out and Build builds it.
        let route: &[(f32, f32)] = match over {
            Over::Hills => &ROUTE,
            _ => &[(0.0, 10.0), (40.0, 18.0), (80.0, 10.0)],
        };
        {
            let app = h.state_mut();
            app.doc = crate::doc::Document::new(world, None, 51);
            app.tools.road = settings;
            app.tools.road_draft = Some(crate::path_draft::RoadDraft::of(route.iter().map(|p| (p.0 + ox, p.1 + oz))));
            let note = crate::path_draft::build(&mut app.doc, &mut app.tools);
            eprintln!("{name}: {note:?}");
            app.map_cache.invalidate_all();
            app.view3d.invalidate_all();
            let areas: Vec<_> = app.slots3d.keys().copied().collect();
            for id in areas {
                app.slot3d(id).invalidate_all();
                app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
                app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
            }
        }
        h.run_steps(3);
        shot_over(&mut h, &dir, name, (ox as f64 + 38.0, oz as f64 + 14.0), 1.0, if over == Over::Slope { -0.5 } else { 0.35 }, if over == Over::Trees { 1.1 } else { 0.62 }, 50.0);
    }
}

/// The whole of the tool's settings, on a screen tall enough for them.
#[test]
fn the_settings_of_a_path_on_a_tall_screen() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-tool")) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for (name, size, style) in [("settings-tall", egui::vec2(1920.0, 2400.0), "country"), ("settings-tall-painted", egui::vec2(1920.0, 2400.0), crate::path_draft::PAINTED), ("settings-1080", egui::vec2(1920.0, 1080.0), "country")] {
        let mut h = harness_with(ThemeChoice::Dark, 1.0);
        h.set_size(size);
        h.run_steps(3);
        if !massif_assets::find_jars().is_empty() {
            textured(&mut h);
        }
        {
            let app = h.state_mut();
            app.tools.select(Tool::Road);
            app.tools.road.pick(style);
            app.tools.road_draft = Some(crate::path_draft::RoadDraft::of([(-40.0, 0.0), (0.0, 30.0), (50.0, 0.0)]));
            app.tools.road_draft.as_mut().unwrap().picked = Some(1);
        }
        settle(&mut h);
        h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
    }
}

/// What a frame costs the interface while a path is dragged over a large map
/// (MASSIF_MOVE_WORLD: a .massif), on the map and in 3D.
#[test]
fn dragging_a_path_on_a_large_map() {
    let Some(path) = std::env::var_os("MASSIF_MOVE_WORLD").map(PathBuf::from) else {
        return;
    };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1920.0, 1080.0));
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().jobs.push(Job::open(&ctx, path));
    while !h.state().jobs.is_empty() {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.state_mut().dialog = None;
    let area = *h.state().maps.keys().next().expect("a map area");
    let tiles = h.state().doc.dimension().ground().positions().count();
    for (kind, long) in [(crate::layout::EditorKind::Map, 90.0f32), (crate::layout::EditorKind::Map, 900.0), (crate::layout::EditorKind::View3d, 90.0)] {
        {
            let app = h.state_mut();
            app.tools.road_draft = None;
            app.tools.select(Tool::Road);
            app.layout.current_mut().root.set_editor(area, kind);
            app.layout.current_mut().maximized = Some(area);
        }
        h.run_steps(5);
        {
            let app = h.state_mut();
            let zoom = 900.0 / long;
            if let Some(m) = app.maps.get_mut(&area) {
                (m.center, m.zoom) = ([0.0, 0.0], zoom);
            }
            let doc = &app.doc;
            for v in std::iter::once(&mut app.view3d).chain(&mut app.extra3d) {
                v.go_to(doc, 0.0, 0.0, false);
                (v.camera.yaw, v.camera.pitch, v.camera.distance) = (0.0, 0.9, 130.0);
            }
        }
        let started = std::time::Instant::now();
        while started.elapsed().as_secs() < 25 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        let frames = |h: &mut Harness<'_, MassifApp>, drag: bool| -> Vec<f32> {
            let mut out: Vec<f32> = (0..240)
                .map(|k| {
                    if drag {
                        let t = k as f32 / 240.0 * std::f32::consts::TAU;
                        let d = h.state_mut().tools.road_draft.as_mut().unwrap();
                        d.points[1].at = (long * 0.1 * t.sin(), long * 0.2 * t.cos());
                    }
                    let at = std::time::Instant::now();
                    h.step();
                    let took = at.elapsed().as_secs_f32() * 1000.0;
                    std::thread::sleep(std::time::Duration::from_secs_f32((16.0 - took).max(0.0) / 1000.0));
                    took
                })
                .collect();
            if drag {
                let mut slow: Vec<(usize, f32)> = out.iter().copied().enumerate().collect();
                slow.sort_by(|a, b| b.1.total_cmp(&a.1));
                eprintln!("the slowest frames: {:.1?}", &slow[..6]);
            }
            out.sort_by(f32::total_cmp);
            out
        };
        let still = frames(&mut h, false);
        h.state_mut().tools.road_draft = Some(crate::path_draft::RoadDraft::of([(-long / 2.0, 0.0), (0.0, 0.0), (long / 2.0, 0.0)]));
        let at = std::time::Instant::now();
        h.step();
        let first = at.elapsed().as_secs_f32() * 1000.0;
        let moving = frames(&mut h, true);
        let say = |v: &[f32]| format!("median {:.1}, 95% {:.1}, worst {:.1} ms", v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1]);
        eprintln!("{kind:?}, {tiles} tiles, a path of {long} blocks: still {}; first frame {first:.1} ms; dragging {}; worked out in {:.1?}", say(&still), say(&moving), h.state().tools.path_preview.took);
        eprintln!("again: {}", say(&frames(&mut h, true)));
    }
}
