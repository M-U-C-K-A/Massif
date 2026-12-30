//! What each column becomes under and beside rivers.
//!
//! [`Bed::raw`] works one column out from the rivers near it and the ground
//! there; [`lay`] then looks at the columns right beside it, and theirs,
//! never further, so that no water leaks whatever part is laid:
//!
//! - water that would stand two blocks or more over other water, but for a
//!   fall of its own river, is a dry sill at its own level instead;
//! - a dry column lower than the water beside it is raised to that water.

use super::shape::Net;
use super::{DRY, Knot, Relief, Soil, ease, mix};
use crate::compose::hash2;
use crate::noise::Noise;
use rayon::prelude::*;
use std::collections::HashMap;

/// How far a river's valley may reach beyond its floodplain.
const REACH: f32 = 46.0;
const BIN: f32 = 64.0;

/// A column, laid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Column {
    pub h: f32,
    /// The level of the water over it, that of the rivers and their lakes
    /// ([`DRY`]: none of theirs).
    pub water: i16,
    pub soil: Soil,
    /// Water that falls, or right above or below a fall: it does not freeze.
    pub falls: bool,
    /// 1 in the water, down to 0 where its valley ends.
    pub near: f32,
}

#[derive(Clone, Copy)]
struct Raw {
    h: f32,
    water: i16,
    /// Water that was there.
    old: bool,
    soil: Soil,
    near: f32,
    river: u32,
    s: f32,
}

fn top(h: f32) -> i32 {
    (h + 0.5).floor() as i32
}

/// Rivers, ready to be laid.
pub struct Bed<'a> {
    net: &'a Net,
    bins: HashMap<(i32, i32), Vec<(u32, u32)>>,
    noise: Noise,
}

/// How far a river changes the land from its middle at a knot.
fn reach(k: &Knot, valley: f32) -> f32 {
    1.2 * k.half + plain(k, valley) + REACH
}

/// How wide the floor of its valley is beside the water.
fn plain(k: &Knot, valley: f32) -> f32 {
    2.0 + valley * k.gentle * (4.0 + 2.6 * k.half)
}

impl<'a> Bed<'a> {
    pub fn new(net: &'a Net) -> Self {
        let mut bins: HashMap<(i32, i32), Vec<(u32, u32)>> = HashMap::new();
        for (id, r) in net.rivers.iter().enumerate() {
            for k in 0..r.knots.len().saturating_sub(1) {
                let (a, b) = (&r.knots[k], &r.knots[k + 1]);
                let far = reach(a, net.style.valley).max(reach(b, net.style.valley));
                let (x0, x1) = (((a.x.min(b.x) - far) / BIN).floor() as i32, ((a.x.max(b.x) + far) / BIN).floor() as i32);
                let (z0, z1) = (((a.z.min(b.z) - far) / BIN).floor() as i32, ((a.z.max(b.z) + far) / BIN).floor() as i32);
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        bins.entry((x, z)).or_default().push((id as u32, k as u32));
                    }
                }
            }
        }
        for l in bins.values_mut() {
            l.sort_unstable();
        }
        Self { net, bins, noise: Noise::new(net.style.seed ^ 0x6bed) }
    }

    /// Whether a rectangle of blocks may be changed.
    pub fn touches(&self, x0: f32, z0: f32, x1: f32, z1: f32) -> bool {
        let b = |v: f32| (v / BIN).floor() as i32;
        (b(z0)..=b(z1)).any(|z| (b(x0)..=b(x1)).any(|x| self.bins.contains_key(&(x, z)))) || self.net.lakes.iter().any(|l| l.x0 < x1 && l.z0 < z1 && l.x0 + l.w as f32 * l.step > x0 && l.z0 + l.d as f32 * l.step > z0)
    }

    fn noise(&self, x: f32, z: f32, size: f32, salt: f32) -> f32 {
        self.noise.fbm((x / size + salt) as f64, (z / size - salt) as f64, 2, 2.0, 0.5) as f32
    }

    /// [`Self::noise`] of a size that follows the river's own, which changes
    /// along it: between two sizes that do not, or each stretch of it would
    /// have a noise of its own and its banks the teeth of a comb. (Not on the
    /// rivers laid before there was a way by hand, which stay as they are.)
    fn sized(&self, by_hand: bool, x: f32, z: f32, size: f32, salt: f32) -> f32 {
        if !by_hand {
            return self.noise(x, z, size, salt);
        }
        let l = size.log2();
        let (n, t) = (l.floor(), l - l.floor());
        (mix(self.noise(x, z, n.exp2(), salt), self.noise(x, z, (n + 1.0).exp2(), salt + 0.37), t)) / ((1.0 - t).powi(2) + t * t).sqrt()
    }

    /// A block's own chance, -0.5 to 0.5.
    fn grit(&self, x: f32, z: f32) -> f32 {
        (hash2(x.floor() as i32, z.floor() as i32, 0x9417) % 1000) as f32 / 1000.0 - 0.5
    }

    /// How much of an island a place in a river is, 0 to 1: here and there
    /// along it, long as the river runs, off its middle.
    /// (They grow with it up to some eighty blocks; past that there are more
    /// of them, further from its middle.)
    fn isle(&self, river: u32, s: f32, u: f32, half: f32, gentle: f32, level: bool) -> f32 {
        if half < 3.5 || !level {
            return 0.0;
        }
        let (u, spread) = if half > 40.0 { (u * half / 40.0, half / 40.0) } else { (u, 1.0) };
        let half = half.min(40.0);
        let every = 9.0 * half;
        let n = (s / every).floor();
        let draw = |salt: u64| (hash2(n as i32, river as i32, self.net.style.seed ^ salt) % 1000) as f32 / 1000.0;
        if draw(0x15e) > self.net.style.islands * gentle {
            return 0.0;
        }
        let along = (s - (n + 0.35 + 0.3 * draw(0x25e)) * every) / (half * (1.5 + 1.2 * draw(0x35e)));
        let across = (u - 0.5 * (draw(0x45e) - 0.5) * (2.4 * spread - 1.4)) / (0.3 + 0.12 * draw(0x55e));
        let bend = 0.35 * self.noise(s, u * half, 5.0, 6.6);
        ease(1.1, 0.6, along * along + across * across + bend)
    }

    /// How wide the beach of a river laid by hand is at a place: a bar inside
    /// each bend, wider as it turns more, none outside it, and here and there
    /// a patch where it runs straight. 0 or less: none.
    fn beach(&self, x: f32, z: f32, half: f32, sharp: f32, out_side: bool) -> f32 {
        let wild = self.net.style.beach;
        let patch = self.noise(x, z, 26.0, 4.0);
        let bar = if out_side { 0.0 } else { ease(0.12, 0.7, sharp) * (2.0 + 0.6 * half.min(12.0) + 0.16 * (half - 12.0).max(0.0)) * (1.0 + 0.7 * self.noise(x, z, 11.0, 2.9)) };
        let straight = (9.0 * (patch - 0.2)).min(2.5 + 0.2 * half) + wild * (1.0 + 1.6 * patch);
        bar + straight * if out_side { 1.0 - ease(0.1, 0.5, sharp) } else { 1.0 }
    }

    /// Its beaches' soil: sand, with patches of gravel, more down a slope.
    fn gravelly(&self, x: f32, z: f32, gentle: f32) -> Soil {
        if self.noise(x, z, 8.0, 1.9) + 0.35 * self.grit(x, z) > mix(-0.2, 0.12, ease(0.4, 0.8, gentle)) { Soil::Gravel } else { Soil::Sand }
    }

    fn raw(&self, x: f32, z: f32, ground: f32, wet: Option<f32>) -> Raw {
        let style = &self.net.style;
        let mut out = Raw { h: ground, water: DRY, old: false, soil: Soil::Kept, near: 0.0, river: u32::MAX, s: 0.0 };
        let sea = style.sea.map(|s| s.round() as i32);
        // What water is there without the rivers.
        if let Some(w) = wet {
            (out.water, out.old) = (w.round() as i16, true);
        } else if let Some(s) = sea
            && top(ground) < s
        {
            (out.water, out.old) = (s as i16, true);
        } else if let Some(l) = self.net.lakes.iter().filter(|l| l.holds(x, z) && top(ground) < l.level as i32).max_by_key(|l| l.level) {
            out.water = l.level;
            out.near = 1.0;
            let shallow = l.level as f32 - ground;
            out.soil = if shallow < 2.5 + 1.5 * self.noise(x, z, 14.0, 3.0) { Soil::Sand } else { Soil::Mud };
        }
        let Some(list) = self.bins.get(&((x / BIN).floor() as i32, (z / BIN).floor() as i32)) else { return out };
        let standing = out.water;
        // How deep in a river's water, the deepest of them all.
        let mut inside = f32::MIN;
        let mut ceiling = f32::MAX;
        let mut dike = f32::MIN;
        let mut bank = Soil::Kept;
        let mut rim = f32::MIN;
        let mut k = 0;
        while k < list.len() {
            let id = list[k].0;
            // The place of this river nearest the column.
            let knots = &self.net.rivers[id as usize].knots;
            let (mut best, mut at, mut t) = (f32::MAX, 0usize, 0.0f32);
            // (By hand, that whose water the column is deepest in, or out of
            // it whose edge is nearest: where it narrows sharply, as at the
            // end of a pond, the nearest of its line may be far narrower than
            // the water there, and its bed stood up in a spike.)
            let mut out_of = f32::MAX;
            while k < list.len() && list[k].0 == id {
                let i = list[k].1 as usize;
                let (a, b) = (&knots[i], &knots[i + 1]);
                let (ux, uz, px, pz) = (b.x - a.x, b.z - a.z, x - a.x, z - a.z);
                let u = ((px * ux + pz * uz) / (ux * ux + uz * uz).max(1e-6)).clamp(0.0, 1.0);
                let (ex, ez) = (px - u * ux, pz - u * uz);
                let e = ex * ex + ez * ez;
                let off = if style.by_hand {
                    let (d, half) = (e.sqrt(), mix(a.half, b.half, u));
                    if d < half { d / half - 1.0 } else { d - half }
                } else {
                    e
                };
                if off < out_of {
                    (out_of, best, at, t) = (off, e, i, u);
                }
                k += 1;
            }
            let (a, b) = (&knots[at], &knots[at + 1]);
            let d = best.sqrt();
            let of = |f: fn(&Knot) -> f32| mix(f(a), f(b), t);
            let (mut half, depth, gentle, under, braids) = (of(|k| k.half), of(|k| k.depth), of(|k| k.gentle), of(|k| k.under), of(|k| k.braids));
            let valley = 2.0 + style.valley * gentle * (4.0 + 2.6 * half);
            if d > 1.2 * half + valley + REACH {
                continue;
            }
            let s = of(|k| k.s);
            // What its noises are sized by: its own width, but at its ends,
            // where that changes so fast that each column would have a noise
            // of its own, its bed and its shore broken up.
            let ragged = of(|k| k.ragged);
            let broadly = if style.by_hand { mix(half, 0.5 * style.width, ragged) } else { half };
            // Its edges are never quite straight.
            if !style.built {
                let mut by = 1.0 + 0.16 * self.sized(style.by_hand, x, z, (2.6 * broadly).max(9.0), 0.3);
                if ragged > 0.0 {
                    by += ragged * (0.62 * self.sized(style.by_hand, x, z, (1.1 * broadly).max(7.0), 12.7) + 0.24 * self.sized(style.by_hand, x, z, (0.45 * broadly).max(5.0), 15.1));
                }
                // (Nor smooth, however wide it is.)
                let coves = if style.by_hand { 2.4 * ease(9.0, 24.0, half) * self.noise(x, z, 19.0, 10.3) } else { 0.0 };
                half = (half * by + coves).max(0.9);
            }
            // Outside of the bend positive.
            let left = (b.z - a.z) * (x - a.x) - (b.x - a.x) * (z - a.z) > 0.0;
            let bend = of(|k| k.bend);
            let out_side = left != (bend > 0.0);
            let sharp = bend.abs();
            // The steps of its water, not straight across either.
            let shift = if style.built { 0.0 } else { 0.5 * (half.min(8.0) + if style.by_hand { 0.3 * (half - 8.0).max(0.0) } else { 0.0 }) * self.sized(style.by_hand, x, z, (2.0 * if style.by_hand { broadly } else { half }).max(8.0), 7.1) };
            // (By hand they are tongues, further down in the middle, and
            // wavy: never a line from bank to bank. The waves are gentler
            // than one block along for one across, or pieces of the higher
            // water would stand alone in the lower.)
            let shift = if style.by_hand && !style.built {
                let v = (d / half).min(1.0);
                shift + half.min(60.0) * 0.4 * (v * v - 0.4) + 1.6 * self.noise(x, z, 14.0, 18.3) * ease(3.0, 10.0, half) + 15.0 * self.noise(x, z, 52.0, 21.7) * ease(9.0, 28.0, half)
            } else {
                shift
            };
            let gap = (b.s - a.s).max(0.5);
            let mut mean = s;
            let j = if style.by_hand && !style.built {
                // (How far along it is, by all of the course round it: by the
                // nearest of it alone, that jumps inside a bend tighter than
                // the river is wide, and its water with it.)
                let reach = (0.5 * half).max(1.5 * gap);
                let stride = ((0.2 * half / gap).max(1.0) as usize + 1).next_power_of_two() / 2;
                let stride = stride.max(1);
                let (mut sum, mut weight) = (0.0f32, 0.0f32);
                let mut take = |k: usize| {
                    let q = &knots[k];
                    let away = ((q.x - x).powi(2) + (q.z - z).powi(2) - best).max(0.0) / (reach * reach);
                    if away < 12.0 {
                        let w = (-away).exp();
                        (sum, weight) = (sum + w * q.s, weight + w);
                    }
                    (q.s - s).abs() < 4.0 * half + 2.0 * gap
                };
                let first = at / stride * stride;
                let mut k = first;
                while take(k) && k >= stride {
                    k -= stride;
                }
                k = first + stride;
                while k < knots.len() && take(k) {
                    k += stride;
                }
                mean = if weight > 1e-6 { sum / weight } else { s };
                knots.partition_point(|q| q.s < mean + shift).min(knots.len() - 1)
            } else {
                ((at as f32 + t + shift / gap).round().max(0.0) as usize).min(knots.len() - 1)
            };
            let level = knots[j].level;
            let l = level as f32;
            let u = d / half * if out_side { 1.0 } else { -1.0 };
            if u.abs() < 1.0 {
                // (By hand, where it is wide, the deepest of it wanders from
                // side to side, and its bed has shoals and holes.)
                let broad = if style.by_hand && !style.built { ease(7.0, 22.0, half) } else { 0.0 };
                let wander = if broad > 0.0 { broad * 0.75 * self.sized(style.by_hand, mean, 31.0 * id as f32, 90.0 + 2.0 * half, 13.9) * if bend > 0.0 { -1.0 } else { 1.0 } } else { 0.0 };
                let c = (0.5 * sharp + wander).clamp(-0.6, 0.7);
                let (v, p) = if u > c { ((u - c) / (1.0 - c), 2.4 + 2.2 * sharp) } else { ((c - u) / (1.0 + c), 2.4 - 1.1 * sharp) };
                let mut deep = depth * (1.0 - v.powf(p));
                if braids > 0.02 {
                    // Bars, long along the river.
                    let bar = self.noise.fbm((s / (4.5 * half)) as f64, (u * 1.7 + id as f32 * 5.0) as f64, 2, 2.0, 0.5) as f32;
                    let up = ease(0.32 - 0.42 * braids, 0.55 - 0.42 * braids, bar);
                    deep = mix(deep, -0.7 * (1.0 - u * u), up);
                }
                // Pools and shallows.
                deep *= 1.0 + 0.22 * self.sized(style.by_hand, x, z, 5.0 * if style.by_hand { broadly } else { half }, 2.2);
                if broad > 0.0 {
                    deep *= 1.0 + broad * (0.42 * self.noise(x, z, 46.0, 11.3) + 0.3 * self.noise(x, z, 15.0, 14.2));
                }
                let fen = of(|k| k.fen);
                if fen > 0.0 {
                    // Pools between tufts of ground.
                    let tuft = ease(0.02, 0.22, self.noise(x, z, 8.5, 16.4) + 0.5 * self.noise(x, z, 3.5, 17.7) - 0.12 * (1.0 - u.abs()));
                    deep = mix(deep, mix(deep.min(1.9), -0.9, tuft), fen);
                }
                let isle = if style.islands > 0.0 && under <= 0.0 { self.isle(id, s, u, half, gentle, of(|k| k.level as f32) == l) } else { 0.0 };
                if style.built {
                    deep = depth;
                } else if isle > 0.0 {
                    deep = mix(deep, -1.1, isle);
                }
                // By hand, water right up to the grass where there is no beach.
                let shoal = style.by_hand && !style.built && braids <= 0.02 && isle <= 0.0 && fen < 0.3 && deep < 1.2;
                let beach = if shoal { self.beach(x, z, half, sharp, out_side) } else { 0.0 };
                if shoal && beach < 0.7 {
                    deep = deep.max(mix(1.0, 1.7, if out_side { sharp } else { 0.0 }));
                }
                let bed = l - deep;
                let energy = 1.0 - gentle;
                let boulder = !style.built && energy > 0.45 && under <= 0.0 && hash2(x.floor() as i32, z.floor() as i32, 0xb0b1) % 1000 < (26.0 * energy * ease(0.02, 0.3, self.noise(x, z, 13.0, 8.3))) as u32;
                let grain = self.noise(x, z, 9.0, 1.7);
                let soil = if boulder {
                    Soil::Rock
                } else if style.built {
                    Soil::Gravel
                } else if isle > 0.8 || fen >= 0.3 && deep < 0.5 {
                    Soil::Kept
                } else if fen >= 0.3 {
                    Soil::Mud
                } else if isle > 0.3 {
                    if grain + self.grit(x, z) > 0.1 { Soil::Gravel } else { Soil::Sand }
                } else if shoal && beach >= 0.7 {
                    self.gravelly(x, z, gentle)
                } else if energy + 0.3 * grain > 0.75 {
                    if grain > 0.15 { Soil::Rock } else { Soil::Gravel }
                } else if sharp > 0.25 && !out_side {
                    if grain + self.grit(x, z) > 0.3 { Soil::Gravel } else { Soil::Sand }
                } else if gentle > 0.85 && deep > 0.75 * depth && grain > 0.12 {
                    Soil::Mud
                } else if gentle + 0.8 * grain > 0.95 {
                    Soil::Sand
                } else {
                    Soil::Gravel
                };
                let score = 1.0 - u.abs();
                let bed = match (boulder, style.by_hand) {
                    (false, _) => bed,
                    (true, false) => l + (hash2(x.floor() as i32, z.floor() as i32, 7) % 2) as f32,
                    // (Never a pillar: it stays at the bottom of deep water.)
                    (true, true) => (bed + 1.0).min(l + (hash2(x.floor() as i32, z.floor() as i32, 7) % 2) as f32),
                };
                // Under water there already the channel fades into its floor.
                let bed = if under > 0.0 && standing != DRY { mix(bed, ground, under).min(ground) } else { bed };
                if under > 0.0 && out.water == standing && standing != DRY {
                    out.h = out.h.min(bed);
                    if bed < ground - 0.3 {
                        out.soil = if gentle > 0.6 { Soil::Sand } else { Soil::Gravel };
                    }
                    out.near = 1.0;
                    // (Water of this river, where it falls out of a lake.)
                    if out.river == u32::MAX && standing >= level {
                        (out.river, out.s) = (id, s);
                    }
                } else if score > inside {
                    let inside_none = inside == f32::MIN;
                    inside = score;
                    // The deeper of two beds where rivers meet.
                    out.h = if inside_none { bed } else { bed.min(out.h) };
                    out.soil = soil;
                    out.near = 1.0;
                    (out.river, out.s) = (id, s);
                    out.water = if top(out.h) < level as i32 { level } else { DRY };
                    out.old = false;
                } else if inside > f32::MIN {
                    out.h = out.h.min(bed);
                    if out.water == DRY && top(out.h) < level as i32 {
                        out.water = level;
                    }
                }
            } else {
                if under > 0.6 {
                    continue;
                }
                // Beside it: a beach on the inside of a bend, a cut bank on
                // the outside, the floor of its valley, then its slopes.
                let e = d - half;
                if style.built && e < 1.45 {
                    rim = rim.max(l + 1.0);
                }
                // (On a plain the grass comes down to the water on both.)
                let first = if out_side { mix(0.35, mix(1.6, 0.6, gentle), sharp) } else { mix(0.35, 0.1, sharp) };
                let cut = style.by_hand && out_side && sharp > 0.2;
                let shore = if cut { 2.5 * sharp * e } else { (first * e).min(mix(1.0, mix(2.2, 1.2, gentle), if out_side { sharp } else { 0.0 })) };
                let flat = valley * (1.0 + 0.5 * self.noise(x, z, 30.0, 5.0)) * if out_side { mix(1.0, 0.35, sharp) } else { mix(1.0, 1.4, sharp) };
                let past = (e - flat).max(0.0);
                let steep = mix(1.5, 0.42, gentle) * (1.0 + 0.35 * self.noise(x, z, 18.0, 9.0));
                let far = (past / REACH).min(1.0);
                // (Beside a fall, down a slope.)
                let base = mix(l, of(|k| k.floor).max(l), ease(0.5, 6.0, e));
                let up = base + shore + 0.045 * e.min(flat) + steep * past * (1.0 + past / 26.0) + 400.0 * far.powi(6);
                if up < ceiling {
                    ceiling = up;
                    // A beach: whole by the water, its far edge frayed, sand
                    // and gravel mixed. Bare earth only in patches, where a
                    // true bend eats into its bank.
                    let by_hand = style.by_hand && !style.built;
                    let beach = if by_hand { self.beach(x, z, half, sharp, out_side) } else { (if out_side { 0.0 } else { sharp * (1.2 + 0.45 * half.min(12.0)) }) + 9.0 * (self.noise(x, z, 34.0, 4.0) - 0.08) * (1.0 - 0.8 * if out_side { sharp } else { 0.0 }) + 2.4 * self.noise(x, z, 7.0, 4.4) + style.beach };
                    let grit = self.grit(x, z);
                    bank = if by_hand && e < beach + 0.8 * grit {
                        self.gravelly(x, z, gentle)
                    } else if cut && e < 1.0 + 1.6 * sharp && self.noise(x, z, 9.0, 3.3) + 0.5 * grit > 0.05 {
                        Soil::Earth
                    } else if by_hand && gentle > 0.5 {
                        Soil::Kept
                    } else if !by_hand && e < beach && 0.5 + grit > ease(0.3, 1.1, e / beach) {
                        let grain = self.noise(x, z, 6.0, 1.9) + grit;
                        if grain > mix(-0.35, 0.3, ease(0.4, 0.8, gentle)) { Soil::Gravel } else { Soil::Sand }
                    } else if out_side && gentle > 0.5 && sharp > 0.55 && e < 4.5 * (self.noise(x, z, 6.0, 3.3) + 0.4 * grit) {
                        Soil::Earth
                    } else if out_side && gentle <= 0.5 && sharp > 0.45 && e < 3.5 || gentle < 0.35 && past > 0.0 && ground - up > 3.0 && self.noise(x, z, 12.0, 6.0) > -0.15 {
                        Soil::Rock
                    } else {
                        Soil::Kept
                    };
                }
                dike = dike.max(l + 0.1 - 0.5 * (e - 2.0).max(0.0));
                out.near = out.near.max(1.0 - ease(0.0, valley + 6.0, e));
            }
        }
        if inside == f32::MIN && standing == DRY {
            if ceiling < f32::MAX {
                // Its valley leaves a lake's shore standing.
                for l in &self.net.lakes {
                    if [(4.0, 0.0), (-4.0, 0.0), (0.0, 4.0), (0.0, -4.0)].iter().any(|o| l.holds(x + o.0, z + o.1)) {
                        ceiling = ceiling.max(l.level as f32 + 0.6);
                    }
                }
                // The lower of the two, their meeting rounded.
                let soft = 2.5;
                let t = (0.5 + 0.5 * (ceiling - ground) / soft).clamp(0.0, 1.0);
                let h = mix(ceiling, ground, t) - soft * t * (1.0 - t);
                let h = if ceiling >= ground + soft { ground } else { h };
                if h < ground - 0.15 || bank == Soil::Sand || bank == Soil::Gravel {
                    out.soil = if ground - h > 0.15 || dike > ground - 0.4 || ground < ceiling + 1.5 { bank } else { Soil::Kept };
                }
                out.h = h;
            }
            if dike > out.h {
                out.h = dike;
            }
            // Dug under the sea's level beside it: still dry land.
            if let Some(s) = sea
                && out.h < ground
            {
                out.h = out.h.max((s as f32).min(ground));
            }
            if rim > f32::MIN {
                (out.h, out.soil) = (rim, Soil::Rock);
            }
        }
        out
    }
}

/// Lay rivers over part of a relief: columns (`i0`, `j0`) on, `w` by `d`.
/// The relief is best known two samples around it, or to its own edges.
pub fn lay(bed: &Bed, land: &Relief, (i0, j0, w, d): (usize, usize, usize, usize)) -> Vec<Column> {
    let (a, b) = (i0.saturating_sub(2), j0.saturating_sub(2));
    let (e, f) = ((i0 + w + 2).min(land.w), (j0 + d + 2).min(land.d));
    let (rw, rd) = (e - a, f - b);
    let mut raw: Vec<Raw> = (0..rd)
        .into_par_iter()
        .flat_map_iter(|j| {
            (0..rw).map(move |i| {
                let c = (b + j) * land.w + a + i;
                let (x, z) = (land.x0 + (a + i) as f32 * land.step, land.z0 + (b + j) as f32 * land.step);
                let wet = land.water.get(c).copied().filter(|l| !l.is_nan() && *l > land.h[c] + 0.3);
                let mut r = bed.raw(x, z, land.h[c], wet);
                // As finely as maps keep heights: half a hair more or less
                // is a block of ground, and a leak.
                if r.h != land.h[c] {
                    r.h = (r.h * 256.0).round() / 256.0;
                }
                if !r.old && r.water != DRY && top(r.h) >= r.water as i32 {
                    r.water = DRY;
                }
                r
            })
        })
        .collect();
    if bed.net.style.by_hand && land.step == 1.0 {
        // No lone column stands more than a block over the bed round it.
        let tall: Vec<(usize, f32)> = (0..raw.len())
            .into_par_iter()
            .filter_map(|c| {
                let (i, j) = (c % rw, c / rw);
                if raw[c].water == DRY || raw[c].old || i == 0 || j == 0 || i + 1 == rw || j + 1 == rd {
                    return None;
                }
                let round = [c - rw - 1, c - rw, c - rw + 1, c - 1, c + 1, c + rw - 1, c + rw, c + rw + 1].iter().map(|&o| raw[o].h).fold(f32::MIN, f32::max);
                (raw[c].h > round + 1.0).then_some((c, round + 1.0))
            })
            .collect();
        tall.iter().for_each(|&(c, h)| raw[c].h = h);
    }
    let sides = |c: usize| {
        let (i, j) = (c % rw, c / rw);
        [(i > 0).then(|| c - 1), (i + 1 < rw).then_some(c + 1), (j > 0).then(|| c - rw), (j + 1 < rd).then_some(c + rw)].into_iter().flatten()
    };
    // Water held back from lower water that is not its own.
    let sill: Vec<bool> = (0..raw.len())
        .map(|c| {
            let r = &raw[c];
            r.water != DRY && !r.old && sides(c).any(|o| {
                let o = &raw[o];
                o.water != DRY && (o.water < r.water - 1 && !(o.river == r.river && r.river != u32::MAX && (o.s - r.s).abs() < 12.0) || o.old && o.water > r.water)
            })
        })
        .collect();
    let mut out = Vec::with_capacity(w * d);
    for j in j0 - b..j0 - b + d {
        for i in i0 - a..i0 - a + w {
            let c = j * rw + i;
            let r = &raw[c];
            let mut col = Column { h: r.h, water: if r.old { DRY } else { r.water }, soil: r.soil, falls: false, near: r.near };
            if sill[c] {
                col.water = DRY;
                col.h = r.water as f32;
                col.soil = Soil::Rock;
            }
            if r.water == DRY || sill[c] {
                let most = sides(c).filter(|&o| raw[o].water != DRY && !sill[o]).map(|o| raw[o].water).max();
                if let Some(m) = most
                    && top(col.h) < m as i32
                {
                    col.h = m as f32;
                }
            }
            if col.water != DRY {
                col.falls = (-2i32..=2).any(|v| {
                    (-2i32..=2).any(|u| {
                        let (i, j) = (i as i32 + u, j as i32 + v);
                        i >= 0 && j >= 0 && (i as usize) < rw && (j as usize) < rd && {
                            let o = &raw[j as usize * rw + i as usize];
                            o.water != DRY && o.water != r.water
                        }
                    })
                });
            }
            out.push(col);
        }
    }
    out
}
