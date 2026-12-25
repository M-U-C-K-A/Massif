//! How long a whole still and a whole film of the Render page take, from the
//! button to the file (MASSIF_RENDER_TIMES: how many of each, the best is
//! told), the interface drawn 60 times a second.

use super::tests::harness_sized;
use super::*;
use crate::layout::Side;
use std::time::{Duration, Instant};

#[test]
fn a_whole_still_and_a_whole_film() {
    let Some(times) = std::env::var("MASSIF_RENDER_TIMES").ok().and_then(|v| v.parse::<u32>().ok()) else { return };
    let mut h = harness_sized(ThemeChoice::Light, 1.0, 6);
    h.run_steps(3);
    h.state_mut().doc.world.meta.render_traced = true;
    h.state_mut().layout.show_side(Side::Render);
    h.run_steps(3);
    let started = Instant::now();
    while h.state().render_side.building() && started.elapsed().as_secs() < 120 {
        h.step();
    }
    h.run_steps(4);
    let frame = |h: &mut egui_kittest::Harness<'static, MassifApp>| {
        let next = Instant::now() + Duration::from_micros(16_667);
        h.step();
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    };
    let dir = std::env::temp_dir().join(format!("massif-render-times-{}", std::process::id()));
    let (mut still, mut film, mut frames) = (f64::MAX, f64::MAX, 0);
    for _ in 0..times {
        std::fs::create_dir_all(&dir).unwrap();
        let began = Instant::now();
        h.state_mut().render_side.save_still(dir.join("still.png"), [1920, 1080], 64);
        while !dir.join("still.png").exists() && began.elapsed().as_secs() < 300 {
            frame(&mut h);
        }
        still = still.min(began.elapsed().as_secs_f64());
        let pose = h.state().render_side.pose_now().unwrap();
        let mut end = pose;
        end.eye[0] += 4.0;
        end.target[0] += 4.0;
        let mut anim = massif_core::animation::Animation { fps: 12, duration: 1.0, ..Default::default() };
        anim.set(0.0, pose);
        anim.set(1.0, end);
        frames = anim.frames();
        let began = Instant::now();
        h.state_mut().render_side.render_movie(anim, dir.clone(), true, [1920, 1080], 16);
        while h.state().render_side.movie_state().0 && began.elapsed().as_secs() < 300 {
            frame(&mut h);
        }
        assert!(matches!(h.state().render_side.movie_state(), (false, Some(Ok(_)))), "{:?}", h.state().render_side.movie_state());
        film = film.min(began.elapsed().as_secs_f64());
        let _ = std::fs::remove_dir_all(&dir);
    }
    eprintln!("1920 × 1080: a still of 64 samples {still:.2} s; a film of {frames} frames of 16 samples {film:.2} s; best of {times}");
}
