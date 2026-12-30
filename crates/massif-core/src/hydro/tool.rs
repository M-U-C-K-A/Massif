//! Rivers of the River tool: planned on a level through the points they
//! are given, laid on it, and kept as objects of the map: their points and
//! settings, and the ground they replaced, so that they can be taken up
//! again or taken away.

use super::course::{self, P};
use super::lay::{Bed, lay};
use super::network::{self, End, Search, Way};
use super::shape::{Net, lay_out};
use super::{DRY, Lake, Relief, Soil, Style};
use crate::coords::{BlockRect, TILE_SIZE, TilePos, local_index};
use crate::history::Edit;
use crate::level::Level;
use crate::tile::NO_FLUID;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The most samples the land around a river is looked at with.
const MOST: usize = 3_000_000;

/// How a river of the tool is made.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Its width at its source and where it ends, in blocks.
    pub source: f32,
    pub width: f32,
    pub depth: f32,
    pub bends: f32,
    pub valley: f32,
    pub braids: f32,
    pub delta: f32,
    /// How many rivers join it: 0 none, 1 many.
    pub tributaries: f32,
    pub seed: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { source: 5.0, width: 16.0, depth: 5.0, bends: 0.6, valley: 0.4, braids: 0.2, delta: 0.0, tributaries: 0.0, seed: 1 }
    }
}

/// The land of a level around some points.
pub(super) struct Land {
    pub(super) w: usize,
    pub(super) d: usize,
    pub(super) x0: i32,
    pub(super) z0: i32,
    pub(super) step: i32,
    pub(super) h: Vec<f32>,
    pub(super) water: Vec<f32>,
}

impl Land {
    pub(super) fn relief(&self) -> Relief<'_> {
        // The middle of the blocks each sample stands for.
        let half = 0.5 * self.step as f32;
        Relief { w: self.w, d: self.d, x0: self.x0 as f32 + half, z0: self.z0 as f32 + half, step: self.step as f32, h: &self.h, water: &self.water }
    }

    /// The land in `rect`, a sample every `step` blocks.
    pub(super) fn read(level: &Level, rect: BlockRect, step: i32) -> Self {
        let (w, d) = (((rect.x1 - rect.x0) as usize).div_ceil(step as usize), ((rect.z1 - rect.z0) as usize).div_ceil(step as usize));
        let (mut h, mut water) = (vec![f32::NAN; w * d], vec![f32::NAN; w * d]);
        let mid = (step - 1) / 2;
        h.par_chunks_mut(w).zip(water.par_chunks_mut(w)).enumerate().for_each(|(j, (h, water))| {
            let z = rect.z0 + j as i32 * step + mid;
            let mut i = 0;
            while i < w {
                let pos = TilePos::containing(rect.x0 + i as i32 * step + mid, z);
                let view = level.view(pos);
                while i < w {
                    let x = rect.x0 + i as i32 * step + mid;
                    if TilePos::containing(x, z) != pos {
                        break;
                    }
                    if let Some(t) = &view {
                        let k = local_index(x, z);
                        h[i] = t.top.get(k);
                        let f = t.fluid.get(k);
                        if f != NO_FLUID {
                            water[i] = f as f32;
                        }
                    }
                    i += 1;
                }
            }
        });
        Self { w, d, x0: rect.x0, z0: rect.z0, step, h, water }
    }
}

fn around(points: &[P], by: f32) -> BlockRect {
    let (mut a, mut b, mut c, mut d) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in points {
        (a, b, c, d) = (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1));
    }
    BlockRect::new((a - by).floor() as i32, (b - by).floor() as i32, (c + by).ceil() as i32 + 1, (d + by).ceil() as i32 + 1)
}

/// The way of a river, before it is made natural.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Course {
    /// From its source, a point every block or so.
    pub found: Vec<P>,
    /// The places in `found` it must pass, and how much wider or narrower
    /// than its settings say it is at each.
    pub pins: Vec<usize>,
    pub wide: Vec<f32>,
    pub to_sea: bool,
    /// It ends on dry land: in a pond.
    pub pond: bool,
    /// The hollows it fills: their columns, and the level they spill at.
    pub lakes: Vec<(Vec<(i32, i32)>, f32)>,
}

/// Lay out the river that runs along `course` over the land of `level`, the
/// sea at `sea`. `None` if `stop` said so.
pub fn plan(level: &Level, course: &Course, sea: f32, set: &Settings, stop: &dyn Fn() -> bool) -> Option<Net> {
    let Course { found, pins, to_sea, .. } = course;
    if found.len() < 3 {
        return Some(Net::default());
    }
    let joined = set.tributaries > 0.01;
    let rect = around(found, 5.0 * set.width + if joined { 420.0 } else { 100.0 });
    let area = (rect.x1 - rect.x0) as f64 * (rect.z1 - rect.z0) as f64;
    let step = ((area / MOST as f64).sqrt().ceil() as i32).max(1);
    let land = Land::read(level, rect, step);
    let relief = land.relief();
    let style = Style { width: set.width, depth: set.depth, bends: set.bends, valley: set.valley, braids: set.braids, delta: set.delta, sea: Some(sea), seed: set.seed, ..Style::default() };
    let total = super::course::length(found).max(1.0);
    // It widens as it runs on, whatever it is told it may come to: a brook
    // of a hundred blocks is no great river. Nor is it wide for its length.
    let run_of = |s: f32| set.source + (set.width - set.source).max(0.0) * s / (s + 60.0 * set.source.max(2.0));
    let most = (total / 14.0).max(3.0);
    // Between two pins, as much wider as by how near each is.
    let wider = |k: usize| -> f32 {
        let at = |j: usize| course.wide.get(j).copied().unwrap_or(1.0).clamp(0.25, 4.0);
        match pins.partition_point(|p| *p <= k) {
            0 => 1.0,
            j if j == pins.len() => at(j - 1),
            j => super::mix(at(j - 1), at(j), super::ease(pins[j - 1] as f32, pins[j].max(pins[j - 1] + 1) as f32, k as f32)),
        }
    };
    let mut s = 0.0;
    let widths: Vec<f32> = found
        .iter()
        .enumerate()
        .map(|(k, p)| {
            if k > 0 {
                s += super::course::dist(found[k - 1], *p);
            }
            run_of(s).min(most) * wider(k)
        })
        .collect();
    let widest = widths.iter().copied().fold(1.0f32, f32::max);
    // (Water goes as the square of the width.)
    let flow = widths.iter().map(|w| (w / widest).powi(2)).collect();
    let style = Style { width: widest, depth: set.depth * (widest / set.width.max(1.0)).powf(0.6).min(1.5), ..style };
    let main = Way { line: found.clone(), flow, end: if *to_sea { End::Sea } else if course.pond { End::Pond } else { End::Edge }, pins: pins.clone() };
    let mut ways = vec![main];
    if joined {
        ways.extend(joining(&relief, found, sea, set, stop)?);
    }
    let lakes = course.lakes.iter().filter_map(|(cells, level)| Lake::of(cells, level.floor() as i16)).collect();
    lay_out(&relief, &ways, lakes, &style, true, stop)
}

/// The rivers that would join one along `found`, by the land around it.
fn joining(land: &Relief, found: &[P], sea: f32, set: &Settings, stop: &dyn Fn() -> bool) -> Option<Vec<Way>> {
    // Looked for coarsely, the river itself a trench everything near runs
    // into.
    let by = (4.0 / land.step).round().max(1.0) as usize;
    let (w, d, step) = (land.w / by, land.d / by, land.step * by as f32);
    let mut h: Vec<f32> = (0..w * d).map(|c| land.h[(c / w) * by * land.w + (c % w) * by]).collect();
    let low = h.iter().copied().filter(|v| !v.is_nan()).fold(f32::MAX, f32::min);
    let mut trench = vec![false; w * d];
    let (line, _) = course::resample(found, &[], step);
    for (k, p) in line.iter().enumerate() {
        let (i, j) = (((p.0 - land.x0) / step).round() as i32, ((p.1 - land.z0) / step).round() as i32);
        for (a, b) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)] {
            let (i, j) = (i + a, j + b);
            if i >= 0 && j >= 0 && i < w as i32 && j < d as i32 {
                let c = j as usize * w + i as usize;
                trench[c] = true;
                h[c] = low.min(sea) - 100.0 - k as f32 * 0.01;
            }
        }
    }
    let coarse = Relief { w, d, x0: land.x0, z0: land.z0, step, h: &h, water: &[] };
    let least = 60_000.0 * 10f32.powf(-1.3 * (set.tributaries - 0.5));
    // The trench is the "sea" they run to.
    let what = Search { least, share: 0.0, lake_depth: f32::INFINITY, lake_most: 0.0, sea: Some(low.min(sea) - 50.0) };
    let (ways, _) = network::trace(&coarse, &what, stop)?;
    let most = ways.iter().filter(|w| w.end == End::Sea).filter_map(|w| w.flow.last()).fold(1.0f32, |a, b| a.max(*b));
    // What reaches it, with what joins that.
    let mut place: Vec<Option<u32>> = Vec::new();
    let mut out: Vec<Way> = Vec::new();
    for mut way in ways {
        let end = match way.end {
            End::Sea => Some(0),
            End::Joins(p) => place[p as usize],
            End::Edge | End::Pond => None,
        };
        // Not those of the sea, nor from under water.
        let start = way.line[0];
        let ok = end.is_some() && land.at(start.0, start.1).is_some_and(|h| h > sea + 1.0) && land.wet(start.0, start.1).is_none();
        place.push(ok.then_some(out.len() as u32 + 1));
        if !ok {
            continue;
        }
        way.end = End::Joins(end.expect("checked"));
        for f in &mut way.flow {
            // At most 0.6 of the width of the river it joins.
            *f = 0.36 * (*f / most);
        }
        out.push(way);
    }
    Some(out)
}

/// What the ground of rivers is painted with: a terrain and a biome by
/// number (`None`: left as they are).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paint {
    /// By [`Soil`].
    pub soils: [Option<u16>; 6],
    pub biome: Option<u16>,
    /// The biome where its water is frozen.
    pub frozen: Option<u16>,
    pub water: bool,
    /// The covers that are snow, by number, and whether they freeze water:
    /// they stay on its banks, and its water freezes under them.
    pub snow: Vec<(u16, bool)>,
}

/// A column a river changed, as it was and as it was left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Was {
    at: u16,
    top: [f32; 2],
    fluid: [i16; 2],
    terrain: [u16; 2],
    biome: [u16; 2],
    cover: u16,
    objects: u16,
    understory: u16,
}

const WAS_BYTES: usize = 28;

impl Was {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.at.to_le_bytes());
        for v in self.top {
            out.extend(v.to_le_bytes());
        }
        for v in self.fluid {
            out.extend(v.to_le_bytes());
        }
        for v in [self.terrain[0], self.terrain[1], self.biome[0], self.biome[1], self.cover, self.objects, self.understory] {
            out.extend(v.to_le_bytes());
        }
    }

    fn read(b: &[u8]) -> Self {
        let u = |k: usize| u16::from_le_bytes([b[k], b[k + 1]]);
        let f = |k: usize| f32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
        Self { at: u(0), top: [f(2), f(6)], fluid: [u(10) as i16, u(12) as i16], terrain: [u(14), u(16)], biome: [u(18), u(20)], cover: u(22), objects: u(24), understory: u(26) }
    }
}

/// The most bytes of the ground a river replaced: nine million columns.
const MOST_BEFORE: usize = 256 << 20;

/// The ground a river replaced, packed, tile by tile.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Before(Vec<u8>);

impl Before {
    fn pack(tiles: &[(TilePos, Vec<Was>)]) -> Self {
        let mut raw = Vec::new();
        for (pos, was) in tiles {
            raw.extend(pos.x.to_le_bytes());
            raw.extend(pos.z.to_le_bytes());
            raw.extend((was.len() as u32).to_le_bytes());
            for w in was {
                w.write(&mut raw);
            }
        }
        Self(zstd::encode_all(&raw[..], 6).unwrap_or_default())
    }

    /// What it unpacks to; `None` past [`MOST_BEFORE`], however little it
    /// takes packed.
    fn raw(&self) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut raw = Vec::new();
        zstd::stream::read::Decoder::with_buffer(&self.0[..]).ok()?.take(MOST_BEFORE as u64 + 1).read_to_end(&mut raw).ok()?;
        (raw.len() <= MOST_BEFORE).then_some(raw)
    }

    fn unpack(&self) -> Option<HashMap<TilePos, Vec<Was>>> {
        if self.0.is_empty() {
            return Some(HashMap::new());
        }
        let raw = self.raw()?;
        let mut out = HashMap::new();
        let mut k = 0;
        while k + 12 <= raw.len() {
            let i = |k: usize| i32::from_le_bytes([raw[k], raw[k + 1], raw[k + 2], raw[k + 3]]);
            let (pos, n) = (TilePos::new(i(k), i(k + 4)), i(k + 8) as usize);
            k += 12;
            let end = k.checked_add(n.checked_mul(WAS_BYTES)?)?;
            let part = raw.get(k..end)?;
            out.insert(pos, part.as_chunks::<WAS_BYTES>().0.iter().map(|b| Was::read(b)).filter(|w| (w.at as usize) < (TILE_SIZE * TILE_SIZE) as usize).collect());
            k = end;
        }
        Some(out)
    }
}

/// A river made with the tool, an object of the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub id: u32,
    /// The points it was given, from its source; `open`: it was let run on
    /// from the last.
    pub points: Vec<P>,
    pub open: bool,
    /// The tool's settings it was made with, as the tool keeps them.
    pub settings: serde_json::Value,
    /// Where it runs, for showing and finding it: a point every few blocks.
    pub course: Vec<P>,
    /// The widest it is, in blocks.
    pub width: f32,
    /// The structure of what grows and lies along it (see [`super::dress`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dress: Option<u32>,
    #[serde(with = "packed")]
    before: Before,
}

/// Bytes in the map's metadata, as base 64.
mod packed {
    use super::Before;
    use serde::{Deserialize, Deserializer, Serializer};

    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(b: &[u8]) -> String {
        let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
        for c in b.chunks(3) {
            let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for k in 0..=c.len() {
                s.push(DIGITS[(v >> (18 - 6 * k)) as usize & 63] as char);
            }
        }
        s
    }

    pub fn decode(s: &str) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(s.len() / 4 * 3);
        for c in s.as_bytes().chunks(4) {
            let mut v = 0u32;
            for (k, d) in c.iter().enumerate() {
                let n = match d {
                    b'A'..=b'Z' => d - b'A',
                    b'a'..=b'z' => d - b'a' + 26,
                    b'0'..=b'9' => d - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return None,
                };
                v |= (n as u32) << (18 - 6 * k);
            }
            out.extend(&v.to_be_bytes()[1..c.len().max(1)]);
        }
        Some(out)
    }

    pub fn serialize<S: Serializer>(b: &Before, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(&b.0))
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Before, D::Error> {
        decode(&String::deserialize(d)?).map(Before).ok_or_else(|| serde::de::Error::custom("a river's ground is damaged"))
    }
}

/// The rivers of a dimension.
pub type Rivers = Vec<Arc<Made>>;

/// A list whose numbers the ground a river replaced holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plane {
    Terrain,
    Biome,
    Cover,
    /// Those of trees and plants.
    Objects,
}

impl Made {
    /// How many bytes the ground it replaced takes, packed.
    pub(crate) fn weight(&self) -> usize {
        self.before.0.len()
    }

    /// Whether the ground it replaced reads, whole, each tile and height
    /// being one `tile` and `height` take.
    pub(crate) fn sound(&self, tile: impl Fn(TilePos) -> bool, height: impl Fn(f32) -> bool) -> bool {
        if self.before.0.is_empty() {
            return true;
        }
        let Some(raw) = self.before.raw() else { return false };
        let mut rest = &raw[..];
        while let Some((head, after)) = rest.split_first_chunk::<12>() {
            let i = |k: usize| i32::from_le_bytes([head[k], head[k + 1], head[k + 2], head[k + 3]]);
            let part = usize::try_from(i(8)).ok().and_then(|n| after.split_at_checked(n.checked_mul(WAS_BYTES)?));
            let Some((part, after)) = part else { return false };
            if !tile(TilePos::new(i(0), i(4))) || !part.as_chunks::<WAS_BYTES>().0.iter().map(|b| Was::read(b)).all(|w| (w.at as usize) < (TILE_SIZE * TILE_SIZE) as usize && w.top.iter().all(|&h| height(h))) {
                return false;
            }
            rest = after;
        }
        rest.is_empty()
    }

    /// The same river with the numbers `to` gives for those its ground
    /// holds; `None` when they are all the same.
    pub(crate) fn renumbered(&self, to: impl Fn(Plane, u16) -> u16) -> Option<Made> {
        let mut other = false;
        let mut tiles: Vec<(TilePos, Vec<Was>)> = self.before.unpack()?.into_iter().collect();
        for w in tiles.iter_mut().flat_map(|t| &mut t.1) {
            let [a, b] = &mut w.terrain;
            let [c, d] = &mut w.biome;
            for (plane, v) in [(Plane::Terrain, a), (Plane::Terrain, b), (Plane::Biome, c), (Plane::Biome, d), (Plane::Cover, &mut w.cover), (Plane::Objects, &mut w.objects), (Plane::Objects, &mut w.understory)] {
                let new = to(plane, *v);
                other |= new != *v;
                *v = new;
            }
        }
        if !other {
            return None;
        }
        tiles.sort_unstable_by_key(|t| (t.0.z, t.0.x));
        Some(Made { before: Before::pack(&tiles), ..self.clone() })
    }

    /// How far a place is from its course, in blocks.
    pub fn distance(&self, p: P) -> f32 {
        self.course
            .windows(2)
            .map(|w| {
                let (a, b) = (w[0], w[1]);
                let (ux, uz) = (b.0 - a.0, b.1 - a.1);
                let t = (((p.0 - a.0) * ux + (p.1 - a.1) * uz) / (ux * ux + uz * uz).max(1e-6)).clamp(0.0, 1.0);
                (p.0 - a.0 - t * ux).hypot(p.1 - a.1 - t * uz)
            })
            .fold(f32::MAX, f32::min)
    }
}

/// Lay a river planned with [`plan`] on the level `edit` works on, and keep
/// it as an object. What stood in its way (trees, plants) goes.
pub fn build(edit: &mut Edit, net: &Net, points: Vec<P>, open: bool, settings: serde_json::Value, paint: &Paint) -> Option<Arc<Made>> {
    let main = net.rivers.first()?;
    let bed = Bed::new(net);
    let knots: Vec<P> = net.rivers.iter().flat_map(|r| r.knots.iter().map(|k| (k.x, k.z))).collect();
    let widest = net.rivers.iter().flat_map(|r| r.knots.iter()).map(|k| k.half).fold(0.0f32, f32::max);
    let rect = around(&knots, 6.0 * widest + 80.0);
    let tiles: Vec<TilePos> = rect
        .tiles()
        .filter(|t| {
            let r = t.rect();
            edit.level().contains(*t) && bed.touches(r.x0 as f32, r.z0 as f32, r.x1 as f32, r.z1 as f32)
        })
        .collect();
    // Worked out on the land as it is, before any of it changes.
    let level = edit.level();
    let laid: HashMap<TilePos, Vec<super::lay::Column>> = tiles
        .par_iter()
        .map(|&t| {
            let r = t.rect();
            let land = Land::read(level, BlockRect::new(r.x0 - 2, r.z0 - 2, r.x1 + 2, r.z1 + 2), 1);
            let mut cols = lay(&bed, &land.relief(), (2, 2, TILE_SIZE as usize, TILE_SIZE as usize));
            // (Off the map there is no land to change.)
            for (k, c) in cols.iter_mut().enumerate() {
                // As finely as tiles keep heights.
                c.h = (c.h * 256.0).round() / 256.0;
                if c.h.is_nan() {
                    c.h = land.h[(k / TILE_SIZE as usize + 2) * land.w + k % TILE_SIZE as usize + 2];
                }
            }
            (t, cols)
        })
        .collect();
    let kept = Mutex::new(Vec::new());
    edit.par_tiles(tiles, rect_of_tiles(&laid), false, |pos, _, tile| {
        let Some(cols) = laid.get(&pos) else { return };
        let r = pos.rect();
        let mut was = Vec::new();
        for (k, c) in cols.iter().enumerate() {
            let (x, z) = (r.x0 + (k as i32) % TILE_SIZE, r.z0 + (k as i32) / TILE_SIZE);
            was.extend(put(tile, local_index(x, z), c, paint));
        }
        if !was.is_empty() {
            tile.compact();
            kept.lock().unwrap_or_else(|e| e.into_inner()).push((pos, was));
        }
    });
    let mut kept = kept.into_inner().unwrap_or_else(|e| e.into_inner());
    kept.sort_unstable_by_key(|t| (t.0.z, t.0.x));
    let id = edit.dim().next_river_id();
    let course = main.knots.iter().step_by(3).chain(main.knots.last()).map(|k| (k.x, k.z)).collect();
    let made = Arc::new(Made { id, points, open, settings, course, width: 2.0 * widest, dress: None, before: Before::pack(&kept) });
    edit.rivers_mut().push(made.clone());
    Some(made)
}

/// Column `i` of a tile as a river leaves it, and what it was; `None` where
/// nothing changes.
pub(super) fn put(tile: &mut crate::tile::Tile, i: usize, c: &super::lay::Column, paint: &Paint) -> Option<Was> {
    let (top, fluid, terrain, biome) = (tile.top.get(i), tile.fluid.get(i), tile.terrain.get(i), tile.biome.get(i));
    let wet = c.water != DRY && paint.water;
    let to = paint.soils[c.soil as usize].unwrap_or(terrain);
    let snow = paint.snow.iter().find(|s| s.0 == tile.cover.get(i));
    let ice = wet && !c.falls && snow.is_some_and(|s| s.1);
    let moved = (c.h - top).abs() > 1e-3;
    if !moved && !wet && c.soil == Soil::Kept {
        return None;
    }
    let mut w = Was { at: i as u16, top: [top, c.h], fluid: [fluid, fluid], terrain: [terrain, to], biome: [biome, biome], cover: tile.cover.get(i), objects: tile.objects.get(i), understory: tile.understory.get(i) };
    if moved {
        tile.top.set(i, c.h);
    }
    if wet {
        tile.fluid.set(i, c.water);
        w.fluid[1] = c.water;
        if let Some(b) = paint.frozen.filter(|_| ice).or(paint.biome) {
            tile.biome.set(i, b);
            w.biome[1] = b;
        }
    } else if fluid != NO_FLUID && fluid as f32 <= c.h {
        // Ground raised over old water.
        tile.fluid.set(i, NO_FLUID);
        w.fluid[1] = NO_FLUID;
    }
    if to != terrain {
        tile.terrain.set(i, to);
    }
    if wet || (c.h - top).abs() > 0.6 || c.soil != Soil::Kept {
        if if wet { !ice } else { snow.is_none() } {
            tile.cover.set(i, 0);
        }
        tile.objects.set(i, 0);
        tile.understory.set(i, 0);
    }
    Some(w)
}

fn rect_of_tiles(laid: &HashMap<TilePos, Vec<super::lay::Column>>) -> BlockRect {
    let mut r = BlockRect::new(i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for t in laid.keys() {
        let q = t.rect();
        r = BlockRect::new(r.x0.min(q.x0), r.z0.min(q.z0), r.x1.max(q.x1), r.z1.max(q.z1));
    }
    r
}

/// Take river `id` away: the ground, the water and the plants are again
/// what they were before it, with what was sculpted since kept: ground
/// raised or lowered over it stays so by as much, and what was painted or
/// planted over it stays. False when there is no such river.
pub fn remove(edit: &mut Edit, id: u32) -> bool {
    let Some(k) = edit.dim().rivers.iter().position(|r| r.id == id) else { return false };
    let made = edit.dim().rivers[k].clone();
    let Some(before) = made.before.unpack() else { return false };
    let tiles: Vec<TilePos> = before.keys().copied().collect();
    if !tiles.is_empty() {
        let mut rect = tiles[0].rect();
        for t in &tiles {
            let q = t.rect();
            rect = BlockRect::new(rect.x0.min(q.x0), rect.z0.min(q.z0), rect.x1.max(q.x1), rect.z1.max(q.z1));
        }
        edit.par_tiles(tiles, rect, false, |pos, _, tile| {
            let Some(was) = before.get(&pos) else { return };
            for w in was {
                let i = w.at as usize;
                let now = tile.top.get(i);
                tile.top.set(i, if (now - w.top[1]).abs() < 1e-3 { w.top[0] } else { w.top[0] + now - w.top[1] });
                if tile.fluid.get(i) == w.fluid[1] {
                    tile.fluid.set(i, w.fluid[0]);
                }
                if tile.terrain.get(i) == w.terrain[1] {
                    tile.terrain.set(i, w.terrain[0]);
                }
                if tile.biome.get(i) == w.biome[1] {
                    tile.biome.set(i, w.biome[0]);
                }
                for (plane, v) in [(&mut tile.cover, w.cover), (&mut tile.objects, w.objects), (&mut tile.understory, w.understory)] {
                    if plane.get(i) == 0 {
                        plane.set(i, v);
                    }
                }
            }
            tile.compact();
        });
    }
    if let Some(id) = made.dress
        && let Some(n) = edit.dim().structures.iter().position(|s| s.id == id && s.is_river())
    {
        edit.structures_mut().remove(n);
    }
    edit.rivers_mut().remove(k);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;
    use crate::tile::Tile;
    use crate::world::{Dimension, DimensionKind, World, WorldMeta};

    fn world() -> World {
        let noise = crate::noise::Noise::new(4);
        let mut world = World::new(WorldMeta::default());
        let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
        for pos in BlockRect::new(0, 0, 512, 512).tiles() {
            let mut t = Tile::ground(0.0, 3, NO_FLUID);
            let r = pos.rect();
            for z in r.z0..r.z1 {
                for x in r.x0..r.x1 {
                    let i = local_index(x, z);
                    let h = 58.0 + x as f32 * 0.09 + ((z - 256) as f32 * 0.09).powi(2) * 0.05 + 6.0 * noise.fbm(x as f64 / 80.0, z as f64 / 80.0, 3, 2.0, 0.5) as f32;
                    let h = (h * 256.0).round() / 256.0;
                    t.top.set(i, h);
                    if h < 62.5 {
                        t.fluid.set(i, 63);
                    }
                    t.objects.set(i, 2);
                }
            }
            t.compact();
            dim.ground_mut().insert(pos, t);
        }
        world.dims = vec![dim];
        world
    }

    fn all(w: &World) -> Vec<(u32, i16, u16, u16, u16)> {
        let l = w.dims[0].ground();
        BlockRect::new(0, 0, 512, 512)
            .tiles()
            .flat_map(|p| {
                let t = l.view(p).unwrap();
                (0..crate::coords::TILE_AREA).map(|i| (t.top.get(i).to_bits(), t.fluid.get(i), t.terrain.get(i), t.biome.get(i), t.objects.get(i))).collect::<Vec<_>>()
            })
            .collect()
    }

    fn river(w: &mut World, h: &mut History, set: &Settings) -> u32 {
        let found: Vec<P> = (0..400).map(|k| (460.0 - k as f32, 256.0 + (k as f32 / 40.0).sin() * 14.0)).collect();
        let course = Course { found: found.clone(), to_sea: true, ..Course::default() };
        let net = plan(w.dims[0].ground(), &course, 63.0, set, &|| false).unwrap();
        h.begin("River", 0);
        let paint = Paint { soils: [None, Some(7), Some(8), Some(9), Some(10), Some(11)], biome: Some(5), frozen: Some(6), water: true, snow: vec![(3, true), (4, false)] };
        let id = build(&mut h.edit(w, 0), &net, vec![found[0], found[399]], false, serde_json::json!({"width": 12}), &paint).unwrap().id;
        h.commit();
        id
    }

    #[test]
    fn a_river_taken_away_leaves_the_land_as_it_was() {
        let (mut w, mut h) = (world(), History::new(8));
        let before = all(&w);
        let id = river(&mut w, &mut h, &Settings { width: 12.0, tributaries: 0.8, ..Settings::default() });
        let with = all(&w);
        assert!(with.iter().zip(&before).filter(|(a, b)| a != b).count() > 3000);
        h.begin("Remove", 0);
        assert!(remove(&mut h.edit(&mut w, 0), id));
        h.commit();
        assert!(all(&w) == before && w.dims[0].rivers.is_empty());
        h.undo(&mut w);
        assert!(all(&w) == with && w.dims[0].rivers.len() == 1);
        h.undo(&mut w);
        assert!(all(&w) == before && w.dims[0].rivers.is_empty());
    }

    /// In frost, a river is frozen but where it falls, and its banks keep
    /// their snow; without it no cover is left where it was dug.
    #[test]
    fn a_river_freezes_in_frost_and_its_banks_keep_their_snow() {
        for (cover, freezes) in [(3, true), (4, false), (5, false)] {
            let (mut w, mut h) = (world(), History::new(8));
            h.begin("Snow", 0);
            for pos in BlockRect::new(0, 0, 512, 512).tiles() {
                let mut e = h.edit(&mut w, 0);
                let t = e.tile_mut(pos).unwrap();
                (0..crate::coords::TILE_AREA).for_each(|i| t.cover.set(i, cover));
            }
            h.commit();
            let before = world();
            river(&mut w, &mut h, &Settings { width: 12.0, ..Settings::default() });
            let (l, was) = (w.dims[0].ground(), before.dims[0].ground());
            let at = |x: i32, z: i32| {
                let (p, i) = (TilePos::containing(x, z), local_index(x, z));
                let (t, b) = (l.view(p).unwrap(), was.view(p).unwrap());
                (t.fluid.get(i), t.cover.get(i), t.biome.get(i), (t.top.get(i) - b.top.get(i)).abs() > 0.7, b.fluid.get(i))
            };
            let (mut ice, mut open, mut still, mut banks) = (0, 0, 0, 0);
            for (x, z) in (3..509).flat_map(|x| (3..509).map(move |z| (x, z))) {
                let (water, c, biome, dug, old) = at(x, z);
                if old != NO_FLUID {
                    continue;
                }
                if water == NO_FLUID {
                    if dug {
                        assert_eq!(c, if cover == 5 { 0 } else { cover }, "a bank at {x}, {z}");
                        banks += 1;
                    }
                } else if c != 0 {
                    assert!(freezes && biome == 6, "ice at {x}, {z}");
                    ice += 1;
                } else {
                    assert_eq!(biome, 5);
                    open += 1;
                    still += (-2..=2).all(|v| (-2..=2).all(|u| [NO_FLUID, water].contains(&at(x + u, z + v).0))) as usize;
                }
            }
            assert!(banks > 500 && open > 0 && (ice > 1000) == freezes, "{cover}: {ice} of ice, {open} open, {banks} of banks");
            assert!(!freezes || still * 100 < ice, "{still} of {open} open where nothing falls, {ice} of ice");
        }
    }

    #[test]
    fn what_was_sculpted_over_it_stays() {
        let (mut w, mut h) = (world(), History::new(8));
        let id = river(&mut w, &mut h, &Settings::default());
        let at = w.dims[0].rivers[0].course[20];
        let (x, z) = (at.0 as i32, at.1 as i32);
        let (pos, i) = (TilePos::containing(x, z), local_index(x, z));
        let first = world().dims[0].ground().view(pos).unwrap().top.get(i);
        h.begin("Raise", 0);
        {
            let mut e = h.edit(&mut w, 0);
            let t = e.tile_mut(pos).unwrap();
            let v = t.top.get(i);
            t.top.set(i, v + 9.0);
        }
        h.commit();
        h.begin("Remove", 0);
        remove(&mut h.edit(&mut w, 0), id);
        h.commit();
        assert!((w.dims[0].ground().view(pos).unwrap().top.get(i) - first - 9.0).abs() < 0.01);
    }

    #[test]
    fn a_river_is_saved_whole() {
        let (mut w, mut h) = (world(), History::new(8));
        river(&mut w, &mut h, &Settings::default());
        let r = &w.dims[0].rivers[0];
        let back: Made = serde_json::from_str(&serde_json::to_string(&**r).unwrap()).unwrap();
        assert_eq!(back, **r);
        assert!(back.before.unpack().is_some_and(|b| !b.is_empty()));
        for n in 0..7u8 {
            let b: Vec<u8> = (0..n).map(|k| k.wrapping_mul(77)).collect();
            assert_eq!(packed::decode(&packed::encode(&b)), Some(b));
        }
    }
}
