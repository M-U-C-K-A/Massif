//! Rivers: one engine for the River tool and the terrain graphs' Rivers
//! node, over the map or over a relief sampled at any spacing.
//!
//! A river is worked out in blocks, apart from any grid, in three steps:
//!
//! 1. its **way** ([`course`]): the way water takes over the land, rid of
//!    its steps from cell to cell, brought to the bottom of its valley and
//!    left to wear its bends as rivers do (outwards, a little downstream),
//!    within the room its valley gives it;
//! 2. its **profile** ([`shape`]): how wide and deep it is, how it bends,
//!    and the level of its water, a whole block that only ever goes down;
//! 3. its **bed** ([`lay`]): what each column becomes, from the river near
//!    it and the ground there alone. A column is the same whatever part of
//!    the land is laid with it, so a preview, a window of a large terrain
//!    and the whole map agree, and parts are laid side by side.
//!
//! What holds for every river, whatever the land: its water never rises
//! downstream; no column of it stands beside a dry one lower than it (the
//! bank is raised to it); and beside water two blocks lower only at a fall
//! of its own ([`lay`] says how each is kept).

pub mod course;
pub mod dress;
pub mod hand;
pub mod lay;
pub mod look;
pub mod network;
pub mod shape;
pub mod tool;
pub mod whole;
#[cfg(test)]
mod tests;

/// A relief: heights on a grid, `step` blocks between its samples, the
/// first at block (`x0`, `z0`).
#[derive(Clone, Copy)]
pub struct Relief<'a> {
    pub w: usize,
    pub d: usize,
    pub x0: f32,
    pub z0: f32,
    pub step: f32,
    /// The ground (`NaN`: off the map).
    pub h: &'a [f32],
    /// The surface of the water there already (`NaN`: none); empty where
    /// there is none at all.
    pub water: &'a [f32],
}

impl Relief<'_> {
    fn index(&self, x: f32, z: f32) -> Option<usize> {
        let (i, j) = (((x - self.x0) / self.step).round(), ((z - self.z0) / self.step).round());
        (i >= 0.0 && j >= 0.0 && i < self.w as f32 && j < self.d as f32).then(|| j as usize * self.w + i as usize)
    }

    /// The ground at a place, between the samples around it.
    pub fn at(&self, x: f32, z: f32) -> Option<f32> {
        let (u, v) = ((x - self.x0) / self.step, (z - self.z0) / self.step);
        if !(u >= -0.5 && v >= -0.5 && u <= self.w as f32 - 0.5 && v <= self.d as f32 - 0.5) {
            return None;
        }
        let (u, v) = (u.clamp(0.0, (self.w - 1) as f32), v.clamp(0.0, (self.d - 1) as f32));
        let (i, j) = ((u as usize).min(self.w.saturating_sub(2)), (v as usize).min(self.d.saturating_sub(2)));
        let (fu, fv) = (u - i as f32, v - j as f32);
        let g = |a: usize, b: usize| self.h[b.min(self.d - 1) * self.w + a.min(self.w - 1)];
        let (a, b, c, d) = (g(i, j), g(i + 1, j), g(i, j + 1), g(i + 1, j + 1));
        let top = a + (b - a) * fu;
        let h = top + (c + (d - c) * fu - top) * fv;
        if h.is_nan() { self.index(x, z).map(|k| self.h[k]).filter(|h| !h.is_nan()) } else { Some(h) }
    }

    /// The surface of the water at a place, if there is some already.
    pub fn wet(&self, x: f32, z: f32) -> Option<f32> {
        let k = self.index(x, z)?;
        self.water.get(k).copied().filter(|w| !w.is_nan() && *w > self.h[k] + 0.3)
    }
}

/// Where the heights of the land are read, whatever holds them.
pub(crate) trait Heights {
    fn at(&self, x: f32, z: f32) -> Option<f32>;
    fn wet(&self, x: f32, z: f32) -> Option<f32>;
}

impl Heights for Relief<'_> {
    fn at(&self, x: f32, z: f32) -> Option<f32> {
        Relief::at(self, x, z)
    }

    fn wet(&self, x: f32, z: f32) -> Option<f32> {
        Relief::wet(self, x, z)
    }
}

/// How rivers are made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Width and depth of the largest river where it ends, in blocks.
    pub width: f32,
    pub depth: f32,
    /// How much it bends where the land lets it, 0 to 1.
    pub bends: f32,
    /// How wide a valley it wears beside it, 0 (its banks alone) to 1.
    pub valley: f32,
    /// How much it parts round bars of gravel, 0 to 1.
    pub braids: f32,
    /// How much it parts into arms where it reaches a low coast, 0 to 1.
    pub delta: f32,
    /// The sea's level (its surface, in blocks), if there is one.
    pub sea: Option<f32>,
    pub seed: u64,
    /// Blocks of sand and gravel more along its water.
    pub beach: f32,
    /// How many islands stand in it where it is wide enough, 0 to 1.
    pub islands: f32,
    /// Built rather than worn: straight sides, a flat bed, a rim of stone a
    /// block over the water.
    pub built: bool,
    /// Laid by hand: beaches inside its bends alone, a bank cut outside them,
    /// the grass down to the water elsewhere but for a few patches of gravel.
    pub by_hand: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { width: 16.0, depth: 5.0, bends: 0.6, valley: 0.5, braids: 0.25, delta: 0.0, sea: None, seed: 1, beach: 0.0, islands: 0.0, built: false, by_hand: false }
    }
}

/// What the ground of a column becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Soil {
    /// As it was.
    #[default]
    Kept = 0,
    Gravel = 1,
    Sand = 2,
    /// Clay and mud, where the water is slow.
    Mud = 3,
    /// Bare rock: the lips of falls, boulders, gorges.
    Rock = 4,
    /// Bare earth, where a bend cuts its bank.
    Earth = 5,
}

impl Soil {
    pub const ALL: [Soil; 6] = [Soil::Kept, Soil::Gravel, Soil::Sand, Soil::Mud, Soil::Rock, Soil::Earth];
}

/// No water of a river's.
pub const DRY: i16 = i16::MIN;

/// A point of a river, from its source down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Knot {
    pub x: f32,
    pub z: f32,
    /// Blocks along the river from its source.
    pub s: f32,
    /// Half the width of its water.
    pub half: f32,
    /// Its depth where it is deepest.
    pub depth: f32,
    /// The level of its water.
    pub level: i16,
    /// The level of its valley's floor: its water's, a fall going down as a
    /// slope rather than a wall across the valley.
    pub floor: f32,
    /// How it bends: 0 straight, to 1 a sharp bend to the left, −1 to the
    /// right, felt a little downstream of where it turns.
    pub bend: f32,
    /// 0 down a steep slope to 1 on a plain.
    pub gentle: f32,
    /// 0 to 1: how much of its bed is bars.
    pub braids: f32,
    /// In water there already: 0 not, to 1 where its channel has faded
    /// into that water's floor.
    pub under: f32,
    /// 0 to 1: how irregular its shore is, as round a pond.
    pub ragged: f32,
    /// 0 to 1: a marsh, shallow, with ground out of its water here and there.
    pub fen: f32,
}

/// A river, or an arm of one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct River {
    pub knots: Vec<Knot>,
    /// The river it runs into, or parts from.
    pub joins: Option<u32>,
}

impl River {
    pub fn length(&self) -> f32 {
        self.knots.last().map_or(0.0, |k| k.s)
    }
}

/// A lake on a river's way: cells `step` blocks a side, from block
/// (`x0`, `z0`), under water up to `level`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lake {
    pub x0: f32,
    pub z0: f32,
    pub step: f32,
    pub w: usize,
    pub d: usize,
    pub cells: Vec<bool>,
    pub level: i16,
}

impl Lake {
    /// One of the blocks `cells`; `None` if there are none.
    pub fn of(cells: &[(i32, i32)], level: i16) -> Option<Lake> {
        let (x0, x1) = (cells.iter().map(|c| c.0).min()?, cells.iter().map(|c| c.0).max()?);
        let (z0, z1) = (cells.iter().map(|c| c.1).min()?, cells.iter().map(|c| c.1).max()?);
        let (w, d) = ((x1 - x0 + 1) as usize, (z1 - z0 + 1) as usize);
        let mut held = vec![false; w * d];
        for c in cells {
            held[(c.1 - z0) as usize * w + (c.0 - x0) as usize] = true;
        }
        Some(Lake { x0: x0 as f32, z0: z0 as f32, step: 1.0, w, d, cells: held, level })
    }

    /// Whether a place is in it.
    pub fn holds(&self, x: f32, z: f32) -> bool {
        let (i, j) = (((x - self.x0) / self.step).floor(), ((z - self.z0) / self.step).floor());
        i >= 0.0 && j >= 0.0 && i < self.w as f32 && j < self.d as f32 && self.cells[j as usize * self.w + i as usize]
    }
}

/// The rivers of a whole relief: found where water gathers on it, and laid
/// out. `None` if `stop` said so.
pub fn rivers(land: &Relief, what: &network::Search, style: &Style, stop: &dyn Fn() -> bool) -> Option<shape::Net> {
    let (ways, lakes) = network::trace(land, what, stop)?;
    shape::lay_out(land, &ways, lakes, style, true, stop)
}

/// `t` from 0 at `a` to 1 at `b`, eased.
#[inline]
pub(crate) fn ease(a: f32, b: f32, t: f32) -> f32 {
    let t = ((t - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
