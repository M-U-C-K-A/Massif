//! Rocks and spikes made as objects: a boulder, a tor, tilted slabs, a
//! needle, a cluster of crystals, to paint and scatter as grown trees are.
//!
//! A rock comes from what happened to it, in that order. Its **stone** says
//! how thick its beds are, how far apart its joints and how soft the beds
//! between the hard ones. **Joints and beds** split it into blocks
//! (`split.rs`): some have gone, and what is left has the steps and flat
//! faces of broken rock. The **weather** (`weather.rs`) rounds what stands
//! in the open, eats the soft beds back, opens the joints and undercuts the
//! foot. The pieces that fell lie against it. Then it is laid in **blocks**
//! chosen by the place on the form (`masonry.rs`), and moss or snow lies
//! where it would.
//!
//! The same [`RockRecipe`] gives the same blocks, whatever the machine.

use super::masonry::{Dress, Family, Mix, Palette, lay};
use super::split::{Cuts, Draw, Fracture, Hull, Part, Pose, Shape as Solid};
use super::weather::{Lattice, Mass, Wear};
use super::{V3, dot, unit};
use crate::objects::{Mirroring, ObjectDef, ObjectLayerDef, ObjectRules, Turning, Underground};
use crate::registry::Registry;
use serde::{Deserialize, Serialize};

/// The version of the recipes made now. One of before is made as it was.
pub const VERSION: u16 = 1;

/// What an object's `source` starts with when it was made here; its recipe
/// follows.
pub const SOURCE: &str = "massif:rock ";

/// The widest and the highest a rock can be, in blocks. Twice that would take
/// eight times the room in memory: this one takes up to 1.4 GB while it is made,
/// 4 to 10 seconds, and 170 to 290 MB in the map.
pub const LARGEST: f32 = 512.0;

/// The widest and the highest a rock is made half a block by half a block.
/// Larger, it is made smaller, and laid larger (see [`RockRecipe::grown`]).
const MOST: f32 = 64.0;

/// The same of spikes.
pub const MOST_SPIKES: f32 = 96.0;

/// The angles drawn at random go from 0 to here: a hair under a whole turn.
/// Kept so, as the rocks that were looked at and chosen are made with it.
#[allow(clippy::approx_constant)]
pub(super) const TURN: f32 = 6.28;

/// The form of a rock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// One block that came away: a few flat faces, some of it broken off.
    Boulder,
    /// A boulder frost split in two.
    Split,
    /// Tilted beds that stand out of the ground, one behind the other.
    Slabs,
    /// Level beds, the soft ones worn back under the hard ones.
    Stack,
    /// Rounded blocks piled where the rock was least jointed.
    Tor,
    /// A fin of rock with its middle fallen out.
    Arch,
    /// Spikes that the weather left standing, near upright (see [`Shape`]).
    Needle,
    /// Spikes that burst out of the ground, all from one root, as ice does.
    Ice,
    /// Crystals: straight shafts and a short point.
    Crystals,
}

impl Kind {
    pub const ALL: [Kind; 9] = [Kind::Boulder, Kind::Split, Kind::Slabs, Kind::Stack, Kind::Tor, Kind::Arch, Kind::Needle, Kind::Ice, Kind::Crystals];
}

/// The shape of the spikes of a [`Kind::Needle`], whatever they are made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Shape {
    /// Packed side by side, each cut flat, as basalt.
    Columns,
    /// Slender, of uneven heights, some under a cap, as sandstone.
    Needles,
    /// Thick at the foot, fluted, with a blunt end, as granite.
    Blunt,
}

/// What it is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Material {
    Granite,
    PinkGranite,
    Limestone,
    Sandstone,
    RedSandstone,
    Basalt,
    Slate,
    Ice,
    Amethyst,
    Quartz,
}

/// How a stone breaks and wears.
struct Nature {
    /// How thick its beds are, in blocks, and how much of it is soft.
    beds: f32,
    soft: f32,
    /// How far its joints are from square.
    askew: f32,
    /// How well it rounds, and how much the damp eats its foot.
    rounds: f32,
    damp: f32,
    streaks: f32,
}

impl Material {
    /// The shape spikes of it take.
    pub fn shape(self) -> Shape {
        match self {
            Material::Basalt => Shape::Columns,
            Material::Sandstone | Material::RedSandstone | Material::Limestone => Shape::Needles,
            _ => Shape::Blunt,
        }
    }

    fn nature(self) -> Nature {
        let n = |beds, soft, askew, rounds, damp, streaks| Nature { beds, soft, askew, rounds, damp, streaks };
        match self {
            // No beds: sheets that came away as the load over it went.
            Material::Granite | Material::PinkGranite => n(4.5, 0.0, 0.14, 1.0, 0.15, 0.22),
            Material::Limestone => n(2.6, 0.35, 0.12, 0.7, 0.35, 0.3),
            Material::Sandstone | Material::RedSandstone => n(2.8, 0.5, 0.08, 0.85, 0.8, 0.12),
            Material::Basalt => n(4.0, 0.0, 0.10, 0.35, 0.1, 0.0),
            Material::Slate => n(1.3, 0.4, 0.10, 0.25, 0.1, 0.15),
            Material::Ice => n(3.0, 0.3, 0.2, 0.6, 0.0, 0.0),
            Material::Amethyst | Material::Quartz => n(9.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        }
    }

    /// What gathers against its foot.
    fn soil(self, moss: f32) -> &'static [&'static str] {
        match self {
            Material::Sandstone => &["minecraft:sand"],
            Material::RedSandstone => &["minecraft:red_sand"],
            _ if moss > 0.0 => &["minecraft:coarse_dirt", "minecraft:grass_block", "minecraft:gravel"],
            _ => &["minecraft:gravel", "minecraft:coarse_dirt"],
        }
    }

    /// Its blocks, of the game.
    pub fn palette(self) -> Palette {
        let f = Family::new;
        let one = |b: &str| f(b, b);
        let mix = |l: &[(Family, u16)]| -> Mix { l.to_vec() };
        let mossy = Some(one("mossy_cobblestone"));
        match self {
            Material::Granite => Palette {
                face: mix(&[(one("andesite"), 5), (one("stone"), 4), (one("tuff"), 3)]),
                soft: mix(&[(one("stone"), 1)]),
                top: mix(&[(one("andesite"), 1)]),
                crack: mix(&[(one("tuff"), 1)]),
                foot: mix(&[(one("stone"), 1), (one("tuff"), 2)]),
                mossy,
            },
            Material::PinkGranite => Palette {
                face: mix(&[(one("granite"), 1)]),
                soft: mix(&[(one("granite"), 1)]),
                top: mix(&[(one("granite"), 1)]),
                crack: mix(&[(f("terracotta", "granite"), 1)]),
                foot: mix(&[(one("granite"), 1)]),
                mossy,
            },
            Material::Limestone => Palette {
                face: mix(&[(f("calcite", "diorite"), 4), (f("calcite", "polished_diorite"), 1)]),
                soft: mix(&[(one("andesite"), 1)]),
                top: mix(&[(f("calcite", "diorite"), 1)]),
                crack: mix(&[(one("andesite"), 1)]),
                foot: mix(&[(one("diorite"), 1)]),
                mossy,
            },
            Material::Sandstone => Palette {
                face: mix(&[(one("smooth_sandstone"), 3), (one("sandstone"), 2)]),
                soft: mix(&[(f("white_terracotta", "sandstone"), 1)]),
                top: mix(&[(one("smooth_sandstone"), 1)]),
                crack: mix(&[(one("sandstone"), 1)]),
                foot: mix(&[(one("sandstone"), 1)]),
                mossy: None,
            },
            Material::RedSandstone => Palette {
                face: mix(&[(one("smooth_red_sandstone"), 3), (one("red_sandstone"), 2)]),
                soft: mix(&[(f("terracotta", "granite"), 1)]),
                top: mix(&[(one("smooth_red_sandstone"), 1)]),
                crack: mix(&[(f("orange_terracotta", "red_sandstone"), 1)]),
                foot: mix(&[(one("red_sandstone"), 1)]),
                mossy: None,
            },
            Material::Basalt => Palette {
                face: mix(&[(f("basalt[axis=y]", "cobbled_deepslate"), 1)]),
                soft: mix(&[(f("smooth_basalt", "cobbled_deepslate"), 1)]),
                top: mix(&[(f("smooth_basalt", "cobbled_deepslate"), 1)]),
                crack: mix(&[(one("blackstone"), 1)]),
                foot: mix(&[(one("cobbled_deepslate"), 1)]),
                mossy,
            },
            Material::Slate => Palette {
                face: mix(&[(f("deepslate", "cobbled_deepslate"), 1)]),
                soft: mix(&[(one("cobbled_deepslate"), 1)]),
                top: mix(&[(one("cobbled_deepslate"), 1)]),
                crack: mix(&[(one("blackstone"), 1)]),
                foot: mix(&[(one("cobbled_deepslate"), 1)]),
                mossy,
            },
            Material::Ice => Palette {
                face: mix(&[(Family::whole("packed_ice"), 1)]),
                soft: mix(&[(Family::whole("blue_ice"), 1)]),
                top: mix(&[(Family::whole("snow_block"), 1)]),
                crack: mix(&[(Family::whole("blue_ice"), 1)]),
                foot: mix(&[(Family::whole("blue_ice"), 1)]),
                mossy: None,
            },
            Material::Amethyst => Palette {
                face: mix(&[(Family::whole("amethyst_block"), 1)]),
                soft: mix(&[(Family::whole("calcite"), 1), (Family::whole("smooth_basalt"), 1)]),
                top: mix(&[(Family::whole("amethyst_block"), 1)]),
                crack: mix(&[(Family::whole("amethyst_block"), 1)]),
                foot: mix(&[(Family::whole("smooth_basalt"), 1)]),
                mossy: None,
            },
            Material::Quartz => Palette {
                face: mix(&[(one("smooth_quartz"), 1)]),
                soft: mix(&[(f("calcite", "diorite"), 1), (one("andesite"), 1)]),
                top: mix(&[(one("smooth_quartz"), 1)]),
                crack: mix(&[(one("smooth_quartz"), 1)]),
                foot: mix(&[(one("andesite"), 1)]),
                mossy: None,
            },
        }
    }
}

/// All that makes a rock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RockRecipe {
    pub version: u16,
    pub kind: Kind,
    pub material: Material,
    /// Its width, and its height over the ground (0: as its kind has it), in
    /// blocks.
    pub width: f32,
    pub height: f32,
    /// How long it has stood in the weather, 0 (just broken) to 1.
    pub wear: f32,
    /// How much moss, and snow, lie on it, 0 to 1.
    pub moss: f32,
    pub snow: f32,
    /// How much deeper it sits in the ground, as a share of its height.
    pub sink: f32,
    /// How many pieces of it lie against its foot, 0 to 1.
    pub fallen: f32,
    /// How many spikes burst from one root (0: as its width has it).
    pub spikes: u16,
    /// The shape of the spikes of a [`Kind::Needle`] (none: as its material
    /// has it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    pub seed: u64,
    /// Other blocks than the material's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Palette>,
}

impl Default for RockRecipe {
    fn default() -> Self {
        RockRecipe { version: VERSION, kind: Kind::Boulder, material: Material::Granite, width: 12.0, height: 0.0, wear: 0.5, moss: 0.0, snow: 0.0, sink: 0.0, fallen: 0.4, spikes: 0, shape: None, seed: 1, blocks: None }
    }
}

/// What a kind is cut out of, before the weather.
pub(super) struct Plan {
    pub parts: Vec<Part>,
    /// How far under the ground it goes, in blocks.
    pub root: f32,
    /// How much it wears, against its recipe.
    pub wear: f32,
    /// How much sooner its joints open.
    pub open: f32,
}

impl RockRecipe {
    pub fn new(kind: Kind, material: Material, width: f32, seed: u64) -> Self {
        RockRecipe { kind, material, width, seed, ..Self::default() }
    }

    /// Its settings within what can be made.
    fn sane(&self) -> Self {
        let within = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let share = |v: f32| within(v, 0.0, 1.0, 0.0);
        let width = within(self.width, 4.0, LARGEST, 12.0);
        let ratio = match self.kind {
            Kind::Boulder => 0.5,
            Kind::Split => 0.66,
            Kind::Slabs => 0.5,
            Kind::Stack => 0.85,
            Kind::Tor => 0.75,
            Kind::Arch => 0.7,
            Kind::Needle => 1.3,
            Kind::Ice => 1.1,
            Kind::Crystals => 1.0,
        };
        let height = if self.height > 0.0 { within(self.height, 2.0, LARGEST, 8.0) } else { (width * ratio).clamp(2.0, LARGEST) };
        RockRecipe { width, height, wear: share(self.wear), moss: share(self.moss), snow: share(self.snow), sink: share(self.sink), fallen: share(self.fallen), ..self.clone() }
    }

    /// Its height over the ground, in blocks: its own, or the one its kind
    /// has at its width.
    pub fn tall(&self) -> f32 {
        self.sane().height
    }

    /// How many times smaller a rock this large is made before it is laid: 1, up
    /// to the size that is made half a block by half a block; then 2, and 4.
    fn grown(&self) -> usize {
        let most = if self.kind == Kind::Needle { MOST_SPIKES } else { MOST };
        match self.width.max(self.height) {
            v if v <= most => 1,
            v if v <= 256.0 => 2,
            _ => 4,
        }
    }

    /// This rock as small as it is made before it is laid larger: the same
    /// one, for a small picture.
    pub fn small(&self) -> RockRecipe {
        let r = self.sane();
        let by = if matches!(r.kind, Kind::Ice | Kind::Crystals) { (r.width.max(r.height) / MOST_SPIKES).max(1.0) } else { r.grown() as f32 };
        RockRecipe { width: r.width / by, height: r.height / by, ..r }
    }

    /// How many bytes a rock of these settings takes in a map, about: those of
    /// its box.
    pub fn bytes(&self) -> usize {
        let r = self.sane();
        let side = r.width * 1.25 + 6.0;
        (side * side * (r.height + 12.0)) as usize * 2
    }

    /// The recipe an object was made by, if it was made here.
    pub fn of(def: &ObjectDef) -> Option<Self> {
        serde_json::from_str(def.source.strip_prefix(SOURCE)?).ok()
    }

    /// The rock.
    pub fn make(&self, name: &str) -> ObjectDef {
        let r = self.sane();
        let nature = r.material.nature();
        if matches!(r.kind, Kind::Ice | Kind::Crystals) {
            return self.told(super::burst::make(&r, &r.blocks.clone().unwrap_or_else(|| r.material.palette()), name));
        }
        let d = Draw::new(r.seed, r.kind as u64 + 1);
        let by = r.grown();
        let r = RockRecipe { width: r.width / by as f32, height: r.height / by as f32, ..r };
        if r.kind == Kind::Needle {
            return self.needles(&r, by, &nature, &d, name);
        }
        let plan = match r.kind {
            Kind::Boulder => boulder(&r, &nature, &d),
            // (A small one has no room for a crack.)
            Kind::Split if r.width < 7.0 => rounded(&r, &nature, &d),
            Kind::Split => split(&r, &nature, &d),
            Kind::Slabs => slabs(&r, &nature, &d),
            Kind::Stack => stack(&r, &nature, &d),
            Kind::Tor => tor(&r, &nature, &d),
            Kind::Arch => arch(&r, &nature, &d),
            Kind::Needle | Kind::Ice | Kind::Crystals => unreachable!(),
        };
        let mut m = room(&r, &plan);
        for p in &plan.parts {
            p.lay(&mut m, r.seed);
        }
        let worn = r.wear * plan.wear;
        let size = r.width.min(r.height * 1.5);
        let mut wear = Wear {
            seed: r.seed,
            steps: if worn > 0.0 { 2 + (worn * 4.0).round() as usize } else { 0 },
            reach: (1.0 + worn * nature.rounds * size * 0.30).round().clamp(1.0, 8.0) as usize,
            rate: 0.5 + 0.7 * worn,
            beds: 1.0,
            joints: (0.6 + 0.4 * worn) * plan.open,
            damp: nature.damp * worn.sqrt(),
        };
        m.wear(&wear);
        if r.fallen > 0.0 {
            pieces(&r, &nature, &mut m, &d);
            // (They fell long after.)
            (wear.steps, wear.reach, wear.joints, wear.damp) = (wear.steps.div_ceil(3), 2, 0.4, 0.0);
            m.wear(&wear);
        }
        if r.kind == Kind::Boulder {
            m.stand();
        }
        m.grow(by);
        let palette = r.blocks.clone().unwrap_or_else(|| r.material.palette());
        self.told(lay(&m, &palette, &Dress { moss: r.moss, snow: r.snow, streaks: nature.streaks, beds: nature.soft > 0.0, points: false, fallen: r.fallen, soil: r.soil() }, r.seed, name))
    }

    /// Spikes of stone (see [`super::spires`]) of `r`, laid `by` times as large,
    /// hardly worn: rounded over,
    /// their thin ends would go.
    fn needles(&self, r: &RockRecipe, by: usize, nature: &Nature, d: &Draw, name: &str) -> ObjectDef {
        let shape = r.shape.unwrap_or(r.material.shape());
        // (Needles are banded finely.)
        let thick = nature.beds * (r.height / 20.0).clamp(1.0, if shape == Shape::Needles { 1.0 } else { 2.0 });
        let mut m = super::spires::make(r, thick.min(6.0), nature.soft, d);
        if r.fallen > 0.0 {
            pieces(r, nature, &mut m, d);
        }
        if r.wear > 0.0 && shape == Shape::Blunt {
            m.wear(&Wear { seed: r.seed, steps: (r.wear * 3.0).round() as usize, reach: 2, rate: 0.35 + 0.4 * r.wear, beds: 0.6, joints: 0.5, damp: 0.0 });
        }
        // (The ledges of a needle are its beds: without them one that leans
        // would be cut through.)
        if shape != Shape::Needles {
            super::spires::tidy(&mut m);
        }
        m.grow(by);
        let palette = r.blocks.clone().unwrap_or_else(|| r.material.palette());
        self.told(lay(&m, &palette, &Dress { moss: r.moss, snow: r.snow, streaks: nature.streaks, beds: nature.soft > 0.0, points: true, fallen: r.fallen, soil: r.soil() }, r.seed, name))
    }

    /// The earth against its foot. Of blocks chosen by hand, none: only they
    /// are laid.
    fn soil(&self) -> &'static [&'static str] {
        if self.blocks.is_some() { &[] } else { self.material.soil(self.moss) }
    }

    /// `def` with what it was made by, and how it stands.
    fn told(&self, mut def: ObjectDef) -> ObjectDef {
        def.source = format!("{SOURCE}{}", serde_json::to_string(self).unwrap_or_default());
        // Moss keeps to the north side and the sun to the south: not turned.
        def.rules = Some(Box::new(ObjectRules { turning: Turning::Fixed(0), mirroring: Mirroring::Random, underground: Underground::None, ..ObjectRules::default() }));
        def
    }

    /// `n` rocks of the same recipe, each of its own seed.
    pub fn variants(&self, name: &str, n: usize) -> Vec<ObjectDef> {
        (0..n).map(|k| RockRecipe { seed: self.seed.wrapping_add(k as u64), ..self.clone() }.make(&format!("{name} {}", k + 1))).collect()
    }

    /// Adds `n` variants to a map, in an object layer of their own: its
    /// number.
    pub fn add_to(&self, reg: &mut Registry, name: &str, n: usize) -> u16 {
        let first = reg.objects.len() as u32;
        reg.objects.extend(self.variants(name, n));
        let all: Vec<u32> = (first..reg.objects.len() as u32).collect();
        let mut layer = ObjectLayerDef::new(name, &all, reg);
        layer.color = [128, 126, 122];
        (layer.soil_only, layer.density) = (false, 0.4);
        reg.object_layers.push(layer);
        reg.object_layers.len() as u16
    }
}

/// The box a rock is made in.
fn room(r: &RockRecipe, plan: &Plan) -> Mass {
    let (mut lo, mut hi) = ([0.0f32; 3], [0.0f32; 3]);
    for p in &plan.parts {
        for k in 0..3 {
            lo[k] = lo[k].min(p.pose.at[k] - p.reach);
            hi[k] = hi[k].max(p.pose.at[k] + p.reach);
        }
    }
    // Room for the pieces round it, and none past what was asked.
    let wide = r.width * 0.5 + if r.fallen > 0.0 { 2.0 + r.width * 0.14 } else { 1.0 };
    let from = [lo[0].max(-wide).floor() as i32, -(plan.root.ceil() as i32) - 1, lo[2].max(-wide).floor() as i32];
    let to = [hi[0].min(wide).ceil() as i32, hi[1].min(r.height).ceil() as i32 + 2, hi[2].min(wide).ceil() as i32];
    let pad = |v: i32| (v + 1).max(1) as usize;
    let from = [from[0] - 1, from[1], from[2] - 1];
    Mass::new(from, [pad(to[0] - from[0]), pad(to[1] - from[1]), pad(to[2] - from[2])])
}

/// Beds square to `normal`: hard ones about `thick`, and between them soft
/// ones, thinner, as often as the stone has.
pub(super) fn beds(d: &Draw, normal: V3, lo: f32, hi: f32, thick: f32, soft: f32) -> Cuts {
    let (mut at, mut softs, mut open) = (vec![lo + d.f() * thick], vec![0.0], vec![1.0]);
    let mut was_soft = true;
    while *at.last().unwrap() < hi {
        let now = !was_soft && d.f() < soft * 1.6;
        let t = if now { (thick * d.between(0.3, 0.6)).max(0.9) } else { (thick * d.between(0.7, 1.4)).max(1.0) };
        at.push(at.last().unwrap() + t);
        softs.push(if now { d.between(0.7, 1.0) } else { d.between(0.0, 0.25) * soft });
        open.push(d.between(0.3, 0.9));
        was_soft = now;
    }
    softs.push(0.0);
    Cuts { normal, at, soft: softs, open }
}

/// A block's own beds or, for a stone without any, a crack or two.
fn grain(h: &mut Hull, n: &Nature, d: &Draw, half: V3) {
    if n.soft > 0.0 {
        h.beds = Some(beds(d, unit([d.off(0.1), 1.0, d.off(0.1)]), -half[1], half[1], n.beds * (half[1] / 5.0).clamp(0.6, 1.6), n.soft));
    } else {
        for _ in 0..1 + (d.f() * 1.8) as usize {
            let way = unit([d.off(1.0), d.off(0.9), d.off(1.0)]);
            h.cracks.push((way, d.off(0.35) * half[0], d.between(0.6, 1.0)));
        }
    }
}

/// The forms a boulder comes in, one after the other by its seed, so that no
/// two seeds in a row look alike.
const FORMS: u64 = 6;

/// A few flat faces, as planes through a point: how far round each looks, how
/// far up, both of the rock's own axes.
struct Facets<'a> {
    d: &'a Draw,
    /// How far the rock is turned.
    yaw: f32,
}

type Faces = Vec<(V3, f32)>;

impl Facets<'_> {
    /// The face that looks `t` round and `up` over the level, through `p`.
    /// Kept near square to the blocks: a face between the two is a row of
    /// fins, one near square runs in long steps.
    fn face(&self, t: f32, up: f32, p: V3) -> (V3, f32) {
        let quarter = std::f32::consts::FRAC_PI_2;
        let t = if up < 1.3 {
            let most = if up > 0.3 { 0.13 } else { 0.25 };
            let q = (t + self.yaw).rem_euclid(quarter);
            t - q + if q < quarter * 0.5 { q.clamp(0.04, most) } else { q.clamp(quarter - most, quarter - 0.04) }
        } else {
            t
        };
        let (s, c) = up.sin_cos();
        let n = [t.cos() * c, s, t.sin() * c];
        (n, dot(n, p))
    }

    /// Four sides through these places at the ground, each leaning in by its
    /// own between the two of `lean`.
    fn sides(&self, [x0, x1, z0, z1]: [f32; 4], lean: [f32; 2]) -> Faces {
        let ways = [[x1, 0.0, 0.0], [0.0, 0.0, z1], [x0, 0.0, 0.0], [0.0, 0.0, z0]];
        ways.iter().enumerate().map(|(k, &p)| {
            let t = k as f32 * std::f32::consts::FRAC_PI_2 + self.d.off(0.16);
            self.face(t, self.d.between(lean[0], lean[1]), p)
        }).collect()
    }

    /// Upright, where the corner at `x` and `z` came off.
    fn corner(&self, x: f32, z: f32) -> (V3, f32) {
        let t = z.signum().atan2(x.signum()) + self.d.off(0.25);
        self.face(t, self.d.between(0.05, 0.35), [x, 0.0, z])
    }

    /// Slopes knocked off `n` of the edges of its top, `high` over the ground.
    fn chip(&self, mut of: Faces, [x0, x1, z0, z1]: [f32; 4], high: f32, n: usize) -> Faces {
        let d = self.d;
        let first = (d.f() * 4.0) as usize;
        for i in 0..n {
            let k = (first + i * if d.f() < 0.4 { 2 } else { 1 }) % 4;
            let t = k as f32 * std::f32::consts::FRAC_PI_2 + d.off(0.3);
            let up = d.between(0.55, 0.95);
            let y = high * d.between(0.5, 0.8);
            of.push(self.face(t, up, [[x1, y, 0.0], [0.0, y, z1], [x0, y, 0.0], [0.0, y, z0]][k]));
        }
        of
    }
}

/// A block that came away from its rock and lies where it fell: a few large
/// flat faces, its sides steep, its top aslant, split or in steps where more
/// of it broke off.
fn boulder(r: &RockRecipe, n: &Nature, d: &Draw) -> Plan {
    use std::f32::consts::{FRAC_PI_2 as UP, PI, TAU};
    let (w, h) = (r.width, r.height);
    let (a, b) = (w * 0.5, w * d.between(0.33, 0.43));
    let quarters = (d.f() * 4.0).floor() * UP;
    let f = Facets { d, yaw: quarters + if d.f() < 0.5 { 1.0 } else { -1.0 } * d.between(0.10, 0.24) };
    let s = if d.f() < 0.5 { 1.0 } else { -1.0 };
    let mut bodies: Vec<Faces> = Vec::new();
    match r.seed % FORMS {
        // A wedge: one long slope up to a steep end.
        0 => {
            let up = UP - d.between(0.42, 0.58);
            let mut p = f.sides([-a, a * 0.92, -b, b], [0.04, 0.16]);
            p.push(f.face(PI + s * d.between(0.15, 0.5), up, [a * 0.72, h, 0.0]));
            p.push(f.corner(a * 0.72, s * b * 0.72));
            bodies.push(f.chip(p, [-a, a * 0.92, -b, b], h, 2));
        }
        // A block that lost one end, down to a shelf.
        1 => {
            let t = d.f() * TAU;
            let top = f.face(t, UP - d.between(0.1, 0.2), [0.0, h * 0.93, 0.0]);
            let to = a * d.between(0.0, 0.25);
            let mut p = f.sides([-a, to, -b, b], [0.03, 0.14]);
            p.extend([top, f.corner(-a * 0.7, -s * b * 0.7)]);
            let (z0, z1) = if s > 0.0 { (-b, b * 0.9) } else { (-b * 0.9, b) };
            let mut q = f.sides([-a * 0.5, a, z0, z1], [0.05, 0.2]);
            q.push(f.face(s * 0.6, UP - 0.16, [a * 0.4, h * d.between(0.42, 0.55), 0.0]));
            q.push(f.corner(a * 0.75, s * b * 0.75));
            bodies.push(f.chip(p, [-a, to, -b, b], h, 2));
            bodies.push(f.chip(q, [-a, a, -b, b], h * 0.5, 2));
        }
        // Split in two, the halves fallen apart: each top slopes away.
        2 => {
            let (c, gap, k) = (a * d.between(0.02, 0.28), (w * 0.05).max(0.75), d.off(0.22));
            let far = w * 9.0;
            let mut p = f.sides([-a, far, -b, b], [0.05, 0.2]);
            p.push(f.face(k, -0.02, [c - gap, 0.0, 0.0]));
            p.push(f.face(PI + d.off(0.4), UP - d.between(0.22, 0.38), [c - gap, h, 0.0]));
            p.push(f.corner(-a * 0.75, s * b * 0.75));
            let mut q = f.sides([-far, a, -b * 0.9, b * 0.95], [0.05, 0.22]);
            q.push(f.face(PI + k, 0.05, [c + gap, 0.0, 0.0]));
            q.push(f.face(d.off(0.4), UP - d.between(0.35, 0.55), [c + gap, h * d.between(0.68, 0.82), 0.0]));
            q.push(f.corner(a * 0.78, -s * b * 0.78));
            let mut foot = f.sides([-a * 0.8, a * 0.8, -b * 0.8, b * 0.8], [0.1, 0.2]);
            foot.push(f.face(0.0, UP, [0.0, h * 0.16, 0.0]));
            bodies.push(f.chip(p, [-a, c + a, -b, b], h, 2));
            bodies.push(f.chip(q, [c - a, a, -b, b], h * 0.7, 2));
            bodies.push(foot);
        }
        // Steps: it broke along two joints.
        3 => {
            let mut p = f.sides([-a * 0.15, a, -b, b * 0.8], [0.03, 0.14]);
            p.push(f.face(s * UP + d.off(0.5), UP - d.between(0.12, 0.26), [a * 0.4, h * 0.95, 0.0]));
            p.push(f.corner(a * 0.75, -b * 0.75));
            let mut q = f.sides([-a * 0.72, a * 0.7, -b * 0.9, b], [0.05, 0.16]);
            q.push(f.face(PI + d.off(0.6), UP - 0.14, [-a * 0.3, h * d.between(0.5, 0.6), 0.0]));
            let mut low = f.sides([-a, a * 0.3, -b * 0.7, b * 0.85], [0.05, 0.2]);
            low.push(f.face(PI, UP - 0.1, [-a * 0.8, h * d.between(0.2, 0.3), 0.0]));
            low.push(f.corner(-a * 0.7, s * b * 0.7));
            bodies.push(f.chip(p, [-a * 1.15, a, -b, b * 0.8], h, 2));
            bodies.push(f.chip(q, [-a * 0.72, a * 1.7, -b, b], h * 0.55, 2));
            bodies.push(low);
        }
        // A ridge off its middle, steep on one side.
        4 => {
            let (z, k) = (s * b * d.between(0.25, 0.45), d.off(0.3));
            let ridge = [a * 0.2, h, z];
            let mut p = f.sides([-a, a, -b, b], [0.05, 0.22]);
            p.push(f.face(-s * UP + k, UP - d.between(0.48, 0.62), ridge));
            p.push(f.face(s * UP + k, d.between(0.25, 0.4), ridge));
            p.push(f.face(PI + d.off(0.2), UP - d.between(0.2, 0.34), ridge));
            p.push(f.corner(a * 0.7, -s * b * 0.7));
            bodies.push(f.chip(p, [-a, a, -b * 1.1, b * 1.1], h, 1));
        }
        // Two leaning sheets, one on the other.
        _ => {
            let (t, up) = (PI + d.off(0.35), UP - d.between(0.36, 0.5));
            for (x0, x1, y, z0, z1, corner) in [(-a, a * 0.98, 0.66, -b, b, [-a * 0.75, s * b * 0.75]), (-a * 0.45, a * 0.8, 0.98, -b * 0.84, b * 0.756, [a * 0.7, s * b * 0.7])] {
                let mut p = f.sides([x0, x1, z0, z1], [0.02, 0.12]);
                p.push(f.face(t, up, [x1 * 0.8, h * y, 0.0]));
                p.push(f.corner(corner[0], corner[1]));
                bodies.push(f.chip(p, [x0 - a * 0.3, x1, z0, -z0], h * y, 1));
            }
        }
    }
    let deep = h * (0.24 + r.sink);
    let reach = (w * 0.62).hypot(h.max(deep) + 1.0);
    let bed = Draw::new(r.seed, 0x6265);
    let parts = bodies.into_iter().map(|faces| {
        let mut hull = Hull { faces, round: (w * (0.004 + 0.04 * r.wear * r.wear)).clamp(0.1, 1.5), plates: Some((w, r.seed)), ..Hull::default() };
        // (A stone without beds keeps its faces whole.)
        if n.soft > 0.0 {
            grain(&mut hull, n, &bed, [a, h * 0.6, b]);
        }
        Part { pose: Pose::new([0.0; 3], f.yaw, 0.0, 0.0), shape: Solid::Hull(hull), reach, rough: 0.0 }
    }).collect();
    Plan { parts, root: deep + 1.0, wear: 0.24, open: 1.0 }
}

/// A block that the ice or a river carried here, or that weathered out of
/// the ground where it lies: a few large faces, each leaning its own way,
/// worn into each other. It is widest low down, goes in again toward the
/// damp of the ground, and its hump is off its middle.
fn rounded(r: &RockRecipe, n: &Nature, d: &Draw) -> Plan {
    let (w, h) = (r.width, r.height);
    let deep = h * (0.24 + r.sink);
    let (a, b) = (w * 0.53, w * d.between(0.34, 0.44));
    let long = d.f() * TURN;
    let belly = h * d.between(0.24, 0.34);
    let edge = |t: f32| a * b / ((b * t.cos()).powi(2) + (a * t.sin()).powi(2)).sqrt();
    let mut hull = Hull::default();
    // A face looking `t` round and `up` over the level, through a point as
    // far out as `out` and `y` high.
    let mut face = |t: f32, up: f32, out: f32, y: f32| {
        let (s, c) = up.sin_cos();
        // (Never square to the blocks, a wall, nor at 45 degrees, a row of
        // fins: it goes round in runs of four to seven.)
        let quarter = std::f32::consts::FRAC_PI_2;
        let in_it = (t + long).rem_euclid(quarter);
        let t = t + long - in_it + if up.abs() > 1.15 { in_it } else if in_it < quarter * 0.5 { in_it.clamp(0.14, 0.27) } else { in_it.clamp(quarter - 0.27, quarter - 0.14) };
        let n = [t.cos() * c, s, t.sin() * c];
        hull.faces.push((n, out * c + y * s));
    };
    // Its hump is off the middle: steep where it broke away, a long back on
    // the other side.
    let hump = d.off(0.7) + if d.f() < 0.5 { 0.0 } else { std::f32::consts::PI };
    let first = hump + d.off(0.3);
    let sides = 5 + (d.f() * 1.6) as usize;
    for k in 0..sides {
        let t = first + (k as f32 + d.off(0.24)) / sides as f32 * std::f32::consts::TAU;
        let back = 0.5 - 0.5 * (t - hump).cos();
        face(t, 0.24 + 0.36 * back + d.off(0.07), edge(t) * d.between(0.90, 1.04), belly);
    }
    // Under the belly it goes in.
    for k in 0..4 {
        let t = first + 0.6 + (k as f32 + d.off(0.3)) / 4.0 * std::f32::consts::TAU;
        face(t, -d.between(0.30, 0.62), edge(t) * d.between(0.95, 1.05), belly);
    }
    // The long back, one flat shoulder, and a top that is not level.
    face(hump + std::f32::consts::PI + d.off(0.45), d.between(0.85, 1.12), 0.0, h * d.between(0.86, 0.97));
    let side = if d.f() < 0.5 { -1.0 } else { 1.0 };
    let t = hump + side * d.between(1.1, 1.8);
    face(t, d.between(0.6, 0.9), edge(t) * d.between(0.36, 0.5), h * d.between(0.72, 0.86));
    face(hump - side * d.between(0.3, 1.2), d.between(1.18, 1.36), edge(hump) * 0.45, h * d.between(0.92, 1.0));
    // A corner that has come off since, lower down.
    face(d.f() * TURN, d.between(0.35, 0.75), w * d.between(0.34, 0.40), h * d.between(0.45, 0.6));
    // Where a joint let a piece of it go: a shoulder with a scar over it, and
    // on a large one a thin slab off another side, its edge aslant.
    let bites = if w < 7.0 { 0 } else if w < 11.0 { 1 } else { 2 };
    let from = d.f() * TURN;
    for k in 0..bites {
        let t = from + k as f32 * d.between(1.7, 2.7);
        let way = |t: f32, up: f32| [(t + long).cos() * up.cos(), up.sin(), (t + long).sin() * up.cos()];
        let through = |n: V3, out: f32, y: f32| (n, dot(n, [(t + long).cos() * out, y, (t + long).sin() * out]));
        let deep = (w * d.between(0.10, 0.16)).max(1.4);
        let wall = through(way(t, d.between(0.16, 0.42)), edge(t) - deep, h * 0.42);
        let other = if k == 0 {
            through(way(t + d.off(0.5), d.between(1.12, 1.4)), edge(t) - deep, h * d.between(0.34, 0.5))
        } else {
            let side = if d.f() < 0.5 { 1.57 } else { -1.57 };
            through(way(t + side, d.off(0.55)), 0.0, h * 0.4)
        };
        hull.bites.push([wall, other]);
    }
    hull.round = (w * (0.02 + 0.055 * r.wear)).clamp(0.3, 3.0);
    hull.wave = (w * 0.022).clamp(0.12, 0.7);
    grain(&mut hull, n, d, [a, h * 0.6, b]);
    let reach = (w * 0.62).hypot(h.max(deep) + 1.0);
    Plan { parts: vec![Part { pose: Pose::new([0.0; 3], 0.0, 0.0, 0.0), shape: Solid::Hull(hull), reach, rough: 0.0 }], root: deep + 1.0, wear: 0.45, open: 1.0 }
}

fn split(r: &RockRecipe, n: &Nature, d: &Draw) -> Plan {
    let mut plan = rounded(&RockRecipe { sink: r.sink + 0.08, ..r.clone() }, n, d);
    let whole = plan.parts.pop().unwrap();
    let Solid::Hull(h) = whole.shape else { unreachable!() };
    // A joint near the middle, near upright, across its length.
    let way = unit([1.0, d.off(0.22), d.off(0.5)]);
    let mid = d.off(0.10) * r.width;
    let gap = (r.width * 0.08).max(1.2);
    for side in [-1.0f32, 1.0] {
        let mut half = h.clone();
        half.faces.push((way.map(|v| -v * side), -side * mid));
        half.round *= 0.6;
        // Each half has slid out and leans away from the other.
        let out = whole.pose.world(way.map(|v| v * side * gap)).map(|v| v);
        let away = whole.pose.world(way);
        let to = (away[2] - whole.pose.at[2]).atan2(away[0] - whole.pose.at[0]);
        let lean = d.between(0.06, 0.2) * side;
        // (Turned further by `lean`, about its own middle.)
        let tip = Pose::new([0.0; 3], 0.0, lean, to);
        let axes = whole.pose.axes.map(|a| [0, 1, 2].map(|k| a[0] * tip.axes[0][k] + a[1] * tip.axes[1][k] + a[2] * tip.axes[2][k]));
        plan.parts.push(Part { pose: Pose { at: [out[0], out[1] - if side > 0.0 { 0.0 } else { r.height * 0.05 }, out[2]], axes }, shape: Solid::Hull(half), reach: whole.reach, rough: whole.rough });
    }
    plan.wear = 0.75;
    plan
}

/// How far out of an ellipse of half-widths `a` and `b` a place is: 1 on it.
fn round(x: f32, z: f32, a: f32, b: f32) -> f32 {
    ((x / a).powi(2) + (z / b).powi(2)).sqrt()
}

fn slabs(r: &RockRecipe, _: &Nature, d: &Draw) -> Plan {
    let (w, h) = (r.width, r.height);
    let root = (w * 0.34 + r.sink * h).max(2.0);
    let dip = d.between(0.6, 1.0);
    let (s, c) = dip.sin_cos();
    let thick = (w * 0.115).clamp(1.5, 5.0);
    let cuts = [beds(d, [s, c, 0.0], -w, w, thick, 0.65), Cuts::new(d, unit([d.off(0.2), 0.0, 1.0]), -w * 0.6, w * 0.6, (w * 0.22).max(2.5), 0.4), Cuts::new(d, unit([c, -s, d.off(0.15)]), -w * 1.2, w * 1.2, (w * 0.2).max(2.5), 0.4)];
    let soft = cuts[0].soft.clone();
    let tall: Vec<f32> = soft.iter().map(|&s| if s > 0.5 { d.between(0.0, 0.2) } else { d.between(0.5, 1.1) }).collect();
    let luck = Draw::new(r.seed, 0x736c);
    let split = Fracture::new(cuts, 0.35, d, |p, id| {
        let out = round(p[0], p[2], w * 0.46, w * 0.5);
        let jag = 0.8 + 0.35 * luck.f();
        if p[1] < 0.0 { out < 1.08 } else { p[1] < h * tall[id[0] as usize] * jag * (1.0 - out.powi(3)).max(0.0) }
    });
    let pose = Pose::new([0.0; 3], d.f() * TURN, 0.0, 0.0);
    Plan { parts: vec![Part { pose, shape: Solid::Split(split), reach: (w * 0.75).max(h * 1.2), rough: 0.5 }], root, wear: 0.45, open: 1.0 }
}

fn stack(r: &RockRecipe, n: &Nature, d: &Draw) -> Plan {
    let (w, h) = (r.width, r.height);
    let root = (w * 0.3 + r.sink * h).max(2.0);
    let joint = (w * 0.24).max(2.5);
    let cuts = [
        beds(d, unit([d.off(0.07), 1.0, d.off(0.07)]), -root - 2.0, h + 4.0, (h * 0.17).clamp(1.6, n.beds.max(3.0) * 1.3), n.soft.max(0.4)),
        Cuts::new(d, unit([1.0, 0.0, d.off(0.25)]), -w * 0.6, w * 0.6, joint, 0.35),
        Cuts::new(d, unit([d.off(0.25), 0.0, 1.0]), -w * 0.6, w * 0.6, joint, 0.35),
    ];
    let soft = cuts[0].soft.clone();
    let wide: Vec<f32> = soft.iter().map(|&s| if s > 0.5 { d.between(0.66, 0.78) } else { d.between(0.92, 1.1) }).collect();
    let oval = d.between(0.72, 0.95);
    let split = Fracture::new(cuts, 0.25, d, |p, id| {
        let t = (p[1] / h).clamp(0.0, 1.0);
        // Pinched where the ground's damp reached for longest, wide where
        // the cap shelters it.
        let form = if t < 0.4 { 0.80 - 0.35 * t } else if t < 0.8 { 0.66 + (t - 0.4) * 0.8 } else { 0.98 - (t - 0.8) * 1.1 };
        round(p[0], p[2], w * 0.5, w * 0.5 * oval) < form * wide[id[0] as usize] && p[1] < h
    });
    let pose = Pose::new([0.0; 3], d.f() * TURN, 0.0, 0.0);
    Plan { parts: vec![Part { pose, shape: Solid::Split(split), reach: (w * 0.5).hypot(h) + 1.0, rough: 0.8 }], root, wear: 0.8, open: 1.0 }
}

fn tor(r: &RockRecipe, _: &Nature, d: &Draw) -> Plan {
    let (w, h) = (r.width, r.height);
    let root = (w * 0.32 + r.sink * h).max(2.0);
    let joint = (w * 0.27).max(3.0);
    let cuts = [
        beds(d, unit([d.off(0.08), 1.0, d.off(0.08)]), -root - 2.0, h + 4.0, (h * 0.24).clamp(2.2, 5.5), 0.0),
        Cuts::new(d, unit([1.0, d.off(0.06), d.off(0.2)]), -w * 0.6, w * 0.6, joint, 0.35),
        Cuts::new(d, unit([d.off(0.2), d.off(0.06), 1.0]), -w * 0.6, w * 0.6, joint, 0.35),
    ];
    // Where it was least jointed it stands highest.
    let far = w * 0.24;
    let a = d.f() * TURN;
    let towers: Vec<(f32, f32, f32, f32)> = [(0.0, 1.0), (d.between(1.7, 2.6), 0.72), (d.between(3.6, 4.6), 0.45)].iter().map(|&(t, up)| ((a + t).cos() * far, (a + t).sin() * far, w * d.between(0.22, 0.30), h * up)).collect();
    let luck = Draw::new(r.seed, 0x746f);
    // (What stood on a block that went has gone with it.)
    let mut gone = std::collections::HashSet::new();
    let split = Fracture::new(cuts, 0.3, d, |p, id| {
        let out = round(p[0], p[2], w * 0.5, w * 0.5);
        if p[1] < h * 0.16 {
            return out < 0.98;
        }
        let stands = towers.iter().any(|t| (p[0] - t.0).hypot(p[2] - t.1) < t.2 * (1.12 - 0.35 * p[1] / t.3) && p[1] < t.3) && luck.f() > 0.06;
        !gone.contains(&(id[1], id[2])) && (stands || !gone.insert((id[1], id[2])))
    });
    let pose = Pose::new([0.0; 3], 0.0, 0.0, 0.0);
    Plan { parts: vec![Part { pose, shape: Solid::Split(split), reach: (w * 0.55).hypot(h) + 1.0, rough: 0.5 }], root, wear: 0.95, open: 1.35 }
}

fn arch(r: &RockRecipe, n: &Nature, d: &Draw) -> Plan {
    let (w, h) = (r.width, r.height);
    let root = (w * 0.26 + r.sink * h).max(2.0);
    let thick = (w * 0.26).max(4.0);
    let joint = (w * 0.13).max(2.0);
    let cuts = [
        beds(d, unit([d.off(0.06), 1.0, d.off(0.04)]), -root - 2.0, h + 4.0, (h * 0.13).max(1.8), n.soft.max(0.3)),
        Cuts::new(d, unit([1.0, 0.0, d.off(0.2)]), -w * 0.6, w * 0.6, joint, 0.4),
        Cuts::new(d, unit([d.off(0.1), 0.0, 1.0]), -thick, thick, thick * 0.45, 0.3),
    ];
    let mid = d.off(0.06) * w;
    let ragged: Vec<f32> = (0..256).map(|_| d.between(0.86, 1.05)).collect();
    let split = Fracture::new(cuts, 0.3, d, |p, id| {
        let along = p[0] / (w * 0.5);
        let top = h * (1.0 - 0.42 * along.abs().powf(2.4)) * ragged[id[1] as usize];
        let hole = round(p[0] - mid, p[1].max(0.0), w * 0.27, h * 0.62);
        along.abs() < 1.0 && p[1] < top && p[2].abs() < thick * (0.52 + 0.12 * (1.0 - p[1] / h)) && (hole > 1.0 || p[1] < -root * 0.35)
    });
    let pose = Pose::new([0.0; 3], d.off(0.4), 0.0, 0.0);
    Plan { parts: vec![Part { pose, shape: Solid::Split(split), reach: (w * 0.55).hypot(h) + 1.0, rough: 0.8 }], root, wear: 0.7, open: 1.0 }
}

/// The pieces that came off it, against its foot: many small ones, one or
/// two large.
fn pieces(r: &RockRecipe, n: &Nature, m: &mut Mass, d: &Draw) {
    let count = (r.fallen * (3.0 + r.width * 0.35)).round() as usize;
    // (What falls off needles is small.)
    let great = if r.kind == Kind::Needle && r.shape.unwrap_or(r.material.shape()) == Shape::Needles { 0.06 } else { 0.15 };
    // Most on one side, that the rock lost them from.
    let side = d.f() * TURN;
    let shaken = Lattice::new(r.seed ^ 0x6661, 3.0);
    for k in 0..count {
        let size = (r.width * great / (1.0 + k as f32 * 0.35)).clamp(0.9, 4.5) * d.between(0.8, 1.25);
        let a = side + d.off(1.0) * d.f() * 3.1;
        let (dx, dz) = (a.cos(), a.sin());
        // From outside in, to the rock's foot.
        let mut out = r.width * 0.5 + 2.0;
        let full = |t: f32| {
            let c = [dx * t, size * 0.45, dz * t];
            let q = [0, 1, 2].map(|k| ((c[k] - m.from[k] as f32) * 2.0) as isize);
            (0..3).all(|k| q[k] >= 0 && (q[k] as usize) < m.n[k]) && m.rock[m.at(q[0] as usize, q[1] as usize, q[2] as usize)] > 0.5
        };
        while out > 0.0 && !full(out) {
            out -= 0.5;
        }
        if out <= 0.0 {
            continue;
        }
        let at = [dx * (out + size * 0.55), size * d.between(0.05, 0.35), dz * (out + size * 0.55)];
        let half = [size, size * d.between(0.55, 0.8), size * d.between(0.6, 0.95)];
        let mut h = Hull::block(d, half, n.askew + 0.05);
        h.chip(d, half, 5, 0.5);
        h.round = size * 0.16;
        let pose = Pose::new(at, d.f() * TURN, d.off(0.45) + 0.2 * shaken.get(at), d.f() * TURN);
        Part { pose, shape: Solid::Hull(h), reach: dot(half, half).sqrt(), rough: 0.0 }.lay(m, r.seed);
    }
}
