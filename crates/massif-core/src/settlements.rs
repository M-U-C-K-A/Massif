//! Villages, their districts and their buildings, placed by hand on
//! World's map (1.6, a preview): the small editable description of what
//! the Village, Building and Selection tools work on, kept with the map.
//!
//! A village is an outline on the map with districts inside it; a
//! building stands at a place, turned by quarter turns, made of cells
//! (rooms, canopies, gardens…) an Architecture Pack interprets, or a
//! Structure placed as it is. Walls run along a line. Each building and
//! wall is built into a [`Structure`] of its own (see [`build`]), tagged
//! with its owner, which the map, the 3D view and the export already
//! draw. The blocks a building gets are a placeholder for now — plain
//! walls, a roof and a door per cell — until Architecture Packs' Luau
//! generators come.

use crate::structures::{BlockEntity, Section, Structure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// The number of a village, a district, a building or a wall in its map:
/// never given twice.
pub type Id = u32;

/// The villages, buildings and walls of a dimension.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Settlements {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub villages: Vec<Village>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<Building>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<Wall>,
    /// The next number to give.
    #[serde(default)]
    pub next_id: Id,
    /// The numbers it gives while the map is worked on with others.
    #[serde(skip)]
    pub(crate) span: crate::world::Span,
}

/// A village: an outline on the map, its districts, and the Village Pack
/// it is made with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Village {
    pub id: Id,
    pub name: String,
    /// Its outline, a polygon of block columns (a rectangle is four).
    pub outline: Vec<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub districts: Vec<District>,
    /// The Village Pack, `<package id>@<version>` or `folder:<path>`;
    /// none: Massif's preview pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    #[serde(default)]
    pub seed: u64,
    /// Locked: not moved, changed or deleted, and Apply keeps its whole
    /// area.
    #[serde(default)]
    pub locked: bool,
    /// Built from its Village Pack: its roads and buildings are a structure
    /// it owns, and Apply keeps its whole area, as for a locked one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub built: bool,
    /// The middle lines of the streets it built, column by column: what
    /// the map draws its streets along.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streets: Vec<[i32; 2]>,
    /// What runs round what it built (an enclosure of its Village Pack:
    /// "wooden-fence", "ramparts"…), if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walls: Option<String>,
    /// What the user drew for the layout steps of its Village Pack: its
    /// roads, zones, enclosures and points.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// What the user set for it in the Villages panel, over its pack's.
    #[serde(default, skip_serializing_if = "Settings::is_default")]
    pub settings: Settings,
    /// The settings and the draw it was last built with: built with
    /// others, it is to be built again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_with: Option<(Settings, u64)>,
    /// Its steps as drawn when it was last built (its Area painted, its
    /// roads): drawn otherwise since, it is to build again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_marks: Option<Vec<Mark>>,
    /// Its Village Pack and its Walls when it was last built, as above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_as: Option<(Option<String>, Option<String>)>,
    /// The buildings its last build left out: no way to its square inside
    /// its area.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cut_off: u32,
    /// What it found round it when it was last built, built of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<crate::local_materials::Palette>,
    /// The box of what it built, where its outline is only the land its
    /// steps let it take: what the map frames it with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Footprint>,
}

/// A village's own settings, over its Village Pack's: each none keeps the
/// pack's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// How built up, 0.2 (sparse) to 1 (dense).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<f32>,
    /// How many buildings; none: as many as its area or its roads hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buildings: Option<u32>,
    /// From poor, small houses (−1) to rich, large ones (+1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wealth: Option<f32>,
    /// The width of its main roads, in blocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub road_width: Option<i32>,
    /// How much the corners of its roads drawn are rounded, 0 to 1; none
    /// (a village saved before Curves): as drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curves: Option<f32>,
    /// Gardens behind its houses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gardens: Option<bool>,
    /// The share of the open land round its houses that is worked, 0 (no
    /// field) to 1; none: most of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<f32>,
    /// Its houses, where its pack has both: "editable" (of cells, the
    /// Building Designer's), "hand-built" (its pack's models) or "mixed";
    /// none: editable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub houses: Option<String>,
    /// What it is built of: "land", what the ground round it has (see
    /// [`crate::local_materials`]); none (every village saved before there was a choice):
    /// its pack's blocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub materials: Option<String>,
    /// The mod whose blocks it is built of, by their namespace, in place of
    /// the game's; none: the game's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modded: Option<String>,
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Village {
    /// Built, but with other settings or another draw than it has now.
    pub fn to_rebuild(&self) -> bool {
        self.built && (self.built_with.as_ref().is_some_and(|(s, seed)| *s != self.settings || *seed != self.seed) || self.built_marks.as_ref().is_some_and(|m| *m != self.marks) || self.built_as.as_ref().is_some_and(|(pack, walls)| *pack != self.pack || *walls != self.walls))
    }

    /// What it is framed with on the map: the box of what it built, else
    /// its outline.
    pub fn framed(&self) -> Vec<[i32; 2]> {
        match self.frame {
            Some(Footprint { min: a, max: b }) => vec![a, [b[0] + 1, a[1]], [b[0] + 1, b[1] + 1], [a[0], b[1] + 1]],
            None => self.outline.clone(),
        }
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What the user drew for one step of a Village Pack's layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// The step's id in the pack.
    pub step: String,
    pub shape: Shape,
}

/// The shape of a [`Mark`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// A line through block columns: a road, or the closed line of an
    /// enclosure.
    Line(Vec<[i32; 2]>),
    /// Painted cells of `size` × `size` blocks, by their corner over
    /// `size`: a zone, never block-precise.
    Cells { size: i32, cells: Vec<[i32; 2]> },
    /// One block column: a square, a gate.
    Point([i32; 2]),
}

impl Shape {
    /// Moved by `dx`, `dz` blocks (cells by the nearest whole cell).
    pub fn translate(&mut self, dx: i32, dz: i32) {
        match self {
            Shape::Line(points) => {
                for p in points {
                    *p = [p[0] + dx, p[1] + dz];
                }
            }
            Shape::Cells { size, cells } => {
                let s = (*size).max(1) as f64;
                let (cx, cz) = ((dx as f64 / s).round() as i32, (dz as f64 / s).round() as i32);
                for c in cells {
                    *c = [c[0] + cx, c[1] + cz];
                }
            }
            Shape::Point(p) => *p = [p[0] + dx, p[1] + dz],
        }
    }

    /// Every column of it mapped by `f`, which `back` undoes. A cell is
    /// painted when `back` brings its middle into a painted one, so that
    /// cells grown leave no gap between them; one that falls between the
    /// middles, as cells are gathered, goes to the cell it lands in.
    pub fn map(&mut self, f: impl Fn([f64; 2]) -> [f64; 2], back: impl Fn([f64; 2]) -> [f64; 2]) {
        let round = |p: [f64; 2]| [p[0].round() as i32, p[1].round() as i32];
        match self {
            Shape::Line(points) => points.iter_mut().for_each(|p| *p = round(f([p[0] as f64, p[1] as f64]))),
            Shape::Point(p) => *p = round(f([p[0] as f64, p[1] as f64])),
            Shape::Cells { size, cells } => {
                let s = (*size).max(1) as f64;
                let cell = |p: [f64; 2]| [(p[0] / s).floor() as i32, (p[1] / s).floor() as i32];
                let at = |x: f64, z: f64| [x * s, z * s];
                let mut out: Vec<[i32; 2]> = Vec::with_capacity(cells.len());
                for c in cells.iter() {
                    let (x, z) = (c[0] as f64, c[1] as f64);
                    // The cells its square covers once mapped.
                    let corners = [f(at(x, z)), f(at(x + 1.0, z)), f(at(x, z + 1.0)), f(at(x + 1.0, z + 1.0))].map(cell);
                    let (lo, hi) = corners.iter().fold(([i32::MAX; 2], [i32::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
                    let before = out.len();
                    out.extend((lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).map(move |z| [x, z])).filter(|t| cell(back(at(t[0] as f64 + 0.5, t[1] as f64 + 0.5))) == *c));
                    if out.len() == before {
                        out.push(cell(f(at(x + 0.5, z + 0.5))));
                    }
                }
                out.sort_unstable();
                out.dedup();
                *cells = out;
            }
        }
    }

    /// Its extent in blocks, x and z, from the first to the last column
    /// it covers.
    pub fn bounds(&self) -> Option<([i32; 2], [i32; 2])> {
        let mut lo = [i32::MAX; 2];
        let mut hi = [i32::MIN; 2];
        let mut add = |p: [i32; 2], q: [i32; 2]| {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(q[0]), hi[1].max(q[1])];
        };
        match self {
            Shape::Line(ps) => ps.iter().for_each(|p| add(*p, *p)),
            Shape::Cells { size, cells } => cells.iter().for_each(|c| add([c[0] * size, c[1] * size], [c[0] * size + size - 1, c[1] * size + size - 1])),
            Shape::Point(p) => add(*p, *p),
        }
        (lo[0] <= hi[0]).then_some((lo, hi))
    }
}

/// What the lanes of a village drawn in Conquest Reforged's blocks are laid
/// of, a plural or a slab of it.
const LANES: [&str; 12] = ["loamy_dirt", "gray_limestone_cobble", "dark_gray_limestone_cobble", "dirty_dark_gray_limestone_cobble", "fine_yellow_dirt", "dusty_yellow_dirt", "light_cracked_dirt", "tan_sandstone_cobble", "irregular_sandstone_tile", "dirty_gray_flagstone", "small_gray_flagstone", "mossy_gray_flagstone"];

/// What block state `state` of a village is to its map: 1 a street (a
/// path, gravel), 2 ground its pieces lay (dirt, grass), which the map
/// leaves to the land, 0 anything else.
pub fn street_kind(state: &str) -> u8 {
    match state.split('[').next().unwrap_or(state) {
        "minecraft:dirt_path" | "minecraft:gravel" | "minecraft:smooth_sandstone" | "minecraft:smooth_red_sandstone" | "minecraft:packed_mud" => 1,
        // The lanes of the villages drawn in Conquest Reforged's blocks.
        b if b.strip_prefix("conquest:").is_some_and(|b| LANES.contains(&b.trim_end_matches("_slab").trim_end_matches('s'))) => 1,
        // Where a street crosses water the game lays planks.
        b if b.ends_with("_planks") => 1,
        "minecraft:coarse_dirt" | "minecraft:grass_block" | "minecraft:dirt" | "minecraft:rooted_dirt" | "minecraft:podzol" | "minecraft:sand" | "minecraft:red_sand" | "minecraft:snow_block" | "minecraft:snow" => 2,
        _ => 0,
    }
}

/// The middle lines of streets covering `cells`: the holes in them closed,
/// thinned to lines one column wide (Zhang and Suen), the spurs shorter
/// than `spur` columns cut.
pub fn street_lines(cells: &std::collections::HashSet<(i32, i32)>, spur: usize) -> Vec<[i32; 2]> {
    use std::collections::HashSet;
    const N8: [(i32, i32); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];
    let around = |set: &HashSet<(i32, i32)>, (x, z): (i32, i32)| N8.iter().filter(|(dx, dz)| set.contains(&(x + dx, z + dz))).count();
    // Holes closed: a column most of whose neighbours are street, then
    // every patch of other columns of fewer than HOLE the streets enclose
    // (a patch of grass in a square; a building's is larger).
    const HOLE: usize = 24;
    let mut set: HashSet<(i32, i32)> = cells.clone();
    let near: HashSet<(i32, i32)> = cells.iter().flat_map(|&(x, z)| N8.iter().map(move |(dx, dz)| (x + dx, z + dz))).filter(|c| !cells.contains(c)).collect();
    set.extend(near.into_iter().filter(|&c| around(cells, c) >= 5));
    if let (Some(x0), Some(x1), Some(z0), Some(z1)) = (set.iter().map(|c| c.0).min(), set.iter().map(|c| c.0).max(), set.iter().map(|c| c.1).min(), set.iter().map(|c| c.1).max()) {
        let mut seen: HashSet<(i32, i32)> = HashSet::new();
        let mut holes = Vec::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                if set.contains(&(x, z)) || seen.contains(&(x, z)) {
                    continue;
                }
                // A patch, four-connected; open when it reaches the edge.
                let (mut patch, mut todo, mut open) = (vec![(x, z)], vec![(x, z)], false);
                seen.insert((x, z));
                while let Some((cx, cz)) = todo.pop() {
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let c = (cx + dx, cz + dz);
                        if c.0 < x0 || c.0 > x1 || c.1 < z0 || c.1 > z1 {
                            open = true;
                        } else if !set.contains(&c) && seen.insert(c) {
                            patch.push(c);
                            todo.push(c);
                        }
                    }
                }
                if !open && patch.len() < HOLE {
                    holes.extend(patch);
                }
            }
        }
        set.extend(holes);
    }
    // Thinned.
    loop {
        let mut changed = false;
        for pass in 0..2 {
            let gone: Vec<(i32, i32)> = set.iter().copied().filter(|&(x, z)| {
                let p: Vec<bool> = N8.iter().map(|(dx, dz)| set.contains(&(x + dx, z + dz))).collect();
                let b = p.iter().filter(|v| **v).count();
                let a = (0..8).filter(|&i| !p[i] && p[(i + 1) % 8]).count();
                let (n, e, s, w) = (p[0], p[2], p[4], p[6]);
                let cond = if pass == 0 { !(n && e && s) && !(e && s && w) } else { !(n && e && w) && !(n && s && w) };
                (2..=6).contains(&b) && a == 1 && cond
            }).collect();
            for c in &gone {
                set.remove(c);
            }
            changed |= !gone.is_empty();
        }
        if !changed {
            break;
        }
    }
    // Spurs cut: ends taken back `spur` times, then the ends left (those
    // of streets, not of spurs) grown back along what was taken.
    let full = set.clone();
    for _ in 0..spur {
        let ends: Vec<(i32, i32)> = set.iter().copied().filter(|&c| around(&set, c) <= 1).collect();
        for c in &ends {
            set.remove(c);
        }
    }
    let mut frontier: Vec<(i32, i32)> = set.iter().copied().filter(|&c| around(&set, c) <= 1).collect();
    for _ in 0..spur {
        let mut next = Vec::new();
        for (x, z) in frontier {
            for (dx, dz) in N8 {
                let c = (x + dx, z + dz);
                if full.contains(&c) && set.insert(c) {
                    next.push(c);
                }
            }
        }
        frontier = next;
    }
    let mut out: Vec<[i32; 2]> = set.into_iter().map(|(x, z)| [x, z]).collect();
    out.sort_unstable();
    out
}

/// A district of a village: a part of its outline with a name of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct District {
    pub id: Id,
    pub name: String,
    pub outline: Vec<[i32; 2]>,
    /// A Village Pack of its own, built in it apart from the rest of its
    /// village (as its village's `pack`); none: its village's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    /// How built up it is, 0.2 (airy) to 1 (tight); none: as the village.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<f32>,
    /// The middle lines of the streets built with its own pack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streets: Vec<[i32; 2]>,
}

impl District {
    pub fn new(id: Id, name: String, outline: Vec<[i32; 2]>) -> District {
        District { id, name, outline, pack: None, density: None, streets: Vec::new() }
    }
}

/// What a building is made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BuildingSource {
    /// Cells interpreted by an Architecture Pack (`style`: one of its
    /// building types, "House", "Tower").
    Architecture { pack: String, style: String },
    /// A Structure (a schematic) placed as it is.
    Structure { asset: String },
}

impl BuildingSource {
    pub fn label(&self) -> &str {
        match self {
            BuildingSource::Architecture { style, .. } => style,
            BuildingSource::Structure { asset } => asset.rsplit('/').next().unwrap_or(asset),
        }
    }
}

/// The kinds of cell a building is made of (the direction note's §16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CellKind {
    /// A room one lives in: walls, floor, windows.
    #[default]
    Room,
    /// A covered open space: posts and a roof.
    Canopy,
    /// A passage through: an arch.
    Arch,
    /// A garden: grass and a fence.
    Garden,
    /// A floor in the open on top of a room below.
    Terrace,
}

impl CellKind {
    pub const ALL: [CellKind; 5] = [CellKind::Room, CellKind::Canopy, CellKind::Arch, CellKind::Garden, CellKind::Terrace];

    pub fn label(self) -> &'static str {
        match self {
            CellKind::Room => "Room",
            CellKind::Canopy => "Canopy",
            CellKind::Arch => "Arch",
            CellKind::Garden => "Garden",
            CellKind::Terrace => "Terrace",
        }
    }
}

/// One cell of a building, at its place in the building's grid of cells
/// (x across, y up, z deep, before the building is turned).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub at: [i32; 3],
    #[serde(default)]
    pub kind: CellKind,
}

/// A building placed on the map, on its own or in a village.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub id: Id,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Its village and district, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub village: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub district: Option<Id>,
    /// The north-west column of its footprint and the height of its floor.
    pub origin: [i32; 3],
    /// Quarter turns clockwise seen from above.
    #[serde(default)]
    pub turns: u8,
    pub source: BuildingSource,
    /// A cell's size in blocks (across, up, deep): the Architecture Pack's.
    #[serde(default = "default_cell")]
    pub cell: [i32; 3],
    pub cells: Vec<Cell>,
    /// The pack's settings as set on this building (Wealth, Roof…).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f32>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub locked: bool,
    /// Its blocks when it is made of a schematic rather than of cells (a
    /// building of a village built from its pack).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Box<Model>>,
    /// Moved or turned by hand since its village built it: kept, where it
    /// is, when the village is built again (as a locked one).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved: bool,
    /// What it is made of in place of its pack's blocks, which its cells and
    /// its model keep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materials: Option<crate::local_materials::Materials>,
}

/// The blocks of a building made of a schematic: its box's size, and each
/// block from its corner before the building is turned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub size: [i32; 3],
    /// How far its lowest block lies under the land at its middle (its
    /// foundations), so that it stands as deep where it is moved.
    #[serde(default)]
    pub sunk: i32,
    pub palette: Vec<String>,
    /// x, y, z from its corner, and the state's place in `palette`.
    pub blocks: Vec<[u16; 4]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub block_entities: Vec<BlockEntity>,
}

pub use crate::facade::turn_state;

/// Take out of `s` the blocks and block entities inside each box of
/// `boxes` (both corners inclusive) but those at `kept`: a model of each,
/// `s` keeping the rest.
pub fn take_models(s: &mut Structure, boxes: &[([i32; 3], [i32; 3])], kept: &std::collections::HashSet<[i32; 3]>) -> Vec<Model> {
    let mut models: Vec<Model> = boxes.iter().map(|(lo, hi)| Model { size: [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1], sunk: 0, palette: Vec::new(), blocks: Vec::new(), block_entities: Vec::new() }).collect();
    let mut index: Vec<std::collections::HashMap<u16, u16>> = vec![Default::default(); boxes.len()];
    let within = |p: [i32; 3]| boxes.iter().position(|(lo, hi)| (0..3).all(|a| p[a] >= lo[a] && p[a] <= hi[a])).filter(|_| !kept.contains(&p));
    for sec in &mut s.sections {
        let pos = sec.pos;
        let probe = Section { pos, blocks: Vec::new() };
        sec.blocks.retain(|&(i, k)| {
            let p = probe.block(i);
            let Some(m) = within(p) else { return true };
            let lo = boxes[m].0;
            let model = &mut models[m];
            let state = *index[m].entry(k).or_insert_with(|| {
                model.palette.push(s.palette[k as usize].clone());
                (model.palette.len() - 1) as u16
            });
            model.blocks.push([(p[0] - lo[0]) as u16, (p[1] - lo[1]) as u16, (p[2] - lo[2]) as u16, state]);
            false
        });
    }
    s.block_entities.retain(|e| {
        let Some(m) = within(e.pos) else { return true };
        let lo = boxes[m].0;
        models[m].block_entities.push(BlockEntity { pos: [e.pos[0] - lo[0], e.pos[1] - lo[1], e.pos[2] - lo[2]], ..e.clone() });
        false
    });
    s.finish();
    models
}

/// Take the blocks and block entities of `s` at `places` away.
pub fn take_blocks(s: &mut Structure, places: &std::collections::HashSet<[i32; 3]>) {
    for sec in &mut s.sections {
        let probe = Section { pos: sec.pos, blocks: Vec::new() };
        sec.blocks.retain(|&(i, _)| !places.contains(&probe.block(i)));
    }
    s.block_entities.retain(|e| !places.contains(&e.pos));
    s.finish();
}

fn default_cell() -> [i32; 3] {
    [5, 5, 5]
}

/// A wall along a line: its points, its height and thickness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub village: Option<Id>,
    /// Its line, columns with the height of the land under each.
    pub points: Vec<[i32; 3]>,
    pub height: i32,
    #[serde(default = "one")]
    pub thickness: i32,
    #[serde(default)]
    pub locked: bool,
}

fn one() -> i32 {
    1
}

/// Something of a map's settlements, as the Selection tool picks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Item {
    Village(Id),
    District(Id),
    Building(Id),
    Wall(Id),
}

/// A rectangle of columns, both corners inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprint {
    pub min: [i32; 2],
    pub max: [i32; 2],
}

impl Footprint {
    pub fn contains(&self, x: i32, z: i32) -> bool {
        x >= self.min[0] && x <= self.max[0] && z >= self.min[1] && z <= self.max[1]
    }

    pub fn overlaps(&self, o: &Footprint) -> bool {
        self.min[0] <= o.max[0] && o.min[0] <= self.max[0] && self.min[1] <= o.max[1] && o.min[1] <= self.max[1]
    }

    pub fn centre(&self) -> [f64; 2] {
        [(self.min[0] + self.max[0] + 1) as f64 / 2.0, (self.min[1] + self.max[1] + 1) as f64 / 2.0]
    }

    /// The footprint grown by `n` columns on every side.
    pub fn grown(&self, n: i32) -> Footprint {
        Footprint { min: [self.min[0] - n, self.min[1] - n], max: [self.max[0] + n, self.max[1] + n] }
    }
}

/// Whether column `(x, z)` lies inside polygon `outline`.
pub fn inside(outline: &[[i32; 2]], x: f64, z: f64) -> bool {
    let n = outline.len();
    if n < 3 {
        return false;
    }
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, zi) = (outline[i][0] as f64, outline[i][1] as f64);
        let (xj, zj) = (outline[j][0] as f64, outline[j][1] as f64);
        if (zi > z) != (zj > z) && x < (xj - xi) * (z - zi) / (zj - zi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// The patches of painted `cells` (a patch's cells side by side; cells
/// meeting corner to corner only are apart), in order of their first cell.
pub fn cell_patches(cells: &[[i32; 2]]) -> Vec<std::collections::HashSet<[i32; 2]>> {
    use std::collections::HashSet;
    let all: HashSet<[i32; 2]> = cells.iter().copied().collect();
    let mut sorted: Vec<[i32; 2]> = all.iter().copied().collect();
    sorted.sort_unstable();
    let mut seen: HashSet<[i32; 2]> = HashSet::new();
    let mut out = Vec::new();
    for &c in &sorted {
        if !seen.insert(c) {
            continue;
        }
        let mut patch = vec![c];
        let mut i = 0;
        while i < patch.len() {
            let [x, z] = patch[i];
            i += 1;
            for n in [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]] {
                if all.contains(&n) && seen.insert(n) {
                    patch.push(n);
                }
            }
        }
        out.push(patch.into_iter().collect());
    }
    out
}

/// The outline of the largest patch of painted `cells` (each `size` ×
/// `size` blocks, by its corner over `size`): the corners of the polygon
/// round its outer edge, in blocks, clockwise on the map.
pub fn cells_outline(cells: &[[i32; 2]], size: i32) -> Vec<[i32; 2]> {
    use std::collections::{HashMap, HashSet};
    // (The first of two as large.)
    let patch = cell_patches(cells).into_iter().rev().max_by_key(|p| p.len()).unwrap_or_default();
    // Its edges, each with the patch on its right as one walks it.
    let mut edges: HashMap<[i32; 2], Vec<[i32; 2]>> = HashMap::new();
    for &[x, z] in &patch {
        if !patch.contains(&[x, z - 1]) {
            edges.entry([x, z]).or_default().push([x + 1, z]);
        }
        if !patch.contains(&[x + 1, z]) {
            edges.entry([x + 1, z]).or_default().push([x + 1, z + 1]);
        }
        if !patch.contains(&[x, z + 1]) {
            edges.entry([x + 1, z + 1]).or_default().push([x, z + 1]);
        }
        if !patch.contains(&[x - 1, z]) {
            edges.entry([x, z + 1]).or_default().push([x, z]);
        }
    }
    // From its top left corner, on to the left where two ways part (on
    // round a corner where the patch touches itself).
    let Some(&start) = edges.keys().min_by_key(|v| (v[1], v[0])) else { return Vec::new() };
    let mut used: HashSet<([i32; 2], [i32; 2])> = HashSet::new();
    let (mut at, mut dir) = (start, [0, -1]);
    let mut corners = vec![start];
    loop {
        let outs = edges.get(&at).map_or(&[][..], |v| v.as_slice());
        let left = [dir[1], -dir[0]];
        let right = [-dir[1], dir[0]];
        let Some(n) = [left, dir, right].into_iter().map(|d| [at[0] + d[0], at[1] + d[1]]).find(|n| outs.contains(n) && !used.contains(&(at, *n))) else { break };
        used.insert((at, n));
        let d = [n[0] - at[0], n[1] - at[1]];
        // A corner where the way turns.
        if d != dir && at != start {
            corners.push(at);
        }
        (at, dir) = (n, d);
        if at == start {
            break;
        }
    }
    corners.into_iter().map(|[x, z]| [x * size, z * size]).collect()
}

/// The box of a polygon's points.
pub fn bounds(outline: &[[i32; 2]]) -> Option<Footprint> {
    let first = outline.first()?;
    let mut f = Footprint { min: *first, max: *first };
    for p in outline {
        f.min = [f.min[0].min(p[0]), f.min[1].min(p[1])];
        f.max = [f.max[0].max(p[0]), f.max[1].max(p[1])];
    }
    Some(f)
}

impl Village {
    /// The district column `(x, z)` lies in, if any.
    pub fn district_at(&self, x: f64, z: f64) -> Option<&District> {
        self.districts.iter().rev().find(|d| inside(&d.outline, x, z))
    }
}

impl Building {
    /// A building of `source` of one room at `origin`.
    pub fn new(id: Id, origin: [i32; 3], source: BuildingSource) -> Self {
        Building { id, name: String::new(), village: None, district: None, origin, turns: 0, source, cell: default_cell(), cells: vec![Cell { at: [0, 0, 0], kind: CellKind::Room }], params: BTreeMap::new(), seed: id as u64, locked: false, model: None, moved: false, materials: None }
    }

    /// The box of its cells in the grid of cells: lowest and highest.
    pub fn cell_bounds(&self) -> ([i32; 3], [i32; 3]) {
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for c in &self.cells {
            for a in 0..3 {
                lo[a] = lo[a].min(c.at[a]);
                hi[a] = hi[a].max(c.at[a]);
            }
        }
        if self.cells.is_empty() {
            return ([0; 3], [0; 3]);
        }
        (lo, hi)
    }

    /// Its size in blocks before it is turned: across, up, deep.
    pub fn size(&self) -> [i32; 3] {
        if let Some(m) = &self.model {
            return m.size;
        }
        // Cells side by side share the wall between them: n cells are
        // n × (cell − 1) + 1 blocks across, always odd for cells of 5.
        let (lo, hi) = self.cell_bounds();
        [(hi[0] - lo[0] + 1) * (self.cell[0] - 1) + 1, (hi[1] - lo[1] + 1) * self.cell[1], (hi[2] - lo[2] + 1) * (self.cell[2] - 1) + 1]
    }

    /// Laid by its village's pack, and laid again when its village is
    /// built again (unless locked or moved): a model, or a house of cells
    /// its pack drew (`params["pack house"]`).
    pub fn of_pack(&self) -> bool {
        self.model.is_some() || self.params.contains_key("pack house")
    }

    /// The columns it stands on.
    pub fn footprint(&self) -> Footprint {
        let [w, _, d] = self.size();
        let (w, d) = if self.turns % 2 == 1 { (d, w) } else { (w, d) };
        Footprint { min: [self.origin[0], self.origin[2]], max: [self.origin[0] + w - 1, self.origin[2] + d - 1] }
    }

    /// The column of block `(lx, lz)` of the building before it is turned.
    pub fn to_world(&self, lx: i32, lz: i32) -> [i32; 2] {
        let [w, _, d] = self.size();
        let (x, z) = (self.origin[0], self.origin[2]);
        match self.turns % 4 {
            0 => [x + lx, z + lz],
            1 => [x + (d - 1 - lz), z + lx],
            2 => [x + (w - 1 - lx), z + (d - 1 - lz)],
            _ => [x + lz, z + (w - 1 - lx)],
        }
    }

    /// Its blocks before it is turned, `(x, y, z)` from its corner, with
    /// their state: its rooms a timber-framed house under a pitched roof
    /// (see [`crate::house`]), its other cells a few plain blocks each; or
    /// all of it as its style has it (see [`crate::facade_house`]).
    pub fn blocks(&self) -> Vec<([i32; 3], String)> {
        let drawn = crate::facade_house::blocks(self);
        let own = drawn.is_some();
        let mut blocks: std::collections::HashMap<_, _> = drawn.unwrap_or_else(|| crate::house::rooms(self).into_iter().collect());
        // Architectural walls win shared columns. An open deck cannot
        // overwrite a window or close the front door with a fence.
        let mut extra = if own { Vec::new() } else { self.other_cells() };
        extra.sort_by_key(|(p, s)| (*p, *s));
        for (p, s) in extra {
            blocks.entry(p).or_insert_with(|| s.to_owned());
        }
        if !own {
            crate::connect::connect(&mut blocks);
        }
        // Its foundation: `params.foundation` layers of cobblestone (of its
        // style's stone, if it has one) under the plinth's columns (a
        // village's house sunk in the land).
        let found = self.params.get("foundation").copied().unwrap_or(0.0).round() as i32;
        if found > 0 {
            let of = crate::facade_house::foundation(self).unwrap_or_else(|| "minecraft:cobblestone".to_owned());
            let plinth: Vec<[i32; 3]> = blocks.keys().filter(|p| p[1] == 0).copied().collect();
            for p in plinth {
                for y in -found..0 {
                    blocks.entry([p[0], y, p[2]]).or_insert_with(|| of.clone());
                }
            }
        }
        let mut out: Vec<_> = blocks.into_iter().collect();
        if let Some(m) = &self.materials {
            for (_, s) in out.iter_mut().filter(|(p, _)| !own || p[1] < 0) {
                if let std::borrow::Cow::Owned(new) = m.swap(s) {
                    *s = new;
                }
            }
        }
        out.sort_by_key(|(p, _)| *p);
        out
    }

    /// The blocks of its cells that are not rooms: canopies, arches,
    /// gardens and terraces.
    fn other_cells(&self) -> Vec<([i32; 3], &'static str)> {
        let (lo, _) = self.cell_bounds();
        let [cw, ch, cd] = self.cell;
        let roof = if self.seed.is_multiple_of(2) { "minecraft:dark_oak_planks" } else { "minecraft:bricks" };
        let has = |at: [i32; 3]| self.cells.iter().find(|c| c.at == at).map(|c| c.kind);
        // The columns of the gardens and terraces of each storey: those side
        // by side are one, a fence only round them all.
        let yards: std::collections::HashSet<[i32; 3]> = self
            .cells
            .iter()
            .filter(|c| matches!(c.kind, CellKind::Garden | CellKind::Terrace))
            .flat_map(|c| (0..cw).flat_map(move |x| (0..cd).map(move |z| [(c.at[0] - lo[0]) * (cw - 1) + x, c.at[1], (c.at[2] - lo[2]) * (cd - 1) + z])))
            .collect();
        let mut out = Vec::new();
        for c in &self.cells {
            let bx = (c.at[0] - lo[0]) * (cw - 1);
            let by = (c.at[1] - lo[1]) * ch;
            let bz = (c.at[2] - lo[2]) * (cd - 1);
            let above = has([c.at[0], c.at[1] + 1, c.at[2]]);
            let side = |dx: i32, dz: i32| has([c.at[0] + dx, c.at[1], c.at[2] + dz]).is_some_and(|k| matches!(k, CellKind::Room | CellKind::Arch));
            let open_w = side(-1, 0);
            let open_e = side(1, 0);
            let ground = c.at[1] == lo[1];
            for x in 0..cw {
                for z in 0..cd {
                    let edge_w = x == 0;
                    let edge_e = x == cw - 1;
                    let edge_n = z == 0;
                    let edge_s = z == cd - 1;
                    let corner = (edge_w || edge_e) && (edge_n || edge_s);
                    let p = |y: i32| [bx + x, by + y, bz + z];
                    let fenced = (edge_w || edge_e || edge_n || edge_s) && (-1..=1).any(|i| (-1..=1).any(|k| !yards.contains(&[bx + x + i, c.at[1], bz + z + k])));
                    match c.kind {
                        CellKind::Room => {}
                        CellKind::Canopy => {
                            if ground {
                                out.push((p(0), "minecraft:smooth_stone"));
                            }
                            if corner {
                                for y in 1..ch {
                                    out.push((p(y), "minecraft:oak_fence"));
                                }
                            }
                        }
                        CellKind::Arch => {
                            out.push((p(0), "minecraft:stone_bricks"));
                            for y in 1..ch {
                                let top = y >= ch - 2;
                                if (edge_w || edge_e) && !(edge_w && open_w || edge_e && open_e) || top && (edge_w || edge_e || edge_n || edge_s) {
                                    out.push((p(y), "minecraft:stone_bricks"));
                                }
                            }
                        }
                        CellKind::Garden => {
                            out.push((p(0), "minecraft:grass_block"));
                            if fenced {
                                out.push((p(1), "minecraft:oak_fence"));
                            } else if !(edge_w || edge_e || edge_n || edge_s) && (x + z + self.seed as i32) % 3 == 0 {
                                out.push((p(1), "minecraft:poppy"));
                            }
                        }
                        CellKind::Terrace => {
                            out.push((p(0), "minecraft:spruce_planks"));
                            if fenced {
                                out.push((p(1), "minecraft:oak_fence"));
                            }
                        }
                    }
                    // A roof where nothing stands above a room, a canopy or an arch.
                    if above.is_none() && matches!(c.kind, CellKind::Canopy | CellKind::Arch) {
                        out.push((p(ch), roof));
                    }
                }
            }
        }
        out
    }

    /// The structure of a building made of a schematic, numbered `id`:
    /// its blocks and block entities turned and put in place.
    pub fn model_structure(&self, id: u32, name: &str) -> Option<Structure> {
        let m = self.model.as_ref()?;
        let states: Vec<String> = m.palette.iter().map(|p| turn_state(&self.materials.as_ref().map_or(p.into(), |l| l.swap(p)), self.turns)).collect();
        let blocks: Vec<([i32; 3], &str)> = m.blocks.iter().map(|b| {
            let [x, z] = self.to_world(b[0] as i32, b[2] as i32);
            ([x, self.origin[1] + b[1] as i32, z], states[b[3] as usize].as_str())
        }).collect();
        let air = self.inside(&blocks);
        let blocks: Vec<([i32; 3], &str)> = blocks.into_iter().chain(air.into_iter().map(|p| (p, "minecraft:air"))).collect();
        let mut s = structure_of(id, name, Item::Building(self.id), &blocks);
        s.block_entities = m.block_entities.iter().map(|e| {
            let [x, z] = self.to_world(e.pos[0], e.pos[2]);
            BlockEntity { pos: [x, self.origin[1] + e.pos[1], z], ..e.clone() }
        }).collect();
        Some(s)
    }

    /// Its blocks in the world.
    pub fn world_blocks(&self) -> Vec<([i32; 3], String)> {
        self.blocks().into_iter().map(|([x, y, z], s)| {
            let [wx, wz] = self.to_world(x, z);
            ([wx, self.origin[1] + y, wz], turn_state(&s, self.turns))
        }).collect()
    }

    /// The height of its floor in the world: the land's top under it, its
    /// model's layers sunk under that.
    pub fn floor_y(&self) -> i32 {
        self.origin[1] + self.model.as_ref().map_or(0, |m| m.sunk)
    }

    /// What it leaves empty inside, from its floor up, its `blocks` in the
    /// world given: in each column of its floor, the gaps between its own
    /// blocks (over its floors and furniture, under its ceilings and roof),
    /// which the land under it, its plants and trees must not fill. Out of
    /// its walls (under its eaves, between a flower box and a shutter) and
    /// in its yards, the land stays.
    pub fn inside<S: AsRef<str>>(&self, blocks: &[([i32; 3], S)]) -> Vec<[i32; 3]> {
        let floor = self.floor_y();
        let all: std::collections::HashSet<[i32; 3]> = blocks.iter().map(|(p, _)| *p).collect();
        let mut columns: std::collections::HashMap<(i32, i32), Vec<i32>> = std::collections::HashMap::new();
        for (p, state) in blocks {
            if p[1] >= floor && !crate::objects::is_nothing(state.as_ref()) {
                columns.entry((p[0], p[2])).or_default().push(p[1]);
            }
        }
        let mut out = Vec::new();
        for ((x, z), mut ys) in columns {
            ys.sort_unstable();
            if ys[0] != floor {
                continue;
            }
            for w in ys.windows(2) {
                out.extend((w[0] + 1..w[1]).map(|y| [x, y, z]).filter(|p| !all.contains(p)));
            }
        }
        // And the way under its cells over the void, over the ground.
        for ([lx, lz], top) in crate::supports::passages(self) {
            let [x, z] = self.to_world(lx, lz);
            out.extend((floor + 1..floor + top).map(|y| [x, y, z]).filter(|p| !all.contains(p)));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The columns its blocks stand in, its roof's eaves included: a
    /// model's blocks, a house of cells' as it lays them.
    pub fn columns(&self) -> std::collections::HashSet<(i32, i32)> {
        match &self.model {
            Some(m) => m.blocks.iter().map(|q| {
                let [x, z] = self.to_world(q[0] as i32, q[2] as i32);
                (x, z)
            }).collect(),
            None => self.world_blocks().into_iter().map(|(p, _)| (p[0], p[2])).collect(),
        }
    }
}

impl Wall {
    /// Its columns, one wide along its line (Bresenham between points),
    /// each with the height of the land there.
    pub fn columns(&self) -> Vec<[i32; 3]> {
        let mut out: Vec<[i32; 3]> = Vec::new();
        for w in self.points.windows(2) {
            let ([x0, y0, z0], [x1, y1, z1]) = (w[0], w[1]);
            let n = (x1 - x0).abs().max((z1 - z0).abs()).max(1);
            for i in 0..=n {
                let t = i as f64 / n as f64;
                let p = [x0 + ((x1 - x0) as f64 * t).round() as i32, y0 + ((y1 - y0) as f64 * t).round() as i32, z0 + ((z1 - z0) as f64 * t).round() as i32];
                if out.last().is_none_or(|l| l[0] != p[0] || l[2] != p[2]) {
                    out.push(p);
                }
            }
        }
        if self.points.len() == 1 {
            out.push(self.points[0]);
        }
        out
    }

    pub fn footprint(&self) -> Option<Footprint> {
        let pts: Vec<[i32; 2]> = self.points.iter().map(|p| [p[0], p[2]]).collect();
        bounds(&pts).map(|f| f.grown(self.thickness / 2))
    }

    /// Its blocks: stone bricks up to its height, crenels on top.
    pub fn world_blocks(&self) -> Vec<([i32; 3], &'static str)> {
        let mut out = Vec::new();
        let r = self.thickness.max(1);
        let mut seen = std::collections::HashSet::new();
        for (i, [x, y, z]) in self.columns().into_iter().enumerate() {
            for dx in -(r / 2)..r - r / 2 {
                for dz in -(r / 2)..r - r / 2 {
                    if !seen.insert((x + dx, z + dz)) {
                        continue;
                    }
                    for h in 0..self.height {
                        out.push(([x + dx, y + h, z + dz], "minecraft:stone_bricks"));
                    }
                    if i % 2 == 0 {
                        out.push(([x + dx, y + self.height, z + dz], "minecraft:stone_brick_wall"));
                    }
                }
            }
        }
        out
    }
}

/// A structure of `blocks`, numbered `id`, named `name`, owned by `owner`.
/// Blocks with owned states, as `structure_of` takes them.
fn refs(blocks: &[([i32; 3], String)]) -> Vec<([i32; 3], &str)> {
    blocks.iter().map(|(p, s)| (*p, s.as_str())).collect()
}

pub fn structure_of(id: u32, name: &str, owner: Item, blocks: &[([i32; 3], &str)]) -> Structure {
    let mut palette: Vec<String> = Vec::new();
    let mut index: std::collections::HashMap<&str, u16> = std::collections::HashMap::new();
    let mut sections: BTreeMap<[i32; 3], BTreeMap<u16, u16>> = BTreeMap::new();
    for &([x, y, z], state) in blocks {
        let k = *index.entry(state).or_insert_with(|| {
            palette.push(state.to_string());
            (palette.len() - 1) as u16
        });
        sections.entry([x.div_euclid(16), y.div_euclid(16), z.div_euclid(16)]).or_default().insert(Section::index(x, y, z), k);
    }
    let mut s = Structure {
        id,
        name: name.to_string(),
        kind: String::new(),
        seed: 0,
        palette,
        sections: sections.into_iter().map(|(pos, b)| Section { pos, blocks: b.into_iter().collect() }).collect(),
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
        min: [0; 3],
        max: [0; 3],
        waterlog: false,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: Default::default(),
        recipe: None,
        ground: Vec::new(),
        owner: Some(owner),
        wild: Vec::new(),
        way: Vec::new(), link: None, wet: Vec::new(), laid: None,
    };
    s.finish();
    s
}

impl Settlements {
    pub fn is_empty(&self) -> bool {
        self.villages.is_empty() && self.buildings.is_empty() && self.walls.is_empty()
    }

    /// A new number.
    pub fn take_id(&mut self) -> Id {
        let used = || self.villages.iter().map(|v| v.id).chain(self.villages.iter().flat_map(|v| v.districts.iter().map(|d| d.id))).chain(self.buildings.iter().map(|b| b.id)).chain(self.walls.iter().map(|w| w.id));
        let id = self.span.next(used(), || self.next_id.max(used().max().map_or(0, |m| m + 1)).max(1));
        self.next_id = self.next_id.max(id + 1);
        id
    }

    pub fn village(&self, id: Id) -> Option<&Village> {
        self.villages.iter().find(|v| v.id == id)
    }

    pub fn village_mut(&mut self, id: Id) -> Option<&mut Village> {
        self.villages.iter_mut().find(|v| v.id == id)
    }

    pub fn building(&self, id: Id) -> Option<&Building> {
        self.buildings.iter().find(|b| b.id == id)
    }

    /// The first other building that building `id` runs into: a column
    /// both stand in, their eaves included.
    pub fn clash(&self, id: Id) -> Option<Id> {
        let b = self.building(id)?;
        let near = b.footprint().grown(2);
        let mine = b.columns();
        self.buildings.iter().filter(|o| o.id != id && o.footprint().grown(2).overlaps(&near)).find(|o| !o.columns().is_disjoint(&mine)).map(|o| o.id)
    }

    pub fn building_mut(&mut self, id: Id) -> Option<&mut Building> {
        self.buildings.iter_mut().find(|b| b.id == id)
    }

    pub fn wall(&self, id: Id) -> Option<&Wall> {
        self.walls.iter().find(|w| w.id == id)
    }

    /// The village and district a district number names.
    pub fn district(&self, id: Id) -> Option<(&Village, &District)> {
        self.villages.iter().find_map(|v| v.districts.iter().find(|d| d.id == id).map(|d| (v, d)))
    }

    /// The village column `(x, z)` lies in (the last drawn on top).
    pub fn village_at(&self, x: f64, z: f64) -> Option<&Village> {
        self.villages.iter().rev().find(|v| inside(&v.outline, x, z))
    }

    /// The village and district of column `(x, z)`.
    pub fn place_of(&self, x: f64, z: f64) -> (Option<Id>, Option<Id>) {
        match self.village_at(x, z) {
            Some(v) => (Some(v.id), v.district_at(x, z).map(|d| d.id)),
            None => (None, None),
        }
    }

    /// Give building `id` the village and district its footprint's centre
    /// lies in.
    pub fn settle(&mut self, id: Id) {
        let Some(c) = self.building(id).map(|b| b.footprint().centre()) else { return };
        let (v, d) = self.place_of(c[0], c[1]);
        if let Some(b) = self.building_mut(id) {
            (b.village, b.district) = (v, d);
        }
    }

    /// What is at column `(x, z)`: a building or a wall before a district,
    /// before a village.
    pub fn hit(&self, x: f64, z: f64) -> Option<Item> {
        let (xi, zi) = (x.floor() as i32, z.floor() as i32);
        if let Some(b) = self.buildings.iter().rev().find(|b| b.footprint().contains(xi, zi)) {
            return Some(Item::Building(b.id));
        }
        if let Some(w) = self.walls.iter().rev().find(|w| w.columns().iter().any(|c| (c[0] - xi).abs() <= w.thickness / 2 + 1 && (c[2] - zi).abs() <= w.thickness / 2 + 1)) {
            return Some(Item::Wall(w.id));
        }
        let v = self.village_at(x, z).filter(|v| v.frame.is_none_or(|f| f.contains(xi, zi)))?;
        Some(v.district_at(x, z).map_or(Item::Village(v.id), |d| Item::District(d.id)))
    }

    /// The columns an item stands on, roughly: its box.
    pub fn bounds_of(&self, item: Item) -> Option<Footprint> {
        match item {
            Item::Village(id) => bounds(&self.village(id)?.framed()),
            Item::District(id) => bounds(&self.district(id)?.1.outline),
            Item::Building(id) => Some(self.building(id)?.footprint()),
            Item::Wall(id) => self.wall(id)?.footprint(),
        }
    }

    pub fn is_locked(&self, item: Item) -> bool {
        match item {
            Item::Village(id) => self.village(id).is_some_and(|v| v.locked),
            Item::District(id) => self.district(id).is_some_and(|(v, _)| v.locked),
            Item::Building(id) => self.building(id).is_some_and(|b| b.locked),
            Item::Wall(id) => self.wall(id).is_some_and(|w| w.locked),
        }
    }

    /// Take away, locked or not, the villages, buildings and walls with no
    /// column where `keep(x, z)` holds: what a map made smaller leaves of
    /// them. Returns how many were taken.
    pub fn keep_within(&mut self, keep: impl Fn(i32, i32) -> bool) -> usize {
        let mut gone = Vec::new();
        gone.extend(self.villages.iter().filter(|v| !v.outline.iter().any(|p| keep(p[0], p[1]))).map(|v| Item::Village(v.id)));
        gone.extend(self.buildings.iter().filter(|b| !keep(b.origin[0], b.origin[2])).map(|b| Item::Building(b.id)));
        gone.extend(self.walls.iter().filter(|w| !w.points.iter().any(|p| keep(p[0], p[2]))).map(|w| Item::Wall(w.id)));
        for &item in &gone {
            match item {
                Item::Village(id) => self.villages.iter_mut().filter(|v| v.id == id).for_each(|v| v.locked = false),
                Item::Building(id) => self.buildings.iter_mut().filter(|b| b.id == id).for_each(|b| b.locked = false),
                Item::Wall(id) => self.walls.iter_mut().filter(|w| w.id == id).for_each(|w| w.locked = false),
                Item::District(_) => {}
            }
        }
        self.remove(&gone)
    }

    /// Take items away: a village takes its districts and the buildings its
    /// pack laid; its other buildings and its walls leave it (they stay on
    /// their own); locked ones stay.
    /// Returns how many were taken.
    pub fn remove(&mut self, items: &[Item]) -> usize {
        let mut n = 0;
        for &item in items {
            if self.is_locked(item) {
                continue;
            }
            match item {
                Item::Village(id) => {
                    let before = self.villages.len();
                    self.villages.retain(|v| v.id != id);
                    if self.villages.len() < before {
                        n += 1;
                        // The buildings it built from its pack go with it
                        // (those locked stay, on their own); those placed by
                        // hand stay, on their own.
                        self.buildings.retain(|b| b.village != Some(id) || !b.of_pack() || b.locked);
                        for b in self.buildings.iter_mut().filter(|b| b.village == Some(id)) {
                            (b.village, b.district) = (None, None);
                        }
                        for w in self.walls.iter_mut().filter(|w| w.village == Some(id)) {
                            w.village = None;
                        }
                    }
                }
                Item::District(id) => {
                    for v in &mut self.villages {
                        let before = v.districts.len();
                        v.districts.retain(|d| d.id != id);
                        n += before - v.districts.len();
                    }
                    for b in self.buildings.iter_mut().filter(|b| b.district == Some(id)) {
                        b.district = None;
                    }
                }
                Item::Building(id) => {
                    let before = self.buildings.len();
                    self.buildings.retain(|b| b.id != id);
                    n += before - self.buildings.len();
                }
                Item::Wall(id) => {
                    let before = self.walls.len();
                    self.walls.retain(|w| w.id != id);
                    n += before - self.walls.len();
                }
            }
        }
        n
    }

    /// Move items by `(dx, dz)` columns (`dy` for each building and wall:
    /// see [`Settlements::translate_with`]).
    pub fn translate(&mut self, items: &[Item], dx: i32, dz: i32) {
        self.translate_with(items, dx, dz, |_, _| None);
    }

    /// Move items by `(dx, dz)`; `ground(x, z)` gives the land's height at
    /// a column, for buildings and walls to sit on it where they land.
    pub fn translate_with(&mut self, items: &[Item], dx: i32, dz: i32, ground: impl Fn(i32, i32) -> Option<i32>) {
        let mut buildings: Vec<Id> = Vec::new();
        let mut walls: Vec<Id> = Vec::new();
        for &item in items {
            match item {
                Item::Village(id) => {
                    if let Some(v) = self.village_mut(id) {
                        for p in v.outline.iter_mut().chain(v.districts.iter_mut().flat_map(|d| d.outline.iter_mut())) {
                            *p = [p[0] + dx, p[1] + dz];
                        }
                        for m in &mut v.marks {
                            m.shape.translate(dx, dz);
                        }
                        if let Some(f) = &mut v.frame {
                            for p in [&mut f.min, &mut f.max] {
                                *p = [p[0] + dx, p[1] + dz];
                            }
                        }
                        for c in v.streets.iter_mut().chain(v.districts.iter_mut().flat_map(|d| d.streets.iter_mut())) {
                            *c = [c[0] + dx, c[1] + dz];
                        }
                    }
                    buildings.extend(self.buildings.iter().filter(|b| b.village == Some(id)).map(|b| b.id));
                    walls.extend(self.walls.iter().filter(|w| w.village == Some(id)).map(|w| w.id));
                }
                Item::District(id) => {
                    for v in &mut self.villages {
                        if let Some(d) = v.districts.iter_mut().find(|d| d.id == id) {
                            for p in &mut d.outline {
                                *p = [p[0] + dx, p[1] + dz];
                            }
                        }
                    }
                    buildings.extend(self.buildings.iter().filter(|b| b.district == Some(id)).map(|b| b.id));
                }
                Item::Building(id) => buildings.push(id),
                Item::Wall(id) => walls.push(id),
            }
        }
        buildings.sort_unstable();
        buildings.dedup();
        walls.sort_unstable();
        walls.dedup();
        let moved_villages = items.iter().any(|i| matches!(i, Item::Village(_) | Item::District(_)));
        for id in &buildings {
            if let Some(b) = self.building_mut(*id) {
                b.origin[0] += dx;
                b.origin[2] += dz;
                let c = b.footprint().centre();
                if let Some(y) = ground(c[0] as i32, c[1] as i32) {
                    b.origin[1] = y - b.model.as_ref().map_or(0, |m| m.sunk);
                }
            }
            if !moved_villages {
                self.settle(*id);
            }
        }
        for id in walls {
            if let Some(w) = self.walls.iter_mut().find(|w| w.id == id) {
                for p in &mut w.points {
                    p[0] += dx;
                    p[2] += dz;
                    if let Some(y) = ground(p[0], p[2]) {
                        p[1] = y;
                    }
                }
            }
        }
    }

    /// Turn buildings a quarter turn clockwise `turns` times about the
    /// centre of their group, each building turned on itself too.
    pub fn rotate(&mut self, ids: &[Id], turns: u8) {
        let fps: Vec<Footprint> = ids.iter().filter_map(|id| self.building(*id).map(|b| b.footprint())).collect();
        let Some(all) = bounds(&fps.iter().flat_map(|f| [f.min, f.max]).collect::<Vec<_>>()) else { return };
        let c = all.centre();
        for id in ids {
            let Some(b) = self.building_mut(*id) else { continue };
            if b.locked {
                continue;
            }
            for _ in 0..turns % 4 {
                let f = b.footprint();
                let m = f.centre();
                // The centre turned a quarter clockwise about the group's.
                let (rx, rz) = (c[0] - (m[1] - c[1]), c[1] + (m[0] - c[0]));
                b.turns = (b.turns + 1) % 4;
                let g = b.footprint();
                let (w, d) = ((g.max[0] - g.min[0] + 1) as f64, (g.max[1] - g.min[1] + 1) as f64);
                b.origin[0] = (rx - w / 2.0).round() as i32;
                b.origin[2] = (rz - d / 2.0).round() as i32;
            }
        }
    }

    /// Village `id`'s outline, its districts' and what was drawn for its
    /// steps mapped by `f`, which `back` undoes, about the middle of its
    /// outline.
    fn map_village(&mut self, id: Id, f: impl Fn([f64; 2], [f64; 2]) -> [f64; 2], back: impl Fn([f64; 2], [f64; 2]) -> [f64; 2]) {
        let Some(v) = self.village_mut(id) else { return };
        v.frame = None;
        let Some(b) = bounds(&v.outline) else { return };
        let c = b.centre();
        let g = |p: [f64; 2]| f(p, c);
        let round = |p: [f64; 2]| [p[0].round() as i32, p[1].round() as i32];
        for p in v.outline.iter_mut().chain(v.districts.iter_mut().flat_map(|d| d.outline.iter_mut())) {
            *p = round(g([p[0] as f64, p[1] as f64]));
        }
        for m in &mut v.marks {
            m.shape.map(g, |p| back(p, c));
        }
    }

    /// Village `id` grown (or shrunk) by `factor` about its middle: its
    /// outline, districts and steps drawn; its buildings are built again.
    pub fn scale_village(&mut self, id: Id, factor: f64) {
        let by = |k: f64| move |p: [f64; 2], c: [f64; 2]| [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k];
        self.map_village(id, by(factor), by(1.0 / factor));
        self.release_moved(id);
    }

    /// The buildings of village `id` moved by hand, but for those locked,
    /// built again with it from now on.
    fn release_moved(&mut self, id: Id) {
        for b in self.buildings.iter_mut().filter(|b| b.village == Some(id) && !b.locked) {
            b.moved = false;
        }
    }

    /// Village `id` turned `turns` quarters clockwise about its middle:
    /// its outline, districts, steps drawn and buildings.
    pub fn turn_village(&mut self, id: Id, turns: u8) {
        for _ in 0..turns % 4 {
            self.map_village(id, |p, c| [c[0] - (p[1] - c[1]), c[1] + (p[0] - c[0])], |p, c| [c[0] + (p[1] - c[1]), c[1] - (p[0] - c[0])]);
        }
        let ids: Vec<Id> = self.buildings.iter().filter(|b| b.village == Some(id)).map(|b| b.id).collect();
        self.rotate(&ids, turns);
        self.release_moved(id);
    }

    /// Spread buildings apart from (or draw them towards) the centre of
    /// their group by `factor` (1: as they are).
    pub fn spread(&mut self, ids: &[Id], factor: f64) {
        let fps: Vec<Footprint> = ids.iter().filter_map(|id| self.building(*id).map(|b| b.footprint())).collect();
        let Some(all) = bounds(&fps.iter().flat_map(|f| [f.min, f.max]).collect::<Vec<_>>()) else { return };
        let c = all.centre();
        for id in ids {
            let Some(b) = self.building_mut(*id) else { continue };
            if b.locked {
                continue;
            }
            let m = b.footprint().centre();
            let (nx, nz) = (c[0] + (m[0] - c[0]) * factor, c[1] + (m[1] - c[1]) * factor);
            b.origin[0] += (nx - m[0]).round() as i32;
            b.origin[2] += (nz - m[1]).round() as i32;
        }
    }

    /// Copies of buildings and walls, moved by `(dx, dz)`, with new
    /// numbers, settled where they land: their items.
    pub fn duplicate(&mut self, buildings: &[Building], walls: &[Wall], dx: i32, dz: i32) -> Vec<Item> {
        let mut out = Vec::new();
        for b in buildings {
            let mut b = b.clone();
            b.id = self.take_id();
            b.locked = false;
            // Laid by hand: kept where it is when the village it lands in
            // is built again (not taken back as one of its own).
            b.moved = true;
            b.origin[0] += dx;
            b.origin[2] += dz;
            let id = b.id;
            self.buildings.push(b);
            self.settle(id);
            out.push(Item::Building(id));
        }
        for w in walls {
            let mut w = w.clone();
            w.id = self.take_id();
            w.locked = false;
            for p in &mut w.points {
                p[0] += dx;
                p[2] += dz;
            }
            w.village = self.place_of(w.points[0][0] as f64, w.points[0][2] as f64).0;
            out.push(Item::Wall(w.id));
            self.walls.push(w);
        }
        out
    }

    /// The structures its buildings and walls are built into, numbered
    /// from `first_id`.
    pub fn structures(&self, first_id: u32) -> Vec<Structure> {
        self.structures_since(first_id, &HashMap::new()).into_iter().map(Arc::unwrap_or_clone).collect()
    }

    /// The same, those of `same` (what stands for an item that has not
    /// changed) taken as they are but for their number, the others built
    /// side by side.
    fn structures_since(&self, first_id: u32, same: &HashMap<Item, Arc<Structure>>) -> Vec<Arc<Structure>> {
        use rayon::prelude::*;
        let known = |item: Item, id: u32| {
            same.get(&item).map(|s| if s.id == id { s.clone() } else { Arc::new(Structure { id, ..(**s).clone() }) })
        };
        let mut out: Vec<Arc<Structure>> = self
            .buildings
            .par_iter()
            .enumerate()
            .map(|(k, b)| {
                let id = first_id + k as u32;
                known(Item::Building(b.id), id).unwrap_or_else(|| {
                    let name = if b.name.is_empty() { b.source.label().to_string() } else { b.name.clone() };
                    // Its blocks, and air where it is empty inside: the land and
                    // its plants cleared out of its rooms.
                    Arc::new(b.model_structure(id, &name).unwrap_or_else(|| {
                        let blocks = b.world_blocks();
                        let air = b.inside(&blocks);
                        let mut all = refs(&blocks);
                        all.extend(air.into_iter().map(|p| (p, "minecraft:air")));
                        structure_of(id, &name, Item::Building(b.id), &all)
                    }))
                })
            })
            .collect();
        let first = first_id + out.len() as u32;
        out.extend(self.walls.iter().enumerate().map(|(k, w)| {
            let id = first + k as u32;
            known(Item::Wall(w.id), id).unwrap_or_else(|| Arc::new(structure_of(id, "Wall", Item::Wall(w.id), &w.world_blocks())))
        }));
        out
    }

    /// The columns Apply leaves as they are: each building's footprint
    /// and wall's line grown by `margin`, and a locked village's whole
    /// outline (as boxes).
    pub fn protected(&self, margin: i32) -> Vec<Footprint> {
        let mut out: Vec<Footprint> = self.buildings.iter().map(|b| b.footprint().grown(margin)).collect();
        out.extend(self.walls.iter().filter_map(|w| w.footprint()).map(|f| f.grown(margin)));
        out.extend(self.villages.iter().filter(|v| v.locked || v.built).filter_map(|v| bounds(&v.outline)));
        out
    }

    /// Whether column `(x, z)` is protected from Apply (see
    /// [`Settlements::protected`]): a locked or built village's outline is followed
    /// exactly.
    pub fn protects(&self, x: i32, z: i32, margin: i32) -> bool {
        self.buildings.iter().any(|b| b.footprint().grown(margin).contains(x, z))
            || self.walls.iter().any(|w| w.columns().iter().any(|c| (c[0] - x).abs() <= w.thickness / 2 + margin && (c[2] - z).abs() <= w.thickness / 2 + margin))
            || self.villages.iter().any(|v| (v.locked || v.built) && inside(&v.outline, x as f64 + 0.5, z as f64 + 0.5))
    }
}

impl Settlements {
    /// The columns Apply keeps (see [`Settlements::protects`]) as a
    /// selection, `margin` columns round each building and wall; none when
    /// there is nothing to keep.
    pub fn coverage(&self, margin: i32) -> Option<crate::selection::Selection> {
        let boxes = self.protected(margin);
        let all = bounds(&boxes.iter().flat_map(|f| [f.min, f.max]).collect::<Vec<_>>())?;
        let rect = crate::coords::BlockRect::new(all.min[0], all.min[1], all.max[0] + 1, all.max[1] + 1);
        let mut walls: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
        for w in &self.walls {
            let r = w.thickness / 2 + margin;
            for c in w.columns() {
                for dz in -r..=r {
                    for dx in -r..=r {
                        walls.insert((c[0] + dx, c[2] + dz));
                    }
                }
            }
        }
        let feet: Vec<Footprint> = self.buildings.iter().map(|b| b.footprint().grown(margin)).collect();
        let locked: Vec<&Village> = self.villages.iter().filter(|v| v.locked || v.built).collect();
        let sel = crate::selection::Selection::rasterize(rect, |z, x0, row| {
            for (i, w) in row.iter_mut().enumerate() {
                let x = x0 + i as i32;
                if feet.iter().any(|f| f.contains(x, z)) || walls.contains(&(x, z)) || locked.iter().any(|v| inside(&v.outline, x as f64 + 0.5, z as f64 + 0.5)) {
                    *w = 255;
                }
            }
        });
        (!sel.is_empty()).then_some(sel)
    }
}

/// Make the structures of `dim` follow its settlements: those they own
/// built again, the others kept. A village's own structure (its roads and
/// buildings built from its Village Pack) is kept too: it is built on
/// another thread, and goes only with its village.
///
/// While the map is worked on with others, a building's structure keeps its
/// number and its place, so that a change to one building is a change to its
/// structure alone.
pub fn rebuild(structures: &mut Vec<Arc<Structure>>, settlements: &Settlements) {
    rebuild_since(structures, &Settlements::default(), settlements);
}

/// [`rebuild`], `structures` those of the settlements `before`: only what
/// changed since is built.
pub fn rebuild_since(structures: &mut Vec<Arc<Structure>>, before: &Settlements, settlements: &Settlements) {
    let was: HashMap<Id, &Building> = before.buildings.iter().map(|b| (b.id, b)).collect();
    let walls: HashMap<Id, &Wall> = before.walls.iter().map(|w| (w.id, w)).collect();
    let mut kept: HashSet<Item> = settlements.buildings.iter().filter(|b| was.get(&b.id).is_some_and(|o| *o == *b)).map(|b| Item::Building(b.id)).collect();
    kept.extend(settlements.walls.iter().filter(|w| walls.get(&w.id).is_some_and(|o| *o == *w)).map(|w| Item::Wall(w.id)));
    let same: HashMap<Item, Arc<Structure>> = structures.iter().filter_map(|s| s.owner.filter(|o| kept.contains(o)).map(|o| (o, s.clone()))).collect();
    if settlements.span.0.is_some() {
        return rebuild_in_place(structures, settlements, &same);
    }
    structures.retain(|s| match s.owner {
        None => true,
        Some(Item::Village(v)) => settlements.village(v).is_some(),
        Some(Item::District(d)) => settlements.district(d).is_some(),
        Some(_) => false,
    });
    let first = structures.iter().map(|s| s.id + 1).max().unwrap_or(1).max(1);
    structures.extend(settlements.structures_since(first, &same));
}

fn rebuild_in_place(structures: &mut Vec<Arc<Structure>>, settlements: &Settlements, same: &HashMap<Item, Arc<Structure>>) {
    let mut built: Vec<Option<Structure>> = settlements.structures_since(1, same).into_iter().map(|s| Some(Arc::unwrap_or_clone(s))).collect();
    structures.retain_mut(|s| match s.owner {
        None => true,
        Some(Item::Village(v)) => settlements.village(v).is_some(),
        Some(Item::District(d)) => settlements.district(d).is_some(),
        owner => {
            let Some(mut new) = built.iter_mut().find(|b| b.as_ref().is_some_and(|b| b.owner == owner)).and_then(Option::take) else { return false };
            new.id = s.id;
            if new != **s {
                *s = Arc::new(new);
            }
            true
        }
    });
    for mut new in built.into_iter().flatten() {
        new.id = settlements.span.next(structures.iter().map(|s| s.id), || crate::structures::next_id(structures));
        structures.push(Arc::new(new));
    }
}

#[cfg(test)]
mod tests {
    /// A village's area painted in an L: its outline round the L, its
    /// corner left out; a patch apart from it left out too.
    #[test]
    fn painted_cells_have_an_outline() {
        let cells = [[0, 0], [1, 0], [2, 0], [0, 1], [0, 2], [9, 9]];
        let o = cells_outline(&cells, 4);
        assert_eq!(o, vec![[0, 0], [12, 0], [12, 4], [4, 4], [4, 12], [0, 12]]);
        assert!(inside(&o, 2.0, 10.0) && inside(&o, 10.0, 2.0) && !inside(&o, 10.0, 10.0) && !inside(&o, 38.0, 38.0));
        // A ring round a hole, and cells touching it corner to corner only:
        // apart from it.
        let ring = [[0, 0], [1, 0], [2, 0], [2, 1], [1, 2], [0, 2], [0, 1], [3, 2], [3, 3], [2, 3]];
        assert_eq!(cells_outline(&ring, 1), vec![[0, 0], [3, 0], [3, 2], [2, 2], [2, 3], [0, 3]]);
    }

    /// A house of cells is empty inside from its floor up, under its roof:
    /// its structure holds air there, which clears the land and its plants
    /// out of its rooms (and off its door's step) when it is laid.
    #[test]
    fn a_building_is_empty_inside() {
        let mut b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: "p".into(), style: "House".into() });
        b.cells = vec![Cell { at: [0, 0, 0], kind: CellKind::Room }, Cell { at: [1, 0, 0], kind: CellKind::Room }];
        let blocks = b.world_blocks();
        let air = b.inside(&blocks);
        let f = b.footprint();
        let mid = [(f.min[0] + f.max[0]) / 2, (f.min[1] + f.max[1]) / 2];
        assert!(air.contains(&[mid[0], 65, mid[1]]) && air.contains(&[mid[0], 66, mid[1]]), "its room");
        // (Its door's step too: nothing grows over it, under the eaves.)
        assert!(air.iter().all(|p| p[1] > 64 && f.grown(1).contains(p[0], p[2])), "inside its walls, over its floor");
        let s = Settlements { buildings: vec![b.clone()], ..Default::default() };
        let st = &s.structures(1)[0];
        let k = st.palette.iter().position(|p| p == "minecraft:air").expect("air in its structure") as u16;
        let held: usize = st.sections.iter().map(|sec| sec.blocks.iter().filter(|(_, j)| *j == k).count()).sum();
        assert_eq!(held, air.len());
    }

    /// A house of cells lays its eaves a block out from its walls: two
    /// houses run into each other where those meet, not only where their
    /// walls would.
    #[test]
    fn a_building_runs_into_another_by_its_eaves() {
        let mut a = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: "p".into(), style: "House".into() });
        a.cells = vec![Cell { at: [0, 0, 0], kind: CellKind::Room }, Cell { at: [1, 0, 0], kind: CellKind::Room }];
        let f = a.footprint();
        assert!(a.columns().iter().any(|&(x, z)| x < f.min[0] || x > f.max[0] || z < f.min[1] || z > f.max[1]), "eaves out of its walls");
        let mut s = Settlements::default();
        let mut b = a.clone();
        b.id = 2;
        b.origin[2] = f.max[1] + 2;
        s.buildings = vec![a.clone(), b.clone()];
        let eaves_meet = a.columns().iter().any(|c| b.columns().contains(c));
        assert_eq!(s.clash(1), eaves_meet.then_some(2));
        s.buildings[1].origin[2] = f.max[1] - 1;
        assert_eq!(s.clash(1), Some(2), "walls in one another");
        s.buildings[1].origin[2] = f.max[1] + 12;
        assert_eq!(s.clash(1), None);
    }

    use super::*;

    fn town() -> Settlements {
        let mut s = Settlements::default();
        let vid = s.take_id();
        let did = s.take_id();
        s.villages.push(Village { id: vid, name: "Northbrook".into(), outline: vec![[0, 0], [100, 0], [100, 100], [0, 100]], districts: vec![District::new(did, "Market".into(), vec![[0, 0], [50, 0], [50, 50], [0, 50]])], pack: None, seed: 1, locked: false, built: false, streets: Vec::new(), walls: None, marks: Vec::new(), settings: Default::default(), built_with: None, built_marks: None, built_as: None, cut_off: 0, palette: None, frame: None });
        let bid = s.take_id();
        s.buildings.push(Building::new(bid, [10, 64, 10], BuildingSource::Architecture { pack: "preview".into(), style: "House".into() }));
        s.settle(bid);
        s
    }

    #[test]
    fn streets_thin_to_their_middle_lines() {
        // A street 5 wide and 40 long, with a hole, and a crossing one.
        let mut cells: std::collections::HashSet<(i32, i32)> = (0..40).flat_map(|x| (0..5).map(move |z| (x, z))).collect();
        cells.extend((18..23).flat_map(|x| (5..25).map(move |z| (x, z))));
        cells.remove(&(10, 2));
        let lines = street_lines(&cells, 3);
        assert!(lines.len() > 50 && lines.len() < 75, "about the lengths of the two ({})", lines.len());
        assert!(lines.iter().all(|c| cells.contains(&(c[0], c[1])) || *c == [10, 2]));
        // One column wide: along the first street, one column per x.
        for x in 3..15 {
            assert_eq!(lines.iter().filter(|c| c[0] == x).count(), 1, "x {x}");
        }
        assert!(lines.contains(&[20, 20]), "the crossing street kept");
    }

    #[test]
    fn states_turn_with_their_building() {
        assert_eq!(turn_state("minecraft:oak_stairs[facing=north,half=bottom,shape=straight]", 1), "minecraft:oak_stairs[facing=east,half=bottom,shape=straight]");
        assert_eq!(turn_state("minecraft:oak_log[axis=x]", 1), "minecraft:oak_log[axis=z]");
        assert_eq!(turn_state("minecraft:oak_log[axis=y]", 3), "minecraft:oak_log[axis=y]");
        assert_eq!(turn_state("minecraft:oak_sign[rotation=14,waterlogged=false]", 2), "minecraft:oak_sign[rotation=6,waterlogged=false]");
        assert_eq!(turn_state("minecraft:oak_fence[east=false,north=true,south=false,west=true]", 1), "minecraft:oak_fence[east=true,north=true,south=false,west=false]");
        assert_eq!(turn_state("minecraft:stone", 1), "minecraft:stone");
        assert_eq!(turn_state("minecraft:chest[facing=west]", 4), "minecraft:chest[facing=west]");
    }

    #[test]
    fn models_are_taken_out_of_a_structure() {
        let blocks: Vec<([i32; 3], &str)> = (0..20).flat_map(|x| (0..3).map(move |y| ([x, 64 + y, 5], if x < 10 { "minecraft:stone" } else { "minecraft:dirt_path" }))).collect();
        let mut st = structure_of(1, "Village", Item::Village(1), &blocks);
        let models = take_models(&mut st, &[([0, 64, 0], [9, 70, 9])], &Default::default());
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].blocks.len(), 30);
        assert_eq!(models[0].size, [10, 7, 10]);
        assert_eq!(models[0].palette, vec!["minecraft:stone".to_string()]);
        assert_eq!(st.block_count(), 30);
        assert_eq!(st.min[0], 10, "the rest kept");
        let mut b = Building::new(2, [100, 64, 100], BuildingSource::Structure { asset: "house".into() });
        b.cells.clear();
        b.model = Some(Box::new(models[0].clone()));
        assert_eq!(b.footprint(), Footprint { min: [100, 100], max: [109, 109] });
        let s = b.model_structure(3, "House").unwrap();
        assert_eq!(s.block_count(), 30);
        assert_eq!([s.min[0], s.min[1], s.min[2]], [100, 64, 105]);
        // What is the village's in the box stays with it.
        let mut st = structure_of(1, "Village", Item::Village(1), &blocks);
        let models = take_models(&mut st, &[([0, 64, 0], [9, 70, 9])], &std::collections::HashSet::from([[9, 64, 5], [30, 64, 5]]));
        assert_eq!((models[0].blocks.len(), st.block_count(), st.min[0]), (29, 31, 9));
    }

    #[test]
    fn a_building_joins_the_village_and_district_it_stands_in() {
        let s = town();
        let b = &s.buildings[0];
        assert_eq!(b.village, Some(1));
        assert_eq!(b.district, Some(2));
        assert_eq!(s.hit(12.0, 12.0), Some(Item::Building(3)));
        assert_eq!(s.hit(30.0, 30.0), Some(Item::District(2)));
        assert_eq!(s.hit(80.0, 80.0), Some(Item::Village(1)));
        assert_eq!(s.hit(180.0, 80.0), None);
    }

    #[test]
    fn turning_swaps_the_footprint_and_keeps_the_blocks_inside_it() {
        let mut b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: "p".into(), style: "House".into() });
        b.cells.push(Cell { at: [1, 0, 0], kind: CellKind::Room });
        assert_eq!(b.footprint(), Footprint { min: [0, 0], max: [8, 4] });
        for t in 0..4 {
            b.turns = t;
            let f = b.footprint();
            // Inside it, but for the roof's eaves, a block out all round.
            for (p, _) in b.world_blocks() {
                assert!(p[0] >= f.min[0] - 1 && p[0] <= f.max[0] + 1 && p[2] >= f.min[1] - 1 && p[2] <= f.max[1] + 1, "turn {t}: {p:?} outside {f:?}");
            }
            // The stairs turned with it.
            let facing: Vec<String> = b.world_blocks().into_iter().filter(|(p, s)| s.contains("stairs") && p[1] == 68 && p[0] == f.min[0] + 2).map(|(_, s)| s).collect();
            assert!(!facing.is_empty() || t % 2 == 1, "turn {t}");
        }
        b.turns = 1;
        assert_eq!(b.footprint(), Footprint { min: [0, 0], max: [4, 8] });
    }

    #[test]
    fn the_preview_has_a_door_and_a_roof() {
        let b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: "p".into(), style: "House".into() });
        let blocks = b.blocks();
        assert!(blocks.iter().any(|(_, s)| s.contains("_door[")));
        assert!(blocks.iter().any(|(p, _)| p[1] == 5));
        let st = structure_of(7, "House", Item::Building(1), &refs(&b.world_blocks()));
        assert_eq!(st.owner, Some(Item::Building(1)));
        assert_eq!(st.min[1], 64);
    }

    #[test]
    fn deleting_a_village_leaves_its_buildings_on_their_own() {
        let mut s = town();
        s.remove(&[Item::Village(1)]);
        assert!(s.villages.is_empty());
        assert_eq!(s.buildings[0].village, None);
        assert_eq!(s.buildings[0].district, None);
    }

    /// The houses of cells its pack drew go with a village, as its models
    /// do; those locked and those placed by hand stay, on their own.
    #[test]
    fn deleting_a_village_takes_the_houses_of_its_pack() {
        let mut s = town();
        let house = |s: &mut Settlements, locked: bool| {
            let id = s.take_id();
            let mut b = Building::new(id, [30, 64, 30], BuildingSource::Architecture { pack: "medieval".into(), style: "House".into() });
            b.params.insert("pack house".into(), 1.0);
            (b.village, b.locked) = (Some(1), locked);
            s.buildings.push(b);
            id
        };
        house(&mut s, false);
        let locked = house(&mut s, true);
        s.remove(&[Item::Village(1)]);
        assert_eq!(s.buildings.iter().map(|b| b.id).collect::<Vec<_>>(), [3, locked], "the one placed by hand and the one locked");
        assert!(s.buildings.iter().all(|b| b.village.is_none()));
    }

    /// Painted cells grown with their village stay whole: no gap in them,
    /// none of them in another zone's; gathered or turned, none is lost.
    #[test]
    fn a_painted_zone_spreads_without_holes() {
        let block = |x0: i32, z0: i32, w: i32, d: i32| (x0..x0 + w).flat_map(|x| (z0..z0 + d).map(move |z| [x, z])).collect::<Vec<_>>();
        let zone = |step: &str, cells| Mark { step: step.into(), shape: Shape::Cells { size: 4, cells } };
        let cells = |s: &Settlements, k: usize| match &s.villages[0].marks[k].shape {
            Shape::Cells { cells, .. } => cells.clone(),
            _ => panic!(),
        };
        let mut s = town();
        s.villages[0].marks = vec![zone("area", block(2, 3, 10, 6)), zone("homes", block(12, 3, 5, 6)), zone("lane", block(2, 20, 12, 1))];
        let drawn = s.clone();
        for (factor, w, d) in [(2.0, 20, 12), (1.5, 15, 9), (4.0, 40, 24)] {
            let mut s = drawn.clone();
            s.scale_village(1, factor);
            let area = cells(&s, 0);
            let (lo, hi) = (area.iter().fold([i32::MAX; 2], |a, c| [a[0].min(c[0]), a[1].min(c[1])]), area.iter().fold([i32::MIN; 2], |a, c| [a[0].max(c[0]), a[1].max(c[1])]));
            assert_eq!(area.len() as i32, (hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1), "x{factor}: a whole rectangle");
            assert!((area.len() as i32 - w * d).abs() <= w + d, "x{factor}: {} cells for about {}", area.len(), w * d);
            assert!(cells(&s, 1).iter().all(|c| !area.contains(c)), "x{factor}: zones side by side stay apart");
        }
        let mut s = drawn.clone();
        s.scale_village(1, 0.25);
        assert!((0..3).all(|k| !cells(&s, k).is_empty()), "a lane one cell wide is not lost");
        s = drawn.clone();
        for turn in 1..=4 {
            s.turn_village(1, 1);
            assert_eq!((0..3).map(|k| cells(&s, k).len()).collect::<Vec<_>>(), [60, 30, 12], "turn {turn}");
        }
    }

    #[test]
    fn locked_items_are_kept() {
        let mut s = town();
        s.buildings[0].locked = true;
        assert_eq!(s.remove(&[Item::Building(3)]), 0);
        assert_eq!(s.buildings.len(), 1);
    }

    #[test]
    fn moving_spreading_turning_and_copying() {
        let mut s = town();
        let b2 = s.take_id();
        s.buildings.push(Building::new(b2, [30, 64, 10], BuildingSource::Structure { asset: "x".into() }));
        s.translate(&[Item::Building(3)], 5, 0);
        assert_eq!(s.building(3).unwrap().origin, [15, 64, 10]);
        s.spread(&[3, b2], 2.0);
        let (a, b) = (s.building(3).unwrap().footprint().centre(), s.building(b2).unwrap().footprint().centre());
        assert!((b[0] - a[0] - 30.0).abs() <= 1.0, "{a:?} {b:?}");
        s.rotate(&[3, b2], 1);
        let (a, b) = (s.building(3).unwrap().footprint().centre(), s.building(b2).unwrap().footprint().centre());
        assert!((a[0] - b[0]).abs() <= 1.0 && (b[1] - a[1] - 30.0).abs() <= 2.0, "{a:?} {b:?}");
        let copies = s.duplicate(&[s.building(3).unwrap().clone()], &[], 200, 0);
        assert_eq!(copies.len(), 1);
        assert_eq!(s.buildings.len(), 3);
        let Item::Building(c) = copies[0] else { panic!() };
        assert_eq!(s.building(c).unwrap().village, None);
        assert!(s.building(c).unwrap().moved, "a copy is kept when a village is built again");
    }

    #[test]
    fn walls_follow_their_line_and_round_trip() {
        let mut s = town();
        let id = s.take_id();
        s.walls.push(Wall { id, village: Some(1), points: vec![[0, 64, 0], [10, 64, 0], [10, 66, 10]], height: 4, thickness: 1, locked: false });
        let cols = s.walls[0].columns();
        assert_eq!(cols.len(), 21);
        assert!(s.protects(10, 5, 0));
        let json = serde_json::to_string(&s).unwrap();
        let back: Settlements = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        let mut list = Vec::new();
        rebuild(&mut list, &s);
        assert_eq!(list.len(), 2);
        let c = s.coverage(2).unwrap();
        assert_eq!(c.get(12, 12), 255, "a building's footprint is kept");
        assert_eq!(c.get(10, 5), 255, "a wall's line is kept");
        assert_eq!(c.get(60, 60), 0, "the land between, in an unlocked village, is not");
        s.villages[0].locked = true;
        assert_eq!(s.coverage(2).unwrap().get(60, 60), 255, "a locked village keeps its whole area");
    }
}
