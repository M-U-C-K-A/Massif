//! Two Massifs on one map, in one process and without a window: the app at
//! one end, `massif_team` driven by hand at the other. Renders of the
//! window, 16:9, with MASSIF_SNAPSHOT_DIR.

use super::*;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use massif_core::generate::Landform;
use massif_core::world::DimensionKind;
use massif_core::{TilePos, World};
use std::time::Instant;

fn harness(world: World) -> Harness<'static, MassifApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 720.0)).with_pixels_per_point(1.5).with_accessibility_check(false).wgpu().build_eframe(move |cc| {
        theme::install(&cc.egui_ctx);
        let mut app = MassifApp::for_tests(world);
        app.settings.theme = ThemeChoice::Dark;
        app.settings.reduce_motion = Follow::On;
        app.settings.pack_author = "Ana".into();
        app.team.address = "127.0.0.1".into();
        app
    });
    h.run_steps(5);
    h
}

impl MassifApp {
    /// Share the open map on this computer alone: a link to change it.
    pub(crate) fn host_here(&mut self, ctx: &egui::Context) -> Invite {
        (self.team.address, self.team.port) = ("127.0.0.1".into(), 0);
        self.host_team(ctx);
        match &self.team.side {
            Some(Side::Host(host)) => host.invite(Role::Editor, "127.0.0.1"),
            _ => panic!("hosting: {:?}", self.team.ended),
        }
    }
}

fn world(name: &str) -> World {
    let mut w = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Hills, ..GenParams::default() });
    w.meta.name = name.into();
    w
}

fn shot(h: &mut Harness<'_, MassifApp>, name: &str) {
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        h.run_steps(2);
        std::fs::create_dir_all(&dir).unwrap();
        h.render().unwrap().save(dir.join(format!("team-{name}.png"))).unwrap();
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(120);
    while !done() {
        assert!(Instant::now() < end, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn raise(app: &mut MassifApp, at: TilePos, to: f32) {
    app.doc.history.begin("Raise", 0);
    app.doc.history.edit(&mut app.doc.world, 0).tile_mut(at).unwrap().top.set(77, to);
    app.doc.commit();
}

fn height(w: &World, at: TilePos) -> f32 {
    w.dims[0].ground().view(at).unwrap().top.get(77)
}

fn window(h: &mut Harness<'_, MassifApp>) {
    let ctx = h.ctx.clone();
    h.state_mut().command(&ctx, crate::menu::Command::WorkTogether);
    h.run_steps(3);
}

/// The host: shares its map, a guest changes it, each undoes their own.
#[test]
fn a_map_is_shared_and_each_undoes_their_own() {
    let mut h = harness(world("The valley"));
    assert!(h.state().team.side.is_none(), "nothing is shared until asked");
    window(&mut h);
    shot(&mut h, "start");
    h.state_mut().team.port = 0;
    let ctx = h.ctx.clone();
    h.state_mut().host_team(&ctx);
    h.state_mut().team.port = massif_team::PORT;
    h.run_steps(3);
    let invite = |h: &Harness<'_, MassifApp>, role| match &h.state().team.side {
        Some(Side::Host(host)) => host.invite(role, "127.0.0.1"),
        _ => panic!("hosting: {:?}", h.state().team.ended),
    };
    let mut g = Guest::join(invite(&h, Role::Editor), "Bo", Arc::new(|| {}));
    let v = Guest::join(invite(&h, Role::Viewer), "Cleo", Arc::new(|| {}));
    until("both have the map", || {
        h.step();
        g.stage() == Stage::Ready && v.stage() == Stage::Ready
    });
    let (mut s, mut w) = g.take().unwrap();
    let (a, b) = (TilePos::new(0, 0), TilePos::new(1, 0));
    let before = height(&w, a);
    raise(h.state_mut(), a, 111.0);
    w.dims[0].ground_mut().tile_mut(b).unwrap().top.set(77, 122.0);
    g.point(Some(Pointer { dim: DimensionKind::Overworld, x: 20.0, z: 30.0 }));
    let turn = |h: &mut Harness<'_, MassifApp>, g: &mut Guest, s: &mut Session, w: &mut World| {
        h.step();
        g.turn(w, s, true, FRAME);
    };
    until("each has both changes", || {
        turn(&mut h, &mut g, &mut s, &mut w);
        height(&w, a) == 111.0 && height(&h.state().doc.world, b) == 122.0
    });
    until("the pointer is seen", || {
        turn(&mut h, &mut g, &mut s, &mut w);
        !h.state().team.pointers(DimensionKind::Overworld).is_empty()
    });
    h.run_steps(3);
    shot(&mut h, "hosting");
    h.state_mut().team.open = false;
    h.run_steps(3);
    shot(&mut h, "pointer");
    // Undo here takes the host's own back, not the guest's later one.
    h.state_mut().undo(&ctx);
    until("the undo went over", || {
        turn(&mut h, &mut g, &mut s, &mut w);
        height(&w, a) == before
    });
    assert_eq!(height(&h.state().doc.world, b), 122.0);
    h.state_mut().redo(&ctx);
    assert_eq!(height(&h.state().doc.world, a), 111.0);
    // Stopped: the map stays, its own.
    h.state_mut().leave_team();
    until("told", || matches!(g.stage(), Stage::Ended(Why::Ended)) && matches!(v.stage(), Stage::Ended(Why::Ended)));
    assert_eq!(height(&h.state().doc.world, b), 122.0);
}

/// The guest: a link is asked about, then what is open; nothing is replaced
/// without a yes; a viewer's changes are put back.
#[test]
fn joining_asks_and_replaces_nothing_unasked() {
    let mut theirs = world("Their valley");
    let mut host = Host::start(0, "Bo", Arc::new(|| {})).unwrap();
    let mut session = Session::host(&mut theirs).unwrap();
    let mut h = harness(world("Mine"));
    raise(h.state_mut(), TilePos::new(0, 0), 99.0);
    window(&mut h);
    let link = host.invite(Role::Viewer, "127.0.0.1").link();
    h.state_mut().team.link = "127.0.0.1".into();
    h.run_steps(2);
    shot(&mut h, "no-link");
    h.state_mut().team.link = link;
    h.run_steps(2);
    h.get_by_label("Join…").click();
    h.run_steps(3);
    shot(&mut h, "question");
    assert!(h.state().team.side.is_none(), "no connection before the answer");
    h.get_by_label("Join").click();
    h.run_steps(3);
    assert!(h.state().team.side.is_none() && matches!(h.state().dialog, Some(Dialog::Unsaved(Pending::Join(_)))), "unsaved work first");
    h.get_by_label("Don't Save").click();
    h.run_steps(2);
    shot(&mut h, "joining");
    until("asked again, the map being changed", || {
        h.step();
        host.turn(&mut theirs, &mut session, false, FRAME);
        matches!(h.state().dialog, Some(Dialog::Unsaved(Pending::OpenShared)))
    });
    assert_eq!(h.state().doc.world.meta.name, "Mine");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert_eq!((h.state().doc.world.meta.name.as_str(), h.state().team.open), ("Mine", true));
    shot(&mut h, "ready");
    h.get_by_label("Open it").click();
    h.run_steps(3);
    h.get_by_label("Don't Save").click();
    h.run_steps(3);
    assert_eq!(h.state().doc.world.meta.name, "Their valley");
    assert!(h.state().doc.is_modified(), "closing it asks");
    // A viewer changes nothing.
    let at = TilePos::new(1, 1);
    let was = height(&theirs, at);
    raise(h.state_mut(), at, 140.0);
    h.run_steps(3);
    assert_eq!(height(&h.state().doc.world, at), was);
    // The host makes them an editor.
    host.set_role(1, Role::Editor);
    until("the change is taken", || {
        host.turn(&mut theirs, &mut session, false, FRAME);
        h.step();
        if height(&h.state().doc.world, at) == was {
            raise(h.state_mut(), at, 140.0);
        }
        height(&theirs, at) == 140.0
    });
    window(&mut h);
    h.run_steps(3);
    shot(&mut h, "guest");
    // The host goes: the map stays.
    drop(host);
    until("the end is seen", || {
        h.step();
        h.state().team.side.is_none()
    });
    assert_eq!(height(&h.state().doc.world, at), 140.0);
    h.run_steps(3);
}
