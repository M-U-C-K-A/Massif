//! Caves as shapes of their own: galleries along a path, chambers, mouths,
//! chimneys up to the day, cut into the land and into the shapes that stand
//! on it.
//!
//! A cave ([`CaveShape`]) is a [`RockShape`] whose bodies are the empty part:
//! the same rings, pulled by the same handles, in the same beds. Hard beds
//! stand into it, soft ones are worn back, its roof breaks along a bed, its
//! cracks open into the rock. What lies on its floor — rubble against the
//! walls, blocks fallen from the roof, a heap under each chimney — is rock
//! left uncut, so that a cave takes away; it adds only the slabs that came
//! down before its mouths ([`Floor::slabs`]).
//!
//! What it empties stays empty: it is marked (air that has a terrain, which
//! older versions read as air), and a shape placed over it later leaves it
//! so, unless it is told to fill it ([`RockShape::fills`]). A cave cut before
//! a shape and one cut after give the same blocks.
//!
//! The rock near it takes the terrain of its beds, but for the land's own
//! surface and for what has a terrain of its own (a shape placed before:
//! only what lies on the floor covers that).
//! With [`Beds::laid_from`](super::Beds::laid_from) the beds run on from a
//! shape into the cave cut in it.
//!
//! It stays dry: [`CaveShape::dry`] blocks of rock are left round any water
//! or lava, the sea's, a lake's, an underground one's.

use super::field::{Boulder, Field, Land, Local, part_of};
use super::voxels::{Pieced, Pieces, fill, loose, settle};
use super::{Beds, Handle, RockShape, Sweep, V3, along, dot, sub, unit};
use crate::compose::{TileStack, block_top};
use crate::coords::{TILE_AREA, TilePos, local_index};
use crate::history::Edit;
use crate::level::LevelKind;
use crate::registry::TerrainId;
use crate::tile::NO_FLUID;
use crate::voxel::{ChunkPos, FOLLOW, SIZE, SOLID, VOLUME, VoxelChunk, densities_of, voxel_index};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// What a cave's floor is laid of. Lengths in blocks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Floor {
    /// Sand and broken rock.
    pub terrain: TerrainId,
    /// The share of a gallery's height it fills, so that one walks on a
    /// floor and not in a pipe.
    pub level: f32,
    /// How high broken rock banks against the walls.
    pub bank: f32,
    /// The largest fallen block's half-width; 0 for none.
    pub boulders: f32,
    /// How often one lies there, 0 to 1.
    pub fallen: f32,
    /// How many slabs of its lintel lie before each mouth.
    #[serde(default)]
    pub slabs: u32,
    /// How high the heap under a chimney is, a share of what it would be.
    #[serde(default = "whole")]
    pub heaps: f32,
}

fn whole() -> f32 {
    1.0
}

/// Stone the water left hanging from the roof, and standing under it: for
/// limestone, not for sandstone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Drips {
    pub terrain: TerrainId,
    /// How often, 0 to 1.
    pub share: f32,
    /// The longest, in blocks.
    pub long: f32,
}

/// A cave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaveShape {
    /// Its empty part: the bodies, their pulls, the beds and the wear. Its
    /// hollows are rock left standing in it: pillars. Its scree and covers
    /// are not read.
    pub void: RockShape,
    pub floor: Floor,
    #[serde(default)]
    pub drips: Option<Drips>,
    /// How far its rock breaks away by whole blocks, 0 (a smooth tube) to 1.
    #[serde(default = "whole")]
    pub worn: f32,
    /// How deep the rock round it shows its beds.
    pub shell: f32,
    /// How much rock it leaves between it and any water or lava.
    pub dry: f32,
}

impl CaveShape {
    /// An empty cave in rock of `beds`, worn as galleries about `size`
    /// blocks wide are: add galleries and chambers to it.
    pub fn new(seed: u64, size: f32, beds: Beds, rubble: TerrainId) -> Self {
        let mut void = RockShape::of(seed, Vec::new(), beds, 80.0);
        let k = (size / 12.0).sqrt().clamp(0.5, 2.0);
        void.blend = 4.0 * k;
        void.detail = super::Detail { ledges: 1.9 * k, seams: 0.7, joints: 8.0 * k, broken: 2.0 * k, cracks: 2.6 * k, rough: 1.5 * k, rough_size: 12.0 * k, undercut: 0.0, undercut_height: 1.0 };
        CaveShape { void, floor: Floor { terrain: rubble, level: 0.24, bank: 2.0 * k, boulders: 2.3 * k, fallen: 0.4, slabs: 3, heaps: 1.0 }, drips: None, worn: 1.0, shell: 5.0, dry: 3.0 }
    }

    /// A gallery along `path`, `wide` and `high` blocks, wider here and
    /// narrower there as the seed has it. From a chamber or another gallery,
    /// a branch; from the outside, a way in.
    pub fn gallery(mut self, path: &[V3], wide: f32, high: f32) -> Self {
        let n = self.void.parts.len() as i32;
        let seed = self.void.seed ^ 0x6A11;
        // It wanders between the points it is given.
        let mut points: Vec<(V3, bool)> = Vec::new();
        for (i, w) in path.windows(2).enumerate() {
            points.push((w[0], true));
            let (d, h) = (sub(w[1], w[0]), crate::caves::noise::hash3(seed, n, i as i32, 1));
            if d[0].hypot(d[2]) > wide * 1.4 {
                let aside = unit([-d[2], 0.0, d[0]]);
                let by = wide * (0.22 + 0.2 * part_of(h, 0)) * if h & 1 == 0 { 1.0 } else { -1.0 };
                points.push((along(along(w[0], d, 0.4 + 0.2 * part_of(h, 16)), aside, by), false));
            }
        }
        points.extend(path.last().map(|&p| (p, true)));
        let handles = points
            .iter()
            .enumerate()
            .map(|(i, &(at, given))| {
                let h = crate::caves::noise::hash3(seed, n, i as i32, 0);
                // Narrows and rooms, low places and high ones.
                let (w, t) = (0.72 + 0.62 * part_of(h, 0), 0.82 + 0.5 * part_of(h, 16));
                let (w, t) = if given && i == 0 { (1.0, 1.0) } else { (w, t) };
                // (What is higher is so at its roof: the floor goes on.)
                Handle { at: [at[0], at[1] + high / 2.0 * (t - 1.0), at[2]], half: [wide / 2.0 * w, high / 2.0 * t], turn: 24.0 * (part_of(h, 32) - 0.5) }
            })
            .collect();
        self.void.parts.push(Sweep { handles, side: [1.0, 0.0, 0.31], closed: false, square: 2.5 });
        self
    }

    /// A gallery that comes out of the land where `path` starts: its mouth
    /// is wider and higher, its brow broken higher to one side.
    pub fn way_in(self, path: &[V3], wide: f32, high: f32) -> Self {
        let mut s = self.gallery(path, wide, high);
        let h = crate::caves::noise::hash3(s.void.seed ^ 0x3077, s.void.parts.len() as i32, 0, 0);
        let body = s.void.parts.last_mut().expect("the gallery just made");
        for (h, (w, t)) in body.handles.iter_mut().zip([(1.45, 1.5), (1.2, 1.3)]) {
            h.at[1] += h.half[1] * (t - 1.0);
            h.half = [h.half[0] * w, h.half[1] * t];
        }
        // The part of its brow that came down.
        let (a, b) = (body.handles[0], body.handles[1]);
        let d = unit(sub(b.at, a.at));
        let aside = unit([-d[2], 0.0, d[0]]);
        let side = if h & 1 == 0 { 0.5 } else { -0.5 };
        let up = |h: &Handle, k: f32| { let p = along(h.at, aside, side * h.half[0]); [p[0], p[1] + h.half[1] * k, p[2]] };
        let brow = vec![Handle::new(along(up(&a, 0.75), d, -4.0), [a.half[0] * 0.55, a.half[1] * 0.75]), Handle::new(along(up(&a, 0.6), d, wide * 0.6), [a.half[0] * 0.5, a.half[1] * 0.65]), Handle::new(up(&b, 0.25), [b.half[0] * 0.4, b.half[1] * 0.5])];
        s.void.parts.push(Sweep { handles: brow, side: [1.0, 0.0, 0.31], closed: false, square: 2.8 });
        s
    }

    /// A chamber round `at`, its three half-widths `half`: a hall and the
    /// bays that opened off it, on one floor, with pillars left where it is
    /// wide.
    pub fn chamber(mut self, at: V3, half: V3) -> Self {
        let h = crate::caves::noise::hash3(self.void.seed ^ 0xC4A3, at[0] as i32, at[1] as i32, at[2] as i32);
        let floor = at[1] - half[1];
        self.hall(at, half);
        for (k, side) in [(0, 1.0), (1, -1.0)] {
            let u = |s: u32| part_of(h.rotate_right(k * 23), s);
            let bay = [half[0] * (0.34 + 0.14 * u(0)), half[1] * (0.5 + 0.3 * u(16)), half[2] * (0.42 + 0.2 * u(32))];
            self.hall([at[0] + side * half[0] * (0.25 + 0.35 * u(8)), floor + bay[1], at[2] - side * half[2] * (0.65 + 0.2 * u(24))], bay);
        }
        // A part of its roof fallen higher.
        let up = [half[0] * 0.4, half[1] * 0.55, half[2] * 0.45];
        self.hall([at[0] - half[0] * 0.3, at[1] + half[1] * 0.75, at[2] + half[2] * 0.15], up);
        if half[0].min(half[2]) > 15.0 {
            for (k, x, z) in [(0, -0.5, -0.42), (1, 0.52, 0.45)] {
                let u = |s: u32| part_of(h.rotate_right(9 + k * 17), s);
                let r = half[0].min(half[2]) * (0.13 + 0.07 * u(0));
                let (px, pz) = (at[0] + half[0] * (x + 0.14 * (u(16) - 0.5)), at[2] + half[2] * (z + 0.14 * (u(32) - 0.5)));
                let ring = |t: f32, k: f32| Handle::new([px + r * 0.5 * (t * 5.0).sin(), floor - 2.0 + t * (half[1] * 2.0 + 4.0), pz], [r * k, r * k * 0.8]);
                self.void.hollows.push(Sweep { handles: vec![ring(0.0, 1.5), ring(0.3, 0.95), ring(0.55, 0.85), ring(0.8, 1.35), ring(1.0, 2.2)], side: [1.0, 0.0, 0.0], closed: false, square: 3.4 });
            }
        }
        self
    }

    fn hall(&mut self, at: V3, half: V3) {
        let handles = [-0.97f32, -0.8, -0.45, 0.0, 0.45, 0.8, 0.97]
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                let r = (1.0 - t * t).sqrt();
                let h = crate::caves::noise::hash3(self.void.seed ^ 0xC4A2, at[0] as i32, i as i32, at[2] as i32);
                let k = 0.86 + 0.3 * part_of(h, 0);
                // Its floor is level: what is less high is so at the roof.
                let high = half[1] * r.max(0.3) * (0.88 + 0.24 * part_of(h, 32));
                Handle::new([at[0] + t * half[0], at[1] - half[1] + high, at[2] + (part_of(h, 16) - 0.5) * half[2] * 0.35], [half[2] * r * k, high])
            })
            .collect();
        self.void.parts.push(Sweep { handles, side: [0.0, 0.0, 1.0], closed: false, square: 2.6 });
    }

    /// A chimney from `foot`, in the cave, up to `top`: over the land there,
    /// it lets the day in.
    pub fn chimney(mut self, foot: V3, top: V3, radius: f32) -> Self {
        let handles = (0..6)
            .map(|k| {
                let t = k as f32 / 5.0;
                let h = crate::caves::noise::hash3(self.void.seed ^ 0xC41, k, foot[0] as i32, foot[2] as i32);
                let sway = radius * 0.7 * (t * std::f32::consts::PI).sin();
                // Wide where it leaves the roof, and at the land.
                let r = radius * (0.85 + 0.3 * part_of(h, 0) + 0.45 * (2.0 * t - 1.0).powi(4));
                let at = |i: usize, s: u32| foot[i] + (top[i] - foot[i]) * t + sway * 2.0 * (part_of(h, s) - 0.5);
                Handle::new([at(0, 16), foot[1] + (top[1] - foot[1]) * t, at(2, 32)], [r, r * (0.75 + 0.3 * part_of(h, 40))])
            })
            .collect();
        self.void.parts.push(Sweep { handles, side: [1.0, 0.0, 0.0], closed: false, square: 2.4 });
        self
    }
}

/// How much more a large chamber breaks than a gallery, at most.
const LARGE: f32 = 1.7;
/// How far its surface moves to follow the blocks between joints: a share of
/// the room there is, and at most so many blocks.
const TORN: f32 = 0.4;
const TORN_MOST: f32 = 5.0;

/// What is at a point near a cave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stuff {
    Wall,
    Rubble,
    Block(i32),
    Drip,
}

/// A heap of what fell down a chimney.
#[derive(Debug, Clone, Copy)]
struct Heap {
    at: V3,
    high: f32,
    reach: f32,
    /// The way it spread, its sine and cosine.
    way: (f32, f32),
}

/// Stone hanging from a roof (or standing on a floor, `long` below 0).
#[derive(Debug, Clone, Copy)]
struct Cone {
    at: V3,
    long: f32,
    r: f32,
}

impl Cone {
    /// About how far `p` is from it.
    fn d(&self, p: V3) -> f32 {
        let q = sub(p, self.at);
        let t = -q[1] / self.long;
        if !(-0.5..1.0).contains(&t) {
            return 1.0e6;
        }
        q[0].hypot(q[2]) - self.r * (1.0 - t.max(0.0)).powf(0.8)
    }
}

/// A cave ready to be sampled.
struct Hole<'a> {
    cave: &'a CaveShape,
    field: Field<'a>,
    /// How far out of its bodies it may go.
    torn: f32,
    heaps: Vec<Heap>,
    boulders: Vec<Boulder>,
    /// Before its mouths, rock it adds.
    slabs: Vec<Boulder>,
    cones: Vec<Cone>,
}

impl<'a> Hole<'a> {
    fn new(cave: &'a CaveShape, at: [i32; 3]) -> Self {
        // No land bounds it: it goes as deep as it is drawn.
        let mut field = Field::new(&cave.void, at, Land { x0: 0, z0: 0, w: 1, h: 1, top: vec![-1.0e5] });
        // Joints near the blocks' own directions: faces that go on, where
        // others would be a flight of narrow steps.
        field.lay_joints(0.22 * (part_of(crate::caves::noise::hash3(cave.void.seed ^ 0x101, 0, 0, 0), 0) - 0.5));
        field.around = 9.0;
        let room = cave.void.parts.iter().flat_map(|p| &p.handles).map(|h| h.half[0].min(h.half[1])).fold(1.0, f32::max);
        let torn = (field.inward * LARGE).min(room * 0.5) + (room * TORN).min(TORN_MOST) + field.outward + 1.0;
        field.beyond = torn + cave.shell.max(1.0) * 1.4 + 3.0;
        for k in 0..3 {
            field.lo[k] -= field.beyond;
            field.hi[k] += field.beyond;
        }
        let heaps = cave
            .void
            .parts
            .iter()
            .filter_map(|p| {
                let (a, b) = (p.handles.first()?, p.handles.last()?);
                let foot = if a.at[1] < b.at[1] { a } else { b };
                let r = foot.half[0].min(foot.half[1]);
                let h = crate::caves::noise::hash3(cave.void.seed ^ 0x4EA8, foot.at[0] as i32, foot.at[2] as i32, 0);
                let way = (part_of(h, 0) * std::f32::consts::TAU).sin_cos();
                // It ran down to one side of what fell.
                let at = along(foot.at, [way.1, 0.0, way.0], r * 0.8);
                (unit(sub(b.at, a.at))[1].abs() > 0.8).then_some(Heap { at, high: r.min(12.0) * 0.62 * cave.floor.heaps, reach: r * 2.6, way })
            })
            .collect();
        let mut hole = Hole { cave, field, torn, heaps, boulders: Vec::new(), slabs: Vec::new(), cones: Vec::new() };
        hole.boulders = hole.fallen();
        hole.cones = hole.dripped();
        hole
    }

    /// The blocks fallen from the roof: to the sides of the galleries, where
    /// they leave a way through.
    fn fallen(&self) -> Vec<Boulder> {
        let f = &self.cave.floor;
        let mut out = Vec::new();
        if f.boulders <= 0.0 {
            return out;
        }
        let all = self.field.whole();
        let seed = self.cave.void.seed ^ 0xFA11;
        for (n, at, across, wide, level) in self.field.rings() {
            for side in 0..2 {
                let h = crate::caves::noise::hash3(seed, n as i32, side, 0);
                if !level || part_of(h, 0) > f.fallen {
                    continue;
                }
                let r = part_of(h, 16);
                let r = (f.boulders * (0.3 + 0.8 * r * r * r)).max(0.8);
                let off = wide * (0.35 + 0.5 * part_of(h, 32));
                if off - r * 1.3 < 1.8 {
                    continue;
                }
                let p = along(at, across, if side == 0 { off } else { -off });
                let near = self.field.body(&all, p);
                if near.d > -0.5 {
                    continue;
                }
                let g = crate::caves::noise::hash3(seed, n as i32, side, 1);
                let half = [r * (0.8 + 0.5 * part_of(g, 0)), r * (0.55 + 0.35 * part_of(g, 16)), r * (0.7 + 0.4 * part_of(g, 32))];
                let y = self.floor(p, near.d, near.low, near.high) + half[1] * 0.4;
                out.push(Boulder { at: [p[0], y, p[2]], half, turn: (part_of(g, 48) * std::f32::consts::TAU).sin_cos(), tilt: (1.1 * (part_of(g, 40) - 0.5)).sin_cos(), bed: self.hard([p[0], near.high, p[2]]) });
            }
        }
        // And on the heaps, where the largest came down.
        for (n, heap) in self.heaps.iter().enumerate() {
            for k in 0..(34.0 * f.fallen).ceil() as i32 {
                let h = crate::caves::noise::hash3(seed ^ 0x4EA9, n as i32, k, 0);
                let (sin, cos) = (part_of(h, 0) * std::f32::consts::TAU).sin_cos();
                let off = heap.reach * (0.25 + 0.75 * part_of(h, 16));
                let p = along(heap.at, [cos, 0.0, sin], off);
                let near = self.field.body(&all, p);
                let r = part_of(h, 32);
                let r = (f.boulders * (0.35 + 1.25 * r * r * r)).max(0.8);
                let g = crate::caves::noise::hash3(seed ^ 0x4EA9, n as i32, k, 1);
                if near.d < -r {
                    let y = self.floor(p, near.d, near.low, near.high) + r * 0.2;
                    out.push(Boulder { at: [p[0], y, p[2]], half: [r * (0.9 + 0.7 * part_of(g, 0)), r * (0.35 + 0.4 * part_of(g, 16)), r * (0.7 + 0.4 * part_of(g, 32))], turn: (part_of(h, 48) * std::f32::consts::TAU).sin_cos(), tilt: (1.4 * (part_of(g, 48) - 0.5)).sin_cos(), bed: self.hard([p[0], near.high, p[2]]) });
                }
            }
        }
        out
    }

    /// The stone the water hung from its roofs, off the way through.
    fn dripped(&self) -> Vec<Cone> {
        let mut out = Vec::new();
        let Some(drips) = self.cave.drips else { return out };
        let all = self.field.whole();
        for (n, at, across, wide, level) in self.field.rings() {
            for k in 0..(wide / 2.0) as i32 {
                let h = crate::caves::noise::hash3(self.cave.void.seed ^ 0xD419, n as i32, k, 0);
                if !level || part_of(h, 0) > drips.share {
                    continue;
                }
                let p = along(at, across, wide * 1.8 * (part_of(h, 16) - 0.5));
                let near = self.field.body(&all, p);
                if near.d > -1.0 {
                    continue;
                }
                let open = |y: f32| self.at(&all, &[], &[], [p[0], y, p[2]], 1.0e6).0 < 0.0;
                let floor = self.floor(p, near.d, near.low, near.high);
                let Some(roof) = (0..60).map(|k| floor + 1.0 + k as f32).find(|&y| !open(y)) else { continue };
                let high = roof - floor;
                let r = part_of(h, 32);
                let long = (drips.long * (0.2 + 0.8 * r * r)).min(high * 0.45);
                if high < 5.0 || long < 1.5 {
                    continue;
                }
                let thick = 0.5 + long * 0.075;
                out.push(Cone { at: [p[0], roof, p[2]], long, r: thick });
                if part_of(h, 48) < 0.45 && (sub(p, at)[0].hypot(sub(p, at)[2])) > 2.5 {
                    out.push(Cone { at: [p[0], floor, p[2]], long: -long * 0.6, r: thick * 1.2 });
                }
            }
        }
        out
    }

    /// The slabs of its lintel, down before each of its mouths: where a path
    /// ends in the open, off the way in.
    fn lintels(&self, at: [i32; 3], columns: &Columns) -> Vec<Boulder> {
        let mut out = Vec::new();
        let top = |p: V3| columns.over(at, p);
        for (n, body) in self.cave.void.parts.iter().enumerate() {
            for back in [false, true] {
                let mut path: Vec<Handle> = body.handles.clone();
                if back {
                    path.reverse();
                }
                let (a, b) = (path[0], path[1]);
                let d = unit(sub(b.at, a.at));
                if d[1].abs() > 0.6 || n > 0 && self.cave.void.parts[n - 1].handles.len() > body.handles.len() && body.handles.len() == 3 || top(a.at).is_none_or(|t| t > a.at[1]) {
                    continue;
                }
                // Where the land closes over it.
                let Some(lip) = (0..60).map(|k| along(a.at, d, k as f32)).find(|&p| top(p).is_some_and(|t| t > p[1] + a.half[1])) else { continue };
                let aside = unit([-d[2], 0.0, d[0]]);
                for k in 0..self.cave.floor.slabs {
                    let h = crate::caves::noise::hash3(self.cave.void.seed ^ 0x51AB, n as i32, k as i32, back as i32);
                    let u = |s: u32| part_of(h, s);
                    let r = a.half[0].min(12.0) * (0.42 - 0.09 * k as f32).max(0.12) * (0.8 + 0.4 * u(0));
                    let off = a.half[0] * (0.62 + 0.4 * u(8)) * if k % 2 == 0 { 1.0 } else { -1.0 };
                    let p = along(along(lip, d, -1.0 - 6.0 * u(16)), aside, off);
                    let Some(land) = top(p).filter(|&t| t < p[1] + a.half[1] * 0.5) else { continue };
                    out.push(Boulder { at: [p[0], land + r * 0.3, p[2]], half: [r * 1.25, r * 0.5, r * 0.85], turn: (u(24) * std::f32::consts::TAU).sin_cos(), tilt: ((0.25 + 0.35 * u(32)) * if u(40) < 0.5 { 1.0 } else { -1.0 }).sin_cos(), bed: self.hard([p[0], p[1] + a.half[1], p[2]]) });
                }
            }
        }
        out
    }

    /// The first bed over `p` hard enough to fall in blocks.
    fn hard(&self, p: V3) -> i32 {
        let beds = &self.cave.void.beds.beds;
        let k = self.field.bed(p);
        (k..k + beds.len() as i32).find(|k| beds[k.rem_euclid(beds.len() as i32) as usize].hard > 0.7).unwrap_or(k)
    }

    /// The height of the floor at `p`, `d` from the walls, between the lowest
    /// and the highest of the bodies there.
    fn floor(&self, p: V3, d: f32, low: f32, high: f32) -> f32 {
        let f = &self.cave.floor;
        let seed = self.cave.void.seed;
        let noise = |s: u64, z: f32| crate::caves::noise::gradient2(seed ^ s, p[0] / z, p[2] / z);
        let mut y = low + f.level * (high - low).min(30.0) + 0.9 * noise(0xF1, 13.0) + 0.5 * noise(0xF2, 4.3);
        // Broken rock banked against the walls, in heaps.
        let wall = (1.0 + d / (f.bank * 2.5).max(1.0)).clamp(0.0, 1.0);
        let bank = f.bank * wall * wall * (0.55 + 1.1 * noise(0xF3, 9.0)).clamp(0.0, 1.0);
        y += bank;
        let mut loose = bank;
        for h in &self.heaps {
            let q = sub(p, h.at);
            // Longer the way it ran, its edge in tongues.
            let (x, z) = (q[0] * h.way.1 + q[2] * h.way.0, q[2] * h.way.1 - q[0] * h.way.0);
            let far = (x * if x > 0.0 { 0.7 } else { 1.25 }).hypot(z) / (h.reach * (1.0 + 0.9 * noise(0xF4, 7.0)).max(0.4));
            let t = 1.0 - far;
            if t > 0.0 && q[1].abs() < h.reach * 3.0 {
                let heap = h.high * t * (0.35 + 0.65 * t) * (0.9 + 1.1 * noise(0xF8, 5.0)).max(0.2);
                y += heap;
                loose += heap;
            }
        }
        // Heaps are of blocks tumbled over each other, not of terraces.
        y + loose.min(2.0) * (1.2 * noise(0xF6, 2.9) + 0.7 * noise(0xF7, 1.7))
    }

    /// How far `p` is from the cave's empty part (below 0: in it), how far
    /// from its bare bodies, and what is there where it is not empty. `top`:
    /// the land's surface there.
    fn at(&self, l: &Local, boulders: &[Boulder], cones: &[Cone], p: V3, top: f32) -> (f32, f32, Stuff) {
        let body = self.field.body(l, p);
        if body.d > self.field.beyond {
            return (body.d, body.d, Stuff::Wall);
        }
        let mut d = body.d;
        let torn = (body.room * TORN).min(TORN_MOST) * self.cave.worn;
        // (Farther than this from its bodies' surface, rock or air whatever
        // the wear.)
        if (-body.room * 0.45..body.room * 0.5 + torn + 2.3).contains(&d) {
            // A roof breaks along the beds, as a wall does.
            let steep = (1.0 - body.up * body.up).max(0.0).sqrt();
            let steep = if body.up > 0.0 { steep.max(0.85) } else { steep };
            let worn = self.field.wear(p, steep, 1.0e6) * (body.room / 7.0).sqrt().clamp(1.0, LARGE);
            let most = body.room * 0.5;
            let worn = if worn > 0.0 { most * (1.0 - (-worn / most).exp()) } else { worn.max(-most) };
            // Rock breaks away by whole blocks, between a joint and the next, a
            // bed and the next: each is there or gone as its middle is.
            let (middle, chance) = self.field.block(p);
            let whole = self.field.body(l, middle).d - body.d + (0.5 - part_of(chance, 0)) * torn * 0.9;
            d = body.d - worn + whole.clamp(-torn, torn) * if body.up > 0.0 { 1.0 } else { 1.0 + 0.85 * body.up };
            // Smaller pieces fallen here and there, in clusters: what keeps the
            // wide faces from being plain.
            if d.abs() < 4.0 {
                let few = crate::caves::noise::gradient(self.cave.void.seed ^ 0xC41B, p[0] / 9.0, p[1] / 6.0, p[2] / 9.0);
                let row = (p[1] / 1.9).floor();
                let q = [p[0] + 1.7 * (row * 2.4).sin(), p[2] + 1.7 * (row * 1.3).cos()];
                let h = crate::caves::noise::hash3(self.cave.void.seed ^ 0xC41C, (q[0] / 3.4).floor() as i32, row as i32, (q[1] / 2.6).floor() as i32);
                if body.up > -0.5 && part_of(h, 0) < 1.9 * few - 0.1 {
                    d -= (0.8 + 1.4 * part_of(h, 24)) * self.cave.worn;
                }
            }
        }
        // Never so far in that the way through is shut.
        d = d.min(body.d + body.room * 0.45);
        // The pillars, broken as the walls are.
        let (out, thick) = self.field.out_of(l, p);
        if out < 4.0 {
            let worn = (0.6 * self.field.wear(p, 1.0, 1.0e6)).clamp(-1.0, thick * 0.35);
            d = d.max(-(out + worn));
        }
        let mut at = (d, body.d, Stuff::Wall);
        let mut floor = self.floor(p, d.min(0.0), body.low, body.high);
        // Before its mouth the land is left as it is, but for a way down
        // where the cave starts well under it.
        let deep = top - floor;
        if top < body.high + 1.0 && deep > 0.0 {
            floor = top - ((deep - 2.0) * 2.0).clamp(0.0, deep);
        }
        let under = (floor - p[1]) * 0.85;
        if under > at.0 {
            let loose = under < 2.2 + 1.6 * crate::caves::noise::gradient2(self.cave.void.seed ^ 0xF5, p[0] / 8.0, p[2] / 8.0);
            (at.0, at.2) = (under, if loose { Stuff::Rubble } else { Stuff::Wall });
        }
        for c in cones {
            let inside = -c.d(p);
            if inside > at.0 {
                (at.0, at.2) = (inside, Stuff::Drip);
            }
        }
        for b in boulders {
            let inside = -b.d(p);
            if inside > at.0 {
                (at.0, at.2) = (inside, Stuff::Block(b.bed));
            }
        }
        at
    }
}

/// The columns a cave reaches: the land's surface, and where there is water
/// or lava.
struct Columns {
    x0: i32,
    z0: i32,
    w: i32,
    h: i32,
    /// The height of the surface; `None` off the map.
    top: Vec<Option<f32>>,
    /// The land's terrain, painted or generated.
    land: Vec<TerrainId>,
    /// The land's matter before the cave, by the top of each run, upwards,
    /// with how many blocks its terrain goes down from there before rock.
    matter: Vec<Vec<(i32, TerrainId, u32)>>,
    wet: Vec<Vec<(i32, i32)>>,
}

impl Columns {
    fn read(edit: &Edit, x: (i32, i32), z: (i32, i32)) -> Self {
        let dim = edit.dim();
        let (w, h) = (x.1 - x.0, z.1 - z.0);
        let (a, b) = (TilePos::containing(x.0, z.0), TilePos::containing(x.1 - 1, z.1 - 1));
        let tiles: Vec<TilePos> = (a.x..=b.x).flat_map(|tx| (a.z..=b.z).map(move |tz| TilePos::new(tx, tz))).collect();
        type Tops = Vec<(Option<f32>, Vec<(i32, i32)>, Vec<(i32, TerrainId, u32)>, TerrainId)>;
        let (mat, steep) = (edit.materializer(), edit.cover_steep());
        let read: HashMap<TilePos, Tops> = tiles
            .par_iter()
            .filter_map(|&t| {
                let stack = TileStack::new(dim, t, false)?;
                let (ox, oz) = t.origin();
                let (mut spans, mut fluids) = (Vec::new(), Vec::new());
                let cells = (0..TILE_AREA).map(|c| {
                    let (cx, cz) = (ox + (c % 128) as i32, oz + (c / 128) as i32);
                    if cx < x.0 || cx >= x.1 || cz < z.0 || cz >= z.1 {
                        return (None, Vec::new(), Vec::new(), TerrainId::ROCK);
                    }
                    stack.spans(c, &mut spans);
                    stack.fluids(c, &spans, &mut fluids);
                    let matter = spans.iter().map(|s| (s.y1, s.terrain, mat.recipe_depth(s.terrain, cx, cz).max(if steep { stack.steep_cover(c, s) } else { 0 }))).collect();
                    (stack.surface(c, &mut spans).map(|s| s.0), fluids.clone(), matter, TerrainId(stack.ground().terrain.get(c)))
                });
                Some((t, cells.collect()))
            })
            .collect();
        let (mut top, mut wet, mut matter, mut land) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for i in 0..w * h {
            let (cx, cz) = (x.0 + i % w, z.0 + i / w);
            let c = read.get(&TilePos::containing(cx, cz)).map(|t| &t[local_index(cx, cz)]);
            top.push(c.and_then(|c| c.0));
            land.push(c.map_or(TerrainId::ROCK, |c| c.3));
            matter.push(c.map(|c| c.2.clone()).unwrap_or_default());
            wet.push(c.map(|c| c.1.clone()).unwrap_or_default());
        }
        Columns { x0: x.0, z0: z.0, w, h, top, land, matter, wet }
    }

    /// The height of the surface at `p`, from the block `at`; `None` where it
    /// was not read, or off the map.
    fn over(&self, at: [i32; 3], p: V3) -> Option<f32> {
        let (x, z) = (at[0] + p[0].floor() as i32, at[2] + p[2].floor() as i32);
        let inside = (self.x0..self.x0 + self.w).contains(&x) && (self.z0..self.z0 + self.h).contains(&z);
        self.top.get(if inside { self.at(x, z) } else { return None })?.map(|t| t - at[1] as f32)
    }

    /// The terrain block `(x, y, z)` showed before the cave: that of its
    /// run in the layers it has, rock under them.
    fn terrain(&self, x: i32, y: i32, z: i32) -> TerrainId {
        self.matter[self.at(x, z)].iter().find(|m| y < m.0).filter(|m| ((m.0 - 1 - y) as u32) < m.2).map_or(TerrainId::ROCK, |m| m.1)
    }

    fn at(&self, x: i32, z: i32) -> usize {
        ((z - self.z0) * self.w + x - self.x0) as usize
    }

    /// How far block `(x, y, z)` is from any fluid, looked for `reach`
    /// blocks away; more than that where there is none.
    fn dry(&self, x: i32, y: i32, z: i32, reach: i32) -> f32 {
        let mut least = f32::INFINITY;
        for k in -reach..=reach {
            for i in -reach..=reach {
                for &(a, b) in &self.wet[self.at(x + i, z + k)] {
                    let up = (a - y).max(y - (b - 1)).max(0);
                    least = least.min(((i * i + k * k + up * up) as f32).sqrt());
                }
            }
        }
        least
    }
}

/// A chunk with the cave cut into it.
struct Bored {
    chunk: VoxelChunk,
    /// The blocks taken away.
    gone: Vec<u16>,
    /// The blocks left for the sake of water or lava.
    dammed: usize,
    pieces: Pieces,
}

impl Pieced for Bored {
    fn pieces(&self) -> &Pieces {
        &self.pieces
    }

    fn is_solid(&self, i: usize) -> bool {
        self.chunk.densities()[i] >= SOLID
    }
}

/// What a cave took to cut.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cut {
    pub chunks: usize,
    /// Blocks taken away.
    pub blocks: usize,
    /// Of these, those that would have hung in the air.
    pub crumbs: usize,
    /// Blocks kept as a wall against water or lava.
    pub dammed: usize,
}

fn bore(hole: &Hole, at: [i32; 3], pos: ChunkPos, was: VoxelChunk, columns: &Columns, floor: i32) -> Option<Bored> {
    let (x0, y0, z0) = pos.origin();
    let o = [x0 - at[0], y0 - at[1], z0 - at[2]];
    let mid = o.map(|v| v as f32 + 8.0);
    let local = hole.field.local(mid)?;
    if hole.field.body(&local, mid).d > hole.field.beyond + 14.0 {
        return None;
    }
    let boulders: Vec<Boulder> = hole.boulders.iter().filter(|b| dot(sub(b.at, mid), sub(b.at, mid)).sqrt() < 15.0 + b.half[0].max(b.half[2]) * 1.5).copied().collect();
    let cones: Vec<Cone> = hole.cones.iter().filter(|c| (c.at[0] - mid[0]).abs().max((c.at[2] - mid[2]).abs()) < 9.0 + c.r && (c.at[1] - mid[1]).abs() < 10.0 + c.long.abs() * 1.5).copied().collect();
    let slabs: Vec<Boulder> = hole.slabs.iter().filter(|b| dot(sub(b.at, mid), sub(b.at, mid)).sqrt() < 15.0 + b.half[0].max(b.half[2]) * 1.5).copied().collect();
    let cave = hole.cave;
    let beds = &cave.void.beds.beds;
    let of_bed = |k: i32| if beds.is_empty() { TerrainId::ROCK } else { beds[k.rem_euclid(beds.len() as i32) as usize].terrain };
    let reach = cave.dry.ceil().clamp(0.0, 8.0) as i32;
    let wet = (-reach..16 + reach).any(|k| (-reach..16 + reach).any(|i| columns.wet[columns.at(x0 + i, z0 + k)].iter().any(|r| r.0 < y0 + 16 + reach && r.1 > y0 - reach)));
    let mut out = Bored { chunk: was, gone: Vec::new(), dammed: 0, pieces: Pieces::default() };
    let mut holds = [true; VOLUME];
    let mut lined = false;
    for ly in 0..SIZE {
        for lz in 0..SIZE {
            for lx in 0..SIZE {
                let had = out.chunk.get(lx, ly, lz);
                let p = [o[0] + lx, o[1] + ly, o[2] + lz].map(|v| v as f32 + 0.5);
                let (mut d, bare, stuff) = hole.at(&local, &boulders, &cones, p, columns.top[columns.at(x0 + lx, z0 + lz)].map_or(1.0e6, |t| t - at[1] as f32));
                let i = voxel_index(lx, ly, lz);
                holds[i] = bare > hole.field.beyond - 1.5;
                let (x, y, z) = (x0 + lx, y0 + ly, z0 + lz);
                if wet && d < 0.5 {
                    let dam = cave.dry + 0.5 - columns.dry(x, y, z, reach);
                    if dam > d {
                        out.dammed += (d < 0.0 && dam >= 0.0 && had >= SOLID) as usize;
                        d = dam;
                    }
                }
                if y < floor {
                    d = d.max(1.0);
                }
                // A slab from its lintel lies on the land, in its way or not.
                if let Some(b) = slabs.iter().find(|b| b.d(p) < 0.0) {
                    if had < SOLID && !columns.wet[columns.at(x, z)].iter().any(|r| r.0 <= y && y < r.1) {
                        out.chunk.set(lx, ly, lz, 255);
                        out.chunk.set_terrain(lx, ly, lz, Some(of_bed(b.bed)));
                        lined = true;
                    }
                    continue;
                }
                let now = had.min(fill(-d));
                if now != had {
                    out.chunk.set(lx, ly, lz, now);
                    lined = true;
                }
                if had < SOLID {
                    // Empty already: it stays so, whatever is placed later.
                    if d < 0.0 && out.chunk.mark(lx, ly, lz) == FOLLOW && columns.top[columns.at(x, z)].is_some() {
                        out.chunk.set_terrain(lx, ly, lz, Some(of_bed(hole.field.bed(p))));
                    }
                    continue;
                }
                if now < SOLID {
                    out.chunk.set_terrain(lx, ly, lz, Some(of_bed(hole.field.bed(p))));
                    out.gone.push(i as u16);
                } else if (bare < hole.torn || d < cave.shell * (1.0 + 0.4 * crate::caves::noise::gradient(cave.void.seed ^ 0x5E11, p[0] / 9.0, p[1] / 9.0, p[2] / 9.0))) && (stuff != Stuff::Wall || out.chunk.terrain(lx, ly, lz).is_none_or(|t| t == TerrainId::ROCK || t == columns.land[columns.at(x, z)])) && columns.top[columns.at(x, z)].is_some_and(|t| y as f32 + 0.5 < t - 1.5) {
                    let t = match stuff {
                        Stuff::Rubble => cave.floor.terrain,
                        Stuff::Block(k) => of_bed(k),
                        Stuff::Drip => cave.drips.map_or(TerrainId::ROCK, |d| d.terrain),
                        Stuff::Wall => cave.void.streaks.filter(|_| d < 2.0 && hole.field.streaked(p)).unwrap_or_else(|| of_bed(hole.field.bed(p))),
                    };
                    out.chunk.set_terrain(lx, ly, lz, Some(t));
                    lined = true;
                }
            }
        }
    }
    if !lined {
        out.gone.clear();
    }
    let solid = *out.chunk.densities();
    out.pieces = Pieces::find(|i| solid[i] >= SOLID, &holds);
    Some(out)
}

/// Cuts `cave` into the map, its frame's origin at the block `at`: into the
/// land, and into what was sculpted or placed there before. One step of
/// undo, as any stroke of 3D Sculpt.
pub fn cut(edit: &mut Edit, cave: &CaveShape, at: [i32; 3]) -> Cut {
    if cave.void.parts.iter().all(|p| p.handles.len() < 2) {
        return Cut::default();
    }
    let mut hole = Hole::new(cave, at);
    let (min_y, max_y) = (edit.dim().min_y, edit.dim().max_y);
    let mut positions = super::voxels::reached(&hole.field, at, min_y, max_y);
    positions.retain(|p| edit.dim().ground().contains(p.tile()));
    let near: Vec<bool> = positions
        .par_iter()
        .map(|p| {
            let (x, y, z) = p.origin();
            let mid = [x - at[0], y - at[1], z - at[2]].map(|v| v as f32 + 8.0);
            hole.field.local(mid).is_some_and(|l| hole.field.body(&l, mid).d <= hole.field.beyond + 14.0)
        })
        .collect();
    let mut keep = near.iter();
    positions.retain(|_| *keep.next().expect("one for each"));
    let (Some(a), Some(b)) = (positions.iter().map(|p| p.x).min().zip(positions.iter().map(|p| p.z).min()), positions.iter().map(|p| p.x).max().zip(positions.iter().map(|p| p.z).max())) else { return Cut::default() };
    let columns = Columns::read(edit, (a.0 * 16 - 8, b.0 * 16 + 24), (a.1 * 16 - 8, b.1 * 16 + 24));
    hole.slabs = hole.lintels(at, &columns);
    // The bottom of the world stays shut.
    let mut bored: BTreeMap<ChunkPos, Bored> = densities_of(edit.dim(), &positions).into_par_iter().filter_map(|(p, was)| bore(&hole, at, p, was, &columns, min_y + 6).map(|b| (p, b))).collect();
    let mut all = Cut::default();
    for (p, gone) in loose(&bored) {
        let b = bored.get_mut(&p).expect("a chunk of the cave");
        all.crumbs += gone.len();
        for i in gone {
            let (x, z, y) = ((i & 15) as i32, (i >> 4 & 15) as i32, (i >> 8) as i32);
            b.chunk.set(x, y, z, 0);
            b.chunk.set_terrain(x, y, z, Some(TerrainId::ROCK));
            b.gone.push(i as u16);
        }
    }
    // The matter round what the cave lined keeps its own terrain: the land's
    // over a roof, as deep as its layers go (written further down, a floor
    // dug there would be grass), plain rock under them and under a floor.
    let row = |c: &VoxelChunk, y: i32| -> [bool; 256] { std::array::from_fn(|i| c.solid(i as i32 & 15, y, i as i32 >> 4) && c.terrain(i as i32 & 15, y, i as i32 >> 4).is_some()) };
    let rows: HashMap<ChunkPos, ([bool; 256], [bool; 256])> = bored.par_iter().map(|(p, b)| (*p, (row(&b.chunk, 0), row(&b.chunk, 15)))).collect();
    bored.par_iter_mut().for_each(|(p, b)| {
        let (x0, y0, z0) = p.origin();
        let next = |up: i32| rows.get(&ChunkPos::new(p.x, p.y + up, p.z));
        let (over, below) = (next(1), next(-1));
        settle(&mut b.chunk, |x, z| over.is_some_and(|r| r.0[(z * 16 + x) as usize]), |x, z| below.is_some_and(|r| r.1[(z * 16 + x) as usize]), |x, y, z, over| if over { TerrainId::ROCK } else { columns.terrain(x0 + x, y0 + y, z0 + z) });
    });
    // Land opened to the day under the level of a sea it stands over: that
    // level, which its columns hold though dry, would fill the cave.
    let mut opened: BTreeSet<(TilePos, usize)> = BTreeSet::new();
    let mut chunks = Vec::new();
    for (p, b) in bored {
        let (x0, y0, z0) = p.origin();
        for &i in &b.gone {
            let (x, z, y) = (x0 + (i & 15) as i32, z0 + (i >> 4 & 15) as i32, y0 + (i >> 8) as i32);
            let c = columns.at(x, z);
            if columns.wet[c].is_empty() && columns.top[c].is_some_and(|t| y == block_top(t) - 1) {
                opened.insert((TilePos::containing(x, z), local_index(x, z)));
            }
        }
        all.blocks += b.gone.len();
        all.dammed += b.dammed;
        chunks.push((p, b.chunk));
    }
    // (A chunk the cave left as it was holds nothing of its own.)
    let bare: HashMap<ChunkPos, VoxelChunk> = densities_of(edit.dim(), &chunks.iter().map(|c| c.0).collect::<Vec<_>>()).into_iter().collect();
    chunks.retain(|(p, c)| *c != bare[p]);
    drop(bare);
    all.chunks = chunks.len();
    edit.set_voxels(chunks.into_iter().map(|(p, c)| (p, Arc::new(c))).collect());
    // (The land's own level alone holds it: nothing to do from another.)
    if edit.kind() != LevelKind::Ground {
        opened.clear();
    }
    opened.retain(|&(t, c)| edit.view(t).is_some_and(|t| t.fluid.get(c) != NO_FLUID));
    for (t, c) in opened {
        if let Some(tile) = edit.tile_mut(t) {
            tile.fluid.set(c, NO_FLUID);
        }
    }
    all
}
