//! The Building Designer's camera: the house stands still and the eyes go
//! round it. It moves by [`crate::nav`], as every 3D view does, with a
//! house's own ways: turning is always about the middle of the house, which
//! keeps its place on the screen; the wheel comes toward what is under the
//! pointer; the eyes stay over the ground, the right way up, out of the
//! house and with the house in view. Nothing drifts once the hand lets go,
//! and nothing but the hand and the view buttons moves it: a house that
//! grows does not.
//!
//! In the view's space the ground's top is at 0, y up, in blocks.

use crate::nav::{Hand, Land, Nav};
use crate::view3d::Camera;
use egui::{Pos2, Rect, Vec2, pos2};
use glam::Vec3;

/// The vertical field of view, the other 3D views'.
pub const FOV: f32 = 50.0 * std::f32::consts::PI / 180.0;
/// How low and how high the view looks down.
const PITCH: (f32, f32) = (0.03, 1.5);
/// The eyes keep this high over the ground, and the wheel stops this far
/// from a wall: a cell added there leaves them out of it.
const LOW: f32 = 1.2;
const BEFORE: f64 = 5.0;
/// The share of the view's half width the house takes at most, framed.
const WIDE: f32 = 0.86;
/// The points kept free over it for the words, and under it for the tools.
const HEAD: f32 = 48.0;
const FOOT: f32 = 76.0;

/// The ways to see the house whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// Its front and a side, from above: as it opens.
    Quarter,
    Front,
    Side,
    Top,
}

impl Seen {
    fn angles(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        // (The door is on the north.)
        match self {
            Seen::Quarter => (PI + 0.62, 0.32),
            Seen::Front => (PI, 0.12),
            Seen::Side => (PI + FRAC_PI_2, 0.12),
            Seen::Top => (PI, 1.5),
        }
    }
}

/// The room the house takes: the box of each of its cells, its roofs too.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Room {
    pub boxes: Vec<([f32; 3], [f32; 3])>,
    /// How far round it the next cells go on the ground: framed with it.
    pub beside: f32,
}

impl Room {
    pub fn bounds(&self) -> (Vec3, Vec3) {
        if self.boxes.is_empty() {
            return (Vec3::ZERO, Vec3::splat(5.0));
        }
        self.boxes.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), (a, b)| (lo.min(Vec3::from_array(*a)), hi.max(Vec3::from_array(*b))))
    }

    pub fn middle(&self) -> Vec3 {
        let (lo, hi) = self.bounds();
        (lo + hi) * 0.5
    }

    fn holds(&self, p: Vec3) -> bool {
        self.boxes.iter().any(|(a, b)| (0..3).all(|k| p[k] > a[k] - 0.5 && p[k] < b[k] + 0.5))
    }

    /// How far along `d` from `o` its first wall is.
    fn cast(&self, o: Vec3, d: Vec3) -> Option<f32> {
        let inv = d.map(|v| if v.abs() < 1e-9 { 1e9f32.copysign(v) } else { 1.0 / v });
        self.boxes
            .iter()
            .filter_map(|(a, b)| {
                let (a, b) = ((Vec3::from_array(*a) - o) * inv, (Vec3::from_array(*b) - o) * inv);
                let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
                (enter <= leave && enter > 0.0).then_some(enter)
            })
            .min_by(f32::total_cmp)
    }
}

/// The ground and the house, as the eyes meet them.
struct Around<'a>(&'a Room);

impl crate::player::Blocks for Around<'_> {
    fn solid(&mut self, _: i32, y: i32, _: i32) -> bool {
        y < 1
    }

    fn fluid(&mut self, _: i32, _: i32, _: i32) -> bool {
        false
    }

    fn bottom(&self) -> i32 {
        0
    }
}

impl Land for Around<'_> {
    fn cast(&mut self, o: [f64; 3], d: [f64; 3], _: f64) -> Option<f64> {
        let (o, d) = (Vec3::from_array(o.map(|v| v as f32)), Vec3::from_array(d.map(|v| v as f32)));
        let ground = (d.y < -1e-4).then(|| -o.y / d.y);
        self.0.cast(o, d).into_iter().chain(ground).min_by(f32::total_cmp).map(|t| (t as f64 - BEFORE).max(0.1))
    }

    fn floor(&mut self, _: [f64; 3]) -> Option<f64> {
        Some(0.0)
    }

    fn top(&mut self, _: i32, _: i32) -> Option<f64> {
        Some(1.0)
    }

    fn roof(&self) -> f64 {
        1.0
    }

    /// The house is turned about its middle and moved with it, wherever the
    /// hand takes it.
    fn held(&mut self, _: [f64; 3], _: [f64; 3]) -> Option<[f64; 3]> {
        Some(self.0.middle().to_array().map(f64::from))
    }
}

/// Right, up and back (towards the eye) of a view.
fn axes(yaw: f32, pitch: f32) -> [Vec3; 3] {
    let ((sy, cy), (sp, cp)) = (yaw.sin_cos(), pitch.sin_cos());
    [Vec3::new(cy, 0.0, -sy), Vec3::new(-sp * sy, cp, -sp * cy), Vec3::new(cp * sy, sp, cp * cy)]
}

pub fn eye_of(c: &Camera) -> Vec3 {
    Vec3::from_array(c.eye().map(|v| v as f32))
}

fn camera_at(eye: Vec3, yaw: f32, pitch: f32, distance: f32) -> Camera {
    let distance = distance.max(3.0);
    Camera { target: (eye - axes(yaw, pitch)[2] * distance).to_array().map(f64::from), yaw, pitch, distance }
}

/// What the hand does over the view in a frame, in points.
#[derive(Debug, Clone, Copy, Default)]
pub struct Moves {
    pub turn: Option<Vec2>,
    pub slide: Option<Vec2>,
    /// Closer by this (as e to its power).
    pub zoom: f32,
    pub pointer: Option<Pos2>,
    pub pressed: bool,
}

/// The camera, and how it is being moved.
#[derive(Default)]
pub struct Orbit {
    camera: Option<Camera>,
    nav: Nav,
    /// On its way to a view of the whole house.
    gliding: bool,
}

impl Orbit {
    /// The camera in a view of `size`: of the whole house until it is moved.
    pub fn camera(&mut self, room: &Room, size: Vec2) -> Camera {
        *self.camera.get_or_insert_with(|| {
            let (yaw, pitch) = Seen::Quarter.angles();
            fit(room, yaw, pitch, size)
        })
    }

    /// The camera as last drawn.
    #[cfg(test)]
    pub fn now(&self) -> Option<Camera> {
        self.camera
    }

    /// The whole house at once, along `yaw` and `pitch`.
    #[cfg(test)]
    pub fn look(&mut self, room: &Room, size: Vec2, yaw: f32, pitch: f32) {
        self.camera = Some(fit(room, yaw, pitch, size));
    }

    /// Whether it goes on by itself: another frame is wanted.
    pub fn moving(&self) -> bool {
        self.gliding
    }

    /// Frames the whole house, seen as `seen` or as it is seen now: gliding
    /// there, or at once with `still`.
    pub fn frame(&mut self, room: &Room, rect: Rect, seen: Option<Seen>, still: bool) {
        let now = self.camera(room, rect.size());
        let (yaw, pitch) = seen.map_or((now.yaw, now.pitch), Seen::angles);
        let goal = fit(room, yaw, pitch, rect.size());
        let hand = hand(rect, &Moves::default(), 1.0 / 60.0, still);
        self.camera = Some(self.nav.go_to(now, goal, &hand, &mut Around(room)));
        self.gliding = self.nav.moving();
    }

    /// A frame of `dt` seconds of the hand's moves over the view `rect`.
    pub fn step(&mut self, room: &Room, rect: Rect, moves: &Moves, dt: f32, still: bool) {
        let was = self.camera(room, rect.size());
        let asked = moves.turn.is_some() || moves.slide.is_some() || moves.zoom != 0.0;
        if !asked && !self.gliding {
            return;
        }
        self.gliding &= !asked;
        // (Nothing coasts: only the way to a view of the whole glides.)
        let mut hand = hand(rect, moves, dt, still || !self.gliding);
        if let Some(d) = &mut hand.turn {
            let turn = crate::nav::TURN as f32;
            d.y = d.y.clamp((PITCH.0 - was.pitch).min(0.0) / turn, (PITCH.1 - was.pitch).max(0.0) / turn);
        }
        let start = self.nav;
        let mut land = Around(room);
        let mut next = self.nav.step(was, &hand, &mut land);
        if !self.gliding {
            next = in_view(room, next, rect.size());
            // Stopped by the ground or by the house, round it the hand still
            // turns the view, but no further down.
            let stopped = |c: &Camera| (eye_of(c).y < LOW + 0.02 && c.pitch < was.pitch) || (room.holds(eye_of(c)) && !room.holds(eye_of(&was)));
            if stopped(&next) {
                self.nav = start;
                next = match &mut hand.turn {
                    Some(d) => {
                        d.y = 0.0;
                        Some(self.nav.step(was, &hand, &mut land)).filter(|c| !stopped(c)).unwrap_or(was)
                    }
                    None => was,
                };
            }
        }
        self.nav.keep(next);
        self.gliding &= self.nav.moving();
        self.camera = Some(next);
    }

    /// Where a point of the view's space shows in `rect`, and how near the
    /// eye it is (more is nearer); none when it is behind it.
    pub fn projector(&self, rect: Rect) -> impl Fn([f32; 3]) -> Option<(Pos2, f32)> + use<> {
        let c = self.camera.unwrap_or_default();
        let (eye, [right, up, back]) = (eye_of(&c), axes(c.yaw, c.pitch));
        let focal = rect.height() * 0.5 / (FOV * 0.5).tan();
        move |p| {
            let v = Vec3::from_array(p) - eye;
            let far = -v.dot(back);
            (far > 0.1).then(|| (pos2(rect.center().x + v.dot(right) * focal / far, rect.center().y - v.dot(up) * focal / far), -far))
        }
    }

    /// The eye, and the way from it through the point `p` of the view.
    pub fn ray(&self, rect: Rect, p: Pos2) -> (Vec3, Vec3) {
        let c = self.camera.unwrap_or_default();
        let [right, up, back] = axes(c.yaw, c.pitch);
        let focal = rect.height() * 0.5 / (FOV * 0.5).tan();
        let v = p - rect.center();
        (eye_of(&c), (right * v.x - up * v.y - back * focal).normalize())
    }
}

fn hand(rect: Rect, m: &Moves, dt: f32, still: bool) -> Hand {
    Hand { rect, fov: FOV, dt: dt as f64, still, ghost: false, pointer: m.pointer.or(Some(rect.center())), pressed: m.pressed, turn: m.turn, slide: m.slide, zoom: m.zoom as f64, to_middle: false, forward: 0.0, keys: [0.0; 3], speed: 0.0, map: [-64.0, -64.0, 64.0, 64.0] }
}

/// The camera that shows all of `room` along `yaw` and `pitch`.
fn fit(room: &Room, yaw: f32, pitch: f32, size: Vec2) -> Camera {
    let tan = (FOV * 0.5).tan();
    let tall = size.y.max(1.0);
    let (head, foot) = ((2.0 * HEAD / tall).min(0.5), (2.0 * FOOT / tall).min(0.8));
    let (kx, ky) = (tan * size.x / tall * WIDE, tan * (2.0 - head - foot) * 0.5);
    let raised = (foot - head) * 0.5;
    let next = room.boxes.iter().filter(|(a, _)| room.beside > 0.0 && a[1] < 1.0).map(|(a, b)| ([a[0] - room.beside, 0.0, a[2] - room.beside], [b[0] + room.beside, b[1].min(5.0), b[2] + room.beside]));
    let [right, up, back] = axes(yaw, pitch);
    let mut m = [f32::MIN; 4];
    for (a, b) in room.boxes.iter().copied().chain(next) {
        for k in 0..8 {
            let p = Vec3::new([a, b][k & 1][0], [a, b][k >> 1 & 1][1], [a, b][k >> 2][2]);
            let (r, u, b) = (p.dot(right), p.dot(up), p.dot(back));
            m = [m[0].max(r + kx * b), m[1].max(-r + kx * b), m[2].max(u + ky * b), m[3].max(-u + ky * b)];
        }
    }
    let middle = room.middle().dot(back);
    let d = ((m[0] + m[1]) / (2.0 * kx)).max((m[2] + m[3]) / (2.0 * ky)).max(middle + 14.0);
    let eye = right * ((m[0] - m[1]) * 0.5) + up * ((m[2] - m[3]) * 0.5 - (d - middle) * tan * raised) + back * d;
    camera_at(eye.with_y(eye.y.max(LOW + 0.1)), yaw, pitch, d - middle)
}

/// `c` brought back to where the house still shows, and no further from it
/// than four times what frames it.
fn in_view(room: &Room, c: Camera, size: Vec2) -> Camera {
    let (lo, hi) = room.bounds();
    let (m, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    let most = fit(room, c.yaw, c.pitch, size).distance * 4.0;
    let [right, up, back] = axes(c.yaw, c.pitch);
    let mut eye = eye_of(&c);
    let off = eye - m;
    if off.length() > most {
        eye = m + off * (most / off.length());
    }
    let tan = (FOV * 0.5).tan();
    let v = m - eye;
    let far = (-v.dot(back)).max(1.0);
    for (axis, k) in [(right, tan * size.x / size.y.max(1.0)), (up, tan)] {
        let (at, room) = (v.dot(axis), far * k * 0.8 + half.dot(axis.abs()) * 0.5);
        eye += axis * (at - at.clamp(-room, room));
    }
    if eye == eye_of(&c) { c } else { camera_at(eye.with_y(eye.y.max(LOW)), c.yaw, c.pitch, c.distance) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    fn room() -> Room {
        Room { boxes: vec![([0.0, 0.0, 0.0], [9.0, 8.0, 5.0]), ([0.0, 0.0, 4.0], [5.0, 8.0, 9.0])], beside: 4.0 }
    }

    fn view() -> Rect {
        Rect::from_min_size(pos2(20.0, 40.0), vec2(960.0, 540.0))
    }

    fn step(o: &mut Orbit, r: &Room, m: Moves) -> Camera {
        o.step(r, view(), &Moves { pointer: m.pointer.or(Some(pos2(700.0, 200.0))), ..m }, 1.0 / 60.0, false);
        o.now().unwrap()
    }

    fn shows(o: &Orbit, p: Vec3) -> Pos2 {
        o.projector(view())(p.to_array()).expect("before the eyes").0
    }

    /// Wherever the hand is, turning keeps the middle of the house where it
    /// shows, as far from the eyes, over the ground and the right way up; and
    /// it stops with the hand.
    #[test]
    fn a_drag_turns_about_the_middle_of_the_house() {
        let (mut o, r) = (Orbit::default(), room());
        o.camera(&r, view().size());
        let (at, far) = (shows(&o, r.middle()), (eye_of(&o.now().unwrap()) - r.middle()).length());
        let start = o.now().unwrap();
        for k in 0..400 {
            let d = vec2(if k % 3 == 0 { 9.0 } else { 4.0 }, if k < 200 { -7.0 } else { 8.0 });
            let c = step(&mut o, &r, Moves { turn: Some(d), ..Default::default() });
            let e = eye_of(&c);
            assert!(e.y >= LOW - 0.01 && (0.0..=1.51).contains(&c.pitch), "{e} {}", c.pitch);
            assert!((shows(&o, r.middle()) - at).length() < 1.5, "{k}: {:?} {at:?}", shows(&o, r.middle()));
            assert!(((e - r.middle()).length() - far).abs() < 0.05);
        }
        let end = o.now().unwrap();
        assert!(end.yaw != start.yaw && end.pitch > 1.4);
        for _ in 0..30 {
            assert_eq!(step(&mut o, &r, Moves::default()), end, "it stops with the hand");
        }
    }

    /// A house that grows moves nothing; framing it again shows all of it.
    #[test]
    fn a_cell_added_leaves_the_camera_where_it_is() {
        let (mut o, mut r) = (Orbit::default(), room());
        o.camera(&r, view().size());
        step(&mut o, &r, Moves { turn: Some(vec2(60.0, -20.0)), ..Default::default() });
        let was = o.now().unwrap();
        r.boxes.push(([8.0, 0.0, 0.0], [21.0, 13.0, 5.0]));
        for _ in 0..10 {
            assert_eq!(step(&mut o, &r, Moves::default()), was);
        }
        o.frame(&r, view(), None, false);
        for _ in 0..200 {
            step(&mut o, &r, Moves::default());
        }
        assert!(!o.moving());
        let project = o.projector(view());
        for (a, b) in &r.boxes {
            for p in [*a, *b, [a[0], b[1], a[2]], [b[0], a[1], b[2]]] {
                assert!(view().contains(project(p).unwrap().0), "{p:?}");
            }
        }
    }

    /// The wheel comes toward what is under the pointer, which stays there,
    /// and stops before it; and goes back no further than the house is seen.
    #[test]
    fn the_wheel_comes_toward_the_pointer() {
        let (mut o, r) = (Orbit::default(), room());
        o.camera(&r, view().size());
        let corner = Vec3::new(1.0, 6.0, 0.0);
        let at = shows(&o, corner);
        let far = |o: &Orbit| (eye_of(&o.now().unwrap()) - corner).length();
        let start = far(&o);
        for _ in 0..80 {
            step(&mut o, &r, Moves { zoom: 0.1, pointer: Some(at), ..Default::default() });
            assert!((shows(&o, corner) - at).length() < 3.0);
        }
        assert!(far(&o) < start * 0.5 && far(&o) > 4.0, "{} of {start}", far(&o));
        for _ in 0..200 {
            step(&mut o, &r, Moves { zoom: -0.2, pointer: Some(at), ..Default::default() });
        }
        assert!(view().expand(10.0).contains(shows(&o, r.middle())));
        assert!(far(&o) < start * 6.0);
    }

    /// Moved across, the house follows the hand and is never lost.
    #[test]
    fn moving_the_view_never_loses_the_house() {
        let (mut o, r) = (Orbit::default(), room());
        o.camera(&r, view().size());
        let at = shows(&o, r.middle());
        step(&mut o, &r, Moves { slide: Some(vec2(40.0, 12.0)), ..Default::default() });
        assert!((shows(&o, r.middle()) - at - vec2(40.0, 12.0)).length() < 1.0);
        for d in [vec2(90.0, 0.0), vec2(0.0, 90.0), vec2(-90.0, -30.0), vec2(0.0, -90.0)] {
            for _ in 0..60 {
                let c = step(&mut o, &r, Moves { slide: Some(d), ..Default::default() });
                assert!(eye_of(&c).y >= LOW - 0.01);
                assert!(view().expand(160.0).contains(shows(&o, r.middle())), "{d:?} {:?}", shows(&o, r.middle()));
            }
        }
    }

    /// With reduce motion, a view button goes there at once.
    #[test]
    fn view_buttons_frame_the_house() {
        for still in [true, false] {
            for seen in [Seen::Front, Seen::Side, Seen::Top, Seen::Quarter] {
                let (mut o, r) = (Orbit::default(), room());
                o.camera(&r, view().size());
                step(&mut o, &r, Moves { zoom: 1.0, ..Default::default() });
                o.frame(&r, view(), Some(seen), still);
                for _ in 0..if still { 0 } else { 200 } {
                    step(&mut o, &r, Moves::default());
                }
                let (c, (yaw, pitch)) = (o.now().unwrap(), seen.angles());
                assert!(((c.yaw - yaw).sin().abs() < 0.01) && (c.pitch - pitch).abs() < 0.01, "{seen:?} {c:?}");
                assert!(view().contains(shows(&o, r.middle())) && !o.moving());
            }
        }
    }
}
