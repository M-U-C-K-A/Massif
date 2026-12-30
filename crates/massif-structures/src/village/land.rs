//! The land of a village laid out from its pack's steps, once its
//! buildings and roads stand: a garden round each house, of the shape the
//! land left to it has; its fields, in stretches past the last houses,
//! each led to by a track; and the ground between, worn where people walk
//! and overgrown where they do not.

use super::buildings::Placement;
use super::roads::{Cells, RoadKind};
use super::{Area, Side, Theme};
use crate::build::{Builder, is_air};
use crate::ground::{Ground, Paths};
use crate::rng::Rng;
use crate::source::full_id;
use massif_core::blockset::SIDES;
use massif_core::objects::{ObjectDef, set_property};
use massif_core::registry::is_soil;
use massif_core::treegen::{TreePreset, TreeScale, grow};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

const N4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const N8: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

type Weights = Vec<(String, u32)>;

fn weights(v: &[(&str, u32)]) -> Weights {
    v.iter().map(|(s, w)| ((*s).to_owned(), *w)).collect()
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// One of `w`, by weight.
fn draw<'a>(w: &'a [(String, u32)], r: &mut Rng) -> &'a str {
    let mut n = r.below(w.iter().map(|w| w.1).sum::<u32>().max(1));
    for (s, k) in w {
        if n < *k {
            return s;
        }
        n -= k;
    }
    w.first().map_or("", |w| w.0.as_str())
}

/// One of `w` for column `(x, z)`: the same over patches some blocks
/// across, each over about its weight's share of the ground, a stray one
/// now and then.
pub fn patch<'a>(w: &'a [(String, u32)], seed: u64, x: i32, z: i32, r: &mut Rng) -> &'a str {
    let all = w.iter().map(|w| w.1).sum::<u32>().max(1) as f32;
    let t = (0.5 + 0.62 * noise(seed ^ 0x44, x as f32, z as f32, 6.5)).clamp(0.0, 0.999) * 0.93 + 0.07 * r.float();
    let mut n = t * all;
    for (s, k) in w {
        if n < *k as f32 {
            return s;
        }
        n -= *k as f32;
    }
    w.last().map_or("minecraft:coarse_dirt", |w| w.0.as_str())
}

impl LandStyle {
    /// The same land where people are poor (`wealth` 0) or rich (1): the
    /// former leave their gardens open or behind a fence of wood, with more
    /// beds than flowers; the latter close them with walls and hedges, for
    /// flowers. At 0.5, as it is.
    pub fn of_wealth(mut self, wealth: f32) -> Self {
        let lean = ((wealth - 0.5) * 2.0).clamp(-1.0, 1.0);
        // (Weights in tenths, so that a small share is not lost.)
        let scale = |all: &mut Weights, by: &dyn Fn(&str) -> f32| {
            if lean != 0.0 {
                all.iter_mut().for_each(|(k, w)| *w = (*w as f32 * 10.0 * 6f32.powf(lean * by(k))).round() as u32);
            }
        };
        scale(&mut self.fences, &|k| if k.ends_with("_wall") { 1.0 } else if k.ends_with("_leaves") { 0.4 } else { -0.6 });
        scale(&mut self.gardens, &|k| match k {
            "flowers" | "pond" => 0.8,
            "beds" | "yard" => -0.4,
            _ => 0.0,
        });
        self
    }
}

/// What the land of a pack's villages is like: `"land"` in its manifest
/// (see [`LandStyle::read`]), each part by weight; by default a temperate
/// country's, hedges and wheat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LandStyle {
    /// What closes a garden: a fence, a wall, a hedge (leaves), or nothing
    /// (`""`).
    pub fences: Weights,
    /// What fills one: `beds`, `flowers`, `orchard`, `pond`, `yard`.
    pub gardens: Weights,
    /// What its beds grow.
    pub crops: Weights,
    /// Its flowers, a mod's by their full names; none: no flower.
    pub flowers: Vec<String>,
    /// Flowers two blocks high.
    pub tall_flowers: Vec<String>,
    /// Its fruit trees, and the trees of the ground between houses.
    pub fruit: Vec<String>,
    pub trees: Vec<String>,
    /// Those along its main lane and round the buildings of its centre; none:
    /// as elsewhere.
    pub avenue: Vec<String>,
    /// Whether its trees stand far apart, by its houses and its lanes, and
    /// nowhere in copses: in the sand.
    pub sparse: bool,
    /// Whether petals lie under its trees.
    pub petals: bool,
    /// Its fields in flooded terraces, rather than in strips on the land.
    pub paddies: bool,
    /// What its fields grow: a crop, `hay`, `fallow`, `ploughed`, `stubble`;
    /// for terraces `rice`, `flooded`, `ripe`, `stubble`.
    pub fields: Weights,
    /// What the last ones grow, before the open country: never flooded.
    pub last: Weights,
    /// Earth worn by feet.
    pub earth: Weights,
    /// The tracks to its fields.
    pub tracks: Weights,
    /// Its stones: steps, rims of ponds, the foot of terraces.
    pub stones: Weights,
}

impl Default for LandStyle {
    fn default() -> Self {
        LandStyle {
            fences: weights(&[("minecraft:spruce_fence", 3), ("minecraft:oak_fence", 3), ("minecraft:oak_leaves", 3), ("minecraft:cobblestone_wall", 2), ("", 3)]),
            gardens: weights(&[("beds", 7), ("flowers", 2), ("orchard", 3), ("pond", 1), ("yard", 2)]),
            crops: weights(&[("carrots", 3), ("potatoes", 3), ("beetroots", 2), ("wheat", 1), ("pumpkins", 2), ("berries", 1), ("herbs", 2)]),
            flowers: names(&["poppy", "dandelion", "cornflower", "oxeye_daisy", "azure_bluet", "allium", "red_tulip", "lily_of_the_valley"]),
            tall_flowers: names(&["rose_bush", "peony", "lilac"]),
            fruit: names(&["oak", "beech"]),
            trees: names(&["oak", "birch", "beech", "oak"]),
            avenue: Vec::new(),
            sparse: false,
            petals: false,
            paddies: false,
            fields: weights(&[("wheat", 9), ("hay", 3), ("fallow", 2), ("carrots", 2), ("potatoes", 2), ("beetroots", 1), ("ploughed", 1), ("stubble", 1)]),
            last: weights(&[("fallow", 3), ("hay", 4), ("wheat", 4), ("ploughed", 1), ("stubble", 1)]),
            earth: weights(&[("minecraft:dirt_path", 5), ("minecraft:coarse_dirt", 2)]),
            tracks: weights(&[("minecraft:dirt_path", 7), ("minecraft:coarse_dirt", 2)]),
            stones: weights(&[("minecraft:cobblestone", 3), ("minecraft:mossy_cobblestone", 3), ("minecraft:andesite", 2), ("minecraft:stone", 1)]),
        }
    }
}

/// What fills a garden, what its beds grow and what a field does, as a
/// manifest names them.
const GARDENS: [&str; 5] = ["beds", "flowers", "orchard", "pond", "yard"];
const BEDS: [&str; 8] = ["wheat", "carrots", "potatoes", "beetroots", "pumpkins", "melons", "berries", "herbs"];
const FIELDS: [&str; 10] = ["wheat", "carrots", "potatoes", "beetroots", "hay", "fallow", "ploughed", "stubble", "pumpkins", "melons"];
const PADDIES: [&str; 6] = ["rice", "flooded", "ripe", "stubble", "fallow", "hay"];

impl LandStyle {
    /// The `"land"` of a pack's manifest: each part it names in place of the
    /// default's, what it names that Massif does not know in `problems`.
    pub fn read(v: &serde_json::Value, problems: &mut Vec<String>) -> LandStyle {
        let mut out = LandStyle::default();
        let Some(o) = v.as_object() else { return out };
        out.paddies = o.get("paddies").and_then(|v| v.as_bool()).unwrap_or(false);
        out.petals = o.get("petals").and_then(|v| v.as_bool()).unwrap_or(false);
        if out.paddies {
            out.fields = weights(&[("rice", 11), ("flooded", 3), ("ripe", 2), ("stubble", 1)]);
            out.last = weights(&[("fallow", 5), ("hay", 4), ("stubble", 1)]);
        }
        let grown = |s: &str| TreePreset::ALL.into_iter().any(|t| t.name().eq_ignore_ascii_case(s));
        for (key, v) in o {
            // A block's full name; an empty one: no fence.
            let block = |s: &str| if s.is_empty() { String::new() } else { full_id(s) };
            let mut weighted = |of: Option<&[&str]>| -> Weights {
                v.as_object().into_iter().flatten().filter_map(|(k, w)| {
                    let Some(w) = w.as_u64() else {
                        problems.push(format!("\"land\": {key}: the weight of \"{k}\" is no whole number"));
                        return None;
                    };
                    let w = w.min(10_000) as u32;
                    match of {
                        Some(of) if !of.contains(&k.as_str()) => {
                            problems.push(format!("\"land\": {key} has no \"{k}\": one of {}", of.join(", ")));
                            None
                        }
                        Some(_) => Some((k.clone(), w)),
                        None => Some((block(k), w)),
                    }
                }).filter(|w| w.1 > 0).collect()
            };
            let list = || -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|s| s.as_str()).map(|s| s.trim_start_matches("minecraft:").to_owned()).collect() };
            match key.as_str() {
                "fences" => out.fences = weighted(None),
                "earth" => out.earth = weighted(None),
                "tracks" => out.tracks = weighted(None),
                "stones" => out.stones = weighted(None),
                "gardens" => out.gardens = weighted(Some(&GARDENS)),
                "crops" => out.crops = weighted(Some(&BEDS)),
                "fields" => out.fields = weighted(Some(if out.paddies { &PADDIES } else { &FIELDS })),
                "last_fields" => out.last = weighted(Some(if out.paddies { &PADDIES } else { &FIELDS })).into_iter().filter(|w| w.0 != "flooded" && w.0 != "rice" && w.0 != "ripe").collect(),
                "flowers" => out.flowers = list(),
                "tall_flowers" => out.tall_flowers = list(),
                "fruit" | "trees" | "avenue" => {
                    let (known, other): (Vec<String>, Vec<String>) = list().into_iter().partition(|s| grown(s));
                    problems.extend(other.iter().map(|s| format!("\"land\": {key} has no \"{s}\": one of {}", TreePreset::ALL.map(|t| t.name().to_lowercase()).join(", "))));
                    match key.as_str() {
                        "fruit" => out.fruit = known,
                        "trees" => out.trees = known,
                        _ => out.avenue = known,
                    }
                }
                "paddies" | "petals" => {}
                _ => problems.push(format!("\"land\": \"{key}\" is not one of its parts")),
            }
        }
        // (A part left empty: the default's.)
        let d = LandStyle::default();
        for (own, d) in [(&mut out.fences, d.fences), (&mut out.gardens, d.gardens), (&mut out.crops, d.crops), (&mut out.earth, d.earth), (&mut out.tracks, d.tracks), (&mut out.stones, d.stones)] {
            if own.is_empty() {
                *own = d;
            }
        }
        out
    }
}

// -------------------------------------------------------------- the grid --

/// A rectangle of columns, numbered row by row.
#[derive(Debug, Clone, Copy)]
struct Grid {
    x0: i32,
    z0: i32,
    w: i32,
    h: i32,
}

impl Grid {
    fn len(&self) -> usize {
        (self.w * self.h) as usize
    }

    fn idx(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = (x - self.x0, z - self.z0);
        (dx >= 0 && dz >= 0 && dx < self.w && dz < self.h).then(|| (dz * self.w + dx) as usize)
    }

    fn at(&self, i: usize) -> (i32, i32) {
        (self.x0 + i as i32 % self.w, self.z0 + i as i32 / self.w)
    }

    fn by(&self, i: usize, d: (i32, i32)) -> Option<usize> {
        let (x, z) = self.at(i);
        self.idx(x + d.0, z + d.1)
    }

    fn near<'a>(&'a self, i: usize, d: &'a [(i32, i32)]) -> impl Iterator<Item = usize> + 'a {
        d.iter().filter_map(move |&d| self.by(i, d))
    }

    /// How far, in blocks about, each column is from the nearest one `on`.
    fn away(&self, on: impl Fn(usize) -> bool) -> Vec<f32> {
        let mut d: Vec<f32> = (0..self.len()).map(|i| if on(i) { 0.0 } else { 1e6 }).collect();
        let first = [((-1, 0), 1.0), ((0, -1), 1.0), ((-1, -1), 1.4), ((1, -1), 1.4)];
        for i in 0..self.len() {
            for (s, c) in first {
                if let Some(j) = self.by(i, s) {
                    d[i] = d[i].min(d[j] + c);
                }
            }
        }
        for i in (0..self.len()).rev() {
            for ((dx, dz), c) in first {
                if let Some(j) = self.by(i, (-dx, -dz)) {
                    d[i] = d[i].min(d[j] + c);
                }
            }
        }
        d
    }
}

/// What a plan has set so far by the squares it stands in, so that only
/// what is about a place is looked at, however large the area.
struct About {
    side: f32,
    squares: HashMap<(i32, i32), Vec<usize>>,
}

impl About {
    fn new(side: f32) -> About {
        About { side, squares: HashMap::new() }
    }

    fn square(&self, x: f32, z: f32) -> (i32, i32) {
        ((x / self.side).floor() as i32, (z / self.side).floor() as i32)
    }

    fn put(&mut self, x: f32, z: f32, k: usize) {
        let at = self.square(x, z);
        self.squares.entry(at).or_default().push(k);
    }

    /// All that was put within `side` blocks of `(x, z)` along both axes,
    /// and some a little further.
    fn near(&self, x: f32, z: f32) -> impl Iterator<Item = usize> + '_ {
        let (a, b) = self.square(x, z);
        (0..9).filter_map(move |k: i32| self.squares.get(&(a + k % 3 - 1, b + k / 3 - 1))).flatten().copied()
    }
}

/// Smooth noise in −1..1, its hills about `size` blocks across.
fn noise(seed: u64, x: f32, z: f32, size: f32) -> f32 {
    let (x, z) = (x / size, z / size);
    let (ix, iz) = (x.floor(), z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fz) = (s(x - ix), s(z - iz));
    let v = |dx: i32, dz: i32| Rng::at(seed, [ix as i32 + dx, 907, iz as i32 + dz]).float() * 2.0 - 1.0;
    let (a, b) = (v(0, 0) + (v(1, 0) - v(0, 0)) * fx, v(0, 1) + (v(1, 1) - v(0, 1)) * fx);
    a + (b - a) * fz
}

const IN: u8 = 1;
const WET: u8 = 2;
const ROAD: u8 = 4;
/// Beside a road.
const VERGE: u8 = 8;
const BUILT: u8 = 16;
/// Before a door.
const DOOR: u8 = 32;
/// Kept for something else: the walls, a stall, a lantern.
const KEPT: u8 = 64;

/// The land as the village's buildings and roads leave it.
struct Ctx {
    g: Grid,
    floor: Vec<i32>,
    flags: Vec<u8>,
    /// The building (its number and one) within a block of each column;
    /// `u16::MAX` where several are.
    by: Vec<u16>,
    seed: u64,
}

impl Ctx {
    fn new(ground: &dyn Ground, area: &Area, placed: &[Placement], stalls: &[Placement], roads: &HashMap<(i32, i32), RoadKind>, kept: &Cells, seed: u64) -> Ctx {
        let [x0, z0, x1, z1] = area.rect;
        let g = Grid { x0: x0 - 1, z0: z0 - 1, w: x1 - x0 + 2, h: z1 - z0 + 2 };
        let n = g.len();
        let (mut floor, mut flags, mut by) = (vec![0; n], vec![0u8; n], vec![0u16; n]);
        for i in 0..n {
            let (x, z) = g.at(i);
            floor[i] = ground.floor(x, z);
            if ground.surface(x, z) > floor[i] {
                flags[i] |= WET;
            }
            if area.contains(x, z) {
                flags[i] |= IN;
            }
        }
        for &(x, z) in roads.keys() {
            if let Some(i) = g.idx(x, z) {
                flags[i] |= ROAD;
            }
            for d in N8 {
                if let Some(i) = g.idx(x + d.0, z + d.1) {
                    flags[i] |= VERGE;
                }
            }
        }
        for &(x, z) in kept {
            if let Some(i) = g.idx(x, z) {
                flags[i] |= KEPT;
            }
        }
        for (k, p) in placed.iter().chain(stalls).enumerate() {
            for z in p.min[2] - 1..=p.max[2] + 1 {
                for x in p.min[0] - 1..=p.max[0] + 1 {
                    let Some(i) = g.idx(x, z) else { continue };
                    by[i] = if by[i] == 0 { k as u16 + 1 } else { u16::MAX };
                    if x >= p.min[0] && x <= p.max[0] && z >= p.min[2] && z <= p.max[2] {
                        flags[i] |= BUILT;
                    }
                }
            }
            if k < placed.len() {
                let (f, s) = (p.front(), p.facing.step());
                for d in 0..=2 {
                    for a in -1..=1 {
                        if let Some(i) = g.idx(f[0] + s[0] * d + s[1] * a, f[1] + s[1] * d + s[0] * a) {
                            flags[i] |= DOOR;
                        }
                    }
                }
            }
        }
        Ctx { g, floor, flags, by, seed }
    }

    fn is(&self, i: usize, f: u8) -> bool {
        self.flags[i] & f != 0
    }

    /// Land nothing has: in the area, dry, not built on nor kept.
    fn free(&self, i: usize) -> bool {
        self.flags[i] & (IN | WET | ROAD | BUILT | DOOR | KEPT) == IN
    }
}

// --------------------------------------------------------------- the land --

/// A garden: the land left to a house, closed or open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Garden {
    /// Its columns, its fence's among them.
    pub cells: Vec<[i32; 2]>,
    /// Where its fence, hedge or wall stands; none for an open one.
    pub fence: Vec<[i32; 2]>,
    pub gate: Option<([i32; 2], Side)>,
    /// The block that closes it.
    pub style: String,
    /// The building it is of, among those placed.
    pub house: usize,
}

/// A field: a stretch of worked land and the balk (a terrace's bund)
/// round it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parcel {
    pub cells: Vec<[i32; 2]>,
    pub balk: Vec<[i32; 2]>,
    /// The height it is levelled to, a terrace; none: it lies on the land.
    pub level: Option<i32>,
    /// Its balk's columns under a hedge.
    pub hedge: Vec<[i32; 2]>,
    /// The way its rows run, and a column they pass by.
    pub along: [f32; 2],
    pub at: [i32; 2],
    pub crop: String,
}

/// A village's land.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Land {
    pub gardens: Vec<Garden>,
    pub parcels: Vec<Parcel>,
    /// The tracks that lead to its fields.
    pub tracks: Vec<[i32; 2]>,
    /// Where people cut across the grass, and how much, 1 to 9.
    pub worn: Vec<([i32; 2], u8)>,
}

/// The labels of columns evened out: each takes that of most of its
/// neighbours, where `may` lets it.
fn even(g: &Grid, label: &mut [u16], passes: usize, may: impl Fn(usize, u16) -> bool) {
    for _ in 0..passes {
        let old = label.to_owned();
        for i in 0..old.len() {
            let mut n: Vec<(u16, u32)> = vec![(old[i], 2)];
            for (k, j) in g.near(i, &N8).enumerate() {
                let w = if k < 4 { 2 } else { 1 };
                match n.iter_mut().find(|e| e.0 == old[j]) {
                    Some(e) => e.1 += w,
                    None => n.push((old[j], w)),
                }
            }
            let best = n.iter().max_by_key(|e| (e.1, e.0 == old[i])).expect("its own").0;
            if best != old[i] && (best == 0 || may(i, best)) {
                label[i] = best;
            }
        }
    }
}

/// The largest piece in one of each label's columns kept (those holding a
/// column `core` for it, when any does).
fn whole(g: &Grid, label: &mut [u16], core: impl Fn(usize, u16) -> bool) {
    let mut seen = vec![false; label.len()];
    let mut best: HashMap<u16, (bool, Vec<usize>)> = HashMap::new();
    for i in 0..label.len() {
        if label[i] == 0 || seen[i] {
            continue;
        }
        let l = label[i];
        let (mut todo, mut piece, mut held) = (vec![i], Vec::new(), false);
        seen[i] = true;
        while let Some(j) = todo.pop() {
            piece.push(j);
            held |= core(j, l);
            for m in g.near(j, &N4) {
                if !seen[m] && label[m] == l {
                    seen[m] = true;
                    todo.push(m);
                }
            }
        }
        let b = best.entry(l).or_default();
        let (keep, drop) = if (held, piece.len()) > (b.0, b.1.len()) { ((held, piece), std::mem::take(&mut b.1)) } else { (std::mem::take(b), piece) };
        *b = keep;
        for j in drop {
            label[j] = 0;
        }
    }
}

/// Where the gate goes in a garden's `fence`: on a straight run of it, the
/// garden (`mine`) within, where one gets to from its door before where one
/// does not (`way`: how far from it each column is), on flat land before
/// over a step, never more than a block, then the nearest. So no garden is
/// closed all round because it lies on a slope.
fn gate_of(g: &Grid, floor: &[i32], fence: &[usize], shut: &[bool], mine: impl Fn(usize) -> bool, way: &HashMap<usize, u32>) -> Option<(usize, Side)> {
    fence
        .iter()
        .flat_map(|&i| [(Side::North, (0, -1)), (Side::South, (0, 1)), (Side::East, (1, 0)), (Side::West, (-1, 0))].map(|(s, d)| (i, s, d)))
        .filter_map(|(i, s, d)| {
            let (a, b, o, e) = (g.by(i, (d.1, d.0))?, g.by(i, (-d.1, -d.0))?, g.by(i, d)?, g.by(i, (-d.0, -d.1))?);
            let step = |j: usize| (floor[j] - floor[i]).abs();
            let over = step(o).max(step(e));
            let rough = 2 * over + step(a).max(step(b)).min(1);
            let far = way.get(&o).copied();
            (over <= 1 && shut[a] && shut[b] && !shut[o] && !mine(o) && !shut[e] && mine(e)).then(|| ((far.is_none(), rough, far.unwrap_or(0), i), s))
        })
        .min_by_key(|(k, _)| *k)
        .map(|(k, s)| (k.3, s))
}

/// The gardens of the houses among `placed`: each grows from its house's
/// walls over the free land round it, the way there is most room and away
/// from the door, no steeper than a step at a time, till it meets a lane, a
/// neighbour's garden or its size; its outline then evened.
fn gardens(c: &Ctx, placed: &[Placement], theme: &Theme, style: &LandStyle, density: f32) -> Vec<Garden> {
    struct Plot {
        k: usize,
        floor: i32,
        mid: [f32; 2],
        out: [f32; 2],
        front: [f32; 2],
        dir: [f32; 2],
        want: usize,
    }
    let g = &c.g;
    let free = |i: usize, k: usize| c.free(i) && !c.is(i, VERGE) && (c.by[i] == 0 || c.by[i] as usize == k + 1);
    let mut plots: Vec<Plot> = Vec::new();
    for (k, p) in placed.iter().enumerate() {
        if !theme.kind(&p.kind).is_some_and(|t| t.has_garden()) {
            continue;
        }
        let mut r = Rng::at(c.seed, [p.door[0], 61, p.door[2]]);
        let mid = [(p.min[0] + p.max[0]) as f32 / 2.0, (p.min[2] + p.max[2]) as f32 / 2.0];
        let s = p.facing.step();
        let out = [s[0] as f32, s[1] as f32];
        let f = p.front();
        let size = ((p.max[0] - p.min[0] + 1) * (p.max[2] - p.min[2] + 1)) as f32;
        let mut best = (f32::MIN, [0.0f32, 0.0]);
        for a in 0..16 {
            let t = a as f32 * std::f32::consts::TAU / 16.0;
            let d = [t.cos(), t.sin()];
            let mut n = 0.0;
            for dz in -15..=15i32 {
                for dx in -15..=15i32 {
                    let l = (dx as f32).hypot(dz as f32);
                    if l < 2.0 || l > 15.0 || (dx as f32 * d[0] + dz as f32 * d[1]) / l < 0.8 {
                        continue;
                    }
                    if g.idx(mid[0] as i32 + dx, mid[1] as i32 + dz).is_some_and(|i| free(i, k)) {
                        n += 1.0;
                    }
                }
            }
            let ahead = d[0] * out[0] + d[1] * out[1];
            n *= if ahead > 0.5 { 0.25 } else if ahead > 0.1 { 0.7 } else { 1.0 };
            n *= 0.7 + 0.6 * r.float();
            if n > best.0 {
                best = (n, d);
            }
        }
        let want = (size * (1.0 + 1.3 * r.float()) * (1.5 - 0.6 * density)).clamp(64.0, 240.0) as usize;
        plots.push(Plot { k, floor: p.door[1], mid, out, front: [f[0] as f32, f[1] as f32], dir: best.1, want });
    }
    // Outwards from every house at once, the cheapest column first.
    let mut label = vec![0u16; g.len()];
    let mut count = vec![0usize; plots.len()];
    let mut heap: BinaryHeap<Reverse<(u32, u16, u32)>> = BinaryHeap::new();
    let cost = |i: usize, q: &Plot, n: usize| -> f32 {
        let (x, z) = g.at(i);
        let v = [x as f32 - q.mid[0], z as f32 - q.mid[1]];
        let l = v[0].hypot(v[1]).max(0.1);
        let cos = (v[0] * q.dir[0] + v[1] * q.dir[1]) / l;
        let mut m = 1.0 + 2.4 * ((1.0 - cos) / 2.0).powf(1.4);
        if (x as f32 - q.front[0]) * q.out[0] + (z as f32 - q.front[1]) * q.out[1] >= 0.0 {
            m *= 2.0;
        }
        m * (1.0 + 0.5 * noise(c.seed ^ (n as u64 * 7919 + 13), x as f32, z as f32, 6.5))
    };
    for (n, q) in plots.iter().enumerate() {
        let p = &placed[q.k];
        for z in p.min[2] - 1..=p.max[2] + 1 {
            for x in p.min[0] - 1..=p.max[0] + 1 {
                if let Some(i) = g.idx(x, z)
                    && free(i, q.k)
                    && (c.floor[i] - q.floor).abs() <= 2
                {
                    heap.push(Reverse(((cost(i, q, n) * 64.0) as u32, n as u16, i as u32)));
                }
            }
        }
    }
    while let Some(Reverse((d, n, i))) = heap.pop() {
        let (n, i) = (n as usize, i as usize);
        let q = &plots[n];
        if label[i] != 0 || count[n] >= q.want {
            continue;
        }
        label[i] = n as u16 + 1;
        count[n] += 1;
        for (k, s) in N8.iter().enumerate() {
            let Some(j) = g.by(i, *s) else { continue };
            if label[j] == 0 && free(j, q.k) && (c.floor[j] - c.floor[i]).abs() <= 1 && (c.floor[j] - q.floor).abs() <= 4 {
                let step = if k < 4 { 1.0 } else { 1.42 };
                let w = (q.want as f32 / 90.0).sqrt();
                heap.push(Reverse((d + (cost(j, q, n) * step / w * 256.0) as u32, n as u16, j as u32)));
            }
        }
    }
    even(g, &mut label, 3, |i, l| free(i, plots[l as usize - 1].k));
    // Three blocks wide everywhere at least (its house's walls count).
    let own = |i: usize, l: u16, label: &[u16]| label[i] == l || c.is(i, BUILT) && c.by[i] as usize == plots[l as usize - 1].k + 1;
    let old = label.clone();
    for i in 0..old.len() {
        if old[i] == 0 {
            continue;
        }
        let (x, z) = g.at(i);
        let fits = (-2..=0).any(|a| (-2..=0).any(|b| (0..3).all(|dx| (0..3).all(|dz| g.idx(x + a + dx, z + b + dz).is_some_and(|j| own(j, old[i], &old))))));
        if !fits {
            label[i] = 0;
        }
    }
    whole(g, &mut label, |i, l| g.near(i, &N4).any(|j| c.is(j, BUILT) && c.by[j] as usize == plots[l as usize - 1].k + 1));
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); plots.len()];
    for (i, l) in label.iter().enumerate() {
        if *l != 0 {
            cells[*l as usize - 1].push(i);
        }
    }
    for v in cells.iter_mut().filter(|v| v.len() < 26) {
        for i in v.drain(..) {
            label[i] = 0;
        }
    }
    // What closes each, and where: its outline, but for its house's walls
    // and where a neighbour's closes it already.
    let styles: Vec<String> = plots.iter().map(|q| draw(&style.fences, &mut Rng::at(c.seed, [q.mid[0] as i32, 67, q.mid[1] as i32])).to_owned()).collect();
    let mut fence: Vec<Vec<usize>> = Vec::new();
    let mut shut = vec![false; g.len()];
    for (n, v) in cells.iter().enumerate() {
        let l = n as u16 + 1;
        let mut f = Vec::new();
        if !styles[n].is_empty() {
            for &i in v {
                let open = N8.iter().any(|s| match g.by(i, *s) {
                    None => true,
                    Some(j) => !own(j, l, &label) && (label[j] == 0 || styles[label[j] as usize - 1].is_empty() || label[j] > l),
                });
                if open {
                    f.push(i);
                    shut[i] = true;
                }
            }
        }
        fence.push(f);
    }
    // No gap where two of its blocks meet corner to corner only.
    for n in 0..cells.len() {
        let l = n as u16 + 1;
        for i in cells[n].clone() {
            if shut[i] {
                continue;
            }
            for (a, b) in [((1, 0), (0, 1)), ((1, 0), (0, -1)), ((-1, 0), (0, 1)), ((-1, 0), (0, -1))] {
                if let (Some(p), Some(q), Some(o)) = (g.by(i, a), g.by(i, b), g.by(i, (a.0 + b.0, a.1 + b.1)))
                    && shut[p]
                    && shut[q]
                    && !shut[o]
                    && label[o] != l
                    && !styles[n].is_empty()
                {
                    shut[i] = true;
                    fence[n].push(i);
                    break;
                }
            }
        }
    }
    // Its gate, by the shortest way round to the door.
    let mut out = Vec::new();
    for (n, q) in plots.iter().enumerate() {
        if cells[n].is_empty() {
            continue;
        }
        let gate = (!fence[n].is_empty()).then(|| {
            let start = g.idx(q.front[0] as i32, q.front[1] as i32)?;
            let mut dist: HashMap<usize, u32> = HashMap::from([(start, 0)]);
            let mut todo = std::collections::VecDeque::from([start]);
            while let Some(i) = todo.pop_front() {
                let d = dist[&i];
                if d > 60 {
                    break;
                }
                for j in g.near(i, &N4) {
                    if !dist.contains_key(&j) && !shut[j] && !c.is(j, BUILT | WET) && (c.floor[j] - c.floor[i]).abs() <= 1 {
                        dist.insert(j, d + 1);
                        todo.push_back(j);
                    }
                }
            }
            gate_of(g, &c.floor, &fence[n], &shut, |j| label[j] == n as u16 + 1, &dist)
        }).flatten();
        let at = |i: &usize| { let (x, z) = g.at(*i); [x, z] };
        out.push(Garden { cells: cells[n].iter().map(at).collect(), fence: fence[n].iter().map(at).collect(), gate: gate.map(|(i, s)| (at(&i), s)), style: styles[n].clone(), house: q.k });
    }
    out
}

/// The heights of the land smoothed over some 12 blocks.
fn smooth(g: &Grid, floor: &[i32]) -> Vec<f32> {
    let mut v: Vec<f32> = floor.iter().map(|h| *h as f32).collect();
    let r = 5i32;
    for pass in 0..6 {
        let old = v.clone();
        let along = if pass % 2 == 0 { (1, 0) } else { (0, 1) };
        for (i, h) in v.iter_mut().enumerate() {
            let (x, z) = g.at(i);
            let (mut s, mut n) = (0.0, 0.0);
            for k in -r..=r {
                if let Some(j) = g.idx(x + along.0 * k, z + along.1 * k) {
                    s += old[j];
                    n += 1.0;
                }
            }
            *h = s / n;
        }
    }
    v
}

/// The fields on the land the houses and gardens leave, and the tracks
/// that lead to them; the heights they are levelled to go in `heights`.
fn fields(c: &Ctx, gardens: &[Garden], style: &LandStyle, share: f32, painted: bool, heights: &mut HashMap<(i32, i32), i32>) -> (Vec<Parcel>, Vec<[i32; 2]>) {
    let g = &c.g;
    let n = g.len();
    let mut garden = vec![false; n];
    for i in gardens.iter().flat_map(|v| &v.cells).filter_map(|p| g.idx(p[0], p[1])) {
        garden[i] = true;
    }
    let hs = smooth(g, &c.floor);
    let slope = |i: usize| -> [f32; 2] {
        let (x, z) = g.at(i);
        let h = |dx: i32, dz: i32| g.idx(x + dx, z + dz).map_or(hs[i], |j| hs[j]);
        [(h(3, 0) - h(-3, 0)) / 6.0, (h(0, 3) - h(0, -3)) / 6.0]
    };
    let house = g.away(|i| c.is(i, BUILT));
    let road = g.away(|i| c.is(i, ROAD));
    let plot = g.away(|i| garden[i]);
    let rim = g.away(|i| !c.is(i, IN));
    let steep = if style.paddies { 0.42 } else { 0.38 };
    // How far within the fields' limit each column is: short of the rim of
    // a painted Area, else so far from the houses; never a straight line.
    let within: Vec<f32> = (0..n).map(|i| {
        let (x, z) = g.at(i);
        let (x, z) = (x as f32, z as f32);
        if painted { rim[i] - 9.0 - 7.0 * noise(c.seed ^ 0x51, x, z, 22.0) } else { (rim[i] - 3.0).min(44.0 + 20.0 * noise(c.seed ^ 0x51, x, z, 38.0) - house[i]) }
    }).collect();
    let open: Vec<bool> = (0..n).map(|i| {
        let s = slope(i);
        c.free(i) && house[i] >= 5.0 && within[i] > 0.0 && road[i] >= 2.5 && plot[i] >= 3.0 && s[0].hypot(s[1]) <= steep
    }).collect();
    // Room for a field: land with some five blocks free round it, and what
    // lies by it.
    let tight = g.away(|i| !open[i]);
    let roomy = g.away(|i| tight[i] >= 5.0);
    let land: Vec<bool> = (0..n).map(|i| open[i] && roomy[i] <= 4.6).collect();
    let total = land.iter().filter(|l| **l).count();
    if total < 120 || share <= 0.0 {
        return Default::default();
    }
    // The way fields lie: along the contours, else as the land has been cut
    // up, turning slowly.
    let base = Rng::at(c.seed, [3, 71, 3]).float() * std::f32::consts::PI;
    let way = |i: usize| -> [f32; 2] {
        let (x, z) = g.at(i);
        let s = slope(i);
        let a = s[1].atan2(s[0]) + std::f32::consts::FRAC_PI_2;
        let w = (s[0].hypot(s[1]) / 0.05).min(1.0);
        let b = base + 0.9 * noise(c.seed ^ 0x77, x as f32, z as f32, 70.0);
        let t = 0.5 * (w * (2.0 * a).sin() + 0.4 * (2.0 * b).sin()).atan2(w * (2.0 * a).cos() + 0.4 * (2.0 * b).cos());
        [t.cos(), t.sin()]
    };
    struct Seed {
        x: f32,
        z: f32,
        h: f32,
        t: [f32; 2],
        la: f32,
        lb: f32,
        far: f32,
    }
    let hb = if style.paddies { 1.15 } else { 3.0 };
    // How far a field reaches from its middle at the most, along x or z.
    const REACH: f32 = 60.0;
    let off = |s: &Seed, x: f32, z: f32, h: f32| -> f32 {
        let (dx, dz) = (x - s.x, z - s.z);
        if dx.abs() > REACH || dz.abs() > REACH {
            return 1e6;
        }
        let (u, v) = (dx * s.t[0] + dz * s.t[1], dz * s.t[0] - dx * s.t[1]);
        (u / s.la).powi(2) + (v / s.lb).powi(2) + ((h - s.h) / hb).powi(2)
    };
    let mut order: Vec<usize> = (0..n).filter(|&i| land[i]).collect();
    Rng::at(c.seed, [5, 73, 5]).shuffle(&mut order);
    let mut seeds: Vec<Seed> = Vec::new();
    let mut about = About::new(REACH);
    for &i in &order {
        let (x, z) = g.at(i);
        let (x, z) = (x as f32, z as f32);
        if tight[i] < 3.0 || about.near(x, z).any(|k| off(&seeds[k], x, z, hs[i]) < 1.0) {
            continue;
        }
        let mut r = Rng::at(c.seed, [x as i32, 79, z as i32]);
        let (la, lb) = if style.paddies { (17.0 + 13.0 * r.float(), 7.5 + 4.5 * r.float()) } else { (24.0 + 16.0 * r.float(), 8.0 + 6.0 * r.float()) };
        about.put(x, z, seeds.len());
        seeds.push(Seed { x, z, h: hs[i], t: way(i), la, lb, far: house[i].min(road[i] + 6.0) });
    }
    // Each column to its nearest field's middle, by the fields' own
    // measure, the land bent a little so that no edge runs straight.
    let mut label = vec![0u16; n];
    for &i in &order {
        let (x, z) = g.at(i);
        let (x, z) = (x as f32, z as f32);
        let (wx, wz) = (x + 3.2 * noise(c.seed ^ 0x91, x, z, 15.0), z + 3.2 * noise(c.seed ^ 0x92, x, z, 15.0));
        let best = about.near(wx, wz).map(|k| (off(&seeds[k], wx, wz, hs[i]), k)).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((d, k)) = best
            && d < 2.6
        {
            label[i] = k as u16 + 1;
        }
    }
    even(g, &mut label, 2, |i, _| land[i]);
    whole(g, &mut label, |_, _| false);
    // The nearest first, as much of the land as asked.
    let mut size = vec![0usize; seeds.len()];
    for l in &label {
        if *l != 0 {
            size[*l as usize - 1] += 1;
        }
    }
    let mut near: Vec<usize> = (0..seeds.len()).filter(|&k| size[k] >= 60).collect();
    near.sort_by(|a, b| seeds[*a].far.total_cmp(&seeds[*b].far));
    let (mut taken, mut keep) = (0, vec![false; seeds.len()]);
    for k in near {
        if taken as f32 >= total as f32 * share {
            break;
        }
        keep[k] = true;
        taken += size[k];
    }
    // What each grows: the last before the open country dry, some of them
    // left wild, so that the fields thin out.
    let mut deep = vec![f32::MAX; seeds.len()];
    for i in 0..n {
        if label[i] != 0 {
            let k = label[i] as usize - 1;
            deep[k] = deep[k].min(within[i]);
        }
    }
    let mut crop: Vec<String> = Vec::new();
    for (k, s) in seeds.iter().enumerate() {
        let mut r = Rng::at(c.seed, [s.x as i32, 83, s.z as i32]);
        let last = deep[k] < 3.0;
        keep[k] &= !(last && r.chance(if style.paddies { 0.28 } else { 0.1 }));
        crop.push(draw(if last { &style.last } else { &style.fields }, &mut r).to_owned());
        keep[k] &= !crop[k].is_empty();
    }
    let terrace: Vec<bool> = deep.iter().map(|d| style.paddies && *d >= 3.0).collect();
    // Terraces: each flat at its land's middle height.
    let mut level: Vec<i32> = vec![0; seeds.len()];
    let mut all: Vec<Vec<usize>> = vec![Vec::new(); seeds.len()];
    for (i, l) in label.iter().enumerate() {
        if *l != 0 && keep[*l as usize - 1] {
            all[*l as usize - 1].push(i);
        }
    }
    for (k, v) in all.iter_mut().enumerate() {
        if v.is_empty() {
            continue;
        }
        let mut h: Vec<i32> = v.iter().map(|&i| c.floor[i]).collect();
        h.sort_unstable();
        level[k] = h[h.len() / 2];
        let far = h.iter().filter(|x| (**x - level[k]).abs() > if terrace[k] { 1 } else { 3 }).count();
        if far * 9 > h.len() {
            keep[k] = false;
            v.clear();
        }
    }
    for l in label.iter_mut() {
        if *l != 0 && !keep[*l as usize - 1] {
            *l = 0;
        }
    }
    // The balks: where two fields meet, on one side; round a terrace whole,
    // a block over it, to hold its water: the higher one's where two meet.
    let mut balk = vec![false; n];
    for i in 0..n {
        let l = label[i];
        if l == 0 {
            continue;
        }
        balk[i] = N4.iter().any(|s| {
            let o = g.by(i, *s).map_or(0, |j| label[j]);
            if o == l || o == 0 {
                return o == 0;
            }
            let (a, b) = (l as usize - 1, o as usize - 1);
            match (terrace[a], terrace[b]) {
                (true, true) if level[a] != level[b] => level[a] > level[b],
                (true, false) => true,
                (false, true) => false,
                _ => l > o,
            }
        });
    }
    // The land as they make it: terraces flat, a field's bumps of a block
    // ploughed out.
    let mut high: Vec<i32> = (0..n).map(|i| {
        let f = c.floor[i];
        if label[i] == 0 {
            return f;
        }
        let k = label[i] as usize - 1;
        if terrace[k] {
            return level[k] + balk[i] as i32;
        }
        let (x, z) = g.at(i);
        let mut h: Vec<i32> = (-2..=2).flat_map(|dz| (-2..=2).map(move |dx| (dx, dz))).filter_map(|(dx, dz)| g.idx(x + dx, z + dz)).map(|j| c.floor[j]).collect();
        h.sort_unstable();
        let m = h[h.len() / 2];
        if (m - f).abs() == 1 { m } else { f }
    }).collect();
    // A track to each: the shortest way from a road to its edge, along the
    // balks rather than over the crops, each going on from the last.
    let step = |i: usize| -> Option<f32> {
        if c.is(i, BUILT | WET | KEPT) || garden[i] || !c.is(i, IN) {
            return None;
        }
        let (x, z) = g.at(i);
        let rough = 1.0 + 0.7 * noise(c.seed ^ 0x2b, x as f32, z as f32, 8.0);
        Some(if c.is(i, ROAD) { 0.2 } else if balk[i] { 1.0 } else if label[i] != 0 { 9.0 } else { 1.7 * rough })
    };
    let mut best = vec![(f32::MAX, usize::MAX); n];
    let mut heap: BinaryHeap<Reverse<(u32, u32)>> = BinaryHeap::new();
    for (i, b) in best.iter_mut().enumerate() {
        if c.is(i, ROAD) && !c.is(i, BUILT) {
            *b = (0.0, usize::MAX);
            heap.push(Reverse((0, i as u32)));
        }
    }
    while let Some(Reverse((d, i))) = heap.pop() {
        let i = i as usize;
        if d as f32 / 256.0 > best[i].0 + 0.01 {
            continue;
        }
        for (k, d) in N8.iter().enumerate() {
            let Some(j) = g.by(i, *d) else { continue };
            // (Two blocks up or down are cut into steps below.)
            let dh = (high[i] - high[j]).abs();
            let Some(s) = step(j).filter(|_| dh <= if k < 4 { 2 } else { 0 }) else { continue };
            // (Across a corner, both its sides open.)
            if k >= 4 && g.near(i, &[(d.0, 0), (0, d.1)]).any(|m| step(m).is_none() || high[m] != high[i]) {
                continue;
            }
            let t = best[i].0 + s * if k < 4 { 1.0 } else { 1.41 } + [0.0, 1.5, 9.0][dh.min(2) as usize];
            if t < best[j].0 {
                best[j] = (t, i);
                heap.push(Reverse(((t * 256.0) as u32, j as u32)));
            }
        }
    }
    let mut uses = vec![0u16; n];
    let mut tread = |end: usize, by: u16| {
        let mut i = end;
        while i != usize::MAX && !c.is(i, ROAD) {
            uses[i] += by;
            let j = best[i].1;
            // Its steps on the slant joined on a side.
            if j != usize::MAX {
                let ((ax, az), (bx, bz)) = (g.at(i), g.at(j));
                if ax != bx && az != bz
                    && let Some(m) = [(ax, bz), (bx, az)].into_iter().filter_map(|(x, z)| g.idx(x, z)).min_by(|a, b| step(*a).unwrap_or(99.0).total_cmp(&step(*b).unwrap_or(99.0)))
                    && !c.is(m, ROAD)
                {
                    uses[m] += by;
                }
            }
            i = j;
        }
    };
    for (k, v) in all.iter().enumerate() {
        if !keep[k] {
            continue;
        }
        if let Some(&end) = v.iter().filter(|&&i| balk[i] && best[i].0 < f32::MAX).min_by(|a, b| best[**a].0.total_cmp(&best[**b].0)) {
            tread(end, 1);
        }
    }
    // Two or three go on out of the village: the shortest ways to its rim,
    // far from one another.
    let mut edge: Vec<usize> = (0..n).filter(|&i| c.is(i, IN) && rim[i] <= 1.5 && best[i].0 < 160.0).collect();
    edge.sort_by(|a, b| best[*a].0.total_cmp(&best[*b].0).then(a.cmp(b)));
    let mut ways: Vec<(i32, i32)> = Vec::new();
    for i in edge {
        let (x, z) = g.at(i);
        if ways.len() < 3 && ways.iter().all(|w| (w.0 - x).pow(2) + (w.1 - z).pow(2) >= 110 * 110) {
            ways.push((x, z));
            tread(i, 3);
        }
    }
    // Each step of a track a block at most from the last, never under the
    // water its terrace holds.
    let mut trod: Vec<usize> = (0..n).filter(|&i| uses[i] > 0 && best[i].1 != usize::MAX).collect();
    trod.sort_by(|a, b| best[*a].0.total_cmp(&best[*b].0));
    for i in trod {
        let from = high[best[i].1];
        let least = if label[i] != 0 && terrace[label[i] as usize - 1] { level[label[i] as usize - 1] } else { i32::MIN };
        high[i] = high[i].clamp(from - 1, from + 1).max(least);
    }
    let mut track = vec![false; n];
    for i in 0..n {
        if uses[i] == 0 {
            continue;
        }
        track[i] = true;
        // Two wide where many go.
        if uses[i] >= 3 && label[i] == 0 {
            for j in g.near(i, &[(1, 0), (0, 1)]) {
                if label[j] == 0 && step(j).is_some() && high[j] == high[i] {
                    track[j] = true;
                }
            }
        }
    }
    let at = |i: usize| { let (x, z) = g.at(i); [x, z] };
    for (i, h) in high.iter().enumerate() {
        if *h != c.floor[i] {
            heights.insert(g.at(i), *h);
        }
    }
    let mut out = Vec::new();
    for (k, v) in all.iter().enumerate() {
        if !keep[k] || v.is_empty() {
            continue;
        }
        let s = &seeds[k];
        let mut r = Rng::at(c.seed, [s.x as i32, 87, s.z as i32]);
        // A hedge along the outside of the last ones, most often; round
        // another field now and then.
        let last = deep[k] < 3.0;
        let hedged = !terrace[k] && r.chance(if last { 0.7 } else { 0.22 });
        let edge: Vec<usize> = v.iter().copied().filter(|i| balk[*i] && !track[*i]).collect();
        out.push(Parcel {
            cells: v.iter().filter(|i| !balk[**i] && !track[**i]).map(|i| at(*i)).collect(),
            hedge: edge.iter().copied().filter(|&i| hedged && (!last || g.near(i, &N8).any(|j| label[j] == 0 && within[j] < 5.0))).map(at).collect(),
            balk: edge.into_iter().map(at).collect(),
            level: terrace[k].then_some(level[k]),
            along: s.t,
            at: [s.x as i32, s.z as i32],
            crop: crop[k].clone(),
        });
    }
    (out, (0..n).filter(|&i| track[i]).map(at).collect())
}

/// Where people cut across the open ground: from each door the shortest
/// ways to the nearest others, a step on grass a third longer than on a
/// road, so that they leave it only where it is worth it.
fn worn(c: &Ctx, placed: &[Placement], gardens: &[Garden], parcels: &[Parcel]) -> Vec<([i32; 2], u8)> {
    let g = &c.g;
    let mut shut = vec![false; g.len()];
    for p in gardens.iter().flat_map(|v| &v.cells).chain(parcels.iter().flat_map(|p| p.cells.iter().chain(&p.balk))) {
        if let Some(i) = g.idx(p[0], p[1]) {
            shut[i] = true;
        }
    }
    let ends: Vec<usize> = placed.iter().filter_map(|p| { let f = p.front(); g.idx(f[0], f[1]) }).chain(gardens.iter().filter_map(|v| v.gate).filter_map(|(p, s)| g.idx(p[0] + s.step()[0], p[1] + s.step()[1]))).collect();
    let goal: HashSet<usize> = ends.iter().copied().collect();
    let mut traffic: HashMap<usize, u32> = HashMap::new();
    for &from in &ends {
        let mut best: HashMap<usize, (u32, usize)> = HashMap::from([(from, (0, usize::MAX))]);
        let mut heap = BinaryHeap::from([Reverse((0u32, from as u32))]);
        let mut found = 0;
        while let Some(Reverse((d, i))) = heap.pop() {
            let i = i as usize;
            if d > best[&i].0 {
                continue;
            }
            if d > 48 * 10 || found >= 5 {
                break;
            }
            if i != from && goal.contains(&i) {
                found += 1;
                let mut j = i;
                while j != usize::MAX {
                    if !c.is(j, ROAD) {
                        *traffic.entry(j).or_default() += 1;
                    }
                    j = best[&j].1;
                }
            }
            for (k, s) in N8.iter().enumerate() {
                let Some(j) = g.by(i, *s) else { continue };
                if shut[j] || c.is(j, BUILT | WET | KEPT) || (c.floor[j] - c.floor[i]).abs() > 1 || (k >= 4 && g.near(i, &[(s.0, 0), (0, s.1)]).any(|m| shut[m] || c.is(m, BUILT))) {
                    continue;
                }
                let t = d + if c.is(j, ROAD) { 10 } else { 13 } * if k < 4 { 10 } else { 14 } / 10;
                if best.get(&j).is_none_or(|b| t < b.0) {
                    best.insert(j, (t, i));
                    heap.push(Reverse((t, j as u32)));
                }
            }
        }
    }
    let mut out: Vec<([i32; 2], u8)> = traffic.into_iter().map(|(i, n)| { let (x, z) = g.at(i); ([x, z], n.min(9) as u8) }).collect();
    out.sort_unstable();
    out
}

/// What the land needs to know of the village.
pub struct Village<'a> {
    pub area: &'a Area,
    pub placed: &'a [Placement],
    /// The stalls and lanterns.
    pub props: &'a [Placement],
    pub roads: &'a HashMap<(i32, i32), RoadKind>,
    /// Columns kept for the walls and the like.
    pub kept: &'a Cells,
    pub theme: &'a Theme,
    pub density: f32,
    pub seed: u64,
}

/// The gardens of `v`, on `ground` as its buildings and roads leave it.
pub fn plan_gardens(ground: &dyn Ground, v: &Village, style: &LandStyle) -> Vec<Garden> {
    gardens(&Ctx::new(ground, v.area, v.placed, v.props, v.roads, v.kept, v.seed), v.placed, v.theme, style, v.density)
}

/// The fields of `v` and the ground worn between its houses, given its
/// gardens; the heights its fields are levelled to go in `heights`.
pub fn plan_fields(ground: &dyn Ground, v: &Village, style: &LandStyle, gardens: Vec<Garden>, share: f32, painted: bool, heights: &mut HashMap<(i32, i32), i32>) -> Land {
    let c = Ctx::new(ground, v.area, v.placed, v.props, v.roads, v.kept, v.seed);
    let (parcels, tracks) = fields(&c, &gardens, style, share, painted, heights);
    let worn = worn(&c, v.placed, &gardens, &parcels);
    Land { gardens, parcels, tracks, worn }
}

// ------------------------------------------------------------- the blocks --

/// The land laid in blocks.
struct Pen<'a, 'b> {
    b: &'a mut Builder<'b>,
    /// The land before the village, whose own ground its plants keep.
    before: &'a dyn Ground,
    c: &'a Ctx,
    style: &'a LandStyle,
    /// The columns people walk: the roads, before the doors, the tracks.
    way: &'a [bool],
    /// The Path tool's paths, whose columns no branch reaches into.
    paths: &'a Paths,
}

const GRASS: &str = "minecraft:grass_block[snowy=false]";
/// Water a crop hides: a slab level with the earth, of its colour when wet,
/// full of water, which farmland drinks from as from any other.
const SOAK: &str = "minecraft:dark_oak_slab[type=top,waterlogged=true]";

/// Whether `state` waters the farmland round it.
fn wet(state: &str) -> bool {
    state.starts_with("minecraft:water") || state == SOAK
}

/// Whether plants grow on `state`: grass and earth, a mod's too, not those
/// that are worked or walked on.
pub(super) fn grows(state: &str) -> bool {
    is_soil(state) && !state.contains("farmland") && !state.contains("dirt_path")
}

impl Pen<'_, '_> {
    fn rng(&self, i: usize, k: i32) -> Rng {
        let (x, z) = self.c.g.at(i);
        Rng::at(self.c.seed, [x, k, z])
    }

    /// Whether nothing stands on column `i` yet, two blocks up.
    fn clear(&self, i: usize) -> bool {
        let (x, z) = self.c.g.at(i);
        let f = self.c.floor[i];
        (f..f + 2).all(|y| self.b.get([x, y, z]).is_none_or(|s| s == "minecraft:air"))
    }

    /// The block `up` over the ground of column `i`.
    fn set(&mut self, i: usize, up: i32, state: &str) {
        let (x, z) = self.c.g.at(i);
        self.b.set([x, self.c.floor[i] + up, z], state, None);
    }

    fn get(&self, i: usize, up: i32) -> Option<&str> {
        let (x, z) = self.c.g.at(i);
        self.b.get([x, self.c.floor[i] + up, z])
    }

    fn soil(&mut self, i: usize, state: &str) {
        self.set(i, -1, state);
    }

    /// What the land of column `i` is made of on top, before the village:
    /// what lies there too where the village raises or cuts it.
    fn own(&self, i: usize) -> String {
        let (x, z) = self.c.g.at(i);
        self.before.block(x, self.before.floor(x, z) - 1, z).state().to_owned()
    }

    /// Whether plants grow on the ground of column `i` as it is.
    fn earthy(&self, i: usize) -> bool {
        match self.get(i, -1) {
            Some(s) => grows(s),
            None => grows(&self.own(i)),
        }
    }

    /// Ground that plants stand on: the land's own where it is of grass or
    /// earth, else grass.
    fn grass(&mut self, i: usize) {
        if !self.earthy(i) {
            let own = self.own(i);
            self.soil(i, if grows(&own) { own.as_str() } else { GRASS });
        }
    }

    /// Earth worn by feet: of one kind in patches, a stray block now and
    /// then.
    fn earth(&mut self, i: usize, r: &mut Rng) {
        self.worn(i, r, false);
    }

    /// [`Pen::earth`], or a `track`'s.
    fn worn(&mut self, i: usize, r: &mut Rng, track: bool) {
        let (x, z) = self.c.g.at(i);
        let e = patch(if track { &self.style.tracks } else { &self.style.earth }, self.c.seed, x, z, r).to_owned();
        self.soil(i, &e);
    }

    /// A plant two blocks high.
    fn tall(&mut self, i: usize, id: &str) {
        let id = full_id(id);
        self.set(i, 0, &format!("{id}[half=lower]"));
        self.set(i, 1, &format!("{id}[half=upper]"));
    }

    /// Rid column `i`, for what is set on it, of the upper half of a plant;
    /// a branch over it stays.
    fn clip(&mut self, i: usize) {
        if !self.get(i, 1).is_some_and(|s| s.contains("leaves")) {
            self.set(i, 1, "minecraft:air");
        }
    }

    fn leaves(&mut self, i: usize, up: i32, id: &str) {
        self.set(i, up, &format!("{id}[distance=1,persistent=true,waterlogged=false]"));
    }

    /// A bush, or a tuft: what grows wild, by the draw `r`.
    fn wild(&mut self, i: usize, r: &mut Rng, lush: f32) {
        self.grass(i);
        let (x, z) = self.c.g.at(i);
        // Flowers of a kind stand together.
        let patch = ((noise(self.c.seed ^ 0x19, x as f32, z as f32, 11.0) + 1.0) * 6.0) as usize;
        let bloom = noise(self.c.seed ^ 0x1d, x as f32, z as f32, 6.0) > 0.12;
        match r.below(100) {
            0..=56 => self.set(i, 0, "minecraft:short_grass"),
            57..=66 => self.set(i, 0, "minecraft:fern"),
            67..=74 => self.tall(i, "tall_grass"),
            75..=77 if lush > 0.5 => self.tall(i, "large_fern"),
            78..=93 if bloom && !self.style.flowers.is_empty() => {
                let f = full_id(&self.style.flowers[patch % self.style.flowers.len()]);
                self.set(i, 0, &f);
            }
            78..=93 => self.set(i, 0, "minecraft:short_grass"),
            94..=96 if lush > 0.4 && !self.style.tall_flowers.is_empty() => {
                let f = self.style.tall_flowers[patch % self.style.tall_flowers.len()].clone();
                self.tall(i, &f);
            }
            _ if lush > 0.3 => {
                let id = if r.chance(0.3) { "minecraft:flowering_azalea_leaves" } else { "minecraft:oak_leaves" };
                self.leaves(i, 0, id);
            }
            _ => {}
        }
    }

    /// Tree `def` standing on column `i`, where its trunk is clear and it
    /// has room for most of itself: says whether it stands. Its wood keeps
    /// off the houses and the stalls, its leaves out from under their
    /// roofs; and what has no room takes along all it bore, so that no
    /// part of the tree hangs loose.
    fn tree(&mut self, i: usize, def: &ObjectDef) -> bool {
        let (x, z) = self.c.g.at(i);
        let f = self.c.floor[i];
        if !(f..f + 4).all(|y| self.b.get([x, y, z]).is_none_or(|s| s == "minecraft:air" || !s.contains("_log") && (s.contains("grass") || s.contains("fern")))) {
            return false;
        }
        let [w, h, l] = def.size.map(|s| s as usize);
        let falls = |s: &str| s.starts_with("minecraft:pink_petals") || s.starts_with("minecraft:leaf_litter");
        // Its blocks that have room, those nothing is known to hold yet, and
        // how many it has over the ground in all.
        let (mut room, mut loose, mut whole) = (Vec::new(), HashSet::new(), 0);
        for y in 0..h {
            for dz in 0..l {
                for dx in 0..w {
                    let k = def.at(dx, y, dz);
                    if k == 0 {
                        continue;
                    }
                    let state = def.palette[k as usize].as_str();
                    let p = [x + dx as i32 - def.anchor[0] as i32, f + y as i32 - def.anchor[1] as i32, z + dz as i32 - def.anchor[2] as i32];
                    let there = self.b.get(p).unwrap_or("minecraft:air");
                    let own = self.c.g.idx(p[0], p[2]);
                    if falls(state) {
                        // What falls from it lies on the earth beside it,
                        // off the ways.
                        if !own.is_some_and(|j| p[1] == self.c.floor[j] && !self.way[j] && !self.c.is(j, WET | BUILT) && self.get(j, 0).is_none_or(|s| s == "minecraft:air") && self.earthy(j)) {
                            continue;
                        }
                    } else {
                        whole += usize::from(p[1] >= f);
                        // No branch in the way of who walks under it, nor
                        // lying on a path or a bed.
                        if self.paths.clears(p) || own.is_some_and(|j| self.way[j] && p[1] < self.c.floor[j] + 3 || p[1] == self.c.floor[j] && (p[0], p[2]) != (x, z) && !self.earthy(j)) {
                            continue;
                        }
                        // Over a house, its leaves alone, and over the roof.
                        if own.is_some_and(|j| self.c.is(j, BUILT)) && (!state.contains("leaves") || self.covered(p)) {
                            continue;
                        }
                        // (Into the crown of the tree beside it.)
                        if there.contains("leaves") || there.contains("_log") || there.contains("_wood") {
                            loose.insert(p);
                            continue;
                        }
                    }
                    // (Never into the ground but at its foot.)
                    let free = there == "minecraft:air" || there.contains("grass") && !there.contains("block") || there.contains("fern");
                    if !free || self.b.ground.floor(p[0], p[2]) > p[1] && (p[0], p[2]) != (x, z) {
                        continue;
                    }
                    if !falls(state) {
                        loose.insert(p);
                    }
                    room.push((p, state));
                }
            }
        }
        // What its foot still holds, each block by the side of another.
        let (mut held, mut todo) = (0, vec![[x, f, z]]);
        while let Some(p) = todo.pop() {
            if loose.remove(&p) {
                held += usize::from(p[1] >= f);
                todo.extend(SIDES.map(|(dx, dy, dz)| [p[0] + dx, p[1] + dy, p[2] + dz]));
            }
        }
        // A third of it gone, it would look hewn: it stands elsewhere.
        if held * 3 < whole * 2 {
            return false;
        }
        for (p, state) in room {
            if !loose.contains(&p) {
                let state = if state.contains("leaves") { set_property(state, "persistent", "true") } else { state.to_owned() };
                self.b.set(p, &state, None);
            }
        }
        self.soil(i, "minecraft:dirt");
        true
    }

    /// Whether a building has a block over `p`: a roof, an upper floor.
    fn covered(&self, p: [i32; 3]) -> bool {
        (1..32).any(|up| self.b.get([p[0], p[1] + up, p[2]]).is_some_and(|s| !is_air(s) && !s.contains("leaves")))
    }

    /// Whether water in the ground of column `i` stays there.
    fn holds(&self, i: usize) -> bool {
        self.c.g.near(i, &N4).count() == 4 && self.c.g.near(i, &N4).all(|j| self.c.floor[j] >= self.c.floor[i] && !self.get(j, self.c.floor[i] - self.c.floor[j] - 1).is_some_and(|s| s == "minecraft:air"))
    }

    fn water(&mut self, i: usize) {
        self.soil(i, "minecraft:water[level=0]");
    }

    /// Water within reach of every worked column of `beds`, hidden among
    /// `spots` (see [`SOAK`]), in as few of them as do.
    fn watered(&mut self, beds: &[usize], spots: &[usize]) {
        let g = self.c.g;
        let near = |c: &Ctx, w: usize, i: usize| {
            let (a, b) = (g.at(w), g.at(i));
            (a.0 - b.0).abs() <= 4 && (a.1 - b.1).abs() <= 4 && (0..=1).contains(&(c.floor[w] - c.floor[i]))
        };
        let mut dry: Vec<usize> = beds.to_vec();
        while !dry.is_empty() {
            let best = spots.iter().copied().filter(|&w| self.holds(w) && self.get(w, -1).is_none_or(|s| !wet(s))).map(|w| (dry.iter().filter(|&&i| near(self.c, w, i)).count(), w)).max();
            let Some((_, w)) = best.filter(|b| b.0 > 0) else { break };
            self.soil(w, SOAK);
            self.set(w, 0, "minecraft:air");
            dry.retain(|&i| !near(self.c, w, i));
        }
        // Too far from any: left as grass.
        for i in dry {
            self.grass(i);
            self.set(i, 0, "minecraft:short_grass");
        }
    }

    /// Crop `name` on column `i`, about ripe by `ripe` (0–1).
    fn crop(&mut self, i: usize, name: &str, ripe: f32, r: &mut Rng) {
        let age = |top: f32, r: &mut Rng| ((top * ripe + r.float() * 1.6 - 0.8).round()).clamp(0.0, top) as u32;
        self.soil(i, "minecraft:farmland[moisture=7]");
        match name {
            "carrots" | "potatoes" | "wheat" => {
                let a = age(7.0, r);
                self.set(i, 0, &format!("minecraft:{name}[age={a}]"));
            }
            "beetroots" => {
                let a = age(3.0, r);
                self.set(i, 0, &format!("minecraft:beetroots[age={a}]"));
            }
            "pumpkins" | "melons" => {
                if r.chance(0.3) {
                    self.soil(i, "minecraft:dirt");
                    self.set(i, 0, if name == "melons" { "minecraft:melon" } else { "minecraft:pumpkin" });
                } else if r.chance(0.6) {
                    self.set(i, 0, if name == "melons" { "minecraft:melon_stem[age=6]" } else { "minecraft:pumpkin_stem[age=6]" });
                } else {
                    self.grass(i);
                    self.set(i, 0, "minecraft:short_grass");
                }
            }
            "berries" => {
                self.grass(i);
                self.set(i, 0, if r.chance(0.5) { "minecraft:sweet_berry_bush[age=3]" } else { "minecraft:sweet_berry_bush[age=2]" });
            }
            _ => {
                // Herbs; ferns alone with a pack that has no flower.
                self.grass(i);
                let fern = r.chance(0.45) || self.style.flowers.is_empty();
                let f = if fern { "fern" } else { self.style.flowers[r.below(self.style.flowers.len() as u32) as usize].as_str() };
                let f = full_id(f);
                self.set(i, 0, &f);
            }
        }
    }
}

/// The state of a fence or a wall `id` joined that way (north, east,
/// south, west).
fn joined(id: &str, [n, e, s, w]: [bool; 4]) -> String {
    if id.ends_with("_wall") {
        let side = |on: bool| if on { "low" } else { "none" };
        let up = !(n && s && !e && !w || e && w && !n && !s);
        format!("{id}[east={},north={},south={},up={up},waterlogged=false,west={}]", side(e), side(n), side(s), side(w))
    } else {
        format!("{id}[east={e},north={n},south={s},waterlogged=false,west={w}]")
    }
}

/// The fences, hedges and walls round the gardens.
fn lay_fences(p: &mut Pen, gardens: &[Garden]) {
    let g = p.c.g;
    // Every post first (a step in the land takes two, so that the next one
    // up joins it), then their states, each joined to its neighbours.
    let mut posts: HashMap<[i32; 3], String> = HashMap::new();
    for v in gardens.iter().filter(|v| !v.fence.is_empty()) {
        let hedge = v.style.ends_with("_leaves");
        for q in &v.fence {
            let Some(i) = g.idx(q[0], q[1]) else { continue };
            if !p.clear(i) {
                continue;
            }
            let f = p.c.floor[i];
            let up = g.near(i, &N4).filter(|j| v.fence.contains(&{ let (x, z) = g.at(*j); [x, z] })).map(|j| p.c.floor[j]).max().unwrap_or(f);
            let tall = if up == f + 1 { 2 } else { 1 };
            p.grass(i);
            if hedge {
                let mut r = p.rng(i, 97);
                let high = tall.max(if noise(p.c.seed ^ 0x33, q[0] as f32, q[1] as f32, 5.0) > 0.25 { 2 } else { 1 });
                for k in 0..high {
                    let id = if r.chance(0.12) { "minecraft:flowering_azalea_leaves" } else { v.style.as_str() };
                    p.leaves(i, k, id);
                }
            } else {
                for k in 0..tall {
                    posts.insert([q[0], f + k, q[1]], v.style.clone());
                }
            }
        }
        // Its last post up to the house's wall, under the eaves.
        for q in &v.fence {
            for d in N4 {
                let mut c = (q[0] + d.0, q[1] + d.1);
                for _ in 0..2 {
                    let Some(i) = g.idx(c.0, c.1).filter(|&i| p.c.is(i, BUILT)) else { break };
                    let Some(k) = g.idx(q[0], q[1]) else { break };
                    let f = p.c.floor[k];
                    if p.b.get([c.0, f, c.1]).is_some_and(|s| s != "minecraft:air") || (p.c.floor[i] - f).abs() > 0 {
                        break;
                    }
                    if hedge {
                        p.b.set([c.0, f, c.1], &format!("{}[distance=1,persistent=true,waterlogged=false]", v.style), None);
                    } else {
                        posts.insert([c.0, f, c.1], v.style.clone());
                    }
                    c = (c.0 + d.0, c.1 + d.1);
                }
            }
        }
        if let Some((q, s)) = v.gate {
            let Some(i) = g.idx(q[0], q[1]) else { continue };
            let f = p.c.floor[i];
            posts.remove(&[q[0], f + 1, q[1]]);
            let wood = if v.style.ends_with("_fence") { v.style.trim_end_matches("_fence").to_owned() } else { "minecraft:spruce".to_owned() };
            p.set(i, 0, &format!("{wood}_fence_gate[facing={},in_wall=false,open=false,powered=false]", s.name()));
            p.set(i, 1, "minecraft:air");
            posts.remove(&[q[0], f, q[1]]);
        }
    }
    let solid = |b: &Builder, q: [i32; 3]| {
        b.get(q).is_some_and(|s| {
            let n = s.split('[').next().unwrap_or(s);
            n.ends_with("_fence_gate") || n.ends_with("_log") || n.ends_with("_planks") || n.ends_with("bricks") || n.ends_with("stone") || n.ends_with("terracotta") || n.ends_with("calcite") || n.ends_with("concrete") || n.ends_with("andesite") || n.ends_with("deepslate")
        })
    };
    let mut keys: Vec<[i32; 3]> = posts.keys().copied().collect();
    keys.sort_unstable();
    for q in keys {
        let to = |d: (i32, i32)| { let o = [q[0] + d.0, q[1], q[2] + d.1]; posts.contains_key(&o) || solid(p.b, o) };
        let state = joined(&posts[&q], [to((0, -1)), to((1, 0)), to((0, 1)), to((-1, 0))]);
        p.b.set(q, &state, None);
    }
}

/// What grows and stands in garden `v`.
fn lay_garden(p: &mut Pen, v: &Garden, trees: &[ObjectDef]) {
    let g = p.c.g;
    let mine: HashSet<usize> = v.cells.iter().filter_map(|q| g.idx(q[0], q[1])).collect();
    let fence: HashSet<usize> = v.fence.iter().filter_map(|q| g.idx(q[0], q[1])).collect();
    let mut inner: Vec<usize> = mine.iter().copied().filter(|i| !fence.contains(i)).collect();
    inner.sort_unstable();
    if inner.is_empty() {
        return;
    }
    let mut r = p.rng(inner[0], 101);
    // How deep in the garden each column is, from its outline and from its
    // house.
    let spread = |from: &dyn Fn(usize) -> bool| -> HashMap<usize, i32> {
        let mut d: HashMap<usize, i32> = HashMap::new();
        let mut todo: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
        for &i in &inner {
            if g.near(i, &N4).any(from) {
                d.insert(i, 1);
                todo.push_back(i);
            }
        }
        while let Some(i) = todo.pop_front() {
            for j in g.near(i, &N4) {
                if mine.contains(&j) && !fence.contains(&j) && !d.contains_key(&j) {
                    d.insert(j, d[&i] + 1);
                    todo.push_back(j);
                }
            }
        }
        d
    };
    let edge = spread(&|j| fence.contains(&j) || !mine.contains(&j) && !p.c.is(j, BUILT));
    let wall = spread(&|j| p.c.is(j, BUILT));
    let deep = |i: usize| edge.get(&i).copied().unwrap_or(9);
    let off = |i: usize| wall.get(&i).copied().unwrap_or(9);
    let heart = *inner.iter().max_by_key(|&&i| (deep(i).min(4) * 4 + off(i).min(5), i)).expect("some");
    // The way in: from its gate (else its house) to its heart.
    let start = v.gate.and_then(|(q, s)| g.idx(q[0] - s.step()[0], q[1] - s.step()[1])).filter(|i| inner.binary_search(i).is_ok()).unwrap_or_else(|| *inner.iter().min_by_key(|&&i| (off(i), i)).expect("some"));
    let mut path: HashSet<usize> = HashSet::new();
    {
        let mut from: HashMap<usize, usize> = HashMap::from([(start, start)]);
        let mut todo = std::collections::VecDeque::from([start]);
        while let Some(i) = todo.pop_front() {
            if i == heart {
                break;
            }
            for j in g.near(i, &N4) {
                if inner.binary_search(&j).is_ok() && !from.contains_key(&j) {
                    from.insert(j, i);
                    todo.push_back(j);
                }
            }
        }
        let mut i = heart;
        while let Some(&q) = from.get(&i) {
            path.insert(i);
            if q == i {
                break;
            }
            i = q;
        }
    }
    let n = inner.len();
    let kind = if n < 14 { "flowers" } else { draw(&p.style.gardens, &mut r) }.to_owned();
    for &i in &inner {
        if p.clear(i) {
            p.grass(i);
        }
    }
    let (hx, hz) = g.at(heart);
    let mut done: HashSet<usize> = HashSet::new();
    // A tree, off the house and the way in.
    let plant = |p: &mut Pen, r: &mut Rng, done: &mut HashSet<usize>, most: usize| {
        let mut put: Vec<(i32, i32)> = Vec::new();
        let mut spots = inner.clone();
        r.shuffle(&mut spots);
        for i in spots {
            let (x, z) = g.at(i);
            if put.len() >= most || trees.is_empty() {
                break;
            }
            if deep(i) < 2 || off(i) < 3 || path.contains(&i) || done.contains(&i) || put.iter().any(|q| (q.0 - x).pow(2) + (q.1 - z).pow(2) < 22) {
                continue;
            }
            let t = r.below(trees.len() as u32) as usize;
            if p.tree(i, &trees[t]) {
                put.push((x, z));
                done.insert(i);
                for j in g.near(i, &N8) {
                    if inner.binary_search(&j).is_ok() && done.insert(j) && p.clear(j) && r.chance(0.6) {
                        let s = if p.style.petals { format!("minecraft:pink_petals[facing=north,flower_amount={}]", 1 + r.below(4)) } else { "minecraft:short_grass".to_owned() };
                        p.set(j, 0, &s);
                    }
                }
            }
        }
        put.len()
    };
    match kind.as_str() {
        "beds" => {
            if n >= 52 && r.chance(0.4) {
                plant(p, &mut r, &mut done, 1);
            }
            // Its rows: along the house, along the garden, or round it.
            let (mut sx, mut sz, mut xx, mut zz, mut xz) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for &i in &inner {
                let (x, z) = g.at(i);
                sx += (x - hx) as f32;
                sz += (z - hz) as f32;
            }
            let (mx, mz) = (sx / n as f32, sz / n as f32);
            for &i in &inner {
                let (x, z) = g.at(i);
                let (a, b) = ((x - hx) as f32 - mx, (z - hz) as f32 - mz);
                xx += a * a;
                zz += b * b;
                xz += a * b;
            }
            let main = 0.5 * (2.0 * xz).atan2(xx - zz);
            let how = r.below(10);
            let angle = if how < 3 { 0.0 } else if how < 5 { std::f32::consts::FRAC_PI_2 } else { main };
            let (ca, sa) = (angle.cos(), angle.sin());
            let bed = 2.0 + r.below(2) as f32;
            let key = r.next_u64();
            let row = |i: usize| -> (f32, i32) {
                let (x, z) = g.at(i);
                let t = if how >= 8 {
                    deep(i) as f32 - 2.0
                } else {
                    let (a, b) = ((x - hx) as f32, (z - hz) as f32);
                    b * ca - a * sa + 1.3 * noise(key, x as f32, z as f32, 9.0) + 60.0
                };
                ((t).rem_euclid(bed + 1.0), (t / (bed + 1.0)).floor() as i32)
            };
            let (mut beds, mut ways) = (Vec::new(), Vec::new());
            for &i in &inner {
                if done.contains(&i) || !p.clear(i) {
                    continue;
                }
                let mut q = p.rng(i, 103);
                if off(i) <= 1 {
                    // Against the house: a border, or trodden earth.
                    if q.chance(0.35) { p.wild(i, &mut q, 0.2) } else if q.chance(0.4) { p.earth(i, &mut q) }
                    continue;
                }
                let (t, k) = row(i);
                if path.contains(&i) || t >= bed && deep(i) >= 2 {
                    p.soil(i, "minecraft:coarse_dirt");
                    ways.push(i);
                } else if deep(i) == 1 && how.is_multiple_of(2) {
                    if q.chance(0.6) {
                        p.wild(i, &mut q, 0.6);
                    }
                } else {
                    let what = draw(&p.style.crops, &mut Rng::at(key, [k, 7, how as i32])).to_owned();
                    let ripe = Rng::at(key, [k, 9, 1]).float() * 0.6 + 0.4;
                    p.crop(i, &what, ripe, &mut q);
                    if p.get(i, -1).is_some_and(|s| s.starts_with("minecraft:farmland")) {
                        beds.push(i);
                    }
                }
            }
            let spots: Vec<usize> = ways.iter().copied().chain(beds.iter().copied()).collect();
            p.watered(&beds, &spots);
            // The compost corner, furthest from the way in.
            let (gx, gz) = g.at(start);
            let dry = |p: &Pen, i: usize| !p.get(i, -1).is_some_and(wet);
            if let Some(&i) = inner.iter().filter(|&&i| deep(i) == 1 && off(i) > 1 && !done.contains(&i) && !path.contains(&i) && dry(p, i)).max_by_key(|&&i| { let (x, z) = g.at(i); ((x - gx).pow(2) + (z - gz).pow(2), i) }) {
                p.soil(i, "minecraft:coarse_dirt");
                p.clip(i);
                p.set(i, 0, "minecraft:composter[level=5]");
                if let Some(j) = g.near(i, &N4).find(|j| inner.binary_search(j).is_ok() && deep(*j) == 1 && !path.contains(j) && dry(p, *j)) {
                    p.soil(j, "minecraft:coarse_dirt");
                    p.clip(j);
                    p.set(j, 0, "minecraft:barrel[facing=up,open=false]");
                }
            }
        }
        "orchard" => {
            plant(p, &mut r, &mut done, 1 + n / 34);
            for &i in &inner {
                if done.contains(&i) || !p.clear(i) {
                    continue;
                }
                let mut q = p.rng(i, 103);
                if path.contains(&i) {
                    if q.chance(0.7) { p.earth(i, &mut q) }
                } else if q.chance(0.5) {
                    p.wild(i, &mut q, 0.3);
                }
            }
            if let Some(&i) = inner.iter().find(|&&i| deep(i) == 1 && !path.contains(&i) && p.clear(i)) {
                p.set(i, 0, "minecraft:barrel[facing=up,open=false]");
            }
        }
        "pond" => {
            // Water about its heart, where the land holds it.
            let want = 3 + r.below(6) as usize + n / 30;
            let f = p.c.floor[heart];
            let mut pond: Vec<usize> = Vec::new();
            let mut todo = vec![heart];
            let mut seen: HashSet<usize> = HashSet::from([heart]);
            while let Some(k) = (!todo.is_empty()).then(|| r.below(todo.len() as u32) as usize) {
                let i = todo.swap_remove(k);
                if pond.len() >= want {
                    break;
                }
                if p.c.floor[i] != f || !p.holds(i) || deep(i) < 2 || !p.clear(i) {
                    continue;
                }
                pond.push(i);
                for j in g.near(i, &N4) {
                    if inner.binary_search(&j).is_ok() && seen.insert(j) {
                        todo.push(j);
                    }
                }
            }
            let water: HashSet<usize> = pond.iter().copied().collect();
            for &i in &pond {
                p.water(i);
                done.insert(i);
                if r.chance(0.28) {
                    p.set(i, 0, "minecraft:lily_pad");
                }
            }
            for &i in &pond {
                for j in g.near(i, &N8) {
                    if water.contains(&j) || !done.insert(j) || inner.binary_search(&j).is_err() || !p.clear(j) {
                        continue;
                    }
                    let mut q = p.rng(j, 107);
                    if p.c.floor[j] == f && g.near(j, &N4).any(|m| water.contains(&m)) && q.chance(0.22) {
                        for k in 0..2 + q.below(2) as i32 {
                            p.set(j, k, "minecraft:sugar_cane[age=0]");
                        }
                    } else if q.chance(0.6) {
                        let s = draw(&p.style.stones, &mut q).to_owned();
                        p.soil(j, &s);
                        if q.chance(0.15) {
                            p.set(j, 0, "minecraft:moss_carpet");
                        }
                    } else {
                        p.wild(j, &mut q, 0.4);
                    }
                }
            }
            plant(p, &mut r, &mut done, 1);
            for &i in &inner {
                if done.contains(&i) || !p.clear(i) {
                    continue;
                }
                let mut q = p.rng(i, 103);
                let (x, z) = g.at(i);
                if path.contains(&i) {
                    // Stepping stones.
                    if (x + z).rem_euclid(2) == 0 {
                        let s = draw(&p.style.stones, &mut q).to_owned();
                        p.soil(i, &s);
                    }
                } else if q.chance(if deep(i) == 1 { 0.62 } else { 0.36 }) {
                    p.wild(i, &mut q, 0.7);
                }
            }
        }
        "yard" => {
            // Beaten earth, wider by its gate, and what is kept there.
            for &i in &inner {
                if !p.clear(i) {
                    continue;
                }
                let mut q = p.rng(i, 103);
                let (x, z) = g.at(i);
                let bare = noise(p.c.seed ^ 0x3b, x as f32, z as f32, 5.0) + if path.contains(&i) { 1.0 } else { 0.25 } - if deep(i) == 1 { 0.45 } else { 0.0 };
                if bare > 0.0 { p.earth(i, &mut q) } else if q.chance(0.5) { p.wild(i, &mut q, 0.4) }
            }
            let side: Vec<usize> = inner.iter().copied().filter(|&i| deep(i) == 1 && !path.contains(&i)).collect();
            let mut k = r.below(side.len().max(1) as u32) as usize;
            for what in 0..4 + n / 30 {
                k = (k + 3 + r.below(5) as usize) % side.len().max(1);
                let Some(&i) = side.get(k) else { break };
                p.clip(i);
                p.soil(i, "minecraft:coarse_dirt");
                match what % 4 {
                    0 => {
                        // Logs, one on another off the house (two hide its
                        // windows).
                        let axis = if r.chance(0.5) { "x" } else { "z" };
                        let high = 1 + r.below(2) as i32;
                        let high = if off(i) <= 1 { 1 } else { high };
                        for h in 0..high {
                            p.set(i, h, &format!("minecraft:spruce_log[axis={axis}]"));
                        }
                    }
                    1 => p.set(i, 0, "minecraft:hay_block[axis=y]"),
                    2 => p.set(i, 0, "minecraft:barrel[facing=up,open=false]"),
                    _ => p.set(i, 0, "minecraft:composter[level=3]"),
                }
            }
        }
        _ => {
            // Flowers, a kind to each patch.
            if n >= 40 && r.chance(0.5) {
                plant(p, &mut r, &mut done, 1);
            }
            let key = r.next_u64();
            for &i in &inner {
                if done.contains(&i) || !p.clear(i) {
                    continue;
                }
                let mut q = p.rng(i, 103);
                let (x, z) = g.at(i);
                if path.contains(&i) {
                    let s = if q.chance(0.5) { "minecraft:gravel".to_owned() } else { draw(&p.style.earth, &mut q).to_owned() };
                    p.soil(i, &s);
                    continue;
                }
                let patch = (noise(key, x as f32, z as f32, 4.0) * 5.0 + 10.0) as usize;
                if q.chance(0.62) && !p.style.flowers.is_empty() {
                    if q.chance(0.12) && !p.style.tall_flowers.is_empty() {
                        let f = p.style.tall_flowers[patch % p.style.tall_flowers.len()].clone();
                        p.tall(i, &f);
                    } else {
                        let f = full_id(&p.style.flowers[patch % p.style.flowers.len()]);
                        p.set(i, 0, &f);
                    }
                } else if q.chance(0.5) {
                    p.set(i, 0, "minecraft:short_grass");
                }
            }
        }
    }
}

/// A field in its crop.
fn lay_parcel(p: &mut Pen, v: &Parcel) {
    let g = p.c.g;
    let mut r = Rng::at(p.c.seed, [v.at[0], 109, v.at[1]]);
    let bend = (r.float() - 0.5) * 0.012;
    let ripe = 0.35 + 0.65 * r.float();
    let row = |i: usize| -> i32 {
        let (x, z) = g.at(i);
        let (dx, dz) = ((x - v.at[0]) as f32, (z - v.at[1]) as f32);
        let (u, s) = (dx * v.along[0] + dz * v.along[1], dz * v.along[0] - dx * v.along[1]);
        (s + bend * u * u + 200.0).floor() as i32
    };
    let cells: Vec<usize> = v.cells.iter().filter_map(|q| g.idx(q[0], q[1])).collect();
    let mut beds = Vec::new();
    // (A field's rows drink from hidden water nine blocks apart.)
    let bund: HashSet<usize> = v.balk.iter().filter_map(|q| g.idx(q[0], q[1])).collect();
    let even = 0.6 + 0.1 * ripe;
    for &i in &cells {
        if !p.clear(i) {
            continue;
        }
        let mut q = p.rng(i, 113);
        let k = row(i);
        let (x, z) = g.at(i);
        let (fx, fz) = (x as f32, z as f32);
        match v.crop.as_str() {
            "rice" | "ripe" => {
                // (Its water shows along the foot of its bunds, in stretches,
                // and in a pool now and then; the rest of it under the rice.)
                let foot = g.near(i, &N4).any(|j| bund.contains(&j)) && noise(p.c.seed ^ 0x89, fx, fz, 9.0) > 0.16;
                if foot || noise(p.c.seed ^ 0x81, fx, fz, 3.4) > 0.84 {
                    p.water(i);
                } else {
                    // One sheet: of an age, but for wide patches.
                    let age = if v.crop == "ripe" { 1.0 } else { even + 0.06 * noise(p.c.seed ^ 0x83, fx, fz, 9.0) };
                    p.soil(i, "minecraft:farmland[moisture=7]");
                    p.set(i, 0, &format!("minecraft:wheat[age={}]", (age * 7.0).round().clamp(0.0, 7.0) as u32));
                    beds.push(i);
                }
            }
            "flooded" => p.water(i),
            "stubble" => {
                let n = noise(p.c.seed ^ 0x85, fx, fz, 6.0);
                if n > -0.25 {
                    p.soil(i, if n > 0.2 { "minecraft:coarse_dirt" } else { "minecraft:rooted_dirt" });
                } else {
                    p.grass(i);
                }
                if q.chance(if n > -0.25 { 0.24 } else { 0.6 }) { p.set(i, 0, "minecraft:short_grass") }
            }
            // A meadow, mown in part: its grass standing in wide patches,
            // worn to the earth here and there.
            "hay" => {
                let n = noise(p.c.seed ^ 0x8b, fx, fz, 11.0);
                if noise(p.c.seed ^ 0x8d, fx, fz, 4.5) > 0.72 {
                    p.soil(i, "minecraft:coarse_dirt");
                } else {
                    p.grass(i);
                    if n > 0.05 {
                        if q.chance(0.1) { p.tall(i, "tall_grass") } else if q.chance(0.75) { p.set(i, 0, "minecraft:short_grass") }
                    } else if q.chance(0.08) {
                        p.set(i, 0, "minecraft:short_grass");
                    }
                }
            }
            "fallow" => {
                let n = noise(p.c.seed ^ 0x87, fx, fz, 5.0);
                p.grass(i);
                if n > 0.55 {
                    p.soil(i, "minecraft:coarse_dirt");
                } else if q.chance(0.3) && !p.style.flowers.is_empty() {
                    // In flower, two kinds in drifts.
                    let m = (v.at[0] + v.at[1]).unsigned_abs() as usize + (n > 0.0) as usize;
                    let f = full_id(&p.style.flowers[m % p.style.flowers.len()]);
                    p.set(i, 0, &f);
                } else if q.chance(0.6) {
                    p.wild(i, &mut q, 0.2);
                }
            }
            "ploughed" => p.soil(i, if k.rem_euclid(2) == 0 { "minecraft:coarse_dirt" } else if q.chance(0.7) { "minecraft:dirt" } else { "minecraft:rooted_dirt" }),
            crop => {
                if (x.rem_euclid(9), z.rem_euclid(9)) == (4, 4) && p.holds(i) {
                    p.soil(i, SOAK);
                } else if crop != "wheat" && k.rem_euclid(3) == 2 {
                    p.soil(i, "minecraft:coarse_dirt");
                } else {
                    p.crop(i, crop, ripe, &mut q);
                    beds.push(i);
                }
            }
        }
    }
    // The rows a step in the land keeps from it.
    if !beds.is_empty() {
        let drink: Vec<usize> = cells.iter().copied().filter(|&i| p.get(i, -1).is_some_and(wet)).collect();
        let c = p.c;
        let dry: Vec<usize> = beds.iter().copied().filter(|&i| {
            let a = g.at(i);
            !drink.iter().any(|&w| { let b = g.at(w); (a.0 - b.0).abs() <= 4 && (a.1 - b.1).abs() <= 4 && (0..=1).contains(&(c.floor[w] - c.floor[i])) })
        }).collect();
        p.watered(&dry, &dry);
    }
    // The bales where it is mown, in lines along the field.
    if v.crop == "hay" {
        let axis = if v.along[0].abs() > v.along[1].abs() { "z" } else { "x" };
        for &i in &cells {
            let (x, z) = g.at(i);
            let along = ((x - v.at[0]) as f32 * v.along[0] + (z - v.at[1]) as f32 * v.along[1]).floor() as i32;
            if row(i).rem_euclid(8) == 0 && along.rem_euclid(7) == 3 && noise(p.c.seed ^ 0x8b, x as f32, z as f32, 11.0) <= 0.05 && p.clear(i) && p.rng(i, 127).chance(0.85) {
                p.set(i, 0, &format!("minecraft:hay_block[axis={axis}]"));
            }
        }
    }
    // Its balk: grass gone wild, a hedge along one now and then; a
    // terrace's, trodden, stone at its foot where it drops.
    let hedge: HashSet<usize> = v.hedge.iter().filter_map(|q| g.idx(q[0], q[1])).collect();
    for i in v.balk.iter().filter_map(|q| g.idx(q[0], q[1])).collect::<Vec<_>>() {
        if !p.clear(i) {
            continue;
        }
        let mut q = p.rng(i, 131);
        if v.level.is_some() && q.chance(0.35) { p.soil(i, "minecraft:coarse_dirt") } else { p.grass(i) }
        if v.level.is_some() {
            let low = g.near(i, &N4).map(|j| p.c.floor[j]).min().unwrap_or(p.c.floor[i]);
            if p.c.floor[i] - low >= 3 {
                for k in 2..=p.c.floor[i] - low {
                    let s = draw(&p.style.stones, &mut q).to_owned();
                    p.set(i, -k, &s);
                }
            }
            if q.chance(0.3) { p.set(i, 0, "minecraft:short_grass") }
        } else if hedge.contains(&i) && q.chance(0.88) {
            let id = if q.chance(0.2) { "minecraft:flowering_azalea_leaves" } else { "minecraft:oak_leaves" };
            p.leaves(i, 0, id);
            if q.chance(0.3) { p.leaves(i, 1, "minecraft:oak_leaves") }
        } else if q.chance(0.72) {
            p.wild(i, &mut q, 0.35);
        }
    }
}

/// The ground between: worn by the doors and where people cut across,
/// overgrown along the fences and walls and away from the lanes, trees
/// where they have room, what a house keeps outside against its walls; all
/// of it thinner away from the houses. Returns the ground left wild, in rows
/// (see [`massif_core::structures::Structure::wild`]): none of the columns
/// `laid` before the land.
fn lay_between(p: &mut Pen, v: &Land, village: &Village, (trees, sparse): (&[ObjectDef], bool), avenue: &[ObjectDef], laid: &[bool]) -> Vec<[i32; 3]> {
    let g = p.c.g;
    let placed = village.placed;
    let n = g.len();
    let mut taken = vec![false; n];
    let mut fence = vec![false; n];
    for q in v.gardens.iter().flat_map(|v| &v.cells).chain(v.parcels.iter().flat_map(|v| v.cells.iter().chain(&v.balk))) {
        if let Some(i) = g.idx(q[0], q[1]) {
            taken[i] = true;
        }
    }
    for q in v.gardens.iter().flat_map(|v| &v.fence) {
        if let Some(i) = g.idx(q[0], q[1]) {
            fence[i] = true;
        }
    }
    let mut feet = vec![0.0f32; n];
    for (q, k) in &v.worn {
        if let Some(i) = g.idx(q[0], q[1]) {
            feet[i] = 0.35 + 0.13 * *k as f32;
        }
    }
    let mut track = vec![false; n];
    for q in &v.tracks {
        if let Some(i) = g.idx(q[0], q[1]) {
            track[i] = true;
        }
    }
    let house = g.away(|i| p.c.is(i, BUILT));
    let door = g.away(|i| p.c.is(i, DOOR));
    let lane = g.away(|i| p.c.is(i, ROAD));
    let wall = g.away(|i| p.c.is(i, BUILT) || fence[i]);
    let field = g.away(|i| taken[i] && !fence[i]);
    let worked = g.away(|i| track[i]);
    let rim = g.away(|i| !p.c.is(i, IN));
    // The tracks, those that leave fading at the rim.
    for i in 0..n {
        if track[i] && p.clear(i) {
            let mut q = p.rng(i, 137);
            if q.chance((rim[i] / 9.0).clamp(0.3, 0.97)) { p.worn(i, &mut q, true) }
        }
    }
    let free = |p: &Pen, i: usize| p.c.free(i) && !taken[i] && !track[i] && p.clear(i);
    // Trees first, for the room they need: the pack's own along its main
    // lane, in stretches, and round the buildings of its centre; one alone
    // by a lane, behind a garden or at the corner of a field; copses on the
    // ground too rough or too far to be worked.
    let main = g.away(|i| village.roads.get(&g.at(i)) == Some(&RoadKind::Main));
    let civic: Vec<&str> = village.theme.layout.as_ref().map_or(Vec::new(), |l| l.centre.iter().map(|c| c.kind.as_str()).collect());
    let mut heart = vec![false; n];
    for b in placed.iter().filter(|b| civic.contains(&b.kind.as_str())) {
        for z in b.min[2]..=b.max[2] {
            for x in b.min[0]..=b.max[0] {
                if let Some(i) = g.idx(x, z) {
                    heart[i] = true;
                }
            }
        }
    }
    let shrine = g.away(|i| heart[i]);
    let mut order: Vec<usize> = (0..n).filter(|&i| free(p, i) && house[i] >= 3.5 && lane[i] >= 2.0 && feet[i] == 0.0 && field[i] >= 2.0 && wall[i] >= 2.0).collect();
    Rng::at(p.c.seed, [7, 139, 7]).shuffle(&mut order);
    let mut stood: Vec<(i32, i32)> = Vec::new();
    // (As far as any two are kept apart below.)
    let mut about = About::new(26.0);
    let mut copses: Vec<Vec<(i32, i32)>> = Vec::new();
    // (The avenue before the rest.)
    for pass in 0..2 {
        for &i in &order {
            let (x, z) = g.at(i);
            let (fx, fz) = (x as f32, z as f32);
            let copse = noise(p.c.seed ^ 0x5d, fx, fz, 17.0);
            let own = !avenue.is_empty() && (shrine[i] <= 12.0 || main[i] <= 5.0 && noise(p.c.seed ^ 0x63, fx, fz, 34.0) > -0.05);
            if own != (pass == 0) {
                continue;
            }
            let mut wood = false;
            let apart = if own {
                if shrine[i] <= 12.0 { 6.5 } else { 8.0 }
            } else if !avenue.is_empty() && main[i] <= 9.0 {
                continue;
            } else if sparse {
                if house[i] > 9.0 || lane[i] <= 2.0 {
                    continue;
                }
                26.0
            } else if house[i] <= 20.0 && copse <= 0.5 {
                if lane[i] <= 5.0 || wall[i] <= 5.0 { 17.0 + 8.0 * noise(p.c.seed ^ 0x5f, fx, fz, 17.0).abs() } else { 26.0 }
            } else if copse > if avenue.is_empty() { 0.42 } else { 0.3 } {
                wood = true;
                4.6 + 4.0 * (0.8 - copse).max(0.0)
            } else if field[i] <= 4.0 || worked[i] <= 3.0 {
                24.0
            } else {
                continue;
            };
            let of = if own { avenue } else { trees };
            if of.is_empty() || about.near(fx, fz).any(|k| ((stood[k].0 - x) as f32).hypot((stood[k].1 - z) as f32) < apart) {
                continue;
            }
            let mut q = p.rng(i, 149);
            // The copses it would join: a dozen trees between them at most.
            let near: Vec<usize> = if wood { (0..copses.len()).filter(|&k| copses[k].iter().any(|s| ((s.0 - x) as f32).hypot((s.1 - z) as f32) < 13.0)).collect() } else { Vec::new() };
            if near.iter().map(|&k| copses[k].len()).sum::<usize>() >= near.first().map_or(1, |&k| 5 + (copses[k][0].0 + copses[k][0].1).rem_euclid(8) as usize) {
                continue;
            }
            // (Those of a copse of one or two kinds.)
            let kind = ((noise(p.c.seed ^ 0x61, fx, fz, 26.0) + 1.0) * of.len() as f32 * 0.5) as usize;
            let t = (kind + q.below(3) as usize) % of.len();
            if p.tree(i, &of[t]) {
                about.put(fx, fz, stood.len());
                stood.push((x, z));
                if wood {
                    let mut all = vec![(x, z)];
                    for k in near.into_iter().rev() {
                        all.splice(0..0, copses.swap_remove(k));
                    }
                    copses.push(all);
                }
            }
        }
    }
    let mut trunk = vec![false; n];
    for i in stood.iter().filter_map(|&(x, z)| g.idx(x, z)) {
        trunk[i] = true;
    }
    let shade = g.away(|i| trunk[i]);
    for i in 0..n {
        // (Under the eaves too: a building's box is wider than its walls.)
        let eaves = p.c.is(i, BUILT) && !p.c.is(i, WET | ROAD | DOOR) && p.clear(i) && p.get(i, -1).is_none();
        if !eaves && !free(p, i) {
            continue;
        }
        let (x, z) = g.at(i);
        let mut q = p.rng(i, 151);
        let clump = noise(p.c.seed ^ 0x6f, x as f32, z as f32, 5.0);
        // How trodden it is: by the doors, along the lanes, across.
        let apron = if door[i] <= 5.0 && lane[i] <= 3.0 { 0.36 } else { 0.0 };
        let trod = (0.95 * (-door[i] / 2.0).exp()).max(apron).max(feet[i]).max(if lane[i] <= 1.5 { 0.3 } else if lane[i] <= 2.5 { 0.1 } else { 0.0 }).max(if house[i] <= 1.5 { 0.3 } else { 0.0 });
        // (Its rim half grown over: grass comes up through it. On sand,
        // stone or snow, nothing: only gardens and fields bring earth.)
        let bare = trod + 0.4 * noise(p.c.seed ^ 0x73, x as f32, z as f32, 3.8) - 0.56;
        if (-0.12..0.12).contains(&bare) && trod > 0.12 {
            let green = grows(&p.own(i));
            if q.chance(0.5 + 2.5 * bare) { p.soil(i, "minecraft:coarse_dirt") } else if green { p.grass(i) }
            if green && q.chance(0.5) { p.set(i, 0, "minecraft:short_grass") }
            continue;
        }
        if bare > 0.0 {
            p.earth(i, &mut q);
            continue;
        }
        // How overgrown: more against a wall or a fence, under a tree, by a
        // field; less where feet pass; fading away from the houses.
        let far = (1.0 - (house[i] - 10.0) / 40.0).clamp(0.18, 1.0);
        let mut wild = 0.34 + 0.34 * clump;
        if wall[i] <= 1.5 { wild += 0.36 }
        if field[i] <= 2.5 { wild += 0.2 }
        if shade[i] <= 3.0 { wild += 0.2 }
        wild *= far * (1.0 - trod).max(0.0) * (rim[i] / 9.0).clamp(0.12, 1.0);
        let petals = shade[i] <= 3.5 && p.style.petals && q.chance(0.4);
        if !petals && q.float() >= wild || !grows(&p.own(i)) {
            continue;
        }
        if petals {
            p.grass(i);
            let s = format!("minecraft:pink_petals[facing={},flower_amount={}]", ["north", "east", "south", "west"][q.below(4) as usize], 1 + q.below(4));
            p.set(i, 0, &s);
        } else {
            p.wild(i, &mut q, if wall[i] <= 1.5 { 0.8 } else { 0.25 + 0.3 * clump });
        }
    }
    // What a house keeps outside against its walls, its front apart: its
    // wood, stacked; a water butt under the eaves; hay, a barrel.
    let plain = |s: &str| ["short_grass", "fern", "tall_grass", "large_fern", "pink_petals"].iter().any(|n| s.trim_start_matches("minecraft:").split('[').next() == Some(*n));
    let ready = |p: &Pen, i: usize| {
        !p.c.is(i, ROAD | DOOR | KEPT | WET | BUILT) && !track[i] && feet[i] == 0.0 && !fence[i]
            && p.get(i, 0).is_none_or(|s| s == "minecraft:air" || plain(s))
            && p.get(i, 1).is_none_or(|s| s == "minecraft:air" || plain(s))
            && p.get(i, -1).is_none_or(|s| !wet(s) && !s.starts_with("minecraft:farmland") && !s.starts_with("minecraft:dirt_path"))
    };
    // A window whose panes look out over column `i`, `up` over its ground,
    // from the wall on the side away from step `s` (past the plants that
    // grow before it).
    let window = |p: &Pen, i: usize, up: i32, s: [i32; 2]| {
        let (x, z) = g.at(i);
        let y = p.c.floor[i] + up;
        (1..4).filter_map(|d| p.b.get([x - s[0] * d, y, z - s[1] * d])).find(|b| *b != "minecraft:air" && massif_core::registry::plant_color(b).is_none()).is_some_and(|b| b.contains("glass"))
    };
    let mut outside = vec![false; n];
    let mut store = |p: &mut Pen, i: usize, what: &str, axis: &str| {
        outside[i] = true;
        p.set(i, 1, "minecraft:air");
        p.soil(i, "minecraft:coarse_dirt");
        match what {
            "log" => p.set(i, 0, &format!("minecraft:spruce_log[axis={axis}]")),
            "hay" => p.set(i, 0, "minecraft:hay_block[axis=y]"),
            "butt" => p.set(i, 0, "minecraft:water_cauldron[level=3]"),
            "barrel" => p.set(i, 0, "minecraft:barrel[facing=up,open=false]"),
            _ => p.set(i, 0, "minecraft:composter[level=2]"),
        }
    };
    for h in placed {
        let mut r = Rng::at(p.c.seed, [h.door[0], 157, h.door[2]]);
        let front = h.facing;
        let mut sides: Vec<Side> = Side::ALL.into_iter().filter(|s| *s != front).collect();
        r.shuffle(&mut sides);
        for (k, side) in sides.into_iter().enumerate() {
            let s = side.step();
            // The columns along that wall, a block out of its box.
            let run: Vec<Option<usize>> = if s[0] == 0 {
                let z = if s[1] > 0 { h.max[2] + 1 } else { h.min[2] - 1 };
                (h.min[0]..=h.max[0]).map(|x| g.idx(x, z)).collect()
            } else {
                let x = if s[0] > 0 { h.max[0] + 1 } else { h.min[0] - 1 };
                (h.min[2]..=h.max[2]).map(|z| g.idx(x, z)).collect()
            };
            if run.len() < 3 || r.chance(0.25) {
                continue;
            }
            let axis = if s[0] == 0 { "z" } else { "x" };
            if k == 0 {
                // Its wood, two to four blocks of it, some two high.
                let long = 2 + r.below(3) as usize;
                let at = r.below((run.len().saturating_sub(long)).max(1) as u32) as usize;
                for i in run.iter().skip(at).take(long).flatten().copied() {
                    if ready(p, i) {
                        let high = r.chance(0.55);
                        if window(p, i, 0, s) {
                            continue;
                        }
                        store(p, i, "log", axis);
                        if high && !window(p, i, 1, s) {
                            p.set(i, 1, &format!("minecraft:spruce_log[axis={axis}]"));
                        }
                    }
                }
            } else {
                let at = if r.chance(0.6) { 0 } else { run.len() - 1 };
                let what = ["butt", "barrel", "hay", "barrel", "compost"][r.below(5) as usize];
                if let Some(i) = run[at].filter(|&i| ready(p, i) && !window(p, i, 0, s)) {
                    store(p, i, what, axis);
                    let next = if at == 0 { 1 } else { at - 1 };
                    if r.chance(0.4)
                        && let Some(j) = run[next].filter(|&j| ready(p, j) && !window(p, j, 0, s))
                    {
                        store(p, j, "barrel", axis);
                    }
                }
            }
        }
    }
    // A cart where a track leaves its lane, its load on it.
    let mut carts: Vec<usize> = Vec::new();
    for i in 0..n {
        if !track[i] || lane[i] > 6.0 || lane[i] < 2.5 {
            continue;
        }
        let (x, z) = g.at(i);
        if carts.iter().any(|&j| { let (a, b) = g.at(j); (a - x).abs() + (b - z).abs() < 40 }) || !p.rng(i, 163).chance(0.35) {
            continue;
        }
        for (dx, dz) in [(2, 0), (-3, 0), (0, 2), (0, -3)] {
            let spot: Vec<usize> = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().filter_map(|(a, b)| g.idx(x + dx + a, z + dz + b)).filter(|&j| ready(p, j) && !taken[j] && !p.c.is(j, VERGE) && p.c.floor[j] == p.c.floor[i]).collect();
            if spot.len() == 4 {
                for (k, &j) in spot.iter().enumerate() {
                    outside[j] = true;
                    p.set(j, 0, "minecraft:spruce_slab[type=top,waterlogged=false]");
                    p.set(j, 1, if k == 0 || k == 3 { "minecraft:hay_block[axis=x]" } else { "minecraft:air" });
                }
                carts.push(i);
                break;
            }
        }
    }
    // The ground left wild: neither built on nor worked, no way over it,
    // nothing kept there. (A few blocks round the area too, for the
    // branches of the trees at its rim.)
    let wild = |x: i32, z: i32| match g.idx(x, z) {
        Some(i) => !p.c.is(i, ROAD | DOOR | BUILT | KEPT) && !laid[i] && !taken[i] && !fence[i] && !track[i] && feet[i] == 0.0 && !outside[i],
        None => !village.roads.contains_key(&(x, z)) && !village.kept.contains(&(x, z)),
    };
    const BRANCHES: i32 = 8;
    let mut rows: Vec<[i32; 3]> = Vec::new();
    for z in g.z0 - BRANCHES..g.z0 + g.h + BRANCHES {
        let mut from = None;
        for x in g.x0 - BRANCHES..=g.x0 + g.w + BRANCHES {
            let on = x < g.x0 + g.w + BRANCHES && wild(x, z);
            match from {
                None if on => from = Some(x),
                Some(x0) if !on => {
                    rows.push([x0, z, x - x0]);
                    from = None;
                }
                _ => {}
            }
        }
    }
    rows
}

/// Trees of the kinds named, a few of each, at `size` of the game's.
fn saplings(kinds: &[String], each: u64, size: f32) -> Vec<ObjectDef> {
    let mut out = Vec::new();
    for (k, name) in kinds.iter().enumerate() {
        let Some(t) = TreePreset::ALL.into_iter().find(|t| t.name().eq_ignore_ascii_case(name)) else { continue };
        for s in 0..each {
            let mut p = t.params_at(TreeScale::Game);
            p.seed = 40 + s * 31 + k as u64 * 7;
            p.height *= size;
            p.leaf_size *= size.sqrt();
            out.push(grow(&p, name));
        }
    }
    out
}

/// Lay a village's land: once its buildings, its roads and its props are, on
/// `ground` as they leave it, the land `before` them lending its own grass
/// and earth. Returns the ground it leaves wild, in rows (see
/// [`massif_core::structures::Structure::wild`]).
pub fn lay(b: &mut Builder, ground: &dyn Ground, before: &dyn Ground, v: &Village, land: &Land, style: &LandStyle) -> Vec<[i32; 3]> {
    let c = Ctx::new(ground, v.area, v.placed, v.props, v.roads, v.kept, v.seed);
    let mut way: Vec<bool> = (0..c.g.len()).map(|i| c.is(i, ROAD | DOOR)).collect();
    for i in land.tracks.iter().filter_map(|q| c.g.idx(q[0], q[1])) {
        way[i] = true;
    }
    let mut p = Pen { b, before, c: &c, style, way: &way, paths: &v.area.paths };
    // (A road's shoulders, a bench, a hay bale.)
    let laid: Vec<bool> = (0..c.g.len()).map(|i| (-1..3).any(|k| p.get(i, k).is_some())).collect();
    let fruit = saplings(&style.fruit, 3, 0.7);
    let trees = saplings(&style.trees, 3, 1.0);
    for f in &land.parcels {
        lay_parcel(&mut p, f);
    }
    lay_fences(&mut p, &land.gardens);
    for g in &land.gardens {
        lay_garden(&mut p, g, &fruit);
    }
    lay_between(&mut p, land, v, (&trees, style.sparse), &saplings(&style.avenue, 4, 1.0), &laid)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::plan::Plan;
    use super::super::{Params, Request, Stages, layout, pack, stages};
    use super::*;
    use crate::ground::WorldBlock;
    use massif_core::coords::BlockRect;
    use massif_core::settlements::{Mark, Shape};
    use std::path::PathBuf;

    /// Rolling country, `steep` times ten blocks from its hollows to its
    /// tops, a stream across it or none.
    struct Country {
        steep: f32,
        stream: bool,
    }

    impl Ground for Country {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            let f = self.floor(x, z);
            if self.stream && ((x - 60) as f32 + 12.0 * (z as f32 / 23.0).sin()).abs() < 5.0 { f + 3 } else { f }
        }
        fn floor(&self, x: i32, z: i32) -> i32 {
            let (x, z) = (x as f32, z as f32);
            let h = 5.0 * (x / 41.0).sin() * (z / 37.0).cos() + 2.0 * ((x + z) / 17.0).sin() + 1.5 * ((x - 2.0 * z) / 29.0).cos();
            80 + (self.steep * h).round() as i32
        }
        fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
            let (f, s) = (self.floor(x, z), self.surface(x, z));
            if y >= s { WorldBlock::Air } else if y >= f { WorldBlock::Water } else if y == f - 1 { WorldBlock::Solid("minecraft:grass_block[snowy=false]".into()) } else { WorldBlock::Solid("minecraft:dirt".into()) }
        }
    }

    /// The same country, gentle and dry, of one block all through.
    struct Plain(&'static str);

    impl Plain {
        const LAND: Country = Country { steep: 1.0, stream: false };
    }

    impl Ground for Plain {
        fn min_y(&self) -> i32 {
            Self::LAND.min_y()
        }
        fn max_y(&self) -> i32 {
            Self::LAND.max_y()
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            Self::LAND.surface(x, z)
        }
        fn floor(&self, x: i32, z: i32) -> i32 {
            Self::LAND.floor(x, z)
        }
        fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
            if y < self.floor(x, z) { WorldBlock::Solid(self.0.into()) } else { WorldBlock::Air }
        }
    }

    struct Temp(PathBuf);

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn themes(name: &str) -> (Temp, Vec<super::super::Theme>) {
        let dir = Temp(std::env::temp_dir().join(format!("massif-land-{name}-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dir.0);
        let roots = [super::super::japanese::write_japanese_pack(&dir.0.join("j")).unwrap(), super::super::medieval::write_medieval_pack(&dir.0.join("m")).unwrap()];
        let all = roots.iter().map(|r| pack::read_pack(r).unwrap().remove(0)).collect();
        (dir, all)
    }

    /// A village of `theme` round (0, 0) on `ground`, a main road through
    /// it, its Area painted as a wide disc or not: its stages, and its
    /// blocks over the land.
    fn village(theme: &super::super::Theme, ground: &dyn Ground, painted: bool, params: Params) -> (Stages, crate::vanilla::Built) {
        let marks = [Mark { step: "square".into(), shape: Shape::Point([0, 0]) }, Mark { step: "main_road".into(), shape: Shape::Line(vec![[-96, -20], [-6, 6], [90, -30]]) }];
        let mut plan: Plan = layout::plan(theme.layout.as_ref().unwrap(), &marks);
        (plan.curves, plan.painted) = (0.5, painted);
        let rect = BlockRect::new(-150, -130, 150, 130);
        let inside = move |x: i32, z: i32| rect.contains(x, z) && (!painted || (x * x) as f32 / (145.0 * 145.0) + (z * z) as f32 / (118.0 * 118.0) < 1.0);
        let req = Request { theme, rect, inside: &inside, seed: 5, params: Params { plan: Some(Box::new(plan)), houses: Some(34), houses_by_hand: true, fields: 0.8, ..params }, id: 1 };
        (stages(None, ground, &req).unwrap().0, super::super::build(None, ground, &req).unwrap())
    }

    /// What stands at each place, the village's blocks over the land as it
    /// leaves it.
    pub struct Laid<'a> {
        blocks: HashMap<[i32; 3], &'a str>,
        heights: &'a HashMap<(i32, i32), i32>,
        ground: &'a dyn Ground,
    }

    impl<'a> Laid<'a> {
        pub fn new(b: &'a crate::vanilla::Built, ground: &'a dyn Ground) -> Self {
            let mut blocks = HashMap::new();
            for s in &b.structure.sections {
                for &(k, v) in &s.blocks {
                    blocks.insert(s.block(k), b.structure.palette[v as usize].as_str());
                }
            }
            Laid { blocks, heights: &b.heights, ground }
        }

        fn floor(&self, x: i32, z: i32) -> i32 {
            self.heights.get(&(x, z)).copied().unwrap_or_else(|| self.ground.floor(x, z))
        }

        /// The leaves, the branches and the vines nothing holds: from side
        /// to side, through the village's blocks, none leads to one that
        /// rests on the land.
        pub fn loose(&self) -> Vec<[i32; 3]> {
            let solid = |p: &[i32; 3]| self.blocks.get(p).is_some_and(|s| !s.ends_with("air"));
            let mut todo: Vec<[i32; 3]> = self.blocks.keys().filter(|p| solid(p) && p[1] <= self.floor(p[0], p[2])).copied().collect();
            let mut held: HashSet<[i32; 3]> = todo.iter().copied().collect();
            while let Some(p) = todo.pop() {
                todo.extend(SIDES.map(|(dx, dy, dz)| [p[0] + dx, p[1] + dy, p[2] + dz]).into_iter().filter(|q| solid(q) && held.insert(*q)));
            }
            self.blocks.iter().filter(|(p, s)| ["leaves", "_wood", ":vine"].iter().any(|k| s.contains(k)) && !held.contains(*p)).map(|(p, _)| *p).collect()
        }

        /// The name of the block at `p`, without its namespace.
        fn at(&self, p: [i32; 3]) -> String {
            let full = self.state(p);
            full.split('[').next().unwrap_or("").trim_start_matches("minecraft:").to_owned()
        }

        fn state(&self, [x, y, z]: [i32; 3]) -> String {
            if let Some(s) = self.blocks.get(&[x, y, z]) {
                return (*s).to_owned();
            }
            match self.heights.get(&(x, z)) {
                Some(&h) if y >= h => "minecraft:air".into(),
                Some(&h) if y == h - 1 => "minecraft:grass_block".into(),
                Some(_) => "minecraft:dirt".into(),
                None => self.ground.block(x, y, z).state().to_owned(),
            }
        }
    }

    const CROPS: [&str; 6] = ["wheat", "carrots", "potatoes", "beetroots", "pumpkin_stem", "melon_stem"];
    const SOIL: [&str; 8] = ["grass_block", "dirt", "coarse_dirt", "rooted_dirt", "podzol", "moss_block", "mud", "farmland"];
    const SMALL: [&str; 18] = ["short_grass", "fern", "tall_grass", "large_fern", "rose_bush", "peony", "lilac", "poppy", "dandelion", "cornflower", "oxeye_daisy", "azure_bluet", "allium", "red_tulip", "pink_tulip", "white_tulip", "lily_of_the_valley", "pink_petals"];

    /// What does not hold in the game, or stands in the way, in a village.
    fn wrong(s: &Stages, b: &crate::vanilla::Built, ground: &dyn Ground) -> Vec<String> {
        let l = Laid::new(b, ground);
        let mut out = Vec::new();
        let air = |n: &str| n == "air" || n == "cave_air";
        let soft = |n: &str| air(n) || CROPS.contains(&n) || SMALL.contains(&n) || ["sweet_berry_bush", "sugar_cane", "lily_pad", "moss_carpet", "leaf_litter"].contains(&n);
        for (&[x, y, z], state) in &l.blocks {
            let n = state.split('[').next().unwrap_or("").trim_start_matches("minecraft:");
            let (under, over) = (l.at([x, y - 1, z]), l.at([x, y + 1, z]));
            let mut bad = |why: &str| out.push(format!("{n} at {x} {y} {z}: {why}"));
            let sides = N4.map(|d| [x + d.0, y, z + d.1]);
            if CROPS.contains(&n) && under != "farmland" {
                bad(&format!("on {under}, not on farmland"));
            }
            if n == "farmland" {
                // Wet as the game reads it: water within 4 blocks, at its
                // level or one above.
                if !(-4..=4).any(|dx| (-4..=4).any(|dz| (0..=1).any(|dy| { let s = l.state([x + dx, y + dy, z + dz]); s.starts_with("minecraft:water") || s.contains("waterlogged=true") }))) {
                    bad("dry: no water within 4 blocks");
                }
                if !soft(&over) {
                    bad(&format!("under {over}, it turns to dirt"));
                }
            }
            if n == "dirt_path" && ["log", "hay_block", "barrel", "composter", "cauldron", "leaves", "pumpkin"].iter().any(|k| over.ends_with(k)) {
                bad(&format!("under {over}, it turns to dirt"));
            }
            // Water stays where it is laid: no way out beside it or under it.
            if n == "water" || state.contains("waterlogged=true") && n.ends_with("_slab") {
                for p in sides.into_iter().chain([[x, y - 1, z]]) {
                    if soft(&l.at(p)) {
                        bad(&format!("runs out at {p:?}, through {}", l.at(p)));
                    }
                }
            }
            if n == "lily_pad" && under != "water" {
                bad(&format!("on {under}"));
            }
            if n == "sugar_cane" && under != "sugar_cane" && !(SOIL.contains(&under.as_str()) && N4.iter().any(|d| l.at([x + d.0, y - 1, z + d.1]) == "water")) {
                bad(&format!("on {under}, no water beside its foot"));
            }
            if (SMALL.contains(&n) || n == "sweet_berry_bush") && !state.contains("half=upper") && !SOIL.contains(&under.as_str()) {
                bad(&format!("on {under}"));
            }
            if state.contains("half=lower") && SMALL.contains(&n) && over != n {
                bad(&format!("its upper half is {over}"));
            }
        }
        // No tree's trunk nor branch over a house or a stall, and none of
        // it in the air by itself.
        for q in &b.land {
            let n = l.at(*q);
            if n.ends_with("_log") || n.ends_with("_wood") {
                out.push(format!("{n} in a building's columns at {q:?}"));
            }
        }
        let theirs = |q: &[i32; 3]| !b.land.contains(q) && s.buildings.placed.iter().chain(&s.props.placed).any(|p| (0..3).all(|k| (p.min[k]..=p.max[k]).contains(&q[k])));
        for q in l.loose().iter().filter(|q| !theirs(q)) {
            out.push(format!("nothing holds the {} at {q:?}", l.at(*q)));
        }
        // The ways clear: before every door, and along the lanes.
        let big = |n: &str| ["_log", "leaves", "hay_block", "barrel", "composter", "cauldron", "pumpkin", "_fence", "_wall", "_fence_gate"].iter().any(|k| n.ends_with(k));
        let garden: HashSet<[i32; 2]> = s.land.gardens.iter().flat_map(|g| &g.fence).copied().collect();
        for p in &s.buildings.placed {
            let (f, d) = (p.front(), p.facing.step());
            for k in 0..2 {
                let (x, z) = (f[0] + d[0] * k, f[1] + d[1] * k);
                let y = l.floor(x, z);
                for y in [y, y + 1] {
                    if big(&l.at([x, y, z])) {
                        out.push(format!("{} before the door of a {} at {x} {y} {z}", l.at([x, y, z]), p.kind));
                    }
                }
            }
        }
        for (&(x, z), _) in s.roads.cells(&s.area).iter().filter(|(c, _)| garden.contains(&[c.0, c.1])) {
            out.push(format!("a garden's fence on a lane at {x} {z}"));
        }
        for q in s.land.tracks.iter().copied().chain(s.roads.cells(&s.area).into_keys().map(|c| [c.0, c.1])) {
            let y = l.floor(q[0], q[1]);
            if s.buildings.placed.iter().chain(&s.props.placed).any(|p| q[0] >= p.min[0] && q[0] <= p.max[0] && q[1] >= p.min[2] && q[1] <= p.max[2]) {
                continue;
            }
            for y in [y, y + 1] {
                let n = l.at([q[0], y, q[1]]);
                if n.ends_with("_log") || n.ends_with("hay_block") || n.ends_with("barrel") || n.ends_with("composter") || n.ends_with("cauldron") {
                    out.push(format!("{n} on a way at {} {y} {}", q[0], q[1]));
                }
            }
        }
        let used: HashSet<[i32; 2]> = s.land.gardens.iter().flat_map(|g| &g.cells).chain(s.land.parcels.iter().flat_map(|p| p.cells.iter().chain(&p.balk))).chain(&s.land.tracks).copied().collect();
        for c in &used {
            if !s.area.contains(c[0], c[1]) {
                out.push(format!("out of the area at {c:?}"));
            }
        }
        // The ground left wild, where the map's own trees and plants grow:
        // none that is used, and nothing kept there.
        let r = b.structure.columns();
        let wild = b.structure.wild_in(r);
        let left = |x: i32, z: i32| wild.get(((z - r.z0) * r.width() + x - r.x0) as usize) == Some(&true);
        for (x, z) in used.iter().map(|c| (c[0], c[1])).chain(s.roads.cells(&s.area).into_keys()).filter(|c| r.contains(c.0, c.1) && left(c.0, c.1)) {
            out.push(format!("used ground left wild at {x} {z}"));
        }
        for (&[x, y, z], state) in l.blocks.iter().filter(|(q, _)| left(q[0], q[2])) {
            if ["farmland", "water[", "hay_block", "barrel", "composter", "cauldron", "_gate", "lantern", "_planks"].iter().any(|k| state.contains(k)) {
                out.push(format!("{state} on ground left wild at {x} {y} {z}"));
            }
        }
        out
    }

    /// A tree beside a house or at its corner, as near as one is planted,
    /// keeps its wood off it and its leaves out from under its roof; most
    /// of it is there, and all of that held by its foot. In the open it
    /// stands whole, and another tree's crown is room for its own; with no
    /// room for its crown it does not stand, and leaves nothing behind.
    #[test]
    fn a_tree_by_a_house_keeps_off_it() {
        let (ground, style) = (Country { steep: 0.0, stream: false }, LandStyle::default());
        let (area, kinds) = (Area::full(BlockRect::new(0, 0, 40, 40)), names(&["cherry", "oak", "birch", "beech", "willow", "pine"]));
        let fell = |s: &str| s.contains("pink_petals") || s.contains("leaf_litter");
        let there = |b: &Builder| -> HashMap<[i32; 3], String> { (12..29).flat_map(|x| (12..29).flat_map(move |z| (78..100).map(move |y| [x, y, z]))).filter_map(|p| Some((p, b.get(p)?.to_owned()))).collect() };
        // `def` planted on (20, 20), the columns `on` under blocks of
        // `state` at height `y`, a building's or not: whether it stands,
        // its blocks over its foot, and all there is.
        let plant = |def: &ObjectDef, on: &dyn Fn(i32, i32) -> bool, y: i32, state: &str, built: bool| {
            let mut c = Ctx::new(&ground, &area, &[], &[], &HashMap::new(), &Cells::new(), 1);
            let mut b = Builder::new(&ground, 1);
            for i in 0..c.g.len() {
                let (x, z) = c.g.at(i);
                if on(x, z) {
                    b.set([x, y, z], state, None);
                    c.flags[i] |= if built { BUILT } else { 0 };
                }
            }
            let (before, foot, way) = (there(&b), c.g.idx(20, 20).unwrap(), vec![false; c.g.len()]);
            let stands = Pen { b: &mut b, before: &ground, c: &c, style: &style, way: &way, paths: &area.paths }.tree(foot, def);
            let after = there(&b);
            assert!(stands || before == after, "a {} that does not stand leaves blocks behind", def.name);
            let has: HashSet<[i32; 3]> = after.iter().filter(|(p, s)| p[1] >= 80 && !fell(s) && before.get(*p) != Some(*s)).map(|(p, _)| *p).collect();
            (stands, has, after)
        };
        let mut reached = 0;
        for (size, house) in [(1.0, [("beside a house", 4, -99), ("at its corner", 3, 2)]), (0.7, [("in a garden, beside the house", 3, -99), ("in a garden, at its corner", 2, 1)])] {
            for def in saplings(&kinds, 3, size) {
                let (_, open, blocks) = plant(&def, &|_, _| true, 84, "minecraft:air", false);
                let layer = def.size[0] as usize * def.size[2] as usize;
                let whole = def.blocks.iter().enumerate().filter(|(n, k)| **k != 0 && n / layer >= def.anchor[1] as usize && !fell(&def.palette[**k as usize])).count();
                assert_eq!(open.len(), whole, "a {} in the open", def.name);
                assert!(plant(&def, &|_, _| true, 84, "minecraft:oak_leaves[distance=1,persistent=true,waterlogged=false]", false).0, "a {} through another's crown", def.name);
                // (The house on each side of it.)
                for ((what, hx, hz), turn) in house.into_iter().flat_map(|h| (0..8).map(move |t| (h, t))) {
                    let over = |x: i32, z: i32| {
                        let (x, z) = if turn > 3 { (z - 20, x - 20) } else { (x - 20, z - 20) };
                        (if turn & 1 == 0 { x } else { -x }) >= hx && (if turn & 2 == 0 { z } else { -z }) >= hz
                    };
                    let (stands, has, after) = plant(&def, &over, 85, "minecraft:spruce_planks", true);
                    assert!(stands && has.len() * 3 >= whole * 2, "{what}, {turn}: {} blocks of a {}'s {whole}", has.len(), def.name);
                    for p in has.iter().filter(|p| over(p[0], p[2])) {
                        assert!(after[p].contains("leaves") && p[1] > 85, "{what}, {turn}: {} of a {} at {p:?}", after[p], def.name);
                    }
                    reached += open.iter().filter(|p| over(p[0], p[2]) && !blocks[*p].contains("leaves")).count();
                    let (mut loose, mut todo) = (has.clone(), vec![[20, 80, 20]]);
                    while let Some(p) = todo.pop() {
                        if loose.remove(&p) {
                            todo.extend(SIDES.map(|(dx, dy, dz)| [p[0] + dx, p[1] + dy, p[2] + dz]));
                        }
                    }
                    assert!(loose.is_empty(), "{what}, {turn}: nothing holds {loose:?} of a {}", def.name);
                }
            }
        }
        assert!(reached > 0, "no branch reaches over a house: nothing was tried");
        for def in saplings(&kinds, 3, 1.0) {
            assert!(!plant(&def, &|_, _| true, 84, "minecraft:spruce_planks", false).0, "a {} stands under a floor", def.name);
        }
    }

    /// The share of its area village `b` leaves wild.
    fn wild_share(s: &Stages, b: &crate::vanilla::Built) -> f32 {
        let [x0, z0, x1, z1] = s.area.rect;
        let r = BlockRect::new(x0, z0, x1, z1);
        let wild = b.structure.wild_in(r);
        let inside: Vec<bool> = (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))).map(|(x, z)| s.area.contains(x, z)).collect();
        wild.iter().zip(&inside).filter(|(w, i)| **w && **i).count() as f32 / inside.iter().filter(|i| **i).count().max(1) as f32
    }

    /// On flat land, on gentle and steep slopes and by a stream, in an Area
    /// painted or not, the land of the two packs' villages holds in the
    /// game: crops on farmland that has water within 4 blocks, no pond,
    /// paddy or ditch that runs out, plants on soil they grow on, nothing
    /// before a door nor on a lane, all of it within the area.
    #[test]
    fn what_is_planted_holds_in_the_game() {
        let (_dir, themes) = themes("holds");
        let grounds = [("flat", Country { steep: 0.0, stream: false }), ("gentle", Country { steep: 1.0, stream: true }), ("steep", Country { steep: 2.6, stream: false })];
        let mut report = Vec::new();
        for theme in &themes {
            for (land, ground) in &grounds {
                for painted in [false, true] {
                    let (s, b) = village(theme, ground, painted, Params::default());
                    let (gardens, fields) = (s.land.gardens.len(), s.land.parcels.len());
                    let of = |c: &str| s.land.parcels.iter().filter(|p| p.crop == c).count();
                    let wild = wild_share(&s, &b);
                    eprintln!("{}, {land}, painted {painted}: {} buildings, {gardens} gardens, {fields} fields ({} terraces, {} flooded), {} of track, {:.0} % left wild", theme.pack, s.buildings.placed.len(), s.land.parcels.iter().filter(|p| p.level.is_some()).count(), of("flooded"), s.land.tracks.len(), wild * 100.0);
                    assert!(gardens >= 8 && fields >= 6, "{}, {land}: {gardens} gardens, {fields} fields", theme.pack);
                    assert!((0.05..0.95).contains(&wild), "{}, {land}: {:.0} % left wild", theme.pack, wild * 100.0);
                    let w = wrong(&s, &b, ground);
                    report.extend(w.iter().take(6).map(|e| format!("{}, {land}, painted {painted}: {e}", theme.pack)));
                    if w.len() > 6 {
                        report.push(format!("… {} in all", w.len()));
                    }
                }
            }
        }
        assert!(report.is_empty(), "{:#?}", report);
    }

    /// Gardens take the shape of the land left to them, not a rectangle's;
    /// every field has a track or a road to it; the last fields hold no
    /// water; and the fields and gardens go with their settings, all of
    /// the land with a pack that says so.
    #[test]
    fn gardens_are_no_rectangles_and_fields_are_reached() {
        let (_dir, themes) = themes("shapes");
        let ground = Country { steep: 1.0, stream: true };
        for theme in &themes {
            let (s, b) = village(theme, &ground, true, Params::default());
            // How much of the box round it each garden fills, its house's
            // own ground counted: a rectangle, all of it.
            let fills: Vec<f32> = s.land.gardens.iter().map(|g| {
                let h = &s.buildings.placed[g.house];
                let mut own: HashSet<[i32; 2]> = g.cells.iter().copied().collect();
                own.extend((h.min[2]..=h.max[2]).flat_map(|z| (h.min[0]..=h.max[0]).map(move |x| [x, z])));
                let (lo, hi) = own.iter().fold(([i32::MAX; 2], [i32::MIN; 2]), |(lo, hi), c| ([lo[0].min(c[0]), lo[1].min(c[1])], [hi[0].max(c[0]), hi[1].max(c[1])]));
                own.len() as f32 / ((hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1)) as f32
            }).collect();
            let square = fills.iter().filter(|f| **f > 0.95).count();
            let mean = fills.iter().sum::<f32>() / fills.len() as f32;
            // Its ways: the roads and the tracks; a field reached has one
            // against it.
            let ways: HashSet<(i32, i32)> = s.land.tracks.iter().map(|c| (c[0], c[1])).chain(s.roads.cells(&s.area).into_keys()).collect();
            let reached = s.land.parcels.iter().filter(|p| p.balk.iter().chain(&p.cells).any(|c| N8.iter().any(|d| ways.contains(&(c[0] + d.0, c[1] + d.1))))).count();
            // And each piece of track goes on to a road.
            let roads = s.roads.cells(&s.area);
            let mut seen: HashSet<(i32, i32)> = roads.keys().copied().collect();
            let mut todo: Vec<(i32, i32)> = seen.iter().copied().collect();
            while let Some(c) = todo.pop() {
                for d in N8 {
                    let n = (c.0 + d.0, c.1 + d.1);
                    if ways.contains(&n) && seen.insert(n) {
                        todo.push(n);
                    }
                }
            }
            let lost = s.land.tracks.iter().filter(|c| !seen.contains(&(c[0], c[1]))).count();
            eprintln!("{}: {} gardens fill {:.0} % of their box on average, {square} of them nearly all; {reached} of {} fields reached; {lost} of {} columns of track cut off", theme.pack, fills.len(), mean * 100.0, s.land.parcels.len(), s.land.tracks.len());
            assert!(square * 12 <= fills.len() && mean < 0.86, "{}: gardens as rectangles", theme.pack);
            assert!(reached * 20 >= s.land.parcels.len() * 19 && lost == 0, "{}: fields without a way", theme.pack);
            let out = |c: &[i32; 2]| (c[0] * c[0]) as f32 / (138.0 * 138.0) + (c[1] * c[1]) as f32 / (111.0 * 111.0) >= 1.0;
            assert!(s.land.parcels.iter().all(|p| p.level.is_none() || !p.cells.iter().any(out)), "{}: a terrace at the rim", theme.pack);
            // The same again, block for block.
            let (_, again) = village(theme, &ground, true, Params::default());
            assert_eq!(b.structure.sections, again.structure.sections);
            // Without fields, or gardens, or any of it.
            let mut none = theme.clone();
            none.land = None;
            let land = |t: &super::super::Theme, fields: f32, gardens: Option<bool>| {
                let marks = [Mark { step: "square".into(), shape: Shape::Point([0, 0]) }];
                let rect = BlockRect::new(-110, -110, 110, 110);
                let inside = |x: i32, z: i32| rect.contains(x, z);
                let req = Request { theme: t, rect, inside: &inside, seed: 5, params: Params { plan: Some(Box::new(layout::plan(t.layout.as_ref().unwrap(), &marks))), fields, gardens, ..Params::default() }, id: 1 };
                stages(None, &ground, &req).unwrap().0.land
            };
            let (full, some) = (land(theme, 1.0, None), land(theme, 0.4, None));
            let size = |l: &Land| l.parcels.iter().map(|p| p.cells.len()).sum::<usize>();
            assert!(size(&some) > 0 && size(&some) * 4 < size(&full) * 3, "{}: {} and {} columns of field at 40 and 100 %", theme.pack, size(&some), size(&full));
            assert!(land(theme, 0.0, None).parcels.is_empty() && !land(theme, 0.0, None).gardens.is_empty());
            assert!(land(theme, 1.0, Some(false)).gardens.is_empty() && !land(theme, 1.0, Some(false)).parcels.is_empty());
            let bare = land(&none, 1.0, None);
            assert!(bare.gardens.is_empty() && bare.parcels.is_empty());
        }
    }

    /// On a mod's earth a village plants in that earth, and no grass of the
    /// game's shows through it. On sand nothing grows between its houses,
    /// and its gardens and fields bring their own grass. A pack without
    /// flowers has none, and a mod's keep their names.
    #[test]
    fn what_is_planted_keeps_to_the_ground_it_finds() {
        let (_dir, themes) = themes("ground");
        let mut theme = themes[1].clone();
        let land = theme.land.as_mut().unwrap();
        (land.flowers, land.tall_flowers, land.crops) = (Vec::new(), names(&["mod:foxglove"]), weights(&[("herbs", 1)]));
        for (of, earth) in [("mod:loamy_grass", true), ("minecraft:sand", false)] {
            let ground = Plain(of);
            let (s, b) = village(&theme, &ground, true, Params::default());
            let l = Laid::new(&b, &ground);
            let worked: HashSet<(i32, i32)> = s.land.gardens.iter().flat_map(|g| &g.cells).chain(s.land.parcels.iter().flat_map(|p| p.cells.iter().chain(&p.balk))).map(|c| (c[0], c[1])).collect();
            let count = |name: &str, within: bool| l.blocks.iter().filter(|(p, s)| s.split('[').next() == Some(name) && worked.contains(&(p[0], p[2])) == within).count();
            // (In its gardens and fields, then elsewhere.)
            let both = |name: &str| (count(name, true), count(name, false));
            // The beds by a building's door bring their earth to the sand.
            let beds = l.blocks.iter().filter(|(p, st)| st.starts_with("minecraft:grass_block") && !worked.contains(&(p[0], p[2])) && s.buildings.placed.iter().any(|h| (h.min[0]..=h.max[0]).contains(&p[0]) && (h.min[2]..=h.max[2]).contains(&p[2]))).count();
            let (grass, tufts, flowers) = (both("minecraft:grass_block"), both("minecraft:short_grass"), both("mod:foxglove"));
            eprintln!("{of}: {grass:?} blocks of grass, {tufts:?} tufts, {flowers:?} foxgloves in gardens and fields and elsewhere");
            assert!(tufts.0 > 0 && (tufts.1 > 0) == earth, "{of}: {tufts:?} tufts");
            assert!((grass.0 == 0) == earth && grass.1 == if earth { 0 } else { beds }, "{of}: {grass:?} blocks of grass");
            assert!((!earth || flowers.0 + flowers.1 > 0) && !l.blocks.values().any(|s| s.starts_with("minecraft:mod:")), "{of}: {flowers:?} of the mod's flowers");
        }
    }

    /// A closed garden's gate: on flat ground, the nearest to the door;
    /// where there is none, over a step of a block, and never over two.
    #[test]
    fn a_garden_on_a_slope_has_its_gate() {
        // Nine columns by nine, closed all round, its door to the north.
        let g = Grid { x0: 0, z0: 0, w: 13, h: 13 };
        let mine = |i: usize| { let (x, z) = g.at(i); (2..11).contains(&x) && (2..11).contains(&z) };
        let shut: Vec<bool> = (0..g.len()).map(|i| mine(i) && !g.near(i, &N4).all(mine)).collect();
        let fence: Vec<usize> = (0..g.len()).filter(|&i| shut[i]).collect();
        let way: HashMap<usize, u32> = (0..g.len()).map(|i| { let (x, z) = g.at(i); (i, (x - 6).unsigned_abs() + z.unsigned_abs()) }).collect();
        let on = |land: &dyn Fn(i32, i32) -> i32| {
            let floor: Vec<i32> = (0..g.len()).map(|i| { let (x, z) = g.at(i); land(x, z) }).collect();
            gate_of(&g, &floor, &fence, &shut, mine, &way).map(|(i, s)| (g.at(i), s))
        };
        assert_eq!(on(&|_, _| 80), Some(((6, 2), Side::North)));
        // A step before its north side: a flat one, though further.
        assert_eq!(on(&|_, z| if z < 2 { 79 } else { 80 }), Some(((2, 3), Side::West)));
        // Steps everywhere, a block each.
        assert_eq!(on(&|x, z| 80 + x / 2 + z / 2), Some(((6, 2), Side::North)));
        // Two blocks a step one way, then both.
        assert_eq!(on(&|_, z| 80 + 2 * z), Some(((2, 3), Side::West)));
        assert_eq!(on(&|x, z| 80 + 2 * (x + z)), None);
    }

    /// What is looked at about a place is all there is within reach of it,
    /// each thing once, on both sides of the origin, and nothing far away.
    #[test]
    fn what_stands_about_a_place_is_all_found() {
        let mut r = Rng::at(3, [1, 2, 3]);
        let all: Vec<(f32, f32)> = (0..400).map(|_| (600.0 * r.float() - 300.0, 600.0 * r.float() - 300.0)).collect();
        let mut about = About::new(26.0);
        for (k, &(x, z)) in all.iter().enumerate() {
            about.put(x, z, k);
        }
        for &(x, z) in &all {
            let mut seen: Vec<usize> = about.near(x, z).collect();
            seen.sort_unstable();
            let within = |k: usize, reach: f32| (all[k].0 - x).abs() <= reach && (all[k].1 - z).abs() <= reach;
            assert!((0..all.len()).all(|k| !within(k, 26.0) || seen.binary_search(&k).is_ok()), "one is missed about {x} {z}");
            assert!(seen.iter().all(|&k| within(k, 52.0)) && seen.windows(2).all(|w| w[0] < w[1]), "too many about {x} {z}: {seen:?}");
        }
    }

    /// A pack's `"land"`: its own parts, Massif's for the rest, and what it
    /// names that there is none of told.
    #[test]
    fn a_pack_says_what_its_land_is_like() {
        let read = |v: serde_json::Value| { let mut e = Vec::new(); (LandStyle::read(&v, &mut e), e) };
        let (s, e) = read(serde_json::json!({ "fences": { "bamboo_fence": 2, "": 1, "mod:rail_fence": 1 }, "fields": { "rice": 3, "wheat": 1 }, "crops": { "herbs": 1, "berries": 0.5 }, "flowers": ["minecraft:poppy", "mod:foxglove"], "trees": ["cherry", "baobab"], "paddies": true, "hedges": 3 }));
        assert_eq!(s.fences.iter().map(|w| w.0.as_str()).collect::<HashSet<_>>(), HashSet::from(["minecraft:bamboo_fence", "", "mod:rail_fence"]));
        assert_eq!((s.fields.clone(), s.trees.clone(), s.paddies, s.petals), (vec![("rice".to_owned(), 3)], vec!["cherry".to_owned()], true, false));
        assert_eq!((s.crops.clone(), s.flowers.clone()), (vec![("herbs".to_owned(), 1)], names(&["poppy", "mod:foxglove"])));
        assert_eq!(s.gardens, LandStyle::default().gardens);
        assert!(!s.last.is_empty() && s.last.iter().all(|w| w.0 != "flooded"));
        assert_eq!(e.len(), 4, "{e:?}");
        let (_dir, themes) = themes("own");
        assert!(themes[0].land.as_ref().unwrap().paddies && themes[0].land.as_ref().unwrap().avenue == ["cherry"]);
        // The Medieval pack's manifest says what is Massif's own.
        let mut own = themes[1].land.clone().unwrap();
        let mut base = LandStyle::default();
        for w in [&mut own, &mut base] {
            for part in [&mut w.fences, &mut w.gardens, &mut w.crops, &mut w.fields, &mut w.last, &mut w.earth, &mut w.tracks, &mut w.stones] {
                part.sort();
            }
        }
        assert_eq!(own, base);
    }
}
