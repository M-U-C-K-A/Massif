//! What was drawn for the steps of a pack's layout (main and secondary
//! roads, squares, gates, walls, painted zones), in blocks: the village is
//! built from it rather than from roads of its own.

use super::roads::{Cells, Road, RoadKind, Roads, route};
use super::walls::Walls;
use super::{Area, dist2};
use crate::ground::Ground;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// A zone painted in cells of `size` blocks, and what it does.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Zone {
    /// The tag of the variants built only there ("rich", "harbour").
    pub tag: String,
    pub size: i32,
    /// Its cells' corners, in blocks.
    pub cells: Vec<[i32; 2]>,
    /// The share of its land built on, 0–1, if not the village's.
    pub density: Option<f32>,
    /// The building types built in it, with their weights, in place of
    /// the village's shares; none: the village's.
    pub types: Vec<(String, f32)>,
}

impl Zone {
    /// Whether column (x, z) is in it.
    pub fn contains(&self, x: i32, z: i32) -> bool {
        let s = self.size.max(1);
        self.cells.contains(&[x.div_euclid(s) * s, z.div_euclid(s) * s])
    }

    /// The middles of its cells.
    fn middles(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        let h = self.size.max(1) / 2;
        self.cells.iter().map(move |c| [c[0] + h, c[1] + h])
    }
}

/// The columns of a road's middle, block by block.
type Line = Vec<[i32; 2]>;

/// What was drawn for a village's steps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    /// The main roads, each the points clicked.
    pub main: Vec<Vec<[i32; 2]>>,
    /// The secondary roads; none: Massif routes lanes off the main ones.
    pub side: Vec<Vec<[i32; 2]>>,
    /// The squares; none: one in the middle of the first main road.
    pub squares: Vec<[i32; 2]>,
    /// The gates in the walls.
    pub gates: Vec<[i32; 2]>,
    /// The walls, the points clicked round (closed).
    pub walls: Vec<[i32; 2]>,
    pub zones: Vec<Zone>,
    /// The buildings composed round the first square, in order.
    pub centre: Vec<super::layout::CentreRule>,
    /// How far in blocks the village grows round its square when no road
    /// is drawn for it to follow.
    pub reach: i32,
    /// Whether its area was painted (its Area step): it grows over all of
    /// it, its houses as many as it holds.
    pub painted: bool,
    /// How much the corners of its roads drawn are rounded, 0 (as drawn)
    /// to 1: the village's Curves.
    pub curves: f32,
}

impl Plan {
    /// The columns of its main and its secondary roads drawn, block by
    /// block: as drawn, or their corners rounded by its Curves within
    /// `area` (see [`round_roads`]), those `main_w` or `side_w` wide, 2 blocks
    /// or less, without a jog.
    pub fn drawn(&self, area: &Area, main_w: i32, side_w: i32) -> (Vec<Line>, Vec<Line>) {
        let lines: Vec<Line> = self.main.iter().chain(&self.side).filter(|l| l.len() >= 2).cloned().collect();
        let n = self.main.iter().filter(|l| l.len() >= 2).count();
        let mut out: Vec<Line> = if self.curves <= 0.0 {
            lines.iter().map(|l| blocks(l)).collect()
        } else {
            let meets: Vec<[i32; 2]> = self.squares.iter().chain(&self.gates).copied().collect();
            let lines = round_roads(&lines, self.curves, &|x, z| area.contains(x, z), &meets);
            lines.iter().enumerate().map(|(k, l)| lay(l, if k < n { main_w } else { side_w } <= 2)).collect()
        };
        let side = out.split_off(n);
        (out, side)
    }

    /// Whether there is enough to build from: a main road, or a square
    /// for the village to grow round.
    pub fn usable(&self) -> bool {
        self.main.iter().any(|l| l.len() >= 2) || !self.squares.is_empty()
    }

    /// The zone column (x, z) is in, the last painted first.
    pub fn zone_at(&self, x: i32, z: i32) -> Option<&Zone> {
        self.zones.iter().rev().find(|zn| zn.contains(x, z))
    }

    /// The middles of the village's districts: its squares, else the
    /// middle of its first main road.
    pub fn centres(&self) -> Vec<[i32; 2]> {
        if !self.squares.is_empty() {
            return self.squares.clone();
        }
        let line = self.main.iter().find(|l| l.len() >= 2).map(|l| blocks(l)).unwrap_or_default();
        line.get(line.len() / 2).copied().into_iter().collect()
    }
}

/// How far at most a bend begins before its corner and ends after it, and
/// how far at most it passes from it, in blocks.
pub const BEND: f32 = 40.0;
const OFF: f32 = 12.0;

/// The line through `points` with its corners rounded by `amount` (0: as
/// drawn, 1: the most), its ends where they are: at each corner an arc of
/// circle from the side before to the side after, leaving each where it
/// runs along it, so within the corner, never past it nor looped. It begins
/// `amount` of half the shorter side before the corner (BEND blocks at
/// most), nearer where it would pass more than `amount` of OFF blocks from
/// it: the longer the sides, the wider the bend; the sharper the corner,
/// the further from it. Narrower, or none, where it would leave `inside`
/// while the corner drawn does not, or miss one of the points `meets`
/// (squares, gates) that the line drawn goes through.
pub fn curve(points: &[[i32; 2]], amount: f32, inside: &dyn Fn(i32, i32) -> bool, meets: &[[i32; 2]]) -> Vec<[f32; 2]> {
    let mut p: Vec<[f32; 2]> = Vec::new();
    for q in points {
        let q = [q[0] as f32, q[1] as f32];
        if p.last() != Some(&q) {
            p.push(q);
        }
    }
    if amount <= 0.0 || p.len() < 3 {
        return p;
    }
    let amount = amount.min(1.0);
    let within = |line: &[[f32; 2]]| line.windows(2).all(|w| {
        let n = (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs()).ceil().max(1.0) as usize;
        (0..=n).all(|k| {
            let t = k as f32 / n as f32;
            inside((w[0][0] + (w[1][0] - w[0][0]) * t).round() as i32, (w[0][1] + (w[1][1] - w[0][1]) * t).round() as i32)
        })
    });
    let mut out = vec![p[0]];
    for i in 1..p.len() - 1 {
        let (a, b, c) = (p[i - 1], p[i], p[i + 1]);
        let (lu, lv) = ((b[0] - a[0]).hypot(b[1] - a[1]), (c[0] - b[0]).hypot(c[1] - b[1]));
        let (u, v) = ([(b[0] - a[0]) / lu, (b[1] - a[1]) / lu], [(c[0] - b[0]) / lv, (c[1] - b[1]) / lv]);
        // How much it turns, and to which side.
        let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
        let (half, side) = (turn.abs() / 2.0, turn.signum());
        let mut d = amount * (lu.min(lv) / 2.0).min(BEND).min(OFF / (half / 2.0).tan().max(1e-3));
        let bend = loop {
            // (Too short, too flat or too sharp to show.)
            let r = d / half.tan();
            if d < 1.0 || r < 1.0 || half < 0.02 {
                break None;
            }
            let q1 = [b[0] - u[0] * d, b[1] - u[1] * d];
            let q2 = [b[0] + v[0] * d, b[1] + v[1] * d];
            let o = [q1[0] - u[1] * side * r, q1[1] + u[0] * side * r];
            let e = [q1[0] - o[0], q1[1] - o[1]];
            let n = (r * turn.abs()).ceil().max(2.0) as usize;
            let mut arc: Vec<[f32; 2]> = (0..n).map(|k| {
                let (sin, cos) = (turn * k as f32 / n as f32).sin_cos();
                [o[0] + e[0] * cos - e[1] * sin, o[1] + e[0] * sin + e[1] * cos]
            }).collect();
            arc.push(q2);
            let corner = [q1, b, q2];
            let met = meets.iter().all(|m| {
                let m = [m[0] as f32, m[1] as f32];
                nearest(&corner, m).0 > 2.0 || nearest(&arc, m).0 <= 2.0
            });
            if met && (within(&arc) || !within(&corner)) {
                break Some(arc);
            }
            d /= 1.5;
        };
        match bend {
            Some(arc) => out.extend(arc),
            None => out.push(b),
        }
    }
    out.push(p[p.len() - 1]);
    out
}

/// A village's roads drawn through `lines`, each the points clicked, with
/// their corners rounded by `amount` (see [`curve`]). One that ends at a
/// bend of another, as drawn or at any amount, meets it where it now
/// passes: cut where it crosses it, else gone on to it.
pub fn round_roads(lines: &[Vec<[i32; 2]>], amount: f32, inside: &dyn Fn(i32, i32) -> bool, meets: &[[i32; 2]]) -> Vec<Vec<[f32; 2]>> {
    let out: Vec<Vec<[f32; 2]>> = lines.iter().map(|l| curve(l, amount, inside, meets)).collect();
    if amount <= 0.0 {
        return out;
    }
    // The end of road `k` at `e`, come from `from`: where it is now, and
    // whether that is a point more.
    let end = |k: usize, e: [i32; 2], from: [i32; 2]| -> Option<([i32; 2], bool)> {
        let at = [e[0] as f32, e[1] as f32];
        let bends = |l: &[[i32; 2]]| {
            let (lo, hi) = l.iter().fold(([i32::MAX; 2], [i32::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
            l.len() >= 3 && (0..2).all(|i| e[i] >= lo[i] - 2 && e[i] <= hi[i] + 2)
        };
        let (_, j, q) = (0..lines.len()).filter(|&j| j != k && bends(&lines[j])).filter_map(|j| {
            let (off, q) = nearest(&out[j], at);
            (off > 2.0 && [0.0, 0.25, 0.5, 0.75, 1.0].iter().any(|a| nearest(&curve(&lines[j], *a, inside, meets), at).0 <= 2.0)).then_some((off, j, q))
        }).min_by(|a, b| a.0.total_cmp(&b.0))?;
        let n = (from[0] - e[0]).abs().max((from[1] - e[1]).abs());
        let cut = (1..n).map(|s| {
            let t = s as f32 / n as f32;
            [at[0] + (from[0] - e[0]) as f32 * t, at[1] + (from[1] - e[1]) as f32 * t]
        }).find(|c| nearest(&out[j], *c).0 <= 0.75);
        let to = |c: [f32; 2]| [c[0].round() as i32, c[1].round() as i32];
        Some(cut.map_or((to(q), true), |c| (to(c), false)))
    };
    lines.iter().enumerate().map(|(k, l)| {
        let mut l = l.clone();
        let n = l.len();
        if n < 2 {
            return out[k].clone();
        }
        let (first, last) = (end(k, l[0], l[1]), end(k, l[n - 1], l[n - 2]));
        match last {
            Some((q, true)) => l.push(q),
            Some((q, false)) => l[n - 1] = q,
            None => {}
        }
        match first {
            Some((q, true)) => l.insert(0, q),
            Some((q, false)) => l[0] = q,
            None => {}
        }
        if first.is_none() && last.is_none() { out[k].clone() } else { curve(&l, amount, inside, meets) }
    }).collect()
}

/// The point of `line` nearest `p`, and how far it is.
pub fn nearest(line: &[[f32; 2]], p: [f32; 2]) -> (f32, [f32; 2]) {
    let one = line.first().map_or((f32::INFINITY, p), |a| ((a[0] - p[0]).hypot(a[1] - p[1]), *a));
    line.windows(2).map(|w| {
        let (a, d) = (w[0], [w[1][0] - w[0][0], w[1][1] - w[0][1]]);
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6)).clamp(0.0, 1.0);
        let q = [a[0] + d[0] * t, a[1] + d[1] * t];
        ((q[0] - p[0]).hypot(q[1] - p[1]), q)
    }).fold(one, |a, b| if b.0 < a.0 { b } else { a })
}

/// The columns of `line`, block by block, each the next one's neighbour (on
/// a side or a corner), without steps back, loops or two steps where one
/// diagonal does; `narrow`, without a jog either (see [`without_jogs`]).
fn lay(line: &[[f32; 2]], narrow: bool) -> Vec<[i32; 2]> {
    let mut cells: Vec<[i32; 2]> = Vec::new();
    for w in line.windows(2) {
        let (p, q) = (w[0], w[1]);
        let n = (q[0] - p[0]).abs().max((q[1] - p[1]).abs()).ceil().max(1.0) as usize;
        for s in 0..=n {
            let t = s as f32 / n as f32;
            let c = [(p[0] + (q[0] - p[0]) * t).round() as i32, (p[1] + (q[1] - p[1]) * t).round() as i32];
            if cells.last() != Some(&c) {
                cells.push(c);
            }
        }
    }
    let cells = tidy(&cells);
    if narrow { without_jogs(&cells) } else { cells }
}

/// The steps from each of `cells` to the next.
fn steps_of(cells: &[[i32; 2]]) -> Vec<[i32; 2]> {
    cells.windows(2).map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]]).collect()
}

/// The cells from `first` by `steps`.
fn walk(first: [i32; 2], steps: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let mut c = first;
    std::iter::once(first).chain(steps.iter().map(|d| {
        c = [c[0] + d[0], c[1] + d[1]];
        c
    })).collect()
}

/// A line of cells, each the next one's neighbour, cleaned: a cell passed
/// twice cuts out the loop between; a step and its way back go; two steps
/// along both axes are the diagonal between them, and two diagonals that
/// come back across (a wiggle) two steps straight on.
fn tidy(cells: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = Vec::new();
    let mut at: std::collections::HashMap<[i32; 2], usize> = std::collections::HashMap::new();
    for &c in cells {
        if let Some(&k) = at.get(&c) {
            for gone in out.drain(k + 1..) {
                at.remove(&gone);
            }
            continue;
        }
        at.insert(c, out.len());
        out.push(c);
    }
    let Some(&first) = out.first() else { return out };
    let mut d = steps_of(&out);
    let axis = |v: [i32; 2]| (v[0] == 0) != (v[1] == 0);
    loop {
        let mut changed = false;
        let mut i = 0;
        while i + 1 < d.len() {
            let (a, b) = (d[i], d[i + 1]);
            let sum = [a[0] + b[0], a[1] + b[1]];
            if sum == [0, 0] {
                d.drain(i..i + 2);
                changed = true;
                continue;
            }
            if axis(a) && axis(b) && a != b {
                d.splice(i..i + 2, [sum]);
                changed = true;
                continue;
            }
            if !axis(a) && !axis(b) && a != b && (sum[0] == 0 || sum[1] == 0) {
                let half = [sum[0] / 2, sum[1] / 2];
                d[i] = half;
                d[i + 1] = half;
                changed = true;
            }
            i += 1;
        }
        if !changed {
            break;
        }
    }
    walk(first, &d)
}

/// A narrow road's line without a jog (a single step off a run along an
/// axis and back into it, which its blocks show as a notch): the step
/// brought beside the next one like it after the run, or moved to the
/// run's end, the line between shifted a block.
fn without_jogs(cells: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let Some(&first) = cells.first() else { return Vec::new() };
    let mut d = steps_of(cells);
    let axis = |v: [i32; 2]| (v[0] == 0) != (v[1] == 0);
    for _ in 0..2 * d.len() {
        let Some(i) = (1..d.len().saturating_sub(1)).find(|&i| axis(d[i - 1]) && d[i] != d[i - 1] && d[i + 1] == d[i - 1]) else { break };
        let a = d[i - 1];
        let e = (i + 1..d.len()).find(|&k| d[k] != a).unwrap_or(d.len());
        if e < d.len() && d[e] == d[i] {
            d[i + 1..=e].rotate_right(1);
        } else {
            d[i..e].rotate_left(1);
        }
    }
    walk(first, &d)
}

/// The columns of the line through `points`, block by block.
pub fn blocks(points: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = Vec::new();
    for w in points.windows(2) {
        let (p, q) = (w[0], w[1]);
        let n = (q[0] - p[0]).abs().max((q[1] - p[1]).abs()).max(1);
        for s in 0..=n {
            let t = s as f32 / n as f32;
            let c = [(p[0] as f32 + (q[0] - p[0]) as f32 * t).round() as i32, (p[1] as f32 + (q[1] - p[1]) as f32 * t).round() as i32];
            if out.last() != Some(&c) {
                out.push(c);
            }
        }
    }
    if points.len() == 1 {
        out.push(points[0]);
    }
    out
}

/// The roads drawn, within the area: the main ones `main_w` wide, the
/// secondary ones `side_w`, a square round each centre; then lanes
/// routed into the zones where the roads leave much of one out.
/// How many of them were drawn (the first ones), which are kept as they
/// are when the lanes no door opens on go.
#[allow(clippy::too_many_arguments)]
pub fn roads(ground: &dyn Ground, area: &Area, blocked: &Cells, plan: &Plan, centres: &[[i32; 2]], main_w: i32, side_w: i32, square_w: i32) -> (Roads, usize) {
    let inside = |l: Vec<[i32; 2]>| l.into_iter().filter(|p| area.contains(p[0], p[1])).collect::<Vec<_>>();
    let mut lines: Vec<Road> = Vec::new();
    let (main, side) = plan.drawn(area, main_w, side_w);
    for l in main {
        lines.push(Road { points: inside(l), kind: RoadKind::Main, width: main_w });
    }
    for l in side {
        lines.push(Road { points: inside(l), kind: RoadKind::Side, width: side_w });
    }
    lines.retain(|r| r.points.len() >= 2);
    for &c in centres {
        lines.push(Road { points: vec![c], kind: RoadKind::Square, width: square_w });
    }
    let drawn = lines.len();
    // Lanes into each zone, from the nearest road to the part of it
    // farthest from any, as long as some of it is more than 24 blocks
    // from a road (three at most).
    for zone in &plan.zones {
        for _ in 0..3 {
            let near = |p: [i32; 2]| lines.iter().filter(|r| r.kind != RoadKind::Square).flat_map(|r| &r.points).map(|q| dist2(p, *q)).min().unwrap_or(i64::MAX);
            let Some(far) = zone.middles().filter(|m| area.contains(m[0], m[1])).max_by_key(|m| near(*m)) else { break };
            if near(far) <= 24 * 24 {
                break;
            }
            let Some(from) = lines.iter().filter(|r| r.kind != RoadKind::Square).flat_map(|r| r.points.iter().copied()).min_by_key(|q| dist2(*q, far)) else { break };
            let line = route(ground, area, blocked, from, far, 2);
            if line.len() < 6 {
                break;
            }
            lines.push(Road { points: line, kind: RoadKind::Side, width: side_w });
        }
    }
    (Roads { lines, extra: Vec::new(), drawn, joined: false, rounded: if plan.curves > 0.0 { drawn } else { 0 } }, drawn)
}

/// The sides of the first square the buildings of the centre take, by
/// `rules` in turn: the first that faces the square on a side of its own
/// (drawn from `seed`), one beside another on the next side round, one
/// beside the square on the next free one. With the building type each
/// side holds.
pub fn centre_sides(rules: &[super::layout::CentreRule], seed: u64) -> Vec<(String, super::Side)> {
    use super::Side;
    let mut rng = crate::rng::Rng::new(seed ^ 0x6365_6e74);
    let first = Side::ALL[rng.between(0, 3) as usize];
    let mut out: Vec<(String, Side)> = Vec::new();
    let next = |s: Side| match s {
        Side::North => Side::East,
        Side::East => Side::South,
        Side::South => Side::West,
        Side::West => Side::North,
    };
    for r in rules {
        let free = |s: Side, out: &[(String, Side)]| !out.iter().any(|o| o.1 == s);
        let side = match &r.place {
            super::layout::Place::Faces => {
                let want = if out.is_empty() { first } else { out[0].1.opposite() };
                (0..4).scan(want, |s, _| { let c = *s; *s = next(c); Some(c) }).find(|s| free(*s, &out))
            }
            super::layout::Place::Beside(of) => {
                let from = out.iter().find(|o| &o.0 == of).map_or(first, |o| next(o.1));
                (0..4).scan(from, |s, _| { let c = *s; *s = next(c); Some(c) }).find(|s| free(*s, &out))
            }
        };
        if let Some(side) = side {
            out.push((r.kind.clone(), side));
        }
    }
    out
}

/// The column before the door of the centre's building on `side` of the
/// square at `c`, `square_w` wide, among the centre's `sides`: two blocks
/// off its edge (six out of a square of nine), and moved along its side
/// away from a building on a side next to it, so that the two stand side
/// by side rather than across the corner.
pub fn centre_door(c: [i32; 2], side: super::Side, sides: &[super::Side], square_w: i32) -> [i32; 2] {
    let n = side.step();
    let (out, along) = (square_w / 2 + 2, square_w / 2 + 3);
    let mut door = [c[0] + n[0] * out, c[1] + n[1] * out];
    for o in sides.iter().filter(|o| **o != side && **o != side.opposite()) {
        let m = o.step();
        door = [door[0] - m[0] * along, door[1] - m[1] * along];
    }
    door
}

/// Keep the relative arrangement and try the other rotations when an
/// actual footprint would be in a pond, over a stroke or a path of the
/// Path tool, or out of bounds.
/// Ties favour the pack's seeded choice. The fitter still checks slope,
/// neighbours, walls and the final variant before building.
pub fn fit_centre(ground: &dyn Ground, area: &Area, theme: &super::pack::Theme, roads: &Roads, c: [i32; 2], mut sides: Vec<(String, super::Side)>) -> Vec<(String, super::Side)> {
    use super::Side;
    if sides.is_empty() {
        return sides;
    }
    let fixed = Roads { lines: roads.lines.iter().take(roads.drawn).cloned().collect(), rounded: roads.rounded, ..Roads::default() }.cells(area);
    let mut best = sides.clone();
    let mut score = 0;
    for _ in 0..4 {
        let all: Vec<Side> = sides.iter().map(|s| s.1).collect();
        let fits = sides.iter().filter(|(kind, side)| {
            let Some(t) = theme.kind(kind) else { return true };
            let door = centre_door(c, *side, &all, theme.square_width());
            t.variants.iter().any(|v| {
                let b = super::buildings::fit(v, door, 0, side.opposite()).2;
                !area.paths.under(b.min, b.max) && (b.min[2]..=b.max[2]).all(|z| (b.min[0]..=b.max[0]).all(|x| area.contains(x, z) && !fixed.contains_key(&(x, z)) && !super::height(ground, x, z).1))
            })
        }).count();
        if fits == sides.len() {
            return sides;
        }
        if fits > score {
            score = fits;
            best.clone_from(&sides);
        }
        for (_, s) in &mut sides {
            *s = match s { Side::North => Side::East, Side::East => Side::South, Side::South => Side::West, Side::West => Side::North };
        }
    }
    best
}

/// Lanes that wind out of the square at `centre` to `reach` blocks: five
/// to seven, leaving it between the sides `taken` by the buildings of the
/// centre, each bent through a point off its straight line and routed
/// along the land, with a branch off most. `width` wide, the branches a
/// block less (two at least).
#[allow(clippy::too_many_arguments, dead_code)]
pub fn organic(ground: &dyn Ground, area: &Area, blocked: &Cells, centre: [i32; 2], reach: i32, taken: &[super::Side], width: i32, seed: u64) -> Vec<Road> {
    use std::f32::consts::{PI, TAU};
    let mut rng = crate::rng::Rng::new(seed ^ 0x6c61_6e65);
    let mut out: Vec<Road> = Vec::new();
    let mut radials: Vec<(f32, Vec<[i32; 2]>)> = Vec::new();
    let n = rng.between(6, 8);
    let base = rng.float() * TAU;
    let angle_of = |s: super::Side| {
        let d = s.step();
        (d[1] as f32).atan2(d[0] as f32)
    };
    let along = |from: [i32; 2], a: f32, d: f32| [from[0] + (a.cos() * d).round() as i32, from[1] + (a.sin() * d).round() as i32];
    let bent = |out: &mut Vec<[i32; 2]>, rng: &mut crate::rng::Rng, from: [i32; 2], to: [i32; 2]| {
        let (dx, dz) = ((to[0] - from[0]) as f32, (to[1] - from[1]) as f32);
        let len = (dx * dx + dz * dz).sqrt().max(1.0);
        let off = len * (0.18 + rng.float() * 0.12) * if rng.chance(0.5) { 1.0 } else { -1.0 };
        let mid = [from[0] + (dx * 0.5 - dz / len * off).round() as i32, from[1] + (dz * 0.5 + dx / len * off).round() as i32];
        let a = route(ground, area, blocked, from, mid, 2);
        let b = route(ground, area, blocked, mid, to, 2);
        if a.len() >= 2 && b.len() >= 2 {
            let mut line = a;
            line.extend(b.into_iter().skip(1));
            out.extend(rounded(&line, area, blocked));
        }
    };
    for k in 0..n {
        let mut a = base + k as f32 * TAU / n as f32 + (rng.float() - 0.5) * 0.5;
        // Between the buildings of the centre: turned out past their
        // corners rather than through them.
        for s in taken {
            let d = (a - angle_of(*s) + PI).rem_euclid(TAU) - PI;
            if d.abs() < PI / 4.0 {
                a = angle_of(*s) + d.signum() * PI / 4.0;
            }
        }
        let start = along(centre, a, 6.0);
        // Out of the middle where the square's edge is kept (for stalls).
        let start = if blocked.contains(&(start[0], start[1])) { centre } else { start };
        let mut d = reach as f32 * (0.7 + rng.float() * 0.3);
        let mut end = along(centre, a, d);
        while d > 20.0 && (!area.contains(end[0], end[1]) || super::height(ground, end[0], end[1]).1) {
            d -= 6.0;
            end = along(centre, a, d);
        }
        if d <= 20.0 {
            continue;
        }
        let mut line = Vec::new();
        bent(&mut line, &mut rng, start, end);
        if line.len() < 10 {
            continue;
        }
        // Branches off it, to either side.
        for at in [0.4, 0.7] {
            if line.len() <= 30 || !rng.chance(0.75) {
                continue;
            }
            let k = (line.len() as f32 * at) as usize;
            let (p, q) = (line[k], line[(k + 3).min(line.len() - 1)]);
            let dir = ((q[1] - p[1]) as f32).atan2((q[0] - p[0]) as f32) + if rng.chance(0.5) { 1.0 } else { -1.0 } * (0.9 + rng.float() * 0.5);
            let to = along(p, dir, d * (0.35 + rng.float() * 0.2));
            if area.contains(to[0], to[1]) && !super::height(ground, to[0], to[1]).1 {
                let mut branch = Vec::new();
                bent(&mut branch, &mut rng, p, to);
                if branch.len() >= 10 {
                    out.push(Road { points: branch, kind: RoadKind::Side, width: (width - 1).max(2) });
                }
            }
        }
        radials.push((a.rem_euclid(TAU), line.clone()));
        out.push(Road { points: line, kind: RoadKind::Main, width });
    }
    // Cross lanes from each lane to the next, halfway out (and near their
    // ends in a large village): streets across the land between them, for
    // houses to face, never alongside them.
    radials.sort_by(|a, b| a.0.total_cmp(&b.0));
    let m = radials.len();
    for i in 0..if m >= 3 { m } else { 0 } {
        let (a, b) = (&radials[i].1, &radials[(i + 1) % m].1);
        let gap = (radials[(i + 1) % m].0 - radials[i].0).rem_euclid(TAU);
        if gap > PI * 0.8 {
            continue;
        }
        for at in if reach >= 70 { &[0.45, 0.8][..] } else { &[0.5][..] } {
            let (p, q) = (a[((a.len() as f32 * at) as usize).min(a.len() - 1)], b[((b.len() as f32 * at) as usize).min(b.len() - 1)]);
            if dist2(p, q) < 18 * 18 || dist2(p, q) > 90 * 90 {
                continue;
            }
            let mut cross = Vec::new();
            bent(&mut cross, &mut rng, p, q);
            // Not alongside a road already there (its ends join two).
            let mid = &cross[cross.len().min(8)..cross.len().saturating_sub(8)];
            let beside = mid.iter().filter(|c| out.iter().any(|r| r.points.iter().any(|p| dist2(*p, **c) <= 100))).count();
            if cross.len() >= 12 && beside <= 4 {
                out.push(Road { points: cross, kind: RoadKind::Side, width: (width - 1).max(2) });
            }
        }
    }
    out
}

/// The walls drawn: the line through the points clicked round, closed, a
/// tower at each, a gate at each gate drawn near the line and wherever a
/// main road, a lane drawn or a path of the Path tool crosses it.
pub fn walls(area: &Area, roads: &Roads, plan: &Plan) -> Option<Walls> {
    if plan.walls.len() < 3 {
        return None;
    }
    let mut ring = plan.walls.clone();
    ring.push(plan.walls[0]);
    let mut line = blocks(&ring);
    line.pop();
    let mut gates: Vec<[i32; 2]> = Vec::new();
    let add = |g: [i32; 2], gates: &mut Vec<[i32; 2]>| {
        if gates.iter().all(|h| (h[0] - g[0]).abs() + (h[1] - g[1]).abs() > 6) {
            gates.push(g);
        }
    };
    for g in &plan.gates {
        if let Some(p) = line.iter().copied().min_by_key(|p| dist2(*p, *g))
            && dist2(p, *g) <= 8 * 8
        {
            add(p, &mut gates);
        }
    }
    let cells = roads.cells(area);
    let main: HashSet<(i32, i32)> = cells.iter().filter(|(_, k)| **k == RoadKind::Main).map(|(c, _)| *c).collect();
    // (And where a lane drawn crosses them: drawn through the walls, it
    // passes.)
    let lanes: HashSet<(i32, i32)> = plan.drawn(area, 3, 3).1.into_iter().flatten().map(|p| (p[0], p[1])).collect();
    for p in &line {
        let lane = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| lanes.contains(&(p[0] + dx, p[1] + dz)));
        if main.contains(&(p[0], p[1])) || lane || area.paths.is_way((p[0], p[1])) {
            add(*p, &mut gates);
        }
    }
    let mut corners: Vec<[i32; 2]> = Vec::new();
    for &p in &plan.walls {
        if corners.iter().all(|&q| dist2(p, q) >= 144) {
            corners.push(p);
        }
    }
    Some(Walls { line, corners, gates })
}

/// A line of columns with its corners rounded: its points every third
/// one cut in twice (Chaikin's corners), then block by block again; the
/// line as it was if the rounded one would cross what it keeps out of.
fn rounded(line: &[[i32; 2]], area: &Area, blocked: &Cells) -> Vec<[i32; 2]> {
    if line.len() < 7 {
        return line.to_vec();
    }
    let mut pts: Vec<[f32; 2]> = line.iter().step_by(3).map(|p| [p[0] as f32, p[1] as f32]).collect();
    let last = line[line.len() - 1];
    if pts.last() != Some(&[last[0] as f32, last[1] as f32]) {
        pts.push([last[0] as f32, last[1] as f32]);
    }
    for _ in 0..2 {
        let mut next = vec![pts[0]];
        for w in pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            next.push([p[0] * 0.75 + q[0] * 0.25, p[1] * 0.75 + q[1] * 0.25]);
            next.push([p[0] * 0.25 + q[0] * 0.75, p[1] * 0.25 + q[1] * 0.75]);
        }
        next.push(*pts.last().expect("points"));
        pts = next;
    }
    let mut out: Vec<[i32; 2]> = Vec::new();
    for w in pts.windows(2) {
        let (p, q) = (w[0], w[1]);
        let n = (q[0] - p[0]).abs().max((q[1] - p[1]).abs()).ceil().max(1.0) as i32;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let c = [(p[0] + (q[0] - p[0]) * t).round() as i32, (p[1] + (q[1] - p[1]) * t).round() as i32];
            if out.last() != Some(&c) {
                out.push(c);
            }
        }
    }
    if out.iter().skip(2).any(|c| !area.contains(c[0], c[1]) || blocked.contains(&(c[0], c[1]))) {
        return line.to_vec();
    }
    out
}


/// A home a village's growth placed (see [`traffic_plan`]): the column of
/// its door, the side of its path its lot is on (its door faces the other
/// way), and whether its path leaves a main road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Home {
    pub door: [i32; 2],
    pub side: super::Side,
    pub main: bool,
}

/// The roads and the homes of a village grown round its square at
/// `centre` from the trips of its people (see the design note). Its 2 or
/// 3 ways out come first, where the land climbs least out to `reach`, each
/// walked to the square. Then its homes, `homes` at most, one at a time:
/// each on the best free lot of a few drawn, most by a road (the busier
/// the likelier), some farther out where a new lane will lead, the nearer
/// the square the better; its lot (the house and the garden behind it)
/// kept from the paths that come after, which go round it, and its path
/// walked from its door to the nearest road on a cost grid (roads cheap,
/// grass dearer, climbing dearer still, beside a road dearest: a path near
/// a road takes it). Every trip goes on along the roads to the square, and
/// each cell's traffic ranks its road: the main road (`width` wide), the
/// streets, the lanes, the footpaths to single homes. The roads come as runs of one rank over the cells no
/// trip before laid, each starting on a road before it; the homes in the
/// order they were placed. `density` (0.2 sparse … 1 tight) is how close
/// the lots stand: the room kept between them, and how near the square
/// the homes keep.
#[allow(clippy::too_many_arguments)]
pub fn traffic_plan(ground: &dyn Ground, area: &Area, blocked: &Cells, given: &[[i32; 2]], centre: [i32; 2], reach: i32, extent: i32, width: i32, square: i32, homes: usize, max_slope: i32, density: f32, seed: u64) -> (Vec<Road>, Vec<Home>) {
    use super::Side;
    use std::collections::{BinaryHeap, HashMap};
    // A lot: its half width, its house's depth, its depth with the garden.
    const HALF: i32 = 5;
    const HOUSE: i32 = 11;
    const DEEP: i32 = 17;
    const NONE: u32 = u32::MAX;
    // The room kept round a lot: none in a tight village, the lots side
    // by side; a block at the packs' 60 %; up to 5 in a sparse one.
    let density = density.clamp(0.2, 1.0);
    let gap = if density >= 0.8 { 0 } else if density >= 0.5 { 1 } else { 1 + ((0.5 - density) / 0.3 * 4.0).round() as i32 };
    let mut rng = crate::rng::Rng::new(seed ^ 0x7472_6166);
    let at = |p: [i32; 2]| super::height(ground, p[0], p[1]);
    let half = square / 2;
    let in_square = |x: i32, z: i32| (x - centre[0]).abs() <= half && (z - centre[1]).abs() <= half;
    // Its lots and paths sought out to `extent` (the farthest edge of its
    // area), its ways out walked to `reach`.
    let extent = extent.max(reach);
    let lo = [centre[0] - extent - 8, centre[1] - extent - 8];
    let side = (2 * (extent + 8) + 1) as usize;
    let n = side * side;
    let idx = |x: i32, z: i32| -> Option<usize> {
        let (i, j) = (x - lo[0], z - lo[1]);
        (i >= 0 && j >= 0 && (i as usize) < side && (j as usize) < side).then(|| j as usize * side + i as usize)
    };
    let cell = |k: usize| [lo[0] + (k % side) as i32, lo[1] + (k / side) as i32];
    // The land: each column's height, or none where no road may run.
    let land: Vec<Option<i32>> = (0..n)
        .map(|k| {
            let [x, z] = cell(k);
            let (h, wet) = at([x, z]);
            (area.contains(x, z) && !wet && (in_square(x, z) || !blocked.contains(&(x, z)))).then_some(h)
        })
        .collect();
    let mut road = vec![false; n];
    let mut near = vec![false; n];
    // Within 4 of a road: a path there would run beside it.
    let mut beside = vec![false; n];
    let mut traffic = vec![0u32; n];
    // Each road cell's next one on the way to the square.
    let mut next = vec![NONE; n];
    // The lots, and the room kept round them.
    let mut lot = vec![false; n];
    let mut halo = vec![false; n];
    // The road cells out of the square, where homes may stand by.
    let mut list: Vec<usize> = Vec::new();
    let widen = |k: usize, near: &mut [bool], beside: &mut [bool]| {
        let [x, z] = cell(k);
        for dz in -4..=4 {
            for dx in -4..=4 {
                if let Some(j) = idx(x + dx, z + dz) {
                    beside[j] = true;
                    if dx.abs() <= 2 && dz.abs() <= 2 {
                        near[j] = true;
                    }
                }
            }
        }
    };
    for x in centre[0] - half..=centre[0] + half {
        for z in centre[1] - half..=centre[1] + half {
            if let Some(k) = idx(x, z) {
                road[k] = true;
                widen(k, &mut near, &mut beside);
            }
        }
    }
    // The roads there already (a main road drawn, the way from the square
    // to it), their middle lines: a street's traffic, homes by them, each
    // cell's way to the square along them.
    let mut given_k: Vec<usize> = given.iter().filter_map(|c| idx(c[0], c[1])).filter(|&k| land[k].is_some() && !road[k]).collect();
    given_k.sort_unstable();
    given_k.dedup();
    for &k in &given_k {
        road[k] = true;
        traffic[k] = 3;
        list.push(k);
        widen(k, &mut near, &mut beside);
    }
    let mut queue: std::collections::VecDeque<usize> = (0..n).filter(|&k| road[k] && {
        let [x, z] = cell(k);
        in_square(x, z)
    }).collect();
    let mut seen = vec![false; n];
    for &k in &queue {
        seen[k] = true;
    }
    while let Some(k) = queue.pop_front() {
        let [x, z] = cell(k);
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            if let Some(m) = idx(x + dx, z + dz).filter(|&m| road[m] && !seen[m]) {
                seen[m] = true;
                next[m] = k as u32;
                queue.push_back(m);
            }
        }
    }
    for x in centre[0] - half..=centre[0] + half {
        for z in centre[1] - half..=centre[1] + half {
            if let Some(k) = idx(x, z) {
                next[k] = NONE;
            }
        }
    }
    // The cheapest way from `s` to the first cell `goal` accepts, there
    // first: no lot crossed, no climb of 3 blocks.
    let find = |road: &[bool], near: &[bool], beside: &[bool], lot: &[bool], s: usize, goal: &dyn Fn(usize) -> bool, aim: [i32; 2]| -> Vec<usize> {
        if land[s].is_none() || lot[s] {
            return Vec::new();
        }
        if goal(s) {
            return vec![s];
        }
        let h = |k: usize| {
            let c = cell(k);
            ((c[0] - aim[0]).abs().max((c[1] - aim[1]).abs()) * 10) as u32
        };
        let mut best: HashMap<usize, u32> = HashMap::new();
        let mut back: HashMap<usize, usize> = HashMap::new();
        let mut open = BinaryHeap::new();
        best.insert(s, 0);
        open.push(std::cmp::Reverse((h(s), 0u32, s)));
        let mut end = None;
        let mut steps = 0;
        while let Some(std::cmp::Reverse((_, g, k))) = open.pop() {
            if best.get(&k).is_some_and(|&b| b < g) {
                continue;
            }
            if goal(k) {
                end = Some(k);
                break;
            }
            steps += 1;
            if steps > 60_000 {
                break;
            }
            let [x, z] = cell(k);
            let here = land[k].unwrap_or(0);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let Some(m) = idx(x + dx, z + dz) else { continue };
                let Some(hm) = land[m] else { continue };
                let climb = (hm - here).abs();
                if lot[m] || climb >= 3 {
                    continue;
                }
                let base = if road[m] { 10 } else { 30 + if near[m] { 150 } else if beside[m] { 40 } else { 0 } } + climb as u32 * 60;
                let g2 = g + if dx != 0 && dz != 0 { base * 14 / 10 } else { base };
                if best.get(&m).is_none_or(|&b| g2 < b) {
                    best.insert(m, g2);
                    back.insert(m, k);
                    open.push(std::cmp::Reverse((g2 + h(m), g2, m)));
                }
            }
        }
        let Some(mut k) = end else { return Vec::new() };
        let mut out = vec![k];
        while let Some(&p) = back.get(&k) {
            k = p;
            out.push(k);
        }
        out
    };
    // A trip laid: its path (from the road it leaves to its far end) made
    // road, and `weight` on each cell of it and on along the roads to the
    // square.
    let lay = |path: &[usize], weight: u32, tail: usize, road: &mut [bool], near: &mut [bool], beside: &mut [bool], traffic: &mut [u32], next: &mut [u32], list: &mut Vec<usize>| {
        for (i, &k) in path.iter().enumerate() {
            if !road[k] {
                road[k] = true;
                // The last cells of a home's path lead to its door alone:
                // no one else's lot by them.
                if i + tail < path.len() {
                    list.push(k);
                }
                if i > 0 {
                    next[k] = path[i - 1] as u32;
                }
                widen(k, near, beside);
            }
            traffic[k] += weight;
        }
        let mut k = path.first().map_or(NONE, |&f| next[f]);
        let mut guard = 0;
        while k != NONE && guard < n {
            traffic[k as usize] += weight;
            k = next[k as usize];
            guard += 1;
        }
    };
    // The columns of a straight line from `a` to `b`, `b` included.
    let line = |a: [i32; 2], b: [i32; 2]| -> Vec<[i32; 2]> {
        let (dx, dz) = ((b[0] - a[0]).abs(), -(b[1] - a[1]).abs());
        let (sx, sz) = ((b[0] - a[0]).signum(), (b[1] - a[1]).signum());
        let mut err = dx + dz;
        let [mut x, mut z] = a;
        let mut out = Vec::new();
        while [x, z] != b {
            let e2 = 2 * err;
            if e2 >= dz {
                err += dz;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                z += sz;
            }
            out.push([x, z]);
        }
        out
    };
    // A path drawn straight where it can: from each of its cells on to the
    // farthest a straight line reaches over land a path may take (no lot,
    // no climb of 3, no road crossed, none run beside but by its ends), so
    // that it runs in straight stretches and meets the roads cleanly.
    let straighten = |path: &[usize], near: &[bool], lot: &[bool], road: &[bool]| -> Vec<usize> {
        let (Some(&first), Some(&last)) = (path.first(), path.last()) else { return Vec::new() };
        if path.len() < 3 {
            return path.to_vec();
        }
        let ends = [cell(first), cell(last)];
        let clear = |a: usize, b: usize| -> Option<Vec<usize>> {
            let mut h = land[a]?;
            let mut out = Vec::new();
            for c in line(cell(a), cell(b)) {
                let k = idx(c[0], c[1])?;
                let hk = land[k]?;
                let by_end = ends.iter().any(|e| (e[0] - c[0]).abs().max((e[1] - c[1]).abs()) <= 3);
                if lot[k] || (hk - h).abs() >= 3 || (k != b && (road[k] || (near[k] && !by_end))) {
                    return None;
                }
                h = hk;
                out.push(k);
            }
            Some(out)
        };
        let mut out = vec![first];
        let mut i = 0;
        while i + 1 < path.len() {
            // (Never off a road it takes, to a line beside it.)
            let mut j = (path.len() - 1).min(i + 40);
            if let Some(m) = (i + 1..j).find(|&m| road[path[m]]) {
                j = m.max(i + 1);
            }
            let step = loop {
                if j == i + 1 {
                    break vec![path[j]];
                }
                if let Some(s) = clear(path[i], path[j]) {
                    break s;
                }
                j -= 1;
            };
            out.extend(step);
            i = j;
        }
        out
    };
    // A home's path smoothed: in runs along the axes or the diagonals,
    // never at an odd angle (which blocks lay as a staircase with jogs),
    // each from a cell of it on to the farthest a run straight then
    // diagonal (or diagonal then straight) reaches over land a path may
    // take, by the rules of `straighten`.
    let smooth = |path: &[usize], near: &[bool], lot: &[bool], road: &[bool]| -> Vec<usize> {
        let (Some(&first), Some(&last)) = (path.first(), path.last()) else { return Vec::new() };
        if path.len() < 3 {
            return path.to_vec();
        }
        let ends = [cell(first), cell(last)];
        let route = |a: [i32; 2], b: [i32; 2], diagonal_first: bool| -> Vec<[i32; 2]> {
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let m = dx.abs().min(dz.abs());
            let diag = (dx.signum(), dz.signum());
            let straight = if dx.abs() > dz.abs() { (dx.signum(), 0) } else { (0, dz.signum()) };
            let rest = dx.abs().max(dz.abs()) - m;
            let steps: Vec<(i32, i32)> = if diagonal_first {
                std::iter::repeat_n(diag, m as usize).chain(std::iter::repeat_n(straight, rest as usize)).collect()
            } else {
                std::iter::repeat_n(straight, rest as usize).chain(std::iter::repeat_n(diag, m as usize)).collect()
            };
            let mut c = a;
            steps.into_iter().map(|(sx, sz)| {
                c = [c[0] + sx, c[1] + sz];
                c
            }).collect()
        };
        let clear = |a: usize, b: usize, diagonal_first: bool| -> Option<Vec<usize>> {
            let mut h = land[a]?;
            let mut out = Vec::new();
            for c in route(cell(a), cell(b), diagonal_first) {
                let k = idx(c[0], c[1])?;
                let hk = land[k]?;
                let by_end = ends.iter().any(|e| (e[0] - c[0]).abs().max((e[1] - c[1]).abs()) <= 3);
                if lot[k] || (hk - h).abs() >= 3 || (k != b && (road[k] || (near[k] && !by_end))) {
                    return None;
                }
                h = hk;
                out.push(k);
            }
            Some(out)
        };
        let mut out = vec![first];
        let mut i = 0;
        while i + 1 < path.len() {
            let mut j = (path.len() - 1).min(i + 40);
            if let Some(m) = (i + 1..j).find(|&m| road[path[m]]) {
                j = m.max(i + 1);
            }
            let step = loop {
                if j == i + 1 {
                    break vec![path[j]];
                }
                if let Some(s) = clear(path[i], path[j], true).or_else(|| clear(path[i], path[j], false)) {
                    break s;
                }
                j -= 1;
            };
            out.extend(step);
            i = j;
        }
        out
    };
    // A home by a road: the short straight way from the cell before its
    // door, `toward` the road, to the first road cell (never round a
    // corner nor along the road), from that road; none if it meets no road
    // within `most` cells.
    let spur = |road: &[bool], lot: &[bool], from: usize, toward: [i32; 2], most: i32| -> Option<Vec<usize>> {
        let mut out = vec![from];
        let mut k = from;
        let mut h = land[k]?;
        for _ in 0..most {
            if road[k] {
                out.reverse();
                return Some(out);
            }
            let [x, z] = cell(k);
            k = idx(x + toward[0], z + toward[1])?;
            let hk = land[k]?;
            if lot[k] || (hk - h).abs() >= 3 {
                return None;
            }
            h = hk;
            out.push(k);
        }
        road[k].then(|| {
            out.reverse();
            out
        })
    };
    let mut trips: Vec<Vec<usize>> = Vec::new();
    // Exits: the 2 or 3 ways out where the land climbs least.
    let mut dirs: Vec<(i64, f32)> = (0..16)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 16.0;
            let mut cost = 0i64;
            let mut last = at(centre).0;
            for t in (6..reach).step_by(3) {
                let p = [centre[0] + (a.cos() * t as f32).round() as i32, centre[1] + (a.sin() * t as f32).round() as i32];
                let (hh, wet) = at(p);
                cost += if wet || !area.contains(p[0], p[1]) { 20 } else { (hh - last).abs() as i64 };
                last = hh;
            }
            (cost * 100 + rng.below(50) as i64, a)
        })
        .collect();
    dirs.sort_by_key(|d| d.0);
    let mut exits: Vec<f32> = Vec::new();
    for (_, a) in &dirs {
        let far = |b: &f32| ((a - b).rem_euclid(std::f32::consts::TAU)).min((b - a).rem_euclid(std::f32::consts::TAU)) > 1.75;
        if exits.iter().all(far) {
            exits.push(*a);
        }
        if exits.len() == 3 || (exits.len() == 2 && rng.chance(0.4)) {
            break;
        }
    }
    for a in exits {
        let mut t = reach;
        let mut to = None;
        while t > reach / 2 {
            let p = [centre[0] + (a.cos() * t as f32).round() as i32, centre[1] + (a.sin() * t as f32).round() as i32];
            if let Some(k) = idx(p[0], p[1]).filter(|&k| land[k].is_some()) {
                to = Some(k);
                break;
            }
            t -= 4;
        }
        let Some(to) = to else { continue };
        // The square's side first, out to the exit; a street's traffic at
        // least, whoever lives along it.
        let path = find(&road, &near, &beside, &lot, to, &|k| {
            let [x, z] = cell(k);
            in_square(x, z)
        }, centre);
        if path.len() >= 2 {
            let path = straighten(&path, &near, &lot, &road);
            lay(&path, 3, 0, &mut road, &mut near, &mut beside, &mut traffic, &mut next, &mut list);
            trips.push(path);
        }
    }
    // The cells of a lot at `s` that way, its garden's included.
    let lot_cells = |s: [i32; 2], d: Side, deep: i32| {
        let f = d.step();
        let l = [f[1].abs(), f[0].abs()];
        (0..deep).flat_map(move |t| (-HALF..=HALF).map(move |u| [s[0] + f[0] * t + l[0] * u, s[1] + f[1] * t + l[1] * u]))
    };
    // A lot at `s` that way: its house's rows on dry land of the village,
    // clear of the roads and of the other lots, not too steep; its
    // garden's as many as are so. Its depth, if it fits.
    let fits = |s: [i32; 2], d: Side, near: &[bool], halo: &[bool]| -> Option<i32> {
        let f = d.step();
        let l = [f[1].abs(), f[0].abs()];
        let (mut lo_h, mut hi_h) = (i32::MAX, i32::MIN);
        for t in 0..DEEP {
            for u in -HALF..=HALF {
                let c = [s[0] + f[0] * t + l[0] * u, s[1] + f[1] * t + l[1] * u];
                let ok = idx(c[0], c[1]).and_then(|k| land[k].filter(|_| !near[k] && !halo[k]));
                match ok {
                    Some(h) if t < HOUSE => (lo_h, hi_h) = (lo_h.min(h), hi_h.max(h)),
                    Some(_) => {}
                    None if t < HOUSE => return None,
                    None => return (hi_h - lo_h <= max_slope.max(1)).then_some(t),
                }
            }
        }
        (hi_h - lo_h <= max_slope.max(1)).then_some(DEEP)
    };
    // The homes, one at a time.
    let mut placed: Vec<(Home, usize)> = Vec::new();
    let mut misses = 0;
    while placed.len() < homes && misses < 10 && !list.is_empty() {
        let top = list.iter().map(|&k| traffic[k]).max().unwrap_or(1);
        let norm = ((2 + top) as f32).ln();
        let mut cum: Vec<f32> = Vec::with_capacity(list.len());
        let mut sum = 0.0;
        for &k in &list {
            sum += ((traffic[k] + 1) as f32).sqrt();
            cum.push(sum);
        }
        // (Its score, door, facing, road, depth and spur, if by a road.)
        type Candidate = (f32, [i32; 2], Side, usize, i32, Option<Vec<usize>>);
        let mut best: Option<Candidate> = None;
        for _ in 0..if misses > 0 { 60 } else { 40 } {
            // Most by a road, the busier the likelier; some farther out,
            // where a lane of their own will lead.
            // (more of those once the roads' sides are full).
            let branch = rng.chance(if misses > 2 { 0.7 } else { 0.3 });
            let a = if branch {
                list[rng.below(list.len() as u32) as usize]
            } else {
                let pick = rng.float() * sum;
                list[cum.partition_point(|&c| c < pick).min(list.len() - 1)]
            };
            let ac = cell(a);
            // Off the road across it: the way it runs there, a few cells
            // on to the square.
            let mut b = a;
            for _ in 0..3 {
                if next[b] != NONE {
                    b = next[b] as usize;
                }
            }
            let bc = cell(b);
            let across = match ((bc[0] - ac[0]).abs() >= (bc[1] - ac[1]).abs(), rng.chance(0.5)) {
                _ if b == a => Side::ALL[rng.below(4) as usize],
                (true, true) => Side::North,
                (true, false) => Side::South,
                (false, true) => Side::East,
                (false, false) => Side::West,
            };
            let d = if !branch || rng.chance(0.5) { across } else { Side::ALL[rng.below(4) as usize] };
            // (Farther out in a sparse village, nearer in a tight one.)
            let far = ((if misses > 2 { 48.0 } else { 32.0 }) * (1.6 - density)) as u32;
            let (off, facing) = if branch {
                (9 + rng.below(far.max(8)) as i32, d)
            } else if rng.chance(0.22) {
                // Turned, its gable to the road, its path beside it.
                let t = match (d, rng.chance(0.5)) {
                    (Side::North | Side::South, true) => Side::East,
                    (Side::North | Side::South, false) => Side::West,
                    (_, true) => Side::North,
                    (_, false) => Side::South,
                };
                (HALF + 3 + rng.below(3) as i32, t)
            } else {
                (3 + rng.below(4) as i32, d)
            };
            let st = d.step();
            let s = [ac[0] + st[0] * off, ac[1] + st[1] * off];
            let fs = facing.step();
            let Some(fk) = idx(s[0] - fs[0], s[1] - fs[1]) else { continue };
            if land[fk].is_none() || lot[fk] {
                continue;
            }
            let Some(deep) = fits(s, facing, &near, &halo) else { continue };
            // By a road, its path a short straight spur to it, whether it
            // faces the road or stands gable to it beside its path.
            let own = if branch {
                None
            } else {
                let back = d.opposite().step();
                match spur(&road, &lot, fk, back, off + 2) {
                    Some(p) => Some(p),
                    None => continue,
                }
            };
            let dc = (((s[0] - centre[0]).pow(2) + (s[1] - centre[1]).pow(2)) as f32).sqrt() / extent.max(1) as f32;
            let busy = if branch { 0.0 } else { 0.6 * ((1 + traffic[a]) as f32).ln() / norm };
            let score = busy - 1.6 * (0.4 + density) * dc + 0.9 * rng.float();
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, s, facing, a, deep, own));
            }
        }
        let Some((_, s, d, a, deep, own)) = best else {
            misses += 1;
            continue;
        };
        let fs = d.step();
        let Some(fk) = idx(s[0] - fs[0], s[1] - fs[1]) else { continue };
        let path = match own {
            Some(p) => p,
            None => {
                let path = find(&road, &near, &beside, &lot, fk, &|k| road[k], cell(a));
                // (Not down a long winding way of its own.)
                if path.is_empty() || path.len() > 48 {
                    misses += 1;
                    continue;
                }
                smooth(&path, &near, &lot, &road)
            }
        };
        lay(&path, 1, 6, &mut road, &mut near, &mut beside, &mut traffic, &mut next, &mut list);
        for c in lot_cells(s, d, deep) {
            if let Some(k) = idx(c[0], c[1]) {
                lot[k] = true;
            }
            for dz in -gap..=gap {
                for dx in -gap..=gap {
                    if let Some(k) = idx(c[0] + dx, c[1] + dz) {
                        halo[k] = true;
                    }
                }
            }
        }
        placed.push((Home { door: s, side: d, main: false }, path[0]));
        trips.push(path);
        misses = 0;
    }
    // Ranks from traffic; each trip as runs of one rank over new cells.
    let top = traffic.iter().copied().max().unwrap_or(0);
    let main_at = (top / 3).max(6);
    // (A path one home alone takes, a footpath; two, a lane.)
    let rank = |k: usize| -> u8 {
        let t = traffic[k];
        if t >= main_at { 3 } else if t >= 3 { 2 } else if t >= 2 { 1 } else { 0 }
    };
    let mut emitted = vec![false; n];
    for &k in &given_k {
        emitted[k] = true;
    }
    for x in centre[0] - half..=centre[0] + half {
        for z in centre[1] - half..=centre[1] + half {
            if let Some(k) = idx(x, z) {
                emitted[k] = true;
            }
        }
    }
    let mut out: Vec<Road> = Vec::new();
    let flush = |run: &mut Vec<[i32; 2]>, r: u8, out: &mut Vec<Road>| {
        if run.len() >= 2 {
            let (kind, w) = match r {
                3 => (RoadKind::Main, width),
                2 => (RoadKind::Main, (width - 1).max(2)),
                1 => (RoadKind::Side, 2),
                _ => (RoadKind::Side, 1),
            };
            out.push(Road { points: std::mem::take(run), kind, width: w });
        } else {
            run.clear();
        }
    };
    for path in &trips {
        let mut run: Vec<[i32; 2]> = Vec::new();
        let mut run_rank = 0u8;
        for (i, &k) in path.iter().enumerate() {
            if emitted[k] {
                if !run.is_empty() {
                    run.push(cell(k));
                    flush(&mut run, run_rank, &mut out);
                }
                continue;
            }
            let r = rank(k);
            if run.is_empty() {
                // Start on the road before it.
                if i > 0 {
                    run.push(cell(path[i - 1]));
                }
                run_rank = r;
            } else if r != run_rank && run.len() >= 6 {
                let last = *run.last().unwrap();
                flush(&mut run, run_rank, &mut out);
                run.push(last);
                run_rank = r;
            }
            run.push(cell(k));
            emitted[k] = true;
        }
        flush(&mut run, run_rank, &mut out);
    }
    // The main roads first, then the streets, then the lanes, each still
    // after the one it starts on (a stable sort keeps trips in order).
    out.sort_by_key(|r| match (r.kind, r.width == width) {
        (RoadKind::Main, true) => 0,
        (RoadKind::Main, false) => 1,
        _ => 2,
    });
    let homes = placed.into_iter().map(|(h, a)| Home { main: rank(a) == 3, ..h }).collect();
    (out, homes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use massif_core::coords::BlockRect;

    #[test]
    fn a_line_is_laid_block_by_block_and_zones_hold_their_cells() {
        assert_eq!(blocks(&[[0, 0], [3, 0], [3, 2]]), vec![[0, 0], [1, 0], [2, 0], [3, 0], [3, 1], [3, 2]]);
        let z = Zone { tag: "rich".into(), size: 4, cells: vec![[8, -4]], ..Zone::default() };
        assert!(z.contains(8, -4) && z.contains(11, -1) && !z.contains(12, -1) && !z.contains(8, 0));
        let plan = Plan { main: vec![vec![[0, 0], [100, 0]]], ..Plan::default() };
        assert!(plan.usable());
        assert_eq!(plan.centres(), vec![[50, 0]]);
    }

    #[test]
    fn drawn_walls_close_with_gates_on_the_main_roads_and_where_drawn() {
        let area = Area::full(BlockRect::new(-10, -10, 120, 120));
        let plan = Plan { main: vec![vec![[0, 50], [110, 50]]], walls: vec![[10, 10], [100, 10], [100, 100], [10, 100]], gates: vec![[55, 12]], ..Plan::default() };
        let ground = crate::ground::Flat { height: 64, water: None };
        let (roads, drawn) = roads(&ground, &area, &Cells::new(), &plan, &plan.centres(), 5, 3, 9);
        assert_eq!(drawn, 2);
        let w = walls(&area, &roads, &plan).unwrap();
        assert_eq!((w.line.first(), w.corners.len()), (Some(&[10, 10]), 4));
        assert!(w.gates.contains(&[55, 10]), "{:?}", w.gates);
        assert!(w.gates.iter().any(|g| g[0] == 10 && (48..=52).contains(&g[1])) && w.gates.iter().any(|g| g[0] == 100 && (48..=52).contains(&g[1])), "{:?}", w.gates);
    }
}

