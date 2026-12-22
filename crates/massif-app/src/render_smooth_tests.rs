//! The Render Viewport in Rendered mode on the user's scene: the Alpine
//! range sample with trees, at sunset, under clouds, the lens open; what is
//! left of the graphics card to the interface (MASSIF_PERF: the timings;
//! MASSIF_SNAPSHOT_DIR: the view).

use super::tests::harness_with;
use super::*;
use egui_kittest::kittest::Queryable;
use massif_core::treepack::TreeKind;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn the_interface_stays_smooth_beside_the_render() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let mut h = harness_with(ThemeChoice::Dark, 2.0);
    h.set_size(egui::vec2(1920.0, 1160.0));
    h.run_steps(3);
    h.state_mut().has_map = false;
    h.state_mut().open_home(crate::home::Page::NewMap);
    h.run_steps(3);
    h.get_by_label("Alpine range").click();
    h.run_steps(2);
    let started = Instant::now();
    while h.state().sample.is_some() || !h.state().jobs.is_empty() {
        assert!(started.elapsed().as_secs() < 180, "the sample was not made");
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    let world = {
        let mut world = h.state().doc.world.clone();
        let sea = world.meta.sea_level as f32;
        let kinds = [TreeKind::TallSpruce.install(&mut world.registry), TreeKind::BigOak.install(&mut world.registry)];
        let positions: Vec<massif_core::TilePos> = world.dims[0].ground().positions().collect();
        for pos in positions {
            let (ox, oz) = pos.origin();
            let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..massif_core::TILE_AREA {
                let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
                let wood = ((x as f32 * 0.021).sin() + (z as f32 * 0.017).cos() + ((x + z) as f32 * 0.009).sin()) / 3.0;
                if tile.top.get(i) > sea + 1.0 && wood > -0.2 {
                    tile.objects.set(i, kinds[(wood > 0.4) as usize]);
                }
            }
        }
        world.meta.render_traced = true;
        world
    };
    {
        let app = h.state_mut();
        app.tour = None;
        app.tour_wanted = false;
        app.doc = crate::doc::Document::new(world, None, 77);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.blocks.catalogue = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
        app.layout.show_side(crate::layout::Side::Render);
    }
    h.run_steps(3);
    let started = Instant::now();
    while h.state().render_side.building() && started.elapsed().as_secs() < 180 {
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    {
        let side = &mut h.state_mut().render_side;
        let sea = side.light_mut().cloud_height - 1200.0;
        let (hour, sky) = massif_render::camera::sky_preset(2, side.light_mut(), sea, sea);
        side.set_look(|l| *l = massif_render::Light { sun_azimuth: l.sun_azimuth, sun_elevation: l.sun_elevation, aperture: 1.31, focus: 100.0, ..sky }, hour, 50.0);
    }
    // MASSIF_RENDER_STYLE: in this style (3 Comic, 4 Neon, 5 Old Map,
    // 6 Paper Cut, 7 Ukiyo-e; in an ink, 256 more for each of its number).
    if let Some(style) = std::env::var("MASSIF_RENDER_STYLE").ok().and_then(|s| s.parse().ok()) {
        let app = h.state_mut();
        app.render_side.set_style(&mut app.doc, style);
    }
    h.run_steps(2);
    let (device, queue) = h.state().render_side.gpu().unwrap();
    let pose = h.state().render_side.pose_now().unwrap();
    let ground = pose.target;
    // Two thirds of the way to it, over the trees there.
    let eye = std::array::from_fn::<f64, 3, _>(|k| ground[k] + (pose.eye[k] - ground[k]) * 0.35);
    let top = h.state().render_side.surface(eye[0], eye[2]);
    let near = ([eye[0], eye[1].max(top + 12.0), eye[2]], ground);
    eprintln!("near: from {:?}, the ground at {top}, to {ground:?}", near.0);
    for (name, view) in [("as it opens", None), ("near", Some(near))] {
        if let Some((eye, target)) = view {
            h.state_mut().render_side.set_view(eye, target);
        }
        for moving in [false, true] {
            // (Past the first frames, whose shaders are being made.)
            let started = Instant::now();
            while started.elapsed().as_secs() < 2 {
                h.step();
                std::thread::sleep(Duration::from_millis(4));
            }
            let mut waits = Vec::new();
            let mut work = Vec::new();
            let (started, before) = (Instant::now(), h.state().render_side.samples());
            while started.elapsed().as_secs() < 5 {
                let began = Instant::now();
                if moving {
                    h.state_mut().render_side.orbit_about(ground, 0.004);
                }
                h.step();
                work.push(began.elapsed());
                // The interface's own picture: as soon as all sent before it
                // is done.
                let (tx, rx) = std::sync::mpsc::channel();
                let sent = Instant::now();
                queue.submit([device.create_command_encoder(&Default::default()).finish()]);
                queue.on_submitted_work_done(move || {
                    let _ = tx.send(());
                });
                while rx.try_recv().is_err() {
                    device.poll(wgpu::PollType::Poll).unwrap();
                    std::thread::sleep(Duration::from_micros(100));
                }
                waits.push(sent.elapsed());
                std::thread::sleep(Duration::from_micros(16_667).saturating_sub(began.elapsed()));
            }
            let took = started.elapsed().as_secs_f64();
            let added = h.state().render_side.samples().saturating_sub(before);
            waits.sort();
            work.sort();
            let ms = |all: &[Duration], k: f64| all[((all.len() - 1) as f64 * k) as usize].as_secs_f64() * 1000.0;
            eprintln!(
                "{name}{}: {:.0} frames a second; the graphics card waited for {:.1} ms (middle), {:.1} (95 %), {:.1} (worst); a frame's work {:.1} ms (middle), {:.1} (95 %), {:.1} (worst); {:.1} samples a second",
                if moving { ", turning" } else { "" },
                waits.len() as f64 / took,
                ms(&waits, 0.5),
                ms(&waits, 0.95),
                ms(&waits, 1.0),
                ms(&work, 0.5),
                ms(&work, 0.95),
                ms(&work, 1.0),
                added as f64 / took
            );
            if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
                std::thread::sleep(Duration::from_millis(200));
                let (w, hh, rgba) = h.state().render_side.image().unwrap();
                eprintln!("  {w} × {hh}");
                image::save_buffer(dir.join(format!("smooth-app-{}-{moving}.png", name.replace(' ', "-"))), &rgba, w, hh, image::ColorType::Rgba8).unwrap();
            }
        }
    }
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        h.state_mut().settings.reduce_motion = crate::access::Follow::On;
        let started = Instant::now();
        while h.state().render_side.samples() < 64 && started.elapsed().as_secs() < 60 {
            h.step();
        }
        std::thread::sleep(Duration::from_secs(2));
        h.run_steps(4);
        h.render().unwrap().save(dir.join("smooth-app-window.png")).unwrap();
    }
}
