//! The lists of a map whose entries its tiles name by number (terrains,
//! biomes, covers, object layers, caves…), when several people add to them
//! at once.
//!
//! An entry added has a [`Key`] of its own, whoever adds it, and a place in
//! the list, the number, that is the order's to give: of two people adding a
//! terrain at the same moment, the first in the host's order has the next
//! number and the other the one after. A change says which numbers its
//! author's map gave ([`Numbers`]); each copy reads them as its own
//! ([`Table`]) when it takes the change in. Entries are never taken out of
//! a list, only marked removed, so a number once given stays.

use super::DropReason;
use crate::combined::Part;
use crate::level::Blob;
use crate::registry::{BlockId, BiomeId, Registry};
use crate::tile::{Tile, map_plane};
use crate::voxel::VoxelChunk;
use crate::world::{DimensionKind, World};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// An entry added while working together: who added it (the high half) and
/// the how-manieth of theirs it is.
pub type Key = u64;

/// A list whose entries are named by their place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    Blocks,
    Biomes,
    Terrains,
    Covers,
    Objects,
    ObjectLayers,
    Pockets,
    Combined,
    TreeSizes,
    Streams,
    VegetationGroups,
    Species,
    /// The annotation colours of the map's own.
    Notes,
    CavesOverworld,
    CavesNether,
    CavesEnd,
}

impl List {
    /// Every list, those whose entries name another's after it.
    pub const ALL: [List; 16] = [List::Blocks, List::Biomes, List::Terrains, List::Covers, List::Objects, List::ObjectLayers, List::Pockets, List::TreeSizes, List::Combined, List::Streams, List::VegetationGroups, List::Species, List::Notes, List::CavesOverworld, List::CavesNether, List::CavesEnd];

    pub fn caves(kind: DimensionKind) -> List {
        match kind {
            DimensionKind::Overworld => List::CavesOverworld,
            DimensionKind::Nether => List::CavesNether,
            DimensionKind::End => List::CavesEnd,
        }
    }

    /// The dimension a list of caves is of.
    pub(super) fn dimension(self) -> Option<DimensionKind> {
        match self {
            List::CavesOverworld => Some(DimensionKind::Overworld),
            List::CavesNether => Some(DimensionKind::Nether),
            List::CavesEnd => Some(DimensionKind::End),
            _ => None,
        }
    }

    /// The most entries a list may come to hold by others' changes: a
    /// number has 16 bits, some marks of their own at the top.
    pub(super) fn most(self) -> usize {
        match self {
            List::Blocks | List::Objects => 60_000,
            List::TreeSizes => crate::tile::SIZE_MAX as usize,
            _ => 8_000,
        }
    }

    /// Whether two people adding the same entry at once add it once: what a
    /// map holds once by itself.
    fn holds_once(self) -> bool {
        matches!(self, List::Blocks | List::Biomes | List::Objects)
    }

    /// Whether an entry can be marked removed.
    pub(super) fn has_removed(self) -> bool {
        !matches!(self, List::Blocks | List::Biomes | List::Terrains | List::Objects | List::VegetationGroups | List::Species)
    }

    /// Its entries, in English, for a message.
    pub fn label(self) -> &'static str {
        match self {
            List::Blocks => "block",
            List::Biomes => "biome",
            List::Terrains => "terrain",
            List::Covers => "ground cover",
            List::Objects => "object",
            List::ObjectLayers => "object layer",
            List::Pockets => "underground pocket",
            List::Combined => "combined layer",
            List::TreeSizes => "tree size",
            List::Streams => "stream",
            List::VegetationGroups => "vegetation group",
            List::Species => "species",
            List::Notes => "annotation",
            List::CavesOverworld | List::CavesNether | List::CavesEnd => "cave layer",
        }
    }
}

/// `$do` with `$v` the vector `$list` names in the registry `$reg`,
/// borrowed as `$r` says; `$caves` for the caves, which are a dimension's.
macro_rules! in_registry {
    ($list:expr, ($($r:tt)+) $reg:expr, $v:ident => $do:expr, caves => $caves:expr) => {
        match $list {
            List::Blocks => { let $v = $($r)+ $reg.blocks; $do }
            List::Biomes => { let $v = $($r)+ $reg.biomes; $do }
            List::Terrains => { let $v = $($r)+ $reg.terrains; $do }
            List::Covers => { let $v = $($r)+ $reg.covers; $do }
            List::Objects => { let $v = $($r)+ $reg.objects; $do }
            List::ObjectLayers => { let $v = $($r)+ $reg.object_layers; $do }
            List::Pockets => { let $v = $($r)+ $reg.pockets; $do }
            List::Combined => { let $v = $($r)+ $reg.combined; $do }
            List::TreeSizes => { let $v = $($r)+ $reg.tree_sizes; $do }
            List::Streams => { let $v = $($r)+ $reg.streams; $do }
            List::VegetationGroups => { let $v = $($r)+ $reg.vegetation_groups; $do }
            List::Species => { let $v = $($r)+ $reg.species; $do }
            List::Notes => { let $v = $($r)+ $reg.annotations.custom; $do }
            List::CavesOverworld | List::CavesNether | List::CavesEnd => $caves,
        }
    };
}

fn caves_of(w: &World, list: List) -> &[crate::caves::CaveDef] {
    w.dims.iter().find(|d| Some(d.kind) == list.dimension()).map_or(&[], |d| d.caves.defs())
}

pub(super) fn len(w: &World, list: List) -> usize {
    in_registry!(list, (&) w.registry, v => v.len(), caves => caves_of(w, list).len())
}

fn json<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

pub(super) fn get(w: &World, list: List, i: usize) -> Option<Value> {
    in_registry!(list, (&) w.registry, v => v.get(i).map(json), caves => caves_of(w, list).get(i).map(json))
}

/// Whether entry `i` is the same in both maps.
pub(super) fn same(a: &World, b: &World, list: List, i: usize) -> bool {
    in_registry!(list, (&) a.registry, x => { let y = in_same(x, &b.registry, list); y.is_none_or(|y| x.get(i) == y.get(i)) }, caves => caves_of(a, list).get(i) == caves_of(b, list).get(i))
}

/// The vector of `reg` that is the same list as `x`, of another registry.
fn in_same<'a, T: 'static>(_: &Vec<T>, reg: &'a Registry, list: List) -> Option<&'a Vec<T>> {
    in_registry!(list, (&) reg, v => (v as &dyn std::any::Any).downcast_ref::<Vec<T>>(), caves => None)
}

/// Whether a value reads as an entry of `list`.
pub(super) fn reads(list: List, value: &Value) -> bool {
    let mut probe = Registry::vanilla();
    in_registry!(list, (&mut) probe, v => read_as(v, value).is_some(), caves => serde_json::from_value::<crate::caves::CaveDef>(value.clone()).is_ok())
}

fn read_as<T: serde::de::DeserializeOwned>(_: &Vec<T>, value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

/// Put `value` as entry `i` of the list, or after its last. Whether it
/// could be.
pub(super) fn put(w: &mut World, list: List, i: usize, value: &Value) -> bool {
    fn set<T: serde::de::DeserializeOwned>(v: &mut Vec<T>, i: usize, value: &Value) -> bool {
        let Some(new) = read_as(v, value) else { return false };
        match i.cmp(&v.len()) {
            std::cmp::Ordering::Less => v[i] = new,
            std::cmp::Ordering::Equal => v.push(new),
            std::cmp::Ordering::Greater => return false,
        }
        true
    }
    in_registry!(list, (&mut) w.registry, v => set(v, i, value), caves => {
        let Some(dim) = w.dims.iter_mut().find(|d| Some(d.kind) == list.dimension()) else { return false };
        let mut defs = dim.caves.to_vec();
        let done = set(&mut defs, i, value);
        dim.caves = crate::caves::CaveLayers::new(defs);
        done
    })
}

/// Copy the entry `i` of `from` to `to`, which has it or as many before it.
pub(super) fn copy(from: &World, to: &mut World, list: List, i: usize) {
    if len(to, list) >= i && !(len(to, list) > i && same(from, to, list, i))
        && let Some(v) = get(from, list, i)
    {
        put(to, list, i, &v);
    }
}

/// Entries of `from` past the end of `to`'s list, added to it: a version
/// put back does not take from the list what tiles of others may name.
pub(super) fn lengthen(from: &World, to: &mut World) {
    for list in List::ALL {
        for i in len(to, list)..len(from, list) {
            copy(from, to, list, i);
        }
    }
}

/// The place of an entry equal to `value` in the list, for those a map
/// holds once.
pub(super) fn already(w: &World, list: List, value: &Value) -> Option<usize> {
    fn find<T: serde::de::DeserializeOwned + PartialEq>(v: &Vec<T>, value: &Value) -> Option<usize> {
        let new = read_as(v, value)?;
        v.iter().position(|x| *x == new)
    }
    if !list.holds_once() {
        return None;
    }
    in_registry!(list, (&) w.registry, v => find(v, value), caves => None)
}

/// The numbers a change's author gave to the entries of each list: up to
/// `known`, those all have; past it, those the author added and that had
/// not come back from the host yet, by their keys.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Numbers {
    pub known: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tail: Vec<Vec<Key>>,
}

impl Numbers {
    pub(super) fn key(&self, list: List, n: u32) -> Option<Key> {
        let k = list as usize;
        self.tail.get(k)?.get(n.checked_sub(self.known[k])? as usize).copied()
    }

    /// Whether another computer's numbers can be read against lists of
    /// `lens`. (A dimension's caves may have gone with it since.)
    pub(super) fn check(&self, lens: &[usize; 16]) -> bool {
        self.known.len() == 16 && (self.tail.is_empty() || self.tail.len() == 16) && self.known.iter().zip(lens).zip(List::ALL_BY_NUMBER).all(|((&k, &n), list)| k as usize <= n || list.dimension().is_some() && k as usize <= list.most())
    }
}

/// Where the entries added while working together stand in a map's lists.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ring(Vec<(List, Key, u32)>, #[serde(skip)] HashMap<(List, Key), u32>);

impl Ring {
    pub(super) fn at(&self, list: List, key: Key) -> Option<u32> {
        self.1.get(&(list, key)).copied()
    }

    pub(super) fn add(&mut self, list: List, key: Key, i: u32) {
        if self.1.insert((list, key), i).is_none() {
            self.0.push((list, key, i));
        }
    }

    /// The key of entry `i`.
    pub(super) fn key(&self, list: List, i: u32) -> Option<Key> {
        self.0.iter().find(|e| e.0 == list && e.2 == i).map(|e| e.1)
    }

    pub(super) fn all(&self) -> impl Iterator<Item = (List, Key, u32)> + '_ {
        self.0.iter().copied()
    }

    /// Those of `other` too, for the lists `of` names.
    pub(super) fn merge(&mut self, other: &Ring, of: impl Fn(List) -> bool) {
        other.all().filter(|e| of(e.0)).for_each(|(l, k, i)| self.add(l, k, i));
    }

    /// The entries of a list are named no more: it is gone.
    pub(super) fn drop_list(&mut self, list: List) {
        self.0.retain(|e| e.0 != list);
        self.1.retain(|k, _| k.0 != list);
    }

    /// As read: its index made again.
    pub(super) fn index(mut self) -> Ring {
        self.1 = self.0.iter().map(|&(l, k, i)| ((l, k), i)).collect();
        self
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

/// How the numbers of a change read in a map.
pub(super) struct Table {
    known: Vec<u32>,
    tail: Vec<Vec<Option<u32>>>,
}

impl Table {
    pub(super) fn new(numbers: &Numbers, ring: &Ring) -> Table {
        let tail: Vec<Vec<Option<u32>>> = List::ALL_BY_NUMBER.iter().map(|&l| numbers.tail.get(l as usize).map(|t| t.iter().map(|&k| ring.at(l, k)).collect()).unwrap_or_default()).collect();
        Table { known: numbers.known.clone(), tail }
    }

    /// Entry `n` (from 0) of `list`; `None`: it was not added. A number past
    /// the author's list, which names nothing (an old map may hold some), is
    /// kept as it is, as every copy does; but for an object, which nothing
    /// looks for where it may not be.
    pub(super) fn at(&self, list: List, n: u32) -> Option<u32> {
        let known = self.known[list as usize];
        if n < known { Some(n) } else { self.tail[list as usize].get((n - known) as usize).copied().unwrap_or((list != List::Objects).then_some(n)) }
    }

    /// The same for a number of 16 bits, 0 where there is no such entry.
    fn zero(&self, list: List, n: u16) -> u16 {
        self.at(list, n as u32).unwrap_or(0) as u16
    }

    /// The same for a plane that numbers its entries from 1, 0 being none.
    fn one(&self, list: List, n: u16) -> u16 {
        match n {
            0 => 0,
            n => self.at(list, n as u32 - 1).map_or(0, |m| m as u16 + 1),
        }
    }

    /// The same for an annotation: a colour of every map up to 15.
    fn note(&self, n: u16) -> u16 {
        match n.checked_sub(16) {
            None => n,
            Some(k) => self.at(List::Notes, k as u32).map_or(0, |m| m as u16 + 16),
        }
    }

    /// A tile of the change with this map's numbers. Every plane is named,
    /// so that one added later is thought of here.
    pub(super) fn tile(&self, blob: &Blob, caves: List) -> Result<Blob, DropReason> {
        let mut t = Tile::decode(blob).map_err(|_| DropReason::Damaged)?;
        let mut changed = false;
        {
            let Tile { top: _, bottom: _, terrain, fluid: _, biome, cover, objects, annotations, understory, sizes, pockets, slabs: _, caves: cave, cave_biomes, stacked, fluid_eighths: _, streams, stream_cut: _, stream_was, stream_marks: _, unknown: _ } = &mut t;
            let mut read = |p: &mut crate::plane::Plane<u16>, f: &dyn Fn(u16) -> u16| {
                let mut other = false;
                p.for_each_run(|v, _| other |= f(v) != v);
                if other {
                    *p = map_plane(p, f);
                    changed = true;
                }
            };
            read(terrain, &|v| self.zero(List::Terrains, v));
            read(biome, &|v| self.zero(List::Biomes, v));
            read(cover, &|v| self.one(List::Covers, v));
            read(objects, &|v| self.one(List::ObjectLayers, v));
            read(understory, &|v| self.one(List::ObjectLayers, v));
            read(annotations, &|v| self.note(v));
            read(sizes, &|v| self.one(List::TreeSizes, v));
            read(pockets, &|v| self.one(List::Pockets, v));
            read(cave, &|v| self.one(caves, v));
            read(streams, &|v| self.one(List::Streams, v));
            read(stream_was, &|v| self.one(List::Terrains, v));
            if !cave_biomes.is_empty() {
                let before = cave_biomes.clone();
                cave_biomes.remap(|v| self.zero(List::Biomes, v));
                changed |= before != *cave_biomes;
            }
            if !stacked.is_empty() {
                let before = stacked.clone();
                stacked.renumber(|kind, n| match kind {
                    crate::layer_stack::Kind::Cover => self.one(List::Covers, n),
                    crate::layer_stack::Kind::Note => self.note(n),
                    _ => self.one(List::ObjectLayers, n),
                });
                changed |= before != *stacked;
            }
        }
        Ok(if changed { t.encode().into() } else { blob.clone() })
    }

    pub(super) fn chunk(&self, chunk: &std::sync::Arc<VoxelChunk>) -> std::sync::Arc<VoxelChunk> {
        let mut new = (**chunk).clone();
        new.remap_terrains(|t| self.zero(List::Terrains, t));
        if new == **chunk { chunk.clone() } else { std::sync::Arc::new(new) }
    }

    pub(super) fn river(&self, river: &std::sync::Arc<crate::hydro::tool::Made>) -> std::sync::Arc<crate::hydro::tool::Made> {
        use crate::hydro::tool::Plane;
        let read = |plane: Plane, n: u16| match plane {
            Plane::Terrain => self.zero(List::Terrains, n),
            Plane::Biome => self.zero(List::Biomes, n),
            Plane::Cover => self.one(List::Covers, n),
            Plane::Objects => self.one(List::ObjectLayers, n),
        };
        if self.tail.iter().all(Vec::is_empty) {
            return river.clone();
        }
        river.renumbered(read).map_or_else(|| river.clone(), std::sync::Arc::new)
    }

    pub(super) fn tree(&self, mut t: crate::forest::Tree) -> Option<crate::forest::Tree> {
        t.object = self.at(List::Objects, t.object)?;
        t.layer = if t.layer == 0 { 0 } else { self.at(List::ObjectLayers, t.layer as u32 - 1)? as u16 + 1 };
        Some(t)
    }

    /// The setting `path` of the map with this map's numbers.
    pub(super) fn setting(&self, path: &[String], value: &Value) -> Value {
        match (path, value.as_u64()) {
            ([one], Some(n)) if one == "fill" => json(&self.zero(List::Terrains, n.min(u16::MAX as u64) as u16)),
            _ => value.clone(),
        }
    }

    /// An entry of `list` with this map's numbers in it; `None` if it does
    /// not read as one.
    pub(super) fn entry(&self, list: List, value: &Value) -> Option<Value> {
        use crate::{combined::CombinedDef, objects::ObjectLayerDef, pockets::PocketDef, registry::TerrainDef, streams::StreamDef};
        fn read<T: serde::de::DeserializeOwned + Serialize>(value: &Value, f: impl FnOnce(&mut T)) -> Option<Value> {
            let mut def: T = serde_json::from_value(value.clone()).ok()?;
            f(&mut def);
            serde_json::to_value(&def).ok()
        }
        let block = |b: &mut BlockId| b.0 = self.zero(List::Blocks, b.0);
        match list {
            List::Terrains => read::<TerrainDef>(value, |d| {
                d.strata.iter_mut().flat_map(|s| &mut s.blocks).for_each(|(b, _)| block(b));
                d.submerged_top.iter_mut().for_each(block);
                d.biome_hint = d.biome_hint.and_then(|b| Some(BiomeId(self.at(List::Biomes, b.0 as u32)? as u16)));
            }),
            List::ObjectLayers => read::<ObjectLayerDef>(value, |d| {
                d.objects = d.objects.iter().filter_map(|&(o, w)| Some((self.at(List::Objects, o)?, w))).collect();
            }),
            List::Pockets => read::<PocketDef>(value, |d| d.blocks.iter_mut().for_each(|(b, _)| block(b))),
            List::Combined => read::<CombinedDef>(value, |d| {
                for p in &mut d.parts {
                    p.layer = match p.part {
                        Part::Terrain => self.zero(List::Terrains, p.layer),
                        Part::Biome => self.zero(List::Biomes, p.layer),
                        Part::Cover => self.one(List::Covers, p.layer),
                        Part::Trees | Part::Under => self.one(List::ObjectLayers, p.layer),
                        Part::Size => self.one(List::TreeSizes, p.layer),
                        Part::Pockets => self.one(List::Pockets, p.layer),
                    };
                }
            }),
            List::Streams => read::<StreamDef>(value, |d| d.bed = d.bed.and_then(|t| Some(self.at(List::Terrains, t as u32)? as u16))),
            _ => Some(value.clone()),
        }
    }

    /// What is beside the lists in a registry, with this map's numbers.
    pub(super) fn field(&self, field: Field, value: &Value) -> Option<Value> {
        let terrain = |t: u16| self.at(List::Terrains, t as u32).map(|t| t as u16);
        let block = |b: BlockId| BlockId(self.zero(List::Blocks, b.0));
        fn read<T: serde::de::DeserializeOwned>(value: &Value) -> Option<T> {
            serde_json::from_value(value.clone()).ok()
        }
        Some(match field {
            Field::WellKnown => {
                let w: crate::registry::WellKnown = read(value)?;
                json(&crate::registry::WellKnown { stone: block(w.stone), deepslate: block(w.deepslate), bedrock: block(w.bedrock), water: block(w.water), lava: block(w.lava) })
            }
            Field::HiddenTerrains | Field::TerrainOrder => json(&read::<Vec<u16>>(value)?.into_iter().filter_map(terrain).collect::<Vec<_>>()),
            Field::TerrainColors => json(&read::<Vec<(u16, [u8; 3])>>(value)?.into_iter().filter_map(|(t, c)| Some((terrain(t)?, c))).collect::<Vec<_>>()),
            Field::WpTerrains => {
                let list: Vec<crate::wp_blobs::WpTerrain> = read(value)?;
                json(&list.into_iter().filter_map(|mut w| {
                    w.terrain = terrain(w.terrain)?;
                    w.blocks.iter_mut().for_each(|b| *b = block(*b));
                    w.weights.iter_mut().for_each(|(b, _)| *b = block(*b));
                    Some(w)
                }).collect::<Vec<_>>())
            }
            Field::Solo => {
                let solo: Option<crate::registry::Solo> = read(value)?;
                json(&solo.map(|mut s| {
                    s.hidden_covers.iter_mut().for_each(|n| *n = self.one(List::Covers, *n));
                    s.hidden_objects.iter_mut().for_each(|n| *n = self.one(List::ObjectLayers, *n));
                    s.hidden_notes.iter_mut().for_each(|n| *n = self.note(*n));
                    s
                }))
            }
            Field::Palettes | Field::TerrainGroups | Field::AnnotationPresets | Field::SpeciesVersion => value.clone(),
        })
    }
}

impl List {
    /// Every list in the order of its number (see [`Numbers`]).
    pub(super) const ALL_BY_NUMBER: [List; 16] = [List::Blocks, List::Biomes, List::Terrains, List::Covers, List::Objects, List::ObjectLayers, List::Pockets, List::Combined, List::TreeSizes, List::Streams, List::VegetationGroups, List::Species, List::Notes, List::CavesOverworld, List::CavesNether, List::CavesEnd];
}

pub(super) fn lens(w: &World) -> [usize; 16] {
    List::ALL_BY_NUMBER.map(|l| len(w, l))
}

/// What a registry holds beside its lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    WellKnown,
    Palettes,
    TerrainGroups,
    HiddenTerrains,
    TerrainOrder,
    TerrainColors,
    WpTerrains,
    Solo,
    AnnotationPresets,
    SpeciesVersion,
}

impl Field {
    pub const ALL: [Field; 10] = [Field::WellKnown, Field::Palettes, Field::TerrainGroups, Field::HiddenTerrains, Field::TerrainOrder, Field::TerrainColors, Field::WpTerrains, Field::Solo, Field::AnnotationPresets, Field::SpeciesVersion];

    /// Its value. The registry is taken apart by name: a field added to it
    /// does not compile until it is carried here or by a [`List`].
    pub(super) fn get(self, reg: &Registry) -> Value {
        let Registry { blocks: _, terrains: _, biomes: _, well_known, covers: _, objects: _, object_layers: _, pockets: _, combined: _, palettes, terrain_groups, hidden_terrains, terrain_order, terrain_colors, wp_terrains, solo, tree_sizes: _, annotations, streams: _, vegetation_groups: _, species: _, species_version } = reg;
        match self {
            Field::WellKnown => json(well_known),
            Field::Palettes => json(palettes),
            Field::TerrainGroups => json(terrain_groups),
            Field::HiddenTerrains => json(hidden_terrains),
            Field::TerrainOrder => json(terrain_order),
            Field::TerrainColors => json(terrain_colors),
            Field::WpTerrains => json(wp_terrains),
            Field::Solo => json(solo),
            Field::AnnotationPresets => json(&annotations.presets),
            Field::SpeciesVersion => json(species_version),
        }
    }

    /// Whether both have it the same.
    pub(super) fn same(self, a: &Registry, b: &Registry) -> bool {
        match self {
            Field::WellKnown => a.well_known == b.well_known,
            Field::Palettes => a.palettes == b.palettes,
            Field::TerrainGroups => a.terrain_groups == b.terrain_groups,
            Field::HiddenTerrains => a.hidden_terrains == b.hidden_terrains,
            Field::TerrainOrder => a.terrain_order == b.terrain_order,
            Field::TerrainColors => a.terrain_colors == b.terrain_colors,
            Field::WpTerrains => a.wp_terrains == b.wp_terrains,
            Field::Solo => a.solo == b.solo,
            Field::AnnotationPresets => a.annotations.presets == b.annotations.presets,
            Field::SpeciesVersion => a.species_version == b.species_version,
        }
    }

    /// Give it `value`. Whether it reads as one.
    pub(super) fn put(self, reg: &mut Registry, value: &Value) -> bool {
        fn set<T: serde::de::DeserializeOwned>(to: &mut T, value: &Value) -> bool {
            serde_json::from_value(value.clone()).map(|v| *to = v).is_ok()
        }
        match self {
            Field::WellKnown => set(&mut reg.well_known, value),
            Field::Palettes => set(&mut reg.palettes, value),
            Field::TerrainGroups => set(&mut reg.terrain_groups, value),
            Field::HiddenTerrains => set(&mut reg.hidden_terrains, value),
            Field::TerrainOrder => set(&mut reg.terrain_order, value),
            Field::TerrainColors => set(&mut reg.terrain_colors, value),
            Field::WpTerrains => set(&mut reg.wp_terrains, value),
            Field::Solo => set(&mut reg.solo, value),
            Field::AnnotationPresets => set(&mut reg.annotations.presets, value),
            Field::SpeciesVersion => set(&mut reg.species_version, value),
        }
    }
}
