//! What a rock is cut out by, before the weather: bodies bounded by planes
//! ([`Hull`]), and rock split into blocks by its beds and its joints
//! ([`Fracture`]), of which some have stayed and the others have gone.

use super::weather::{Lattice, Mass};
use crate::caves::noise::hash3;
use super::{V3, dot};
use std::collections::HashSet;

/// Numbers drawn one after the other from a seed.
pub(super) struct Draw(std::cell::Cell<u64>);

impl Draw {
    pub fn new(seed: u64, what: u64) -> Self {
        Draw(std::cell::Cell::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ what.wrapping_mul(0xD6E8_FEB8_6659_FD93)))
    }

    /// 0 to 1.
    pub fn f(&self) -> f32 {
        let mut z = self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0.set(z);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / 16777216.0
    }

    pub fn between(&self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }

    /// −`a` to `a`.
    pub fn off(&self, a: f32) -> f32 {
        self.between(-a, a)
    }
}

/// Where a body stands and how it is turned: its own axes, in the world.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pose {
    pub at: V3,
    pub axes: [V3; 3],
}

impl Pose {
    /// At `at`, turned `yaw` round the upright, then leaning by `lean`
    /// toward `way` (all in radians).
    pub fn new(at: V3, yaw: f32, lean: f32, way: f32) -> Self {
        let (s, c) = yaw.sin_cos();
        let (wx, wz) = (way.cos(), way.sin());
        // Round the level axis square to the way it leans.
        let k = [wz, 0.0, -wx];
        let turn = |v: V3| {
            let (s, c) = lean.sin_cos();
            let (x, d) = (super::cross(k, v), dot(k, v));
            [0, 1, 2].map(|i| v[i] * c + x[i] * s + k[i] * d * (1.0 - c))
        };
        Pose { at, axes: [turn([c, 0.0, s]), turn([0.0, 1.0, 0.0]), turn([-s, 0.0, c])] }
    }

    /// A point of the world, along the body's own axes.
    #[inline]
    pub fn own(&self, p: V3) -> V3 {
        let d = super::sub(p, self.at);
        self.axes.map(|a| dot(a, d))
    }

    /// The other way.
    pub fn world(&self, q: V3) -> V3 {
        [0, 1, 2].map(|k| self.at[k] + q[0] * self.axes[0][k] + q[1] * self.axes[1][k] + q[2] * self.axes[2][k])
    }
}

/// Parallel planes that cut a rock: where each cuts, from the lowest.
#[derive(Debug, Clone)]
pub(super) struct Cuts {
    /// Square to the planes.
    pub normal: V3,
    pub at: Vec<f32>,
    /// How soft what lies under each cut is (one more than the cuts).
    pub soft: Vec<f32>,
    /// How much each cut opens to the weather, 0 to 1.
    pub open: Vec<f32>,
}

impl Cuts {
    /// Cuts from `lo` to `hi`, `step` apart, more or less by `uneven` of it.
    pub fn new(d: &Draw, normal: V3, lo: f32, hi: f32, step: f32, uneven: f32) -> Self {
        let mut at = vec![lo + d.f() * step];
        while *at.last().unwrap() < hi {
            let next = at.last().unwrap() + step * (1.0 + d.off(uneven));
            at.push(next);
        }
        let open = at.iter().map(|_| 0.35 + 0.65 * d.f()).collect();
        Cuts { normal, soft: vec![0.0; at.len() + 1], open, at }
    }

    /// The gap `s` is in, how far the nearest cut is and how open.
    #[inline]
    fn find(&self, s: f32) -> (usize, f32, f32) {
        let i = self.at.partition_point(|&c| c <= s);
        let under = if i > 0 { (s - self.at[i - 1], self.open[i - 1]) } else { (1e6, 0.0) };
        let over = if i < self.at.len() { (self.at[i] - s, self.open[i]) } else { (1e6, 0.0) };
        let near = if under.0 < over.0 { under } else { over };
        (i, near.0, near.1)
    }

    /// The middle of gap `i`.
    fn mid(&self, i: usize) -> f32 {
        let n = self.at.len();
        if i == 0 { self.at[0] - 1.0 } else if i >= n { self.at[n - 1] + 1.0 } else { (self.at[i - 1] + self.at[i]) * 0.5 }
    }
}

/// Rock in the blocks three families of planes cut it into: its beds first,
/// then two of joints. Those kept make its body.
pub(super) struct Fracture {
    pub cuts: [Cuts; 3],
    kept: HashSet<[u8; 3]>,
    /// How far the planes waver.
    pub waver: f32,
    /// The height its joints would meet at, were they to go on: columns that
    /// get thinner on the way up. Far for joints that stay even.
    pub meet: f32,
    phase: V3,
}

impl Fracture {
    /// Keeps the blocks whose middle, in the rock's own axes, `keep` says.
    pub fn new(cuts: [Cuts; 3], waver: f32, d: &Draw, mut keep: impl FnMut(V3, [u8; 3]) -> bool) -> Self {
        // Where three planes meet: the inverse of the three normals.
        let [a, b, c] = [0, 1, 2].map(|k| cuts[k].normal);
        let (bc, ca, ab) = (super::cross(b, c), super::cross(c, a), super::cross(a, b));
        let det = dot(a, bc);
        let mut kept = HashSet::new();
        for i in 0..=cuts[0].at.len() {
            for j in 0..=cuts[1].at.len() {
                for k in 0..=cuts[2].at.len() {
                    let s = [cuts[0].mid(i), cuts[1].mid(j), cuts[2].mid(k)];
                    let p = [0, 1, 2].map(|n| (bc[n] * s[0] + ca[n] * s[1] + ab[n] * s[2]) / det);
                    let id = [i as u8, j as u8, k as u8];
                    if keep(p, id) {
                        kept.insert(id);
                    }
                }
            }
        }
        Fracture { cuts, kept, waver, meet: 1e9, phase: [d.f() * 9.0, d.f() * 9.0, d.f() * 9.0] }
    }

    fn read(&self, q: V3) -> Option<Cell> {
        let [a, b, c] = self.phase;
        let w = self.waver;
        let thin = 1.0 / (1.0 - q[1].max(0.0) / self.meet).max(0.05);
        let q = [q[0] * thin, q[1], q[2] * thin];
        let q = [q[0] + w * (q[1] * 0.41 + q[2] * 0.23 + a).sin(), q[1] + w * (q[0] * 0.29 + b).sin() * (q[2] * 0.33 + c).cos(), q[2] + w * (q[1] * 0.37 + q[0] * 0.21 + c).sin()];
        let mut id = [0u8; 3];
        let (mut deep, mut joint) = (1e6f32, 0.0f32);
        let mut near = [0.0; 3];
        for k in 0..3 {
            let (i, d, open) = self.cuts[k].find(dot(q, self.cuts[k].normal));
            (id[k], near[k]) = (i as u8, d);
            joint = joint.max(open * (1.0 - d / 0.8));
        }
        if !self.kept.contains(&id) {
            return None;
        }
        // Its open faces only: two blocks that stayed together are one.
        for k in 0..3 {
            let cut = &self.cuts[k];
            let s = dot(q, cut.normal);
            let i = id[k] as usize;
            for (side, d) in [(i.wrapping_sub(1), if i > 0 { s - cut.at[i - 1] } else { 1e6 }), (i + 1, if i < cut.at.len() { cut.at[i] - s } else { 1e6 })] {
                if d < 2.0 {
                    let mut next = id;
                    next[k] = side as u8;
                    if !self.kept.contains(&next) {
                        deep = deep.min(d);
                    }
                }
            }
        }
        Some(Cell { deep, soft: self.cuts[0].soft[id[0] as usize], joint, bed: id[0] })
    }
}

struct Cell {
    /// How far under its surface, in blocks (exact near it only).
    deep: f32,
    soft: f32,
    joint: f32,
    bed: u8,
}

/// A body bounded by planes: each a direction out of it and how far it goes
/// that way.
#[derive(Debug, Clone, Default)]
pub(super) struct Hull {
    pub faces: Vec<(V3, f32)>,
    /// Beds across it, along its own upright.
    pub beds: Option<Cuts>,
    /// Joints through it that have not parted yet: a plane, how open.
    pub cracks: Vec<(V3, f32, f32)>,
    /// Pieces that broke off it: what is beyond both planes of one.
    pub bites: Vec<[(V3, f32); 2]>,
    /// Over how many blocks its edges are rounded, and how far its faces
    /// bulge and hollow; 0 for none.
    pub round: f32,
    pub wave: f32,
    /// Its slopes broke along joints: how wide the body is, and a seed.
    pub plates: Option<(f32, u64)>,
}

impl Hull {
    /// A block of these half-widths, its faces a little off square.
    pub fn block(d: &Draw, half: V3, askew: f32) -> Self {
        let mut faces = Vec::new();
        for k in 0..3 {
            for side in [-1.0, 1.0] {
                let mut n = [d.off(askew), d.off(askew), d.off(askew)];
                n[k] = side;
                faces.push((super::unit(n), half[k]));
            }
        }
        Hull { faces, ..Hull::default() }
    }

    /// Knocks off `n` of the corners of a block of these half-widths, at
    /// most `share` of the way in.
    pub fn chip(&mut self, d: &Draw, half: V3, n: usize, share: f32) {
        for _ in 0..n {
            // A corner, or an edge.
            let mut way = [0, 1, 2].map(|_| if d.f() < 0.5 { -1.0 } else { 1.0 } * d.between(0.55, 1.0));
            if d.f() < 0.45 {
                way[(d.f() * 2.99) as usize] *= 0.15;
            }
            let n = super::unit([0, 1, 2].map(|k| way[k] / half[k]));
            let corner: f32 = (0..3).map(|k| n[k].abs() * half[k]).sum();
            self.faces.push((n, corner * (1.0 - d.between(0.35, 1.0) * share)));
        }
    }

    /// Its steep faces as they break: along small joints, so each piece is
    /// flat and square to the blocks, and steps from the next one. (A plane a
    /// few degrees off the blocks is otherwise a lattice of notches.)
    fn steep(&self, pose: &Pose, piece: f32, seed: u64) -> Vec<Option<Broken>> {
        let (high, wide) = ((piece * 0.8).round().max(2.0), (piece * 1.1).round().max(2.0));
        self.faces.iter().enumerate().map(|(k, &(n, _))| {
            let o = pose.world(n);
            let n = [0, 1, 2].map(|k| o[k] - pose.at[k]);
            (n[1].abs() < 0.58 && piece > 0.0).then(|| Broken { n, high, wide, along: if n[0].abs() > n[2].abs() { 2 } else { 0 }, seed: seed ^ (k as u64 + 1) << 20 })
        }).collect()
    }

    /// How much came off face `k` there, if it is a slope: it broke in pieces
    /// some blocks wide, each its own depth. (A plane aslant is otherwise a
    /// flight of even stairs.)
    #[inline]
    fn gone(&self, k: usize, n: V3, q: V3) -> f32 {
        let Some((wide, seed)) = self.plates.filter(|_| (0.3..0.97).contains(&n[1])) else { return 0.0 };
        let part = |a: i32, b: i32| (hash3(seed ^ 0x706c, a, b, k as i32) >> 40) as f32 / 16777216.0;
        let level = n[0].hypot(n[2]);
        let (x, z) = (n[0] / level, n[2] / level);
        let (across, down) = (q[2] * x - q[0] * z, q[0] * x + q[2] * z);
        let row = (down / (wide * 0.30).max(2.6) + 0.37 * k as f32 + 0.22 * (across * 0.9 + k as f32).sin()).floor() as i32;
        let col = (across / (wide * 0.26).max(2.4) + part(row, -99)).floor() as i32;
        (wide * 0.11).clamp(0.5, 2.0) * part(row, col)
    }

    /// At `q` in its own axes, `p` in the world's from where it stands.
    #[inline]
    fn read(&self, q: V3, p: V3, at: V3, steep: &[Option<Broken>], rough: f32) -> Option<Cell> {
        let mut deep = 1e6f32;
        if self.round > 0.0 {
            // The faces run into each other: all of them near count.
            let mut sum = 0.0;
            for (k, &(n, r)) in self.faces.iter().enumerate() {
                let d = r - dot(q, n) - self.gone(k, n, q);
                if d <= 0.0 {
                    return None;
                }
                sum += (-d / self.round).exp();
            }
            deep = -self.round * sum.max(1e-30).ln();
        }
        for (&(n, r), b) in self.faces.iter().zip(steep).filter(|_| self.round <= 0.0) {
            deep = deep.min(match b {
                Some(b) => r - b.out(p, at, rough),
                None => r - dot(q, n),
            });
            if deep <= 0.0 {
                return None;
            }
        }
        for [a, b] in &self.bites {
            deep = deep.min((a.1 - dot(q, a.0)).max(b.1 - dot(q, b.0)));
            if deep <= 0.0 {
                return None;
            }
        }
        let (soft, mut joint, bed) = match &self.beds {
            Some(b) => {
                let (i, d, open) = b.find(dot(q, b.normal));
                (b.soft[i], open * (1.0 - d / 0.8), i as u8)
            }
            None => (0.0, 0.0, 0),
        };
        for &(n, r, open) in &self.cracks {
            joint = joint.max(open * (1.0 - (dot(q, n) - r).abs() / 0.8));
        }
        Some(Cell { deep, soft, joint, bed })
    }
}

/// A steep face in the pieces it broke into.
struct Broken {
    /// Out of it, in the world's axes.
    n: V3,
    high: f32,
    wide: f32,
    /// The level axis it runs along.
    along: usize,
    seed: u64,
}

impl Broken {
    /// How far out `p` is, by the middle of its piece, and how deep that
    /// piece broke.
    #[inline]
    fn out(&self, p: V3, at: V3, rough: f32) -> f32 {
        let part = |h: u64| (h >> 40) as f32 / 16777216.0;
        let off = part(hash3(self.seed, 3, 5, 7));
        let row = ((p[1] + at[1]) / self.high + off).floor();
        // (Each course shifted from the one under it, by whole blocks.)
        let shift = (part(hash3(self.seed, row as i32, 1, 1)) * self.wide).floor();
        let col = ((p[self.along] + at[self.along] + shift) / self.wide).floor();
        let mut m = p;
        m[1] = (row + 0.5 - off) * self.high - at[1];
        m[self.along] = (col + 0.5) * self.wide - shift - at[self.along];
        let t = part(hash3(self.seed, row as i32, col as i32, 9));
        dot(m, self.n) + rough * t * t.sqrt()
    }
}

pub(super) enum Shape {
    Hull(Hull),
    Split(Fracture),
}

/// A body of rock, where it stands, and how far it goes from there.
pub(super) struct Part {
    pub pose: Pose,
    pub shape: Shape,
    pub reach: f32,
    /// How deep its faces broke, in blocks: along small joints of its own,
    /// so by flat pieces, each its own depth.
    pub rough: f32,
}

impl Part {
    /// Lays it in `m`, with what is there already.
    pub fn lay(&self, m: &mut Mass, seed: u64) {
        let cell = |k: usize, v: f32| ((v - m.from[k] as f32) * super::weather::FINE as f32).clamp(0.0, m.n[k] as f32) as usize;
        let lo = [0, 1, 2].map(|k| cell(k, (self.pose.at[k] - self.reach).floor()));
        let hi = [0, 1, 2].map(|k| cell(k, (self.pose.at[k] + self.reach).ceil()));
        let piece = (self.reach * 0.36).clamp(2.2, 6.0);
        let broken = |q: V3| {
            let y = (q[1] / (piece * 0.85)).floor();
            // (Each course shifted from the one under it.)
            let shift = (hash3(seed ^ 0x6272, y as i32, 0, 0) >> 48) as f32 / 65536.0;
            let h = hash3(seed ^ 0x5377, (q[0] / (piece * 1.3) + shift).floor() as i32, y as i32, (q[2] / (piece * 1.1) + shift * 0.6).floor() as i32);
            let t = (h >> 40) as f32 / 16777216.0;
            t * t.sqrt()
        };
        let steep = match &self.shape {
            Shape::Hull(h) => h.steep(&self.pose, if self.rough > 0.0 { piece } else { 0.0 }, seed),
            Shape::Split(_) => Vec::new(),
        };
        let (wave, long) = match &self.shape {
            Shape::Hull(h) if h.wave > 0.0 => (h.wave, self.reach * 0.42),
            _ => (0.0, 1.0),
        };
        let swell = Lattice::new(seed ^ 0x7377, long);
        let at = self.pose.at;
        for y in lo[1]..hi[1] {
            for z in lo[2]..hi[2] {
                for x in lo[0]..hi[0] {
                    let p = m.middle(x, y, z);
                    let q = self.pose.own(p);
                    if dot(q, q) > self.reach * self.reach {
                        continue;
                    }
                    let got = match &self.shape {
                        Shape::Hull(h) => h.read(q, [p[0] - at[0], p[1] - at[1], p[2] - at[2]], at, &steep, self.rough),
                        Shape::Split(f) => f.read(q),
                    };
                    let Some(c) = got else { continue };
                    let deep = if self.rough > 0.0 && c.deep < 2.0 && steep.is_empty() { c.deep - self.rough * broken(q) } else { c.deep };
                    let deep = if wave > 0.0 && deep < 3.0 { deep + wave * swell.get(p) } else { deep };
                    let full = (0.5 + deep * 2.0).clamp(0.0, 1.0);
                    let i = m.at(x, y, z);
                    if full > m.rock[i] {
                        (m.rock[i], m.soft[i], m.joint[i], m.bed[i]) = (full, c.soft, c.joint.max(0.0), c.bed);
                    }
                }
            }
        }
    }
}
