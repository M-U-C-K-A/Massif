//! The Player in the three 3D views: the 3D View, 3D Sculpt and the Render
//! Viewport.

use super::tests::harness_with;
use super::*;
use crate::layout::Side;
use crate::view3d::View3d;
use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};

type H = Harness<'static, MassifApp>;

/// The view of the app that `kind` shows.
fn view_of(h: &H, kind: EditorKind) -> &View3d {
    let app = h.state();
    match kind {
        EditorKind::View3d => &app.view3d,
        EditorKind::Sculpt3d => &app.sculpt3d,
        _ => app.render_side.walk_view().expect("the viewport's view"),
    }
}

/// `kind` shown, its first frames drawn; where it is in the window.
fn show(h: &mut H, kind: EditorKind) -> Rect {
    if kind == EditorKind::RenderView {
        h.state_mut().layout.show_side(Side::Render);
    } else {
        let k = h.state().layout.workspaces.iter().position(|w| w.root.shows(kind)).expect("a workspace with the view");
        h.state_mut().layout.active = k;
    }
    h.run_steps(20);
    let areas: Vec<(crate::layout::AreaId, Rect)> = h.ctx.data(|d| d.get_temp(Id::unique("massif areas"))).unwrap();
    areas.iter().find(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(kind)).map(|(_, r)| *r).expect("the view is shown")
}

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// P over any 3D view comes down where the pointer is, the mouse taken but
/// in 3D Sculpt, whose cursor works; the keys move, Esc gives the mouse
/// back, P again gives the view back from the player's eyes.
#[test]
fn p_walks_in_each_3d_view() {
    for (kind, traced) in [(EditorKind::View3d, false), (EditorKind::Sculpt3d, false), (EditorKind::RenderView, false), (EditorKind::RenderView, true)] {
        let mut h = harness_with(ThemeChoice::Dark, 1.0);
        h.state_mut().doc.world.meta.render_traced = traced;
        let area = show(&mut h, kind);
        let what = format!("{kind:?}, Rendered {traced}");
        let c = view_of(&h, kind).camera;
        let side = [c.yaw.cos() as f64, -c.yaw.sin() as f64];
        let mut across = Vec::new();
        for dx in [-120.0, 120.0] {
            h.event(egui::Event::PointerMoved(area.center() + vec2(dx, 30.0)));
            h.run_steps(2);
            h.key_press(Key::P);
            h.run_steps(3);
            let p = view_of(&h, kind).player().unwrap_or_else(|| panic!("{what}: P walks"));
            across.push((p.feet[0] - c.target[0]) * side[0] + (p.feet[2] - c.target[2]) * side[1]);
            assert_eq!(view_of(&h, kind).captured(), kind != EditorKind::Sculpt3d, "{what}: the mouse taken");
            if dx < 0.0 {
                h.key_press(Key::P);
                h.run_steps(3);
                assert!(view_of(&h, kind).player().is_none(), "{what}: P leaves");
                match kind {
                    EditorKind::View3d => h.state_mut().view3d.camera = c,
                    EditorKind::Sculpt3d => h.state_mut().sculpt3d.camera = c,
                    _ => h.state_mut().render_side.look_from(c.target, -c.yaw, -c.pitch, c.distance as f64),
                }
                h.run_steps(3);
            }
        }
        assert!(across[1] - across[0] > 10.0, "{what}: down under the pointer, left then right: {across:?}");

        // Flying over what is there, W goes where the eyes look.
        {
            let app = h.state_mut();
            let v = match kind {
                EditorKind::View3d => &mut app.view3d,
                EditorKind::Sculpt3d => &mut app.sculpt3d,
                _ => app.render_side.walk_view_mut().unwrap(),
            };
            let p = v.player_mut().unwrap();
            p.set_motion(crate::player::Motion::Flying);
            p.feet[1] = 250.0;
        }
        h.run_steps(2);
        let from = view_of(&h, kind).player().unwrap().feet;
        h.key_down(Key::W);
        h.run_steps(12);
        h.key_up(Key::W);
        h.run_steps(6);
        let p = view_of(&h, kind).player().unwrap();
        assert!(far(from, p.feet) > 1.0, "{what}: W moves: {from:?} to {:?}", p.feet);
        assert!(far(view_of(&h, kind).camera.eye(), p.eye()) < 0.05, "{what}: the camera is the eyes");

        // The view holding the mouse, its motion looks around.
        if kind != EditorKind::Sculpt3d {
            let yaw = view_of(&h, kind).camera.yaw;
            h.event(egui::Event::MouseMoved(vec2(60.0, 0.0)));
            h.run_steps(2);
            assert!((view_of(&h, kind).camera.yaw - yaw).abs() > 0.02, "{what}: the mouse looks around");
        }
        h.key_press(Key::Escape);
        h.run_steps(2);
        assert!(!view_of(&h, kind).captured() && view_of(&h, kind).player().is_some(), "{what}: Esc gives the mouse back, the player stays");
        let eye = view_of(&h, kind).player().unwrap().eye();
        h.event(egui::Event::PointerMoved(area.center()));
        h.run_steps(2);
        h.key_press(Key::P);
        h.run_steps(3);
        assert!(view_of(&h, kind).player().is_none(), "{what}: P leaves");
        let left = view_of(&h, kind).camera;
        assert!(far(left.eye(), eye) < 0.5 && left.distance >= 8.0, "{what}: the view from where the player stood: {eye:?}, {left:?}");
    }
}

/// The same button, its name on it, in the header of each view.
#[test]
fn the_player_s_button_is_in_each_view() {
    for kind in [EditorKind::View3d, EditorKind::Sculpt3d, EditorKind::RenderView] {
        let mut h = harness_with(ThemeChoice::Light, 1.0);
        show(&mut h, kind);
        h.get_by_label("Player").click();
        h.run_steps(4);
        assert!(view_of(&h, kind).player().is_some(), "{kind:?}: the button walks");
        h.key_press(Key::Escape);
        h.run_steps(2);
        h.get_by_label("Player").click();
        h.run_steps(4);
        assert!(view_of(&h, kind).player().is_none(), "{kind:?}: and leaves");
    }
}

/// Walking in the Render, the Timeline leaves Space to the player, and I
/// keeps place after place as keyframes, three seconds apart; the still's
/// camera is the player's eyes.
#[test]
fn walking_in_the_render_keys_the_animation() {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.state_mut().layout.show_side(Side::Render);
    h.run_steps(3);
    let k = h.state().layout.workspaces.iter().position(|w| w.root.shows(EditorKind::Timeline) && w.root.shows(EditorKind::RenderView)).expect("Animation");
    h.state_mut().layout.active = k;
    h.run_steps(10);
    let areas: Vec<(crate::layout::AreaId, Rect)> = h.ctx.data(|d| d.get_temp(Id::unique("massif areas"))).unwrap();
    let area = areas.iter().find(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(EditorKind::RenderView)).unwrap().1;
    h.event(egui::Event::PointerMoved(area.center()));
    h.run_steps(2);
    h.key_press(Key::P);
    h.run_steps(4);
    let mut eyes = Vec::new();
    for up in [200.0, 220.0] {
        let p = h.state_mut().render_side.walk_view_mut().unwrap().player_mut().unwrap();
        p.set_motion(crate::player::Motion::Flying);
        p.feet[1] = up;
        h.run_steps(4);
        eyes.push(view_of(&h, EditorKind::RenderView).player().unwrap().eye());
        h.key_press(Key::I);
        h.run_steps(3);
    }
    let anim = h.state().doc.world.meta.animation.clone().expect("keyframes");
    assert_eq!(anim.keys.len(), 2, "a keyframe a place");
    assert!(anim.keys[1].time - anim.keys[0].time > 2.9, "one after the other");
    for (k, eye) in anim.keys.iter().zip(&eyes) {
        assert!(far(k.pose.eye, *eye) < 0.1, "from the player's eyes: {:?}, {eye:?}", k.pose.eye);
    }
    assert!(far(h.state().render_side.pose_now().unwrap().eye, eyes[1]) < 0.1, "a still is drawn from there");
    h.key_press(Key::Space);
    h.run_steps(3);
    assert!(view_of(&h, EditorKind::RenderView).player().is_some(), "Space is the player's: no path plays");
}

/// Down on a house's roof, the player stands on it; through its door left
/// to them, they walk in; its walls stop them.
#[test]
fn the_player_meets_a_house() {
    use crate::player::{Keys, Player};
    use crate::player_land::{PlayerLand, landing};
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, ..GenParams::default() });
    let (lo, _) = world.dims[0].bounds().unwrap();
    let (x, z) = (lo.x * 128 + 64, lo.z * 128 + 50);
    let house = super::view3d_structure_shots::shapes_house(&world.dims[0], x, z);
    let top = house.max[1] as f64;
    let ground = landing(&world.dims[0], [x as f64 + 4.5, 250.0, z as f64 + 3.5], [0.0, -1.0, 0.0]).expect("the ground");
    world.dims[0].structures.push(std::sync::Arc::new(house));
    let dim = &world.dims[0];
    let run = |p: &mut Player, keys: Keys, seconds: f64| {
        for _ in 0..(seconds * 60.0) as usize {
            p.step(&mut PlayerLand::new(dim, None), keys, 0.0, 1.0 / 60.0);
        }
    };
    let feet = landing(dim, [x as f64 + 4.5, 250.0, z as f64 + 3.5], [0.0, -1.0, 0.0]).expect("the roof");
    let mut p = Player::new(feet);
    run(&mut p, Keys::default(), 1.0);
    assert!(p.on_ground && p.feet[1] > ground[1] + 6.0 && p.feet[1] <= top + 1.0, "on the roof: {:?}, the ground at {}", p.feet, ground[1]);
    // Down before the door, then north.
    let north = Keys { forward: 1.0, ..Keys::default() };
    let before = landing(dim, [x as f64 + 4.5, ground[1] + 12.0, z as f64 + 20.0], [0.0, -1.0, -0.75]).expect("before the door");
    let mut p = Player::new([x as f64 + 4.5, before[1], z as f64 + 10.5]);
    // (A step up at the sill on the way.)
    run(&mut p, north, 2.0);
    assert!(p.feet[2] < z as f64 + 6.0 && p.feet[2] > z as f64 + 0.9, "in by the door: {:?}, z {z}", p.feet);
    run(&mut p, north, 3.0);
    assert!(p.feet[2] > z as f64 + 1.0 && p.feet[2] < z as f64 + 2.0, "against the far wall: {:?}, z {z}", p.feet);
}

/// A map with a wood round a house, for the images and the times.
fn wood() -> (World, [f64; 2]) {
    let mut world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, ..GenParams::default() });
    let house = super::view3d_structure_shots::shapes_house(&world.dims[0], 0, 0);
    world.dims[0].structures.push(std::sync::Arc::new(house));
    let oaks = massif_core::treepack::TreeKind::BigOak.install(&mut world.registry);
    let mut history = massif_core::history::History::new(4);
    history.begin("oaks", 0);
    for (x, z) in [(-45.0, -10.0), (55.0, -20.0), (5.0, -55.0)] {
        let brush = massif_core::Brush { radius: 32.0, profile: massif_core::Profile::Constant, strength: 1.0, ..massif_core::Brush::default() };
        massif_core::ops::paint_objects(&mut history.edit(&mut world, 0), &brush, x, z, oaks, 1);
    }
    history.commit();
    (world, [12.5, 22.5])
}

/// The harness on [`wood`], 1600 × 900, with the game's textures; the
/// player standing before the house in the view `kind`, all of it built.
fn before_the_house(kind: EditorKind, traced: bool) -> (H, Rect) {
    let (world, at) = wood();
    let mut h: H = Harness::builder().with_size(vec2(1600.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |cc| {
        theme::install(&cc.egui_ctx);
        let mut app = MassifApp::for_tests(world);
        app.settings.theme = ThemeChoice::Dark;
        if let Some(Ok(cat)) = massif_assets::load_newest() {
            app.blocks.catalogue = Some(std::sync::Arc::new(cat));
        }
        app
    });
    h.run_steps(5);
    h.state_mut().doc.world.meta.render_traced = traced;
    let mut area = show(&mut h, kind);
    // (The workspace where the 3D View is the largest.)
    if kind == EditorKind::View3d {
        let k = h.state().layout.workspaces.iter().position(|w| w.name == "3D").expect("the 3D workspace");
        h.state_mut().layout.active = k;
        h.run_steps(20);
        let areas: Vec<(crate::layout::AreaId, Rect)> = h.ctx.data(|d| d.get_temp(Id::unique("massif areas"))).unwrap();
        area = areas.iter().filter(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(kind)).map(|(_, r)| *r).max_by(|a, b| a.area().total_cmp(&b.area())).expect("the view is shown");
    }
    let started = std::time::Instant::now();
    let busy = |h: &H| view_of(h, kind).pending() > 0 || view_of(h, kind).building() || (kind == EditorKind::RenderView && h.state().render_side.building());
    for start in [true, false] {
        if start {
            h.event(egui::Event::PointerMoved(area.center()));
            h.run_steps(2);
            h.key_press(Key::P);
            h.run_steps(3);
            let app = h.state_mut();
            let v = if kind == EditorKind::View3d { &mut app.view3d } else { app.render_side.walk_view_mut().unwrap() };
            v.camera.yaw = 0.42;
            v.camera.pitch = -0.08;
            let p = v.player_mut().expect("walking");
            p.feet = [at[0], p.feet[1] + 6.0, at[1]];
        }
        h.run_steps(30);
        while busy(&h) && started.elapsed().as_secs() < 240 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    (h, area)
}

/// Walking in Rendered, the quick image shows as the player looks around,
/// and the traced one each time they stand still.
#[test]
fn the_traced_image_comes_back_as_the_player_stands() {
    let (mut h, _) = before_the_house(EditorKind::RenderView, true);
    for turn in 0..4 {
        for _ in 0..12 {
            h.event(egui::Event::MouseMoved(vec2(if turn % 2 == 0 { 8.0 } else { -8.0 }, 0.0)));
            h.step();
        }
        assert!(!h.state().render_side.traced_whole(), "turn {turn}: the quick image, moving");
        let started = std::time::Instant::now();
        while !h.state().render_side.traced_whole() && started.elapsed().as_secs() < 30 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(h.state().render_side.traced_whole(), "turn {turn}: the traced image, standing still");
    }
}

/// Three images, 1600 × 900, of the player before a house in a wood, with
/// the game's textures: in the 3D View, in the Render's Preview and in
/// Rendered (MASSIF_SNAPSHOT_DIR).
#[test]
fn player_shots() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("player")) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for (name, kind, traced) in [("3d-view", EditorKind::View3d, false), ("render-preview", EditorKind::RenderView, false), ("render-rendered", EditorKind::RenderView, true)] {
        let (mut h, _) = before_the_house(kind, traced);
        let started = std::time::Instant::now();
        while traced && started.elapsed().as_secs() < 60 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let shot = image::DynamicImage::ImageRgba8(h.render().unwrap()).to_rgb8();
        shot.save(dir.join(format!("{name}.jpg"))).unwrap();
    }
}

/// Walking in Rendered, a frame of the quick image against one traced
/// (MASSIF_PERF): what decides which of them one walks in.
#[test]
fn walking_in_the_render_timed() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let (mut h, area) = before_the_house(EditorKind::RenderView, true);
    h.event(egui::Event::PointerMoved(area.center()));
    for traced in [true, false, true, false] {
        h.state_mut().render_side.walk_traced = traced;
        let mut times = Vec::new();
        for k in 0..60 {
            h.event(egui::Event::MouseMoved(vec2(if k % 40 < 20 { 6.0 } else { -6.0 }, 0.0)));
            let t = std::time::Instant::now();
            h.step();
            // (Read back: the graphics card is done with the frame.)
            if traced { drop(h.state().render_side.image()) } else { drop(view_of(&h, EditorKind::RenderView).read_back()) }
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        eprintln!("walking, {}: median {:.1} ms, best {:.1} ms, worst {:.1} ms", if traced { "traced" } else { "quick" }, times[30], times[0], times[59]);
    }
}
