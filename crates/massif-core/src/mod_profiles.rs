//! What Massif knows of block mods beyond what their jars say, as data:
//! the profiles of `assets/mods/<namespace>/`, bundled when Massif is built
//! (see `assets/mods/README.md`). No mod is known in code: a profile only
//! comes into play once its mod's blocks are read, through the same paths
//! as any mod's.

use crate::materials::Palette;
use serde::Deserialize;
use std::sync::OnceLock;

/// A block mod's profile.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ModProfile {
    /// The mod's name, as players know it.
    pub name: String,
    /// The namespace of its blocks (`conquest` of `conquest:old_bricks`).
    pub namespace: String,
    /// The version of the game the mod is made for, when it is made for
    /// one.
    #[serde(default)]
    pub minecraft: Option<String>,
    /// The biome each of its blocks calls for, by block id
    /// (`regions_unexplored:peat_mud` → `regions_unexplored:bayou`): a
    /// terrain made of that block takes that biome where the biome is left
    /// on automatic (Auto biome, the export).
    #[serde(default)]
    pub biomes: std::collections::BTreeMap<String, String>,
    /// Its partial blocks for Smooth terrain: the suffixes of each shape's
    /// blocks and the shapes its blocks may use by default (see
    /// [`crate::shapes`]).
    #[serde(default)]
    pub smooth: Option<crate::shapes::SmoothProfile>,
    /// What villages are built of with its blocks, in place of the game's.
    #[serde(default)]
    pub villages: Option<Villages>,
    /// A palette of its blocks, offered once the mod is read.
    #[serde(skip)]
    pub palette: Option<Palette>,
}

/// The mod's blocks a village takes in place of the game's, each by the
/// game's block without its namespace (`stone_bricks`). The mod's is written
/// without its own either, as it is set: `[axis]` keeps the axis, a slab has
/// what makes it half a block high and, after a `|`, the block a double one
/// is (`yellow_thatch_slab[layers=4]|yellow_thatch`). `roof_oak_stairs` is
/// the block on a wooden roof, where it differs. What is not listed
/// stays the game's.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Villages {
    /// In its buildings.
    pub buildings: std::collections::BTreeMap<String, String>,
    /// In its roads, its squares and what stands beside them, where it is
    /// not as in its buildings.
    pub roads: std::collections::BTreeMap<String, String>,
}

impl Villages {
    /// Block `state` of the game as the mod `namespace` has it, in a
    /// building or in a road; none where it stays.
    pub fn of(&self, namespace: &str, state: &str, road: bool) -> Option<String> {
        let (name, props) = state.strip_prefix("minecraft:")?.split_once('[').map_or((state.strip_prefix("minecraft:")?, ""), |(a, b)| (a, b.trim_end_matches(']')));
        let to = self.roads.get(name).filter(|_| road).or_else(|| self.buildings.get(name))?;
        let prop = |k: &str| props.split(',').find_map(|p| p.split_once('=').filter(|p| p.0 == k).map(|p| p.1));
        let (to, double) = to.split_once('|').map_or((to.as_str(), None), |(a, b)| (a, Some(b)));
        let (block, with) = to.split_once('[').map_or((to, ""), |(a, b)| (a, b.trim_end_matches(']')));
        let mut out: Vec<String> = Vec::new();
        let keep = |k: &str, or: &str| format!("{k}={}", prop(k).unwrap_or(or));
        if block.ends_with("_slab") {
            if prop("type") == Some("double") {
                return Some(format!("{namespace}:{}", double?));
            }
            out.push(keep("type", "bottom"));
            out.push(keep("waterlogged", "false"));
            out.push(with.to_owned());
        } else if block.ends_with("_stairs") {
            out.push(keep("facing", "north"));
            out.push(keep("half", "bottom"));
            out.push(keep("shape", "straight"));
            out.push(keep("waterlogged", "false"));
        } else if block.ends_with("_wall") {
            // (Its walls' sides are none, low or tall by other names.)
            for side in ["east", "north", "south", "west"] {
                out.push(format!("{side}={}", match prop(side) { Some("low") => "low", Some("tall") => "true", _ => "false" }));
            }
            out.push(keep("up", "true"));
            out.push(keep("waterlogged", "false"));
        } else if with == "axis" {
            out.push(keep("axis", "y"));
        }
        out.sort();
        Some(if out.is_empty() { format!("{namespace}:{block}") } else { format!("{namespace}:{block}[{}]", out.join(",")) })
    }

    /// The mod's blocks it names, by id.
    pub fn ids<'a>(&'a self, namespace: &'a str) -> impl Iterator<Item = String> + 'a {
        self.buildings.values().chain(self.roads.values()).flat_map(|v| v.split('|')).map(move |b| format!("{namespace}:{}", b.split('[').next().unwrap_or(b)))
    }
}

/// The bundled files: (profile.json, palette.json), one per mod.
const FILES: &[(&str, Option<&str>)] = include!(concat!(env!("OUT_DIR"), "/mod_profiles.rs"));

/// Every bundled profile, by namespace.
pub fn all() -> &'static [ModProfile] {
    static ALL: OnceLock<Vec<ModProfile>> = OnceLock::new();
    ALL.get_or_init(|| {
        FILES
            .iter()
            .map(|(profile, palette)| {
                let mut p: ModProfile = serde_json::from_str(profile).expect("a mod's profile.json");
                p.palette = palette.map(|text| serde_json::from_str(text).expect("a mod's palette.json"));
                p
            })
            .collect()
    })
}

/// Block `state` of the game as a village built with the blocks of mod
/// `namespace` has it, in a building or in a road; none where it stays.
pub fn in_village(namespace: &str, state: &str, road: bool) -> Option<String> {
    of(namespace)?.villages.as_ref()?.of(namespace, state, road)
}

/// The profile of the mod whose blocks are in `namespace`.
pub fn of(namespace: &str) -> Option<&'static ModProfile> {
    all().iter().find(|p| p.namespace == namespace)
}

/// The biome a mod's profile gives a block (by its id, without
/// properties), if any.
pub fn biome_of_block(block: &str) -> Option<&'static str> {
    let id = block.split('[').next().unwrap_or(block);
    of(id.split(':').next()?)?.biomes.get(id).map(String::as_str)
}

/// The palettes of the mods whose blocks are read (`read`: their
/// namespaces): each mod's, when its profile has one and every block it
/// uses is of a mod read.
pub fn palettes_of(read: &[&str]) -> Vec<Palette> {
    all().iter().filter_map(|p| p.palette.as_ref()).filter(|p| p.namespaces().iter().all(|ns| read.contains(ns))).cloned().collect()
}

/// The version of the game a palette's blocks are for: the one the
/// profile of a mod it uses names, if any.
pub fn minecraft_of(palette: &Palette) -> Option<&'static str> {
    palette.namespaces().iter().find_map(|ns| of(ns)?.minecraft.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_read() {
        assert!(!all().is_empty());
        let mut seen = Vec::new();
        for p in all() {
            assert!(!p.name.is_empty() && !p.namespace.is_empty() && p.namespace != "minecraft", "{p:?}");
            assert!(!seen.contains(&&p.namespace), "{} twice", p.namespace);
            seen.push(&p.namespace);
            for (block, biome) in &p.biomes {
                assert!(block.starts_with(&format!("{}:", p.namespace)), "{}: {block} is not of its blocks", p.name);
                assert_eq!(crate::registry::check_biome_id(biome), Ok(()), "{biome}");
                assert_eq!(biome_of_block(block), Some(biome.as_str()));
            }
            if let Some(palette) = &p.palette {
                assert_eq!(palette.namespaces(), [p.namespace.as_str()], "{}: its palette is of its own blocks", p.name);
                assert!(!palette.is_vanilla());
                assert_eq!(minecraft_of(palette), p.minecraft.as_deref());
                assert_eq!(palettes_of(&[]), Vec::<Palette>::new(), "nothing offered while no mod is read");
                assert!(palettes_of(&[&p.namespace]).contains(palette));
            }
        }
        assert_eq!(minecraft_of(&Palette::vanilla()), None);
    }
}
