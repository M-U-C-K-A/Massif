//! A [`RockShape`] turned into blocks: each chunk of 16³ sampled on its own,
//! pieces that touch nothing taken away, and the whole written into the
//! map's sculpted chunks.

use super::field::{Field, Land, Matter, Point, footprint};
use super::{RockShape, V3};
use crate::compose::TileStack;
use crate::coords::{TilePos, local_index};
use crate::history::Edit;
use crate::registry::TerrainId;
use crate::voxel::{ChunkPos, SIZE, SOLID, VOLUME, VoxelChunk, voxel_index};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};

/// How much of a block a point `d` from the surface fills, as a voxel's
/// density: all of it half a block inside, none half a block outside.
#[inline]
pub(super) fn fill(d: f32) -> u8 {
    ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The part of a shape in a chunk: what it adds to the world there.
#[derive(Clone, PartialEq, Eq)]
pub struct RockChunk {
    density: Box<[u8; VOLUME]>,
    /// The terrain of the solid voxels.
    terrain: Box<[u16; VOLUME]>,
    /// Its pieces, held where they stand on the land.
    pieces: Pieces,
}

impl RockChunk {
    pub fn density(&self, lx: i32, ly: i32, lz: i32) -> u8 {
        self.density[voxel_index(lx, ly, lz)]
    }

    pub fn solid(&self, lx: i32, ly: i32, lz: i32) -> bool {
        self.density(lx, ly, lz) >= SOLID
    }

    /// The terrain of a solid voxel.
    pub fn terrain(&self, lx: i32, ly: i32, lz: i32) -> Option<TerrainId> {
        self.solid(lx, ly, lz).then(|| TerrainId(self.terrain[voxel_index(lx, ly, lz)]))
    }

    pub fn solid_count(&self) -> usize {
        self.density.iter().filter(|&&d| d >= SOLID).count()
    }
}

/// The pieces of a chunk: voxels joined by their faces.
#[derive(Clone, PartialEq, Eq, Default)]
pub(super) struct Pieces {
    /// Whether each piece, numbered from 1, holds to something that stays.
    held: Vec<bool>,
    /// The piece of each voxel, 0 for air; `None` when there is one.
    of: Option<Box<[u16; VOLUME]>>,
}

impl Pieces {
    pub fn find(solid: impl Fn(usize) -> bool, holds: &[bool; VOLUME]) -> Self {
        let mut of = Box::new([0u16; VOLUME]);
        let mut held: Vec<bool> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        for start in 0..VOLUME {
            if !solid(start) || of[start] != 0 {
                continue;
            }
            held.push(false);
            let n = held.len();
            of[start] = n as u16;
            stack.push(start);
            while let Some(i) = stack.pop() {
                held[n - 1] |= holds[i];
                let (x, z, y) = (i & 15, i >> 4 & 15, i >> 8);
                let mut go = |ok: bool, j: usize| {
                    if ok && solid(j) && of[j] == 0 {
                        of[j] = n as u16;
                        stack.push(j);
                    }
                };
                go(x > 0, i.wrapping_sub(1));
                go(x < 15, i + 1);
                go(z > 0, i.wrapping_sub(16));
                go(z < 15, i + 16);
                go(y > 0, i.wrapping_sub(256));
                go(y < 15, i + 256);
            }
        }
        Pieces { of: (held.len() > 1).then_some(of), held }
    }
}

/// A chunk whose pieces were found.
pub(super) trait Pieced {
    fn pieces(&self) -> &Pieces;
    fn is_solid(&self, i: usize) -> bool;

    /// The piece voxel `i` is in, 0 for air.
    fn piece(&self, i: usize) -> usize {
        match &self.pieces().of {
            _ if !self.is_solid(i) => 0,
            Some(p) => p[i] as usize,
            None => 1,
        }
    }
}

impl Pieced for RockChunk {
    fn pieces(&self) -> &Pieces {
        &self.pieces
    }

    fn is_solid(&self, i: usize) -> bool {
        self.density[i] >= SOLID
    }
}

/// The voxels of the pieces that no path of blocks joins to anything held.
/// What a piece is depends on all the chunks alone, not on the order they
/// came in.
pub(super) fn loose<C: Pieced>(chunks: &BTreeMap<ChunkPos, C>) -> Vec<(ChunkPos, Vec<usize>)> {
    let mut first: HashMap<ChunkPos, u32> = HashMap::new();
    let mut stays: Vec<bool> = Vec::new();
    for (p, c) in chunks {
        first.insert(*p, stays.len() as u32);
        stays.extend(&c.pieces().held);
    }
    let mut of: Vec<u32> = (0..stays.len() as u32).collect();
    for (p, c) in chunks {
        // Its east, upper and south faces against its neighbours'.
        for (next, here, there, a, b) in [(ChunkPos::new(p.x + 1, p.y, p.z), 15, 0, 16, 256), (ChunkPos::new(p.x, p.y + 1, p.z), 15 * 256, 0, 1, 16), (ChunkPos::new(p.x, p.y, p.z + 1), 15 * 16, 0, 1, 256)] {
            let Some(n) = chunks.get(&next) else { continue };
            for i in 0..16 {
                for j in 0..16 {
                    let (s, t) = (c.piece(here + i * a + j * b), n.piece(there + i * a + j * b));
                    if s != 0 && t != 0 {
                        let (s, t) = (root(&mut of, first[p] + s as u32 - 1), root(&mut of, first[&next] + t as u32 - 1));
                        of[s.max(t) as usize] = s.min(t);
                    }
                }
            }
        }
    }
    let mut held = vec![false; stays.len()];
    for i in 0..stays.len() {
        if stays[i] {
            held[root(&mut of, i as u32) as usize] = true;
        }
    }
    let mut out = Vec::new();
    for (p, c) in chunks {
        let gone: Vec<bool> = (0..c.pieces().held.len() as u32).map(|k| !held[root(&mut of, first[p] + k) as usize]).collect();
        if gone.contains(&true) {
            out.push((*p, (0..VOLUME).filter(|&i| c.piece(i).checked_sub(1).is_some_and(|k| gone[k])).collect()));
        }
    }
    out
}

/// Gives a terrain of its own to the matter of `chunk` that only follows its
/// column where it touches matter that has one: composed, the two would make
/// one run of a single terrain, a bed's going down to the bottom of the
/// world, or the land's over a cave's whole roof. `above` and `below` say
/// whether what touches the chunk there, by its `(x, z)`, has one;
/// `terrain` gives the voxel's, knowing whether that matter lies over it.
pub(super) fn settle(chunk: &mut VoxelChunk, above: impl Fn(i32, i32) -> bool, below: impl Fn(i32, i32) -> bool, terrain: impl Fn(i32, i32, i32, bool) -> TerrainId) {
    for lz in 0..SIZE {
        for lx in 0..SIZE {
            let mut y = 0;
            while y < SIZE {
                let follows = |y: i32| chunk.solid(lx, y, lz) && chunk.terrain(lx, y, lz).is_none();
                if !follows(y) {
                    y += 1;
                    continue;
                }
                let from = y;
                while y < SIZE && follows(y) {
                    y += 1;
                }
                let over = if y < SIZE { chunk.solid(lx, y, lz) } else { above(lx, lz) };
                let under = if from > 0 { chunk.solid(lx, from - 1, lz) } else { below(lx, lz) };
                if over || under {
                    for y in from..y {
                        chunk.set_terrain(lx, y, lz, Some(terrain(lx, y, lz, over)));
                    }
                }
            }
        }
    }
}

/// A shape in blocks, standing at `at` (its foot's block).
pub struct Rock {
    pub at: [i32; 3],
    pub chunks: BTreeMap<ChunkPos, RockChunk>,
    /// Whether it fills caves (see [`RockShape::fills`]).
    pub fills: bool,
    /// Voxels taken away because they touched nothing.
    pub crumbs: usize,
}

/// The chunk at `pos` of the shape of `field` standing at `at`: the same
/// whatever was made before it. `None` where it adds nothing.
pub fn chunk(field: &Field, at: [i32; 3], pos: ChunkPos) -> Option<RockChunk> {
    let (x0, y0, z0) = pos.origin();
    let o = [x0 - at[0], y0 - at[1], z0 - at[2]];
    let mid = o.map(|v| v as f32 + 8.0);
    let local = field.local(mid)?;
    let plain = field.plain(&local, mid);
    if plain == Some(false) {
        return None;
    }
    let shape = field.shape;
    let beds = &shape.beds.beds;
    let of_bed = |k: i32| if beds.is_empty() { TerrainId::ROCK.0 } else { beds[k.rem_euclid(beds.len() as i32) as usize].terrain.0 };
    let mut out = RockChunk { density: Box::new([0; VOLUME]), terrain: Box::new([TerrainId::ROCK.0; VOLUME]), pieces: Pieces::default() };
    let mut stands = [false; VOLUME];
    let mut any = false;
    for lz in 0..SIZE {
        for lx in 0..SIZE {
            let (x, z) = (o[0] + lx, o[2] + lz);
            let (land, bank) = field.column(x, z);
            let point = |x: i32, y: i32, z: i32, land: f32, bank: f32| -> Point { field.at(&local, [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5], land, bank) };
            // From the top down, knowing what is over each voxel.
            let mut over: Option<bool> = None;
            for ly in (0..SIZE).rev() {
                let y = o[1] + ly;
                let p: V3 = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                // The land is there already.
                if p[1] < land {
                    break;
                }
                let i = voxel_index(lx, ly, lz);
                if plain == Some(true) {
                    out.density[i] = 255;
                    out.terrain[i] = of_bed(field.bed(p));
                    stands[i] = p[1] - land < 1.0;
                    any = true;
                    continue;
                }
                let q = point(x, y, z, land, bank);
                let density = fill(q.d);
                out.density[i] = density;
                let solid = density >= SOLID;
                if density > 0 {
                    any = true;
                }
                if solid {
                    stands[i] = p[1] - land < 1.0;
                    let covered = over.unwrap_or_else(|| fill(point(x, y + 1, z, land, bank).d) >= SOLID);
                    let mut t = match q.matter {
                        Matter::Rock => of_bed(field.bed(p)),
                        Matter::Scree => shape.scree.map_or(TerrainId::ROCK, |s| s.terrain).0,
                        Matter::Boulder(k) => of_bed(k),
                    };
                    let steep = q.matter == Matter::Rock && q.d > -3.0 && q.wall > 0.75;
                    if let Some(s) = shape.streaks.filter(|_| steep && field.streaked(p)) {
                        t = s.0;
                    }
                    if !covered && q.matter != Matter::Scree {
                        for c in &shape.covers {
                            if p[1] < c.from {
                                continue;
                            }
                            let level = [(2, 0), (-2, 0), (0, 2), (0, -2)].iter().filter(|(i, k)| {
                                let (land, bank) = field.column(x + i, z + k);
                                (y as f32) < land || fill(point(x + i, y - 1, z + k, land, bank).d) >= SOLID
                            });
                            if level.count() as f32 >= c.flat * 4.0 {
                                t = c.terrain.0;
                            }
                        }
                    }
                    out.terrain[i] = t;
                }
                over = Some(solid);
            }
        }
    }
    if !any {
        return None;
    }
    out.pieces = Pieces::find(|i| out.density[i] >= SOLID, &stands);
    Some(out)
}

/// The chunks a shape standing at `at` may reach, within the world's floor
/// and ceiling.
pub fn reached(field: &Field, at: [i32; 3], min_y: i32, max_y: i32) -> Vec<ChunkPos> {
    let lo = [0, 1, 2].map(|k| at[k] + field.lo[k].floor() as i32);
    let hi = [0, 1, 2].map(|k| at[k] + field.hi[k].ceil() as i32);
    let (a, b) = (ChunkPos::containing(lo[0], lo[1].max(min_y), lo[2]), ChunkPos::containing(hi[0], hi[1].min(max_y - 1), hi[2]));
    let mut out = Vec::new();
    for x in a.x..=b.x {
        for y in a.y..=b.y {
            for z in a.z..=b.z {
                out.push(ChunkPos::new(x, y, z));
            }
        }
    }
    out
}

/// The whole shape in blocks, standing at `at`.
pub fn make(field: &Field, at: [i32; 3], min_y: i32, max_y: i32) -> Rock {
    let chunks: BTreeMap<ChunkPos, RockChunk> = reached(field, at, min_y, max_y).par_iter().filter_map(|&p| chunk(field, at, p).map(|c| (p, c))).collect();
    let mut rock = Rock { at, chunks, fills: field.shape.fills, crumbs: 0 };
    if !field.shape.floating {
        rock.drop_crumbs();
    }
    for c in rock.chunks.values_mut() {
        c.pieces = Pieces::default();
    }
    rock
}

fn root(of: &mut [u32], mut i: u32) -> u32 {
    while of[i as usize] != i {
        of[i as usize] = of[of[i as usize] as usize];
        i = of[i as usize];
    }
    i
}

impl Rock {
    /// Takes away the pieces that hold to nothing: those no path of blocks
    /// joins to the land.
    fn drop_crumbs(&mut self) {
        for (p, gone) in loose(&self.chunks) {
            let c = self.chunks.get_mut(&p).expect("a chunk of the shape");
            self.crumbs += gone.len();
            for i in gone {
                c.density[i] = 0;
            }
        }
    }

    pub fn solid(&self, x: i32, y: i32, z: i32) -> bool {
        let p = ChunkPos::containing(x, y, z);
        let o = p.origin();
        self.chunks.get(&p).is_some_and(|c| c.solid(x - o.0, y - o.1, z - o.2))
    }

    pub fn terrain(&self, x: i32, y: i32, z: i32) -> Option<TerrainId> {
        let p = ChunkPos::containing(x, y, z);
        let o = p.origin();
        self.chunks.get(&p)?.terrain(x - o.0, y - o.1, z - o.2)
    }

    pub fn solid_count(&self) -> usize {
        self.chunks.values().map(RockChunk::solid_count).sum()
    }

    /// Writes the shape into the map: its rock where the map has air (or
    /// water), what is solid there already left as it is. One step of undo,
    /// as any stroke of 3D Sculpt. The chunks written.
    pub fn write(&self, edit: &mut Edit) -> usize {
        // The chunks its feet stand on the top of, too: the land there keeps
        // its terrain under them.
        let under = self.chunks.iter().filter(|(_, c)| (0..256).any(|i| c.density[i] >= SOLID)).map(|(p, _)| ChunkPos::new(p.x, p.y - 1, p.z)).filter(|p| !self.chunks.contains_key(p) && p.y * SIZE >= edit.dim().min_y);
        let mut positions: Vec<ChunkPos> = self.chunks.keys().copied().chain(under).collect();
        positions.retain(|p| edit.dim().ground().contains(p.tile()));
        let mut land: HashMap<(i32, i32), [u16; 256]> = HashMap::new();
        for p in &positions {
            land.entry((p.x, p.z)).or_insert_with(|| {
                let tile = edit.dim().ground().view(p.tile()).expect("a tile of the map");
                std::array::from_fn(|i| tile.terrain.get(local_index(p.x * SIZE + (i & 15) as i32, p.z * SIZE + (i >> 4) as i32)))
            });
        }
        let fills = self.fills;
        edit.par_voxels(&positions, |pos, to| {
            if let Some(from) = self.chunks.get(&pos) {
                for ly in 0..SIZE {
                    for lz in 0..SIZE {
                        for lx in 0..SIZE {
                            let (was, now) = (to.get(lx, ly, lz), from.density(lx, ly, lz));
                            // (Air with a terrain: a cave's.)
                            if now <= was || was >= SOLID || !fills && to.terrain(lx, ly, lz).is_some() {
                                continue;
                            }
                            to.set(lx, ly, lz, now);
                            if now >= SOLID {
                                to.set_terrain(lx, ly, lz, from.terrain(lx, ly, lz));
                            }
                        }
                    }
                }
            }
            let next = |up: i32, ly: i32| self.chunks.get(&ChunkPos::new(pos.x, pos.y + up, pos.z)).map(|c| (c, ly));
            let (over, below) = (next(1, 0), next(-1, 15));
            let own = &land[&(pos.x, pos.z)];
            settle(to, |x, z| over.is_some_and(|(c, y)| c.solid(x, y, z)), |x, z| below.is_some_and(|(c, y)| c.solid(x, y, z)), |x, _, z, _| TerrainId(own[(z * 16 + x) as usize]));
        });
        positions.len()
    }
}

/// The land of the map under a shape standing at `(x, z)`: what its levels
/// compose, without what was sculpted; the height the shape stands at, the
/// lowest of the land under its middle.
pub fn land_under(edit: &Edit, shape: &RockShape, x: i32, z: i32) -> ([i32; 3], Land) {
    let dim = edit.dim();
    let (xs, zs) = footprint(shape);
    let (a, b) = (TilePos::containing(x + xs.0, z + zs.0), TilePos::containing(x + xs.1, z + zs.1));
    let tiles: Vec<TilePos> = (a.x..=b.x).flat_map(|tx| (a.z..=b.z).map(move |tz| TilePos::new(tx, tz))).collect();
    let tops: HashMap<TilePos, Vec<f32>> = tiles
        .par_iter()
        .filter_map(|&t| {
            let stack = TileStack::new(dim, t, false)?.without_sculpt();
            let mut spans = Vec::new();
            Some((t, (0..crate::TILE_AREA).map(|i| stack.surface(i, &mut spans).map_or(dim.min_y as f32, |s| s.0)).collect()))
        })
        .collect();
    let top = |x: i32, z: i32| tops.get(&TilePos::containing(x, z)).map(|t| t[local_index(x, z)]);
    let y = top(x, z).unwrap_or(dim.min_y as f32).round() as i32;
    // Off the map, the land goes on at the height it stands at.
    let land = Land::from_fn(xs, zs, |i, k| top(x + i, z + k).unwrap_or(y as f32) - y as f32);
    ([x, y, z], land)
}

/// Places `shape` on the map at `(x, z)`, its foot on the land there.
pub fn place(edit: &mut Edit, shape: &RockShape, x: i32, z: i32) -> Rock {
    let (at, land) = land_under(edit, shape, x, z);
    let field = Field::new(shape, at, land);
    let (min_y, max_y) = (edit.dim().min_y, edit.dim().max_y);
    let rock = make(&field, at, min_y, max_y);
    rock.write(edit);
    rock
}
