//! WorldPainter's blobs, block for block: which block of a mix its export
//! lays where, so that a cover imported from a WorldPainter map stands the
//! same plant on every block as WorldPainter does, and a custom terrain the
//! same block.
//!
//! WorldPainter gives each block of the mix but the most common a noise of
//! its own (Perlin's, seeded with the map's), and lays the rarest whose
//! noise is over a level that leaves it its share (`MixedMaterial`). Its
//! other mixes lay their blocks by chance (`NOISE`, drawn anew at every
//! export) or by height.

use crate::registry::{BlockId, Mix, Stratum};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

/// What a mix of blobs of WorldPainter needs beside its blocks and their
/// weights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WpBlobs {
    /// The seed of the map's dimension.
    pub seed: i64,
    /// The scale of the mix.
    pub scale: f32,
    /// Each block's occurrence, as WorldPainter keeps it (the weights of a
    /// cover are out of 1000).
    pub counts: Vec<u32>,
    /// Each block's own scale.
    pub scales: Vec<f32>,
    /// How many blocks lower the cover lies than in WorldPainter: one once
    /// the layers under it are made the ground's own.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lowered: i32,
}

fn is_zero(n: &i32) -> bool {
    *n == 0
}

impl WpBlobs {
    /// Which block of the mix lies at `(x, y, z)`, `y` its height.
    pub fn pick(&self, x: i32, y: i32, z: i32) -> usize {
        self.pick_at(x, y.saturating_add(self.lowered) as f32, z)
    }

    /// The mix of a terrain of Massif most like these blobs: of
    /// WorldPainter's tiny size (4.099 blocks) times the mix's scale and
    /// its blocks', on average; blobs that vary in size where its blocks'
    /// differ.
    pub fn mix(&self) -> Mix {
        let sane = |s: f32| if s.is_finite() && s > 0.0 { s } else { 1.0 };
        let average = self.scales.iter().sum::<f32>() / self.scales.len().max(1) as f32;
        let (lo, hi) = self.scales.iter().fold((f32::MAX, 0f32), |(lo, hi), &s| (lo.min(s), hi.max(s)));
        let variation = if hi > lo { ((hi - lo) / (hi + lo)).clamp(0.0, 1.0) } else { 0.0 };
        // WorldPainter's Perlin noise turns about 1.4 times as fast as
        // Massif's blob noise of the same size: measured on its own code,
        // neighbours of the same block 68 % (four rows) and 63 % (six) of
        // the time, as Massif's blobs at 0.72 of the size.
        const PERLIN: f32 = 0.72;
        Mix::Blobs { size: (4.099 * PERLIN * sane(self.scale) * average).max(1.0), variation, roughness: 0.0 }
    }

    /// [`Self::pick`] at a height that need not be a whole block's.
    fn pick_at(&self, x: i32, y: f32, z: i32) -> usize {
        let n = self.counts.len();
        if n < 2 {
            return 0;
        }
        // The rarest first; those as common in their order.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&k| self.counts[k]);
        let total: u64 = self.counts.iter().map(|&c| c as u64).sum();
        // Its size of a blob (TINY_BLOBS), divided in single precision.
        let at = |v: f32| (v / 4.099) as f64;
        let (fx, fy, fz) = (at(x as f32), at(z as f32), at(y));
        let mut taken = 0f32;
        for (i, &k) in order[..n - 1].iter().enumerate() {
            let share = self.counts[k] as f32 * 1000.0 / total.max(1) as f32;
            taken += share * (1000.0 - taken) / 1000.0;
            // A scale of nothing, or none at all (a damaged file), is 1.
            let sane = |s: f32| if s.is_finite() && s > 0.0 { s } else { 1.0 };
            let scale = (sane(self.scales.get(k).copied().unwrap_or(1.0)) * sane(self.scale)).clamp(0.01, 1.0e6) as f64;
            if perlin(self.seed.wrapping_add(i as i64 + 1), fx / scale, fy / scale, fz / scale) >= level(taken) {
                return k;
            }
        }
        order[n - 1]
    }
}

/// The blobs of a terrain that comes from a WorldPainter map: which block of
/// its first stratum lies where, as WorldPainter's export lays them. They
/// hold as long as that stratum is the one they were made with: changed
/// since, it is laid out as its own [`Mix`] says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WpTerrain {
    /// The terrain's number.
    pub terrain: u16,
    pub blobs: WpBlobs,
    /// The block of each of the mix's.
    pub blocks: Vec<BlockId>,
    /// The first stratum as it was made: its blocks and their weights.
    pub weights: Vec<(BlockId, u16)>,
    pub mix: Mix,
    /// The block at the top of the land is the one at the ground's precise
    /// height rather than its own, as in a custom terrain of WorldPainter.
    #[serde(default, skip_serializing_if = "crate::registry::is_false")]
    pub precise: bool,
}

impl WpTerrain {
    /// The blobs `blobs` of terrain `terrain`, whose first stratum is `s`
    /// and whose mix's blocks are `blocks`.
    pub fn new(terrain: u16, blobs: WpBlobs, blocks: Vec<BlockId>, s: &Stratum, precise: bool) -> Self {
        Self { terrain, blobs, blocks, weights: s.blocks.clone(), mix: s.mix, precise }
    }

    /// Whether `s` is the stratum they were made with.
    pub fn holds(&self, s: &Stratum) -> bool {
        self.mix == s.mix && self.weights == s.blocks && !self.blocks.is_empty() && self.blocks.len() == self.blobs.counts.len()
    }

    /// The block at `(x, y, z)`; `top`: the ground's precise height, for
    /// the block at the top of the land.
    pub fn at(&self, x: i32, y: i32, z: i32, top: Option<f32>) -> BlockId {
        let k = match top.filter(|_| self.precise) {
            // (A block's top is a block over its height in WorldPainter.)
            Some(top) => self.blobs.pick_at(x, top - 1.0 + self.blobs.lowered as f32, z),
            None => self.blobs.pick(x, y, z),
        };
        self.blocks[k.min(self.blocks.len() - 1)]
    }
}

/// The level WorldPainter's noise is over `permille` times in 1000: its own
/// table, measured by its author, by tenths of a thousandth.
fn level(permille: f32) -> f32 {
    static LEVELS: &[u8; 40004] = include_bytes!("wp_levels.bin");
    let at = |i: usize| f32::from_le_bytes(LEVELS[i * 4..i * 4 + 4].try_into().unwrap());
    let p = permille.clamp(0.0, 1000.0) * 10.0;
    let i = p as usize;
    if p == i as f32 { at(i) } else { at(i) + (at(i + 1) - at(i)) * (p - i as f32) }
}

/// The permutation of Perlin's noise for `seed`, shuffled with Java's
/// `Random`.
fn permutation(seed: i64) -> [u8; 256] {
    let mut state = seed ^ 0x5_DEEC_E66D;
    let mut next = || {
        state = state.wrapping_mul(0x5_DEEC_E66D).wrapping_add(11);
        ((state as u64 & 0xFFFF_FFFF_FFFF) >> 17) as i32
    };
    let mut below = |n: i32| {
        let r = next();
        if n & (n - 1) == 0 {
            return ((n as i64 * r as i64) >> 31) as i32;
        }
        let (mut bits, mut v) = (r, r % n);
        while bits.wrapping_sub(v).wrapping_add(n - 1) < 0 {
            bits = next();
            v = bits % n;
        }
        v
    };
    let mut perm: [u8; 256] = std::array::from_fn(|k| k as u8);
    for i in 0..256usize {
        perm.swap(255 - i, below(256 - i as i32) as usize);
    }
    perm
}

/// WorldPainter's noise (Perlin's improved noise), from -0.5 to 0.5.
fn perlin(seed: i64, x: f64, y: f64, z: f64) -> f32 {
    thread_local!(static KNOWN: RefCell<Vec<(i64, [u8; 256])>> = const { RefCell::new(Vec::new()) });
    KNOWN.with_borrow_mut(|known| {
        let i = known.iter().position(|k| k.0 == seed).unwrap_or_else(|| {
            if known.len() >= 64 {
                known.clear();
            }
            known.push((seed, permutation(seed)));
            known.len() - 1
        });
        (sample(&known[i].1, x, y, z) as f64 * 0.482_460_714_276_095_2) as f32
    })
}

fn sample(perm: &[u8; 256], x: f64, y: f64, z: f64) -> f32 {
    const GRADIENTS: [[f32; 3]; 16] = [[1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, -1.0, 0.0], [1.0, 0.0, 1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, -1.0], [-1.0, 0.0, -1.0], [0.0, 1.0, 1.0], [0.0, -1.0, 1.0], [0.0, 1.0, -1.0], [0.0, -1.0, -1.0], [1.0, 1.0, 0.0], [0.0, -1.0, 1.0], [-1.0, 1.0, 0.0], [0.0, -1.0, -1.0]];
    let (x0, y0, z0) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (x0 as i32, y0 as i32, z0 as i32);
    let (fx, fy, fz) = ((x - x0) as f32, (y - y0) as f32, (z - z0) as f32);
    let p = |i: i32| perm[(i & 255) as usize] as i32;
    let fade = |t: f32| t * t * t * t.mul_add(t.mul_add(6.0, -15.0), 10.0);
    let lerp = |t: f32, a: f32, b: f32| (b - a).mul_add(t, a);
    let corner = |dx: i32, dy: i32, dz: i32| {
        let g = GRADIENTS[(p(p(p(ix.wrapping_add(dx)).wrapping_add(iy).wrapping_add(dy)).wrapping_add(iz).wrapping_add(dz)) & 15) as usize];
        (fx - dx as f32).mul_add(g[0], (fy - dy as f32).mul_add(g[1], (fz - dz as f32) * g[2]))
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let along = |dx: i32, dy: i32| lerp(w, corner(dx, dy, 0), corner(dx, dy, 1));
    lerp(u, lerp(v, along(0, 0), along(0, 1)), lerp(v, along(1, 0), along(1, 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WorldPainter's `PerlinNoise`, asked in Java, to the last bit.
    #[test]
    #[allow(clippy::excessive_precision)]
    fn the_noise_is_worldpainters() {
        for (seed, x, y, z, bits) in [
            (1, -125.15247344970703, -2417.175048828125, 3.4154672622680664, -1111777941),
            (1, 2299.097412109375, 3538.911865234375, -13.417906761169434, -1118452509),
            (1, 182.2395782470703, -3278.8486328125, 16.589412689208984, -1107783402),
            (-1345171738689936576, -653.5740356445312, -3456.69677734375, -13.905830383300781, 1025199426),
            (-1345171738689936576, 4413.271484375, 970.4805908203125, 13.417906761169434, 1040729377i32),
        ] {
            assert_eq!(perlin(seed, x, y, z).to_bits() as i32, bits, "{seed} {x} {y} {z}: {}", perlin(seed, x, y, z));
        }
        assert_eq!(level(333.3333), 0.06305144);
        assert_eq!((level(0.0), level(1000.0)), (0.5, -0.5));
    }

    /// Scales and counts no map should hold, from a damaged file: a block of
    /// the mix all the same, at the ends of the world too.
    #[test]
    fn bad_scales_and_counts_pick_a_block() {
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE, f32::MAX] {
            for (own, counts) in [(scale, vec![1, 2, 5]), (1.0, vec![u32::MAX; 3]), (scale, vec![0; 3])] {
                let mix = WpBlobs { seed: i64::MAX, scale, counts, scales: vec![own; 2], lowered: 0 };
                for (x, z) in [(0, 0), (i32::MAX, i32::MIN), (-30_000_000, 30_000_000)] {
                    assert!(mix.pick(x, 319, z) < 3);
                }
            }
        }
    }

    /// Each block covers its share of the ground.
    #[test]
    fn blobs_cover_their_shares() {
        let mix = WpBlobs { seed: 42, scale: 1.0, counts: vec![1, 2, 5], scales: vec![1.0; 3], lowered: 0 };
        let mut seen = [0usize; 3];
        for z in 0..256 {
            for x in 0..256 {
                seen[mix.pick(x, 70, z)] += 1;
            }
        }
        let share = |k: usize| seen[k] as f32 / 65536.0;
        assert!((share(0) - 0.125).abs() < 0.05 && (share(2) - 0.625).abs() < 0.1, "{seen:?}");
    }

    /// A terrain's blobs hold for the stratum they were made with alone;
    /// they are laid where [`WpBlobs::pick`] says, the top block at the
    /// ground's precise height; and a world without any is saved without a
    /// word of them.
    #[test]
    fn a_terrains_blobs_hold_until_it_is_changed() {
        use crate::registry::{Registry, TerrainDef, TerrainId};
        let mut reg = Registry::vanilla();
        assert!(!serde_json::to_string(&reg).unwrap().contains("wp_terrains"));
        let blobs = WpBlobs { seed: 4242, scale: 1.0, counts: vec![3, 3, 3], scales: vec![1.0; 3], lowered: 0 };
        let ids: Vec<BlockId> = ["minecraft:stone", "minecraft:granite", "minecraft:tuff"].iter().map(|b| reg.intern_block(b, [90; 3])).collect();
        let stratum = Stratum { blocks: ids.iter().map(|&b| (b, 333)).collect(), depth: (3, 7), mix: blobs.mix() };
        reg.terrains.push(TerrainDef { name: "Blobs".into(), group: "Test".into(), color: [90; 3], strata: vec![stratum.clone()], submerged_top: None, biome_hint: None });
        let t = TerrainId(reg.terrains.len() as u16 - 1);
        reg.wp_terrains.push(WpTerrain::new(t.0, blobs.clone(), ids.clone(), &stratum, true));
        let own = |reg: &Registry| reg.wp_blobs(t, &reg.terrain(t).strata[0]).is_some();
        assert!(own(&reg));
        let back: Registry = serde_json::from_str(&serde_json::to_string(&reg).unwrap()).unwrap();
        assert_eq!(back, reg);

        // A column of it, 70.3 high: its top block at 69.3, those under it
        // at their own heights; in one go as block by block.
        let mat = crate::compose::Materializer::new(&reg, 7, -64);
        let mut between = 0;
        for i in 0..4096 {
            let (x, z) = (i % 64, i / 64);
            let span = crate::compose::Span { y0: -64, y1: 70, terrain: t, top: 70.3 };
            let mut column = Vec::new();
            mat.recipe_column(&span, x, z, false, (67, 70), 0, |y, b| column.push((y, b)));
            let want = [(69, ids[blobs.pick_at(x, 70.3 - 1.0, z)]), (68, ids[blobs.pick(x, 68, z)]), (67, ids[blobs.pick(x, 67, z)])];
            assert_eq!(column, want, "({x}, {z})");
            assert!(want.iter().all(|&(y, b)| mat.block(&span, x, y, z, false) == b));
            assert_eq!(crate::shapes::surface_block(&reg, t, (x, 69, z), 70.3, 7), Some(want[0].1));
            between += usize::from(want[0].1 != ids[blobs.pick(x, 69, z)]);
        }
        assert!(between > 40, "the precise height tells: {between}");

        for change in 0..3 {
            let mut reg = reg.clone();
            let s = &mut reg.terrains[t.0 as usize].strata[0];
            match change {
                0 => s.mix = Mix::Grain,
                1 => s.blocks[0].1 += 1,
                _ => s.mix = Mix::Blobs { size: 9.0, variation: 0.0, roughness: 0.0 },
            }
            assert!(!own(&reg), "changed ({change}): laid as its own mix");
        }
    }
}
