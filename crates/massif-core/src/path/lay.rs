//! A path laid into the land: its heights, its blocks, its bridges and what
//! stands beside it. Drawn from its seed alone: the same path over the same
//! land is laid the same, which is what lets the preview show the very
//! blocks that will be built.

use super::course::{widths, CurveKind, PathPoint, STEP, course, round_trees};
use super::bridge::{self, Span};
use super::cross::{self, Centre};
use super::object::{Laid, Took};
use super::plan::{Crossing, How, Works};
use super::style::{LampKind, Mix, Pattern, Prop, PropKind, Style};
use crate::codec::snap_height;
use crate::compose::{Materializer, TileStack, block_top, hash2, hash3};
use crate::coords::{BlockRect, TilePos, local_index};
use crate::history::History;
use crate::objects::{ObjectDef, Placement};
use crate::registry::{TerrainId, is_soil};
use crate::river::Ground;
use crate::road::RoadPlan;
use crate::selection::lets;
use crate::structures::{Piece, Section, Structure, StructureSource};
use crate::tile::NO_FLUID;
use crate::world::{Dimension, World};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// The template a path's pieces name: the way itself, and what stands
/// beside it (which another path crossing there takes away).
pub const WAY: &str = "massif:path/way";
pub const BESIDE: &str = "massif:path/beside";

/// How a path is laid.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PathSpec {
    /// Its style, of blocks the map's version has ([`Style::resolved`]).
    pub style: Style,
    pub width: f32,
    pub curve: CurveKind,
    /// How ragged its edges are, 0 (clean) to 1.
    pub edges: f32,
    /// How much stands beside it, 0 (nothing) to 1 (a lot).
    pub decoration: f32,
    /// Blocks between its lamps (0: none).
    pub lamps: u16,
    /// Cross water on bridges rather than filling it.
    pub bridges: bool,
    /// Go round the trees in its way (off: they are cleared).
    pub avoid_trees: bool,
    /// Width of the banks easing it into the land.
    pub banks: f32,
    /// The steepest it climbs, blocks up per block along.
    pub grade: f32,
    pub seed: u64,
    /// What its bridges and its crossings are.
    #[serde(default = "Works::before")]
    pub works: Works,
}

/// Where a path runs and at what height.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PathPlan {
    /// The points it was planned through.
    pub points: Vec<PathPoint>,
    pub road: RoadPlan,
    /// Where each of the points lies on its course.
    pub stops: Vec<usize>,
    /// Its bridges, and where it meets other paths.
    pub spans: Vec<Span>,
    pub crossings: Vec<Crossing>,
}

/// What laying a path did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PathReport {
    /// Columns of the way, and of them on bridges.
    pub columns: usize,
    pub deck: usize,
    /// Things set beside it, and its lamps.
    pub beside: usize,
    pub lamps: usize,
    /// The number of the structure laid (0: none).
    pub id: u32,
}

pub(super) type Cell = (i32, i32);
pub(super) const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
pub(super) const AROUND: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

/// Draws of its own, seeded.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x7061_7468_6d61_7373)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        if n < 2 { 0 } else { (((self.next() >> 32) * n as u64) >> 32) as usize }
    }

    fn float(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.float()
    }

    fn pick<'a>(&mut self, of: &'a [String]) -> &'a str {
        of.get(self.below(of.len())).map_or("", |s| s)
    }

    /// An index of `weights`, each as often as it says.
    fn weighted(&mut self, weights: impl Iterator<Item = u16> + Clone) -> Option<usize> {
        let total: u32 = weights.clone().map(u32::from).sum();
        if total == 0 {
            return None;
        }
        let mut at = self.below(total as usize) as u32;
        for (i, w) in weights.enumerate() {
            if at < w as u32 {
                return Some(i);
            }
            at -= w as u32;
        }
        None
    }
}

pub(super) fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise, 0 to 1, a value every `scale` blocks.
fn noise(x: f32, z: f32, scale: f32, seed: u64) -> f32 {
    let (u, v) = (x / scale, z / scale);
    let (i, j) = (u.floor(), v.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (ease(u - i), ease(v - j));
    let at = |di: i32, dj: i32| unit(hash2(i as i32 + di, j as i32 + dj, seed));
    let lerp = |p: f32, q: f32, t: f32| p + (q - p) * t;
    lerp(lerp(at(0, 0), at(1, 0), a), lerp(at(0, 1), at(1, 1), a), b)
}

/// The block of `mix` at a column: in patches (`patchy`) or each by itself.
pub(super) fn choose(mix: &Mix, x: i32, z: i32, seed: u64, patchy: bool) -> &str {
    let mut best = (f32::MIN, "");
    for (n, (state, w)) in mix.iter().enumerate() {
        if *w == 0 {
            continue;
        }
        let salt = seed.wrapping_add(977 * (n as u64 + 1));
        let own = unit(hash2(x, z, salt)).clamp(1e-4, 0.9999);
        // The highest of a draw for each, weighed: each comes as often as
        // it says; drawn partly from smooth noise, near columns agree.
        let score = if patchy {
            let smooth = (noise(x as f32, z as f32, 6.0, salt ^ 0x51) - 0.5) * 6.0;
            (*w as f32).ln() + smooth - 0.18 * (-own.ln()).ln()
        } else {
            (*w as f32).ln() - (-own.ln()).ln()
        };
        if score > best.0 {
            best = (score, state);
        }
    }
    best.1
}

pub(super) fn name_of(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

fn is_tall(name: &str) -> bool {
    matches!(name.trim_start_matches("minecraft:"), "tall_grass" | "large_fern" | "rose_bush" | "peony" | "lilac" | "sunflower" | "tall_dry_grass")
}

/// The state of a block lying along an axis (logs, bales, pillars).
pub(super) fn along(state: &str, x: bool) -> String {
    let n = name_of(state);
    let turns = n.ends_with("_log") || n.ends_with("_wood") || n.ends_with("_stem") || n.ends_with("_hyphae") || n.ends_with("hay_block") || n.ends_with("bone_block") || n.ends_with("bamboo_block") || n.ends_with("_pillar") || n.ends_with("basalt");
    if turns && !state.contains('[') { format!("{state}[axis={}]", if x { "x" } else { "z" }) } else { state.to_owned() }
}

/// Leaves that stay without a tree.
fn kept(state: &str) -> String {
    if state.ends_with("_leaves") { format!("{state}[distance=7,persistent=true,waterlogged=false]") } else { state.to_owned() }
}

pub(super) fn slab_state(slab: &str, top: bool) -> String {
    format!("{}[type={},waterlogged=false]", name_of(slab), if top { "top" } else { "bottom" })
}

pub(super) fn facing(d: (i32, i32)) -> &'static str {
    match d {
        (1, 0) => "east",
        (-1, 0) => "west",
        (0, 1) => "south",
        _ => "north",
    }
}

/// For the columns near a course, its nearest point and how far that is.
struct Near {
    tiles: HashMap<TilePos, Vec<(f32, u32)>>,
}

impl Near {
    fn new(course: &[(f32, f32)], reach: f32) -> Self {
        let mut tiles: HashMap<TilePos, Vec<(f32, u32)>> = HashMap::new();
        for (k, &(cx, cz)) in course.iter().enumerate() {
            let (z0, z1) = ((cz - reach).floor() as i32, (cz + reach).ceil() as i32);
            for z in z0..z1 {
                let dz = z as f32 + 0.5 - cz;
                let half = (reach * reach - dz * dz).max(0.0).sqrt();
                let (x0, x1) = ((cx - half - 0.5).ceil() as i32, (cx + half - 0.5).floor() as i32 + 1);
                let mut x = x0;
                while x < x1 {
                    let pos = TilePos::containing(x, z);
                    let end = x1.min(pos.origin().0 + 128);
                    let t = tiles.entry(pos).or_insert_with(|| vec![(f32::MAX, 0); 128 * 128]);
                    for x in x..end {
                        let d = (x as f32 + 0.5 - cx).powi(2) + dz * dz;
                        let slot = &mut t[local_index(x, z)];
                        if d < slot.0 {
                            *slot = (d, k as u32);
                        }
                    }
                    x = end;
                }
            }
        }
        for t in tiles.values_mut() {
            for s in t.iter_mut() {
                s.0 = s.0.sqrt();
            }
        }
        Self { tiles }
    }

    /// Where the way of `plan` is not as wide all along: each column to the
    /// stretch whose edge it is the least past, so that a wide stretch is
    /// whole beside a narrow one whose middle is nearer.
    fn widened(&mut self, plan: &RoadPlan, reach: f32) {
        for (k, &(cx, cz)) in plan.course.iter().enumerate() {
            let hw = plan.half(k, 1.0);
            for z in (cz - reach).floor() as i32..(cz + reach).ceil() as i32 {
                for x in (cx - reach).floor() as i32..(cx + reach).ceil() as i32 {
                    let p = (x as f32 + 0.5, z as f32 + 0.5);
                    if !plan.beside(k, p) {
                        continue;
                    }
                    let d = (p.0 - cx).hypot(p.1 - cz);
                    let Some(t) = self.tiles.get_mut(&TilePos::containing(x, z)) else { continue };
                    let slot = &mut t[local_index(x, z)];
                    if slot.0 < 1e4 && d - hw < slot.0 - plan.half(slot.1 as usize, 1.0) {
                        *slot = (d, k as u32);
                    }
                }
            }
        }
    }

    /// Every column it reaches, in order.
    fn columns(&self) -> Vec<(Cell, usize, f32)> {
        let mut out = Vec::new();
        for (pos, t) in &self.tiles {
            let (ox, oz) = pos.origin();
            for z in 0..128 {
                for x in 0..128 {
                    let (d, k) = t[local_index(ox + x, oz + z)];
                    if d < 1e4 {
                        out.push(((ox + x, oz + z), k as usize, d));
                    }
                }
            }
        }
        out.par_sort_unstable_by_key(|c| c.0);
        out
    }

    fn tiles(&self) -> Vec<TilePos> {
        let mut t: Vec<TilePos> = self.tiles.keys().copied().collect();
        t.sort();
        t
    }
}

/// The way of a course at point `k`, one block long.
pub(super) fn heading(course: &[(f32, f32)], k: usize) -> (f32, f32) {
    let n = course.len();
    let (a, b) = (course[k.saturating_sub(2)], course[(k + 2).min(n - 1)]);
    let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-4);
    ((b.0 - a.0) / l, (b.1 - a.1) / l)
}

/// What stands already near a path: the columns of buildings, which it
/// leaves alone; those of other paths, which it joins.
#[derive(Default)]
pub(super) struct Standing {
    pub built: HashSet<Cell>,
    pub ways: HashSet<Cell>,
    /// How high one walks on the ways of others, whose they are (the place
    /// in the list), and whether that is on a bridge.
    pub walk: HashMap<Cell, (f32, usize, bool)>,
    /// The same for what is theirs beside the way, kerbs and railings: as
    /// high as the way next to it.
    pub stood: HashMap<Cell, (usize, f32)>,
    /// The heights of their blocks, and the blocks.
    pub solid: HashMap<Cell, Vec<i32>>,
    pub states: HashMap<[i32; 3], String>,
    /// What stands at crossings they were given a choice for.
    pub centres: Vec<((f32, f32), Centre)>,
    /// The columns of what stands beside other paths, which only the way
    /// itself takes.
    used: HashSet<Cell>,
    /// The boxes of what stands beside other paths: the structure's place
    /// in the list and the piece's in it.
    beside: Vec<(usize, usize)>,
}

fn standing(dim: &Dimension, near: &Near) -> Standing {
    let mut out = Standing::default();
    let mut ground = Ground::new(dim.ground());
    for (n, s) in dim.structures.iter().enumerate() {
        let r = s.columns();
        if !near.tiles.keys().any(|t| !t.rect().intersect(&r).is_empty()) {
            continue;
        }
        let path = s.is_path();
        let mut boxes: HashSet<Cell> = HashSet::new();
        for (i, p) in s.pieces.iter().enumerate().filter(|(_, p)| p.template == BESIDE) {
            out.beside.push((n, i));
            boxes.extend((p.min[2]..=p.max[2]).flat_map(|z| (p.min[0]..=p.max[0]).map(move |x| (x, z))));
        }
        let (wild, sown) = (s.wild_in(r), s.sown());
        for sec in &s.sections {
            for &(i, k) in &sec.blocks {
                let [x, y, z] = sec.block(i);
                let Some(t) = near.tiles.get(&TilePos::containing(x, z)) else { continue };
                if t[local_index(x, z)].0 > 1e4 || s.is_air(k) {
                    continue;
                }
                // (What a village sows on the ground it leaves wild makes
                // way for the path: see `build_path`.)
                if sown.get(k as usize) == Some(&true) && wild.get((z - r.z0) as usize * r.width() as usize + (x - r.x0) as usize) == Some(&true) {
                    continue;
                }
                if path {
                    if boxes.contains(&(x, z)) {
                        out.used.insert((x, z));
                    } else {
                        out.ways.insert((x, z));
                        out.solid.entry((x, z)).or_default().push(y);
                        out.states.insert([x, y, z], s.palette[k as usize].clone());
                    }
                } else if ground.at(x, z).is_some_and(|(h, _)| y >= block_top(h) - 3) {
                    out.built.insert((x, z));
                }
            }
        }
        if !path {
            continue;
        }
        if let Some(laid) = &s.laid {
            out.centres.extend(laid.spec.works.centres.iter().copied());
        }
        let walked = s.walked();
        let own: Vec<Cell> = s.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))).filter(|&(x, z)| near.tiles.get(&TilePos::containing(x, z)).is_some_and(|t| t[local_index(x, z)].0 < 1e4)).collect();
        for &c in &own {
            let Some((land, water)) = ground.at(c.0, c.1) else { continue };
            // (One built before it was kept walks on the land, or on the
            // lowest of a deck's blocks.)
            let h = walked.as_ref().and_then(|w| w.get(&c).copied()).or_else(|| if water.is_none() { Some(block_top(land) as f32) } else { out.solid.get(&c).and_then(|ys| ys.iter().filter(|&&y| y as f32 >= water.unwrap_or(0.0)).min()).map(|y| *y as f32 + 1.0) });
            let Some(h) = h else { continue };
            out.ways.insert(c);
            out.walk.insert(c, (h, n, water.is_some() || h - land > 1.6));
            out.stood.insert(c, (n, h));
        }
        for &c in &own {
            let Some(&(h, ..)) = out.walk.get(&c) else { continue };
            for a in AROUND {
                let o = (c.0 + a.0, c.1 + a.1);
                if out.ways.contains(&o) && !out.walk.contains_key(&o) {
                    out.stood.entry(o).or_insert((n, h));
                }
            }
        }
    }
    out
}

/// The trunks near a course: the middle of each and how thick it is.
fn trunks(world: &World, dim: usize, course: &[(f32, f32)], reach: f32) -> Vec<((f32, f32), f32)> {
    let d = &world.dims[dim];
    let reg = &world.registry;
    let near = Near::new(&course.iter().step_by(8).copied().collect::<Vec<_>>(), reach);
    let mat = Materializer::new(reg, world.meta.seed, d.min_y);
    let mut out: Vec<((f32, f32), f32)> = near
        .tiles()
        .par_iter()
        .flat_map_iter(|&pos| {
            let list = TileStack::new(d, pos, false).map_or(Vec::new(), |stack| crate::objects::tile_placements(reg, &mat, world.meta.seed as u64, world.meta.lava, &stack, pos));
            let t = &near.tiles[&pos];
            list.into_iter()
                .filter(|p| t[local_index(p.x, p.z)].0 < 1e4 && reg.objects.get(p.object as usize).is_some_and(|o| o.size[1] >= 4))
                .map(|p| ((p.x as f32 + 0.5, p.z as f32 + 0.5), 0.7))
                .collect::<Vec<_>>()
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("numbers"));
    out
}

/// Work out the path through `points` over the land of dimension `dim`.
pub fn plan_path(world: &World, dim: usize, points: &[PathPoint], spec: &PathSpec) -> PathPlan {
    let d = &world.dims[dim];
    let (mut line, mut stops) = course(points, spec.curve, spec.width);
    if line.len() < 2 {
        return PathPlan { road: RoadPlan { course: line, within: true, ..RoadPlan::default() }, stops, points: points.to_vec(), ..PathPlan::default() };
    }
    if spec.avoid_trees {
        let trees = trunks(world, dim, &line, 26.0);
        let round = {
            let wide = widths(points, &stops, line.len(), spec.width);
            round_trees(&line, &trees, &|k| wide.get(k).copied().unwrap_or(spec.width) / 2.0 + 1.3)
        };
        if round.len() != line.len() || round != line {
            let mut from = 0;
            stops = stops
                .iter()
                .map(|&s| {
                    let p = line[s];
                    from = (from..round.len()).min_by(|&a, &b| {
                        let q = |k: usize| (round[k].0 - p.0).hypot(round[k].1 - p.1);
                        q(a).total_cmp(&q(b))
                    }).unwrap_or(from);
                    from
                })
                .collect();
            line = round;
        }
    }
    let near = Near::new(&line, 8.0);
    let there = standing(d, &near);
    let wide = widths(points, &stops, line.len(), spec.width);
    let (road, spans, crossings) = super::plan::plan(d, line, wide, spec, &there);
    PathPlan { road, stops, points: points.to_vec(), spans, crossings }
}

/// The blocks of a path being laid, and what it does to the land.
pub(super) struct Layer<'a> {
    pub blocks: BTreeMap<[i32; 3], String>,
    pieces: Vec<Piece>,
    /// The columns of its own way.
    pub way: HashSet<Cell>,
    /// The new height of the columns it changes.
    pub tops: HashMap<Cell, f32>,
    /// Columns nothing painted grows on any more.
    pub bare: HashSet<Cell>,
    /// Columns taken: the way, and what stands beside it.
    pub taken: HashSet<Cell>,
    /// The way's edge and the columns next to it: plants alone grow there.
    pub clear: HashSet<Cell>,
    dim: &'a Dimension,
    world: &'a World,
    pub ground: Ground<'a>,
    pub there: &'a Standing,
    pub exists: &'a dyn Fn(&str) -> bool,
}

impl Layer<'_> {
    pub fn put(&mut self, x: i32, y: i32, z: i32, state: impl Into<String>) {
        let state = state.into();
        // (A shape written after no block is none either.)
        if !state.is_empty() && !state.starts_with('[') && y > self.dim.min_y && y < self.dim.max_y - 1 {
            self.blocks.insert([x, y, z], state);
        }
    }

    /// The first free block over a dry column's land, as the path leaves it.
    fn floor(&mut self, c: Cell) -> Option<i32> {
        let (h, water) = self.ground.at(c.0, c.1)?;
        if water.is_some() && !self.tops.contains_key(&c) {
            return None;
        }
        Some(block_top(self.tops.get(&c).copied().unwrap_or(h)))
    }

    /// Whether the selection lets a column change.
    pub fn lets(&self, c: Cell) -> bool {
        lets(self.dim.selection.as_ref().map_or(255, |s| s.get(c.0, c.1)), c.0, c.1)
    }

    /// Whether something can stand in a column.
    fn free(&mut self, c: Cell) -> Option<i32> {
        if self.taken.contains(&c) || self.there.built.contains(&c) || self.there.ways.contains(&c) || self.there.used.contains(&c) {
            return None;
        }
        if !self.lets(c) {
            return None;
        }
        self.floor(c)
    }

    /// The same for what stands higher than a plant, which leaves the way
    /// and a block beside it clear.
    fn open(&mut self, c: Cell) -> Option<i32> {
        if self.clear.contains(&c) { None } else { self.free(c) }
    }

    /// The same for each column of a footprint, `None` when one is not or
    /// the land under them differs by more than `uneven` blocks.
    fn free_all(&mut self, cells: &[Cell], uneven: i32) -> Option<Vec<i32>> {
        let at: Option<Vec<i32>> = cells.iter().map(|&c| self.open(c)).collect();
        at.filter(|a| a.iter().max().zip(a.iter().min()).is_some_and(|(hi, lo)| hi - lo <= uneven))
    }

    /// Whether plants root in a column's top.
    fn soil(&mut self, c: Cell) -> bool {
        let Some(y) = self.floor(c) else { return false };
        if let Some(b) = self.blocks.get(&[c.0, y - 1, c.1]) {
            return is_soil(b) && !b.ends_with("dirt_path");
        }
        let Some(tile) = self.dim.ground().view(TilePos::containing(c.0, c.1)) else { return false };
        let t = TerrainId(tile.terrain.get(local_index(c.0, c.1)));
        let reg = &self.world.registry;
        crate::shapes::surface_block(reg, t, (c.0, y - 1, c.1), tile.top.get(local_index(c.0, c.1)), self.world.meta.seed as u64).is_some_and(|b| is_soil(&reg.block(b).state))
    }

    /// `state`'s slab or stairs (`form`), where the map's version has them.
    pub fn form(&self, state: &str, form: &str) -> Option<String> {
        let n = name_of(state);
        let base = n.trim_end_matches("_planks");
        [format!("{base}_{form}"), format!("{}_{form}", base.trim_end_matches('s'))].into_iter().find(|s| (self.exists)(s))
    }

    /// What was put in the columns `cells` beside the way, as a piece of
    /// its own.
    fn beside(&mut self, cells: &[Cell]) {
        let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
        for &c in cells {
            self.taken.insert(c);
            self.bare.insert(c);
            let Some(f) = self.floor(c) else { continue };
            for y in (f - 2..f + 9).filter(|&y| self.blocks.contains_key(&[c.0, y, c.1])) {
                for (a, v) in [c.0, y, c.1].into_iter().enumerate() {
                    lo[a] = lo[a].min(v);
                    hi[a] = hi[a].max(v);
                }
            }
        }
        if lo[0] <= hi[0] {
            self.pieces.push(piece(BESIDE, lo, hi));
        }
    }
}

/// Columns in rows along x: the first one's x and z, and how many.
fn rows(cells: impl Iterator<Item = Cell>) -> Vec<[i32; 3]> {
    let mut cells: Vec<Cell> = cells.collect();
    cells.sort_unstable_by_key(|c| (c.1, c.0));
    let mut out: Vec<[i32; 3]> = Vec::new();
    for (x, z) in cells {
        match out.last_mut() {
            Some(r) if r[1] == z && r[0] + r[2] == x => r[2] += 1,
            _ => out.push([x, z, 1]),
        }
    }
    out
}

fn piece(template: &str, min: [i32; 3], max: [i32; 3]) -> Piece {
    Piece { min, max, template: template.into(), origin: min, turn: 0, depth: 0, ground_delta: 1, rigid: true, processors: String::new(), key: None }
}

/// How high a step of the land beside a path may be, in blocks.
const WALL: f32 = 1.4;

/// Ease the land beside a way, `laid` and its decks, where cutting it or
/// filling it left a wall: at a bank's end by a bridge or by water, where a
/// slope is too steep for banks as narrow. A step the land has of itself
/// stays, and the land is as it was again in as few blocks as may be.
/// `beside`: the columns that may be moved.
fn ease(l: &mut Layer, laid: &BTreeMap<Cell, (usize, f32)>, decks: &[(Cell, f32)], beside: Vec<Cell>) {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    // Each with its height, that it had and whether it may be moved.
    let mut land: HashMap<Cell, (f32, f32, bool)> = HashMap::with_capacity(beside.len() + laid.len());
    for (c, moves) in beside.into_iter().map(|c| (c, true)).chain(laid.keys().map(|c| (*c, false))) {
        let Some((h, water)) = l.ground.at(c.0, c.1) else { continue };
        land.insert(c, (l.tops.get(&c).copied().unwrap_or(h), h, moves && water.is_none()));
    }
    for &(c, y) in decks {
        // (Of a deck, where it lies on land.)
        if let Some((h, None)) = l.ground.at(c.0, c.1)
            && h > y - 2.0
        {
            land.insert(c, (y, h, false));
        }
    }
    let key = |h: f32| (h * 256.0) as i64;
    let step = |a: f32, b: f32| WALL.max((a - b).abs() + 1.0);
    let mut moved: HashSet<Cell> = HashSet::new();
    // What is too high beside what was cut, and a bank built up beside land
    // that was not, comes down, the lowest first.
    let changed = |c: &Cell| land.get(c).is_some_and(|v| (v.0 - v.1).abs() >= 0.01);
    let mut heap: BinaryHeap<Reverse<(i64, Cell)>> = land.iter().filter(|(c, _)| changed(c) || SIDES.iter().any(|s| changed(&(c.0 + s.0, c.1 + s.1)))).map(|(c, v)| Reverse((key(v.0), *c))).collect();
    while let Some(Reverse((k, c))) = heap.pop() {
        let (h, was, _) = land[&c];
        if key(h) != k {
            continue;
        }
        for s in SIDES {
            let o = (c.0 + s.0, c.1 + s.1);
            if let Some(v) = land.get_mut(&o).filter(|v| v.2) {
                let most = h + step(was, v.1);
                if v.0 > most + 0.01 {
                    v.0 = most;
                    moved.insert(o);
                    heap.push(Reverse((key(most), o)));
                }
            }
        }
    }
    // What is too low beside the way is built up, the highest first.
    let mut heap: BinaryHeap<(i64, Cell)> = laid.keys().filter_map(|c| land.get(c).filter(|v| v.0 > v.1).map(|v| (key(v.0), *c))).collect();
    while let Some((k, c)) = heap.pop() {
        let (h, was, _) = land[&c];
        if key(h) != k {
            continue;
        }
        for s in SIDES {
            let o = (c.0 + s.0, c.1 + s.1);
            if let Some(v) = land.get_mut(&o).filter(|v| v.2) {
                let least = h - step(was, v.1);
                if v.0 < least - 0.01 {
                    v.0 = least;
                    moved.insert(o);
                    heap.push((key(least), o));
                }
            }
        }
    }
    for c in moved {
        let (h, was, _) = land[&c];
        let h = snap_height(h);
        if (h - was).abs() >= 0.01 {
            l.tops.insert(c, h);
        } else {
            l.tops.remove(&c);
        }
    }
}

/// Lay the path of `plan` in dimension `dim` of `world`, as part of the step
/// `history` is recording (begun on `dim`). `exists` says whether the map's
/// version has a block; `dress` may give the structure its colours.
pub fn build_path(history: &mut History, world: &mut World, dim: usize, plan: &PathPlan, spec: &PathSpec, exists: &dyn Fn(&str) -> bool, dress: &dyn Fn(&mut Structure)) -> PathReport {
    let course = &plan.road.course;
    let n = course.len();
    if n < 2 || plan.road.profile.len() != n {
        return PathReport::default();
    }
    let style = &spec.style;
    // Half its width at each point of its course.
    let hw = |k: usize| plan.road.half(k, spec.width);
    let widest = plan.road.widest(spec.width);
    let banks = spec.banks.max(0.0);
    let edges = spec.edges.clamp(0.0, 1.0);
    let decoration = spec.decoration.clamp(0.0, 1.0);
    // As far as the land may have to be eased for its sides to be no wall.
    let far = {
        let mut ground = Ground::new(world.dims[dim].ground());
        let mut most = 0.0f32;
        for k in (0..n).step_by(4) {
            let (h, o, y) = (heading(course, k), hw(k) + 1.0, plan.road.profile[k]);
            for o in [-o, o] {
                if let Some((g, _)) = ground.at((course[k].0 - h.1 * o).floor() as i32, (course[k].1 + h.0 * o).floor() as i32) {
                    most = most.max((g - y).abs());
                }
            }
        }
        if most > WALL { (most * 2.0).min(48.0) } else { 0.0 }
    };
    let reach = widest + 2.0 + banks.max(9.0).max(far);
    let mut near = Near::new(course, reach);
    if !plan.road.widths.is_empty() {
        near.widened(&plan.road, reach);
    }
    let columns = near.columns();
    let mut report = PathReport::default();

    let laid = {
        let world: &World = world;
        let d = &world.dims[dim];
        let there = standing(d, &near);
        let mut l = Layer { way: HashSet::new(), blocks: BTreeMap::new(), pieces: Vec::new(), tops: HashMap::new(), bare: HashSet::new(), taken: HashSet::new(), clear: HashSet::new(), dim: d, world, ground: Ground::new(d.ground()), there: &there, exists };
        let seed = spec.seed;
        let weight = |c: Cell| d.selection.as_ref().map_or(255u8, |s| s.get(c.0, c.1));
        let side_of = |c: Cell, k: usize| -> f32 {
            let h = heading(course, k);
            h.0 * (c.1 as f32 + 0.5 - course[k].1) - h.1 * (c.0 as f32 + 0.5 - course[k].0)
        };

        // How wide it is on each side along it: it breathes where its
        // edges are natural.
        // A bridge is as wide as it says all along.
        let bridged: Vec<bool> = (0..n).map(|k| plan.spans.iter().any(|s| (s.from..=s.to).contains(&k))).collect();
        let half = |k: usize, right: bool| -> f32 {
            if bridged[k] {
                return hw(k);
            }
            let s = k as f32 * STEP;
            let salt = seed ^ if right { 0x11 } else { 0x22 };
            let sway = (noise(s, 0.0, 9.0, salt) - 0.5) * 2.0 + (noise(s, 0.0, 3.5, salt ^ 5) - 0.5) * 1.1;
            let hw = hw(k);
            hw + edges * sway * (hw / 1.8).clamp(0.6, 1.5)
        };
        let mut way: HashMap<Cell, (usize, f32)> = HashMap::new();
        for &(c, k, dist) in &columns {
            if dist > hw(k) * 2.2 + 2.0 {
                continue;
            }
            let ragged = if bridged[k] { 0.0 } else { edges * (unit(hash2(c.0, c.1, seed ^ 0x77)) - 0.5) * 0.9 };
            let w = half(k, side_of(c, k) > 0.0) + ragged;
            if dist > w.max(0.75) + 1e-3 {
                continue;
            }
            // Its ends are square where its edges are clean.
            if edges < 0.4 && (k == 0 || k == n - 1) {
                let h = heading(course, k);
                let past = (h.0 * (c.0 as f32 + 0.5 - course[k].0) + h.1 * (c.1 as f32 + 0.5 - course[k].1)).abs();
                if past > 0.6 {
                    continue;
                }
            }
            way.insert(c, (k, dist));
        }
        // No block out by itself, no hole of one.
        let count = |way: &HashMap<Cell, (usize, f32)>, c: Cell| SIDES.iter().filter(|s| way.contains_key(&(c.0 + s.0, c.1 + s.1))).count();
        if widest > 0.8 {
            let lone: Vec<Cell> = way.iter().filter(|(c, (k, _))| hw(*k) > 0.8 && count(&way, **c) <= 1).map(|(c, _)| *c).collect();
            for c in lone {
                way.remove(&c);
            }
            let holes: Vec<(Cell, usize, f32)> = columns.iter().copied().filter(|&(c, k, dist)| hw(k) > 0.8 && dist < hw(k) * 2.2 + 2.0 && !way.contains_key(&c) && count(&way, c) >= 3).collect();
            way.extend(holes.into_iter().map(|(c, k, dist)| (c, (k, dist))));
        }
        way.retain(|c, _| lets(weight(*c), c.0, c.1) && !there.built.contains(c) && l.ground.at(c.0, c.1).is_some());
        // Its worn edges stop at the water it has bridges for.
        way.retain(|c, (k, dist)| !spec.bridges || bridged[*k] || *dist <= hw(*k).max(0.75) || l.ground.at(c.0, c.1).is_some_and(|g| g.1.is_none()));
        // The columns of another path are left as they are: it joins it.
        l.taken.extend(way.keys().copied());
        // Where one passes over the other, both are there.
        let apart = |k: usize| plan.crossings.iter().any(|c| c.how != How::Join && (c.from.saturating_sub(12)..=c.to + 12).contains(&k));
        way.retain(|c, (k, _)| {
            let y = plan.road.profile[*k].round() as i32;
            !there.ways.contains(c) || apart(*k) && !there.solid.get(c).is_some_and(|ys| ys.iter().any(|&b| b >= y - 1 && b < y + 3))
        });
        l.way = way.keys().copied().collect();
        for &c in &l.taken {
            l.clear.extend((-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (c.0 + dx, c.1 + dz))));
        }

        // Whole heights along it, each held until the way has climbed past
        // the next, so that it does not waver between two.
        let mut level = Vec::with_capacity(n);
        let mut at = plan.road.profile[0].round();
        for &p in &plan.road.profile {
            if (p - at).abs() > 0.6 {
                at = p.round();
            }
            level.push(at as i32);
        }

        let deck: BTreeSet<Cell> = way.iter().filter(|(_, (k, _))| bridged[*k]).map(|(c, _)| *c).collect();
        let laid: BTreeMap<Cell, (usize, f32)> = way.iter().filter(|(c, _)| !deck.contains(c)).map(|(c, v)| (*c, *v)).collect();
        report.columns = way.len();

        // The land: level under the way, eased back to it beside.
        for (&c, &(k, _)) in &laid {
            l.tops.insert(c, level[k] as f32);
            l.bare.insert(c);
        }
        for &(c, k, dist) in &columns {
            if way.contains_key(&c) || l.taken.contains(&c) || there.built.contains(&c) || there.ways.contains(&c) {
                continue;
            }
            let over = (dist - hw(k)).max(0.0);
            if over > banks || banks <= 0.0 {
                continue;
            }
            let Some((h, water)) = l.ground.at(c.0, c.1) else { continue };
            // (Nor is water filled beside a path that has bridges.)
            if bridged[k] || spec.bridges && water.is_some() {
                continue;
            }
            // As far from the way's height as a slope from it lets it be:
            // the land within it stays as it is, and where the bank ends
            // all of it does.
            let y = plan.road.profile[k];
            let most = 0.5 + over * ((h - y).abs() / banks).max(0.45);
            let to = y + (h - y).clamp(-most, most);
            let new = snap_height(h + (to - h) * weight(c) as f32 / 255.0);
            if (new - h).abs() >= 0.01 && !(water.is_some_and(|w| new + 0.3 < w) && new <= h) {
                l.tops.insert(c, new);
            }
        }
        let beside: Vec<Cell> = columns.iter().map(|c| c.0).filter(|c| !way.contains_key(c) && !l.taken.contains(c) && !there.built.contains(c) && !there.ways.contains(c) && weight(*c) == 255).collect();
        let steps: Vec<(Cell, f32)> = deck.iter().map(|&c| (c, level[way[&c].0] as f32)).collect();
        ease(&mut l, &laid, &steps, beside);

        // Stepping stones: where each lies.
        let mut stones: HashSet<Cell> = HashSet::new();
        if style.pattern == Pattern::Stepping {
            let mut s = 0.6f32;
            let mut left = seed & 1 == 0;
            let mut m = 0;
            while ((s / STEP) as usize) < n {
                let k = (s / STEP) as usize;
                let (h, hw) = (heading(course, k), hw(k));
                let aside = (if left { 0.5 } else { -0.5 }) * (hw * 0.55).max(0.4);
                let p = (course[k].0 - h.1 * aside, course[k].1 + h.0 * aside);
                let c = (p.0.floor() as i32, p.1.floor() as i32);
                let r = unit(hash2(m, 3, seed ^ 0x5706));
                let dx = if r < 0.5 { 1 } else { -1 };
                let dz = if hash2(m, 4, seed) & 1 == 0 { 1 } else { -1 };
                stones.insert(c);
                if hw >= 1.4 {
                    stones.insert((c.0 + dx, c.1));
                    if r > 0.3 {
                        stones.insert((c.0, c.1 + dz));
                    }
                    if r > 0.62 {
                        stones.insert((c.0 + dx, c.1 + dz));
                    }
                }
                s += if hw >= 1.4 { 3.1 + r * 0.5 } else { 2.1 };
                left = !left;
                m += 1;
            }
        }

        // Where it climbs, a row of slabs right across it before each block
        // up; stairs where it climbs faster than that leaves room for.
        let mut up: Vec<Option<bool>> = vec![None; n];
        let mut k = 0;
        while k < n {
            let end = (k..n).find(|&j| level[j] != level[k]).unwrap_or(n);
            let (before, after) = (k > 0 && level[k - 1] > level[k], end < n && level[end] > level[k]);
            let steep = end - k < 4;
            for (j, up) in up.iter_mut().enumerate().take(end).skip(k) {
                if after && (steep || end - j <= 2) || before && (steep || j - k < 2) {
                    *up = Some(steep);
                }
            }
            k = end;
        }
        // The side a column is climbed to, up the way first.
        let higher = |c: Cell, l: &Layer| -> Option<(i32, i32)> {
            let y = l.tops[&c];
            let h = heading(course, laid[&c].0);
            let mut to: Vec<(i32, i32)> = SIDES.iter().copied().filter(|s| laid.contains_key(&(c.0 + s.0, c.1 + s.1)) && l.tops[&(c.0 + s.0, c.1 + s.1)] > y + 0.5).collect();
            to.sort_by(|a, b| (h.0 * b.0 as f32 + h.1 * b.1 as f32).abs().total_cmp(&(h.0 * a.0 as f32 + h.1 * a.1 as f32).abs()));
            to.first().copied()
        };
        // The line down its middle, each column beside the one before.
        let mut line: HashSet<Cell> = HashSet::new();
        if !style.middle.is_empty() {
            let mut last: Option<Cell> = None;
            for &p in course {
                let c = (p.0.floor() as i32, p.1.floor() as i32);
                if let Some(o) = last.filter(|o| o.0 != c.0 && o.1 != c.1) {
                    let far = |q: Cell| (q.0 as f32 + 0.5 - p.0).hypot(q.1 as f32 + 0.5 - p.1);
                    line.insert(if far((o.0, c.1)) < far((c.0, o.1)) { (o.0, c.1) } else { (c.0, o.1) });
                }
                line.insert(c);
                last = Some(c);
            }
        }
        let patchy = matches!(style.pattern, Pattern::Patches | Pattern::Stepping);
        let mut borders: Vec<(Cell, usize)> = Vec::new();
        for (&c, &(k, dist)) in &laid {
            let (y, hw) = (level[k], hw(k));
            let salt = seed ^ 0xb10c;
            let rim = SIDES.iter().any(|s| !l.taken.contains(&(c.0 + s.0, c.1 + s.1)));
            let border = style.border.as_ref().filter(|_| rim && hw >= 1.4 && unit(hash2(c.0, c.1, seed ^ 0xed6e)) >= edges * 0.7);
            let ragged = (unit(hash2(c.0, c.1, seed ^ 0x51de)) - 0.5) * 0.5;
            let worn = match style.wear {
                None => (dist / hw - 0.55) / 0.45 + ragged,
                // (0 leaves none of it worn, 1 wears it all.)
                Some(w) if w <= 0.0 => 0.0,
                Some(w) => (dist / hw - (1.0 - 1.15 * w)) / 0.45 + 0.5 + ragged,
            };
            let state = if let Some(b) = border {
                borders.push((c, k));
                choose(&b.blocks, c.0, c.1, salt ^ 1, false)
            } else if style.pattern == Pattern::Stepping {
                if stones.contains(&c) { choose(&style.surface, c.0, c.1, salt, false) } else { choose(&style.sides, c.0, c.1, salt ^ 2, true) }
            } else if line.contains(&c) {
                choose(&style.middle, c.0, c.1, salt ^ 3, false)
            } else if style.pattern == Pattern::Boards {
                let row = (k as f32 * STEP).round() as i32;
                choose(&style.surface, row, 0, salt, false)
            } else if style.pattern == Pattern::Tiles && !style.surface.is_empty() {
                let turn = (c.0.div_euclid(2) + c.1.div_euclid(2)).rem_euclid(style.surface.len() as i32);
                style.surface[turn as usize].0.as_str()
            } else if !style.sides.is_empty() && worn > 0.5 {
                choose(&style.sides, c.0, c.1, salt ^ 2, patchy)
            } else {
                choose(&style.surface, c.0, c.1, salt, patchy)
            };
            let mut state = state.to_owned();
            let to = higher(c, &l);
            if up[k].is_some() || to.is_some() {
                let form = |form: &str| if style.own_steps { None } else { l.form(&state, form) };
                let slab = form("slab").or_else(|| Some(style.slab.clone()).filter(|s| !s.is_empty()));
                let stairs = to.filter(|_| up[k] == Some(true)).and_then(|to| Some((to, form("stairs").or_else(|| Some(style.stairs.clone()).filter(|s| !s.is_empty()))?)));
                let step = match (stairs, slab) {
                    (Some((to, stairs)), _) => format!("{stairs}[facing={},half=bottom,shape=straight,waterlogged=false]", facing(to)),
                    (None, Some(slab)) => slab_state(&slab, false),
                    _ => String::new(),
                };
                if !step.is_empty() {
                    l.put(c.0, y, c.1, step);
                    // A path block under it would turn to earth.
                    if state.ends_with("dirt_path") || state.is_empty() {
                        state = "minecraft:coarse_dirt".into();
                    }
                }
            }
            // Boards lie across the way, the logs of its border along it.
            let across = heading(course, k).0.abs() < heading(course, k).1.abs();
            l.put(c.0, y - 1, c.1, along(&state, across != border.is_some()));
        }
        super::cross::flights(&mut l, spec, course, &laid, &level, &up);
        if let Some(b) = &style.border {
            for &(c, k) in &borders {
                if !b.raised.is_empty() && !l.blocks.contains_key(&[c.0, level[k], c.1]) {
                    let s = if b.raised.ends_with("_slab") { slab_state(&b.raised, false) } else { b.raised.clone() };
                    l.put(c.0, level[k], c.1, s);
                }
            }
            if b.every > 0 && !b.post.is_empty() {
                let step = (b.every as f32 / STEP) as usize;
                for k in (step / 2..n).step_by(step.max(1)) {
                    for right in [false, true] {
                        let (h, hw) = (heading(course, k), hw(k));
                        let o = if right { hw - 0.5 } else { 0.5 - hw };
                        let p = (course[k].0 - h.1 * o, course[k].1 + h.0 * o);
                        let Some(&(c, _)) = borders.iter().min_by(|a, b| {
                            let q = |c: Cell| (c.0 as f32 + 0.5 - p.0).hypot(c.1 as f32 + 0.5 - p.1);
                            q(a.0).total_cmp(&q(b.0))
                        }) else { continue };
                        if (c.0 as f32 + 0.5 - p.0).hypot(c.1 as f32 + 0.5 - p.1) > 1.2 {
                            continue;
                        }
                        let y = block_top(l.tops[&c]);
                        for (i, s) in b.post.iter().enumerate() {
                            l.put(c.0, y + i as i32, c.1, if s.ends_with("_slab") { slab_state(s, false) } else { s.clone() });
                        }
                    }
                }
            }
        }

        let mut walk: HashMap<Cell, i16> = laid.iter().map(|(&c, &(k, _))| {
            let step = l.blocks.get(&[c.0, level[k], c.1]).is_some_and(|s| s.contains("type=bottom") || s.contains("half=bottom"));
            (c, (level[k] * 2 + step as i32) as i16)
        }).collect();
        bridge::build(&mut l, spec, plan, &columns, &way, &mut walk, &mut report);
        let cut = cross::build(&mut l, spec, plan, &way, &mut walk, &mut report);
        lamps(&mut l, spec, course, &half, &mut report);

        // Ground of its own spilt past its edges.
        if edges > 0.05 && !style.spill.is_empty() {
            for &(c, k, dist) in &columns {
                if l.taken.contains(&c) {
                    continue;
                }
                let over = dist - half(k, side_of(c, k) > 0.0);
                if over > 2.6 {
                    continue;
                }
                let much = noise(c.0 as f32, c.1 as f32, 3.0, seed ^ 0x5b11) + 0.35 * (unit(hash2(c.0, c.1, seed ^ 0x5b12)) - 0.5);
                if much < 1.0 - edges * 0.62 + over.max(0.0) * 0.11 {
                    continue;
                }
                if let Some(y) = l.free(c) {
                    let state = choose(&style.spill, c.0, c.1, seed ^ 0x5b13, true).to_owned();
                    l.put(c.0, y - 1, c.1, state);
                    l.clear.insert(c);
                }
            }
        }

        if decoration > 0.0 {
            props(&mut l, spec, course, &half, decoration, &mut report);
            plants(&mut l, spec, course, &half, decoration);
        }
        // Its bends, joined.
        let mut joined: HashMap<[i32; 3], String> = l.blocks.iter().filter(|(p, s)| crate::connect::joining(s) || SIDES.iter().any(|d| l.blocks.get(&[p[0] + d.0, p[1], p[2] + d.1]).is_some_and(|o| crate::connect::joining(o)))).map(|(p, s)| (*p, s.clone())).collect();
        crate::connect::connect(&mut joined);
        l.blocks.extend(joined);
        // The way itself, a piece for each chunk it goes through.
        let mut boxes: BTreeMap<(i32, i32), ([i32; 3], [i32; 3])> = BTreeMap::new();
        for p in l.blocks.keys() {
            let b = boxes.entry((p[0] >> 4, p[2] >> 4)).or_insert((*p, *p));
            *b = (std::array::from_fn(|a| b.0[a].min(p[a])), std::array::from_fn(|a| b.1[a].max(p[a])));
        }
        let mut pieces: Vec<Piece> = boxes.into_values().map(|(lo, hi)| piece(WAY, lo, hi)).collect();
        pieces.append(&mut l.pieces);
        let away: Vec<(usize, usize)> = there.beside.iter().copied().filter(|&(s, p)| {
            let b = &d.structures[s].pieces[p];
            // (What stands on land it moves would hang over it, or be in it.)
            (b.min[2]..=b.max[2]).any(|z| (b.min[0]..=b.max[0]).any(|x| l.taken.contains(&(x, z)) || l.tops.get(&(x, z)).is_some_and(|&t| l.ground.at(x, z).is_some_and(|(h, _)| block_top(t) != block_top(h)))))
        }).collect();
        (l.blocks, pieces, l.tops, l.bare, walk, away, cut)
    };
    let (blocks, pieces, tops, bare, walk, away, cut) = laid;
    if blocks.is_empty() {
        return PathReport::default();
    }

    // The land, tile by tile.
    let mut by_tile: HashMap<TilePos, Vec<(Cell, Option<f32>)>> = HashMap::new();
    for (&c, &h) in &tops {
        by_tile.entry(TilePos::containing(c.0, c.1)).or_default().push((c, Some(h)));
    }
    let trees: HashSet<Cell> = walk.keys().flat_map(|c| (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (c.0 + dx, c.1 + dz)))).chain(bare.iter().copied()).collect();
    for &c in &trees {
        by_tile.entry(TilePos::containing(c.0, c.1)).or_default().push((c, None));
    }
    let positions: Vec<TilePos> = by_tile.keys().copied().collect();
    let rect = positions.iter().map(|p| p.rect()).reduce(|a, b| a.union(&b)).unwrap_or(BlockRect::new(0, 0, 0, 0));
    let mut ground: Vec<(i32, i32, f32)> = {
        let mut g = Ground::new(world.dims[dim].ground());
        tops.keys().filter_map(|c| g.at(c.0, c.1).map(|h| (c.0, c.1, h.0))).collect()
    };
    ground.sort_by_key(|g| (g.0, g.1));
    // Where what a village sows on the ground it leaves wild makes way, and
    // up to what height: over the land the path moves, and where it sets a
    // block of its own.
    let mut cleared: HashMap<Cell, i32> = HashMap::new();
    for &(x, z, was) in &ground {
        let (was, now) = (block_top(was), block_top(tops[&(x, z)]));
        if was != now {
            cleared.insert((x, z), was.max(now) + 3);
        }
    }
    for p in blocks.keys() {
        cleared.entry((p[0], p[2])).or_insert(p[1] + 4);
    }
    // The water under what it raises, to know what its banks fill.
    let water: Vec<(i32, i32, i16)> = ground.iter().filter_map(|&(x, z, _)| {
        let w = world.dims[dim].ground().view(TilePos::containing(x, z))?.fluid.get(local_index(x, z));
        (w != NO_FLUID).then_some((x, z, w))
    }).collect();
    let mut took = Took::default();
    {
        let level = world.dims[dim].ground();
        let mut at: Vec<Cell> = trees.iter().copied().collect();
        at.sort_unstable();
        let mut views = HashMap::new();
        for c in at {
            let pos = TilePos::containing(c.0, c.1);
            if let Some(tile) = views.entry(pos).or_insert_with(|| level.view(pos)) {
                Took::plants_of(tile, c, bare.contains(&c), &mut took.plants, &mut took.stacked);
            }
        }
        took.trees = world.dims[dim].forest.trees().filter(|t| trees.contains(&(t.x, t.z))).map(|t| (t.x, t.z, t.object, t.layer, t.turn, t.mirror)).collect();
        took.trees.sort_unstable();
    }
    let forest = {
        let f = &world.dims[dim].forest;
        f.trees().any(|t| trees.contains(&(t.x, t.z))).then(|| {
            let mut f = (**f).clone();
            f.retain(|t| !trees.contains(&(t.x, t.z)));
            f
        })
    };
    let id = world.dims[dim].structures.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    let mut edit = history.edit(world, 0);
    let (lo, hi) = (edit.dim().min_y as f32, (edit.dim().max_y - 1) as f32);
    edit.par_tiles(positions, rect, false, |pos, _, tile| {
        for &(c, h) in &by_tile[&pos] {
            let i = local_index(c.0, c.1);
            if let Some(h) = h {
                let (was, new) = (tile.top.get(i), h.clamp(lo, hi));
                let fluid = tile.fluid.get(i);
                tile.top.set(i, new);
                if fluid != NO_FLUID && fluid as f32 > was + 0.3 {
                    if new + 0.3 >= fluid as f32 {
                        tile.fluid.set(i, NO_FLUID);
                    }
                } else if new < was {
                    crate::water::keep_dry(&mut tile.fluid, i, was, new);
                }
            } else {
                use crate::layer_stack::Kind;
                tile.objects.set(i, 0);
                tile.understory.set(i, 0);
                tile.stacked.clear_kind(i, Kind::Objects);
                tile.stacked.clear_kind(i, Kind::Understory);
                if bare.contains(&c) {
                    tile.cover.set(i, 0);
                    tile.stacked.clear_kind(i, Kind::Cover);
                }
            }
        }
        tile.compact();
    });
    if let Some(f) = forest {
        edit.set_forest(f);
    }
    let mut s = structure(id, &format!("{} path", if spec.style.name.is_empty() { "Custom" } else { &spec.style.name }), spec.seed, blocks);
    s.pieces = pieces;
    s.ground = ground;
    s.wet = water.into_iter().filter(|&(x, z, _)| edit.dim().ground().view(TilePos::containing(x, z)).is_some_and(|v| v.fluid.get(local_index(x, z)) == NO_FLUID)).collect();
    s.way = rows(walk.keys().copied());
    took.left = {
        let mut g = Ground::new(edit.dim().ground());
        s.ground.iter().map(|&(x, z, h)| g.at(x, z).map_or(h, |g| g.0)).collect()
    };
    let walked: Vec<i16> = s.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))).map(|c| walk.get(&c).copied().unwrap_or(0)).collect();
    dress(&mut s);
    let list = edit.structures_mut();
    cut.apply(list, &mut took);
    let mut gone: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (s, p) in away {
        gone.entry(s).or_default().push(p);
    }
    for (n, pieces) in gone {
        let mut old = (*list[n]).clone();
        let boxes: Vec<Piece> = pieces.iter().map(|&p| old.pieces[p].clone()).collect();
        for sec in &mut old.sections {
            let at = Section { pos: sec.pos, blocks: Vec::new() };
            sec.blocks.retain(|b| {
                let q = at.block(b.0);
                !boxes.iter().any(|p| (0..3).all(|a| (p.min[a]..=p.max[a]).contains(&q[a])))
            });
        }
        old.pieces.retain(|p| !boxes.contains(p));
        old.finish();
        took.lend(&list[n], &old);
        list[n] = Arc::new(old);
    }
    for old in list.iter_mut().filter(|o| !o.wild.is_empty()) {
        if let Some(kept) = old.without_sown(&cleared) {
            took.lend(old, &kept);
            *old = Arc::new(kept);
        }
    }
    let mut spec = spec.clone();
    Works::keep(&mut spec.works.kept, spec.works.bridge, &plan.spans);
    spec.works.kept.truncate(plan.spans.len());
    s.laid = Some(Box::new(Laid { points: plan.points.clone(), spec, walk: walked, took }));
    list.push(Arc::new(s));
    report.id = id;
    report
}

/// The structure of `blocks`.
fn structure(id: u32, name: &str, seed: u64, blocks: BTreeMap<[i32; 3], String>) -> Structure {
    let mut palette: Vec<String> = Vec::new();
    let mut numbers: HashMap<String, u16> = HashMap::new();
    let mut sections: BTreeMap<[i32; 3], Vec<(u16, u16)>> = BTreeMap::new();
    for ([x, y, z], state) in blocks {
        let k = *numbers.entry(state).or_insert_with_key(|s| {
            palette.push(s.clone());
            palette.len() as u16 - 1
        });
        sections.entry([x >> 4, y >> 4, z >> 4]).or_default().push((Section::index(x, y, z), k));
    }
    let sections = sections
        .into_iter()
        .map(|(pos, mut blocks)| {
            blocks.sort_unstable();
            Section { pos, blocks }
        })
        .collect();
    let mut s = Structure {
        id,
        name: name.into(),
        kind: String::new(),
        seed,
        palette,
        sections,
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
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
        way: Vec::new(), link: None, wet: Vec::new(), laid: None,
    };
    s.finish();
    s
}

type Half<'a> = &'a dyn Fn(usize, bool) -> f32;

/// The column `over` blocks past the way's edge at point `k`.
fn aside(course: &[(f32, f32)], half: Half, k: usize, right: bool, over: f32) -> Cell {
    let h = heading(course, k);
    let o = (half(k, right) + over) * if right { 1.0 } else { -1.0 };
    ((course[k].0 - h.1 * o).floor() as i32, (course[k].1 + h.0 * o).floor() as i32)
}

/// Towards the way from beside it at point `k`, along an axis, and whether
/// the way runs along x there.
fn axes(course: &[(f32, f32)], k: usize, right: bool) -> ((i32, i32), bool) {
    let h = heading(course, k);
    let s = if right { -1 } else { 1 };
    if h.0.abs() >= h.1.abs() { ((0, s * h.0.signum() as i32), true) } else { ((-s * h.1.signum() as i32, 0), false) }
}

fn lamps(l: &mut Layer, spec: &PathSpec, course: &[(f32, f32)], half: Half, report: &mut PathReport) {
    let Some(lamp) = spec.style.lamp.as_ref().filter(|_| spec.lamps > 0) else { return };
    let mut right = spec.seed & 1 == 0;
    let step = ((spec.lamps as f32 / STEP) as usize).max(8);
    for k in (step / 2..course.len()).step_by(step) {
        for over in [1.5, 2.1, 2.8] {
            let c = aside(course, half, k, right, over);
            let Some(y) = l.open(c) else { continue };
            let (to, _) = axes(course, k, right);
            let state = |s: &str| if s.ends_with("_slab") { slab_state(s, false) } else { s.to_owned() };
            for (i, s) in lamp.post.iter().enumerate() {
                l.put(c.0, y + i as i32, c.1, state(s));
            }
            let top = y + lamp.post.len() as i32;
            match lamp.kind {
                LampKind::Post => {
                    l.put(c.0, top, c.1, lamp.light.clone());
                    l.put(c.0, top + 1, c.1, state(&lamp.cap));
                }
                LampKind::Arm => {
                    l.put(c.0, top, c.1, lamp.arm.clone());
                    l.put(c.0 + to.0, top, c.1 + to.1, lamp.arm.clone());
                    let hung = if lamp.light.ends_with("lantern") && !lamp.light.ends_with("sea_lantern") { format!("{}[hanging=true,waterlogged=false]", lamp.light) } else { lamp.light.clone() };
                    l.put(c.0 + to.0, top - 1, c.1 + to.1, hung);
                }
            }
            l.beside(&[c]);
            report.lamps += 1;
            right = !right;
            break;
        }
    }
}

/// What stands beside the way, one thing after another on each side.
fn props(l: &mut Layer, spec: &PathSpec, course: &[(f32, f32)], half: Half, much: f32, report: &mut PathReport) {
    let style = &spec.style;
    if style.props.is_empty() {
        return;
    }
    for right in [false, true] {
        let mut r = Rng::new(spec.seed ^ if right { 0x2b } else { 0x1a });
        let gap = 27.0 - 17.0 * much;
        let mut s = r.between(2.0, gap);
        let mut last = usize::MAX;
        while ((s / STEP) as usize) < course.len() {
            let k = (s / STEP) as usize;
            let mut i = r.weighted(style.props.iter().map(|p| p.weight)).unwrap_or(0);
            if i == last {
                i = r.weighted(style.props.iter().map(|p| p.weight)).unwrap_or(0);
            }
            last = i;
            let prop = &style.props[i];
            let over = match prop.kind {
                PropKind::Fence | PropKind::Hedge | PropKind::Bench => r.between(1.5, 1.9),
                PropKind::Boulder | PropKind::Bush => r.between(2.0, 4.5),
                _ => r.between(1.6, 2.8),
            };
            let (to, along_x) = axes(course, k, right);
            // A little further where it does not fit.
            for more in [0.0, 0.7, 1.5] {
                let c = aside(course, half, k, right, over + more);
                if set(l, prop, c, to, along_x, &mut r) {
                    report.beside += 1;
                    break;
                }
            }
            s += gap * r.between(0.45, 1.55);
        }
    }
}

/// Set `prop` down at `c`, the way lying towards `to`: whether it fits.
fn set(l: &mut Layer, prop: &Prop, c: Cell, to: (i32, i32), along_x: bool, r: &mut Rng) -> bool {
    if prop.kind != PropKind::Object && prop.of.iter().all(String::is_empty) {
        return false;
    }
    let ax = if along_x { (1, 0) } else { (0, 1) };
    let line = |from: i32, to: i32| -> Vec<Cell> { (from..to).map(|i| (c.0 + ax.0 * i, c.1 + ax.1 * i)).collect() };
    match prop.kind {
        PropKind::Boulder => {
            let radius = if r.float() < 0.45 { r.between(0.6, 1.0) } else { r.between(1.1, 1.9) };
            let (ox, oz) = (r.between(0.1, 0.9), r.between(0.1, 0.9));
            let mut cells = Vec::new();
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let q = (((dx as f32 + 0.5 - ox) / radius).powi(2) + ((dz as f32 + 0.5 - oz) / (radius * 0.85)).powi(2)).sqrt();
                    if q < 1.0 {
                        cells.push(((c.0 + dx, c.1 + dz), (1.0 - q * q).sqrt() * radius * 0.95 + r.between(-0.2, 0.2)));
                    }
                }
            }
            if cells.is_empty() {
                cells.push((c, 0.9));
            }
            let at: Vec<Cell> = cells.iter().map(|e| e.0).collect();
            let Some(floors) = l.free_all(&at, 1) else { return false };
            let base = *floors.iter().min().expect("a column");
            let mains = r.next();
            for (&(q, h), &f) in cells.iter().zip(&floors) {
                let halves = (((base - f) as f32 + h) * 2.0).round() as i32;
                let of = |y: i32| prop.of[if hash3(q.0 >> 1, y, q.1 >> 1, mains) % 10 < 6 { 0 } else { hash3(q.0, y, q.1, mains) as usize % prop.of.len() }].clone();
                // Its foot in the ground.
                l.put(q.0, f - 1, q.1, of(f - 1));
                for y in 0..halves / 2 {
                    l.put(q.0, f + y, q.1, of(f + y));
                }
                if halves > 0 && halves % 2 == 1 && let Some(slab) = l.form(&of(f + halves / 2), "slab") {
                    l.put(q.0, f + halves / 2, q.1, slab_state(&slab, false));
                }
            }
            l.beside(&at);
        }
        PropKind::Pile => {
            let what = r.pick(&prop.of).to_owned();
            let bale = what.ends_with("hay_block");
            let len = if bale { 1 + r.below(2) as i32 } else { 2 + r.below(2) as i32 };
            let mut cells = line(0, len);
            cells.extend(line(0, len).iter().map(|q| (q.0 - to.0, q.1 - to.1)));
            let Some(f) = l.free_all(&cells, 0) else { return false };
            let state = along(&what, along_x);
            for q in &cells {
                l.put(q.0, f[0], q.1, state.clone());
            }
            if r.float() < 0.65 {
                let row = if r.float() < 0.5 { 0 } else { len as usize };
                for q in &cells[row..row + len as usize] {
                    l.put(q.0, f[0] + 1, q.1, state.clone());
                }
            }
            l.beside(&cells);
        }
        PropKind::Stump => {
            let Some(f) = l.open(c) else { return false };
            let what = r.pick(&prop.of).to_owned();
            let tall = 1 + (r.float() < 0.25) as i32;
            for y in 0..tall {
                l.put(c.0, f + y, c.1, along(&what, along_x).replace("axis=x", "axis=y").replace("axis=z", "axis=y"));
            }
            if !prop.top.is_empty() && r.float() < 0.5 {
                let top = r.pick(&prop.top).to_owned();
                l.put(c.0, f + tall, c.1, top);
            }
            l.beside(&[c]);
        }
        PropKind::Bush => {
            let what = kept(r.pick(&prop.of));
            let mut cells = vec![c];
            for _ in 0..r.below(5) {
                let from = cells[r.below(cells.len())];
                let s = SIDES[r.below(4)];
                let q = (from.0 + s.0, from.1 + s.1);
                if !cells.contains(&q) {
                    cells.push(q);
                }
            }
            cells.retain(|&q| l.open(q).is_some());
            let Some(f) = l.free_all(&cells, 1).filter(|f| !f.is_empty()) else { return false };
            for (i, (q, &f)) in cells.iter().zip(&f).enumerate() {
                l.put(q.0, f, q.1, what.clone());
                if i == 0 && cells.len() > 2 {
                    l.put(q.0, f + 1, q.1, what.clone());
                }
            }
            l.beside(&cells);
        }
        PropKind::Fence => {
            let what = r.pick(&prop.of).to_owned();
            let cells = line(0, 3 + r.below(3) as i32);
            // On one level: a length of it a block higher would stand alone.
            let Some(f) = l.free_all(&cells, 0) else { return false };
            for (q, &f) in cells.iter().zip(&f) {
                l.put(q.0, f, q.1, what.clone());
            }
            l.beside(&cells);
        }
        PropKind::Wall => {
            let cells = line(0, 2 + r.below(4) as i32);
            let Some(f) = l.free_all(&cells, 1) else { return false };
            let high = r.below(cells.len());
            for (i, (q, &f)) in cells.iter().zip(&f).enumerate() {
                l.put(q.0, f, q.1, r.pick(&prop.of).to_owned());
                if i == high {
                    l.put(q.0, f + 1, q.1, prop.of[0].clone());
                }
            }
            l.beside(&cells);
        }
        PropKind::Bench => {
            let cells = line(-1, 3);
            let Some(f) = l.free_all(&cells, 0) else { return false };
            let what = r.pick(&prop.of).to_owned();
            for q in &cells[1..3] {
                l.put(q.0, f[0], q.1, format!("{what}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-to.0, -to.1))));
            }
            if let Some(t) = prop.top.first().filter(|t| !t.is_empty()) {
                for (q, out) in [(cells[0], (-ax.0, -ax.1)), (cells[3], ax)] {
                    l.put(q.0, f[0], q.1, format!("{t}[facing={},half=bottom,open=true,powered=false,waterlogged=false]", facing(out)));
                }
            }
            l.beside(&cells);
        }
        PropKind::Crates => {
            let mut cells = vec![c];
            if r.float() < 0.7 {
                cells.push((c.0 + ax.0, c.1 + ax.1));
            }
            if r.float() < 0.4 {
                cells.push((c.0 - to.0, c.1 - to.1));
            }
            let Some(f) = l.free_all(&cells, 0) else { return false };
            for (i, q) in cells.iter().enumerate() {
                l.put(q.0, f[0], q.1, r.pick(&prop.of).to_owned());
                if i == 0 && cells.len() > 1 && r.float() < 0.4 {
                    l.put(q.0, f[0] + 1, q.1, prop.of[0].clone());
                }
            }
            l.beside(&cells);
        }
        PropKind::Hedge => {
            let what = kept(r.pick(&prop.of));
            let cells = line(0, 3 + r.below(4) as i32);
            let Some(f) = l.free_all(&cells, 1) else { return false };
            for (q, &f) in cells.iter().zip(&f) {
                l.put(q.0, f, q.1, what.clone());
            }
            l.beside(&cells);
        }
        PropKind::Stack => {
            let Some(f) = l.open(c) else { return false };
            for (i, s) in prop.of.iter().enumerate() {
                l.put(c.0, f + i as i32, c.1, if s.ends_with("_slab") { slab_state(s, false) } else { kept(s) });
            }
            l.beside(&[c]);
        }
        PropKind::Object => {
            let Some(o) = &prop.object else { return false };
            return object(l, o, c, to);
        }
    }
    true
}

/// Set an object of the user's down by the way at `c`: its south, the front
/// of what is built in the game, turned to the way (`to`).
fn object(l: &mut Layer, def: &ObjectDef, c: Cell, to: (i32, i32)) -> bool {
    let turn = match to {
        (0, 1) => 0,
        (-1, 0) => 1,
        (0, -1) => 2,
        _ => 3,
    };
    let [w, h, d] = def.size.map(|s| s as i32);
    let mut at = Placement { layer: 0, object: 0, x: c.0, y: 0, z: c.1, turn, mirror: false, under: false };
    let blocks: Vec<((i32, i32, i32), u16)> = (0..h)
        .flat_map(|y| (0..d).flat_map(move |z| (0..w).map(move |x| (x, y, z))))
        .filter_map(|(x, y, z)| Some((at.world(def, x, y, z), def.at(x as usize, y as usize, z as usize))).filter(|b| b.1 != 0))
        .collect();
    // Moved back so that its nearest column stands at `c`, whatever its
    // depth.
    let near = blocks.iter().map(|b| (b.0.0 - c.0) * to.0 + (b.0.2 - c.1) * to.1).max().unwrap_or(0);
    let (dx, dz) = (-to.0 * near, -to.1 * near);
    // Its lowest block over the ground in each column.
    let mut feet: BTreeMap<Cell, i32> = BTreeMap::new();
    for &((x, y, z), _) in blocks.iter().filter(|b| b.0.1 >= 0) {
        let f = feet.entry((x + dx, z + dz)).or_insert(y);
        *f = (*f).min(y);
    }
    if feet.is_empty() {
        return false;
    }
    let stands: Vec<Cell> = feet.iter().filter(|f| *f.1 == 0).map(|f| *f.0).collect();
    let stands = if stands.is_empty() { feet.keys().copied().collect() } else { stands };
    let Some(floors) = l.free_all(&stands, 1) else { return false };
    let base = *floors.iter().min().expect("a column");
    // What it holds over the land clears it.
    for (&q, &over) in &feet {
        if !l.open(q).is_some_and(|f| f <= base + over.max(1)) {
            return false;
        }
    }
    at.y = base;
    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for &((x, y, z), k) in &blocks {
        let p = [x + dx, base + y, z + dz];
        l.put(p[0], p[1], p[2], at.state(&def.palette[k as usize]));
        (lo, hi) = (std::array::from_fn(|a| lo[a].min(p[a])), std::array::from_fn(|a| hi[a].max(p[a])));
    }
    for &q in feet.keys() {
        l.taken.insert(q);
        l.bare.insert(q);
    }
    l.pieces.push(piece(BESIDE, lo, hi));
    true
}

/// Plants beside the way, in clumps of a kind.
fn plants(l: &mut Layer, spec: &PathSpec, course: &[(f32, f32)], half: Half, much: f32) {
    let style = &spec.style;
    if style.plants.is_empty() {
        return;
    }
    for right in [false, true] {
        let mut r = Rng::new(spec.seed ^ if right { 0x9b } else { 0x8a });
        let gap = 7.0 - 5.2 * much;
        let mut s = r.between(0.0, gap);
        while ((s / STEP) as usize) < course.len() {
            let k = (s / STEP) as usize;
            s += gap * r.between(0.4, 1.6);
            let Some(i) = r.weighted(style.plants.iter().map(|p| p.1)) else { continue };
            let what = style.plants[i].0.clone();
            if what.is_empty() {
                continue;
            }
            let over = 0.6 + 4.2 * r.float().powf(1.6);
            for _ in 0..2 + r.below(5) {
                let c = aside(course, half, k, right, over);
                let c = (c.0 + r.between(-2.2, 2.2).round() as i32, c.1 + r.between(-2.2, 2.2).round() as i32);
                let Some(y) = l.free(c) else { continue };
                if !style.plants_anywhere && !l.soil(c) {
                    continue;
                }
                if is_tall(name_of(&what)) {
                    l.put(c.0, y, c.1, format!("{what}[half=lower]"));
                    l.put(c.0, y + 1, c.1, format!("{what}[half=upper]"));
                } else {
                    l.put(c.0, y, c.1, what.clone());
                }
                l.beside(&[c]);
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::style::{style, styles};
    use super::*;
    use crate::tile::Tile;
    use crate::world::{DimensionKind, WorldMeta};

    /// 3 × 2 tiles of grass: flat at 70 in the west, a hill rising to 100 in
    /// the middle, a lake (water at 64 over a bed at 56) from x = 300 to 330.
    pub fn land() -> World {
        let mut world = World::new(WorldMeta::default());
        let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
        let grass = world.registry.terrain_by_name("Grass").expect("grass").0;
        for tz in 0..2 {
            for tx in 0..3 {
                let mut tile = Tile::ground(70.0, grass, NO_FLUID);
                for z in 0..128 {
                    for x in 0..128 {
                        let (bx, bz) = (tx * 128 + x, tz * 128 + z);
                        let i = local_index(bx, bz);
                        tile.top.set(i, snap_height(70.0 + (30.0 - (bx - 170).abs() as f32 * 0.45).max(0.0) + (noise(bx as f32, bz as f32, 14.0, 3) - 0.5) * 2.0));
                        if (300..330).contains(&bx) {
                            tile.top.set(i, 56.0);
                            tile.fluid.set(i, 64);
                        }
                    }
                }
                dim.ground_mut().insert(TilePos::new(tx, tz), tile);
            }
        }
        world.dims = vec![dim];
        world
    }

    pub fn spec(id: &str) -> PathSpec {
        PathSpec { style: style(id).expect("a style").resolved(&|_| true), width: 3.0, curve: CurveKind::Smooth, edges: 0.7, decoration: 1.0, lamps: 16, bridges: true, avoid_trees: false, banks: 5.0, grade: 0.35, seed: 7, works: Default::default() }
    }

    pub fn lay(world: &mut World, points: &[(f32, f32)], spec: &PathSpec) -> (PathPlan, PathReport) {
        lay_points(world, &points.iter().map(|&p| PathPoint::new(p)).collect::<Vec<_>>(), spec)
    }

    pub fn lay_points(world: &mut World, points: &[PathPoint], spec: &PathSpec) -> (PathPlan, PathReport) {
        let plan = plan_path(world, 0, points, spec);
        let mut history = History::new(10);
        history.begin("Path", 0);
        let report = build_path(&mut history, world, 0, &plan, spec, &|_| true, &|_| {});
        history.commit();
        (plan, report)
    }

    pub fn blocks(world: &World) -> HashMap<[i32; 3], String> {
        let mut out = HashMap::new();
        for s in &world.dims[0].structures {
            for sec in &s.sections {
                for &(i, k) in &sec.blocks {
                    out.insert(sec.block(i), s.palette[k as usize].clone());
                }
            }
        }
        out
    }

    /// A path crosses a river of the River tool on a bridge: the river still
    /// runs under it, and the way over it has a deck.
    #[test]
    fn a_path_bridges_a_river_of_the_tool() {
        use crate::hydro::tool;
        let mut world = land();
        let found: Vec<(f32, f32)> = (0..216).map(|k| (90.0 + (k as f32 / 30.0).sin() * 6.0, 20.0 + k as f32)).collect();
        let course = tool::Course { pins: vec![0, 215], found: found.clone(), pond: true, ..Default::default() };
        let net = tool::plan(world.dims[0].ground(), &course, 40.0, &tool::Settings { source: 8.0, width: 14.0, ..Default::default() }, &|| false).expect("a river");
        let mut history = History::new(10);
        history.begin("River", 0);
        tool::build(&mut history.edit(&mut world, 0), &net, vec![found[0], found[215]], false, serde_json::Value::Null, &tool::Paint { water: true, ..Default::default() }).expect("dug");
        history.commit();
        let water = |w: &World| -> Vec<(i32, i32, i16)> {
            let l = w.dims[0].ground();
            (0..256)
                .flat_map(|z| (40..140).map(move |x| (x, z)))
                .filter_map(|(x, z)| {
                    let f = l.view(TilePos::containing(x, z)).unwrap().fluid.get(local_index(x, z));
                    (f != NO_FLUID).then_some((x, z, f))
                })
                .collect()
        };
        let before = water(&world);
        assert!(before.len() > 800, "{} columns of water", before.len());
        let (_, report) = lay(&mut world, &[(30.0, 130.0), (150.0, 130.0)], &spec("country"));
        // Its water is as it was, but at the very edge, where the bridge sets
        // foot on the bank: it still runs under it, no narrower than half.
        let after = water(&world);
        assert!(after.iter().all(|c| before.contains(c)), "no water where there was none, nor higher");
        let lost: Vec<_> = before.iter().filter(|c| !after.contains(c)).collect();
        assert!(lost.len() < 60 && lost.iter().all(|c| (118..=142).contains(&c.1)), "{} columns filled: {lost:?}", lost.len());
        let across = |w: &[(i32, i32, i16)], z: i32| w.iter().filter(|c| c.1 == z).count();
        for z in 110..150 {
            assert!(across(&after, z) * 2 > across(&before, z), "{} of {} left at {z}", across(&after, z), across(&before, z));
        }
        assert!(report.deck >= 12, "{report:?}");
        let blocks = blocks(&world);
        let over = before.iter().filter(|(x, z, f)| (*f as i32..*f as i32 + 5).any(|y| blocks.contains_key(&[*x, y, *z]))).count();
        assert!(over >= 12, "{over} columns of water bridged");
    }

    pub const ROUTE: [(f32, f32); 4] = [(20.0, 60.0), (120.0, 90.0), (230.0, 50.0), (370.0, 100.0)];

    /// Every style is laid over a hill and a lake; no block floats, nothing
    /// stands on the way nor in the water, and it is walked end to end
    /// without a jump. It keeps which columns are its way.
    #[test]
    fn every_style_sits_on_the_land() {
        for st in styles() {
            let mut w = land();
            let mut sp = spec(&st.id);
            sp.edges = st.edges;
            sp.width = st.width;
            let (plan, r) = lay(&mut w, &ROUTE, &sp);
            assert!(r.columns > 700 && r.deck > 60 && r.beside > 5, "{}: {r:?}", st.id);
            assert_eq!(w.dims[0].structures[0].way.iter().map(|row| row[2] as usize).sum::<usize>(), r.columns, "{}: its way", st.id);
            let b = blocks(&w);
            let mut g = Ground::new(w.dims[0].ground());
            super::super::object_tests::nothing_floats(&w, &st.id);
            for p in b.keys() {
                let (_, water) = g.at(p[0], p[2]).expect("land");
                assert!(water.is_none() || (290..340).contains(&p[0]), "{}", st.id);
            }
            // Down its middle: the height one stands at.
            let stand = |x: i32, z: i32, near: f32| -> Option<f32> {
                let h = |y: i32| match b.get(&[x, y, z]) {
                    Some(s) if s.contains("type=bottom") || s.contains("_stairs") => Some(y as f32 + 0.5),
                    Some(_) => Some(y as f32 + 1.0),
                    None => None,
                };
                (near as i32 - 3..near as i32 + 2).rev().find_map(h)
            };
            let mut last: Option<f32> = None;
            for (k, &(x, z)) in plan.road.course.iter().enumerate() {
                let Some(y) = stand(x.floor() as i32, z.floor() as i32, plan.road.profile[k]) else {
                    last = None;
                    continue;
                };
                if let Some(l) = last {
                    assert!((y - l).abs() <= 1.0, "{}: from {l} to {y} at {x}, {z}", st.id);
                }
                last = Some(y);
            }
        }
    }

    #[test]
    fn the_same_seed_lays_the_same_path() {
        let (mut a, mut b, mut c) = (land(), land(), land());
        lay(&mut a, &ROUTE, &spec("country"));
        lay(&mut b, &ROUTE, &spec("country"));
        assert_eq!(a.dims[0].structures, b.dims[0].structures);
        lay(&mut c, &ROUTE, &PathSpec { seed: 8, ..spec("country") });
        assert_ne!(a.dims[0].structures[0].sections, c.dims[0].structures[0].sections);
    }

    /// Clean edges are as wide as they say, along the axes and across.
    #[test]
    fn clean_edges_are_straight() {
        for width in 1..=9 {
            let mut w = land();
            let mut s = PathSpec { edges: 0.0, decoration: 0.0, lamps: 0, width: width as f32, curve: CurveKind::Straight, ..spec("town") };
            s.style.border = None;
            lay(&mut w, &[(10.0, 60.0), (60.0, 60.0)], &s);
            let b = blocks(&w);
            for x in 12..58 {
                let n = b.keys().filter(|p| p[0] == x).map(|p| p[2]).collect::<HashSet<_>>().len();
                assert_eq!(n, width, "at {x}");
            }
        }
    }

    /// Points as wide as each says.
    fn wide(points: &[((f32, f32), f32)]) -> Vec<PathPoint> {
        points.iter().map(|&(p, w)| PathPoint { width: Some(w), ..PathPoint::new(p) }).collect()
    }

    /// From any width to any other, on the straight: as wide as each point
    /// says at both ends, wider or narrower all the way between, without a
    /// hole, and neither side ever steps back.
    #[test]
    fn a_path_goes_from_one_width_to_another() {
        for curve in CurveKind::ALL {
            for (from, to) in (1..=9).flat_map(|a| (1..=9).map(move |b| (a, b))) {
                let mut w = land();
                let mut s = PathSpec { edges: 0.0, decoration: 0.0, lamps: 0, width: 3.0, curve, ..spec("town") };
                s.style.border = None;
                lay_points(&mut w, &wide(&[((10.0, 60.2), from as f32), ((60.0, 60.2), to as f32)]), &s);
                let mut rows: BTreeMap<i32, BTreeSet<i32>> = BTreeMap::new();
                for p in blocks(&w).keys() {
                    rows.entry(p[0]).or_default().insert(p[2]);
                }
                let sides: Vec<(i32, i32)> = (12..58).map(|x| (*rows[&x].first().unwrap(), *rows[&x].last().unwrap())).collect();
                for (x, &(a, b)) in (12..58).zip(&sides) {
                    assert_eq!(rows[&x].len() as i32, b - a + 1, "{curve:?}, {from} to {to}: a hole at {x}");
                }
                let width = |k: usize| sides[k].1 - sides[k].0 + 1;
                assert_eq!((width(0), width(45)), (from, to), "{curve:?}");
                let way = (to - from).signum();
                for (k, w) in sides.windows(2).enumerate() {
                    let (a, b) = ((w[0].0 - w[1].0) * way, (w[1].1 - w[0].1) * way);
                    assert!(a >= 0 && b >= 0 && (way != 0 || w[0] == w[1]), "{curve:?}, {from} to {to}: aside at {}", 12 + k);
                }
            }
        }
    }

    /// Points given the width the path has anyway change nothing.
    #[test]
    fn the_same_width_said_twice_is_the_same_path() {
        for id in ["country", "town", "royal"] {
            let (mut a, mut b) = (land(), land());
            lay(&mut a, &ROUTE, &spec(id));
            lay_points(&mut b, &wide(&ROUTE.map(|p| (p, 3.0))), &spec(id));
            // (It keeps the points as they were given.)
            let laid = |w: &World| crate::structures::Structure { laid: None, ..(*w.dims[0].structures[0]).clone() };
            assert_eq!(laid(&a), laid(&b), "{id}");
        }
    }

    /// Every block of the way is there, over the hill, the bridge and round
    /// a sharp bend, however its width changes; the bridge has its rails.
    #[test]
    fn a_path_of_many_widths_is_whole() {
        let bend = [((30.0, 30.0), 2.0), ((90.0, 40.0), 9.0), ((40.0, 70.0), 3.0)];
        let over = [(ROUTE[0], 2.0), (ROUTE[1], 9.0), (ROUTE[2], 3.0), ((315.0, 80.0), 9.0), (ROUTE[3], 2.0)];
        for points in [&bend[..], &over[..]] {
            for (id, curve) in [("town", CurveKind::Smooth), ("town", CurveKind::Straight), ("royal", CurveKind::RightAngles), ("country", CurveKind::Smooth)] {
                let mut w = land();
                let s = PathSpec { edges: 0.0, curve, avoid_trees: false, ..spec(id) };
                let (plan, r) = lay_points(&mut w, &wide(points), &s);
                // (A column whose middle is on the way is on it: one is at
                // most 0.71 blocks from any place of its own.)
                assert_eq!(r.deck > 0, points.len() == 5);
                let road = &plan.road;
                assert_eq!(road.widths.len(), road.course.len());
                assert!(road.widths.windows(2).all(|w| (w[1] - w[0]).abs() < 0.5), "no jump");
                for (p, &k) in points.iter().zip(&plan.stops) {
                    // (Narrower by its bridge, which has one width.)
                    let near = plan.spans.iter().any(|s| k + 24 > s.from && k < s.to + 24);
                    assert!(if near { road.widths[k] <= p.1 } else { road.widths[k] == p.1 }, "{} for {}", road.widths[k], p.1);
                }
                let b = blocks(&w);
                let columns: HashSet<Cell> = b.keys().map(|p| (p[0], p[2])).collect();
                let mut ground = Ground::new(w.dims[0].ground());
                for (k, &(x, z)) in road.course.iter().enumerate() {
                    let (h, hw) = (heading(&road.course, k), road.half(k, 3.0) - 0.72);
                    for i in -10..=10 {
                        let o = hw * i as f32 / 10.0;
                        let c = ((x - h.1 * o).floor() as i32, (z + h.0 * o).floor() as i32);
                        if k < 2 || k + 2 >= road.course.len() {
                            continue;
                        }
                        assert!(columns.contains(&c), "{id} {curve:?}: a hole at {c:?}, {o} aside of {k}");
                        if ground.at(c.0, c.1).is_some_and(|g| g.1.is_some()) {
                            for d in SIDES {
                                let o = (c.0 + d.0, c.1 + d.1);
                                assert!(columns.contains(&o) || ground.at(o.0, o.1).is_some_and(|g| g.1.is_none()), "{id} {curve:?}: no rail by {c:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// A path over another joins it: the older one's way stays whole, and
    /// what stood beside it in the way goes.
    #[test]
    fn a_path_joins_the_one_it_crosses() {
        let mut w = land();
        lay(&mut w, &[(10.0, 60.0), (100.0, 60.0)], &spec("country"));
        let way = |w: &World| -> usize { w.dims[0].structures[0].tops().len() };
        let before = way(&w);
        lay(&mut w, &[(50.0, 20.0), (50.0, 110.0)], &spec("town"));
        assert_eq!(w.dims[0].structures.len(), 2);
        let (a, b) = (&w.dims[0].structures[0], &w.dims[0].structures[1]);
        let (a, b): (HashSet<Cell>, HashSet<Cell>) = (a.tops().into_keys().collect(), b.tops().into_keys().collect());
        assert!(a.is_disjoint(&b), "{:?}", a.intersection(&b).take(5).collect::<Vec<_>>());
        assert!(way(&w) + 40 > before);
    }

    /// A path runs through what a village sows on the ground it leaves wild
    /// as it would over bare land, and leaves none of it on the way; a lane
    /// of the village still stops it.
    #[test]
    fn a_path_runs_through_what_a_village_sows() {
        use crate::settlements::{Item, structure_of};
        let (mut bare, mut sown) = (land(), land());
        let mut blocks: Vec<([i32; 3], &str)> = Vec::new();
        {
            let mut g = Ground::new(sown.dims[0].ground());
            for z in 30..90 {
                for x in 20..50 {
                    let y = block_top(g.at(x, z).expect("land").0);
                    blocks.push(([x, y - 1, z], if x == 45 { "minecraft:gravel" } else { "minecraft:coarse_dirt" }));
                    if x != 45 {
                        blocks.push(([x, y, z], "minecraft:tall_grass[half=lower]"));
                        blocks.push(([x, y + 1, z], "minecraft:tall_grass[half=upper]"));
                    }
                }
            }
        }
        let mut village = structure_of(1, "Village", Item::Village(1), &blocks);
        village.wild = (30..90).flat_map(|z| [[20, z, 25], [46, z, 4]]).collect();
        sown.dims[0].structures.push(Arc::new(village));
        let s = PathSpec { edges: 0.0, decoration: 0.0, lamps: 0, ..spec("town") };
        let route = [(10.0, 60.0), (60.0, 60.0)];
        lay(&mut bare, &route, &s);
        lay(&mut sown, &route, &s);
        let ways = |w: &World| -> HashSet<Cell> { w.dims[0].structures.last().expect("the path").tops().into_keys().collect() };
        let (over, through) = (ways(&bare), ways(&sown));
        assert!(over.len() > 100, "{} columns of path", over.len());
        assert_eq!(over.iter().filter(|c| c.0 != 45).collect::<HashSet<_>>(), through.iter().collect::<HashSet<_>>());
        // The rest of the village stays: its lane whole, its grass beside.
        let left = sown.dims[0].structures[0].tops();
        assert!(through.iter().all(|c| !left.contains_key(c)), "something of the village's on the way");
        assert_eq!(left.keys().filter(|c| c.0 == 45).count(), 60);
        assert!(left.len() > 1000, "{} columns of the village left", left.len());
    }

    /// A village that levelled its land, taken away from under a path laid
    /// over it since: the path stays as it is, and the land it lies on; the
    /// rest of that land is given back. Both gone, whichever went first, the
    /// land is as it was before them.
    #[test]
    fn a_path_keeps_the_land_it_lies_on() {
        use crate::settlements::{Item, structure_of};
        use crate::structures::{heights_before, set_heights, take_away};
        let all = |w: &World| -> HashMap<Cell, f32> {
            let tile = w.dims[0].ground().view(TilePos::new(0, 0)).expect("land");
            (0..128).flat_map(|z| (0..128).map(move |x| (x, z))).map(|c| (c, tile.top.get(local_index(c.0, c.1)))).collect()
        };
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let was = all(&land());
        let levelled: HashMap<Cell, i32> = (30..90).flat_map(|z| (40..80).map(move |x| ((x, z), 75))).collect();
        for first in [0, 1] {
            let mut w = land();
            let mut history = History::new(10);
            history.begin("Village", 0);
            {
                let mut edit = history.edit(&mut w, 0);
                let mut village = structure_of(1, "Village", Item::Village(1), &[([41, 75, 31], "minecraft:oak_planks")]);
                village.ground = heights_before(edit.dim(), &levelled);
                set_heights(&mut edit, &levelled);
                edit.structures_mut().push(Arc::new(village));
            }
            history.commit();
            lay(&mut w, &[(10.0, 60.0), (110.0, 60.0)], &spec("town"));
            let (path, lain) = (w.dims[0].structures[1].clone(), all(&w));
            let own: HashSet<Cell> = path.ground.iter().map(|g| (g.0, g.1)).chain(path.tops().into_keys()).collect();
            assert!(own.iter().filter(|c| levelled.contains_key(*c)).count() > 100, "the path crosses the village's land");
            history.begin("Taken away", 0);
            take_away(&mut history.edit(&mut w, 0), first);
            if first == 0 {
                let left = &w.dims[0].structures[0];
                assert!(left.sections == path.sections && left.palette == path.palette, "the path's blocks");
                for (c, h) in all(&w) {
                    let to = if own.contains(&c) { lain[&c] } else { was[&c] };
                    assert!(near(h, to), "{h} at {c:?}, where {to} was to be");
                }
            }
            take_away(&mut history.edit(&mut w, 0), 0);
            history.commit();
            assert!(w.dims[0].structures.is_empty());
            for (c, h) in all(&w) {
                assert!(near(h, was[&c]), "structure {first} gone first: {h} at {c:?}, {} before them", was[&c]);
            }
        }
    }

    /// A path along a shore fills the shallows under its banks: taken away,
    /// the water is back with the ground.
    #[test]
    fn the_water_its_banks_filled_comes_back_with_the_ground() {
        let mut w = land();
        let mut shore = Tile::ground(64.0, 1, NO_FLUID);
        for i in 0..128 * 60 {
            shore.top.set(i, 61.0);
            shore.fluid.set(i, 62);
        }
        w.dims[0].ground_mut().insert(TilePos::new(0, 0), shore);
        let water = |w: &World| -> Vec<i16> {
            let tile = w.dims[0].ground().view(TilePos::new(0, 0)).unwrap();
            (0..128 * 128).map(|i| tile.fluid.get(i)).collect()
        };
        let was = water(&w);
        lay(&mut w, &[(20.0, 62.0), (110.0, 62.0)], &PathSpec { bridges: false, ..spec("country") });
        let filled = was.iter().zip(water(&w)).filter(|(a, b)| **a != *b).count();
        assert!(filled > 20, "{filled} columns filled");
        let mut history = History::new(10);
        history.begin("Taken away", 0);
        crate::structures::take_away(&mut history.edit(&mut w, 0), 0);
        history.commit();
        assert!(water(&w) == was, "water lost");
        history.undo(&mut w);
        assert_eq!(was.iter().zip(water(&w)).filter(|(a, b)| **a != *b).count(), filled);
    }

    fn heights(w: &World) -> Vec<f32> {
        let tile = w.dims[0].ground().view(TilePos::new(1, 0)).unwrap();
        (0..128 * 128).map(|i| tile.top.get(i)).collect()
    }

    /// The line down the middle of a royal path is whole from end to end,
    /// where it climbs too.
    #[test]
    fn the_line_down_the_middle_is_whole() {
        let mut w = land();
        let st = style("royal").unwrap();
        let (plan, _) = lay(&mut w, &ROUTE[..3], &PathSpec { width: st.width, edges: 0.0, decoration: 0.0, lamps: 0, ..spec("royal") });
        let b = blocks(&w);
        let (n, mut red) = (plan.road.course.len(), Vec::new());
        for (k, &(x, z)) in plan.road.course.iter().enumerate().take(n - 2).skip(2) {
            let (x, z) = (x.floor() as i32, z.floor() as i32);
            let near = plan.road.profile[k] as i32;
            let y = (near - 3..near + 3).rev().find(|&y| b.contains_key(&[x, y, z])).expect("the way");
            assert!(b[&[x, y, z]].contains("red_nether_brick"), "{} at {x}, {y}, {z}", b[&[x, y, z]]);
            if red.last() != Some(&(x, z)) {
                red.push((x, z));
            }
        }
        // From one block to the next by a side, never by a corner.
        let is_red = |c: Cell| b.iter().any(|(p, s)| (p[0], p[2]) == c && s.contains("red_nether_brick"));
        assert!(red.windows(2).all(|p| p[0].0 == p[1].0 || p[0].1 == p[1].1 || is_red((p[0].0, p[1].1)) || is_red((p[1].0, p[0].1))));
    }

    /// Undone, the land is as it was.
    #[test]
    fn a_path_is_one_step() {
        let mut w = land();
        let before = heights(&w);
        let p: Vec<PathPoint> = ROUTE.iter().map(|&p| PathPoint::new(p)).collect();
        let s = spec("forest");
        let plan = plan_path(&w, 0, &p, &s);
        let mut history = History::new(10);
        history.begin("Path", 0);
        build_path(&mut history, &mut w, 0, &plan, &s, &|_| true, &|_| {});
        history.commit();
        assert_ne!(heights(&w), before);
        assert_eq!(history.undo(&mut w).as_deref(), Some("Path"));
        assert_eq!(heights(&w), before);
        assert!(w.dims[0].structures.is_empty());
    }

    /// Wear: none of it, some, all of it.
    #[test]
    fn a_path_wears_as_much_as_it_says() {
        let share = |wear: Option<f32>| {
            let mut w = land();
            let mut s = PathSpec { edges: 0.0, decoration: 0.0, lamps: 0, width: 9.0, curve: CurveKind::Straight, ..spec("country") };
            (s.style.surface, s.style.sides, s.style.border) = (vec![("minecraft:stone".into(), 1)], vec![("minecraft:gravel".into(), 1)], None);
            (s.style.middle, s.style.pattern, s.style.wear) = (Vec::new(), Pattern::Set, wear);
            lay(&mut w, &[(10.0, 60.0), (90.0, 60.0)], &s);
            let b = blocks(&w);
            b.values().filter(|s| s.ends_with("gravel")).count() as f32 / b.values().filter(|s| s.ends_with("gravel") || s.ends_with(":stone")).count() as f32
        };
        let all = [Some(0.0), Some(0.1), None, Some(0.5), Some(1.0)].map(share);
        assert_eq!((all[0], all[4]), (0.0, 1.0), "{all:?}");
        assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?}");
    }

    /// An object of the user's stands on the land beside the way, whole,
    /// its front (south) to it, on both sides.
    #[test]
    fn an_object_stands_beside_the_way() {
        let mut w = land();
        let mut s = PathSpec { lamps: 0, edges: 0.0, curve: CurveKind::Straight, ..spec("country") };
        // Two deep, three wide: a chest before a wall.
        let states = ["minecraft:air", "minecraft:bricks", "minecraft:chest[facing=south,type=single,waterlogged=false]"].map(String::from).to_vec();
        let mut o = ObjectDef::new("Stall", [3, 2, 2], states, vec![1, 1, 1, 0, 2, 0, 1, 1, 1, 0, 0, 0]);
        o.anchor = [1, 0, 0];
        (s.style.plants, s.style.spill) = (Vec::new(), Vec::new());
        s.style.props = vec![Prop { kind: PropKind::Object, weight: 1, object: Some(Box::new(o)), ..Prop::default() }];
        let (_, r) = lay(&mut w, &[(10.0, 60.0), (100.0, 60.0)], &s);
        let b = blocks(&w);
        let chests: Vec<_> = b.iter().filter(|b| b.1.contains("chest")).collect();
        assert!(chests.len() == r.beside && chests.len() > 3, "{r:?}");
        assert!(chests.iter().any(|c| c.0[2] < 60) && chests.iter().any(|c| c.0[2] > 60));
        assert_eq!(b.values().filter(|s| s.ends_with("bricks")).count(), chests.len() * 6);
        for (p, state) in chests {
            let front = if p[2] < 60 { "facing=south" } else { "facing=north" };
            assert!(state.contains(front), "{state} at {p:?}");
            // The wall behind it, away from the way.
            assert!(b[&[p[0], p[1], p[2] + if p[2] < 60 { -1 } else { 1 }]].ends_with("bricks"));
        }
    }

    /// A style of nothing at all, or of blocks no version has, is laid
    /// without a word.
    #[test]
    fn an_empty_or_unknown_style_is_laid() {
        for pattern in [Pattern::Patches, Pattern::Set, Pattern::Boards, Pattern::Tiles, Pattern::Stepping] {
            let mut w = land();
            let mut s = spec("country");
            s.style = Style { pattern, ..Style::default() }.checked();
            lay(&mut w, &ROUTE, &s);
            let mut w = land();
            let mut mine = style("town").unwrap().copy("own-1", "Mine");
            mine.pattern = pattern;
            for t in mine.texts_mut().into_iter().filter(|t| !t.is_empty()) {
                *t = "nomod:gone".into();
            }
            s.style = mine.checked().resolved(&|_| false);
            let (_, r) = lay(&mut w, &ROUTE, &s);
            assert!(r.id > 0 && blocks(&w).values().any(|b| b.starts_with("nomod:gone")));
        }
    }
}
