//! The field of a [`RockShape`]: about how far a point is from its rock, in
//! blocks, negative inside, and what the rock is made of there.
//!
//! Points are in blocks from where the shape stands. A shape moved on the
//! map keeps its look; only its feet follow the land.

use super::{RockShape, Sweep, V3, along, cross, dot, soft, sub, unit};
use crate::caves::noise::{fbm, gradient, hash3};

/// A ring of a sweep, its path made smooth and cut fine.
#[derive(Debug, Clone, Copy)]
struct Ring {
    at: V3,
    tangent: V3,
    u: V3,
    v: V3,
    half: [f32; 2],
}

/// The body between two rings.
#[derive(Debug, Clone, Copy)]
struct Segment {
    a: Ring,
    b: Ring,
    /// Whether the path ends at `a`, at `b`.
    ends: [bool; 2],
    square: f32,
}

/// The distance to a body, and how far its surface there is from level
/// (the size of the normal's upright part).
#[derive(Debug, Clone, Copy)]
pub(super) struct Near {
    pub d: f32,
    pub up: f32,
    /// Half the body's thickness there: what wear has to eat.
    pub room: f32,
    /// The lowest and the highest the body goes there: what a cave's floor
    /// is laid from. Far down where the path goes up, a shaft.
    pub low: f32,
    pub high: f32,
}

const FAR: Near = Near { d: 1.0e6, up: 0.0, room: 1.0, low: -1.0e6, high: -1.0e6 };

impl Segment {
    /// The distance to it: of first order from its surface, never more than
    /// the true one outside.
    #[inline]
    fn near(&self, p: V3) -> Near {
        let (qa, qb) = (sub(p, self.a.at), sub(self.b.at, p));
        // Between the planes of its two rings, which its neighbours share.
        let (s0, s1) = (dot(qa, self.a.tangent), dot(qb, self.b.tangent));
        let (t, over) = if s0 < 0.0 {
            (0.0, -s0)
        } else if s1 < 0.0 {
            (1.0, -s1)
        } else {
            (s0 / (s0 + s1).max(1e-6), 0.0)
        };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let at = [mix(self.a.at[0], self.b.at[0]), mix(self.a.at[1], self.b.at[1]), mix(self.a.at[2], self.b.at[2])];
        let u = [mix(self.a.u[0], self.b.u[0]), mix(self.a.u[1], self.b.u[1]), mix(self.a.u[2], self.b.u[2])];
        let v = [mix(self.a.v[0], self.b.v[0]), mix(self.a.v[1], self.b.v[1]), mix(self.a.v[2], self.b.v[2])];
        let (ha, hb) = (mix(self.a.half[0], self.b.half[0]), mix(self.a.half[1], self.b.half[1]));
        let room = ha.min(hb);
        let steep = ((mix(self.a.tangent[1].abs(), self.b.tangent[1].abs()) - 0.62) / 0.2).clamp(0.0, 1.0);
        let tall = (u[1] * ha).hypot(v[1] * hb);
        let (low, high) = (at[1] - tall - 200.0 * steep, at[1] + tall);
        let q = sub(p, at);
        let (x, y) = (dot(q, u), dot(q, v));
        let (ax, ay) = ((x / ha).abs().max(1e-5), (y / hb).abs().max(1e-5));
        // A superellipse: f is 1 on it, and grows straight along each ray.
        let n = self.square;
        let (px, py) = (ax.powf(n - 1.0), ay.powf(n - 1.0));
        let sum = px * ax + py * ay;
        let f = sum.powf(1.0 / n);
        let k = f / sum;
        let (gx, gy) = (k * px / ha, k * py / hb);
        let g = (gx * gx + gy * gy).sqrt();
        let mut d = (f - 1.0) / g;
        let up = (gx * x.signum() * u[1] + gy * y.signum() * v[1]) / g;
        if over > 0.0 {
            // Past a ring: another segment's, or the flat end of the path.
            d = if d > 0.0 { d.hypot(over) } else { over };
            return Near { d, up: if d > 0.0 && over >= d * 0.7 { self.a.tangent[1].abs() } else { up }, room, low, high };
        }
        // Under a flat end, the end is the nearest surface.
        if self.ends[0] && -s0 > d {
            return Near { d: -s0, up: self.a.tangent[1], room, low, high };
        }
        if self.ends[1] && -s1 > d {
            return Near { d: -s1, up: self.b.tangent[1], room, low, high };
        }
        Near { d, up, room, low, high }
    }
}

/// The path of a sweep, smooth through its handles, cut into segments.
fn segments(s: &Sweep) -> Vec<Segment> {
    let n = s.handles.len();
    if n < 2 {
        return Vec::new();
    }
    let at = |i: isize| -> usize { if s.closed { i.rem_euclid(n as isize) as usize } else { i.clamp(0, n as isize - 1) as usize } };
    let spans = if s.closed { n } else { n - 1 };
    let mut points: Vec<(V3, [f32; 2], f32)> = Vec::new();
    for i in 0..spans as isize {
        let h = [i - 1, i, i + 1, i + 2].map(|k| s.handles[at(k)]);
        let len = dot(sub(h[2].at, h[1].at), sub(h[2].at, h[1].at)).sqrt();
        let cuts = (len / 4.0).ceil().clamp(2.0, 12.0) as usize;
        for c in 0..cuts {
            let t = c as f32 / cuts as f32;
            // Catmull and Rom's curve; widths eased, never past their own.
            let curve = |p: [f32; 4]| 0.5 * (2.0 * p[1] + (p[2] - p[0]) * t + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t * t + (3.0 * p[1] - p[0] - 3.0 * p[2] + p[3]) * t * t * t);
            let e = t * t * (3.0 - 2.0 * t);
            let ease = |a: f32, b: f32| a + (b - a) * e;
            points.push(([0, 1, 2].map(|k| curve(h.map(|h| h.at[k]))), [0, 1].map(|k| ease(h[1].half[k], h[2].half[k]).max(0.5)), ease(h[1].turn, h[2].turn)));
        }
    }
    if !s.closed {
        let h = s.handles[n - 1];
        points.push((h.at, h.half.map(|v| v.max(0.5)), h.turn));
    }
    let m = points.len();
    let rings: Vec<Ring> = (0..m)
        .map(|i| {
            let (a, b) = if s.closed { ((i + m - 1) % m, (i + 1) % m) } else { (i.saturating_sub(1), (i + 1).min(m - 1)) };
            let tangent = unit(sub(points[b].0, points[a].0));
            let mut u = along(s.side, tangent, -dot(s.side, tangent));
            if dot(u, u) < 1e-4 {
                u = cross(tangent, [0.577, 0.211, 0.789]);
            }
            let u = unit(u);
            let v = cross(tangent, u);
            let (sin, cos) = points[i].2.to_radians().sin_cos();
            let turned = |a: V3, b: V3, k: f32| along([a[0] * cos, a[1] * cos, a[2] * cos], b, k * sin);
            Ring { at: points[i].0, tangent, u: turned(u, v, 1.0), v: turned(v, u, -1.0), half: points[i].1 }
        })
        .collect();
    let count = if s.closed { m } else { m - 1 };
    (0..count).map(|i| Segment { a: rings[i], b: rings[(i + 1) % m], ends: [!s.closed && i == 0, !s.closed && i + 1 == count], square: s.square.clamp(2.0, 12.0) }).collect()
}

/// The land under a shape: heights by column, in blocks from where the shape
/// stands.
#[derive(Debug, Clone)]
pub struct Land {
    pub x0: i32,
    pub z0: i32,
    pub w: i32,
    pub h: i32,
    pub top: Vec<f32>,
}

impl Land {
    /// The land of `(x, z)`, the box's edge going on outside it.
    #[inline]
    pub fn at(&self, x: i32, z: i32) -> f32 {
        let (i, k) = ((x - self.x0).clamp(0, self.w - 1), (z - self.z0).clamp(0, self.h - 1));
        self.top[(k * self.w + i) as usize]
    }

    /// The land over a box of columns, from `f`.
    pub fn from_fn(x: (i32, i32), z: (i32, i32), f: impl Fn(i32, i32) -> f32) -> Self {
        let (w, h) = ((x.1 - x.0).max(1), (z.1 - z.0).max(1));
        Land { x0: x.0, z0: z.0, w, h, top: (0..w * h).map(|i| f(x.0 + i % w, z.0 + i / w)).collect() }
    }
}

/// The beds read at a height through them, an eighth of a block apart.
struct Table {
    lo: f32,
    /// The bed's number, how far it is worn back (0 to 1), how near a seam,
    /// the height of its middle.
    at: Vec<(i32, f32, f32, f32)>,
}

const FINE: f32 = 8.0;

impl Table {
    fn new(shape: &RockShape, lo: f32, hi: f32) -> Self {
        let beds = &shape.beds.beds;
        let seed = shape.beds.seed.unwrap_or(shape.seed);
        // From a whole height, so that every shape reads the same steps.
        let lo = lo.floor();
        // Beds are laid up and down from height 0, so that a shape pulled
        // higher keeps those it had.
        let thick = |k: i32| {
            let b = beds[k.rem_euclid(beds.len() as i32) as usize];
            let r = (hash3(seed ^ 0xBED5, k, 0, 0) >> 40) as f32 / (1u64 << 24) as f32;
            (b.thick.0 + (b.thick.1 - b.thick.0) * r).max(1.0)
        };
        let n = ((hi - lo) * FINE).ceil() as usize + 2;
        if beds.is_empty() {
            return Table { lo, at: (0..n).map(|i| (0, 0.0, 0.0, lo + i as f32 / FINE)).collect() };
        }
        let (mut k, mut base) = (0, 0.0);
        while base > lo {
            k -= 1;
            base -= thick(k);
        }
        let mut t = thick(k);
        let at = (0..n)
            .map(|i| {
                let h = lo + i as f32 / FINE;
                while h >= base + t {
                    base += t;
                    k += 1;
                    t = thick(k);
                }
                let soft = |k: i32| {
                    let r = (hash3(seed ^ 0x50F7, k, 0, 0) >> 40) as f32 / (1u64 << 24) as f32;
                    (1.0 - beds[k.rem_euclid(beds.len() as i32) as usize].hard + (r - 0.5) * 0.3).clamp(0.0, 1.0)
                };
                let (below, above) = (h - base, base + t - h);
                (k, soft(k), (1.0 - below.min(above) / 0.7).max(0.0), base + t / 2.0)
            })
            .collect::<Vec<_>>();
        // Contacts rounded off over `round` blocks.
        let w = ((shape.beds.round.max(0.5) * FINE / 2.0) as usize).max(1);
        let mut sums = vec![0.0f64];
        for a in &at {
            sums.push(sums[sums.len() - 1] + a.1 as f64);
        }
        let at = at
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let (from, to) = (i.saturating_sub(w), (i + w + 1).min(n));
                (a.0, ((sums[to] - sums[from]) / (to - from) as f64) as f32, a.2, a.3)
            })
            .collect();
        Table { lo, at }
    }

    #[inline]
    fn get(&self, h: f32) -> (i32, f32, f32, f32) {
        self.at[(((h - self.lo) * FINE) as usize).min(self.at.len() - 1)]
    }
}

/// What a point of the field is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matter {
    Rock,
    Scree,
    /// A fallen block, of the bed of this number.
    Boulder(i32),
}

#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub d: f32,
    pub matter: Matter,
    /// How upright the surface near it is: 1 a wall, 0 a floor.
    pub wall: f32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Boulder {
    pub at: V3,
    pub half: V3,
    /// Its sine and cosine.
    pub turn: (f32, f32),
    /// Of the way it leans.
    pub tilt: (f32, f32),
    pub bed: i32,
}

impl Boulder {
    /// About how far `p` is from it.
    #[inline]
    pub fn d(&self, p: V3) -> f32 {
        let q = sub(p, self.at);
        let (sin, cos) = self.turn;
        let q = [q[0] * cos + q[2] * sin, q[1], q[2] * cos - q[0] * sin];
        let (sin, cos) = self.tilt;
        let q = [q[0] * cos + q[1] * sin, q[1] * cos - q[0] * sin, q[2]];
        let t = [0, 1, 2].map(|k| (q[k] / self.half[k]).powi(2));
        ((t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt().sqrt() - 1.0) * self.half[1]
    }
}

/// A family of joints: planes `apart` blocks from each other, square to
/// `(cos, sin)`.
#[derive(Debug, Clone, Copy)]
struct Joints {
    dir: [f32; 3],
    seed: u64,
}

impl Joints {
    /// The two planes `t` blocks along is between, `apart` from each other
    /// but for chance: the first one's number, how far each is.
    #[inline]
    fn between(&self, t: f32, apart: f32) -> (i32, f32, f32) {
        let t = t / apart;
        // Planes unevenly apart: each moved from its place.
        let plane = |k: i32| k as f32 + 0.62 * (part_of(hash3(self.seed, k, 0, 0), 20) - 0.5);
        let mut k = t.floor() as i32;
        if t < plane(k) {
            k -= 1;
        } else if t >= plane(k + 1) {
            k += 1;
        }
        (k, (t - plane(k)) * apart, (plane(k + 1) - t) * apart)
    }
}

/// A shape ready to be sampled over its land.
pub struct Field<'a> {
    pub shape: &'a RockShape,
    pub land: Land,
    parts: Vec<Vec<Segment>>,
    hollows: Vec<Vec<Segment>>,
    table: Table,
    /// Where the shape stands in the frame its beds are laid in.
    from: V3,
    /// The seed of its beds.
    laid: u64,
    joints: [Joints; 2],
    /// How far detail moves the surface in and out at most.
    pub(super) inward: f32,
    pub(super) outward: f32,
    /// How far the foot of the rock is from each second column.
    foot: Land,
    /// How far from its bodies the shape changes anything.
    pub(super) beyond: f32,
    /// How far from a chunk its points may be read.
    pub(super) around: f32,
    /// How high the rock goes: what falls comes from under it.
    crest: f32,
    /// The box it is in.
    pub lo: V3,
    pub hi: V3,
    /// Sample every voxel: what the short cuts are checked against.
    #[cfg(test)]
    pub sample_all: bool,
}

/// The parts of a field that matter near a chunk.
pub struct Local {
    parts: Vec<Vec<Segment>>,
    hollows: Vec<Vec<Segment>>,
    boulders: Vec<Boulder>,
}

#[inline]
pub(super) fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0);
    if k <= 0.0 { a.min(b) } else { a.min(b) - h * h / (4.0 * k) }
}

#[inline]
pub(super) fn part_of(h: u64, shift: u32) -> f32 {
    ((h >> shift) & 0xFFFF) as f32 / 65536.0
}

/// Half the diagonal of a chunk.
const REACH: f32 = 13.9;

/// The box the rock of `shape` is in, without its scree.
fn bounds(parts: &[Vec<Segment>], out: f32) -> (V3, V3) {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for r in parts.iter().flatten().flat_map(|s| [s.a, s.b]) {
        for k in 0..3 {
            let e = (r.u[k] * r.half[0]).abs() + (r.v[k] * r.half[1]).abs() + out;
            lo[k] = lo[k].min(r.at[k] - e);
            hi[k] = hi[k].max(r.at[k] + e);
        }
    }
    (lo, hi)
}

/// The columns a shape may touch, `(x, z)` ranges from where it stands: the
/// land [`Field::new`] wants.
pub fn footprint(shape: &RockShape) -> ((i32, i32), (i32, i32)) {
    let parts: Vec<Vec<Segment>> = shape.parts.iter().map(segments).collect();
    let far = shape.pulls.iter().map(|p| dot(p.by, p.by).sqrt()).sum::<f32>() + shape.detail.rough + shape.blend + 2.0;
    let scree = shape.scree.map_or(0.0, |s| s.reach * 1.5 + s.boulders * 2.0);
    let (lo, hi) = bounds(&parts, far + scree);
    if !lo[0].is_finite() {
        return ((0, 1), (0, 1));
    }
    ((lo[0].floor() as i32, hi[0].ceil() as i32 + 1), (lo[2].floor() as i32, hi[2].ceil() as i32 + 1))
}

impl<'a> Field<'a> {
    /// `shape` standing at the block `at`, over `land` (from there).
    pub fn new(shape: &'a RockShape, at: [i32; 3], land: Land) -> Self {
        use rayon::prelude::*;
        let parts: Vec<Vec<Segment>> = shape.parts.iter().map(segments).filter(|p| !p.is_empty()).collect();
        let hollows: Vec<Vec<Segment>> = shape.hollows.iter().map(segments).filter(|p| !p.is_empty()).collect();
        let d = &shape.detail;
        let pulled = shape.pulls.iter().map(|p| dot(p.by, p.by).sqrt()).sum::<f32>();
        let outward = d.rough.max(0.0) + shape.blend.max(0.0) * 0.25;
        let inward = d.ledges.max(0.0) + d.seams.max(0.0) + d.broken.max(0.0) + d.cracks.max(0.0) + d.rough.max(0.0) + d.undercut.max(0.0);
        let (mut lo, mut hi) = bounds(&parts, pulled + outward + 1.0);
        if !lo[0].is_finite() {
            (lo, hi) = ([0.0; 3], [0.0; 3]);
        }
        let (least, most) = land.top.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        lo[1] = lo[1].max(least - 2.0);
        let crest = hi[1].max(0.0);
        let ((x0, x1), (z0, z1)) = footprint(shape);
        if let Some(s) = shape.scree {
            (lo[0], hi[0], lo[2], hi[2]) = (x0 as f32, x1 as f32, z0 as f32, z1 as f32);
            hi[1] = hi[1].max(most + s.height.max(s.boulders * 2.0) + 2.0);
        }
        let dip = shape.beds.dip;
        let tilt = (dip[0].abs() * lo[0].abs().max(hi[0].abs()) + dip[1].abs() * lo[2].abs().max(hi[2].abs())) + shape.beds.waver.abs() + 40.0;
        let from = shape.beds.from.map_or([0.0; 3], |f| [0, 1, 2].map(|k| (at[k] - f[k]) as f32));
        let shift = from[1] - dip[0] * from[0] - dip[1] * from[2];
        let table = Table::new(shape, lo[1] - tilt + shift, hi[1] + tilt + shift);
        // Two families of joints, near square to each other.
        let turn = part_of(hash3(shape.seed ^ 0x10, 1, 2, 3), 0) * std::f32::consts::TAU;
        let joints = [(turn, 0x71), (turn + 1.38, 0x72)].map(|(a, s)| Joints { dir: unit([a.cos(), 0.12 * (a * 3.0).sin(), a.sin()]), seed: shape.seed ^ s });
        let mut field = Field { shape, parts, hollows, table, joints, inward, outward, foot: Land { x0, z0, w: 1, h: 1, top: vec![0.0] }, land, from, laid: shape.beds.seed.unwrap_or(shape.seed), beyond: outward + shape.blend, around: 0.0, crest, lo, hi, #[cfg(test)] sample_all: false };
        if shape.scree.is_some() {
            let (w, h) = ((x1 - x0) / 2 + 2, (z1 - z0) / 2 + 2);
            let all = Local { parts: field.parts.clone(), hollows: Vec::new(), boulders: Vec::new() };
            let top = (0..w * h)
                .into_par_iter()
                .map(|i| {
                    let (x, z) = (x0 + i % w * 2, z0 + i / w * 2);
                    field.body(&all, [x as f32 + 0.5, field.land.at(x, z) + 1.5, z as f32 + 0.5]).d
                })
                .collect();
            field.foot = Land { x0, z0, w, h, top };
        }
        field
    }

    /// All its bodies, for a point anywhere.
    pub(super) fn whole(&self) -> Local {
        Local { parts: self.parts.clone(), hollows: self.hollows.clone(), boulders: Vec::new() }
    }

    /// How far `p` is from the bodies taken out of the shape.
    pub(super) fn out_of(&self, l: &Local, p: V3) -> (f32, f32) {
        l.hollows.iter().flatten().map(|s| s.near(p)).fold((1.0e6, 1.0), |a, n| if n.d < a.0 { (n.d, n.room) } else { a })
    }

    /// The rings the bodies are cut into: where each is, its side, how far it
    /// goes to that side, and whether its path runs near level there.
    pub(super) fn rings(&self) -> impl Iterator<Item = (usize, V3, V3, f32, bool)> + '_ {
        self.parts.iter().flatten().enumerate().map(|(n, s)| {
            let r = &s.a;
            let across = unit([-r.tangent[2], 0.0, r.tangent[0]]);
            (n, r.at, across, (dot(r.u, across) * r.half[0]).hypot(dot(r.v, across) * r.half[1]), r.tangent[1].abs() < 0.6)
        })
    }

    /// How far the foot of the rock is from column `(x, z)`.
    fn foot(&self, x: i32, z: i32) -> f32 {
        let (i, k) = (x - self.foot.x0, z - self.foot.z0);
        let f = |a: i32, b: i32| self.foot.at(self.foot.x0 + i.div_euclid(2) + a, self.foot.z0 + k.div_euclid(2) + b);
        let (s, t) = (i.rem_euclid(2) as f32 / 2.0, k.rem_euclid(2) as f32 / 2.0);
        (f(0, 0) * (1.0 - s) + f(1, 0) * s) * (1.0 - t) + (f(0, 1) * (1.0 - s) + f(1, 1) * s) * t
    }

    /// The bodies alone, joined, before any wear.
    #[inline]
    pub(super) fn body(&self, l: &Local, mut p: V3) -> Near {
        for w in &self.shape.pulls {
            p = along(p, w.by, -soft(sub(p, w.at), w.radius));
        }
        let mut all = FAR;
        for part in &l.parts {
            let near = part.iter().map(|s| s.near(p)).fold(FAR, |a, b| if b.d < a.d { b } else { a });
            let (up, room) = if near.d < all.d { (near.up, near.room) } else { (all.up, all.room) };
            let k = self.shape.blend.max(0.01);
            // The floors of two bodies meet as the bodies do.
            let w = if all.d > 1.0e5 { 1.0 } else { (0.5 + (all.d - near.d) / (2.0 * k)).clamp(0.0, 1.0) };
            let (low, high) = (all.low + (near.low - all.low) * w, all.high + (near.high - all.high) * w);
            all = Near { d: if all.d > 1.0e5 { near.d } else { smin(all.d, near.d, self.shape.blend) }, up, room, low, high };
        }
        all
    }

    /// The height of `p` through the beds.
    #[inline]
    pub fn through(&self, p: V3) -> f32 {
        let b = &self.shape.beds;
        let p = along(p, self.from, 1.0);
        p[1] - b.dip[0] * p[0] - b.dip[1] * p[2] + if b.waver > 0.0 { b.waver * gradient(self.laid ^ 0xA7, p[0] / 37.0, p[1] / 61.0, p[2] / 37.0) } else { 0.0 }
    }

    /// The number of the bed at `p`.
    #[inline]
    pub fn bed(&self, p: V3) -> i32 {
        self.table.get(self.through(p)).0
    }

    /// Whether the rock holds a streak at `p`.
    pub fn streaked(&self, p: V3) -> bool {
        gradient(self.shape.seed ^ 0x57EA, p[0] / 4.5, p[1] / 46.0, p[2] / 4.5) > 0.40
    }

    /// The parts near the chunk of 16³ whose middle is `c`; `None` where
    /// there is nothing at all.
    pub fn local(&self, c: V3) -> Option<Local> {
        let pulled = self.shape.pulls.iter().map(|p| dot(p.by, p.by).sqrt()).sum::<f32>();
        let keep = |parts: &[Vec<Segment>], more: f32| -> Vec<Vec<Segment>> {
            parts
                .iter()
                .map(|part| {
                    let ds: Vec<f32> = part.iter().map(|s| s.near(c).d).collect();
                    let least = ds.iter().copied().fold(f32::INFINITY, f32::min);
                    let most = (least + 2.0 * (REACH + self.around + pulled) + 4.0).min(REACH + self.around + pulled + more + 2.0);
                    part.iter().zip(&ds).filter(|(_, d)| **d <= most).map(|(s, _)| *s).collect::<Vec<_>>()
                })
                .filter(|p: &Vec<Segment>| !p.is_empty())
                .collect()
        };
        let parts = keep(&self.parts, self.beyond);
        let mut boulders = Vec::new();
        let mut low = false;
        if let Some(s) = self.shape.scree {
            let (x, z) = (c[0].floor() as i32, c[2].floor() as i32);
            let near = (-1..=1).flat_map(|k| (-1..=1).map(move |i| (x + i * 8, z + k * 8))).map(|(x, z)| self.land.at(x, z)).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            low = c[1] + 8.0 >= near.0 - 6.0 && c[1] - 8.0 <= near.1 + 6.0 + s.height.max(s.boulders * 2.0);
            if low && s.boulders > 0.0 {
                self.boulders(&s, x, z, &mut boulders);
            }
        }
        (!parts.is_empty() || low).then(|| Local { parts, hollows: keep(&self.hollows, 2.0 + self.around), boulders })
    }

    /// The fallen blocks that may reach the chunk round `(x, z)`: at most
    /// one a square, fewer and smaller away from the foot.
    fn boulders(&self, s: &super::Scree, x: i32, z: i32, out: &mut Vec<Boulder>) {
        let cell = (s.boulders * 2.6).ceil().max(3.0) as i32;
        let far = 9 + s.boulders.ceil() as i32 * 2;
        for k in (z - far).div_euclid(cell)..=(z + far).div_euclid(cell) {
            for i in (x - far).div_euclid(cell)..=(x + far).div_euclid(cell) {
                let h = hash3(self.shape.seed ^ 0xB01D, i, 0, k);
                let (bx, bz) = ((i as f32 + 0.15 + 0.7 * part_of(h, 0)) * cell as f32, (k as f32 + 0.15 + 0.7 * part_of(h, 16)) * cell as f32);
                let (cx, cz) = (bx.floor() as i32, bz.floor() as i32);
                let from = self.foot(cx, cz);
                let share = 1.0 - from / (s.reach * 1.5).max(1.0);
                if from < 0.5 || share <= 0.0 || part_of(h, 32) > s.fallen * share {
                    continue;
                }
                let r = part_of(h, 48);
                // Many small ones, few large.
                let r = (s.boulders * (0.3 + 0.7 * r * r * (0.4 + 0.6 * share))).max(0.8);
                let g = hash3(self.shape.seed ^ 0xB01E, i, 1, k);
                let half = [r * (0.8 + 0.5 * part_of(g, 0)), r * (0.55 + 0.35 * part_of(g, 16)), r * (0.7 + 0.4 * part_of(g, 32))];
                let a = part_of(g, 48) * std::f32::consts::TAU;
                let y = self.land.at(cx, cz) + self.bank(s, cx, cz) + half[1] * 0.35;
                let bed = self.table.get(part_of(h, 24) * self.crest + self.from[1] - self.shape.beds.dip[0] * self.from[0] - self.shape.beds.dip[1] * self.from[2]).0;
                out.push(Boulder { at: [bx, y, bz], half, turn: a.sin_cos(), tilt: (0.8 * (part_of(g, 24) - 0.5)).sin_cos(), bed });
            }
        }
    }

    /// How high the scree stands over the land of column `(x, z)`.
    fn bank(&self, s: &super::Scree, x: i32, z: i32) -> f32 {
        let from = self.foot(x, z);
        let t = 1.0 - from.max(0.0) / s.reach.max(1.0);
        if t <= 0.0 {
            return 0.0;
        }
        // In fans, not a skirt.
        let fans = (0.62 + 0.95 * fbm(self.shape.seed ^ 0xFA45, x as f32 / 17.0, 0.5, z as f32 / 17.0, 2)).clamp(0.0, 1.0);
        let lumps = 1.0 + 0.5 * gradient(self.shape.seed ^ 0xFA46, x as f32 / 3.7, 0.5, z as f32 / 3.7);
        let bank = s.height * t * t * (0.4 + 0.6 * t) * fans * lumps;
        // Stones tumbled over each other: no even steps down it.
        let stones = 1.3 * gradient(self.shape.seed ^ 0xFA47, x as f32 / 2.6, 0.5, z as f32 / 2.6) + 0.7 * gradient(self.shape.seed ^ 0xFA48, x as f32 / 1.6, 0.5, z as f32 / 1.6);
        (bank + bank.min(1.6) * stones).max(0.0)
    }

    /// Whether the chunk of middle `c` is all air (`false`) or all deep in
    /// the rock (`true`); `None` where it must be sampled.
    pub fn plain(&self, l: &Local, c: V3) -> Option<bool> {
        #[cfg(test)]
        if self.sample_all {
            return None;
        }
        if !l.hollows.is_empty() || !l.boulders.is_empty() || self.shape.scree.is_some() && c[1] < self.land.at(c[0] as i32, c[2] as i32) + 40.0 {
            return None;
        }
        let steep = 1.0 + self.shape.pulls.iter().map(|p| 1.6 * dot(p.by, p.by).sqrt() / p.radius.max(1.0)).sum::<f32>();
        // 27 points 8 blocks apart: none of the chunk is 7 from one.
        let (mut least, mut most) = (f32::INFINITY, f32::NEG_INFINITY);
        for j in -1..=1 {
            for k in -1..=1 {
                for i in -1..=1 {
                    let d = self.body(l, [c[0] + i as f32 * 8.0, c[1] + j as f32 * 8.0, c[2] + k as f32 * 8.0]).d;
                    (least, most) = (least.min(d), most.max(d));
                }
            }
        }
        let room = 7.0 * steep;
        if least > self.outward + room + 1.0 {
            Some(false)
        } else if most < -(self.inward + room + 1.0) {
            Some(true)
        } else {
            None
        }
    }

    /// The field at `p`, over land at `land` with `bank` of scree on it.
    pub fn at(&self, l: &Local, p: V3, land: f32, bank: f32) -> Point {
        let s = self.shape;
        let d = &s.detail;
        let body = self.body(l, p);
        let wall = (1.0 - body.up * body.up).max(0.0).sqrt();
        let mut at = Point { d: body.d, matter: Matter::Rock, wall };
        if body.d < self.outward + 1.0 && body.d > -(self.inward + 2.0) {
            let worn = self.wear(p, wall, p[1] - land);
            // A thin neck keeps its core: wear eats half of it at most.
            let most = body.room * 0.5;
            at.d += if worn > 0.0 { most * (1.0 - (-worn / most).exp()) } else { worn };
        }
        for h in &l.hollows {
            let out = h.iter().map(|s| s.near(p).d).fold(f32::INFINITY, f32::min);
            if out < d.rough + 2.0 {
                at.d = at.d.max(-(out + d.rough * fbm(s.seed ^ 0xCA, p[0] / 9.0, p[1] / 7.0, p[2] / 9.0, 2)));
            }
        }
        // The rock goes into the land with a small fillet.
        let over = p[1] - land;
        if at.d < 4.0 && at.d > 0.0 && over < 4.0 {
            let joined = smin(at.d, over, 3.0);
            if joined < 0.0 && over > 0.0 {
                at = Point { d: joined, matter: if s.scree.is_some() { Matter::Scree } else { Matter::Rock }, wall };
            }
        }
        if bank > 0.0 {
            let b = (over - bank) * 0.8;
            if b < at.d {
                at = Point { d: b, matter: Matter::Scree, wall: 0.0 };
            }
        }
        for b in &l.boulders {
            let out = b.d(p);
            if out < at.d {
                at = Point { d: out, matter: Matter::Boulder(b.bed), wall: 0.0 };
            }
        }
        at
    }

    #[inline]
    fn bend(&self, p: V3) -> f32 {
        0.22 * self.shape.detail.joints * gradient(self.shape.seed ^ 0xBE, p[0] / 31.0, p[1] / 43.0, p[2] / 31.0)
    }

    /// The block between joints and seams `p` is in: its middle, and a number
    /// of its own.
    pub(super) fn block(&self, p: V3) -> (V3, u64) {
        let (h, bend) = (self.through(p), self.bend(p));
        let (bed, _, _, middle) = self.table.get(h);
        let mut at = [p[0], p[1] + middle - h, p[2]];
        let mut cell = [0; 2];
        for (n, j) in self.joints.iter().enumerate() {
            let (k, a, b) = j.between(dot(p, j.dir) + bend, self.shape.detail.joints.max(2.0));
            cell[n] = k;
            at = along(at, [j.dir[0], 0.0, j.dir[2]], (b - a) / 2.0);
        }
        (at, hash3(self.shape.seed ^ 0xB10D, cell[0], bed, cell[1]))
    }

    /// Lays the two families of joints along `turn` (radians) and across it.
    pub(super) fn lay_joints(&mut self, turn: f32) {
        for (j, a) in self.joints.iter_mut().zip([turn, turn + 1.63]) {
            j.dir = unit([a.cos(), 0.06 * (a * 3.0).sin(), a.sin()]);
        }
    }

    /// How far the surface near `p` is worn back (or stands out, below 0).
    pub(super) fn wear(&self, p: V3, wall: f32, over: f32) -> f32 {
        let s = self.shape;
        let d = &s.detail;
        let h = self.through(p);
        let (bed, back, seam, _) = self.table.get(h);
        let mut worn = (d.ledges * back + d.seams * seam) * wall;
        // Joints: which block between them the point is in, how near one.
        if d.joints > 1.0 {
            let bend = self.bend(p);
            // Joints stop at a bed as often as they go on through it.
            let course = bed.div_euclid(2);
            let mut cell = [0i32; 2];
            for (n, j) in self.joints.iter().enumerate() {
                let (k, a, b) = j.between(dot(p, j.dir) + bend, d.joints);
                cell[n] = k;
                let (near, which) = if a < b { (a, k) } else { (b, k + 1) };
                // A few are open cracks, wide at the surface.
                let open = part_of(hash3(j.seed ^ 0xC, which, course.div_euclid(3), 0), 8);
                if open > 0.45 && near < 1.6 {
                    worn += d.cracks * (open - 0.45) / 0.55 * (1.0 - near / 1.6);
                }
            }
            let r = part_of(hash3(s.seed ^ 0xB10C, cell[0], course, cell[1]), 12);
            worn += d.broken * r * r * (0.35 + 0.65 * wall);
        }
        if d.rough > 0.0 {
            let z = d.rough_size.max(2.0);
            worn += d.rough * fbm(s.seed ^ 0x4095, p[0] / z, p[1] / (z * 0.8), p[2] / z, 2);
        }
        // The foot: most worn a little over the ground.
        if d.undercut > 0.0 && over < d.undercut_height {
            let t = (over / d.undercut_height).clamp(0.0, 1.0);
            let bell = (1.0 - (t - 0.25).abs() / 0.75).clamp(0.0, 1.0);
            let here = 0.65 + 0.7 * gradient(s.seed ^ 0xF007, p[0] / 21.0, 0.5, p[2] / 21.0);
            worn += d.undercut * bell * bell * (3.0 - 2.0 * bell) * here.clamp(0.1, 1.0) * wall;
        }
        worn
    }

    /// The land and the scree over it at column `(x, z)`.
    pub fn column(&self, x: i32, z: i32) -> (f32, f32) {
        (self.land.at(x, z), self.shape.scree.map_or(0.0, |s| self.bank(&s, x, z)))
    }
}
