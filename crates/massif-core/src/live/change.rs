//! What a change does to a map, element by element ([`Op`]): worked out
//! from the map before and after it ([`diff`]) and put into another copy
//! ([`apply`]).
//!
//! An op says what its element *is* after the change, never how it got
//! there, so that of two changes to one element the later one, in the order
//! all copies share, is what every copy holds. An op on what is not there
//! any more (removed by a change ordered before) does nothing, and says so
//! ([`Dropped`]).

use super::numbers::{self, Field, Key, List, Numbers, Ring, Table};
use super::{clean, settings};
use crate::areas::GraphArea;
use crate::caves::{CaveDef, CaveLayers};
use crate::coords::TilePos;
use crate::forest::Tree;
use crate::hydro::tool::Made;
use crate::level::{Blob, Level, LevelId, LevelKind};
use crate::settlements::{Building, Village, Wall};
use crate::structures::Structure;
use crate::tile::Tile;
use crate::voxel::{ChunkPos, VoxelChunk};
use crate::world::{Dimension, DimensionKind, World};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Cells of 4 × 4 columns along a tile's side.
pub const CELLS: usize = 32;

/// Where an element goes in its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    First,
    After(u32),
    Last,
}

/// An element of a list whose elements have a number of their own (a
/// structure, a village, a building…): what it is now, or `None` for
/// removed.
#[derive(Debug, Clone, PartialEq)]
pub struct Put<T> {
    pub id: u32,
    pub value: Option<Arc<T>>,
    /// It was not there before.
    pub new: bool,
    /// Where it goes; `None`: where it is.
    pub place: Option<Place>,
}

/// A level but for its tiles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelInfo {
    pub name: String,
    pub kind: LevelKind,
    pub visible: bool,
}

/// What a change does to one element of the map.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// A dimension's lowest and highest heights; `None`: the dimension is
    /// removed. One added comes with its cave layers, numbered as they are.
    Dimension { dim: DimensionKind, heights: Option<(i32, i32)>, new: bool, caves: Vec<CaveDef> },
    /// Entry `at` (by its author's numbers) of a list.
    Entry { list: List, at: u32, value: Value, new: bool },
    Field { field: Field, value: Value },
    /// A setting of the map, by its path in the settings; `None`: back to
    /// what a map has without it.
    Setting { path: Vec<String>, value: Option<Value> },
    Level { dim: DimensionKind, put: Put<LevelInfo> },
    /// The cells (`z * CELLS + x`) of a tile, sorted; none named: the whole
    /// tile. `None`: the tile is removed.
    Tile { dim: DimensionKind, level: LevelId, pos: TilePos, cells: Vec<u16>, tile: Option<Blob>, new: bool },
    Voxels { dim: DimensionKind, pos: ChunkPos, chunk: Option<Arc<VoxelChunk>> },
    Structure { dim: DimensionKind, put: Put<Structure> },
    Village { dim: DimensionKind, put: Put<Village> },
    Building { dim: DimensionKind, put: Put<Building> },
    Wall { dim: DimensionKind, put: Put<Wall> },
    Area { dim: DimensionKind, put: Put<GraphArea> },
    /// A river made with the River tool; its ground is in the tiles.
    River { dim: DimensionKind, put: Put<Made> },
    /// The trees of Forest nodes standing in a tile.
    Forest { dim: DimensionKind, pos: TilePos, trees: Vec<Tree> },
}

impl Op {
    /// The dimension it is in.
    pub fn dimension(&self) -> Option<DimensionKind> {
        match self {
            Op::Dimension { dim, .. } | Op::Level { dim, .. } | Op::Tile { dim, .. } | Op::Voxels { dim, .. } | Op::Structure { dim, .. } | Op::Village { dim, .. } | Op::Building { dim, .. } | Op::Wall { dim, .. } | Op::Area { dim, .. } | Op::River { dim, .. } | Op::Forest { dim, .. } => Some(*dim),
            Op::Entry { list, .. } => list.dimension(),
            Op::Field { .. } | Op::Setting { .. } => None,
        }
    }
}

/// One person's change, as every copy of the map takes it in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Change {
    pub numbers: Numbers,
    pub ops: Vec<Op>,
}

/// A part of the map an op is about, by the numbers of the map it was put
/// in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Spot {
    Dimensions,
    Entry(List, u32),
    Field(Field),
    Settings,
    Levels(DimensionKind),
    Tile(DimensionKind, LevelId, TilePos),
    Voxels(DimensionKind, ChunkPos),
    Structures(DimensionKind),
    Settlements(DimensionKind),
    Areas(DimensionKind),
    Rivers(DimensionKind),
    Forest(DimensionKind, TilePos),
}

impl Spot {
    /// The dimension it is in.
    pub fn dimension(&self) -> Option<DimensionKind> {
        match self {
            Spot::Dimensions | Spot::Field(_) | Spot::Settings => None,
            // Its cave layers are a list of its own.
            Spot::Entry(list, _) => list.dimension(),
            Spot::Levels(d) | Spot::Tile(d, ..) | Spot::Voxels(d, _) | Spot::Structures(d) | Spot::Settlements(d) | Spot::Areas(d) | Spot::Rivers(d) | Spot::Forest(d, _) => Some(*d),
        }
    }
}

/// Why a part of a change was left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropReason {
    /// What it changes was removed by someone, before it in the order.
    Gone,
    /// Another has its number.
    Taken,
    /// The map cannot hold as much, or so far away.
    TooMuch,
    /// It does not read.
    Damaged,
    /// One only looks on.
    NotYours,
    /// The host did not take it.
    Refused,
    /// Another changed it since: it is not undone.
    Changed,
}

/// A part of a change left out: what it was about (in English: "a tile",
/// "the building “Inn”"), and why.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Dropped {
    pub what: String,
    pub why: DropReason,
}

/// What putting a change into a map did.
#[derive(Debug, Default)]
pub struct Applied {
    pub spots: HashSet<Spot>,
    pub dropped: Vec<Dropped>,
    /// Entries were added to the lists.
    pub added: bool,
}

/// What an element with a number is called in a message.
pub(super) trait Named {
    fn named(&self) -> String;
}

impl Named for LevelInfo {
    fn named(&self) -> String {
        format!("the level “{}”", self.name)
    }
}

impl Named for Structure {
    fn named(&self) -> String {
        format!("the structure “{}”", self.name)
    }
}

impl Named for Village {
    fn named(&self) -> String {
        format!("the village “{}”", self.name)
    }
}

impl Named for Building {
    fn named(&self) -> String {
        if self.name.is_empty() { "a building".into() } else { format!("the building “{}”", self.name) }
    }
}

impl Named for Wall {
    fn named(&self) -> String {
        "a wall".into()
    }
}

impl Named for GraphArea {
    fn named(&self) -> String {
        format!("the area “{}”", self.name)
    }
}

impl Named for Made {
    fn named(&self) -> String {
        "a river".into()
    }
}

#[allow(private_bounds)]
impl<T: Named> Put<T> {
    fn named(&self) -> String {
        self.value.as_ref().map_or_else(|| "an element".into(), |v| v.named())
    }
}

/// The settlements' own: they stand in three lists of one value.
fn dimension(w: &mut World, kind: DimensionKind) -> Option<&mut Dimension> {
    w.dims.iter_mut().find(|d| d.kind == kind)
}

pub(super) fn dimension_of(w: &World, kind: DimensionKind) -> Option<&Dimension> {
    w.dims.iter().find(|d| d.kind == kind)
}

// ----------------------------------------------------------- comparing --

/// A change and what takes it back.
#[derive(Debug, Default)]
pub(super) struct Both {
    pub(super) there: Vec<Op>,
    pub(super) back: Vec<Op>,
}

impl Both {
    fn add(&mut self, there: Op, back: Op) {
        self.there.push(there);
        self.back.push(back);
    }
}

/// The elements of a list told apart by number, before and after: what puts
/// each change there, and what puts it back.
fn list<T: PartialEq>(before: &[(u32, Arc<T>)], after: &[(u32, Arc<T>)]) -> (Vec<Put<T>>, Vec<Put<T>>) {
    let at = |l: &[(u32, Arc<T>)]| l.iter().enumerate().map(|(i, x)| (x.0, i)).collect::<HashMap<u32, usize>>();
    let (was, now) = (at(before), at(after));
    // Those in both, in the order they have now: what keeps to the longest
    // run of the old order stays, the others were moved.
    let kept: Vec<usize> = after.iter().filter_map(|x| was.get(&x.0).copied()).collect();
    let stays: HashSet<usize> = longest_rising(&kept).into_iter().collect();
    let place = |l: &[(u32, Arc<T>)], i: usize, known: &HashMap<u32, usize>| {
        if l[i..].iter().all(|x| !known.contains_key(&x.0)) {
            Place::Last
        } else if i == 0 {
            Place::First
        } else {
            Place::After(l[i - 1].0)
        }
    };
    let (mut there, mut back) = (Vec::new(), Vec::new());
    for (i, (id, old)) in before.iter().enumerate() {
        match now.get(id) {
            None => {
                there.push(Put { id: *id, value: None, new: false, place: None });
                back.push(Put { id: *id, value: Some(old.clone()), new: true, place: Some(place(before, i, &now)) });
            }
            Some(&k) => {
                let new = &after[k].1;
                let moved = !stays.contains(&i);
                if moved || !(Arc::ptr_eq(old, new) || old == new) {
                    back.push(Put { id: *id, value: Some(old.clone()), new: false, place: moved.then(|| place(before, i, &HashMap::new())).map(|p| exact(p, before, i)) });
                }
            }
        }
    }
    for (k, (id, new)) in after.iter().enumerate() {
        match was.get(id) {
            None => {
                there.push(Put { id: *id, value: Some(new.clone()), new: true, place: Some(place(after, k, &was)) });
                back.push(Put { id: *id, value: None, new: false, place: None });
            }
            Some(&i) => {
                let old = &before[i].1;
                let moved = !stays.contains(&i);
                if moved || !(Arc::ptr_eq(old, new) || old == new) {
                    there.push(Put { id: *id, value: Some(new.clone()), new: false, place: moved.then(|| exact(Place::Last, after, k)) });
                }
            }
        }
    }
    (there, back)
}

/// The place after the element before it.
fn exact<T>(_: Place, l: &[(u32, Arc<T>)], i: usize) -> Place {
    if i == 0 { Place::First } else { Place::After(l[i - 1].0) }
}

/// The values of the longest rising run (not of neighbours) of `v`.
fn longest_rising(v: &[usize]) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new();
    let mut from: Vec<Option<usize>> = vec![None; v.len()];
    for i in 0..v.len() {
        let k = ends.partition_point(|&e| v[e] < v[i]);
        from[i] = k.checked_sub(1).map(|p| ends[p]);
        if k == ends.len() { ends.push(i) } else { ends[k] = i }
    }
    let mut out = Vec::new();
    let mut at = ends.last().copied();
    while let Some(i) = at {
        out.push(v[i]);
        at = from[i];
    }
    out
}

pub(super) fn info(l: &Level) -> LevelInfo {
    LevelInfo { name: l.name.clone(), kind: l.kind, visible: l.visible }
}

/// The cells that differ between two tiles.
pub(super) fn changed_cells(a: &Tile, b: &Tile) -> Vec<u16> {
    (0..CELLS * CELLS).filter(|&i| !a.cell_eq(b, i % CELLS, i / CELLS)).map(|i| i as u16).collect()
}

/// `from`'s cells `cells` put into `tile`, a run along a row at once
/// (copy_columns compacts the tile each time).
pub(super) fn take_cells(tile: &mut Tile, from: &Tile, cells: &[u16]) {
    let mut k = 0;
    while k < cells.len() {
        let first = cells[k] as usize;
        let mut n = 1;
        while k + n < cells.len() && cells[k + n] as usize == first + n && (first + n) / CELLS == first / CELLS {
            n += 1;
        }
        let (cx, cz) = (first % CELLS, first / CELLS);
        tile.copy_columns(from, (cx * 4, (cx + n) * 4), (cz * 4, cz * 4 + 4));
        k += n;
    }
}

/// Where to look for changes: what each level and the sculpted chunks were
/// told of since the last look (`None`: compare all).
#[derive(Debug, Default)]
pub(super) struct Hints {
    pub(super) tiles: HashMap<(DimensionKind, LevelId), HashSet<TilePos>>,
    pub(super) voxels: HashMap<DimensionKind, HashSet<ChunkPos>>,
    /// What stood in the map when `last` was made of it.
    pub(super) seen: Vec<Seen>,
}

/// What a dimension held besides its ground when it was last looked at: what
/// is still there as it was needs no comparing.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    kind: DimensionKind,
    structures: Vec<Arc<Structure>>,
    areas: Vec<Arc<GraphArea>>,
    rivers: Vec<Arc<Made>>,
    settlements: Arc<crate::settlements::Settlements>,
    forest: Arc<crate::forest::Forest>,
    levels: Vec<(LevelId, String, bool)>,
}

fn all_same<T>(a: &[Arc<T>], b: &[Arc<T>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
}

impl Seen {
    pub(super) fn of(d: &Dimension) -> Seen {
        Seen { kind: d.kind, structures: d.structures.clone(), areas: d.areas.clone(), rivers: d.rivers.clone(), settlements: d.settlements.clone(), forest: d.forest.clone(), levels: d.levels.iter().map(|l| (l.id, l.name.clone(), l.visible)).collect() }
    }

    /// Whether `d` holds the very same.
    pub(super) fn is(&self, d: &Dimension) -> bool {
        self.kind == d.kind
            && all_same(&self.structures, &d.structures)
            && all_same(&self.areas, &d.areas)
            && all_same(&self.rivers, &d.rivers)
            && Arc::ptr_eq(&self.settlements, &d.settlements)
            && Arc::ptr_eq(&self.forest, &d.forest)
            && self.levels.len() == d.levels.len()
            && self.levels.iter().zip(&d.levels).all(|(a, b)| a.0 == b.id && a.1 == b.name && a.2 == b.visible)
    }
}

/// What changed from `last` (cold) to `now`, whose changed tiles are
/// encoded (see [`Level::encode_blobs`]) and whose lists are as long at
/// least.
pub(super) fn diff(last: &World, now: &World, hints: &Hints) -> Both {
    let mut out = Both::default();
    for was in &last.dims {
        if dimension_of(now, was.kind).is_none() {
            out.add(Op::Dimension { dim: was.kind, heights: None, new: false, caves: Vec::new() }, Op::Dimension { dim: was.kind, heights: Some((was.min_y, was.max_y)), new: true, caves: was.caves.to_vec() });
        }
    }
    for dim in &now.dims {
        let heights = Some((dim.min_y, dim.max_y));
        match dimension_of(last, dim.kind) {
            None => out.add(Op::Dimension { dim: dim.kind, heights, new: true, caves: dim.caves.to_vec() }, Op::Dimension { dim: dim.kind, heights: None, new: false, caves: Vec::new() }),
            Some(was) if (was.min_y, was.max_y) != (dim.min_y, dim.max_y) => out.add(Op::Dimension { dim: dim.kind, heights, new: false, caves: Vec::new() }, Op::Dimension { dim: dim.kind, heights: Some((was.min_y, was.max_y)), new: false, caves: Vec::new() }),
            _ => {}
        }
    }
    for list in List::ALL {
        if list.dimension().is_some_and(|k| dimension_of(last, k).is_none()) {
            continue;
        }
        let had = numbers::len(last, list);
        for i in 0..numbers::len(now, list) {
            if i < had && numbers::same(last, now, list, i) {
                continue;
            }
            let Some(value) = numbers::get(now, list, i) else { continue };
            let back = if i < had { numbers::get(last, list, i) } else { removed(list, &value) };
            let at = i as u32;
            if let Some(value) = back {
                out.back.push(Op::Entry { list, at, value, new: false });
            }
            out.there.push(Op::Entry { list, at, value, new: i >= had });
        }
    }
    for field in Field::ALL {
        if !field.same(&last.registry, &now.registry) {
            out.add(Op::Field { field, value: field.get(&now.registry) }, Op::Field { field, value: field.get(&last.registry) });
        }
    }
    if last.meta != now.meta {
        for (path, was, is) in settings::diff(&last.meta, &now.meta) {
            out.add(Op::Setting { path: path.clone(), value: is }, Op::Setting { path, value: was });
        }
    }
    let empty = Dimension::new(DimensionKind::Overworld, 0, 1);
    for dim in &now.dims {
        let new = dimension_of(last, dim.kind).is_none();
        dimension_diff(dimension_of(last, dim.kind).unwrap_or(&empty), dim, new, hints, &mut out);
    }
    // A dimension removed comes back whole.
    for was in last.dims.iter().filter(|d| dimension_of(now, d.kind).is_none()) {
        let mut whole = Both::default();
        dimension_diff(&empty, was, true, &Hints::default(), &mut whole);
        out.back.extend(whole.there);
    }
    out
}

/// An entry taken back: marked removed, where it can be.
fn removed(list: List, value: &Value) -> Option<Value> {
    let mut value = value.clone();
    if !list.has_removed() {
        return None;
    }
    value.as_object_mut()?.insert("removed".into(), Value::Bool(true));
    Some(value)
}

fn dimension_diff(was: &Dimension, now: &Dimension, new: bool, hints: &Hints, out: &mut Both) {
    // Every part of a dimension is named: one added later does not compile
    // until it is carried. The part of the map one selects is one's own.
    let Dimension { kind, min_y: _, max_y: _, levels, voxels, selection: _, caves: _, structures, areas, rivers, settlements, forest, next_level_id: _, span: _ } = now;
    let dim = *kind;
    fn puts<T: PartialEq>(before: &[(u32, Arc<T>)], after: &[(u32, Arc<T>)], op: impl Fn(Put<T>) -> Op, out: &mut Both) {
        let (there, back) = list(before, after);
        out.there.extend(there.into_iter().map(&op));
        out.back.extend(back.into_iter().map(&op));
    }
    let infos = |d: &Dimension| d.levels.iter().map(|l| (l.id.0, Arc::new(info(l)))).collect::<Vec<_>>();
    puts(&infos(was), &infos(now), |put| Op::Level { dim, put }, out);
    for level in levels {
        let old = was.levels.iter().find(|l| l.id == level.id && !new);
        let hint = hints.tiles.get(&(dim, level.id)).filter(|_| old.is_some());
        tiles_diff(dim, old, level, hint, out);
    }
    // The tiles of a level removed come back with it.
    for level in was.levels.iter().filter(|l| !now.levels.iter().any(|n| n.id == l.id)) {
        let mut tiles: Vec<TilePos> = level.positions().collect();
        tiles.sort_unstable();
        out.back.extend(tiles.into_iter().filter_map(|pos| Some(Op::Tile { dim, level: level.id, pos, cells: Vec::new(), tile: Some(level.cached_blob(pos)?), new: true })));
    }
    let look: HashSet<ChunkPos> = match hints.voxels.get(&dim) {
        Some(set) if !new => set.clone(),
        _ => voxels.iter().map(|c| c.0).chain(was.voxels.iter().map(|c| c.0)).collect(),
    };
    let mut look: Vec<ChunkPos> = look.into_iter().collect();
    look.sort_unstable();
    for pos in look {
        let (a, b) = (was.voxels.get_shared(pos), voxels.get_shared(pos));
        let same = match (&a, &b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            out.add(Op::Voxels { dim, pos, chunk: b }, Op::Voxels { dim, pos, chunk: a });
        }
    }
    let seen = hints.seen.iter().find(|s| s.kind == dim && !new);
    if !seen.is_some_and(|s| all_same(&s.structures, structures)) {
        // Those that did not change since are as `was` has them.
        let known: HashSet<*const Structure> = seen.iter().flat_map(|s| &s.structures).map(Arc::as_ptr).collect();
        let before: HashMap<u32, &Arc<Structure>> = was.structures.iter().map(|s| (s.id, s)).collect();
        let old: Vec<_> = was.structures.iter().map(|s| (s.id, s.clone())).collect();
        let is: Vec<_> = structures.iter().map(|s| (s.id, before.get(&s.id).filter(|_| known.contains(&Arc::as_ptr(s))).map_or_else(|| clean::structure(s), |b| (*b).clone()))).collect();
        puts(&old, &is, |put| Op::Structure { dim, put }, out);
    }
    if !Arc::ptr_eq(&was.settlements, settlements) && !seen.is_some_and(|s| Arc::ptr_eq(&s.settlements, settlements)) {
        let crate::settlements::Settlements { villages, buildings, walls, next_id: _, span: _ } = &**settlements;
        let old = &was.settlements;
        fn ids<T: Clone>(l: &[T], id: impl Fn(&T) -> u32) -> Vec<(u32, Arc<T>)> {
            l.iter().map(|x| (id(x), Arc::new(x.clone()))).collect()
        }
        let villages: Vec<Village> = villages.iter().map(clean::village).collect();
        puts(&ids(&old.villages, |v| v.id), &ids(&villages, |v| v.id), |put| Op::Village { dim, put }, out);
        let buildings: Vec<Building> = buildings.iter().map(clean::building).collect();
        puts(&ids(&old.buildings, |v| v.id), &ids(&buildings, |v| v.id), |put| Op::Building { dim, put }, out);
        puts(&ids(&old.walls, |v| v.id), &ids(walls, |v| v.id), |put| Op::Wall { dim, put }, out);
    }
    if !all_same(&was.areas, areas) && !seen.is_some_and(|s| all_same(&s.areas, areas)) {
        let ids = |l: &[Arc<GraphArea>]| l.iter().map(|a| (a.id, a.clone())).collect::<Vec<_>>();
        puts(&ids(&was.areas), &ids(areas), |put| Op::Area { dim, put }, out);
    }
    if !seen.is_some_and(|s| all_same(&s.rivers, rivers)) {
        let known: HashSet<*const Made> = seen.iter().flat_map(|s| &s.rivers).map(Arc::as_ptr).collect();
        let before: HashMap<u32, &Arc<Made>> = was.rivers.iter().map(|r| (r.id, r)).collect();
        let old: Vec<_> = was.rivers.iter().map(|r| (r.id, r.clone())).collect();
        let is: Vec<_> = rivers.iter().map(|r| (r.id, before.get(&r.id).filter(|_| known.contains(&Arc::as_ptr(r))).map_or_else(|| clean::river(r), |b| (*b).clone()))).collect();
        puts(&old, &is, |put| Op::River { dim, put }, out);
    }
    if !Arc::ptr_eq(&was.forest, forest) && !seen.is_some_and(|s| Arc::ptr_eq(&s.forest, forest)) {
        let mut tiles: Vec<TilePos> = was.forest.tiles().chain(forest.tiles()).collect();
        tiles.sort_unstable();
        tiles.dedup();
        for pos in tiles {
            let (a, b) = (was.forest.in_tile(pos), forest.in_tile(pos));
            if a != b {
                out.add(Op::Forest { dim, pos, trees: b.to_vec() }, Op::Forest { dim, pos, trees: a.to_vec() });
            }
        }
    }
}

fn tiles_diff(dim: DimensionKind, old: Option<&Level>, now: &Level, hint: Option<&HashSet<TilePos>>, out: &mut Both) {
    use rayon::prelude::*;
    let mut tiles: Vec<TilePos> = match hint {
        Some(set) => set.iter().copied().collect(),
        None => now.positions().chain(old.into_iter().flat_map(Level::positions).filter(|p| !now.contains(*p))).collect(),
    };
    tiles.sort_unstable_by_key(|p| (p.z, p.x));
    let level = now.id;
    let ops: Vec<(Op, Op)> = tiles
        .into_par_iter()
        .filter_map(|pos| {
            let (a, b) = (old.and_then(|l| l.cached_blob(pos)), now.cached_blob(pos).or_else(|| now.view(pos).map(|t| t.encode().into())));
            let cells = match (&a, &b) {
                (None, None) => return None,
                (Some(x), Some(y)) if crate::versions::same_blob(x, y) => return None,
                (Some(x), Some(y)) => match (Tile::decode(x), Tile::decode(y)) {
                    (Ok(x), Ok(y)) if x == y => return None,
                    (Ok(x), Ok(y)) => match changed_cells(&x, &y) {
                        // The same columns, written otherwise.
                        same if same.is_empty() => return None,
                        cells => cells,
                    },
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let op = |tile: Option<Blob>, new: bool| Op::Tile { dim, level, pos, cells: cells.clone(), tile, new };
            Some((op(b.clone(), a.is_none()), op(a, b.is_none())))
        })
        .collect();
    for (there, back) in ops {
        out.add(there, back);
    }
}

// ------------------------------------------------------------- applying --

/// The farthest apart two tiles of a map can come to be by others' changes,
/// in tiles, and the most tiles a level can come to hold.
pub const MOST_ACROSS: i64 = 2048;
pub const MOST_TILES: usize = 1 << 20;
/// The most levels a dimension can come to hold by others' changes, and the
/// most elements each of its lists (structures, buildings…).
pub const MOST_LEVELS: usize = 256;
pub const MOST_ELEMENTS: usize = 1 << 18;

/// Put `change` into `world`, whose lists stand as `ring` says. With
/// `only`, what of it is about those spots alone. The same change put into
/// the same map gives the same map, on every computer.
pub(super) fn apply(world: &mut World, ring: &mut Ring, change: &Change, only: Option<&HashSet<Spot>>) -> Applied {
    let mut out = Applied::default();
    let mut table = Table::new(&change.numbers, ring);
    let mut meta: Vec<(&Vec<String>, Option<Value>)> = Vec::new();
    let mut settled: HashMap<DimensionKind, crate::settlements::Settlements> = HashMap::new();
    for op in &change.ops {
        let Some(spot) = spot_of(op, &table, change, ring) else {
            if !matches!(op, Op::Entry { new: true, .. }) {
                out.dropped.push(Dropped { what: name_of(op), why: DropReason::Gone });
                continue;
            }
            // An entry this copy has not: added.
            if let Op::Entry { list, at, value, .. } = op
                && only.is_none()
            {
                match add_entry(world, ring, &table, change.numbers.key(*list, *at), *list, value) {
                    Ok((i, new)) => {
                        out.added |= new;
                        out.spots.insert(Spot::Entry(*list, i));
                        table = Table::new(&change.numbers, ring);
                    }
                    Err(why) => out.dropped.push(Dropped { what: name_of(op), why }),
                }
            }
            continue;
        };
        if only.is_some_and(|o| !o.contains(&spot)) {
            continue;
        }
        let done = match op {
            Op::Dimension { dim, heights, new, caves } => put_dimension(world, *dim, *heights, *new).map(|made| {
                if made {
                    // The layers of the one before are named no more.
                    ring.drop_list(List::caves(*dim));
                    table = Table::new(&change.numbers, ring);
                }
                if let Some(d) = dimension(world, *dim).filter(|_| *new) {
                    d.caves = CaveLayers::new(caves.clone());
                }
            }),
            Op::Entry { list, value, new, .. } => match spot {
                // Added already: what is put again of a change ordered
                // later is as it was added, unless changed since.
                Spot::Entry(..) if *new => Ok(()),
                Spot::Entry(_, i) => table.entry(*list, value).filter(|v| numbers::put(world, *list, i as usize, v)).map(|_| ()).ok_or(DropReason::Damaged),
                _ => Ok(()),
            },
            Op::Field { field, value } => table.field(*field, value).filter(|v| field.put(&mut world.registry, v)).map(|_| ()).ok_or(DropReason::Damaged),
            Op::Setting { path, value } => {
                meta.push((path, value.as_ref().map(|v| table.setting(path, v))));
                Ok(())
            }
            Op::Level { dim, put } => put_level(world, *dim, put),
            Op::Tile { dim, level, pos, cells, tile, new } => put_tile(world, *dim, *level, *pos, cells, tile.as_ref(), *new, &table),
            Op::Voxels { dim, pos, chunk } => match dimension(world, *dim) {
                None => Err(DropReason::Gone),
                Some(d) if chunk.is_some() && d.voxels.len() >= MOST_ELEMENTS && d.voxels.get(*pos).is_none() => Err(DropReason::TooMuch),
                Some(d) => {
                    d.voxels.restore(*pos, chunk.as_ref().map(|c| table.chunk(c)));
                    Ok(())
                }
            },
            Op::Structure { dim, put } => dimension(world, *dim).ok_or(DropReason::Gone).and_then(|d| put_in(&mut d.structures, put, |s| s.id)),
            Op::Area { dim, put } => match put.value.as_ref().map(|a| area_read(a, &table)).transpose() {
                Ok(value) => dimension(world, *dim).ok_or(DropReason::Gone).and_then(|d| put_in(&mut d.areas, &Put { value, ..put.clone() }, |a| a.id)),
                Err(why) => Err(why),
            },
            Op::River { dim, put } => dimension(world, *dim).ok_or(DropReason::Gone).and_then(|d| put_in(&mut d.rivers, &Put { value: put.value.as_ref().map(|r| table.river(r)), ..put.clone() }, |r| r.id)),
            Op::Village { dim, put } => settlements(world, &mut settled, *dim).and_then(|s| put_value(&mut s.villages, put, |v| v.id)),
            Op::Building { dim, put } => settlements(world, &mut settled, *dim).and_then(|s| put_value(&mut s.buildings, put, |v| v.id)),
            Op::Wall { dim, put } => settlements(world, &mut settled, *dim).and_then(|s| put_value(&mut s.walls, put, |v| v.id)),
            Op::Forest { dim, pos, trees } => match dimension(world, *dim) {
                None => Err(DropReason::Gone),
                Some(d) => {
                    Arc::make_mut(&mut d.forest).set_tile(*pos, trees.iter().filter_map(|t| table.tree(*t)).collect());
                    Ok(())
                }
            },
        };
        match done {
            Ok(()) => {
                out.spots.insert(spot);
            }
            Err(why) => out.dropped.push(Dropped { what: name_of(op), why }),
        }
    }
    for (dim, s) in settled {
        if let Some(d) = dimension(world, dim)
            && *d.settlements != s
        {
            d.settlements = Arc::new(s);
        }
    }
    if !meta.is_empty() {
        for path in settings::apply(&mut world.meta, &meta) {
            out.dropped.push(Dropped { what: format!("the setting “{}”", path.join(" ▸ ")), why: DropReason::Gone });
        }
    }
    out
}

/// What an op is called in a message.
pub(super) fn name_of(op: &Op) -> String {
    match op {
        Op::Dimension { dim, .. } => format!("the dimension {}", dim.label()),
        Op::Entry { list, value, .. } => match value.get("name").or_else(|| value.get("state")).and_then(Value::as_str) {
            Some(name) if !name.is_empty() => format!("the {} “{name}”", list.label()),
            _ => format!("the {} of the map", list.label()),
        },
        Op::Field { .. } => "the order of the lists".into(),
        Op::Setting { path, .. } => format!("the setting “{}”", path.join(" ▸ ")),
        Op::Level { put, .. } => put.named(),
        Op::Tile { .. } => "part of the ground".into(),
        Op::Voxels { .. } => "sculpted ground".into(),
        Op::Structure { put, .. } => put.named(),
        Op::Village { put, .. } => put.named(),
        Op::Building { put, .. } => put.named(),
        Op::Wall { put, .. } => put.named(),
        Op::Area { put, .. } => put.named(),
        Op::River { put, .. } => put.value.as_ref().map_or_else(|| "a river".into(), |r| r.named()),
        Op::Forest { .. } => "the trees of a forest".into(),
    }
}

/// The part of the map an op is about; `None` for an entry the map has not.
fn spot_of(op: &Op, table: &Table, change: &Change, ring: &Ring) -> Option<Spot> {
    Some(match op {
        Op::Dimension { .. } => Spot::Dimensions,
        Op::Entry { list, at, new, .. } => match new {
            true => Spot::Entry(*list, ring.at(*list, change.numbers.key(*list, *at)?)?),
            false => Spot::Entry(*list, table.at(*list, *at)?),
        },
        Op::Field { field, .. } => Spot::Field(*field),
        Op::Setting { .. } => Spot::Settings,
        Op::Level { dim, .. } => Spot::Levels(*dim),
        Op::Tile { dim, level, pos, .. } => Spot::Tile(*dim, *level, *pos),
        Op::Voxels { dim, pos, .. } => Spot::Voxels(*dim, *pos),
        Op::Structure { dim, .. } => Spot::Structures(*dim),
        Op::Village { dim, .. } | Op::Building { dim, .. } | Op::Wall { dim, .. } => Spot::Settlements(*dim),
        Op::Area { dim, .. } => Spot::Areas(*dim),
        Op::River { dim, .. } => Spot::Rivers(*dim),
        Op::Forest { dim, pos, .. } => Spot::Forest(*dim, *pos),
    })
}

/// The spots of a change in a map whose lists stand as `ring` says.
pub(super) fn spots(change: &Change, ring: &Ring) -> HashSet<Spot> {
    let table = Table::new(&change.numbers, ring);
    change.ops.iter().filter_map(|op| spot_of(op, &table, change, ring)).collect()
}

fn add_entry(world: &mut World, ring: &mut Ring, table: &Table, key: Option<Key>, list: List, value: &Value) -> Result<(u32, bool), DropReason> {
    let key = key.ok_or(DropReason::Damaged)?;
    let value = table.entry(list, value).ok_or(DropReason::Damaged)?;
    if let Some(i) = numbers::already(world, list, &value) {
        ring.add(list, key, i as u32);
        return Ok((i as u32, false));
    }
    let i = numbers::len(world, list);
    if i >= list.most() {
        return Err(DropReason::TooMuch);
    }
    if !numbers::put(world, list, i, &value) {
        return Err(DropReason::Damaged);
    }
    ring.add(list, key, i as u32);
    Ok((i as u32, true))
}

/// Whether the dimension was made or removed.
fn put_dimension(world: &mut World, kind: DimensionKind, heights: Option<(i32, i32)>, new: bool) -> Result<bool, DropReason> {
    let at = world.dims.iter().position(|d| d.kind == kind);
    match (at, heights) {
        // The first dimension is the map's.
        (Some(i), None) if i > 0 => {
            world.dims.remove(i);
            Ok(true)
        }
        (Some(_), Some(_)) if new => Err(DropReason::Taken),
        (Some(i), Some((lo, hi))) => {
            (world.dims[i].min_y, world.dims[i].max_y) = (lo, hi);
            Ok(false)
        }
        (None, Some((lo, hi))) if new => {
            world.dims.push(Dimension::new(kind, lo, hi));
            Ok(true)
        }
        _ => Err(DropReason::Gone),
    }
}

fn put_level(world: &mut World, dim: DimensionKind, put: &Put<LevelInfo>) -> Result<(), DropReason> {
    let d = dimension(world, dim).ok_or(DropReason::Gone)?;
    let at = d.levels.iter().position(|l| l.id.0 == put.id);
    let Some(value) = &put.value else {
        // The ground is always there.
        let i = at.filter(|&i| i > 0).ok_or(DropReason::Gone)?;
        d.levels.remove(i);
        return Ok(());
    };
    let mut level = match at {
        Some(_) if put.new => return Err(DropReason::Taken),
        Some(i) => {
            let l = &mut d.levels[i];
            if l.kind != value.kind {
                return Err(DropReason::Damaged);
            }
            (l.name, l.visible) = (value.name.clone(), value.visible);
            if put.place.is_none() || i == 0 {
                return Ok(());
            }
            d.levels.remove(i)
        }
        None if !put.new => return Err(DropReason::Gone),
        None if !value.kind.has_bottom() => return Err(DropReason::Taken),
        None if d.levels.len() >= MOST_LEVELS => return Err(DropReason::TooMuch),
        None => Level::new(LevelId(put.id), value.name.clone(), value.kind),
    };
    level.visible = value.visible;
    // The ground stays first.
    let i = index_of(put.place, d.levels.len(), |id| d.levels.iter().position(|l| l.id.0 == id)).max(1);
    d.levels.insert(i, level);
    d.levels_changed();
    Ok(())
}

/// Where a place is in a list of `len` elements.
fn index_of(place: Option<Place>, len: usize, find: impl Fn(u32) -> Option<usize>) -> usize {
    match place {
        Some(Place::First) => 0,
        Some(Place::After(id)) => find(id).map_or(len, |i| i + 1),
        Some(Place::Last) | None => len,
    }
}

fn put_in<T>(list: &mut Vec<Arc<T>>, put: &Put<T>, id: impl Fn(&T) -> u32) -> Result<(), DropReason> {
    let at = list.iter().position(|x| id(x) == put.id);
    let Some(value) = &put.value else {
        list.remove(at.ok_or(DropReason::Gone)?);
        return Ok(());
    };
    match at {
        Some(_) if put.new => return Err(DropReason::Taken),
        Some(i) if put.place.is_none() => {
            list[i] = value.clone();
            return Ok(());
        }
        Some(i) => {
            list.remove(i);
        }
        None if !put.new => return Err(DropReason::Gone),
        None if list.len() >= MOST_ELEMENTS => return Err(DropReason::TooMuch),
        None => {}
    }
    let i = index_of(put.place, list.len(), |n| list.iter().position(|x| id(x) == n));
    list.insert(i, value.clone());
    Ok(())
}

fn put_value<T: Clone>(list: &mut Vec<T>, put: &Put<T>, id: impl Fn(&T) -> u32) -> Result<(), DropReason> {
    let at = list.iter().position(|x| id(x) == put.id);
    let Some(value) = &put.value else {
        list.remove(at.ok_or(DropReason::Gone)?);
        return Ok(());
    };
    match at {
        Some(_) if put.new => return Err(DropReason::Taken),
        Some(i) if put.place.is_none() => {
            list[i] = (**value).clone();
            return Ok(());
        }
        Some(i) => {
            list.remove(i);
        }
        None if !put.new => return Err(DropReason::Gone),
        None if list.len() >= MOST_ELEMENTS => return Err(DropReason::TooMuch),
        None => {}
    }
    let i = index_of(put.place, list.len(), |n| list.iter().position(|x| id(x) == n));
    list.insert(i, (**value).clone());
    Ok(())
}

/// The settlements of a dimension being changed: copied once for a change.
fn settlements<'a>(world: &mut World, settled: &'a mut HashMap<DimensionKind, crate::settlements::Settlements>, dim: DimensionKind) -> Result<&'a mut crate::settlements::Settlements, DropReason> {
    let d = dimension(world, dim).ok_or(DropReason::Gone)?;
    Ok(settled.entry(dim).or_insert_with(|| (*d.settlements).clone()))
}

fn area_read(a: &Arc<GraphArea>, table: &Table) -> Result<Arc<GraphArea>, DropReason> {
    let mut base = std::collections::BTreeMap::new();
    let mut other = false;
    for (pos, blob) in a.base.iter() {
        let new = blob.as_ref().map(|b| table.tile(b, List::CavesOverworld)).transpose()?;
        other |= matches!((&new, blob), (Some(n), Some(b)) if !Arc::ptr_eq(n, b));
        base.insert(*pos, new);
    }
    Ok(if other { Arc::new(GraphArea { base: Arc::new(base), ..(**a).clone() }) } else { a.clone() })
}

#[allow(clippy::too_many_arguments)]
fn put_tile(world: &mut World, dim: DimensionKind, level: LevelId, pos: TilePos, cells: &[u16], tile: Option<&Blob>, new: bool, table: &Table) -> Result<(), DropReason> {
    let d = dimension(world, dim).ok_or(DropReason::Gone)?;
    let l = d.levels.iter_mut().find(|l| l.id == level).ok_or(DropReason::Gone)?;
    let Some(theirs) = tile else { return if l.remove(pos) { Ok(()) } else { Err(DropReason::Gone) } };
    let theirs = table.tile(theirs, List::caves(dim))?;
    let read = Tile::decode(&theirs).map_err(|_| DropReason::Damaged)?;
    if read.bottom.is_some() != l.kind.has_bottom() {
        return Err(DropReason::Damaged);
    }
    let mine = match l.blob(pos) {
        None if !new => return Err(DropReason::Gone),
        None => {
            let (lo, hi) = l.bounds().unwrap_or((pos, pos));
            let across = |lo: i32, hi: i32, at: i32| hi.max(at) as i64 - lo.min(at) as i64;
            if l.len() >= MOST_TILES || across(lo.x, hi.x, pos.x) >= MOST_ACROSS || across(lo.z, hi.z, pos.z) >= MOST_ACROSS {
                return Err(DropReason::TooMuch);
            }
            l.insert_blob(pos, theirs);
            return Ok(());
        }
        Some(mine) => mine,
    };
    if cells.is_empty() {
        l.insert_blob(pos, theirs);
        return Ok(());
    }
    let mut out = Tile::decode(&mine).map_err(|_| DropReason::Damaged)?;
    take_cells(&mut out, &read, cells);
    out.compact();
    l.insert_blob(pos, out.encode().into());
    Ok(())
}

// -------------------------------------------------------------- copying --

/// Make `spot` of `to` what it is in `from`, whose lists are the same but
/// for that spot.
pub(super) fn copy(from: &World, to: &mut World, spot: Spot) {
    match spot {
        Spot::Dimensions => {
            to.dims.retain(|d| dimension_of(from, d.kind).is_some());
            for d in &from.dims {
                match to.dims.iter_mut().find(|t| t.kind == d.kind) {
                    Some(t) => (t.min_y, t.max_y) = (d.min_y, d.max_y),
                    None => to.dims.push(d.clone()),
                }
            }
        }
        Spot::Entry(list, i) => numbers::copy(from, to, list, i as usize),
        Spot::Field(field) => {
            if !field.same(&from.registry, &to.registry) {
                field.put(&mut to.registry, &field.get(&from.registry));
            }
        }
        Spot::Settings => settings::adopt(&mut to.meta, &from.meta),
        _ => copy_in_dimension(from, to, spot),
    }
}

fn copy_in_dimension(from: &World, to: &mut World, spot: Spot) {
    let kind = match spot {
        Spot::Levels(k) | Spot::Structures(k) | Spot::Settlements(k) | Spot::Areas(k) | Spot::Rivers(k) => k,
        Spot::Tile(k, ..) => k,
        Spot::Voxels(k, _) => k,
        Spot::Forest(k, _) => k,
        _ => return,
    };
    let (Some(src), Some(dst)) = (dimension_of(from, kind), dimension(to, kind)) else { return };
    match spot {
        Spot::Levels(_) => {
            let mut old: Vec<Level> = std::mem::take(&mut dst.levels);
            for l in &src.levels {
                match old.iter().position(|o| o.id == l.id && o.kind == l.kind) {
                    Some(i) => {
                        let mut keep = old.swap_remove(i);
                        (keep.name, keep.visible) = (l.name.clone(), l.visible);
                        dst.levels.push(keep);
                    }
                    None => {
                        let mut new = l.clone();
                        new.mark_all_dirty();
                        dst.levels.push(new);
                    }
                }
            }
            dst.levels_changed();
        }
        Spot::Tile(_, level, pos) => {
            let (Some(s), Some(d)) = (src.levels.iter().find(|l| l.id == level), dst.levels.iter_mut().find(|l| l.id == level)) else { return };
            match (s.cached_blob(pos), d.cached_blob(pos)) {
                (Some(a), Some(b)) if crate::versions::same_blob(&a, &b) => {}
                (Some(a), _) => d.insert_blob(pos, a),
                (None, _) => {
                    d.remove(pos);
                }
            }
        }
        Spot::Voxels(_, pos) => dst.voxels.restore(pos, src.voxels.get_shared(pos)),
        // One's own copy of what names a file of one's computer stays (see
        // `clean`), as long as the rest of it is the same.
        Spot::Structures(_) => {
            let mine: HashMap<u32, Arc<Structure>> = std::mem::take(&mut dst.structures).into_iter().map(|s| (s.id, s)).collect();
            dst.structures = src.structures.iter().map(|s| mine.get(&s.id).filter(|m| Arc::ptr_eq(m, s) || clean::structure(m) == *s).unwrap_or(s).clone()).collect();
        }
        Spot::Settlements(_) => {
            let mut s = (*src.settlements).clone();
            s.span = dst.settlements.span;
            s.next_id = s.next_id.max(dst.settlements.next_id);
            for v in &mut s.villages {
                if let Some(mine) = dst.settlements.villages.iter().find(|m| m.id == v.id && clean::village(m) == *v) {
                    *v = mine.clone();
                }
            }
            for b in &mut s.buildings {
                if let Some(mine) = dst.settlements.buildings.iter().find(|m| m.id == b.id && clean::building(m) == *b) {
                    *b = mine.clone();
                }
            }
            dst.settlements = Arc::new(s);
        }
        Spot::Areas(_) => dst.areas = src.areas.clone(),
        Spot::Rivers(_) => {
            let mine: HashMap<u32, Arc<Made>> = std::mem::take(&mut dst.rivers).into_iter().map(|r| (r.id, r)).collect();
            dst.rivers = src.rivers.iter().map(|r| mine.get(&r.id).filter(|m| Arc::ptr_eq(m, r) || clean::river(m) == *r).unwrap_or(r).clone()).collect();
        }
        Spot::Forest(_, pos) => Arc::make_mut(&mut dst.forest).set_tile(pos, src.forest.in_tile(pos).to_vec()),
        _ => {}
    }
}

/// Every spot where `now` is not as `last`.
pub(super) fn differing(last: &World, now: &World) -> HashSet<Spot> {
    let both = diff(last, now, &Hints::default());
    let mut out = HashSet::new();
    for op in both.there.iter().chain(&both.back) {
        out.insert(match op {
            Op::Dimension { .. } => Spot::Dimensions,
            Op::Entry { list, at, .. } => Spot::Entry(*list, *at),
            Op::Field { field, .. } => Spot::Field(*field),
            Op::Setting { .. } => Spot::Settings,
            Op::Level { dim, .. } => Spot::Levels(*dim),
            Op::Tile { dim, level, pos, .. } => Spot::Tile(*dim, *level, *pos),
            Op::Voxels { dim, pos, .. } => Spot::Voxels(*dim, *pos),
            Op::Structure { dim, .. } => Spot::Structures(*dim),
            Op::Village { dim, .. } | Op::Building { dim, .. } | Op::Wall { dim, .. } => Spot::Settlements(*dim),
            Op::Area { dim, .. } => Spot::Areas(*dim),
            Op::River { dim, .. } => Spot::Rivers(*dim),
            Op::Forest { dim, pos, .. } => Spot::Forest(*dim, *pos),
        });
    }
    out
}

// -------------------------------------------------------------- undoing --

/// What of an op still stands in `world` as the op left it, `numbers` being
/// those the op was written with: all of it, none of it, or the cells of a
/// tile that do.
pub(super) enum Stands {
    Yes,
    No,
    Cells(Vec<u16>),
}

///
/// `meta`: the settings of `world` as [`settings::shared`] reads them.
pub(super) fn stands(world: &World, meta: &Value, table: &Table, op: &Op) -> Stands {
    let say = |b: bool| if b { Stands::Yes } else { Stands::No };
    fn holds<T: PartialEq>(at: Option<&T>, put: &Put<T>) -> bool {
        at == put.value.as_deref()
    }
    let dim_of = |k: DimensionKind| dimension_of(world, k);
    match op {
        Op::Dimension { dim, heights, .. } => say(dim_of(*dim).map(|d| (d.min_y, d.max_y)) == *heights),
        Op::Entry { list, at, value, .. } => say(table.at(*list, *at).and_then(|i| numbers::get(world, *list, i as usize)) == table.entry(*list, value)),
        Op::Field { field, value } => say(Some(field.get(&world.registry)) == table.field(*field, value)),
        Op::Setting { path, value } => say(settings::get(meta, path) == value.as_ref().map(|v| table.setting(path, v))),
        Op::Level { dim, put } => say(holds(dim_of(*dim).and_then(|d| d.levels.iter().find(|l| l.id.0 == put.id)).map(info).as_ref(), put)),
        Op::Tile { dim, level, pos, cells, tile, .. } => {
            let now = dim_of(*dim).and_then(|d| d.levels.iter().find(|l| l.id == *level)).and_then(|l| l.view(*pos));
            match (now, tile) {
                (None, None) => Stands::Yes,
                (Some(now), Some(put)) => {
                    let Ok(put) = table.tile(put, List::caves(*dim)).and_then(|b| Tile::decode(&b).map_err(|_| DropReason::Damaged)) else { return Stands::No };
                    let whole = cells.is_empty();
                    let cells: Vec<u16> = if whole { (0..(CELLS * CELLS) as u16).collect() } else { cells.clone() };
                    let n = cells.len();
                    let left: Vec<u16> = cells.into_iter().filter(|&c| now.cell_eq(&put, c as usize % CELLS, c as usize / CELLS)).collect();
                    match left.len() {
                        0 => Stands::No,
                        k if k == n && whole => Stands::Yes,
                        _ => Stands::Cells(left),
                    }
                }
                _ => Stands::No,
            }
        }
        Op::Voxels { dim, pos, chunk } => say(dim_of(*dim).and_then(|d| d.voxels.get_shared(*pos)) == chunk.as_ref().map(|c| table.chunk(c))),
        Op::Structure { dim, put } => say(dim_of(*dim).and_then(|d| d.structures.iter().find(|s| s.id == put.id)).map(clean::structure) == put.value),
        Op::Village { dim, put } => say(holds(dim_of(*dim).and_then(|d| d.settlements.village(put.id)).map(clean::village).as_ref(), put)),
        Op::Building { dim, put } => say(holds(dim_of(*dim).and_then(|d| d.settlements.building(put.id)).map(clean::building).as_ref(), put)),
        Op::Wall { dim, put } => say(holds(dim_of(*dim).and_then(|d| d.settlements.wall(put.id)), put)),
        Op::Area { dim, put } => {
            let now = dim_of(*dim).and_then(|d| d.areas.iter().find(|a| a.id == put.id));
            let then = put.value.as_ref().and_then(|a| area_read(a, table).ok());
            say(now.map(|a| &**a) == then.as_deref())
        }
        Op::River { dim, put } => say(dim_of(*dim).and_then(|d| d.rivers.iter().find(|r| r.id == put.id)).map(clean::river) == put.value.as_ref().map(|r| table.river(r))),
        Op::Forest { dim, pos, trees } => say(dim_of(*dim).is_some_and(|d| d.forest.in_tile(*pos) == trees.iter().filter_map(|t| table.tree(*t)).collect::<Vec<_>>())),
    }
}
