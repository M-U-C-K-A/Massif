//! A rock standing free, half a block a cell, and the weather that wears it.
//!
//! The rock is first cut out by its joints and beds (see [`super::made`]),
//! with sharp edges; [`Mass::wear`] then takes away what stands in the open:
//! an edge more than a face and a corner more than an edge, soft beds and
//! joints even on a flat face, the foot where the damp of the ground reaches.
//! Rounded corners, ledges, opened cracks and an undercut foot all come from
//! that one rule.

use crate::caves::noise::hash3;

/// How many cells a block is wide.
pub(super) const FINE: usize = 2;
/// How many blocks a cell is wide.
pub(super) const HALF: f32 = 1.0 / FINE as f32;

/// Smooth noise, −1 to 1, read many times over a small box: values on a
/// lattice, straight between.
pub(super) struct Lattice {
    seed: u64,
    step: f32,
}

impl Lattice {
    pub fn new(seed: u64, step: f32) -> Self {
        Lattice { seed, step }
    }

    pub fn get(&self, p: [f32; 3]) -> f32 {
        let q = p.map(|v| v / self.step);
        let i = q.map(|v| v.floor());
        let f = [0, 1, 2].map(|k| { let t = q[k] - i[k]; t * t * (3.0 - 2.0 * t) });
        let at = |x: i32, y: i32, z: i32| (hash3(self.seed, i[0] as i32 + x, i[1] as i32 + y, i[2] as i32 + z) >> 40) as f32 / 8388608.0 - 1.0;
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |y, z| mix(at(0, y, z), at(1, y, z), f[0]);
        mix(mix(row(0, 0), row(1, 0), f[1]), mix(row(0, 1), row(1, 1), f[1]), f[2])
    }
}

/// Rock by half blocks. The ground's top is at height 0.
pub(super) struct Mass {
    /// Its size in cells: x, y, z.
    pub n: [usize; 3],
    /// The corner of its first cell, in blocks: whole numbers.
    pub from: [i32; 3],
    /// How much of each cell is rock, x first, then z, then y.
    pub rock: Vec<f32>,
    /// How soft its bed is, 0 to 1, and how near a joint it is, 0 to 1.
    pub soft: Vec<f32>,
    pub joint: Vec<f32>,
    /// The number of its bed, any two next to each other apart.
    pub bed: Vec<u8>,
    /// How many blocks a cell is wide: [`HALF`], but in a rock laid larger
    /// than it was made (see [`Mass::grow`]).
    pub step: f32,
}

impl Mass {
    /// An empty box of `size` blocks from `from`.
    pub fn new(from: [i32; 3], size: [usize; 3]) -> Self {
        let n = size.map(|s| s * FINE);
        let all = n[0] * n[1] * n[2];
        Mass { n, from, rock: vec![0.0; all], soft: vec![0.0; all], joint: vec![0.0; all], bed: vec![0; all], step: HALF }
    }

    #[inline]
    pub fn at(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.n[0] * (z + self.n[2] * y)
    }

    /// The middle of a cell, in blocks.
    #[inline]
    pub fn middle(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        let half = |k: usize, v: usize| self.from[k] as f32 + (v as f32 + 0.5) / FINE as f32;
        [half(0, x), half(1, y), half(2, z)]
    }

    /// The first layer of cells over the ground.
    pub fn ground(&self) -> usize {
        ((-self.from[1]).max(0) as f32 / self.step) as usize
    }

    /// The same rock `by` times as large, to be laid in blocks: its cells are
    /// that much wider, so that it takes no more room than the small one.
    pub fn grow(&mut self, by: usize) {
        self.from = self.from.map(|v| v * by as i32);
        self.step *= by as f32;
    }

    /// The cell the place `p` is in, in blocks from the corner of the box.
    #[inline]
    pub fn cell(&self, p: [f32; 3]) -> usize {
        let q = [0, 1, 2].map(|k| ((p[k] / self.step) as usize).min(self.n[k] - 1));
        self.at(q[0], q[1], q[2])
    }

    /// `of` (a number for each cell) at `p`, in blocks from the corner of the
    /// box: straight between the middles of the cells round it.
    pub fn between(&self, of: &[f32], p: [f32; 3]) -> f32 {
        let q = [0, 1, 2].map(|k| (p[k] / self.step - 0.5).clamp(0.0, self.n[k] as f32 - 1.0));
        let (i, f) = (q.map(|v| v as usize), q.map(f32::fract));
        let next = [0, 1, 2].map(|k| (i[k] + 1).min(self.n[k] - 1));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |y: usize, z: usize| mix(of[self.at(i[0], y, z)], of[self.at(next[0], y, z)], f[0]);
        mix(mix(row(i[1], i[2]), row(next[1], i[2]), f[1]), mix(row(i[1], next[2]), row(next[1], next[2]), f[1]), f[2])
    }

    /// Whether the cells round each are as it is, all rock or all bare: what
    /// lies there needs no closer look.
    pub fn plain(&self) -> Vec<bool> {
        use rayon::prelude::*;
        let [nx, ny, nz] = self.n;
        (0..ny).into_par_iter().flat_map_iter(|y| (0..nz).flat_map(move |z| (0..nx).map(move |x| (x, y, z)))).map(|(x, y, z)| {
            let v = self.rock[self.at(x, y, z)];
            let round = |c: usize, n: usize| c.saturating_sub(1)..=(c + 1).min(n - 1);
            (v == 0.0 || v == 1.0) && round(y, ny).all(|j| round(z, nz).all(|k| self.rock[self.at(x.saturating_sub(1), j, k)..=self.at((x + 1).min(nx - 1), j, k)].iter().all(|&w| w == v)))
        }).collect()
    }

    /// How full the space within `r` cells of each cell is, the ground
    /// counted as full: a half on a face, less on an edge, more in a nook.
    pub fn crowd(&self, r: usize) -> Vec<f32> {
        let [nx, ny, nz] = self.n;
        let layer = nx * nz;
        let ground = self.ground() * layer;
        let mut a = self.rock.clone();
        a[..ground].fill(1.0);
        let mut b = vec![0.0f32; a.len()];
        // Two boxes one after the other: near enough round.
        for r in [r.div_ceil(2), r / 2] {
            if r == 0 {
                continue;
            }
            let k = 1.0 / (2 * r + 1) as f32;
            for (from, to) in a.chunks_exact(nx).zip(b.chunks_exact_mut(nx)) {
                let mut sum: f32 = from[..r.min(nx)].iter().sum();
                for x in 0..nx {
                    sum += if x + r < nx { from[x + r] } else { 0.0 };
                    to[x] = sum * k;
                    sum -= if x >= r { from[x - r] } else { 0.0 };
                }
            }
            let mut sum = vec![0.0f32; nx];
            for (from, to) in b.chunks_exact(layer).zip(a.chunks_exact_mut(layer)) {
                sum.fill(0.0);
                (0..r.min(nz)).for_each(|z| sum.iter_mut().zip(&from[z * nx..]).for_each(|(s, v)| *s += v));
                for z in 0..nz {
                    if z + r < nz {
                        sum.iter_mut().zip(&from[(z + r) * nx..]).for_each(|(s, v)| *s += v);
                    }
                    to[z * nx..][..nx].iter_mut().zip(&sum).for_each(|(t, s)| *t = s * k);
                    if z >= r {
                        sum.iter_mut().zip(&from[(z - r) * nx..]).for_each(|(s, v)| *s -= v);
                    }
                }
            }
            // (Under the box, all is ground.)
            let mut sum = vec![(r + 1) as f32; layer];
            (0..r.min(ny)).for_each(|y| sum.iter_mut().zip(&a[y * layer..]).for_each(|(s, v)| *s += v));
            for y in 0..ny {
                if y + r < ny {
                    sum.iter_mut().zip(&a[(y + r) * layer..]).for_each(|(s, v)| *s += v);
                }
                // (What goes out is what was `r + 1` under this one.)
                if y > r {
                    sum.iter_mut().zip(&a[(y - r - 1) * layer..]).for_each(|(s, v)| *s -= v);
                } else {
                    sum.iter_mut().for_each(|s| *s -= 1.0);
                }
                b[y * layer..][..layer].iter_mut().zip(&sum).for_each(|(t, s)| *t = s * k);
            }
            std::mem::swap(&mut a, &mut b);
        }
        a
    }

    /// Fills what is under rock, down to the bottom of the box: nothing hangs
    /// over a dark hollow.
    pub fn stand(&mut self) {
        let layer = self.n[0] * self.n[2];
        for i in (layer..self.rock.len()).rev() {
            self.rock[i - layer] = self.rock[i - layer].max(self.rock[i]);
        }
    }

    /// Wears the rock `steps` times, edges rounded over about `r` cells.
    pub fn wear(&mut self, w: &Wear) {
        let [nx, ny, nz] = self.n;
        let patches = Lattice::new(w.seed ^ 0x7761, 3.7);
        for _ in 0..w.steps {
            let crowd = self.crowd(w.reach);
            for y in self.ground().saturating_sub(1)..ny {
                let high = self.middle(0, y, 0)[1];
                // The damp of the ground, over its first blocks.
                let damp = if high > 0.0 && high < 2.6 { w.damp * (1.0 - (high - 0.9).abs() / 1.7).max(0.0) } else { 0.0 };
                for z in 0..nz {
                    let row = self.at(0, y, z);
                    for x in 0..nx {
                        let i = row + x;
                        // (Nothing there, or the heart of the rock.)
                        if self.rock[i] <= 0.0 || crowd[i] > 0.97 {
                            continue;
                        }
                        let (soft, joint) = (self.soft[i], self.joint[i]);
                        let holds = 0.5 - 0.30 * soft * w.beds - 0.36 * joint * w.joints - 0.34 * damp;
                        let open = 1.0 - crowd[i] - holds;
                        if open > 0.0 {
                            let here = 1.0 + 0.55 * patches.get(self.middle(x, y, z));
                            self.rock[i] = (self.rock[i] - open * w.rate * (1.0 + soft) * here).max(0.0);
                        }
                    }
                }
            }
        }
    }
}

/// How the weather wears a [`Mass`].
pub(super) struct Wear {
    pub seed: u64,
    pub steps: usize,
    /// How many cells round it a place is sheltered by: how round edges get.
    pub reach: usize,
    pub rate: f32,
    /// How much sooner soft beds, joints and the damp foot go.
    pub beds: f32,
    pub joints: f32,
    pub damp: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Laid larger, a rock stands as deep in the ground as it did, in cells.
    #[test]
    fn the_ground_is_at_the_same_cell_of_a_rock_laid_larger() {
        let mut m = Mass::new([-3, -2, -3], [6, 6, 6]);
        assert_eq!(m.ground(), 4);
        m.grow(4);
        assert_eq!((m.ground(), m.from[1]), (4, -8));
    }

    /// The space round a place, counted cell by cell, gives the same.
    #[test]
    fn a_crowd_is_the_mean_of_what_is_round() {
        let mut m = Mass::new([-3, -1, -3], [6, 6, 6]);
        for (i, v) in m.rock.iter_mut().enumerate() {
            *v = (hash3(3, i as i32, 0, 0) % 2) as f32;
        }
        let n = m.n.map(|v| v as i32);
        let read = |x: i32, y: i32, z: i32| {
            if y < 2 { 1.0 } else if x < 0 || z < 0 || x >= n[0] || z >= n[2] || y >= n[1] { 0.0 } else { m.rock[m.at(x as usize, y as usize, z as usize)] }
        };
        // (One box: a reach of 1 is a box of 1 and none after.)
        let fast = m.crowd(1);
        for (x, y, z) in [(5, 5, 5), (0, 4, 2), (4, 0, 7), (4, 11, 0), (3, 2, 7)] {
            let mut sum = 0.0;
            for i in -1..=1 { for j in -1..=1 { for k in -1..=1 { sum += read(x + i, y + j, z + k); } } }
            let got = fast[m.at(x as usize, y as usize, z as usize)];
            assert!((got - sum / 27.0).abs() < 1e-4, "{got} for {}", sum / 27.0);
        }
    }
}
