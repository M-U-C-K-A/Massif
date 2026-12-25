//! Landforms worn by water from the start: the drainage network comes
//! first and the heights follow from it, as in real mountains, so that
//! ridges branch, valleys join on their way down and no water is left in a
//! hollow. The shapes made with it ([`super::worn`]) need no Erosion node.
//!
//! The model is the steady state of stream-power erosion (Howard 1994;
//! solved from the outlets up as in Braun and Willett 2013, and by the
//! slopes themselves rather than by time, as in Tzathas and others 2024): a
//! channel draining an area `A` where the rock rises at `U` stands at the
//! slope `U·A^-θ`, and no slope is steeper than its rock holds. Each round
//! finds every sample's steepest way down, the area each drains, then the
//! heights from the outlets up; the divides move until both sides of each
//! are as steep. It runs from a coarse grid to a fine one, so that the
//! great valleys are the same however fine the result.
//!
//! The samples stand off their grid's nodes, each by its own amount: their
//! ways down take every direction rather than eight, and no slope lines up
//! with the grid.
//!
//! Lengths and heights are shares of the side of the square worked on.

use crate::util::mix32;
use rayon::prelude::*;

/// No way down: an outlet.
const NONE: u32 = u32::MAX;
/// The coarsest grid.
const COARSEST: usize = 64;
const NB: [(i32, i32); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);

/// The land at a place, before water shapes it.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    /// An outlet, its height given: water leaves here.
    pub outlet: Option<f32>,
    /// How fast the rock rises: the channels' steepness.
    pub uplift: f32,
    /// The steepest slope the rock holds (a tangent).
    pub holds: f32,
    /// The surface water cuts into, never above it, and the depth it may
    /// cut to.
    pub cap: f32,
    pub least: f32,
    /// How much rain falls here, 1 on the whole.
    pub rain: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Law {
    /// How fast a channel's slope falls with the area it drains: 0.35 to
    /// 0.6 in real rivers.
    pub concavity: f32,
    /// The area, as a share of the whole, from which water gathers.
    pub gathers: f32,
    pub seed: u32,
}

/// The land made: heights and the area draining through each sample (a
/// share of the whole), on a grid of `n` × `n` samples, sample `(i, j)` at
/// `((i + ½) / n, (j + ½) / n)`.
#[derive(Clone, Debug)]
pub struct Land {
    pub n: usize,
    pub h: Vec<f32>,
    pub area: Vec<f32>,
}

#[inline]
fn rnd(x: usize, z: usize, seed: u32) -> f32 {
    mix32(seed ^ mix32((x as u32).wrapping_mul(0x9e37_79b9) ^ (z as u32).wrapping_mul(0x85eb_ca6b))) as f32 / u32::MAX as f32
}

/// How far sample `(x, z)` of a grid `n` a side stands off its node, in
/// cells.
#[inline]
fn off(x: usize, z: usize, n: usize, seed: u32) -> [f32; 2] {
    let s = seed ^ (n as u32).wrapping_mul(0x6d2b_79f5);
    [(rnd(x, z, s ^ 0x31) - 0.5) * 0.7, (rnd(x, z, s ^ 0x57) - 0.5) * 0.7]
}

/// Rounds at a grid `n` samples a side: many on the coarse ones, where the
/// great valleys settle, few on the fine ones.
fn rounds(n: usize) -> usize {
    match n {
        0..=64 => 90,
        65..=128 => 60,
        129..=256 => 40,
        257..=512 => 22,
        513..=1024 => 12,
        _ => 6,
    }
}

/// The grids worked on for one of `n` samples a side: from
/// [`COARSEST`], doubling, to the first at least as fine.
pub fn side_for(n: usize) -> usize {
    let mut m = COARSEST;
    while m < n {
        m *= 2;
    }
    m
}

/// Makes the land `site` describes on a grid of `side_for(n)` samples a
/// side; `None` when cancelled.
pub fn grow(n: usize, site: &(dyn Fn(f64, f64) -> Site + Sync), law: &Law, cancel: Cancel) -> Option<Land> {
    grow_from(COARSEST, n, site, law, cancel)
}

/// [`grow`] from a grid of `m` samples a side on: `side_for(n)` cuts new
/// channels into a land already made, its great valleys left as they are.
pub fn grow_from(mut m: usize, n: usize, site: &(dyn Fn(f64, f64) -> Site + Sync), law: &Law, cancel: Cancel) -> Option<Land> {
    let last = side_for(n);
    let mut h: Vec<f32> = Vec::new();
    loop {
        let offs: Vec<[f32; 2]> = (0..m * m).into_par_iter().map(|k| off(k % m, k / m, m, law.seed)).collect();
        let sites: Vec<Site> = offs.par_iter().enumerate().map(|(k, o)| site(((k % m) as f64 + 0.5 + o[0] as f64) / m as f64, ((k / m) as f64 + 0.5 + o[1] as f64) / m as f64)).collect();
        h = if h.is_empty() {
            // Nearly flat, rough: the water finds its first ways.
            sites.par_iter().enumerate().map(|(k, s)| s.outlet.unwrap_or_else(|| if s.cap.is_finite() { s.cap } else { 0.02 * rnd(k % m, k / m, law.seed ^ 0x99) })).collect()
        } else {
            let half = m / 2;
            sites.par_iter().enumerate().map(|(k, s)| s.outlet.unwrap_or_else(|| bilinear(&h, half, ((k % m) as f32 + 0.5 + offs[k][0]) * 0.5 - 0.5, ((k / m) as f32 + 0.5 + offs[k][1]) * 0.5 - 0.5).min(s.cap))).collect()
        };
        drain(&mut h, m, &sites);
        let mut area = Vec::new();
        for _ in 0..rounds(m) {
            if cancel() {
                return None;
            }
            let down = ways(&h, m, &sites, &offs);
            let (order, a) = gather(&down, m, &sites);
            raise(&mut h, m, &sites, &offs, &down, &order, &a, law);
            area = a;
        }
        if m == last {
            let mut h = settle(&h, m, &offs);
            // The crests' last teeth, a sample wide, are the grid's own.
            creep(&mut h, m, 1 + m / 512, &|_| 0.5);
            return Some(Land { n: m, h, area });
        }
        m *= 2;
    }
}

#[inline]
pub fn bilinear(h: &[f32], n: usize, u: f32, v: f32) -> f32 {
    let (u, v) = (u.clamp(0.0, (n - 1) as f32), v.clamp(0.0, (n - 1) as f32));
    let (x, z) = ((u as usize).min(n - 2), (v as usize).min(n - 2));
    let (tx, tz) = (u - x as f32, v - z as f32);
    let k = z * n + x;
    let a = h[k] + (h[k + 1] - h[k]) * tx;
    let b = h[k + n] + (h[k + n + 1] - h[k + n]) * tx;
    a + (b - a) * tz
}

/// Catmull-Rom between the samples, the edge ones repeated outside.
pub fn bicubic(h: &[f32], n: usize, u: f64, v: f64) -> f32 {
    let (fu, fv) = (u.floor(), v.floor());
    let (tu, tv) = ((u - fu) as f32, (v - fv) as f32);
    let (x, z) = (fu as isize, fv as isize);
    let weights = |t: f32| [((-0.5 * t + 1.0) * t - 0.5) * t, (1.5 * t - 2.5) * t * t + 1.0, ((-1.5 * t + 2.0) * t + 0.5) * t, (0.5 * t - 0.5) * t * t];
    let (wu, wv) = (weights(tu), weights(tv));
    let mut sum = 0.0;
    for (j, wz) in wv.iter().enumerate() {
        let r = (z + j as isize - 1).clamp(0, n as isize - 1) as usize * n;
        for (i, wx) in wu.iter().enumerate() {
            sum += wz * wx * h[r + (x + i as isize - 1).clamp(0, n as isize - 1) as usize];
        }
    }
    sum
}

/// Raises hollows until each sample drains to an outlet or the edge
/// (priority flood, Barnes and others 2014).
fn drain(h: &mut [f32], n: usize, sites: &[Site]) {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let key = |v: f32| -> i64 { (v as f64 * 1e9) as i64 };
    let mut done = vec![false; n * n];
    let mut open: BinaryHeap<Reverse<(i64, u32)>> = BinaryHeap::with_capacity(n * 8);
    for k in 0..n * n {
        let (x, z) = (k % n, k / n);
        if sites[k].outlet.is_some() || x == 0 || z == 0 || x == n - 1 || z == n - 1 {
            done[k] = true;
            open.push(Reverse((key(h[k]), k as u32)));
        }
    }
    let up = 1e-4 / n as f32;
    while let Some(Reverse((_, k))) = open.pop() {
        let k = k as usize;
        let (x, z) = ((k % n) as i32, (k / n) as i32);
        for (dx, dz) in NB {
            let (i, j) = (x + dx, z + dz);
            if i < 0 || j < 0 || i >= n as i32 || j >= n as i32 {
                continue;
            }
            let q = j as usize * n + i as usize;
            if done[q] {
                continue;
            }
            done[q] = true;
            h[q] = h[q].max(h[k] + up);
            open.push(Reverse((key(h[q]), q as u32)));
        }
    }
}

#[inline]
pub fn length(x: f32, z: f32) -> f32 {
    (x * x + z * z).sqrt()
}

/// How far apart two neighbouring samples stand, in cells.
#[inline]
fn apart(offs: &[[f32; 2]], k: usize, q: usize, dx: i32, dz: i32) -> f32 {
    length(dx as f32 + offs[q][0] - offs[k][0], dz as f32 + offs[q][1] - offs[k][1]).max(0.25)
}

/// Each sample's steepest way down.
fn ways(h: &[f32], n: usize, sites: &[Site], offs: &[[f32; 2]]) -> Vec<u32> {
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, z) = ((k % n) as i32, (k / n) as i32);
            if sites[k].outlet.is_some() || x == 0 || z == 0 || x == n as i32 - 1 || z == n as i32 - 1 {
                return NONE;
            }
            let (mut best, mut s) = (NONE, 0.0f32);
            for (dx, dz) in NB {
                let q = (z + dz) as usize * n + (x + dx) as usize;
                let t = (h[k] - h[q]) / apart(offs, k, q, dx, dz);
                if t > s {
                    (s, best) = (t, q as u32);
                }
            }
            best
        })
        .collect()
}

/// The samples from the ridges down, and the area each drains.
fn gather(down: &[u32], n: usize, sites: &[Site]) -> (Vec<u32>, Vec<f32>) {
    let mut from = vec![0u8; n * n];
    for &d in down {
        if d != NONE {
            from[d as usize] += 1;
        }
    }
    let mut order: Vec<u32> = Vec::with_capacity(n * n);
    order.extend((0..(n * n) as u32).filter(|&k| from[k as usize] == 0));
    let mut area: Vec<f32> = sites.iter().map(|s| s.rain / (n * n) as f32).collect();
    let mut i = 0;
    while i < order.len() {
        let k = order[i] as usize;
        i += 1;
        let d = down[k];
        if d != NONE {
            area[d as usize] += area[k];
            from[d as usize] -= 1;
            if from[d as usize] == 0 {
                order.push(d);
            }
        }
    }
    (order, area)
}

/// A slope `s` eased into the steepest the rock holds.
#[inline]
fn held(s: f32, holds: f32) -> f32 {
    let x = s / holds;
    let x4 = (x * x) * (x * x);
    if x4 > 1e6 { holds } else { s / (1.0 + x4).sqrt().sqrt() }
}

/// The heights from the outlets up.
#[allow(clippy::too_many_arguments)]
fn raise(h: &mut [f32], n: usize, sites: &[Site], offs: &[[f32; 2]], down: &[u32], order: &[u32], area: &[f32], law: &Law) {
    let cell = 1.0 / n as f32;
    let rise: Vec<f32> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let d = down[k];
            if d == NONE {
                return 0.0;
            }
            let q = d as usize;
            let (dx, dz) = ((q % n) as i32 - (k % n) as i32, (q / n) as i32 - (k / n) as i32);
            let s = sites[k].uplift * libm::powf(area[k] + law.gathers, -law.concavity);
            held(s, sites[k].holds) * apart(offs, k, q, dx, dz) * cell
        })
        .collect();
    let least = 1e-5 * cell;
    for &k in order.iter().rev() {
        let k = k as usize;
        let d = down[k];
        if d == NONE {
            continue;
        }
        let below = h[d as usize];
        h[k] = (below + rise[k]).min(sites[k].cap).max(sites[k].least).max(below + least);
    }
}

/// The heights on the grid's nodes from those of the samples about.
fn settle(h: &[f32], n: usize, offs: &[[f32; 2]]) -> Vec<f32> {
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, z) = ((k % n) as i32, (k / n) as i32);
            let (mut sum, mut w) = (0.0f32, 0.0f32);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (i, j) = (x + dx, z + dz);
                    if i < 0 || j < 0 || i >= n as i32 || j >= n as i32 {
                        continue;
                    }
                    let q = j as usize * n + i as usize;
                    let (ox, oz) = (dx as f32 + offs[q][0], dz as f32 + offs[q][1]);
                    let g = libm::expf(-(ox * ox + oz * oz) * 1.8);
                    sum += g * h[q];
                    w += g;
                }
            }
            sum / w
        })
        .collect()
}

/// For each sample, the least over the seeds (samples whose `f` is finite)
/// of `f + bend · distance²` (distances in shares of the side): valley
/// floors and bowls around the channels they are given (Felzenszwalb and
/// Huttenlocher 2012).
pub fn bowls(f: &[f32], n: usize, bend: f32) -> Vec<f32> {
    let a = bend / (n * n) as f32;
    let line = |src: &[f32], out: &mut [f32]| {
        let m = src.len();
        let mut v = vec![0usize; m];
        let mut t = vec![0.0f32; m + 1];
        let mut k: isize = -1;
        for q in 0..m {
            if !src[q].is_finite() {
                continue;
            }
            loop {
                if k < 0 {
                    k = 0;
                    v[0] = q;
                    t[0] = f32::NEG_INFINITY;
                    t[1] = f32::INFINITY;
                    break;
                }
                let p = v[k as usize];
                let s = ((src[q] as f64 - src[p] as f64) / a as f64 + (q * q) as f64 - (p * p) as f64) / (2.0 * (q - p) as f64);
                if s as f32 <= t[k as usize] {
                    k -= 1;
                    continue;
                }
                k += 1;
                v[k as usize] = q;
                t[k as usize] = s as f32;
                t[k as usize + 1] = f32::INFINITY;
                break;
            }
        }
        if k < 0 {
            out.fill(f32::INFINITY);
            return;
        }
        let mut i = 0usize;
        for (q, o) in out.iter_mut().enumerate() {
            while t[i + 1] < q as f32 {
                i += 1;
            }
            let d = q as f32 - v[i] as f32;
            *o = src[v[i]] + a * d * d;
        }
    };
    let turned = |src: &[f32]| -> Vec<f32> {
        let mut out = vec![0.0f32; n * n];
        out.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                *o = src[x * n + z];
            }
        });
        out
    };
    let mut rows = vec![0.0f32; n * n];
    rows.par_chunks_mut(n).enumerate().for_each(|(z, row)| line(&f[z * n..(z + 1) * n], row));
    let cols = turned(&rows);
    let mut out = vec![0.0f32; n * n];
    out.par_chunks_mut(n).enumerate().for_each(|(z, row)| line(&cols[z * n..(z + 1) * n], row));
    turned(&out)
}

/// Creep: `passes` of a slow slide towards the mean of the samples about,
/// rounding crests and hollows; `keep` holds samples where they are.
pub fn creep(h: &mut Vec<f32>, n: usize, passes: usize, amount: &(dyn Fn(usize) -> f32 + Sync)) {
    let mut out = h.clone();
    for _ in 0..passes {
        out.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            for (x, o) in row.iter_mut().enumerate() {
                let k = z * n + x;
                let at = |i: usize, j: usize| h[j.min(n - 1) * n + i.min(n - 1)];
                let (l, r, u, d) = (at(x.saturating_sub(1), z), at(x + 1, z), at(x, z.saturating_sub(1)), at(x, z + 1));
                let e = at(x.saturating_sub(1), z.saturating_sub(1)) + at(x + 1, z + 1) + at(x + 1, z.saturating_sub(1)) + at(x.saturating_sub(1), z + 1);
                let mean = (l + r + u + d) * (1.0 / 6.0) + e * (1.0 / 12.0);
                *o = h[k] + (mean - h[k]) * amount(k).clamp(0.0, 1.0);
            }
        });
        std::mem::swap(h, &mut out);
    }
}
