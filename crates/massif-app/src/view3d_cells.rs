//! What the 3D view draws of the blocks with a model of their own, cell by
//! cell: a chunk's are laid in squares of [`CELL`] blocks a side, so that the
//! models stop at the same distance all around the eyes, as many as the
//! graphics card draws in time, and that what is behind the eyes, or turned
//! away from them, is not read at all. A chunk whole was too coarse for a
//! dense forest: half a million faces of leaves, drawn or not.

use std::collections::HashMap;

use massif_core::{TILE_SIZE, TilePos};

use crate::view3d::{EAST, Face, SOUTH};
use crate::view3d_models::{CLASSES, Model};

/// Blocks a side of a cell.
pub const CELL: i32 = 32;
/// ModelCells along a chunk's side, and in it.
const SIDE: i32 = TILE_SIZE / CELL;
pub const CELLS: usize = (SIDE * SIDE) as usize;

/// The most faces of models all around the eyes, at any time, about a third
/// of them in sight: past it, the farthest cells stay cubes.
pub const MOST_FACES: u32 = 3_000_000;
/// How many blocks farther than the others a cell keeps its models, once it
/// has them: at the edge, a step back and forth changes nothing.
const HOLD: f64 = 12.0;
/// Tests: no models at all, to compare the cubes with them.
#[cfg(test)]
pub static ONLY_CUBES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How many of a chunk's faces lie in each cell, and the heights they are
/// between.
#[derive(Debug, Clone)]
pub struct ModelCells {
    /// The cubes, by the way they face, then by cell.
    pub cubes: [[u32; CELLS]; 6],
    /// The models, by cell, then by class (see [`CLASSES`]).
    pub models: [[u32; CLASSES.len()]; CELLS],
    /// The plants with a model, by cell.
    pub plants: [u32; CELLS],
    pub y: [(i16, i16); CELLS],
}

fn cell(x: u8, z: u8) -> usize {
    let at = |v: u8| (v as i32 / CELL).min(SIDE - 1);
    (at(z) * SIDE + at(x)) as usize
}

/// The cell of the block a cube's face is of: an east or a south face lies
/// on the block after it.
fn cube_cell(f: &Face) -> usize {
    cell(f.x - (f.dir == EAST) as u8, f.z - (f.dir == SOUTH) as u8)
}

impl ModelCells {
    pub fn of(cubes: &[Face], models: &[Face], plants: &[Face]) -> Self {
        let mut c = Self { cubes: [[0; CELLS]; 6], models: [[0; CLASSES.len()]; CELLS], plants: [0; CELLS], y: [(i16::MAX, i16::MIN); CELLS] };
        for f in cubes {
            c.cubes[f.dir as usize][cube_cell(f)] += 1;
        }
        for f in models {
            let k = cell(f.x, f.z);
            c.models[k][Model::class(f.len)] += 1;
            c.y[k] = (c.y[k].0.min(f.y), c.y[k].1.max(f.y));
        }
        for f in plants {
            c.plants[cell(f.x, f.z)] += 1;
        }
        c
    }

    /// The faces as they lie on the card, in the order the counts say.
    pub fn sort_cubes(faces: &mut [Face]) {
        faces.sort_by_key(|f| (f.dir, cube_cell(f)));
    }

    pub fn sort_models(faces: &mut [Face]) {
        faces.sort_by_key(|f| (cell(f.x, f.z), Model::class(f.len)));
    }

    pub fn sort_plants(faces: &mut [Face]) {
        faces.sort_by_key(|f| cell(f.x, f.z));
    }

    /// The box of cell `k` of chunk `t`, in the world's blocks.
    pub fn bounds(&self, t: &TilePos, k: usize) -> ([f64; 3], [f64; 3]) {
        let (x, z) = (t.x * TILE_SIZE + k as i32 % SIDE * CELL, t.z * TILE_SIZE + k as i32 / SIDE * CELL);
        ([x as f64, self.y[k].0 as f64, z as f64], [(x + CELL) as f64, self.y[k].1 as f64 + 1.0, (z + CELL) as f64])
    }

    /// The faces the card reads for the models of cell `k`.
    pub fn faces(&self, k: usize) -> u32 {
        self.models[k].iter().zip(CLASSES).map(|(n, c)| n * c as u32).sum()
    }
}

/// Whether faces turned `dir` (up, down, east, west, south, north) of the
/// blocks in box `lo`–`hi` may show their front to `eye`.
pub fn facing(dir: usize, eye: [f64; 3], (lo, hi): ([f64; 3], [f64; 3])) -> bool {
    match dir {
        0 => eye[1] > lo[1],
        1 => eye[1] < hi[1],
        2 => eye[0] > lo[0],
        3 => eye[0] < hi[0],
        4 => eye[2] > lo[2],
        _ => eye[2] < hi[2],
    }
}

/// How far `eye` is from box `lo`–`hi`.
pub fn distance(eye: [f64; 3], (lo, hi): ([f64; 3], [f64; 3])) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| (lo[k] - eye[k]).max(eye[k] - hi[k]).max(0.0));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// A cell that may show its models: how far it is, how many faces they are,
/// its chunk and which it is there.
pub type Close = (f64, u32, TilePos, usize);

/// The cells whose models are drawn, the nearest first: as many as `most`
/// faces allow, those the eyes are in at least, and those of `last`, the
/// ones drawn before, a little farther.
pub fn within(mut close: Vec<Close>, last: &HashMap<TilePos, u16>, most: u32) -> Vec<Close> {
    #[cfg(test)]
    if ONLY_CUBES.load(std::sync::atomic::Ordering::Relaxed) {
        return Vec::new();
    }
    close.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.2.x, a.2.z, a.3).cmp(&(b.2.x, b.2.z, b.3))));
    let (mut sum, mut edge) = (0u32, f64::MAX);
    close.retain(|(d, faces, t, k)| {
        sum = sum.saturating_add(*faces);
        if edge == f64::MAX && sum > most && *d > 0.0 {
            edge = *d;
        }
        *d < edge || (*d < edge + HOLD && last.get(t).is_some_and(|m| m >> k & 1 == 1))
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(x: u8, z: u8, dir: u8, len: u8, y: i16) -> Face {
        Face { x, z, dir, len, y, h: 1, color: [0; 4], mat: 0, pad: 0 }
    }

    /// A chunk's faces lie in the order its counts say, an east face on its
    /// far edge with the block it is of.
    #[test]
    fn faces_lie_by_cell() {
        let mut cubes = vec![face(128, 5, EAST, 1, 70), face(0, 128, SOUTH, 1, 70), face(40, 0, 0, 1, 71), face(3, 0, 0, 1, 71)];
        let mut models = vec![face(127, 5, 0, 30, 70), face(0, 127, 0, 2, 64), face(1, 126, 0, 200, 80), face(40, 0, 0, 2, 70)];
        ModelCells::sort_cubes(&mut cubes);
        ModelCells::sort_models(&mut models);
        let c = ModelCells::of(&cubes, &models, &[]);
        assert_eq!(cubes.iter().map(|f| (f.dir, f.x)).collect::<Vec<_>>(), [(0, 3), (0, 40), (EAST, 128), (SOUTH, 0)]);
        assert_eq!((c.cubes[EAST as usize][3], c.cubes[SOUTH as usize][12], c.cubes[0][0], c.cubes[0][1]), (1, 1, 1, 1));
        assert_eq!(models.iter().map(|f| f.len).collect::<Vec<_>>(), [2, 30, 2, 200]);
        assert_eq!((c.faces(3), c.faces(12), c.y[12]), (32, 256, (64, 80)));
        assert_eq!(c.bounds(&TilePos::new(-1, 0), 12), ([-128.0, 64.0, 96.0], [-96.0, 81.0, 128.0]));
    }

    /// The faces turned away are left out, never one that can be seen: a
    /// box seen from inside shows all of them.
    #[test]
    fn faces_turned_away_are_left_out() {
        let b = ([0.0, 60.0, 0.0], [32.0, 90.0, 32.0]);
        let seen = |eye| (0..6).filter(|&d| facing(d, eye, b)).collect::<Vec<_>>();
        assert_eq!(seen([10.0, 70.0, 10.0]), [0, 1, 2, 3, 4, 5]);
        assert_eq!(seen([-50.0, 200.0, 10.0]), [0, 3, 4, 5]);
        assert_eq!(seen([100.0, 10.0, 100.0]), [1, 2, 4]);
    }

    /// The nearest cells keep their models up to the faces allowed, and one
    /// at the edge keeps them a little longer than it takes to get them.
    #[test]
    fn the_nearest_cells_have_models() {
        let t = TilePos::new(0, 0);
        let close = || vec![(40.0, 10, t, 2), (0.0, 50, t, 0), (30.0, 10, t, 1), (45.0, 10, t, 3), (80.0, 1, t, 4)];
        let cells = |last: &HashMap<TilePos, u16>, most| within(close(), last, most).iter().map(|c| c.3).collect::<Vec<_>>();
        let none = HashMap::new();
        assert_eq!(cells(&none, 70), [0, 1, 2]);
        assert_eq!(cells(&none, 5), [0], "the eyes' own always");
        assert_eq!(cells(&HashMap::from([(t, 0b11000)]), 70), [0, 1, 2, 3], "held, but not from far");
        assert_eq!(cells(&none, 1000), [0, 1, 2, 3, 4]);
    }
}
