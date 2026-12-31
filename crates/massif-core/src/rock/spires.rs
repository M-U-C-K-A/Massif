//! Spikes the weather left standing: not shards like those that burst out of
//! the ground (see [`super::burst`]). Columns, packed side by side, each cut
//! flat, higher toward the middle, as basalt has them; slender needles of a
//! few blocks for tens of height, some under a cap, on a broken slope, as
//! sandstone; blunt, fluted fangs, as granite.
//! All of them stand near upright on a foot that spreads, in a slope of their
//! own rubble, whatever they are made of.

use super::boulder::{RockRecipe, Shape, TURN, beds};
use super::split::Draw;
use super::weather::{Lattice, Mass};
use crate::caves::noise::hash3;
use rayon::prelude::*;

/// How the spikes of a stone stand.
struct Habit {
    /// The half-width of its foot, a share of its height.
    slim: f32,
    /// How wide the shaft stays to the top, how fast it narrows, and how
    /// blunt its end is.
    shaft: f32,
    taper: f32,
    blunt: f32,
    /// How deep its flutes and its soft beds are, and how rough it is.
    flutes: f32,
    pinch: f32,
    rough: f32,
}

fn habit(s: Shape) -> Habit {
    let h = |slim, shaft, taper, blunt, flutes, pinch, rough| Habit { slim, shaft, taper, blunt, flutes, pinch, rough };
    match s {
        Shape::Columns => h(0.13, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0),
        Shape::Needles => h(0.06, 0.24, 1.0, 0.0, 0.0, 0.22, 0.06),
        Shape::Blunt => h(0.16, 0.20, 0.95, 0.55, 0.13, 0.08, 0.45),
    }
}

fn shape(r: &RockRecipe) -> Shape {
    r.shape.unwrap_or(r.material.shape())
}

/// One of them: its foot, how far its top is aside, its height, the
/// half-width of its foot, how far round it is turned.
struct Spire {
    at: [f32; 2],
    aside: [f32; 2],
    tall: f32,
    wide: f32,
    turn: f32,
    sides: Vec<f32>,
    /// How high it is broken off.
    cut: f32,
    /// The half-width of the hard bed it still wears as a cap; 0, none.
    cap: f32,
}

/// How tall a cap is, of a needle of a height.
fn cap_of(tall: f32) -> f32 {
    (tall * 0.05).clamp(1.0, 2.0)
}

impl Spire {
    /// Where `x`, `z` is from its axis at height `y`.
    fn off_axis(&self, x: f32, y: f32, z: f32) -> [f32; 2] {
        let t = (y / self.tall).max(0.0);
        [x - self.at[0] - self.aside[0] * t, z - self.at[1] - self.aside[1] * t]
    }

    /// How far out of its axis `q` is, through its flat sides.
    fn out(&self, q: [f32; 2]) -> f32 {
        let n = self.sides.len() as f32;
        self.sides.iter().enumerate().map(|(k, far)| {
            let a = self.turn + k as f32 / n * std::f32::consts::TAU;
            (q[0] * a.cos() + q[1] * a.sin()) / far
        }).fold(0.0, f32::max)
    }
}

/// Where they stand: the great one in the middle, the others round it, lower
/// the later they come.
fn stand(r: &RockRecipe, d: &Draw) -> Vec<Spire> {
    let half = r.width * 0.5;
    let few = 3 + (r.width * 0.11) as usize;
    let count = if r.spikes > 0 { r.spikes as usize } else { few }.clamp(1, 14);
    let round = d.f() * TURN;
    let slim = habit(shape(r)).slim;
    let one = |at: [f32; 2], tall: f32, room: f32, way: f32, lean: f32| {
        let wide = (tall * slim * d.between(0.75, 1.3) + 0.9).min(room).max(1.3);
        let n = 5 + (d.f() * 2.99) as usize;
        Spire { at, aside: [way.cos() * lean, way.sin() * lean], tall, wide, turn: d.f() * TURN, sides: (0..n).map(|_| d.between(0.78, 1.08)).collect(), cut: f32::MAX, cap: 0.0 }
    };
    let mut all = vec![one([0.0; 2], r.height, half * if count == 1 { 0.9 } else { 0.45 }, round, r.height * d.between(0.0, 0.05))];
    let main = all[0].wide;
    for k in 1..count {
        let a = round + std::f32::consts::PI + k as f32 * 2.4 + d.off(0.4);
        // Heights far apart, and one in four that leans, one in four broken.
        let share = (0.76 / (1.0 + 0.26 * (k as f32 - 1.0)) * d.between(0.62, 1.15)).max(0.12);
        let whole = (r.height * share).max(2.0);
        let (leans, breaks) = (d.f() < 0.25, d.f() < 0.25);
        let lean = whole * if leans { d.between(0.16, 0.30) } else { d.between(0.0, 0.05) };
        let wide = whole * slim + 0.9;
        // Near enough to share a foot, the low ones farther out.
        let far = (main * 0.9 + wide * d.between(0.7, 1.3) + (half - main) * (1.0 - share) * d.between(0.2, 0.8)).min((half - wide).max(0.0));
        let mut s = one([a.cos() * far, a.sin() * far], whole, half * 0.45, a, lean);
        if breaks {
            s.cut = whole * d.between(0.45, 0.75);
        }
        all.push(s);
    }
    all
}

/// Where needles stand: many, of heights far apart, spread over the whole
/// width. Some lean, some are broken off, some have kept a cap, and some have
/// a lower one that leaves their own foot.
fn slender(r: &RockRecipe, d: &Draw) -> Vec<Spire> {
    let half = r.width * 0.5;
    let count = if r.spikes > 0 { r.spikes as usize } else { (2.0 + r.width * 0.24) as usize }.clamp(1, 14);
    let slim = habit(Shape::Needles).slim;
    let one = |at: [f32; 2], tall: f32, way: f32, lean: f32| {
        let wide = (tall * slim * d.between(0.85, 1.12)).max(1.05);
        let n = 6 + (d.f() * 2.99) as usize;
        let cap = if d.f() < 0.34 && tall > 9.0 { (wide * 0.5).max(0.85) + d.between(0.8, 1.2) } else { 0.0 };
        Spire { at, aside: [way.cos() * lean, way.sin() * lean], tall, wide, turn: d.f() * TURN, sides: (0..n).map(|_| d.between(0.90, 1.08)).collect(), cut: f32::MAX, cap }
    };
    let round = d.f() * TURN;
    let mut all: Vec<Spire> = Vec::new();
    for k in 0..count {
        let a = round + k as f32 * 2.4 + d.off(0.5);
        let out = if k == 0 { 0.0 } else { (k as f32 / count as f32).sqrt() * d.between(0.8, 1.15) };
        let at = [a.cos(), a.sin()].map(|v| v * (out * half).min((half - 1.5).max(0.0)));
        // The tallest in the middle; round it, tall and low side by side.
        let tall = if k == 0 { r.height } else { (r.height * (1.0 - 0.45 * out.min(1.0)) * d.between(0.35, 1.0)).max(3.0) };
        let lean = tall * if k > 0 && d.f() < 0.3 { d.between(0.10, 0.20) } else { d.between(0.0, 0.03) };
        let mut s = one(at, tall, d.f() * TURN, lean);
        if k > 0 && s.cap == 0.0 && d.f() < 0.25 {
            s.cut = tall * d.between(0.5, 0.8);
        }
        // Joined at the foot, they part higher up.
        if d.f() < 0.45 && count > 1 && tall > 8.0 {
            let (way, low) = (d.f() * TURN, tall * d.between(0.4, 0.75));
            let far = s.wide * d.between(1.0, 1.4);
            let by = one([at[0] + way.cos() * far, at[1] + way.sin() * far], low, way, low * d.between(0.08, 0.16));
            all.push(by);
        }
        all.push(s);
    }
    all
}

/// The rock `r` says, before the weather and the pieces at its foot.
pub(super) fn make(r: &RockRecipe, thick: f32, soft: f32, d: &Draw) -> Mass {
    let needles = shape(r) == Shape::Needles;
    let all = if needles { slender(r, d) } else { stand(r, d) };
    let wide = (r.width * 0.5 + 3.0 + r.width * 0.14).ceil() as i32;
    let root = (3.0 + r.sink * r.height * 0.3).ceil() as i32;
    let mut m = Mass::new([-wide, -root, -wide], [wide as usize * 2, (root + r.height.ceil() as i32 + 2) as usize, wide as usize * 2]);
    let layers = beds(d, [0.0, 1.0, 0.0], -(root as f32), r.height + 2.0, thick, soft);
    let how = habit(shape(r));
    let columns = shape(r) == Shape::Columns;
    let grain = Lattice::new(r.seed ^ 0x7370, 2.7);
    // How wide a column of basalt is.
    let cell = (r.height * 0.05).clamp(1.7, 3.0);
    // The column a place is in: its middle, its number, how near its edge.
    let column = |x: f32, z: f32| {
        let (i, j) = ((x / cell).floor() as i32, (z / cell).floor() as i32);
        let (mut near, mut next, mut best) = (f32::MAX, f32::MAX, ([0.0; 2], 0));
        for a in i - 2..=i + 2 {
            for b in j - 2..=j + 2 {
                let h = hash3(r.seed, a, 11, b);
                let of = |s: u32| (h >> s & 0xffff) as f32 / 65536.0;
                let c = [(a as f32 + 0.5 * (b & 1) as f32 + 0.25 + 0.5 * of(0)) * cell, (b as f32 + 0.25 + 0.5 * of(16)) * cell];
                let far = (c[0] - x).hypot(c[1] - z);
                if far < near {
                    (next, near, best) = (near, far, (c, h));
                } else if far < next {
                    next = far;
                }
            }
        }
        (best.0, best.1, next - near)
    };
    let [nx, _, nz] = m.n;
    // (Those of the packing they share: the same at every height.)
    let shared: Vec<([f32; 2], u64, f32)> = if columns {
        (0..nx * nz).into_par_iter().map(|i| { let p = m.middle(i % nx, 0, i / nx); column(p[0], p[2]) }).collect()
    } else {
        Vec::new()
    };
    // A layer after the other, on every core: none looks at another.
    let layer = nx * nz;
    let [mut rock, mut softs, mut joints] = [&mut m.rock, &mut m.soft, &mut m.joint].map(std::mem::take);
    let mut bed = std::mem::take(&mut m.bed);
    rock.par_chunks_mut(layer).zip(softs.par_chunks_mut(layer)).zip(joints.par_chunks_mut(layer)).zip(bed.par_chunks_mut(layer)).enumerate().for_each(|(y, (((rock, softs), joints), bed))| {
        let high = m.middle(0, y, 0)[1];
        let k = layers.at.partition_point(|&t| t <= high).min(layers.soft.len() - 1);
        let pinch = layers.soft[k];
        // Where the bed starts.
        let foot = if k > 0 { layers.at[k - 1] } else { m.from[1] as f32 };
        for z in 0..nz {
            for x in 0..nx {
                let p = m.middle(x, y, z);
                let (mut full, mut joint, mut give) = (0.0f32, 0.0f32, pinch);
                for (nth, s) in all.iter().enumerate() {
                    // (Broken aslant.)
                    if high > s.tall + 0.5 || high > s.cut + (p[0] - s.at[0]) * 0.5 {
                        continue;
                    }
                    // (A needle leans bed by bed, each in line with itself.)
                    let mut q = s.off_axis(p[0], if needles { foot.max(0.0) } else { high }, p[2]);
                    // Each bed of a needle is a stone of its own: a little
                    // aside of the one under it, a little wider or not.
                    let (mut ledge, mut flare) = (1.0, 0.55 * (1.0 - high / (s.tall * 0.16)).clamp(0.0, 1.0).powi(2));
                    if needles {
                        let h = hash3(r.seed ^ 0x6265, nth as i32, k as i32, 3);
                        let of = |by: u32| (h >> by & 0xffff) as f32 / 32768.0 - 1.0;
                        let aside = 0.24 * s.wide * (1.0 - 1.2 * high.max(0.0) / s.tall).max(0.0);
                        q = [q[0] + aside * of(0), q[1] + aside * of(16)];
                        ledge = 1.0 + 0.17 * of(32);
                        flare = 0.8 * (1.0 - high / (s.tall * 0.3)).clamp(0.0, 1.0).powi(2);
                    }
                    if q[0].hypot(q[1]) > s.wide * 2.2 + cell + s.cap {
                        continue;
                    }
                    if columns {
                        // (Each stands or falls whole: its middle says how
                        // high. Those that stand upright share one packing.)
                        let upright = s.aside[0].hypot(s.aside[1]) < s.tall * 0.08;
                        let (c, h, edge) = if upright { shared[x + nx * z] } else { column(q[0], q[1]) };
                        let c = if upright { [c[0] - s.at[0], c[1] - s.at[1]] } else { c };
                        let luck = (h >> 32 & 0xffff) as f32 / 65536.0;
                        let out = s.out(c) / s.wide;
                        let top = if out < 1.0 {
                            s.tall * (1.0 - 0.70 * out.max(0.0).powf(1.6) - luck * 0.24 * (0.25 + out))
                        } else {
                            // Low ones round its foot.
                            s.tall * 0.20 * (1.9 - out) / 0.9 * (0.3 + luck)
                        };
                        if out < 1.9 && high < (top * 2.0).round() * 0.5 {
                            full = 1.0;
                            joint = joint.max(if edge < 0.35 { 0.8 } else { 0.0 });
                        }
                        continue;
                    }
                    let t = (high / s.tall).clamp(-0.1, 1.0);
                    // A foot that spreads, a long shaft, its end.
                    let shaft = how.shaft + (1.0 - how.shaft) * (1.0 - t).max(0.0).powf(how.taper);
                    let end = if how.blunt > 0.0 { ((1.0 - t) * s.tall / (s.wide * how.blunt)).clamp(0.0, 1.0).sqrt() } else { 1.0 };
                    let mut w = s.wide * shaft * (0.45 + 0.55 * end);
                    // Flutes down it, soft beds round it.
                    let a = q[1].atan2(q[0]);
                    // (A needle is worn there, and nowhere else: it is too thin.)
                    let worn = if needles { 0.6 + 1.2 * r.wear } else { 1.0 };
                    w *= 1.0 - how.pinch * worn * pinch * (t * 5.0).clamp(0.0, 1.0);
                    w *= 1.0 + how.flutes * ((a * 3.0 + s.turn * 5.0).sin() + 0.5 * (a * 7.0 + s.turn).sin()) * (1.0 - 0.5 * t);
                    w = w * ledge + s.wide * flare;
                    w += how.rough * grain.get([p[0], high * 0.45, p[2]]);
                    let mut least = 0.6;
                    if needles {
                        // Never so thin that it parts, but at its very end.
                        least += 0.35 * ((1.0 - t) * s.tall / 3.0).clamp(0.0, 1.0);
                        if s.cap > 0.0 && high > s.tall - cap_of(s.tall) {
                            (least, w) = (s.cap, s.cap + 0.4 * how.rough * grain.get([p[0], 0.0, p[2]]));
                            if s.out(q) < w + 0.3 {
                                give = 1.0;
                            }
                        }
                    }
                    full = full.max(((w.max(least) - s.out(q)) * 1.6 + 0.5).clamp(0.0, 1.0));
                }
                // Needles stand on a slope of what fell, broken in steps and
                // hollows, and thin at its edge.
                if needles && full < 0.5 {
                    // (Steep against each foot, flatter away from it.)
                    let slope = all.iter().map(|s| {
                        let far = ((p[0] - s.at[0]).hypot(p[2] - s.at[1]) - s.wide).max(0.0);
                        let top = (1.2 + 0.16 * s.tall).min(0.6 + 0.2 * r.width) * (0.5 + 0.8 * r.fallen);
                        (top + 0.9) * (-far / (0.8 + 0.42 * top)).exp() - 0.9
                    }).fold(0.0, f32::max);
                    let broken = 1.0 + 0.55 * grain.get([p[0] * 0.8, 40.0, p[2] * 0.8]) + 0.35 * grain.get([p[0] * 1.9, 90.0, p[2] * 1.9]);
                    if slope > 0.0 && high < slope * broken {
                        (full, joint, give) = (1.0, 0.0, 0.0);
                    }
                } else if full < 0.5 && r.fallen > 0.0 {
                    let slope = all.iter().map(|s| {
                        let q = s.off_axis(p[0], 0.0, p[2]);
                        let foot = s.wide * if columns { 1.5 } else { 1.3 };
                        (s.wide * 0.55 - (s.out(q) - foot).max(0.0) * 0.62) * (0.5 + 0.5 * r.fallen)
                    }).fold(0.0, f32::max);
                    let lumps = 1.1 * grain.get([p[0], 40.0, p[2]]) + 0.7 * grain.get([p[0] * 2.1, 90.0, p[2] * 2.1]);
                    if slope > 0.0 && high < slope + lumps {
                        (full, joint) = (1.0, 0.0);
                    }
                }
                let i = x + nx * z;
                (rock[i], softs[i], joints[i], bed[i]) = (full, if columns { 0.0 } else { give }, joint, k as u8);
            }
        }
    });
    (m.rock, m.soft, m.joint, m.bed) = (rock, softs, joints, bed);
    m
}

/// Takes off what sticks out of a face by itself: a few cells with nothing
/// under them. A long ledge, the cap of a needle and the underside of one that
/// leans stay.
pub(super) fn tidy(m: &mut Mass) {
    let [nx, ny, nz] = m.n;
    let mut seen = vec![false; nx * nz];
    for y in 1..ny {
        seen.fill(false);
        for start in 0..nx * nz {
            let hangs = |m: &Mass, c: usize| m.rock[c + nx * nz * y] > 0.5 && m.rock[c + nx * nz * (y - 1)] <= 0.5;
            if seen[start] || !hangs(m, start) {
                continue;
            }
            seen[start] = true;
            let (mut all, mut k) = (vec![start], 0);
            while k < all.len() {
                let (x, z) = (all[k] % nx, all[k] / nx);
                k += 1;
                for (i, j) in [(x.wrapping_sub(1), z), (x + 1, z), (x, z.wrapping_sub(1)), (x, z + 1)] {
                    if i < nx && j < nz && !seen[i + nx * j] && hangs(m, i + nx * j) {
                        seen[i + nx * j] = true;
                        all.push(i + nx * j);
                    }
                }
            }
            if all.len() < 7 {
                all.into_iter().for_each(|c| m.rock[c + nx * nz * y] = 0.0);
            }
        }
    }
}
