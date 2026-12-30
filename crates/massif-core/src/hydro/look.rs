//! The looks of the rivers laid by hand: what their bed and their banks are
//! painted with, what grows in them and beside them, their rocks.

use super::tool::Paint;
use crate::registry::Registry;

/// Blocks, each with how often it comes. `a|b`: `b` where the map's
/// version has no `a`; nothing after the last bar: none, then.
pub type Mix = &'static [(&'static str, u16)];

/// See the module.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub id: &'static str,
    pub name: &'static str,
    /// The terrains of its bed where the water runs, of its shallows, of
    /// its still water, of its rock, of the banks it cuts: of the map's, or
    /// of [`crate::packs::MATERIAL_MIXES`]. The first two are its beaches
    /// too.
    pub bed: &'static str,
    pub shallows: &'static str,
    pub still: &'static str,
    pub rock: &'static str,
    pub cut: &'static str,
    /// Blocks its beaches are wider by.
    pub beach: f32,
    /// How much of its depth it has, and how wide a floor its valley.
    pub deep: f32,
    pub valley: f32,
    /// A canal: see [`super::Style::built`].
    pub built: bool,
    /// What grows on its bed: at one block of water, and deeper.
    pub shallow_plants: Mix,
    pub deep_plants: Mix,
    /// What floats where it is still.
    pub floating: Mix,
    /// What stands at the very edge of the water, and how high at most.
    pub edge: Mix,
    /// All along it rather than inside its bends.
    pub reedy: bool,
    /// What grows on its banks.
    pub plants: Mix,
    /// Bushes: blocks of leaves.
    pub bushes: Mix,
    /// Its rocks, and how many lie in the water rather than beside it.
    pub rocks: Mix,
    pub rocks_in: f32,
    /// How many of each beside those of the other looks.
    pub green: f32,
    pub stony: f32,
    /// Ice along its banks.
    pub ice: bool,
    /// How many islands it has by itself.
    pub islands: f32,
}

const PLAIN: Look = Look {
    id: "",
    name: "",
    bed: "Gravel",
    shallows: "Sand",
    still: "Clay",
    rock: "Stone",
    cut: "Coarse Dirt",
    beach: 0.0,
    deep: 1.0,
    valley: 0.3,
    built: false,
    shallow_plants: &[],
    deep_plants: &[],
    floating: &[],
    edge: &[],
    reedy: false,
    plants: &[],
    bushes: &[],
    rocks: &[],
    rocks_in: 0.4,
    green: 1.0,
    stony: 1.0,
    ice: false,
    islands: 0.0,
};

const SEAGRASS: Mix = &[("seagrass", 1)];
const DEEP_GRASS: Mix = &[("seagrass", 3), ("tall_seagrass", 2)];

static LOOKS: [Look; 8] = [
    Look {
        id: "meadow",
        name: tn("Meadow"),
        bed: "Sand and gravel",
        shallow_plants: SEAGRASS,
        deep_plants: DEEP_GRASS,
        floating: &[("lily_pad", 1)],
        edge: &[("sugar_cane", 1)],
        plants: &[("short_grass", 14), ("tall_grass", 5), ("oxeye_daisy", 2), ("cornflower", 2), ("poppy", 1), ("dandelion", 2), ("azure_bluet", 2)],
        bushes: &[("oak_leaves", 3), ("flowering_azalea_leaves", 1)],
        rocks: &[("stone", 4), ("andesite", 3), ("mossy_cobblestone", 2)],
        stony: 0.6,
        ..PLAIN
    },
    Look {
        id: "forest",
        name: tn("Forest"),
        bed: "Gravel mix",
        shallows: "Coarse dirt mix",
        still: "Mud",
        rock: "Mossy rock",
        cut: "Mixed dirt",
        beach: 1.0,
        shallow_plants: SEAGRASS,
        deep_plants: DEEP_GRASS,
        floating: &[("lily_pad", 1)],
        plants: &[("fern", 10), ("large_fern", 5), ("short_grass", 6), ("moss_carpet", 5), ("lily_of_the_valley", 1), ("bush|fern", 2)],
        bushes: &[("oak_leaves", 2), ("spruce_leaves", 2), ("azalea_leaves", 1)],
        rocks: &[("mossy_cobblestone", 5), ("cobblestone", 2), ("stone", 2), ("moss_block", 2)],
        green: 1.25,
        ..PLAIN
    },
    Look {
        id: "torrent",
        name: tn("Mountain torrent"),
        bed: "Gravel mix",
        shallows: "Alpine scree",
        still: "Gravel mix",
        rock: "Rocky ground",
        cut: "Alpine scree",
        beach: 2.6,
        deep: 0.8,
        valley: 0.1,
        plants: &[("short_grass", 6), ("fern", 3), ("azure_bluet", 1)],
        bushes: &[("spruce_leaves", 1)],
        rocks: &[("stone", 5), ("andesite", 4), ("cobblestone", 2), ("tuff", 1)],
        rocks_in: 0.75,
        green: 0.35,
        stony: 2.6,
        ..PLAIN
    },
    Look {
        id: "gravel",
        name: tn("Gravel bars"),
        bed: "Gravel mix",
        shallows: "Gravel",
        still: "Sand and gravel",
        rock: "Stone",
        beach: 5.5,
        deep: 0.75,
        valley: 0.7,
        shallow_plants: SEAGRASS,
        plants: &[("short_grass", 8), ("tall_grass", 2), ("dead_bush", 1)],
        bushes: &[("oak_leaves", 1)],
        rocks: &[("stone", 4), ("diorite", 1), ("andesite", 4)],
        rocks_in: 0.3,
        green: 0.5,
        stony: 0.8,
        islands: 0.6,
        ..PLAIN
    },
    Look {
        id: "marsh",
        name: tn("Marsh"),
        bed: "Mud",
        shallows: "Mud",
        still: "Mud",
        rock: "Mossy rock",
        cut: "Swamp mud",
        beach: 3.4,
        deep: 0.7,
        valley: 1.0,
        shallow_plants: SEAGRASS,
        deep_plants: DEEP_GRASS,
        floating: &[("lily_pad", 1)],
        reedy: true,
        edge: &[("sugar_cane", 1)],
        plants: &[("short_grass", 10), ("tall_grass", 6), ("fern", 4), ("blue_orchid", 3), ("moss_carpet", 3), ("firefly_bush|fern", 2)],
        bushes: &[("mangrove_leaves|oak_leaves", 1), ("oak_leaves", 2)],
        rocks: &[("mossy_cobblestone", 3), ("moss_block", 2), ("mud_bricks|dirt", 1)],
        green: 1.7,
        stony: 0.3,
        islands: 0.5,
        ..PLAIN
    },
    Look {
        id: "oasis",
        name: tn("Desert oasis"),
        bed: "Sand",
        shallows: "Lush grass",
        still: "Clay",
        rock: "Sandstone",
        cut: "Lush grass",
        beach: 4.5,
        valley: 0.5,
        shallow_plants: SEAGRASS,
        deep_plants: DEEP_GRASS,
        floating: &[("lily_pad", 1)],
        edge: &[("sugar_cane", 1)],
        plants: &[("short_grass", 10), ("tall_grass", 6), ("fern", 4), ("short_dry_grass|short_grass", 3)],
        bushes: &[("jungle_leaves", 3), ("acacia_leaves", 1)],
        rocks: &[("sandstone", 4), ("smooth_sandstone", 2)],
        green: 1.5,
        stony: 0.4,
        ..PLAIN
    },
    Look {
        id: "snow",
        name: tn("Snow"),
        bed: "Gravel mix",
        shallows: "Snowy rock",
        still: "Gravel",
        rock: "Stone",
        cut: "Snowy rock",
        plants: &[("fern", 2), ("short_grass", 1), ("sweet_berry_bush[age=3]", 1)],
        bushes: &[("spruce_leaves", 1)],
        rocks: &[("stone", 4), ("packed_ice", 2), ("andesite", 3)],
        green: 0.35,
        ice: true,
        ..PLAIN
    },
    Look {
        id: "canal",
        name: tn("Stone canal"),
        bed: "Stone bricks",
        shallows: "Stone bricks",
        still: "Stone bricks",
        rock: "Stone bricks",
        cut: "Stone bricks",
        valley: 0.0,
        built: true,
        floating: &[("lily_pad", 1)],
        green: 0.4,
        stony: 0.0,
        ..PLAIN
    },
];

/// (A name the interface translates.)
const fn tn(name: &'static str) -> &'static str {
    name
}

/// The looks, in the order they are shown.
pub fn looks() -> &'static [Look] {
    &LOOKS
}

/// The look `id`, or the first.
pub fn look(id: &str) -> &'static Look {
    LOOKS.iter().find(|l| l.id == id).unwrap_or(&LOOKS[0])
}

impl Look {
    /// What its ground is painted with in a map of `reg`, the mixes it
    /// names added to the map if need be.
    pub fn paint(&self, reg: &mut Registry, biome: bool) -> Paint {
        let mut named = |name: &str| reg.terrain_by_name(name).or_else(|| crate::packs::MATERIAL_MIXES.iter().find(|m| m.name == name).map(|m| m.install(reg))).map(|t| t.0);
        let soils = [None, named(self.bed), named(self.shallows), named(self.still), named(self.rock), named(self.cut)];
        let id = |b: &str| biome.then(|| reg.biome_by_id(b)).flatten().map(|b| b.0);
        Paint { soils, biome: id(if self.ice { "minecraft:frozen_river" } else { "minecraft:river" }), frozen: id("minecraft:frozen_river"), water: true, snow: snow(reg) }
    }

    /// The names of the terrains it is painted with.
    pub fn terrains(&self) -> [&'static str; 5] {
        [self.bed, self.shallows, self.still, self.rock, self.cut]
    }
}

/// The covers of `reg` that are snow, and whether they freeze water.
fn snow(reg: &Registry) -> Vec<(u16, bool)> {
    (1u16..).zip(&reg.covers).filter(|(_, c)| !c.removed && (c.frost || !c.plants.is_empty() && c.plants.iter().all(|p| p.0.starts_with("minecraft:snow[") || p.0 == "minecraft:snow"))).map(|(n, c)| (n, c.frost)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_has_its_terrains() {
        let mut reg = Registry::vanilla();
        for l in looks() {
            let p = l.paint(&mut reg, true);
            assert!(p.soils[1..].iter().all(Option::is_some), "{}: {:?} {:?}", l.id, l.terrains(), p.soils);
            assert!(p.biome.is_some() && std::ptr::eq(look(l.id), l));
        }
        let n = reg.terrains.len();
        look("marsh").paint(&mut reg, true);
        assert_eq!(reg.terrains.len(), n, "each added once");
    }
}
