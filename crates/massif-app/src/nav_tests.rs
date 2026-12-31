//! Moving in small worlds of blocks: grazing a wall, a house, a cave, a
//! cliff, the edges of maps small and huge, at 15 and at 120 frames a
//! second.

use super::*;
use egui::{pos2, vec2};

struct World {
    solid: fn(i32, i32, i32) -> bool,
    roof: i32,
}

impl Blocks for World {
    fn solid(&mut self, x: i32, y: i32, z: i32) -> bool {
        (0..self.roof).contains(&y) && (self.solid)(x, y, z)
    }
    fn fluid(&mut self, _: i32, _: i32, _: i32) -> bool {
        false
    }
    fn bottom(&self) -> i32 {
        0
    }
}

impl Land for World {
    fn cast(&mut self, o: V3, d: V3, most: f64) -> Option<f64> {
        // (Down to the blocks at once, from the sky.)
        let from = if o[1] > self.roof as f64 {
            if d[1] >= 0.0 {
                return None;
            }
            (o[1] - self.roof as f64) / -d[1]
        } else {
            0.0
        };
        crate::nav_land::first_solid(self, o, d, from, most.min(from + 2000.0))
    }
    fn floor(&mut self, eye: V3) -> Option<f64> {
        let (x, z) = (eye[0].floor() as i32, eye[2].floor() as i32);
        (0..self.roof).rev().filter(|&y| (y + 1) as f64 <= eye[1]).find(|&y| self.solid(x, y, z)).map(|y| (y + 1) as f64)
    }
    fn top(&mut self, x: i32, z: i32) -> Option<f64> {
        (0..self.roof).rev().find(|&y| self.solid(x, y, z)).map(|y| (y + 1) as f64)
    }
    fn roof(&self) -> f64 {
        self.roof as f64
    }
}

/// Ground up to 64 everywhere.
fn flat() -> World {
    World { solid: |_, y, _| y < 64, roof: 128 }
}

/// A wall one block thick at x 10, on flat ground.
fn wall() -> World {
    World { solid: |x, y, _| y < 64 || (x == 10 && y < 100), roof: 128 }
}

/// A closed house on flat ground: 9 × 9 blocks, 5 high, walls and roof one
/// block thick, round (0, 0).
fn house() -> World {
    World { solid: |x, y, z| y < 64 || (x.abs() <= 4 && z.abs() <= 4 && y < 69 && (x.abs() == 4 || z.abs() == 4 || y == 68)), roof: 128 }
}

/// A tunnel of 5 × 5 blocks along x, 30 blocks under the ground.
fn cave() -> World {
    World { solid: |_, y, z| y < 64 && !((30..35).contains(&y) && z.abs() <= 2), roof: 128 }
}

/// A cliff 60 blocks high at x 20.
fn cliff() -> World {
    World { solid: |x, y, _| y < if x >= 20 { 124 } else { 64 }, roof: 200 }
}

fn hand(dt: f64) -> Hand {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
    Hand {
        rect,
        fov: 50f32.to_radians(),
        dt,
        still: false,
        ghost: false,
        pointer: Some(rect.center()),
        pressed: false,
        turn: None,
        slide: None,
        zoom: 0.0,
        to_middle: false,
        forward: 0.0,
        keys: [0.0; 3],
        speed: 20.0,
        map: [-512.0, -512.0, 512.0, 512.0],
    }
}

fn camera(eye: V3, yaw: f32, pitch: f32, distance: f64) -> Camera {
    Eyes { at: eye, yaw, pitch, distance }.camera()
}

const EAST: f32 = -std::f32::consts::FRAC_PI_2;

/// `frames` frames of `hand`: the camera then, the eyes out of the blocks
/// all along.
fn run(nav: &mut Nav, mut c: Camera, hand: &Hand, land: &mut World, frames: usize) -> Camera {
    for k in 0..frames {
        c = nav.step(c, hand, land);
        assert!(hand.ghost || !inside(land, c.eye()), "frame {k}: in a block at {:?}", c.eye());
    }
    c
}

/// Until nothing moves any more: at rest, the camera is the very same.
fn rest(nav: &mut Nav, mut c: Camera, dt: f64, land: &mut World) -> Camera {
    let h = hand(dt);
    for _ in 0..(3.0 / dt) as usize {
        c = run(nav, c, &h, land, 1);
        if !nav.moving() {
            assert_eq!(nav.step(c, &h, land), c, "at rest, not a digit moves");
            assert!(nav.at_rest(&c, &h));
            return c;
        }
    }
    panic!("still moving after three seconds: {nav:?}");
}

/// The keys held `secs` seconds, then let go.
fn fly(c: Camera, keys: V3, speed: f64, secs: f64, fps: f64, land: &mut World) -> Camera {
    let mut nav = Nav::default();
    let c = nav.step(c, &hand(1.0 / fps), land);
    let h = Hand { keys, speed, ..hand(1.0 / fps) };
    let c = run(&mut nav, c, &h, land, (secs * fps).round() as usize);
    rest(&mut nav, c, 1.0 / fps, land)
}

/// Where the point `p` is seen: across, up and ahead of the eyes.
fn seen(c: &Camera, p: V3) -> V3 {
    let v = sub(p, c.eye());
    basis(c.yaw, c.pitch).map(|b| dot(v, b))
}

#[test]
fn grazing_a_wall_slides_along_it() {
    for degrees in [1.0f64, 10.0, 45.0, 80.0, 89.0] {
        for speed in [10.0, 1200.0] {
            for fps in [15.0, 120.0] {
                // Off the wall's line by so much, toward it.
                let yaw = std::f32::consts::PI - degrees.to_radians() as f32;
                let d = basis(yaw, 0.0)[0];
                let yaw = if d[0] < 0.0 { -yaw } else { yaw };
                let c = fly(camera([9.0, 70.0, 0.0], yaw, 0.0, 10.0), [1.0, 0.0, 0.0], speed, 1.0, fps, &mut wall());
                let e = c.eye();
                assert!(e[0] < 10.0 - EYE_RADIUS + 1e-6, "{degrees}° at {speed}, {fps} f/s: through the wall {e:?}");
                if degrees < 80.0 {
                    assert!(e[2].abs() > 5.0, "{degrees}° at {speed}, {fps} f/s: stuck to the wall {e:?}");
                }
                assert!((e[1] - 70.0).abs() < 1e-6, "neither up nor down: {e:?}");
            }
        }
    }
}

#[test]
fn flight_goes_as_far_at_15_and_at_120_frames_a_second() {
    for (from, keys) in [([0.0, 66.0, 0.0], [1.0, 0.0, 0.0]), ([0.0, 90.0, 0.0], [1.0, 1.0, 0.0]), ([0.0, 90.0, 0.0], [0.0, 0.0, 1.0]), ([0.0, 400.0, 0.0], [1.0, 0.0, -1.0])] {
        let go = |fps: f64| fly(camera(from, 0.4, 0.3, 50.0), keys, 20.0, 1.0, fps, &mut flat()).eye();
        let (a, b) = (go(15.0), go(120.0));
        assert!(dist(a, from) > 5.0 && dist(a, b) < 0.03 * dist(a, from), "{from:?}: {a:?} and {b:?}");
    }
    // Faster high over the land, and never under the ground.
    let gone = |y: f64| dist(fly(camera([0.0, y, 0.0], 0.0, 0.3, 50.0), [1.0, 0.0, 0.0], 20.0, 1.0, 60.0, &mut flat()).eye(), [0.0, y, 0.0]);
    assert!(gone(66.0) > 8.0 && gone(80.0) > gone(66.0) * 1.3 && gone(264.0) > gone(80.0) * 4.0, "{} {} {}", gone(66.0), gone(80.0), gone(264.0));
    let down = fly(camera([0.0, 90.0, 0.0], 0.0, 0.3, 50.0), [0.0, 0.0, -1.0], 400.0, 2.0, 15.0, &mut flat()).eye();
    assert!((down[1] - 64.0 - EYE_RADIUS).abs() < 1e-6, "on the ground: {down:?}");
}

#[test]
fn the_wheel_stops_before_what_it_aims_at() {
    for fps in [15.0, 120.0] {
        for (from, notch) in [([-30.0, 70.0, 0.5], 0.2), ([-3000.0, 70.0, 0.5], 1.5), ([5.0, 70.0, 0.5], 1.5)] {
            let mut land = wall();
            let mut nav = Nav::default();
            let c = nav.step(camera(from, EAST, 0.0, 300.0), &hand(1.0 / fps), &mut land);
            let c = run(&mut nav, c, &Hand { zoom: notch, ..hand(1.0 / fps) }, &mut land, 80);
            let e = c.eye();
            assert!((e[0] - (10.0 - STANDOFF)).abs() < 0.1, "a little before the wall, from {from:?}: {e:?}");
            assert!((c.distance as f64 - NEAREST).abs() < 0.1 && (e[1] - 70.0).abs() < 1e-3);
            // Back, as far.
            let back = run(&mut nav, c, &Hand { zoom: -notch, ..hand(1.0 / fps) }, &mut land, 5);
            assert!(back.eye()[0] < e[0] - 2.0, "and back: {:?}", back.eye());
        }
    }
    // The point under the pointer stays there, as it comes closer.
    let mut land = flat();
    let mut nav = Nav::default();
    let mut c = nav.step(camera([0.0, 160.0, 0.0], 0.7, 0.6, 100.0), &hand(0.01), &mut land);
    let p = pos2(900.0, 650.0);
    let h = Hand { pointer: Some(p), zoom: 0.2, ..hand(0.01) };
    let dir = ray(&Eyes::of(&c), &h, p);
    let point = along(c.eye(), dir, (160.0 - 64.0) / -dir[1]);
    for _ in 0..12 {
        c = run(&mut nav, c, &h, &mut land, 1);
        let to = sub(point, c.eye());
        assert!(dot(to, dir) / dist(point, c.eye()) > 1.0 - 1e-9);
    }
    assert!(c.eye()[1] < 80.0);
}

/// However far off the camera is, neither the wheel, a turn, a drag nor a
/// glide puts it in a closed house: a move of over 250 blocks in a frame
/// used to be made without a look at what stood in between.
#[test]
fn nothing_gets_into_a_closed_house() {
    let within = |e: V3| e[0].abs() < 5.0 && e[2].abs() < 5.0 && e[1] < 69.0;
    for fps in [15.0, 120.0] {
        for far in [20.0, 300.0, 2500.0] {
            for pitch in [0.05f32, 0.4, 1.2, 1.5] {
                let mut land = house();
                let mut nav = Nav::default();
                let back = Camera { target: [0.0, 66.0, 0.0], yaw: 0.3, pitch, distance: far };
                let mut c = nav.step(back, &hand(1.0 / fps), &mut land);
                for k in 0..60 {
                    let h = hand(1.0 / fps);
                    let h = match k % 3 {
                        0 => Hand { zoom: 1.5, ..h },
                        1 => Hand { turn: Some(vec2(200.0, 90.0 - k as f32)), ..h },
                        _ => Hand { slide: Some(vec2(-80.0, 300.0)), ..h },
                    };
                    c = run(&mut nav, c, &h, &mut land, 1);
                    assert!(!within(c.eye()), "{far} away, {pitch}: in the house at {:?}, frame {k}", c.eye());
                }
                let c = nav.go_to(c, Camera { target: [0.0, 90.0, 0.0], ..back }, &hand(1.0 / fps), &mut land);
                let c = rest(&mut nav, c, 1.0 / fps, &mut land);
                assert!(!within(c.eye()));
            }
        }
    }
}

/// Inside, the camera stays inside, whatever the hand does, but as a ghost.
#[test]
fn nothing_gets_out_of_a_room_or_a_cave() {
    for fps in [15.0, 120.0] {
        for (mut land, start, name) in [(house(), [0.5, 65.5, 0.5], "house"), (cave(), [0.5, 32.0, 0.5], "cave")] {
            let mut nav = Nav::default();
            let mut c = nav.step(camera(start, 0.3, 0.1, 20.0), &hand(1.0 / fps), &mut land);
            for k in 0..200 {
                let h = hand(1.0 / fps);
                let h = match k % 5 {
                    0 => Hand { zoom: 1.5, ..h },
                    1 => Hand { zoom: -1.5, ..h },
                    2 => Hand { turn: Some(vec2(150.0, 40.0 - (k % 90) as f32)), ..h },
                    3 => Hand { slide: Some(vec2(90.0, 200.0)), ..h },
                    _ => Hand { keys: [1.0, 0.3, 1.0], speed: 1200.0, ..h },
                };
                c = run(&mut nav, c, &h, &mut land, 1);
                let e = c.eye();
                let held = if name == "house" { e[0].abs() < 5.0 && e[2].abs() < 5.0 && e[1] < 68.0 } else { (30.0..35.0).contains(&e[1]) && e[2] > -2.0 && e[2] < 3.0 };
                assert!(held, "{name}, frame {k}: out at {e:?}");
            }
            let h = Hand { ghost: true, keys: [0.0, 0.0, 1.0], speed: 60.0, ..hand(1.0 / fps) };
            c = run(&mut nav, c, &h, &mut land, (2.0 * fps) as usize);
            assert!(c.eye()[1] > 65.0, "a ghost goes out of the {name}: {:?}", c.eye());
        }
    }
}

#[test]
fn a_cliff_stops_flight_and_a_drag_climbs_it() {
    for fps in [15.0, 120.0] {
        let e = fly(camera([0.0, 70.0, 0.0], EAST, 0.0, 30.0), [1.0, 0.0, 0.0], 1200.0, 1.0, fps, &mut cliff()).eye();
        assert!((e[0] - 20.0 + EYE_RADIUS).abs() < 1e-6 && (e[1] - 70.0).abs() < 1e-6, "at its foot: {e:?}");
        let mut land = cliff();
        let mut nav = Nav::default();
        let mut c = nav.step(camera([0.0, 70.0, 0.0], EAST, 0.5, 30.0), &hand(1.0 / fps), &mut land);
        // The hand draws the land down the view, again and again.
        for _ in 0..40 {
            for k in 1..=10 {
                c = run(&mut nav, c, &Hand { slide: Some(vec2(0.0, 40.0)), pointer: Some(pos2(600.0, 300.0 + 40.0 * k as f32)), ..hand(1.0 / fps) }, &mut land, 1);
            }
            c = run(&mut nav, c, &Hand { pressed: true, ..hand(1.0 / fps) }, &mut land, 1);
        }
        let e = c.eye();
        assert!(e[0] > 21.0 && e[1] > 124.0 && e[1] < 125.0, "over it: {e:?}");
    }
}

#[test]
fn a_drag_turns_about_the_point_under_the_pointer_and_holds_the_land() {
    let mut land = flat();
    let mut nav = Nav::default();
    let c = nav.step(camera([0.0, 110.0, 0.0], 0.7, 0.6, 400.0), &hand(0.016), &mut land);
    let p = pos2(850.0, 520.0);
    let h = Hand { pointer: Some(p), ..hand(0.016) };
    let dir = ray(&Eyes::of(&c), &h, p);
    let point = along(c.eye(), dir, (110.0 - 64.0) / -dir[1]);
    // Turned: seen at the same place of the view, as far.
    let mut t = nav;
    let turned = run(&mut t, c, &Hand { turn: Some(vec2(0.0, 0.0)), ..h }, &mut land, 1);
    let turned = run(&mut t, turned, &Hand { turn: Some(vec2(12.0, 5.0)), ..h }, &mut land, 8);
    assert!((turned.yaw - c.yaw).abs() > 0.5 && dist(seen(&turned, point), seen(&c, point)) < 1e-3, "{:?} {:?}", seen(&turned, point), seen(&c, point));
    // Moved: under the pointer still, at the same height.
    let mut s = nav;
    let mut at = p;
    let mut m = run(&mut s, c, &Hand { slide: Some(Vec2::ZERO), ..h }, &mut land, 1);
    for _ in 0..10 {
        let d = vec2(-17.0, 11.0);
        at += d;
        m = run(&mut s, m, &Hand { slide: Some(d), pointer: Some(at), ..h }, &mut land, 1);
        let dir = ray(&Eyes::of(&m), &h, at);
        assert!(dot(sub(point, m.eye()), dir) / dist(point, m.eye()) > 1.0 - 1e-9, "the land follows the pointer");
    }
    assert!((m.eye()[1] - 110.0).abs() < 1e-9 && (m.yaw, m.pitch) == (c.yaw, c.pitch));
    // Let go while moving, it dies away and ends; held still before, it
    // stays there.
    let on = rest(&mut s, m, 0.016, &mut land);
    assert!(dist(on.eye(), m.eye()) > 0.5);
    let on = run(&mut s, on, &Hand { slide: Some(vec2(20.0, 0.0)), pointer: Some(at), ..h }, &mut land, 5);
    let on = run(&mut s, on, &Hand { slide: Some(Vec2::ZERO), pointer: Some(at), ..h }, &mut land, 30);
    assert_eq!(rest(&mut s, on, 0.016, &mut land), on);
}

#[test]
fn what_a_drag_leaves_goes_as_far_at_every_frame_rate() {
    let gone = |fps: f64| {
        let mut land = flat();
        let mut nav = Nav::default();
        let mut c = nav.step(camera([0.0, 110.0, 0.0], 0.0, 0.9, 60.0), &hand(1.0 / fps), &mut land);
        let mut p = pos2(300.0, 400.0);
        // 600 points a second, for half a second.
        for _ in 0..(fps * 0.5) as usize {
            let d = vec2((600.0 / fps) as f32, 0.0);
            p += d;
            c = run(&mut nav, c, &Hand { slide: Some(d), pointer: Some(p), ..hand(1.0 / fps) }, &mut land, 1);
        }
        dist(rest(&mut nav, c, 1.0 / fps, &mut land).eye(), c.eye())
    };
    let (a, b) = (gone(15.0), gone(120.0));
    assert!(a > 1.0 && (a / b - 1.0).abs() < 0.15, "{a} and {b}");
}

/// Tiny maps and huge ones: over the edge and back, never lost, never under
/// the world.
#[test]
fn the_edges_of_tiny_and_huge_maps() {
    let tiny: fn(i32, i32, i32) -> bool = |x, y, z| y < 64 && (-32..32).contains(&x) && (-32..32).contains(&z);
    let huge: fn(i32, i32, i32) -> bool = |x, y, z| y < 64 && (-20_000..20_000).contains(&x) && (-20_000..20_000).contains(&z);
    for (side, y, solid) in [(64.0, 80.0, tiny), (40_000.0, 900.0, huge)] {
        let mut land = World { solid, roof: 128 };
        let map = [-side / 2.0, -side / 2.0, side / 2.0, side / 2.0];
        let mut nav = Nav::default();
        let mut c = nav.step(camera([side / 2.0 - 5.0, y, 0.0], EAST, 0.3, 50.0), &Hand { map, ..hand(0.066) }, &mut land);
        c = run(&mut nav, c, &Hand { map, keys: [1.0, 0.0, 0.0], speed: 1200.0, ..hand(0.066) }, &mut land, 600);
        let far = Hand { map, ..hand(0.066) }.far();
        assert!(c.eye()[0] <= side / 2.0 + far + 1e-6 && c.eye()[0] > side / 2.0 + 100.0, "{:?}", c.eye());
        c = run(&mut nav, c, &Hand { map, keys: [0.0, 0.0, -1.0], speed: 1200.0, ..hand(0.066) }, &mut land, 600);
        assert!(c.eye()[1] >= EYE_RADIUS - 1e-9 && c.eye()[1] < 1.0, "on the world's floor: {:?}", c.eye());
        // Out, it stops somewhere, and the wheel brings it back.
        c = run(&mut nav, c, &Hand { map, zoom: -1.5, ..hand(0.066) }, &mut land, 100);
        let out = c.eye();
        assert!(out.iter().all(|v| v.abs() <= side / 2.0 + far + 200.0), "{out:?}");
        let home = Camera { target: [0.0, 64.0, 0.0], yaw: 0.65, pitch: 0.62, distance: side as f32 };
        let c = nav.go_to(c, home, &Hand { map, ..hand(0.066) }, &mut land);
        let c = rest(&mut nav, c, 0.066, &mut land);
        assert!(dist(c.eye(), home.eye()) < 1e-3 * side, "home again: {:?}", c.eye());
    }
}

#[test]
fn eyes_in_blocks_come_out_gently() {
    let mut land = wall();
    // Put there by something else: out at once, on the near side.
    let c = Nav::default().step(camera([10.4, 80.0, 0.0], 0.0, 0.0, 20.0), &hand(0.016), &mut land);
    assert!(!inside(&mut land, c.eye()) && (c.eye()[1] - 80.0).abs() < 1.0, "{:?}", c.eye());
    // Deep in the ground: over it.
    let c = Nav::default().step(camera([0.0, 20.0, 0.0], 0.0, 0.0, 20.0), &hand(0.016), &mut land);
    assert!(!inside(&mut land, c.eye()) && c.eye()[1] < 65.0, "{:?}", c.eye());
    // Spectator turned off in the ground: a frame moves it little, and it
    // gets out; at once with Reduce motion.
    for fps in [15.0, 120.0] {
        let mut nav = Nav::default();
        let mut c = nav.step(camera([0.0, 58.0, 0.0], 0.0, 0.2, 20.0), &Hand { ghost: true, ..hand(1.0 / fps) }, &mut land);
        assert_eq!(c.eye()[1].round(), 58.0);
        let mut n = nav;
        let at_once = n.step(c, &Hand { still: true, ..hand(1.0 / fps) }, &mut land).eye();
        assert!(!inside(&mut land, at_once));
        // Not only out: where the land shows, over it, keys held or not.
        let up = 64.0 + LOW;
        assert!((at_once[1] - up).abs() < 0.01, "{at_once:?}");
        let mut frames = 0.0;
        while frames == 0.0 || nav.coming_out() {
            let next = nav.step(c, &Hand { keys: [1.0, 0.0, 0.0], ..hand(1.0 / fps) }, &mut land);
            assert!(dist(next.eye(), c.eye()) < (up - 58.0) * (1.0 - (-GLIDE / fps).exp()) + 1e-6, "no jump");
            c = next;
            frames += 1.0;
            assert!(frames < 2.0 * fps, "out within two seconds");
        }
        assert!((c.yaw, c.pitch) == (0.0, 0.2) && (c.eye()[1] - up).abs() < 0.01, "{:?}", c.eye());
    }
}

/// Spectator turned off beside a cave: into it, not up over the land.
#[test]
fn a_ghost_turned_off_beside_a_cave_stays_in_it() {
    let mut land = cave();
    let mut nav = Nav::default();
    let mut c = nav.step(camera([0.0, 28.0, 0.0], 0.0, 0.2, 20.0), &Hand { ghost: true, ..hand(0.016) }, &mut land);
    c = nav.step(c, &Hand { still: true, ..hand(0.016) }, &mut land);
    assert!(!inside(&mut land, c.eye()) && (30.0..35.0).contains(&c.eye()[1]), "{:?}", c.eye());
}

#[test]
fn looking_somewhere_stops_before_what_is_in_the_way() {
    let mut land = house();
    let mut nav = Nav::default();
    let c = nav.step(camera([30.0, 90.0, 30.0], 0.785, 0.55, 40.0), &hand(0.016), &mut land);
    // In close on what is in the middle, half the way.
    let before = land.cast(c.eye(), basis(c.yaw, c.pitch)[0], 500.0).unwrap();
    assert!(nav.look_at(c, &hand(0.016), &mut land, hand(0.016).rect.center(), true));
    let near = rest(&mut nav, c, 0.016, &mut land);
    let after = land.cast(near.eye(), basis(near.yaw, near.pitch)[0], 500.0).unwrap();
    assert!((after - before * 0.5).abs() < 0.1, "{before} then {after}");
    // The sky: nothing.
    let up = camera(near.eye(), near.yaw, -0.9, 20.0);
    assert!(!nav.look_at(up, &hand(0.016), &mut land, hand(0.016).rect.center(), true));
}
