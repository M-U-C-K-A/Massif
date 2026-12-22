//! Buildings placed by hand as a user places them, on the map and in the 3D
//! view: what shows before a click is what the click places, several are
//! taken and carried, turned, mirrored, spread and set on foundations at
//! once, each a step to undo. The pictures with MASSIF_SNAPSHOT_DIR, in the
//! game's textures where the game is installed.

use super::tests::{click_on, harness_with};
use super::*;
use crate::layout::EditorKind;
use egui::{Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use crate::theme;
use massif_core::structures::Structure;
use massif_structures::hand::{Hand, Stand};

/// Step until what the tool is about to do shows and the views drew it.
fn settle(h: &mut Harness<'_, MassifApp>) {
    let started = std::time::Instant::now();
    loop {
        h.step();
        let app = h.state();
        let views = [&app.view3d, &app.sculpt3d].into_iter().chain(&app.extra3d).any(|v| v.pending() > 0 || v.building());
        if app.jobs.is_empty() && !app.tools.structure.rt.is_busy() && !app.tools.structure_ghost.busy() && !views && started.elapsed().as_millis() > 300 {
            break;
        }
        let left: Vec<_> = [&app.view3d, &app.sculpt3d].into_iter().chain(&app.extra3d).map(|v| (v.pending(), v.building())).collect();
        assert!(started.elapsed().as_secs() < 90, "the building is not shown: {} jobs, busy {}, views {left:?}, revision {}, {:?}", app.jobs.len(), app.tools.structure.rt.is_busy(), app.doc.revision, app.tools.structure_ghost);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    h.run_steps(4);
}

fn button(h: &mut Harness<'_, MassifApp>, pos: Pos2, pressed: bool, modifiers: Modifiers) {
    h.event(egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    h.step();
}

/// Press at `from`, carry to `to`, hold there.
fn hold(h: &mut Harness<'_, MassifApp>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    button(h, from, true, modifiers);
    for k in 1..=8 {
        h.event(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 8.0)));
        h.step();
    }
}

fn structures(world: &massif_core::World) -> Vec<Structure> {
    world.dims[0].structures.iter().map(|s| (**s).clone()).collect()
}

/// The land and the structures of a map, to compare.
fn whole(world: &massif_core::World, around: massif_core::BlockRect) -> (Vec<Structure>, Vec<Option<f32>>) {
    let heights = (around.z0..around.z1).flat_map(|z| (around.x0..around.x1).map(move |x| (x, z))).map(|(x, z)| massif_core::ops::height_at(&world.dims[0], 0, x, z, massif_core::ops::Surface::Top)).collect();
    (structures(world), heights)
}

/// Dry land that climbs some `rise` blocks over 60.
fn slope(world: &massif_core::World, rise: f32) -> (i32, i32) {
    let sea = world.meta.sea_level as f32;
    let mut best = (f32::MAX, (0, 0));
    for z in (-200..200).step_by(12) {
        for x in (-200..200).step_by(12) {
            let h: Vec<f32> = (-40..=40).step_by(10).flat_map(|dz| (-40..=40).step_by(10).map(move |dx| (dx, dz))).filter_map(|(dx, dz)| massif_core::ops::height_at(&world.dims[0], 0, x + dx, z + dz, massif_core::ops::Surface::Top)).collect();
            let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |a, &h| (a.0.min(h), a.1.max(h)));
            if h.len() == 81 && lo > sea + 2.0 && (hi - lo - rise).abs() < best.0 {
                best = ((hi - lo - rise).abs(), (x, z));
            }
        }
    }
    best.1
}

#[test]
fn buildings_placed_by_hand_are_what_was_shown() {
    let shots = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("structures-tool"));
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let packs = std::env::temp_dir().join(format!("massif-hand-{}", std::process::id()));
    let root = massif_structures::village::medieval::write_medieval_pack(&packs).unwrap();
    let file = |name: &str| root.join(name);
    let base = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    let (cx, cz) = slope(&base, 12.0);
    let around = massif_core::BlockRect::new(cx - 90, cz - 90, cx + 90, cz + 90);
    for kind in [EditorKind::Map, EditorKind::View3d, EditorKind::Sculpt3d] {
        let three = kind != EditorKind::Map;
        let mut h = harness_with(ThemeChoice::Dark, 1.0);
        h.set_size(egui::vec2(1600.0, 900.0));
        h.run_steps(3);
        if shots.is_some() && !massif_assets::find_jars().is_empty() {
            super::path_shots::textured(&mut h);
        }
        let area = *h.state().maps.keys().next().expect("a map area");
        {
            let app = h.state_mut();
            app.layout.current_mut().root.set_editor(area, kind);
            app.doc = crate::doc::Document::new(base.clone(), None, 51);
            app.map_cache.invalidate_all();
            app.view3d.invalidate_all();
            app.sculpt3d.invalidate_all();
            app.tools.select(Tool::Structure);
            app.tools.structure.village = false;
            app.tools.structure.schematic = Some(file("house/maison_bois.schem"));
            app.tools.structure.turn = Some(0);
        }
        h.run_steps(5);
        {
            let app = h.state_mut();
            if three {
                let doc = &app.doc;
                for v in std::iter::once(&mut app.view3d).chain(&mut app.extra3d).chain([&mut app.sculpt3d]) {
                    v.go_to(doc, cx as f64, cz as f64, false);
                    (v.camera.yaw, v.camera.pitch, v.camera.distance) = (0.35, 0.75, 95.0);
                }
            } else {
                let map = app.maps.get_mut(&area).unwrap();
                (map.center, map.zoom) = ([cx as f64, cz as f64], 7.0);
            }
        }
        settle(&mut h);
        let view = |h: &Harness<'_, MassifApp>| {
            let app = h.state();
            match app.slots3d.get(&area).copied().unwrap_or(0) {
                _ if kind == EditorKind::Sculpt3d => app.sculpt3d.seen,
                0 => app.view3d.seen,
                k => app.extra3d[k - 1].seen,
            }
            .expect("the view was drawn")
        };
        let screen = |h: &Harness<'_, MassifApp>, p: (f32, f32), y: Option<f32>| match kind {
            EditorKind::Map => h.state().maps[&area].screen_of(p.0 as f64, p.1 as f64),
            _ => {
                let y = y.unwrap_or_else(|| massif_core::ops::height_at(h.state().doc.dimension(), 0, p.0.floor() as i32, p.1.floor() as i32, massif_core::ops::Surface::Top).unwrap());
                view(h).screen(p, y).expect("in sight")
            }
        };
        let save = |h: &mut Harness<'_, MassifApp>, name: &str| {
            if let Some(d) = &shots {
                h.render().unwrap().save(d.join(format!("{kind:?}-{name}.png"))).unwrap();
            }
        };
        let undos = |h: &Harness<'_, MassifApp>| h.state().doc.history.undo_count();
        let first = whole(&h.state().doc.world, around);

        // Pointed at: shown in its blocks, nothing placed; R turns it.
        let spots = [(-26.0f32, 4.0f32), (2.0, -16.0), (22.0, 14.0)];
        let mut steps = 0;
        for (k, (name, spot)) in ["house/maison_bois.schem", "tavern/auberge.schem", "house/maison_colombages.schem"].into_iter().zip(spots).enumerate() {
            h.state_mut().tools.structure.schematic = Some(file(name));
            h.state_mut().tools.structure.found = k > 0;
            let p = screen(&h, (cx as f32 + spot.0 + 0.5, cz as f32 + spot.1 + 0.5), None);
            h.event(egui::Event::PointerMoved(p));
            settle(&mut h);
            if k == 0 {
                h.key_press(Key::R);
                settle(&mut h);
                assert_eq!(h.state().tools.structure.turn, Some(1), "{kind:?}: R turns it");
                h.key_press_modifiers(Modifiers::SHIFT, Key::R);
                settle(&mut h);
                assert_eq!(h.state().tools.structure.turn, Some(0), "{kind:?}: Shift R turns it back");
            }
            assert!(h.state().tools.structure_ghost.is_up(&h.state().doc), "{kind:?}: {name} shown before it is placed");
            assert_eq!((h.state().doc.dimension().structures.len(), undos(&h)), (k, steps), "{kind:?}: nothing placed yet");
            let shown = whole(h.state().tools.shown_world(&h.state().doc).unwrap(), around);
            eprintln!("{kind:?}: {name} laid away from the frames in {:.1?}", h.state().tools.structure_ghost.took);
            if k == 1 {
                save(&mut h, "1-before-the-click");
            }
            click_on(&mut h, p, PointerButton::Primary);
            settle(&mut h);
            steps += 1;
            assert_eq!(undos(&h), steps, "{kind:?}: one step");
            assert!(whole(&h.state().doc.world, around) == shown, "{kind:?}: {name} placed as it was shown");
        }
        let kept: Vec<Hand> = h.state().doc.dimension().structures.iter().map(|s| Hand::kept(s).expect("what it keeps")).collect();
        assert_eq!(kept.iter().map(|k| k.stand).collect::<Vec<_>>(), [Stand::Level, Stand::Found, Stand::Found]);

        // One clicked, two more with Shift.
        let ids: Vec<u32> = h.state().doc.dimension().structures.iter().map(|s| s.id).collect();
        let middle = |h: &Harness<'_, MassifApp>, id: u32| {
            let s = h.state().doc.dimension().structures.iter().find(|s| s.id == id).unwrap().clone();
            let a = Hand::kept(&s).unwrap();
            ((a.area[0] + a.area[2]) as f32 / 2.0, (a.area[1] + a.area[3]) as f32 / 2.0, a.line as f32)
        };
        for (k, &id) in ids.iter().enumerate() {
            let m = middle(&h, id);
            let p = screen(&h, (m.0, m.1), Some(m.2));
            let shift = if k > 0 { Modifiers::SHIFT } else { Modifiers::NONE };
            h.event(egui::Event::ModifiersChanged(shift));
            h.event(egui::Event::PointerMoved(p));
            h.run_steps(3);
            button(&mut h, p, true, shift);
            button(&mut h, p, false, shift);
            h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
            h.run_steps(20);
        }
        assert_eq!(crate::structure_hand::group(&h.state().doc, &h.state().tools).len(), 3, "{kind:?}: three taken");
        assert_eq!(undos(&h), steps, "{kind:?}: taking them changes nothing");
        save(&mut h, "2-three-taken");

        // Carried: shown where they go, let go there, one step.
        let before = whole(&h.state().doc.world, around);
        let m = middle(&h, ids[0]);
        let (from, to) = (screen(&h, (m.0, m.1), Some(m.2)), screen(&h, (m.0 + 9.0, m.1 + 6.0), Some(m.2)));
        hold(&mut h, from, to, Modifiers::NONE);
        settle(&mut h);
        assert!(h.state().tools.structure_ghost.is_up(&h.state().doc), "{kind:?}: carried in their blocks");
        let shown = whole(h.state().tools.shown_world(&h.state().doc).unwrap(), around);
        save(&mut h, "3-carried");
        button(&mut h, to, false, Modifiers::NONE);
        settle(&mut h);
        steps += 1;
        assert_eq!(undos(&h), steps, "{kind:?}: one step for the three");
        assert!(whole(&h.state().doc.world, around) == shown, "{kind:?}: left as they were shown");
        let now = middle(&h, ids[0]);
        assert!((now.0 - m.0 - 9.0).abs() <= 1.0 && (now.1 - m.1 - 6.0).abs() <= 1.0, "{kind:?}: {m:?} to {now:?}");
        h.state_mut().doc.undo();
        settle(&mut h);
        assert!(whole(&h.state().doc.world, around) == before, "{kind:?}: undone at once");
        steps -= 1;

        // R away from free land turns the three about their middle; four
        // turns bring them back.
        h.event(egui::Event::PointerMoved(screen(&h, (m.0, m.1), Some(m.2))));
        h.run_steps(3);
        for k in 0..4 {
            h.key_press(Key::R);
            settle(&mut h);
            steps += 1;
            assert_eq!(undos(&h), steps, "{kind:?}: turn {k} one step");
            if k == 0 {
                assert_ne!(middle(&h, ids[1]), { let s = before.0.iter().find(|s| s.id == ids[1]).unwrap(); let a = Hand::kept(s).unwrap(); ((a.area[0] + a.area[2]) as f32 / 2.0, (a.area[1] + a.area[3]) as f32 / 2.0, a.line as f32) }, "turned about the middle of the three");
                save(&mut h, "4-turned");
            }
        }
        assert_eq!(whole(&h.state().doc.world, around).1, before.1, "{kind:?}: the land as before");
        for (a, b) in structures(&h.state().doc.world).iter().zip(&before.0) {
            assert_eq!((a.min, a.max, a.block_count()), (b.min, b.max, b.block_count()), "{kind:?}: four turns bring them back");
        }

        // The handles of the box, on the map: the round one turns the three,
        // a corner spreads them.
        if !three {
            let r = {
                let d = h.state().doc.dimension();
                let (b, _) = massif_structures::hand::bounds(d.structures.iter().map(|s| &**s)).unwrap();
                egui::Rect::from_two_pos(screen(&h, (b[0] as f32, b[1] as f32), None), screen(&h, (b[2] as f32, b[3] as f32), None))
            };
            let turn = r.center_top() - egui::vec2(0.0, 24.0);
            for (name, from, to) in [("5-spun", turn, r.right_center() + egui::vec2(24.0, 0.0)), ("6-spread", r.left_top(), r.left_top() + (r.left_top() - r.center()) * 0.35)] {
                hold(&mut h, from, to, Modifiers::NONE);
                settle(&mut h);
                assert!(h.state().tools.structure_ghost.is_up(&h.state().doc), "{name}: shown");
                let shown = whole(h.state().tools.shown_world(&h.state().doc).unwrap(), around);
                save(&mut h, name);
                button(&mut h, to, false, Modifiers::NONE);
                settle(&mut h);
                assert_eq!(undos(&h), steps + 1, "{name}: one step");
                assert!(whole(&h.state().doc.world, around) == shown, "{name}: left as shown");
                h.state_mut().doc.undo();
                settle(&mut h);
            }
        }

        // Tool Settings' buttons.
        for (icon, name) in [(theme::Icon::FlipHorizontal, "Mirror"), (theme::Icon::Copy, "Duplicate")] {
            let label = theme::with_icon(icon, name);
            h.get_by_label(&label).scroll_to_me();
            h.run_steps(3);
            h.get_by_label(&label).click();
            h.run_steps(2);
            settle(&mut h);
            steps += 1;
            assert_eq!(undos(&h), steps, "{kind:?}: {name} one step");
        }
        assert_eq!(h.state().doc.dimension().structures.len(), 6, "{kind:?}: duplicated");
        assert_eq!(crate::structure_hand::group(&h.state().doc, &h.state().tools).len(), 3, "{kind:?}: the new ones selected");
        // Delete takes the three away, and everything undone is the map as
        // it was.
        h.event(egui::Event::PointerMoved(screen(&h, (m.0, m.1), Some(m.2))));
        h.run_steps(3);
        h.key_press(Key::Delete);
        settle(&mut h);
        steps += 1;
        assert_eq!((h.state().doc.dimension().structures.len(), undos(&h)), (3, steps), "{kind:?}: taken away at once");
        while undos(&h) > 0 {
            h.state_mut().doc.undo();
        }
        settle(&mut h);
        assert!(whole(&h.state().doc.world, around) == first, "{kind:?}: all undone");
    }
    let _ = std::fs::remove_dir_all(&packs);
}

/// A card of the Asset Library clicked takes that structure in hand.
#[test]
fn a_card_of_the_library_is_taken_in_hand() {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(5);
    h.state_mut().tools.structure.rt.set_library(std::sync::Arc::new(massif_structures::testing::village()));
    let area = *h.state().maps.keys().next().unwrap();
    h.state_mut().layout.current_mut().root.set_editor(area, EditorKind::AssetLibrary);
    h.state_mut().tools.library_tab = crate::asset_library::Tab::Structures;
    h.state_mut().tools.structure.search = "igloo".into();
    h.run_steps(5);
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        h.render().unwrap().save(dir.join("asset-library-search.png")).unwrap();
    }
    h.get_all_by_label("Igloo").next().unwrap().click();
    h.run_steps(3);
    assert_eq!((h.state().tools.tool, h.state().tools.structure.kind.as_str()), (Tool::Structure, "igloo"));
}

/// A terrain applied under a building placed by hand carries it: the same
/// blocks, on the new land as it stood on the old, its foundation built
/// again; one step to undo with the terrain.
#[test]
fn a_terrain_applied_keeps_the_buildings_placed() {
    use massif_structures::hand::{Ask, How, apply};
    use massif_structures::placed::Recipe;
    let packs = std::env::temp_dir().join(format!("massif-hand-apply-{}", std::process::id()));
    let root = massif_structures::village::medieval::write_medieval_pack(&packs).unwrap();
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    for (x, z, stand) in [(-60, -40, Stand::Found), (50, 70, Stand::Level), (80, -90, Stand::Leave)] {
        let recipe = Recipe::Schematic { file: root.join("house/maison_bois.schem").to_string_lossy().into_owned(), at: [x, 0, z], turn: Some(0), seed: 1, flatten: stand == Stand::Level };
        let laid = crate::structure_ghost::lay(None, &doc.world, 0, &Ask::New(recipe, How { stand, ..How::default() })).unwrap();
        doc.history.begin("Place", 0);
        apply(&mut doc.history.edit(&mut doc.world, 0), &laid);
        doc.commit();
    }
    let before = structures(&doc.world);
    let steps = doc.history.undo_count();
    let graph = massif_terrain::model::Graph::from_json(r#"{ "nodes": { "land": { "type": "noise.fbm", "params": { "scale": 300, "height": 60, "base": 80 } }, "out": { "type": "output.map", "inputs": { "height": "land" } } } }"#).unwrap();
    let engine = std::sync::Arc::new(massif_terrain::engine::Engine::new(Default::default()));
    let env: std::sync::Arc<dyn massif_terrain::kernel::Env> = std::sync::Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
    let blocks = crate::blocks::BlockLibrary::default();
    let mut a = crate::terrain::apply::Applying::start(engine, &graph, &mut doc, env, 1, false, None).unwrap();
    let t0 = std::time::Instant::now();
    loop {
        if let Some(r) = a.step(&mut doc, &blocks, None) {
            r.unwrap();
            break;
        }
        assert!(t0.elapsed().as_secs() < 120, "Apply never finished");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(doc.history.undo_count(), steps + 1, "one step");
    let after = structures(&doc.world);
    assert_eq!(after.len(), 3);
    let mut moved = 0;
    for (was, now) in before.iter().zip(&after) {
        let (a, b) = (Hand::kept(was).unwrap(), Hand::kept(now).unwrap());
        assert_eq!((was.id, a.area, a.stand), (now.id, b.area, b.stand), "the same, there");
        assert_eq!(was.max[1] - a.line, now.max[1] - b.line, "as high above its floor");
        moved += (a.line != b.line) as u32;
        // Its floor at the land's height: most of its columns are there.
        let mut heights: Vec<i32> = (b.area[1]..b.area[3]).flat_map(|z| (b.area[0]..b.area[2]).map(move |x| (x, z))).map(|(x, z)| massif_core::ops::height_at(doc.dimension(), 0, x, z, massif_core::ops::Surface::Top).unwrap().round() as i32).collect();
        heights.sort_unstable();
        assert!(heights[0] <= b.line + 1 && b.line - 1 <= heights[heights.len() - 1], "{:?}: floor {} on {}..{}", b.stand, b.line, heights[0], heights[heights.len() - 1]);
        // The foundation of the new land, not the old one's.
        if b.stand == Stand::Found {
            for c in &b.below {
                assert!((c[2] - massif_core::ops::height_at(doc.dimension(), 0, c[0], c[1], massif_core::ops::Surface::Top).unwrap().round() as i32).abs() <= 1, "{c:?} down to the land");
            }
        }
    }
    assert!(moved > 0, "the land moved under them");
    doc.undo();
    assert!(structures(&doc.world) == before, "undone with the terrain");
    let _ = std::fs::remove_dir_all(&packs);
}
