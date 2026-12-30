//! What a path meets on its way: the gaps it needs a bridge over (water, a
//! ravine) and the other paths it crosses, and at what height.
//!
//! A bridge goes from bank to bank: its ends are at the land's height on
//! each side, never under two blocks over the water. Another path is met at
//! its own height; but where one of the two is on a bridge high enough, one
//! passes under the other and neither knows of it.

use super::bridge::{self, BridgeKind, Span, automatic};
use super::course::STEP;
use super::cross::{Centre, reach};
use super::lay::{Cell, PathSpec, Standing, heading};
use crate::river::Ground;
use crate::road::{RoadPlan, RoadSpec, plan_graded};
use crate::world::Dimension;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What the user chose for the bridges and the crossings of a path.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Works {
    /// The kind of all its bridges; none: as its style and each gap ask.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<BridgeKind>,
    /// Those of some bridges alone, by the place of their middle (`None`:
    /// as the style and the gap ask).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<((f32, f32), Option<BridgeKind>)>,
    /// What stands at every crossing.
    pub centre: Centre,
    /// What stands at some crossings alone, by their place.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub centres: Vec<((f32, f32), Centre)>,
    /// Its bridges as they were last shown, so that they stay as they are
    /// while the path is changed ([`Self::keep`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
    /// How high some bridges stand, by the place of their middle.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub heights: Vec<((f32, f32), Height)>,
    /// Laid when bridges stood higher of themselves: those whose height was
    /// not chosen since are as they were.
    #[serde(default = "yes")]
    pub tall: bool,
}

fn yes() -> bool {
    true
}

/// How high a bridge stands over what it crosses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Height {
    Lower,
    /// As low as its kind looks well, higher over another path.
    #[default]
    Auto,
    Higher,
}

/// A bridge as it was shown.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Its middle.
    pub at: (f32, f32),
    /// Its kind; none: that of all the path's, when it was chosen for them.
    #[serde(default)]
    pub kind: Option<BridgeKind>,
    /// Whether that was chosen for this bridge alone.
    #[serde(default)]
    pub own: bool,
    /// How many arches it has, or spaces between its piles, and gates.
    #[serde(default)]
    pub bays: u16,
    #[serde(default)]
    pub gates: u8,
    /// How high it was chosen to stand, if it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<Height>,
}

/// How far a bridge may have gone since it was last shown and still be the
/// same, in blocks.
const SAME: f32 = 48.0;

/// How far from where a choice was made the thing it was made for is
/// looked for, in blocks: a point moved a little keeps it.
const KEPT: f32 = 14.0;

impl Works {
    fn nearest<T: Copy>(of: &[((f32, f32), T)], at: (f32, f32), far: f32) -> Option<T> {
        of.iter().map(|c| ((c.0.0 - at.0).hypot(c.0.1 - at.1), c.1)).filter(|c| c.0 <= far).min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1)
    }

    /// The choice made for the bridge whose middle is `at`.
    pub fn bridge_at(&self, at: (f32, f32)) -> Option<Option<BridgeKind>> {
        Self::nearest(&self.bridges, at, KEPT)
    }

    /// How high the bridge whose middle is `at` was chosen to stand.
    pub fn height_at(&self, at: (f32, f32)) -> Option<Height> {
        Self::nearest(&self.heights, at, KEPT)
    }

    /// Choose how high the bridge at a place stands.
    pub fn set_height(&mut self, at: (f32, f32), height: Height) {
        self.heights.retain(|b| (b.0.0 - at.0).hypot(b.0.1 - at.1) > KEPT);
        self.heights.push((at, height));
    }

    /// Those of a path laid before a bridge's height was chosen.
    pub(super) fn before() -> Self {
        Self { tall: true, ..Self::default() }
    }

    pub fn centre_at(&self, at: (f32, f32)) -> Option<Centre> {
        Self::nearest(&self.centres, at, KEPT)
    }

    /// Choose the kind of the bridge at a place.
    pub fn set_bridge(&mut self, at: (f32, f32), kind: Option<BridgeKind>) {
        self.drop_bridge(at);
        self.bridges.push((at, kind));
    }

    /// Choose what stands at the crossing at a place.
    pub fn set_centre(&mut self, at: (f32, f32), centre: Centre) {
        self.drop_centre(at);
        self.centres.push((at, centre));
    }

    /// The bridge there is as the path's are.
    pub fn drop_bridge(&mut self, at: (f32, f32)) {
        self.bridges.retain(|b| (b.0.0 - at.0).hypot(b.0.1 - at.1) > KEPT);
    }

    pub fn drop_centre(&mut self, at: (f32, f32)) {
        self.centres.retain(|b| (b.0.0 - at.0).hypot(b.0.1 - at.1) > KEPT);
    }

    /// `kept` as `spans` show it now: its bridges are the ones they were
    /// while the path is changed, and one gone may come back as it was.
    pub fn keep(kept: &mut Vec<Kept>, bridge: Option<BridgeKind>, spans: &[Span]) {
        let of = matched(kept, &spans.iter().map(|s| s.at).collect::<Vec<_>>());
        let now: Vec<Kept> = spans.iter().map(|s| Kept { at: s.at, kind: (s.own || bridge.is_none()).then_some(s.instead.unwrap_or(s.kind)), own: s.own, bays: s.bays, gates: s.gates, height: s.height }).collect();
        let mut k = 0;
        kept.retain(|_| {
            k += 1;
            !of.contains(&Some(k - 1))
        });
        kept.splice(0..0, now);
        kept.truncate(64);
    }

    /// All its choices, moved with the path.
    pub fn moved(&mut self, by: (f32, f32)) {
        for p in self.bridges.iter_mut().map(|b| &mut b.0).chain(self.centres.iter_mut().map(|c| &mut c.0)).chain(self.kept.iter_mut().map(|k| &mut k.at)).chain(self.heights.iter_mut().map(|h| &mut h.0)) {
            *p = (p.0 + by.0, p.1 + by.1);
        }
    }
}

/// Which of `kept` each bridge with its middle in `at` was: the nearest
/// first, each once.
fn matched(kept: &[Kept], at: &[(f32, f32)]) -> Vec<Option<usize>> {
    let mut pairs: Vec<(f32, usize, usize)> = at.iter().enumerate().flat_map(|(i, p)| kept.iter().enumerate().map(move |(j, k)| ((k.at.0 - p.0).hypot(k.at.1 - p.1), i, j))).filter(|p| p.0 <= SAME).collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let mut out = vec![None; at.len()];
    for (_, i, j) in pairs {
        if out[i].is_none() && !out.contains(&Some(j)) {
            out[i] = Some(j);
        }
    }
    out
}

/// How two paths meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// At one height.
    Join,
    /// This one goes over the other, on its bridge.
    Over,
    /// This one goes under the other's.
    Under,
}

/// A place where a path meets another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    pub at: (f32, f32),
    /// The points of the course over it.
    pub from: usize,
    pub to: usize,
    pub how: How,
    /// How high one walks there.
    pub level: f32,
    pub centre: Centre,
    /// Whether something may stand there at all: not over a bridge, nor
    /// where two paths run along each other.
    pub able: bool,
    /// How far the place around it reaches (0: none, or no room for it).
    pub radius: f32,
}

struct Gap {
    a: usize,
    b: usize,
    /// The heights of its two banks.
    ends: (f32, f32),
    water: Option<f32>,
    /// The lowest it goes over.
    low: f32,
}

/// The longest ravine bridged, in blocks.
const WIDE: f32 = 110.0;
/// How deep a ravine is that is bridged: one less deep is filled, as every
/// hollow of a slope is.
const DEEP: f32 = 7.0;
/// How far both its walls fall at least within ten blocks of its rims: a
/// valley whose sides one can walk down is no ravine.
const SHEER: f32 = 9.0;

/// Two gaps close together are one, as are two that overlap (a bridge that
/// leaves a shore aslant reaches past the start of the next): no path touches
/// ground for five blocks.
fn join(mut out: Vec<Gap>) -> Vec<Gap> {
    out.sort_by_key(|g| g.a);
    let mut joined: Vec<Gap> = Vec::new();
    for g in out {
        match joined.last_mut() {
            Some(l) if g.a.saturating_sub(l.b) as f32 * STEP <= 5.0 => {
                if g.b >= l.b {
                    l.b = g.b;
                    l.ends.1 = g.ends.1;
                }
                l.water = match (l.water, g.water) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                l.low = l.low.min(g.low);
            }
            _ => joined.push(g),
        }
    }
    joined
}

fn gaps(ground: &mut Ground, line: &[(f32, f32)], wide: &dyn Fn(usize) -> f32, spec: &PathSpec, splits: &[(usize, usize, f32)]) -> Vec<Gap> {
    let n = line.len();
    // The land under its middle (or the water over it), and the water under
    // any part of its width.
    let mut land = Vec::with_capacity(n);
    let mut water: Vec<Option<f32>> = Vec::with_capacity(n);
    let mut low = Vec::with_capacity(n);
    // The highest under its left half and its right one; whether its left and
    // its right edge are over water, and its middle.
    let mut high: Vec<(f32, f32)> = Vec::with_capacity(n);
    let mut edges: Vec<(bool, bool)> = Vec::with_capacity(n);
    let mut mid_wet = Vec::with_capacity(n);
    for (k, &(x, z)) in line.iter().enumerate() {
        let h = heading(line, k);
        let hw = wide(k) / 2.0;
        let (mut wet, mut deep, mut up): (Option<f32>, f32, (f32, f32)) = (None, f32::MAX, (f32::MIN, f32::MIN));
        let mut edge = (false, false);
        for t in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let c = ((x - h.1 * hw * t).floor() as i32, (z + h.0 * hw * t).floor() as i32);
            if let Some((top, w)) = ground.at(c.0, c.1) {
                if let Some(w) = w {
                    wet = Some(wet.map_or(w, |o| o.max(w)));
                    edge = (edge.0 || t < -0.9, edge.1 || t > 0.9);
                }
                deep = deep.min(w.unwrap_or(top));
                let y = w.unwrap_or(top);
                up = (if t < 0.1 { up.0.max(y) } else { up.0 }, if t > -0.1 { up.1.max(y) } else { up.1 });
            }
        }
        let under = ground.at(x.floor() as i32, z.floor() as i32);
        let mid = under.map(|(top, w)| w.unwrap_or(top));
        mid_wet.push(under.is_some_and(|u| u.1.is_some()));
        edges.push(edge);
        high.push(up);
        land.push(mid.or(land.last().copied()).unwrap_or(0.0));
        water.push(wet);
        low.push(if deep == f32::MAX { land[k] } else { deep });
    }
    // The height a line from rim to rim would run at over each point.
    let far = (WIDE / STEP) as usize;
    let slide = |v: &[f32]| -> Vec<f32> {
        let mut out = Vec::with_capacity(v.len());
        let mut q: std::collections::VecDeque<usize> = Default::default();
        for k in 0..v.len() {
            while q.back().is_some_and(|&b| v[b] <= v[k]) {
                q.pop_back();
            }
            q.push_back(k);
            while q.front().is_some_and(|&f| f + far < k) {
                q.pop_front();
            }
            out.push(v[q[0]]);
        }
        out
    };
    let left = slide(&land);
    let right = {
        let back: Vec<f32> = land.iter().rev().copied().collect();
        let mut r = slide(&back);
        r.reverse();
        r
    };
    let depth: Vec<f32> = (0..n).map(|k| left[k].min(right[k]) - land[k]).collect();
    let mut out: Vec<Gap> = Vec::new();
    let steep = (10.0 * spec.grade + 3.0).max(SHEER);
    let ten = (10.0 / STEP) as usize;
    let mut k = 0;
    while k < n {
        if depth[k] <= 1.2 {
            k += 1;
            continue;
        }
        let end = (k..n).find(|&j| depth[j] <= 1.2).unwrap_or(n);
        let deepest = depth[k..end].iter().fold(0.0f32, |a, b| a.max(*b));
        let falls = |from: usize, on: bool| (0..ten).filter_map(|i| if on { from.checked_add(i) } else { from.checked_sub(i) }).filter(|j| (k..end).contains(j)).map(|j| depth[j]).fold(0.0f32, f32::max);
        if deepest >= DEEP && falls(k, true) >= steep && falls(end - 1, false) >= steep && k > 0 && end < n && (end - k) as f32 * STEP <= WIDE {
            let rim = (land[k.saturating_sub(3)], land[(end + 2).min(n - 1)]);
            let level = rim.0.min(rim.1);
            // (Along a hillside, the same side of it is in the ground all the
            // way over a hollow, which is filled; not a deep ravine, that a
            // path may hug a wall of.)
            let (p, q) = (k + (end - k) / 3, end - (end - k) / 3);
            let q = q.max(p + 1);
            let most = |side: &dyn Fn(usize) -> f32| (p..q).filter(|&j| side(j) > level - 2.0).count() * 5 > (q - p) * 3;
            if deepest < 2.0 * DEEP && (most(&|j| high[j].0) || most(&|j| high[j].1)) {
                k = end;
                continue;
            }
            let wet = water[k..end].iter().flatten().fold(None, |a: Option<f32>, w| Some(a.map_or(*w, |a| a.max(*w))));
            // As far as one of its sides is over the edge, where it leaves it
            // aslant.
            let (mut a, mut b, most) = (k, end - 1, ((wide(k) * 2.5 + 10.0) / STEP) as usize);
            let over = |j: usize| low[j] < level - 2.5;
            while a > 1 && k - a < most && over(a - 1) {
                a -= 1;
            }
            while b + 2 < n && b + 1 - end < most && over(b + 1) {
                b += 1;
            }
            // (Over it all along: the land falls beside the path, no edge.)
            if k - a >= most {
                a = k;
            }
            if b + 1 - end >= most {
                b = end - 1;
            }
            out.push(Gap { a, b, ends: (rim.0.min(level + 0.4 * (end - k) as f32 * STEP), rim.1.min(level + 0.4 * (end - k) as f32 * STEP)), water: wet, low: low[k..end].iter().fold(f32::MAX, |a, b| a.min(*b)) });
        }
        k = end;
    }
    // The rest of the water: where the middle of the path is over it, and as
    // far as its sides are. Along a shore, with one side always on land, the
    // path is built up out of the water rather than bridged.
    let inside = |k: usize, out: &[Gap]| out.iter().any(|g| (g.a..=g.b).contains(&k));
    let ravines = out.len();
    let wet = |k: usize, out: &[Gap]| water[k].is_some() && !inside(k, out);
    let mut k = 0;
    while k < n {
        if !mid_wet[k] || !wet(k, &out[..ravines]) {
            k += 1;
            continue;
        }
        // (A rock or a sandbank of a few blocks is passed over.)
        let mut end = k + 1;
        while let Some(j) = (end..(end + 8).min(n)).take_while(|&j| wet(j, &out[..ravines])).filter(|&j| mid_wet[j]).last() {
            end = j + 1;
        }
        let side = (wide(k) * 0.6 / STEP) as usize + 4;
        let around = k.saturating_sub(side)..(end + side).min(n);
        let next = end;
        if edges[around.clone()].iter().any(|e| e.0) && edges[around].iter().any(|e| e.1) {
            let (mut a, mut b) = (k, end - 1);
            let floor = out.last().filter(|_| out.len() > ravines).map_or(0, |g: &Gap| g.b + 1);
            // (Leaving it aslant takes a while; along a shore it never ends.)
            let far = ((wide(k) * 2.5 + 10.0) / STEP) as usize;
            while a > floor && k - a < far && wet(a - 1, &out[..ravines]) {
                a -= 1;
            }
            while b + 1 < n && b + 1 - end < far && wet(b + 1, &out[..ravines]) {
                b += 1;
            }
            if k - a >= far {
                a = k - side;
            }
            if b + 1 - end >= far {
                b = end - 1 + side;
            }
            let level = water[a..=b].iter().flatten().fold(f32::MIN, |a, b| a.max(*b));
            let bank = |on: bool| -> f32 {
                let near: Vec<f32> = (2..8).filter_map(|i| if on { Some(b + i).filter(|&j| j < n) } else { a.checked_sub(i) }).filter(|&j| !mid_wet[j]).map(|j| land[j]).collect();
                if near.is_empty() { level + 2.0 } else { (near.iter().sum::<f32>() / near.len() as f32).max(level + 2.0) }
            };
            let (p, q) = (bank(false), bank(true));
            let least = p.min(q) + 0.35 * (b + 1 - a) as f32 * STEP;
            out.push(Gap { a, b, ends: (p.min(least), q.min(least)), water: Some(level), low: level });
        }
        k = next;
    }
    let mut joined = join(out);
    // Where it meets another path over a gap, it stops there and goes on.
    for &(from, to, level) in splits {
        let mid = (from + to) / 2;
        let mut cut = Vec::new();
        for g in joined {
            if g.a <= mid && mid <= g.b {
                if mid > g.a + 2 {
                    cut.push(Gap { a: g.a, b: mid - 1, ends: (g.ends.0, level), ..g });
                }
                if mid + 2 < g.b {
                    cut.push(Gap { a: mid, b: g.b, ends: (level, g.ends.1), ..g });
                }
            } else {
                cut.push(g);
            }
        }
        joined = cut;
    }
    joined.retain(|g| g.b > g.a + 1);
    joined
}

/// Make the way as wide as `wide` from point `a` to point `b`, and wider past
/// them only as it flares on land. (Nor at once narrower: `wide` is a whole
/// number of blocks, the way beside it may be a little less.)
fn narrow(widths: &mut [f32], a: usize, b: usize, wide: f32) {
    let flare = |w: f32, d: usize| {
        let more = d as f32 * STEP * 0.8;
        w.min(wide + more).max(if w > wide - 0.6 { wide - more } else { w })
    };
    for (k, w) in widths.iter_mut().enumerate() {
        *w = if k < a { flare(*w, a - k) } else if k > b { flare(*w, k - b) } else { wide };
    }
}

/// Its bridges, the profile raised to their decks.
fn spans(road: &mut RoadPlan, gaps: &[Gap], spec: &PathSpec, held: &dyn Fn(usize) -> bool, under: &dyn Fn(usize) -> bool) -> Vec<Span> {
    let n = road.course.len();
    let mut out: Vec<Span> = Vec::new();
    let was = matched(&spec.works.kept, &gaps.iter().map(|g| road.course[(g.a + g.b) / 2]).collect::<Vec<_>>());
    for (i, g) in gaps.iter().enumerate() {
        let gap = (g.b - g.a + 1) as f32 * STEP;
        let mid = (g.a + g.b) / 2;
        let at = road.course[mid];
        let base = (g.ends.0 + g.ends.1) / 2.0;
        let width = road.half(mid, spec.width) * 2.0;
        // Chosen for it alone, for all of them, or as it was last shown;
        // else as the style and the gap ask.
        let was = was[i].map(|j| spec.works.kept[j]);
        let chosen = spec.works.bridge_at(at).flatten().or(was.filter(|w| w.own).and_then(|w| w.kind));
        let asked = || automatic(&spec.style, gap, base - g.low, width, g.water.is_none());
        let shown = was.and_then(|w| w.kind).filter(|_| chosen.or(spec.works.bridge).is_none());
        let instead = shown.filter(|k| !k.fits(gap, width));
        let kind = chosen.or(spec.works.bridge).or(shown.filter(|_| instead.is_none())).unwrap_or_else(asked);
        let height = spec.works.height_at(at).or(was.and_then(|w| w.height));
        // (Another path passes under it: room for it.)
        let tall = match height {
            None => spec.works.tall || (g.a..=g.b).any(under),
            Some(Height::Auto) => (g.a..=g.b).any(under),
            Some(h) => h == Height::Higher,
        };
        let was = was.filter(|w| w.kind.is_none_or(|k| k == kind));
        let bays = bridge::bays(kind, gap, was.map_or(0, |w| w.bays));
        let gates = bridge::gates(kind, gap, was.map_or(0, |w| w.gates));
        // How much it rises in its middle, and how far on the banks it
        // begins.
        let high = base - g.low;
        let (rise, before): (f32, f32) = match kind {
            BridgeKind::Arches | BridgeKind::Towers | BridgeKind::Monumental => {
                // An arch wants room under it.
                let (room, most) = match (kind == BridgeKind::Monumental, tall) {
                    (true, true) => ((gap / 5.0 + 4.0).min(11.0) + 1.0, 9.0),
                    (true, false) => ((gap / 8.0 + 3.0).min(7.0) + 1.0, 5.5),
                    (false, true) => ((gap / 5.0 + 3.0).min(8.0) + 1.0, 6.5),
                    (false, false) => ((gap / 10.0 + 2.5).min(4.5) + 1.0, 3.5),
                };
                let rise = (room - high).clamp(0.0, most);
                let least = if kind == BridgeKind::Towers { 5.0 } else { 2.0 };
                // (Its ramps no longer than half of it.)
                (rise, (1.8 * rise).min(0.45 * gap).max(least))
            }
            BridgeKind::Humpback => (if tall { (gap * 0.2 + 1.0).min(5.0) } else { (gap * 0.14 + 1.0).min(3.5) }, 2.5),
            BridgeKind::Flat => (0.0, 1.5),
            BridgeKind::Covered => (0.0, 2.5),
            BridgeKind::Rope => (-(gap * 0.1).min(5.0).min((high - 2.0).max(0.0)), 1.5),
        };
        // Chosen lower, near its banks; higher, over what it would be.
        let (rise, before) = match height {
            Some(Height::Lower) if rise >= 0.0 => (rise * 0.3, before.min(3.0)),
            Some(Height::Lower) => ((rise * 1.6).max(-(high - 1.5).max(0.0)), before),
            Some(Height::Higher) if rise < 0.0 => (rise * 0.3, before),
            Some(Height::Higher) => (rise + 2.0, (1.8 * (rise + 2.0)).min(0.45 * gap).max(before)),
            _ => (rise, before),
        };
        let steps = (before / STEP) as usize;
        let lo = out.last().map_or(0, |l: &Span| l.to + 1);
        let hi = gaps.get(i + 1).map_or(n - 1, |next| (g.b + next.a) / 2);
        let from = (0..=steps).take_while(|&j| g.a >= lo + j && !(j > 0 && held(g.a - j))).last().map_or(g.a, |j| g.a - j);
        let to = (0..=steps).take_while(|&j| g.b + j <= hi && !(j > 0 && held(g.b + j))).last().map_or(g.b, |j| g.b + j);
        let whole = (to - from).max(1) as f32 * STEP;
        // No steeper than a slab a block (a wooden arch: than stairs).
        let steepest = if kind == BridgeKind::Humpback { 0.85 } else { 0.45 };
        let ramp = if whole <= 34.0 { whole / 2.0 } else { (rise.abs() * 1.5 / steepest).max(12.0) };
        let rise = rise.clamp(-ramp * steepest / 1.5, ramp * steepest / 1.5);
        let ends = (road.profile[from], road.profile[to]);
        for k in from..=to {
            let x = (k - from) as f32 * STEP;
            let t = x / whole;
            let u = (x.min(whole - x) / ramp).clamp(0.0, 1.0);
            let line = ends.0 + (ends.1 - ends.0) * t;
            let up = if kind == BridgeKind::Rope { rise * 4.0 * t * (1.0 - t) } else { rise * u * u * (3.0 - 2.0 * u) };
            road.profile[k] = line + up;
            road.bridge[k] = true;
        }
        out.push(Span { from, to, a: g.a, b: g.b, kind, own: chosen.is_some(), at, water: g.water, instead, bays, gates, height });
    }
    // One width from end to end, that where it is the narrowest. (Two near
    // each other: a turn more for the first.)
    if !road.widths.is_empty() {
        for s in out.iter().chain(&out) {
            let wide = road.widths[s.from..=s.to].iter().fold(f32::MAX, |a, b| a.min(*b)).round().max(1.0);
            narrow(&mut road.widths, s.from, s.to, wide);
        }
    }
    out
}

/// The heights of the path through `line`, its bridges and its crossings.
pub(super) fn plan(dim: &Dimension, line: Vec<(f32, f32)>, wide: Vec<f32>, spec: &PathSpec, there: &Standing) -> (RoadPlan, Vec<Span>, Vec<Crossing>) {
    let n = line.len();
    let mut ground = Ground::new(dim.ground());
    let width = |k: usize| wide.get(k).copied().unwrap_or(spec.width);
    let cell = |k: usize| -> Cell { (line[k].0.floor() as i32, line[k].1.floor() as i32) };
    let road = RoadSpec { width: spec.width, banks: spec.banks, grade: spec.grade, bridges: false, deck: None };
    let make = |splits: &[(usize, usize, f32)], pins: &dyn Fn(usize) -> Option<f32>, steep: &dyn Fn(usize) -> f32, ground: &mut Ground| -> (RoadPlan, Vec<Span>) {
        let mut wide = wide.clone();
        let mut over = if spec.bridges { gaps(ground, &line, &width, spec, splits) } else { Vec::new() };
        if !wide.is_empty() && !over.is_empty() {
            // As wide as the path is where they land: then see again how far
            // each goes.
            let lands: Vec<(usize, usize, f32)> = over.iter().map(|g| (g.a, g.b, wide[g.a.saturating_sub(2)].min(wide[(g.b + 2).min(n - 1)]).round().max(1.0))).collect();
            for (a, b, w) in lands {
                narrow(&mut wide, a, b, w);
            }
            over = gaps(ground, &line, &|k| wide[k], spec, splits);
        }
        let gaps = over;
        let mut held: Vec<Option<f32>> = (0..n).map(pins).collect();
        for g in &gaps {
            for (j, h) in held[g.a..=g.b].iter_mut().enumerate() {
                let t = j as f32 / (g.b - g.a).max(1) as f32;
                *h = Some(g.ends.0 + (g.ends.1 - g.ends.0) * t);
            }
        }
        let mut plan = plan_graded(dim, line.clone(), wide, &road, &held, steep);
        // Along a shore, dry: never under a block over the water beside it.
        if spec.bridges {
            let mut least = f32::MIN;
            let rise = road.grade.max(0.25) * STEP;
            let wet: Vec<Option<f32>> = (0..n).map(|k| {
                let (h, hw) = (heading(&line, k), plan.half(k, spec.width));
                [-1.0, 0.0, 1.0].iter().filter_map(|t| ground.at((line[k].0 - h.1 * hw * t).floor() as i32, (line[k].1 + h.0 * hw * t).floor() as i32)?.1).reduce(f32::max)
            }).collect();
            for k in (0..n).chain((0..n).rev()) {
                least = (least - rise).max(wet[k].filter(|_| held[k].is_none()).map_or(f32::MIN, |w| w + 1.0));
                if held[k].is_none() {
                    plan.profile[k] = plan.profile[k].max(least);
                }
            }
        }
        let spans = spans(&mut plan, &gaps, spec, &|k| pins(k).is_some(), &|k| pins(k).is_none() && there.walk.contains_key(&cell(k)));
        (plan, spans)
    };
    // As if nothing were there, to know at what height it comes to each.
    let (alone, over) = make(&[], &|_| None, &|_| 0.0, &mut ground);
    let walked = |k: usize| there.walk.get(&cell(k)).copied();
    let mut crossings: Vec<Crossing> = Vec::new();
    let mut k = 0;
    while k < n {
        let Some((_, other, _)) = walked(k) else {
            k += 1;
            continue;
        };
        // To its last point on that path, a few blocks off it let by.
        let mut to = k;
        while let Some(j) = (to + 1..(to + 9).min(n)).find(|&j| walked(j).is_some_and(|w| w.1 == other)) {
            to = j;
        }
        let mid = (k + to) / 2;
        let level = (k..=to).filter_map(walked).map(|w| w.0).sum::<f32>() / (k..=to).filter(|&j| walked(j).is_some()).count().max(1) as f32;
        let bridged = over.iter().any(|s| (s.a..=s.b).contains(&mid));
        let natural = alone.profile[mid];
        let passes = |lo: f32, hi: f32| (k..=to).all(|j| there.solid.get(&cell(j)).is_none_or(|ys| !ys.iter().any(|&y| (y as f32) < hi && y as f32 + 1.0 > lo)));
        let how = if bridged && natural - level >= 4.5 {
            How::Over
        } else if level - natural >= 4.0 && (k..=to).all(|j| walked(j).is_none_or(|w| w.2)) && passes(natural, natural + 3.0) {
            How::Under
        } else {
            How::Join
        };
        // Its middle: that of the other's columns around.
        let (mx, mz) = line[mid];
        let r = (width(mid) / 2.0 + 2.0).max(3.0) as i32;
        let (mut sum, mut count) = ((0.0, 0.0), 0.0);
        for dz in -r..=r {
            for dx in -r..=r {
                let c = (mx.floor() as i32 + dx, mz.floor() as i32 + dz);
                if there.walk.get(&c).is_some_and(|w| w.1 == other) {
                    sum = (sum.0 + c.0 as f32 + 0.5, sum.1 + c.1 as f32 + 0.5);
                    count += 1.0;
                }
            }
        }
        let at = if count > 0.0 { (sum.0 / count, sum.1 / count) } else { line[mid] };
        let short = (to - k) as f32 * STEP <= 24.0;
        let able = how == How::Join && short && !there.walk.get(&cell(mid)).is_some_and(|w| w.2) && !over.iter().any(|s| s.from <= to && s.to >= k);
        let centre = if !able {
            Centre::Nothing
        } else {
            spec.works.centre_at(at).or_else(|| there.centres.iter().find(|c| (c.0.0 - at.0).hypot(c.0.1 - at.1) <= KEPT).map(|c| c.1)).unwrap_or(spec.works.centre)
        };
        let radius = if centre == Centre::Nothing { 0.0 } else { reach(centre, width(mid)) };
        crossings.push(Crossing { at, from: k, to, how, level, centre, able, radius });
        k = to + 1;
    }
    // (A place that would stand in water or in a house is not made.)
    for c in crossings.iter_mut().filter(|c| c.radius > 0.0) {
        let r = c.radius.ceil() as i32;
        let clear = (-r..=r).flat_map(|dz| (-r..=r).map(move |dx| (dx, dz))).filter(|d| (d.0 as f32).hypot(d.1 as f32) <= c.radius).all(|d| {
            let q = (c.at.0.floor() as i32 + d.0, c.at.1.floor() as i32 + d.1);
            !there.built.contains(&q) && ground.at(q.0, q.1).is_some_and(|g| g.1.is_none())
        });
        if !clear {
            c.radius = 0.0;
        }
    }
    if crossings.iter().all(|c| c.how != How::Join) {
        return (alone, over, crossings);
    }
    let mut pins: HashMap<usize, f32> = HashMap::new();
    let mut steep = vec![0.0f32; n];
    let mut splits = Vec::new();
    for c in crossings.iter().filter(|c| c.how == How::Join) {
        splits.push((c.from, c.to, c.level));
        for k in c.from..=c.to {
            pins.insert(k, walked(k).map_or(c.level, |w| w.0));
        }
        if c.radius > 0.0 {
            for (k, p) in line.iter().enumerate() {
                if (p.0 - c.at.0).hypot(p.1 - c.at.1) <= c.radius + 0.5 {
                    pins.insert(k, c.level.round());
                }
            }
        }
        // Far under or over it, it climbs there by stairs rather than on a
        // long bank of earth.
        let far = (alone.profile[(c.from + c.to) / 2] - c.level).abs();
        if far >= 1.5 {
            let near = ((far * 1.6 + 2.0) / STEP) as usize;
            for s in &mut steep[c.from.saturating_sub(near)..(c.to + near + 1).min(n)] {
                *s = 0.8;
            }
        }
    }
    let (road, spans) = make(&splits, &|k| pins.get(&k).copied(), &|k| steep[k], &mut ground);
    (road, spans, crossings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_that_overlap_are_one() {
        let gap = |a: usize, b: usize, end: f32| Gap { a, b, ends: (64.0, end), water: Some(62.0), low: 62.0 };
        // The first reaches past the start of the second, and past the end of
        // the third.
        let all = join(vec![gap(60, 90, 70.0), gap(10, 65, 66.0), gap(70, 80, 99.0), gap(200, 220, 71.0)]);
        assert_eq!(all.iter().map(|g| (g.a, g.b, g.ends.1)).collect::<Vec<_>>(), [(10, 90, 70.0), (200, 220, 71.0)]);
    }
}
