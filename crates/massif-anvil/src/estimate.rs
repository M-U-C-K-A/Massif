//! What an export will take before it is made: its chunks and region files
//! counted, its size and its time measured by exporting a few tiles of the
//! map, spread over it, to a folder that goes at once. A map of plains and a
//! map of forests are a few times apart, in bytes as in seconds: no table
//! says what the tiles themselves do.

use crate::export::{ExportError, ExportOptions, ExportStats, Progress, tiles_by_region, write_world};
use massif_core::TilePos;
use massif_core::world::World;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The bytes of a region file before its first chunk.
const REGION_HEADER: u64 = 8192;
/// The chunks of a tile.
const CHUNKS: u64 = 64;

/// What an export is expected to come to.
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    pub regions: usize,
    pub chunks: usize,
    /// Of the region files.
    pub bytes: u64,
    pub time: Duration,
    /// The tiles exported to know, of the `tiles` of the export.
    pub measured: usize,
    pub tiles: usize,
}

/// The folder the tiles measured are written to, gone with this.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Measure the export of `world` with these `options`, writing a few of its
/// tiles into `scratch`, a folder of its own that is removed. A map of a few
/// tiles is exported whole. The data packs are left out: their size is
/// theirs.
pub fn estimate(world: &World, options: &ExportOptions, scratch: &Path, progress: &Progress) -> Result<Estimate, ExportError> {
    let dim = world.dims.get(options.dimension).ok_or_else(|| ExportError::Unsupported("no such dimension".into()))?;
    let by_region = tiles_by_region(dim, options);
    let regions = by_region.len();
    let mut tiles: Vec<TilePos> = by_region.into_values().flatten().collect();
    if tiles.is_empty() {
        return Err(ExportError::Empty);
    }
    let scratch = Scratch(scratch.to_owned());
    let options = ExportOptions { datapacks: Vec::new(), overwrite: false, ..options.clone() };
    let run = |k: usize, tiles: &[TilePos]| -> Result<ExportStats, ExportError> {
        write_world(world, &scratch.0.join(k.to_string()), &options, progress, Instant::now(), Some(&tiles.iter().copied().collect::<HashSet<_>>()))
    };
    let total = tiles.len();
    // A tile for each thread, then three: what the second run took more than
    // the first is the time of its tiles, without what an export takes
    // whatever its size.
    let first = rayon::current_num_threads().clamp(4, 16).next_multiple_of(4);
    let (time, stats, measured) = if total <= first * 4 {
        let stats = run(0, &tiles)?;
        (stats.elapsed.as_secs_f64(), stats, total)
    } else {
        // Squares of 2 × 2 tiles, spread evenly over the map.
        tiles.sort_unstable_by_key(|p| (p.z.div_euclid(2), p.x.div_euclid(2), p.z, p.x));
        let squares: Vec<&[TilePos]> = tiles.chunks(4).collect();
        let picked: Vec<&[TilePos]> = (0..first).map(|k| squares[(2 * k + 1) * squares.len() / (2 * first)]).collect();
        let of = |mine: bool| -> Vec<TilePos> { picked.iter().enumerate().filter(|(k, _)| (k % 4 == 1) == mine).flat_map(|(_, s)| s.iter().copied()).collect() };
        let (few, more) = (of(true), of(false));
        let (a, b) = (run(0, &few)?, run(1, &more)?);
        let (ta, tb) = (a.elapsed.as_secs_f64(), b.elapsed.as_secs_f64());
        let each = if tb > ta { (tb - ta) / (more.len() - few.len()) as f64 } else { tb / more.len() as f64 };
        let start = (ta - each * few.len() as f64).max(0.0);
        let stats = ExportStats { regions: a.regions + b.regions, chunks: a.chunks + b.chunks, bytes: a.bytes + b.bytes, elapsed: a.elapsed + b.elapsed, tiles: Vec::new() };
        (start + each * total as f64, stats, few.len() + more.len())
    };
    let chunk = stats.bytes.saturating_sub(REGION_HEADER * stats.regions as u64) as f64 / stats.chunks.max(1) as f64;
    let chunks = total as u64 * CHUNKS;
    Ok(Estimate {
        regions,
        chunks: chunks as usize,
        bytes: (chunk * chunks as f64) as u64 + REGION_HEADER * regions as u64,
        time: Duration::from_secs_f64(time),
        measured,
        tiles: total,
    })
}
