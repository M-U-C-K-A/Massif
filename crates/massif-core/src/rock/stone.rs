//! Ready-made rocks for [`RockShape`](super::RockShape)s: their beds, and
//! the terrains those are made of, added to a map's registry.

use super::{Bed, Beds};
use crate::registry::{Mix, Registry, Stratum, TerrainDef, TerrainId};

/// The terrain of a bed: `blocks` by weight, in small patches, as deep as it
/// goes. The one already there by that name is used.
fn bed_terrain(reg: &mut Registry, name: &str, color: [u8; 3], blocks: &[(&str, u16)]) -> TerrainId {
    if let Some(t) = reg.terrain_by_name(name) {
        return t;
    }
    let blocks: Vec<_> = blocks.iter().map(|&(b, w)| (reg.intern_block(b, color), w)).collect();
    let mix = if blocks.len() > 1 { Mix::Patches { size: 3.0 } } else { Mix::Grain };
    reg.terrains.push(TerrainDef { name: name.into(), group: "Rock beds".into(), color, strata: vec![Stratum { blocks, depth: (512, 512), mix }], submerged_top: None, biome_hint: None });
    TerrainId((reg.terrains.len() - 1) as u16)
}

/// A rock: its beds, what its scree is made of, and its streaks.
#[derive(Debug, Clone, PartialEq)]
pub struct Stone {
    pub beds: Beds,
    pub scree: TerrainId,
    pub streaks: TerrainId,
}

impl Stone {
    /// The red sandstone of arches and fins: thick beds of close shades,
    /// thin soft partings between them.
    pub fn red_sandstone(reg: &mut Registry) -> Self {
        let massive = bed_terrain(reg, "Red sandstone, massive", [181, 97, 31], &[("minecraft:smooth_red_sandstone", 7), ("minecraft:red_sandstone", 1)]);
        let dull = bed_terrain(reg, "Red sandstone, dull", [152, 94, 67], &[("minecraft:terracotta", 1)]);
        let orange = bed_terrain(reg, "Red sandstone, orange", [162, 84, 38], &[("minecraft:orange_terracotta", 1)]);
        let parting = bed_terrain(reg, "Red sandstone, parting", [77, 51, 36], &[("minecraft:brown_terracotta", 1)]);
        let pale = bed_terrain(reg, "Red sandstone, pale", [209, 178, 161], &[("minecraft:white_terracotta", 1)]);
        let scree = bed_terrain(reg, "Red sandstone, scree", [180, 95, 34], &[("minecraft:red_sand", 6), ("minecraft:red_sandstone", 2), ("minecraft:orange_terracotta", 1)]);
        let bed = |terrain, a, b, hard| Bed { terrain, thick: (a, b), hard };
        Stone {
            beds: Beds {
                beds: vec![bed(massive, 7.0, 11.0, 0.95), bed(parting, 1.0, 1.5, 0.2), bed(orange, 4.0, 6.0, 0.7), bed(pale, 1.0, 2.0, 0.9), bed(massive, 4.0, 7.0, 0.85), bed(dull, 3.0, 4.0, 0.05), bed(massive, 8.0, 12.0, 1.0), bed(orange, 3.0, 5.0, 0.5)],
                dip: [0.06, 0.03],
                waver: 1.0,
                round: 0.8,
                from: None,
                seed: None,
            },
            scree,
            streaks: dull,
        }
    }

    /// Grey limestone: thick beds, a paler one here and there, dark partings,
    /// scree of broken stone and gravel. Its streaks are damp and dark.
    pub fn grey_limestone(reg: &mut Registry) -> Self {
        let massive = bed_terrain(reg, "Grey limestone, massive", [125, 125, 125], &[("minecraft:stone", 6), ("minecraft:andesite", 1)]);
        let rough = bed_terrain(reg, "Grey limestone, rough", [130, 130, 128], &[("minecraft:andesite", 4), ("minecraft:stone", 2)]);
        let dull = bed_terrain(reg, "Grey limestone, dull", [108, 109, 102], &[("minecraft:tuff", 1)]);
        let parting = bed_terrain(reg, "Grey limestone, parting", [80, 80, 82], &[("minecraft:deepslate", 1)]);
        let pale = bed_terrain(reg, "Grey limestone, pale", [188, 188, 188], &[("minecraft:diorite", 3), ("minecraft:calcite", 1)]);
        let scree = bed_terrain(reg, "Grey limestone, scree", [128, 126, 122], &[("minecraft:gravel", 4), ("minecraft:cobblestone", 3), ("minecraft:stone", 2), ("minecraft:mossy_cobblestone", 1)]);
        let bed = |terrain, a, b, hard| Bed { terrain, thick: (a, b), hard };
        Stone {
            beds: Beds {
                beds: vec![bed(massive, 7.0, 11.0, 0.95), bed(parting, 1.0, 1.5, 0.2), bed(rough, 4.0, 6.0, 0.7), bed(massive, 5.0, 8.0, 0.9), bed(dull, 2.0, 4.0, 0.1), bed(massive, 7.0, 11.0, 1.0), bed(pale, 1.0, 2.0, 0.85), bed(rough, 3.0, 5.0, 0.5)],
                dip: [0.09, -0.04],
                waver: 1.4,
                round: 0.8,
                from: None,
                seed: None,
            },
            scree,
            streaks: dull,
        }
    }

    /// What hangs from the roofs of a cave in limestone.
    pub fn dripstone(reg: &mut Registry) -> TerrainId {
        bed_terrain(reg, "Dripstone", [134, 107, 92], &[("minecraft:dripstone_block", 1)])
    }

    /// The banded silt and limestone of badlands, whose hoodoos keep a hard
    /// pale cap at `cap` blocks up.
    pub fn badlands(reg: &mut Registry, cap: f32) -> Self {
        let silt = bed_terrain(reg, "Badlands, orange silt", [162, 84, 38], &[("minecraft:orange_terracotta", 1)]);
        let red = bed_terrain(reg, "Badlands, red silt", [152, 94, 67], &[("minecraft:terracotta", 3), ("minecraft:orange_terracotta", 1)]);
        let lime = bed_terrain(reg, "Badlands, limestone", [209, 178, 161], &[("minecraft:white_terracotta", 1)]);
        let bright = bed_terrain(reg, "Badlands, bright silt", [181, 97, 31], &[("minecraft:smooth_red_sandstone", 1)]);
        let scree = bed_terrain(reg, "Badlands, scree", [175, 98, 50], &[("minecraft:red_sand", 4), ("minecraft:orange_terracotta", 3), ("minecraft:terracotta", 1)]);
        let bed = |terrain, a: f32, b: f32, hard| Bed { terrain, thick: (a, b), hard };
        // From the foot up: silts, banded, then the cap that shelters them.
        let k = cap / 47.0;
        let mut beds: Vec<Bed> = [(silt, 6.0, 0.45), (red, 3.0, 0.1), (bright, 2.0, 0.95), (silt, 5.0, 0.5), (red, 2.0, 0.05), (bright, 3.0, 1.0), (red, 4.0, 0.3), (silt, 3.0, 0.65), (bright, 2.0, 1.0), (red, 3.0, 0.1), (silt, 6.0, 0.55), (lime, 2.0, 0.95), (silt, 3.0, 0.3), (red, 3.0, 0.05)]
            .iter()
            .map(|&(t, w, hard)| bed(t, w * k, w * k, hard))
            .collect();
        // (The cap: a slab, a seam, a slab; what is over it was worn away
        // long ago, and is as hard so that taller shapes keep a top.)
        beds.extend([bed(lime, 3.0 * k, 3.0 * k, 0.9), bed(bright, 1.5 * k, 1.5 * k, 0.5), bed(lime, 4.0 * k, 4.0 * k, 1.0), bed(silt, 60.0, 60.0, 0.6)]);
        Stone { beds: Beds { beds, dip: [0.03, -0.02], waver: 0.6, round: 2.2, from: None, seed: None }, scree, streaks: red }
    }
}
