//! The stage of the Grow trees window: one place, one light and one camera
//! for the tree as it grows and for its blocks, the game's or the mod's,
//! and for the pictures of the other seeds. The rocks of Make rocks stand on
//! it too.
//!
//! - [`Shape`]: how far a tree reaches, to frame it whole, and what of it
//!   the eyes see and bump into.
//! - [`Seat`]: the camera. It frames the whole tree by itself until the
//!   user moves it; then their angle is kept and only its distance follows
//!   the size of the tree. It moves by [`crate::nav`], as every 3D view,
//!   and stays over the ground, near the tree and with the tree in view.
//! - [`Nursery`]: the trees made away from the interface, the last one
//!   asked for first; the tree shown stays until the next is whole.
//!
//! On the stage the middle of the tree's foot is the origin, y up, the
//! ground at 0, in blocks.

use super::*;
use crate::grow_trees::Shown;
use crate::theme::RichTextExt;
use crate::nav::{Hand, Land, Nav};
use crate::tree_gpu::{BlockV, Blocks, Ground, Scene, Studio};
use crate::view3d::Camera;
use egui::Vec2;
use glam::Vec3;
use massif_core::rock::boulder::{Kind, Material, RockRecipe};
use massif_core::treegen::TreeParams;
use std::sync::mpsc::{Receiver, Sender, channel};

/// How the tree is seen until the user turns it: from the south-west, where
/// the sun is, a little above its foot.
const YAW: f32 = -0.6;
const PITCH: f32 = 0.16;
/// The share of the view's half width and half height the tree takes at
/// most.
pub const WIDE: f32 = 0.88;
pub const TALL: f32 = 0.88;
/// No nearer than this to frame a tree, however small.
const NEAR: f32 = 7.0;
/// The eyes go no further than this many times what frames the tree.
const FAR: f64 = 3.0;
/// How high the eyes stay over the ground.
const LOW: f32 = 1.2;
/// Where they rest: a hair over it. Right on it, the rounding of a camera puts
/// them under it as often as not, in the ground for [`crate::nav`], which then
/// brings them out of it at each frame and hears no drag.
const REST: f32 = LOW + 1e-3;
/// How fast it turns by itself, radians a second.
const SPIN: f64 = 0.25;
/// A person's height.
pub const PERSON: f32 = 1.8;

/// The way to where the person stands from the tree's foot: to the right of
/// it as the view first shows them, no nearer nor further.
fn beside() -> Vec3 {
    axes(YAW, 0.0)[0]
}

/// Right, up and back (towards the eye) of a view.
fn axes(yaw: f32, pitch: f32) -> [Vec3; 3] {
    let ((sy, cy), (sp, cp)) = (yaw.sin_cos(), pitch.sin_cos());
    [Vec3::new(cy, 0.0, -sy), Vec3::new(-sp * sy, cp, -sp * cy), Vec3::new(cp * sy, sp, cp * cy)]
}

// ---- how far it reaches ------------------------------------------------------

/// The outline of trees: at each block of their height, their furthest
/// points in as many directions as there are, whatever is seen from any
/// side lying within them.
#[derive(Debug, Clone, Default)]
pub struct Hull {
    layers: std::collections::BTreeMap<i32, Layer>,
    /// How far what stands lower than a person reaches towards them.
    beside: f32,
}

/// The points of a tree between two whole heights.
#[derive(Debug, Clone)]
struct Layer {
    /// Along each direction, how far it goes, and the point that does.
    far: [[f32; 3]; Hull::WAYS],
    /// The least of those: what is nearer the middle changes nothing.
    least: f32,
    low: f32,
    high: f32,
}

impl Hull {
    const WAYS: usize = 64;

    /// The directions, all round.
    fn ways() -> &'static [[f32; 2]; Hull::WAYS] {
        static WAYS: std::sync::OnceLock<[[f32; 2]; Hull::WAYS]> = std::sync::OnceLock::new();
        WAYS.get_or_init(|| std::array::from_fn(|k| (k as f32 / Hull::WAYS as f32 * std::f32::consts::TAU).sin_cos().into()))
    }

    pub fn add(&mut self, p: Vec3) {
        let c = self.layers.entry(p.y.floor() as i32).or_insert(Layer { far: [[f32::MIN, 0.0, 0.0]; Hull::WAYS], least: f32::MIN, low: p.y, high: p.y });
        (c.low, c.high) = (c.low.min(p.y), c.high.max(p.y));
        if p.x.hypot(p.z) > c.least {
            for (far, way) in c.far.iter_mut().zip(Self::ways()) {
                let d = p.x * way[0] + p.z * way[1];
                if d > far[0] {
                    *far = [d, p.x, p.z];
                }
            }
            c.least = c.far.iter().fold(f32::MAX, |m, f| m.min(f[0]));
        }
        if p.y < PERSON + 0.2 {
            let d = beside();
            let along = p.dot(d);
            // (Wider round a great foot: not between two buttresses either.)
            if (p - d * along).with_y(0.0).length() < 0.7 + (along - 4.0).max(0.0) {
                self.beside = self.beside.max(along);
            }
        }
    }

    pub fn join(&mut self, other: &Hull) {
        for p in other.points() {
            self.add(p);
        }
        self.beside = self.beside.max(other.beside);
    }

    /// Of a tree as it grows.
    fn of_plant(pl: &Plant) -> Hull {
        let mut h = Hull::default();
        let foot = pl.limbs.first().and_then(|l| l.first()).map_or([0.0; 3], |j| j.at);
        let at = |p: [f32; 3]| Vec3::new(p[0] - foot[0], p[2], p[1] - foot[1]);
        for j in pl.limbs.iter().flatten() {
            let p = at(j.at);
            for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z, Vec3::Y] {
                let q = p + d * j.r;
                h.add(q.with_y(q.y.max(0.0)));
            }
        }
        for c in &pl.cards {
            let (a, along, face) = (at(c.at), Vec3::new(c.along[0], c.along[2], c.along[1]), Vec3::new(c.face[0], c.face[2], c.face[1]));
            let across = along.cross(face);
            // (As it is drawn, tree_gpu.rs: the bare corners left out.)
            for &[from, to, lo, hi] in crate::tree_atlas::spray_reach(pl.spray(), c.variant) {
                for (u, v) in [(lo, from), (hi, from), (lo, to), (hi, to)] {
                    let p = a + (across * u + along * v) * c.size;
                    h.add(p.with_y(p.y.max(0.0)));
                }
            }
        }
        h
    }

    /// Of a tree's blocks; `bushy`: with the mod's leaves, the game's too,
    /// which reach out of their blocks.
    fn of_blocks(def: &ObjectDef, bushy: bool) -> Hull {
        let mut h = Hull::default();
        let leaves: Vec<bool> = def.palette.iter().map(|b| bushy && leafy(b)).collect();
        filled(def, |k, p| {
            let out = if leaves.get(k as usize).copied().unwrap_or(false) { 0.5 } else { 0.0 };
            for c in 0..8 {
                let d = Vec3::new((c & 1) as f32, (c >> 1 & 1) as f32, (c >> 2) as f32);
                let q = p + d + (d - 0.5) * 2.0 * out;
                h.add(q.with_y(q.y.max(0.0)));
            }
        });
        h
    }

    fn points(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.layers.values().flat_map(|c| c.far.iter().flat_map(|f| [Vec3::new(f[1], c.low, f[2]), Vec3::new(f[1], c.high, f[2])]))
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        self.points().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(p), hi.max(p)))
    }
}

/// Whether block `state` is leaves.
fn leafy(state: &str) -> bool {
    let id = state.split('[').next().unwrap_or(state);
    id.contains("leaves") || id.contains("needles") || id.contains("leaf_")
}

/// Every block of `def` over the ground: its state, and its corner on the
/// stage.
fn filled(def: &ObjectDef, mut f: impl FnMut(u16, Vec3)) {
    let [w, h, l] = def.size.map(|s| s as usize);
    let foot = def.anchor.map(|a| a as f32);
    let air: Vec<bool> = def.palette.iter().enumerate().map(|(k, b)| k == 0 || b.ends_with(":air")).collect();
    for y in def.anchor[1] as usize..h {
        for z in 0..l {
            for x in 0..w {
                let k = def.at(x, y, z);
                if !air.get(k as usize).copied().unwrap_or(true) {
                    f(k, Vec3::new(x as f32 - foot[0] - 0.5, y as f32 - foot[1], z as f32 - foot[2] - 0.5));
                }
            }
        }
    }
}

// ---- what of it is met -------------------------------------------------------

/// The room a tree takes, in small cubes.
#[derive(Debug, Clone, Default)]
struct Grid {
    lo: Vec3,
    side: f32,
    n: [usize; 3],
    bits: Vec<u64>,
}

impl Grid {
    fn new((lo, hi): (Vec3, Vec3), side: f32) -> Grid {
        // (Its cubes on the blocks' own lines.)
        let lo = (lo / 0.5).floor() * 0.5 - 0.5;
        let n = ((hi + 0.5 - lo) / side).ceil().max(Vec3::ONE).to_array().map(|v| v as usize);
        Grid { lo, side, n, bits: vec![0; (n[0] * n[1] * n[2]).div_ceil(64)] }
    }

    fn index(&self, c: [i32; 3]) -> Option<usize> {
        let ok = (0..3).all(|k| c[k] >= 0 && (c[k] as usize) < self.n[k]);
        ok.then(|| (c[1] as usize * self.n[2] + c[2] as usize) * self.n[0] + c[0] as usize)
    }

    fn cell(&self, p: Vec3) -> [i32; 3] {
        ((p - self.lo) / self.side).floor().to_array().map(|v| v as i32)
    }

    fn set(&mut self, p: Vec3) {
        if let Some(i) = self.index(self.cell(p)) {
            self.bits[i / 64] |= 1 << (i % 64);
        }
    }

    fn has(&self, c: [i32; 3]) -> bool {
        self.index(c).is_some_and(|i| self.bits[i / 64] >> (i % 64) & 1 == 1)
    }

    /// Whether any of it is in the box `lo`..`hi`.
    fn any(&self, lo: Vec3, hi: Vec3) -> bool {
        let (a, b) = (self.cell(lo + 1e-3), self.cell(hi - 1e-3));
        (a[1]..=b[1]).any(|y| (a[2]..=b[2]).any(|z| (a[0]..=b[0]).any(|x| self.has([x, y, z]))))
    }

    /// How far along `d` from `o` the first of it is.
    fn cast(&self, o: Vec3, d: Vec3, most: f32) -> Option<f32> {
        let hi = self.lo + Vec3::from_array(self.n.map(|v| v as f32)) * self.side;
        let inv = d.map(|v| if v.abs() < 1e-9 { 1e9f32.copysign(v) } else { 1.0 / v });
        let (a, b) = ((self.lo - o) * inv, (hi - o) * inv);
        let (enter, leave) = (a.min(b).max_element().max(0.0), a.max(b).min_element().min(most));
        if enter > leave {
            return None;
        }
        let mut t = enter;
        let mut c = self.cell(o + d * (t + 1e-4));
        for _ in 0..self.n.iter().sum::<usize>() + 3 {
            if self.has(c) {
                return Some(t);
            }
            let next: [f32; 3] = std::array::from_fn(|k| (self.lo[k] + (c[k] + (d[k] > 0.0) as i32) as f32 * self.side - o[k]) * inv[k]);
            let k = (0..3).min_by(|&i, &j| next[i].total_cmp(&next[j])).expect("three ways");
            t = next[k].max(t);
            if t > leave {
                return None;
            }
            c[k] += if d[k] > 0.0 { 1 } else { -1 };
        }
        None
    }
}

/// A tree's reach, to frame it, and its room, to turn about it and stop
/// before it.
#[derive(Debug, Clone)]
pub struct Shape {
    /// The furthest points of the tree and of the person beside it.
    hull: Vec<Vec3>,
    lo: Vec3,
    hi: Vec3,
    grid: Grid,
    /// How tall and wide the tree shown is, in blocks.
    pub size: [f32; 2],
}

impl Shape {
    fn new(own: &Hull, framed: &Hull, person: Option<Vec3>, fill: impl FnOnce(&mut Grid), fine: bool) -> Shape {
        let (lo, hi) = if framed.layers.is_empty() { (Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 1.0, 0.5)) } else { framed.bounds() };
        let mine = if own.layers.is_empty() { (lo, hi) } else { own.bounds() };
        let mut grid = Grid::new(mine, if fine { ((mine.1.y - mine.0.y) / 160.0).max(0.25) } else if (mine.1 - mine.0).max_element() > 128.0 { 1.0 } else { 0.5 });
        fill(&mut grid);
        // (What lies between two directions, given back.)
        let mut hull: Vec<Vec3> = framed.points().map(|p| Vec3::new(p.x * 1.01, p.y, p.z * 1.01)).collect();
        if hull.is_empty() {
            hull = vec![lo, hi];
        }
        let size = [mine.1.y, (mine.1.x - mine.0.x).max(mine.1.z - mine.0.z)];
        let mut shape = Shape { hull, lo, hi, grid, size };
        if let Some(at) = person {
            shape.frame(at);
        }
        shape
    }

    /// Frames the person who stands at `at` with it.
    fn frame(&mut self, at: Vec3) {
        for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
            self.hull.extend([at + d * 0.45, at + d * 0.45 + Vec3::Y * PERSON]);
        }
    }

    /// Where a person stands beside a rock, to give its size and no more: as
    /// far away as its middle, so that both are drawn at one scale, and a step
    /// clear of it as the view first shows them, on the side where it reaches
    /// the least.
    fn beside(&self) -> Vec3 {
        let [right, _, front] = axes(YAW, 0.0);
        let eyes = [0.8, 1.4, 2.4].map(|aspect| eye_of(&self.fit(YAW, PITCH, aspect)));
        let span = |way: Vec3| self.hull.iter().map(|p| p.dot(way)).fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let (near, wide) = (span(front), span(right));
        let deep = front * ((near.0 + near.1) * 0.5);
        // Nothing of it before them nor behind them, down to a step nearer it.
        let clear = |at: Vec3, inward: Vec3| {
            (0..=6).all(|k| {
                let p = at + inward * (k as f32 * 0.33 - 0.5);
                [0.1, 0.7, 1.3, PERSON].iter().all(|&y| {
                    let p = p + Vec3::Y * y;
                    eyes.iter().all(|&eye| {
                        let way = (eye - p).normalize();
                        self.grid.cast(p, way, 1e4).is_none() && self.grid.cast(p, -way, 1e4).is_none()
                    })
                })
            })
        };
        // From well out of it, in as far as they are clear.
        let side = |way: Vec3, reach: f32| {
            let out = |k: usize| way * (reach * 1.5 + 6.0 - k as f32 * 0.25) + deep;
            let steps = (0..(reach * 6.0 + 24.0) as usize).take_while(|&k| clear(out(k), -way)).last().unwrap_or(0);
            (out(steps), out(steps).dot(way))
        };
        let (r, l) = (side(right, wide.1), side(-right, -wide.0));
        if r.1 <= l.1 + 0.5 { r.0 } else { l.0 }
    }

    /// The studio round it and round the person: a box with a line for each
    /// block round a small rock, every 4 or 16 blocks round a larger one,
    /// whose blocks' lines would be a haze, and room round it.
    fn studio(&self, pal: &crate::theme::Palette) -> Studio {
        let (lo, hi) = self.hull.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
        let most = (hi - lo).max_element();
        let step = [1.0, 4.0].into_iter().find(|s| most <= s * 24.0).unwrap_or(16.0);
        let free = (most * 0.15).max(1.0);
        // (On the blocks' own edges: the stage's origin is the middle of one.)
        let ends = |lo: f32, hi: f32| [((lo + 0.5 - free) / step).floor() * step - 0.5, ((hi + 0.5 + free) / step).ceil() * step - 0.5];
        let ([x0, x1], [z0, z1]) = (ends(lo.x, hi.x), ends(lo.z, hi.z));
        Studio::of(pal, step, [x0, x1, z0, z1], [hi.y, hi.y + most * 0.2])
    }

    fn middle(&self) -> Vec3 {
        let m = (self.lo + self.hi) * 0.5;
        Vec3::new(m.x, self.hi.y * 0.5, m.z)
    }

    /// The camera that shows all of it, seen along `yaw` and `pitch`, in a
    /// view `aspect` times as wide as tall: as near as its margins let it.
    /// From higher when the eyes would be too near the ground.
    pub fn fit(&self, yaw: f32, pitch: f32, aspect: f32) -> Camera {
        let tan = (FOV * 0.5).tan();
        let (kx, ky) = (tan * aspect.max(0.05) * WIDE, tan * TALL);
        let mut pitch = pitch;
        loop {
            let [right, up, back] = axes(yaw, pitch);
            let mut m = [f32::MIN; 4];
            for p in &self.hull {
                let (r, u, b) = (p.dot(right), p.dot(up), p.dot(back));
                m = [m[0].max(r + kx * b), m[1].max(-r + kx * b), m[2].max(u + ky * b), m[3].max(-u + ky * b)];
            }
            let middle = self.middle().dot(back);
            let d = ((m[0] + m[1]) / (2.0 * kx)).max((m[2] + m[3]) / (2.0 * ky)).max(middle + NEAR);
            let eye = right * ((m[0] - m[1]) * 0.5) + up * ((m[2] - m[3]) * 0.5) + back * d;
            if eye.y > LOW + 0.1 || pitch > 1.4 {
                return camera_at(eye, yaw, pitch, d - middle);
            }
            pitch += 0.02;
        }
    }

    /// Whether eyes at `eye` are in the tree, as [`crate::nav`] has it: in
    /// one of its whole blocks.
    fn met(&self, eye: Vec3) -> bool {
        crate::nav::inside(&mut Stage(self), (eye + TO_NAV).to_array().map(f64::from))
    }

    /// The eyes of `c`, gone round the tree's middle by `by`.
    fn round(&self, c: &Camera, by: f32) -> Vec3 {
        let m = self.middle();
        m + glam::Quat::from_rotation_y(by) * (eye_of(c) - m)
    }

    /// `c` tilted up no further than there is something to see. From low down
    /// the eyes stop at the ground while the view goes on tilting: its foot
    /// stays in the view, or, from too near for all of its height, the view
    /// stops at its top.
    fn tilted(&self, c: Camera) -> Camera {
        let (eye, m, half) = (eye_of(&c), self.middle(), (self.hi - self.lo) * 0.5);
        let ahead = -axes(c.yaw, 0.0)[2];
        let away = (m - eye).dot(ahead);
        if c.pitch >= 0.0 || away <= 0.0 {
            return c;
        }
        let near = (away - half.dot(ahead.abs())).max(away * 0.5);
        let room = ((FOV * 0.5).tan() * 0.9).atan();
        let (foot, top) = ((-eye.y).atan2(near), (self.hi.y - eye.y).atan2(away));
        // (The more of its height is over the view's, the nearer to its top.)
        let over = (top - foot - FOV).max(0.0);
        let up = (foot + room + (over * 3.0).min((top - foot - 2.0 * room).max(0.0))).max(0.0);
        if -c.pitch <= up { c } else { camera_at(eye, c.yaw, -up, c.distance) }
    }

    /// Whether `c` is a place to see the tree from: over the ground, out of
    /// the tree, not far off, and the heart of the tree in the view.
    fn seen(&self, c: &Camera, aspect: f32, far: f32) -> bool {
        let eye = eye_of(c);
        if eye.y < LOW - 0.02 || (eye - self.middle()).length() > far || self.met(eye) {
            return false;
        }
        let [right, up, back] = axes(c.yaw, c.pitch);
        let (m, half) = (self.middle(), (self.hi - self.lo) * 0.5 * Vec3::new(0.6, 0.85, 0.6));
        let (ky, kx) = ((FOV * 0.5).tan() * 0.8, (FOV * 0.5).tan() * aspect * 0.8);
        // The planes of a view a little narrower than this one.
        [-back, right - back * kx, -right - back * kx, up - back * ky, -up - back * ky].iter().all(|n| (m - eye).dot(*n) + half.dot(n.abs()) > 0.0)
    }
}

/// Where the person stands beside a tree.
fn stands(h: &Hull) -> Vec3 {
    beside() * (h.beside + 0.5).max(1.2)
}

/// [`crate::nav`] moves among whole blocks, over a ground at 0: the stage's
/// own lines, and the eyes no lower than they may be.
const TO_NAV: Vec3 = Vec3::new(0.5, crate::nav::EYE_RADIUS as f32 - LOW, 0.5);

fn eye_of(c: &Camera) -> Vec3 {
    Vec3::from_array(c.eye().map(|v| v as f32)) - TO_NAV
}

fn camera_at(eye: Vec3, yaw: f32, pitch: f32, distance: f32) -> Camera {
    let distance = distance.max(3.0);
    let t = eye + TO_NAV - axes(yaw, pitch)[2] * distance;
    Camera { target: t.to_array().map(f64::from), yaw, pitch, distance }
}

/// What the eyes see and bump into on the stage.
struct Stage<'a>(&'a Shape);

impl Stage<'_> {
    fn point(p: [f64; 3]) -> Vec3 {
        Vec3::from_array(p.map(|v| v as f32)) - TO_NAV
    }
}

impl crate::player::Blocks for Stage<'_> {
    fn solid(&mut self, x: i32, y: i32, z: i32) -> bool {
        let lo = Vec3::new(x as f32, y as f32, z as f32) - TO_NAV;
        y < 0 || self.0.grid.any(lo, lo + 1.0)
    }

    fn fluid(&mut self, _: i32, _: i32, _: i32) -> bool {
        false
    }

    fn bottom(&self) -> i32 {
        0
    }
}

impl Land for Stage<'_> {
    fn cast(&mut self, o: [f64; 3], d: [f64; 3], most: f64) -> Option<f64> {
        let (o, d) = (Self::point(o), Vec3::from_array(d.map(|v| v as f32)));
        // The tree, or its ground no further than the tree.
        let far = (o - self.0.middle()).length() * 1.1;
        let ground = (d.y < -1e-4).then(|| -o.y / d.y).filter(|&t| t < far);
        let tree = self.0.grid.cast(o, d, most as f32);
        tree.into_iter().chain(ground).min_by(f32::total_cmp).map(f64::from)
    }

    fn floor(&mut self, _: [f64; 3]) -> Option<f64> {
        Some(TO_NAV.y as f64)
    }

    fn top(&mut self, _: i32, _: i32) -> Option<f64> {
        Some((self.0.hi.y + TO_NAV.y) as f64 + 1.0)
    }

    fn roof(&self) -> f64 {
        (self.0.hi.y + TO_NAV.y).max(0.0) as f64 + 1.5
    }

    fn held(&mut self, o: [f64; 3], d: [f64; 3]) -> Option<[f64; 3]> {
        let (o, d) = (Self::point(o), Vec3::from_array(d.map(|v| v as f32)));
        // The point of the tree there, else of its middle line the nearest
        // to where the pointer is.
        let p = match self.0.grid.cast(o, d, 1e4) {
            Some(t) => o + d * t,
            None => {
                let m = self.0.middle();
                let flat = (d.x * d.x + d.z * d.z).max(1e-6);
                let t = (((m - o).x * d.x + (m - o).z * d.z) / flat).max(0.0);
                m.with_y((o.y + d.y * t).clamp(self.0.hi.y * 0.1, self.0.hi.y * 0.9))
            }
        };
        Some((p + TO_NAV).to_array().map(f64::from))
    }
}

// ---- the camera --------------------------------------------------------------

/// The preview's camera, and how it is being moved.
#[derive(Default)]
pub struct Seat {
    camera: Option<Camera>,
    nav: Nav,
    /// The user moved it: their angle is kept from tree to tree.
    moved: bool,
    /// What it was last set for: the tree (by its number), and the view's
    /// size.
    set_for: Option<(u64, Vec2)>,
    shape: Option<std::sync::Arc<Shape>>,
    /// It turns round the tree by itself.
    pub turning: bool,
}

impl Seat {
    /// The camera, in the 3D views' terms.
    #[cfg(test)]
    pub fn camera(&self) -> Option<Camera> {
        self.camera
    }

    #[cfg(test)]
    pub fn moved(&self) -> bool {
        self.moved
    }

    /// Near the ground a few steps before its foot, looking along `pitch`
    /// (under 0: up).
    #[cfg(test)]
    pub fn at_the_foot(&mut self, pitch: f32) {
        let Some(shape) = &self.shape else { return };
        let [_, _, back] = axes(YAW, 0.0);
        let out = shape.hull.iter().filter(|p| p.y < 6.0).map(|p| p.dot(back)).fold(0.0, f32::max);
        let c = camera_at((back * (out + 5.0)).with_y(LOW + 0.05), YAW, pitch, out + 5.0);
        self.nav.rest_at(c);
        (self.camera, self.moved) = (Some(c), true);
    }

    /// Set for tree `number` of `shape` in a view of `size`: all of it, or,
    /// once moved, as the user left it, as much nearer or further as the
    /// tree is smaller or bigger.
    pub fn follow(&mut self, shape: &std::sync::Arc<Shape>, number: u64, size: Vec2) {
        if self.set_for == Some((number, size)) {
            return;
        }
        let aspect = size.x / size.y.max(1.0);
        let now = |yaw, pitch| shape.fit(yaw, pitch, aspect);
        let camera = match (self.camera, &self.shape, self.set_for) {
            (Some(c), Some(old), Some((_, was))) if self.moved => {
                let (a, b) = (old.fit(c.yaw, c.pitch, was.x / was.y.max(1.0)), now(c.yaw, c.pitch));
                let k = b.distance / a.distance.max(0.1);
                let eye = eye_of(&b) + (eye_of(&c) - eye_of(&a)) * k;
                let kept = shape.tilted(camera_at(eye.with_y(eye.y.max(REST)), c.yaw, c.pitch, c.distance * k));
                if shape.seen(&kept, aspect, shape.far(aspect)) { kept } else { b }
            }
            _ => now(YAW, PITCH),
        };
        self.nav.rest_at(camera);
        self.camera = Some(camera);
        self.shape = Some(shape.clone());
        self.set_for = Some((number, size));
    }

    /// A frame of the user's hand over the view.
    pub fn moved_by(&mut self, ui: &egui::Ui, response: &egui::Response) {
        use egui::PointerButton::{Middle, Primary, Secondary};
        let rect = response.rect;
        let (shift, alt, still) = (ui.input(|i| i.modifiers.shift), ui.input(|i| i.modifiers.alt), crate::theme::reduce_motion(ui.ctx()));
        let slide = response.dragged_by(Secondary) || response.dragged_by(Middle) || (shift && response.dragged_by(Primary));
        let turn = !slide && response.dragged_by(Primary);
        let over = response.hovered() && !ui.ctx().egui_wants_keyboard_input();
        let command = ui.input(|i| i.modifiers.command);
        let (keys, faster) = ui.input(|i| {
            use crate::keymap::{Action, held};
            let k = |a: Action| held(i, a) as i32 as f64;
            ([k(Action::FlyForward) - k(Action::FlyBack), k(Action::FlyRight) - k(Action::FlyLeft), k(Action::FlyUp) - k(Action::FlyDown)], held(i, Action::FlyFaster))
        });
        let mut hand = Hand {
            rect,
            fov: FOV,
            dt: ui.input(|i| i.stable_dt.clamp(1.0 / 1000.0, 0.1)) as f64,
            still,
            ghost: false,
            pointer: response.interact_pointer_pos().or(response.hover_pos()),
            pressed: ui.input(|i| i.pointer.any_pressed()),
            turn: turn.then(|| response.drag_delta()),
            slide: slide.then(|| response.drag_delta()),
            zoom: 0.0,
            to_middle: alt,
            forward: 0.0,
            keys: if over && !command { keys } else { [0.0; 3] },
            speed: 0.0,
            map: [-32.0, -32.0, 32.0, 32.0],
        };
        if response.hovered() {
            let (zoom, scroll) = ui.input_mut(|i| (i.zoom_delta(), std::mem::take(&mut i.smooth_scroll_delta).y));
            hand.zoom = if zoom != 1.0 { (zoom.max(0.01) as f64).ln() } else { scroll as f64 * 0.004 };
            ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        if let Some(s) = &self.shape {
            hand.speed = (s.hi.y as f64 * 0.7).clamp(4.0, 40.0) * if faster { 3.0 } else { 1.0 };
        }
        let whole = response.double_clicked() || (over && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Home)));
        self.step(&hand, whole);
        if self.nav.moving() || (self.turning && !still) {
            ui.ctx().request_repaint();
        }
    }

    /// A frame: moved by `hand`, or (`whole`) back to all of the tree.
    pub fn step(&mut self, hand: &Hand, whole: bool) {
        let (Some(camera), Some(shape)) = (self.camera, self.shape.clone()) else { return };
        let aspect = hand.rect.width() / hand.rect.height().max(1.0);
        let mut land = Stage(&shape);
        if whole {
            self.moved = false;
            self.camera = Some(self.nav.go_to(camera, shape.fit(YAW, PITCH, aspect), hand, &mut land));
            return;
        }
        let asked = hand.turn.is_some() || hand.slide.is_some() || hand.zoom != 0.0 || hand.keys != [0.0; 3];
        self.moved |= hand.turn.or(hand.slide).is_some_and(|d| d != Vec2::ZERO) || hand.zoom != 0.0 || hand.keys != [0.0; 3];
        if self.turning && !hand.still && !asked && !self.nav.moving() {
            // Round the tree's middle, as far from it as it was.
            self.moved = true;
            let by = (SPIN * hand.dt) as f32;
            let c = camera_at(shape.round(&camera, by), camera.yaw + by, camera.pitch, camera.distance);
            self.nav.keep(c);
            self.camera = Some(c);
            return;
        }
        if self.nav.at_rest(&camera, hand) {
            return;
        }
        let next = self.nav.step(camera, hand, &mut land);
        let eye = eye_of(&next);
        let next = if eye.y < REST {
            // Turned lower than the ground: as far off as it was, or each
            // move of the hand would bring it nearer.
            let turned = (next.yaw, next.pitch) != (camera.yaw, camera.pitch);
            let eye = if turned { shape.round(&camera, next.yaw - camera.yaw) } else { eye };
            camera_at(eye.with_y(REST), next.yaw, next.pitch, next.distance)
        } else {
            next
        };
        // (Gliding back to the whole tree, it gets there by itself.)
        let next = if self.moved { self.kept(&shape, &camera, shape.tilted(next), aspect) } else { next };
        if !self.moved && !self.nav.moving() {
            // All of it, whatever the way back met.
            let c = shape.fit(YAW, PITCH, aspect);
            self.nav.rest_at(c);
            self.camera = Some(c);
            return;
        }
        self.nav.keep(next);
        self.camera = Some(next);
    }

    /// As far from `was` towards `next` as the tree is still seen: all the
    /// way, or up to there and on along what does not lose it.
    fn kept(&self, shape: &Shape, was: &Camera, next: Camera, aspect: f32) -> Camera {
        let far = shape.far(aspect);
        if shape.seen(&next, aspect, far) {
            return next;
        }
        let of = |c: &Camera| {
            let e = eye_of(c);
            [e.x, e.y, e.z, c.yaw, c.pitch, c.distance]
        };
        let made = |v: &[f32; 6]| camera_at(Vec3::new(v[0], v[1], v[2]), v[3], v[4], v[5]);
        if !shape.seen(was, aspect, far) {
            // (Lost already, by a hair or by a new tree: a little towards
            // where all of it shows, no further than it takes.)
            let (from, to) = (of(was), of(&shape.fit(was.yaw, was.pitch, aspect)));
            let part = |t: f32| made(&std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t));
            return (0..8).rev().map(|k| part(0.5f32.powi(k))).find(|c| shape.seen(c, aspect, far)).unwrap_or_else(|| shape.fit(YAW, PITCH, aspect));
        }
        // Turned: round it all the same, as high as it was.
        let by = next.yaw - was.yaw;
        let eye = shape.round(was, by);
        let eye = eye.with_y(eye.y.max(REST));
        // (A hair more level where it was at the very edge of what is seen.)
        let round = [0.0, 1e-3, 1e-2].map(|ease| camera_at(eye, next.yaw, was.pitch - ease * was.pitch.signum(), was.distance));
        if let Some(c) = round.into_iter().find(|c| by != 0.0 && shape.seen(c, aspect, far)) {
            return c;
        }
        let (mut at, to) = (of(was), of(&next));
        // All at once, then its place and its angle each.
        for part in [&[0, 1, 2, 3, 4, 5][..], &[0, 1, 2], &[4], &[3]] {
            let (mut a, mut b) = (0.0f32, 1.0f32);
            let from = at;
            for _ in 0..10 {
                let t = (a + b) * 0.5;
                let mut v = from;
                for &k in part {
                    v[k] = from[k] + (to[k] - from[k]) * t;
                }
                if shape.seen(&made(&v), aspect, far) {
                    (a, at) = (t, v);
                } else {
                    b = t;
                }
            }
        }
        let c = made(&at);
        if shape.seen(&c, aspect, far) { c } else { *was }
    }

    /// The camera the tree is drawn through in a view of `size`.
    pub fn lens(&self, size: Vec2, reach: f32) -> Option<crate::tree_gpu::Camera> {
        let (c, s) = (self.camera?, self.shape.as_ref()?);
        Some(lens(&c, s, size, reach))
    }

    /// The same, as [`Model::paint`] takes it.
    pub fn view(&self, model: &Model, size: Vec2) -> View {
        self.camera.map_or_else(View::default, |c| view_of(&c, model, size))
    }
}

impl Shape {
    fn far(&self, aspect: f32) -> f32 {
        (self.fit(YAW, PITCH, aspect).distance as f64 * FAR) as f32
    }
}

fn lens(c: &Camera, s: &Shape, size: Vec2, reach: f32) -> crate::tree_gpu::Camera {
    let eye = eye_of(c);
    crate::tree_gpu::Camera::looking(eye, c.yaw, c.pitch, FOV, size, (eye - s.middle()).length(), reach)
}

fn view_of(c: &Camera, model: &Model, size: Vec2) -> View {
    let [right, up, back] = axes(c.yaw, c.pitch);
    let from = eye_of(c) - model.staged().centre;
    let tan = (FOV * 0.5).tan();
    let d = from.dot(back).max(0.5);
    let (sp, cp) = c.pitch.sin_cos();
    let tall = model.half_height * cp.abs() + model.radius * sp.abs();
    let whole = (tall / (0.85 * tan)).max(model.radius / (0.92 * tan * size.x / size.y.max(1.0))) + model.radius;
    View { yaw: -c.yaw, pitch: c.pitch, zoom: whole / d, pan: [from.dot(right) / (d * tan), from.dot(up) / (d * tan)] }
}

// ---- a house on the stage ----------------------------------------------------

/// The blocks of a house in its studio, its corner at `at` (its floor a hair
/// over the ground), on its `floors` (x0, z0, x1, z1), for [`paint_house`].
/// `reach`: how far round the middle its shade goes.
pub fn house(ctx: &egui::Context, def: &ObjectDef, cat: Option<&massif_assets::Catalogue>, at: Vec3, floors: &[[f32; 4]], reach: f32) -> Model {
    if !crate::tree_gpu::ready(ctx) {
        let mut m = blocks(ctx, def, cat);
        m.translate(at.to_array());
        return m;
    }
    let (mut m, image) = build(def, cat, false);
    let mut faces = faces(&m, &image, def);
    for v in &mut faces.vertices {
        v.pos = (Vec3::from_array(v.pos) + Vec3::new(0.5, 0.02, 0.5) + at).to_array();
    }
    m.translate(at.to_array());
    m.scene = Some(Scene::house(faces, floors, reach));
    m
}

/// The house `m` in `rect`, seen by `camera`, rounded by `corner`, standing
/// in `studio`.
pub fn paint_house(m: &mut Model, ui: &egui::Ui, rect: Rect, camera: &Camera, corner: f32, studio: &Studio) {
    let eye = Vec3::from_array(camera.eye().map(|v| v as f32));
    let seen = crate::tree_gpu::Camera::looking(eye, camera.yaw, camera.pitch, FOV, rect.size(), camera.distance, m.radius * 1.5);
    if m.paint_gpu(ui, rect, &seen, corner, false, Some(studio)) {
        return;
    }
    ui.painter().rect_filled(rect, corner, studio.back);
    studio_lines(&ui.painter().with_clip_rect(rect.shrink(1.0)), rect, &seen, studio);
    // (Framed as if a block round what the camera looks at: the same view.)
    let (tan, aspect) = ((FOV * 0.5).tan(), rect.width() / rect.height().max(1.0));
    let whole = ((camera.pitch.cos().abs() + camera.pitch.sin().abs()) / (0.85 * tan)).max(1.0 / (0.92 * tan * aspect)) + 1.0;
    let target = camera.target.map(|v| v as f32);
    if m.framing() != (target, 1.0, 1.0) {
        m.frame_as((target, 1.0, 1.0));
    }
    m.paint(&ui.painter().with_clip_rect(rect.shrink(1.0)), rect, View { yaw: -camera.yaw, pitch: camera.pitch, zoom: whole / camera.distance, pan: [0.0; 2] }, false);
}

/// The studio's grid without a graphics card: its lines on the
/// floor of the box and on its walls behind, a step's length at a time.
fn studio_lines(painter: &egui::Painter, rect: Rect, camera: &crate::tree_gpu::Camera, st: &Studio) {
    let eye = camera.eye;
    let ch = st.step.max(1.0);
    let [mx, mz] = st.middle();
    let [x0, x1, z0, z1] = st.walls;
    let (wx, wz) = (if eye.x > mx { x0 } else { x1 }, if eye.z > mz { z0 } else { z1 });
    let screen = |p: Vec3| {
        let q = camera.view_proj * p.extend(1.0);
        (q.w > 0.1).then(|| egui::pos2(rect.center().x + q.x / q.w * rect.width() * 0.5, rect.center().y - q.y / q.w * rect.height() * 0.5))
    };
    let line = |a: Vec3, b: Vec3| {
        let shown = 1.0 - ((a.y.max(b.y) - st.fades[0]) / (st.fades[1] - st.fades[0]).max(0.1)).clamp(0.0, 1.0);
        if shown > 0.02
            && let (Some(p), Some(q)) = (screen(a), screen(b))
        {
            painter.line_segment([p, q], egui::Stroke::new(1.0, st.line.gamma_multiply(st.strength * shown)));
        }
    };
    let (xs, zs) = (st.lines(0), st.lines(1));
    for &x in &xs {
        for z in zs.windows(2) {
            line(Vec3::new(x, 0.0, z[0]), Vec3::new(x, 0.0, z[1]));
        }
    }
    for &z in &zs {
        for x in xs.windows(2) {
            line(Vec3::new(x[0], 0.0, z), Vec3::new(x[1], 0.0, z));
        }
    }
    for k in 0..(st.fades[1] / ch).ceil() as i32 {
        let (y, top) = (k as f32 * ch, (k + 1) as f32 * ch);
        for &z in &zs {
            line(Vec3::new(wx, y, z), Vec3::new(wx, top, z));
        }
        for &x in &xs {
            line(Vec3::new(x, y, wz), Vec3::new(x, top, wz));
        }
        line(Vec3::new(wx, top, z0), Vec3::new(wx, top, z1));
        line(Vec3::new(x0, top, wz), Vec3::new(x1, top, wz));
    }
}

// ---- a tree on the stage -----------------------------------------------------

/// A tree ready to be shown.
pub struct Tree {
    pub model: Model,
    pub shape: std::sync::Arc<Shape>,
}

impl Tree {
    /// Its picture in `rect`, seen as `seat` sees it, or whole; `ruled`: in
    /// the studio of the Building Designer rather than on its own ground.
    pub fn paint(&self, ui: &egui::Ui, rect: Rect, seat: Option<&Seat>, corner: f32, ruled: bool) {
        let studio = ruled.then(|| self.shape.studio(&crate::theme::Palette::of(ui)));
        let size = rect.size();
        let whole = || self.shape.fit(YAW, PITCH, size.x / size.y.max(1.0));
        let reach = self.model.radius * 1.5;
        let lens = seat.and_then(|s| s.lens(size, reach)).unwrap_or_else(|| lens(&whole(), &self.shape, size, reach));
        // (Only grass and leaves sway.)
        let sways = seat.is_some() && studio.is_none() && self.model.scene.as_ref().is_some_and(|s| s.under == Ground::Grass);
        if self.model.paint_gpu(ui, rect, &lens, corner, sways, studio.as_ref()) {
            return;
        }
        // Without a graphics card: over the studio's lines, or a plain light
        // sky.
        ui.painter().rect_filled(rect, corner, studio.map_or(SKY, |s| s.back));
        if let Some(s) = &studio {
            studio_lines(&ui.painter().with_clip_rect(rect.shrink(1.0)), rect, &lens, s);
        }
        let view = seat.map_or_else(|| view_of(&whole(), &self.model, size), |s| s.view(&self.model, size));
        self.model.paint(&ui.painter().with_clip_rect(rect.shrink(1.0)), rect, view, studio.is_none());
    }
}

/// The colour of the stage's sky near the ground, where nothing is drawn yet.
pub const SKY: Color32 = Color32::from_rgb(196, 210, 226);

/// What is made: a tree of these settings and of the next seeds, or rocks,
/// the one shown first and those of the small pictures.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Tree(TreeParams),
    Rocks(Vec<RockRecipe>),
}

/// What is asked of the nursery.
#[derive(Clone)]
pub struct Order {
    pub what: What,
    pub shown: Shown,
    /// The game's and the mods' blocks, and whether Conquest Reforged's are
    /// among them.
    pub catalogue: Option<std::sync::Arc<massif_assets::Catalogue>>,
    pub conquest: bool,
    /// How many small pictures are wanted beside the one shown.
    pub seeds: usize,
}

impl PartialEq for Order {
    fn eq(&self, o: &Self) -> bool {
        self.what == o.what && self.shown == o.shown && self.conquest == o.conquest && self.seeds == o.seeds && self.catalogue.as_ref().map(std::sync::Arc::as_ptr) == o.catalogue.as_ref().map(std::sync::Arc::as_ptr)
    }
}

enum Grown {
    /// The tree itself, of order number so.
    Main(u64, Box<Tree>),
    /// The one so many seeds on.
    Next(usize, Box<Tree>),
    /// All of an order's trees are made.
    All(u64),
}

/// Where orders go, by their numbers, and where the trees come from.
type Line = (Sender<(u64, Order)>, Receiver<Grown>);

/// The trees made in the background.
#[derive(Default)]
pub struct Nursery {
    line: Option<Line>,
    asked: Option<Order>,
    /// How many orders were given, and the last one done.
    orders: u64,
    done: u64,
    /// The tree shown, its number, and the next seeds'.
    pub main: Option<Tree>,
    pub number: u64,
    pub next: Vec<Option<Tree>>,
}

impl Nursery {
    /// The trees `order` asks for, as they come: those there stay until
    /// then.
    pub fn ask(&mut self, ctx: &egui::Context, order: Order) {
        if self.asked.as_ref() != Some(&order) {
            self.orders += 1;
            self.next.resize_with(order.seeds, || None);
            let line = self.line.get_or_insert_with(|| {
                let (orders, taken) = channel::<(u64, Order)>();
                let (made, out) = channel();
                let ctx = ctx.clone();
                std::thread::Builder::new().name("grow trees".into()).spawn(move || work(&ctx, &taken, &made)).expect("a thread");
                (orders, out)
            });
            let _ = line.0.send((self.orders, order.clone()));
            self.asked = Some(order);
        }
        while let Some(g) = self.line.as_ref().and_then(|l| l.1.try_recv().ok()) {
            self.take(g);
        }
    }

    fn take(&mut self, g: Grown) {
        match g {
            Grown::Main(n, mut tree) => {
                if let Some(old) = &self.main {
                    tree.model.take_over(&old.model);
                }
                self.main = Some(*tree);
                self.number = n;
            }
            Grown::Next(k, mut tree) => {
                if let Some(slot) = self.next.get_mut(k) {
                    if let Some(old) = &slot {
                        tree.model.take_over(&old.model);
                    }
                    *slot = Some(*tree);
                }
            }
            Grown::All(n) => self.done = n,
        }
    }

    /// Whether trees asked for are still being made.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.done < self.orders
    }

    /// Wait for all that was asked (the tests' pictures).
    #[cfg(test)]
    pub fn settle(&mut self) {
        while self.busy() {
            let g = self.line.as_ref().expect("asked").1.recv().expect("the nursery works");
            self.take(g);
        }
    }
}

fn work(ctx: &egui::Context, orders: &Receiver<(u64, Order)>, made: &Sender<Grown>) {
    let Ok(mut order) = orders.recv() else { return };
    'orders: loop {
        // The last one asked for: those before it are of no use any more.
        while let Ok(o) = orders.try_recv() {
            order = o;
        }
        let (n, o) = &order;
        for k in 0..=o.seeds {
            if k > 0
                && let Ok(newer) = orders.try_recv()
            {
                order = newer;
                continue 'orders;
            }
            let tree = match &o.what {
                What::Tree(p) => raise(ctx, &TreeParams { seed: p.seed.wrapping_add(k as u64), ..p.clone() }, o, k == 0),
                What::Rocks(all) => match all.get(k) {
                    Some(r) => set_down(ctx, r, o, k == 0),
                    None => continue,
                },
            };
            let tree = Box::new(tree);
            if made.send(if k == 0 { Grown::Main(*n, tree) } else { Grown::Next(k - 1, tree) }).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        if made.send(Grown::All(*n)).is_err() {
            return;
        }
        ctx.request_repaint();
        order = match orders.recv() {
            Ok(o) => o,
            Err(_) => return,
        };
    }
}

/// The settings of a tree as `shown` shows it: the blocks of the set picked
/// over the picture.
pub fn shown_params(p: &TreeParams, shown: Shown) -> TreeParams {
    let mut p = p.clone();
    // (No snow lies on the mod's sprays and tufts: see its slider.)
    if p.block_set.is_some() && !p.habit.is_empty() {
        p.snow = 0.0;
    }
    match shown {
        Shown::Procedural => {}
        Shown::Minecraft => crate::grow_trees::in_minecraft(&mut p),
        Shown::Conquest if p.block_set.is_none() => crate::grow_trees::in_conquest(&mut p),
        Shown::Conquest => {}
    }
    p
}

/// The bark and the leaves of the tree of `p`, of the colours of the blocks it
/// is laid in: a cherry's leaves are pink, a larch's golden. None without the
/// blocks' textures.
fn own_hues(cat: Option<&massif_assets::Catalogue>, p: &TreeParams) -> Option<([u8; 3], [u8; 3])> {
    let (cat, set) = (cat?, p.blocks());
    let look = set.look(&p.habit, &p.wood, &p.leaves);
    let of = set.resolve_look(&look, &look.wood);
    let leaves = |id: &str| cat.drawn(id).map(|b| b.color.map(f32::from));
    // (A conifer's sprays are its leaves.)
    let (first, second, share) = match &look.sprays[..] {
        [] => (of.leaves(0)?, look.second.as_str(), look.share),
        [one] => (one.as_str(), "", 0.0),
        [one, two, ..] => (one.as_str(), two.as_str(), look.light),
    };
    let mut green = leaves(first)?;
    if let Some(other) = leaves(second) {
        green = [0, 1, 2].map(|k| green[k] + (other[k] - green[k]) * share);
    }
    // A texture's mean has its shadows in it: the colour in the sun is
    // lighter, that of dark leaves the more so.
    let lit = |c: [f32; 3]| {
        let l = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1.0);
        let by = 100.0 * (l / 80.0).powf(if l < 80.0 { 0.7 } else { 0.85 }) / l;
        c.map(|v| (v * by.min(235.0 / c[0].max(c[1]).max(c[2]).max(1.0))) as u8)
    };
    Some((lit(cat.drawn(of.bark()?)?.side_color.map(f32::from)), lit(green)))
}

/// The tree of `p`, on the stage as `o` asks. `main`: framed as the tree
/// is in the other tabs too, a person beside it, so that all are seen from
/// the same place.
pub fn raise(ctx: &egui::Context, p: &TreeParams, o: &Order, main: bool) -> Tree {
    let mut framed = Hull::default();
    let mut shown: Option<(Model, Hull, Option<ObjectDef>, Option<Plant>)> = None;
    for s in [Shown::Procedural, Shown::Minecraft, Shown::Conquest] {
        if s != o.shown && (!main || (s == Shown::Conquest && !o.conquest)) {
            continue;
        }
        let q = shown_params(p, s);
        let (hull, def, pl) = if s == Shown::Procedural {
            let pl = massif_core::treegen::plant(&q);
            (Hull::of_plant(&pl), None, Some(pl))
        } else {
            let def = massif_core::treegen::grow(&q, "preview");
            (Hull::of_blocks(&def, o.conquest), Some(def), None)
        };
        framed.join(&hull);
        if s == o.shown {
            let mut model = match (&def, &pl) {
                (Some(def), _) => on_stage(ctx, def, o.catalogue.as_deref()),
                (_, Some(pl)) => plant(ctx, pl, q.foliage, q.snow, own_hues(o.catalogue.as_deref(), &q)),
                _ => unreachable!("one or the other"),
            };
            if !crate::tree_gpu::ready(ctx) {
                model.lay_floor(ctx, o.catalogue.as_deref(), ground_for(&q.leaves));
            }
            shown = Some((model, hull, def, pl));
        }
    }
    let (mut model, own, def, pl) = shown.expect("the one shown is among them");
    let shape = Shape::new(
        &own,
        &framed,
        main.then(|| stands(&framed)),
        |g| match (&def, &pl) {
            (Some(def), _) => fill_blocks(g, def),
            (_, Some(pl)) => fill_plant(g, pl),
            _ => {}
        },
        pl.is_some(),
    );
    if main && let Some(scene) = &mut model.scene {
        let at = stands(&framed);
        let (v, i) = person(at);
        scene.stand(at, &v, &i);
    }
    model.upload(ctx, main);
    Tree { model, shape: std::sync::Arc::new(shape) }
}

/// The ground a rock of `r` belongs on.
fn ground_of(r: &RockRecipe) -> Ground {
    match r.material {
        _ if r.snow > 0.3 => Ground::Snow,
        Material::Ice => Ground::Snow,
        Material::Sandstone => Ground::Sand,
        Material::RedSandstone => Ground::RedSand,
        // (A mossy boulder lies in a meadow; any other stone, among stones.)
        _ if r.kind == Kind::Boulder && r.moss > 0.2 => Ground::Grass,
        _ => Ground::Rock,
    }
}

/// The rock of `r` on the stage, on the ground it belongs on.
/// `main`: the one shown first, with a person beside it to give its size.
pub fn set_down(ctx: &egui::Context, r: &RockRecipe, o: &Order, main: bool) -> Tree {
    let def = r.make("preview");
    let hull = Hull::of_blocks(&def, false);
    let under = ground_of(r);
    let mut model = on_stage(ctx, &def, o.catalogue.as_deref());
    if !crate::tree_gpu::ready(ctx) {
        model.lay_floor(ctx, o.catalogue.as_deref(), match under {
            Ground::Grass => "minecraft:grass_block",
            Ground::Snow => "minecraft:snow_block",
            Ground::Rock => "minecraft:stone",
            Ground::Sand => "minecraft:sand",
            Ground::RedSand => "minecraft:red_sand",
        });
    }
    let mut shape = Shape::new(&hull, &hull, None, |g| fill_blocks(g, &def), false);
    let person_at = main.then(|| shape.beside());
    if let Some(at) = person_at {
        shape.frame(at);
    }
    if let Some(scene) = &mut model.scene {
        scene.under = under;
        if let Some(at) = person_at {
            let (v, i) = person(at);
            scene.stand(at, &v, &i);
        }
    }
    model.upload(ctx, main);
    Tree { model, shape: std::sync::Arc::new(shape) }
}

/// The stage and the small pictures under it, in `height` points: what
/// `nursery` has made, seen from `seat`, named `name`; the small ones, under
/// `heading`, each with its name of `others`; `ruled`: in the studio (see
/// [`Tree::paint`]). Where the stage is, and which
/// small one was clicked (`takes`: they can be).
#[allow(clippy::too_many_arguments)]
pub fn show(ui: &mut egui::Ui, nursery: &Nursery, seat: &mut Seat, height: f32, name: &str, heading: &str, others: &[String], takes: bool, ruled: bool) -> (Rect, Option<usize>) {
    let pal = crate::theme::Palette::of(ui);
    let empty = if ruled { Studio::of(&pal, 1.0, [0.0; 4], [0.0; 2]).back } else { SKY };
    let width = ui.available_width().max(300.0);
    let gap = 6.0;
    let side = (width - gap * (crate::grow_trees::NEXT as f32 - 1.0)) / crate::grow_trees::NEXT as f32;
    let small = (side * 0.7).clamp(64.0, (height * 0.2).clamp(64.0, 132.0));
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, (height - small - 34.0).max(200.0)), egui::Sense::click_and_drag());
    let radius = crate::theme::TILE_RADIUS;
    if let Some(tree) = &nursery.main {
        seat.follow(&tree.shape, nursery.number, rect.size());
        seat.moved_by(ui, &response);
        tree.paint(ui, rect, Some(seat), radius as f32, ruled);
        let [tall, wide] = tree.shape.size.map(|v| v.round().max(1.0) as i64);
        crate::grow_trees::tag(ui, rect.left_bottom() + egui::vec2(8.0, -8.0), &tr!("{tall} blocks tall, {wide} wide", tall, wide));
    } else {
        // (The very first one is on its way.)
        ui.painter().rect_filled(rect, radius, empty);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    if others.is_empty() {
        return (rect, None);
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new(heading).size(11.5).color(pal.weak).medium());
    ui.add_space(2.0);
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (k, (next, name)) in nursery.next.iter().zip(others).enumerate() {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(side, small), if takes { egui::Sense::click() } else { egui::Sense::hover() });
            match next {
                Some(tree) => tree.paint(ui, rect, None, radius as f32, ruled),
                None => {
                    ui.painter().rect_filled(rect, radius, empty);
                }
            }
            crate::grow_trees::tag(ui, rect.left_bottom() + egui::vec2(6.0, -6.0), name);
            let hot = takes && (response.hovered() || response.has_focus());
            ui.painter().rect_stroke(rect, radius, if hot { egui::Stroke::new(2.0, pal.accent) } else { egui::Stroke::new(1.0, pal.border) }, egui::StrokeKind::Inside);
            if takes && response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            response.widget_info(|| egui::WidgetInfo::labeled(if takes { egui::Role::Button } else { egui::Role::Image }, true, name));
            if takes && response.clicked() {
                picked = Some(k);
            }
        }
    });
    (rect, picked)
}

/// The room of a tree's blocks.
fn fill_blocks(g: &mut Grid, def: &ObjectDef) {
    filled(def, |_, p| {
        // (Cells a block wide: one is enough.)
        if g.side >= 1.0 {
            g.set(p + 0.5);
            return;
        }
        for c in 0..8 {
            g.set(p + Vec3::new(0.25 + 0.5 * (c & 1) as f32, 0.25 + 0.5 * (c >> 1 & 1) as f32, 0.25 + 0.5 * (c >> 2) as f32));
        }
    });
}

/// The room of a tree as it grows: its wood, and its cards of leaves.
fn fill_plant(g: &mut Grid, pl: &Plant) {
    let foot = pl.limbs.first().and_then(|l| l.first()).map_or([0.0; 3], |j| j.at);
    let at = |p: [f32; 3]| Vec3::new(p[0] - foot[0], p[2], p[1] - foot[1]);
    let step = g.side * 0.8;
    for l in &pl.limbs {
        for w in l.windows(2) {
            let (a, b) = (at(w[0].at), at(w[1].at));
            let n = ((b - a).length() / step).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let (p, r) = (a.lerp(b, t), w[0].r + (w[1].r - w[0].r) * t);
                let k = (r / step).ceil() as i32;
                for dx in -k..=k {
                    for dz in -k..=k {
                        let d = Vec3::new(dx as f32, 0.0, dz as f32) / k.max(1) as f32 * r;
                        if d.length() <= r * 1.01 {
                            g.set(p + d);
                        }
                    }
                }
            }
        }
    }
    for b in &pl.fins {
        for z in (0..=(b.height / step) as usize).map(|i| i as f32 * step) {
            for d in (0..=(b.out(z) / step) as usize).map(|i| i as f32 * step) {
                g.set(Vec3::new(b.way.cos() * d, z, b.way.sin() * d));
            }
        }
    }
    for c in &pl.cards {
        let (a, along, face) = (at(c.at), Vec3::new(c.along[0], c.along[2], c.along[1]), Vec3::new(c.face[0], c.face[2], c.face[1]));
        let across = along.cross(face) * c.size;
        for (u, v) in [(0.0, 0.1), (-0.25, 0.4), (0.25, 0.4), (0.0, 0.5), (-0.25, 0.8), (0.25, 0.8)] {
            g.set(a + across * u + along * (c.size * v));
        }
    }
}

// ---- a tree's blocks on the stage --------------------------------------------

/// A tree's blocks as the stage draws them: on the graphics card, each face
/// of its texture, or as [`Model::paint`] paints them.
fn on_stage(ctx: &egui::Context, def: &ObjectDef, cat: Option<&massif_assets::Catalogue>) -> Model {
    if !crate::tree_gpu::ready(ctx) {
        return blocks(ctx, def, cat);
    }
    let (mut m, image) = build(def, cat, true);
    let faces = faces(&m, &image, def);
    // How far the trunk's foot goes from its middle.
    let mut trunk = 0.4f32;
    let woody: Vec<bool> = def.palette.iter().map(|b| !leafy(b) && !b.contains("dirt") && !b.contains("litter") && !b.contains("snow") && !b.contains("roots")).collect();
    filled(def, |k, p| {
        let c = p + 0.5;
        if p.y < 0.5 && woody.get(k as usize).copied().unwrap_or(false) && c.x.hypot(c.z) < 4.0 {
            trunk = trunk.max(c.x.hypot(c.z) + 0.4);
        }
    });
    m.scene = Some(Scene::in_blocks(faces, trunk, m.ground * 1.6));
    m
}

/// How much of the sky each corner of a tree's blocks sees: how open the
/// cells round it are, through the leaves.
struct Sky {
    n: [i32; 3],
    /// How much light goes through each block of the palette, the blocks, and
    /// what each cell sees, once worked out: those at a face only, and a great
    /// rock is nearly all heart.
    lets: Vec<f32>,
    blocks: std::sync::Arc<Vec<u16>>,
    seen: std::collections::HashMap<u32, f32, std::hash::BuildHasherDefault<Spread>>,
}

/// Cells by their number, spread out: quicker than the library's own.
#[derive(Default)]
struct Spread(u64);

impl std::hash::Hasher for Spread {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01b3));
    }

    fn write_u32(&mut self, v: u32) {
        let h = (v as u64 ^ self.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = h ^ h >> 32;
    }
}

impl Sky {
    fn of(def: &ObjectDef) -> Sky {
        let lets: Vec<f32> = def
            .palette
            .iter()
            .enumerate()
            .map(|(k, b)| {
                let id = b.split('[').next().unwrap_or(b);
                if k == 0 || id.ends_with(":air") {
                    1.0
                } else if leafy(b) {
                    0.62
                } else if ["_log", "_wood", "_block", "_bark", "dirt"].iter().any(|e| id.ends_with(e)) {
                    0.0
                } else {
                    0.8
                }
            })
            .collect();
        let n = def.size.map(|s| s as i32);
        Sky { n, lets, blocks: def.blocks.clone(), seen: Default::default() }
    }

    fn through(&self, i: usize) -> f32 {
        self.blocks.get(i).and_then(|&b| self.lets.get(b as usize)).copied().unwrap_or(1.0)
    }

    fn index(&self, c: [i32; 3]) -> Option<usize> {
        (0..3).all(|k| c[k] >= 0 && c[k] < self.n[k]).then(|| ((c[1] * self.n[2] + c[2]) * self.n[0] + c[0]) as usize)
    }

    /// What the middle of cell `c` sees: the mean along nine ways, up and
    /// level, nearer the zenith weighing more.
    fn cell(&mut self, c: [i32; 3]) -> f32 {
        const WAYS: [([i32; 3], f32); 9] = [([0, 1, 0], 1.5), ([1, 0, 0], 0.5), ([-1, 0, 0], 0.5), ([0, 0, 1], 0.5), ([0, 0, -1], 0.5), ([1, 1, 1], 1.0), ([-1, 1, 1], 1.0), ([1, 1, -1], 1.0), ([-1, 1, -1], 1.0)];
        let here = self.index(c);
        if let Some(i) = here {
            if self.through(i) == 0.0 {
                return 0.0;
            }
            if let Some(&v) = self.seen.get(&(i as u32)) {
                return v;
            }
        }
        let (mut sum, mut all) = (0.0, 0.0);
        for (d, w) in WAYS {
            let mut light = 1.0f32;
            let mut at = c;
            for _ in 0..7 {
                at = [at[0] + d[0], at[1] + d[1], at[2] + d[2]];
                match self.index(at) {
                    Some(i) => light *= self.through(i),
                    None if at[1] < 0 => break,
                    None => {}
                }
            }
            sum += light * w;
            all += w;
        }
        let v = (sum / all).max(0.06);
        if let Some(i) = here {
            self.seen.insert(i as u32, v);
        }
        v
    }

    /// What `p` (in the object's cells) sees, smoothly between the cells
    /// round it.
    fn at(&mut self, p: Vec3) -> f32 {
        let q = p - 0.5;
        let (lo, f) = (q.floor(), q - q.floor());
        let mut v = 0.0;
        for k in 0..8 {
            let d = [k & 1, k >> 1 & 1, k >> 2];
            let w: f32 = (0..3).map(|i| if d[i] == 1 { f[i] } else { 1.0 - f[i] }).product();
            if w > 1e-4 {
                v += w * self.cell([lo.x as i32 + d[0], lo.y as i32 + d[1], lo.z as i32 + d[2]]);
            }
        }
        v
    }
}

/// The faces of `m` (made of `def`, its textures in `image`) for the
/// graphics card. What lies in the ground under the tree is left out: the
/// stage has its own.
fn faces(m: &Model, image: &egui::ColorImage, def: &ObjectDef) -> Blocks {
    let [w, h] = image.size;
    let cols = (w / TILE).max(1);
    let tiles: Vec<Vec<u8>> = (0..cols * (h / TILE))
        .map(|k| {
            let (ox, oy) = (k % cols * TILE, k / cols * TILE);
            (0..TILE * TILE).flat_map(|i| image.pixels[(oy + i / TILE) * w + ox + i % TILE].to_srgba_unmultiplied()).collect()
        })
        .collect();
    let cut: Vec<bool> = tiles.iter().map(|t: &Vec<u8>| t.as_chunks::<4>().0.iter().any(|p| p[3] < 128)).collect();
    let mut out = Blocks { tiles, ..Default::default() };
    // The middle of the crown: its leaves turn their light side from it.
    let v3 = |i: u32| Vec3::from_array(m.pos[i as usize]);
    let tile_of = |q: &[u32; 4]| {
        let c = q.iter().fold((0.0, 0.0), |c, &i| (c.0 + m.uv[i as usize].x * 0.25, c.1 + m.uv[i as usize].y * 0.25));
        let (x, y) = ((c.0 * w as f32 / TILE as f32) as usize, (c.1 * h as f32 / TILE as f32) as usize);
        (y * cols + x.min(cols - 1)).min(cut.len() - 1)
    };
    let (mut crown, mut n) = (Vec3::ZERO, 0.0);
    for (q, both) in &m.quads {
        if *both && cut[tile_of(q)] {
            crown += (v3(q[0]) + v3(q[2])) * 0.5;
            n += 1.0;
        }
    }
    let crown = crown / f32::max(n, 1.0) - Vec3::Y * m.half_height * 0.25;
    let to_cells = Vec3::from_array(def.anchor.map(|a| a as f32));
    let mut sky = Sky::of(def);
    let linear = |c: u8, k: f32| (c as f32 / 255.0 / k).min(1.0).powf(2.2);
    out.vertices.reserve(m.quads.len() * 4);
    out.indices.reserve(m.quads.len() * 6);
    for (q, both) in &m.quads {
        let p = q.map(v3);
        if p.iter().all(|p| p.y < 0.01) {
            continue;
        }
        let tile = tile_of(q);
        let leaves = *both && cut[tile];
        let face = (p[2] - p[0]).cross(p[3] - p[1]).normalize_or(Vec3::Y);
        let middle = (p[0] + p[2]) * 0.5;
        let radial = (middle - crown).normalize_or(Vec3::Y);
        let front = if leaves && face.dot(radial) < 0.0 { -face } else { face };
        // (The game's light on a face, taken off again.)
        let k = 0.6 * face.x * face.x + 0.8 * face.z * face.z + if face.y > 0.0 { 1.0 } else { 0.5 } * face.y * face.y;
        let first = out.vertices.len() as u32;
        let (tx, ty) = ((tile % cols) as f32, (tile / cols) as f32);
        for (j, &i) in q.iter().enumerate() {
            let normal = if leaves { (front * 0.4 + (p[j] - crown).normalize_or(Vec3::Y) * 0.6 + Vec3::Y * 0.1).normalize_or(Vec3::Y) } else { face };
            // (Drawn in a little, so that a corner is not in the next block.)
            let ao = sky.at(p[j].lerp(middle, 0.1) + front * 0.45 + to_cells);
            let c = m.color[i as usize];
            let uv = m.uv[i as usize];
            out.vertices.push(BlockV {
                pos: (p[j] - Vec3::new(0.5, 0.0, 0.5)).to_array(),
                normal: normal.to_array(),
                uv: [uv.x * w as f32 / TILE as f32 - tx, uv.y * h as f32 / TILE as f32 - ty],
                kind: [tile as f32, leaves as u8 as f32],
                color: [linear(c.r(), k), linear(c.g(), k), linear(c.b(), k), ao],
            });
        }
        out.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    out
}

/// A person a player's size, standing at `at`, turned to the view as it
/// first is: plain, to read the tree's size by.
fn person(at: Vec3) -> (Vec<BlockV>, Vec<u32>) {
    let (mut v, mut i) = (Vec::new(), Vec::new());
    let s = PERSON / 32.0;
    let turn = glam::Quat::from_rotation_y(YAW + 0.25);
    let skin = [0.50, 0.33, 0.24];
    let shirt = [0.12, 0.27, 0.36];
    let trousers = [0.075, 0.085, 0.14];
    let hair = [0.07, 0.045, 0.03];
    let shoes = [0.05, 0.05, 0.055];
    // Boxes in the player's own sixteenths: middle, half size, colour.
    let parts: [([f32; 3], [f32; 3], [f32; 3]); 11] = [
        ([0.0, 27.8, 0.0], [4.0, 3.8, 4.0], skin),
        ([0.0, 31.0, -0.2], [4.25, 1.2, 4.3], hair),
        ([0.0, 28.6, -3.4], [4.25, 2.6, 1.1], hair),
        ([0.0, 18.0, 0.0], [4.0, 6.0, 2.0], shirt),
        ([-6.0, 20.5, 0.0], [1.95, 3.5, 1.95], shirt),
        ([6.0, 20.5, 0.0], [1.95, 3.5, 1.95], shirt),
        ([-6.0, 14.5, 0.0], [1.85, 2.5, 1.85], skin),
        ([6.0, 14.5, 0.0], [1.85, 2.5, 1.85], skin),
        ([-2.05, 7.0, 0.0], [1.95, 5.0, 1.95], trousers),
        ([2.05, 7.0, 0.0], [1.95, 5.0, 1.95], trousers),
        ([0.0, 1.0, 0.2], [4.05, 1.05, 2.2], shoes),
    ];
    for (mid, half, color) in parts {
        let (mid, half) = (Vec3::from_array(mid), Vec3::from_array(half));
        for axis in 0..3 {
            for sign in [-1.0f32, 1.0] {
                let mut n = Vec3::ZERO;
                n[axis] = sign;
                let mut a = Vec3::ZERO;
                a[(axis + 1) % 3] = 1.0;
                let b = n.cross(a);
                let first = v.len() as u32;
                for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let p = mid + (n + a * x + b * y) * half;
                    v.push(BlockV { pos: (at + turn * (p * s)).to_array(), normal: (turn * n).to_array(), uv: [0.5, 0.5], kind: [0.0, 0.0], color: [color[0], color[1], color[2], 0.55 + 0.45 * (p.y / 20.0).min(1.0)] });
                }
                i.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
            }
        }
    }
    (v, i)
}

impl Model {
    /// Its meshes put on the graphics card, for the preview (`main`) or a
    /// small picture.
    fn upload(&mut self, ctx: &egui::Context, main: bool) {
        if let Some(scene) = &self.scene {
            *self.gpu.get_mut().unwrap_or_else(|e| e.into_inner()) = crate::tree_gpu::Gpu::of(ctx, scene, main);
        }
    }

    /// Drawn where `old` was.
    fn take_over(&mut self, old: &Model) {
        let mut old = old.gpu.lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(new), Some(old)) = (self.gpu.get_mut().unwrap_or_else(|e| e.into_inner()), old.as_mut()) {
            new.take_over(old);
        }
    }
}

#[cfg(test)]
#[path = "tree_stage_tests.rs"]
mod tests;
