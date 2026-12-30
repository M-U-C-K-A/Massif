//! Changes as bytes, and what of them is taken from another computer.
//!
//! A message is `MLIV`, the version of this format, a manifest (JSON,
//! compressed) and the blobs it names (tiles, sculpted chunks, areas, rivers,
//! trees). Everything read is bounded before room is made for it, and
//! checked ([`check`]) before it goes near a map: a message that does not
//! pass is refused whole, so that no two copies take a part of it each.
//! What one sends oneself passes the same checks first.

use super::change::{Change, DropReason, LevelInfo, Op, Put, CELLS};
use super::numbers::{self, Field, List, Numbers};
use super::{clean, settings};
use crate::areas::{AreaShape, GraphArea};
use crate::codec;
use crate::coords::{TilePos, TILE_SIZE};
use crate::forest::Tree;
use crate::hydro::tool::Made;
use crate::level::{Blob, LevelId};
use crate::settlements::{Building, Shape, Village, Wall};
use crate::structures::Structure;
use crate::tile::Tile;
use crate::voxel::{ChunkPos, VoxelLayer};
use crate::world::DimensionKind;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Arc;

/// The version of the changes' format: two Massifs work together when it is
/// the same, whatever their own versions.
pub const FORMAT: u16 = 2;

const MAGIC: &[u8; 4] = b"MLIV";

/// The most bytes of a message, and of its manifest once read.
pub const MOST_BYTES: usize = 64 << 20;
const MOST_MANIFEST: usize = 256 << 20;
/// The most elements a message changes, and the bytes past which another
/// message is begun.
const MOST_OPS: usize = 1024;
const FULL: usize = 4 << 20;
/// The most bytes of a tile once read, and of all of a message's.
const MOST_TILE: usize = 4 << 20;
const MOST_TILES: usize = 512 << 20;
/// The most bytes of an object's blocks, and of an area's mask.
const MOST_OBJECT: usize = 64 << 20;
const MOST_MASK: usize = 256 << 20;
/// The most bytes of a river once read, the ground it replaced packed still.
const MOST_RIVER: usize = 128 << 20;

/// The farthest from the middle a block can be, in blocks (the game's own
/// border), and the highest.
const FAR: i32 = 30_000_000;
const HIGH: i32 = 100_000;
/// The most blocks a village, an area or a wall reaches across.
const WIDE: i64 = 1 << 18;

/// Why a message is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("it was written by a version of Massif that works together otherwise")]
    Format,
    #[error("it is damaged")]
    Damaged,
    #[error("it holds more than a map can")]
    TooMuch,
}

#[derive(Serialize, Deserialize)]
struct WPut<T> {
    id: u32,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    value: Option<T>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    new: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    place: Option<super::change::Place>,
}

fn none<T>() -> Option<T> {
    None
}

/// An op in the manifest; what is a blob is its number among them.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum WOp {
    Dimension { dim: DimensionKind, heights: Option<(i32, i32)>, new: bool, caves: Vec<crate::caves::CaveDef> },
    Entry { list: List, at: u32, value: Value, new: bool },
    Field { field: Field, value: Value },
    /// The value within a list of one: `null` is a value too.
    Setting { path: Vec<String>, value: Vec<Value> },
    Level { dim: DimensionKind, put: WPut<LevelInfo> },
    Tile { dim: DimensionKind, level: LevelId, at: (i32, i32), cells: Vec<u16>, tile: Option<u32>, new: bool },
    Voxels { dim: DimensionKind, at: (i32, i32, i32), chunk: Option<u32> },
    Structure { dim: DimensionKind, put: WPut<Box<Structure>> },
    Village { dim: DimensionKind, put: WPut<Box<Village>> },
    Building { dim: DimensionKind, put: WPut<Box<Building>> },
    Wall { dim: DimensionKind, put: WPut<Box<Wall>> },
    Area { dim: DimensionKind, put: WPut<u32> },
    River { dim: DimensionKind, put: WPut<u32> },
    Forest { dim: DimensionKind, at: (i32, i32), trees: u32 },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    numbers: Numbers,
    ops: Vec<WOp>,
}

fn put<T: Clone>(p: &Put<T>) -> WPut<Box<T>> {
    WPut { id: p.id, value: p.value.as_deref().cloned().map(Box::new), new: p.new, place: p.place }
}

fn unput<T>(p: WPut<Box<T>>) -> Put<T> {
    Put { id: p.id, value: p.value.map(Arc::from), new: p.new, place: p.place }
}

fn clean_as<T>(p: Put<T>, clean: impl Fn(&Arc<T>) -> Arc<T>) -> Put<T> {
    Put { value: p.value.as_ref().map(clean), ..p }
}

fn trees_to_bytes(trees: &[Tree]) -> Vec<u8> {
    let mut out = Vec::with_capacity(trees.len() * 15);
    for t in trees {
        out.extend_from_slice(&t.x.to_le_bytes());
        out.extend_from_slice(&t.z.to_le_bytes());
        out.extend_from_slice(&t.object.to_le_bytes());
        out.extend_from_slice(&t.layer.to_le_bytes());
        out.push((t.turn & 3) | if t.mirror { 4 } else { 0 });
    }
    codec::zstd_compress(&out)
}

/// `zstd` within `most` bytes.
fn unpack(frame: &[u8], most: usize) -> Result<Vec<u8>, Refused> {
    match codec::zstd_content_size(frame) {
        Some(n) if n <= most => codec::zstd_decompress_section(frame).map_err(|_| Refused::Damaged),
        Some(_) => Err(Refused::TooMuch),
        None => Err(Refused::Damaged),
    }
}

/// A change written in as many messages as it takes, made as they are asked
/// for.
#[derive(Debug)]
pub struct Parts {
    pub(super) numbers: Numbers,
    pub(super) ops: VecDeque<Op>,
}

impl Iterator for Parts {
    type Item = Vec<u8>;

    fn next(&mut self) -> Option<Vec<u8>> {
        self.ops.front()?;
        let mut blobs: Vec<Blob> = Vec::new();
        let mut ops = Vec::new();
        let (mut size, mut read) = (0, 0);
        while ops.len() < MOST_OPS && size < FULL && read < MOST_TILES / 2 {
            let Some(op) = self.ops.pop_front() else { break };
            let mut blob = |b: Blob| {
                size += b.len();
                blobs.push(b);
                blobs.len() as u32 - 1
            };
            let w = match &op {
                Op::Dimension { dim, heights, new, caves } => WOp::Dimension { dim: *dim, heights: *heights, new: *new, caves: caves.clone() },
                Op::Entry { list, at, value, new } => WOp::Entry { list: *list, at: *at, value: value.clone(), new: *new },
                Op::Field { field, value } => WOp::Field { field: *field, value: value.clone() },
                Op::Setting { path, value } => WOp::Setting { path: path.clone(), value: value.iter().cloned().collect() },
                Op::Level { dim, put } => WOp::Level { dim: *dim, put: WPut { id: put.id, value: put.value.as_deref().cloned(), new: put.new, place: put.place } },
                Op::Tile { dim, level, pos, cells, tile, new } => {
                    read += tile.as_ref().and_then(|t| codec::zstd_content_size(t)).unwrap_or(0);
                    WOp::Tile { dim: *dim, level: *level, at: (pos.x, pos.z), cells: cells.clone(), tile: tile.clone().map(&mut blob), new: *new }
                }
                Op::Voxels { dim, pos, chunk } => WOp::Voxels {
                    dim: *dim,
                    at: (pos.x, pos.y, pos.z),
                    chunk: chunk.as_ref().map(|c| {
                        let mut one = VoxelLayer::default();
                        one.insert(*pos, c.clone());
                        blob(one.encode().into())
                    }),
                },
                Op::Structure { dim, put: p } => WOp::Structure { dim: *dim, put: put(p) },
                Op::Village { dim, put: p } => WOp::Village { dim: *dim, put: put(p) },
                Op::Building { dim, put: p } => WOp::Building { dim: *dim, put: put(p) },
                Op::Wall { dim, put: p } => WOp::Wall { dim: *dim, put: put(p) },
                Op::Area { dim, put: p } => WOp::Area { dim: *dim, put: WPut { id: p.id, value: p.value.as_ref().map(|a| blob(crate::areas::encode(std::slice::from_ref(a)).into())), new: p.new, place: p.place } },
                Op::River { dim, put: p } => WOp::River { dim: *dim, put: WPut { id: p.id, value: p.value.as_ref().map(|r| blob(codec::zstd_compress(&serde_json::to_vec(&**r).unwrap_or_default()).into())), new: p.new, place: p.place } },
                Op::Forest { dim, pos, trees } => WOp::Forest { dim: *dim, at: (pos.x, pos.z), trees: blob(trees_to_bytes(trees).into()) },
            };
            size += weight(&op);
            ops.push(w);
        }
        let manifest = serde_json::to_vec(&Manifest { numbers: self.numbers.clone(), ops }).unwrap_or_default();
        let manifest = codec::zstd_compress(&manifest);
        let mut out = Vec::with_capacity(10 + manifest.len() + size + blobs.len() * 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT.to_le_bytes());
        for b in std::iter::once(&manifest[..]).chain(blobs.iter().map(|b| &b[..])) {
            out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            out.extend_from_slice(b);
        }
        Some(out)
    }
}

/// About how many bytes an op takes in a manifest.
fn weight(op: &Op) -> usize {
    fn value(v: &Value) -> usize {
        match v {
            Value::String(s) => s.len() + 8,
            Value::Array(a) => a.iter().map(value).sum::<usize>() + 8,
            Value::Object(o) => o.iter().map(|(k, v)| k.len() + value(v)).sum::<usize>() + 8,
            _ => 8,
        }
    }
    match op {
        Op::Entry { value: v, .. } | Op::Field { value: v, .. } => value(v),
        Op::Setting { value: v, .. } => v.as_ref().map_or(0, value),
        Op::Structure { put, .. } => put.value.as_ref().map_or(0, |s| s.sections.len() * 64 + s.sections.iter().map(|s| s.blocks.len()).sum::<usize>() + s.pieces.len() * 100 + s.ground.len() * 8 + (s.wild.len() + s.way.len()) * 8 + s.block_entities.iter().map(|b| b.nbt.len() + 30).sum::<usize>() + s.entities.iter().map(|b| b.nbt.len() + 60).sum::<usize>()),
        Op::Village { put, .. } => put.value.as_ref().map_or(0, |v| (v.outline.len() + v.streets.len()) * 12),
        Op::Building { put, .. } => put.value.as_ref().map_or(0, |b| b.cells.len() * 30 + b.model.as_ref().map_or(0, |m| m.blocks.len() * 12)),
        _ => 32,
    }
}

/// Read a message, checked.
pub(super) fn decode(bytes: &[u8]) -> Result<Change, Refused> {
    if bytes.len() > MOST_BYTES {
        return Err(Refused::TooMuch);
    }
    let rest = bytes.strip_prefix(MAGIC).ok_or(Refused::Damaged)?;
    let (version, mut rest) = rest.split_first_chunk::<2>().ok_or(Refused::Damaged)?;
    if u16::from_le_bytes(*version) != FORMAT {
        return Err(Refused::Format);
    }
    let mut parts: Vec<&[u8]> = Vec::new();
    while !rest.is_empty() {
        let (len, after) = rest.split_first_chunk::<4>().ok_or(Refused::Damaged)?;
        let len = u32::from_le_bytes(*len) as usize;
        if len > after.len() || parts.len() > MOST_OPS {
            return Err(Refused::Damaged);
        }
        let (part, after) = after.split_at(len);
        parts.push(part);
        rest = after;
    }
    let (manifest, blobs) = parts.split_first().ok_or(Refused::Damaged)?;
    let manifest: Manifest = serde_json::from_slice(&unpack(manifest, MOST_MANIFEST)?).map_err(|_| Refused::Damaged)?;
    if manifest.ops.len() > MOST_OPS {
        return Err(Refused::TooMuch);
    }
    let blob = |i: u32| blobs.get(i as usize).copied().ok_or(Refused::Damaged);
    let mut read = 0;
    let mut ops = Vec::with_capacity(manifest.ops.len());
    for w in manifest.ops {
        ops.push(match w {
            WOp::Dimension { dim, heights, new, caves } => Op::Dimension { dim, heights, new, caves },
            WOp::Entry { list, at, value, new } => Op::Entry { list, at, value, new },
            WOp::Field { field, value } => Op::Field { field, value },
            WOp::Setting { path, mut value } => Op::Setting { path, value: value.pop() },
            WOp::Level { dim, put } => Op::Level { dim, put: Put { id: put.id, value: put.value.map(Arc::new), new: put.new, place: put.place } },
            WOp::Tile { dim, level, at, cells, tile, new } => {
                let tile = tile.map(blob).transpose()?;
                read += tile.map_or(Some(0), codec::zstd_content_size).ok_or(Refused::Damaged)?;
                if read > MOST_TILES {
                    return Err(Refused::TooMuch);
                }
                Op::Tile { dim, level, pos: TilePos::new(at.0, at.1), cells, tile: tile.map(Blob::from), new }
            }
            WOp::Voxels { dim, at, chunk } => {
                let pos = ChunkPos::new(at.0, at.1, at.2);
                let chunk = match chunk.map(blob).transpose()? {
                    None => None,
                    Some(b) => {
                        unpack(b, 16 << 10)?;
                        Some(VoxelLayer::decode(b).ok().and_then(|l| l.get_shared(pos)).ok_or(Refused::Damaged)?)
                    }
                };
                Op::Voxels { dim, pos, chunk }
            }
            // The paths of whoever sends them are taken out as they leave;
            // of one who does not, here.
            WOp::Structure { dim, put } => Op::Structure { dim, put: clean_as(unput(put), clean::structure) },
            WOp::Village { dim, put } => Op::Village { dim, put: clean_as(unput(put), |v| Arc::new(clean::village(v))) },
            WOp::Building { dim, put } => Op::Building { dim, put: clean_as(unput(put), |b| Arc::new(clean::building(b))) },
            WOp::Wall { dim, put } => Op::Wall { dim, put: unput(put) },
            WOp::Area { dim, put } => Op::Area { dim, put: Put { id: put.id, value: put.value.map(|i| area(blob(i)?)).transpose()?, new: put.new, place: put.place } },
            WOp::River { dim, put } => Op::River { dim, put: Put { id: put.id, value: put.value.map(|i| river(blob(i)?)).transpose()?, new: put.new, place: put.place } },
            WOp::Forest { dim, at, trees } => {
                let raw = unpack(blob(trees)?, 15 << 14)?;
                let (records, rest) = raw.as_chunks::<15>();
                if !rest.is_empty() {
                    return Err(Refused::Damaged);
                }
                let i32_at = |c: &[u8; 15], k: usize| i32::from_le_bytes([c[k], c[k + 1], c[k + 2], c[k + 3]]);
                let trees = records.iter().map(|c| Tree { x: i32_at(c, 0), z: i32_at(c, 4), object: i32_at(c, 8) as u32, layer: u16::from_le_bytes([c[12], c[13]]), turn: c[14] & 3, mirror: c[14] & 4 != 0 }).collect();
                Op::Forest { dim, pos: TilePos::new(at.0, at.1), trees }
            }
        });
    }
    let change = Change { numbers: manifest.numbers, ops };
    match change.ops.par_iter().filter_map(|op| check(op).err()).min_by_key(|e| *e as u8) {
        Some(DropReason::TooMuch) => Err(Refused::TooMuch),
        Some(_) => Err(Refused::Damaged),
        None => Ok(change),
    }
}

/// One area, whose mask is looked at before it is unpacked.
fn area(raw: &[u8]) -> Result<Arc<GraphArea>, Refused> {
    // `GAR1`, the count, the head and its length, then the mask and its.
    let len = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let head = len(8).ok_or(Refused::Damaged)?;
    let at = 12usize.checked_add(head).ok_or(Refused::Damaged)?;
    let mask = len(at).ok_or(Refused::Damaged)?;
    let mask = raw.get(at + 4..).and_then(|r| r.get(..mask)).ok_or(Refused::Damaged)?;
    if !mask.is_empty() {
        match codec::zstd_content_size(mask) {
            Some(n) if n <= MOST_MASK => {}
            _ => return Err(Refused::TooMuch),
        }
    }
    let mut areas = crate::areas::decode(raw).map_err(|_| Refused::Damaged)?;
    if areas.len() != 1 { Err(Refused::Damaged) } else { areas.pop().ok_or(Refused::Damaged) }
}

fn river(raw: &[u8]) -> Result<Arc<Made>, Refused> {
    let river: Made = serde_json::from_slice(&unpack(raw, MOST_RIVER)?).map_err(|_| Refused::Damaged)?;
    Ok(super::clean::river(&Arc::new(river)))
}

type Checked = Result<(), DropReason>;

fn that(ok: bool) -> Checked {
    if ok { Ok(()) } else { Err(DropReason::Damaged) }
}

fn at_most(n: usize, most: usize) -> Checked {
    if n <= most { Ok(()) } else { Err(DropReason::TooMuch) }
}

fn near(x: i32, z: i32) -> bool {
    (-FAR..=FAR).contains(&x) && (-FAR..=FAR).contains(&z)
}

fn block(p: [i32; 3]) -> bool {
    near(p[0], p[2]) && (-HIGH..=HIGH).contains(&p[1])
}

/// Columns that reach no farther across than [`WIDE`].
fn columns(points: impl Iterator<Item = [i32; 2]>) -> Checked {
    let (mut lo, mut hi) = ([i32::MAX; 2], [i32::MIN; 2]);
    let mut n = 0;
    for p in points {
        that(near(p[0], p[1]))?;
        for k in 0..2 {
            (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
        }
        n += 1;
    }
    at_most(n, 1 << 20)?;
    if n > 0 && (0..2).any(|k| hi[k] as i64 - lo[k] as i64 > WIDE) { Err(DropReason::TooMuch) } else { Ok(()) }
}

fn rows(rows: &[[i32; 3]]) -> Checked {
    at_most(rows.len(), 1 << 22)?;
    that(rows.iter().all(|r| near(r[0], r[1]) && (0..=1 << 16).contains(&r[2])))
}

fn tile_near(p: TilePos) -> bool {
    p.x.unsigned_abs() <= (FAR / TILE_SIZE) as u32 && p.z.unsigned_abs() <= (FAR / TILE_SIZE) as u32
}

fn tile(blob: &Blob) -> Checked {
    match codec::zstd_content_size(blob) {
        Some(n) if n <= MOST_TILE => {}
        Some(_) => return Err(DropReason::TooMuch),
        None => return Err(DropReason::Damaged),
    }
    let t = Tile::decode(blob).map_err(|_| DropReason::Damaged)?;
    let mut ok = true;
    for p in std::iter::once(&t.top).chain(&t.bottom) {
        p.for_each_run(|h, _| ok &= h.is_finite() && h.abs() <= HIGH as f32);
    }
    that(ok)
}

fn blocks(palette: &[String]) -> Checked {
    at_most(palette.len(), 1 << 16)?;
    that(palette.iter().all(|b| b.len() <= 2048))
}

/// Whether `raw` is one compound of NBT, whole and not too deep.
fn nbt(raw: &[u8]) -> bool {
    fn take<'a>(raw: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, b) = raw.split_at_checked(n)?;
        *raw = b;
        Some(a)
    }
    fn count(raw: &mut &[u8]) -> Option<usize> {
        let b = take(raw, 4)?;
        usize::try_from(i32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok()
    }
    fn text(raw: &mut &[u8]) -> Option<()> {
        let b = take(raw, 2)?;
        take(raw, u16::from_be_bytes([b[0], b[1]]) as usize).map(|_| ())
    }
    fn value(raw: &mut &[u8], tag: u8, deep: usize) -> Option<()> {
        if deep > 64 {
            return None;
        }
        match tag {
            1 => take(raw, 1).map(|_| ()),
            2 => take(raw, 2).map(|_| ()),
            3 | 5 => take(raw, 4).map(|_| ()),
            4 | 6 => take(raw, 8).map(|_| ()),
            7 | 11 | 12 => {
                let n = count(raw)?.checked_mul(match tag { 7 => 1, 11 => 4, _ => 8 })?;
                take(raw, n).map(|_| ())
            }
            8 => text(raw),
            9 => {
                let tag = take(raw, 1)?[0];
                let n = count(raw)?;
                if tag == 0 { return (n == 0).then_some(()) }
                (0..n).try_for_each(|_| value(raw, tag, deep + 1))
            }
            10 => loop {
                match take(raw, 1)?[0] {
                    0 => return Some(()),
                    tag => {
                        text(raw)?;
                        value(raw, tag, deep + 1)?;
                    }
                }
            },
            _ => None,
        }
    }
    let mut raw = raw;
    raw.len() <= 1 << 22 && take(&mut raw, 1) == Some(&[10][..]) && text(&mut raw).is_some() && value(&mut raw, 10, 0).is_some() && raw.is_empty()
}

fn structure(s: &Structure) -> Checked {
    blocks(&s.palette)?;
    at_most(s.sections.len(), 1 << 20)?;
    let key = |p: [i32; 3]| (p[0], p[2], p[1]);
    that(s.sections.windows(2).all(|w| key(w[0].pos) < key(w[1].pos)))?;
    for sec in &s.sections {
        that(sec.pos.iter().all(|&p| (-FAR / 16..=FAR / 16).contains(&p)) && sec.pos[1].abs() <= HIGH / 16)?;
        that(sec.blocks.iter().all(|&(i, k)| i < 4096 && (k as usize) < s.palette.len()) && sec.blocks.windows(2).all(|w| w[0].0 < w[1].0))?;
    }
    that(block(s.min) && block(s.max) && (0..3).all(|k| s.min[k] <= s.max[k]))?;
    if (0..3).any(|k| s.max[k] as i64 - s.min[k] as i64 > WIDE) {
        return Err(DropReason::TooMuch);
    }
    that(s.block_entities.iter().all(|b| block(b.pos) && nbt(&b.nbt)))?;
    that(s.entities.iter().all(|e| e.pos.iter().all(|p| p.is_finite() && p.abs() <= FAR as f64) && nbt(&e.nbt)))?;
    that(s.pieces.iter().all(|p| block(p.min) && block(p.max) && block(p.origin) && (0..3).all(|k| p.min[k] <= p.max[k])))?;
    that(s.ground.iter().all(|&(x, z, h)| near(x, z) && h.is_finite() && h.abs() <= HIGH as f32))?;
    rows(&s.wild)?;
    rows(&s.way)?;
    at_most(s.wet.len(), 1 << 22)?;
    that(s.wet.iter().all(|&(x, z, _)| near(x, z)) && s.link.is_none_or(|l| l.trips.is_finite()))?;
    s.laid.as_deref().map_or(Ok(()), laid)
}

/// What a path was built with: points on the map, numbers a path can have.
fn laid(l: &crate::path::Laid) -> Checked {
    let on = |p: (f32, f32)| p.0.is_finite() && p.1.is_finite() && p.0.abs() <= FAR as f32 && p.1.abs() <= FAR as f32;
    at_most(l.points.len(), 1 << 14)?;
    at_most(l.walk.len(), 1 << 22)?;
    at_most(l.took.left.len(), 1 << 22)?;
    that(l.points.iter().all(|p| on(p.at) && p.width.is_none_or(|w| (0.0..=crate::path::style::WIDEST).contains(&w)) && p.bend.is_none_or(|b| (0.0..=1.0).contains(&b))))?;
    // (Its curve is a point every half block.)
    that(l.points.windows(2).map(|w| ((w[1].at.0 - w[0].at.0) as f64).hypot((w[1].at.1 - w[0].at.1) as f64)).sum::<f64>() <= WIDE as f64)?;
    let s = &l.spec;
    that([s.edges, s.decoration].iter().all(|v| (0.0..=1.0).contains(v)) && (0.0..=crate::path::style::WIDEST).contains(&s.width) && (0.0..=256.0).contains(&s.banks) && (0.0..=16.0).contains(&s.grade))?;
    at_most(s.works.bridges.len() + s.works.centres.len() + s.works.kept.len() + s.works.heights.len(), 1 << 12)?;
    that(s.works.bridges.iter().map(|b| b.0).chain(s.works.centres.iter().map(|c| c.0)).chain(s.works.kept.iter().map(|k| k.at)).chain(s.works.heights.iter().map(|h| h.0)).all(on))?;
    // (The plants and the trees it took go by the numbers of their own map:
    // what is sent has none.)
    that(l.took.plants.is_empty() && l.took.stacked.is_empty() && l.took.trees.is_empty())?;
    that(l.took.left.iter().all(|h| h.is_finite() && h.abs() <= HIGH as f32))?;
    for lent in &l.took.lent {
        at_most(lent.blocks.len(), 1 << 20)?;
        blocks(&lent.blocks.iter().map(|b| b.1.clone()).collect::<Vec<_>>())?;
        that(lent.blocks.iter().all(|b| block(b.0)) && lent.pieces.iter().all(|p| block(p.min) && block(p.max) && block(p.origin) && (0..3).all(|k| p.min[k] <= p.max[k])))?;
    }
    Ok(())
}

/// Whether `w` can be a wood's name or a mod's, of which blocks are named.
fn wood(w: &Option<String>) -> bool {
    w.as_ref().is_none_or(|w| w.len() <= 64 && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
}

fn found(p: &crate::local_materials::Palette) -> Checked {
    that(wood(&p.wood) && p.timber.is_finite() && p.masonry.is_finite())?;
    p.fashion.as_ref().map_or(Ok(()), |f| that(f.share.is_finite()).and_then(|_| found(&f.palette)))
}

fn village(v: &Village) -> Checked {
    let marks = |m: &crate::settlements::Mark| match &m.shape {
        Shape::Line(p) => columns(p.iter().copied()),
        Shape::Cells { size, cells } => {
            that((1..=1024).contains(size))?;
            columns(cells.iter().map(|c| c.map(|v| v.saturating_mul(*size))))
        }
        Shape::Point(p) => that(near(p[0], p[1])),
    };
    columns(v.outline.iter().chain(&v.streets).copied())?;
    columns(v.frame.iter().flat_map(|f| [f.min, f.max]))?;
    at_most(v.districts.len(), 4096)?;
    for d in &v.districts {
        columns(d.outline.iter().chain(&d.streets).copied())?;
        that(d.density.is_none_or(f32::is_finite))?;
    }
    that(wood(&v.settings.modded))?;
    v.palette.as_ref().map_or(Ok(()), found)?;
    v.marks.iter().try_for_each(marks)
}

fn building(b: &Building) -> Checked {
    that(block(b.origin) && b.cell.iter().all(|c| (1..=64).contains(c)))?;
    at_most(b.cells.len(), 1 << 14)?;
    that(b.cells.iter().all(|c| c.at.iter().all(|v| v.abs() <= 1024)))?;
    that(b.materials.as_ref().is_none_or(|m| wood(&m.wood) && wood(&m.modded)))?;
    if let Some(m) = &b.model {
        blocks(&m.palette)?;
        that(m.size.iter().all(|s| (0..=4096).contains(s)) && m.sunk.abs() <= 4096)?;
        that(m.blocks.iter().all(|b| (0..3).all(|k| (b[k] as i32) < m.size[k]) && (b[3] as usize) < m.palette.len()))?;
        that(m.block_entities.iter().all(|b| block(b.pos) && nbt(&b.nbt)))?;
    }
    Ok(())
}

fn graph_area(a: &GraphArea) -> Checked {
    let corners = |r: &crate::coords::BlockRect| [[r.x0, r.z0], [r.x1, r.z1]];
    match &a.shape {
        AreaShape::Rect(r) | AreaShape::Ellipse(r) => {
            that(r.x0 <= r.x1 && r.z0 <= r.z1)?;
            columns(corners(r).into_iter())?;
        }
        AreaShape::Polygon(p) => {
            that(p.iter().all(|p| p.0.is_finite() && p.1.is_finite()))?;
            columns(p.iter().map(|p| [p.0 as i32, p.1 as i32]))?;
        }
        AreaShape::Mask(m) => {
            that(m.positions().all(tile_near))?;
            columns(m.bounds().iter().flat_map(corners))?;
        }
    }
    at_most(a.border as usize, WIDE as usize)?;
    that(a.base.keys().all(|p| tile_near(*p)))?;
    a.base.values().flatten().try_for_each(tile)
}

fn made(r: &Made) -> Checked {
    for line in [&r.points, &r.course] {
        that(line.iter().all(|p| p.0.is_finite() && p.1.is_finite()))?;
        columns(line.iter().map(|p| [p.0 as i32, p.1 as i32]))?;
    }
    that((0.0..=4096.0).contains(&r.width))?;
    // Another message would have to hold it whole.
    at_most(r.weight(), MOST_BYTES * 3 / 4)?;
    that(r.sound(tile_near, |h| h.is_finite() && h.abs() <= HIGH as f32))
}

/// Whether an entry of a list reads as one and can be used without harm.
fn entry(list: List, value: &Value) -> Checked {
    if list == List::Objects {
        // Looked at before it is unpacked.
        let packed = value.get("blocks").and_then(Value::as_str).and_then(crate::objects::base64::decode).ok_or(DropReason::Damaged)?;
        match codec::zstd_content_size(&packed) {
            Some(n) if n <= MOST_OBJECT => {}
            _ => return Err(DropReason::TooMuch),
        }
        let o: crate::objects::ObjectDef = serde_json::from_value(value.clone()).map_err(|_| DropReason::Damaged)?;
        blocks(&o.palette)?;
        that(o.blocks.len() == o.size.iter().map(|&s| s as usize).product::<usize>() && o.blocks.iter().all(|&b| (b as usize) < o.palette.len().max(1)))?;
        return that((0..3).all(|k| o.anchor[k] <= o.size[k]) && o.canopy.is_finite());
    }
    that(numbers::reads(list, value))
}

/// Whether an op can be put into a map: what it holds is whole, bounded and
/// where a map can be. Its meaning is as free as in a map's file.
pub(super) fn check(op: &Op) -> Checked {
    match op {
        Op::Dimension { heights, caves, .. } => at_most(caves.len(), List::CavesNether.most()).and_then(|_| that(heights.is_none_or(|(lo, hi)| lo < hi && lo >= -4096 && hi <= 4096))),
        Op::Entry { list, value, .. } => entry(*list, value),
        Op::Field { value, .. } => {
            let long = value.as_array().map_or(0, Vec::len);
            at_most(long, 1 << 16)
        }
        Op::Setting { path, value } => {
            that(settings::may(path))?;
            let num = |v: &Value, most: i64| v.as_i64().is_some_and(|n| n.abs() <= most);
            match (path[0].as_str(), value) {
                ("spawn", Some(Value::Array(a))) => that(a.iter().all(|v| num(v, FAR as i64))),
                ("sea_level", Some(v)) => that(num(v, 4096)),
                ("name", Some(v)) => that(v.as_str().is_some_and(|s| s.len() <= 1024)),
                _ => Ok(()),
            }
        }
        Op::Level { put, .. } => that(put.value.as_ref().is_none_or(|l| l.name.len() <= 1024) && put.id < u32::MAX),
        Op::Tile { pos, cells, tile: t, .. } => {
            that(tile_near(*pos))?;
            that(cells.windows(2).all(|w| w[0] < w[1]) && cells.last().is_none_or(|&c| (c as usize) < CELLS * CELLS))?;
            t.as_ref().map_or(Ok(()), tile)
        }
        Op::Voxels { pos, .. } => that(near(pos.x.saturating_mul(16), pos.z.saturating_mul(16)) && pos.y.abs() <= 256),
        Op::Structure { put, .. } => own(put.id, put.value.as_deref().map(|s| s.id)).and_then(|_| put.value.as_deref().map_or(Ok(()), structure)),
        Op::Village { put, .. } => own(put.id, put.value.as_deref().map(|s| s.id)).and_then(|_| put.value.as_deref().map_or(Ok(()), village)),
        Op::Building { put, .. } => own(put.id, put.value.as_deref().map(|s| s.id)).and_then(|_| put.value.as_deref().map_or(Ok(()), building)),
        Op::Wall { put, .. } => own(put.id, put.value.as_deref().map(|s| s.id)).and_then(|_| {
            put.value.as_deref().map_or(Ok(()), |w| {
                that(w.points.iter().all(|p| block(*p)) && (0..=4096).contains(&w.height) && (0..=256).contains(&w.thickness))?;
                columns(w.points.iter().map(|p| [p[0], p[2]]))
            })
        }),
        Op::Area { put, .. } => own(put.id, put.value.as_deref().map(|s| s.id)).and_then(|_| put.value.as_deref().map_or(Ok(()), graph_area)),
        Op::River { put, .. } => own(put.id, put.value.as_deref().map(|s| s.id)).and_then(|_| put.value.as_deref().map_or(Ok(()), made)),
        Op::Forest { pos, trees, .. } => {
            at_most(trees.len(), 1 << 14)?;
            that(tile_near(*pos) && trees.iter().all(|t| TilePos::containing(t.x, t.z) == *pos))
        }
    }
}

/// An element says the number it is put under.
fn own(id: u32, value: Option<u32>) -> Checked {
    that(id < u32::MAX && value.is_none_or(|v| v == id))
}
