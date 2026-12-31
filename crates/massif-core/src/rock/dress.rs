//! What a cave is dressed in: the water on its floor, what covers its rock,
//! what grows on its floor and its ledges and hangs from its roof.
//!
//! A [`Dressing`] is a [`Look`] with a seed and three settings: how dense,
//! how wet, how bright. A look is data: coats that take the place of the
//! rock ([`Coat`]) and growths that stand on it ([`Growth`]), each with where
//! it goes, how often, in what patches. Those of [`LOOKS`] are files; another
//! needs no code as long as what grows in it has one of the [`Form`]s here.
//!
//! [`dress`] reads the empty part a cave left ([`cave::cut`](super::cave::cut)
//! marks it), so that whatever cut it, however it was retouched, its real
//! floor, walls and roof are dressed. It writes one
//! [`Structure`](crate::structures::Structure): blocks as the game names
//! them, that the export, the views, undo and the file know already, and
//! that leaves the bare cave as it was when it is taken away.
//!
//! A cave's floor may be laid anew first ([`Tiers`]): the terraced pools a
//! terrain graph makes of [`floor_of`] it.
//!
//! What the game would take away at the first change beside it is not
//! written: each plant has the ground it needs, given it when it has not
//! ([`Growth::soil`]), and water has rock or water on every side but where it
//! falls. [`faults`] looks for what breaks these rules.

use super::cave::CaveShape;
use super::field::part_of;
use crate::caves::noise::{gradient, hash3};
use crate::compose::{TileStack, block_top};
use crate::coords::{TILE_AREA, TilePos};
use crate::history::Edit;
use crate::structures::{Section, Structure};
use crate::voxel::{ChunkPos, FOLLOW, Fluid};
use crate::world::{Dimension, DimensionKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod hall;
pub mod here;
mod terraces;

/// Block states by weight.
pub type Blocks = Vec<(String, u16)>;

/// Where a coat or a growth goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Floor,
    Wall,
    Ceiling,
    /// The floor by the water, and the water's own bed for a coat.
    Shore,
    /// In water one block deep.
    Shallows,
    /// The rims of tiers of pools, and their faces down to the next.
    Rim,
    RimFace,
    /// The bed of their pools, for a coat; for a growth, in any water laid,
    /// on its bed.
    Basin,
    /// On the land over the cave.
    Land,
}

/// Blocks that take the place of the rock at the cave's surface. The first
/// coat of a look that takes a block has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coat {
    pub place: Place,
    pub blocks: Blocks,
    /// The share of the place it covers, 0 to 1, in patches about `patch`
    /// blocks wide.
    pub share: f32,
    pub patch: f32,
    /// Only on blocks none of whose sides shows: grass, not its dirt.
    #[serde(default)]
    pub flat: bool,
}

/// What stands on the floor or hangs from the roof. In its states `{lit}`
/// is `true` as often as `bright` says, `{facing}` one of the four sides,
/// `{wet}` whether it stands in water, and `{up}`, `{north}`, `{south}`,
/// `{west}`, `{east}` whether there is rock on that side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Form {
    /// One block.
    Single(Blocks),
    /// Blocks on top of each other away from the rock, `long` of them at
    /// least and at most, the last one the `tip`.
    Column { body: String, tip: String, long: (i32, i32) },
    /// Pointed dripstone, `long` blocks at least and at most, by the part of
    /// it each block is.
    Spike { tip: String, frustum: String, middle: String, base: String, long: (i32, i32) },
    /// Cones of rock from the roof and from the floor under them, `wide`
    /// blocks from the middle at least and at most: a column where they meet.
    Pillar { block: String, wide: (f32, f32) },
    /// One block held by the rock on any of its sides but the floor.
    Cling(String),
    /// Blocks down a wall, or free under its edge, held by one side.
    Trail { block: String, long: (i32, i32) },
    /// A block grown out over the edge of a rim or of a wall, with a column
    /// hanging under it, `long` blocks at least and at most.
    Lip { block: String, body: String, tip: String, long: (i32, i32) },
    /// `{layers}` of eight, more of them at the foot of a step.
    Layers(String),
    /// A trunk that leans (`{axis}`) and its crown, `high` blocks at least
    /// and at most.
    Tree { log: String, leaves: Blocks, high: (i32, i32) },
    /// A tree of the land over the cave whose roots come down to its roof
    /// through `reach` blocks at most, `hanging` under them.
    Rooted { root: String, hanging: String, log: String, leaves: Blocks, high: (i32, i32), reach: i32 },
}

/// What grows in a cave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Growth {
    pub place: Place,
    pub form: Form,
    /// The block it stands on or hangs from, set there; `None`: any rock.
    #[serde(default)]
    pub soil: Option<String>,
    /// Kinds of block it also stands on as they are.
    #[serde(default)]
    pub on: Vec<String>,
    /// How often, in the patches it grows in.
    pub share: f32,
    /// How wide these are, and what share of the place they take.
    #[serde(default = "everywhere")]
    pub patch: (f32, f32),
    /// Over how many blocks from the daylight it thins out; 0: anywhere.
    #[serde(default)]
    pub sky: f32,
    /// How much air it needs, up or down.
    #[serde(default = "one")]
    pub room: i32,
    /// How often its `{lit}` is true.
    #[serde(default)]
    pub bright: f32,
}

fn everywhere() -> (f32, f32) {
    (8.0, 1.0)
}

fn one() -> i32 {
    1
}

fn yes() -> bool {
    true
}

/// All that a cave is dressed in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub name: String,
    /// The game's biome it brings with it, if any.
    #[serde(default)]
    pub biome: Option<String>,
    /// What lines the bed of its pools, and what its tiers are built of.
    pub bed: String,
    pub fill: String,
    /// What covers its bare columns, which spread out in it at their foot and
    /// their head; `None`: they are rock as any other.
    #[serde(default)]
    pub columns: Option<String>,
    /// Whether what it lays is lava, not water; and what cools at the edges of
    /// the basins of its terraces.
    #[serde(default)]
    pub lava: bool,
    #[serde(default)]
    pub crust: Blocks,
    /// Whether its walls and its roof are broken into upright columns, as
    /// basalt is where it cooled.
    #[serde(default)]
    pub jointed: bool,
    pub coats: Vec<Coat>,
    pub growths: Vec<Growth>,
}

/// A look given to a cave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dressing {
    pub seed: u64,
    pub look: Look,
    /// How much grows, times.
    pub density: f32,
    /// How wet it is, 0 (dry) to 1: the lake at its lowest, pools higher up,
    /// water falling from one to the other.
    pub water: f32,
    /// Whether it may have a lake; else its water is but pools.
    #[serde(default = "yes")]
    pub lake: bool,
    /// Whether it goes down the hall in terraces, basin under basin, in the
    /// place of a lake and of pools.
    #[serde(default)]
    pub stepped: bool,
    /// How much of what may shine does, times.
    pub light: f32,
    /// Clearings, each a block and how far about it: nothing there but what
    /// covers the ground. For a way through, or a view.
    #[serde(default)]
    pub clear: Vec<([i32; 3], f32)>,
}

impl Dressing {
    pub fn new(seed: u64, look: Look) -> Self {
        Dressing { seed, look, density: 1.0, water: 0.5, lake: true, stepped: false, light: 1.0, clear: Vec::new() }
    }
}

/// The looks that come with Massif: what a map's file calls each, and its
/// file. (Another look is one more file here.)
pub const LOOKS: [(&str, &str); 3] = [("lush", include_str!("dress/looks/lush.json")), ("dripstone", include_str!("dress/looks/dripstone.json")), ("volcanic", include_str!("dress/looks/volcanic.json"))];

impl Look {
    /// The look `id` of [`LOOKS`].
    pub fn named(id: &str) -> Option<Self> {
        let (_, text) = LOOKS.iter().find(|l| l.0 == id)?;
        Some(serde_json::from_str(text).expect("a look of ours reads"))
    }

    /// The game's lush caves, as builders make them: moss over all that is
    /// not steep, clay by the water, vines with their berries down from the
    /// roof, dark rims round the pools of its tiers.
    pub fn lush() -> Self {
        Self::named("lush").expect("there")
    }
}

/// A cave's floor as a map of heights, for a terrain graph to lay its nodes
/// on: a square, north-west corner first.
#[derive(Debug, Clone, PartialEq)]
pub struct Floor {
    pub x0: i32,
    pub z0: i32,
    pub side: u32,
    /// The height of the lowest floor of each column, that of the nearest
    /// one where there is none.
    pub height: Vec<f32>,
    /// Whether there is one, with room over it to raise it.
    pub there: Vec<bool>,
}

/// A floor laid anew over a cave's: tiers of pools, block by block.
#[derive(Debug, Clone, PartialEq)]
pub struct Tiers {
    pub x0: i32,
    pub z0: i32,
    pub side: u32,
    /// Whether a column is of them, the height of its ground, and that of
    /// the water over it (under its ground where it is dry).
    pub on: Vec<bool>,
    pub ground: Vec<f32>,
    pub water: Vec<f32>,
}

/// What a cell of the box is.
const ROCK: u8 = 0;
/// Air, or anything the cave did not make.
const OPEN: u8 = 1;
/// Air a cave made.
const CAVE: u8 = 2;
/// Still water of the dressing, or its lava, and what of it falls.
const WATER: u8 = 3;
const FALL: u8 = 4;
/// Water that was there: a cave's own, which stays where it is.
const WET: u8 = 5;
/// Taken by what grows.
const GROWN: u8 = 6;

const STILL: &str = "minecraft:water[level=0]";
const SIDES: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
const FACING: [&str; 4] = ["north", "east", "south", "west"];

type P = [i32; 3];

/// Whether water stays beside a cell of this kind, or over it.
#[inline]
fn keeps(kind: u8) -> bool {
    matches!(kind, ROCK | WATER | WET)
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn up(a: P, k: i32) -> P {
    [a[0], a[1] + k, a[2]]
}

/// The blocks round a cave, and what it is given.
struct Room {
    lo: P,
    size: P,
    kind: Vec<u8>,
    /// Blocks set, numbers in `palette` + 1.
    set: Vec<u16>,
    /// Rock that something stands on: not to be changed any more.
    held: Vec<bool>,
    palette: Vec<String>,
    numbers: HashMap<String, u16>,
    /// The top of the land, by column.
    top: Vec<i32>,
    /// How far each column is from one open to the sky.
    sky: Vec<u16>,
    /// From where to where its tiers are, by column; none: 0 and 0.
    tier: Vec<(i32, i32)>,
    seed: u64,
    /// Where the part dressed of a cave that goes on is centred, and how far
    /// it reaches: what covers it thins out toward there.
    edge: Option<(P, f32)>,
    /// What it lays, water or lava, and by how much that thins out a block.
    fluid: &'static str,
    thins: u8,
}

/// The box of a cave's bodies, and the land over it for its trees.
fn around(dim: &Dimension, cave: &CaveShape, at: [i32; 3]) -> Option<(P, P)> {
    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for h in cave.void.parts.iter().flat_map(|p| &p.handles) {
        let far = h.half[0].max(h.half[1]) * 1.3 + 14.0;
        for k in 0..3 {
            lo[k] = lo[k].min(at[k] + (h.at[k] - far) as i32);
            hi[k] = hi[k].max(at[k] + (h.at[k] + far) as i32);
        }
    }
    (lo[1], hi[1]) = (lo[1].max(dim.min_y), hi[1].saturating_add(30).min(dim.max_y));
    (0..3).all(|k| lo[k] + 2 < hi[k]).then_some((lo, hi))
}

impl Room {
    /// The box `lo..hi` of a map as the export makes it, but for its
    /// structures: the caves of its cave layers and those sculpted. (What
    /// dressed a cave of it before is there all the same, that numbered
    /// `without` left out.)
    fn read(dim: &Dimension, (lo, hi): (P, P), seed: u64, without: Option<u32>) -> Self {
        let size = [0, 1, 2].map(|k| hi[k] - lo[k]);
        let (all, area) = ((size[0] * size[1] * size[2]) as usize, (size[0] * size[2]) as usize);
        let mut r = Room { edge: None, lo, size, kind: vec![OPEN; all], set: vec![0; all], held: vec![false; all], palette: Vec::new(), numbers: HashMap::new(), top: vec![dim.min_y - 1; area], sky: vec![u16::MAX; area], tier: vec![(0, 0); area], seed, fluid: "minecraft:water", thins: 1 };
        let (a, b) = (TilePos::containing(lo[0], lo[2]), TilePos::containing(hi[0] - 1, hi[2] - 1));
        let (mut spans, mut fluids, mut deep) = (Vec::new(), Vec::new(), Vec::new());
        for t in (a.x..=b.x).flat_map(|x| (a.z..=b.z).map(move |z| TilePos::new(x, z))) {
            let Some(stack) = TileStack::new(dim, t, false) else { continue };
            let (ox, oz) = t.origin();
            // What the export makes rock so that no water runs.
            let seals = crate::caves::seal_tile(dim, t, false);
            for c in 0..TILE_AREA {
                let (x, z) = (ox + (c % 128) as i32, oz + (c / 128) as i32);
                if r.at([x, lo[1], z]).is_none() {
                    continue;
                }
                stack.spans(c, &mut spans);
                stack.fluids(c, &spans, &mut fluids);
                let col = r.column(x, z);
                r.top[col] = spans.last().map_or(dim.min_y - 1, |s| s.y1);
                for (y0, y1, kind) in fluids.iter().map(|f| (f.0, f.1, WET)).chain(spans.iter().map(|s| (s.y0, s.y1, ROCK))) {
                    for y in y0.max(lo[1])..y1.min(hi[1]) {
                        let i = r.at([x, y, z]).expect("in the box");
                        r.kind[i] = kind;
                    }
                }
                let Some(caves) = stack.caves() else { continue };
                stack.cave_fluids(c, &mut deep);
                let runs = caves.column(c).iter().map(|v| (v.y0 as i32, v.y1 as i32, OPEN, CAVE));
                // (Water keeps off lava as it does off the open air.)
                for (y0, y1, from, kind) in runs.chain(deep.iter().filter(|f| f.2 == Fluid::Lava).map(|f| (f.0, f.1, WET, OPEN))).chain(seals.column(c).flat_map(|y| [CAVE, OPEN, WET].map(|k| (y, y + 1, k, ROCK)))) {
                    for y in y0.max(lo[1])..y1.min(hi[1]) {
                        let i = r.at([x, y, z]).expect("in the box");
                        if r.kind[i] == from {
                            r.kind[i] = kind;
                        }
                    }
                }
            }
        }
        for (p, chunk) in dim.voxels.iter() {
            let (x0, y0, z0) = p.origin();
            if x0 + 16 <= lo[0] || x0 >= hi[0] || y0 + 16 <= lo[1] || y0 >= hi[1] || z0 + 16 <= lo[2] || z0 >= hi[2] {
                continue;
            }
            for (x, y, z) in (0..16).flat_map(|y| (0..16).flat_map(move |z| (0..16).map(move |x| (x, y, z)))) {
                if let Some(i) = r.at([x0 + x, y0 + y, z0 + z]).filter(|&i| r.kind[i] == OPEN)
                    && chunk.mark(x, y, z) != FOLLOW
                    && chunk.fluid(x, y, z).is_none()
                {
                    r.kind[i] = CAVE;
                }
            }
        }
        for s in dim.structures.iter().filter(|s| s.dresses() && without != Some(s.id) && without != Some(u32::MAX)) {
            r.lay_in(s);
        }
        // The map's last columns are left as they are: the rock that would
        // keep water in there, or hold a plant, would be past the edge, where
        // nothing is written.
        let on = |x: i32, z: i32| dim.ground().contains(TilePos::containing(x, z));
        let corners = [(lo[0] - 1, lo[2] - 1), (hi[0], lo[2] - 1), (lo[0] - 1, hi[2]), (hi[0], hi[2])];
        if !(a.x..=b.x).flat_map(|x| (a.z..=b.z).map(move |z| TilePos::new(x, z))).all(|t| dim.ground().contains(t)) || !corners.iter().all(|c| on(c.0, c.1)) {
            for (x, z) in (lo[0]..hi[0]).flat_map(|x| (lo[2]..hi[2]).map(move |z| (x, z))).filter(|&(x, z)| !on(x, z) || SIDES.iter().any(|d| !on(x + d[0], z + d[2]))) {
                for i in (lo[1]..hi[1]).filter_map(|y| r.at([x, y, z])).collect::<Vec<_>>() {
                    if r.kind[i] == CAVE {
                        r.kind[i] = OPEN;
                    }
                }
            }
        }
        r
    }

    /// Puts in what a structure set.
    fn lay_in(&mut self, s: &Structure) {
        let kinds: Vec<u8> = s
            .palette
            .iter()
            .map(|state| match bare(state).trim_start_matches("minecraft:") {
                "air" => CAVE,
                "water" if state.contains("level=0") => WATER,
                "water" => FALL,
                "lava" => OPEN,
                name if crate::connect::solid(state) && !["azalea", "dripleaf", "lichen", "roots", "blossom", "moss_carpet", "pointed"].iter().any(|n| name.contains(n)) => ROCK,
                _ => GROWN,
            })
            .collect();
        for sec in &s.sections {
            for &(i, k) in &sec.blocks {
                if let Some(i) = self.at(sec.block(i)) {
                    self.kind[i] = kinds[k as usize];
                    self.held[i] = true;
                }
            }
        }
    }

    /// Lays lava from now on: it keeps off the water that is there, as water
    /// does off lava. (In the Nether it runs as far as water.)
    fn with_lava(&mut self, nether: bool) {
        (self.fluid, self.thins) = ("minecraft:lava", if nether { 1 } else { 2 });
        self.kind.iter_mut().filter(|k| matches!(**k, WET | WATER | FALL)).for_each(|k| *k = OPEN);
    }

    /// What it lays: still, so many blocks from there, or falling (8).
    fn flow(&self, far: u8) -> String {
        format!("{}[level={}]", self.fluid, if far < 8 { far * self.thins } else { 8 })
    }

    /// Finds the columns the day comes down, and how far the others are.
    fn day(&mut self) {
        let r = self;
        let (lo, hi) = (r.lo, [0, 1, 2].map(|k| r.lo[k] + r.size[k]));
        let mut queue = VecDeque::new();
        for x in lo[0]..hi[0] {
            for z in lo[2]..hi[2] {
                let c = r.column(x, z);
                if r.of([x, r.top[c], z]) == CAVE {
                    r.sky[c] = 0;
                    queue.push_back([x, z]);
                }
            }
        }
        while let Some([x, z]) = queue.pop_front() {
            let far = r.sky[r.column(x, z)] + 1;
            for d in SIDES {
                let (nx, nz) = (x + d[0], z + d[2]);
                if r.at([nx, lo[1], nz]).is_some() {
                    let c = r.column(nx, nz);
                    if r.sky[c] > far {
                        r.sky[c] = far;
                        queue.push_back([nx, nz]);
                    }
                }
            }
        }
    }

    /// Whether what covers the cave does at `p`: everywhere, but where the
    /// part dressed ends and the cave goes on.
    fn reached(&self, salt: u64, p: P) -> bool {
        let Some((c, far)) = self.edge else { return true };
        let d = (0..3).map(|k| ((p[k] - c[k]) as f32).powi(2)).sum::<f32>().sqrt();
        d < far - 14.0 || part_of(self.chance(salt ^ 0xED6E, p), 0) < (far - d) / 14.0
    }

    #[inline]
    fn at(&self, p: P) -> Option<usize> {
        let q = [0, 1, 2].map(|k| p[k] - self.lo[k]);
        (0..3).all(|k| (0..self.size[k]).contains(&q[k])).then(|| ((q[1] * self.size[2] + q[2]) * self.size[0] + q[0]) as usize)
    }

    fn column(&self, x: i32, z: i32) -> usize {
        ((z - self.lo[2]) * self.size[0] + x - self.lo[0]) as usize
    }

    /// What is at `p`; out of the box, nothing the cave made.
    #[inline]
    fn of(&self, p: P) -> u8 {
        self.at(p).map_or(OPEN, |i| self.kind[i])
    }

    /// Every cell, but those at the box's faces.
    fn cells(&self) -> impl Iterator<Item = P> + use<> {
        let (lo, s) = (self.lo, self.size);
        (1..s[1] - 1).flat_map(move |y| (1..s[2] - 1).flat_map(move |z| (1..s[0] - 1).map(move |x| [lo[0] + x, lo[1] + y, lo[2] + z])))
    }

    /// Whether `n` blocks from `p` up are the cave's air.
    fn clear(&self, p: P, n: i32) -> bool {
        (0..n).all(|k| self.of(up(p, k)) == CAVE)
    }

    fn put(&mut self, p: P, state: &str, kind: u8) {
        let n = match self.numbers.get(state) {
            Some(&n) => n,
            None => {
                self.palette.push(state.into());
                self.numbers.insert(state.into(), self.palette.len() as u16);
                self.palette.len() as u16
            }
        };
        if let Some(i) = self.at(p) {
            (self.set[i], self.kind[i]) = (n, kind);
        }
    }

    /// The block set at `p`, without its properties.
    fn name(&self, p: P) -> &str {
        let n = self.at(p).map_or(0, |i| self.set[i]);
        if n == 0 { "" } else { bare(&self.palette[n as usize - 1]) }
    }

    fn chance(&self, salt: u64, p: P) -> u64 {
        hash3(self.seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15), p[0], p[1], p[2])
    }

    /// Whether `p` is in the patches `wide` blocks across that take `share`
    /// of the whole.
    fn patch(&self, salt: u64, p: P, wide: f32, share: f32) -> bool {
        if share >= 1.0 {
            return true;
        }
        let q = p.map(|v| v as f32 + 0.5);
        let s = self.seed ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        let n = gradient(s, q[0] / wide, q[1] / wide, q[2] / wide) + 0.18 * gradient(s ^ 1, q[0] / wide * 2.7, q[1] / wide * 2.7, q[2] / wide * 2.7);
        // (Noise is near a bell: how much of it is under `n`.)
        1.0 / (1.0 + (-n * 6.0).exp()) < share
    }

    /// A block near `p`, for the edge of a patch to be ragged.
    fn astray(&self, salt: u64, p: P) -> P {
        let h = self.chance(salt, p);
        add(p, [(h % 3) as i32 - 1, 0, (h >> 8) as i32 % 3 - 1])
    }

    /// Makes `soil` of the rock at `p`, unless something else stands on it
    /// or it is one it can stand `on`; whether it holds.
    fn soil(&mut self, p: P, soil: Option<&str>, on: &[String]) -> bool {
        let Some(i) = self.at(p).filter(|&i| self.kind[i] == ROCK) else { return false };
        let name = self.name(p);
        let fits = on.iter().any(|b| b == name) || soil.map_or(on.is_empty(), |s| bare(s) == name);
        if !fits {
            let Some(soil) = soil.filter(|_| !self.held[i]) else { return false };
            self.put(p, soil, ROCK);
        }
        self.held[i] = true;
        true
    }
}

fn bare(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

/// One of `blocks`, by a number.
fn pick(blocks: &Blocks, h: u64) -> Option<&str> {
    let all: u64 = blocks.iter().map(|b| b.1 as u64).sum();
    let mut left = h % all.max(1);
    for (b, w) in blocks {
        if left < *w as u64 {
            return Some(b);
        }
        left -= *w as u64;
    }
    None
}

/// Whether a block drops where nothing is under it.
fn drops(state: &str) -> bool {
    let name = bare(state).trim_start_matches("minecraft:");
    matches!(name, "gravel" | "sand" | "red_sand" | "suspicious_sand" | "suspicious_gravel") || name.ends_with("_concrete_powder")
}

/// The floor of `cave`, cut before at `at`: a square whose side is a power
/// of two, for a terrain graph.
pub fn floor_of(dim: &Dimension, cave: &CaveShape, at: [i32; 3]) -> Option<Floor> {
    let (lo, hi) = around(dim, cave, at)?;
    let r = Room::read(dim, (lo, hi), 0, None);
    let side = (r.size[0].max(r.size[2]) as u32).next_power_of_two();
    let n = side as usize;
    let (mut height, mut there) = (vec![f32::NAN; n * n], vec![false; n * n]);
    let mut queue = VecDeque::new();
    for z in 0..r.size[2] {
        for x in 0..r.size[0] {
            let p = |y: i32| [lo[0] + x, y, lo[2] + z];
            if let Some(y) = (lo[1] + 1..hi[1] - 1).find(|&y| r.of(p(y - 1)) == ROCK && r.clear(p(y), 5)) {
                let i = z as usize * n + x as usize;
                (height[i], there[i]) = (y as f32, r.clear(p(y), 9));
                queue.push_back((x, z));
            }
        }
    }
    if queue.is_empty() {
        return None;
    }
    while let Some((x, z)) = queue.pop_front() {
        let from = height[z as usize * n + x as usize];
        for d in SIDES {
            let (a, b) = (x + d[0], z + d[2]);
            if (0..side as i32).contains(&a) && (0..side as i32).contains(&b) && height[b as usize * n + a as usize].is_nan() {
                height[b as usize * n + a as usize] = from;
                queue.push_back((a, b));
            }
        }
    }
    Some(Floor { x0: lo[0], z0: lo[2], side, height, there })
}

/// The inside of a cave as it is dressed: where one can be in it, for a
/// camera, a player or what is put there.
pub struct Inside(Room);

impl Inside {
    pub fn read(dim: &Dimension, cave: &CaveShape, at: [i32; 3]) -> Option<Self> {
        let mut r = Room::read(dim, around(dim, cave, at)?, 0, None);
        for s in dim.structures.iter().filter(|s| !s.dresses()) {
            r.lay_in(s);
        }
        Some(Inside(r))
    }

    /// Whether there is but air at a block.
    pub fn free(&self, p: [i32; 3]) -> bool {
        matches!(self.0.of(p), CAVE | OPEN)
    }

    /// Whether one sees through a block, plants and water in the way or not.
    pub fn open(&self, p: [i32; 3]) -> bool {
        self.0.at(p).is_none_or(|i| self.0.kind[i] != ROCK)
    }

    /// The height of the lowest floor of a column one can stand on, or of
    /// the water over it.
    pub fn floor(&self, x: i32, z: i32) -> Option<i32> {
        let r = &self.0;
        (r.lo[1] + 1..r.lo[1] + r.size[1] - 2).find(|&y| matches!(r.of([x, y - 1, z]), ROCK | WATER) && !matches!(r.of([x, y, z]), ROCK | WATER) && !matches!(r.of([x, y + 1, z]), ROCK | WATER))
    }
}

/// Of the blocks `from`, those water can take the place of without running
/// out: rock or water under it and on each side but at its `lips`.
fn holds(r: &Room, from: Vec<P>, lips: &[P]) -> BTreeSet<P> {
    let mut pool: BTreeSet<P> = from.into_iter().collect();
    let mut look: Vec<P> = pool.iter().copied().collect();
    while let Some(p) = look.pop() {
        let kept = |q: P| pool.contains(&q) || keeps(r.of(q));
        if pool.contains(&p) && (!kept(up(p, -1)) || !lips.contains(&p) && SIDES.iter().any(|&d| !kept(add(p, d)))) {
            pool.remove(&p);
            look.extend(SIDES.iter().map(|&d| add(p, d)).chain([up(p, 1)]));
        }
    }
    pool
}

/// Lays the tiers over the floor, and their water.
fn lay(r: &mut Room, t: &Tiers, fill: &str) {
    let still = r.flow(0);
    let n = t.side as usize;
    let mut wet: Vec<P> = Vec::new();
    for (i, _) in t.on.iter().enumerate().filter(|o| *o.1) {
        let (x, z) = (t.x0 + (i % n) as i32, t.z0 + (i / n) as i32);
        if r.at([x, r.lo[1], z]).is_none() {
            continue;
        }
        let p = |y: i32| [x, y, z];
        let (ground, level) = (block_top(t.ground[i]), block_top(t.water[i]));
        let Some(was) = (r.lo[1] + 1..r.lo[1] + r.size[1] - 1).find(|&y| r.of(p(y - 1)) == ROCK && r.clear(p(y), 5)) else { continue };
        // Never up to the roof: it stays a way.
        if (ground - was).abs() > 24 || !(was.max(ground)..ground.max(level) + 4).all(|y| r.of(p(y)) == CAVE) {
            continue;
        }
        for y in was..ground {
            r.put(p(y), fill, ROCK);
        }
        for y in ground.max(r.lo[1] + 1)..was {
            r.put(p(y), "minecraft:air", CAVE);
        }
        let c = r.column(x, z);
        r.tier[c] = (was.min(ground) - 1, ground);
        wet.extend((ground..level).map(p));
    }
    // Where they meet something lower, a rim more.
    let all: BTreeSet<P> = wet.iter().copied().collect();
    for &w in &wet {
        for d in SIDES {
            let q = add(w, d);
            if all.contains(&q) || r.of(q) != CAVE || all.contains(&[q[0], w[1] - 1, q[2]]) {
                continue;
            }
            let foot = (0..24).find(|&k| r.of(up(q, -k)) == ROCK);
            if let Some(foot) = foot {
                (0..foot).for_each(|k| r.put(up(q, -k), fill, ROCK));
                let c = r.column(q[0], q[2]);
                let from = if r.tier[c] == (0, 0) { q[1] - foot } else { r.tier[c].0 };
                r.tier[c] = (from, r.tier[c].1.max(q[1] + 1));
            }
        }
    }
    for p in holds(r, wet, &[]) {
        r.put(p, &still, WATER);
    }
}

/// Thin falls from a pool of the tiers to a lower one: a notch through the
/// rim, and small basins where the water would land on rock.
fn spill(r: &mut Room, share: f32) -> usize {
    let from: Vec<P> = r.cells().filter(|&p| r.of(p) == WATER && r.of(up(p, 1)) == CAVE && r.tier[r.column(p[0], p[2])] != (0, 0) && part_of(r.chance(0x5911, p), 0) < share).collect();
    let mut made: Vec<P> = Vec::new();
    for from in from {
        if made.iter().any(|m| (m[0] - from[0]).abs() + (m[2] - from[2]).abs() < 5 && (m[1] - from[1]).abs() < 9) {
            continue;
        }
        let first = (r.chance(0x5912, from) >> 40) as usize;
        let Some(way) = (0..4).map(|k| SIDES[(k + first) % 4]).filter_map(|d| rill(r, from, d)).min_by_key(|w| w.still.len()) else { continue };
        way.run(r);
        made.push(from);
    }
    made.len()
}

/// The way a thread of water takes down: its still blocks, those it falls
/// through, and where each of its falls starts.
#[derive(Default)]
struct Rill {
    still: Vec<P>,
    fall: Vec<P>,
    lips: Vec<P>,
}

impl Rill {
    /// The longest it falls at once.
    fn longest(&self) -> usize {
        self.fall.chunk_by(|a, b| up(*b, 1) == *a).map(|f| f.len()).max().unwrap_or(0)
    }

    /// Whether it reads as a waterfall: tall, and broken by a ledge or two at
    /// most. Down a stair of blocks it is a ladder of blue cubes.
    fn falls(&self) -> bool {
        self.fall.len() > 9 && self.longest() < 25 && self.still.len() <= 2
    }

    fn run(self, r: &mut Room) {
        let [still, lip, falls] = [0, 1, 8].map(|k| r.flow(k));
        for p in self.still {
            r.put(p, &still, WATER);
            for q in [up(p, 1), up(p, 2)] {
                if r.of(q) == ROCK {
                    r.put(q, "minecraft:air", CAVE);
                }
            }
        }
        for p in self.fall {
            r.put(p, if self.lips.contains(&p) { &lip } else { &falls }, FALL);
        }
    }
}

/// The way from the water at `from` toward `d`, down to other water: over
/// the rock through basins of a block, and from ledge to ledge.
fn rill(r: &Room, from: P, d: P) -> Option<Rill> {
    let mut way = Rill::default();
    let aside = [d[2], 0, d[0]];
    let kept = |q: P| keeps(r.of(q));
    let basin = |q: P| r.of(q) == ROCK && [up(q, -1), add(q, aside), add(q, [-aside[0], 0, -aside[2]])].into_iter().all(kept);
    let mut p = from;
    for _ in 0..14 {
        let q = add(p, d);
        match r.of(q) {
            ROCK if basin(q) && (r.of(up(q, 1)) == CAVE || r.of(up(q, 2)) == CAVE) => {
                way.still.push(q);
                p = q;
            }
            WATER => return (q[1] < from[1]).then_some(way),
            CAVE => {
                let mut f = q;
                way.lips.push(q);
                while r.of(f) == CAVE {
                    way.fall.push(f);
                    f = up(f, -1);
                }
                match r.of(f) {
                    WATER => return Some(way),
                    ROCK if basin(f) && q[1] - f[1] > 1 && kept(add(f, [-d[0], 0, -d[2]])) => {
                        way.still.push(f);
                        p = f;
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    None
}

/// How wide a lake is at the least, in blocks of its surface: less is a
/// puddle, and the cave has no lake.
const LAKE: usize = 80;
/// The widest way out of the cave's part dressed that a sill closes for a
/// lake, in blocks, and a tenth of the lake's more.
const SILL: usize = 64;

/// Lays the lake: the water of the cave's lowest floors, up to one level.
/// Where it would run on into the part of the cave that is not dressed, a
/// sill of `fill` keeps it, as high as the water; where the way is too wide
/// for one, that body is not filled, and the level is lower, where more of
/// it stays. Returns that level, and how wide its largest piece is; none
/// when there is but room for puddles.
fn lake(r: &mut Room, wet: f32, fill: &str, stop: &AtomicBool) -> Option<(i32, usize)> {
    let still = r.flow(0);
    // The floors of the cave, by height.
    let mut floors: BTreeMap<i32, usize> = BTreeMap::new();
    for p in r.cells().filter(|&p| keeps(r.of(up(p, -1))) && r.clear(p, 4)) {
        *floors.entry(p[1]).or_default() += 1;
    }
    let most = floors.values().sum::<usize>() as f32 * wet * 0.7;
    let mut under = 0;
    let highest = floors.iter().find(|(_, n)| { under += **n; under as f32 > most }).map(|f| *f.0)?;
    let mut best: (Body, i32) = (Body::default(), 0);
    // (Two dozen levels at the most, however tall the cave.)
    let step = ((highest - r.lo[1]) / 24 + 1).max(2) as usize;
    for level in (r.lo[1]..=highest).rev().step_by(step) {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let body = body_of(r, level);
        let ran = body.ran;
        if body.widest > best.0.widest {
            best = (body, level);
        }
        if !ran && best.0.widest >= LAKE {
            break;
        }
    }
    let (body, level) = best;
    if body.widest < LAKE {
        return None;
    }
    for &p in &body.water {
        r.put(p, &still, WATER);
    }
    uneven(r, &body.water, level, fill);
    for p in body.sills {
        r.put(p, fill, ROCK);
    }
    Some((level, body.widest))
}

/// Makes a lake's bed uneven: mounds of `fill` up to three blocks high where
/// it is deep enough to stay under two of water. The bed of a cave goes down
/// in the even steps of its walls, which clear water shows as a stair.
fn uneven(r: &mut Room, water: &[P], level: i32, fill: &str) {
    let still = r.flow(0);
    for &p in water.iter().filter(|&&p| p[1] < level - 2) {
        if r.of(up(p, -1)) != ROCK || r.of(p) != WATER {
            continue;
        }
        let (x, z) = (p[0] as f32 + 0.5, p[2] as f32 + 0.5);
        let n = gradient(r.seed ^ 0xBED1, x / 7.0, 0.0, z / 7.0) + 0.5 * gradient(r.seed ^ 0xBED2, x / 2.6, 0.0, z / 2.6) + 0.08 * (part_of(r.chance(0xBED3, p), 0) - 0.5);
        let high = ((n + 0.12) * 5.5) as i32;
        for y in p[1]..(p[1] + high.clamp(0, 3)).min(level - 2) {
            if r.of([p[0], y, p[2]]) != WATER {
                break;
            }
            r.put([p[0], y, p[2]], fill, ROCK);
        }
    }
    // By the shore, where it is too shallow for that: a block more or less
    // here and there, and the water comes in where the bank is low.
    let rough = |r: &Room, p: P| gradient(r.seed ^ 0xBED4, p[0] as f32 / 5.5, 0.0, p[2] as f32 / 5.5) + 0.16 * (part_of(r.chance(0xBED5, p), 0) - 0.5);
    let dig = |r: &mut Room, q: P| {
        if r.of(q) == ROCK && SIDES.iter().chain([&[0, -1, 0]]).all(|&d| keeps(r.of(add(q, d)))) {
            r.put(q, &still, WATER);
        }
    };
    for &p in water.iter().filter(|p| (level - 3..level).contains(&p[1])) {
        if r.of(up(p, -1)) != ROCK || r.of(p) != WATER {
            continue;
        }
        let n = rough(r, p);
        if n > if p[1] < level - 1 { 0.2 } else { 0.36 } {
            r.put(p, fill, ROCK);
        } else if n < -0.2 {
            dig(r, up(p, -1));
        }
        if p[1] == level - 1 {
            for q in SIDES.map(|d| add(p, d)) {
                if r.of(up(q, 1)) == CAVE && rough(r, q) < -0.05 {
                    dig(r, q);
                }
            }
        }
    }
    // No hole of a block or two left in the bed: a square of dark water.
    let bed: BTreeSet<P> = water.iter().flat_map(|&p| [p, up(p, -1)]).filter(|&p| p[1] < level - 1).collect();
    for _ in 0..2 {
        for &p in &bed {
            if r.of(p) == WATER && r.of(up(p, -1)) == ROCK && SIDES.iter().filter(|&&d| r.of(add(p, d)) == ROCK).count() > 2 {
                r.put(p, fill, ROCK);
            }
        }
    }
}

/// The water of a lake up to a level.
#[derive(Default)]
struct Body {
    water: Vec<P>,
    /// The blocks of the cave made rock to keep it.
    sills: Vec<P>,
    /// How wide its largest piece is, in blocks of its surface.
    widest: usize,
    /// Whether there is more that would run out.
    ran: bool,
}

/// The cave's air under `level` that water would stay in, sills laid where
/// it ends.
fn body_of(r: &Room, level: i32) -> Body {
    let mut seen = vec![false; r.kind.len()];
    let mut out = Body::default();
    let mut all: Vec<P> = Vec::new();
    for from in r.cells().take_while(|p| p[1] < level) {
        let i = r.at(from).expect("in the box");
        if r.kind[i] != CAVE || seen[i] {
            continue;
        }
        seen[i] = true;
        all.clear();
        all.push(from);
        let (mut n, mut ends) = (0, BTreeSet::new());
        while n < all.len() {
            let p: P = all[n];
            n += 1;
            for q in SIDES.into_iter().chain([[0, -1, 0], [0, 1, 0]]).map(|d| add(p, d)).filter(|q| q[1] < level) {
                match r.at(q) {
                    Some(j) if r.kind[j] == CAVE => if !std::mem::replace(&mut seen[j], true) { all.push(q) },
                    Some(j) if keeps(r.kind[j]) => {}
                    _ => { ends.insert(p); }
                }
            }
        }
        if ends.len() > SILL + all.len() / 10 {
            out.ran = true;
            continue;
        }
        let wide = all.iter().filter(|p| p[1] == level - 1 && !ends.contains(*p)).count();
        if wide < 12 {
            continue;
        }
        out.widest = out.widest.max(wide);
        out.water.extend(all.iter().filter(|p| !ends.contains(*p)));
        out.sills.extend(ends);
    }
    out
}

/// Water that falls to the lake, from ledge to ledge where there are some:
/// over the edge of a gallery that opens high in a wall, or out of the wall
/// itself, from a stream dug back from there. Two to four blocks wide, the
/// widest parted by a rock: a single block of it reads as a pole, so where
/// there is no room for two there is none.
fn falls(r: &mut Room, level: i32, count: usize, fill: &str) -> Vec<P> {
    let still = r.flow(0);
    let out = |r: &Room, p: P| {
        let mut open = SIDES.into_iter().filter(|&d| r.of(add(p, d)) != ROCK);
        open.next().filter(|&d| open.next().is_none() && r.of(add(p, d)) == CAVE)
    };
    let mut all: Vec<(f32, P)> = Vec::new();
    for p in r.cells().filter(|p| p[1] > level + 9 && r.of(*p) == ROCK) {
        let Some(way) = out(r, p).and_then(|d| rill(r, p, d)).filter(Rill::falls) else { continue };
        // Better from a floor it can come along than out of bare rock, and
        // broken on its way.
        let floor = if r.clear(up(p, 1), 3) { 2.2 } else { 1.0 };
        let broken = 1.0 + 0.8 * way.still.len().min(2) as f32;
        all.push((way.fall.len().min(36) as f32 * floor * broken * (0.6 + 0.4 * part_of(r.chance(0xFA11, [p[0] >> 2, p[1], p[2] >> 2]), 0)), p));
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let far = |a: P, b: P| (a[0] - b[0]).abs().max((a[2] - b[2]).abs());
    let fits: BTreeSet<P> = all.iter().map(|a| a.1).collect();
    let mut made: Vec<P> = Vec::new();
    for &(_, at) in &all {
        if made.len() >= count {
            break;
        }
        if made.iter().any(|m| far(*m, at) < 40) {
            continue;
        }
        // Along the wall, both ways, as far as the water can fall there too.
        let h = r.chance(0xFA12, at);
        let Some(d) = out(r, at) else { continue };
        let mut lips = vec![at];
        for along in [[d[2], 0, d[0]], [-d[2], 0, -d[0]]] {
            let mut p = add(at, along);
            while lips.len() < 3 + (h % 3) as usize && fits.contains(&p) && out(r, p) == Some(d) {
                lips.push(p);
                p = add(p, along);
            }
        }
        lips.sort();
        if lips.len() == 5 {
            lips.remove(1 + (h >> 8) as usize % 3);
        }
        // The stream it comes by, along the floor there.
        let mut bed: Vec<P> = lips.clone();
        for (dx, dz) in (-16..=16i32).flat_map(|x| (-16..=16i32).map(move |z| (x, z))) {
            let p = [at[0] + dx, at[1], at[2] + dz];
            let off = ((dx * dx + dz * dz) as f32).sqrt();
            if r.of(p) == ROCK && r.of(up(p, 1)) == CAVE && off < 16.0 && gradient(r.seed ^ 0xFA13, p[0] as f32 / 9.0, 0.0, p[2] as f32 / 9.0).abs() < 0.32 - off * 0.012 {
                bed.push(p);
            }
        }
        let bed = holds(r, bed, &lips);
        let ways: Vec<Rill> = lips.iter().filter(|p| bed.contains(*p)).filter_map(|&p| rill(r, p, out(r, p)?).filter(Rill::falls)).collect();
        if ways.len() < 2 {
            continue;
        }
        for &p in &bed {
            r.put(p, &still, WATER);
        }
        // What it breaks on: a stone at its lip, another on its way down.
        let mut broken: Vec<(P, P)> = Vec::new();
        for (n, w) in ways.iter().enumerate().filter(|w| w.1.still.is_empty()) {
            let (g, long) = (r.chance(0xFA14, w.fall[0]), w.fall.len());
            let deep = if n == (h >> 16) as usize % ways.len() { 0 } else if part_of(g, 0) < 0.7 { (long as f32 * (0.3 + 0.35 * part_of(g, 24))) as usize } else { continue };
            broken.push((w.fall[deep], d));
        }
        let feet: Vec<P> = ways.iter().filter_map(|w| w.fall.last().map(|&f| up(f, -1))).collect();
        ways.into_iter().for_each(|w| w.run(r));
        broken.into_iter().for_each(|(q, d)| ledge(r, q, d, fill));
        // The stones at its foot, where the lake is shallow.
        for (dx, dz) in (-3..=3i32).flat_map(|x| (-3..=3i32).map(move |z| (x, z))) {
            for p in feet.iter().map(|&f| add(f, [dx, 0, dz])) {
                let g = r.chance(0xFA15, p);
                let deep = (0..5).take_while(|&k| r.of(up(p, -k)) == WATER).count() as i32;
                if deep < 5 && r.of(up(p, 1)) == CAVE && part_of(g, 0) < 0.22 {
                    let over = i32::from(part_of(g, 24) < 0.4);
                    (1 - deep..=over).for_each(|k| r.put(up(p, k), fill, ROCK));
                }
            }
        }
        made.push(at);
    }
    made
}

/// Has the water that falls at `q`, away from the wall toward `d`, land there
/// on a stone and fall on from its edge, a block farther out: nothing where it
/// has no way down from there.
fn ledge(r: &mut Room, q: P, d: P, fill: &str) {
    let front = add(q, d);
    let long = (0..64).take_while(|&k| r.of(up(front, -k)) == CAVE).count() as i32;
    let under: Vec<P> = (1..64).map(|k| up(q, -k)).take_while(|&p| r.of(p) == FALL).collect();
    let sides = [add(q, [d[2], 0, d[0]]), add(q, [-d[2], 0, -d[0]])];
    if long < 4 || under.len() < 4 || !matches!(r.of(up(front, -long)), WATER | WET) || sides.iter().any(|&s| !matches!(r.of(s), ROCK | FALL | WATER | CAVE)) {
        return;
    }
    let first = r.name(up(q, 1)) != r.fluid;
    let [lip, on, falls] = [1, 2, 8].map(|k| r.flow(k));
    // (Behind it too, where the wall draws back under what it comes from.)
    for s in sides.into_iter().chain([add(q, [-d[0], 0, -d[2]])]) {
        if r.of(s) == CAVE {
            r.put(s, fill, ROCK);
        }
    }
    for (n, p) in under.into_iter().enumerate() {
        // (Water beside it that lands on a stone was kept there by this one.)
        let holds = SIDES.iter().any(|&d| r.of(add(p, d)) == FALL && r.of(up(add(p, d), -1)) == ROCK);
        let rock = n == 0 || holds;
        r.put(p, if rock { fill } else { "minecraft:air" }, if rock { ROCK } else { CAVE });
    }
    for k in 0..long {
        r.put(up(front, -k), if k > 0 { &falls } else if first { &on } else { &lip }, FALL);
    }
}

/// How large a column is at the most, in blocks of its section, and how tall
/// at the least.
const COLUMN: usize = 70;
const TALL: i32 = 7;

/// Covers the columns a cave was carved with in `block`, and spreads them out
/// at their foot and their head, as dripstone grows on them.
fn columns(r: &mut Room, block: &str, clear: &[(P, f32)]) {
    // What stands free, height by height.
    let mut seen = vec![false; r.kind.len()];
    let mut free: BTreeSet<P> = BTreeSet::new();
    let mut all: Vec<P> = Vec::new();
    for from in r.cells() {
        let i = r.at(from).expect("in the box");
        if r.kind[i] != ROCK || std::mem::replace(&mut seen[i], true) {
            continue;
        }
        all.clear();
        all.push(from);
        let (mut n, mut whole) = (0, true);
        while n < all.len() {
            let p = all[n];
            n += 1;
            for q in SIDES.map(|d| add(p, d)) {
                match r.at(q) {
                    Some(j) if r.kind[j] == ROCK => if !std::mem::replace(&mut seen[j], true) { all.push(q) },
                    Some(_) => {}
                    None => whole = false,
                }
            }
        }
        if whole && all.len() <= COLUMN {
            free.extend(&all);
        }
    }
    let mut left = free.clone();
    while let Some(from) = left.pop_first() {
        let mut one = vec![from];
        let mut n = 0;
        while n < one.len() {
            let p = one[n];
            for q in SIDES.into_iter().chain([[0, 1, 0], [0, -1, 0]]).map(|d| add(p, d)) {
                if left.remove(&q) {
                    one.push(q);
                }
            }
            n += 1;
        }
        let (lo, hi) = one.iter().fold((i32::MAX, i32::MIN), |b, p| (b.0.min(p[1]), b.1.max(p[1])));
        // What hangs ends in points, not in a flat square of blocks: longer
        // the farther from its edge.
        let own: BTreeSet<P> = one.iter().copied().collect();
        let mut tips: Vec<P> = Vec::new();
        for &p in one.iter().filter(|&&p| hi - lo > 1 && r.of(up(p, 1)) == ROCK && r.reached(0xC011, p)) {
            let drop = (1..24).take_while(|&k| r.of(up(p, -k)) == CAVE).count() as i32;
            if drop < 6 {
                continue;
            }
            let edge = (1..5).find(|&k| SIDES.iter().any(|&d| !own.contains(&add(p, d.map(|v| v * k))))).unwrap_or(5) as f32;
            let long = (edge * 2.6 - 1.4 + 1.8 * (part_of(r.chance(0xC013, p), 0) - 0.5)).round() as i32;
            tips.extend((1..=long.min(drop / 2)).map(|k| up(p, -k)));
        }
        if hi - lo + 1 < TALL {
            grow(r, tips, block, clear);
            continue;
        }
        // (An end that hangs in the air has nothing to spread out on.)
        let stands = |y: i32, way: i32| one.iter().any(|p| p[1] == y && r.of(up(*p, way)) == ROCK);
        let ends = [(lo, 1, stands(lo, -1)), (hi, -1, stands(hi, 1))];
        let long = ((hi - lo + 1) as f32 * 0.34).clamp(3.0, 10.0);
        let mut more: BTreeSet<P> = BTreeSet::new();
        for &p in &one {
            for (end, way, _) in ends.into_iter().filter(|e| e.2) {
                let off = ((p[1] - end) * way) as f32;
                let wide = 3.4 * (1.0 - off / long).max(0.0).powf(1.6);
                for (dx, dz) in (-3..=3i32).flat_map(|x| (-3..=3i32).map(move |z| (x, z))) {
                    let q = add(p, [dx, 0, dz]);
                    let d = ((dx * dx + dz * dz) as f32).sqrt() + 0.9 * part_of(r.chance(0xC010, [q[0], end, q[2]]), 0) - 0.3;
                    if d > wide {
                        continue;
                    }
                    // (Down to the floor beside it, or up to the roof.)
                    let on = if off < 0.5 { (0..4).take_while(|&k| r.of(up(q, -way * k)) == CAVE).count() as i32 } else { 1 };
                    more.extend((0..on).map(|k| up(q, -way * k)).filter(|&q| r.of(q) == CAVE));
                }
            }
        }
        let skin: Vec<P> = one.iter().copied().filter(|&p| SIDES.iter().chain([&[0, 1, 0], &[0, -1, 0]]).any(|&d| r.of(add(p, d)) != ROCK) && r.reached(0xC011, p) && r.patch(0xC012, p, 5.0, 0.86)).collect();
        grow(r, skin, block, &[]);
        grow(r, more.into_iter().filter(|&q| r.reached(0xC011, q)).chain(tips).collect(), block, clear);
    }
}

/// Makes `all` of `block`, but in the clearings.
fn grow(r: &mut Room, all: Vec<P>, block: &str, clear: &[(P, f32)]) {
    for p in all {
        if clear.iter().any(|(c, far)| (0..3).map(|k| ((p[k] - c[k]) as f32).powi(2)).sum::<f32>() < far * far) {
            continue;
        }
        r.put(p, block, ROCK);
        if let Some(i) = r.at(p) {
            r.held[i] = true;
        }
    }
}

/// Breaks the walls and the roof into columns a block wide, each a little out
/// or in of its neighbours, and broken off at its own heights.
fn joints(r: &mut Room, fill: &str, clear: &[(P, f32)]) {
    let step = |r: &Room, p: P| {
        let own = r.chance(0x7017, [p[0], 0, p[2]]);
        let long = 5 + (own % 6) as i32;
        part_of(r.chance(0x7018, [p[0], (p[1] + (own >> 8) as i32 % 11).div_euclid(long), p[2]]), 0)
    };
    let all = || SIDES.into_iter().chain([[0, 1, 0], [0, -1, 0]]);
    let (mut out, mut dug) = (Vec::new(), Vec::new());
    for p in r.cells().filter(|&p| r.reached(0x7019, p)) {
        match r.of(p) {
            // (Off the floor, that it stays a way, and off what falls.)
            CAVE if r.clear(up(p, -4), 4) && !all().any(|d| r.of(add(p, d)) == FALL) => {
                if SIDES.iter().any(|&d| r.of(add(p, d)) == ROCK) && step(r, p) < 0.36 {
                    out.push(p);
                } else if r.of(up(p, 1)) == ROCK && r.clear(up(p, -9), 9) {
                    let t = part_of(r.chance(0x701A, [p[0], 0, p[2]]), 0);
                    out.extend((0..(t * t * 5.0) as i32).map(|k| up(p, -k)));
                }
            }
            ROCK if r.tier[r.column(p[0], p[2])] == (0, 0) && !r.at(p).is_some_and(|i| r.held[i]) && SIDES.iter().any(|&d| r.of(add(p, d)) == CAVE) && all().all(|d| matches!(r.of(add(p, d)), ROCK | CAVE)) && step(r, p) > 0.74 => dug.push(p),
            _ => {}
        }
    }
    for p in out.into_iter().filter(|&p| !clear.iter().any(|(c, far)| (0..3).map(|k| ((p[k] - c[k]) as f32).powi(2)).sum::<f32>() < far * far)) {
        r.put(p, fill, ROCK);
    }
    for p in dug {
        r.put(p, "minecraft:air", CAVE);
    }
}

/// Pools dug in the floors over the lake.
fn pools(r: &mut Room, level: i32, share: f32) {
    let still = r.flow(0);
    let flat: Vec<P> = r.cells().filter(|&p| p[1] > level + 1 && r.of(p) == ROCK && r.clear(up(p, 1), 3) && r.tier[r.column(p[0], p[2])] == (0, 0) && r.patch(0x9001, p, 9.0, share)).collect();
    // (Two blocks deep where they are wide; one of a block or two is a
    // puddle nothing would leave there.)
    let pool = holds(r, flat, &[]);
    let near = |pool: &BTreeSet<P>, p: P| SIDES.iter().filter(|&&d| pool.contains(&add(p, d))).count();
    let pool = holds(r, pool.iter().copied().filter(|&p| near(&pool, p) > 1).collect(), &[]);
    let deep: Vec<P> = pool.iter().filter(|&&p| near(&pool, p) == 4).map(|&p| up(p, -1)).collect();
    let deep = holds(r, deep.into_iter().filter(|&p| r.of(p) == ROCK).collect(), &[]);
    for p in pool.into_iter().chain(deep) {
        r.put(p, &still, WATER);
    }
}

/// Which way the rock at `p` is looked at from the cave, and from where.
fn faces(r: &Room, p: P) -> Option<(Place, P)> {
    let open = |q: P| matches!(r.of(q), CAVE | FALL);
    let wet = |q: P| matches!(r.of(q), WATER | WET);
    let side = SIDES.iter().map(|&d| add(p, d)).find(|&q| open(q));
    let (from, to) = r.tier[r.column(p[0], p[2])];
    if from < to && wet(up(p, 1)) {
        return Some((Place::Basin, p));
    }
    if from < to && (from..to).contains(&p[1]) && !wet(up(p, 1)) {
        if open(up(p, 1)) {
            // (Only what holds a pool is a rim: the steps of a face are of it.)
            let holds = (-2..=2).any(|x| (-2..=2).any(|z| (-1..=0).any(|y| wet(add(p, [x, y, z])))));
            return Some((if holds { Place::Rim } else { Place::RimFace }, up(p, 1)));
        }
        if let Some(q) = side {
            return Some((Place::RimFace, q));
        }
    }
    if open(up(p, 1)) {
        let near = (-3..=3i32).any(|x| (-3..=3i32).any(|z| x * x + z * z < 11 && (-1..=1).any(|y| wet(add(p, [x, y, z])))));
        return Some((if near { Place::Shore } else { Place::Floor }, up(p, 1)));
    }
    if wet(up(p, 1)) || SIDES.iter().any(|&d| wet(add(p, d))) {
        return Some((Place::Shore, p));
    }
    if open(up(p, -1)) {
        return Some((Place::Ceiling, up(p, -1)));
    }
    side.map(|q| (Place::Wall, q))
}

/// The blocks of a tree of `high` blocks at `foot`: its trunk leans, its
/// crown is wide and low.
fn tree(foot: P, log: &str, leaves: &Blocks, high: i32, h: u64) -> Vec<(P, String)> {
    let mut out: Vec<(P, String)> = Vec::new();
    let lean = SIDES[(h & 3) as usize];
    let axis = |d: P| log.replace("{axis}", if d[0] != 0 { "x" } else if d[2] != 0 { "z" } else { "y" });
    let mut p = foot;
    let bend = 1 + high / 2;
    for k in 0..high {
        out.push((p, axis([0, 1, 0])));
        if k >= bend {
            p = add(p, lean);
            out.push((p, axis(lean)));
        }
        p = up(p, 1);
    }
    let mut crowns = vec![(p, 2.1 + high as f32 * 0.17)];
    // A second bough, another way, on the larger ones.
    if high > 4 {
        let side = SIDES[((h & 3) + 1 + (h >> 2) % 2) as usize % 4];
        let mut b = up(foot, bend);
        for _ in 0..high / 3 + 1 {
            b = add(b, side);
            out.push((b, axis(side)));
        }
        crowns.push((up(b, 1), 1.6 + high as f32 * 0.13));
    }
    let mut taken: BTreeSet<P> = out.iter().map(|b| b.0).collect();
    for (c, wide) in crowns {
        let reach = wide.ceil() as i32;
        for (y, z, x) in (-1..=2i32).flat_map(|y| (-reach..=reach).flat_map(move |z| (-reach..=reach).map(move |x| (y, z, x)))) {
            let q = add(c, [x, y, z]);
            let g = hash3(h, q[0], q[1], q[2]);
            let far = ((x * x + z * z) as f32) / (wide * wide);
            let v = if y < 0 { 0.55 } else { y as f32 / 2.4 };
            if far + v * v < 0.8 + 0.4 * part_of(g, 0)
                && taken.insert(q)
                && let Some(b) = pick(leaves, g >> 32)
            {
                out.push((q, b.into()));
            }
        }
    }
    out
}

/// What dressing a cave did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dressed {
    /// The structure's number in the map; `None` when there was nothing to
    /// dress.
    pub id: Option<u32>,
    pub blocks: usize,
    /// The level of the lake: the height of the air over it.
    pub level: Option<i32>,
    /// How wide the largest piece of the lake is, in blocks of its surface.
    pub wide: usize,
    /// Where water falls into it from, and how many falls there are between
    /// the pools of the tiers.
    pub falls: Vec<[i32; 3]>,
    pub spills: usize,
    /// How many basins its terraces have.
    pub basins: usize,
}

/// Dresses `cave`, cut before at the block `at`, its floor laid anew with
/// `tiers` where there are some. One step of undo with what else `edit`
/// does; the structure it adds is all it changes.
pub fn dress(edit: &mut Edit, cave: &CaveShape, at: [i32; 3], dressing: &Dressing, tiers: Option<&Tiers>) -> Dressed {
    let Some(within) = around(edit.dim(), cave, at) else { return Dressed::default() };
    let mut r = Room::read(edit.dim(), within, dressing.seed, None);
    if dressing.look.lava {
        r.with_lava(edit.dim().kind == DimensionKind::Nether);
    }
    let Some((mut out, mut s)) = clothe(r, dressing, at, tiers, &AtomicBool::new(false)) else { return Dressed::default() };
    s.id = edit.dim().next_structure_id();
    out.id = Some(s.id);
    edit.structures_mut().push(Arc::new(s));
    out
}

/// Dresses a room, about `at` for what is but in a part of it: what it did, and the structure that does it, without a
/// number. None when there is nothing to dress, or once `stop` is set.
fn clothe(mut r: Room, dressing: &Dressing, at: P, tiers: Option<&Tiers>, stop: &AtomicBool) -> Option<(Dressed, Structure)> {
    let stopped = || stop.load(Ordering::Relaxed);
    r.day();
    let look = &dressing.look;
    let mut out = Dressed::default();
    if let Some(t) = tiers {
        lay(&mut r, t, &look.fill);
    }
    if let Some(block) = &look.columns {
        columns(&mut r, block, &dressing.clear);
    }
    if dressing.water > 0.0 {
        if dressing.stepped {
            out.basins = terraces::terraces(&mut r, at, &look.fill, &look.crust, stop);
        } else if dressing.lake && let Some((level, wide)) = lake(&mut r, dressing.water.min(1.0), &look.fill, stop) {
            (out.level, out.wide) = (Some(level), wide);
        }
        out.spills = spill(&mut r, dressing.water);
        if stopped() {
            return None;
        }
        if let Some(level) = out.level {
            out.falls = falls(&mut r, level, (dressing.water * 4.0).round() as usize, &look.fill);
        }
        if !dressing.stepped && (out.level.is_some() || !dressing.lake) {
            let over = out.level.unwrap_or(r.lo[1] - 1);
            // (Few beside a lake, which they are not to be taken for.)
            pools(&mut r, over, dressing.water * if out.level.is_some() && tiers.is_none() { 0.2 } else { 0.6 });
        }
        // (A stream dug by the side of another may have opened it.)
        let open: Vec<P> = r.cells().filter(|&p| r.of(p) == WATER).flat_map(|p| SIDES.into_iter().chain([[0, -1, 0]]).map(move |d| add(p, d))).filter(|&q| r.of(q) == CAVE).collect();
        for q in open {
            r.put(q, &look.fill, ROCK);
        }
    }

    if look.jointed {
        joints(&mut r, &look.fill, &dressing.clear);
    }

    // The rock at the surface.
    let rock: Vec<(P, Place, P)> = r.cells().filter(|&p| r.of(p) == ROCK).filter_map(|p| faces(&r, p).map(|(k, q)| (p, k, q))).collect();
    for &(p, place, _) in &rock {
        for (n, c) in look.coats.iter().enumerate().filter(|c| c.1.place == place) {
            // (What grows less covers less.)
            if c.flat && SIDES.iter().any(|&d| r.of(add(p, d)) != ROCK) {
                continue;
            }
            let share = if c.share >= 1.0 { 1.0 } else { c.share * dressing.density.clamp(0.0, 1.25).sqrt() };
            // (Under water their edges are ragged: washed, not laid.)
            let from = if matches!(place, Place::Basin | Place::Shore) { r.astray(0xC0A9, p) } else { p };
            if r.patch(0xC0A7 + n as u64, from, c.patch, share) && !r.at(p).is_some_and(|i| r.held[i]) {
                if !r.reached(0xC0A7, p) {
                    break;
                }
                if let Some(b) = pick(&c.blocks, r.chance(0xC0A8, p)).filter(|b| !drops(b) || r.of(up(p, -1)) == ROCK) {
                    r.put(p, b, ROCK);
                }
                break;
            }
        }
        if place != Place::Basin && matches!(r.of(up(p, 1)), WATER | WET) && r.patch(0xBED, r.astray(0xBEE, p), 6.0, 0.7) && (!drops(&look.bed) || r.of(up(p, -1)) == ROCK) {
            r.put(p, &look.bed, ROCK);
        }
    }

    let mut lichen: BTreeSet<P> = BTreeSet::new();
    for (n, g) in look.growths.iter().enumerate() {
        if stopped() {
            return None;
        }
        let salt = 0x6700 + n as u64;
        if g.place == Place::Land {
            rooted(&mut r, g, salt, dressing);
            continue;
        }
        // Where it would stand, and the rock it would hold to.
        let spots: Vec<(P, P)> = match g.place {
            Place::Shallows => r.cells().filter(|&p| r.of(p) == WATER && r.of(up(p, 1)) == CAVE && r.of(up(p, -1)) == ROCK).map(|p| (p, up(p, -1))).collect(),
            Place::Basin => r.cells().filter(|&p| r.of(p) == WATER && r.of(up(p, -1)) == ROCK).map(|p| (p, up(p, -1))).collect(),
            // (What clings to a face is beside it, its top edge too.)
            Place::RimFace if matches!(g.form, Form::Cling(_) | Form::Trail { .. } | Form::Lip { .. }) => rock.iter().filter(|s| s.1 == Place::RimFace).filter_map(|s| SIDES.iter().map(|&d| add(s.0, d)).find(|&q| r.of(q) == CAVE).map(|q| (q, s.0))).collect(),
            // (Any side of the rock is a wall.)
            Place::Wall => r.cells().filter(|&p| r.of(p) == CAVE).filter_map(|p| SIDES.iter().map(|&d| add(p, d)).find(|&q| r.of(q) == ROCK).map(|q| (p, q))).collect(),
            _ => rock.iter().filter(|s| s.1 == g.place && s.2 != s.0 || g.place == Place::Floor && s.1 == Place::Shore && s.2 == up(s.0, 1)).map(|s| (s.2, s.0)).collect(),
        };
        for (p, held) in spots {
            let h = r.chance(salt, p);
            let sky = if g.sky > 0.0 { (-(r.sky[r.column(p[0], p[2])] as f32) / g.sky).exp() } else { 1.0 };
            // (Lichen and sea pickles are of the light there is, not of what
            // grows.)
            let glows = match &g.form {
                Form::Cling(b) => b.contains("glow_lichen"),
                Form::Single(b) => b.iter().all(|b| b.0.contains("sea_pickle")),
                _ => false,
            };
            let often = if glows { dressing.light } else { dressing.density };
            if part_of(h, 0) >= g.share * often * sky || !r.patch(salt, p, g.patch.0, g.patch.1) || !r.reached(salt, p) {
                continue;
            }
            let low = matches!(&g.form, Form::Single(b) if b.iter().all(|b| ["carpet", "grass", "moss", "fern"].iter().any(|n| b.0.contains(n)))) || matches!(g.form, Form::Layers(_) | Form::Cling(_));
            let wet = r.of(p) == WATER;
            if !wet && r.of(p) != CAVE {
                continue;
            }
            let way = if g.place == Place::Ceiling { -1 } else { 1 };
            let room = 1 + (1..64).take_while(|&k| r.of(up(p, way * k)) == CAVE).count() as i32;
            let clings = matches!(g.form, Form::Cling(_) | Form::Trail { .. } | Form::Lip { .. });
            if room < g.room && !clings {
                continue;
            }
            let lit = |k: i32| part_of(r.chance(salt ^ 0x117, up(p, k)), 0) < g.bright * dressing.light;
            let fill = |s: &str, k: i32| s.replace("{lit}", if lit(k) { "true" } else { "false" }).replace("{facing}", FACING[(h >> 40) as usize & 3]).replace("{wet}", if wet && k == 0 { "true" } else { "false" });
            let t = part_of(h, 24);
            // (Lichen is in spots, not in strips down a wall.)
            if glows && clings && (-3..=3).filter(|&k| lichen.contains(&up(p, k))).count() > 1 {
                continue;
            }
            let mut blocks: Vec<(P, String)> = Vec::new();
            match &g.form {
                Form::Single(list) => blocks.extend(pick(list, h >> 20).map(|b| (p, fill(b, 0)))),
                Form::Lip { block, body, tip, long } => {
                    // (Over a drop, clear of what is under.)
                    let drop = (1..32).take_while(|&k| r.of(up(p, -k)) == CAVE).count() as i32;
                    if drop < long.0 + 1 {
                        continue;
                    }
                    let long = (long.0 + ((long.1 - long.0) as f32 * t + 0.5) as i32).min(drop - 1);
                    blocks.push((p, block.clone()));
                    blocks.extend((1..=long).map(|k| (up(p, -k), fill(if k == long { tip } else { body }, -k))));
                }
                Form::Layers(state) => {
                    let steps = SIDES.iter().filter(|&&d| r.of(add(p, d)) == ROCK).count() as i32;
                    let n = (if steps > 0 { 3 + steps } else { 1 } + (t * 3.0) as i32).min(7);
                    blocks.push((p, state.replace("{layers}", &n.to_string())));
                }
                Form::Column { body, tip, long } => {
                    // (Short ones are many, long ones few; none reaches the
                    // other side.)
                    let most = if g.place == Place::Ceiling { (room * 3 / 5).max(1) } else { room - 1 };
                    let long = (long.0 + ((long.1 - long.0) as f32 * t * t * t.sqrt() + 0.5) as i32).min(most).max(long.0.min(room));
                    blocks.extend((0..long).map(|k| (up(p, way * k), fill(if k + 1 == long { tip } else { body }, way * k))));
                }
                Form::Spike { tip, frustum, middle, base, long } => {
                    // (Its end stays off what comes the other way.)
                    let long = (long.0 + ((long.1 - long.0) as f32 * t * t + 0.5) as i32).min(room * 2 / 5).max(1);
                    let part = |k: i32| match long - 1 - k {
                        0 => tip,
                        1 => frustum,
                        _ if k == 0 => base,
                        _ => middle,
                    };
                    blocks.extend((0..long).map(|k| (up(p, way * k), part(k).clone())));
                }
                Form::Pillar { block, wide } => {
                    let wide = (wide.0 + (wide.1 - wide.0) * t) * (room as f32 / 18.0).clamp(0.6, 1.8);
                    let foot = up(p, 1 - room);
                    if r.of(up(foot, -1)) != ROCK {
                        continue;
                    }
                    let (over, below) = (room as f32 * (0.3 + 0.35 * part_of(h, 44)), room as f32 * (0.15 + 0.25 * part_of(h, 50)));
                    let far = wide.ceil() as i32;
                    for (dx, dz) in (-far..=far).flat_map(|x| (-far..=far).map(move |z| (x, z))) {
                        let d = ((dx * dx + dz * dz) as f32).sqrt() + 0.8 * part_of(r.chance(salt, [p[0] + dx, 0, p[2] + dz]), 0);
                        let left = 1.0 - d / wide;
                        if left <= 0.0 {
                            continue;
                        }
                        // (Steep at its tip, spread out at its root.)
                        for (from, long, way) in [(p, over, -1), (foot, below, 1)] {
                            let long = (long * left.powf(0.8)).round() as i32;
                            let root = (1..=5).take_while(|&k| r.of(add(from, [dx, -way * k, dz])) == CAVE).count() as i32;
                            if root < 5 {
                                blocks.extend((-root..long).map(|k| add(from, [dx, way * k, dz])).take_while(|&q| r.of(q) == CAVE).map(|q| (q, block.clone())));
                            }
                        }
                    }
                }
                Form::Cling(state) => {
                    let mut s = state.replace("{up}", if r.of(up(p, 1)) == ROCK { "true" } else { "false" }).replace("{down}", if r.of(up(p, -1)) == ROCK { "true" } else { "false" });
                    for (d, name) in SIDES.iter().zip(FACING) {
                        s = s.replace(&format!("{{{name}}}"), if r.of(add(p, *d)) == ROCK { "true" } else { "false" });
                    }
                    blocks.push((p, s));
                }
                Form::Trail { block, long } => {
                    let side = [held[0] - p[0], 0, held[2] - p[2]];
                    let mut s = block.clone();
                    for (d, name) in SIDES.iter().zip(FACING) {
                        s = s.replace(&format!("{{{name}}}"), if *d == side { "true" } else { "false" });
                    }
                    let long = long.0 + ((long.1 - long.0) as f32 * t * t) as i32;
                    blocks.extend((0..long).map(|k| up(p, -k)).take_while(|&q| r.of(q) == CAVE).map(|q| (q, s.clone())));
                }
                Form::Tree { log, leaves, high } => {
                    let high = (high.0 + ((high.1 - high.0) as f32 * t * t + 0.5) as i32).min(room / 2);
                    blocks = tree(p, log, leaves, high, h);
                    // Its trunk has room; its leaves give way.
                    if blocks.iter().any(|(q, s)| !s.contains("_leaves") && r.of(*q) != CAVE) {
                        continue;
                    }
                }
                Form::Rooted { .. } => {}
            }
            if !low && blocks.iter().any(|(q, _)| dressing.clear.iter().any(|(c, far)| (0..3).map(|k| ((q[k] - c[k]) as f32).powi(2)).sum::<f32>() < far * far)) {
                continue;
            }
            blocks.retain(|(q, _)| r.of(*q) == CAVE || wet && *q == p);
            let any = clings || g.soil.is_none() && g.on.is_empty();
            if blocks.is_empty() || !(any && r.of(held) == ROCK || r.soil(held, g.soil.as_deref(), &g.on)) {
                continue;
            }
            if let Some(i) = r.at(held) {
                r.held[i] = true;
            }
            if glows && clings {
                lichen.insert(p);
            }
            let (lip, pillar) = (matches!(g.form, Form::Lip { .. }), matches!(g.form, Form::Pillar { .. }));
            for (q, s) in blocks {
                r.put(q, &s, if lip && q == p || pillar { ROCK } else { GROWN });
            }
        }
    }

    // What was set, as a structure.
    let mut sections: BTreeMap<(i32, i32, i32), Vec<(u16, u16)>> = BTreeMap::new();
    let (mut min, mut max) = ([i32::MAX; 3], [i32::MIN; 3]);
    for (i, &n) in r.set.iter().enumerate().filter(|s| *s.1 > 0) {
        let i = i as i32;
        let p = [r.lo[0] + i % r.size[0], r.lo[1] + i / (r.size[0] * r.size[2]), r.lo[2] + i / r.size[0] % r.size[2]];
        for k in 0..3 {
            (min[k], max[k]) = (min[k].min(p[k]), max[k].max(p[k]));
        }
        let c = ChunkPos::containing(p[0], p[1], p[2]);
        sections.entry((c.x, c.z, c.y)).or_default().push((Section::index(p[0], p[1], p[2]), n - 1));
    }
    if sections.is_empty() {
        return None;
    }
    let sections: Vec<Section> = sections.into_iter().map(|((x, z, y), mut blocks)| { blocks.sort_unstable(); Section { pos: [x, y, z], blocks } }).collect();
    out.blocks = sections.iter().map(|s| s.blocks.len()).sum();
    let s = Structure { id: 0, name: look.name.clone(), kind: crate::structures::DRESSING.into(), seed: dressing.seed, palette: r.palette, sections, block_entities: Vec::new(), entities: Vec::new(), pieces: Vec::new(), min, max, waterlog: false, biome: look.biome.clone(), data_version: 0, colors: Vec::new(), source: Default::default(), recipe: None, ground: Vec::new(), owner: None, wild: Vec::new(), way: Vec::new(), link: None, wet: Vec::new(), laid: None };
    Some((out, s))
}

/// The trees of the land over the cave whose roots come through its roof.
fn rooted(r: &mut Room, g: &Growth, salt: u64, dressing: &Dressing) {
    let Form::Rooted { root, hanging, log, leaves, high, reach } = &g.form else { return };
    for x in r.lo[0] + 8..r.lo[0] + r.size[0] - 8 {
        for z in r.lo[2] + 8..r.lo[2] + r.size[2] - 8 {
            let foot = [x, r.top[r.column(x, z)], z];
            let h = r.chance(salt, [x, 0, z]);
            if part_of(h, 0) >= g.share * dressing.density || !r.patch(salt, [x, 0, z], g.patch.0, g.patch.1) || r.of(foot) != OPEN || r.of(up(foot, -1)) != ROCK {
                continue;
            }
            let deep = (1..=*reach).take_while(|&k| r.of(up(foot, -k)) == ROCK).count() as i32;
            let roof = up(foot, -deep - 1);
            if deep < 4 || r.of(roof) != CAVE || (0..g.room).any(|k| r.of(up(roof, -k)) != CAVE) {
                continue;
            }
            let blocks = tree(foot, log, leaves, high.0 + (h >> 24) as i32 % (high.1 - high.0 + 1), h);
            if blocks.iter().any(|(q, s)| !s.contains("_leaves") && r.of(*q) != OPEN) {
                continue;
            }
            for (q, s) in blocks {
                if r.of(q) == OPEN {
                    r.put(q, &s, GROWN);
                }
            }
            // The roots: one straight down, a tangle of them in the roof.
            for k in 1..=deep {
                r.put(up(foot, -k), root, ROCK);
                if let Some(i) = r.at(up(foot, -k)) {
                    r.held[i] = true;
                }
            }
            for (dx, dz) in (-3..=3i32).flat_map(|x| (-3..=3i32).map(move |z| (x, z))) {
                let Some(q) = (-3..=3).map(|k| add(roof, [dx, k, dz])).find(|&q| r.of(q) == CAVE && r.of(up(q, 1)) == ROCK) else { continue };
                let t = r.chance(salt ^ 0x4007, q);
                if part_of(t, 0) < 1.1 - 0.3 * ((dx * dx + dz * dz) as f32).sqrt() && r.soil(up(q, 1), Some(root), &[]) && part_of(t, 24) < 0.6 {
                    r.put(q, hanging, GROWN);
                }
            }
        }
    }
}

/// What of the structure `s`, on the map `dim`, the game would take away or
/// let run at the first change beside it: where, and why. None for a cave
/// dressed here.
pub fn faults(dim: &Dimension, s: &Structure) -> Vec<([i32; 3], String)> {
    let mut stacks: HashMap<TilePos, Option<TileStack>> = HashMap::new();
    let mut seals: HashMap<TilePos, crate::caves::Seals> = HashMap::new();
    let mut spans = Vec::new();
    let (mut fluids, mut deep) = (Vec::new(), Vec::new());
    type Runs = Vec<(i32, i32, &'static str)>;
    let mut land: HashMap<(i32, i32), Runs> = HashMap::new();
    let mut set: HashMap<P, u16> = HashMap::new();
    // (Those past the map's edge are not written.)
    for sec in &s.sections {
        set.extend(sec.blocks.iter().map(|&(i, k)| (sec.block(i), k)).filter(|(p, _)| dim.ground().contains(TilePos::containing(p[0], p[2]))));
    }
    for p in set.keys() {
        for d in SIDES.into_iter().chain([[0; 3]]) {
            let (x, z) = (p[0] + d[0], p[2] + d[2]);
            land.entry((x, z)).or_insert_with(|| {
                let t = TilePos::containing(x, z);
                stacks.entry(t).or_insert_with(|| TileStack::new(dim, t, false)).as_ref().map_or(Vec::new(), |stack| {
                    let c = crate::coords::local_index(x, z);
                    stack.spans(c, &mut spans);
                    stack.fluids(c, &spans, &mut fluids);
                    stack.cave_fluids(c, &mut deep);
                    let seals = seals.entry(t).or_insert_with(|| crate::caves::seal_tile(dim, t, false));
                    let lava = deep.iter().filter(|f| f.2 == Fluid::Lava).map(|f| (f.0, f.1, "minecraft:lava[level=0]"));
                    let rock = seals.column(c).map(|y| (y, y + 1)).chain(spans.iter().map(|s| (s.y0, s.y1))).map(|s| (s.0, s.1, "minecraft:stone"));
                    rock.chain(lava).chain(fluids.iter().map(|f| (f.0, f.1, STILL))).collect()
                })
            });
        }
    }
    // A block's state: what is set, else rock, water that was there or air.
    let of = |p: P| match set.get(&p) {
        Some(&k) => s.palette[k as usize].as_str(),
        None => land.get(&(p[0], p[2])).and_then(|c| c.iter().find(|r| r.0 <= p[1] && p[1] < r.1)).map_or("minecraft:air", |r| r.2),
    };
    fn short(state: &str) -> &str {
        bare(state).trim_start_matches("minecraft:")
    }
    let earth = |p: P| matches!(short(of(p)), "moss_block" | "rooted_dirt" | "dirt" | "grass_block" | "coarse_dirt");
    let empty = |p: P| crate::objects::is_nothing(of(p));
    let whole = |p: P| earth(p) || !empty(p) && crate::connect::solid(of(p)) && !["azalea", "dripleaf", "lichen", "roots", "blossom", "leaves", "pointed", "water", "lava"].iter().any(|n| of(p).contains(n));
    let mut out = Vec::new();
    for (&p, &k) in &set {
        let state = s.palette[k as usize].as_str();
        let name = short(state);
        let (under, over) = (short(of(up(p, -1))), short(of(up(p, 1))));
        let prop = |k: &str, v: &str| state.contains(&format!("{k}={v}"));
        // (Lava turns to stone by water on its sides or over it, and what it
        // falls on.)
        let meets = |name: &str| SIDES.iter().chain([&[0, 1, 0], &[0, -1, 0]]).any(|&d| {
            let q = of(add(p, d));
            if name == "lava" { short(q) == "water" || q.contains("waterlogged=true") } else { short(q) == "lava" }
        });
        let fault = match name {
            "short_grass" | "fern" => (!earth(up(p, -1))).then_some("not on earth"),
            "tall_grass" | "small_dripleaf" if prop("half", "upper") => (under != name).then_some("without its foot"),
            "tall_grass" => (!earth(up(p, -1)) || over != name).then_some("not on earth, or without its top"),
            "small_dripleaf" => (!matches!(under, "clay" | "moss_block") || over != name).then_some("not on clay or moss, or without its top"),
            "big_dripleaf" | "big_dripleaf_stem" => (!matches!(under, "clay" | "big_dripleaf_stem") && !earth(up(p, -1)) || name == "big_dripleaf_stem" && !over.starts_with("big_dripleaf")).then_some("without its foot or its leaf"),
            "azalea" | "flowering_azalea" => (!earth(up(p, -1)) && under != "clay").then_some("not on earth"),
            "sea_pickle" => (!whole(up(p, -1))).then_some("on nothing"),
            "moss_carpet" => empty(up(p, -1)).then_some("on nothing"),
            "spore_blossom" | "hanging_roots" => (!whole(up(p, 1))).then_some("under nothing"),
            "cave_vines" | "cave_vines_plant" => (!whole(up(p, 1)) && over != "cave_vines_plant" || name == "cave_vines_plant" && !under.starts_with("cave_vines")).then_some("not held, or without its tip"),
            "pointed_dripstone" if prop("vertical_direction", "down") => (!whole(up(p, 1)) && over != name).then_some("under nothing"),
            "pointed_dripstone" => (!whole(up(p, -1)) && under != name).then_some("on nothing"),
            "vine" | "glow_lichen" => {
                let held = SIDES.iter().zip(FACING).all(|(d, f)| !prop(f, "true") || whole(add(p, *d)) || name == "vine" && of(up(p, 1)) == state) && (!prop("up", "true") || whole(up(p, 1))) && (!prop("down", "true") || whole(up(p, -1)));
                (!held || !["north", "south", "east", "west", "up", "down"].iter().any(|f| prop(f, "true"))).then_some("not held")
            }
            "water" | "lava" if meets(name) => Some("water and lava meet"),
            "water" | "lava" if prop("level", "0") => {
                let kept = |q: P| whole(q) || short(of(q)) == name || name == "water" && of(q).contains("waterlogged=true");
                (!kept(up(p, -1)) || SIDES.iter().any(|&d| !kept(add(p, d)))).then_some("runs out")
            }
            "water" | "lava" if over != name && prop("level", "8") || empty(up(p, -1)) => Some("falls from nothing, or stops in the air"),
            // (On a block it runs on, first to where it falls again.)
            "water" | "lava" => {
                let deep = |q: P| !whole(q) && !whole(up(q, -1));
                let falls = SIDES.iter().any(|&d| deep(add(p, d)));
                (whole(up(p, -1)) && SIDES.iter().map(|&d| add(p, d)).any(|q| empty(q) && (deep(q) || !falls))).then_some("runs on from where it lands")
            }
            _ if drops(state) => (!whole(up(p, -1))).then_some("drops"),
            _ if name.ends_with("_leaves") => (!prop("persistent", "true")).then_some("decays"),
            _ => None,
        };
        // (Water in a plant's block runs as any other.)
        let runs = state.contains("waterlogged=true") && SIDES.iter().chain([&[0, -1, 0]]).any(|&d| empty(add(p, d)));
        if let Some(why) = fault.or(runs.then_some("its water runs out")) {
            out.push((p, format!("{state}: {why}")));
        }
    }
    out.sort();
    out
}
