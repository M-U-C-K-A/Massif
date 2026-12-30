//! What a village is built of where it takes its materials from the ground
//! round it: a [`Palette`], what the village found, and the [`Materials`] of
//! each of its buildings, drawn from it.
//!
//! A pack says how its houses are made in blocks of its own: a plinth of
//! cobblestone, posts of dark oak, plaster between them, a roof of oak.
//! [`Materials::swap`] reads each as what it is to the house (rubble, bricks,
//! a post, an infill, a tile) and gives the block that stands for it here:
//! sandstone in the sand, birch in a birch wood. Its shape and its
//! properties stay (a stair is a stair, turned as it was); a block no rule
//! knows, a mod's among them, stays as its pack has it.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// A family of stone: what is quarried in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stone {
    /// The game's grey stone, the packs' own.
    Stone,
    /// Calcite and diorite: pale stone.
    Limestone,
    Sandstone,
    RedSandstone,
    Granite,
    Andesite,
    Tuff,
    Deepslate,
    /// Basalt and blackstone.
    Volcanic,
    /// Bricks of mud, where the land has clay or mud and no rock.
    Mud,
}

/// The blocks of a family of stone, by what a pack's stone is to a house;
/// each a full block, then what its stairs and slabs, and its walls, are
/// named by.
struct Cut {
    full: &'static str,
    /// `<shape>_stairs`, `<shape>_slab`.
    shape: &'static str,
    /// `<wall>_wall`.
    wall: &'static str,
}

const fn cut(full: &'static str, shape: &'static str, wall: &'static str) -> Cut {
    Cut { full, shape, wall }
}

impl Stone {
    pub const ALL: [Stone; 10] = [Stone::Stone, Stone::Limestone, Stone::Sandstone, Stone::RedSandstone, Stone::Granite, Stone::Andesite, Stone::Tuff, Stone::Deepslate, Stone::Volcanic, Stone::Mud];

    /// Its name, in English: the app translates it.
    pub fn name(self) -> &'static str {
        match self {
            Stone::Stone => "Stone",
            Stone::Limestone => "Limestone",
            Stone::Sandstone => "Sandstone",
            Stone::RedSandstone => "Red sandstone",
            Stone::Granite => "Granite",
            Stone::Andesite => "Andesite",
            Stone::Tuff => "Tuff",
            Stone::Deepslate => "Deepslate",
            Stone::Volcanic => "Basalt",
            Stone::Mud => "Mud brick",
        }
    }

    /// The stone found in block `state` of the land, if it is one: sand is
    /// sandstone a little deeper; a mod's rock is read by its name.
    pub fn of_block(state: &str) -> Option<Stone> {
        let id = state.split('[').next().unwrap_or(state);
        let name = id.rsplit(':').next().unwrap_or(id);
        if crate::registry::is_soil(state) && !name.contains("mud") {
            return None;
        }
        let has = |w: &str| name.contains(w);
        // (The longer names first: red sandstone is a sandstone.)
        Some(match name {
            _ if has("red_sand") => Stone::RedSandstone,
            _ if has("sandstone") || name == "sand" || name.ends_with("_sand") && !has("soul") => Stone::Sandstone,
            _ if has("limestone") || has("calcite") || has("diorite") || has("marble") || has("chalk") || has("dripstone") => Stone::Limestone,
            _ if has("granite") => Stone::Granite,
            _ if has("andesite") => Stone::Andesite,
            _ if has("tuff") => Stone::Tuff,
            _ if has("deepslate") || has("slate") || has("schist") => Stone::Deepslate,
            _ if has("basalt") || has("blackstone") => Stone::Volcanic,
            _ if name == "clay" || has("mud") || has("terracotta") => Stone::Mud,
            _ if (has("stone") || has("cobble")) && !has("glowstone") && !has("redstone") && !has("end_stone") => Stone::Stone,
            _ => return None,
        })
    }

    /// Stone laid as found: plinths, foundations, garden walls.
    fn rubble(self) -> Cut {
        match self {
            Stone::Stone => cut("cobblestone", "cobblestone", "cobblestone"),
            Stone::Limestone => cut("calcite", "diorite", "diorite"),
            Stone::Sandstone => cut("sandstone", "sandstone", "sandstone"),
            Stone::RedSandstone => cut("red_sandstone", "red_sandstone", "red_sandstone"),
            Stone::Granite => cut("granite", "granite", "granite"),
            Stone::Andesite => cut("andesite", "andesite", "andesite"),
            Stone::Tuff => cut("tuff", "tuff", "tuff"),
            Stone::Deepslate => cut("cobbled_deepslate", "cobbled_deepslate", "cobbled_deepslate"),
            Stone::Volcanic => cut("blackstone", "blackstone", "blackstone"),
            Stone::Mud => cut("packed_mud", "mud_brick", "mud_brick"),
        }
    }

    /// Stone squared: ground floors, churches, squares.
    fn bricks(self) -> Cut {
        match self {
            Stone::Stone => cut("stone_bricks", "stone_brick", "stone_brick"),
            // (Polished: a whole church of raw diorite is all speckles.)
            Stone::Limestone => cut("polished_diorite", "polished_diorite", "diorite"),
            Stone::Sandstone => cut("cut_sandstone", "sandstone", "sandstone"),
            Stone::RedSandstone => cut("cut_red_sandstone", "red_sandstone", "red_sandstone"),
            Stone::Granite => cut("polished_granite", "polished_granite", "granite"),
            Stone::Andesite => cut("polished_andesite", "polished_andesite", "andesite"),
            Stone::Tuff => cut("tuff_bricks", "tuff_brick", "tuff_brick"),
            Stone::Deepslate => cut("deepslate_bricks", "deepslate_brick", "deepslate_brick"),
            Stone::Volcanic => cut("polished_blackstone_bricks", "polished_blackstone_brick", "polished_blackstone_brick"),
            Stone::Mud => cut("mud_bricks", "mud_brick", "mud_brick"),
        }
    }

    /// Dressed stone: corners, frames of doors, floors.
    fn dressed(self) -> Cut {
        match self {
            Stone::Stone => cut("chiseled_stone_bricks", "stone_brick", "stone_brick"),
            Stone::Limestone => cut("calcite", "polished_diorite", "diorite"),
            Stone::Sandstone => cut("smooth_sandstone", "smooth_sandstone", "sandstone"),
            Stone::RedSandstone => cut("smooth_red_sandstone", "smooth_red_sandstone", "red_sandstone"),
            Stone::Tuff => cut("polished_tuff", "polished_tuff", "polished_tuff"),
            Stone::Deepslate => cut("polished_deepslate", "polished_deepslate", "polished_deepslate"),
            Stone::Volcanic => cut("polished_blackstone", "polished_blackstone", "polished_blackstone"),
            _ => self.bricks(),
        }
    }

    /// What roofs are laid with where no tree grows.
    fn tiles(self) -> Cut {
        match self {
            // Tiles of fired clay.
            Stone::Sandstone | Stone::RedSandstone | Stone::Mud => cut("bricks", "brick", "brick"),
            Stone::Volcanic => cut("polished_blackstone_bricks", "polished_blackstone_brick", "polished_blackstone_brick"),
            // Slates split from the rock.
            _ => cut("cobbled_deepslate", "cobbled_deepslate", "cobbled_deepslate"),
        }
    }

    /// What fills a wall of masonry between its posts.
    fn infill(self) -> &'static str {
        match self {
            Stone::Stone => "stone_bricks",
            Stone::Limestone => "calcite",
            Stone::Sandstone => "smooth_sandstone",
            Stone::RedSandstone => "smooth_red_sandstone",
            Stone::Mud => "mud_bricks",
            Stone::Granite => "granite",
            Stone::Andesite => "andesite",
            Stone::Tuff => "tuff_bricks",
            Stone::Deepslate => "deepslate_bricks",
            Stone::Volcanic => "polished_blackstone_bricks",
        }
    }

    /// The gravel of its roads: the pack's gravel, broken stone of the place.
    fn gravel(self) -> &'static [(&'static str, u32)] {
        match self {
            Stone::Stone | Stone::Andesite => &[("gravel", 12), ("andesite", 3), ("cobblestone", 1)],
            Stone::Limestone => &[("gravel", 12), ("andesite", 3), ("diorite", 1)],
            Stone::Sandstone => &[("packed_mud", 9), ("smooth_sandstone", 2), ("mud_bricks", 1)],
            Stone::RedSandstone => &[("packed_mud", 9), ("smooth_red_sandstone", 2), ("mud_bricks", 1)],
            Stone::Granite => &[("gravel", 7), ("granite", 4), ("coarse_dirt", 2)],
            Stone::Tuff | Stone::Deepslate => &[("gravel", 7), ("tuff", 4), ("cobbled_deepslate", 2)],
            Stone::Volcanic => &[("gravel", 8), ("blackstone", 3), ("smooth_basalt", 2)],
            Stone::Mud => &[("packed_mud", 7), ("dirt_path", 3), ("coarse_dirt", 2)],
        }
    }
}

/// The woods of the game a village may build with.
pub const WOODS: [&str; 9] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak"];

/// The wood of log `state`, if it is one: `minecraft:birch_log[axis=y]` is
/// birch, a mod's pine or fir spruce.
pub fn wood_of(state: &str) -> Option<&'static str> {
    let id = state.split('[').next().unwrap_or(state);
    let name = id.rsplit(':').next().unwrap_or(id).trim_start_matches("stripped_");
    let stem = name.strip_suffix("_log").or_else(|| name.strip_suffix("_wood"))?;
    if let Some(w) = WOODS.iter().find(|w| **w == stem) {
        return Some(w);
    }
    // (The mods' woods by the game's nearest.)
    Some(match stem {
        s if ["pine", "fir", "larch", "cedar", "redwood"].iter().any(|k| s.contains(k)) => "spruce",
        s if ["palm", "teak", "mahogany"].iter().any(|k| s.contains(k)) => "jungle",
        s if s.contains("birch") || s.contains("aspen") || s.contains("poplar") => "birch",
        _ => "oak",
    })
}

/// The wood that takes the place of a pack's dark oak (posts), spruce (beams
/// and eaves) and oak (roofs, boards), where `wood` grows. One of the three
/// stays darker than the others, so that a house keeps its lines.
fn woods(wood: &str) -> [&str; 3] {
    match wood {
        // Birch rots: its posts stay of oak.
        "birch" => ["dark_oak", "spruce", "birch"],
        "spruce" => ["spruce", "dark_oak", "spruce"],
        "dark_oak" => ["dark_oak", "spruce", "dark_oak"],
        "oak" => ["dark_oak", "spruce", "oak"],
        w => [w, "dark_oak", w],
    }
}

/// How a house's walls are filled between its posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Infill {
    /// Its pack's plaster.
    #[default]
    Plaster,
    /// Boards of the place's wood.
    Timber,
    /// The place's stone.
    Masonry,
}

/// What one building is made of.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Materials {
    /// None: its pack's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stone: Option<Stone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wood: Option<String>,
    pub infill: Infill,
    /// Its wooden roof laid in tiles instead: no tree grows near.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tiled: bool,
    /// The mod whose blocks it takes in place of the game's, where that mod
    /// has some (see [`crate::mod_profiles::Villages`]); none: the game's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modded: Option<String>,
}

impl Materials {
    /// Whether they change nothing.
    pub fn is_pack(&self) -> bool {
        *self == Materials::default()
    }

    /// Block `state` of a pack as this building has it.
    pub fn swap<'a>(&self, state: &'a str) -> Cow<'a, str> {
        let new = self.of_the_game(state);
        // (The packs' roofs of the poor are of oak, their floors of other
        // woods: a mod may have shingles or thatch for the first.)
        let modded = |m: &str| {
            let roof = ["planks", "stairs", "slab"].iter().any(|s| state.strip_prefix("minecraft:oak_").is_some_and(|n| n.split('[').next() == Some(s)));
            roof.then(|| crate::mod_profiles::in_village(m, &new.replacen(':', ":roof_", 1), false)).flatten().or_else(|| crate::mod_profiles::in_village(m, &new, false))
        };
        match self.modded.as_deref().and_then(modded) {
            Some(n) => Cow::Owned(n),
            None => new,
        }
    }

    fn of_the_game<'a>(&self, state: &'a str) -> Cow<'a, str> {
        let (id, props) = state.split_once('[').map_or((state, None), |(a, b)| (a, Some(b)));
        let Some(name) = id.strip_prefix("minecraft:") else { return Cow::Borrowed(state) };
        let new = self.wall(name).or_else(|| self.roof(name)).or_else(|| self.masonry(name)).or_else(|| self.timber(name));
        match new {
            Some(n) if n != name => Cow::Owned(match props {
                Some(p) => format!("minecraft:{n}[{p}"),
                None => format!("minecraft:{n}"),
            }),
            _ => Cow::Borrowed(state),
        }
    }

    fn wall(&self, name: &str) -> Option<String> {
        if !matches!(name, "calcite" | "white_terracotta") {
            return None;
        }
        match self.infill {
            Infill::Plaster => None,
            Infill::Timber => Some(format!("stripped_{}_wood", self.wood.as_deref()?)),
            Infill::Masonry => Some(self.stone?.infill().to_owned()),
        }
    }

    /// The roofs of oak where they are tiled.
    fn roof(&self, name: &str) -> Option<String> {
        if !self.tiled {
            return None;
        }
        let t = self.stone?.tiles();
        match name {
            "oak_planks" => Some(t.full.to_owned()),
            "oak_stairs" => Some(format!("{}_stairs", t.shape)),
            "oak_slab" => Some(format!("{}_slab", t.shape)),
            _ => None,
        }
    }

    fn masonry(&self, name: &str) -> Option<String> {
        let stone = self.stone?;
        // Slates and stone tiles of a rich roof: the place's own tiles in
        // the sand, slate elsewhere.
        if let Some(rest) = name.strip_prefix("deepslate_tile") {
            let t = stone.tiles();
            return match (stone, rest) {
                (Stone::Sandstone | Stone::RedSandstone | Stone::Mud, "s") => Some(t.full.to_owned()),
                (Stone::Sandstone | Stone::RedSandstone | Stone::Mud, r @ ("_stairs" | "_slab" | "_wall")) => Some(format!("{}{r}", t.shape)),
                _ => None,
            };
        }
        if stone == Stone::Stone {
            return None;
        }
        // (A keep of slate stands where the rock is as dark, not in chalk nor
        // in the sand.)
        if (name.contains("deepslate") || name.contains("blackstone")) && matches!(stone, Stone::Tuff | Stone::Deepslate | Stone::Volcanic) {
            return None;
        }
        let (stem, shape) = ["_stairs", "_slab", "_wall"].iter().find_map(|s| name.strip_suffix(s).map(|n| (n, *s))).unwrap_or((name, ""));
        let cut = match stem {
            "cobblestone" | "mossy_cobblestone" | "stone" | "andesite" | "cobbled_deepslate" | "deepslate" => stone.rubble(),
            "stone_bricks" | "stone_brick" | "mossy_stone_bricks" | "mossy_stone_brick" | "cracked_stone_bricks" | "deepslate_bricks" | "deepslate_brick" | "cracked_deepslate_bricks" | "cracked_deepslate_tiles" | "polished_blackstone_bricks" | "polished_blackstone_brick" | "cracked_polished_blackstone_bricks" => stone.bricks(),
            "chiseled_stone_bricks" | "polished_andesite" | "smooth_stone" | "polished_deepslate" | "chiseled_deepslate" => stone.dressed(),
            _ => return None,
        };
        Some(match shape {
            "" => cut.full.to_owned(),
            "_wall" => format!("{}_wall", cut.wall),
            s => format!("{}{s}", cut.shape),
        })
    }

    fn timber(&self, name: &str) -> Option<String> {
        let to = woods(self.wood.as_deref()?);
        let (stripped, stem) = name.strip_prefix("stripped_").map_or(("", name), |n| ("stripped_", n));
        // (Dark oak before oak: its name ends with the other's.)
        ["dark_oak", "spruce", "oak"].iter().zip(to).find_map(|(from, to)| {
            let part = stem.strip_prefix(from)?;
            matches!(part, "_log" | "_wood" | "_planks" | "_stairs" | "_slab" | "_fence" | "_fence_gate" | "_trapdoor" | "_door").then(|| format!("{stripped}{to}{part}"))
        })
    }
}

/// What a village found round it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    /// The stone nearest and most open to the sky; none: no rock near, its
    /// pack's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stone: Option<Stone>,
    /// The tree that grows most round it; none: its pack's woods.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wood: Option<String>,
    /// The shares of its houses whose walls are of boards, and of stone; the
    /// others are plastered.
    pub timber: f32,
    pub masonry: f32,
    /// Bare land, sand or rock with no tree near: roofs are tiled.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub treeless: bool,
    /// The larger village it takes its fashion from, if one is near.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fashion: Option<Box<Fashion>>,
}

/// A fashion passed on by a larger village.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fashion {
    /// The village it comes from.
    pub from: u32,
    /// The share of the houses that follow it.
    pub share: f32,
    pub palette: Palette,
}

/// A number from 0 to 1 drawn from `seed` for the building at `at`.
fn draw(seed: u64, at: [i32; 2], salt: u64) -> f32 {
    crate::compose::hash2(at[0], at[1], seed ^ salt) as f32 / u32::MAX as f32
}

impl Palette {
    /// The materials of the building whose lowest corner is at column `at`,
    /// in a village drawn by `seed`: the same each time. Its stone is always
    /// the place's (stone is heavy); its wood and its walls may follow the
    /// fashion of a larger village.
    pub fn building(&self, seed: u64, at: [i32; 2]) -> Materials {
        let of = match &self.fashion {
            Some(f) if draw(seed, at, 0xfa51) < f.share => &f.palette,
            _ => self,
        };
        let d = draw(seed, at, 0x1f11);
        let infill = if d < of.timber && of.wood.is_some() {
            Infill::Timber
        } else if d < of.timber + of.masonry && self.stone.is_some() {
            Infill::Masonry
        } else {
            Infill::Plaster
        };
        Materials { stone: self.stone, wood: of.wood.clone(), infill, tiled: of.treeless && self.stone.is_some(), modded: None }
    }

    /// The materials of what the village lays for all: its squares, its
    /// fences, its walls.
    pub fn common(&self) -> Materials {
        Materials { stone: self.stone, wood: self.wood.clone(), infill: Infill::Plaster, tiled: false, modded: None }
    }

    /// The blocks of a road for `blocks`, a pack's, with their weights: its
    /// gravel is the broken stone of the place, its paving the place's stone,
    /// its earth stays, with sand over it in the sand.
    ///
    /// It shows on the ground it crosses: sandstone would be lost in the
    /// sand, so what is paved there is of brick, and pale stone is laid
    /// among grey.
    pub fn road(&self, blocks: &[(String, u32)]) -> Vec<(String, u32)> {
        let sandy = matches!(self.stone, Some(Stone::Sandstone | Stone::RedSandstone));
        let common = Materials { stone: if sandy { Some(Stone::Mud) } else { self.stone }, ..self.common() };
        let mut out: Vec<(String, u32)> = Vec::new();
        let mut add = |b: String, w: u32| match out.iter_mut().find(|o| o.0 == b) {
            Some(o) => o.1 += w,
            None => out.push((b, w)),
        };
        // (Weights kept whole: each block's share of a mix times its sum.)
        let mix = self.stone.map(Stone::gravel).unwrap_or(&[]);
        let sum = mix.iter().map(|m| m.1).sum::<u32>().max(1);
        for (b, w) in blocks {
            match b.strip_prefix("minecraft:") {
                Some("gravel") if !mix.is_empty() => mix.iter().for_each(|(n, k)| add(format!("minecraft:{n}"), w * k)),
                Some("dirt_path" | "coarse_dirt") if matches!(self.stone, Some(Stone::Sandstone)) => add("minecraft:packed_mud".into(), w * sum),
                Some("dirt_path" | "coarse_dirt") if matches!(self.stone, Some(Stone::RedSandstone)) => add("minecraft:packed_mud".into(), w * sum),
                Some("cobblestone" | "andesite" | "mossy_cobblestone") if self.stone == Some(Stone::Limestone) => add("minecraft:andesite".into(), w * sum),
                _ => add(common.swap(b).into_owned(), w * sum),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(stone: Stone, wood: &str, infill: Infill) -> Materials {
        Materials { stone: Some(stone), wood: Some(wood.into()), infill, tiled: false, modded: None }
    }

    #[test]
    fn a_pack_s_blocks_take_the_place_s_materials() {
        let m = of(Stone::Sandstone, "acacia", Infill::Masonry);
        for (from, to) in [
            ("minecraft:cobblestone", "minecraft:sandstone"),
            ("minecraft:stone_brick_wall[up=true]", "minecraft:sandstone_wall[up=true]"),
            ("minecraft:cobblestone_stairs[facing=north,half=top]", "minecraft:sandstone_stairs[facing=north,half=top]"),
            ("minecraft:calcite", "minecraft:smooth_sandstone"),
            ("minecraft:stripped_dark_oak_log[axis=y]", "minecraft:stripped_acacia_log[axis=y]"),
            ("minecraft:oak_stairs[facing=east]", "minecraft:acacia_stairs[facing=east]"),
            ("minecraft:deepslate_tile_slab[type=bottom]", "minecraft:brick_slab[type=bottom]"),
            // What no rule knows stays: the furniture, the plants, a mod's.
            ("minecraft:lantern[hanging=true]", "minecraft:lantern[hanging=true]"),
            ("minecraft:oak_leaves[distance=1]", "minecraft:oak_leaves[distance=1]"),
            ("conquest:oak_beam", "conquest:oak_beam"),
        ] {
            assert_eq!(m.swap(from), to);
        }
        assert!(Materials::default().is_pack());
        assert_eq!(Materials::default().swap("minecraft:cobblestone"), "minecraft:cobblestone");
    }

    /// Every block a swap gives is one the game has, for every stone, wood
    /// and wall: a name made up shows as nothing.
    #[test]
    fn every_block_swapped_to_is_the_game_s() {
        let from = ["cobblestone", "cobblestone_stairs", "cobblestone_slab", "cobblestone_wall", "stone_bricks", "stone_brick_stairs", "stone_brick_slab", "stone_brick_wall", "chiseled_stone_bricks", "polished_andesite", "polished_andesite_slab", "calcite", "deepslate_tiles", "deepslate_tile_stairs", "deepslate_tile_slab", "oak_planks", "oak_stairs", "oak_slab", "spruce_stairs", "spruce_trapdoor", "dark_oak_log", "stripped_dark_oak_log"];
        let families: Vec<&str> = vec!["sandstone", "red_sandstone", "granite", "polished_granite", "andesite", "polished_andesite", "diorite", "polished_diorite", "tuff", "tuff_brick", "polished_tuff", "cobbled_deepslate", "deepslate_brick", "deepslate_tile", "polished_deepslate", "blackstone", "polished_blackstone", "polished_blackstone_brick", "mud_brick", "brick", "cobblestone", "stone_brick", "smooth_sandstone", "smooth_red_sandstone"];
        let full = ["sandstone", "cut_sandstone", "smooth_sandstone", "red_sandstone", "cut_red_sandstone", "smooth_red_sandstone", "calcite", "diorite", "polished_diorite", "granite", "polished_granite", "andesite", "polished_andesite", "tuff", "tuff_bricks", "polished_tuff", "cobbled_deepslate", "deepslate_bricks", "deepslate_tiles", "polished_deepslate", "blackstone", "polished_blackstone", "polished_blackstone_bricks", "packed_mud", "mud_bricks", "bricks", "cobblestone", "stone_bricks", "chiseled_stone_bricks"];
        // (The families with no wall of their own.)
        let no_wall = ["polished_granite", "polished_andesite", "polished_diorite", "smooth_sandstone", "smooth_red_sandstone"];
        for stone in Stone::ALL {
            for wood in WOODS {
                for infill in [Infill::Plaster, Infill::Timber, Infill::Masonry] {
                    for tiled in [false, true] {
                        let m = Materials { tiled, ..of(stone, wood, infill) };
                        for f in from {
                            let id = format!("minecraft:{f}");
                            let to = m.swap(&id).into_owned();
                            let n = to.trim_start_matches("minecraft:");
                            let timber = WOODS.iter().any(|w| ["_log", "_wood", "_planks", "_stairs", "_slab", "_trapdoor"].iter().any(|s| n.trim_start_matches("stripped_") == format!("{w}{s}")));
                            let shaped = ["_stairs", "_slab", "_wall"].iter().any(|s| n.strip_suffix(s).is_some_and(|k| families.contains(&k) && (*s != "_wall" || !no_wall.contains(&k))));
                            assert!(timber || shaped || full.contains(&n), "{stone:?} {wood}: {f} → {n}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn stone_and_wood_are_read_from_the_land_s_blocks() {
        for (b, s) in [("minecraft:sand", Some(Stone::Sandstone)), ("minecraft:red_sand", Some(Stone::RedSandstone)), ("minecraft:stone", Some(Stone::Stone)), ("minecraft:calcite", Some(Stone::Limestone)), ("minecraft:grass_block[snowy=false]", None), ("minecraft:dirt", None), ("minecraft:snow_block", None), ("minecraft:soul_sand", None), ("conquest:limestone", Some(Stone::Limestone)), ("minecraft:mud", Some(Stone::Mud)), ("minecraft:smooth_basalt", Some(Stone::Volcanic))] {
            assert_eq!(Stone::of_block(b), s, "{b}");
        }
        assert_eq!(wood_of("minecraft:dark_oak_log[axis=y]"), Some("dark_oak"));
        assert_eq!(wood_of("minecraft:birch_leaves"), None);
        assert_eq!(wood_of("conquest:scots_pine_log"), Some("spruce"));
    }

    #[test]
    fn a_village_s_houses_differ_by_their_shares_and_stay_the_same() {
        let big = Palette { stone: Some(Stone::Granite), wood: Some("spruce".into()), timber: 1.0, ..Palette::default() };
        let p = Palette { stone: Some(Stone::Limestone), wood: Some("birch".into()), timber: 0.5, masonry: 0.2, treeless: false, fashion: Some(Box::new(Fashion { from: 3, share: 0.4, palette: big })) };
        let all: Vec<Materials> = (0..1000).map(|k| p.building(7, [k * 13, k * 29 - 400])).collect();
        let share = |f: &dyn Fn(&Materials) -> bool| all.iter().filter(|m| f(m)).count() as f32 / 1000.0;
        assert!((share(&|m| m.wood.as_deref() == Some("spruce")) - 0.4).abs() < 0.06);
        // (Four in ten all of boards, the others by half.)
        assert!((share(&|m| m.infill == Infill::Timber) - 0.7).abs() < 0.06);
        assert!(all.iter().all(|m| m.stone == Some(Stone::Limestone)), "stone is not carried from afar");
        assert_eq!(all[5], p.building(7, [65, -255]));
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Palette>(&json).unwrap(), p);
    }

    #[test]
    fn a_road_s_gravel_is_the_place_s_broken_stone() {
        let blocks = vec![("minecraft:gravel".to_owned(), 14), ("minecraft:andesite".to_owned(), 1)];
        let sand = Palette { stone: Some(Stone::Sandstone), ..Palette::default() }.road(&blocks);
        assert!(sand.iter().all(|b| !b.0.contains("gravel") && !b.0.contains("andesite")), "{sand:?}");
        let none = Palette::default().road(&blocks);
        assert_eq!(none, blocks);
    }

    /// A mod's blocks keep the way the game's are set, turned or not, and
    /// what it has no block for stays.
    #[test]
    fn a_mods_blocks_are_set_as_the_games() {
        let m = Materials { modded: Some("conquest".into()), ..Default::default() };
        for (from, to) in [
            ("minecraft:oak_stairs[facing=east,half=top,shape=inner_left,waterlogged=false]", "conquest:brown_thatch_stairs[facing=east,half=top,shape=inner_left,waterlogged=false]"),
            ("minecraft:deepslate_tile_slab[type=top]", "conquest:dark_slate_roof_tiles_slab[layer=3,type=top,waterlogged=false]"),
            ("minecraft:cobblestone_slab[type=bottom,waterlogged=true]", "conquest:light_limestone_cobble_slab[layers=4,type=bottom,waterlogged=true]"),
            ("minecraft:stone_brick_slab[type=double,waterlogged=false]", "conquest:light_limestone_brick"),
            ("minecraft:cobblestone_wall[east=tall,north=none,south=low,up=false,waterlogged=false,west=none]", "conquest:light_limestone_cobble_wall[east=true,north=false,south=low,up=false,waterlogged=false,west=false]"),
            ("minecraft:spruce_log[axis=x]", "conquest:alder_wood_beam[axis=x]"),
            ("minecraft:calcite", "conquest:white_plaster"),
        ] {
            assert_eq!(m.swap(from), to);
            for t in 0..4 {
                let turned = crate::objects::transform_state(from, t, false);
                assert_eq!(m.swap(&turned), crate::objects::transform_state(to, t, false), "{from} turned {t}");
            }
        }
        for stays in ["minecraft:oak_door[half=lower]", "minecraft:chest[facing=north]", "minecraft:red_bed[part=head]", "minecraft:lantern[hanging=true]", "minecraft:oak_fence[east=true]", "conquest:old_bricks"] {
            assert_eq!(m.swap(stays), stays);
        }
        let stone = Materials { stone: Some(Stone::Sandstone), ..m };
        assert_eq!(stone.swap("minecraft:cobblestone"), "conquest:sandstone_brick", "the place's stone first");
    }
}
