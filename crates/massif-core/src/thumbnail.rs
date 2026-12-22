//! A small picture of a map, kept in its file so that the Finder (and the
//! home screen) can show the map instead of a blank page, as WorldPainter's
//! fork does for `.world` files: the land in its terrains' colours, lit
//! from the north-west, its water and lava, on a dark background where the
//! map has no tiles.

use crate::compose::TileStack;
use crate::coords::{TILE_SIZE, TilePos, local_index};
use crate::tile::NO_FLUID;
use crate::world::World;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// One pixel's sample: its place in the picture, the height of the land,
/// its colour and the depth of the water over it (NaN height: no land).
type Sample = (usize, f32, [f32; 3], f32);

/// The longest side of the picture, in pixels.
pub const MAX_SIZE: u32 = 512;
const BACKGROUND: [u8; 3] = [24, 24, 27];

/// The picture's grid over the tiles `lo` to `hi`: its size, the blocks
/// between two samples, and the column each pixel samples.
struct Grid {
    lo: TilePos,
    pw: usize,
    ph: usize,
    step: f64,
    /// The rows of the picture over each row of tiles.
    rows: Vec<Vec<usize>>,
}

impl Grid {
    fn of(lo: TilePos, hi: TilePos, max: u32) -> Grid {
        let (w, d) = ((hi.x - lo.x + 1) as i64 * TILE_SIZE as i64, (hi.z - lo.z + 1) as i64 * TILE_SIZE as i64);
        let step = (w.max(d) as f64 / max.max(1) as f64).max(1.0);
        let (pw, ph) = (((w as f64 / step).round() as usize).max(1), ((d as f64 / step).round() as usize).max(1));
        let n = (hi.z - lo.z + 1) as usize;
        let mut grid = Grid { lo, pw, ph, step, rows: vec![Vec::new(); n] };
        for py in 0..ph {
            let tz = grid.column(py, lo.z).div_euclid(TILE_SIZE) - lo.z;
            grid.rows[tz.clamp(0, n as i32 - 1) as usize].push(py);
        }
        grid
    }

    /// The column pixel `p` samples, on the axis starting at tile `origin`.
    fn column(&self, p: usize, origin: i32) -> i32 {
        ((origin as i64 * TILE_SIZE as i64) as f64 + (p as f64 + 0.5) * self.step).floor() as i32
    }
}

/// What the picture is drawn from: the height, colour and water of each of
/// its pixels.
#[derive(Clone)]
struct Samples {
    height: Vec<f32>,
    color: Vec<[f32; 3]>,
    water: Vec<f32>,
}

impl Samples {
    fn blank(n: usize) -> Samples {
        Samples { height: vec![f32::NAN; n], color: vec![[0.0; 3]; n], water: vec![0.0; n] }
    }

    /// Read the samples in the tiles `wanted` again, a row of tiles at a
    /// time, so that each tile is read once.
    fn read(&mut self, world: &World, grid: &Grid, wanted: impl Fn(TilePos) -> bool + Sync) {
        let dim = &world.dims[0];
        let reg = &world.registry;
        let samples: Vec<Vec<Sample>> = grid
            .rows
            .par_iter()
            .map(|pys| {
                let mut out = Vec::new();
                let mut stacks: Vec<(TilePos, bool, Option<TileStack>)> = Vec::new();
                let mut spans = Vec::new();
                for &py in pys {
                    let z = grid.column(py, grid.lo.z);
                    for px in 0..grid.pw {
                        let x = grid.column(px, grid.lo.x);
                        let pos = TilePos::containing(x, z);
                        let k = match stacks.iter().position(|(p, ..)| *p == pos) {
                            Some(k) => k,
                            None => {
                                let read = wanted(pos);
                                stacks.push((pos, read, if read { TileStack::from_above(dim, pos, false) } else { None }));
                                stacks.len() - 1
                            }
                        };
                        if !stacks[k].1 {
                            continue;
                        }
                        let i = py * grid.pw + px;
                        let Some(stack) = &stacks[k].2 else {
                            out.push((i, f32::NAN, [0.0; 3], 0.0));
                            continue;
                        };
                        let cell = local_index(x, z);
                        let Some((top, terrain)) = stack.surface(cell, &mut spans) else {
                            out.push((i, f32::NAN, [0.0; 3], 0.0));
                            continue;
                        };
                        let c = reg.terrain(terrain).color;
                        let fluid = stack.ground().fluid.get(cell);
                        let depth = if fluid != NO_FLUID { (fluid as f32 - top).max(0.0) } else { 0.0 };
                        out.push((i, top, [c[0] as f32, c[1] as f32, c[2] as f32], depth));
                    }
                }
                out
            })
            .collect();
        for (i, h, c, depth) in samples.into_iter().flatten() {
            self.height[i] = h;
            self.color[i] = c;
            self.water[i] = depth;
        }
    }

    /// The picture.
    fn draw(&self, world: &World, grid: &Grid) -> image::RgbImage {
        let (height, color, water) = (&self.height, &self.color, &self.water);
        let (pw, ph, step) = (grid.pw, grid.ph, grid.step);
        let sea = world.meta.sea_level as f32;
        // Lit from the north-west, 45° up, a little steeper the farther apart
        // the samples are.
        let light = [-0.5f32, std::f32::consts::FRAC_1_SQRT_2, -0.5];
        let exaggeration = 1.0 + 0.3 * (step as f32).log2().max(0.0);
        let mut img = image::RgbImage::new(pw as u32, ph as u32);
        for py in 0..ph {
            for px in 0..pw {
                let i = py * pw + px;
                let h = height[i];
                if h.is_nan() {
                    img.put_pixel(px as u32, py as u32, image::Rgb(BACKGROUND));
                    continue;
                }
                let at = |x: usize, y: usize| {
                    let v = height[y * pw + x];
                    if v.is_nan() { h } else { v }
                };
                let dx = (at((px + 1).min(pw - 1), py) - at(px.saturating_sub(1), py)) / (2.0 * step as f32) * exaggeration;
                let dz = (at(px, (py + 1).min(ph - 1)) - at(px, py.saturating_sub(1))) / (2.0 * step as f32) * exaggeration;
                let dot = (-dx * light[0] + light[1] - dz * light[2]) / (dx * dx + 1.0 + dz * dz).sqrt();
                let shade = (0.3 + 0.7 * dot / light[1]).clamp(0.3, 1.32);
                let mut c = color[i].map(|v| v * shade);
                let depth = water[i];
                if depth > 0.0 {
                    let (target, k) = if world.meta.lava {
                        ([238.0, 112.0, 22.0], 0.9)
                    } else {
                        ([48.0, 96.0, 200.0], 0.5 + 0.42 * (depth / 18.0).min(1.0))
                    };
                    c = [0, 1, 2].map(|k2| c[k2] + (target[k2] - c[k2]) * k);
                } else if h < sea - 0.5 && !world.meta.lava {
                    // Dry ground below the sea: a little darker.
                    c = c.map(|v| v * 0.92);
                }
                img.put_pixel(px as u32, py as u32, image::Rgb(c.map(|v| v.round().clamp(0.0, 255.0) as u8)));
            }
        }
        img
    }
}

/// The picture of the first dimension of `world` (the surface), at most
/// `max` pixels on its longest side; `None` for an empty map.
pub fn render(world: &World, max: u32) -> Option<image::RgbImage> {
    let (lo, hi) = world.dims.first()?.bounds()?;
    let grid = Grid::of(lo, hi, max);
    let mut samples = Samples::blank(grid.pw * grid.ph);
    samples.read(world, &grid, |_| true);
    Some(samples.draw(world, &grid))
}

/// What a map's picture was last drawn from, so that only the tiles changed
/// since are read again: on a map of 90,000 tiles, reading them all is most
/// of a save's work.
#[derive(Clone)]
pub struct Kept {
    samples: Samples,
    /// A print of what each tile holds, all its levels together.
    prints: HashMap<TilePos, u64>,
    bounds: (TilePos, TilePos),
    /// What a tile's look depends on besides: read all again when it changes.
    colors: Vec<[u8; 3]>,
    limits: (i32, i32),
    levels: Vec<(crate::level::LevelId, crate::level::LevelKind, bool)>,
    caves: crate::caves::CaveLayers,
    voxels: crate::voxel::VoxelLayer,
    /// The structures the caves keep clear of.
    structures: Vec<Arc<crate::structures::Structure>>,
}

/// The same sculpted chunks over `tile`.
fn same_sculpture(a: &crate::voxel::VoxelLayer, b: &crate::voxel::VoxelLayer, tile: TilePos) -> bool {
    a.in_tile(tile).count() == b.in_tile(tile).count() && a.in_tile(tile).all(|(pos, _)| matches!((a.get_shared(pos), b.get_shared(pos)), (Some(x), Some(y)) if Arc::ptr_eq(&x, &y)))
}

/// [`jpeg`], reading again only the tiles that changed since `kept` was
/// made, which is brought up to date. `prints` tells what each tile of the
/// first dimension holds: the same print, the same tile.
pub fn jpeg_since(world: &World, prints: HashMap<TilePos, u64>, kept: &mut Option<Kept>) -> Option<Vec<u8>> {
    let dim = world.dims.first()?;
    let bounds = dim.bounds()?;
    let grid = Grid::of(bounds.0, bounds.1, MAX_SIZE);
    let colors: Vec<[u8; 3]> = world.registry.terrains.iter().map(|t| t.color).collect();
    let levels: Vec<_> = dim.levels.iter().map(|l| (l.id, l.kind, l.visible)).collect();
    let limits = (dim.min_y, dim.max_y);
    let structures = if dim.caves.is_empty() { Vec::new() } else { dim.structures.clone() };
    let before = kept.take().filter(|k| {
        k.bounds == bounds
            && k.colors == colors
            && k.limits == limits
            && k.levels == levels
            && k.caves == dim.caves
            && k.structures.len() == structures.len()
            && k.structures.iter().zip(&structures).all(|(a, b)| Arc::ptr_eq(a, b))
    });
    let samples = match before {
        Some(mut k) => {
            let changed = |pos: TilePos| prints.get(&pos) != k.prints.get(&pos) || !same_sculpture(&dim.voxels, &k.voxels, pos);
            // A cave opening to the sky may reach into the tile beside it.
            let reach = if dim.caves.is_empty() { 0 } else { 1 };
            k.samples.read(world, &grid, |pos| (-reach..=reach).any(|dz| (-reach..=reach).any(|dx| changed(TilePos::new(pos.x + dx, pos.z + dz)))));
            k.samples
        }
        None => {
            let mut samples = Samples::blank(grid.pw * grid.ph);
            samples.read(world, &grid, |_| true);
            samples
        }
    };
    let img = samples.draw(world, &grid);
    *kept = Some(Kept { samples, prints, bounds, colors, limits, levels, caves: dim.caves.clone(), voxels: dim.voxels.clone(), structures });
    encode(&img)
}

fn encode(img: &image::RgbImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(img).ok()?;
    Some(out)
}

/// The picture of `world` as a JPEG image, as files keep it; `None` for an
/// empty map.
pub fn jpeg(world: &World) -> Option<Vec<u8>> {
    encode(&render(world, MAX_SIZE)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{GenParams, Landform, generate};

    #[test]
    fn a_map_has_its_picture() {
        let world = generate(&GenParams {
            tiles_x: 6,
            tiles_z: 3,
            landform: Landform::Islands,
            seed: 3,
            ..GenParams::default()
        });
        let img = render(&world, 256).unwrap();
        // As wide as the map is wide, against its depth.
        assert_eq!((img.width(), img.height()), (256, 128));
        // Water and land: blue and green both show.
        let blue = img.pixels().filter(|p| p[2] as i32 > p[0] as i32 + 40 && p[2] > p[1]).count();
        let green = img.pixels().filter(|p| p[1] > p[0] && p[1] > p[2]).count();
        assert!(blue > 1000 && green > 1000, "blue {blue}, green {green}");
        let jpeg = jpeg(&world).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.len() < 200_000, "{} bytes", jpeg.len());
        // Drawn again after a change, from the tiles changed alone: the
        // same picture as from all of them.
        let prints = |w: &World, edited: Option<TilePos>| w.dims[0].ground().positions().map(|p| (p, (Some(p) == edited) as u64)).collect::<HashMap<_, _>>();
        let mut world = world;
        let mut kept = None;
        assert_eq!(jpeg_since(&world, prints(&world, None), &mut kept).unwrap(), jpeg);
        let pos = TilePos::new(world.dims[0].bounds().unwrap().0.x + 2, world.dims[0].bounds().unwrap().0.z + 1);
        world.dims[0].ground_mut().tile_mut(pos).unwrap().top.fill(150.0);
        let again = jpeg_since(&world, prints(&world, Some(pos)), &mut kept).unwrap();
        assert!(again != jpeg && again == super::jpeg(&world).unwrap());
        // An empty map has none.
        assert!(render(&World::new(Default::default()), 256).is_none());
    }
}
