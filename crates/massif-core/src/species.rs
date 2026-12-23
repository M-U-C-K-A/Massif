//! Species of trees: the one list every tool picks its trees from — the
//! Forest node's species, Edit ▸ Populate, vegetation groups, the Packs
//! panel, the WorldPainter import and scripts.
//!
//! The built-in species are the tree generator's ten kinds (Oak, Spruce…,
//! by the ids the Forest node always wrote: `oak`, `spruce`…) and the tree
//! pack's sixteen (`tall_spruces`, `big_oaks`…). A map keeps its own in its
//! registry ([`Registry::species`]): the user's, made in Objects ▸ Grow
//! trees, and built-in ones edited there, under the same id. A species is
//! found by its id or by an older name (`Big oaks`, `Dead tree`), so that
//! maps, graphs, groups and scripts of before keep their trees.
//!
//! Every tree grown from a species carries its [`Origin`]: saving a species
//! grows every tree of the map made from it again ([`regrow`]), whatever
//! made it.
//!
//! A species the generator grows makes two choices (see
//! [`crate::treegen::TreeParams`]): its Blocks, Survival (logs and leaves)
//! or Detailed, and its Scale, the game's sizes or grand ones. The built-in
//! species grow at the game's sizes in a new map. A map of before 1.5.1
//! keeps its grand trees: [`migrate`] keeps the built-in species in it as
//! they were.

use crate::objects::{ObjectDef, ObjectLayerDef};
use crate::registry::Registry;
use crate::blockset::BlockSet;
use crate::treegen::{Engine, TreeParams, TreePreset, TreeScale};
use crate::treepack::{TreeKind, VARIANTS};
use serde::{Deserialize, Serialize};

/// A species of tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Species {
    /// What graphs, groups and scripts name it by: lower case, words joined
    /// by `_`.
    pub id: String,
    pub name: String,
    pub recipe: Recipe,
}

/// How a species' trees are made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Recipe {
    /// By the tree generator, from these settings.
    Grown(TreeParams),
    /// By the tree pack: always the same trees, not edited.
    Pack(TreeKind),
}

/// Where a tree comes from: its species, and what makes it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub species: String,
    /// Its variant among the species' (each its own seed or shape).
    pub variant: u16,
    /// Its height against its species' (the Forest's sizes).
    #[serde(default = "one")]
    pub scale: f32,
    /// Made smaller afterwards for Tree sizes (0.4 a bush, 0.66 a small
    /// tree), 1 when not.
    #[serde(default = "one")]
    pub shrink: f32,
    pub seed: u64,
}

fn one() -> f32 {
    1.0
}

/// The id of a name: lower case, words joined by `_` (`Big oaks` →
/// `big_oaks`).
pub fn id_of(name: &str) -> String {
    let mut out = String::new();
    for w in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push('_');
        }
        out.push_str(&w.to_ascii_lowercase());
    }
    out
}

/// The id of a generator preset, as the Forest node writes it.
pub fn preset_id(p: TreePreset) -> &'static str {
    match p {
        TreePreset::Oak => "oak",
        TreePreset::Spruce => "spruce",
        TreePreset::Birch => "birch",
        TreePreset::Cherry => "cherry",
        TreePreset::Palm => "palm",
        TreePreset::Willow => "willow",
        TreePreset::Acacia => "acacia",
        TreePreset::Dead => "dead",
        TreePreset::GiantSequoia => "giant_sequoia",
        TreePreset::GreatOak => "great_oak",
        TreePreset::Pine => "pine",
        TreePreset::Fir => "fir",
        TreePreset::Poplar => "poplar",
        TreePreset::Beech => "beech",
        TreePreset::Bush => "bush",
    }
}

/// The id of a tree pack kind.
pub fn kind_id(k: TreeKind) -> String {
    id_of(k.name())
}

/// The built-in species: the generator's ten, at the game's sizes, then
/// the tree pack's sixteen.
pub fn builtin() -> Vec<Species> {
    let grown = TreePreset::ALL.iter().map(|&p| grown_preset(p, TreeScale::Game));
    let pack = TreeKind::ALL.iter().map(|&k| Species { id: kind_id(k), name: k.name().to_owned(), recipe: Recipe::Pack(k) });
    grown.chain(pack).collect()
}

/// Species grown in Conquest Reforged's blocks as the mod's builders make
/// them, European trees each with its own look, from `set`, the Conquest
/// Trees block set. Not built in: they need the set.
pub fn conquest(set: &BlockSet) -> Vec<Species> {
    let base = |p: TreePreset, wood: &str, leaves: &str| TreeParams { wood: wood.into(), leaves: leaves.into(), block_set: Some(Box::new(set.clone())), survival: false, engine: Engine::Growth, ..p.params_at(TreeScale::Game) };
    // A Norway spruce: a dense, even cone of drooping sprays down to a
    // short bare foot.
    let spruce = |leaves: &str| TreeParams { height: 18.0, start: 0.14, length: 0.13, branches: 24, gravity: 0.35, crook: 0.05, leaf_density: 0.95, ..base(TreePreset::Spruce, "norway_spruce", leaves) };
    // A European larch: an open crown, fuller in its middle, its sprays
    // hanging.
    let larch = |leaves: &str| TreeParams { height: 19.0, start: 0.2, length: 0.15, branches: 24, gravity: 0.55, crook: 0.08, leaf_density: 0.92, ..base(TreePreset::Fir, "larch", leaves) };
    // A Scots pine: a long trunk, orange up high, under a flat, open crown
    // of needle pads.
    let pine = TreeParams { height: 18.0, trunk: 1.5, start: 0.8, length: 0.2, ..base(TreePreset::Pine, "orange_pine", "conquest:pine_needles") };
    let s = |id: &str, name: &str, p: TreeParams| Species { id: id.into(), name: name.into(), recipe: Recipe::Grown(p) };
    vec![
        s("scots_pine", "Scots pine", pine),
        s("norway_spruce", "Norway spruce", spruce("conquest:dark_spruce_needles")),
        s("norway_spruce_light", "Norway spruce, light", spruce("conquest:light_spruce_needles")),
        s("norway_spruce_dead", "Norway spruce, dead", spruce("conquest:dead_spruce_needles")),
        s("european_larch", "European larch", larch("conquest:larch_needles")),
        s("european_larch_orange", "European larch, orange", larch("conquest:orange_autumnal_larch_needles")),
        s("european_larch_yellow", "European larch, yellow", larch("conquest:yellow_autumnal_larch_needles")),
    ]
}

/// The trees of British Columbia laid by hand in the game's logs and leaves,
/// as a survival builder lays them ([`Engine::Hand`]), each at its full
/// size: the coast's giant cedars, spruces and Douglas-firs, the
/// interior's pines and larches, the mountains' firs and hemlocks, and the
/// broadleaves of the valleys and the understorey.
pub fn british_columbia() -> Vec<Species> {
    use crate::treegen::Crown::{self, Cone, Round, Umbrella, Weeping};
    let base = TreeParams { engine: Engine::Hand, survival: true, block_set: None, scale: TreeScale::Game, edge: 0.45, foliage: 0.0, ..TreePreset::Spruce.params_at(TreeScale::Game) };
    // A conifer: its trunk to the top, `tiers` tiers of limbs up its crown,
    // which starts `start` of the way up a full-grown one and reaches out
    // from its bark a block and a half and `length` of its height.
    #[allow(clippy::too_many_arguments)]
    let con = |height: f32, start: f32, length: f32, tiers: u8, crown: Crown, gravity: f32, leaf_size: f32, density: f32, wood: &str, leaves: &str| TreeParams {
        height,
        trunk: if height >= 45.0 { 2.0 } else { 1.0 },
        trunk_share: 1.0,
        start,
        length,
        branches: tiers,
        crown,
        gravity,
        sun: 0.15,
        leaf_size,
        leaf_density: density,
        wood: wood.into(),
        leaves: leaves.into(),
        ..base.clone()
    };
    // A broadleaf: its trunk forking `start` of the way up into `limbs`
    // limbs `angle` degrees off it, each ending in clumps `leaf_size`
    // blocks out.
    #[allow(clippy::too_many_arguments)]
    let broad = |height: f32, start: f32, length: f32, limbs: u8, angle: f32, crown: Crown, leaf_size: f32, density: f32, crook: f32, wood: &str, leaves: &str| TreeParams {
        height,
        trunk: if height >= 45.0 { 2.0 } else { 1.0 },
        trunk_share: 0.5,
        levels: 2,
        start,
        length,
        branches: limbs,
        angle,
        crown,
        gravity: 0.1,
        sun: 0.1,
        leaf_size,
        leaf_density: density,
        crook,
        wood: wood.into(),
        leaves: leaves.into(),
        ..base.clone()
    };
    let s = |id: &str, name: &str, p: TreeParams| Species { id: id.into(), name: name.into(), recipe: Recipe::Grown(p) };
    vec![
        // Conifers.
        s("western_redcedar", "Western redcedar", TreeParams { crook: 0.15, ..con(56.0, 0.21, 0.125, 8, Round, 0.55, 1.5, 0.92, "acacia", "spruce") }),
        s("yellow_cedar", "Yellow-cedar", TreeParams { crook: 0.15, ..con(22.0, 0.27, 0.125, 6, Cone, 0.45, 1.5, 0.93, "acacia", "spruce") }),
        s("rocky_mountain_juniper", "Rocky Mountain juniper", con(10.0, 0.35, 0.16, 4, Umbrella, 0.2, 1.5, 0.94, "mangrove", "spruce")),
        s("lodgepole_pine", "Lodgepole pine", TreeParams { bark2: "stripped_spruce".into(), ..con(26.0, 0.36, 0.02, 6, Weeping, 0.15, 1.5, 0.94, "acacia", "spruce") }),
        s("ponderosa_pine", "Ponderosa pine", con(41.0, 0.34, 0.092, 6, Round, 0.2, 1.5, 0.92, "oak", "spruce")),
        s("whitebark_pine", "Whitebark pine", con(19.0, 0.2, 0.2, 8, Umbrella, 0.1, 1.5, 0.93, "acacia", "spruce")),
        s("limber_pine", "Limber pine", con(9.0, 0.12, 0.24, 2, Round, 0.15, 1.5, 0.93, "spruce", "spruce")),
        s("western_white_pine", "Western white pine", con(56.0, 0.31, 0.066, 8, Round, 0.2, 1.6, 0.93, "oak", "spruce")),
        s("western_larch", "Western larch", con(72.0, 0.31, 0.059, 12, Cone, 0.25, 1.5, 0.93, "oak", "azalea")),
        s("tamarack", "Tamarack", con(13.0, 0.3, 0.12, 3, Cone, 0.25, 1.5, 0.92, "oak", "spruce")),
        s("alpine_larch", "Alpine larch", con(13.0, 0.3, 0.1, 4, Round, 0.2, 1.5, 0.92, "oak", "spruce")),
        s("white_spruce", "White spruce", con(36.0, 0.19, 0.046, 7, Weeping, 0.3, 1.5, 0.94, "acacia", "spruce")),
        s("engelmann_spruce", "Engelmann spruce", con(48.0, 0.13, 0.048, 13, Weeping, 0.3, 1.6, 0.95, "spruce", "spruce")),
        s("sitka_spruce", "Sitka spruce", con(64.0, 0.19, 0.073, 12, Cone, 0.35, 1.5, 0.93, "pale_oak", "spruce")),
        s("black_spruce", "Black spruce", con(18.0, 0.13, 0.01, 5, Weeping, 0.3, 1.5, 0.95, "spruce", "spruce")),
        s("grand_fir", "Grand fir", con(72.0, 0.25, 0.053, 12, Cone, 0.15, 1.5, 0.94, "acacia", "spruce")),
        s("amabilis_fir", "Amabilis fir", con(44.0, 0.24, 0.088, 8, Cone, 0.2, 1.5, 0.93, "acacia", "spruce")),
        s("subalpine_fir", "Subalpine fir", con(41.0, 0.17, 0.05, 8, Cone, 0.15, 1.6, 0.95, "pale_oak", "spruce")),
        s("western_hemlock", "Western hemlock", TreeParams { bark2: "spruce".into(), ..con(42.0, 0.27, 0.065, 8, Cone, 0.55, 1.5, 0.92, "dark_oak", "spruce") }),
        s("mountain_hemlock", "Mountain hemlock", con(27.0, 0.3, 0.078, 6, Cone, 0.5, 1.5, 0.93, "mangrove", "spruce")),
        s("douglas_fir", "Douglas-fir", con(76.0, 0.44, 0.055, 8, Round, 0.35, 1.5, 0.92, "spruce", "spruce")),
        s("western_yew", "Western yew", TreeParams { crook: 0.4, ..con(14.0, 0.5, 0.2, 3, Round, 0.45, 1.6, 0.92, "oak", "spruce") }),
        // Broadleaves.
        s("pacific_dogwood", "Pacific dogwood", broad(15.0, 0.52, 0.24, 5, 50.0, Round, 2.3, 0.92, 0.1, "oak", "oak")),
        s("bigleaf_maple", "Bigleaf maple", TreeParams { moss: 0.6, ..broad(33.0, 0.42, 0.26, 14, 42.0, Umbrella, 1.8, 0.81, 0.2, "acacia", "oak") }),
        s("douglas_maple", "Douglas maple", broad(6.0, 0.25, 0.5, 4, 50.0, Round, 1.8, 0.9, 0.3, "spruce", "oak")),
        s("vine_maple", "Vine maple", broad(8.0, 0.2, 0.62, 4, 60.0, Round, 2.2, 0.9, 0.3, "oak", "oak")),
        s("arbutus", "Arbutus", TreeParams { trunk: 1.5, bark2: "stripped_spruce".into(), ..broad(28.0, 0.17, 0.35, 8, 38.0, Umbrella, 2.1, 0.85, 0.45, "stripped_mangrove", "azalea") }),
        s("black_hawthorn", "Black hawthorn", broad(7.0, 0.45, 0.44, 4, 50.0, Round, 1.9, 0.9, 0.2, "spruce", "oak")),
        s("cascara", "Cascara", broad(9.0, 0.42, 0.33, 4, 42.0, Round, 1.8, 0.9, 0.3, "spruce", "oak")),
        s("garry_oak", "Garry oak", broad(19.0, 0.5, 0.38, 5, 48.0, Umbrella, 3.5, 0.92, 0.2, "dark_oak", "oak")),
        s("pacific_crab_apple", "Pacific crab apple", broad(9.0, 0.38, 0.53, 5, 58.0, Round, 2.1, 0.92, 0.3, "spruce", "oak")),
        s("choke_cherry", "Choke cherry", broad(5.0, 0.25, 0.72, 4, 60.0, Round, 2.0, 0.92, 0.1, "spruce", "oak")),
        s("pin_cherry", "Pin cherry", broad(10.0, 0.55, 0.34, 5, 50.0, Round, 2.3, 0.93, 0.1, "mangrove", "oak")),
        s("bitter_cherry", "Bitter cherry", broad(8.0, 0.35, 0.39, 4, 45.0, Cone, 2.0, 0.93, 0.1, "oak", "oak")),
        // (Those with a habit: their numbers are the habit's own.)
        s("red_alder", "Red alder", TreeParams { habit: "red_alder".into(), ..broad(20.0, 0.3, 0.2, 6, 44.0, Round, 2.3, 0.9, 0.15, "acacia", "oak") }),
        s("mountain_alder", "Mountain alder", TreeParams { habit: "mountain_alder".into(), stems: 3, ..broad(8.0, 0.16, 0.3, 4, 38.0, Round, 2.1, 0.9, 0.2, "oak", "oak") }),
        s("paper_birch", "Paper birch", TreeParams { habit: "paper_birch".into(), ..broad(30.0, 0.27, 0.18, 7, 34.0, Round, 2.3, 0.9, 0.15, "birch", "birch") }),
        s("water_birch", "Water birch", TreeParams { habit: "water_birch".into(), stems: 3, ..broad(8.0, 0.2, 0.27, 9, 30.0, Round, 1.4, 0.9, 0.1, "spruce", "birch") }),
        s("black_cottonwood", "Black cottonwood", broad(50.0, 0.52, 0.25, 8, 42.0, Umbrella, 2.8, 0.92, 0.2, "spruce", "oak")),
        s("balsam_poplar", "Balsam poplar", broad(26.0, 0.58, 0.21, 7, 45.0, Round, 2.4, 0.93, 0.1, "oak", "oak")),
        s("trembling_aspen", "Trembling aspen", broad(25.0, 0.7, 0.17, 7, 50.0, Round, 2.2, 0.93, 0.15, "stripped_pale_oak", "oak")),
    ]
}

/// The sizes [`british_columbia`]'s species grow at, in blocks: a species'
/// id, the heights of its trees of one stem, the smallest first, those of
/// its trees of several, and the height from which its trunk is two logs
/// wide (0: never).
pub(crate) const BRITISH_COLUMBIA_SIZES: [(&str, &[f32], &[f32], f32); 41] = [
    ("western_redcedar", &[5.0, 13.0, 25.0, 40.0, 56.0], &[], 38.0),
    ("yellow_cedar", &[5.0, 11.0, 22.0], &[], 0.0),
    ("rocky_mountain_juniper", &[4.0, 10.0], &[], 0.0),
    ("lodgepole_pine", &[5.0, 11.0, 18.0, 26.0], &[], 0.0),
    ("ponderosa_pine", &[5.0, 12.0, 24.0, 41.0], &[], 40.0),
    ("whitebark_pine", &[4.0, 8.5, 17.0], &[8.0, 17.0], 0.0),
    ("limber_pine", &[4.0, 9.0], &[], 0.0),
    ("western_white_pine", &[5.0, 14.0, 25.0, 41.0, 56.0], &[], 0.0),
    ("western_larch", &[5.0, 15.0, 31.0, 50.0, 72.0], &[], 48.0),
    ("tamarack", &[4.0, 8.0, 13.0], &[], 0.0),
    ("alpine_larch", &[4.0, 8.0, 13.0], &[], 0.0),
    ("white_spruce", &[5.0, 11.0, 22.0, 36.0], &[], 0.0),
    ("engelmann_spruce", &[5.0, 13.0, 26.0, 38.0, 48.0], &[], 0.0),
    ("sitka_spruce", &[5.0, 15.0, 31.0, 49.0, 64.0], &[], 60.0),
    ("black_spruce", &[2.0, 8.0, 18.0], &[], 0.0),
    ("grand_fir", &[5.0, 15.0, 31.0, 52.0, 72.0], &[], 70.0),
    ("amabilis_fir", &[5.0, 13.0, 25.0, 36.0, 44.0], &[], 0.0),
    ("subalpine_fir", &[5.0, 9.0, 18.0, 27.0, 41.0], &[], 0.0),
    ("western_hemlock", &[5.0, 11.0, 23.0, 42.0], &[], 0.0),
    ("mountain_hemlock", &[5.0, 10.0, 19.0, 27.0], &[], 0.0),
    ("douglas_fir", &[5.0, 14.0, 33.0, 54.0, 76.0], &[], 50.0),
    ("western_yew", &[4.0, 8.0, 14.0], &[], 0.0),
    ("pacific_dogwood", &[4.0, 8.0, 15.0], &[], 0.0),
    ("bigleaf_maple", &[5.0, 10.0, 21.0, 33.0], &[], 0.0),
    ("douglas_maple", &[3.0, 6.0], &[], 0.0),
    ("vine_maple", &[4.0, 8.0], &[], 0.0),
    ("arbutus", &[6.0, 11.0, 19.0, 28.0], &[], 0.0),
    ("black_hawthorn", &[4.0, 7.0], &[], 0.0),
    ("cascara", &[4.0, 9.0], &[], 0.0),
    ("garry_oak", &[5.0, 12.0, 19.0], &[], 0.0),
    ("pacific_crab_apple", &[4.0, 9.0], &[], 0.0),
    ("choke_cherry", &[5.0], &[], 0.0),
    ("pin_cherry", &[4.0, 10.0], &[], 0.0),
    ("bitter_cherry", &[4.0, 8.0], &[], 0.0),
    ("red_alder", &[5.0, 11.0, 20.0], &[11.0, 20.0], 0.0),
    ("mountain_alder", &[4.0, 8.0], &[], 0.0),
    ("paper_birch", &[5.0, 12.0, 21.0, 30.0], &[12.0, 21.0, 30.0], 0.0),
    ("water_birch", &[4.0, 8.0], &[], 0.0),
    ("black_cottonwood", &[5.0, 11.0, 28.0, 38.0, 50.0], &[], 45.0),
    ("balsam_poplar", &[6.0, 12.0, 26.0], &[], 0.0),
    ("trembling_aspen", &[6.0, 11.0, 25.0], &[12.0, 23.0], 0.0),
];

/// British Columbia's trees, one of each size each species grows at (`only`,
/// when not empty, the ids of the species to grow), each with its species'
/// name and named by its size: `XS` to `XL`, `S multi` for one of several
/// stems. Another `shuffle` grows others of the same sizes.
pub fn british_columbia_trees(only: &[&str], shuffle: u64) -> Vec<(String, crate::objects::ObjectDef)> {
    let species = british_columbia();
    let mut trees = Vec::new();
    for (nth, &(id, sizes, multi, wide)) in BRITISH_COLUMBIA_SIZES.iter().enumerate() {
        if !only.is_empty() && !only.contains(&id) {
            continue;
        }
        let Some(s) = species.iter().find(|s| s.id == id) else { continue };
        let Some(p) = s.recipe.clone().grown() else { continue };
        // (The multi-stemmed after the single, a third stem on the tallest
        // of a birch.)
        let all = sizes.iter().map(|&h| (h, 0u8)).chain(multi.iter().map(|&h| (h, if h >= 28.0 { 3 } else { 2 })));
        for (k, (h, stems)) in all.enumerate() {
            let trunk = if wide == 0.0 { p.trunk.min(1.5) } else if h >= wide { 2.0 } else { 1.0 };
            let mut q = TreeParams { height: h, trunk, stems: if stems > 0 { stems } else { p.stems }, seed: 7 + 31 * k as u64 + 1009 * nth as u64 + 104_729 * shuffle, ..p.clone() };
            // (A young Douglas-fir's bark is smooth and grey, a young
            // cottonwood's light.)
            match id {
                "douglas_fir" if h < 20.0 => q.wood = "acacia".into(),
                "black_cottonwood" if h < 20.0 => q.wood = "oak".into(),
                _ => {}
            }
            // (Named by its size: the class of the single tree nearest its
            // height.)
            let near = sizes.iter().enumerate().min_by(|a, b| (a.1 - h).abs().total_cmp(&(b.1 - h).abs())).map_or(0, |(i, _)| i);
            let label = ["XS", "S", "M", "L", "XL", "XXL"][near.min(5)].to_owned() + if stems > 0 { " multi" } else { "" };
            trees.push((s.name.clone(), crate::treegen::grow(&q, &label)));
        }
    }
    trees
}

/// The built-in species of preset `p`, at `scale`.
fn grown_preset(p: TreePreset, scale: TreeScale) -> Species {
    Species { id: preset_id(p).to_owned(), name: p.name().to_owned(), recipe: Recipe::Grown(p.params_at(scale)) }
}

/// The species-version of the registry of a new map: its built-in
/// species grow at the game's sizes. Maps of before have 0.
pub const VERSION: u8 = 1;

/// Bring the species of a registry read from disk up to [`VERSION`]: in a
/// map of before 1.5.1, the generator's built-in species it has not edited
/// are kept in it at grand sizes, as they grew then, so that its Forest,
/// Populate and groups grow the trees they did. Gives whether it changed.
pub fn migrate(reg: &mut Registry) -> bool {
    if reg.species_version >= VERSION {
        return false;
    }
    // (The presets of then: the later ones grew at the game's sizes from
    // the start.)
    for p in TreePreset::BEFORE_1_5_2 {
        if !reg.species.iter().any(|s| s.id == preset_id(p)) {
            reg.species.push(grown_preset(p, TreeScale::Grand));
        }
    }
    reg.species_version = VERSION;
    true
}

/// `p` at `scale`: a preset's settings at the other sizes, its wood,
/// leaves, blocks and seed kept; settings of no preset made as much
/// smaller or larger as an oak is.
pub fn rescale(p: &TreeParams, scale: TreeScale) -> TreeParams {
    if p.scale == scale {
        return p.clone();
    }
    if let Some(preset) = TreePreset::of(p) {
        return p.look_on(preset.params_at(scale));
    }
    let (game, grand) = (TreePreset::Oak.params_at(TreeScale::Game), TreePreset::Oak.params_at(TreeScale::Grand));
    let f = if scale == TreeScale::Game { game.height / grand.height } else { grand.height / game.height };
    let mut q = p.clone();
    q.scale = scale;
    q.height = (p.height * f).clamp(5.0, 128.0).round();
    q.trunk = (p.trunk * f).clamp(1.0, 9.0).round();
    q.leaf_size = if scale == TreeScale::Game { p.leaf_size.min(2.2) } else { p.leaf_size.clamp(2.4, 6.0) };
    q
}

/// Whether `id` names a built-in species.
pub fn is_builtin(id: &str) -> bool {
    builtin().iter().any(|s| s.id == id)
}

/// Every species of a map of species `own`: the built-in ones (as `own`
/// edits them), then its own.
pub fn all(own: &[Species]) -> Vec<Species> {
    let mut out: Vec<Species> = builtin().into_iter().map(|b| own.iter().find(|s| s.id == b.id).cloned().unwrap_or(b)).collect();
    let extra: Vec<Species> = own.iter().filter(|s| !out.iter().any(|b| b.id == s.id)).cloned().collect();
    out.extend(extra);
    out
}

/// The species `key` names, among those of a map of species `own`: by its
/// id, else by its name or an older name (`Big oaks`, `Dead tree`), case
/// and spaces aside. A key may make the species' choices after an `@`, as
/// scripts write them: `oak@grand`, `spruce@game+detailed`, `oak@fallen`
/// (`game` or `grand`, `survival` or `detailed`, a form: `alive`, `dead`,
/// `fallen` or `stump`, and an engine: `rules` or `growth`, joined by
/// `+`); the species found is then that one so made, of id the whole key.
pub fn find(own: &[Species], key: &str) -> Option<Species> {
    let key = key.trim();
    if let Some((base, choices)) = key.split_once('@') {
        let mut s = find(own, base)?;
        let Recipe::Grown(p) = &mut s.recipe else { return Some(s) };
        for c in choices.split('+').map(|c| c.trim().to_ascii_lowercase()) {
            match c.as_str() {
                "game" => *p = rescale(p, TreeScale::Game),
                "grand" => *p = rescale(p, TreeScale::Grand),
                "survival" => p.survival = true,
                "detailed" => p.survival = false,
                c => match crate::treegen::Engine::ALL.into_iter().find(|e| e.id() == c) {
                    Some(e) => p.engine = e,
                    None => p.form = crate::treegen::Form::ALL.into_iter().find(|f| f.id() == c)?,
                },
            }
        }
        s.id = format!("{}@{}", s.id, choices.trim().to_ascii_lowercase());
        return Some(s);
    }
    if key.is_empty() || key.eq_ignore_ascii_case("none") {
        return None;
    }
    let every = all(own);
    let id = id_of(key);
    every
        .iter()
        .find(|s| s.id == key)
        .or_else(|| every.iter().find(|s| s.id == id || id_of(&s.name) == id))
        // The generator's Dead tree was written `dead`.
        .or_else(|| (id == "dead_tree").then(|| every.iter().find(|s| s.id == "dead")).flatten())
        .cloned()
}

impl Recipe {
    /// The generator's settings, when it grows them.
    pub fn grown(self) -> Option<TreeParams> {
        match self {
            Recipe::Grown(p) => Some(p),
            Recipe::Pack(_) => None,
        }
    }
}

impl Species {
    /// Its colour in the lists and on the map.
    pub fn color(&self) -> [u8; 3] {
        match &self.recipe {
            Recipe::Grown(p) => crate::objects::guess_color(&if p.leaf_density > 0.0 && p.form.is_alive() { format!("minecraft:{}_leaves", p.leaves) } else { format!("minecraft:{}_log", p.wood) }),
            Recipe::Pack(k) => k.color(),
        }
    }

    /// Whether Grow trees edits its settings (the tree pack's are fixed).
    pub fn is_grown(&self) -> bool {
        matches!(self.recipe, Recipe::Grown(_))
    }

    /// The tree of `origin` (of this species).
    pub fn grow(&self, origin: &Origin) -> ObjectDef {
        let mut def = match &self.recipe {
            Recipe::Grown(p) => {
                let mut q = p.clone();
                q.height = (p.height * origin.scale).max(4.0);
                q.trunk = (p.trunk * origin.scale.sqrt()).max(1.0);
                q.seed = origin.seed;
                if origin.shrink < 1.0 {
                    // Grown small rather than shrunk, as Grow trees makes them.
                    q.height = (q.height * origin.shrink).max(4.0);
                    q.trunk = (q.trunk * origin.shrink.sqrt()).max(1.0);
                    q.leaf_size = p.leaf_size * origin.shrink.sqrt();
                }
                crate::treegen::grow(&q, &self.name)
            }
            Recipe::Pack(k) => {
                let tree = k.trees().swap_remove(origin.variant as usize % VARIANTS);
                if origin.shrink < 1.0 { tree.scaled(origin.shrink, &tree.name) } else { tree }
            }
        };
        def.origin = Some(Box::new(Origin { species: self.id.clone(), ..origin.clone() }));
        def
    }

    /// Its trees as an object layer has them: [`VARIANTS`] full grown,
    /// then as many smaller ones, the first half bushes and the second half
    /// small trees (see [`crate::treepack::sized`]). The tree pack's are
    /// the pack's own, block for block.
    pub fn trees_and_sizes(&self, seed: u64) -> Vec<ObjectDef> {
        let mut defs = match &self.recipe {
            Recipe::Pack(k) => k.trees_and_sizes(),
            Recipe::Grown(_) => {
                let half = VARIANTS / 2;
                (0..2 * VARIANTS)
                    .map(|k| {
                        let shrink = if k < VARIANTS { 1.0 } else if k - VARIANTS < half { 0.4 } else { 0.66 };
                        let o = Origin { species: self.id.clone(), variant: (k % VARIANTS) as u16, scale: 1.0, shrink, seed: seed.wrapping_add((k % VARIANTS) as u64) };
                        let mut d = self.grow(&o);
                        d.name = match k {
                            k if k < VARIANTS => format!("{} {}", self.name, k + 1),
                            k => format!("{} {} ({})", self.name, k % VARIANTS + 1, if shrink < 0.5 { "bush" } else { "small" }),
                        };
                        d
                    })
                    .collect()
            }
        };
        for (k, d) in defs.iter_mut().enumerate() {
            if d.origin.is_none() {
                let shrink = if k < VARIANTS { 1.0 } else if k - VARIANTS < VARIANTS / 2 { 0.4 } else { 0.66 };
                d.origin = Some(Box::new(Origin { species: self.id.clone(), variant: (k % VARIANTS) as u16, scale: 1.0, shrink, seed }));
            }
        }
        defs
    }

    /// The radius of its crown in blocks, about, at a scale of 1.
    pub fn crown(&self) -> f32 {
        match &self.recipe {
            Recipe::Grown(p) => (p.height * p.length * 0.6 * if p.trunk_share >= 1.0 { 0.8 } else { 1.0 }).max(p.leaf_size + 1.5).max(2.0),
            Recipe::Pack(k) => pack_crown(*k),
        }
    }
}

/// The crown of a tree pack kind: half the widest of its trees, measured
/// once.
fn pack_crown(k: TreeKind) -> f32 {
    use std::sync::OnceLock;
    static CROWNS: OnceLock<Vec<f32>> = OnceLock::new();
    let all = CROWNS.get_or_init(|| TreeKind::ALL.iter().map(|k| k.trees().iter().map(|t| t.size[0].max(t.size[2]) as f32 / 2.0).fold(2.0, f32::max)).collect());
    all[TreeKind::ALL.iter().position(|&x| x == k).unwrap_or(0)]
}

/// The objects of `reg` grown from species `key`, by index.
fn grown_from(reg: &Registry, id: &str) -> Vec<usize> {
    // (And those of its choices a script made: `oak@grand`.)
    let made = |o: &str| o == id || o.strip_prefix(id).is_some_and(|rest| rest.starts_with('@'));
    reg.objects.iter().enumerate().filter(|(_, d)| d.origin.as_ref().is_some_and(|o| made(&o.species))).map(|(k, _)| k).collect()
}

/// Keep `species` in the map (in place of the one of its id), then grow
/// every tree the map has of it again, as it now says. Gives how many were
/// grown again.
pub fn save(reg: &mut Registry, species: Species) -> usize {
    let id = species.id.clone();
    match reg.species.iter_mut().find(|s| s.id == id) {
        Some(s) => *s = species,
        None => reg.species.push(species),
    }
    regrow(reg, &id)
}

/// Grow every tree of `reg` made from species `id` again, as the map's
/// species says now; their layers' colours follow. Gives how many.
pub fn regrow(reg: &mut Registry, id: &str) -> usize {
    let Some(s) = find(&reg.species, id) else { return 0 };
    let ks = grown_from(reg, id);
    for &k in &ks {
        let old = &reg.objects[k];
        let origin = old.origin.as_deref().cloned().expect("grown from a species");
        // A tree of the species as a script made it (`oak@grand`) grows of
        // the species saved, so made.
        let made = if origin.species == s.id { None } else { find(&reg.species, &origin.species) };
        let mut def = made.as_ref().unwrap_or(&s).grow(&origin);
        def.name = old.name.clone();
        def.tree_size = old.tree_size;
        def.rules = old.rules.clone();
        reg.objects[k] = def;
    }
    if !ks.is_empty() {
        let color = s.color();
        for l in reg.object_layers.iter_mut().filter(|l| l.name == s.name || l.name == format!("Forest · {}", s.name)) {
            l.color = color;
        }
    }
    ks.len()
}

/// Grow every tree of object layer `k` of `reg` again, each as its species
/// in the map now says, where it stands. Gives how many: those of no species
/// (an imported object) stay as they are.
pub fn regrow_layer(reg: &mut Registry, k: usize) -> usize {
    let Some(layer) = reg.object_layers.get(k) else { return 0 };
    let mut n = 0;
    for o in layer.objects.iter().map(|o| o.0 as usize).collect::<Vec<_>>() {
        let Some(old) = reg.objects.get(o) else { continue };
        let Some(origin) = old.origin.as_deref().cloned() else { continue };
        let Some(s) = find(&reg.species, &origin.species) else { continue };
        let def = ObjectDef { name: old.name.clone(), tree_size: old.tree_size, rules: old.rules.clone(), ..s.grow(&origin) };
        reg.objects[o] = def;
        n += 1;
    }
    n
}

/// The object layer named after species `s` in `reg`: the one made before
/// (by its name, its trees from that species or the tree pack), or a new
/// one with its trees. Returns its number.
pub fn install(s: &Species, reg: &mut Registry) -> u16 {
    let bushes = matches!(s.recipe, Recipe::Pack(TreeKind::Bush | TreeKind::Azalea));
    let had = reg.object_layers.len();
    let n = install_mix(&s.name, &[(s.clone(), 1)], reg);
    if reg.object_layers.len() > had
        && let Some(l) = n.checked_sub(1).and_then(|k| reg.object_layers.get_mut(k as usize))
    {
        // Bushes grow under the canopy of the trees painted with them.
        l.understory = bushes;
    }
    n
}

/// Whether object `d` is a tree of a species (or of the tree pack or the
/// generator, made before species).
fn is_tree(d: &ObjectDef) -> bool {
    d.origin.is_some() || d.source == crate::treepack::SOURCE || d.source == crate::treegen::SOURCE
}

/// An object layer named `name` of the trees of several species, each
/// with its weight (shared among its variants), the smaller ones only
/// where Tree sizes ask for them. The one made before, by its name and its
/// trees, or a new one. Returns its number.
pub fn install_mix(name: &str, species: &[(Species, u16)], reg: &mut Registry) -> u16 {
    if let Some(k) = reg.object_layers.iter().position(|l| !l.removed && l.name == name && l.objects.iter().all(|o| reg.objects.get(o.0 as usize).is_some_and(is_tree))) {
        return k as u16 + 1;
    }
    let mut objects = Vec::new();
    for (s, weight) in species {
        let first = reg.objects.len() as u32;
        let trees = s.trees_and_sizes(0x5eed);
        let n = trees.len() as u32;
        reg.objects.extend(trees);
        objects.extend((first..first + n).map(|k| (k, if k - first < VARIANTS as u32 { (*weight).max(1) } else { 0 })));
    }
    let indices: Vec<u32> = objects.iter().map(|o| o.0).collect();
    let mut layer = ObjectLayerDef::new(name, &indices, reg);
    layer.objects = objects;
    let reach = indices.iter().map(|&k| reg.objects[k as usize].reach()).max().unwrap_or(2);
    // A forest: crowns may touch, a little.
    layer.spacing = ((reach as f32 * 1.3) as u16 + 2).clamp(3, 64);
    layer.density = 0.75;
    layer.color = species.first().map_or([58, 112, 52], |s| s.0.color());
    reg.add_object_layer(layer)
}

/// A new species of the map, of id free among its species, named `name`.
pub fn new_id(own: &[Species], name: &str) -> String {
    let base = match id_of(name) {
        id if id.is_empty() => "species".to_owned(),
        id => id,
    };
    let every = all(own);
    let mut id = base.clone();
    let mut n = 2;
    while every.iter().any(|s| s.id == id) {
        id = format!("{base}_{n}");
        n += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_are_found_by_id_and_by_older_names() {
        let own: Vec<Species> = Vec::new();
        assert_eq!(builtin().len(), 31);
        for key in ["spruce", "Spruce", "big_oaks", "Big oaks", "Dead tree", "dead", "giant_sequoia", "Giant sequoia", "Tall spruces"] {
            assert!(find(&own, key).is_some(), "{key}");
        }
        assert_eq!(find(&own, "Dead tree").unwrap().id, "dead");
        assert_eq!(find(&own, "Big oaks").unwrap().recipe, Recipe::Pack(TreeKind::BigOak));
        assert!(find(&own, "none").is_none() && find(&own, "").is_none() && find(&own, "baobab").is_none());
        // Every id is unique.
        let ids: std::collections::HashSet<String> = builtin().into_iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 31);
    }

    #[test]
    fn a_species_edited_in_a_map_grows_its_trees_again_everywhere() {
        let mut reg = Registry::vanilla();
        // A layer of spruces from the species, and a mix with them.
        let spruce = find(&reg.species, "spruce").unwrap();
        let alone = install(&spruce, &mut reg);
        let oak = find(&reg.species, "oak").unwrap();
        let mixed = install_mix("Mixed wood", &[(spruce.clone(), 2), (oak, 1)], &mut reg);
        assert_ne!(alone, mixed);
        let before: Vec<ObjectDef> = reg.objects.clone();
        let made = grown_from(&reg, "spruce").len();
        assert_eq!(made, 4 * VARIANTS, "both layers' spruces, with their smaller ones");
        // Taller drooping spruces: saved in the map, every spruce grows
        // again.
        let Recipe::Grown(mut p) = spruce.recipe.clone() else { panic!() };
        p.gravity = 0.9;
        p.height += 6.0;
        assert_eq!(save(&mut reg, Species { recipe: Recipe::Grown(p.clone()), ..spruce.clone() }), made);
        for (k, (a, b)) in before.iter().zip(&reg.objects).enumerate() {
            let is_spruce = a.origin.as_ref().is_some_and(|o| o.species == "spruce");
            assert_eq!(a.blocks != b.blocks || a.size != b.size, is_spruce, "object {k} {}", a.name);
            assert_eq!(a.name, b.name);
        }
        // The map's spruce is the one every tool finds now, built-in no more.
        assert_eq!(find(&reg.species, "spruce").unwrap().recipe, Recipe::Grown(p));
        assert_eq!(all(&reg.species).len(), 31);
        // Installed again: the same layer.
        assert_eq!(install(&find(&reg.species, "Spruce").unwrap(), &mut reg), alone);
    }

    #[test]
    fn the_tree_pack_species_keep_the_packs_trees() {
        let s = find(&[], "Tall spruces").unwrap();
        let ours: Vec<Vec<u16>> = s.trees_and_sizes(1).into_iter().map(|d| d.blocks).collect();
        let pack: Vec<Vec<u16>> = TreeKind::TallSpruce.trees_and_sizes().into_iter().map(|d| d.blocks).collect();
        assert_eq!(ours, pack);
        // Grown again from their origin, the same trees.
        let again = s.trees_and_sizes(1);
        for d in &again {
            assert_eq!(s.grow(d.origin.as_ref().unwrap()).blocks, d.blocks, "{}", d.name);
        }
        assert_eq!(new_id(&[], "Big oaks"), "big_oaks_2");
        assert_eq!(new_id(&[], "My fir!"), "my_fir");
    }

    #[test]
    fn a_map_of_before_species_keeps_its_trees_and_layers() {
        // A registry saved by 1.5.0: a tree pack layer, a vegetation group
        // naming its tree by the pack's name, no species, no origins.
        let mut reg = Registry::vanilla();
        let layer = install(&find(&[], "big_oaks").unwrap(), &mut reg);
        let mut json = serde_json::to_value(&reg).unwrap();
        for o in json["objects"].as_array_mut().unwrap() {
            o.as_object_mut().unwrap().remove("origin");
        }
        assert!(json.get("species").is_none());
        let mut old: Registry = serde_json::from_value(json).unwrap();
        assert!(old.objects.iter().all(|o| o.origin.is_none()));
        // Found again by every tool rather than added twice.
        let n = (old.object_layers.len(), old.objects.len());
        assert_eq!(TreeKind::BigOak.install(&mut old), layer);
        assert_eq!(crate::treepack::install_mix("Big oaks", &[(TreeKind::BigOak, 1)], &mut old), layer);
        assert_eq!(n, (old.object_layers.len(), old.objects.len()));
        // A group of before, its tree by the pack's name.
        let group = crate::vegetation::find(&old, "Birch copse").unwrap();
        assert!(crate::vegetation::install(&group, &mut old).0.is_some());
        // Saved and read again with species, the same.
        old.species.push(Species { id: "my_fir".into(), name: "My fir".into(), recipe: Recipe::Grown(TreePreset::Spruce.params()) });
        let back: Registry = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(back, old);
    }

    /// The height of a tree over its foot.
    fn tall(d: &ObjectDef) -> u16 {
        d.size[1] - d.anchor[1]
    }

    #[test]
    fn new_maps_grow_game_trees_of_logs_and_leaves() {
        for p in TreePreset::ALL {
            let s = find(&[], preset_id(p)).unwrap();
            let Recipe::Grown(q) = &s.recipe else { panic!() };
            assert_eq!((q.scale, q.survival), (TreeScale::Game, true), "{}", s.name);
        }
        assert_eq!(Registry::vanilla().species_version, VERSION);
        // A species saved without the choice (of before) is grand.
        let mut json = serde_json::to_value(Species { id: "fir".into(), name: "Fir".into(), recipe: Recipe::Grown(TreePreset::Spruce.params()) }).unwrap();
        json["recipe"]["Grown"].as_object_mut().unwrap().remove("scale");
        let back: Species = serde_json::from_value(json).unwrap();
        assert_eq!(back.recipe.grown().unwrap().scale, TreeScale::Grand);
    }

    #[test]
    fn a_map_of_before_keeps_its_grand_trees() {
        // A registry of 1.5.0: no species version, no species; and one of a
        // build of 1.5.1 with a species of its own, saved before the choice.
        let mut json = serde_json::to_value(Registry::vanilla()).unwrap();
        json.as_object_mut().unwrap().remove("species_version");
        let mut old: Registry = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(old.species_version, 0);
        let origin = |id: &str| Origin { species: id.into(), variant: 0, scale: 1.3, shrink: 1.0, seed: 7 };
        assert!(migrate(&mut old));
        assert!(!migrate(&mut old));
        for p in TreePreset::BEFORE_1_5_2 {
            // As the generator grew them before 1.5.1, block for block.
            let s = find(&old.species, preset_id(p)).unwrap();
            let before = Species { id: preset_id(p).into(), name: p.name().into(), recipe: Recipe::Grown(p.params()) };
            assert_eq!(s, before, "{}", p.name());
            assert_eq!(s.grow(&origin(preset_id(p))), before.grow(&origin(preset_id(p))));
        }
        // Saved and read again: the same, not migrated twice.
        let back: Registry = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(back, old);
        // One edited of before keeps its own settings.
        let mut edited = TreePreset::Oak.params();
        edited.height = 31.0;
        json["species"] = serde_json::to_value(vec![Species { id: "oak".into(), name: "Oak".into(), recipe: Recipe::Grown(edited.clone()) }]).unwrap();
        json["species"][0]["recipe"]["Grown"].as_object_mut().unwrap().remove("scale");
        let mut old: Registry = serde_json::from_value(json).unwrap();
        migrate(&mut old);
        assert_eq!(find(&old.species, "oak").unwrap().recipe, Recipe::Grown(edited));
        assert_eq!(old.species.len(), TreePreset::BEFORE_1_5_2.len());
    }

    #[test]
    fn a_preset_rescales_both_ways() {
        for p in TreePreset::ALL {
            let mut game = p.params_at(TreeScale::Game);
            game.survival = false;
            game.wood = "cherry".into();
            let grand = rescale(&game, TreeScale::Grand);
            assert_eq!((grand.height, grand.survival, grand.wood.as_str()), (p.params().height, false, "cherry"));
            assert_eq!(rescale(&grand, TreeScale::Game), game);
        }
        // Settings of no preset: as much smaller as an oak.
        let mut own = TreePreset::Oak.params();
        own.height = 40.0;
        let game = rescale(&own, TreeScale::Game);
        assert_eq!(game.scale, TreeScale::Game);
        assert!(game.height < 15.0 && game.trunk == 1.0, "{game:?}");
    }

    #[test]
    fn a_script_makes_the_two_choices() {
        let s = find(&[], "oak@grand+detailed").unwrap();
        let p = s.recipe.clone().grown().unwrap();
        assert_eq!((p.scale, p.survival, s.id.as_str()), (TreeScale::Grand, false, "oak@grand+detailed"));
        assert_eq!(p.height, TreePreset::Oak.params().height);
        assert_eq!(find(&[], "Big oaks@grand").unwrap().recipe, Recipe::Pack(TreeKind::BigOak));
        assert!(find(&[], "oak@huge").is_none());
        let fallen = find(&[], "birch@game+fallen").unwrap().recipe.grown().unwrap();
        assert_eq!((fallen.form, fallen.scale), (crate::treegen::Form::Fallen, TreeScale::Game));
        // Saving the oak grows the script's grand oaks again too, grand.
        let mut reg = Registry::vanilla();
        let layer = install(&s, &mut reg);
        let before: Vec<u16> = reg.object_layer(layer).unwrap().objects.iter().map(|&(o, _)| tall(&reg.objects[o as usize])).collect();
        let mut oak = find(&[], "oak").unwrap();
        if let Recipe::Grown(p) = &mut oak.recipe {
            p.wood = "birch".into();
        }
        assert!(save(&mut reg, oak) > 0);
        let after: Vec<u16> = reg.object_layer(layer).unwrap().objects.iter().map(|&(o, _)| tall(&reg.objects[o as usize])).collect();
        assert_eq!(before, after);
        assert!(reg.objects.iter().any(|o| o.palette.iter().any(|b| b.contains("birch_log"))));
    }

    #[test]
    fn a_species_saved_grand_grows_grand_wherever_it_grows() {
        // Edited once in Grow trees: Populate and groups install it, the
        // Forest grows it, both from the map's species.
        let mut reg = Registry::vanilla();
        let game = tall(&find(&reg.species, "spruce").unwrap().grow(&Origin { species: "spruce".into(), variant: 0, scale: 1.0, shrink: 1.0, seed: 3 }));
        let mut s = find(&reg.species, "spruce").unwrap();
        s.recipe = Recipe::Grown(rescale(&s.recipe.clone().grown().unwrap(), TreeScale::Grand));
        save(&mut reg, s);
        let s = find(&reg.species, "spruce").unwrap();
        let layer = install(&s, &mut reg);
        let populate = reg.object_layer(layer).unwrap().objects.iter().map(|&(o, _)| tall(&reg.objects[o as usize])).max().unwrap();
        let forest = tall(&s.grow(&Origin { species: "spruce".into(), variant: 0, scale: 1.0, shrink: 1.0, seed: 3 }));
        assert!(game <= 12 && populate >= 24 && forest >= 24, "game {game}, populate {populate}, forest {forest}");
    }
}
