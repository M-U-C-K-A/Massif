//! Shapes of rock in 3D: arches, pillars, overhangs, hoodoos — what a height
//! map cannot hold — placed on a map and turned into blocks.
//!
//! A shape ([`RockShape`]) is a few **handles** along a path, each a ring
//! round it (its place, its two half-widths, its turn): a cliff ribbon, a
//! column, an arch, a crater's ring and a twisted chimney are the same thing
//! with other handles ([`Sweep`]). Handles are pulled with a soft selection
//! ([`Sweep::pull`]); the surface itself is dented or drawn out by
//! [`Pull`]s. The rock ([`Detail`], [`Beds`]) then comes from where a point
//! is: hard beds stand out and soft ones are worn back, joints split the
//! faces into blocks, the feet are undercut, scree lies round them.
//!
//! Nothing is a mesh: the shape is a field, about the distance to its
//! surface in blocks, negative inside ([`field`]), sampled a chunk of 16³ at
//! a time, whatever the order, and written into the map's sculpted chunks
//! ([`voxels`], [`crate::voxel`]), which the export, the views, undo and the
//! file know already.
//!
//! Rocks made as objects are here too: spikes and boulders from a few
//! settings, laid in blocks to be placed and painted on a map.

pub mod boulder;
mod burst;
pub mod cave;
pub mod dress;
pub mod field;
pub mod masonry;
mod spires;
mod split;
pub mod stone;
pub mod strew;
pub mod voxels;
mod weather;

use crate::registry::TerrainId;
use serde::{Deserialize, Serialize};

pub(crate) type V3 = [f32; 3];

#[inline]
pub(crate) fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a + b × k`.
#[inline]
pub(crate) fn along(a: V3, b: V3, k: f32) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

#[inline]
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(crate) fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-6 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 1.0, 0.0] }
}

/// A ring round the path of a [`Sweep`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Handle {
    /// Its centre, in blocks from where the shape stands (y up from the
    /// land there).
    pub at: [f32; 3],
    /// Half its width along the sweep's side, and across it.
    pub half: [f32; 2],
    /// How far it is turned round the path, in degrees.
    #[serde(default)]
    pub turn: f32,
}

impl Handle {
    pub const fn new(at: [f32; 3], half: [f32; 2]) -> Self {
        Handle { at, half, turn: 0.0 }
    }
}

/// A body drawn by rings along a path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sweep {
    pub handles: Vec<Handle>,
    /// The direction the first half-width of the rings is measured along
    /// (made square to the path): up for a ribbon, whose first half-width is
    /// then its height; through the arch for an arch.
    pub side: [f32; 3],
    /// The path comes back to its start.
    #[serde(default)]
    pub closed: bool,
    /// How square its rings are: 2 an ellipse, 8 nearly a box.
    pub square: f32,
}

impl Sweep {
    /// Moves handle `n` by `by`, and those within `radius` blocks of it the
    /// less the further they are: a soft selection.
    pub fn pull(&mut self, n: usize, by: [f32; 3], radius: f32) {
        let Some(from) = self.handles.get(n).map(|h| h.at) else { return };
        for (k, h) in self.handles.iter_mut().enumerate() {
            let w = if k == n { 1.0 } else { soft(sub(h.at, from), radius) };
            h.at = along(h.at, by, w);
        }
    }

    /// Widens handle `n` (`by` times each half-width), and those near it the
    /// less the further they are.
    pub fn swell(&mut self, n: usize, by: f32, radius: f32) {
        let Some(from) = self.handles.get(n).map(|h| h.at) else { return };
        for (k, h) in self.handles.iter_mut().enumerate() {
            let w = if k == n { 1.0 } else { soft(sub(h.at, from), radius) };
            h.half = h.half.map(|v| (v * (1.0 + (by - 1.0) * w)).max(0.5));
        }
    }
}

/// How much a soft selection of `radius` holds what is `d` away: 1 at its
/// middle, 0 from its edge on, flat at both.
#[inline]
pub(crate) fn soft(d: V3, radius: f32) -> f32 {
    let t = 1.0 - dot(d, d) / (radius * radius).max(1e-6);
    if t <= 0.0 { 0.0 } else { t * t }
}

/// A place of the surface drawn along `by`, with what is within `radius`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pull {
    pub at: [f32; 3],
    pub by: [f32; 3],
    pub radius: f32,
}

/// One bed of the rock.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bed {
    pub terrain: TerrainId,
    /// The least and the most it is thick, in blocks.
    pub thick: (f32, f32),
    /// 1: stands out as a ledge; 0: worn all the way back.
    pub hard: f32,
}

/// The beds of the rock, upwards, over and over: they run through the whole
/// shape, from one foot of an arch to the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Beds {
    pub beds: Vec<Bed>,
    /// How far they rise, blocks a block, eastwards and southwards.
    pub dip: [f32; 2],
    /// How far they waver from a plane, in blocks.
    pub waver: f32,
    /// Over how many blocks a hard bed's edge is rounded to a soft one's:
    /// small for the clean ledges of sandstone, large for knobbly silt.
    pub round: f32,
    /// The block of the world they are laid from; `None`: where the shape
    /// stands. Shapes and caves given the same block and seed are cut in the
    /// same beds, which run from one into the other.
    #[serde(default)]
    pub from: Option<[i32; 3]>,
    /// The seed they are laid by; `None`: the shape's.
    #[serde(default)]
    pub seed: Option<u64>,
}

impl Beds {
    /// The same beds, laid from block `at` of the world by `seed`.
    pub fn laid_from(&self, at: [i32; 3], seed: u64) -> Self {
        Beds { from: Some(at), seed: Some(seed), ..self.clone() }
    }
}

/// What lies on the flat tops: snow, grass, sand.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    pub terrain: TerrainId,
    /// The lowest height it lies at, in blocks over the shape's foot.
    pub from: f32,
    /// How flat a place must be to hold it: 0 any top, 1 only where the
    /// rock goes on level on every side.
    pub flat: f32,
}

/// Scree round the foot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scree {
    pub terrain: TerrainId,
    /// How high it banks against the rock, in blocks, and how far it reaches.
    pub height: f32,
    pub reach: f32,
    /// The largest fallen block's half-width; 0 for none.
    pub boulders: f32,
    /// The share of the ground they take near the foot, 0 to 1.
    pub fallen: f32,
}

/// How the surface is worn. Lengths in blocks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    /// How far back a soft bed is worn from a hard one.
    pub ledges: f32,
    /// How deep the seams between beds are cut.
    pub seams: f32,
    /// How far apart the joints are: near-vertical planes, two families
    /// crossing each other, that split the rock into blocks.
    pub joints: f32,
    /// How unevenly the blocks between joints have broken away.
    pub broken: f32,
    /// How deep the open cracks go in.
    pub cracks: f32,
    /// How far the weather's rounding moves the surface, and over what
    /// length.
    pub rough: f32,
    pub rough_size: f32,
    /// How deep the foot is worn back by blown sand and wet ground, and how
    /// high.
    pub undercut: f32,
    pub undercut_height: f32,
}

/// A shape of rock on the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RockShape {
    pub seed: u64,
    /// The bodies it is made of, joined with a fillet of `blend` blocks.
    pub parts: Vec<Sweep>,
    pub blend: f32,
    /// Bodies taken out of it: a window, a cave.
    #[serde(default)]
    pub hollows: Vec<Sweep>,
    #[serde(default)]
    pub pulls: Vec<Pull>,
    pub beds: Beds,
    pub detail: Detail,
    /// Dark streaks down the steep faces, where water runs.
    #[serde(default)]
    pub streaks: Option<TerrainId>,
    #[serde(default)]
    pub covers: Vec<Cover>,
    #[serde(default)]
    pub scree: Option<Scree>,
    /// Fill the caves it stands over: without it, what a cave emptied stays
    /// empty, whichever of the two came first.
    #[serde(default)]
    pub fills: bool,
    /// Keep the pieces that touch nothing: floating rocks.
    #[serde(default)]
    pub floating: bool,
}

impl RockShape {
    /// A shape of one body in rock of `beds`, worn as its size asks.
    fn of(seed: u64, parts: Vec<Sweep>, beds: Beds, size: f32) -> Self {
        // Detail does not grow as fast as the shape: a cliff twice as high
        // has more beds, not beds twice as thick.
        let k = (size / 80.0).sqrt().clamp(0.4, 2.5);
        RockShape {
            seed,
            parts,
            blend: 5.0 * k,
            hollows: Vec::new(),
            pulls: Vec::new(),
            beds,
            detail: Detail { ledges: 2.6 * k, seams: 1.0, joints: 11.0 * k, broken: 2.2 * k, cracks: 3.0 * k, rough: 1.5 * k, rough_size: 15.0 * k, undercut: 2.5 * k, undercut_height: 6.0 * k },
            streaks: None,
            covers: Vec::new(),
            scree: None,
            fills: false,
            floating: false,
        }
    }

    /// A natural arch, `width` from foot to foot and `height` to its crown,
    /// along x: what is left of a fin, whose stump still holds one side. Its
    /// legs are pinched over their feet, one shoulder heavy, the span
    /// thinnest off its middle.
    pub fn arch(seed: u64, width: f32, height: f32, beds: Beds) -> Self {
        let (w, h) = (width / 2.0, height);
        let t = width / 80.0;
        let at = |x: f32, y: f32, z: f32, through: f32, across: f32| Handle::new([x * w, y * h, z * t], [through * t, across * t]);
        let arch = Sweep {
            handles: vec![
                at(-1.0, -0.22, 0.0, 13.0, 18.0),
                at(-0.95, 0.06, 0.5, 10.5, 14.0),
                at(-0.90, 0.22, 1.0, 8.6, 10.5),
                at(-0.86, 0.42, 1.0, 10.0, 13.0),
                at(-0.66, 0.67, 0.5, 9.0, 13.5),
                at(-0.30, 0.835, 0.0, 7.0, 8.6),
                at(0.08, 0.89, -1.0, 5.4, 5.4),
                at(0.42, 0.865, -1.5, 4.8, 4.5),
                at(0.71, 0.71, -1.0, 6.2, 8.2),
                at(0.81, 0.45, 0.0, 6.6, 7.6),
                at(0.80, 0.21, 0.5, 5.4, 5.8),
                at(0.84, 0.05, 0.5, 7.6, 9.0),
                at(0.92, -0.22, 0.0, 11.0, 14.0),
            ],
            side: [0.0, 0.0, 1.0],
            closed: false,
            square: 3.8,
        };
        let stump = Sweep {
            handles: vec![
                Handle::new([-0.92 * w, 0.04 * h, 0.0], [0.42 * h, 8.5 * t]),
                Handle::new([-1.25 * w, 0.02 * h, 1.5 * t], [0.33 * h, 8.0 * t]),
                Handle::new([-1.52 * w, 0.0, 2.5 * t], [0.19 * h, 7.0 * t]),
                Handle::new([-1.80 * w, -0.04 * h, 2.0 * t], [0.10 * h, 5.0 * t]),
            ],
            side: [0.0, 1.0, 0.0],
            closed: false,
            square: 4.0,
        };
        let mut s = Self::of(seed, vec![arch, stump], beds, height.max(width));
        s.detail.broken *= 1.35;
        s
    }

    /// A hoodoo: a broad foot, a stack pinched where its beds are soft, a
    /// neck, and a cap of hard rock wider than what holds it.
    pub fn hoodoo(seed: u64, height: f32, beds: Beds) -> Self {
        let h = height;
        let at = |x: f32, y: f32, z: f32, a: f32, b: f32| Handle::new([x * h, y * h, z * h], [a * h, b * h]);
        let stack = Sweep {
            handles: vec![
                at(0.0, -0.18, 0.0, 0.30, 0.28),
                at(0.0, 0.05, 0.0, 0.215, 0.20),
                at(0.012, 0.18, 0.0, 0.155, 0.145),
                at(0.030, 0.32, 0.010, 0.15, 0.135),
                at(0.034, 0.44, 0.016, 0.115, 0.105),
                at(0.014, 0.58, 0.012, 0.135, 0.12),
                at(-0.002, 0.70, 0.004, 0.10, 0.09),
                at(-0.008, 0.80, 0.0, 0.085, 0.08),
            ],
            side: [1.0, 0.0, 0.0],
            closed: false,
            square: 2.5,
        };
        let cap = Sweep {
            handles: vec![
                at(-0.010, 0.77, 0.0, 0.085, 0.08),
                at(-0.024, 0.80, 0.004, 0.135, 0.115),
                at(-0.036, 0.845, 0.008, 0.17, 0.14),
                at(-0.040, 0.895, 0.010, 0.155, 0.135),
                at(-0.050, 0.94, 0.012, 0.11, 0.10),
            ],
            side: [1.0, 0.0, 0.0],
            closed: false,
            square: 6.0,
        };
        let mut s = Self::of(seed, vec![stack, cap], beds, height);
        s.blend = 1.5;
        // Silt weathers into knobs and flutes rather than flat faces.
        s.detail.rough *= 1.5;
        s.detail.rough_size *= 0.65;
        s.detail.broken *= 1.35;
        s.detail.joints *= 0.8;
        s
    }

    /// A plain column.
    pub fn column(seed: u64, height: f32, radius: f32, beds: Beds) -> Self {
        let handles = [(-0.2, 1.25), (0.1, 1.0), (0.4, 0.9), (0.7, 0.85), (1.0, 0.7)].iter().map(|&(y, r)| Handle::new([0.0, y * height, 0.0], [r * radius; 2])).collect();
        Self::of(seed, vec![Sweep { handles, side: [1.0, 0.0, 0.0], closed: false, square: 3.0 }], beds, height)
    }

    /// A cliff along the points of `line` (x, z), `height` high and
    /// `thick` thick, its lip hanging `lean` blocks over its foot.
    pub fn ribbon(seed: u64, line: &[[f32; 2]], height: f32, thick: f32, lean: f32, beds: Beds) -> Self {
        let handles = line
            .iter()
            .map(|p| Handle { at: [p[0], height * 0.4, p[1]], half: [height * 0.6, thick / 2.0], turn: lean.atan2(height).to_degrees() })
            .collect();
        Self::of(seed, vec![Sweep { handles, side: [0.0, 1.0, 0.0], closed: false, square: 6.0 }], beds, height)
    }

    /// The ring of a crater, `radius` to its crest.
    pub fn ring(seed: u64, radius: f32, height: f32, thick: f32, beds: Beds) -> Self {
        let handles = (0..12)
            .map(|k| {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                let up = 1.0 + 0.18 * crate::caves::noise::gradient(seed, a.cos() * 1.7 + 9.3, 0.4, a.sin() * 1.7 + 4.1);
                Handle::new([a.cos() * radius, height * 0.3 * up, a.sin() * radius], [height * 0.7 * up, thick / 2.0])
            })
            .collect();
        Self::of(seed, vec![Sweep { handles, side: [0.0, 1.0, 0.0], closed: true, square: 2.4 }], beds, height)
    }

    /// A chimney: a leaning square stack that turns `twist` degrees on the
    /// way up.
    pub fn chimney(seed: u64, height: f32, radius: f32, twist: f32, beds: Beds) -> Self {
        let handles = (0..7)
            .map(|k| {
                let t = k as f32 / 6.0;
                let r = radius * (1.25 - 0.65 * t);
                let sway = (t * 4.0).sin() * radius * 0.35;
                Handle { at: [sway, (t * 1.2 - 0.2) * height, sway * 0.5], half: [r, r * 0.8], turn: twist * t }
            })
            .collect();
        Self::of(seed, vec![Sweep { handles, side: [1.0, 0.0, 0.0], closed: false, square: 5.0 }], beds, height)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cave_tests;

#[cfg(test)]
mod dress_tests;

#[cfg(test)]
mod boulder_tests;
