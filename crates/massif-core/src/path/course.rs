//! Where a path runs: the line through the points placed, smooth, straight
//! or in right angles, each point bent as sharp or as round as asked, and
//! led round the trees in its way.

use serde::{Deserialize, Serialize};

/// Blocks between the points of a course.
pub const STEP: f32 = 0.5;

/// How a path runs from point to point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CurveKind {
    /// A smooth curve through every point.
    #[default]
    Smooth,
    /// Straight from point to point, its corners sharp.
    Straight,
    /// Along the axes only, turning at right angles.
    RightAngles,
}

impl CurveKind {
    pub const ALL: [CurveKind; 3] = [CurveKind::Smooth, CurveKind::Straight, CurveKind::RightAngles];

    /// How round a point is that was given no bend of its own.
    pub fn bend(self) -> f32 {
        match self {
            CurveKind::Smooth => 0.5,
            CurveKind::Straight | CurveKind::RightAngles => 0.0,
        }
    }
}

/// A point of a path.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    pub at: (f32, f32),
    /// How round the path bends there, 0 (a sharp corner) to 1 (the
    /// widest); `None`: as the kind of curve has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<f32>,
    /// How wide the path is there, in blocks; `None`: as wide as the path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
}

impl PathPoint {
    pub fn new(at: (f32, f32)) -> Self {
        Self { at, bend: None, width: None }
    }

    /// Its middle, by its own width or the path's (`width`).
    fn middle(&self, width: f32) -> P {
        snapped(self.at, self.width.unwrap_or(width))
    }
}

type P = (f32, f32);

fn dist(a: P, b: P) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn mix(a: P, b: P, t: f32) -> P {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// How far at most a bend begins before its corner, in blocks.
const BEND: f32 = 48.0;

/// The line through `points` with corner `i` rounded by `bend(i)` (0: as it
/// is, 1: the most): a bend from the side before to the side after, drawn
/// towards the corner without reaching it, beginning at most half a side
/// before it, so that two bends never meet nor loop. (A village's Curves
/// round its roads by the same rule, see `massif_structures::village`.)
pub fn round_corners(points: &[P], bend: &dyn Fn(usize) -> f32) -> Vec<P> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for i in 1..n - 1 {
        let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
        let (lu, lv) = (dist(a, b), dist(b, c));
        let d = bend(i).clamp(0.0, 1.0) * (lu.min(lv) / 2.0).min(BEND);
        if d < 0.5 {
            out.push(b);
            continue;
        }
        let (q1, q2) = (mix(b, a, d / lu), mix(b, c, d / lv));
        let steps = (2.0 * d).ceil() as usize;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            out.push(mix(mix(q1, b, t), mix(b, q2, t), t));
        }
    }
    out.push(points[n - 1]);
    out
}

/// A smooth curve through every point: a cubic between two points, its
/// handles along the way from the point before to the point after, as long
/// as the bend of each says (0: none, a corner), a third of the side at the
/// middle: too short to loop.
fn smooth(points: &[P], bend: &dyn Fn(usize) -> f32) -> Vec<P> {
    let n = points.len();
    let tangent = |i: usize| -> P {
        let (a, b, c) = (points[i.saturating_sub(1)], points[i], points[(i + 1).min(n - 1)]);
        // Each side weighed by how near its point is: the curve turns where
        // the points are close, and runs straight along the long side.
        let (lu, lv) = (dist(a, b).max(1e-3), dist(b, c).max(1e-3));
        let t = if i == 0 || i == n - 1 { (c.0 - a.0, c.1 - a.1) } else { ((b.0 - a.0) / lu * lv + (c.0 - b.0) / lv * lu, (b.1 - a.1) / lu * lv + (c.1 - b.1) / lv * lu) };
        let l = t.0.hypot(t.1);
        if l < 1e-3 { (0.0, 0.0) } else { (t.0 / l, t.1 / l) }
    };
    let mut out = vec![points[0]];
    for i in 0..n - 1 {
        let (a, d) = (points[i], points[i + 1]);
        let len = dist(a, d);
        // An end keeps to its line: its handle points at the other's.
        let reach = |k: usize| if k == 0 || k == n - 1 { 0.0 } else { len * 0.72 * bend(k).clamp(0.0, 1.0) };
        let (ta, td) = (tangent(i), tangent(i + 1));
        let (ra, rd) = (reach(i), reach(i + 1));
        let mut b = (a.0 + ta.0 * ra, a.1 + ta.1 * ra);
        let mut c = (d.0 - td.0 * rd, d.1 - td.1 * rd);
        if ra == 0.0 {
            b = mix(a, c, 1.0 / 3.0);
        }
        if rd == 0.0 {
            c = mix(d, b, 1.0 / 3.0);
        }
        let steps = ((len * 3.0) / STEP).ceil().max(1.0) as usize;
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let (ab, bc, cd) = (mix(a, b, t), mix(b, c, t), mix(c, d, t));
            out.push(mix(mix(ab, bc, t), mix(bc, cd, t), t));
        }
    }
    out
}

/// How far aside two points may be, in right angles, and the way between them
/// still be straight: the half block between the middles of an odd and an
/// even width is no turn.
const ASTRAY: f32 = 0.75;

/// The corners of a path in right angles through `points`: each side goes
/// along one axis then the other, on from the way the last one came, the
/// longer way first at the start. Each corner with the point whose bend it
/// takes.
fn elbows(points: &[P]) -> (Vec<P>, Vec<usize>) {
    let mut out = vec![points[0]];
    let mut of = vec![0];
    // Whether the path came along x, and which way.
    let mut came: Option<(bool, f32)> = None;
    for (i, w) in points.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let along_x = match came {
            // On the same way, unless that is back where it came from.
            Some((true, way)) if dx * way > 0.5 => true,
            Some((false, way)) if dz * way > 0.5 => false,
            Some((x, _)) => !x,
            None => dx.abs() >= dz.abs(),
        };
        let corner = if along_x { (b.0, a.1) } else { (a.0, b.1) };
        if dist(corner, a) > ASTRAY && dist(corner, b) > ASTRAY {
            // The turn before the last point bends as the one before it does.
            out.push(corner);
            of.push(if i + 2 == points.len() && i > 0 { i } else { i + 1 });
        }
        out.push(b);
        of.push(i + 1);
        came = Some(if (corner.0 - b.0).abs() > ASTRAY || (corner.1 == b.1 && along_x) { (true, dx.signum()) } else { (false, dz.signum()) });
        if dist(corner, b) <= ASTRAY {
            came = Some(if along_x { (true, dx.signum()) } else { (false, dz.signum()) });
        }
    }
    (out, of)
}

/// The middle of the block a path `width` blocks wide runs along at `p`:
/// of a block for an odd width, between two for an even one, so that a
/// straight path is as wide as it says.
pub fn snapped(p: P, width: f32) -> P {
    if (width.round() as i32) % 2 == 1 { (p.0.floor() + 0.5, p.1.floor() + 0.5) } else { (p.0.round(), p.1.round()) }
}

/// The course of a path `width` blocks wide through `points`: a point every
/// [`STEP`] blocks, and where each of `points` lies on it. A point with a
/// width of its own lies in the middle that width has, up to half a block
/// aside; the path eases over there while it widens by a block at least, so
/// that one of its sides stays where it is and neither ever comes back.
pub fn course(points: &[PathPoint], kind: CurveKind, width: f32) -> (Vec<P>, Vec<usize>) {
    // Points on top of each other add nothing.
    let mut kept: Vec<P> = Vec::with_capacity(points.len());
    let mut bends: Vec<f32> = Vec::with_capacity(points.len());
    for p in points {
        let at = p.middle(width);
        if kept.last().is_none_or(|&q| dist(q, at) > 0.5) {
            kept.push(at);
            bends.push(p.bend.unwrap_or(kind.bend()));
        }
    }
    let line = match (kept.len(), kind) {
        (0, _) => return (Vec::new(), Vec::new()),
        (1, _) => kept.clone(),
        (_, CurveKind::Smooth) => smooth(&kept, &|i| bends[i]),
        (_, CurveKind::Straight) => round_corners(&kept, &|i| bends[i]),
        (_, CurveKind::RightAngles) => {
            let (corners, of) = elbows(&kept);
            round_corners(&corners, &|i| bends[of[i]])
        }
    };
    let course = crate::road::even(&line);
    // Where each point lies, in order along it (rounded, the course passes
    // beside its corners).
    let mut from = 0;
    let stops = points
        .iter()
        .map(|p| {
            let at = p.middle(width);
            let mut best = (from, f32::MAX);
            for (k, &c) in course.iter().enumerate().skip(from) {
                let d = dist(c, at);
                if d < best.1 - 1e-3 {
                    best = (k, d);
                }
            }
            from = best.0;
            from
        })
        .collect();
    (course, stops)
}

/// How wide the path is at each of the `n` points of its course, `points`
/// lying at `stops`: from one's width smoothly to the next one's. Empty when
/// it is `width` all along.
pub fn widths(points: &[PathPoint], stops: &[usize], n: usize, width: f32) -> Vec<f32> {
    let of = |p: &PathPoint| p.width.unwrap_or(width).max(1.0);
    if n == 0 || stops.len() != points.len() || points.iter().all(|p| of(p) == width.max(1.0)) {
        return Vec::new();
    }
    let mut out = vec![of(&points[0]); n];
    for (p, s) in points.windows(2).zip(stops.windows(2)) {
        let (a, b) = (of(&p[0]), of(&p[1]));
        for (k, w) in out.iter_mut().enumerate().skip(s[0]) {
            let t = ((k - s[0]) as f32 / (s[1] - s[0]).max(1) as f32).min(1.0);
            *w = if k >= s[1] { b } else { a + (b - a) * t * t * (3.0 - 2.0 * t) };
        }
    }
    out
}

/// How far aside a path goes round a tree at most, in blocks.
const ASIDE: i32 = 14;

/// `course` led round `trees` (the middle of each trunk and how thick it
/// is), keeping `room` blocks (at each point of the course) between its middle
/// and a trunk's edge where it can: of all the ways that stay beside it, the one that strays least,
/// turns least and meets no tree. Its ends stay where they are.
pub fn round_trees(course: &[P], trees: &[(P, f32)], room: &dyn Fn(usize) -> f32) -> Vec<P> {
    let n = course.len();
    if n < 8 || trees.is_empty() {
        return course.to_vec();
    }
    // A stage every two blocks, a place every block to either side.
    let every = (2.0 / STEP) as usize;
    let mut at: Vec<usize> = (0..n).step_by(every).collect();
    if at.last() != Some(&(n - 1)) {
        at.push(n - 1);
    }
    let side = |k: usize| -> P {
        let (a, b) = (course[k.saturating_sub(4)], course[(k + 4).min(n - 1)]);
        let l = dist(a, b).max(1e-3);
        (-(b.1 - a.1) / l, (b.0 - a.0) / l)
    };
    let places = (2 * ASIDE + 1) as usize;
    let cell = 16.0f32;
    let mut near: std::collections::HashMap<(i32, i32), Vec<(P, f32)>> = std::collections::HashMap::new();
    for t in trees {
        near.entry(((t.0.0 / cell).floor() as i32, (t.0.1 / cell).floor() as i32)).or_default().push(*t);
    }
    let blocked = |p: P, room: f32| -> f32 {
        let (cx, cz) = ((p.0 / cell).floor() as i32, (p.1 / cell).floor() as i32);
        let mut worst = 0.0f32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                for (t, thick) in near.get(&(cx + dx, cz + dz)).into_iter().flatten() {
                    worst = worst.max(room + thick - dist(p, *t));
                }
            }
        }
        worst
    };
    let mut cost = vec![f32::INFINITY; places];
    cost[ASIDE as usize] = 0.0;
    let mut from: Vec<Vec<u8>> = Vec::with_capacity(at.len());
    for &k in at.iter().skip(1) {
        let (s, room) = (side(k), room(k));
        let mut next = vec![f32::INFINITY; places];
        let mut way = vec![0u8; places];
        for (j, slot) in next.iter_mut().enumerate() {
            let o = j as f32 - ASIDE as f32;
            let p = (course[k].0 + s.0 * o, course[k].1 + s.1 * o);
            let hit = blocked(p, room);
            let here = 0.02 * o * o + if hit > 0.0 { 40.0 + 30.0 * hit } else { 0.0 };
            for (i, was) in cost.iter().enumerate().take(j + 2).skip(j.saturating_sub(1)) {
                let c = was + here + if i != j { 1.2 } else { 0.0 };
                if c < *slot {
                    *slot = c;
                    way[j] = i as u8;
                }
            }
        }
        cost = next;
        from.push(way);
    }
    // Back from its end, which stays.
    let mut j = ASIDE as usize;
    let mut offsets = vec![0.0f32; at.len()];
    for s in (0..from.len()).rev() {
        offsets[s + 1] = j as f32 - ASIDE as f32;
        j = from[s][j] as usize;
    }
    offsets[0] = 0.0;
    if offsets.iter().all(|o| *o == 0.0) {
        return course.to_vec();
    }
    // Eased, so that it swings round a tree rather than steps aside.
    for _ in 0..3 {
        let was = offsets.clone();
        for k in 1..offsets.len() - 1 {
            offsets[k] = 0.25 * was[k - 1] + 0.5 * was[k] + 0.25 * was[k + 1];
        }
    }
    let line: Vec<P> = (0..n)
        .map(|k| {
            let u = k as f32 / every as f32;
            let i = (u.floor() as usize).min(at.len() - 1);
            let (a, b) = (offsets[i], offsets[(i + 1).min(at.len() - 1)]);
            let o = a + (b - a) * (u - i as f32).clamp(0.0, 1.0);
            let s = side(k);
            (course[k].0 + s.0 * o, course[k].1 + s.1 * o)
        })
        .collect();
    crate::road::even(&line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(p: &[P]) -> Vec<PathPoint> {
        p.iter().map(|&p| PathPoint::new(p)).collect()
    }

    /// The sharpest turn of a course, in degrees over four blocks.
    fn sharpest(c: &[P]) -> f32 {
        c.windows(9)
            .map(|w| {
                let (u, v) = ((w[4].0 - w[0].0, w[4].1 - w[0].1), (w[8].0 - w[4].0, w[8].1 - w[4].1));
                ((u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1)).max(1e-6)).clamp(-1.0, 1.0).acos().to_degrees()
            })
            .fold(0.0, f32::max)
    }

    #[test]
    fn each_kind_runs_through_its_points() {
        let p = points(&[(0.5, 0.5), (40.5, 20.5), (80.5, 0.5), (90.5, 60.5)]);
        for kind in CurveKind::ALL {
            let (c, stops) = course(&p, kind, 3.0);
            assert_eq!(stops.len(), 4);
            assert!(stops.windows(2).all(|w| w[0] < w[1]), "{kind:?} {stops:?}");
            for (q, &s) in p.iter().zip(&stops) {
                assert!(dist(c[s], q.at) < 0.6, "{kind:?} passes {:?} at {:?}", q.at, c[s]);
            }
            assert!(c.windows(2).all(|w| dist(w[0], w[1]) <= STEP + 0.3), "{kind:?}");
        }
        assert!(sharpest(&course(&p, CurveKind::Smooth, 3.0).0) < 40.0);
        assert!(sharpest(&course(&p, CurveKind::Straight, 3.0).0) > 50.0);
    }

    #[test]
    fn right_angles_keep_to_the_axes() {
        let (c, _) = course(&points(&[(0.5, 0.5), (40.5, 20.5), (80.5, 0.5), (90.5, 60.5)]), CurveKind::RightAngles, 3.0);
        for w in c.windows(2) {
            assert!((w[0].0 - w[1].0).abs() < 1e-3 || (w[0].1 - w[1].1).abs() < 1e-3 || dist(w[0], w[1]) < 0.51, "{w:?}");
        }
        let turns = c.windows(3).filter(|w| ((w[1].0 - w[0].0) * (w[2].1 - w[1].1) - (w[1].1 - w[0].1) * (w[2].0 - w[1].0)).abs() > 0.05).count();
        assert!((3..=12).contains(&turns), "{turns} turns");
    }

    /// A point's bend: sharper at 0, rounder at 1, whatever the kind.
    #[test]
    fn a_bend_is_sharper_or_rounder() {
        for kind in CurveKind::ALL {
            let mut p = points(&[(0.5, 0.5), (40.5, 40.5), (80.5, 0.5)]);
            let turn = |p: &[PathPoint]| sharpest(&course(p, kind, 3.0).0);
            p[1].bend = Some(0.0);
            let sharp = turn(&p);
            p[1].bend = Some(0.5);
            let middle = turn(&p);
            p[1].bend = Some(1.0);
            let round = turn(&p);
            assert!(sharp > middle + 5.0 && middle > round, "{kind:?}: {sharp} {middle} {round}");
        }
    }

    #[test]
    fn a_path_goes_round_the_trees_in_its_way() {
        let (c, _) = course(&points(&[(0.5, 0.5), (100.5, 0.5)]), CurveKind::Smooth, 3.0);
        let trees = [((30.5, 0.5), 0.5), ((33.5, 5.5), 0.5), ((70.5, -1.5), 0.5)];
        let r = round_trees(&c, &trees, &|_| 2.5);
        assert_eq!((r[0], *r.last().unwrap()), (c[0], *c.last().unwrap()));
        for (t, _) in trees {
            let d = r.iter().map(|&p| dist(p, t)).fold(f32::MAX, f32::min);
            assert!(d > 2.0, "{d} from the tree at {t:?}");
        }
        // Where there is none, it runs as drawn.
        assert!(r.iter().filter(|p| (50.0..55.0).contains(&p.0)).all(|p| p.1.abs() < 6.0));
        assert_eq!(round_trees(&c, &[((50.0, 40.0), 0.5)], &|_| 2.5), c);
    }

    /// Points saved before they had a width read as they were, and are
    /// written as they were.
    #[test]
    fn points_of_before_have_no_width() {
        let p: PathPoint = serde_json::from_str(r#"{"at":[1.0,2.0],"bend":0.25}"#).unwrap();
        assert_eq!(p, PathPoint { bend: Some(0.25), ..PathPoint::new((1.0, 2.0)) });
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"at":[1.0,2.0],"bend":0.25}"#);
        assert!(widths(&[p, p], &[0, 9], 10, 4.0).is_empty());
    }
}
