//! Shapes: landforms with real shape controls — mountains by type, ranges
//! along a drawn spine, peaks placed by hand, massifs, coasts and islands —
//! and, to come, plateaus, faults, canyons, valleys, dunes and karst.
//!
//! Shapes give heights in blocks over a Base, so that they combine as they
//! are (Max sets them side by side, Add raises one on another with Base 0).
//! Positions are fractions of the terrain and sizes in blocks: a graph keeps
//! its layout on a larger terrain, which then holds more of them.

mod coasts;
mod forms;
mod land;
mod landforms;
mod mountains;
pub(crate) use mountains::implicit_peaks;
mod valleys;
mod volcano;
mod worn;

use crate::kernel::Ctx;
use crate::noise::{Fbm, ROW};
use crate::registry::NodeSpec;

/// The node types of this family, in the library's order.
pub static NODES: &[&NodeSpec] = &[
    &worn::MOUNTAIN_3,
    &mountains::MOUNTAIN_2,
    &mountains::MOUNTAIN,
    &mountains::ALPINE,
    &mountains::ROUNDED,
    &mountains::FULL_RANGE,
    &mountains::RANGE_2,
    &mountains::RANGE,
    &worn::PEAKS_3,
    &mountains::PEAKS_2,
    &mountains::PEAKS,
    &volcano::VOLCANO_4,
    &volcano::VOLCANO_3,
    &volcano::VOLCANO_2,
    &landforms::VOLCANO,
    &landforms::MESA_2,
    &landforms::MESA,
    &valleys::CANYON_4,
    &valleys::CANYON_3,
    &valleys::CANYON_2,
    &valleys::CANYON,
    &worn::GLACIAL_2,
    &valleys::GLACIAL,
    &valleys::FAULT_2,
    &valleys::FAULT,
    &landforms::DUNES_3,
    &landforms::DUNES_2,
    &landforms::DUNES,
    &landforms::KARST,
    &landforms::CRATERS,
    &coasts::ISLAND,
    &coasts::ARCHIPELAGO,
    &coasts::COASTLINE,
];

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The relief laid over a shape: ridged crests mixed with eroded valleys
/// by `sharpness`, from features `detail` blocks wide down to a few blocks.
pub(crate) struct Relief {
    ridged: Fbm,
    eroded: Fbm,
    sharpness: f32,
}

impl Relief {
    /// Octaves down to `finest` blocks: the samples' spacing, so that a
    /// coarse level does not alias what only a finer one can hold.
    pub fn new(detail: f64, roughness: f64, sharpness: f64, finest: f64, seed: u32) -> Self {
        let gain = 0.35 + 0.3 * roughness;
        let finest = finest.max(2.0);
        Self {
            ridged: Fbm::down_to(detail, finest, gain, seed ^ 0x51ed_270b),
            eroded: Fbm::down_to(detail * 1.6, finest, gain, seed ^ 0x2545_f491),
            sharpness: sharpness as f32,
        }
    }

    /// From 0 to 1.
    pub fn at(&self, x: f64, z: f64) -> f32 {
        let r = if self.sharpness > 0.0 { self.ridged.ridged(x, z, self.sharpness) } else { 0.0 };
        let e = if self.sharpness < 1.0 { self.eroded.eroded(x, z, 1.5) } else { 0.0 };
        e + (r - e) * self.sharpness
    }

    /// [`Self::at`] at each sample of a row.
    pub fn row(&self, xs: &[f64], zs: &[f64], out: &mut [f32]) {
        let mut ridged = [0.0f32; ROW];
        let ridged = &mut ridged[..out.len()];
        if self.sharpness > 0.0 {
            self.ridged.ridged_row(xs, zs, self.sharpness, ridged);
        }
        match self.sharpness < 1.0 {
            true => self.eroded.eroded_row(xs, zs, 1.5, out),
            false => out.fill(0.0),
        }
        for (e, r) in out.iter_mut().zip(ridged) {
            *e += (*r - *e) * self.sharpness;
        }
    }
}

/// Moves positions by a smooth noise: lines wander, nothing is straight.
pub(crate) struct Warp {
    x: Fbm,
    z: Fbm,
    amount: f64,
}

impl Warp {
    pub fn new(scale: f64, amount: f64, seed: u32) -> Self {
        Self { x: Fbm::new(scale, 4, 0.5, seed ^ 0x68e3_1da4), z: Fbm::new(scale, 4, 0.5, seed ^ 0xb529_7a4d), amount }
    }

    pub fn at(&self, x: f64, z: f64) -> (f64, f64) {
        if self.amount <= 0.0 {
            return (x, z);
        }
        (x + self.amount * self.x.at(x, z) as f64, z + self.amount * self.z.at(x, z) as f64)
    }

    /// Moves each position of a row, as [`Self::at`] does.
    pub fn row(&self, xs: &mut [f64], zs: &mut [f64]) {
        if self.amount <= 0.0 {
            return;
        }
        let (mut dx, mut dz) = ([0.0f32; ROW], [0.0f32; ROW]);
        let (dx, dz) = (&mut dx[..xs.len()], &mut dz[..xs.len()]);
        self.x.at_row(xs, zs, dx);
        self.z.at_row(xs, zs, dz);
        for (x, d) in xs.iter_mut().zip(dx) {
            *x += self.amount * *d as f64;
        }
        for (z, d) in zs.iter_mut().zip(dz) {
            *z += self.amount * *d as f64;
        }
    }
}

/// A noise over a run of samples, made whole ([`Fbm::at_row`] and its
/// likes) once a sample of it is asked for: much faster than sample by
/// sample, and not made where no sample needs it.
#[derive(Clone)]
pub(crate) struct Ahead {
    made: bool,
    values: [f32; ROW],
}

impl Ahead {
    pub const fn new() -> Self {
        Self { made: false, values: [0.0; ROW] }
    }

    /// The noise at sample `i` of a run `len` long; `make` makes them all.
    #[inline(always)]
    pub fn at(&mut self, i: usize, len: usize, make: impl FnOnce(&mut [f32])) -> f32 {
        if !self.made {
            make(&mut self.values[..len]);
            self.made = true;
        }
        self.values[i]
    }

    /// Another run begins.
    pub fn next(&mut self) {
        self.made = false;
    }
}

/// The kernel's tile row by row, in runs of [`ROW`] samples at most: the
/// index of a run's first sample, and its samples' positions in blocks from
/// the terrain's corner.
pub(crate) fn rows(ctx: &Ctx, mut each: impl FnMut(usize, &[f64], &[f64])) {
    let w = ctx.rect.w as usize;
    let (mut xs, mut zs) = ([0.0f64; ROW], [0.0f64; ROW]);
    for j in 0..ctx.rect.h as usize {
        for from in (0..w).step_by(ROW) {
            let n = (w - from).min(ROW);
            for i in 0..n {
                (xs[i], zs[i]) = ctx.world(ctx.rect.x + (from + i) as i32, ctx.rect.z + j as i32);
            }
            each(j * w + from, &xs[..n], &zs[..n]);
        }
    }
}

/// [`rows`], with each sample's position moved by `warp` too: the index of
/// a run's first sample, the samples' positions, then those moved.
pub(crate) fn warped(ctx: &Ctx, warp: &Warp, mut each: impl FnMut(usize, &[f64], &[f64], &[f64], &[f64])) {
    let (mut wx, mut wz) = ([0.0f64; ROW], [0.0f64; ROW]);
    rows(ctx, |from, xs, zs| {
        let (wx, wz) = (&mut wx[..xs.len()], &mut wz[..xs.len()]);
        wx.copy_from_slice(xs);
        wz.copy_from_slice(zs);
        warp.row(wx, wz);
        each(from, xs, zs, wx, wz);
    });
}

/// Each sample of the kernel's tile, with its index and its position in
/// blocks from the terrain's corner.
pub(crate) fn samples<'a>(ctx: &'a Ctx<'a>) -> impl Iterator<Item = (usize, f64, f64)> + 'a {
    let w = ctx.rect.w as usize;
    (0..ctx.rect.area()).map(move |k| {
        let (x, z) = ctx.world(ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32);
        (k, x, z)
    })
}

/// The finest relief a level can hold: twice its samples' spacing.
pub(crate) fn finest(ctx: &Ctx) -> f64 {
    (2.0 * ctx.spacing()).max(3.0)
}

/// The corners of the kernel's tile, in blocks.
pub(crate) fn bounds(ctx: &Ctx) -> (f64, f64, f64, f64) {
    let (x0, z0) = ctx.world(ctx.rect.x, ctx.rect.z);
    let (x1, z1) = ctx.world(ctx.rect.x1(), ctx.rect.z1());
    (x0, z0, x1, z1)
}
