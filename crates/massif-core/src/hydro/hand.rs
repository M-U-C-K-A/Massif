//! A river laid by hand: it runs along the line it is given and nowhere
//! else, as wide as it is told at each place. Its water only ever goes down:
//! it runs from the higher end of the line to the lower one, cuts through
//! the land where the line climbs, falls where the land drops. Where that
//! cannot be, or not within the cut allowed, it says where and why
//! ([`Trouble`]).

use super::course::{P, dist};
use super::look::Look;
use super::shape::{Net, profile};
use super::tool::{Made, Paint, build};
use super::{Heights, Knot, River, Style, ease, mix};
use crate::coords::{TILE_SIZE, TilePos, local_index};
use crate::history::History;
use crate::level::Level;
use crate::structures::Structure;
use crate::tile::NO_FLUID;
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// How a river laid by hand is made, beside its line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub width: f32,
    pub depth: f32,
    /// The deepest it cuts through the land, in blocks.
    pub deepest: f32,
    /// One of [`super::look::looks`].
    pub look: String,
    /// How much grows and lies along it, and how many islands stand in it, 0
    /// to 1.
    pub plants: f32,
    pub rocks: f32,
    pub islands: f32,
    pub biome: bool,
    pub seed: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { width: 6.0, depth: 3.0, deepest: 20.0, look: "meadow".into(), plants: 0.5, rocks: 0.5, islands: 0.0, biome: true, seed: 1 }
    }
}

/// Why a river cannot run along a stretch of its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The land is too high over its water.
    TooDeep,
    /// Water there already stands higher than the river comes to it: it
    /// would have to climb.
    Climbs,
}

/// A stretch it cannot run along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trouble {
    pub why: Why,
    /// From where to where along the line given, in shares of its length.
    pub from: f32,
    pub to: f32,
    /// The worst place, and by how much: how deep a cut, or how many blocks
    /// to climb.
    pub at: P,
    pub by: f32,
}

/// A river worked out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub net: Net,
    /// It runs from the end of the line to its start, the higher of the two.
    pub back: bool,
    pub trouble: Vec<Trouble>,
    /// Its falls of two blocks and more, and the highest.
    pub falls: usize,
    pub highest: i32,
    /// The deepest it cuts through the land.
    pub cut: f32,
    /// The levels of its water where it springs and where it ends.
    pub levels: [i16; 2],
    /// Whether it ends in water there already.
    pub joins: bool,
    /// What it ends in where it reaches none.
    pub ends: Ending,
    /// It springs much wider than it runs further down.
    pub shrinks: bool,
}

/// How a river ends that reaches no water, as its look has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ending {
    /// In the water it reaches.
    #[default]
    Water,
    Pond,
    Marsh,
    /// Thinner and thinner, lost in its gravel.
    Dry,
    /// A canal's.
    Basin,
}

/// The land of the tiles a line goes through, whole; kept from one plan to
/// the next while the map stays as it is, so that a point dragged reads the
/// tiles it comes to alone.
#[derive(Default, Clone)]
pub struct Strip(HashMap<TilePos, (Vec<f32>, Vec<f32>)>);

impl std::fmt::Debug for Strip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Strip({} tiles)", self.0.len())
    }
}

/// The tiles within `r` blocks of a place, all of them however far that is.
fn round(p: P, r: f32) -> impl Iterator<Item = TilePos> {
    let n = (2.0 * r / TILE_SIZE as f32).ceil().max(1.0) as i32;
    let at = move |k: i32| -r + 2.0 * r * k as f32 / n as f32;
    (0..=n).flat_map(move |j| (0..=n).map(move |i| TilePos::containing((p.0 + at(i)).floor() as i32, (p.1 + at(j)).floor() as i32)))
}

/// The most tiles kept that the line has left.
const KEPT: usize = 256;

impl Strip {
    fn read(&mut self, level: &Level, line: &[P], reach: f32) {
        let mut tiles: BTreeSet<TilePos> = BTreeSet::new();
        for p in line.iter().step_by(8).chain(line.last()) {
            tiles.extend(round(*p, reach + 8.0));
        }
        if self.0.len() > KEPT {
            self.0.retain(|t, _| tiles.contains(t));
        }
        let missing: Vec<TilePos> = tiles.into_iter().filter(|t| !self.0.contains_key(t)).collect();
        let one = |pos: TilePos| {
            let t = level.view(pos)?;
            let n = (TILE_SIZE * TILE_SIZE) as usize;
            let h: Vec<f32> = (0..n).map(|k| t.top.get(k)).collect();
            let water = (0..n).map(|k| t.fluid.get(k)).zip(&h).map(|(f, h)| if f != NO_FLUID && f as f32 > h + 0.3 { f as f32 } else { f32::NAN }).collect();
            Some((pos, (h, water)))
        };
        if missing.len() <= 4 {
            self.0.extend(missing.into_iter().filter_map(one));
            return;
        }
        // (On threads of their own: the others may be busy laying the blocks
        // of the last plan, and the hand does not wait for them.)
        let part = missing.len().div_ceil(4);
        let read: Vec<_> = std::thread::scope(|s| {
            let work: Vec<_> = missing.chunks(part).map(|c| s.spawn(|| c.iter().copied().filter_map(one).collect::<Vec<_>>())).collect();
            work.into_iter().flat_map(|w| w.join().expect("tiles read")).collect()
        });
        self.0.extend(read);
    }

    fn column(&self, x: i32, z: i32) -> Option<f32> {
        self.0.get(&TilePos::containing(x, z)).map(|t| t.0[local_index(x, z)])
    }

    fn water(&self, x: i32, z: i32) -> Option<f32> {
        self.0.get(&TilePos::containing(x, z)).map(|t| t.1[local_index(x, z)]).filter(|w| !w.is_nan())
    }
}

impl Heights for Strip {
    fn at(&self, x: f32, z: f32) -> Option<f32> {
        let (u, v) = (x - 0.5, z - 0.5);
        let (i, j) = (u.floor(), v.floor());
        let (fu, fv) = (u - i, v - j);
        let (i, j) = (i as i32, j as i32);
        let near = self.column(x.floor() as i32, z.floor() as i32)?;
        let g = |a: i32, b: i32| self.column(i + a, j + b).unwrap_or(near);
        let top = g(0, 0) + (g(1, 0) - g(0, 0)) * fu;
        Some(top + (g(0, 1) + (g(1, 1) - g(0, 1)) * fu - top) * fv)
    }

    fn wet(&self, x: f32, z: f32) -> Option<f32> {
        self.water(x.floor() as i32, z.floor() as i32)
    }
}

/// How far past its bank an end looks for water to join, in blocks.
const JOINS: f32 = 6.0;

/// The way from an end of the river, `half` its width there, on into water
/// that lies right by it, `ahead` the way it was going. Empty when there is
/// none, or when it is in it already.
fn into_water(land: &Strip, end: P, ahead: P, half: f32, up: bool) -> Vec<P> {
    if land.wet(end.0, end.1).is_some() {
        return Vec::new();
    }
    let Some(ground) = land.at(end.0, end.1) else { return Vec::new() };
    let reach = half + JOINS;
    let mut best: Option<(f32, P)> = None;
    for r in 1..=reach as i32 {
        for k in 0..32 {
            let (s, c) = (k as f32 * std::f32::consts::TAU / 32.0).sin_cos();
            // (Water it comes from, not water it would turn back to.)
            if s * ahead.1 + c * ahead.0 < -0.3 {
                continue;
            }
            let p = (end.0 + c * r as f32, end.1 + s * r as f32);
            let Some(w) = land.wet(p.0, p.1) else { continue };
            if if up { w < ground - 1.5 } else { w > ground + 1.0 } {
                continue;
            }
            let score = r as f32 - 1.5 * (s * ahead.1 + c * ahead.0);
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, (c, s)));
            }
        }
    }
    let Some((_, (c, s))) = best else { return Vec::new() };
    let (mut out, mut inside) = (Vec::new(), 0.0);
    for r in 1..=(reach + half) as i32 + 4 {
        let p = (end.0 + c * r as f32, end.1 + s * r as f32);
        if land.at(p.0, p.1).is_none() || inside > 0.7 * half + 1.0 {
            break;
        }
        inside += if land.wet(p.0, p.1).is_some() { 1.0 } else { 0.0 };
        out.push(p);
    }
    out
}

/// How deep the river is where it is `width` blocks wide.
fn depth_of(set: &Settings, look: &Look, width: f32) -> f32 {
    let half = 0.5 * width;
    if look.built {
        return set.depth.max(1.0);
    }
    let by = (width / set.width.max(1.0)).max(0.2);
    // (Half as deep again as twice its depth where it is ten times as wide,
    // no more: great rivers are wide rather than deep.)
    let by = by.min(4.0).powf(0.5) * (by / 4.0).max(1.0).powf(0.3);
    (set.depth * look.deep * by).max(1.4).min(1.0 + 1.1 * half)
}

/// Its width between the points: a little more here, a little less there, as
/// wide as told on the whole. On dry land it springs thin; into water it
/// opens out.
/// (Not where it was told how wide to be at that very end: `told`.)
fn breathe(land: &Strip, knots: &mut [Knot], set: &Settings, told: [bool; 2]) {
    let noise = crate::noise::Noise::new(set.seed ^ 0x6272);
    let mut s = vec![0.0f32; knots.len()];
    for k in 1..knots.len() {
        s[k] = s[k - 1] + dist((knots[k - 1].x, knots[k - 1].z), (knots[k].x, knots[k].z));
    }
    let total = s[s.len() - 1];
    let wet = |k: &Knot| land.wet(k.x, k.z).is_some();
    let springs = !wet(&knots[0]);
    let mouth = wet(&knots[knots.len() - 1]).then(|| knots.iter().rposition(|k| !wet(k)).map(|k| s[k])).flatten();
    for (k, &s) in knots.iter_mut().zip(&s) {
        let w = 2.0 * k.half;
        let mut by = 1.0 + 0.3 * noise.fbm((s / (3.2 * w).max(16.0)) as f64, 0.5, 2, 2.0, 0.5) as f32;
        if springs && !told[0] {
            by *= mix((3.0 / w).clamp(0.08, 0.3), 1.0, ease(0.0, (5.0 * w).min(0.3 * total), s));
        }
        if let Some(m) = mouth
            && !told[1]
        {
            by *= 1.0 + 0.45 * ease(m - 2.0 * w, m, s);
        }
        k.half = (k.half * by).max(0.9);
        k.depth = (k.depth * by.clamp(0.4, 1.2)).max(1.4);
    }
}

/// Give the ends of a river on dry land a shape of their own rather than the
/// half circle its width would: a pool where it was told to spring wide; and
/// where it ends, a pond, a marsh, a basin or a thin tip, by its look. What
/// it ends in, and the knot its still water begins at.
fn finish(land: &Strip, knots: &mut [Knot], look: &Look, told: [bool; 2]) -> (Ending, usize) {
    let n = knots.len();
    let mut s = vec![0.0f32; n];
    for k in 1..n {
        s[k] = s[k - 1] + dist((knots[k - 1].x, knots[k - 1].z), (knots[k].x, knots[k].z));
    }
    let total = s[n - 1];
    let dry = |k: &Knot| land.wet(k.x, k.z).is_none();
    if told[0] && dry(&knots[0]) && !look.built {
        let long = (1.1 * knots[0].half).min(0.25 * total).max(1.0);
        for (k, &s) in knots.iter_mut().zip(&s) {
            let t = (s / long).min(1.0);
            k.half = (k.half * mix(0.45, 1.0, (1.0 - (1.0 - t).powi(2)).sqrt())).max(1.0);
            k.ragged = 1.0 - ease(1.0, 3.0, s / long);
        }
    }
    if !dry(&knots[n - 1]) {
        return (Ending::Water, n);
    }
    let own = knots[n - 1].half;
    let ending = match look.id {
        _ if look.built => Ending::Basin,
        "marsh" => Ending::Marsh,
        "torrent" | "gravel" => Ending::Dry,
        _ => Ending::Pond,
    };
    if ending == Ending::Dry {
        if !told[1] {
            let long = (9.0 * own).clamp(12.0, 0.4 * total.max(30.0));
            for (k, &s) in knots.iter_mut().zip(&s) {
                let t = ease(0.0, long, total - s);
                (k.half, k.depth) = ((k.half * t.powf(0.8)).max(0.9), (k.depth * mix(0.3, 1.0, t)).max(1.4));
            }
        }
        return (ending, n);
    }
    // As large as told, else by the river's own width; smaller on a slope,
    // which would have to be cut for it.
    let mut r = if told[1] { own } else { own + (match ending { Ending::Marsh => 1.1, Ending::Basin => 0.4, _ => 0.6 } * own + 2.0).min(18.0) };
    r = r.min(total / 5.0).max(own.min(total / 3.0));
    let end = (knots[n - 1].x, knots[n - 1].z);
    let rough = |r: f32| {
        let (low, high) = (0..12).filter_map(|k| { let (s, c) = (k as f32 * std::f32::consts::TAU / 12.0).sin_cos(); land.at(end.0 + c * r, end.1 + s * r) }).fold((f32::MAX, f32::MIN), |a, h| (a.0.min(h), a.1.max(h)));
        high - low
    };
    while r > own && rough(r) > 6.0 {
        r = (0.85 * r).max(own);
    }
    let long = (2.5 * r).min(0.45 * total);
    let line: Vec<P> = knots.iter().map(|k| (k.x, k.z)).collect();
    let side = if end.0.floor() as i32 & 1 == 0 { 1.0 } else { -1.0 };
    let mut from = n;
    for k in 0..n {
        let t = 1.0 - (total - s[k]) / long;
        if t <= 0.0 {
            // The shore is irregular a little before it too.
            knots[k].ragged = knots[k].ragged.max(if look.built { 0.0 } else { 1.0 + 2.0 * t });
            continue;
        }
        from = from.min(k);
        let q = &mut knots[k];
        if ending == Ending::Basin {
            q.half = q.half.max(r * ease(0.0, 0.12, t));
            continue;
        }
        // An egg, its thin end the far one, bent aside: its shore does the
        // rest.
        let egg = r * (1.0 - ((t - 0.5) / 0.58).powi(2)).max(0.0).sqrt();
        q.half = if t < 0.5 { q.half.max(egg) } else { egg.max(1.2) };
        let (nx, nz) = super::course::normal(&line, k);
        let aside = side * 0.4 * r * ease(0.15, 1.0, t);
        (q.x, q.z) = (q.x + nx * aside, q.z + nz * aside);
        q.ragged = 1.0;
        if ending == Ending::Marsh {
            q.fen = ease(0.0, 0.35, t);
        } else {
            q.depth = mix(q.depth, q.depth.max((0.3 * r).min(6.0)), ease(0.0, 0.5, t));
        }
    }
    (ending, from.max(1))
}

/// The nearest water the river `plan` could run on to from its lower end, of
/// those within `far` blocks: no higher than it ends, and with no more in the
/// way than it may cut through. `line` as in [`plan`]. The place is a little
/// way into that water.
pub fn onward(level: &Level, line: &[P], plan: &Plan, set: &Settings, far: f32) -> Option<P> {
    let ends = |k: usize| line.get(if plan.back { k } else { line.len().wrapping_sub(1 + k) }).copied();
    let (end, before) = (ends(0)?, ends(4).or(ends(1))?);
    let l = dist(before, end).max(1e-3);
    let ahead = ((end.0 - before.0) / l, (end.1 - before.1) / l);
    let stand = plan.levels[1] as f32;
    let mut ground = crate::river::Ground::new(level);
    let mut at = |p: P| ground.at(p.0.floor() as i32, p.1.floor() as i32);
    let mut best: Option<(f32, P)> = None;
    for k in 0..72 {
        let (s, c) = (k as f32 * std::f32::consts::TAU / 72.0).sin_cos();
        // (Not back along itself.)
        let turn = s * ahead.1 + c * ahead.0;
        if turn < -0.5 {
            continue;
        }
        let mut high = f32::MIN;
        let mut r = 2.0;
        while r <= far && best.is_none_or(|b| r * (1.25 - 0.25 * turn) < b.0) {
            let p = (end.0 + c * r, end.1 + s * r);
            let Some((top, water)) = at(p) else { break };
            if let Some(w) = water {
                if w <= stand && high - stand.min(w + 1.0) <= 0.9 * set.deepest {
                    let into = 6.0 + 0.3 * set.width.min(40.0);
                    let deep = (end.0 + c * (r + into), end.1 + s * (r + into));
                    best = Some((r * (1.25 - 0.25 * turn), if at(deep).is_some_and(|g| g.1.is_some()) { deep } else { (end.0 + c * (r + 2.0), end.1 + s * (r + 2.0)) }));
                }
                break;
            }
            high = high.max(top);
            r += 2.0;
        }
    }
    best.map(|b| b.1)
}

/// Work out the river along `line` over the land of `level`, as wide as
/// `widths` says at each of its points (empty: as wide as it is set all
/// along), the sea at `sea`. `told`: whether the first and the last of them
/// were given for that very end, which then does not narrow or open out by
/// itself.
pub fn plan(level: &Level, line: &[P], widths: &[f32], told: [bool; 2], sea: f32, set: &Settings) -> Plan {
    plan_on(&mut Strip::default(), level, line, widths, told, sea, set)
}

/// The same, the land read into `land`, which the caller keeps while the map
/// does not change.
pub fn plan_on(land: &mut Strip, level: &Level, line: &[P], widths: &[f32], mut told: [bool; 2], sea: f32, set: &Settings) -> Plan {
    let mut out = Plan::default();
    if line.len() < 3 {
        return out;
    }
    let look = super::look::look(&set.look);
    let wide = |k: usize| widths.get(k).copied().unwrap_or(set.width).max(1.0);
    let widest = (0..line.len()).map(wide).fold(1.0f32, f32::max);
    // (Its pond may be wider than it is.)
    land.read(level, line, 0.5 * widest + JOINS + 22.0);
    let land = &*land;
    // From the end that has it cut the least.
    let tops: Vec<f32> = line.iter().map(|p| land.wet(p.0, p.1).or(land.at(p.0, p.1)).unwrap_or(sea)).collect();
    let deepest = |tops: &mut dyn Iterator<Item = f32>| {
        let mut low = f32::MAX;
        tops.fold(0.0f32, |most, t| {
            low = low.min(t);
            most.max(t - low)
        })
    };
    out.back = deepest(&mut tops.iter().copied()) > deepest(&mut tops.iter().rev().copied()) + 0.5;
    let mut run = 0.0;
    let mut pts: Vec<(P, f32, f32)> = line
        .iter()
        .enumerate()
        .map(|(k, &p)| {
            if k > 0 {
                run += dist(line[k - 1], p);
            }
            (p, wide(k), run)
        })
        .collect();
    let total = run.max(1e-3);
    if out.back {
        pts.reverse();
        told.reverse();
    }
    // Its start against the rest of it, past the widening of the first bend.
    let (start, mut rest) = (pts[0].1, pts.iter().filter(|p| (p.2 / total - if out.back { 1.0 } else { 0.0 }).abs() > 0.4).map(|p| p.1).collect::<Vec<_>>());
    rest.sort_by(f32::total_cmp);
    out.shrinks = rest.get(rest.len() / 2).is_some_and(|w| start > 1.5 * w && start > w + 4.0);
    // Both ends into the water beside them.
    let n = pts.len();
    let way = |a: P, b: P| {
        let l = dist(a, b).max(1e-3);
        ((b.0 - a.0) / l, (b.1 - a.1) / l)
    };
    let (first, last) = (pts[0], pts[n - 1]);
    let before = into_water(land, first.0, way(pts[(n - 1).min(4)].0, first.0), 0.5 * first.1, true);
    let after = into_water(land, last.0, way(pts[n.saturating_sub(5)].0, last.0), 0.5 * last.1, false);
    pts.splice(0..0, before.into_iter().rev().map(|p| (p, first.1, first.2)));
    pts.extend(after.into_iter().map(|p| (p, last.1, last.2)));
    // A knot every quarter of its width.
    let narrow = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let gap = (0.25 * narrow).clamp(1.0, 3.0).max((0.03 * narrow).min(6.0));
    let mut knots: Vec<Knot> = Vec::new();
    let mut shares: Vec<f32> = Vec::new();
    let mut done = 0.0;
    for (k, p) in pts.iter().enumerate() {
        if k > 0 {
            done += dist(pts[k - 1].0, p.0);
        }
        if k > 0 && k + 1 < pts.len() && done < gap {
            continue;
        }
        done = 0.0;
        knots.push(Knot { x: p.0.0, z: p.0.1, half: 0.5 * p.1, depth: depth_of(set, look, p.1), ..Knot::default() });
        shares.push(p.2 / total);
    }
    if knots.len() < 3 {
        return out;
    }
    let style = Style { width: widest, depth: depth_of(set, look, widest), bends: 0.0, valley: look.valley, braids: 0.0, delta: 0.0, sea: Some(sea), seed: set.seed, beach: look.beach, islands: (set.islands + if set.islands > 0.0 { look.islands } else { 0.0 }).min(1.0), built: look.built, by_hand: true };
    let m = knots.len();
    if !look.built {
        breathe(land, &mut knots, set, told);
    }
    let (ends, still) = finish(land, &mut knots, look, told);
    out.ends = ends;
    profile(land, &mut knots, &[], &style, None, still, gap);
    // Where it cannot be.
    let mut open: Option<Trouble> = None;
    for (k, q) in knots.iter().enumerate() {
        let ground = land.at(q.x, q.z);
        let level = q.level as f32;
        let bad = match ground {
            Some(g) if land.wet(q.x, q.z).is_none() => {
                out.cut = out.cut.max(g - level);
                if g - level > set.deepest {
                    Some((Why::TooDeep, g - level))
                } else if level - g > 2.0 && level > sea {
                    Some((Why::Climbs, level - g))
                } else {
                    None
                }
            }
            _ => None,
        };
        if open.is_some_and(|o| bad.is_none_or(|b| b.0 != o.why)) {
            out.trouble.extend(open.take());
        }
        if let Some((why, by)) = bad {
            let t = open.get_or_insert(Trouble { why, from: shares[k], to: shares[k], at: (q.x, q.z), by });
            t.to = shares[k];
            if by > t.by {
                (t.by, t.at) = (by, (q.x, q.z));
            }
        }
    }
    out.trouble.extend(open);
    for t in &mut out.trouble {
        (t.from, t.to) = (t.from.min(t.to), t.from.max(t.to));
    }
    for w in knots.windows(2) {
        let fall = (w[0].level - w[1].level) as i32;
        if fall >= 2 {
            out.falls += 1;
            out.highest = out.highest.max(fall);
        }
    }
    out.levels = [knots[0].level, knots[m - 1].level];
    out.joins = land.wet(knots[m - 1].x, knots[m - 1].z).is_some();
    out.net = Net { rivers: vec![River { knots, joins: None }], lakes: Vec::new(), style };
    out
}

/// Lay a river worked out in dimension `dim` of `world`, with what grows and
/// lies along it, in the step `history` is recording (begun on `dim`).
/// `points` and `settings`: what it is made again from. `exists` says
/// whether the map's version has a block; `colours` may give the structure
/// of its plants its colours.
#[allow(clippy::too_many_arguments)]
pub fn lay(history: &mut History, world: &mut World, dim: usize, plan: &Plan, set: &Settings, points: Vec<P>, settings: serde_json::Value, exists: &dyn Fn(&str) -> bool, colours: &dyn Fn(&mut Structure)) -> Option<Arc<Made>> {
    let look = super::look::look(&set.look);
    let paint: Paint = look.paint(&mut world.registry, set.biome);
    let made = build(&mut history.edit(world, 0), &plan.net, points, false, settings, &paint)?;
    // No tree of the map's is left standing in it.
    let forest = &world.dims[dim].forest;
    if !forest.is_empty() {
        let mut wood = (**forest).clone();
        let level = world.dims[dim].ground();
        let mut ground = crate::river::Ground::new(level);
        let line: Vec<&Knot> = plan.net.rivers.iter().flat_map(|r| &r.knots).collect();
        let mut near: BTreeSet<TilePos> = BTreeSet::new();
        for k in &line {
            near.extend(round((k.x, k.z), (1.0 + 0.6 * k.ragged) * k.half + 2.0));
        }
        wood.retain(|t| !near.contains(&TilePos::containing(t.x, t.z)) || ground.at(t.x, t.z).is_some_and(|g| g.1.is_none()) && !line.iter().any(|k| (t.x as f32 + 0.5 - k.x).hypot(t.z as f32 + 0.5 - k.z) < (1.0 - 0.4 * k.ragged) * k.half + 1.0));
        if wood.len() != forest.len() {
            history.edit(world, 0).set_forest(wood);
        }
    }
    let Some(mut s) = super::dress::dress(world, dim, &plan.net, set, look, exists) else { return Some(made) };
    colours(&mut s);
    let mut edit = history.edit(world, 0);
    s.id = crate::structures::next_id(&edit.dim().structures);
    let mut made = (*made).clone();
    made.dress = Some(s.id);
    let made = Arc::new(made);
    edit.structures_mut().push(Arc::new(s));
    if let Some(r) = edit.rivers_mut().last_mut() {
        *r = made.clone();
    }
    Some(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::BlockRect;
    use crate::hydro::look::looks;
    use crate::tile::Tile;
    use crate::world::{Dimension, DimensionKind, WorldMeta};

    /// 6 × 3 tiles of grass: `height` at each column, water in it under `sea`.
    fn land(height: impl Fn(f32, f32) -> f32) -> World {
        let mut world = World::new(WorldMeta::default());
        let grass = world.registry.terrain_by_name("Grass").expect("grass").0;
        let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
        for pos in BlockRect::new(0, 0, 768, 384).tiles() {
            let mut t = Tile::ground(0.0, grass, NO_FLUID);
            let r = pos.rect();
            for z in r.z0..r.z1 {
                for x in r.x0..r.x1 {
                    let i = local_index(x, z);
                    let h = (height(x as f32 + 0.5, z as f32 + 0.5) * 256.0).round() / 256.0;
                    t.top.set(i, h);
                    if crate::compose::block_top(h) < 63 {
                        t.fluid.set(i, 63);
                    }
                }
            }
            t.compact();
            dim.ground_mut().insert(pos, t);
        }
        world.dims = vec![dim];
        world
    }

    /// A slope down to the sea in the east, with a hill across it at x = 330.
    fn hills(x: f32, z: f32) -> f32 {
        let hill = 14.0 * (-((x - 330.0) / 26.0).powi(2)).exp();
        104.0 - 0.066 * x + hill + 2.5 * ((x * 0.05).sin() + (z * 0.043).cos()) + if x > 640.0 { -0.4 * (x - 640.0) } else { 0.0 }
    }

    fn line(points: &[P]) -> Vec<P> {
        let points: Vec<crate::path::PathPoint> = points.iter().map(|&p| crate::path::PathPoint::new(p)).collect();
        crate::path::course::course(&points, crate::path::CurveKind::Smooth, 6.0).0
    }

    fn dug(w: &mut World, line: &[P], set: &Settings) -> (Plan, u32, History) {
        let plan = plan(w.dims[0].ground(), line, &[], [false; 2], 63.0, set);
        let mut h = History::new(8);
        h.begin("River", 0);
        let made = lay(&mut h, w, 0, &plan, set, vec![line[0], *line.last().unwrap()], serde_json::json!({}), &|_| true, &|_| {}).expect("a river");
        h.commit();
        (plan, made.id, h)
    }

    type Col = (u32, i16, u16, u16);

    fn columns(w: &World) -> HashMap<(i32, i32), Col> {
        let l = w.dims[0].ground();
        BlockRect::new(0, 0, 768, 384)
            .tiles()
            .flat_map(|p| {
                let (t, r) = (l.view(p).unwrap(), p.rect());
                (0..crate::coords::TILE_AREA).map(|i| ((r.x0 + i as i32 % TILE_SIZE, r.z0 + i as i32 / TILE_SIZE), (t.top.get(i).to_bits(), t.fluid.get(i), t.terrain.get(i), t.biome.get(i)))).collect::<Vec<_>>()
            })
            .collect()
    }

    /// No water open to the air at its side but where it falls onto other
    /// water, and what grows or lies on solid ground, on water or in it.
    fn holds(w: &World, was: &HashMap<(i32, i32), Col>, what: &str) -> usize {
        let now = columns(w);
        let top = |c: &Col| crate::compose::block_top(f32::from_bits(c.0));
        // As `massif-cli water` sees it.
        let held = crate::water::check(&w.dims[0]);
        assert_eq!((held.spills, held.floating), (0, 0), "{what}: {held:?}");
        let mut wet = 0;
        for (&(x, z), c) in &now {
            if c.1 == NO_FLUID || (c.1 as i32) <= top(c) || was[&(x, z)] == *c {
                continue;
            }
            wet += 1;
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let Some(o) = now.get(&(x + dx, z + dz)) else { continue };
                let over = c.1 as i32 - top(o).max(if o.1 == NO_FLUID { i32::MIN } else { o.1 as i32 });
                assert!(over <= 0 || o.1 != NO_FLUID && o.1 as i32 > top(o), "{what}: water at {} of ({x}, {z}) open to the air by {over} beside ({}, {}), dry at {}; {:?} of {:?} beside {:?} of {:?}", c.1, x + dx, z + dz, top(o), (f32::from_bits(c.0), c), was[&(x, z)], (f32::from_bits(o.0), o), was[&(x + dx, z + dz)]);
            }
        }
        for s in &w.dims[0].structures {
            let mut there: HashMap<[i32; 3], &str> = HashMap::new();
            for sec in &s.sections {
                there.extend(sec.blocks.iter().map(|b| (sec.block(b.0), s.palette[b.1 as usize].as_str())));
            }
            for (&[x, y, z], state) in &there {
                let c = &now[&(x, z)];
                let (ground, water) = (top(c), if c.1 == NO_FLUID { i32::MIN } else { c.1 as i32 });
                assert!(y >= ground, "{what}: {state} in the ground at {x}, {y}, {z}");
                if state.ends_with("lily_pad") {
                    let under = there.get(&[x, y - 1, z]);
                    assert!(y == water && under.is_none_or(|b| b.contains("seagrass")), "{what}: a lily pad at {x}, {y}, {z}, the water at {water}, on {under:?}");
                } else if state.ends_with(":ice") {
                    assert_eq!(y, water - 1, "{what}: ice off the water");
                } else {
                    assert!(y == ground || there.contains_key(&[x, y - 1, z]), "{what}: {state} floats at {x}, {y}, {z}, the ground at {ground}");
                }
                if state.contains("seagrass") {
                    assert!(y < water, "{what}: {state} out of the water");
                } else if state.ends_with("sugar_cane") && y == ground {
                    assert!([(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| now.get(&(x + d.0, z + d.1)).is_none_or(|c| c.1 as i32 == y) && there.get(&[x + d.0, y - 1, z + d.1]).is_none_or(|b| b.contains("seagrass"))), "{what}: sugar cane away from water");
                }
            }
        }
        wet
    }

    #[test]
    fn it_runs_along_its_line_and_its_water_only_goes_down() {
        for look in looks() {
            for islands in [0.0, 1.0] {
                let mut w = land(hills);
                let was = columns(&w);
                let l = line(&[(60.0, 90.0), (250.0, 300.0), (420.0, 120.0), (700.0, 200.0)]);
                let set = Settings { width: 9.0, look: look.id.into(), islands, plants: 1.0, rocks: 1.0, ..Settings::default() };
                let (plan, _, _) = dug(&mut w, &l, &set);
                assert!(plan.trouble.is_empty() && !plan.back && plan.joins, "{}: {:?}", look.id, plan.trouble);
                assert!(plan.cut > 4.0 && plan.cut <= set.deepest, "through the hill: {}", plan.cut);
                let knots = &plan.net.rivers[0].knots;
                assert!(knots.windows(2).all(|k| k[1].level <= k[0].level) && plan.levels[1] == 63);
                // Nowhere else than along the line.
                for k in knots {
                    assert!(l.iter().any(|p| dist(*p, (k.x, k.z)) < 1.0) || k.x > 690.0, "{} {}", k.x, k.z);
                }
                let wet = holds(&w, &was, look.id);
                assert!(wet > 4000, "{}: {wet}", look.id);
                let now = columns(&w);
                let on = l.iter().filter(|p| now[&(p.0.floor() as i32, p.1.floor() as i32)].1 != NO_FLUID).count();
                assert!(on * 100 > l.len() * if islands > 0.0 || look.rocks_in > 0.5 { 80 } else { 95 }, "{}: water on {on} of {}", look.id, l.len());
            }
        }
    }

    #[test]
    fn it_runs_from_the_higher_end_whichever_was_placed_first() {
        let w = land(hills);
        let mut l = line(&[(60.0, 90.0), (250.0, 300.0), (420.0, 120.0), (700.0, 200.0)]);
        let set = Settings::default();
        let there = plan(w.dims[0].ground(), &l, &[], [false; 2], 63.0, &set);
        l.reverse();
        let back = plan(w.dims[0].ground(), &l, &[], [false; 2], 63.0, &set);
        assert!(!there.back && back.back);
        assert_eq!(there.levels, back.levels);
    }

    #[test]
    fn it_says_where_it_would_have_to_cut_too_deep() {
        let w = land(hills);
        let l = line(&[(60.0, 200.0), (700.0, 200.0)]);
        let set = Settings { deepest: 6.0, ..Settings::default() };
        let p = plan(w.dims[0].ground(), &l, &[], [false; 2], 63.0, &set);
        assert_eq!(p.trouble.len(), 1, "{:?}", p.trouble);
        let t = p.trouble[0];
        assert!(t.why == Why::TooDeep && t.by > 6.0 && (t.at.0 - 330.0).abs() < 25.0, "{t:?}");
        let at = 60.0 + 640.0 * t.from..60.0 + 640.0 * t.to;
        assert!(at.contains(&t.at.0) && at.start > 270.0 && at.end < 390.0, "{at:?}");
        assert!(plan(w.dims[0].ground(), &l, &[], [false; 2], 63.0, &Settings { deepest: 20.0, ..set }).trouble.is_empty());
    }

    #[test]
    fn it_falls_where_the_land_drops_and_is_as_wide_as_told() {
        // A cliff of 18 blocks at x = 300.
        let mut w = land(|x, _| if x < 300.0 { 92.0 } else { 74.0 } - 0.01 * x);
        let was = columns(&w);
        let l = line(&[(80.0, 190.0), (560.0, 190.0)]);
        let widths: Vec<f32> = l.iter().map(|p| if p.0 < 300.0 { 5.0 } else { 15.0 }).collect();
        let set = Settings { plants: 0.0, rocks: 0.0, look: "canal".into(), ..Settings::default() };
        let p = plan(w.dims[0].ground(), &l, &widths, [false; 2], 63.0, &set);
        assert!(p.trouble.is_empty() && p.falls > 0 && p.highest >= 2, "{:?} {} {}", p.trouble, p.falls, p.highest);
        let mut h = History::new(2);
        h.begin("River", 0);
        lay(&mut h, &mut w, 0, &p, &set, vec![l[0], l[l.len() - 1]], serde_json::json!({}), &|_| true, &|_| {}).unwrap();
        h.commit();
        holds(&w, &was, "a fall");
        let now = columns(&w);
        for (x, wide) in [(150, 5), (240, 5), (420, 15), (520, 15)] {
            let n = (130..250).filter(|z| now[&(x, *z)].1 != NO_FLUID).count() as i32;
            assert!((n - wide).abs() <= 1, "{n} blocks wide at {x}, not {wide}");
        }
    }

    #[test]
    fn taken_away_it_leaves_nothing_and_undone_neither() {
        let mut w = land(hills);
        let was = columns(&w);
        let l = line(&[(60.0, 90.0), (250.0, 300.0), (560.0, 120.0)]);
        let (_, id, mut h) = dug(&mut w, &l, &Settings { plants: 1.0, rocks: 1.0, ..Settings::default() });
        assert!(w.dims[0].structures.len() == 1 && w.dims[0].structures[0].is_river() && w.dims[0].rivers[0].dress == Some(w.dims[0].structures[0].id));
        let with = columns(&w);
        h.begin("Remove", 0);
        assert!(crate::hydro::tool::remove(&mut h.edit(&mut w, 0), id));
        h.commit();
        assert!(columns(&w) == was && w.dims[0].structures.is_empty() && w.dims[0].rivers.is_empty());
        h.undo(&mut w);
        assert!(columns(&w) == with && w.dims[0].structures.len() == 1);
        h.undo(&mut w);
        assert!(columns(&w) == was && w.dims[0].structures.is_empty() && w.dims[0].rivers.is_empty());
    }

    /// The top of what is solid at each column, its rocks and its leaves
    /// too, and the water's.
    fn solid(w: &World) -> HashMap<(i32, i32), (i32, i32)> {
        let mut out: HashMap<(i32, i32), (i32, i32)> = columns(w).into_iter().map(|(c, v)| (c, (crate::compose::block_top(f32::from_bits(v.0)), if v.1 == NO_FLUID { i32::MIN } else { v.1 as i32 }))).collect();
        for s in &w.dims[0].structures {
            for sec in &s.sections {
                for b in &sec.blocks {
                    let ([x, y, z], state) = (sec.block(b.0), &s.palette[b.1 as usize]);
                    let name = state.trim_start_matches("minecraft:").split('[').next().unwrap();
                    if name.ends_with("stone") || name.ends_with("_block") || name.ends_with("leaves") || ["andesite", "tuff", "granite", "diorite", "gravel", "packed_ice"].iter().any(|n| name.contains(n)) {
                        let c = out.get_mut(&(x, z)).unwrap();
                        c.0 = c.0.max(y + 1);
                    }
                }
            }
        }
        out
    }

    #[test]
    fn no_pillar_stands_in_its_water() {
        for look in looks().iter().filter(|l| !l.built) {
            for (width, depth) in [(9.0, 3.0), (40.0, 9.0), (64.0, 14.0), (140.0, 18.0)] {
                let mut w = land(|x, z| 100.0 - 0.02 * x + 2.0 * ((x * 0.05).sin() + (z * 0.043).cos()));
                let was = columns(&w);
                let l = line(&[(110.0, 150.0), (300.0, 230.0), (460.0, 170.0), (650.0, 200.0)]);
                let set = Settings { width, depth, look: look.id.into(), islands: 0.5, plants: 1.0, rocks: 1.0, ..Settings::default() };
                let what = format!("{} {width} wide", look.id);
                dug(&mut w, &l, &set);
                holds(&w, &was, &what);
                let (now, bed) = (solid(&w), columns(&w));
                for (&(x, z), &(top, water)) in &now {
                    let around: Vec<_> = SIDES.iter().filter_map(|d| now.get(&(x + d.0, z + d.1))).collect();
                    if water > i32::MIN && around.iter().all(|a| a.1 > i32::MIN) {
                        let most = around.iter().map(|a| a.0).max().unwrap();
                        let stands = || -> Vec<([i32; 3], String)> { w.dims[0].structures.iter().flat_map(|s| s.sections.iter().flat_map(move |c| c.blocks.iter().map(move |b| (c.block(b.0), s.palette[b.1 as usize].clone())))).filter(|b| (b.0[0] - x).abs() + (b.0[2] - z).abs() <= 1).collect() };
                        let beds = || -> Vec<Vec<f32>> { (z - 3..=z + 3).map(|z| (x - 3..=x + 3).map(|x| f32::from_bits(bed[&(x, z)].0)).collect()).collect() };
                        assert!(top - most <= 2, "{what}: a pillar at ({x}, {z}), {} over what is round it, the water at {water}, its bed at {:?}: {:?}", top - most, beds(), stands());
                    }
                }
            }
        }
    }

    const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

    #[test]
    fn it_ends_by_its_look_or_runs_on_to_water() {
        // Dry land down to a lake at 80 round (600, 300).
        let level = |x: f32, z: f32| if (x - 600.0).hypot(z - 300.0) < 40.0 { 70.0 } else { 96.0 - 0.02 * x };
        for look in looks() {
            for width in [8.0, 60.0] {
                let mut w = land(level);
                for pos in BlockRect::new(0, 0, 768, 384).tiles() {
                    let t = w.dims[0].ground_mut().tile_mut(pos).unwrap();
                    (0..crate::coords::TILE_AREA).filter(|&i| t.top.get(i) < 75.0).collect::<Vec<_>>().into_iter().for_each(|i| t.fluid.set(i, 80));
                }
                let was = columns(&w);
                let l = line(&[(90.0, 160.0), (240.0, 190.0), (400.0, 170.0)]);
                let set = Settings { width, look: look.id.into(), ..Settings::default() };
                let what = format!("{} {width} wide", look.id);
                let to = onward(w.dims[0].ground(), &l, &plan(w.dims[0].ground(), &l, &[], [false; 2], 63.0, &set), &set, 600.0).expect("the lake");
                assert!((to.0 - 600.0).hypot(to.1 - 300.0) < 40.0, "{what}: {to:?}");
                let (p, ..) = dug(&mut w, &l, &set);
                let want = match look.id { "marsh" => Ending::Marsh, "torrent" | "gravel" => Ending::Dry, _ if look.built => Ending::Basin, _ => Ending::Pond };
                assert!(p.ends == want && !p.joins && !p.shrinks && p.trouble.is_empty(), "{what}: {:?} {:?}", p.ends, p.trouble);
                holds(&w, &was, &what);
                // Run on, it reaches the lake.
                let mut on = l.clone();
                on.extend(line(&[l[l.len() - 1], to]).into_iter().skip(1));
                let p = plan(land(level).dims[0].ground(), &on, &[], [false; 2], 63.0, &set);
                assert!(p.trouble.is_empty(), "{what}: {:?}", p.trouble);
            }
        }
    }

    #[test]
    fn its_ends_are_as_wide_as_told() {
        let w = land(|x, _| 96.0 - 0.02 * x);
        let l = line(&[(110.0, 190.0), (650.0, 190.0)]);
        let set = Settings { width: 10.0, ..Settings::default() };
        let half = |p: &Plan, at: f32| p.net.rivers[0].knots.iter().filter(|k| (k.x - at).abs() < 14.0).map(|k| k.half).fold(0.0f32, f32::max);
        let widths: Vec<f32> = l.iter().map(|p| 10.0 + 50.0 * (1.0 - (p.0 - 110.0) / 200.0).max(0.0)).collect();
        let told = plan(w.dims[0].ground(), &l, &widths, [true, false], 63.0, &set);
        assert!(told.shrinks && half(&told, 135.0) > 20.0, "{}", half(&told, 135.0));
        let not = plan(w.dims[0].ground(), &l, &[], [false; 2], 63.0, &set);
        assert!(!not.shrinks && half(&not, 115.0) < 4.0);
    }

    /// How long a great river takes: `cargo test --release … -- --nocapture`.
    #[test]
    fn a_river_of_256_blocks_varies_and_is_quick() {
        let mut w = land(|x, z| 92.0 - 0.01 * x + 1.5 * ((x * 0.05).sin() + (z * 0.043).cos()));
        let was = columns(&w);
        let l = line(&[(150.0, 192.0), (400.0, 196.0), (620.0, 188.0)]);
        let set = Settings { width: 256.0, depth: 13.0, ..Settings::default() };
        let t = std::time::Instant::now();
        dug(&mut w, &l, &set);
        println!("256 wide, 470 long: {:?} (a test build)", t.elapsed());
        holds(&w, &was, "256 wide");
        let now = columns(&w);
        let mut deep: Vec<i32> = (300..500).step_by(4).flat_map(|x| (130..260).step_by(4).map(move |z| (x, z))).filter_map(|c| now.get(&c)).filter(|c| c.1 != NO_FLUID).map(|c| c.1 as i32 - crate::compose::block_top(f32::from_bits(c.0))).collect();
        deep.sort_unstable();
        let (low, high) = (deep[deep.len() / 10], deep[deep.len() * 9 / 10]);
        assert!(high - low >= 5 && high >= 11, "its bed is {low} to {high} deep");
    }

    #[test]
    fn it_runs_into_a_lake_beside_its_end() {
        // A lake at 80 round (560, 190), the land at 84 and up.
        let level = |x: f32, z: f32| if (x - 560.0).hypot(z - 190.0) < 40.0 { 74.0 } else { 84.0 + 0.03 * (560.0 - x).max(0.0) };
        let mut w = land(level);
        for pos in BlockRect::new(0, 0, 768, 384).tiles() {
            let t = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            (0..crate::coords::TILE_AREA).filter(|&i| t.top.get(i) < 75.0).collect::<Vec<_>>().into_iter().for_each(|i| t.fluid.set(i, 80));
        }
        let was = columns(&w);
        // Its last point on dry land, 6 blocks short of the water.
        let (p, ..) = dug(&mut w, &line(&[(80.0, 190.0), (514.0, 190.0)]), &Settings::default());
        assert!(p.joins && p.trouble.is_empty() && p.levels[1] == 80, "{:?} {:?}", p.levels, p.trouble);
        holds(&w, &was, "into a lake");
        // Out of it to land that is higher, it would have to climb.
        let up = land(|x, _| if x < 300.0 { 58.0 } else { 90.0 });
        let p = plan(up.dims[0].ground(), &line(&[(100.0, 190.0), (600.0, 190.0)]), &[], [false; 2], 63.0, &Settings::default());
        assert!(p.back || !p.trouble.is_empty());
    }
}
