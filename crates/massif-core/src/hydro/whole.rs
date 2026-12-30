//! Rivers over a whole map: found where its water gathers, laid by the engine
//! of the River tool, in one step.

use super::lay::{Bed, lay};
use super::network::Search;
use super::shape::Net;
use super::tool::{Land, Paint, put};
use super::{DRY, Soil, Style};
use crate::auto::{Changes, Steps};
use crate::coords::{BlockRect, TILE_SIZE, TilePos, local_index};
use crate::history::Edit;
use crate::level::Level;
use crate::tile::NO_FLUID;
use rayon::prelude::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most samples the map is looked at with to find its rivers.
const MOST: usize = 8_000_000;
/// Tiles written at a time.
const BATCH: usize = 256;

/// What rivers a map is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How much land must drain to a place for a river to run there, 0
    /// (many rivers) to 1 (few).
    pub threshold: f32,
    /// Width and depth of the largest where it ends, in blocks.
    pub width: f32,
    pub depth: f32,
    pub bends: f32,
    pub valley: f32,
    pub lakes: f32,
    pub braids: f32,
    pub delta: f32,
    pub seed: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { threshold: 0.5, width: 14.0, depth: 4.0, bends: 0.6, valley: 0.4, lakes: 0.5, braids: 0.2, delta: 0.4, seed: 1 }
    }
}

/// The land of a whole level, each of its tiles read once.
fn read(level: &Level) -> Option<Land> {
    let (lo, hi) = level.bounds()?;
    let (x0, z0) = (lo.x * TILE_SIZE, lo.z * TILE_SIZE);
    let (across, down) = ((hi.x + 1) * TILE_SIZE - x0, (hi.z + 1) * TILE_SIZE - z0);
    let step = ((across as f64 * down as f64 / MOST as f64).sqrt().ceil() as i32).max(1);
    let (w, d) = ((across as usize).div_ceil(step as usize), (down as usize).div_ceil(step as usize));
    let mid = (step - 1) / 2;
    let mut land = Land { w, d, x0, z0, step, h: vec![f32::NAN; w * d], water: vec![f32::NAN; w * d] };
    let positions: Vec<TilePos> = level.positions().collect();
    for some in positions.chunks(BATCH) {
        let read: Vec<Vec<(usize, f32, f32)>> = some
            .par_iter()
            .map(|&pos| {
                let Some(t) = level.view(pos) else { return Vec::new() };
                let r = pos.rect();
                // The samples in it: at x0 + mid + i * step.
                let first = |a: i32, o: i32| (a - o - mid + step - 1).div_euclid(step).max(0);
                let mut out = Vec::new();
                for j in first(r.z0, z0)..first(r.z1, z0) {
                    for i in first(r.x0, x0)..first(r.x1, x0) {
                        let k = local_index(x0 + mid + i * step, z0 + mid + j * step);
                        let f = t.fluid.get(k);
                        out.push((j as usize * w + i as usize, t.top.get(k), if f == NO_FLUID { f32::NAN } else { f as f32 }));
                    }
                }
                out
            })
            .collect();
        for (k, h, f) in read.into_iter().flatten() {
            (land.h[k], land.water[k]) = (h, f);
        }
    }
    Some(land)
}

/// The rivers of a level, its sea at `sea`. `None`: there is no land, or
/// `stop` said so.
pub fn trace(level: &Level, set: &Settings, sea: i32, stop: &dyn Fn() -> bool) -> Option<Net> {
    let land = read(level)?;
    let sea = sea as f32;
    let cell = (land.step * land.step) as f32;
    let dry = land.h.iter().filter(|h| **h > sea).count() as f32 * cell;
    // As the terrain graphs' node finds them.
    let t = set.threshold.clamp(0.0, 1.0);
    let least = (dry * 10f32.powf(-3.6 + 2.6 * t)).min(10f32.powf(4.6 + 2.6 * t)).max(12.0 * cell).max(6.0 * set.width * set.width);
    let lakes = set.lakes.clamp(0.0, 1.0);
    let what = Search { least, share: 1.0 / 60.0, lake_depth: if lakes <= 0.001 { f32::INFINITY } else { 1.5 + (1.0 - lakes) * 20.0 }, lake_most: (dry / 64.0).max(4096.0) * 4f32.powf(2.0 * lakes - 1.0), sea: Some(sea) };
    let style = Style { width: set.width, depth: set.depth, bends: set.bends, valley: set.valley, braids: set.braids, delta: set.delta, sea: Some(sea), seed: set.seed, ..Style::default() };
    super::rivers(&land.relief(), &what, &style, stop)
}

/// Give the ground of the whole map (the level `edit` works on) its rivers:
/// in its selection only, when there is one.
pub fn over_map(edit: &mut Edit, set: &Settings, sea: i32, paint: &Paint, steps: &Steps) -> Changes {
    let selection = edit.dim().selection.clone();
    let mut positions: Vec<TilePos> = edit.level().positions().filter(|p| selection.as_ref().is_none_or(|s| s.tile(*p).is_some())).collect();
    positions.sort_unstable_by_key(|p| (p.z, p.x));
    let count = positions.len().max(1);
    // Finding them counts as one tile in two.
    steps.total.store(2 * count, Ordering::Relaxed);
    steps.done.store(0, Ordering::Relaxed);
    let stopped = || steps.cancel.load(Ordering::Relaxed);
    let net = trace(edit.level(), set, sea, &stopped);
    if stopped() {
        return Changes { cancelled: true, ..Changes::default() };
    }
    let Some(net) = net else { return Changes::default() };
    steps.done.store(count, Ordering::Relaxed);
    let bed = Bed::new(&net);
    positions.retain(|p| {
        let r = p.rect();
        bed.touches(r.x0 as f32, r.z0 as f32, r.x1 as f32, r.z1 as f32)
    });
    let quiet = count - positions.len();
    steps.done.fetch_add(quiet, Ordering::Relaxed);
    // Each part is laid on the land as it was before any of it changed.
    let mut land_before = edit.level().clone();
    let (min_y, max_y) = (edit.dim().min_y as f32, (edit.dim().max_y - 1) as f32);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    let n = TILE_SIZE as usize;
    let changed = AtomicUsize::new(0);
    let mut touched = Vec::new();
    for some in positions.chunks(BATCH) {
        if stopped() {
            return Changes { columns: changed.into_inner(), tiles: touched, cancelled: true };
        }
        let mut around: Vec<TilePos> = some.iter().flat_map(|p| (-1..=1).flat_map(move |z| (-1..=1).map(move |x| TilePos::new(p.x + x, p.z + z)))).collect();
        around.sort_unstable_by_key(|p| (p.z, p.x));
        around.dedup();
        land_before.warm(&around);
        edit.warm(some);
        let edited = Mutex::new(Vec::new());
        edit.par_tiles_with(some.iter().copied(), everywhere, false, |pos, _, tile, others| {
            let on_top = crate::graph::ground_on_top(pos, tile, others);
            let r = pos.rect();
            let land = Land::read(&land_before, BlockRect::new(r.x0 - 2, r.z0 - 2, r.x1 + 2, r.z1 + 2), 1);
            // The columns that may change.
            let free = |x: i32, z: i32| {
                let here = x >= r.x0 && z >= r.z0 && x < r.x1 && z < r.z1;
                selection.as_ref().is_none_or(|s| s.get(x, z) >= 128) && !(here && on_top.as_ref().is_some_and(|t| !t[local_index(x, z)]))
            };
            let mut some = 0;
            for (k, mut c) in lay(&bed, &land.relief(), (2, 2, n, n)).into_iter().enumerate() {
                let (x, z) = (r.x0 + (k % n) as i32, r.z0 + (k / n) as i32);
                if !free(x, z) || c.h.is_nan() {
                    continue;
                }
                // Water beside a column that stays as it is, and lower: its
                // edge is a bank.
                let leaks = c.water != DRY
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(a, b)| {
                        let o = (z + b - land.z0) as usize * land.w + (x + a - land.x0) as usize;
                        !free(x + a, z + b) && !land.h[o].is_nan() && crate::compose::block_top(land.h[o]).max(if land.water[o].is_nan() { i32::MIN } else { land.water[o] as i32 }) < c.water as i32
                    });
                if leaks {
                    (c.h, c.water, c.soil) = (c.water as f32, DRY, Soil::Kept);
                }
                c.h = crate::codec::snap_height(c.h.clamp(min_y, max_y));
                some += put(tile, local_index(x, z), &c, paint).is_some() as usize;
            }
            if some > 0 {
                tile.compact();
                changed.fetch_add(some, Ordering::Relaxed);
                edited.lock().unwrap_or_else(|e| e.into_inner()).push(pos);
            }
            steps.done.fetch_add(1, Ordering::Relaxed);
        });
        touched.extend(edited.into_inner().unwrap_or_else(|e| e.into_inner()));
        edit.cool(2048);
        land_before.trim(1024);
    }
    Changes { columns: changed.into_inner(), tiles: touched, cancelled: false }
}
