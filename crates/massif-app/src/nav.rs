//! How one moves in the 3D views: the World side's 3D View and the Render's
//! viewport, the same gestures at the same speeds. A drag turns about the
//! point under the pointer, or moves the land with it; the wheel comes
//! toward that point, slower the nearer; the keys fly, faster higher over
//! the land. Whatever moves them, the eyes are swept through the blocks
//! ([`go`]) and slide along what they meet, unless a ghost's.
//!
//! Nothing here knows the interface: a frame's gestures come in as a
//! [`Hand`], what stops the eyes as a [`Land`], and a camera comes out, the
//! very same when nothing moved it (the path tracer starts over at the
//! least change).

use crate::player::Blocks;
use crate::view3d::Camera;
use egui::{Pos2, Rect, Vec2};

/// How far the eyes keep from solid blocks.
pub const EYE_RADIUS: f64 = 0.2;
/// Radians a point of dragging turns the view.
pub const TURN: f64 = 0.007;
/// How far up and down the view looks.
const PITCH: (f32, f32) = (-1.5, 1.55);
/// The wheel stops this far from what is under the pointer.
const STANDOFF: f64 = 1.5;
/// The nearest point the camera is said to look at.
const NEAREST: f64 = 3.0;
/// How quickly what a drag leaves dies away (seconds for e), and over how
/// long its speed is measured.
const COAST: f64 = 0.09;
const MEASURED: f64 = 0.04;
/// The keys' speed eases toward what they ask, a glide toward its end (a
/// second).
const EASE: f64 = 14.0;
const GLIDE: f64 = 9.0;
/// This high over the ground flight goes at the speed set; higher, faster;
/// lower, slower, but no slower than one flies in the game.
const LOW: f64 = 16.0;
const GAME: f64 = 10.0;
/// Flight is lived in steps of this long at most.
const TICK: f64 = 1.0 / 120.0;
/// Within this, two places are the same.
const SAME: f64 = 1e-6;

type V3 = [f64; 3];

/// What the eyes see and bump into.
pub trait Land: Blocks {
    /// How far along `d` (a unit vector) from `o` the first thing seen is.
    fn cast(&mut self, o: V3, d: V3, most: f64) -> Option<f64>;
    /// The top of the ground (or floor) under `eye`.
    fn floor(&mut self, eye: V3) -> Option<f64>;
    /// The top of column `(x, z)`.
    fn top(&mut self, x: i32, z: i32) -> Option<f64>;
    /// Over this, only air.
    fn roof(&self) -> f64;
    /// A thing that stands on its own rather than a land (a tree): the point
    /// of it that a drag starting along `d` (a unit vector) from `o` holds.
    /// Turning goes about it, and moving takes it across the view, up and
    /// down too.
    fn held(&mut self, _o: V3, _d: V3) -> Option<V3> {
        None
    }
}

/// A frame's gestures.
#[derive(Debug, Clone, Copy)]
pub struct Hand {
    /// The view, its vertical field of view (radians), how long the frame.
    pub rect: Rect,
    pub fov: f32,
    pub dt: f64,
    /// Reduce motion: nothing coasts, eases nor glides.
    pub still: bool,
    /// Spectator: through the blocks.
    pub ghost: bool,
    /// The pointer over the view.
    pub pointer: Option<Pos2>,
    /// A button went down.
    pub pressed: bool,
    /// A drag turning, or moving, the view: how far it went.
    pub turn: Option<Vec2>,
    pub slide: Option<Vec2>,
    /// The wheel or a pinch: closer by this (e: the share left); toward the
    /// middle of the view rather than the pointer; forward over the land.
    pub zoom: f64,
    pub to_middle: bool,
    pub forward: f64,
    /// The keys of flight held (forward, right, up), and the speed near the
    /// ground, blocks a second.
    pub keys: V3,
    pub speed: f64,
    /// The map: x0, z0, x1, z1.
    pub map: [f64; 4],
}

impl Hand {
    fn extent(&self) -> f64 {
        (self.map[2] - self.map[0]).max(self.map[3] - self.map[1]).max(64.0)
    }

    /// How far off the map the eyes may go.
    fn far(&self) -> f64 {
        (self.extent() * 3.0).max(1500.0)
    }
}

/// The camera as it is moved: by its eyes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Eyes {
    at: V3,
    yaw: f32,
    pitch: f32,
    distance: f64,
}

impl Eyes {
    fn of(c: &Camera) -> Self {
        Self { at: c.eye(), yaw: c.yaw, pitch: c.pitch, distance: c.distance as f64 }
    }

    fn camera(&self) -> Camera {
        let distance = self.distance as f32;
        let back = Camera { target: [0.0; 3], yaw: self.yaw, pitch: self.pitch, distance }.eye();
        Camera { target: std::array::from_fn(|i| self.at[i] - back[i]), yaw: self.yaw, pitch: self.pitch, distance }
    }
}

/// Forward, right and up of a view.
fn basis(yaw: f32, pitch: f32) -> [V3; 3] {
    let (sy, cy) = (yaw as f64).sin_cos();
    let (sp, cp) = (pitch as f64).sin_cos();
    [[-cp * sy, -sp, -cp * cy], [cy, 0.0, -sy], [-sp * sy, cp, -sp * cy]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

/// `a` + `d` × `t`.
fn along(a: V3, d: V3, t: f64) -> V3 {
    std::array::from_fn(|i| a[i] + d[i] * t)
}

fn dist(a: V3, b: V3) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// The way from the eyes through the point `p` of the view, a unit vector.
fn ray(e: &Eyes, hand: &Hand, p: Pos2) -> V3 {
    let [f, s, u] = basis(e.yaw, e.pitch);
    let half = (hand.fov as f64 * 0.5).tan();
    let high = hand.rect.height().max(1.0) as f64 * 0.5;
    let (x, y) = ((p.x - hand.rect.center().x) as f64 / high * half, -(p.y - hand.rect.center().y) as f64 / high * half);
    let d = along(along(f, s, x), u, y);
    let len = dot(d, d).sqrt();
    d.map(|c| c / len)
}

/// Whether the eyes at `eye` are in a block, or under the world.
pub fn inside(land: &mut impl Blocks, eye: V3) -> bool {
    eye[1] - EYE_RADIUS < land.bottom() as f64 - SAME || crate::player::eyes_in_blocks(land, eye, EYE_RADIUS)
}

/// The eyes moved from `from` toward `to`, as far as the blocks let them: a
/// quarter of a block at a time, along each axis in turn, each move swept
/// up to the first block on its way. So no length of move goes through
/// anything, and what is left of a move stopped slides along the block.
/// `climb`: a move across stopped by a block goes up it as far instead.
pub fn go(land: &mut impl Land, from: V3, to: V3, climb: bool) -> V3 {
    let roof = land.roof() + EYE_RADIUS;
    let mut at = from;
    if from[1] > roof {
        if to[1] >= roof {
            return to;
        }
        // The sky over everything is empty.
        at = along(from, sub(to, from), (from[1] - roof) / (from[1] - to[1]));
    }
    let n = (dist(at, to) / 0.25).ceil().clamp(1.0, 4000.0);
    let step = sub(to, at).map(|c| c / n);
    let floor = land.bottom() as f64 + EYE_RADIUS;
    let mut free = true;
    for k in 0..n as usize {
        if at[1] > roof && step[1] >= 0.0 {
            return if free { to } else { along(at, step, n - k as f64) };
        }
        let mut stopped = 0.0f64;
        for axis in [0, 2, 1] {
            let moved = crate::player::sweep(land, at.map(|c| c - EYE_RADIUS), at.map(|c| c + EYE_RADIUS), axis, step[axis]);
            at[axis] += moved;
            free &= moved == step[axis];
            if axis != 1 {
                stopped = stopped.max((step[axis] - moved).abs());
            }
        }
        if climb && stopped > SAME {
            at[1] += crate::player::sweep(land, at.map(|c| c - EYE_RADIUS), at.map(|c| c + EYE_RADIUS), 1, stopped);
        }
        free &= at[1] >= floor;
        at[1] = at[1].max(floor);
    }
    // Where it was asked to go, to the last digit, if nothing stopped it.
    if free { to } else { at }
}

/// The nearest place out of blocks for eyes in them: a little up, across or
/// down, else over the top of the land there (not a cave further down).
fn way_out(land: &mut impl Land, eye: V3) -> V3 {
    const WAYS: [V3; 6] = [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]];
    let eye = [eye[0], eye[1].max(land.bottom() as f64 + EYE_RADIUS), eye[2]];
    for r in (0..=10).map(|k| k as f64 * 0.05).chain((3..=32).map(|k| k as f64 * 0.25)) {
        for way in WAYS {
            let to = along(eye, way, r);
            if !inside(land, to) {
                return to;
            }
        }
    }
    // Over every column the eyes stand in.
    let mut top = eye[1];
    for (dx, dz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (x, z) = ((eye[0] + dx * EYE_RADIUS).floor() as i32, (eye[2] + dz * EYE_RADIUS).floor() as i32);
        top = top.max(land.top(x, z).unwrap_or(top));
    }
    [eye[0], top + EYE_RADIUS + 0.05, eye[2]]
}

/// `eye` brought up to where the land shows, [`LOW`] over it, if only the sky
/// is above (not in a cave, nor under a roof): from just over the ground, a
/// look down sees one block's top and nothing else.
fn in_view(land: &mut impl Land, eye: V3) -> V3 {
    match land.top(eye[0].floor() as i32, eye[2].floor() as i32) {
        Some(top) if eye[1] >= top => {
            let up = (top + LOW - eye[1]).max(0.0);
            [eye[0], eye[1] + crate::player::sweep(land, eye.map(|c| c - EYE_RADIUS), eye.map(|c| c + EYE_RADIUS), 1, up), eye[2]]
        }
        _ => eye,
    }
}

/// What a drag holds.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grab {
    /// Turning about this point; none: about the eyes.
    Turn(Option<V3>),
    /// The land held, at this height, under the pointer.
    Land(V3),
    /// Seen too flat, or too near, to be held: moved as fast as what is this
    /// far.
    Far(f64),
    /// A thing held this far, moved across the view.
    Thing(f64),
}

/// Where a view glides.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Glide {
    to: Eyes,
    /// The way there was found free: gone straight.
    free: bool,
}

/// How a view's camera is being moved.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nav {
    /// The camera as last left: another now was put there from outside.
    last: Option<Camera>,
    grab: Option<Grab>,
    /// What a drag leaves: a turn about a point (radians a second), a move
    /// (blocks a second).
    spin: ([f64; 2], Option<V3>),
    drift: [f64; 2],
    fly: V3,
    glide: Option<Glide>,
    /// Being brought out of blocks, to there.
    out: Option<V3>,
    /// The eyes were a ghost's until now.
    ghost: bool,
    /// The last ground seen under the eyes: off the map, there is none.
    ground: Option<f64>,
}

impl Nav {
    /// Whether the keys move the view.
    pub fn flying(&self) -> bool {
        self.fly.iter().any(|v| v.abs() > 0.05)
    }

    /// Whether the view goes on by itself: another frame is wanted.
    pub fn moving(&self) -> bool {
        self.spin.0 != [0.0; 2] || self.drift != [0.0; 2] || self.fly != [0.0; 3] || self.glide.is_some() || self.out.is_some()
    }

    /// Whether a frame may leave `camera` as it is without a look at the
    /// land: nothing moves it, it is where it was left.
    pub fn at_rest(&self, camera: &Camera, hand: &Hand) -> bool {
        self.last == Some(*camera) && !self.moving() && hand.turn.is_none() && hand.slide.is_none() && hand.zoom == 0.0 && hand.forward == 0.0 && hand.keys == [0.0; 3]
    }

    /// Nothing moves the view any more, wherever it is put.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// Moved from `camera` on, at rest there: eyes in blocks (a ghost's, the
    /// player's) come out of them gently.
    pub fn rest_at(&mut self, camera: Camera) {
        *self = Self { last: Some(camera), ghost: true, ..Self::default() };
    }

    /// Whether the eyes are being brought out of blocks, or about to be: a
    /// ghost's until the next step.
    pub fn coming_out(&self) -> bool {
        self.ghost || self.out.is_some()
    }

    /// The camera kept at `camera`, a little off where `step` put it: what
    /// moves it goes on.
    pub fn keep(&mut self, camera: Camera) {
        self.last = Some(camera);
    }

    /// How high the eyes are over the ground, at least a little.
    fn height(&mut self, land: &mut impl Land, eye: V3) -> f64 {
        if let Some(y) = land.floor(eye) {
            self.ground = Some(y);
        }
        (eye[1] - self.ground.unwrap_or(eye[1] - LOW)).max(1.0)
    }

    /// Look at what is under the point `p` of the view: it comes to the
    /// middle, as far as it was, or (`close`) half as far. Whether
    /// something is there.
    pub fn look_at(&mut self, camera: Camera, hand: &Hand, land: &mut impl Land, p: Pos2, close: bool) -> bool {
        let e = Eyes::of(&camera);
        let d = ray(&e, hand, p);
        let Some(t) = land.cast(e.at, d, hand.far() * 4.0) else { return false };
        self.look_from(camera, along(e.at, d, t), if close { (t * 0.5).max(8.0f64.min(t)) } else { t });
        true
    }

    /// Glide to look at `point` from `far` away, the way the view faces.
    pub fn look_from(&mut self, camera: Camera, point: V3, far: f64) {
        let e = Eyes::of(&camera);
        let far = far.max(NEAREST);
        let to = Eyes { at: along(point, basis(e.yaw, e.pitch)[0], -far), distance: far, ..e };
        self.rest_at(camera);
        self.glide = Some(Glide { to, free: false });
    }

    /// Go to `goal`: gliding if nothing stands between, else at once. The
    /// camera now.
    pub fn go_to(&mut self, camera: Camera, goal: Camera, hand: &Hand, land: &mut impl Land) -> Camera {
        self.stop();
        let (e, mut to) = (Eyes::of(&camera), Eyes::of(&goal));
        if hand.still || (!hand.ghost && go(land, e.at, to.at, false) != to.at) {
            return goal;
        }
        // The short way round.
        to.yaw = e.yaw + (to.yaw - e.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        self.rest_at(camera);
        self.glide = Some(Glide { to, free: true });
        camera
    }

    /// A frame: `camera` as `hand` moves it.
    pub fn step(&mut self, camera: Camera, hand: &Hand, land: &mut impl Land) -> Camera {
        let start = Eyes::of(&camera);
        let mut e = start;
        if self.last != Some(camera) {
            // Put there from outside: out of the blocks at once, as it
            // jumped anyway.
            self.stop();
            if !hand.ghost && inside(land, e.at) {
                e.at = way_out(land, e.at);
            }
        } else if hand.ghost {
            self.out = None;
        } else if inside(land, e.at) {
            // Blocks laid where the eyes are, or Spectator turned off.
            if self.out.is_none() {
                self.spin.0 = [0.0; 2];
                self.drift = [0.0; 2];
                self.glide = None;
                self.fly = [0.0; 3];
                self.grab = None;
                let out = way_out(land, e.at);
                self.out = Some(if self.ghost { in_view(land, out) } else { out });
            }
        }
        self.ghost = hand.ghost;
        if let Some(to) = self.out {
            let left = dist(e.at, to);
            let share = if hand.still || left < 0.02 { 1.0 } else { (1.0 - (-hand.dt * GLIDE).exp()).max((4.0 * hand.dt / left).min(1.0)) };
            e.at = along(e.at, sub(to, e.at), share);
            if share == 1.0 {
                self.out = None;
            }
        } else {
            self.moved_by_hand(&mut e, hand, land);
            if self.glide.is_some() {
                self.gliding(&mut e, hand, land);
            }
        }
        // The camera itself, but for a real change.
        let same = dist(e.at, start.at) < SAME && (e.yaw, e.pitch, e.distance) == (start.yaw, start.pitch, start.distance);
        let camera = if same { camera } else { e.camera() };
        self.last = Some(camera);
        camera
    }

    /// The eyes moved to `to`, kept over the map and out of blocks. Whether
    /// they got there.
    fn reach(&self, e: &mut Eyes, to: V3, hand: &Hand, land: &mut impl Land, climb: bool) -> bool {
        let (far, m) = (hand.far(), hand.map);
        // (Eyes put further off come back, no further.)
        let within = |v: f64, now: f64, lo: f64, hi: f64| v.clamp(lo.min(now), hi.max(now));
        let to = [within(to[0], e.at[0], m[0] - far, m[2] + far), within(to[1], e.at[1], land.bottom() as f64 + EYE_RADIUS, land.roof() + far), within(to[2], e.at[2], m[1] - far, m[3] + far)];
        e.at = if hand.ghost { to } else { go(land, e.at, to, climb) };
        e.at == to
    }

    /// The view turned by `by` (radians), about `pivot`, which keeps its
    /// place on the screen, or about the eyes.
    fn turn(&self, e: &mut Eyes, by: [f64; 2], pivot: Option<V3>, hand: &Hand, land: &mut impl Land) {
        let before = basis(e.yaw, e.pitch);
        e.yaw += by[0] as f32;
        // (A view put beyond comes back from there.)
        e.pitch = (e.pitch + by[1] as f32).clamp(PITCH.0.min(e.pitch), PITCH.1.max(e.pitch));
        if let Some(p) = pivot {
            let after = basis(e.yaw, e.pitch);
            let v = sub(e.at, p);
            let k = before.map(|b| dot(v, b));
            let to = std::array::from_fn(|i| p[i] + (0..3).map(|j| k[j] * after[j][i]).sum::<f64>());
            self.reach(e, to, hand, land, false);
        }
    }

    fn moved_by_hand(&mut self, e: &mut Eyes, hand: &Hand, land: &mut impl Land) {
        let flying = hand.keys != [0.0; 3];
        let asked = flying || hand.turn.is_some() || hand.slide.is_some() || hand.zoom != 0.0 || hand.forward != 0.0;
        if asked || hand.pressed {
            self.glide = None;
        }
        if asked && e.distance < NEAREST {
            e.distance = NEAREST;
        }
        if hand.pressed || hand.still || flying || hand.zoom != 0.0 {
            self.spin.0 = [0.0; 2];
            self.drift = [0.0; 2];
        }
        let measured = 1.0 - (-hand.dt / MEASURED).exp();
        // ---- a drag
        if let (Some(d), Some(p)) = (hand.turn, hand.pointer) {
            if flying {
                // Flying, one looks about.
                self.grab = Some(Grab::Turn(None));
            } else if !matches!(self.grab, Some(Grab::Turn(Some(_)))) {
                let dir = ray(e, hand, p - d);
                let held = land.held(e.at, dir).unwrap_or_else(|| along(e.at, dir, self.depth(e, dir, 6.0, hand, land)));
                self.grab = Some(Grab::Turn(Some(held)));
            }
            let Some(Grab::Turn(pivot)) = self.grab else { return };
            let by = [-d.x as f64 * TURN, d.y as f64 * TURN];
            self.turn(e, by, pivot, hand, land);
            self.spin = (std::array::from_fn(|i| self.spin.0[i] + (by[i] / hand.dt - self.spin.0[i]) * measured), pivot);
            // (Held still, it dies away before it is let go.)
            if self.spin.0.iter().all(|v| v.abs() < 0.02) {
                self.spin.0 = [0.0; 2];
            }
        } else if let (Some(d), Some(p)) = (hand.slide, hand.pointer) {
            if !matches!(self.grab, Some(Grab::Land(_) | Grab::Far(_) | Grab::Thing(_))) {
                self.grab = Some(self.take_land(e, hand, land, p - d));
            }
            let from = e.at;
            if d != Vec2::ZERO {
                let to = self.slid(e, hand, p, d);
                if !self.reach(e, to, hand, land, true) {
                    // Stopped: the land is held anew from here, or what is
                    // left would be made up for all at once.
                    self.grab = Some(self.take_land(e, hand, land, p));
                }
            }
            self.drift = std::array::from_fn(|i| self.drift[i] + ((e.at[i * 2] - from[i * 2]) / hand.dt - self.drift[i]) * measured);
            // (Only a land drifts on.)
            if matches!(self.grab, Some(Grab::Thing(_))) || self.drift[0].hypot(self.drift[1]) < 0.02 * self.height(land, e.at).max(2.0) {
                self.drift = [0.0; 2];
            }
        } else {
            self.grab = None;
            self.coast(e, hand, land);
        }
        // ---- the wheel
        if hand.zoom != 0.0 {
            self.closer(e, hand, land);
        }
        if hand.forward != 0.0 {
            let f = [-(e.yaw as f64).sin(), 0.0, -(e.yaw as f64).cos()];
            let far = e.distance.clamp(8.0, self.height(land, e.at) * 10.0 + 8.0);
            self.reach(e, along(e.at, f, hand.forward * far), hand, land, true);
        }
        self.flown(e, hand, land);
    }

    /// How far what is seen along `dir` is, no further than `most` times the
    /// eyes' height: turning about a hill on the horizon would throw them.
    fn depth(&mut self, e: &Eyes, dir: V3, most: f64, hand: &Hand, land: &mut impl Land) -> f64 {
        let most = (self.height(land, e.at) * most).max(32.0);
        land.cast(e.at, dir, hand.far() * 4.0).unwrap_or(e.distance).clamp(0.5, most)
    }

    /// Take hold of the land under the point `p`.
    fn take_land(&mut self, e: &Eyes, hand: &Hand, land: &mut impl Land, p: Pos2) -> Grab {
        let dir = ray(e, hand, p);
        if let Some(held) = land.held(e.at, dir) {
            return Grab::Thing(dot(sub(held, e.at), basis(e.yaw, e.pitch)[0]).max(1.0));
        }
        let far = self.depth(e, dir, 20.0, hand, land);
        // (Against a wall, the hand still gets somewhere.)
        const LEAST: f64 = 6.0;
        if dir[1] < -0.2 && far >= LEAST { Grab::Land(along(e.at, dir, far)) } else { Grab::Far(far.min(self.height(land, e.at) * 6.0 + 16.0).max(LEAST)) }
    }

    /// Where a drag to `p`, by `d`, takes the eyes: across, at their height.
    fn slid(&self, e: &Eyes, hand: &Hand, p: Pos2, d: Vec2) -> V3 {
        match self.grab {
            Some(Grab::Land(held)) if e.at[1] > held[1] => {
                // The land held under the pointer again; toward the horizon,
                // no further than a slope of a tenth reaches.
                let dir = ray(e, hand, p);
                let t = (e.at[1] - held[1]) / (-dir[1]).max(0.1);
                [e.at[0] + held[0] - (e.at[0] + dir[0] * t), e.at[1], e.at[2] + held[2] - (e.at[2] + dir[2] * t)]
            }
            Some(Grab::Far(far)) => {
                let k = far * 2.0 * (hand.fov as f64 * 0.5).tan() / hand.rect.height().max(1.0) as f64;
                let (s, c) = (e.yaw as f64).sin_cos();
                // Up and down the view: over the land, the more the flatter it is seen.
                let (x, z) = (d.x as f64 * k, d.y as f64 * k / (e.pitch as f64).sin().abs().max(0.35));
                [e.at[0] - x * c - z * s, e.at[1], e.at[2] + x * s - z * c]
            }
            Some(Grab::Thing(far)) => {
                let k = far * 2.0 * (hand.fov as f64 * 0.5).tan() / hand.rect.height().max(1.0) as f64;
                let [_, right, up] = basis(e.yaw, e.pitch);
                along(along(e.at, right, -d.x as f64 * k), up, d.y as f64 * k)
            }
            _ => e.at,
        }
    }

    /// What a drag let go leaves dies away.
    fn coast(&mut self, e: &mut Eyes, hand: &Hand, land: &mut impl Land) {
        // As far as it goes in the frame, whatever the frame lasts.
        let (goes, left) = (COAST * (1.0 - (-hand.dt / COAST).exp()), (-hand.dt / COAST).exp());
        if self.spin.0 != [0.0; 2] {
            self.turn(e, self.spin.0.map(|v| v * goes), self.spin.1, hand, land);
            self.spin.0 = self.spin.0.map(|v| v * left);
            if self.spin.0.iter().all(|v| v.abs() < 0.02) {
                self.spin.0 = [0.0; 2];
            }
        }
        if self.drift != [0.0; 2] {
            let to = [e.at[0] + self.drift[0] * goes, e.at[1], e.at[2] + self.drift[1] * goes];
            let free = self.reach(e, to, hand, land, true);
            self.drift = self.drift.map(|v| v * left);
            if !free || self.drift[0].hypot(self.drift[1]) < 0.02 * self.height(land, e.at).max(2.0) {
                self.drift = [0.0; 2];
            }
        }
    }

    /// The wheel: a share of the way to what is under the pointer, up to a
    /// little before it; back, the same way.
    fn closer(&mut self, e: &mut Eyes, hand: &Hand, land: &mut impl Land) {
        let p = if hand.to_middle { hand.rect.center() } else { hand.pointer.unwrap_or(hand.rect.center()) };
        let dir = ray(e, hand, p);
        let seen = land.cast(e.at, dir, hand.far() * 4.0);
        let most = self.height(land, e.at) * 20.0 + 64.0;
        let far = seen.unwrap_or(e.distance.max(8.0)).min(most);
        let zoom = hand.zoom.clamp(-1.5, 1.5);
        let step = if zoom > 0.0 { (far - STANDOFF).max(0.0) * (1.0 - (-zoom).exp()) } else { -far.max(6.0) * ((-zoom).exp() - 1.0) };
        self.reach(e, along(e.at, dir, step), hand, land, false);
        // What the camera is said to look at follows, without a jump.
        if let Some(t) = seen {
            let depth = ((t - step) * dot(dir, basis(e.yaw, e.pitch)[0])).clamp(NEAREST, hand.far());
            e.distance += (depth - e.distance) * (1.0 - (-2.0 * zoom.abs()).exp());
        }
    }

    /// The keys: across and up or down, whichever way the view looks up or
    /// down, at the speed set near the ground and faster higher.
    fn flown(&mut self, e: &mut Eyes, hand: &Hand, land: &mut impl Land) {
        if hand.keys == [0.0; 3] && self.fly == [0.0; 3] {
            return;
        }
        let (s, c) = (e.yaw as f64).sin_cos();
        let k = hand.keys;
        let across = k[0].hypot(k[1]).max(1.0);
        let want = [(-s * k[0] + c * k[1]) / across, k[2] * 0.6, (-c * k[0] - s * k[1]) / across];
        let n = (hand.dt / TICK).ceil().max(1.0);
        let dt = hand.dt / n;
        for _ in 0..n as usize {
            let high = self.height(land, e.at) / LOW;
            let fast = if high > 1.0 { (hand.speed * high.powf(0.8)).min(hand.speed.max(hand.extent() * 0.75)) } else { (hand.speed * high.powf(0.35)).max(hand.speed.min(GAME)) };
            let left = if hand.still { 0.0 } else { (-dt * EASE).exp() };
            let mut by = [0.0; 3];
            for i in 0..3 {
                let w = want[i] * fast;
                by[i] = w * dt + (self.fly[i] - w) * (1.0 - left) / EASE;
                if hand.still {
                    by[i] = w * dt;
                }
                self.fly[i] = w + (self.fly[i] - w) * left;
            }
            let to = along(e.at, by, 1.0);
            self.reach(e, to, hand, land, false);
        }
        if k == [0.0; 3] && self.fly.iter().all(|v| v.abs() < 0.02 * hand.speed) {
            self.fly = [0.0; 3];
        }
    }

    fn gliding(&mut self, e: &mut Eyes, hand: &Hand, land: &mut impl Land) {
        let Some(Glide { to, free }) = self.glide else { return };
        let left = dist(e.at, to.at);
        let turned = (to.yaw - e.yaw).abs().max((to.pitch - e.pitch).abs());
        let end = hand.still || (left < 0.02 + to.distance * 0.0005 && turned < 0.002 && (to.distance - e.distance).abs() < 0.02 + to.distance * 0.0005);
        let share = if end { 1.0 } else { 1.0 - (-hand.dt * GLIDE).exp() };
        let goal = if share == 1.0 { to.at } else { along(e.at, sub(to.at, e.at), share) };
        if free {
            e.at = goal;
        } else {
            self.reach(e, goal, hand, land, true);
        }
        let blend = |a: f32, b: f32| if share == 1.0 { b } else { a + (b - a) * share as f32 };
        (e.yaw, e.pitch) = (blend(e.yaw, to.yaw), blend(e.pitch, to.pitch));
        e.distance = if share == 1.0 { to.distance } else { e.distance + (to.distance - e.distance) * share };
        // There, or held by something on the way.
        if end || (!free && left > SAME && left - dist(e.at, to.at) < left * share * 0.1) {
            self.glide = None;
        }
    }
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
