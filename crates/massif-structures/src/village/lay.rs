//! The village's stages turned into blocks: roads in the land's top,
//! fields, buildings and props from their schematics, Massif's own props,
//! walls, towers and gates — one structure, and the heights of the land
//! levelled under it.

use super::Stages;
use super::buildings::{Jigsaw, Placement};
use super::pack::{Plan, Variant, plan_of};
use super::props::Builtin;
use super::roads::RoadKind;
use super::walls::{Enclosure, Walls};
use super::{Params, RoadType, Side, Theme, height};
use crate::build::{self, Builder};
use crate::geom::place;
use crate::ground::{Ground, Paths};
use crate::library::Library;
use crate::nbt::Compound;
use crate::rng::Rng;
use crate::vanilla::{Adapted, Built};
use fastnbt::Value;
use massif_core::structures::Piece;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The blocks of a road of `kind`, its middle and its edges, by weight.
/// Blocks with their weights.
type Weighted = Vec<(String, u32)>;

fn road_blocks(theme: &Theme, road: RoadType, kind: RoadKind) -> (Weighted, Weighted) {
    let w = |v: &[(&str, u32)]| -> Weighted { v.iter().map(|(b, w)| (format!("minecraft:{b}"), *w)).collect() };
    match road {
        RoadType::Theme => {
            let s = if kind == RoadKind::Side { &theme.side } else { &theme.main };
            (s.blocks.clone(), if s.edges.is_empty() { s.blocks.clone() } else { s.edges.clone() })
        }
        RoadType::Dirt => (w(&[("dirt_path", 4), ("coarse_dirt", 1)]), w(&[("dirt_path", 3), ("coarse_dirt", 1)])),
        RoadType::Premium => (w(&[("dirt_path", 5), ("gravel", 2)]), w(&[("coarse_dirt", 3), ("gravel", 1), ("dirt_path", 1)])),
        RoadType::Stone => (w(&[("cobblestone", 4), ("andesite", 2), ("stone_bricks", 2), ("mossy_cobblestone", 1)]), w(&[("stone_bricks", 3), ("cobblestone", 1)])),
        RoadType::Planks => (w(&[("spruce_planks", 3), ("oak_planks", 1)]), w(&[("spruce_planks", 1)])),
    }
}

/// The slab that makes a step on a road of `road`, if it has one.
fn road_slab(road: RoadType) -> Option<&'static str> {
    match road {
        RoadType::Stone => Some("minecraft:cobblestone_slab[type=bottom,waterlogged=false]"),
        RoadType::Planks => Some("minecraft:spruce_slab[type=bottom,waterlogged=false]"),
        _ => None,
    }
}

fn pick<'a>(blocks: &'a [(String, u32)], h: &mut Rng) -> &'a str {
    let total: u32 = blocks.iter().map(|w| w.1).sum::<u32>().max(1);
    let mut pick = h.below(total);
    blocks
        .iter()
        .find(|w| {
            if pick < w.1 {
                true
            } else {
                pick -= w.1;
                false
            }
        })
        .map_or("minecraft:dirt_path", |w| w.0.as_str())
}

/// Where the blocks of the schematics come from: read from the disk
/// ([`DiskPlans`]), or handed over by whoever owns them (the terrain
/// graph's engine), so that laying a village reads nothing itself.
pub trait PlanSource: Sync {
    fn plan(&self, file: &Path) -> Result<Arc<Plan>, String>;
}

/// The schematics read from the disk, each once.
#[derive(Default)]
pub struct DiskPlans(Mutex<HashMap<PathBuf, Result<Arc<Plan>, String>>>);

impl PlanSource for DiskPlans {
    fn plan(&self, file: &Path) -> Result<Arc<Plan>, String> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.entry(file.to_owned()).or_insert_with(|| plan_of(file).map(Arc::new)).clone()
    }
}

/// The plans a village is laid from, what could not be read noted once.
pub(super) struct Plans<'a> {
    source: &'a dyn PlanSource,
    failed: std::collections::HashSet<PathBuf>,
    /// What the place has, the buildings made of it, drawn by `seed`.
    local: Option<&'a massif_core::local_materials::Palette>,
    seed: u64,
}

impl<'a> Plans<'a> {
    /// Those of `source`, as they are.
    pub(super) fn none(source: &'a dyn PlanSource, seed: u64) -> Plans<'a> {
        Plans { source, failed: Default::default(), local: None, seed }
    }

    fn get(&mut self, file: &Path, unknown: &mut Vec<String>) -> Option<Arc<Plan>> {
        match self.source.plan(file) {
            Ok(p) => Some(p),
            Err(e) => {
                if self.failed.insert(file.to_owned()) {
                    unknown.push(format!("schematic {} (could not be read: {e})", file.display()));
                }
                None
            }
        }
    }
}

/// A schematic laid as placed.
fn lay_placement(b: &mut Builder, plans: &mut Plans, p: &Placement, villagers: u32, unknown: &mut Vec<String>) {
    let Some(plan) = plans.get(&p.file, unknown) else { return };
    b.materials = plans.local.map(|l| l.building(plans.seed, [p.min[0], p.min[2]]));
    // Slates set among the bricks of a wall are of the wall, not of a roof:
    // where the place has its own stone, they go with its bricks.
    let walled = |state: &str| matches!(state, "minecraft:deepslate_bricks" | "minecraft:cracked_deepslate_bricks" | "minecraft:polished_blackstone_bricks");
    let wall: HashSet<[i32; 3]> = if b.materials.as_ref().is_some_and(|m| m.stone.is_some_and(|s| s != massif_core::local_materials::Stone::Stone)) { plan.blocks.iter().filter(|(_, s, _)| walled(s)).map(|(q, _, _)| *q).collect() } else { HashSet::new() };
    let near = |q: &[i32; 3]| (0..3).any(|a| [-1, 1].into_iter().any(|d| wall.contains(&std::array::from_fn(|k| q[k] + if k == a { d } else { 0 }))));
    for (q, state, data) in &plan.blocks {
        let w = place(*q, p.origin, p.turn);
        let state = if state == "minecraft:deepslate_tiles" && near(q) { "minecraft:deepslate_bricks" } else { state.as_str() };
        let state = massif_core::objects::transform_state(state, p.turn, false);
        b.set(w, &state, data.clone());
    }
    b.materials = None;
    // Villagers inside the door.
    let inward = p.facing.opposite().step();
    for k in 0..villagers {
        let at = [p.door[0] + inward[0] * (1 + k as i32 % 2), p.door[1], p.door[2] + inward[1] * (1 + k as i32 % 2)];
        let mut v = Compound::new();
        v.insert("id".into(), Value::String("minecraft:villager".into()));
        v.insert("PersistenceRequired".into(), Value::Byte(1));
        b.add_entity([at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5], v);
    }
    b.pieces.push(Piece { min: p.min, max: p.max, template: p.kind.clone(), origin: p.origin, turn: p.turn, depth: 0, ground_delta: p.door[1] - p.origin[1], rigid: true, processors: String::new(), key: p.key });
}

/// The grass a building or a prop brings with it, in the beds by its door
/// say, is the land's own where that is a mod's earth: the game's showed as a
/// patch of another green.
fn keep_earth(b: &mut Builder, ground: &dyn Ground, p: &Placement) {
    for z in p.min[2]..=p.max[2] {
        for x in p.min[0]..=p.max[0] {
            let y = ground.floor(x, z) - 1;
            if b.get([x, y, z]).is_some_and(|s| s.starts_with("minecraft:grass_block")) {
                let own = ground.block(x, y, z).state().to_owned();
                if !own.starts_with("minecraft:") && super::land::grows(&own) {
                    b.set([x, y, z], &own, None);
                }
            }
        }
    }
}

/// A fence's state, joined to its neighbours that way.
fn fence(n: bool, e: bool, s: bool, w: bool) -> String {
    format!("minecraft:oak_fence[east={e},north={n},south={s},waterlogged=false,west={w}]")
}

/// One of Massif's own props.
fn lay_builtin(b: &mut Builder, ground: &dyn Ground, p: &Builtin, seed: u64) {
    let [x, y, z] = p.at;
    let along = if matches!(p.facing, Side::North | Side::South) { [1, 0] } else { [0, 1] };
    match p.kind.as_str() {
        "lamppost" => {
            b.set([x, y - 1, z], "minecraft:cobblestone", None);
            b.set([x, y, z], "minecraft:cobblestone_wall[east=none,north=none,south=none,up=true,waterlogged=false,west=none]", None);
            b.set([x, y + 1, z], &fence(false, false, false, false), None);
            b.set([x, y + 2, z], &fence(false, false, false, false), None);
            b.set([x, y + 3, z], "minecraft:lantern[hanging=false,waterlogged=false]", None);
        }
        "bench" => {
            // A seat of three stairs, its back away from the road.
            for k in -1..=1 {
                let c = [x + along[0] * k, y, z + along[1] * k];
                b.set(c, &format!("minecraft:spruce_stairs[facing={},half=bottom,shape=straight,waterlogged=false]", p.facing.opposite().name()), None);
            }
        }
        "hay_bales" => {
            let mut h = Rng::at(seed, p.at);
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let fy = ground.floor(x + dx, z + dz);
                b.set([x + dx, fy, z + dz], "minecraft:hay_block[axis=y]", None);
                if h.chance(0.35) {
                    b.set([x + dx, fy + 1, z + dz], if h.chance(0.5) { "minecraft:hay_block[axis=x]" } else { "minecraft:hay_block[axis=z]" }, None);
                }
            }
        }
        "cart" => {
            // A bed of slabs, a load of hay, a shaft.
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                b.set([x + dx, y, z + dz], "minecraft:spruce_slab[type=top,waterlogged=false]", None);
            }
            b.set([x, y + 1, z], "minecraft:hay_block[axis=y]", None);
            b.set([x + 1, y + 1, z + 1], "minecraft:barrel[facing=up,open=false]", None);
            let s = p.facing.step();
            b.set([x + s[0].max(0) + s[0], y, z + s[1].max(0) + s[1]], &fence(false, false, false, false), None);
        }
        "fence" => {
            let Some([x0, z0, x1, z1]) = p.rect else { return };
            let on = |x: i32, z: i32| (x == x0 || x == x1) && (z0..=z1).contains(&z) || (z == z0 || z == z1) && (x0..=x1).contains(&x);
            // The gate in the middle of the side toward the farm.
            let gate = match p.facing {
                Side::North => [(x0 + x1) / 2, z0],
                Side::South => [(x0 + x1) / 2, z1],
                Side::West => [x0, (z0 + z1) / 2],
                Side::East => [x1, (z0 + z1) / 2],
            };
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if !on(x, z) {
                        continue;
                    }
                    let fy = ground.floor(x, z);
                    let state = if [x, z] == gate {
                        let f = if matches!(p.facing, Side::North | Side::South) { "north" } else { "east" };
                        format!("minecraft:oak_fence_gate[facing={f},in_wall=false,open=false,powered=false]")
                    } else {
                        fence(on(x, z - 1), on(x + 1, z), on(x, z + 1), on(x - 1, z))
                    };
                    b.set([x, fy, z], &state, None);
                }
            }
        }
        _ => {}
    }
}

/// The crop `name` at age `age` (of its seven, or three for beetroots).
fn crop(name: &str, age: u32) -> String {
    let id = match name {
        "carrots" | "carrot" => "carrots",
        "potatoes" | "potato" => "potatoes",
        "beetroots" | "beetroot" => "beetroots",
        _ => "wheat",
    };
    let age = if id == "beetroots" { age.min(3) } else { age.min(7) };
    format!("minecraft:{id}[age={age}]")
}

/// The line `line` (closed) with a column added at each diagonal step, so
/// that fences and walls along it join.
fn four_connected(line: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let mut out = Vec::with_capacity(line.len() * 3 / 2);
    for (k, &a) in line.iter().enumerate() {
        out.push(a);
        let b = line[(k + 1) % line.len()];
        if a[0] != b[0] && a[1] != b[1] {
            out.push([b[0], a[1]]);
        }
    }
    out
}

/// The full state of block `id` laid in an enclosure: fences and walls
/// joined to what stands beside them (`beside`, north, east, south, west),
/// gates and beams across the line (`along_x`: the line runs east–west
/// there).
fn enclosure_state(id: &str, beside: [Option<&str>; 4], along_x: bool, beam: bool) -> String {
    let joins = |b: Option<&str>| b.is_some_and(|b| !b.ends_with("lantern") && !b.ends_with("leaves"));
    let [n, e, s, w] = beside.map(joins);
    if id.ends_with("_fence_gate") {
        let facing = if along_x { "north" } else { "east" };
        format!("{id}[facing={facing},in_wall=false,open=true,powered=false]")
    } else if id.ends_with("_fence") {
        format!("{id}[east={e},north={n},south={s},waterlogged=false,west={w}]")
    } else if id.ends_with("_wall") {
        let side = |on: bool| if on { "low" } else { "none" };
        let up = !(n && s && !e && !w || e && w && !n && !s);
        format!("{id}[east={},north={},south={},up={up},waterlogged=false,west={}]", side(e), side(n), side(s), side(w))
    } else if id.ends_with("_log") {
        let axis = if !beam { "y" } else if along_x { "x" } else { "z" };
        format!("{id}[axis={axis}]")
    } else if id.ends_with("leaves") {
        format!("{id}[distance=1,persistent=true,waterlogged=false]")
    } else if id.ends_with("lantern") {
        format!("{id}[hanging=false,waterlogged=false]")
    } else {
        id.to_owned()
    }
}

/// A fence, hedge or low wall along the walls' line, as `style` makes it:
/// each column on the land, gates where the roads cross, nothing over
/// water nor on `paths`.
pub(super) fn lay_enclosure(b: &mut Builder, ground: &dyn Ground, style: Enclosure, walls: &Walls, paths: &Paths, seed: u64) {
    let line = four_connected(&walls.line);
    let on: std::collections::HashSet<(i32, i32)> = line.iter().map(|p| (p[0], p[1])).collect();
    let mut cols: HashMap<(i32, i32), (i32, Vec<&'static str>, bool)> = HashMap::new();
    for (k, &[x, z]) in line.iter().enumerate() {
        let (base, wet) = height(ground, x, z);
        if wet || cols.contains_key(&(x, z)) {
            continue;
        }
        let gate = walls.in_gate(x, z);
        let edge = !gate && [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| on.contains(&(x + d[0], z + d[1])) && walls.in_gate(x + d[0], z + d[1]));
        let r = Rng::at(seed ^ 0x656e_636c, [x, 0, z]).next_u64() as u32;
        let mut col = style.column(k, r, gate, edge);
        if paths.has((x, z)) {
            // (An arch over the way stays.)
            col.iter_mut().take(3).for_each(|id| *id = "");
        }
        cols.insert((x, z), (base, col, gate));
    }
    let at = |x: i32, y: i32, z: i32| -> Option<&'static str> {
        let (base, col, _) = cols.get(&(x, z))?;
        let i = usize::try_from(y - base).ok()?;
        col.get(i).copied().filter(|s| !s.is_empty())
    };
    let mut order: Vec<(i32, i32)> = cols.keys().copied().collect();
    order.sort_unstable();
    for (x, z) in order {
        let (base, col, gate) = &cols[&(x, z)];
        let along_x = on.contains(&(x + 1, z)) || on.contains(&(x - 1, z));
        for (i, id) in col.iter().enumerate() {
            if id.is_empty() {
                continue;
            }
            let y = base + i as i32;
            let beside = [at(x, y, z - 1), at(x + 1, y, z), at(x, y, z + 1), at(x - 1, y, z)];
            b.set([x, y, z], &enclosure_state(id, beside, along_x, *gate), None);
        }
    }
}

/// The walls along their line, on the land: crenellated, towers at the
/// corners and every few blocks, a gate where a road crosses.
pub(super) fn lay_walls(b: &mut Builder, ground: &dyn Ground, theme: &Theme, walls: &Walls, plans: &mut Plans, unknown: &mut Vec<String>) {
    let style = &theme.walls;
    let h = style.height;
    let block = style.block.as_str();
    let towers = walls.towers(style.towers);
    let near_tower = |x: i32, z: i32| towers.iter().any(|t| (t[0] - x).abs() <= 2 && (t[1] - z).abs() <= 2);
    for (k, &[x, z]) in walls.line.iter().enumerate() {
        let base = ground.floor(x, z);
        if walls.in_gate(x, z) {
            // A gate: the road passes under an arch.
            for y in base + 4..base + h + 1 {
                b.set([x, y, z], block, None);
            }
            continue;
        }
        if near_tower(x, z) {
            continue;
        }
        for y in base - 1..base + h {
            b.set([x, y, z], block, None);
        }
        // Battlements: every other block, one more.
        if k % 2 == 0 {
            b.set([x, base + h, z], block, None);
        }
    }
    let piece = |b: &mut Builder, plans: &mut Plans, unknown: &mut Vec<String>, v: &Variant, x: i32, z: i32| {
        let base = ground.floor(x, z);
        if let Some(plan) = plans.get(&v.file, unknown) {
            let origin = [x - plan.size[0] / 2, base - v.door[1].min(1), z - plan.size[2] / 2];
            for (p, state, data) in &plan.blocks {
                b.set(place(*p, origin, 0), state, data.clone());
            }
        }
    };
    for &[x, z] in &towers {
        let base = ground.floor(x, z);
        if let Some(v) = &style.tower {
            piece(b, plans, unknown, v, x, z);
            continue;
        }
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let wall = dx.abs() == 2 || dz.abs() == 2;
                for y in base - 1..base + h + 4 {
                    b.set([x + dx, y, z + dz], if wall || y == base - 1 { block } else { "minecraft:air" }, None);
                }
                if wall && (dx + dz) % 2 == 0 {
                    b.set([x + dx, base + h + 4, z + dz], block, None);
                }
            }
        }
        // A floor on top, a ladder up.
        for dz in -1..=1 {
            for dx in -1..=1 {
                b.set([x + dx, base + h + 3, z + dz], "minecraft:spruce_planks", None);
            }
        }
        for y in base..base + h + 3 {
            b.set([x + 1, y, z + 1], "minecraft:ladder[facing=north,waterlogged=false]", None);
        }
    }
    if let Some(v) = &style.gate {
        for &[x, z] in &walls.gates {
            piece(b, plans, unknown, v, x, z);
        }
    }
}

/// The slab of a paving block, for a step where the road climbs.
fn slab_of(block: &str) -> Option<String> {
    let name = block.strip_prefix("minecraft:")?;
    let slab = match name {
        "cobblestone" | "mossy_cobblestone" | "andesite" | "polished_andesite" | "stone" | "smooth_stone" | "granite" | "diorite" | "sandstone" | "red_sandstone" | "blackstone" | "cobbled_deepslate" | "tuff" => format!("{name}_slab"),
        n if n.ends_with("_bricks") => format!("{}_slab", n.trim_end_matches('s')),
        n if n.ends_with("_planks") => n.replace("_planks", "_slab"),
        _ => return None,
    };
    Some(format!("minecraft:{slab}[type=bottom,waterlogged=false]"))
}

/// A low plinth of stone bricks under a market stall, edged with slabs, and
/// the stall raised onto it.
fn plinth(b: &mut Builder, p: &Placement) -> Placement {
    let y = p.door[1];
    for z in p.min[2] - 1..=p.max[2] + 1 {
        for x in p.min[0] - 1..=p.max[0] + 1 {
            let rim = x < p.min[0] || x > p.max[0] || z < p.min[2] || z > p.max[2];
            b.set([x, y - 1, z], "minecraft:stone_bricks", None);
            b.set([x, y, z], if rim { "minecraft:stone_brick_slab[type=bottom,waterlogged=false]" } else { "minecraft:stone_bricks" }, None);
        }
    }
    let up = |v: [i32; 3]| [v[0], v[1] + 1, v[2]];
    Placement { origin: up(p.origin), min: up(p.min), max: up(p.max), door: up(p.door), ..p.clone() }
}

/// The verges of the main streets: a block out from their edge, on free,
/// dry land clear of the buildings and the doors, a bush here
/// and there, tufts of grass and ferns, a flower.
fn lay_verges(b: &mut Builder, ground: &dyn Ground, road: &HashMap<(i32, i32), RoadKind>, footprints: &[[i32; 4]], placed: &[Placement], seed: u64) {
    const FLOWERS: [&str; 5] = ["poppy", "dandelion", "cornflower", "oxeye_daisy", "azure_bluet"];
    let built = |x: i32, z: i32| footprints.iter().any(|f| x >= f[0] - 1 && x <= f[2] + 1 && z >= f[1] - 1 && z <= f[3] + 1);
    let door = |x: i32, z: i32| placed.iter().any(|p| (x - p.door[0]).abs() <= 2 && (z - p.door[2]).abs() <= 2);
    let mut edge: Vec<(i32, i32)> = road.iter().filter(|(_, k)| **k == RoadKind::Main).map(|(c, _)| *c).filter(|&(x, z)| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| !road.contains_key(&(x + dx, z + dz)))).collect();
    edge.sort_unstable();
    for (x, z) in edge {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (vx, vz) = (x + dx, z + dz);
            if road.contains_key(&(vx, vz)) || built(vx, vz) || door(vx, vz) {
                continue;
            }
            let (floor, wet) = height(ground, vx, vz);
            if wet || b.get([vx, floor, vz]).is_some() {
                continue;
            }
            let mut h = Rng::at(seed, [vx, 53, vz]);
            let roll = h.below(100);
            let block = match roll {
                0..=5 => (if h.below(3) == 0 { "minecraft:flowering_azalea_leaves" } else { "minecraft:oak_leaves" }).to_owned() + "[distance=1,persistent=true,waterlogged=false]",
                6..=17 => "minecraft:short_grass".to_owned(),
                18..=21 => "minecraft:fern".to_owned(),
                22..=24 => format!("minecraft:{}", FLOWERS[h.below(FLOWERS.len() as u32) as usize]),
                _ => continue,
            };
            b.set([vx, floor - 1, vz], "minecraft:grass_block[snowy=false]", None);
            b.set([vx, floor, vz], &block, None);
        }
    }
}

/// Flower beds and bushes along the walls of the buildings, a block out,
/// clear of the roads and of the doors; a few patches of moss further out.
fn lay_gardens(b: &mut Builder, ground: &dyn Ground, area: &super::Area, road: &HashMap<(i32, i32), RoadKind>, footprints: &[[i32; 4]], placed: &[Placement], seed: u64) {
    const FLOWERS: [&str; 8] = ["poppy", "dandelion", "cornflower", "azure_bluet", "oxeye_daisy", "allium", "lily_of_the_valley", "red_tulip"];
    let free = |x: i32, z: i32| !road.contains_key(&(x, z)) && !footprints.iter().any(|f| x >= f[0] && x <= f[2] && z >= f[1] && z <= f[3]);
    for p in placed.iter().filter(|p| p.kind != "market") {
        let [dx, dz] = p.facing.step();
        for ring in 1..=3 {
            let (x0, z0, x1, z1) = (p.min[0] - ring, p.min[2] - ring, p.max[0] + ring, p.max[2] + ring);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let back = (dx == 1 && x < p.min[0]) || (dx == -1 && x > p.max[0]) || (dz == 1 && z < p.min[2]) || (dz == -1 && z > p.max[2]);
                    if !back || !area.contains(x, z) {
                        continue;
                    }
                    if (x != x0 && x != x1 && z != z0 && z != z1) || !free(x, z) || ((x - p.door[0]).abs() <= 1 && (z - p.door[2]).abs() <= 1) {
                        continue;
                    }
                    let (floor, wet) = height(ground, x, z);
                    if wet || b.get([x, floor, z]).is_some() {
                        continue;
                    }
                    let mut h = Rng::at(seed, [x, 7, z]);
                    let roll = h.below(100);
                    let block = match ring {
                        1 if roll < 24 => format!("minecraft:{}", FLOWERS[h.below(FLOWERS.len() as u32) as usize]),
                        1 if roll < 38 => (if h.below(3) == 0 { "minecraft:flowering_azalea_leaves" } else { "minecraft:oak_leaves" }).to_owned() + "[distance=1,persistent=true,waterlogged=false]",
                        2 if roll < 24 => format!("minecraft:{}", FLOWERS[h.below(FLOWERS.len() as u32) as usize]),
                        3 if roll < 14 => "minecraft:moss_carpet".to_owned(),
                        _ => continue,
                    };
                    b.set([x, floor - 1, z], "minecraft:grass_block[snowy=false]", None);
                    b.set([x, floor, z], &block, None);
                }
            }
        }
    }
}

/// Lay `stages` on `ground`: the village's structure, numbered `id`.
#[allow(clippy::too_many_arguments)]
pub fn lay(lib: Option<&Library>, plans: &dyn PlanSource, ground: &dyn Ground, theme: &Theme, params: &Params, stages: &Stages, jigsaw: Option<&Jigsaw>, seed: u64, id: u32) -> Result<Built, String> {
    let mut unknown: Vec<String> = stages.buildings.notes.clone();
    let mut heights = stages.buildings.height_map();
    if let Some(j) = jigsaw {
        for (k, v) in &j.heights {
            heights.entry(*k).or_insert(*v);
        }
    }
    // The paths of the Path tool across it stay as they are, blocks and
    // land: nothing of it below is laid in their place.
    let paths = &stages.area.paths;
    heights.retain(|c, _| !paths.has(*c));
    let adapted = Adapted { inner: ground, heights };
    let mut b = Builder::new(&adapted, seed);
    let mut plans = Plans { source: plans, failed: Default::default(), local: theme.local.as_ref(), seed };
    // The game's villages.
    if let Some(j) = jigsaw {
        for pieces in &j.pieces {
            let centre = build::center_of(pieces);
            for p in pieces {
                build::place_piece(lib.ok_or("the game's villages need the game")?, &mut b, p, centre);
            }
        }
    }
    // Roads on the land, a block of their style in its top (their edges'
    // where they have their own); planks over water; slabs where they
    // climb, if their blocks have them. A pack's paving covers its squares
    // and the streets near them, fading into the roads further out; the
    // edges of the roads are ragged, a main road's spilling a block out
    // here and there; no road runs under a building.
    let road = stages.roads.cells(&stages.area);
    let footprints: Vec<[i32; 4]> = stages.buildings.placed.iter().chain(&stages.props.placed).map(|p| [p.min[0], p.min[2], p.max[0], p.max[2]]).collect();
    let built_on = |x: i32, z: i32| footprints.iter().any(|f| x >= f[0] && x <= f[2] && z >= f[1] && z <= f[3]);
    let squares: Vec<[i32; 2]> = stages.roads.lines.iter().filter(|r| r.kind == RoadKind::Square).filter_map(|r| r.points.first().copied()).collect();
    let paved = |x: i32, z: i32, kind: RoadKind, h: &mut Rng| -> bool {
        let Some(p) = &theme.paving else { return false };
        if kind == RoadKind::Square {
            return true;
        }
        let d = squares.iter().map(|c| ((c[0] - x) as f32).hypot((c[1] - z) as f32)).fold(f32::MAX, f32::min) - p.reach as f32;
        d <= 0.0 || (d < p.fade as f32 && h.float() > d / p.fade.max(1) as f32)
    };
    // Roads by their traffic (a village of the Settlements tool): the main
    // road, the widest, of its pack's main style; the streets off it worn;
    // the lanes of earth.
    let tiered = params.spacing != 0 && params.road == RoadType::Theme;
    let widest = stages.roads.lines.iter().filter(|r| r.kind == RoadKind::Main).map(|r| r.width).max().unwrap_or(0);
    let trunk: HashSet<(i32, i32)> = stages.roads.lines.iter().filter(|r| r.kind == RoadKind::Main && r.width == widest).flat_map(|r| super::roads::Roads { lines: vec![r.clone()], extra: Vec::new(), drawn: 0, joined: false, rounded: 0 }.cells(&stages.area).into_keys()).collect();
    let mut inside: Vec<((i32, i32), RoadKind)> = road.iter().map(|(k, v)| (*k, *v)).collect();
    inside.sort();
    let slab = road_slab(params.road);
    let landed = params.plan.is_some() && theme.vanilla.is_none() && theme.land.is_some();
    let mut spills: Vec<(i32, i32)> = Vec::new();
    for &((x, z), kind) in &inside {
        if paths.has((x, z)) {
            continue;
        }
        // (The land levelled round a building, grass or earth, takes the
        // road over it: its door's path reaches it.)
        let ground_top = |s: &str| ["minecraft:grass_block", "minecraft:dirt", "minecraft:coarse_dirt", "minecraft:podzol"].iter().any(|g| s.starts_with(g));
        if b.get([x, adapted.floor(x, z) - 1, z]).is_some_and(|s| !(params.spacing != 0 && ground_top(s))) || built_on(x, z) {
            continue;
        }
        let (floor, wet) = height(&adapted, x, z);
        if wet {
            b.set([x, adapted.surface(x, z) - 1, z], "minecraft:oak_planks", None);
            continue;
        }
        let out: Vec<(i32, i32)> = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dz)| (x + dx, z + dz)).filter(|c| !road.contains_key(c)).collect();
        // A square's edge runs all round it, across the lanes out of it.
        let edge = if kind == RoadKind::Square { [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| road.get(&(x + dx, z + dz)) != Some(&RoadKind::Square)) } else { !out.is_empty() };
        let mut h = Rng::at(seed, [x, 0, z]);
        let paving = paved(x, z, kind, &mut h);
        if theme.paving.is_some() && edge && kind != RoadKind::Square {
            // Ragged edges: the grass takes a block in now and then, and a
            // main road's dirt spills out.
            // (The roads of the Settlements tool keep their edges whole,
            // no earth spilt round them.)
            let whole = params.spacing != 0;
            if h.below(5) == 0 && !whole {
                continue;
            }
            if kind == RoadKind::Main && !paving && !whole {
                spills.extend(out.iter().filter(|_| h.below(6) == 0));
            }
        }
        let (middle, edges) = match (&theme.paving, paving) {
            (Some(p), true) => (p.style.blocks.clone(), if p.style.edges.is_empty() { p.style.blocks.clone() } else { p.style.edges.clone() }),
            _ if tiered && kind == RoadKind::Main && !trunk.contains(&(x, z)) => {
                // A street off the main road: its gravel worn by the lanes' earth.
                let (m, e) = road_blocks(theme, params.road, RoadKind::Main);
                let (s, _) = road_blocks(theme, params.road, RoadKind::Side);
                ([m.clone(), s.clone()].concat(), [e, s].concat())
            }
            // (A lane is two blocks wide at most: its middle, where it
            // meets another road, keeps its earth.)
            _ if tiered && kind == RoadKind::Side => road_blocks(theme, params.road, RoadKind::Side),
            _ => road_blocks(theme, params.road, kind),
        };
        let of = if edge { &edges } else { &middle };
        // (The lanes of a village laid out from its pack's steps in patches
        // of one block, rather than each its own.)
        let state = if landed && kind == RoadKind::Side && !paving { super::land::patch(of, seed, x, z, &mut h) } else { pick(of, &mut h) }.to_owned();
        b.set([x, floor - 1, z], &state, None);
        // A step up to a higher neighbour.
        let climbs = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| road.contains_key(&(x + dx, z + dz)) && adapted.floor(x + dx, z + dz) == floor + 1);
        let step = if paving { slab_of(&state) } else { slab.map(str::to_owned) };
        match step {
            Some(s) if climbs => b.set([x, floor, z], &s, None),
            // Moss in the cracks of the paving.
            _ if paving && !edge && h.below(30) == 0 => b.set([x, floor, z], "minecraft:moss_carpet", None),
            // Clear what grows over it.
            _ => b.set([x, floor, z], "minecraft:air", None),
        }
    }
    spills.sort();
    spills.dedup();
    for (x, z) in spills {
        if built_on(x, z) || b.get([x, adapted.floor(x, z) - 1, z]).is_some() {
            continue;
        }
        let (floor, wet) = height(&adapted, x, z);
        if !wet {
            let (_, edges) = road_blocks(theme, params.road, RoadKind::Main);
            let state = pick(&edges, &mut Rng::at(seed, [x, 1, z])).to_owned();
            b.set([x, floor - 1, z], &state, None);
            b.set([x, floor, z], "minecraft:air", None);
        }
    }
    // (The graph's released village nodes, spacing 0, keep their verges bare.)
    if params.spacing != 0 && !landed {
        lay_verges(&mut b, &adapted, &road, &footprints, &stages.buildings.placed, seed);
    }
    if params.gardens.unwrap_or(theme.gardens) && !landed {
        lay_gardens(&mut b, &adapted, &stages.area, &road, &footprints, &stages.buildings.placed, seed);
    }
    // A building's doorstep: where its box holds open ground before its
    // door (a model's porch, the room round its walls), its path goes on
    // up to the door, over the columns its blocks leave free.
    if params.spacing != 0 {
        let (middle, _) = road_blocks(theme, params.road, RoadKind::Side);
        for p in &stages.buildings.placed {
            let st = p.facing.step();
            let mut c = [p.door[0] + st[0], p.door[2] + st[1]];
            while c[0] >= p.min[0] && c[0] <= p.max[0] && c[1] >= p.min[2] && c[1] <= p.max[2] {
                let (x, z) = (c[0], c[1]);
                let floor = adapted.floor(x, z);
                if b.get([x, floor, z]).is_none() && b.get([x, floor + 1, z]).is_none() && !height(&adapted, x, z).1 {
                    let mut h = Rng::at(seed, [x, 7, z]);
                    let state = if paved(x, z, RoadKind::Side, &mut h) { pick(&theme.paving.as_ref().unwrap().style.blocks, &mut h).to_owned() } else { pick(&middle, &mut h).to_owned() };
                    b.set([x, floor - 1, z], &state, None);
                }
                c = [x + st[0], z + st[1]];
            }
        }
    }
    // Fields: farmland and crops, a row of water every nine.
    for f in &stages.buildings.fields {
        let mut h = Rng::at(seed, [f.rect[0], 1, f.rect[1]]);
        let wide = f.rect[2] - f.rect[0] >= f.rect[3] - f.rect[1];
        for z in f.rect[1]..=f.rect[3] {
            for x in f.rect[0]..=f.rect[2] {
                let along = if wide { z - f.rect[1] } else { x - f.rect[0] };
                if along % 9 == 4 {
                    b.set([x, f.floor - 1, z], "minecraft:water[level=0]", None);
                    b.set([x, f.floor, z], "minecraft:air", None);
                } else {
                    b.set([x, f.floor - 1, z], "minecraft:farmland[moisture=7]", None);
                    b.set([x, f.floor, z], &crop(&f.crop, 3 + h.below(5)), None);
                }
            }
        }
    }
    // The buildings, then the pack's props.
    // Market stalls stand on the square at its level (a plinth only under
    // those of a village not laid from its steps, as before).
    let plinths = theme.paving.is_some() && params.plan.is_none();
    for p in &stages.buildings.placed {
        if p.kind == "market" && plinths {
            let raised = plinth(&mut b, p);
            lay_placement(&mut b, &mut plans, &raised, 0, &mut unknown);
            continue;
        }
        lay_placement(&mut b, &mut plans, p, p.villagers, &mut unknown);
        keep_earth(&mut b, &adapted, p);
    }
    for p in &stages.props.placed {
        if p.kind == "market" && plinths {
            let raised = plinth(&mut b, p);
            lay_placement(&mut b, &mut plans, &raised, 0, &mut unknown);
            continue;
        }
        lay_placement(&mut b, &mut plans, p, 0, &mut unknown);
        keep_earth(&mut b, &adapted, p);
    }
    // (What is laid for all: of the place's stone and wood too.)
    let common = theme.local.as_ref().map(|l| l.common());
    b.materials = common.clone();
    for p in &stages.props.builtin {
        lay_builtin(&mut b, &adapted, p, seed);
    }
    b.materials = None;
    // Walls, towers and gates.
    if let Some(w) = &stages.walls
        && !w.line.is_empty()
    {
        if params.enclosure == Enclosure::Ramparts {
            lay_walls(&mut b, &adapted, theme, w, &mut plans, &mut unknown);
        } else {
            b.materials = common;
            lay_enclosure(&mut b, &adapted, params.enclosure, w, paths, seed);
            b.materials = None;
        }
    }
    // Its gardens, its fields and the ground between, round all that.
    let (mut wild, mut land) = (Vec::new(), HashSet::new());
    if landed {
        // (Where the buildings' boxes hold nothing.)
        let empty: Vec<[i32; 3]> = stages.buildings.placed.iter().chain(&stages.props.placed).flat_map(|p| (p.min[1]..=p.max[1]).flat_map(move |y| (p.min[2]..=p.max[2]).flat_map(move |z| (p.min[0]..=p.max[0]).map(move |x| [x, y, z])))).filter(|q| b.get(*q).is_none()).collect();
        let mut kept = stages.walls.as_ref().map(|w| w.reserved()).unwrap_or_default();
        kept.extend(stages.props.builtin.iter().map(|b| (b.at[0], b.at[2])));
        kept.extend(paths.stands());
        let v = super::land::Village { area: &stages.area, placed: &stages.buildings.placed, props: &stages.props.placed, roads: &road, kept: &kept, theme, density: params.density, seed };
        wild = super::land::lay(&mut b, &adapted, ground, &v, &stages.land, theme.land.as_ref().expect("landed"));
        land = empty.into_iter().filter(|q| b.get(*q).is_some()).collect();
    }
    let name = if theme.pack.is_empty() { format!("{} village", theme.name) } else { theme.name.clone() };
    let pack = std::mem::take(&mut b.pack);
    let mut s = b.finish(id, &name, "", true, lib.map_or(0, |l| l.data_version()));
    // (What is not laid column by column: a wall, a branch, a building moved
    // there by hand, a piece of the game's.)
    paths.clear(&mut s);
    if s.sections.is_empty() {
        return Err("nothing could be built there: too steep, too wet, or too small".into());
    }
    s.kind = String::new();
    s.wild = wild;
    if let Some(l) = lib {
        unknown.extend(l.unknowns());
    }
    let ways = if params.plan.as_ref().is_some_and(|p| p.painted) { stages.roads.cells(&stages.area).into_keys().collect() } else { Default::default() };
    Ok(Built { structure: s, heights: adapted.heights.clone(), unknown, land, palette: theme.local.clone(), pack, homes: Vec::new(), cut_off: stages.buildings.cut_off, ways })
}
