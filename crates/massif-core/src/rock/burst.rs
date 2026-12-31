//! Spikes that burst out of the ground: long straight shafts with flat
//! faces, each drawn to a point of one block, fanning out from one place
//! under the ground, with the ground broken and pushed up round them.
//!
//! A shaft is a cone with four to six flat sides along an axis that leans.
//! Each block is asked how far it is out of that axis, in the shaft's own
//! directions, and which side it is nearest: so its edges run its whole
//! length, and each side has a tone of its own, that is seen from afar.

use super::boulder::{Kind, MOST_SPIKES, RockRecipe, TURN};
use super::masonry::{Blocks, EMPTY, FULL, Family, Laid, Palette, hold, pick};
use super::split::Draw;
use super::weather::Lattice;
use super::{V3, cross, dot, unit};
use crate::objects::ObjectDef;

/// Under this half-width a shaft is one block thick, laid along its axis.
const THIN: f32 = 0.66;

/// One spike.
struct Shaft {
    /// Where it comes out of the ground, and which way it points.
    foot: V3,
    way: V3,
    /// How long it is over the ground, and under it.
    long: f32,
    root: f32,
    /// Its half-width where it comes out.
    wide: f32,
    /// How much of the length its point takes: 1 for a straight taper from
    /// the foot, less for a crystal's shaft and its point.
    point: f32,
    /// Its sides: a direction out of it, how far it is, a tone.
    sides: Vec<(V3, f32, f32)>,
}

/// What of a shaft a place is in.
struct Place {
    /// From the foot (0, less in the ground) to the point (1).
    t: f32,
    /// How far out, 1 on the surface.
    out: f32,
    side: usize,
    /// How near an edge between two sides, 1 on it.
    edge: f32,
}

impl Shaft {
    fn new(d: &Draw, foot: V3, way: V3, long: f32, root: f32, wide: f32, point: f32) -> Self {
        let way = unit(way);
        let a = unit(cross(way, if way[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let b = cross(way, a);
        let n = 4 + (d.f() * 2.99) as usize;
        // Turned so that no side is square to the blocks: one that is steps in
        // over its whole width at once, in rings.
        let square = |turn: f32| (0..n).map(|k| {
            let t = turn + k as f32 / n as f32 * std::f32::consts::TAU;
            let out = [0, 1, 2].map(|i| a[i] * t.cos() + b[i] * t.sin());
            out[0].abs().min(out[2].abs())
        }).fold(1.0, f32::min);
        let turn = d.f() * TURN;
        let turn = (0..10).map(|k| turn + k as f32 * 0.16).fold((turn, -1.0), |best, t| if square(t) > best.1 + 0.02 { (t, square(t)) } else { best }).0;
        let sides: Vec<(V3, f32, f32)> = (0..n)
            .map(|k| {
                let t = turn + (k as f32 + d.off(0.2)) / n as f32 * std::f32::consts::TAU;
                let out = [0, 1, 2].map(|i| a[i] * t.cos() + b[i] * t.sin());
                // One side in the light, the next in the shade.
                let tone = 0.46 - 0.34 * out[1] + if k % 2 == 0 { -0.17 } else { 0.17 } + d.off(0.1);
                (out, d.between(0.74, 1.0), tone)
            })
            .collect();
        Shaft { foot, way, long, root, wide, point, sides }
    }

    /// Its half-width at `t` of its length.
    fn width(&self, t: f32) -> f32 {
        if t >= 1.0 {
            0.0
        } else if t > 1.0 - self.point {
            let end = self.wide * (1.0 - 0.25 * (1.0 - self.point));
            end * (1.0 - t) / self.point
        } else {
            self.wide * (1.0 - 0.25 * t.max(-0.4))
        }
    }

    fn at(&self, p: V3) -> Option<Place> {
        let q = [0, 1, 2].map(|k| p[k] - self.foot[k]);
        let s = dot(q, self.way);
        if s < -self.root || s > self.long {
            return None;
        }
        let t = s / self.long;
        let wide = self.width(t);
        let (mut far, mut next, mut side) = (f32::MIN, f32::MIN, 0);
        for (k, (n, r, _)) in self.sides.iter().enumerate() {
            let v = dot(q, *n) / r;
            if v > far {
                (next, far, side) = (far, v, k);
            } else if v > next {
                next = v;
            }
        }
        (far <= wide).then(|| Place { t, out: far / wide.max(1e-3), side, edge: 1.0 - ((far - next) / 1.5).min(1.0) })
    }
}

/// A slab of the ground pushed up: its middle, its three directions (the
/// last out of its top) and half-widths along them.
struct Plate {
    at: V3,
    axes: [V3; 3],
    half: V3,
    /// What lay on it has slid off.
    bare: bool,
}

/// The way `lean` from the upright toward `t` round.
fn aim(t: f32, lean: f32) -> V3 {
    [t.cos() * lean.sin(), lean.cos(), t.sin() * lean.sin()]
}

/// The block that ends a point, where the game has one.
fn cap(face: &str) -> Option<&'static str> {
    if face.contains("amethyst") {
        Some("minecraft:amethyst_cluster[facing=up,waterlogged=false]")
    } else if face.contains("sandstone") || face.contains("calcite") {
        Some("minecraft:pointed_dripstone[thickness=tip,vertical_direction=up,waterlogged=false]")
    } else if face.contains("andesite") || face.contains("stone") {
        Some("minecraft:andesite_wall")
    } else {
        None
    }
}

/// The burst `r` says, of a sane size. One larger than [`MOST_SPIKES`] is that
/// one drawn larger, each spike as slender as it was.
pub(super) fn make(r: &RockRecipe, pal: &Palette, name: &str) -> ObjectDef {
    let full = r;
    let by = (r.width.max(r.height) / MOST_SPIKES).max(1.0);
    let r = &RockRecipe { width: r.width / by, height: r.height / by, ..r.clone() };
    let d = Draw::new(r.seed, 0x6275 + r.kind as u64);
    let (h, half) = (r.height, r.width * 0.5);
    let point = match r.kind {
        Kind::Crystals => 0.26,
        _ => 1.0,
    };
    let thick = if r.kind == Kind::Crystals { 0.085 } else { 0.108 };
    let wide = |long: f32| (long * thick + 0.5).clamp(0.9, 8.0);
    let main = wide(h);
    // Where they all come from, under the ground.
    let heart = main * 1.7 + 1.0 + r.sink * h * 0.3;
    // (Drawn whether it is used or not: with more spikes asked for, the first
    // ones stay as they were.)
    let few = ((5.0 + r.width * 0.12 + d.f() * 2.0) as usize).min(1 + r.width as usize / 4);
    let count = if r.spikes > 0 { r.spikes as usize } else { few }.clamp(1, 14);
    let mut shafts = Vec::new();
    let round = d.f() * TURN;
    // The great one; the others most on the side it leans from.
    let lean = d.between(0.10, 0.33).min((half * 0.85 / h).atan());
    let way = aim(round, lean);
    let foot = |way: V3| [way[0] / way[1] * heart, 0.0, way[2] / way[1] * heart];
    let deep = |foot: V3, wide: f32| heart.max(foot[0].hypot(foot[2]) * 0.6 + wide + 2.0);
    let k = foot(way);
    shafts.push(Shaft::new(&d, k, way, h / way[1], deep(k, main), main, point));
    for k in 1..count {
        // (The golden angle: no two side by side.)
        let t = round + std::f32::consts::PI + k as f32 * 2.4 + d.off(0.35);
        let share = (0.78 / (1.0 + 0.20 * (k as f32 - 1.0)) * d.between(0.78, 1.12)).max(0.16);
        let lean = 0.44 + 0.52 * (1.0 - share / 0.85).clamp(0.0, 1.0) * d.between(0.75, 1.1);
        let way = aim(t, lean);
        let at = foot(way);
        let room = (half - at[0].hypot(at[2])).max(1.5) / lean.sin();
        let long = (h * share).min(room).max(2.5);
        let wide = wide(long).min(main * 0.85);
        shafts.push(Shaft::new(&d, at, way, long, deep(at, wide), wide, point));
    }
    let rim = shafts.iter().take(6).map(|s| s.foot[0].hypot(s.foot[2])).fold(0.0, f32::max).max(main) + 1.0;
    // Splinters, smaller the farther they came up.
    let more = (r.fallen * (r.width * 0.32 - 3.0).max(0.0)) as usize;
    for k in 0..more {
        let t = round + 1.1 + k as f32 * 2.4 + d.off(0.6);
        let out = rim * d.between(0.75, 1.0) + (half - rim).max(1.0) * d.f().powf(1.5) * 0.8;
        let near = 1.0 - ((out - rim) / (half - rim).max(1.0)).clamp(0.0, 1.0);
        let long = (h * 0.16 * (0.25 + 0.75 * near) * d.between(0.7, 1.2)).clamp(6.0, 13.0).min((half - out + 2.0).max(3.0));
        // (Square on a block, so that it narrows evenly.)
        let at = [(t.cos() * out).floor() + 0.5, 0.0, (t.sin() * out).floor() + 0.5];
        shafts.push(Shaft::new(&d, at, aim(t + d.off(0.5), d.between(0.05, 0.42)), long, out * 0.6 + 3.0, (long * 0.17 + 0.9).min(3.0), point.max(0.7)));
    }
    // Slabs of the ground, hinged at their outer end and leaning back from
    // what came up between them.
    let mut plates = Vec::new();
    let slabs = if h < 16.0 { 0 } else { (r.fallen * (3.0 + rim * 0.55)) as usize };
    for k in 0..slabs {
        let t = round + (k as f32 + d.off(0.4)) / slabs as f32 * std::f32::consts::TAU;
        let tilt = d.between(0.55, 1.12);
        let size = (main * d.between(0.4, 0.8)).clamp(1.5, 5.0);
        let edge = [-t.sin(), 0.0, t.cos()];
        let top = aim(t, tilt);
        let up = cross(top, edge);
        let up = if up[1] < 0.0 { up.map(|v| -v) } else { up };
        let out = (rim + size * d.between(0.8, 2.2)).min(half);
        plates.push(Plate { at: [t.cos() * out, size * tilt.sin() * 0.55, t.sin() * out], axes: [up, edge, top], half: [size + 1.5, size * d.between(0.5, 0.9), d.between(0.7, 0.85)], bare: d.f() < 0.75 });
    }

    if by > 1.0 {
        for s in &mut shafts {
            s.foot = s.foot.map(|v| v * by);
            (s.long, s.root, s.wide) = (s.long * by, s.root * by, s.wide * by);
        }
        for q in &mut plates {
            (q.at, q.half) = (q.at.map(|v| v * by), q.half.map(|v| v * by));
        }
    }
    let (r, h, half) = (full, full.height, full.width * 0.5);

    // The box, no wider than what was asked but for the slant of a point.
    let side = (half * 1.2 + 2.0).ceil() as i32;
    let low = shafts.iter().map(|s| s.root).fold(3.0, f32::max).min(24.0 * by).ceil() as i32 + 1;
    let from = [-side, -low, -side];
    let n = [side * 2 + 1, low + h.ceil() as i32 + 3, side * 2 + 1];
    let mut b = Blocks { n, shape: vec![EMPTY; (n[0] * n[1] * n[2]) as usize] };
    let mut out = Laid { n, palette: vec!["minecraft:air".into()], blocks: vec![0; b.shape.len()] };
    let grain = Lattice::new(r.seed ^ 0x6772, 3.1);
    let family = |f: &Family, out: &mut Laid| out.name(f.block.clone());
    let (heartwood, foot, edge) = (family(&pick(&pal.crack, 0.5).clone(), &mut out), family(&pick(&pal.foot, 0.6).clone(), &mut out), family(&pick(&pal.top, 0.0).clone(), &mut out));
    let pale = family(&pal.face[0].0, &mut out);
    let whole = |p: [i32; 3]| [0, 1, 2].map(|k| (p[k] + from[k]) as f32 + 0.5);
    let span = |k: usize, lo: f32, hi: f32| (((lo - from[k] as f32).floor() as i32 - 1).clamp(0, n[k]), ((hi - from[k] as f32).ceil() as i32 + 1).clamp(0, n[k]));
    for q in &plates {
        let reach = dot(q.half, q.half).sqrt();
        let [x, y, z] = [0, 1, 2].map(|k| span(k, q.at[k] - reach, q.at[k] + reach));
        for p in (y.0..y.1).flat_map(|b| (z.0..z.1).flat_map(move |c| (x.0..x.1).map(move |a| [a, b, c]))) {
            let w = whole(p);
            let e = [0, 1, 2].map(|k| dot([0, 1, 2].map(|i| w[i] - q.at[i]), q.axes[k]) / q.half[k]);
            if e.iter().any(|v| v.abs() > 1.0) {
                continue;
            }
            let i = b.at(p[0], p[1], p[2]).unwrap();
            b.shape[i] = FULL;
            // Its top is what lay on the ground, under it the ground's own.
            out.blocks[i] = if e[2] > -0.1 && !q.bare { edge } else if e[2] > 0.0 { pale } else { foot };
        }
    }
    // The small ones first: the great one goes through them all.
    for s in shafts.iter().rev() {
        let end = [0, 1, 2].map(|k| s.foot[k] + s.way[k] * s.long);
        let start = [0, 1, 2].map(|k| s.foot[k] - s.way[k] * s.root);
        let fat = s.wide * 1.7;
        let [x, y, z] = [0, 1, 2].map(|k| span(k, start[k].min(end[k]) - fat, start[k].max(end[k]) + fat));
        // Where it is at each height: a great one that leans is far from
        // filling its box.
        let row = |b: i32| {
            let t = ((b + from[1]) as f32 + 0.5 - s.foot[1]) / s.way[1];
            let far = (s.wide * 2.6 + 1.0) / s.way[1];
            let near = |k: usize, all: (i32, i32)| {
                let (lo, hi) = span(k, s.foot[k] + s.way[k] * t - far, s.foot[k] + s.way[k] * t + far);
                lo.max(all.0)..hi.min(all.1)
            };
            (near(0, x), near(2, z))
        };
        for p in (y.0..y.1).flat_map(|b| { let (x, z) = row(b); z.flat_map(move |c| x.clone().map(move |a| [a, b, c])) }) {
            let w = whole(p);
            let Some(at) = s.at(w).filter(|at| s.width(at.t) >= THIN) else { continue };
            let i = b.at(p[0], p[1], p[2]).unwrap();
            b.shape[i] = FULL;
            // The dark heart of it shows at the foot, in an uneven line.
            let deep = 0.95 * (1.0 - at.t.max(0.0) / 0.42).max(0.0) + 0.25 * grain.get(w);
            let tone = s.sides[at.side].2;
            out.blocks[i] = if at.out * s.width(at.t) < s.width(at.t) - 1.8 || at.t < -0.05 {
                heartwood
            } else if deep > 0.55 {
                foot
            } else if s.wide < 1.7 {
                // (A small one is of one tone.)
                if s.sides[0].2 > 0.45 { heartwood } else { pale }
            } else if at.t > 0.92 {
                pale
            } else if at.edge > 0.3 && s.wide > 2.4 && s.sides[at.side].0[1] > -0.2 {
                // (The ice is thin and pale along an edge.)
                pale
            } else if tone > 0.40 {
                heartwood
            } else {
                family(pick(&pal.face, tone * 1.9), &mut out)
            };
        }
        // Its last blocks: one thick, each touching the next by a side.
        let (mut t, mut last, mut line) = (0.0f32, None::<[i32; 3]>, Vec::new());
        while t <= 1.0 {
            if s.width(t) < THIN {
                let q = [0, 1, 2].map(|k| (s.foot[k] + s.way[k] * s.long * t - from[k] as f32).floor() as i32);
                let mut go = last.unwrap_or(q);
                while last != Some(q) {
                    if let Some(k) = [1, 0, 2].into_iter().find(|&k| go[k] != q[k])
                        && last.is_some()
                    {
                        go[k] += (q[k] - go[k]).signum();
                    }
                    if let Some(i) = b.at(go[0], go[1], go[2])
                        && b.shape[i] == EMPTY
                    {
                        b.shape[i] = FULL;
                        line.push((go, i));
                        out.blocks[i] = if s.wide < 1.7 && s.sides[0].2 > 0.45 { heartwood } else { pale };
                    }
                    last = Some(go);
                }
            }
            t += 0.4 / s.long;
        }
        // A point that ends in a step aside is a hook: it ends on its last
        // blocks that stand on each other, two for an upright one.
        let run = if s.way[1] > 0.8 { 3 } else { 2 };
        while line.len() > run && line[line.len() - run..].windows(2).any(|w| w[0].0[0] != w[1].0[0] || w[0].0[2] != w[1].0[2]) {
            let (_, i) = line.pop().unwrap();
            (b.shape[i], out.blocks[i]) = (EMPTY, 0);
            last = line.last().map(|l| l.0);
        }
        if let (Some(c), Some([x, y, z])) = (cap(&pal.face[0].0.block), last)
            && s.long > 3.0
            && b.get(x, y, z) == FULL
            && b.get(x, y + 1, z) == EMPTY
            && let Some(i) = b.at(x, y + 1, z)
        {
            out.blocks[i] = out.name(c.into());
        }
    }
    // A pit of one block is only where a side runs a hair off the blocks.
    let was = b.shape.clone();
    b.smooth(true);
    for i in 0..was.len() {
        if was[i] != EMPTY || b.shape[i] != FULL {
            continue;
        }
        let beside: Vec<usize> = [1, n[0] as usize, (n[0] * n[2]) as usize].into_iter().flat_map(|k| [i.checked_sub(k), Some(i + k)]).flatten().filter(|&k| was.get(k) == Some(&FULL)).collect();
        // (Near a point it would only make it blunt.)
        if beside.len() < 4 {
            b.shape[i] = EMPTY;
        } else {
            out.blocks[i] = out.blocks[beside[0]];
        }
    }
    // What does not go down into the ground is not of it.
    hold(&mut b, low, usize::MAX, true);
    for i in 0..b.shape.len() {
        let under = i.checked_sub((n[0] * n[2]) as usize);
        let capped = out.blocks[i] != 0 && b.shape[i] == EMPTY && cap(&pal.face[0].0.block).is_some_and(|c| out.palette[out.blocks[i] as usize] == c) && under.is_some_and(|u| b.shape[u] == FULL);
        if b.shape[i] == EMPTY && !capped {
            out.blocks[i] = 0;
        }
    }
    if r.snow > 0.0 {
        snow(&b, &mut out, low, r.snow, &Lattice::new(r.seed ^ 0x736e, 4.0), from);
    }
    out.object(low, from, name)
}

/// Snow where it can lie: on what is turned up and as wide as two blocks,
/// never on ice itself, that the game lets no snow lie on.
fn snow(b: &Blocks, out: &mut Laid, ground: i32, much: f32, drift: &Lattice, from: [i32; 3]) {
    let block = out.name("minecraft:snow_block".into());
    for z in 0..b.n[2] {
        for x in 0..b.n[0] {
            for y in ground..b.n[1] - 1 {
                if b.get(x, y, z) != FULL || b.get(x, y + 1, z) != EMPTY || (y + 1..b.n[1]).any(|v| b.get(x, v, z) != EMPTY) {
                    continue;
                }
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|w| b.get(x + w.0, y, z + w.1) == FULL && b.get(x + w.0, y + 1, z + w.1) == EMPTY).count();
                let v = drift.get([(x + from[0]) as f32, 0.0, (z + from[2]) as f32]);
                if beside >= 3 && v < much * 1.6 - 0.75 {
                    let (i, over) = (b.at(x, y, z).unwrap(), b.at(x, y + 1, z).unwrap());
                    out.blocks[i] = block;
                    if out.blocks[over] == 0 {
                        out.blocks[over] = out.name(format!("minecraft:snow[layers={}]", 1 + (beside >= 4) as u8));
                    }
                }
            }
        }
    }
}
