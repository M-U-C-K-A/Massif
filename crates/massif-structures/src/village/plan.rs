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
}

impl Plan {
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
    for l in plan.main.iter().filter(|l| l.len() >= 2) {
        lines.push(Road { points: inside(blocks(l)), kind: RoadKind::Main, width: main_w });
    }
    for l in plan.side.iter().filter(|l| l.len() >= 2) {
        lines.push(Road { points: inside(blocks(l)), kind: RoadKind::Side, width: side_w });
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
    (Roads { lines, extra: Vec::new(), drawn, joined: false }, drawn)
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
/// actual footprint would be in a pond, over a stroke or out of bounds.
/// Ties favour the pack's seeded choice. The fitter still checks slope,
/// neighbours, walls and the final variant before building.
pub fn fit_centre(ground: &dyn Ground, area: &Area, theme: &super::pack::Theme, roads: &Roads, c: [i32; 2], mut sides: Vec<(String, super::Side)>) -> Vec<(String, super::Side)> {
    use super::Side;
    if sides.is_empty() {
        return sides;
    }
    let fixed = Roads { lines: roads.lines.iter().take(roads.drawn).cloned().collect(), ..Roads::default() }.cells(area);
    let mut best = sides.clone();
    let mut score = 0;
    for _ in 0..4 {
        let all: Vec<Side> = sides.iter().map(|s| s.1).collect();
        let fits = sides.iter().filter(|(kind, side)| {
            let Some(t) = theme.kind(kind) else { return true };
            let door = centre_door(c, *side, &all, theme.square_width());
            t.variants.iter().any(|v| {
                let b = super::buildings::fit(v, door, 0, side.opposite()).2;
                (b.min[2]..=b.max[2]).all(|z| (b.min[0]..=b.max[0]).all(|x| area.contains(x, z) && !fixed.contains_key(&(x, z)) && !super::height(ground, x, z).1))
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

/// Streets first, for a village grown round its square at `centre`: a main
/// street straight through it along the axis the land climbs least, out to
/// `reach` blocks each way, then streets across it every 28 to 40 blocks
/// (room for a house and its garden on each side), out to either side. The
/// buildings, which turn only a quarter at a time, stand in rows along
/// straight streets, where they stood askew on winding lanes. Each street
/// steps a block aside where the land climbs more than a block in two
/// (once in 12 blocks at most, a gentle bend), and stops at water, at the
/// area's edge, where it still climbs so, or at `blocked` (the centre's buildings): a half of the
/// main street that would cross them runs beside them instead, up to 14
/// blocks aside. `width` wide.
#[allow(clippy::too_many_arguments)]
pub fn street_plan(ground: &dyn Ground, area: &Area, blocked: &Cells, centre: [i32; 2], reach: i32, width: i32, square: i32, seed: u64) -> Vec<Road> {
    let mut rng = crate::rng::Rng::new(seed ^ 0x7374_7265);
    let at = |p: [i32; 2]| super::height(ground, p[0], p[1]);
    // A straight run from `from` along `d`, `len` at most, its first `skip`
    // blocks allowed on `blocked` (the square).
    let run = |from: [i32; 2], d: [i32; 2], len: i32, skip: i32| -> Vec<[i32; 2]> {
        let mut out: Vec<[i32; 2]> = Vec::new();
        let mut last: Option<i32> = None;
        // Where the land climbs, a block aside (no more than once in 12):
        // a gentle bend, each stretch straight.
        let side = [d[1].abs(), d[0].abs()];
        let (mut aside, mut bent_at) = (0i32, -12i32);
        // A block of climb in two at most, the doors along it pinning the
        // path at their floors.
        let mut before: Option<i32> = None;
        let ok = |p: [i32; 2], t: i32, last: Option<i32>, before: Option<i32>| {
            let (h, wet) = at(p);
            (area.contains(p[0], p[1]) && !wet && !(t >= skip && blocked.contains(&(p[0], p[1]))) && !last.is_some_and(|l| (h - l).abs() > 1) && !before.is_some_and(|l| (h - l).abs() > 1)).then_some(h)
        };
        for t in 0..=len {
            let p = |a: i32| [from[0] + d[0] * t + side[0] * a, from[1] + d[1] * t + side[1] * a];
            let mut h = ok(p(aside), t, last, before);
            if h.is_none() && t > 0 && t - bent_at >= 12 {
                for a in [aside + 1, aside - 1] {
                    if let Some(v) = ok(p(a), t, last, before) {
                        // The corner between the two stretches.
                        out.push([from[0] + d[0] * (t - 1) + side[0] * a, from[1] + d[1] * (t - 1) + side[1] * a]);
                        (aside, bent_at, h) = (a, t, Some(v));
                        break;
                    }
                }
            }
            let Some(h) = h else { break };
            before = last;
            last = Some(h);
            out.push(p(aside));
        }
        out
    };
    // The axis the land climbs least along, through the square.
    let climb = |d: [i32; 2]| -> i64 {
        (-reach..reach).step_by(2).map(|t| {
            let (p, q) = ([centre[0] + d[0] * t, centre[1] + d[1] * t], [centre[0] + d[0] * (t + 2), centre[1] + d[1] * (t + 2)]);
            let ((a, wa), (b, wb)) = (at(p), at(q));
            if wa || wb || !area.contains(q[0], q[1]) { 6 } else { (a - b).abs() as i64 }
        }).sum()
    };
    let axis = if climb([1, 0]) <= climb([0, 1]) { [1, 0] } else { [0, 1] };
    let across = [axis[1], axis[0]];
    let mut out = Vec::new();
    for dir in [1, -1] {
        let d = [axis[0] * dir, axis[1] * dir];
        // Straight out of the square if it can, else beside the centre's
        // buildings: the nearest line aside that runs furthest.
        let mut best: Vec<[i32; 2]> = Vec::new();
        for o in (0..=14).flat_map(|o| if o == 0 { vec![0] } else { vec![o, -o] }) {
            let from = [centre[0] + across[0] * o, centre[1] + across[1] * o];
            let line = run(from, d, reach, if o == 0 { 8 } else { 0 });
            if line.len() as i32 >= reach * 6 / 10 {
                best = line;
                break;
            }
            if line.len() > best.len() {
                best = line;
            }
        }
        if best.len() < 12 {
            continue;
        }
        // A half run aside joins the square: across to it from the middle,
        // where that crosses none of the centre's buildings.
        if let Some(&head) = best.first() {
            let o = (head[0] - centre[0]) * across[0] + (head[1] - centre[1]) * across[1];
            let link: Vec<[i32; 2]> = (0..o.abs()).map(|j| [centre[0] + across[0] * j * o.signum(), centre[1] + across[1] * j * o.signum()]).collect();
            if !link.is_empty() && link.iter().enumerate().all(|(j, p)| j < 8 || !blocked.contains(&(p[0], p[1]))) {
                best.splice(0..0, link);
            } else if o != 0 {
                // Else a way round them, out of the square's own ground.
                let h = square / 2 + 1;
                let open: Cells = blocked.iter().copied().filter(|c| (c.0 - centre[0]).abs() > h || (c.1 - centre[1]).abs() > h).collect();
                let way = route(ground, area, &open, centre, head, 1);
                if way.len() >= 2 {
                    out.push(Road { points: way, kind: RoadKind::Main, width: (width - 1).max(2) });
                }
            }
        }
        // Streets across it, to either side.
        let mut t = 28 + rng.below(13) as i32;
        while (t as usize) + 10 < best.len() {
            let m = best[t as usize];
            for side in [1, -1] {
                let line = run(m, [across[0] * side, across[1] * side], reach * 55 / 100, 0);
                if line.len() >= 12 {
                    // Streets of the main road's style, not lanes: houses
                    // stand along them as along it.
                    out.push(Road { points: line, kind: RoadKind::Main, width: (width - 1).max(2) });
                }
            }
            t += 28 + rng.below(13) as i32;
        }
        out.insert(0, Road { points: best, kind: RoadKind::Main, width });
    }
    out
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
/// main road crosses it.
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
    for p in &line {
        if main.contains(&(p[0], p[1])) {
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
