//! Smooth terrain: the top of the land built of partial blocks when it is
//! exported, so that it follows its precise height rather than whole
//! blocks: layers (eighths of a block, as snow's), slabs, stairs, vertical
//! slabs and corner pieces, each the shape of the block at the surface.
//!
//! One switch for the whole map ([`SmoothSettings::on`], which may be set
//! to add to the land only: [`SmoothSettings::added`]) and, for each
//! terrain, the shapes it may use ([`SmoothSettings::shapes_of`]): set by
//! hand, or the defaults of its top block. The smoothing follows the
//! terrain painted: repainted, a column takes the shapes of its new block,
//! with nothing to update by hand. Where it is done can also be painted
//! over the map's setting, in each ground tile's [`crate::Tile::slabs`]
//! plane (the Smoothing brush): on or off here, or one slab chosen by hand.
//!
//! Which block is a block's layers, slab, stairs… is found by name among
//! the blocks known to exist (the game's for the version exported to, the
//! mods' read), from suffixes: the game's (`_slab`, `_stairs`, snow's
//! layers) and those mod profiles add as data (`profile.json` ▸ `smooth`),
//! in their own namespace or another's (a mod's `grass_block_layer` for the
//! game's grass block). No mod is named here.
//!
//! The piece of each column comes from the ground's precise height
//! ([`choose`]): its fraction of a block picks the layers' count (or a
//! slab's half), and where the land steps up a block beside it (to within
//! that precision), a stair faces the step (a vertical slab where the block
//! has no stairs), an inner corner takes an inner stair, an outer corner an
//! outer stair or a corner piece; the foot of a cliff stays whole blocks.

use crate::coords::{TILE_SIZE, TilePos, local_index};
use crate::level::TileRef;
use crate::registry::{BlockId, Registry, TerrainId};
use crate::world::Dimension;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

// ---------------------------------------------------------------- shapes --

/// A kind of partial block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// Eighths of a block, as snow's layers.
    Layers,
    Slab,
    Stairs,
    VerticalSlab,
    /// A corner piece, at the outer corners of steps.
    Corner,
}

impl Shape {
    pub const ALL: [Shape; 5] = [Shape::Layers, Shape::Slab, Shape::Stairs, Shape::VerticalSlab, Shape::Corner];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Layers => "Layers",
            Shape::Slab => "Slabs",
            Shape::Stairs => "Stairs",
            Shape::VerticalSlab => "Vertical slabs",
            Shape::Corner => "Corners",
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of shapes, written as their list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "Vec<Shape>", into = "Vec<Shape>")]
pub struct ShapeSet(pub u8);

impl ShapeSet {
    pub const NONE: ShapeSet = ShapeSet(0);

    pub fn of(shapes: &[Shape]) -> Self {
        ShapeSet(shapes.iter().fold(0, |b, s| b | s.bit()))
    }

    pub fn has(self, s: Shape) -> bool {
        self.0 & s.bit() != 0
    }

    pub fn set(&mut self, s: Shape, on: bool) {
        if on {
            self.0 |= s.bit();
        } else {
            self.0 &= !s.bit();
        }
    }

    pub fn and(self, o: ShapeSet) -> ShapeSet {
        ShapeSet(self.0 & o.0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl From<Vec<Shape>> for ShapeSet {
    fn from(v: Vec<Shape>) -> Self {
        ShapeSet::of(&v)
    }
}

impl From<ShapeSet> for Vec<Shape> {
    fn from(s: ShapeSet) -> Self {
        Shape::ALL.into_iter().filter(|&k| s.has(k)).collect()
    }
}

/// The map's Smooth terrain setting.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SmoothSettings {
    /// Smooth the whole map.
    #[serde(default)]
    pub on: bool,
    /// Only add to the land: every whole block and every cover stays where
    /// it is with the map not smoothed, and the ground with nothing on it
    /// takes layers (or a slab) over its whole blocks, never in place of
    /// one (see [`Column::over`]). For a map whose blocks must stay where
    /// another program puts them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
    /// The shapes of the terrains set by hand, by terrain name; the others
    /// take the defaults of their top block.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub terrains: BTreeMap<String, ShapeSet>,
}

impl SmoothSettings {
    pub fn is_off(&self) -> bool {
        !self.on && self.terrains.is_empty()
    }

    /// Whether pieces may take the place of the land's top blocks: the land
    /// then lies at its precise height rather than in whole blocks.
    pub fn cuts(&self) -> bool {
        self.on && !self.added
    }

    /// The shapes terrain `t` may use.
    pub fn shapes_of(&self, reg: &Registry, t: TerrainId) -> ShapeSet {
        let def = reg.terrain(t);
        const FLAT: ShapeSet = ShapeSet(Shape::Layers.bit() | Shape::Slab.bit());
        match self.terrains.get(&def.name) {
            Some(s) if self.added => s.and(FLAT),
            None if self.added => FLAT,
            Some(s) => *s,
            None => top_block(reg, t).map_or(ShapeSet::NONE, |b| default_shapes(reg.block(b).name())),
        }
    }
}

/// The shapes a column may take of a block's `family`, those asked for
/// (`may`) that it has: layers asked of a block whose slab goes by eighths
/// (Conquest's `*_slab[layers=N]`, of blocks with no `*_layer`) are its
/// slab.
pub fn usable(may: ShapeSet, family: &Family) -> ShapeSet {
    let mut s = may.and(family.shapes());
    if may.has(Shape::Layers) && family.layers.is_none() && family.slab_layers {
        s.set(Shape::Slab, true);
    }
    s
}

/// The block at the top of a terrain: the first of its first stratum.
pub fn top_block(reg: &Registry, t: TerrainId) -> Option<BlockId> {
    reg.terrain(t).strata.first().and_then(|s| s.blocks.first()).map(|b| b.0)
}

/// The block of terrain `t`'s top at `(x, y, z)` in a world of seed
/// `seed`, the ground's precise height being `top`: of its mix, the one the
/// column has there.
pub fn surface_block(reg: &Registry, t: TerrainId, (x, y, z): (i32, i32, i32), top: f32, seed: u64) -> Option<BlockId> {
    reg.terrain(t).strata.first().filter(|s| !s.blocks.is_empty()).map(|s| match reg.wp_blobs(t, s) {
        Some(blobs) => blobs.at(x, y, z, Some(top)),
        None => crate::compose::stratum_block(s, x, y, z, seed),
    })
}

// ------------------------------------------------- the profiles' data --

/// What a mod profile says of its partial blocks (`profile.json` ▸
/// `smooth`): the suffixes of each shape's blocks, and the shapes the
/// blocks it names by words may use by default.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct SmoothProfile {
    /// The suffixes of each shape's blocks (`"layers": ["_layer"]`), in the
    /// mod's namespace: for its own blocks and the game's.
    #[serde(default)]
    pub suffixes: BTreeMap<Shape, Vec<String>>,
    /// The shapes blocks may use by default: the first rule with a word of
    /// the block's name.
    #[serde(default)]
    pub defaults: Vec<SmoothDefault>,
    /// The blocks with no partial block of their own, in the game or the
    /// mod, each with the block whose pieces it takes (the game's moss,
    /// Conquest's light green sphagnum moss).
    #[serde(default)]
    pub stand_ins: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SmoothDefault {
    /// Words of block names (`sand`, `limestone`).
    #[serde(rename = "match")]
    pub words: Vec<String>,
    pub shapes: Vec<Shape>,
}

/// The game's own: slabs and stairs, and snow's layers (see [`family`]).
fn vanilla() -> &'static SmoothProfile {
    static V: std::sync::OnceLock<SmoothProfile> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        let rock = ["stone", "cobblestone", "andesite", "diorite", "granite", "deepslate", "tuff", "blackstone", "sandstone", "bricks", "brick", "basalt", "calcite", "planks", "prismarine", "quartz", "purpur", "terracotta"];
        SmoothProfile {
            suffixes: BTreeMap::from([(Shape::Slab, vec!["_slab".into()]), (Shape::Stairs, vec!["_stairs".into()])]),
            stand_ins: BTreeMap::new(),
            defaults: vec![
                SmoothDefault { words: vec!["snow".into()], shapes: vec![Shape::Layers] },
                SmoothDefault { words: rock.map(String::from).to_vec(), shapes: vec![Shape::Slab, Shape::Stairs] },
            ],
        }
    })
}

/// The profiles that say something of partial blocks, with their
/// namespace: the mods' first, then the game's.
fn profiles() -> Vec<(&'static str, &'static SmoothProfile)> {
    let mut out: Vec<(&str, &SmoothProfile)> = crate::mod_profiles::all().iter().filter_map(|p| p.smooth.as_ref().map(|s| (p.namespace.as_str(), s))).collect();
    out.push(("minecraft", vanilla()));
    out
}

/// The shapes a block (without properties) may use by default: those of
/// the first rule with a word of its name, else its height in layers or
/// slabs (where its family has them: a block with none is left whole).
pub fn default_shapes(name: &str) -> ShapeSet {
    let path = name.rsplit(':').next().unwrap_or(name);
    let words: Vec<&str> = path.split('_').collect();
    for (_, p) in profiles() {
        for rule in &p.defaults {
            if rule.words.iter().any(|w| words.contains(&w.as_str())) {
                return ShapeSet::of(&rule.shapes);
            }
        }
    }
    ShapeSet::of(&[Shape::Layers, Shape::Slab])
}

/// The suffixes of each shape's blocks, of every profile (the mods' and
/// the game's), each once.
pub fn suffixes() -> &'static [(Shape, String)] {
    static S: std::sync::OnceLock<Vec<(Shape, String)>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let mut out: Vec<(Shape, String)> = Vec::new();
        for (_, p) in profiles() {
            for (shape, list) in &p.suffixes {
                for suffix in list {
                    if !out.iter().any(|(k, s)| k == shape && s == suffix) {
                        out.push((*shape, suffix.clone()));
                    }
                }
            }
        }
        out
    })
}

// -------------------------------------------------------------- families --

/// What blocks are known to exist, and their properties: the game's (by
/// `vanilla`), the mods' (by id, with their properties' names), and the
/// shapes the mods' recipes link to full blocks ([`crate::block_families`]).
pub struct Known<'a> {
    pub vanilla: &'a dyn Fn(&str) -> bool,
    pub mods: &'a HashMap<String, Vec<String>>,
    pub families: &'a crate::block_families::BlockFamilies,
}

impl Known<'_> {
    pub fn exists(&self, id: &str) -> bool {
        match id.strip_prefix("minecraft:") {
            Some(_) => (self.vanilla)(id),
            None => self.mods.contains_key(id),
        }
    }

    /// Whether block `id` has property `p` (the game's blocks: as the game
    /// has them, for the shapes' blocks).
    pub fn has_property(&self, id: &str, p: &str) -> bool {
        match id.strip_prefix("minecraft:") {
            Some(short) => match p {
                "layers" => short == "snow",
                "waterlogged" => short.ends_with("_slab") || short.ends_with("_stairs"),
                _ => false,
            },
            // A mod's block whose properties are not known (read from its
            // jar without a list of them): as the game's shapes have them.
            None => match self.mods.get(id) {
                Some(ps) if ps.is_empty() => p == "waterlogged" && !id.ends_with("_layer"),
                Some(ps) => ps.iter().any(|q| q == p),
                None => false,
            },
        }
    }
}

/// The mods' blocks map `reg` uses itself (its terrains', its covers'),
/// with the properties their states name, that `mods` does not list: a map
/// of a mod's blocks knows them whether or not the mod is read (a
/// WorldPainter map of Conquest Reforged, without its jar). `None` when it
/// uses none that `mods` lacks.
pub fn with_map_blocks(reg: &Registry, mods: &HashMap<String, Vec<String>>) -> Option<HashMap<String, Vec<String>>> {
    let mut extra: HashMap<String, Vec<String>> = HashMap::new();
    let states = reg.blocks.iter().map(|b| b.state.as_str()).chain(reg.covers.iter().filter(|c| !c.removed).flat_map(|c| c.plants.iter().map(|p| p.0.as_str())));
    for state in states {
        let (name, props) = state.split_once('[').map_or((state, ""), |(n, p)| (n, p.trim_end_matches(']')));
        if name.starts_with("minecraft:") || !name.contains(':') || mods.contains_key(name) {
            continue;
        }
        let list = extra.entry(name.to_owned()).or_default();
        for key in props.split(',').filter_map(|kv| kv.split_once('=').map(|p| p.0.trim())) {
            if !list.iter().any(|k| k == key) {
                list.push(key.to_owned());
            }
        }
    }
    if extra.is_empty() {
        return None;
    }
    let mut all = mods.clone();
    all.extend(extra);
    Some(all)
}

/// The partial blocks of one block: for each shape, the block (by name).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Family {
    pub layers: Option<String>,
    pub slab: Option<String>,
    /// Its slab has a `layers` property: it goes by eighths.
    pub slab_layers: bool,
    pub stairs: Option<String>,
    pub vertical_slab: Option<String>,
    pub corner: Option<String>,
    /// The block these are the pieces of, when the block has none of its
    /// own ([`SmoothProfile::stand_ins`]).
    pub stand_in: Option<String>,
}

impl Family {
    pub fn get(&self, s: Shape) -> Option<&str> {
        match s {
            Shape::Layers => self.layers.as_deref(),
            Shape::Slab => self.slab.as_deref(),
            Shape::Stairs => self.stairs.as_deref(),
            Shape::VerticalSlab => self.vertical_slab.as_deref(),
            Shape::Corner => self.corner.as_deref(),
        }
    }

    /// The shapes it has.
    pub fn shapes(&self) -> ShapeSet {
        let mut s = ShapeSet::NONE;
        for k in Shape::ALL {
            s.set(k, self.get(k).is_some());
        }
        s
    }
}

/// The names a block's shapes may grow from: its own and shorter forms
/// (`stone_bricks` → `stone_brick`, `oak_planks` → `oak`, `quartz_block`
/// → `quartz`).
pub fn bases(path: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |p: &str| {
        if !p.is_empty() && !out.iter().any(|o| o == p) {
            out.push(p.to_owned());
        }
    };
    push(path);
    for suffix in ["_planks", "_block", "_blocks"] {
        if let Some(p) = path.strip_suffix(suffix) {
            push(p);
        }
    }
    if let Some(p) = path.strip_suffix('s') {
        push(p);
    }
    out
}

/// The family of block `name` (without properties) among the blocks
/// `known`: by name, then by the mods' recipes ([`Known::families`]: a
/// slab by eighths of theirs wins over the game's by halves, as Conquest's
/// `limestone_slab` over `stone_slab`). A block that is itself a slab (a
/// slab chosen by hand, or a cover's turned into ground) is its own slab,
/// and its stairs those of its base; a block of layers is its own layers.
/// A block with no piece at all takes those of the block a profile names in
/// its stead, where that one is known.
pub fn family(name: &str, known: &Known) -> Family {
    let own = own_family(name, known);
    if !own.shapes().is_empty() {
        return own;
    }
    let other = profiles().into_iter().filter_map(|(_, p)| p.stand_ins.get(name)).find(|b| known.exists(b));
    match other.map(|b| (b, own_family(b, known))) {
        Some((b, f)) if !f.shapes().is_empty() => Family { stand_in: Some(b.clone()), ..f },
        _ => own,
    }
}

/// The pieces that are `name`'s own (see [`family`]).
fn own_family(name: &str, known: &Known) -> Family {
    let (ns, own_path) = name.split_once(':').unwrap_or(("minecraft", name));
    let own_shape = crate::block_families::shape_of(name).map(|s| s.0);
    // The full block a shape is of, for its other shapes.
    let base_name = match own_shape {
        Some(Shape::Slab | Shape::Layers) => known.families.full_block_of(name).map(str::to_owned),
        _ => None,
    };
    let path = match (&base_name, own_shape) {
        (Some(b), _) => b.split_once(':').map_or(b.as_str(), |p| p.1),
        (None, Some(Shape::Slab | Shape::Layers)) => crate::block_families::shape_of(name).map_or(own_path, |s| s.1),
        _ => own_path,
    };
    let ns = base_name.as_deref().and_then(|b| b.split_once(':')).map_or(ns, |p| p.0);
    let profiles = profiles();
    let by_recipe = |shape: Shape| -> Option<String> {
        let full = base_name.as_deref().unwrap_or(name);
        let mut it = known.families.shapes_of(full, shape).filter(|s| known.exists(s));
        match shape {
            // A slab by eighths first.
            Shape::Slab => known.families.shapes_of(full, shape).find(|s| known.exists(s) && known.has_property(s, "layers")).or_else(|| it.next()).map(str::to_owned),
            _ => it.next().map(str::to_owned),
        }
    };
    let find = |shape: Shape| -> Option<String> {
        if shape == Shape::Layers && ns == "minecraft" && (path == "snow_block" || path == "snow") {
            return Some("minecraft:snow".into());
        }
        if own_shape == Some(shape) && shape == Shape::Layers && known.exists(name) {
            return Some(name.to_owned());
        }
        for base in bases(path) {
            // The block's own namespace first, then the others'.
            for (pns, p) in profiles.iter().filter(|(pns, _)| *pns == ns).chain(profiles.iter().filter(|(pns, _)| *pns != ns)) {
                for suffix in p.suffixes.get(&shape).into_iter().flatten() {
                    let id = format!("{pns}:{base}{suffix}");
                    if known.exists(&id) {
                        return Some(id);
                    }
                }
            }
        }
        by_recipe(shape)
    };
    let slab = if own_shape == Some(Shape::Slab) && known.exists(name) {
        Some(name.to_owned())
    } else {
        let named = find(Shape::Slab);
        match (named, by_recipe(Shape::Slab)) {
            (Some(n), Some(r)) if !known.has_property(&n, "layers") && known.has_property(&r, "layers") => Some(r),
            (n, r) => n.or(r),
        }
    };
    let slab_layers = slab.as_deref().is_some_and(|s| known.has_property(s, "layers"));
    Family {
        layers: find(Shape::Layers),
        slab,
        slab_layers,
        stairs: find(Shape::Stairs),
        vertical_slab: find(Shape::VerticalSlab),
        corner: find(Shape::Corner),
        stand_in: None,
    }
}

// ---------------------------------------------------------------- pieces --

/// The four sides, clockwise from north, as the game names a facing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    North,
    East,
    South,
    West,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::North, Side::East, Side::South, Side::West];

    pub const fn id(self) -> &'static str {
        match self {
            Side::North => "north",
            Side::East => "east",
            Side::South => "south",
            Side::West => "west",
        }
    }

    pub const fn opposite(self) -> Side {
        match self {
            Side::North => Side::South,
            Side::East => Side::West,
            Side::South => Side::North,
            Side::West => Side::East,
        }
    }

    /// The step to the neighbour on this side.
    pub const fn step(self) -> (i32, i32) {
        match self {
            Side::North => (0, -1),
            Side::East => (1, 0),
            Side::South => (0, 1),
            Side::West => (-1, 0),
        }
    }
}

/// The shape of a stair, as the game names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StairShape {
    Straight,
    InnerRight,
    OuterRight,
}

impl StairShape {
    pub const fn id(self) -> &'static str {
        match self {
            StairShape::Straight => "straight",
            StairShape::InnerRight => "inner_right",
            StairShape::OuterRight => "outer_right",
        }
    }
}

/// A partial block, as placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `n` eighths (1 to 7).
    Layers(u8),
    /// A bottom slab, `n` eighths high (4 for a plain slab).
    Slab(u8),
    Stairs(Side, StairShape),
    /// Against the side it faces.
    VerticalSlab(Side),
    /// A corner piece, facing the higher corner (its right, as a stair's).
    Corner(Side),
}

impl Kind {
    pub fn shape(self) -> Shape {
        match self {
            Kind::Layers(_) => Shape::Layers,
            Kind::Slab(_) => Shape::Slab,
            Kind::Stairs(..) => Shape::Stairs,
            Kind::VerticalSlab(_) => Shape::VerticalSlab,
            Kind::Corner(_) => Shape::Corner,
        }
    }

    /// How high it is drawn, in eighths (the 3D View draws every piece as
    /// a box: stairs three quarters high, vertical slabs and corners half).
    pub fn eighths(self) -> u8 {
        match self {
            Kind::Layers(n) | Kind::Slab(n) => n,
            Kind::Stairs(..) => 6,
            Kind::VerticalSlab(_) | Kind::Corner(_) => 4,
        }
    }
}

/// A piece at height `y` of its column; `replaces` when it takes the place
/// of the column's top block (the land's precise height under the block's
/// middle), else it lies on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub y: i32,
    pub kind: Kind,
    pub replaces: bool,
}

/// A column to smooth, from the heights: its top (`y1`, the block over
/// its top block), its precise height in eighths over the bottom of its
/// top block (4 to 12), and the neighbours one block higher (`up`: bit k
/// for side k of [`Side::ALL`]; `diag`: bit k for the corner between side
/// k and the next clockwise), two or more higher (`cliff`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    pub cell: u16,
    pub y1: i32,
    pub eighths: u8,
    pub up: u8,
    pub diag: u8,
    pub cliff: u8,
    /// The neighbours whose land lies under its top block's top (bit k for
    /// side k): the sides of its top block that show; `down2`, under the
    /// top of the block under it.
    pub down: u8,
    pub down2: u8,
    /// The smoothed surface of the neighbour on each side (`beside`, by
    /// side) and across each corner (`across`, as `diag`), in eighths over
    /// its top block's top (8: a block higher); `i8::MIN` where there is
    /// no land. A step's piece goes only where it carries the surface on.
    pub beside: [i8; 4],
    pub across: [i8; 4],
    pub terrain: TerrainId,
    /// A slab chosen by hand (the Smoothing brush), whatever the block.
    pub block: Option<BlockId>,
    /// The level of the water on the column ([`crate::tile::Tile::fluid`]):
    /// a piece in a block under it is waterlogged, the shallowest step of
    /// layered ground under a lake's waterline included.
    pub water: i16,
    /// Which of its blocks water touches, over it or beside it: bit 0 its
    /// top block, bit 1 the one under it, bit 2 the place over its top.
    /// The game's snow, which holds no water, does not last there: water
    /// runs into it.
    pub wet: u8,
    /// Where the map is only added to ([`SmoothSettings::added`]), the
    /// eighths laid over the top block, which stays ([`laid_over`]); `None`
    /// where the piece is [`choose`]'s.
    pub over: Option<u8>,
}

/// How far from a smooth cover of layers the ground beside it is raised to
/// meet it, in columns (see [`SmoothSettings::added`]).
const BLEND: i32 = 3;

/// The pieces of `n` eighths laid over a column's top block, from the
/// first block over it up: layers (a whole block of them, then the rest),
/// or one slab, by eighths or by halves, where its block has no layers.
pub fn laid_over(n: u8, may: ShapeSet, slab_layers: bool) -> [Option<Kind>; 2] {
    if n == 0 {
        [None, None]
    } else if may.has(Shape::Layers) {
        [Some(Kind::Layers(n.min(8))), (n > 8).then(|| Kind::Layers((n - 8).min(8)))]
    } else if may.has(Shape::Slab) && slab_layers {
        [Some(Kind::Slab(n.min(7))), None]
    } else {
        [(may.has(Shape::Slab) && n >= 3).then_some(Kind::Slab(4)), None]
    }
}

/// What the covers painted on a column lay there: nothing, layers of a
/// smooth cover (the land beside is raised to meet them), or anything else
/// (plants, whole blocks).
#[derive(Clone, Copy, PartialEq)]
enum Laid {
    Nothing,
    Layers,
    Other,
}

/// What lies on column `i` of `tile`, at `(x, z)`, its ground's top at `y1`.
fn laid_on(tile: &crate::tile::Tile, reg: &Registry, seed: u64, i: usize, (x, y1, z): (i32, i32, i32)) -> Laid {
    let under = if tile.stacked.has(i) { tile.stacked.covers_under(i) } else { Vec::new() };
    let mut on = Laid::Nothing;
    for c in under.into_iter().chain([tile.cover.get(i)]) {
        let Some(def) = reg.cover(c).filter(|d| !d.removed) else { continue };
        let Some(g) = def.growth_at(x, y1, z, seed) else { continue };
        let Some((state, _)) = def.plants.get(g.plant).filter(|p| !p.0.ends_with(":air")) else { continue };
        if def.smooth && def.is_laid() && crate::surface_layers::is_ground_layer(state) {
            return Laid::Layers;
        }
        on = Laid::Other;
    }
    on
}

/// Whether the block of layers `id` gives way to water beside it or over it
/// (the game's snow; a mod's layers hold it, or are solid).
pub fn washes_away(id: &str) -> bool {
    id == "minecraft:snow"
}

/// The piece of a column, of the shapes it `may` use (those allowed and
/// its block has), and whether its slab goes by eighths.
pub fn choose(c: &Column, may: ShapeSet, slab_layers: bool) -> Option<Piece> {
    let e = c.eighths;
    // Its precise height: a part of a block over or in place of its top.
    let by_eighths = |kind: fn(u8) -> Kind| match e {
        0..=7 => Some(Piece { y: c.y1 - 1, kind: kind(e.max(1)), replaces: true }),
        8 => None,
        _ => Some(Piece { y: c.y1, kind: kind((e - 8).min(7)), replaces: false }),
    };
    // By eighths, the piece of its own height is the land's surface: the
    // top block's floor plus its eighths, one continuous surface with its
    // neighbours'. Nothing of a step beside raises it (half a block of
    // layers at a step's foot made bands across every slope), and a column
    // whole to the eighth stays whole.
    // A slab by eighths likewise keeps its own height, a step's stair
    // only where the column is whole to the eighth.
    if may.has(Shape::Layers) {
        return by_eighths(Kind::Layers);
    }
    let eighths = may.has(Shape::Slab) && slab_layers;
    let height = if eighths {
        by_eighths(Kind::Slab)
    } else if may.has(Shape::Slab) {
        // By halves: under its middle, a slab in its place; a quarter
        // over, a slab on it.
        match e {
            0..=5 => Some(Piece { y: c.y1 - 1, kind: Kind::Slab(4), replaces: true }),
            10.. => Some(Piece { y: c.y1, kind: Kind::Slab(4), replaces: false }),
            _ => None,
        }
    } else {
        None
    };
    // A step up beside it: what fills its foot, on the column, only where
    // the piece carries the surface on: the land beside a block higher to
    // within its precision (an eighth, or a quarter for slabs by halves),
    // and the land across from it not lower than a block. A stair or a
    // vertical slab under land half a block higher, or on a ledge over a
    // drop, stood a block over the slope on both sides: thin plates and a
    // checker of steps at the slope's period. Against a cliff (two blocks
    // or more), nothing: the whole blocks stand as the wall's foot.
    let on = |kind| Some(Piece { y: c.y1, kind, replaces: false });
    let slack = if eighths { 1 } else { 2 };
    let level = |r: i8| (8 - slack..=8 + slack).contains(&(r as i32));
    let held = |r: i8| r as i32 >= -8 - slack;
    let ups: Vec<usize> = (0..4).filter(|&k| c.up & (1 << k) != 0 && level(c.beside[k]) && held(c.beside[(k + 2) % 4])).collect();
    let step = if !ups.is_empty() {
        let corner = (0..4).find(|&k| ups.contains(&k) && ups.contains(&((k + 1) % 4)));
        if may.has(Shape::Stairs) {
            match (corner, ups.len()) {
                (Some(k), 2) => on(Kind::Stairs(Side::ALL[k], StairShape::InnerRight)),
                (_, 1) => on(Kind::Stairs(Side::ALL[ups[0]], StairShape::Straight)),
                _ => on(Kind::Slab(4)),
            }
        } else if ups.len() == 1 && c.cliff == 0 && may.has(Shape::VerticalSlab) {
            on(Kind::VerticalSlab(Side::ALL[ups[0]]))
        } else if may.has(Shape::Slab) {
            on(Kind::Slab(4))
        } else {
            None
        }
    } else if c.up == 0 && c.cliff == 0 && c.diag.count_ones() == 1 {
        // An outer corner: only the land across a corner is higher.
        let k = c.diag.trailing_zeros() as usize;
        if !level(c.across[k]) || !held(c.across[(k + 2) % 4]) {
            None
        } else if may.has(Shape::Corner) {
            on(Kind::Corner(Side::ALL[k]))
        } else if may.has(Shape::Stairs) {
            on(Kind::Stairs(Side::ALL[k], StairShape::OuterRight))
        } else {
            None
        }
    } else {
        None
    };
    // A piece of its own height wins, unless it lies on the column where a
    // step's piece would (the step shapes the foot better).
    match (height, step) {
        (Some(h), Some(s)) if !h.replaces && !eighths => Some(s.max_by_height(h)),
        (Some(h), _) => Some(h),
        (None, s) => s,
    }
}

/// The whole blocks of a column smoothed with layers made eight layers
/// (`Kind::Layers(8)`, a whole block of them), from the top: its top block
/// where a side of it shows (the land beside lower) and its own layers do
/// not take its place, the block under it where a side of that one shows.
/// The layers then wrap the step as well as cover its top, as WorldPainter
/// lays its smooth covers (up to a block and a half of them on a gentle
/// slope), and no side of a whole block shows a band at every whole block
/// of a slope.
pub fn sheath(c: &Column, may: ShapeSet) -> [Option<i32>; 2] {
    if !may.has(Shape::Layers) {
        return [None, None];
    }
    [(c.down != 0 && c.eighths >= 8).then_some(c.y1 - 1), (c.down2 != 0).then_some(c.y1 - 2)]
}

impl Piece {
    fn max_by_height(self, o: Piece) -> Piece {
        if o.kind.eighths() > self.kind.eighths() && matches!(self.kind, Kind::Slab(_) | Kind::Layers(_)) { o } else { self }
    }
}

// ----------------------------------------------------------- the brush --

/// The value of a column of the slabs plane that follows the map.
pub const FOLLOW: u16 = 0;
/// Smoothed here, whatever the map's switch.
pub const AUTO: u16 = 1;
/// Not smoothed here, whatever the map's switch.
pub const OFF: u16 = 0x7fff;
/// The bit of a slab chosen by hand that also asks for its stairs.
pub const STAIRS: u16 = 0x8000;

/// The value of a column of the slabs plane with a slab chosen by hand
/// (`block`), or smoothed here as the map's terrains ask (`None`).
pub fn value(block: Option<BlockId>, stairs: bool) -> u16 {
    match block {
        Some(b) => (b.0 + 2).min(OFF - 1) | if stairs { STAIRS } else { 0 },
        None => AUTO,
    }
}

/// What a value of the slabs plane asks for: `None` to follow the map
/// (0), `Some(None)` not to smooth, else whether to smooth and with which
/// slab chosen by hand (and its stairs).
pub fn decode(v: u16) -> Option<Option<(Option<BlockId>, bool)>> {
    match v & !STAIRS {
        FOLLOW => None,
        OFF => Some(None),
        AUTO => Some(Some((None, false))),
        n => Some(Some((Some(BlockId(n - 2)), v & STAIRS != 0))),
    }
}

/// The columns of the ground tile at `pos` to smooth, by cell, as the map
/// (`settings`) and the brush ask, from the ground's heights, its own and
/// its neighbours' (across tiles). Empty where nothing is smoothed.
pub fn plan_tile(dim: &Dimension, reg: &Registry, seed: u64, settings: &SmoothSettings, pos: TilePos) -> Vec<Column> {
    let ground = dim.ground();
    let Some(here) = ground.view(pos) else { return Vec::new() };
    // A stream's bed and banks are smoothed when its profile asks, whatever
    // the map's switch (but where the brush says not to).
    let streams = here.stream_marks.uniform_value() != Some(0);
    if !settings.on && here.slabs.uniform_value() == Some(FOLLOW) && !streams {
        return Vec::new();
    }
    // The tiles around, read when a column at an edge needs one.
    let mut near: HashMap<(i32, i32), Option<TileRef>> = HashMap::new();
    // The heights two blocks around the tile, read once, and the surface
    // each column is smoothed to over one block around: its height low-
    // passed (1-2-1 over its 3×3, only of the land within a block of its
    // own, so that a cliff's foot and top keep theirs) and rounded to the
    // eighth. Rounding the height alone drew the eighths' contours as a
    // moiré of small steps across large slopes, a column's noise against
    // its neighbours' (a test of ramps measured an ordered dither rougher,
    // the low-pass smoother than rounding alone).
    const M: i32 = 2;
    let side = (TILE_SIZE + 2 * M) as usize;
    let at = |lx: i32, lz: i32| (lz + M) as usize * side + (lx + M) as usize;
    let (mut raw, mut wet) = (vec![None; side * side], vec![false; side * side]);
    let mut level = vec![crate::NO_FLUID; side * side];
    for lz in -M..TILE_SIZE + M {
        for lx in -M..TILE_SIZE + M {
            let n = neighbour_height(ground, &here, pos, &mut near, lx, lz);
            raw[at(lx, lz)] = n.map(|n| n.0);
            level[at(lx, lz)] = n.map_or(crate::NO_FLUID, |n| n.1);
            wet[at(lx, lz)] = level[at(lx, lz)] != crate::NO_FLUID;
        }
    }
    let mut surface: Vec<Option<(i32, u8)>> = vec![None; side * side];
    // The same surface, not rounded, over the top block's top.
    let mut fine = vec![0.0f32; if settings.added { side * side } else { 0 }];
    for lz in -1..TILE_SIZE + 1 {
        for lx in -1..TILE_SIZE + 1 {
            let Some(h) = raw[at(lx, lz)] else { continue };
            // By opposite pairs, both within a block and the column between
            // them, so that a ramp keeps its height to its edge and a crest,
            // a hollow or a terrace's edge its own; under water and beside
            // it, the height as it is (pieces waterlogged by their eighths
            // against the water's, banks not lowered under its surface).
            let (mut sum, mut weight) = (4.0 * h, 4.0);
            for (dx, dz) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                if wet[at(lx, lz)] {
                    break;
                }
                let near = |dx: i32, dz: i32| raw[at(lx + dx, lz + dz)].filter(|n| (n - h).abs() < 1.0 && !wet[at(lx + dx, lz + dz)]);
                if let Some((a, b)) = near(dx, dz).zip(near(-dx, -dz)).filter(|(a, b)| (a - h) * (h - b) > 0.0) {
                    let w = ((2 - dx.abs()) * (2 - dz.abs())) as f32;
                    sum += w * (a + b);
                    weight += 2.0 * w;
                }
            }
            let y1 = crate::compose::block_top(h);
            let eighths = ((sum / weight - (y1 - 1) as f32) * 8.0).round().clamp(4.0, 12.0) as u8;
            surface[at(lx, lz)] = Some((y1, eighths));
            if let Some(f) = fine.get_mut(at(lx, lz)) {
                *f = sum / weight - y1 as f32;
            }
        }
    }
    // A neighbour's surface over the column's top block's top, in eighths.
    let rel = |y1: i32, lx: i32, lz: i32| surface[at(lx, lz)].map_or(i8::MIN, |(t, e)| ((t - 1 - y1) * 8 + e as i32).clamp(-127, 127) as i8);
    // Where the map is only added to: what lies on the columns, as far
    // around as the ground is raised to meet it.
    let wide = (TILE_SIZE + 2 * BLEND) as usize;
    let beyond = |lx: i32, lz: i32| (lz + BLEND) as usize * wide + (lx + BLEND) as usize;
    let mut laid = vec![(Laid::Nothing, 0.0f32); if settings.added { wide * wide } else { 0 }];
    if settings.added {
        let (ox, oz) = pos.origin();
        for lz in -BLEND..TILE_SIZE + BLEND {
            for lx in -BLEND..TILE_SIZE + BLEND {
                let Some((h, _)) = neighbour_height(ground, &here, pos, &mut near, lx, lz) else { continue };
                let (tx, tz) = (lx.div_euclid(TILE_SIZE), lz.div_euclid(TILE_SIZE));
                let there = if (tx, tz) == (0, 0) { Some(&here) } else { near.get(&(tx, tz)).and_then(|t| t.as_ref()) };
                let Some(tile) = there else { continue };
                let (x, z) = (ox + lx, oz + lz);
                laid[beyond(lx, lz)] = (laid_on(tile, reg, seed, local_index(x, z), (x, crate::compose::block_top(h), z)), h);
            }
        }
    }
    // The eighths laid over a column with nothing on it: its surface half a
    // block over its precise height, so that it is never under its whole
    // blocks and as smooth as the land; a smooth cover of layers lies a
    // block over it, so beside one the ground rises to it by an eighth a
    // column, on land as high as a walk from there.
    let over = |lx: i32, lz: i32| -> u8 {
        let (_, h) = laid[beyond(lx, lz)];
        let mut lift = 0.5f32;
        for dz in -BLEND..=BLEND {
            for dx in -BLEND..=BLEND {
                let k = ((dx * dx + dz * dz) as f32).sqrt().ceil();
                if k <= BLEND as f32 && let (Laid::Layers, there) = laid[beyond(lx + dx, lz + dz)] && (there - h).abs() <= k {
                    lift = lift.max(1.0 - k / 8.0);
                }
            }
        }
        let n = ((fine[at(lx, lz)] + lift) * 8.0).round() as i32;
        n.clamp(0, if lift > 0.5 { 16 } else { 7 }) as u8
    };
    let mut out = Vec::new();
    for lz in 0..TILE_SIZE {
        for lx in 0..TILE_SIZE {
            let i = local_index(lx, lz);
            let block = match decode(here.slabs.get(i)) {
                None if settings.on || (streams && here.stream_marks.get(i) & (crate::streams::BED | crate::streams::BANK) != 0) => None,
                None | Some(None) => continue,
                Some(Some((b, _))) => b,
            };
            let Some((y1, eighths)) = surface[at(lx, lz)] else { continue };
            let (mut up, mut diag, mut cliff, mut down, mut down2) = (0u8, 0u8, 0u8, 0u8, 0u8);
            let (mut beside, mut across) = ([i8::MIN; 4], [i8::MIN; 4]);
            // The water over it, from its top up.
            let own = level[at(lx, lz)];
            let mut touched = if own != crate::NO_FLUID && own as i32 > y1 { 0b101 } else { 0 };
            for (k, side) in Side::ALL.into_iter().enumerate() {
                let (dx, dz) = side.step();
                let n = raw[at(lx + dx, lz + dz)];
                match n.map(crate::compose::block_top) {
                    Some(t) if t == y1 + 1 => up |= 1 << k,
                    Some(t) if t >= y1 + 2 => cliff |= 1 << k,
                    _ => {}
                }
                // The water beside it, over the land there.
                let there = level[at(lx + dx, lz + dz)];
                if there != crate::NO_FLUID && let Some(n) = n {
                    for (bit, y) in [(1, y1 - 1), (2, y1 - 2), (4, y1)] {
                        if (crate::compose::block_top(n)..there as i32).contains(&y) {
                            touched |= bit;
                        }
                    }
                }
                // A side shows where the land beside lies under its top by
                // more than half an eighth.
                if let Some(n) = n {
                    down |= ((n < y1 as f32 - 1.0 / 16.0) as u8) << k;
                    down2 |= ((n < (y1 - 1) as f32 - 1.0 / 16.0) as u8) << k;
                }
                let (ex, ez) = Side::ALL[(k + 1) % 4].step();
                if raw[at(lx + dx + ex, lz + dz + ez)].map(crate::compose::block_top) == Some(y1 + 1) {
                    diag |= 1 << k;
                }
                beside[k] = rel(y1, lx + dx, lz + dz);
                across[k] = rel(y1, lx + dx + ex, lz + dz + ez);
            }
            // Only added to: nothing under water, beside water as high as the
            // land or on a column that has something on it.
            let over = if !settings.added {
                None
            } else if touched & 4 != 0 || laid[beyond(lx, lz)].0 != Laid::Nothing {
                continue;
            } else {
                Some(over(lx, lz))
            };
            out.push(Column { over, cell: i as u16, y1, eighths, up, diag, cliff, down, down2, beside, across, terrain: TerrainId(here.terrain.get(i)), block, water: here.fluid.get(i), wet: touched });
        }
    }
    out
}

/// The height of the ground at `(lx, lz)` from tile `pos`'s corner, in
/// `here` or a tile around it (read once into `near`), and the level of the
/// water on it.
fn neighbour_height<'a>(ground: &'a crate::level::Level, here: &crate::tile::Tile, pos: TilePos, near: &mut HashMap<(i32, i32), Option<TileRef<'a>>>, lx: i32, lz: i32) -> Option<(f32, i16)> {
    if (0..TILE_SIZE).contains(&lx) && (0..TILE_SIZE).contains(&lz) {
        let i = local_index(lx, lz);
        return Some((here.top.get(i), here.fluid.get(i)));
    }
    let (tx, tz) = (lx.div_euclid(TILE_SIZE), lz.div_euclid(TILE_SIZE));
    let tile = near.entry((tx, tz)).or_insert_with(|| ground.view(pos.offset(tx, tz)));
    let (ox, oz) = pos.origin();
    tile.as_ref().map(|t| {
        let i = local_index(ox + lx, oz + lz);
        (t.top.get(i), t.fluid.get(i))
    })
}

/// Paint the whole map's slabs plane with `value` (FOLLOW clears it),
/// within the selection when there is one.
pub fn fill_slabs(edit: &mut crate::history::Edit, value: u16) {
    let positions: Vec<TilePos> = edit.level().positions().collect();
    let selection = edit.dim().selection.clone();
    let rect = positions.iter().fold(crate::coords::BlockRect::new(0, 0, 0, 0), |r, p| {
        let t = p.rect();
        if r.is_empty() { t } else { crate::coords::BlockRect::new(r.x0.min(t.x0), r.z0.min(t.z0), r.x1.max(t.x1), r.z1.max(t.z1)) }
    });
    edit.par_tiles(positions, rect, false, |pos, _, tile| {
        if tile.bottom.is_some() {
            return;
        }
        let (ox, oz) = pos.origin();
        match &selection {
            None => tile.slabs = crate::plane::Plane::Uniform(value),
            Some(sel) => {
                for lz in 0..TILE_SIZE {
                    for lx in 0..TILE_SIZE {
                        if sel.get(ox + lx, oz + lz) >= crate::selection::HALF {
                            tile.slabs.set(local_index(lx, lz), value);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;
    use crate::tile::Tile;
    use crate::world::{World, WorldMeta};

    fn mods() -> HashMap<String, Vec<String>> {
        let props = |p: &str| p.split(',').map(String::from).collect::<Vec<_>>();
        HashMap::from([
            ("conquest:grass_block_layer".into(), props("layers")),
            ("conquest:sand_layer".into(), props("layers")),
            ("conquest:gray_limestone_slab".into(), props("layers,type,waterlogged")),
            ("conquest:gray_limestone_stairs".into(), props("facing,half,shape,waterlogged")),
            ("conquest:gray_limestone_vertical_slab".into(), props("extension_toggle,facing,layer,waterlogged")),
            ("conquest:gray_limestone_corner_slab".into(), props("facing,type,waterlogged")),
        ])
    }

    fn vanilla(id: &str) -> bool {
        ["minecraft:stone_slab", "minecraft:stone_stairs", "minecraft:oak_slab", "minecraft:oak_stairs", "minecraft:stone_brick_slab", "minecraft:snow"].contains(&id)
    }

    fn fake_profile() -> SmoothProfile {
        serde_json::from_str(r#"{"suffixes": {"layers": ["_layer"], "slab": ["_slab"], "stairs": ["_stairs"], "vertical_slab": ["_vertical_slab"], "corner": ["_corner_slab"]}, "defaults": [{"match": ["grass", "sand"], "shapes": ["layers"]}]}"#).unwrap()
    }

    #[test]
    fn families_are_found_by_name_in_every_namespace() {
        let m = mods();
        let known = Known { vanilla: &vanilla, mods: &m, families: crate::block_families::none() };
        let f = family("minecraft:stone", &known);
        assert_eq!((f.slab.as_deref(), f.stairs.as_deref(), f.layers.as_deref()), (Some("minecraft:stone_slab"), Some("minecraft:stone_stairs"), None));
        assert_eq!(family("minecraft:oak_planks", &known).slab.as_deref(), Some("minecraft:oak_slab"));
        assert_eq!(family("minecraft:stone_bricks", &known).slab.as_deref(), Some("minecraft:stone_brick_slab"));
        assert_eq!(family("minecraft:snow_block", &known).layers.as_deref(), Some("minecraft:snow"));
        assert!(family("minecraft:dirt", &known).shapes().is_empty());
        // A slab chosen by hand is its own slab, with its stairs.
        let oak = family("minecraft:oak_slab", &known);
        assert_eq!((oak.slab.as_deref(), oak.stairs.as_deref()), (Some("minecraft:oak_slab"), Some("minecraft:oak_stairs")));
    }

    #[test]
    fn the_shape_follows_the_precise_height() {
        // The land beside a block higher where `up`, two where `cliff`, level
        // elsewhere; across a corner a block higher where `diag`.
        let c = |e: u8, up: u8, diag: u8, cliff: u8| {
            let beside = std::array::from_fn(|k| if up & (1 << k) != 0 { 8 } else if cliff & (1 << k) != 0 { 16 } else { 0 });
            let across = std::array::from_fn(|k| if diag & (1 << k) != 0 { 8 } else { 0 });
            Column { over: None, cell: 0, y1: 64, eighths: e, up, diag, cliff, down: 0, down2: 0, beside, across, terrain: TerrainId(0), block: None, water: crate::NO_FLUID, wet: 0 }
        };
        let layers = ShapeSet::of(&[Shape::Layers]);
        // Three eighths under the top block's top: three eighths in its place.
        assert_eq!(choose(&c(5, 0, 0, 0), layers, false), Some(Piece { y: 63, kind: Kind::Layers(5), replaces: true }));
        assert_eq!(choose(&c(8, 0, 0, 0), layers, false), None);
        assert_eq!(choose(&c(11, 0, 0, 0), layers, false), Some(Piece { y: 64, kind: Kind::Layers(3), replaces: false }));
        // Slabs by halves, or by eighths when the slab has layers.
        let slab = ShapeSet::of(&[Shape::Slab]);
        assert_eq!(choose(&c(5, 0, 0, 0), slab, false).map(|p| (p.y, p.kind)), Some((63, Kind::Slab(4))));
        assert_eq!(choose(&c(7, 0, 0, 0), slab, false), None);
        assert_eq!(choose(&c(10, 0, 0, 0), slab, false).map(|p| (p.y, p.kind)), Some((64, Kind::Slab(4))));
        assert_eq!(choose(&c(6, 0, 0, 0), slab, true).map(|p| p.kind), Some(Kind::Slab(6)));
        // Steps: a stair facing the step, an inner stair in an inner corner,
        // an outer one (or a corner piece) at an outer corner, a vertical
        // slab where the block has no stairs; at a cliff's foot, nothing.
        let all = ShapeSet::of(&Shape::ALL);
        let rock = ShapeSet::of(&[Shape::Slab, Shape::Stairs]);
        assert_eq!(choose(&c(8, 0b0001, 0, 0), rock, false).map(|p| p.kind), Some(Kind::Stairs(Side::North, StairShape::Straight)));
        assert_eq!(choose(&c(8, 0b0011, 0, 0), rock, false).map(|p| p.kind), Some(Kind::Stairs(Side::North, StairShape::InnerRight)));
        assert_eq!(choose(&c(8, 0, 0b0010, 0), rock, false).map(|p| p.kind), Some(Kind::Stairs(Side::East, StairShape::OuterRight)));
        let pieces = ShapeSet::of(&[Shape::Slab, Shape::Stairs, Shape::VerticalSlab, Shape::Corner]);
        assert_eq!(choose(&c(8, 0, 0b0010, 0), pieces, false).map(|p| p.kind), Some(Kind::Corner(Side::East)));
        assert_eq!(choose(&c(8, 0b0100, 0, 0), ShapeSet::of(&[Shape::VerticalSlab]), false).map(|p| p.kind), Some(Kind::VerticalSlab(Side::South)));
        assert_eq!(choose(&c(8, 0, 0, 0b0100), ShapeSet::of(&[Shape::VerticalSlab]), false), None);
        // By eighths, its own height whatever rises beside (testers: half a
        // block of layers at the foot of every step made bands on slopes).
        for (up, cliff) in [(0b0001, 0), (0, 0b0001), (0b0011, 0b0100)] {
            assert_eq!(choose(&c(8, up, 0, cliff), layers, false), None);
            assert_eq!(choose(&c(10, up, 0, cliff), layers, false), Some(Piece { y: 64, kind: Kind::Layers(2), replaces: false }));
            assert_eq!(choose(&c(12, up, 0, cliff), all, false), Some(Piece { y: 64, kind: Kind::Layers(4), replaces: false }));
            assert_eq!(choose(&c(5, up, 0, cliff), layers, false), Some(Piece { y: 63, kind: Kind::Layers(5), replaces: true }));
            assert_eq!(choose(&c(9, up, 0, cliff), ShapeSet::of(&[Shape::Slab, Shape::Stairs]), true).map(|p| p.kind), Some(Kind::Slab(1)));
        }
        assert_eq!(choose(&c(8, 0b0001, 0, 0), ShapeSet::NONE, false), None);
        // The top block eight layers where a side of it shows, under layers
        // of its own over it or none.
        let low = |e: u8| Column { down: 0b0100, ..c(e, 0, 0, 0) };
        assert_eq!(sheath(&low(8), layers), [Some(63), None]);
        assert_eq!(sheath(&low(12), layers), [Some(63), None]);
        assert_eq!(sheath(&low(7), layers), [None, None]);
        assert_eq!(sheath(&Column { down2: 1, ..low(5) }, layers), [None, Some(62)]);
        assert_eq!(sheath(&c(10, 0, 0, 0), layers), [None, None]);
        assert_eq!(sheath(&low(10), ShapeSet::of(&[Shape::Slab])), [None, None]);
        // A steep slope, the land two blocks higher beside: whole blocks, no
        // stair nor vertical slab standing at the wall's foot (Conquest's
        // stood as plates over the slope).
        assert_eq!(choose(&c(8, 0, 0, 0b0100), rock, false), None);
        assert_eq!(choose(&c(8, 0, 0, 0b0100), pieces, true), None);
        // A step's piece only where it carries the surface on: the land
        // beside a block higher to the eighth (a quarter by halves), and
        // the land across not more than a block lower.
        let step = |beside: [i8; 4]| Column { beside, ..c(8, 0b0001, 0, 0) };
        let stair = Some(Kind::Stairs(Side::North, StairShape::Straight));
        assert_eq!(choose(&step([9, 0, 0, 0]), pieces, true).map(|p| p.kind), stair);
        assert_eq!(choose(&step([4, 0, 0, 0]), pieces, true), None, "half a block higher");
        assert_eq!(choose(&step([10, 0, 0, 0]), pieces, true), None);
        assert_eq!(choose(&step([10, 0, 0, 0]), rock, false).map(|p| p.kind), stair);
        assert_eq!(choose(&step([8, 0, -8, 0]), pieces, true).map(|p| p.kind), stair, "a staircase");
        assert_eq!(choose(&step([8, 0, -12, 0]), pieces, true), None, "a ledge over a drop");
        assert_eq!(choose(&Column { across: [4, 0, 0, 0], ..c(8, 0, 0b0001, 0) }, pieces, true), None);
    }

    /// Conquest Reforged has every piece of its soils (grass, gravel, sand,
    /// mycelium, dirt) and of its mudstones (the game's terracottas) and
    /// dripstone: by default the smoothing takes them all, so that steep
    /// slopes of soil take stairs and vertical slabs, not layers alone
    /// (whole steps where the land climbs more than a block a column), and
    /// dirt, which has no layers there, is smoothed at all.
    #[test]
    fn conquest_soils_and_mudstones_take_every_piece() {
        let all = ShapeSet::of(&Shape::ALL);
        for name in ["minecraft:grass_block", "minecraft:gravel", "minecraft:red_sand", "minecraft:mycelium", "minecraft:dirt", "minecraft:terracotta", "minecraft:orange_terracotta", "minecraft:dripstone_block", "conquest:orange_mudstone"] {
            assert_eq!(default_shapes(name), all, "{name}");
        }
    }

    /// The user's caldera, its floor of the game's moss: neither the game
    /// nor Conquest Reforged has a piece of it, so it stayed whole blocks
    /// in a map smoothed all around. It takes the pieces of the mod's
    /// nearest moss, rooted dirt those of dirt; without the mod, none.
    #[test]
    fn a_block_without_pieces_takes_those_of_its_stand_in() {
        let mods: HashMap<String, Vec<String>> = [
            ("conquest:light_green_sphagnum_moss_block", ""),
            ("conquest:light_green_sphagnum_moss_block_layer", "layers"),
            ("conquest:light_green_sphagnum_moss_block_stairs", "facing"),
            ("conquest:loamy_dirt_slab", "layers"),
            ("conquest:gravel_layer", "layers"),
        ]
        .into_iter()
        .map(|(k, p)| (k.to_owned(), if p.is_empty() { Vec::new() } else { vec![p.to_owned()] }))
        .collect();
        let name_of = |id: &str| (id == "minecraft:dirt").then(|| "Loamy Dirt".to_owned());
        let families = crate::block_families::BlockFamilies::from_recipes([("minecraft:dirt", "conquest:loamy_dirt_slab")], &name_of);
        let vanilla = |id: &str| ["minecraft:moss_block", "minecraft:dirt", "minecraft:rooted_dirt", "minecraft:gravel"].contains(&id);
        let known = Known { vanilla: &vanilla, mods: &mods, families: &families };
        let moss = family("minecraft:moss_block", &known);
        assert_eq!(moss.layers.as_deref(), Some("conquest:light_green_sphagnum_moss_block_layer"));
        assert_eq!(moss.stairs.as_deref(), Some("conquest:light_green_sphagnum_moss_block_stairs"));
        assert_eq!(moss.stand_in.as_deref(), Some("conquest:light_green_sphagnum_moss_block"));
        let rooted = family("minecraft:rooted_dirt", &known);
        assert_eq!((rooted.slab.as_deref(), rooted.slab_layers), (Some("conquest:loamy_dirt_slab"), true));
        // A block with pieces keeps its own.
        let gravel = family("minecraft:gravel", &known);
        assert_eq!((gravel.layers.as_deref(), gravel.stand_in), (Some("conquest:gravel_layer"), None));
        let alone = Known { vanilla: &vanilla, mods: &HashMap::new(), families: crate::block_families::none() };
        assert_eq!(family("minecraft:moss_block", &alone), Family::default(), "the game alone has nothing for it");
    }

    #[test]
    fn profiles_add_suffixes_and_defaults_as_data() {
        let p = fake_profile();
        assert_eq!(p.suffixes[&Shape::Layers], ["_layer"]);
        assert_eq!(ShapeSet::of(&p.defaults[0].shapes), ShapeSet::of(&[Shape::Layers]));
        // Rock takes slabs and stairs (and more, of a mod's profile, where
        // the mod has them), snow layers; a block no rule names, none.
        let rock = default_shapes("minecraft:stone");
        assert!(rock.has(Shape::Slab) && rock.has(Shape::Stairs), "{rock:?}");
        assert!(default_shapes("minecraft:snow_block").has(Shape::Layers));
        // A block no rule names: its height, where it has layers or a slab.
        assert_eq!(default_shapes("minecraft:glowstone"), ShapeSet::of(&[Shape::Layers, Shape::Slab]));
        // Written as their names.
        let json = serde_json::to_string(&SmoothSettings { on: true, added: false, terrains: BTreeMap::from([("Grass".into(), ShapeSet::of(&[Shape::Layers, Shape::Stairs]))]) }).unwrap();
        assert_eq!(json, r#"{"on":true,"terrains":{"Grass":["layers","stairs"]}}"#);
        let back: SmoothSettings = serde_json::from_str(&json).unwrap();
        assert!(back.on && back.terrains["Grass"].has(Shape::Stairs));
    }

    #[test]
    fn a_tile_plans_its_columns_across_its_edges() {
        let mut world = World::new(WorldMeta::default());
        let dim = &mut world.dims[0];
        // Two tiles side by side: the east one a block higher; the west
        // one at 63.7 (its top block's middle at 63.5: 5 eighths over it).
        let (a, b) = (TilePos::new(0, 0), TilePos::new(1, 0));
        dim.ground_mut().insert(a, Tile::ground(63.7, 1, crate::NO_FLUID));
        dim.ground_mut().insert(b, Tile::ground(65.0, 1, crate::NO_FLUID));
        let settings = SmoothSettings { on: true, ..Default::default() };
        let plan = plan_tile(&world.dims[0], &world.registry, 0, &settings, a);
        assert_eq!(plan.len(), (TILE_SIZE * TILE_SIZE) as usize);
        let edge = plan.iter().find(|c| c.cell as usize == local_index(TILE_SIZE - 1, 5)).unwrap();
        assert_eq!((edge.y1, edge.eighths, edge.up, edge.diag), (64, 6, 0b0010, 0b0011));
        // Off by the brush, or the map's switch off: nothing.
        let mut h = History::new(4);
        h.begin("off", 0);
        fill_slabs(&mut h.edit(&mut world, 0), OFF);
        h.commit();
        assert!(plan_tile(&world.dims[0], &world.registry, 0, &settings, a).is_empty());
        assert!(plan_tile(&world.dims[0], &world.registry, 0, &SmoothSettings::default(), b).is_empty());
    }

    /// A map only added to ([`SmoothSettings::added`]): on a slope with a
    /// smooth cover of layers on half of it, no piece takes the place of a
    /// top block nor lies on a column with a cover, the bare ground is a
    /// ramp half a block over the land, and by the cover it rises to within
    /// an eighth of its layers. Nothing is added under water.
    #[test]
    fn ground_only_added_to_keeps_its_blocks_and_meets_the_covers() {
        use crate::registry::CoverDef;
        let mut world = World::new(WorldMeta::default());
        let mut c = CoverDef::new("Layers", [0; 3], &[("conquest:grass_block_layer[layers=8]", 1)], 1.0);
        (c.soil_only, c.height, c.smooth) = (false, [1, 1], true);
        let layers = world.registry.add_cover(c);
        let plant = world.registry.add_cover(CoverDef::new("Plants", [0; 3], &[("minecraft:poppy", 1)], 1.0));
        let height = |lx: i32| 60.0 + 0.125 * lx as f32;
        // The cover's edge is at the seam between two tiles.
        for t in 0..2 {
            let mut tile = Tile::ground(60.0, 1, crate::NO_FLUID);
            for lz in 0..TILE_SIZE {
                for lx in 0..TILE_SIZE {
                    let i = local_index(lx, lz);
                    tile.top.set(i, height(lx + t * TILE_SIZE));
                    if t == 1 {
                        tile.cover.set(i, layers);
                    } else if lz == 40 {
                        tile.cover.set(i, plant);
                    } else if lz > 100 {
                        tile.fluid.set(i, 90);
                    }
                }
            }
            world.dims[0].ground_mut().insert(TilePos::new(t, 0), tile);
        }
        let settings = SmoothSettings { on: true, added: true, ..Default::default() };
        assert!(!settings.cuts());
        assert!(plan_tile(&world.dims[0], &world.registry, 0, &settings, TilePos::new(1, 0)).is_empty(), "the covers as they are");
        let plan = plan_tile(&world.dims[0], &world.registry, 0, &settings, TilePos::new(0, 0));
        let at = |lx: i32, lz: i32| plan.iter().find(|c| c.cell as usize == local_index(lx, lz)).map(|c| c.y1 * 8 + c.over.expect("only added") as i32);
        assert_eq!((at(50, 40), at(50, 110)), (None, None), "nothing over a plant, nor under water");
        for lx in 1..TILE_SIZE {
            let land = (height(lx) * 8.0) as i32;
            // From the cover, a block over the land: 7, 6, 5 eighths, then 4
            // (3 where the fourth would be a whole block).
            let want = land + (8 - (TILE_SIZE - lx)).max(4);
            let got = at(lx, 10).unwrap();
            assert!(got == want || TILE_SIZE - lx > BLEND && got == want - 1, "at {lx}: {got} eighths, {want} wanted");
        }
        assert_eq!(at(TILE_SIZE - 1, 10).unwrap() + 2, (height(TILE_SIZE) * 8.0) as i32 + 8, "an eighth under the layers beside, on land an eighth higher");
        // Its pieces: layers past a block in two, a slab by halves in one.
        let (l, s) = (ShapeSet::of(&[Shape::Layers, Shape::Slab]), ShapeSet::of(&[Shape::Slab]));
        assert_eq!(laid_over(11, l, false), [Some(Kind::Layers(8)), Some(Kind::Layers(3))]);
        assert_eq!(laid_over(5, l, false), [Some(Kind::Layers(5)), None]);
        assert_eq!((laid_over(2, s, false), laid_over(5, s, false), laid_over(11, s, true)), ([None, None], [Some(Kind::Slab(4)), None], [Some(Kind::Slab(7)), None]));
    }
}
