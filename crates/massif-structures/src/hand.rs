//! Buildings placed by hand, moved about once they stand: a structure of
//! the game's, a schematic, or several at once, carried, turned, mirrored,
//! spread, raised, set back on the ground, the land under them levelled or
//! a foundation built down to it.
//!
//! What is placed keeps its blocks: a change here is the same building
//! elsewhere, never another draw of it. (Villages follow the land house by
//! house and are built again instead, see [`crate::placed::Recipe`].)
//!
//! [`lay`] works a change out on a copy of the map and [`apply`] writes it,
//! so that what is shown before it is made and what is made are the same
//! blocks.

use crate::build::is_sturdy;
use crate::ground::{Ground, MapGround};
use crate::library::Library;
use crate::nbt::{self, Compound};
use crate::placed::Recipe;
use crate::rng::Rng;
use crate::vanilla::{self, Adapted, Built, Group, Height};
use fastnbt::Value;
use massif_core::history::{Edit, History};
use massif_core::objects::{ObjectDef, transform_state, turn_xz};
use massif_core::structures::{Section, Structure};
use massif_core::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

/// How deep a foundation reaches at most, in blocks.
const DEEPEST: i32 = 64;

/// How far round a village the land it keeps blends into the new one.
const BLEND: i32 = 12;

/// The heights some columns are given.
type Heights = HashMap<(i32, i32), i32>;

/// The heights some columns have, `x, z, height`.
pub type Land = Vec<(i32, i32, f32)>;

/// How a building stands on the land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    /// The land left as it is.
    #[default]
    Leave,
    /// The land under it raised or cut to its floor, sloping back round it.
    Level,
    /// The land left where it is lower, a foundation built down to it; cut
    /// where it would come in.
    Found,
}

/// What is kept with a building placed by hand, beside its recipe (under
/// `hand` in it: a Massif that does not know it reads the recipe all the
/// same).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hand {
    /// The height of the ground it is made to stand on (the first free
    /// block): it moves with the building.
    pub line: i32,
    /// The columns it takes: `x0, z0, x1, z1`, the last ones out.
    pub area: [i32; 4],
    /// Mirrored, east and west swapped, before it was turned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirror: bool,
    #[serde(default)]
    pub stand: Stand,
    /// The foundation's block; empty: the building's own stone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// The foundation, as columns `x, z, y0, y1` (the last out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub below: Vec<[i32; 4]>,
}

/// How a new one is placed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct How {
    pub mirror: bool,
    pub stand: Stand,
    pub material: String,
}

/// A change to buildings placed, all at once: mirrored, then turned, about
/// one pivot, then moved.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub mirror: bool,
    /// Quarter turns clockwise.
    pub turns: u8,
    /// The point turned about, in half blocks (block `x`'s middle is
    /// `2x + 1`).
    pub pivot: [i32; 2],
    pub shift: [i32; 2],
    /// How many times further from the pivot each stands.
    pub spread: f32,
    /// Blocks up, on top of following the land.
    pub up: i32,
    /// Set back on the ground, whatever they were raised.
    pub align: bool,
    pub stand: Option<(Stand, String)>,
    /// Others made so, the ones there left as they are.
    pub copy: bool,
}

impl Default for Change {
    fn default() -> Self {
        Self { mirror: false, turns: 0, pivot: [0; 2], shift: [0; 2], spread: 1.0, up: 0, align: false, stand: None, copy: false }
    }
}

impl Change {
    /// Whether it changes nothing.
    pub fn is_none(&self) -> bool {
        !self.mirror && self.turns.is_multiple_of(4) && self.shift == [0; 2] && self.spread == 1.0 && self.up == 0 && !self.align && self.stand.is_none() && !self.copy
    }
}

/// What is asked for.
#[derive(Debug, Clone, PartialEq)]
// (Made once a frame at most, never kept in number.)
#[allow(clippy::large_enum_variant)]
pub enum Ask {
    /// A new one.
    New(Recipe, How),
    /// Structure `id` made again as this recipe: only moved or turned, it
    /// is the same building; of another draw, another in its place.
    Redo(u32, Recipe),
    /// A copy of the one the first recipe placed, where the second says
    /// (made anew if it is gone).
    Paste(Recipe, Recipe),
    /// Those placed, changed.
    Change(Vec<u32>, Change),
}

impl Ask {
    /// The recipe of a new one.
    pub fn recipe(&self) -> Option<&Recipe> {
        match self {
            Ask::New(r, _) | Ask::Redo(_, r) | Ask::Paste(_, r) => Some(r),
            Ask::Change(..) => None,
        }
    }

    /// Whether the game's own files are needed.
    pub fn needs_game(&self) -> bool {
        matches!(self.recipe(), Some(Recipe::Game { .. }))
    }
}

/// Where the buildings come from: the game's files, and what reads a
/// schematic.
pub struct Files<'a> {
    pub library: Option<&'a Library>,
    pub schematic: &'a dyn Fn(&Path) -> Result<Arc<ObjectDef>, String>,
}

/// What a change leaves: those it takes the place of, and those it lays.
#[derive(Debug, Clone, Default)]
pub struct Laid {
    /// Each takes the place of the one of its number, or is a new one.
    pub built: Vec<Built>,
    /// The numbers of those taken away first (the same as those laid when
    /// they are only changed).
    pub gone: Vec<u32>,
}

/// Whether the structure's recipe is built again house by house when it
/// moves, rather than carried: a village.
pub fn is_village(recipe: &Recipe) -> bool {
    match recipe {
        Recipe::Village { .. } => true,
        Recipe::Game { kind, .. } => vanilla::kind(kind).is_some_and(|k| k.group == Group::Villages),
        Recipe::Schematic { .. } => false,
    }
}

/// The recipe a structure keeps.
pub fn recipe_of(s: &Structure) -> Option<Recipe> {
    s.recipe.as_deref().and_then(Recipe::from_json)
}

/// Whether `s` can be changed here: a building placed by hand, neither a
/// village nor of one, nor the terrain graph's.
pub fn takes(s: &Structure) -> bool {
    s.owner.is_none() && s.source.is_user() && !s.is_path() && !s.is_river() && !s.sections.is_empty() && !recipe_of(s).is_some_and(|r| is_village(&r)) && !s.pieces.iter().any(|p| p.key.is_some())
}

/// Whether `s` stands on the land, and so goes up and down with it.
fn follows(s: &Structure, ground: &dyn Ground) -> bool {
    match recipe_of(s) {
        Some(Recipe::Game { kind, .. }) => vanilla::kind(&kind).is_none_or(|k| !matches!(k.height, Height::Depth(_))),
        Some(_) => true,
        None => !s.is_underground(|x, z| ground.floor(x, z)),
    }
}

/// Whether it stands on the water rather than on its bottom.
fn floats(s: &Structure) -> bool {
    matches!(recipe_of(s), Some(Recipe::Game { kind, .. }) if vanilla::kind(&kind).is_some_and(|k| k.height == Height::Surface))
}

/// The height most of the columns of `area` have.
fn level_of(area: [i32; 4], ground: &dyn Ground, on_water: bool) -> i32 {
    let mut counts: HashMap<i32, u32> = HashMap::new();
    for z in area[1]..area[3] {
        for x in area[0]..area[2] {
            *counts.entry(if on_water { ground.surface(x, z) } else { ground.floor(x, z) }).or_default() += 1;
        }
    }
    counts.into_iter().max_by_key(|&(h, n)| (n, h)).map_or(0, |(h, _)| h)
}

impl Hand {
    /// What `s` keeps, if it was placed since it is kept.
    pub fn kept(s: &Structure) -> Option<Hand> {
        let v: serde_json::Value = serde_json::from_str(s.recipe.as_deref()?).ok()?;
        serde_json::from_value(v.get("hand")?.clone()).ok()
    }

    /// What `s` keeps, else what can be told of it; `ground` is the land it
    /// stands on.
    pub fn of(s: &Structure, ground: &dyn Ground) -> Hand {
        if let Some(h) = Hand::kept(s) {
            return h;
        }
        let c = s.columns();
        let area = [c.x0, c.z0, c.x1, c.z1];
        let recipe = recipe_of(s);
        // A schematic's bottom layer is in the ground's top block.
        let line = if matches!(recipe, Some(Recipe::Schematic { .. })) { s.min[1] + 1 } else { level_of(area, ground, floats(s)) };
        let level = matches!(recipe, Some(Recipe::Game { flatten: true, .. } | Recipe::Schematic { flatten: true, .. })) || !s.ground.is_empty();
        Hand { line, area, mirror: false, stand: if level { Stand::Level } else { Stand::Leave }, material: String::new(), below: Vec::new() }
    }
}

/// Keep `recipe` and `hand` with `s`.
fn keep(s: &mut Structure, recipe: Option<&Recipe>, hand: &Hand) {
    let mut v = match recipe {
        Some(r) => serde_json::to_value(r).unwrap_or_default(),
        None => serde_json::json!({}),
    };
    if let (Some(o), Ok(h)) = (v.as_object_mut(), serde_json::to_value(hand)) {
        o.insert("hand".into(), h);
    }
    s.recipe = Some(v.to_string());
}

/// A mirror and quarter turns about a pivot, then a move: whole blocks go
/// to whole blocks.
#[derive(Debug, Clone, Copy)]
struct Map {
    mirror: bool,
    turns: u8,
    pivot: [i32; 2],
    shift: [i32; 3],
}

impl Map {
    fn column(&self, x: i32, z: i32) -> (i32, i32) {
        let [px, pz] = self.pivot;
        let (a, b) = (2 * x + 1 - px, 2 * z + 1 - pz);
        let (a, b) = turn_xz(if self.mirror { -a } else { a }, b, self.turns);
        ((a + px - 1).div_euclid(2) + self.shift[0], (b + pz - 1).div_euclid(2) + self.shift[2])
    }

    fn block(&self, p: [i32; 3]) -> [i32; 3] {
        let (x, z) = self.column(p[0], p[2]);
        [x, p[1] + self.shift[1], z]
    }

    fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let [px, pz] = self.pivot.map(|v| v as f64 / 2.0);
        let (a, b) = (p[0] - px, p[2] - pz);
        let a = if self.mirror { -a } else { a };
        let (a, b) = match self.turns % 4 {
            0 => (a, b),
            1 => (-b, a),
            2 => (-a, -b),
            _ => (b, -a),
        };
        [a + px + self.shift[0] as f64, p[1] + self.shift[1] as f64, b + pz + self.shift[2] as f64]
    }

    /// A rectangle of columns, the last ones out.
    fn area(&self, a: [i32; 4]) -> [i32; 4] {
        let (p, q) = (self.column(a[0], a[1]), self.column(a[2] - 1, a[3] - 1));
        [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0) + 1, p.1.max(q.1) + 1]
    }

    /// A box, both corners in.
    fn corners(&self, min: [i32; 3], max: [i32; 3]) -> ([i32; 3], [i32; 3]) {
        let (p, q) = (self.block(min), self.block(max));
        (std::array::from_fn(|k| p[k].min(q[k])), std::array::from_fn(|k| p[k].max(q[k])))
    }

    /// Quarter turns of something that stood at `turn`.
    fn turn(&self, turn: u8) -> u8 {
        ((if self.mirror { 4 - turn % 4 } else { turn }) + self.turns) % 4
    }

    fn side(&self, facing: i64, sides: [i64; 4]) -> Option<i64> {
        // `sides`: the numbers of north, east, south and west.
        let k = sides.iter().position(|s| *s == facing)?;
        Some(sides[self.turn_of_side(k)])
    }

    fn turn_of_side(&self, k: usize) -> usize {
        let k = if self.mirror && k % 2 == 1 { 4 - k } else { k };
        (k + self.turns as usize) % 4
    }

    /// An entity's data: where it is, where it looks, and what it hangs on.
    fn entity(&self, data: &mut Compound, pos: [f64; 3], fresh: Option<&mut Rng>) {
        data.insert("Pos".into(), nbt::doubles(pos));
        if let Some(Value::List(r)) = data.get_mut("Rotation")
            && let Some(Value::Float(yaw)) = r.first_mut()
        {
            let y = if self.mirror { -*yaw } else { *yaw };
            *yaw = (y + 90.0 * self.turns as f32).rem_euclid(360.0);
        }
        // A frame or a painting: the block it hangs in, and its side
        // (numbered from down for a frame, from south for a painting).
        let keys = [("TileX", 0), ("TileY", 1), ("TileZ", 2)];
        if let [Some(x), Some(y), Some(z)] = keys.map(|(k, _)| nbt::int(data.get(k))) {
            let p = self.block([x as i32, y as i32, z as i32]);
            for (k, i) in keys {
                data.insert(k.into(), Value::Int(p[i]));
            }
        }
        if let Some(p) = nbt::triple(data.get("block_pos")) {
            data.insert("block_pos".into(), Value::IntArray(fastnbt::IntArray::new(self.block(p).to_vec())));
        }
        let painting = nbt::string(data, "id").is_some_and(|id| id.ends_with("painting"));
        for key in ["Facing", "facing"] {
            let sides = if painting { [2, 3, 0, 1] } else { [2, 5, 3, 4] };
            if let Some(f) = nbt::int(data.get(key)).and_then(|f| self.side(f, sides)) {
                data.insert(key.into(), Value::Byte(f as i8));
            }
        }
        if let Some(rng) = fresh {
            let uuid: Vec<i32> = (0..4).map(|_| rng.next_u64() as i32).collect();
            data.insert("UUID".into(), Value::IntArray(fastnbt::IntArray::new(uuid)));
        }
    }

    /// `s` there, block for block. `copy`: its creatures are others.
    fn carry(&self, s: &Structure, copy: bool) -> Structure {
        let mut out = s.clone();
        out.palette = s.palette.iter().map(|p| transform_state(p, self.turns, self.mirror)).collect();
        let mut sections: BTreeMap<[i32; 3], Vec<(u16, u16)>> = BTreeMap::new();
        for sec in &s.sections {
            for &(i, k) in &sec.blocks {
                let [x, y, z] = self.block(sec.block(i));
                sections.entry([x >> 4, y >> 4, z >> 4]).or_default().push((Section::index(x, y, z), k));
            }
        }
        out.sections = sections
            .into_iter()
            .map(|(pos, mut blocks)| {
                blocks.sort_unstable_by_key(|b| b.0);
                Section { pos, blocks }
            })
            .collect();
        for b in &mut out.block_entities {
            b.pos = self.block(b.pos);
        }
        out.block_entities.sort_by_key(|b| b.pos);
        let mut rng = Rng::at(s.seed ^ 0x636f_7079, self.block(s.min));
        for e in &mut out.entities {
            e.pos = self.point(e.pos);
            if let Some(mut data) = nbt::from_bytes(&e.nbt) {
                self.entity(&mut data, e.pos, copy.then_some(&mut rng));
                e.nbt = nbt::to_bytes(&data);
            }
        }
        for p in &mut out.pieces {
            (p.min, p.max) = self.corners(p.min, p.max);
            p.origin = self.block(p.origin);
            p.turn = self.turn(p.turn);
        }
        out.ground.clear();
        out.finish();
        out
    }

    fn hand(&self, h: &Hand) -> Hand {
        Hand { line: h.line + self.shift[1], area: self.area(h.area), mirror: h.mirror != self.mirror, below: Vec::new(), ..h.clone() }
    }

    fn recipe(&self, r: &Recipe) -> Recipe {
        let mut r = r.clone();
        if let Recipe::Game { at, turn, seed, .. } | Recipe::Schematic { at, turn, seed, .. } = &mut r {
            let (x, z) = self.column(at[0], at[2]);
            // Placed on the land, it has no height of its own there.
            *at = [x, if at[1] == 0 { 0 } else { at[1] + self.shift[1] }, z];
            if !self.turns.is_multiple_of(4) || self.mirror {
                *turn = Some(self.turn(turn_now(*turn, *seed)));
            }
        }
        r
    }
}

/// The quarter turns of a recipe: those set, else drawn.
pub fn turn_now(turn: Option<u8>, seed: u64) -> u8 {
    turn.unwrap_or((seed % 4) as u8)
}

/// Take its foundation off `s`.
fn strip(s: &mut Structure, below: &[[i32; 4]]) {
    if below.is_empty() {
        return;
    }
    let cut: HashMap<(i32, i32), (i32, i32)> = below.iter().map(|b| ((b[0], b[1]), (b[2], b[3]))).collect();
    for sec in &mut s.sections {
        let pos = sec.pos;
        sec.blocks.retain(|&(i, _)| {
            let i = i as i32;
            let (x, y, z) = (pos[0] * 16 + (i & 15), pos[1] * 16 + (i >> 8), pos[2] * 16 + (i >> 4 & 15));
            cut.get(&(x, z)).is_none_or(|c| y < c.0 || y >= c.1)
        });
    }
    s.finish();
}

/// The rectangles the building stands on (the last columns out), each with
/// its floor.
fn footings(s: &Structure, h: &Hand) -> Vec<([i32; 4], i32)> {
    let rect = |p: &massif_core::structures::Piece| [p.min[0], p.min[2], p.max[0] + 1, p.max[2] + 1];
    // As the game's jigsaw stands them, else those the ground runs through.
    let own: Vec<_> = s.pieces.iter().filter(|p| p.rigid && p.ground_delta == 1 && (p.min[1] + 1 - h.line).abs() <= 8).map(|p| (rect(p), p.min[1] + 1)).collect();
    if !own.is_empty() {
        return own;
    }
    let through: Vec<_> = s.pieces.iter().filter(|p| p.min[1] <= h.line && p.max[1] + 1 >= h.line).map(|p| (rect(p), h.line)).collect();
    if through.is_empty() { vec![(h.area, h.line)] } else { through }
}

/// The land under `rects` at their floors, sloping back over `margin`
/// blocks round them.
fn levelled(rects: &[([i32; 4], i32)], margin: i32, ground: &dyn Ground) -> HashMap<(i32, i32), i32> {
    let mut best: HashMap<(i32, i32), (f32, i32)> = HashMap::new();
    for &(r, floor) in rects {
        for z in r[1] - margin..r[3] + margin {
            for x in r[0] - margin..r[2] + margin {
                let (dx, dz) = ((r[0] - x).max(x - r[2] + 1).max(0), (r[1] - z).max(z - r[3] + 1).max(0));
                let w = 1.0 - ((dx * dx + dz * dz) as f32).sqrt() / (margin as f32 + 1.0);
                if w <= 0.0 {
                    continue;
                }
                let e = best.entry((x, z)).or_insert((0.0, floor));
                if w > e.0 {
                    *e = (w, floor);
                }
            }
        }
    }
    best.into_iter()
        .filter_map(|((x, z), (w, floor))| {
            let here = ground.floor(x, z);
            let h = if w >= 1.0 { floor } else { (here as f32 + (floor - here) as f32 * w).round() as i32 };
            (h != here).then_some(((x, z), h))
        })
        .collect()
}

/// Whether a block is stone a foundation is built of.
fn is_stony(state: &str) -> bool {
    let name = nbt::block_name(state);
    is_sturdy(state) && !name.contains("infested") && !name.contains("redstone") && !name.contains("glowstone") && ["stone", "brick", "cobble", "deepslate", "andesite", "diorite", "granite", "tuff", "basalt", "concrete", "terracotta", "calcite", "quartz_block"].iter().any(|w| name.contains(w))
}

/// Build `s` a foundation down to `ground`, under each column that reaches
/// its floor. The columns built, for [`Hand::below`], and the heights of
/// the land that would come in, cut to its floor.
fn founded(s: &mut Structure, h: &Hand, ground: &dyn Ground) -> (Vec<[i32; 4]>, Heights) {
    let mut low: HashMap<(i32, i32), (i32, u16)> = HashMap::new();
    for sec in &s.sections {
        for &(i, k) in &sec.blocks {
            if s.is_air(k) {
                continue;
            }
            let [x, y, z] = sec.block(i);
            let e = low.entry((x, z)).or_insert((y, k));
            if y < e.0 {
                *e = (y, k);
            }
        }
    }
    let mut columns: Vec<((i32, i32), (i32, u16))> = low.into_iter().filter(|(_, (y, _))| *y <= h.line).collect();
    columns.sort_unstable_by_key(|c| c.0);
    let mut below = Vec::new();
    for &((x, z), (y, _)) in &columns {
        let top = ground.floor(x, z).max(y - DEEPEST).max(ground.min_y());
        if top < y {
            below.push([x, z, top, y]);
        }
    }
    if !below.is_empty() {
        let material = if h.material.is_empty() {
            let mut counts: HashMap<u16, u32> = HashMap::new();
            for (_, (_, k)) in &columns {
                if s.palette.get(*k as usize).is_some_and(|p| is_stony(p)) {
                    *counts.entry(*k).or_default() += 1;
                }
            }
            counts.into_iter().max_by_key(|&(k, n)| (n, std::cmp::Reverse(k))).map_or_else(|| "minecraft:cobblestone".to_owned(), |(k, _)| s.palette[k as usize].clone())
        } else {
            h.material.clone()
        };
        let k = s.palette.iter().position(|p| *p == material).unwrap_or_else(|| {
            s.palette.push(material);
            s.palette.len() - 1
        }) as u16;
        let mut sections: BTreeMap<[i32; 3], Vec<(u16, u16)>> = s.sections.drain(..).map(|sec| (sec.pos, sec.blocks)).collect();
        for &[x, z, y0, y1] in &below {
            for y in y0..y1 {
                sections.entry([x >> 4, y >> 4, z >> 4]).or_default().push((Section::index(x, y, z), k));
            }
        }
        s.sections = sections
            .into_iter()
            .map(|(pos, mut blocks)| {
                blocks.sort_unstable_by_key(|b| b.0);
                blocks.dedup_by_key(|b| b.0);
                Section { pos, blocks }
            })
            .collect();
        s.finish();
    }
    let mut heights = HashMap::new();
    for (r, floor) in footings(s, h) {
        for z in r[1]..r[3] {
            for x in r[0]..r[2] {
                if ground.floor(x, z) > floor {
                    heights.insert((x, z), floor);
                }
            }
        }
    }
    (below, heights)
}

/// The building `s` (without a foundation), seated on `ground` as `hand`
/// says, with what makes it again kept.
fn seat(mut s: Structure, recipe: Option<&Recipe>, mut hand: Hand, ground: &dyn Ground) -> Built {
    let heights = match hand.stand {
        Stand::Leave => HashMap::new(),
        Stand::Level => levelled(&footings(&s, &hand), if s.pieces.is_empty() { 3 } else { 4 }, ground),
        Stand::Found => {
            let (below, cut) = founded(&mut s, &hand, ground);
            hand.below = below;
            cut
        }
    };
    keep(&mut s, recipe, &hand);
    Built { structure: s, heights, land: Default::default(), unknown: Vec::new(), palette: None, pack: Default::default(), homes: Vec::new(), cut_off: 0, ways: Default::default() }
}

/// Build what `recipe` says as the game (or its file) has it, on `ground`,
/// at `turn`, the columns it takes with it.
fn raw(files: &Files, recipe: &Recipe, turn: Option<u8>, flatten: bool, ground: &dyn Ground) -> Result<(Built, [i32; 4]), String> {
    match recipe {
        Recipe::Game { kind, at, seed, .. } => {
            let kind = vanilla::kind(kind).ok_or_else(|| format!("{kind}: not a structure Massif knows"))?;
            let lib = files.library.ok_or("the game's files are not read")?;
            let built = vanilla::build(lib, ground, &vanilla::Request { kind, at: *at, turn, seed: *seed, flatten, id: 0 })?;
            let c = built.structure.columns();
            Ok((built, [c.x0, c.z0, c.x1, c.z1]))
        }
        Recipe::Schematic { file, at, seed, .. } => {
            let def = (files.schematic)(Path::new(file))?;
            let turn = turn_now(turn, *seed);
            let built = crate::schematic::build(&def, ground, [at[0], at[2]], turn, flatten, 0, *seed, 0)?;
            let b = crate::schematic::footprint(&def, turn);
            Ok((built, [at[0] + b.min[0], at[2] + b.min[2], at[0] + b.max[0] + 1, at[2] + b.max[2] + 1]))
        }
        Recipe::Village { .. } => Err("a village is not placed by hand".into()),
    }
}

/// A new building of `recipe` on `ground`.
fn fresh(files: &Files, recipe: &Recipe, how: &How, ground: &dyn Ground) -> Result<Built, String> {
    let (Recipe::Game { at, turn, .. } | Recipe::Schematic { at, turn, .. }) = recipe else { return Err("a village is not placed by hand".into()) };
    let mut recipe = recipe.clone();
    if let Recipe::Game { flatten, .. } | Recipe::Schematic { flatten, .. } = &mut recipe {
        *flatten = how.stand == Stand::Level;
    }
    // As it is, laid as it always was. Mirrored: laid turned the other way,
    // then mirrored where it stands, so that it is mirrored, then turned.
    let (level, mirror) = (how.stand == Stand::Level, how.mirror && !is_village(&recipe));
    let (mut built, area) = raw(files, &recipe, if mirror { turn.map(|t| (4 - t % 4) % 4) } else { *turn }, level && !mirror, ground)?;
    if is_village(&recipe) {
        built.structure.recipe = Some(recipe.to_json());
        return Ok(built);
    }
    built.structure.recipe = Some(recipe.to_json());
    let stands = follows(&built.structure, ground);
    let line = {
        let under = Adapted { inner: ground, heights: std::mem::take(&mut built.heights) };
        let line = level_of(area, &under, floats(&built.structure));
        built.heights = under.heights;
        line
    };
    let hand = Hand { line, area, mirror: false, stand: if stands { how.stand } else { Stand::Leave }, material: how.material.clone(), below: Vec::new() };
    if !mirror && how.stand != Stand::Found {
        keep(&mut built.structure, Some(&recipe), &hand);
        return Ok(built);
    }
    let (structure, hand) = if mirror {
        let map = Map { mirror: true, turns: 0, pivot: [2 * at[0] + 1, 2 * at[2] + 1], shift: [0; 3] };
        (map.carry(&built.structure, false), map.hand(&hand))
    } else {
        (built.structure, hand)
    };
    let mut out = seat(structure, Some(&recipe), hand, ground);
    out.unknown = built.unknown;
    Ok(out)
}

/// `s` changed: `was` is the land without it and `now` the land it goes on
/// (the same but when the land itself changed).
fn changed(s: &Structure, c: &Change, was: &dyn Ground, now: &dyn Ground) -> Built {
    let hand = Hand::of(s, was);
    let recipe = recipe_of(s);
    let mut bare = s.clone();
    strip(&mut bare, &hand.below);
    let a = hand.area;
    // Its own way from the pivot, when they spread.
    let spread = |k: usize| {
        let off = (a[k] + a[k + 2] - c.pivot[k]) as f32;
        let off = if k == 0 && c.mirror { -off } else { off };
        (off * (c.spread - 1.0) / 2.0).round() as i32
    };
    let out = turn_xz(spread(0), spread(1), c.turns);
    let mut map = Map { mirror: c.mirror, turns: c.turns % 4, pivot: c.pivot, shift: [c.shift[0] + out.0, 0, c.shift[1] + out.1] };
    let stands = follows(s, was);
    map.shift[1] = c.up;
    if stands {
        let wet = floats(s);
        let under = level_of(map.area(a), now, wet);
        map.shift[1] += under - if c.align { hand.line } else { level_of(a, was, wet) };
    }
    let mut hand = map.hand(&hand);
    if let Some((stand, material)) = c.stand.as_ref().filter(|_| stands) {
        (hand.stand, hand.material) = (*stand, material.clone());
    }
    let mut recipe = recipe.map(|r| map.recipe(&r));
    if let Some(Recipe::Game { flatten, .. } | Recipe::Schematic { flatten, .. }) = &mut recipe {
        *flatten = hand.stand == Stand::Level;
    }
    let mut built = seat(map.carry(&bare, c.copy), recipe.as_ref(), hand, now);
    if c.copy {
        built.structure.id = 0;
    }
    built
}

/// A copy of `world` where structures `ids` never were.
fn without(world: &World, dim: usize, ids: &[u32]) -> World {
    let mut w = world.copy_unfrozen();
    let mut h = History::new(1);
    h.begin("", dim);
    lift(&mut h.edit(&mut w, 0), ids);
    h.commit();
    w
}

/// Take `ids` away, the land they levelled given back, the last placed
/// first.
fn lift(edit: &mut Edit, ids: &[u32]) {
    for k in (0..edit.dim().structures.len()).rev() {
        if ids.contains(&edit.dim().structures[k].id) {
            massif_core::structures::take_away(edit, k);
        }
    }
}

/// Work out what `ask` leaves on dimension `dim` of `world`.
pub fn lay(files: &Files, world: &World, dim: usize, ask: &Ask) -> Result<Laid, String> {
    let all = &world.dims[dim].structures;
    match ask {
        Ask::New(recipe, how) => Ok(Laid { built: vec![fresh(files, recipe, how, &MapGround::new(world, dim))?], gone: Vec::new() }),
        Ask::Redo(id, recipe) => {
            let old = all.iter().find(|s| s.id == *id).ok_or("it is no longer there")?;
            if let Some(c) = recipe_of(old).filter(|_| takes(old)).and_then(|was| only_moved(&was, recipe)) {
                return lay(files, world, dim, &Ask::Change(vec![*id], c));
            }
            let w = without(world, dim, &[*id]);
            let ground = MapGround::new(&w, dim);
            let hand = Hand::of(old, &ground);
            let how = How { mirror: hand.mirror, stand: hand.stand, material: hand.material };
            let mut built = fresh(files, recipe, &how, &ground)?;
            built.structure.id = *id;
            Ok(Laid { built: vec![built], gone: vec![*id] })
        }
        Ask::Paste(from, to) => {
            if let Some(s) = all.iter().find(|s| takes(s) && recipe_of(s).as_ref() == Some(from))
                && let Some(c) = only_moved(from, to)
            {
                return lay(files, world, dim, &Ask::Change(vec![s.id], Change { copy: true, ..c }));
            }
            let level = matches!(to, Recipe::Game { flatten: true, .. } | Recipe::Schematic { flatten: true, .. });
            let how = How { stand: if level { Stand::Level } else { Stand::Leave }, ..How::default() };
            lay(files, world, dim, &Ask::New(to.clone(), how))
        }
        Ask::Change(ids, c) => {
            let these: Vec<&Arc<Structure>> = all.iter().filter(|s| ids.contains(&s.id) && takes(s)).collect();
            if these.is_empty() {
                return Err("nothing there can be moved".into());
            }
            let gone: Vec<u32> = if c.copy { Vec::new() } else { these.iter().map(|s| s.id).collect() };
            let w = without(world, dim, &gone);
            let now = MapGround::new(&w, dim);
            if c.copy {
                // (The land the ones copied levelled is theirs still.)
                let w = without(world, dim, ids);
                let was = MapGround::new(&w, dim);
                return Ok(Laid { built: these.iter().map(|s| changed(s, c, &was, &now)).collect(), gone });
            }
            Ok(Laid { built: these.iter().map(|s| changed(s, c, &now, &now)).collect(), gone })
        }
    }
}

/// The change that takes what recipe `was` placed to where `now` says, when
/// it is the same building moved or turned.
fn only_moved(was: &Recipe, now: &Recipe) -> Option<Change> {
    let (Recipe::Game { at, turn, seed, .. } | Recipe::Schematic { at, turn, seed, .. }) = was else { return None };
    let (Recipe::Game { at: to, turn: then, .. } | Recipe::Schematic { at: to, turn: then, .. }) = now else { return None };
    let mut same = was.clone();
    if let Recipe::Game { at, turn, .. } | Recipe::Schematic { at, turn, .. } = &mut same {
        (*at, *turn) = (*to, *then);
    }
    let turns = (turn_now(*then, *seed) + 4 - turn_now(*turn, *seed) % 4) % 4;
    (same == *now).then_some(Change { turns, pivot: [2 * at[0] + 1, 2 * at[2] + 1], shift: [to[0] - at[0], to[2] - at[2]], up: to[1] - at[1], ..Change::default() })
}

/// Write `laid` in the step open: those it changes gone, the land they
/// levelled given back, then each laid, its land levelled, in the place of
/// the one of its number. The numbers of those laid.
pub fn apply(edit: &mut Edit, laid: &Laid) -> Vec<u32> {
    let order: Vec<u32> = edit.dim().structures.iter().map(|s| s.id).collect();
    lift(edit, &laid.gone);
    let mut next = order.iter().max().map_or(1, |m| m + 1);
    let mut ids = Vec::with_capacity(laid.built.len());
    for b in &laid.built {
        let mut s = b.structure.clone();
        if !laid.gone.contains(&s.id) {
            s.id = next;
            next += 1;
        }
        s.ground = massif_core::structures::heights_before(edit.dim(), &b.heights);
        massif_core::structures::set_heights(edit, &b.heights);
        ids.push(s.id);
        // In its place among them: what stood over what still does.
        let rank = |id: u32| order.iter().position(|o| *o == id).unwrap_or(usize::MAX);
        let mine = rank(s.id);
        let all = edit.structures_mut();
        let at = if mine == usize::MAX { all.len() } else { all.iter().position(|t| rank(t.id) > mine).unwrap_or(all.len()) };
        all.insert(at, Arc::new(s));
    }
    ids
}

/// What the buildings placed by hand become when the land under them is
/// made again (the terrain graph applied): `was` is the map before, `now`
/// after, their structures the same. One that stands on land that changed
/// is set on the new land, at the height it had above the old, its ground
/// levelled or its foundation built again. A village, whose houses each
/// follow the land, keeps the land it stands on, blended into the new.
/// Those underground, and those whose land did not change, stay.
pub fn keep_through(was: &World, now: &World, dim: usize) -> Kept {
    let (before, after) = (&was.dims[dim], &now.dims[dim]);
    let mut out = Kept::default();
    let known: HashSet<u32> = before.structures.iter().map(|s| s.id).collect();
    let old = MapGround::new(was, dim);
    let new = MapGround::new(now, dim);
    for s in after.structures.iter().filter(|s| s.source.is_user() && known.contains(&s.id)) {
        let c = s.columns();
        let stirred = (c.z0 - 4..c.z1 + 4).any(|z| (c.x0 - 4..c.x1 + 4).any(|x| old.floor(x, z) != new.floor(x, z)));
        let lies_deep = s.is_underground(|x, z| old.floor(x, z));
        if !stirred || lies_deep {
            continue;
        }
        if takes(s) {
            if follows(s, &old) {
                let bare = Adapted { inner: &old, heights: s.ground.iter().map(|&(x, z, h)| ((x, z), h.round() as i32)).collect() };
                out.built.push(changed(s, &Change::default(), &bare, &new));
            }
            continue;
        }
        // The columns its blocks stand in, near the ground.
        let mut foot: HashSet<(i32, i32)> = HashSet::new();
        for sec in &s.sections {
            for &(i, k) in &sec.blocks {
                let [x, y, z] = sec.block(i);
                if !s.is_air(k) && (y - old.floor(x, z)).abs() <= 2 {
                    foot.insert((x, z));
                }
            }
        }
        let mut near: HashMap<(i32, i32), (i32, (i32, i32))> = foot.iter().map(|&p| (p, (0, p))).collect();
        let mut ring: Vec<(i32, i32)> = foot.into_iter().collect();
        ring.sort_unstable();
        for _ in 0..=BLEND {
            let mut next = Vec::new();
            for (x, z) in ring {
                let from = near[&(x, z)].1;
                for (nx, nz) in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                    let d = (nx - from.0).pow(2) + (nz - from.1).pow(2);
                    if d <= BLEND * BLEND && near.get(&(nx, nz)).is_none_or(|e| d < e.0) {
                        near.insert((nx, nz), (d, from));
                        next.push((nx, nz));
                    }
                }
            }
            ring = next;
        }
        let height = |d: &massif_core::world::Dimension, x: i32, z: i32| massif_core::ops::height_at(d, 0, x, z, massif_core::ops::Surface::Top);
        let mut land: Vec<(i32, i32, f32)> = near
            .into_iter()
            .filter_map(|((x, z), (d, from))| {
                let there = height(after, x, z)?;
                let own = height(before, x, z)?;
                let edge = height(before, from.0, from.1)?;
                let t = ((d as f32).sqrt() / (BLEND + 1) as f32).clamp(0.0, 1.0);
                let w = 1.0 - t * t * (3.0 - 2.0 * t);
                let h = if d == 0 { own } else { there + ((own + edge) / 2.0 - there) * w };
                (h != there).then_some((x, z, h))
            })
            .collect();
        land.sort_unstable_by_key(|l| (l.0, l.1));
        if !land.is_empty() {
            out.land.push((s.id, land));
        }
    }
    out
}

/// See [`keep_through`].
#[derive(Debug, Clone, Default)]
pub struct Kept {
    pub built: Vec<Built>,
    /// For each village, the heights its land keeps.
    pub land: Vec<(u32, Land)>,
}

impl Kept {
    /// Write it in the step open. How many buildings and villages it kept.
    pub fn apply(&self, edit: &mut Edit) -> (usize, usize) {
        for (id, land) in &self.land {
            let new: Vec<(i32, i32, f32)> = land.iter().filter_map(|&(x, z, _)| massif_core::ops::height_at(edit.dim(), 0, x, z, massif_core::ops::Surface::Top).map(|h| (x, z, h))).collect();
            massif_core::structures::restore_ground(edit, land);
            // Taken away, it gives back the new land.
            if let Some(s) = edit.structures_mut().iter_mut().find(|s| s.id == *id) {
                Arc::make_mut(s).ground = new;
            }
        }
        for b in &self.built {
            let ground = massif_core::structures::heights_before(edit.dim(), &b.heights);
            massif_core::structures::set_heights(edit, &b.heights);
            let mut s = b.structure.clone();
            s.ground = ground;
            if let Some(there) = edit.structures_mut().iter_mut().find(|t| t.id == s.id) {
                *there = Arc::new(s);
            }
        }
        (self.built.len(), self.land.len())
    }
}

/// The box round the columns of those of `ids` that can be changed here,
/// and the point in half blocks they turn about: its middle, put where a
/// quarter turn takes whole blocks to whole blocks.
pub fn bounds<'a>(all: impl Iterator<Item = &'a Structure>) -> Option<([i32; 4], [i32; 2])> {
    let mut out: Option<[i32; 4]> = None;
    for s in all {
        let a = Hand::kept(s).map_or_else(
            || {
                let c = s.columns();
                [c.x0, c.z0, c.x1, c.z1]
            },
            |h| h.area,
        );
        out = Some(out.map_or(a, |b| [b[0].min(a[0]), b[1].min(a[1]), b[2].max(a[2]), b[3].max(a[3])]));
    }
    let b = out?;
    let (px, pz) = (b[0] + b[2], b[1] + b[3]);
    Some((b, [px, if (px ^ pz) & 1 == 0 { pz } else { pz - 1 }]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use massif_core::generate::{GenParams, generate};
    use massif_core::ops::{Surface, height_at};

    /// 5 wide, 3 high, 4 long: a floor of stone bricks, stairs, a door at
    /// one corner, a chest.
    fn hut() -> Arc<ObjectDef> {
        let mut blocks = vec![0u16; 60];
        for b in blocks.iter_mut().take(20) {
            *b = 1;
        }
        blocks[20] = 2;
        blocks[20 + 3] = 3;
        blocks[20 + 5 * 3 + 1] = 4;
        blocks[40 + 7] = 5;
        Arc::new(ObjectDef::new(
            "Hut",
            [5, 3, 4],
            ["minecraft:air", "minecraft:stone_bricks", "minecraft:oak_stairs[facing=east,half=bottom,shape=inner_left]", "minecraft:oak_door[facing=north,half=lower,hinge=left]", "minecraft:chest[facing=west,type=single]", "minecraft:oak_log[axis=x]"].map(String::from).to_vec(),
            blocks,
        ))
    }

    fn files(def: &Arc<ObjectDef>) -> impl Fn(&Path) -> Result<Arc<ObjectDef>, String> + use<> {
        let def = def.clone();
        move |_| Ok(def.clone())
    }

    fn land(seed: i32) -> World {
        generate(&GenParams { tiles_x: 3, tiles_z: 3, seed: seed as _, ..GenParams::default() })
    }

    struct Bench {
        world: World,
        history: History,
    }

    impl Bench {
        fn new(seed: i32) -> Self {
            Self { world: land(seed), history: History::new(50) }
        }

        fn run(&mut self, ask: &Ask) -> Vec<u32> {
            let read = files(&hut());
            let laid = lay(&Files { library: None, schematic: &read }, &self.world, 0, ask).unwrap();
            self.history.begin("t", 0);
            let ids = apply(&mut self.history.edit(&mut self.world, 0), &laid);
            self.history.commit();
            ids
        }

        fn place(&mut self, at: [i32; 2], turn: u8, how: How) -> u32 {
            self.run(&Ask::New(Recipe::Schematic { file: "hut".into(), at: [at[0], 0, at[1]], turn: Some(turn), seed: 1, flatten: how.stand == Stand::Level }, how))[0]
        }

        fn get(&self, id: u32) -> Arc<Structure> {
            self.world.dims[0].structures.iter().find(|s| s.id == id).unwrap().clone()
        }

        fn heights(&self) -> Vec<Option<f32>> {
            (-190..190).step_by(1).flat_map(|z| (-190..190).step_by(1).map(move |x| (x, z))).map(|(x, z)| height_at(&self.world.dims[0], 0, x, z, Surface::Top)).collect()
        }

        fn turn(&mut self, ids: &[u32], c: Change) -> Vec<u32> {
            self.run(&Ask::Change(ids.to_vec(), c))
        }
    }

    /// Its blocks, about their lowest corner.
    fn cells(s: &Structure) -> Vec<([i32; 3], String)> {
        let mut v: Vec<_> = s.sections.iter().flat_map(|sec| sec.blocks.iter().map(|&(i, k)| (sec.block(i), s.palette[k as usize].clone()))).map(|(p, b)| (std::array::from_fn(|k| p[k] - s.min[k]), b)).collect();
        v.sort();
        v
    }

    fn about(bench: &Bench, ids: &[u32]) -> [i32; 2] {
        bounds(bench.world.dims[0].structures.iter().filter(|s| ids.contains(&s.id)).map(|s| &**s)).unwrap().1
    }

    #[test]
    fn a_new_one_is_laid_as_before_with_what_it_keeps() {
        let mut b = Bench::new(4);
        let def = hut();
        for (k, level) in [(0, true), (1, false)] {
            let at = [40 + 30 * k, -20];
            let old = crate::schematic::build(&def, &MapGround::new(&b.world, 0), at, 1, level, 1, 1, 0).unwrap();
            let id = b.place(at, 1, How { stand: if level { Stand::Level } else { Stand::Leave }, ..How::default() });
            let s = b.get(id);
            assert_eq!((&s.sections, &s.palette, s.min, s.max), (&old.structure.sections, &old.structure.palette, old.structure.min, old.structure.max));
            assert_eq!(s.ground.len(), old.heights.len());
            assert!(matches!(recipe_of(&s), Some(Recipe::Schematic { turn: Some(1), .. })), "an older Massif reads its recipe");
            assert_eq!(Hand::kept(&s).unwrap().line, s.min[1] + 1);
        }
    }

    #[test]
    fn four_turns_and_two_mirrors_come_back() {
        let mut b = Bench::new(4);
        let id = b.place([20, 30], 0, How { stand: Stand::Level, ..How::default() });
        let (start, heights) = (b.get(id), b.heights());
        let pivot = about(&b, &[id]);
        for k in 0..4 {
            b.turn(&[id], Change { turns: 1, pivot, ..Change::default() });
            if k == 0 {
                let s = b.get(id);
                assert_eq!((s.max[0] - s.min[0], s.max[2] - s.min[2]), (3, 4), "a quarter turn");
                assert!(s.palette.iter().any(|p| p == "minecraft:oak_log[axis=z]"));
            }
        }
        assert_eq!(cells(&b.get(id)), cells(&start));
        assert_eq!((b.get(id).min, b.heights()), (start.min, heights.clone()), "where it was, the land too");
        for k in 0..2 {
            b.turn(&[id], Change { mirror: true, pivot, ..Change::default() });
            assert_eq!(Hand::kept(&b.get(id)).unwrap().mirror, k == 0);
            assert_eq!(b.get(id).palette.iter().any(|p| p.contains("hinge=right")), k == 0);
        }
        assert_eq!(cells(&b.get(id)), cells(&start));
        assert_eq!(b.get(id).min, start.min);
    }

    /// Mirrored as it is placed, or once placed: the same building; and
    /// made again from what it keeps, whatever its turns, the same.
    #[test]
    fn what_it_keeps_makes_it_again() {
        for turn in 0..4 {
            let mut b = Bench::new(4);
            let how = How { mirror: true, stand: Stand::Leave, material: String::new() };
            let id = b.place([20, 30], turn, how.clone());
            let new = b.get(id);
            let mut c = Bench::new(4);
            let id2 = c.place([20, 30], 0, How::default());
            c.turn(&[id2], Change { mirror: true, turns: turn, pivot: [41, 61], ..Change::default() });
            assert_eq!(cells(&new), cells(&c.get(id2)), "turn {turn}");
            assert_eq!((new.min[0], new.min[2]), (c.get(id2).min[0], c.get(id2).min[2]), "turn {turn}");
            assert_eq!(recipe_of(&new), recipe_of(&c.get(id2)));
        }
    }

    #[test]
    fn taken_elsewhere_the_land_is_as_it_was() {
        let mut b = Bench::new(9);
        let before = b.heights();
        let id = b.place([20, 30], 0, How { stand: Stand::Level, ..How::default() });
        b.turn(&[id], Change { shift: [60, -40], ..Change::default() });
        b.turn(&[id], Change { shift: [-30, -50], up: 3, ..Change::default() });
        let hand = Hand::kept(&b.get(id)).unwrap();
        assert_eq!(b.get(id).min[1] + 1, hand.line);
        b.history.begin("t", 0);
        lift(&mut b.history.edit(&mut b.world, 0), &[id]);
        b.history.commit();
        assert!(b.heights() == before, "the land given back");
        while b.history.undo(&mut b.world).is_some() {}
        assert!(b.heights() == before && b.world.dims[0].structures.is_empty());
    }

    #[test]
    fn a_group_turns_and_spreads_as_one() {
        let mut b = Bench::new(4);
        let ids = [b.place([0, 0], 0, How::default()), b.place([20, 0], 1, How::default()), b.place([0, 30], 2, How::default())];
        let pivot = about(&b, &ids);
        let start: Vec<_> = ids.iter().map(|i| b.get(*i)).collect();
        for _ in 0..4 {
            b.turn(&ids, Change { turns: 1, pivot, ..Change::default() });
        }
        for (s, id) in start.iter().zip(ids) {
            assert_eq!((s.min, cells(s)), (b.get(id).min, cells(&b.get(id))));
        }
        let far = |b: &Bench| {
            let (p, q) = (b.get(ids[0]), b.get(ids[1]));
            (p.min[0] - q.min[0]).abs()
        };
        let d = far(&b);
        b.turn(&ids, Change { spread: 2.0, pivot, ..Change::default() });
        assert!((far(&b) - 2 * d).abs() <= 2, "{} from {d}", far(&b));
        let made = b.turn(&ids, Change { copy: true, shift: [0, 60], ..Change::default() });
        assert_eq!((made.len(), b.world.dims[0].structures.len()), (3, 6));
        assert!(made.iter().all(|m| !ids.contains(m)));
    }

    /// The slope the bench's land has most of round here.
    fn slope(b: &Bench) -> [i32; 2] {
        let g = MapGround::new(&b.world, 0);
        let mut best = (0, [0, 0]);
        for z in (-150..150).step_by(6) {
            for x in (-150..150).step_by(6) {
                let hs: Vec<i32> = (-3..=3).flat_map(|dz| (-3..=3).map(move |dx| (dx, dz))).map(|(dx, dz)| g.floor(x + dx, z + dz)).collect();
                let d = hs.iter().max().unwrap() - hs.iter().min().unwrap();
                if d > best.0 {
                    best = (d, [x, z]);
                }
            }
        }
        assert!(best.0 >= 3, "a slope: {}", best.0);
        best.1
    }

    #[test]
    fn a_foundation_reaches_the_land_and_goes_with_it() {
        let mut b = Bench::new(9);
        // A slope of a block a column under it.
        let at = [0, 0];
        let ramp = (-30..30).flat_map(|z| (-30..30).map(move |x| ((x, z), 100 + x))).collect();
        b.history.begin("t", 0);
        massif_core::structures::set_heights(&mut b.history.edit(&mut b.world, 0), &ramp);
        b.history.commit();
        let id = b.place(at, 0, How { stand: Stand::Found, ..How::default() });
        let s = b.get(id);
        let hand = Hand::kept(&s).unwrap();
        assert!(!hand.below.is_empty(), "it has a foundation");
        let g = MapGround::new(&b.world, 0);
        let mut column = Vec::new();
        for x in hand.area[0]..hand.area[2] {
            for z in hand.area[1]..hand.area[3] {
                s.column(x, z, &mut column);
                let bottom = column[0].0;
                assert!(bottom <= g.floor(x, z), "{x} {z}: no gap under it");
                assert!(column.windows(2).take_while(|w| w[0].0 < hand.line - 1).all(|w| w[1].0 == w[0].0 + 1), "{x} {z}: whole");
                assert!(g.floor(x, z) <= hand.line, "{x} {z}: no land inside");
            }
        }
        assert!(hand.below.iter().all(|c| {
            s.column(c[0], c[1], &mut column);
            s.palette[column[0].1 as usize] == "minecraft:stone_bricks"
        }));
        drop(g);
        // Raised: the foundation is longer; of a chosen block; then none.
        b.turn(&[id], Change { up: 4, stand: Some((Stand::Found, "minecraft:cobblestone".into())), ..Change::default() });
        let high = Hand::kept(&b.get(id)).unwrap();
        assert_eq!(high.line, hand.line + 4);
        assert!(high.below.iter().map(|c| c[3] - c[2]).sum::<i32>() > hand.below.iter().map(|c| c[3] - c[2]).sum::<i32>());
        assert!(b.get(id).palette.iter().any(|p| p == "minecraft:cobblestone"));
        b.turn(&[id], Change { align: true, stand: Some((Stand::Leave, String::new())), ..Change::default() });
        assert_eq!(b.get(id).block_count(), hut().blocks.iter().filter(|k| **k > 0).count(), "the building alone");
        assert_eq!(b.get(id).min[1] + 1, hand.line, "back on the ground");
    }

    #[test]
    fn a_new_land_takes_the_building_with_it() {
        let mut b = Bench::new(9);
        let at = slope(&b);
        let ids = [b.place(at, 0, How { stand: Stand::Found, ..How::default() }), b.place([at[0] + 20, at[1]], 0, How { stand: Stand::Level, ..How::default() })];
        let was = b.world.copy_unfrozen();
        let none = keep_through(&was, &b.world, 0);
        assert!(none.built.is_empty() && none.land.is_empty(), "the same land: nothing to do");
        // The same relief, 12 blocks higher, as if they had not been there.
        let bare = land(9);
        let mut up: HashMap<(i32, i32), i32> = HashMap::new();
        let g = MapGround::new(&bare, 0);
        for z in -190..190 {
            for x in -190..190 {
                up.insert((x, z), g.floor(x, z) + 12);
            }
        }
        b.history.begin("t", 0);
        let mut e = b.history.edit(&mut b.world, 0);
        massif_core::structures::set_heights(&mut e, &up);
        b.history.commit();
        let kept = keep_through(&was, &b.world, 0);
        assert_eq!(kept.built.len(), 2);
        b.history.begin("t", 0);
        kept.apply(&mut b.history.edit(&mut b.world, 0));
        b.history.commit();
        for id in ids {
            let old = was.dims[0].structures.iter().find(|s| s.id == id).unwrap();
            let s = b.get(id);
            assert_eq!(Hand::kept(&s).unwrap().line, Hand::kept(old).unwrap().line + 12);
            assert_eq!(cells(&s), cells(old));
        }
    }

    #[test]
    fn a_frame_keeps_its_wall() {
        let map = Map { mirror: false, turns: 1, pivot: [1, 1], shift: [10, 0, 0] };
        let mut data = Compound::new();
        data.insert("id".into(), Value::String("minecraft:item_frame".into()));
        data.insert("Facing".into(), Value::Byte(2));
        data.insert("Rotation".into(), Value::List(vec![Value::Float(180.0), Value::Float(0.0)]));
        for (k, v) in [("TileX", 0), ("TileY", 70), ("TileZ", -3)] {
            data.insert(k.into(), Value::Int(v));
        }
        let pos = map.point([0.5, 70.5, -2.03]);
        map.entity(&mut data, pos, None);
        assert_eq!(nbt::int(data.get("Facing")), Some(5), "north turned is east");
        assert_eq!((nbt::int(data.get("TileX")), nbt::int(data.get("TileZ"))), (Some(13), Some(0)));
        assert!((pos[0] - 13.03).abs() < 1e-6 && (pos[2] - 0.5).abs() < 1e-6, "{pos:?}");
        assert_eq!(nbt::float(match &data["Rotation"] { Value::List(l) => l.first(), _ => None }), Some(270.0));
    }
}
