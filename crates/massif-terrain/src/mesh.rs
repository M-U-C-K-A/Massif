//! Meshes: geometry a Terrain graph can shape by hand (see
//! `docs/design/terrain-meshes.md`).
//!
//! A [`Mesh`] is a list of sheets. A [`Sheet`] is a displaced grid: each
//! vertex keeps where it started on the terrain (its rest place, `(i, j)`
//! times the sheet's spacing) and where it is now, in 3D, so that moving
//! vertices sideways makes overhangs and arches with no re-meshing. A sheet
//! is solid below it, down to bedrock.
//!
//! Hand edits are [`Stroke`]s replayed in order over the incoming mesh,
//! each choosing its vertices by their rest place: the same strokes give
//! the same mesh, whatever changed upstream, at any level of detail.
//!
//! [`Columns`] turn a mesh back into what the map takes: per column, the
//! ground's height and the first span of rock over it.

use rayon::prelude::*;
use std::sync::{Arc, OnceLock};

/// A displaced grid, solid below.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// Vertices a side.
    pub m: usize,
    /// Blocks between rest places.
    pub spacing: f64,
    /// Each vertex's rest height (graph heights), row by row.
    pub rest: Vec<f32>,
    /// Each vertex's place now: x and z in blocks from the terrain's
    /// corner, y in graph heights.
    pub pos: Vec<[f32; 3]>,
}

impl Sheet {
    /// A sheet resting on `heights`, `m` samples a side `spacing` blocks
    /// apart.
    pub fn from_heights(heights: &[f32], m: usize, spacing: f64) -> Self {
        let pos = (0..m * m).map(|k| [((k % m) as f64 * spacing) as f32, heights[k], ((k / m) as f64 * spacing) as f32]).collect();
        Self { m, spacing, rest: heights.to_vec(), pos }
    }
}

/// Sheets, their solids united.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub sheets: Vec<Sheet>,
    columns: OnceLock<Arc<Columns>>,
}

impl PartialEq for Mesh {
    fn eq(&self, o: &Self) -> bool {
        self.sheets == o.sheets
    }
}

impl Mesh {
    pub fn new(sheets: Vec<Sheet>) -> Self {
        Self { sheets, columns: OnceLock::new() }
    }

    /// The mesh as columns, worked out once and kept.
    ///
    /// Worked out before the cell is asked to keep them, never by it: they
    /// are made on every thread, and one that waits for the others there may
    /// take up a job that asks for these very columns. The cell would wait
    /// for itself, for good. Two threads may make them at once instead: they
    /// make the same.
    pub fn columns(&self) -> Arc<Columns> {
        if let Some(made) = self.columns.get() {
            return made.clone();
        }
        let made = Arc::new(Columns::of(self));
        self.columns.get_or_init(|| made).clone()
    }
}

/// The tools a stroke can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Moves the surface round the anchor by an offset.
    Grab,
    /// Evens the surface out toward its neighbours.
    Smooth,
    /// Pushes the surface out along its normal.
    Inflate,
}

impl Tool {
    pub fn of(v: f64) -> Self {
        match v.round() as i64 {
            1 => Tool::Smooth,
            2 => Tool::Inflate,
            _ => Tool::Grab,
        }
    }
}

/// One hand edit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub tool: Tool,
    /// The anchor's rest place, in blocks from the terrain's corner.
    pub at: [f64; 2],
    /// Blocks.
    pub radius: f64,
    /// Grab: how far the anchor moved (x and z in blocks, y in graph
    /// heights).
    pub offset: [f64; 3],
    /// Smooth: 0 to 1; inflate: graph heights.
    pub strength: f64,
}

/// How much of a stroke a vertex `t` of its radius away takes: 1 at the
/// anchor, 0 at the radius, smooth at both ends.
#[inline]
fn falloff(t: f64) -> f64 {
    if t >= 1.0 { 0.0 } else { (1.0 - t * t).powi(2) }
}

impl Sheet {
    /// Where the surface that rested at `at` (blocks) is now: the nearest
    /// vertex's place.
    fn anchor(&self, at: [f64; 2]) -> [f64; 3] {
        let m = self.m as i64;
        let i = ((at[0] / self.spacing).round() as i64).clamp(0, m - 1) as usize;
        let j = ((at[1] / self.spacing).round() as i64).clamp(0, m - 1) as usize;
        self.pos[j * self.m + i].map(f64::from)
    }

    /// The vertices a stroke at rest place `at` takes, with how much: those
    /// within `radius` blocks, in 3D, of where that place's surface is now
    /// (so that grabbing a cliff's top leaves the ground at its foot), among
    /// those that rested within twice the radius of it.
    fn disc(&self, at: [f64; 2], radius: f64) -> Vec<(usize, f64)> {
        let s = self.spacing;
        let m = self.m as i64;
        let r = radius.max(1e-6);
        let c = self.anchor(at);
        let lo = |v: f64| (((v - 2.0 * r) / s).floor() as i64).clamp(0, m - 1) as usize;
        let hi = |v: f64| (((v + 2.0 * r) / s).ceil() as i64).clamp(0, m - 1) as usize;
        let mut out = Vec::new();
        for j in lo(at[1])..=hi(at[1]) {
            for i in lo(at[0])..=hi(at[0]) {
                let k = j * self.m + i;
                let p = self.pos[k];
                let d = ((p[0] as f64 - c[0]).powi(2) + (p[1] as f64 - c[1]).powi(2) + (p[2] as f64 - c[2]).powi(2)).sqrt();
                let w = falloff(d / r);
                if w > 0.0 {
                    out.push((k, w));
                }
            }
        }
        out
    }

    /// Plays `stroke` over the sheet.
    pub fn apply(&mut self, stroke: &Stroke) {
        let m = self.m;
        if m < 2 {
            return;
        }
        let disc = self.disc(stroke.at, stroke.radius);
        match stroke.tool {
            Tool::Grab => {
                let o = stroke.offset;
                for &(k, w) in &disc {
                    let p = &mut self.pos[k];
                    p[0] += (o[0] * w) as f32;
                    p[1] += (o[1] * w) as f32;
                    p[2] += (o[2] * w) as f32;
                }
                // A long pull stretches the triangles round the anchor into
                // slivers: the vertices round it slide along the surface
                // toward their neighbours' middle, the shape kept.
                let reach = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
                if reach > 2.0 * self.spacing {
                    let around = self.disc(stroke.at, stroke.radius * 1.5 + reach * 0.5);
                    let passes = ((reach / self.spacing).ceil() as usize * 2).clamp(4, 64);
                    self.relax(&around, &disc, passes);
                }
            }
            Tool::Smooth => {
                // A pass per four vertices of radius, so that a stroke evens
                // out about as much whatever the sheet's spacing.
                let passes = ((stroke.radius / self.spacing / 4.0).round() as usize).clamp(1, 8);
                let strength = stroke.strength.clamp(0.0, 1.0);
                for _ in 0..passes {
                    let moved: Vec<[f32; 3]> = disc
                        .iter()
                        .map(|&(k, w)| {
                            let (i, j) = (k % m, k / m);
                            let mut sum = [0.0f64; 3];
                            let mut count = 0.0;
                            for (di, dj) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                                let (a, b) = (i as i64 + di, j as i64 + dj);
                                if a < 0 || b < 0 || a >= m as i64 || b >= m as i64 {
                                    continue;
                                }
                                let q = self.pos[b as usize * m + a as usize];
                                for c in 0..3 {
                                    sum[c] += q[c] as f64;
                                }
                                count += 1.0;
                            }
                            let p = self.pos[k];
                            let t = strength * w;
                            [0, 1, 2].map(|c| (p[c] as f64 + (sum[c] / count - p[c] as f64) * t) as f32)
                        })
                        .collect();
                    for (&(k, _), p) in disc.iter().zip(moved) {
                        self.pos[k] = p;
                    }
                }
            }
            Tool::Inflate => {
                let normals: Vec<[f64; 3]> = disc.iter().map(|&(k, _)| self.normal(k)).collect();
                for (&(k, w), nrm) in disc.iter().zip(normals) {
                    let p = &mut self.pos[k];
                    for c in 0..3 {
                        p[c] += (nrm[c] * stroke.strength * w) as f32;
                    }
                }
            }
        }
    }

    /// Slides the vertices of `around` along the surface toward the middle
    /// of their four neighbours, `passes` times, those `held` takes most of
    /// staying where the stroke put them: the triangles even out, the shape
    /// stays. Each pass reads the places of the last (no order matters).
    fn relax(&mut self, around: &[(usize, f64)], held: &[(usize, f64)], passes: usize) {
        let m = self.m;
        let mut hold = std::collections::HashMap::with_capacity(held.len());
        for &(k, w) in held {
            hold.insert(k, w);
        }
        for _ in 0..passes {
            let moved: Vec<[f32; 3]> = around
                .iter()
                .map(|&(k, _)| {
                    let p = self.pos[k].map(f64::from);
                    let w = hold.get(&k).copied().unwrap_or(0.0);
                    let (i, j) = (k % m, k / m);
                    if w > 0.95 || i == 0 || j == 0 || i == m - 1 || j == m - 1 {
                        return self.pos[k];
                    }
                    let q = [self.pos[k - 1], self.pos[k + 1], self.pos[k - m], self.pos[k + m]];
                    let avg = [0, 1, 2].map(|c| q.iter().map(|v| v[c] as f64).sum::<f64>() / 4.0);
                    let d = [avg[0] - p[0], avg[1] - p[1], avg[2] - p[2]];
                    let n = self.normal(k);
                    let along = d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
                    let t = 0.5 * (1.0 - w);
                    [0, 1, 2].map(|c| (p[c] + (d[c] - n[c] * along) * t) as f32)
                })
                .collect();
            for (&(k, _), p) in around.iter().zip(moved) {
                self.pos[k] = p;
            }
        }
    }

    /// The surface's upward normal at vertex `k`.
    fn normal(&self, k: usize) -> [f64; 3] {
        let m = self.m;
        let (i, j) = (k % m, k / m);
        let at = |i: usize, j: usize| self.pos[j * m + i].map(f64::from);
        let (a, b) = (at(i.saturating_sub(1), j), at((i + 1).min(m - 1), j));
        let (c, d) = (at(i, j.saturating_sub(1)), at(i, (j + 1).min(m - 1)));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [d[0] - c[0], d[1] - c[1], d[2] - c[2]];
        // v × u points up for a flat sheet (x east, z south).
        let n = [v[1] * u[2] - v[2] * u[1], v[2] * u[0] - v[0] * u[2], v[0] * u[1] - v[1] * u[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
        n.map(|c| c / len)
    }
}

/// A mesh as the map takes it, at the first sheet's grid: per column, the
/// ground's height and the highest span of rock over it (top and bottom,
/// both the ground's height where there is none).
#[derive(Debug, Clone, PartialEq)]
pub struct Columns {
    pub m: usize,
    pub spacing: f64,
    pub ground: Vec<f32>,
    pub top: Vec<f32>,
    pub bottom: Vec<f32>,
    /// The ground the sheets rested on (the highest rest height).
    pub rest: Vec<f32>,
}

/// Crossings closer than this (graph heights) cancel out: a sheet folded
/// flat onto itself.
const SAME: f32 = 1e-3;

/// Voids thinner than this (graph heights) between rock are filled.
const VOID: f32 = 1.5;

impl Columns {
    /// Where each column crosses the sheets, sorted from the top: they
    /// alternate entering and leaving rock, the last entering it for good.
    pub fn of(mesh: &Mesh) -> Self {
        let Some(first) = mesh.sheets.first() else {
            return Self { m: 0, spacing: 1.0, ground: Vec::new(), top: Vec::new(), bottom: Vec::new(), rest: Vec::new() };
        };
        let (m, s) = (first.m, first.spacing);
        let mut rest = first.rest.clone();
        let mut hits: Vec<(u32, f32)> = Vec::new();
        for sheet in &mesh.sheets {
            if sheet.m == m {
                for (r, &v) in rest.iter_mut().zip(&sheet.rest) {
                    *r = r.max(v);
                }
            }
            hits.extend(crossings(sheet, m, s));
        }
        hits.par_sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        let mut ground = rest.clone();
        let mut top = rest.clone();
        let mut bottom = rest.clone();
        let mut k = 0;
        let mut ys: Vec<f32> = Vec::new();
        while k < hits.len() {
            let col = hits[k].0 as usize;
            ys.clear();
            while k < hits.len() && hits[k].0 as usize == col {
                let y = hits[k].1;
                // The sheet folded flat onto itself: in and out at once.
                if ys.last().is_some_and(|&l| l - y <= SAME) {
                    ys.pop();
                } else {
                    ys.push(y);
                }
                k += 1;
            }
            // An even count: a fold met edge on; drop its thinnest pair.
            if ys.len().is_multiple_of(2) && ys.len() >= 2 {
                let thin = (0..ys.len() - 1).min_by(|&a, &b| (ys[a] - ys[a + 1]).total_cmp(&(ys[b] - ys[b + 1]))).unwrap_or(0);
                ys.drain(thin..thin + 2);
            }
            if ys.is_empty() {
                continue;
            }
            // From the bottom up: the ground, then spans of rock over it; a
            // void thinner than VOID is filled (a crease where an overhang's
            // underside meets the slope would come out as a one-block gap).
            let mut g = ys[ys.len() - 1];
            let mut spans: Vec<[f32; 2]> = Vec::new();
            for pair in ys[..ys.len() - 1].chunks(2).rev() {
                let [t, b] = [pair[0], pair[1]];
                match spans.last_mut() {
                    None if b - g < VOID => g = t,
                    Some(last) if b - last[0] < VOID => last[0] = t,
                    _ => spans.push([t, b]),
                }
            }
            ground[col] = g;
            match spans.last() {
                Some(&[t, b]) => {
                    top[col] = t;
                    bottom[col] = b;
                }
                None => {
                    top[col] = g;
                    bottom[col] = g;
                }
            }
        }
        // Where there is no rock, top and bottom are equal at any height:
        // next to a slab, at its middle, so that its top and underside close
        // there (at the ground, a slab's edge would hang down to it like a
        // curtain).
        let has = |k: usize| top[k] - bottom[k] > 0.5;
        let edge: Vec<(usize, f32)> = (0..m * m)
            .into_par_iter()
            .filter(|&k| !has(k))
            .filter_map(|k| {
                let (i, j) = ((k % m) as i64, (k / m) as i64);
                let (mut sum, mut n) = (0.0, 0.0);
                for (di, dj) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let (a, b) = (i + di, j + dj);
                    if a < 0 || b < 0 || a >= m as i64 || b >= m as i64 {
                        continue;
                    }
                    let q = b as usize * m + a as usize;
                    if has(q) {
                        sum += 0.5 * (top[q] + bottom[q]);
                        n += 1.0;
                    }
                }
                (n > 0.0).then(|| (k, sum / n))
            })
            .collect();
        for (k, v) in edge {
            top[k] = v;
            bottom[k] = v;
        }
        Self { m, spacing: s, ground, top, bottom, rest }
    }

    /// Bilinear sample of `plane` at `(x, z)` blocks from the terrain's
    /// corner.
    pub fn sample(&self, plane: &[f32], x: f64, z: f64) -> f32 {
        let m = self.m;
        if m == 0 {
            return 0.0;
        }
        let (u, v) = ((x / self.spacing).clamp(0.0, (m - 1) as f64), (z / self.spacing).clamp(0.0, (m - 1) as f64));
        let (i, j) = ((u as usize).min(m.saturating_sub(2)), (v as usize).min(m.saturating_sub(2)));
        let (fx, fz) = ((u - i as f64) as f32, (v - j as f64) as f32);
        let at = |i: usize, j: usize| plane[j.min(m - 1) * m + i.min(m - 1)];
        let a = at(i, j) + (at(i + 1, j) - at(i, j)) * fx;
        let b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * fx;
        a + (b - a) * fz
    }
}

/// Where the columns of an `m`² grid `s` blocks apart cross `sheet`'s
/// triangles: (column, height).
fn crossings(sheet: &Sheet, m: usize, s: f64) -> Vec<(u32, f32)> {
    let sm = sheet.m;
    if sm < 2 {
        return Vec::new();
    }
    (0..sm - 1)
        .into_par_iter()
        .flat_map_iter(|j| {
            let mut out = Vec::new();
            for i in 0..sm - 1 {
                let p = |a: usize, b: usize| sheet.pos[b * sm + a];
                let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
                for tri in [[a, b, c], [a, c, d]] {
                    triangle(&tri, m, s, &mut out);
                }
            }
            out
        })
        .collect()
}

/// The columns under triangle `t`: point in triangle at each column's
/// place, the height interpolated. Edges follow a top-left rule, so that a
/// column on an edge or a vertex two triangles share is counted once.
fn triangle(t: &[[f32; 3]; 3], m: usize, s: f64, out: &mut Vec<(u32, f32)>) {
    let v = |k: usize| (t[k][0] as f64, t[k][2] as f64, t[k][1] as f64);
    let (mut a, mut b, c) = (v(0), v(1), v(2));
    let mut area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
    if area.abs() < 1e-12 {
        return;
    }
    // Wound one way whatever the sheet's folds.
    if area < 0.0 {
        std::mem::swap(&mut a, &mut b);
        area = -area;
    }
    // Edge `p → q`'s function at `(x, z)`, and whether a column on it counts.
    let edge = |p: (f64, f64, f64), q: (f64, f64, f64), x: f64, z: f64| (q.0 - p.0) * (z - p.1) - (q.1 - p.1) * (x - p.0);
    let owns = |p: (f64, f64, f64), q: (f64, f64, f64)| {
        let (dx, dz) = (q.0 - p.0, q.1 - p.1);
        dz > 0.0 || (dz == 0.0 && dx < 0.0)
    };
    let (own_bc, own_ca, own_ab) = (owns(b, c), owns(c, a), owns(a, b));
    let inside = |e: f64, own: bool| e > 0.0 || (e == 0.0 && own);
    let lo = |p: f64, q: f64, r: f64| ((p.min(q).min(r) / s).ceil().max(0.0)) as usize;
    let hi = |p: f64, q: f64, r: f64| (p.max(q).max(r) / s).floor().min((m - 1) as f64);
    let (i_hi, j_hi) = (hi(a.0, b.0, c.0), hi(a.1, b.1, c.1));
    if i_hi < 0.0 || j_hi < 0.0 {
        return;
    }
    for j in lo(a.1, b.1, c.1)..=j_hi as usize {
        for i in lo(a.0, b.0, c.0)..=i_hi as usize {
            let (px, pz) = (i as f64 * s, j as f64 * s);
            let (ea, eb, ec) = (edge(b, c, px, pz), edge(c, a, px, pz), edge(a, b, px, pz));
            if !(inside(ea, own_bc) && inside(eb, own_ca) && inside(ec, own_ab)) {
                continue;
            }
            let y = (ea * a.2 + eb * b.2 + ec * c.2) / area;
            out.push(((j * m + i) as u32, y as f32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(m: usize, h: f32) -> Sheet {
        Sheet::from_heights(&vec![h; m * m], m, 4.0)
    }

    /// Tiles that ask for a mesh's columns all at once, on threads that take
    /// up each other's work while they wait, all have them.
    #[test]
    fn columns_asked_for_at_once_never_wait_for_themselves() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap();
            pool.install(|| {
                for k in 0..200 {
                    let mesh = Mesh::new(vec![flat(160, k as f32)]);
                    // Every other job short and its own, so that some threads
                    // are free to help make the columns.
                    let ask = |i: usize| {
                        if !i.is_multiple_of(2) {
                            std::thread::sleep(std::time::Duration::from_micros(50));
                        }
                        i.is_multiple_of(2).then(|| mesh.columns())
                    };
                    let made: Vec<Arc<Columns>> = (0..32).into_par_iter().with_max_len(1).filter_map(ask).collect();
                    assert!(made.iter().all(|c| Arc::ptr_eq(c, &made[0])), "one is kept");
                }
            });
            let _ = tx.send(());
        });
        rx.recv_timeout(std::time::Duration::from_secs(120)).expect("the threads wait for each other");
    }

    #[test]
    fn a_flat_sheet_is_its_ground() {
        let c = Mesh::new(vec![flat(16, 10.0)]).columns();
        assert!(c.ground.iter().all(|&g| (g - 10.0).abs() < 1e-4));
        assert!(c.top.iter().zip(&c.bottom).all(|(t, b)| t == b));
        assert!(c.top.iter().all(|&t| (t - 10.0).abs() < 1e-4));
    }

    #[test]
    fn a_grab_sideways_off_a_step_makes_rock_over_the_ground() {
        // A step: 10 west of x = 32 blocks, 40 east of it.
        let m = 33;
        let heights: Vec<f32> = (0..m * m).map(|k| if (k % m) as f64 * 4.0 >= 64.0 { 40.0 } else { 10.0 }).collect();
        let mut sheet = Sheet::from_heights(&heights, m, 4.0);
        // Pull the cliff's top 20 blocks west.
        sheet.apply(&Stroke { tool: Tool::Grab, at: [64.0, 64.0], radius: 16.0, offset: [-20.0, 0.0, 0.0], strength: 0.0 });
        let c = Mesh::new(vec![sheet]).columns();
        let col = (64.0 / 4.0) as usize * m + (56.0 / 4.0) as usize;
        assert!(c.top[col] - c.bottom[col] > 1.0, "a span over x = 56: {} {} {}", c.top[col], c.bottom[col], c.ground[col]);
        assert!(c.bottom[col] > c.ground[col]);
    }

    /// Time a stroke takes on a 1024² sheet, and the worst stretch a strong
    /// grab leaves (longest edge over the spacing). `--nocapture` prints them.
    #[test]
    fn strokes_on_a_large_sheet() {
        let m = 1024;
        let heights: Vec<f32> = (0..m * m).map(|k| ((k % m) as f32 * 0.02).sin() * 20.0 + 60.0).collect();
        let mut sheet = Sheet::from_heights(&heights, m, 4.0);
        let stretch = |s: &Sheet| (1..m - 1).flat_map(|j| (1..m - 1).map(move |i| j * m + i)).map(|k| {
            let (p, q) = (s.pos[k], s.pos[k + 1]);
            ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt() / 4.0
        }).fold(0.0f32, f32::max);
        let t = std::time::Instant::now();
        let n = 200;
        for k in 0..n {
            let at = [512.0 + (k % 20) as f64 * 150.0, 512.0 + (k / 20) as f64 * 300.0];
            let tool = if k % 2 == 0 { Tool::Grab } else { Tool::Smooth };
            sheet.apply(&Stroke { tool, at, radius: 64.0, offset: [-30.0, 10.0, 0.0], strength: 0.5 });
        }
        let per = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        let mut lone = Sheet::from_heights(&heights, m, 4.0);
        let raw = { let mut s = lone.clone(); let d = s.disc([2048.0, 2048.0], 48.0); for &(k, w) in &d { s.pos[k][0] -= (120.0 * w) as f32; } stretch(&s) };
        lone.apply(&Stroke { tool: Tool::Grab, at: [2048.0, 2048.0], radius: 48.0, offset: [-120.0, 0.0, 0.0], strength: 0.0 });
        let relaxed = stretch(&lone);
        let t = std::time::Instant::now();
        let cols = Mesh::new(vec![sheet]).columns();
        let raster = t.elapsed().as_secs_f64() * 1000.0;
        println!("1024²: {per:.3} ms a stroke (200 grabs and smooths of radius 64), columns {raster:.0} ms; a 120-block pull stretches edges to {raw:.1}× the spacing raw, {relaxed:.1}× relaxed");
        assert!(per < 20.0 && relaxed < raw && cols.m == m);
    }

    #[test]
    fn smoothing_evens_a_spike_out() {
        let mut sheet = flat(17, 0.0);
        sheet.pos[8 * 17 + 8][1] = 50.0;
        sheet.apply(&Stroke { tool: Tool::Smooth, at: [32.0, 32.0], radius: 16.0, offset: [0.0; 3], strength: 1.0 });
        assert!(sheet.pos[8 * 17 + 8][1] < 25.0);
    }
}
