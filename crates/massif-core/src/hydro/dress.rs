//! What grows and lies along a river laid by hand: weeds on its bed, lily
//! pads, reeds at its edge, plants and bushes on its banks, rocks. Blocks of
//! a structure of its own, which comes and goes with the river.

use super::hand::Settings;
use super::look::{Look, Mix};
use super::shape::Net;
use crate::compose::{block_top, hash2};
use crate::coords::{TILE_SIZE, TilePos, local_index};
use crate::level::TileRef;
use crate::path::style::resolve;
use crate::registry::{TerrainId, is_soil};
use crate::selection::lets;
use crate::structures::{Piece, Section, Structure, StructureSource};
use crate::tile::NO_FLUID;
use crate::world::World;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The template its piece names.
pub const BESIDE: &str = "massif:river/beside";

/// How far from the water plants and rocks go, in blocks.
const FAR: f32 = 9.0;

type Cell = (i32, i32);
const SIDES: [Cell; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise, 0 to 1, a value every `scale` blocks.
fn noise(c: Cell, scale: f32, seed: u64) -> f32 {
    let (u, v) = (c.0 as f32 / scale, c.1 as f32 / scale);
    let (i, j) = (u.floor(), v.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (ease(u - i), ease(v - j));
    let at = |di: i32, dj: i32| unit(hash2(i as i32 + di, j as i32 + dj, seed));
    let lerp = |p: f32, q: f32, t: f32| p + (q - p) * t;
    lerp(lerp(at(0, 0), at(1, 0), a), lerp(at(0, 1), at(1, 1), a), b)
}

/// The land as the river left it.
struct Land<'a> {
    world: &'a World,
    dim: usize,
    tiles: HashMap<TilePos, Option<TileRef<'a>>>,
}

impl<'a> Land<'a> {
    fn tile(&mut self, c: Cell) -> Option<&TileRef<'a>> {
        let pos = TilePos::containing(c.0, c.1);
        let level = self.world.dims[self.dim].ground();
        self.tiles.entry(pos).or_insert_with(|| level.view(pos)).as_ref()
    }

    /// The first block over the ground of a column, and the level of the
    /// water over it.
    fn at(&mut self, c: Cell) -> Option<(i32, Option<i32>)> {
        let t = self.tile(c)?;
        let i = local_index(c.0, c.1);
        let (y, f) = (block_top(t.top.get(i)), t.fluid.get(i));
        Some((y, (f != NO_FLUID && f as i32 > y).then_some(f as i32)))
    }

    /// The block on top of a column's ground.
    fn top(&mut self, c: Cell) -> Option<&'a str> {
        let world = self.world;
        let t = self.tile(c)?;
        let i = local_index(c.0, c.1);
        let (id, top) = (TerrainId(t.terrain.get(i)), t.top.get(i));
        let b = crate::shapes::surface_block(&world.registry, id, (c.0, block_top(top) - 1, c.1), top, world.meta.seed as u64)?;
        Some(&world.registry.block(b).state)
    }
}

/// The nearest place of the river to each column near it: the river's half
/// width there, how far the column is from its middle, and how much it lies
/// inside a bend (outside it: under 0); and whether that is in water that was
/// there already.
fn near(net: &Net) -> BTreeMap<TilePos, Vec<(f32, f32, f32, bool)>> {
    let mut out: BTreeMap<TilePos, Vec<(f32, f32, f32, bool)>> = BTreeMap::new();
    for (k, way) in net.rivers.iter().flat_map(|r| r.knots.iter().enumerate().map(|(i, k)| (k, (&r.knots[i.saturating_sub(1)], &r.knots[(i + 1).min(r.knots.len() - 1)])))) {
        let (ux, uz) = (way.1.x - way.0.x, way.1.z - way.0.z);
        let r = (1.2 + 0.5 * k.ragged) * k.half + FAR + 1.0;
        for z in (k.z - r).floor() as i32..=(k.z + r).ceil() as i32 {
            let dz = z as f32 + 0.5 - k.z;
            let half = (r * r - dz * dz).max(0.0).sqrt();
            let (mut x, end) = ((k.x - half - 0.5).ceil() as i32, (k.x + half - 0.5).floor() as i32 + 1);
            while x < end {
                let pos = TilePos::containing(x, z);
                let stop = end.min(pos.origin().0 + TILE_SIZE);
                let t = out.entry(pos).or_insert_with(|| vec![(0.0, f32::MAX, 0.0, false); (TILE_SIZE * TILE_SIZE) as usize]);
                for x in x..stop {
                    let d = (x as f32 + 0.5 - k.x).hypot(dz);
                    let slot = &mut t[local_index(x, z)];
                    if d - k.half < slot.1 - slot.0 {
                        let left = uz * (x as f32 + 0.5 - k.x) - ux * dz > 0.0;
                        *slot = (k.half, d, if left == (k.bend > 0.0) { k.bend.abs() } else { -k.bend.abs() }, k.under > 0.0);
                    }
                }
                x = stop;
            }
        }
    }
    out
}

/// One of a mix, by a draw of 0 to 1.
fn one(mix: &[(String, u16)], draw: f32) -> &str {
    let total: f32 = mix.iter().map(|m| m.1 as f32).sum();
    let mut left = draw * total;
    for (state, w) in mix {
        left -= *w as f32;
        if left < 0.0 {
            return state;
        }
    }
    mix.last().map_or("", |m| &m.0)
}

fn is_tall(state: &str) -> bool {
    matches!(state.trim_start_matches("minecraft:"), "tall_grass" | "large_fern" | "tall_dry_grass")
}

/// Whether sugar cane takes on `state`.
fn takes_cane(state: &str) -> bool {
    is_soil(state) && !state.ends_with("dirt_path") && !state.contains("farmland") || matches!(state.split('[').next(), Some("minecraft:sand" | "minecraft:red_sand"))
}

/// What grows and lies along the river `net`, laid already in dimension
/// `dim` of `world`. `None` when nothing does.
pub fn dress(world: &World, dim: usize, net: &Net, set: &Settings, look: &Look, exists: &dyn Fn(&str) -> bool) -> Option<Structure> {
    let known = |mix: Mix| -> Vec<(String, u16)> { mix.iter().map(|(s, w)| (resolve(s, exists), *w)).filter(|(s, _)| !s.is_empty() && exists(s.split('[').next().unwrap_or(s))).collect() };
    let green = (2.0 * set.plants.clamp(0.0, 1.0)) * look.green;
    let stony = (2.0 * set.rocks.clamp(0.0, 1.0)) * look.stony;
    let [shallow, deep, floating, edge, plants, bushes, rocks] = [look.shallow_plants, look.deep_plants, look.floating, look.edge, look.plants, look.bushes, look.rocks].map(known);
    let seed = set.seed ^ 0x7269_7665;
    let d = &world.dims[dim];
    let near = near(net);
    // What stands there already is left alone.
    let mut taken: HashSet<Cell> = HashSet::new();
    for s in d.structures.iter().filter(|s| !s.dresses()) {
        let r = s.columns();
        if near.keys().any(|t| !t.rect().intersect(&r).is_empty()) {
            for sec in &s.sections {
                taken.extend(sec.blocks.iter().map(|b| sec.block(b.0)).map(|b| (b[0], b[2])));
            }
        }
    }
    let mut old: HashSet<Cell> = HashSet::new();
    let mut land = Land { world, dim, tiles: HashMap::new() };
    let mut cells: Vec<(Cell, f32, f32, f32)> = Vec::new();
    for (pos, t) in &near {
        let o = pos.origin();
        for (i, &(half, far, inner, under)) in t.iter().enumerate() {
            let c = (o.0 + i as i32 % TILE_SIZE, o.1 + i as i32 / TILE_SIZE);
            if far - half < FAR && !taken.contains(&c) && lets(d.selection.as_ref().map_or(255, |s| s.get(c.0, c.1)), c.0, c.1) {
                cells.push((c, half, far, inner));
                if under {
                    old.insert(c);
                }
            }
        }
    }
    let mut blocks: BTreeMap<[i32; 3], String> = BTreeMap::new();
    let draw = |c: Cell, salt: u64| unit(hash2(c.0, c.1, seed ^ salt.wrapping_mul(0x9e37_79b9)));
    let low = d.min_y + 1;
    // Rocks first: the rest goes round them.
    let mut tops: HashMap<Cell, i32> = HashMap::new();
    // (Where it springs from dry land, more of them, round its head.)
    let widest = net.rivers.iter().flat_map(|r| &r.knots).map(|k| k.half).fold(0.0f32, f32::max);
    let heads: Vec<(f32, f32)> = net.rivers.iter().filter_map(|r| r.knots.first()).filter(|k| k.under == 0.0 && k.half < 0.6 * widest).map(|k| (k.x, k.z)).collect();
    if stony > 0.0 && !rocks.is_empty() {
        for &(c, half, far, _) in &cells {
            let e = far - half;
            let wet = e < 0.0;
            let head = !wet && e < 2.5 && heads.iter().any(|h| (c.0 as f32 + 0.5 - h.0).hypot(c.1 as f32 + 0.5 - h.1) < 4.5);
            if e > 4.5 || !(head && draw(c, 1) < 0.3) && draw(c, 1) > 0.011 * stony * if wet { 1.6 * look.rocks_in } else { 1.6 * (1.0 - look.rocks_in) } {
                continue;
            }
            let Some((bed, water)) = land.at(c) else { continue };
            // In the water it is a mound on the bed, broader than it is high:
            // it comes out of the water only where it is broad enough to, or
            // else stays at the bottom. (Never as large as to fill the river,
            // and fewer where they are large.)
            let deep = water.map_or(0, |w| w - bed) as f32;
            let most = (0.4 * half).min(2.0 + 0.06 * half).min(6.0);
            if water.is_some() && draw(c, 21) > 1.0 / (1.0 + half / 14.0) {
                continue;
            }
            let out = water.is_some() && draw(c, 3) < look.rocks_in && 0.9 * deep <= most;
            let r = if water.is_some() { (0.75 + (1.0 + most) * draw(c, 2).powi(2)).max(if out { 0.9 * deep } else { 0.0 }).min(most) } else { 0.75 + 1.25 * draw(c, 2).powi(2) }.max(0.6);
            let tall = if out { deep + 0.4 + 0.3 * r } else { r * (0.7 + 0.5 * draw(c, 3)) };
            let n = r.ceil() as i32;
            let mut mound: Vec<(Cell, i32, i32)> = Vec::new();
            for dz in -n..=n {
                for dx in -n..=n {
                    let q = (c.0 + dx, c.1 + dz);
                    let away = (dx as f32).hypot(dz as f32) + 0.5 * (draw(q, 4) - 0.5);
                    if away > r || taken.contains(&q) {
                        continue;
                    }
                    let Some((y, w)) = land.at(q) else { continue };
                    let up = (tall * (1.0 - (away / (r + 0.4)).powi(2))).round() as i32;
                    // (Its foot goes neither down a hole of the bed nor up the
                    // bank.)
                    if (bed - y).abs() > 2 || w.is_some() != water.is_some() {
                        continue;
                    }
                    mound.push((q, y, y + up.max(1)));
                }
            }
            // None of its columns stands alone, where another rock or a step
            // of the bed took what would have been beside it.
            while water.is_some() {
                let mut lower = false;
                for k in 0..mound.len() {
                    let (q, y, top) = mound[k];
                    let beside = SIDES.iter().filter_map(|s| {
                        let o = (q.0 + s.0, q.1 + s.1);
                        mound.iter().find(|m| m.0 == o).map(|m| m.2).or_else(|| tops.get(&o).copied()).or_else(|| land.at(o).map(|l| l.0))
                    });
                    let most = beside.max().unwrap_or(y) + 2;
                    if top > most.max(y) {
                        mound[k].2 = most.max(y);
                        lower = true;
                    }
                }
                if !lower {
                    break;
                }
            }
            for (q, y, top) in mound {
                for y in y.max(low)..top {
                    blocks.insert([q.0, y, q.1], one(&rocks, 0.6 * draw(c, 5) + 0.4 * unit(crate::compose::hash3(q.0, y, q.1, seed))).to_owned());
                }
                taken.insert(q);
                tops.insert(q, top);
            }
        }
    }
    for &(c, half, far, inner) in &cells {
        if taken.contains(&c) {
            continue;
        }
        let e = far - half;
        let Some((y, water)) = land.at(c) else { continue };
        if y <= low {
            continue;
        }
        if let Some(w) = water {
            // Falling water, and what runs right to a fall, stays bare.
            let still = SIDES.iter().all(|s| land.at((c.0 + s.0, c.1 + s.1)).is_some_and(|(_, o)| o.is_none_or(|o| o == w)));
            // (Nor does it plant the lake or the sea it runs into.)
            if !still || e > 2.0 || old.contains(&c) {
                continue;
            }
            if look.ice && w - y <= 2 && -e < 1.1 + 1.6 * noise(c, 7.0, seed ^ 0x1ce) {
                blocks.insert([c.0, w - 1, c.1], "minecraft:ice".into());
                continue;
            }
            let patch = noise(c, 6.0, seed ^ 0x9e6);
            let deep_here = w - y >= 2;
            let mix = if deep_here { &deep } else { &shallow };
            if !mix.is_empty() && patch > 0.52 && draw(c, 6) < 0.42 * green {
                let s = one(mix, draw(c, 7));
                if s.ends_with("tall_seagrass") {
                    blocks.insert([c.0, y, c.1], format!("{s}[half=lower]"));
                    blocks.insert([c.0, y + 1, c.1], format!("{s}[half=upper]"));
                } else {
                    blocks.insert([c.0, y, c.1], s.to_owned());
                }
            }
            if !floating.is_empty() && noise(c, 8.0, seed ^ 0x111) > 0.68 && -e < 0.55 * half + 1.0 && draw(c, 8) < 0.3 * green {
                blocks.insert([c.0, w, c.1], one(&floating, draw(c, 9)).to_owned());
            }
            continue;
        }
        if look.built {
            continue;
        }
        // Reeds, where the block they stand on touches water (not a rock that
        // fills it, or they would drop): beds of them
        // inside the bends, where it is slow, tallest in their middle; all
        // along a marsh.
        let bed = noise(c, 12.0, seed ^ 0x5ca) - if look.reedy { 0.5 } else { 0.8 - 0.6 * inner.max(0.0) };
        if !edge.is_empty() && bed > 0.0 && (look.reedy || inner > 0.15) && draw(c, 10) < (0.5 + 2.5 * bed) * green.min(1.3) && SIDES.iter().map(|s| (c.0 + s.0, c.1 + s.1)).any(|o| land.at(o).is_some_and(|(_, w)| w == Some(y)) && tops.get(&o).is_none_or(|&t| t < y)) && land.top(c).is_some_and(takes_cane) {
            let s = one(&edge, draw(c, 11));
            for k in 0..1 + (1.7 * draw(c, 12) + (6.0 * bed).min(1.29)) as i32 {
                blocks.insert([c.0, y + k, c.1], s.to_owned());
            }
            continue;
        }
        if e < 0.0 || !land.top(c).is_some_and(is_soil) {
            // (Dead wood lies on sand and gravel too.)
            continue;
        }
        let fade = (1.0 - e / FAR).clamp(0.0, 1.0);
        if !bushes.is_empty() && e > 1.5 && noise(c, 11.0, seed ^ 0xb05) > 0.55 && draw(c, 13) < 0.02 * green * fade {
            let r = 0.8 + 0.9 * draw(c, 14);
            let state = format!("{}[distance=7,persistent=true,waterlogged=false]", one(&bushes, draw(c, 15)));
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    let q = (c.0 + dx, c.1 + dz);
                    let away = (dx as f32).hypot(dz as f32) + 0.6 * (draw(q, 16) - 0.5);
                    if away > r || taken.contains(&q) {
                        continue;
                    }
                    let Some((h, None)) = land.at(q) else { continue };
                    if (h - y).abs() > 1 {
                        continue;
                    }
                    blocks.retain(|k, _| (k[0], k[2]) != q || k[1] < h);
                    for k in 0..if away < 0.55 * r && r > 1.2 { 2 } else { 1 } {
                        blocks.insert([q.0, h + k, q.1], state.clone());
                    }
                    taken.insert(q);
                }
            }
            continue;
        }
        let patch = noise(c, 5.0, seed ^ 0x9a5);
        if !plants.is_empty() && draw(c, 17) < green * fade * (0.08 + 0.62 * (patch - 0.35).max(0.0)) {
            // Flowers of a kind stand together.
            let kind = 0.65 * noise(c, 4.0, seed ^ 0xf10) + 0.35 * draw(c, 18);
            let kind = ((kind - 0.2) / 0.6).clamp(0.0, 0.999);
            let s = one(&plants, if draw(c, 19) < 0.5 { kind } else { draw(c, 20) });
            if is_tall(s) {
                blocks.insert([c.0, y, c.1], format!("{s}[half=lower]"));
                blocks.insert([c.0, y + 1, c.1], format!("{s}[half=upper]"));
            } else {
                blocks.insert([c.0, y, c.1], s.to_owned());
            }
        }
    }
    blocks.retain(|k, _| k[1] < d.max_y - 1);
    if blocks.is_empty() {
        return None;
    }
    Some(structure(look, seed, blocks))
}

fn structure(look: &Look, seed: u64, blocks: BTreeMap<[i32; 3], String>) -> Structure {
    let mut palette: Vec<String> = Vec::new();
    let mut numbers: HashMap<String, u16> = HashMap::new();
    let mut sections: BTreeMap<[i32; 3], Vec<(u16, u16)>> = BTreeMap::new();
    let (mut min, mut max) = ([i32::MAX; 3], [i32::MIN; 3]);
    for (at, state) in blocks {
        let k = *numbers.entry(state).or_insert_with_key(|s| {
            palette.push(s.clone());
            palette.len() as u16 - 1
        });
        for a in 0..3 {
            (min[a], max[a]) = (min[a].min(at[a]), max[a].max(at[a]));
        }
        sections.entry(at.map(|v| v >> 4)).or_default().push((Section::index(at[0], at[1], at[2]), k));
    }
    let sections = sections
        .into_iter()
        .map(|(pos, mut blocks)| {
            blocks.sort_unstable();
            Section { pos, blocks }
        })
        .collect();
    let mut s = Structure {
        id: 0,
        name: format!("{} river", look.name),
        kind: String::new(),
        seed,
        palette,
        sections,
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: vec![Piece { min, max, template: BESIDE.into(), origin: min, turn: 0, depth: 0, ground_delta: 1, rigid: true, processors: String::new(), key: None }],
        min: [0; 3],
        max: [0; 3],
        waterlog: true,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: StructureSource::User,
        recipe: None,
        ground: Vec::new(),
        owner: None,
        wild: Vec::new(),
        way: Vec::new(),
        link: None,
        wet: Vec::new(),
        laid: None,
    };
    s.finish();
    s
}
