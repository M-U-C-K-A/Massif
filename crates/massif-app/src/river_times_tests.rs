//! How long the River tool holds the interface: a hover, a click, a drag, a
//! notch of the wheel, on a small map and on the one MASSIF_RIVER_TIMES
//! names (opened, never written). Nothing is measured without it.

use super::tests::harness_with;
use super::*;
use egui::{Event, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use massif_core::generate::{GenParams, Landform, generate};
use std::time::{Duration, Instant};

/// The time this thread has worked, in ms.
fn thread_ms() -> f64 {
    #[cfg(unix)]
    {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
        t.tv_sec as f64 * 1e3 + t.tv_nsec as f64 / 1e6
    }
    #[cfg(not(unix))]
    {
        0.0
    }
}

/// A frame: the clock's ms and this thread's own.
fn frame(h: &mut Harness<'_, MassifApp>) -> [f64; 2] {
    let (t, c) = (Instant::now(), thread_ms());
    h.step();
    [t.elapsed().as_secs_f64() * 1e3, thread_ms() - c]
}

fn button(h: &mut Harness<'_, MassifApp>, p: Pos2, pressed: bool) -> [f64; 2] {
    h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    frame(h)
}

/// Frames until nothing of the river is being worked out.
fn rest(h: &mut Harness<'_, MassifApp>) -> f64 {
    let t = Instant::now();
    let mut still = 0;
    let still_for = 12;
    while still < still_for {
        std::thread::sleep(Duration::from_millis(8));
        h.step();
        let app = h.state();
        still = if app.tools.path_preview.busy() || app.tools.river_draft.as_ref().is_some_and(|d| d.settling()) { 0 } else { still + 1 };
        assert!(t.elapsed().as_secs() < 240, "never at rest");
    }
    t.elapsed().as_secs_f64() * 1e3
}

fn most(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0].max(b[0]), a[1].max(b[1])]
}

fn at(h: &Harness<'_, MassifApp>, p: (f32, f32)) -> Pos2 {
    h.state().maps.values().next().unwrap().screen_of(p.0 as f64, p.1 as f64)
}

/// The course of the river in hand.
fn course(h: &Harness<'_, MassifApp>) -> Vec<(f32, f32)> {
    if let Some(d) = &h.state().tools.river_hand {
        return d.road.plan.course.clone();
    }
    h.state().tools.river_draft.as_ref().map(|d| d.plan.course.clone()).unwrap_or_default()
}

fn gestures(h: &mut Harness<'_, MassifApp>, label: &str) {
    // The highest dry land near the middle, and the other end 700 blocks on.
    let sea = h.state().doc.world.meta.sea_level as f32;
    let top = |h: &Harness<'_, MassifApp>, x: i32, z: i32| crate::tools::probe(&h.state().doc, x, z).map_or(f32::MIN, |p| p.height);
    let source = (-300..300).step_by(20).flat_map(|z| (-600..0).step_by(20).map(move |x| (x, z))).max_by(|a, b| top(h, a.0, a.1).total_cmp(&top(h, b.0, b.1))).unwrap();
    println!("{label}: from {source:?} at {:.0}, the sea at {sea}", top(h, source.0, source.1));
    let source = (source.0 as f32, source.1 as f32);
    let m = h.state_mut().maps.values_mut().next().unwrap();
    (m.zoom, m.center) = (0.7, [source.0 as f64 + 350.0, source.1 as f64]);
    h.run_steps(8);
    let mut best = [[f64::MAX; 2]; 8];
    let mut waits = [f64::MAX; 3];
    for turn in 0..3 {
        let mut now = [[0.0f64; 2]; 8];
        // Over the land, the pointer at rest.
        for k in 0..6 {
            h.event(Event::PointerMoved(at(h, source) + vec2(k as f32 * 9.0, 14.0)));
            for _ in 0..3 {
                now[0] = most(now[0], frame(h));
            }
        }
        // Where it starts.
        let p = at(h, source);
        h.event(Event::PointerMoved(p));
        h.step();
        now[1] = most(button(h, p, true), button(h, p, false));
        now[1] = most(now[1], frame(h));
        waits[0] = waits[0].min(rest(h));
        // Where it ends.
        let p = at(h, (source.0 + 700.0, source.1 + 60.0 + turn as f32 * 3.0));
        h.event(Event::PointerMoved(p));
        h.step();
        now[2] = most(button(h, p, true), button(h, p, false));
        now[2] = most(now[2], frame(h));
        waits[1] = waits[1].min(rest(h));
        // Taken by its middle and pulled.
        let c = course(h);
        let from = at(h, c[c.len() / 2]);
        h.event(Event::PointerMoved(from));
        now[3] = frame(h);
        now[3] = most(now[3], button(h, from, true));
        let (mut steps, mut first) = (Vec::new(), Instant::now());
        for k in 1..=40 {
            h.event(Event::PointerMoved(from + vec2(k as f32 * 0.8, k as f32 * 3.0)));
            steps.push(frame(h));
            std::thread::sleep(Duration::from_millis(16).saturating_sub(first.elapsed()));
            first = Instant::now();
        }
        for (slot, take) in [(4, 20), (5, 39)] {
            now[slot] = [0, 1].map(|a| {
                let mut v: Vec<f64> = steps.iter().map(|s| s[a]).collect();
                v.sort_by(f64::total_cmp);
                v[take]
            });
        }
        let to = from + vec2(32.0, 120.0);
        now[6] = most(button(h, to, false), frame(h));
        waits[2] = waits[2].min(rest(h));
        // A notch of the wheel over the point.
        for _ in 0..3 {
            h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
            for _ in 0..2 {
                now[7] = most(now[7], frame(h));
            }
        }
        rest(h);
        for (b, n) in best.iter_mut().zip(now) {
            *b = [b[0].min(n[0]), b[1].min(n[1])];
        }
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").filter(|_| turn == 0) {
            let _ = h.render().map(|i| i.save(PathBuf::from(dir).join(format!("tool-{label}.png"))));
        }
        println!("{label}: blocks worked out in {:.0} ms", h.state().tools.path_preview.took.as_secs_f64() * 1e3);
        for pressed in [true, false] {
            h.event(Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
        }
        h.run_steps(4);
        assert!(course(h).is_empty(), "dropped");
    }
    for (name, b) in ["hover", "click: start", "click: end", "take hold", "drag, a step (median)", "drag, a step (worst)", "let go", "wheel"].iter().zip(best) {
        println!("{label}: {name:<22} {:7.1} ms by the clock, {:7.1} ms of the interface's thread", b[0], b[1]);
    }
    println!("{label}: blocks shown after {:.0} ms (start), {:.0} (end), {:.0} (let go)", waits[0], waits[1], waits[2]);
}

#[test]
fn the_river_tool_holds_the_interface_this_long() {
    let Some(path) = std::env::var_os("MASSIF_RIVER_TIMES").map(PathBuf::from) else { return };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(generate(&GenParams { tiles_x: 16, tiles_z: 8, landform: Landform::Hills, ..GenParams::default() }), None, 9);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools.select(Tool::River);
    }
    h.run_steps(5);
    for follow in [false, true] {
        h.state_mut().tools.river.follow_land = follow;
        gestures(&mut h, if follow { "small-follow" } else { "small-hand" });
    }
    if !path.is_file() {
        return;
    }
    let ctx = h.ctx.clone();
    h.state_mut().jobs.push(Job::open(&ctx, path));
    while !h.state().jobs.is_empty() {
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    h.run_steps(20);
    h.state_mut().dialog = None;
    h.state_mut().tools.select(Tool::River);
    for follow in [false, true] {
        h.state_mut().tools.river.follow_land = follow;
        gestures(&mut h, if follow { "16k-follow" } else { "16k-hand" });
    }
}
