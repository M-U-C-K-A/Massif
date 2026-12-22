//! The faces of a scene that light can reach, from its culled blocks: for
//! Blender, and for the triangles of the graphics card's ray tracing.

use massif_render::scene::{GpuChunk, UNIFORM};
use std::collections::HashMap;

/// The classes of [`massif_render::materials::Class`], as numbers.
pub const OPAQUE: u8 = 1;
pub const CUTOUT: u8 = 2;
pub const LAVA: u8 = 4;
pub const SHAPED: u8 = 5;

pub struct Blocks<'a> {
    classes: Vec<u8>,
    at: HashMap<(i32, i32), &'a GpuChunk>,
    pub x0: i32,
    pub z0: i32,
    pub w: i32,
    pub d: i32,
    /// For every column, where its runs start; the runs without a whole
    /// block, bottom to top: from, to, and whether the sky reaches them.
    first: Vec<u32>,
    runs: Vec<(i32, i32)>,
    open: Vec<bool>,
}

/// Every block kept in a chunk: x, y, z in it, and its material.
pub fn kept(c: &GpuChunk, mut f: impl FnMut(i32, i32, i32, u16)) {
    for (s, &e) in c.entries.iter().enumerate() {
        let oy = s as i32 * 16;
        if e == 0 {
            continue;
        }
        if e & UNIFORM != 0 {
            for i in 0..4096 {
                f(i & 15, oy + (i >> 8), (i >> 4) & 15, e as u16);
            }
            continue;
        }
        let root = (e - 1) as usize;
        let mask = c.tree[root] as u64 | (c.tree[root + 1] as u64) << 32;
        let mut brick = c.tree[root + 2] as usize;
        for b in (0..64).filter(|b| mask >> b & 1 == 1) {
            let bm = c.tree[brick] as u64 | (c.tree[brick + 1] as u64) << 32;
            let data = c.tree[brick + 2];
            for (n, v) in (0..64).filter(|v| bm >> v & 1 == 1).enumerate() {
                let m = if data & UNIFORM != 0 { data as u16 } else { c.voxels[data as usize + n] };
                f((b & 3) * 4 + (v & 3), oy + (b >> 4) * 4 + (v >> 4), ((b >> 2) & 3) * 4 + ((v >> 2) & 3), m);
            }
            brick += 3;
        }
    }
}

impl<'a> Blocks<'a> {
    pub fn new(chunks: &'a [GpuChunk], classes: Vec<u8>, sections: u32) -> Self {
        let (x0, z0) = (chunks.iter().map(|c| c.x).min().unwrap(), chunks.iter().map(|c| c.z).min().unwrap());
        let (x1, z1) = (chunks.iter().map(|c| c.x).max().unwrap(), chunks.iter().map(|c| c.z).max().unwrap());
        let (w, d) = ((x1 - x0 + 1) * 16, (z1 - z0 + 1) * 16);
        let height = sections as i32 * 16;
        let at: HashMap<_, _> = chunks.iter().map(|c| ((c.x, c.z), c)).collect();
        let mut solid: Vec<Vec<i32>> = vec![Vec::new(); (w * d) as usize];
        for c in chunks {
            let (ox, oz) = ((c.x - x0) * 16, (c.z - z0) * 16);
            kept(c, |x, y, z, m| {
                if classes[m as usize] == OPAQUE || classes[m as usize] == LAVA {
                    solid[((oz + z) * w + ox + x) as usize].push(y);
                }
            });
        }
        let (mut first, mut runs) = (Vec::with_capacity(solid.len() + 1), Vec::new());
        let mut parent: Vec<u32> = Vec::new();
        for col in &mut solid {
            first.push(runs.len() as u32);
            col.sort_unstable();
            let mut from = 0;
            for &y in col.iter().chain([&height]) {
                if y > from {
                    runs.push((from, y));
                }
                from = y + 1;
            }
        }
        first.push(runs.len() as u32);
        parent.extend(0..runs.len() as u32);
        fn root(p: &mut [u32], mut i: u32) -> u32 {
            while p[i as usize] != i {
                p[i as usize] = p[p[i as usize] as usize];
                i = p[i as usize];
            }
            i
        }
        for z in 0..d {
            for x in 0..w {
                let a = (z * w + x) as usize;
                for (nx, nz) in [(x + 1, z), (x, z + 1)] {
                    if nx >= w || nz >= d {
                        continue;
                    }
                    let b = (nz * w + nx) as usize;
                    let (mut i, mut j) = (first[a], first[b]);
                    while i < first[a + 1] && j < first[b + 1] {
                        let (p, q) = (runs[i as usize], runs[j as usize]);
                        if p.0 < q.1 && q.0 < p.1 {
                            let (r, s) = (root(&mut parent, i), root(&mut parent, j));
                            parent[r as usize] = s;
                        }
                        if p.1 < q.1 { i += 1 } else { j += 1 }
                    }
                }
            }
        }
        // The sky's own run is the one that ends at the scene's top.
        let mut sky = vec![false; runs.len()];
        for i in 0..runs.len() {
            if runs[i].1 == height {
                sky[root(&mut parent, i as u32) as usize] = true;
            }
        }
        let open = (0..runs.len()).map(|i| sky[root(&mut parent, i as u32) as usize]).collect();
        Self { classes, at, x0, z0, w, d, first, runs, open }
    }

    /// The material at a block (chunks' own coordinates), 0 where none is kept.
    pub fn material(&self, x: i32, y: i32, z: i32) -> u16 {
        let Some(c) = self.at.get(&(x >> 4, z >> 4)) else { return 0 };
        if y < 0 || (y >> 4) as usize >= c.entries.len() {
            return 0;
        }
        let e = c.entries[(y >> 4) as usize];
        if e == 0 || e & UNIFORM != 0 {
            return e as u16;
        }
        let root = (e - 1) as usize;
        let mask = c.tree[root] as u64 | (c.tree[root + 1] as u64) << 32;
        let bi = ((x & 15) >> 2) + ((z & 15) >> 2) * 4 + ((y & 15) >> 2) * 16;
        if mask >> bi & 1 == 0 {
            return 0;
        }
        let brick = c.tree[root + 2] as usize + (mask & ((1u64 << bi) - 1)).count_ones() as usize * 3;
        let bm = c.tree[brick] as u64 | (c.tree[brick + 1] as u64) << 32;
        let vi = (x & 3) + (z & 3) * 4 + (y & 3) * 16;
        if bm >> vi & 1 == 0 {
            return 0;
        }
        let data = c.tree[brick + 2];
        if data & UNIFORM != 0 { data as u16 } else { c.voxels[data as usize + (bm & ((1u64 << vi) - 1)).count_ones() as usize] }
    }

    pub fn class(&self, m: u16) -> u8 {
        self.classes[m as usize]
    }

    /// Whether light can be at a block: not a whole block, and not inside
    /// the ground.
    pub fn lit(&self, x: i32, y: i32, z: i32) -> bool {
        let (cx, cz) = (x - self.x0 * 16, z - self.z0 * 16);
        if cx < 0 || cz < 0 || cx >= self.w || cz >= self.d {
            return false;
        }
        let c = (cz * self.w + cx) as usize;
        let runs = &self.runs[self.first[c] as usize..self.first[c + 1] as usize];
        let k = runs.partition_point(|r| r.1 <= y);
        runs.get(k).is_some_and(|r| r.0 <= y) && self.open[self.first[c] as usize + k]
    }
}
