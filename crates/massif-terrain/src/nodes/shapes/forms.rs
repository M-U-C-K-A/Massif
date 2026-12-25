//! The forms made with [`super::land`]: what the land is before water
//! shapes it, and what ice and scree make of it after. Heights and
//! lengths are shares of the side of the square worked on, `(u, v)` a place
//! in it from 0 to 1.

use super::land::{self, Land, Law, Site, bilinear};
use super::mountains::{Scatter, gullies as ribs};
use super::smoothstep;
use crate::geom::Curve;
use crate::noise::Fbm;
use crate::util::mix32;
use rayon::prelude::*;

type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);

const FREE: Site = Site { outlet: None, uplift: 1.0, holds: 0.7, cap: f32::INFINITY, least: f32::NEG_INFINITY, rain: 1.0 };

fn out(h: f32) -> Site {
    Site { outlet: Some(h), ..FREE }
}

fn unit(seed: u32, i: u32, k: u32) -> f32 {
    (mix32(seed ^ mix32(i.wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b))) & 0xffff) as f32 / 65535.0
}

/// The angle `a` between half a turn back and half a turn on.
fn turned(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    a - t * (a / t).round()
}

/// How far off `(x, z)` is, the same on every system, as `hypot` is not.
fn far(x: f64, z: f64) -> f64 {
    (x * x + z * z).sqrt()
}

/// The highest of `h`.
pub fn top(h: &[f32]) -> f32 {
    h.par_iter().copied().reduce(|| f32::MIN, f32::max)
}

/// A grid of `n` a side filled by `f`, given each sample and its place.
fn each(n: usize, f: impl Fn(usize, f64, f64) -> f32 + Sync) -> Vec<f32> {
    (0..n * n).into_par_iter().map(|k| f(k, ((k % n) as f64 + 0.5) / n as f64, ((k / n) as f64 + 0.5) / n as f64)).collect()
}

/// Valleys worn wide around their channels: those draining at least `from`
/// (a share of the whole) take a bowl bending as `bend` says for each
/// area, the lowest winning.
fn widen(l: &mut Land, classes: &[(f32, f32)], keep: &(dyn Fn(usize) -> f32 + Sync)) {
    let n = l.n;
    let before = l.h.clone();
    for &(from, bend) in classes {
        let f: Vec<f32> = l.area.par_iter().zip(&before).map(|(&a, &h)| {
            // A bowl deepens from nothing at its head on: no end shows.
            if a >= from { h + bend * 0.0011 * (1.0 - smoothstep(from, 4.0 * from, a)) } else { f32::INFINITY }
        }).collect();
        let b = land::bowls(&f, n, bend);
        l.h.par_iter_mut().enumerate().for_each(|(k, h)| {
            if b[k] < *h {
                *h += (b[k] - *h) * keep(k);
            }
        });
    }
    // Where two bowls of one valley meet, a faint edge is left: worn off.
    let old = l.h.clone();
    land::creep(&mut l.h, n, (n / 170).pow(2) / 3 + 1, &|k| if old[k] < before[k] - 1e-6 { 0.6 } else { 0.15 });
}

/// Where fans are laid: of the `mouths` (what each drains, its sample; the
/// largest first), at most `most`, each as wide as `wide` says, none over
/// another's middle.
fn spread(mouths: Vec<(f32, usize)>, n: usize, most: usize, wide: impl Fn(f32, usize) -> f32) -> Vec<(usize, f32)> {
    let place = |k: usize| (((k % n) as f32 + 0.5) / n as f32, ((k / n) as f32 + 0.5) / n as f32);
    let mut list: Vec<(usize, f32)> = Vec::new();
    for (a, k) in mouths {
        if list.len() >= most {
            break;
        }
        let ((u, v), r) = (place(k), wide(a, k));
        if list.iter().all(|&(q, s)| land::length(place(q).0 - u, place(q).1 - v) > 0.6 * (r + s)) {
            list.push((k, r));
        }
    }
    list
}

/// Fans of debris, each from a stream's mouth (its sample and how far it
/// reaches) over the ground `under` it, falling away at `slope` and dying
/// out unevenly.
fn fans(l: &mut Land, list: &[(usize, f32)], under: &[f32], slope: f32, soft: f32, swing: &Fbm) {
    let n = l.n;
    let list: Vec<(f32, f32, f32, f32)> = list.iter().map(|&(k, r)| (((k % n) as f32 + 0.5) / n as f32, ((k / n) as f32 + 0.5) / n as f32, r, under[k] + r * slope)).collect();
    l.h.par_iter_mut().enumerate().for_each(|(k, h)| {
        let (u, v) = (((k % n) as f32 + 0.5) / n as f32, ((k / n) as f32 + 0.5) / n as f32);
        let mut turn = None;
        for &(cu, cv, r, high) in &list {
            let d = land::length(u - cu, v - cv) / r;
            if d > 3.0 {
                continue;
            }
            let d = d * (1.0 + 0.55 * *turn.get_or_insert_with(|| swing.at(u as f64, v as f64)));
            // Its head is a mound, not a point.
            let d = (d * d + 0.03).sqrt();
            if d < 1.7 {
                // Steeper towards its head, and falling still past its
                // reach: it ends where the ground meets it.
                let fall = (1.0 - libm::expf(-2.0 * d)) * 1.157 + 0.5 * (d - 1.0).max(0.0).powi(2);
                *h = -soft_min(-*h, -(high - r * slope * fall), (soft * smoothstep(0.0, 0.5, 1.7 - d)).max(1e-9));
            }
        }
    });
}

/// How much each valley is widened: some broad, others left narrow.
fn broad(n: usize, seed: u32) -> impl Fn(usize) -> f32 + Sync {
    let f = Fbm::new(0.17, 3, 0.5, seed ^ 0x7a91);
    move |k| 0.15 + 0.85 * smoothstep(-0.3, 0.3, f.at(((k % n) as f64 + 0.5) / n as f64, ((k / n) as f64 + 0.5) / n as f64))
}

/// The debris a mountain sheds on the plain at 0 around it: a fan where
/// each stream comes out, the wider the more it drains.
fn shed(l: &mut Land, scale: f32, seed: u32) {
    let mut mouths: Vec<(f32, usize)> = l.area.iter().enumerate().filter(|(k, a)| **a > 3.0e-4 && l.h[*k] <= 1e-5).map(|(k, a)| (*a, k)).collect();
    mouths.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let list = spread(mouths, l.n, 48, |a, k| scale * (0.022 + 0.75 * a.sqrt()).min(0.12) * (0.6 + 0.9 * unit(seed, k as u32, 51)));
    let under = l.h.clone();
    fans(l, &list, &under, 0.085, 0.002 * scale, &Fbm::new(0.07 * scale as f64, 4, 0.55, seed ^ 0x53));
}

/// How much of a slope is left near the foot, `t` from it: the rock dips
/// under its own debris, sooner here and later there.
fn foot(t: f32, uneven: f32) -> f32 {
    0.05 + 0.95 * smoothstep(-0.02, (0.24 * (1.0 + 1.3 * uneven)).max(0.05), t)
}

// ------------------------------------------------------------- mountain --

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MountainStyle {
    Basic,
    Eroded,
    Old,
    Alpine,
}

/// The square a mountain is worked on, in shares of its width at its foot.
pub const MOUNTAIN_SQUARE: f64 = 1.45;

/// One mountain, its foot about `1 / MOUNTAIN_SQUARE` of the side wide.
/// `bulk` from 0 (slender) to 2 (massive).
pub fn mountain(n: usize, style: MountainStyle, bulk: u32, seed: u32, cancel: Cancel) -> Option<Land> {
    use MountainStyle::*;
    let lobes = Fbm::new(0.45, 3, 0.5, seed ^ 0x51ed);
    let rises = Fbm::new(0.3, 4, 0.55, seed ^ 0x7f4a);
    let rock = Fbm::new(0.09, 3, 0.55, seed ^ 0x2545);
    let (uplift, holds, gathers, concavity) = match style {
        Basic => (0.0115, 0.80, 5.0e-4, 0.50),
        Eroded => (0.0085, 0.70, 1.2e-4, 0.52),
        Old => (0.0095, 0.40, 9.0e-4, 0.48),
        Alpine => (0.0130, 1.15, 4.5e-4, 0.50),
    };
    // Dry and wet sides, weak rock and hard: some valleys grow at the cost
    // of others.
    let sky = Fbm::new(0.2, 3, 0.55, seed ^ 0x1f35);
    let fades = Fbm::new(0.16, 3, 0.55, seed ^ 0x4e2b);
    // Bulk: how far from the heart the rock rises as fast as there.
    let (edge, power) = match bulk {
        0 => (0.9f32, 1.3f32),
        2 => (0.22, 0.7),
        _ => (0.42, 0.9),
    };
    let radius = 0.5 / MOUNTAIN_SQUARE;
    let site = |u: f64, v: f64| {
        let (dx, dz) = ((u - 0.5) / radius, (v - 0.5) / radius);
        // Lobes and bays, long on some sides: a foot no circle draws.
        let r = far(dx, dz) as f32 * (1.0 + 0.55 * lobes.at(u, v));
        let t = 1.0 - r;
        if t <= 0.0 {
            return out(0.0);
        }
        let rise = libm::powf(smoothstep(0.0, edge, t), power) * (1.0 + 0.95 * rises.at(u, v)).max(0.25);
        let left = foot(t, fades.at(u, v));
        Site { outlet: None, rain: libm::powf(5.0, 1.4 * sky.at(u, v)), uplift: uplift * left * (0.16 + 0.84 * rise) * (1.0 + 0.6 * smoothstep(0.45, 1.0, t)), holds: holds * (1.0 + 0.4 * rock.at(u, v)) * left * (0.3 + 0.7 * smoothstep(0.0, 0.3, t)), ..FREE }
    };
    let law = Law { concavity, gathers, seed };
    let mut l = land::grow(n, &site, &law, cancel)?;
    let one = broad(l.n, seed);
    match style {
        Alpine => {
            // Ice: bowls at the valleys' heads, knife edges between them.
            widen(&mut l, &[(9.0e-4, 42.0), (6.0e-3, 18.0), (2.5e-2, 8.0)], &one);
        }
        Old => {
            widen(&mut l, &[(1.0e-3, 9.0), (1.0e-2, 4.0)], &one);
            let m = l.n;
            land::creep(&mut l.h, m, (m / 64).pow(2) / 12 + 1, &|_| 0.6);
        }
        Eroded => widen(&mut l, &[(1.5e-3, 40.0), (8.0e-3, 14.0), (3.0e-2, 6.0)], &one),
        _ => widen(&mut l, &[(2.0e-3, 50.0), (1.0e-2, 20.0), (4.0e-2, 8.0)], &one),
    }
    shed(&mut l, 1.0, seed);
    Some(l)
}

// ---------------------------------------------------------------- peaks --

/// A summit: where, how high and how far it reaches (shares of the side).
#[derive(Clone, Copy, Debug)]
pub struct Peak {
    pub u: f64,
    pub v: f64,
    pub high: f32,
    pub reach: f64,
}

/// Summits where they are placed, each with `arms` main ridges, the faces
/// between hollowed by `hollow` (0–1).
pub fn peaks(n: usize, list: &[Peak], arms: u32, hollow: f32, seed: u32, cancel: Cancel) -> Option<Land> {
    let bend = Fbm::new(0.3, 4, 0.5, seed ^ 0x51ed);
    let bend2 = Fbm::new(0.3, 4, 0.5, seed ^ 0xb529);
    let rises = Fbm::new(0.15, 5, 0.6, seed ^ 0x7f4a);
    let sky = Fbm::new(0.17, 3, 0.55, seed ^ 0x1f35);
    let fades = Fbm::new(0.13, 3, 0.55, seed ^ 0x4e2b);
    let rock = Fbm::new(0.05, 3, 0.55, seed ^ 0x2545);
    // Where each summit's ridges run: turned and spread at random.
    let runs: Vec<Vec<f64>> = (0..list.len() as u32)
        .map(|i| {
            let turn = unit(seed, i, 1) as f64 * std::f64::consts::TAU;
            (0..arms).map(|k| turn + (k as f64 + 0.7 * (unit(seed, i, 10 + k) as f64 - 0.5)) * std::f64::consts::TAU / arms as f64).collect()
        })
        .collect();
    let site = |u: f64, v: f64| {
        let (mut rise, mut near, mut arm) = (0.0f32, 0.0f32, 0.0f32);
        let (bu, bv) = (bend.at(u, v) as f64, bend2.at(u, v) as f64);
        for (i, p) in list.iter().enumerate() {
            let w = p.reach * 0.30;
            // The foot wanders, the summit stays.
            let away = (far(u - p.u, v - p.v) / p.reach).min(1.0);
            let (dx, dz) = ((u - p.u) + w * bu * away, (v - p.v) + w * bv * away);
            let r = (far(dx, dz) / p.reach) as f32;
            if r >= 1.0 {
                continue;
            }
            let t = 1.0 - r;
            near = near.max(t);
            // Higher summits rise faster.
            let up = p.high * (0.16 + 0.84 * smoothstep(0.0, 0.75, t)) / p.reach as f32;
            rise = rise.max(up);
            let a = libm::atan2(dz, dx);
            for &q in &runs[i] {
                let da = turned(a - q).abs() as f32;
                let across = da * r;
                arm = arm.max((1.0 - across / (0.05 + 0.12 * r)).max(0.0) * smoothstep(0.0, 0.25, t));
            }
        }
        if near <= 0.0 {
            return out(0.0);
        }
        // The ridges' rock is harder: it stands steeper and wears less.
        let hard = 1.0 + 1.1 * hollow * arm;
        let left = foot(near, fades.at(u, v));
        Site { outlet: None, rain: libm::powf(6.0, 1.5 * sky.at(u, v)), uplift: 0.055 * left * rise * (1.0 + 0.95 * rises.at(u, v)).max(0.2) * hard, holds: left * (1.0 + 0.35 * rock.at(u, v)) * (0.75 + 0.45 * hollow * arm) * (0.35 + 0.65 * smoothstep(0.0, 0.4, near)), ..FREE }
    };
    let mut l = land::grow(n, &site, &Law { concavity: 0.46, gathers: 1.8e-4, seed }, cancel)?;
    let s = 1.0 + 2.0 * (1.0 - hollow);
    let some = broad(l.n, seed);
    widen(&mut l, &[(7.0e-4, 30.0 * s), (5.0e-3, 14.0 * s), (2.0e-2, 7.0 * s)], &some);
    stand(&mut l, list);
    let widest = list.iter().map(|p| p.reach).fold(0.0, f64::max) as f32;
    shed(&mut l, (widest * 2.2).min(1.0), seed);
    Some(l)
}

/// Brings each summit to its place and its height: the land moves, by a
/// smooth amount, from where the highest ground about formed.
fn stand(l: &mut Land, list: &[Peak]) {
    let n = l.n;
    let at = |u: f64, v: f64, h: &[f32]| bilinear(h, n, (u * n as f64 - 0.5) as f32, (v * n as f64 - 0.5) as f32);
    let moves: Vec<(f64, f64, f32)> = list
        .iter()
        .map(|p| {
            let reach = p.reach * 0.33;
            let mut best = (p.u, p.v, f32::MIN);
            let (i0, i1) = ((((p.u - reach) * n as f64) as isize).max(0) as usize, (((p.u + reach) * n as f64) as isize).clamp(0, n as isize - 1) as usize);
            let (j0, j1) = ((((p.v - reach) * n as f64) as isize).max(0) as usize, (((p.v + reach) * n as f64) as isize).clamp(0, n as isize - 1) as usize);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let (u, v) = ((i as f64 + 0.5) / n as f64, (j as f64 + 0.5) / n as f64);
                    let d = far(u - p.u, v - p.v);
                    // Its own summit rather than a higher neighbour's side.
                    let h = l.h[j * n + i] * (1.0 - 0.4 * (d / reach) as f32);
                    if d < reach && h > best.2 {
                        best = (u, v, h);
                    }
                }
            }
            (best.0 - p.u, best.1 - p.v, 0.0)
        })
        .collect();
    let old = l.h.clone();
    l.h = each(n, |_, u, v| {
        let (mut du, mut dv) = (0.0, 0.0);
        for (p, m) in list.iter().zip(&moves) {
            let g = libm::exp(-((u - p.u).powi(2) + (v - p.v).powi(2)) / (p.reach * 0.45).powi(2));
            du += m.0 * g;
            dv += m.1 * g;
        }
        at(u + du, v + dv, &old)
    });
    // Each summit's height, the land between taking its share of each.
    let made: Vec<f32> = list.iter().map(|p| p.high / at(p.u, p.v, &l.h).max(1e-6)).collect();
    let old = l.h.clone();
    l.h = each(n, |k, u, v| {
        let (mut s, mut w) = (0.0f64, 0.0f64);
        for (p, m) in list.iter().zip(&made) {
            let d = ((u - p.u).powi(2) + (v - p.v).powi(2)) / p.reach.powi(2);
            let g = 1.0 / (d * d + 1e-6);
            s += g * *m as f64;
            w += g;
        }
        old[k] * (s / w) as f32
    });
    // Between summits set close together the land may come out higher than
    // any of them: its top is brought down to the highest asked.
    let (most, high) = (top(&l.h), list.iter().map(|p| p.high).fold(0.0, f32::max));
    if most > high {
        let from = 0.8 * high;
        l.h.par_iter_mut().filter(|h| **h > from).for_each(|h| *h = from + (*h - from) * (high - from) / (most - from));
    }
}

// -------------------------------------------------------------- glacial --

#[derive(Clone, Copy, Debug)]
pub struct Trough {
    /// Half the valley's width from rim to rim, a share of the side.
    pub half: f64,
    /// The share of the width that is floor, and how sheer the walls are.
    pub floor: f32,
    pub steep: f32,
    /// How far the shoulders stand over the floor, and how high the
    /// mountains about rise over it (shares of the side).
    pub shoulder: f32,
    pub high: f32,
    /// How much lower the floor lies at the path's end.
    pub drop: f32,
    /// How uneven the floor is, and how high its moraines stand (0–1).
    pub uneven: f32,
    pub moraines: f32,
    pub seed: u32,
}

/// What lies along a path: how far off (shares of the side), how far along
/// (0–1), the width there and the side it is on.
#[derive(Clone, Copy)]
pub struct Along {
    pub d: f32,
    pub t: f32,
    pub wide: f32,
    pub side: f32,
}

/// What lies along the path `c`, in blocks, at each sample of a grid of `n`
/// a side over the square `[x, z, side]`.
/// `moved` says where each place is read, so that the path winds, within
/// `moves` blocks of it.
pub fn along(c: &Curve, n: usize, square: [f64; 3], reach: f64, sigma: f64, moves: f64, moved: &(dyn Fn(f64, f64) -> (f64, f64) + Sync)) -> Vec<Option<Along>> {
    let [x0, z0, side] = square;
    let segs = c.segments_near(x0, z0, x0 + side, z0 + side, reach + moves + Curve::SMOOTH_REACH * sigma);
    let len = c.length().max(1e-9);
    const CELL: usize = 16;
    let m = n.div_ceil(CELL);
    let cells = c.cells(&segs, x0, z0, CELL as f64 * side / n as f64, m, m, reach + moves + Curve::SMOOTH_REACH * sigma, 2.0 * moves + Curve::SMOOTH_REACH * sigma);
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, z) = (k % n, k / n);
            let (px, pz) = moved(x0 + (x as f64 + 0.5) * side / n as f64, z0 + (z as f64 + 0.5) * side / n as f64);
            let about = &cells[z / CELL * m + x / CELL];
            let mut near = c.nearest_smooth(about, px, pz, reach, sigma, sigma * 0.1)?;
            // Far past the path's ends the sums it reads are too small to be
            // told from nothing: there the nearest point itself.
            if near.dist > 30.0 * sigma {
                near = c.nearest(about, px, pz, reach)?;
            }
            Some(Along { d: (near.dist / side) as f32, t: (near.along / len).clamp(0.0, 1.0) as f32, wide: near.values.first().copied().unwrap_or(1.0) as f32, side: near.side as f32 })
        })
        .collect()
}

/// A valley a glacier carved along a path, in the mountains it runs
/// through (made when `ground` gives none): a trough with uneven floor and
/// moraines, shoulders over its walls, side valleys left hanging. `path`
/// says what lies along it, on the grid `land::side_for(n)` a side.
pub fn glacial(n: usize, path: &[Option<Along>], p: &Trough, ground: Option<&[f32]>, cancel: Cancel) -> Option<Land> {
    let m = land::side_for(n);
    let s = p.seed;
    let half = p.half as f32;
    let bench = Fbm::new(p.half * 2.2, 3, 0.5, s ^ 0x21);
    let near = |u: f64, v: f64| -> Option<Along> {
        let (x, z) = (((u * m as f64) as usize).min(m - 1), ((v * m as f64) as usize).min(m - 1));
        path[z * m + x]
    };
    let level = |t: f32| -p.drop * t;
    // How far off the axis the land takes over from the ice, uneven.
    let brink = |u: f64, v: f64, a: &Along| half * a.wide * (1.0 + 0.45 * bench.at(u, v));
    let mut l = match ground {
        Some(g) => Land { n: m, h: g.to_vec(), area: vec![0.0; m * m] },
        None => {
            let rises = Fbm::new(0.3, 4, 0.5, s ^ 0x7f4a);
            let rock = Fbm::new(0.06, 3, 0.55, s ^ 0x2545);
            let site = |u: f64, v: f64| {
                let a = near(u, v);
                if let Some(a) = a
                    && a.d < brink(u, v, &a)
                {
                    // The shoulder: the old valley's floor, over the trough.
                    return out(level(a.t) + p.shoulder * (1.0 + 0.22 * bench.at(u * 1.9, v * 1.9) + 0.35 * a.d / half));
                }
                let back = a.map_or(1.0, |a| smoothstep(1.0, 3.5, a.d / (half * a.wide)));
                Site { outlet: None, uplift: 0.0120 * (0.35 + 0.65 * back) * (1.0 + 0.45 * rises.at(u, v)), holds: 1.05 * (1.0 + 0.35 * rock.at(u, v)), ..FREE }
            };
            let mut l = land::grow(n, &site, &Law { concavity: 0.47, gathers: 2.0e-4, seed: s }, cancel)?;
            // The mountains to the height asked, over the shoulders.
            widen(&mut l, &[(1.2e-3, 60.0), (6.0e-3, 26.0), (2.5e-2, 12.0)], &|_| 1.0);
            let base = |k: usize| path[k].map_or(level(0.5), |a| level(a.t)) + p.shoulder;
            let t = land_top(&l.h, &base);
            // Where there is no room for mountains, no higher than their
            // slopes can bear; and what lies under the shoulders is not
            // pushed further down.
            let g = ((p.high - p.shoulder) / t.max(1e-6)).clamp(0.0, 5.0);
            let old = std::mem::take(&mut l.h);
            l.h = old.par_iter().enumerate().map(|(k, h)| base(k) + (h - base(k)) * if *h < base(k) { g.min(1.0) } else { g }).collect();
            l
        }
    };
    // The trough.
    let ragged = Fbm::new(p.half * 1.5, 5, 0.55, s ^ 0x22);
    let basins = Fbm::new(p.half * 1.6, 3, 0.5, s ^ 0x23);
    let braid = Fbm::new(p.half * 0.35, 4, 0.5, s ^ 0x24);
    let power = 1.6 + 2.4 * p.steep;
    let arcs: Vec<(f32, f32)> = (0..3).map(|i| (0.28 + 0.24 * i as f32 + 0.1 * (unit(s, i, 3) - 0.5), 0.6 + 0.4 * unit(s, i, 4))).collect();
    let old = std::mem::take(&mut l.h);
    l.h = each(m, |k, u, v| {
        let Some(a) = path[k] else { return old[k] };
        let w = half * a.wide * (1.0 + 0.32 * bench.at(u, v) + 0.24 * ragged.at(u, v));
        let x = a.d / w;
        if x > 1.6 {
            return old[k];
        }
        let f = p.floor * 0.9;
        // Up the wall: a parabola's foot, sheer at its top.
        let wall = ((x - f) / (0.86 - f)).max(0.0);
        let mut h = level(a.t) + p.shoulder * libm::powf(wall, power).min(6.0);
        // The floor: basins and bars, and braided gravel.
        let on = smoothstep(f + 0.35, f - 0.1, x);
        h += p.shoulder * p.uneven * on * (0.09 * basins.at(u, v) + 0.05 * terrace(basins.at(u * 1.4 + 5.0, v * 1.4) * 3.0 + 0.4 * braid.at(u, v)) + 0.018 * braid.ridged(u, v, 0.2));
        // Moraines: arcs across the floor, their horns up the valley, and
        // a bank along each wall.
        let side = p.shoulder * p.moraines;
        for &(at, tall) in &arcs {
            let len = 1.0f32;
            let c = (a.t - at + 0.055 * (x * x) * len + 0.012 * basins.at(u * 1.3, v * 1.3)) / 0.011;
            if c.abs() < 3.0 && x < 1.0 {
                let gap = 1.0 - 0.95 * smoothstep(0.16, 0.05, (x * a.side - 0.1).abs());
                h += side * 0.17 * tall * libm::expf(-c * c) * gap * smoothstep(0.95, 0.6, x) * (1.0 + 0.4 * braid.at(u * 1.5, v * 1.5));
            }
        }
        let bank = (x - f * 0.92) / 0.07;
        h += side * 0.07 * libm::expf(-bank * bank) * (0.1 + 1.2 * basins.at(u * 0.8, v * 0.8)).max(0.0);
        soft_min(h, old[k], p.shoulder * 0.05)
    });
    // Water down the walls since the ice went: gullies, and gorges where
    // the side valleys, left hanging, come out.
    let was = std::mem::take(&mut l.h);
    let at = |h: &[f32], u: f64, v: f64| bilinear(h, m, (u * m as f64 - 0.5) as f32, (v * m as f64 - 0.5) as f32);
    let on_floor = |u: f64, v: f64| near(u, v).is_some_and(|a| a.d < half * a.wide * p.floor * 1.15);
    let cracks = Fbm::new(p.half * 0.4, 3, 0.5, s ^ 0x26);
    let site = |u: f64, v: f64| {
        let h = at(&was, u, v);
        if on_floor(u, v) {
            return out(h);
        }
        let x = near(u, v).map_or(9.0, |a| a.d / (half * a.wide));
        let near_wall = smoothstep(1.9, 1.15, x);
        Site { outlet: None, uplift: 0.0085 * (1.0 + 0.7 * cracks.at(u, v)) / near_wall.max(0.02), holds: 8.0, cap: h, ..FREE }
    };
    let worn = land::grow_from(m, n, &site, &Law { concavity: 0.5, gathers: 1.2e-5, seed: s }, cancel)?;
    let most = p.shoulder * 0.30;
    l.h = (0..m * m).into_par_iter().map(|k| {
        let x = path[k].map_or(9.0, |a| a.d / (half * a.wide));
        was[k] - most * smoothstep(1.9, 1.1, x) * (1.0 - libm::expf(-(was[k] - worn.h[k]).max(0.0) / most))
    }).collect();
    // Fans of gravel at the foot of each: the larger the stream, the wider.
    let mut mouths: Vec<(f32, usize)> = (0..m * m).filter(|&k| worn.area[k] > 1.2e-3 && on_floor(((k % m) as f64 + 0.5) / m as f64, ((k / m) as f64 + 0.5) / m as f64)).map(|k| (worn.area[k], k)).collect();
    mouths.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let list = spread(mouths, m, 40, |a, _| half * (0.12 + 5.5 * a.sqrt()).min(0.75));
    fans(&mut l, &list, &was, 0.17, p.shoulder * 0.02, &Fbm::new(p.half * 0.5, 3, 0.5, s ^ 0x27));
    Some(l)
}

/// Flat treads and short risers: river terraces.
fn terrace(x: f32) -> f32 {
    x.floor() + smoothstep(0.45, 1.0, x - x.floor())
}

fn land_top(h: &[f32], base: &(dyn Fn(usize) -> f32 + Sync)) -> f32 {
    h.par_iter().enumerate().map(|(k, v)| v - base(k)).reduce(|| f32::MIN, f32::max)
}

fn soft_min(a: f32, b: f32, k: f32) -> f32 {
    let t = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - t * t * k * 0.25
}

// --------------------------------------------------------------- detail --

/// The rock and scree laid over a form, at a place `(x, z)` in blocks from
/// the terrain's corner, where it slopes `(gx, gz)`: ribs and chutes down
/// what is steep, small relief elsewhere, no finer than `finest` blocks. In
/// blocks. A finer level adds to a coarser one's and changes none of it.
pub struct Dress {
    cell: f64,
    finest: f64,
    rough: f32,
    seed: u32,
    /// The small relief, octave by octave: how wide each is, in blocks.
    lumps: Vec<(f64, Fbm)>,
}

impl Dress {
    pub fn new(cell: f64, finest: f64, rough: f32, seed: u32) -> Self {
        let lumps = (0..7u32).map(|o| (cell * 1.5 / (1u32 << o) as f64, o)).filter(|l| l.0 >= finest * 1.5).map(|(w, o)| (w, Fbm::new(w, 1, 0.5, seed ^ 0x4d ^ (o * 0x3f1)))).collect();
        Self { cell, finest, rough, seed, lumps }
    }

    pub fn at(&self, x: f64, z: f64, gx: f32, gz: f32) -> f32 {
        self.between(f64::INFINITY, x, z, gx, gz)
    }

    /// Only what one no finer than `from` would leave out.
    pub fn between(&self, from: f64, x: f64, z: f64, gx: f32, gz: f32) -> f32 {
        if self.rough <= 0.0 {
            return 0.0;
        }
        let g = land::length(gx, gz);
        let bare = smoothstep(0.42, 1.0, g);
        let (mut v, mut cell, mut amp) = (0.0f32, self.cell, 0.20f32);
        for o in 0..6u32 {
            if cell < self.finest * 1.5 || bare <= 0.0 {
                break;
            }
            if cell < from * 1.5 {
                let (r, _, _) = ribs(x, z, gx, gz, cell, 0.08, self.seed ^ 0x9e37u32.wrapping_mul(o + 3), &mut Scatter::default(), false);
                // No deeper than the slope is tall over one rib.
                v += amp * cell as f32 * (r - 0.4) * bare * g.min(1.6);
            }
            cell *= 0.5;
            amp *= 0.92;
        }
        let mut l = 0.0;
        for (o, (wide, f)) in self.lumps.iter().enumerate() {
            if *wide < from * 1.5 {
                l += f.at(x, z) * 0.5f32.powi(o as i32 + 1);
            }
        }
        (v + self.cell as f32 * 0.055 * l * (0.25 + 1.2 * bare)) * self.rough
    }
}
