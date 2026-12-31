//! Rocks strewn over the land: a few recipes from one, great and small, and
//! the object layer they stand in.
//!
//! A field is one great rock here and there, clusters a third to a half as
//! wide round it, and single small ones between them: the land reads as one
//! event rather than one object repeated.

use super::boulder::{Kind, Material, RockRecipe};
use crate::objects::{ObjectDef, ObjectLayerDef, Spacing, guess_color};
use crate::registry::Registry;

/// What one rock of a field is against the great one.
struct Piece {
    /// Its width and height, as shares of the great one's.
    wide: f32,
    tall: f32,
    /// How many seeds on.
    seed: u64,
    /// A spike alone.
    lone: bool,
    /// How often it stands. The wide ones keep the most room, so they are
    /// drawn the least.
    often: u16,
}

const fn piece(wide: f32, tall: f32, seed: u64, lone: bool, often: u16) -> Piece {
    Piece { wide: wide / 76.0, tall: tall / 74.0, seed, lone, often }
}

/// A field, in the blocks of an ice field 76 wide and 74 tall.
const FIELD: [Piece; 12] = [
    piece(76.0, 74.0, 0, false, 1),
    piece(34.0, 34.0, 2, false, 10),
    piece(26.0, 24.0, 3, false, 17),
    piece(40.0, 38.0, 4, false, 7),
    piece(22.0, 20.0, 5, false, 24),
    piece(30.0, 32.0, 6, false, 13),
    piece(18.0, 16.0, 7, false, 36),
    piece(36.0, 36.0, 8, false, 9),
    piece(24.0, 22.0, 9, false, 20),
    piece(10.0, 16.0, 17, true, 40),
    piece(10.0, 12.0, 18, true, 40),
    piece(10.0, 14.0, 19, true, 40),
];

/// The most rocks a field is made of before it starts over with other seeds.
pub const PIECES: usize = FIELD.len();

/// The `n` rocks a layer of `r` has, each with how often it stands: `r` of
/// `n` seeds, or, `mixed`, a field of `r` and of smaller ones.
pub fn recipes(r: &RockRecipe, n: usize, mixed: bool) -> Vec<(RockRecipe, u16)> {
    if !mixed {
        return (0..n).map(|k| (RockRecipe { seed: r.seed.wrapping_add(k as u64), ..r.clone() }, 1)).collect();
    }
    let tall = r.tall();
    let one = |k: usize| {
        let p = &FIELD[k % PIECES];
        let round = (k / PIECES) as u64;
        let great = k.is_multiple_of(PIECES);
        let q = RockRecipe {
            width: if great { r.width } else { (r.width * p.wide).round().max(4.0) },
            height: if great { tall } else { (tall * p.tall).round().max(3.0) },
            spikes: if p.lone { 1 } else if great { r.spikes } else { 0 },
            seed: r.seed.wrapping_add(p.seed + 32 * round),
            ..r.clone()
        };
        (q, p.often)
    };
    (0..n).map(one).collect()
}

/// The colour a layer of rocks of `m` has on the map.
fn colour(m: Material) -> [u8; 3] {
    guess_color(match m {
        Material::Granite => "minecraft:andesite",
        Material::PinkGranite => "minecraft:granite",
        Material::Limestone => "minecraft:calcite",
        Material::Sandstone => "minecraft:sandstone",
        Material::RedSandstone => "minecraft:red_sandstone",
        Material::Basalt => "minecraft:basalt",
        Material::Slate => "minecraft:deepslate",
        Material::Ice => "minecraft:packed_ice",
        Material::Amethyst => "minecraft:amethyst_block",
        Material::Quartz => "minecraft:quartz_block",
    })
}

/// Puts `made`, the rocks of [`recipes`] with how often each stands, in the
/// object layer `into` (its number) or in a new one named `name`: the
/// layer's number.
pub fn put(reg: &mut Registry, made: Vec<(ObjectDef, u16)>, r: &RockRecipe, mixed: bool, name: &str, into: Option<u16>) -> u16 {
    let first = reg.objects.len() as u32;
    let (defs, often): (Vec<ObjectDef>, Vec<u16>) = made.into_iter().unzip();
    let rows: Vec<(u32, u16)> = often.into_iter().enumerate().map(|(k, w)| (first + k as u32, w)).collect();
    reg.objects.extend(defs);
    if let Some(k) = into.and_then(|n| n.checked_sub(1)).map(usize::from).filter(|&k| reg.object_layers.get(k).is_some_and(|l| !l.removed)) {
        reg.object_layers[k].objects.extend(rows);
        return k as u16 + 1;
    }
    let all: Vec<u32> = rows.iter().map(|o| o.0).collect();
    let mut layer = ObjectLayerDef::new(name, &all, reg);
    layer.objects = rows;
    layer.color = colour(r.material);
    // (A great one is wider than any tree: as far apart all the same.)
    let reach = all.iter().map(|&k| reg.objects[k as usize].reach()).max().unwrap_or(0);
    layer.spacing = layer.spacing.max((2 * reach + 2).min(2048) as u16);
    // (Rock breaks out of any ground.)
    (layer.soil_only, layer.density) = (false, if r.kind == Kind::Ice { 0.55 } else { 0.4 });
    if mixed {
        // Each as far from the next as the two are wide, the small ones in
        // the room the great ones leave.
        layer.spacing_mode = Spacing::Canopy;
        layer.min_gap = (r.width * 0.105).round().clamp(3.0, 12.0) as u8;
        layer.density = 0.75;
    }
    reg.add_object_layer(layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The field of ice spikes that was looked at and kept: any change of
    /// its rocks is a change of its look.
    #[test]
    fn the_ice_field_is_the_one_that_was_kept() {
        let r = RockRecipe { height: 74.0, snow: 0.35, fallen: 0.8, spikes: 11, ..RockRecipe::new(Kind::Ice, Material::Ice, 76.0, 3) };
        let got: Vec<(f32, f32, u64, u16)> = recipes(&r, PIECES, true).iter().map(|(q, _)| (q.width, q.height, q.seed, q.spikes)).collect();
        let kept = [(76.0, 74.0, 3, 11), (34.0, 34.0, 5, 0), (26.0, 24.0, 6, 0), (40.0, 38.0, 7, 0), (22.0, 20.0, 8, 0), (30.0, 32.0, 9, 0), (18.0, 16.0, 10, 0), (36.0, 36.0, 11, 0), (24.0, 22.0, 12, 0), (10.0, 16.0, 20, 1), (10.0, 12.0, 21, 1), (10.0, 14.0, 22, 1)];
        assert_eq!(got, kept);
        // Past them, others of the same sizes.
        let more = recipes(&r, 14, true);
        assert_eq!((more[12].0.width, more[12].0.seed, more[13].0.seed), (76.0, 35, 37));
        // A small rock's field has none too small to hold.
        assert!(recipes(&RockRecipe::new(Kind::Boulder, Material::Granite, 8.0, 1), 12, true).iter().all(|(q, _)| q.width >= 4.0 && q.height >= 3.0));
    }
}
