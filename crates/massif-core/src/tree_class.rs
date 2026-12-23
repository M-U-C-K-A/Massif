//! Size classes of trees, the same for every pack: M is a tree as large as
//! the game's own oaks and spruces (5 to 8 blocks), and each class up is
//! about 1.6 times the one below it, XS, S, M, L, XL, XXL, XXXL, then 4XL,
//! 5XL… for as many as the largest trees need. A tree's class comes from its
//! size, the larger of its height above the ground and three quarters of
//! its crown's width (so that a broad tree, low for its spread, counts as
//! large as it looks), against the fixed bounds of [`BOUNDS`].
//!
//! These classes say how large a tree is in blocks; the map's tree sizes
//! (Bushes, Small, Medium, Large trees: see
//! [`Registry::tree_sizes`](crate::registry::Registry::tree_sizes)) rank the
//! trees of one layer among themselves, for painting.

use crate::objects::ObjectDef;

/// The least size of each class from S up, in blocks: XS is under 3, S from
/// 3 to under 5, M from 5 to under 9, L from 9, XL from 15, XXL from 25,
/// XXXL from 40, 4XL from 65, 5XL from 105, 6XL from 170.
pub const BOUNDS: [f32; 9] = [3.0, 5.0, 9.0, 15.0, 25.0, 40.0, 65.0, 105.0, 170.0];

/// The index of M among the classes.
pub const M: u8 = 2;

/// How tall a tree stands above the ground, and how wide its crown is
/// (across x or z, the wider), in blocks.
pub fn measure(def: &ObjectDef) -> (f32, f32) {
    let [w, h, l] = def.size.map(|s| s as usize);
    let (mut top, mut lo, mut hi) = (None, [usize::MAX; 2], [0usize; 2]);
    for y in 0..h {
        for z in 0..l {
            for x in 0..w {
                if def.blocks.get((y * l + z) * w + x).is_some_and(|&b| b != 0 && !air(def, b)) {
                    top = Some(y);
                    lo = [lo[0].min(x), lo[1].min(z)];
                    hi = [hi[0].max(x), hi[1].max(z)];
                }
            }
        }
    }
    let Some(top) = top else { return (0.0, 0.0) };
    let height = (top + 1).saturating_sub(def.anchor[1] as usize) as f32;
    let width = (hi[0] + 1 - lo[0]).max(hi[1] + 1 - lo[1]) as f32;
    (height, width)
}

fn air(def: &ObjectDef, b: u16) -> bool {
    def.palette.get(b as usize).is_some_and(|s| s.starts_with("minecraft:air") || s.starts_with("minecraft:cave_air") || s.starts_with("minecraft:structure_void"))
}

/// The size a tree's class is judged on: its height, or three quarters of
/// its crown's width when that is more.
pub fn size_of(height: f32, width: f32) -> f32 {
    height.max(0.75 * width)
}

/// The class of a tree of size `size` (see [`size_of`]): 0 for XS, [`M`]
/// for M, 4 for XL…
pub fn class_of(size: f32) -> u8 {
    BOUNDS.iter().take_while(|&&b| size >= b).count() as u8
}

/// The class of a tree.
pub fn class(def: &ObjectDef) -> u8 {
    let (h, w) = measure(def);
    class_of(size_of(h, w))
}

/// The letters of class `c`: XS, S, M, L, XL, XXL, XXXL, 4XL, 5XL…
pub fn label(c: u8) -> String {
    match c {
        0 => "XS".into(),
        1 => "S".into(),
        2 => "M".into(),
        3 => "L".into(),
        4 => "XL".into(),
        5 => "XXL".into(),
        6 => "XXXL".into(),
        c => format!("{}XL", c - 3),
    }
}

/// The family a tree is of, for the sections of a tree sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    Conifer,
    Broadleaf,
    Palm,
    Other,
}

impl Family {
    pub const ALL: [Family; 4] = [Family::Conifer, Family::Broadleaf, Family::Palm, Family::Other];

    /// The title of its section.
    pub const fn title(self) -> &'static str {
        match self {
            Family::Conifer => "Conifers",
            Family::Broadleaf => "Deciduous and broadleaf",
            Family::Palm => "Palms",
            Family::Other => "Other trees",
        }
    }
}

/// The scientific names of the trees of the generator and the tree pack,
/// by a word of their English name, and their families.
/// (British Columbia's trees first: their names hold the generic words
/// below.)
const LATIN: &[(&str, &str, Family)] = &[
    ("western redcedar", "Thuja plicata", Family::Conifer),
    ("yellow-cedar", "Cupressus nootkatensis", Family::Conifer),
    ("rocky mountain juniper", "Juniperus scopulorum", Family::Conifer),
    ("lodgepole pine", "Pinus contorta var. latifolia", Family::Conifer),
    ("ponderosa pine", "Pinus ponderosa", Family::Conifer),
    ("whitebark pine", "Pinus albicaulis", Family::Conifer),
    ("limber pine", "Pinus flexilis", Family::Conifer),
    ("western white pine", "Pinus monticola", Family::Conifer),
    ("western larch", "Larix occidentalis", Family::Conifer),
    ("tamarack", "Larix laricina", Family::Conifer),
    ("alpine larch", "Larix lyallii", Family::Conifer),
    ("white spruce", "Picea glauca", Family::Conifer),
    ("engelmann spruce", "Picea engelmannii", Family::Conifer),
    ("sitka spruce", "Picea sitchensis", Family::Conifer),
    ("black spruce", "Picea mariana", Family::Conifer),
    ("grand fir", "Abies grandis", Family::Conifer),
    ("amabilis fir", "Abies amabilis", Family::Conifer),
    ("subalpine fir", "Abies lasiocarpa", Family::Conifer),
    ("western hemlock", "Tsuga heterophylla", Family::Conifer),
    ("mountain hemlock", "Tsuga mertensiana", Family::Conifer),
    ("douglas-fir", "Pseudotsuga menziesii", Family::Conifer),
    ("western yew", "Taxus brevifolia", Family::Conifer),
    ("pacific dogwood", "Cornus nuttallii", Family::Broadleaf),
    ("bigleaf maple", "Acer macrophyllum", Family::Broadleaf),
    ("douglas maple", "Acer glabrum", Family::Broadleaf),
    ("vine maple", "Acer circinatum", Family::Broadleaf),
    ("arbutus", "Arbutus menziesii", Family::Broadleaf),
    ("black hawthorn", "Crataegus douglasii", Family::Broadleaf),
    ("cascara", "Rhamnus purshiana", Family::Broadleaf),
    ("garry oak", "Quercus garryana", Family::Broadleaf),
    ("pacific crab apple", "Malus fusca", Family::Broadleaf),
    ("choke cherry", "Prunus virginiana", Family::Broadleaf),
    ("pin cherry", "Prunus pensylvanica", Family::Broadleaf),
    ("bitter cherry", "Prunus emarginata", Family::Broadleaf),
    ("red alder", "Alnus rubra", Family::Broadleaf),
    ("mountain alder", "Alnus tenuifolia", Family::Broadleaf),
    ("paper birch", "Betula papyrifera", Family::Broadleaf),
    ("water birch", "Betula occidentalis", Family::Broadleaf),
    ("black cottonwood", "Populus balsamifera ssp. trichocarpa", Family::Broadleaf),
    ("balsam poplar", "Populus balsamifera ssp. balsamifera", Family::Broadleaf),
    ("trembling aspen", "Populus tremuloides", Family::Broadleaf),
    ("giant sequoia", "Sequoiadendron giganteum", Family::Conifer),
    ("redwood", "Sequoia sempervirens", Family::Conifer),
    ("slender spruce", "Picea omorika", Family::Conifer),
    ("spruce", "Picea abies", Family::Conifer),
    ("pine", "Pinus sylvestris", Family::Conifer),
    ("fir", "Abies alba", Family::Conifer),
    ("larch", "Larix decidua", Family::Conifer),
    ("cedar", "Cedrus libani", Family::Conifer),
    ("cypress", "Cupressus sempervirens", Family::Conifer),
    ("pale oak", "Quercus alba", Family::Broadleaf),
    ("oak", "Quercus robur", Family::Broadleaf),
    ("birch", "Betula pendula", Family::Broadleaf),
    ("cherry", "Prunus serrulata", Family::Broadleaf),
    ("willow", "Salix babylonica", Family::Broadleaf),
    ("acacia", "Vachellia tortilis", Family::Broadleaf),
    ("poplar", "Populus nigra 'Italica'", Family::Broadleaf),
    ("beech", "Fagus sylvatica", Family::Broadleaf),
    ("azalea", "Rhododendron", Family::Broadleaf),
    ("sugar maple", "Acer saccharum", Family::Broadleaf),
    ("maple", "Acer pseudoplatanus", Family::Broadleaf),
    ("aspen", "Populus tremuloides", Family::Broadleaf),
    ("horse chestnut", "Aesculus hippocastanum", Family::Broadleaf),
    ("chestnut", "Castanea sativa", Family::Broadleaf),
    ("linden", "Tilia cordata", Family::Broadleaf),
    ("palm", "Cocos nucifera", Family::Palm),
    ("jungle", "Ceiba pentandra", Family::Broadleaf),
    ("mangrove", "Rhizophora mangle", Family::Broadleaf),
];

/// The scientific name and family of a tree named `name` (in English), when
/// a word of it says.
pub fn latin(name: &str) -> Option<(&'static str, Family)> {
    let name = name.to_lowercase();
    LATIN.iter().find(|(word, ..)| name.contains(word)).map(|&(_, latin, family)| (latin, family))
}

/// The family of a tree from its name, else from its blocks (spruce or
/// pine leaves make a conifer, any other leaves a broadleaf).
pub fn family(name: &str, def: &ObjectDef) -> Family {
    if let Some((_, f)) = latin(name) {
        return f;
    }
    let leaves: Vec<&String> = def.palette.iter().filter(|s| s.contains("leaves") || s.contains("needles") || s.contains("leaf")).collect();
    let has = |words: &[&str]| leaves.iter().any(|s| words.iter().any(|w| s.contains(w)));
    if has(&["spruce", "pine", "fir", "cedar", "larch", "cypress", "redwood", "sequoia", "yew", "juniper", "hemlock", "needle"]) {
        Family::Conifer
    } else if has(&["palm"]) {
        Family::Palm
    } else if !leaves.is_empty() {
        Family::Broadleaf
    } else {
        Family::Other
    }
}

/// The species name of a tree of an imported pack, from its object's name:
/// without the numbers, sizes and file kinds that tell its trees apart
/// (`oak_large_02.schem` is an Oak); empty when nothing is left of it
/// (`tree_3`).
pub fn species_name(object: &str) -> String {
    let stem = object.rsplit(['/', '\\']).next().unwrap_or(object);
    let stem = stem.split('.').next().unwrap_or(stem);
    const NOISE: [&str; 34] = ["autumnal", "autumn", "fall", "summer", "spring", "winter", "snowy", "snow", "green", "yellow", "orange", "brown", "xs", "s", "m", "l", "xl", "xxl", "xxxl", "small", "medium", "large", "big", "huge", "giant", "tiny", "bush", "young", "old", "tree", "v", "var", "variant", "size"];
    let words: Vec<String> = stem
        .split(['_', '-', ' ', '(', ')'])
        .filter(|w| !w.is_empty() && !w.chars().all(|c| c.is_ascii_digit()) && !NOISE.contains(&w.to_lowercase().as_str()))
        .map(|w| w.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return String::new();
    }
    let joined = words.join(" ");
    let mut chars = joined.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_follow_the_bounds() {
        assert_eq!(label(class_of(2.0)), "XS");
        assert_eq!(label(class_of(4.0)), "S");
        assert_eq!(label(class_of(5.0)), "M");
        assert_eq!(label(class_of(8.0)), "M");
        assert_eq!(label(class_of(9.0)), "L");
        assert_eq!(label(class_of(20.0)), "XL");
        assert_eq!(label(class_of(30.0)), "XXL");
        assert_eq!(label(class_of(50.0)), "XXXL");
        assert_eq!(label(class_of(80.0)), "4XL");
        assert_eq!(label(class_of(400.0)), "6XL");
        // A broad tree counts by its crown.
        assert_eq!(label(class_of(size_of(8.0, 14.0))), "L");
    }

    #[test]
    fn the_game_sized_oak_and_spruce_are_m() {
        for k in [crate::treepack::TreeKind::Bush] {
            for t in k.trees() {
                assert!(class(&t) <= M, "{} is {}", t.name, label(class(&t)));
            }
        }
        for p in [crate::treegen::TreePreset::Oak, crate::treegen::TreePreset::Spruce] {
            let t = crate::treegen::grow(&p.params_at(crate::treegen::TreeScale::Game), p.name());
            let c = class(&t);
            assert!((M..=M + 1).contains(&c), "{} is {} ({:?})", t.name, label(c), measure(&t));
        }
    }

    #[test]
    fn species_names_drop_sizes_and_numbers() {
        assert_eq!(species_name("oak_large_02.schem"), "Oak");
        assert_eq!(species_name("Red Maple 3"), "Red maple");
        assert_eq!(species_name("trees/fir-small-1.nbt"), "Fir");
        assert_eq!(species_name("tree_3"), "");
        assert_eq!(species_name("english_oak_autumnal_l_01.schem"), "English oak");
        assert_eq!(latin("Tall spruces").map(|l| l.1), Some(Family::Conifer));
    }
}
