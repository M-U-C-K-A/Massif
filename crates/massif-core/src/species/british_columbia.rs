//! The trees of British Columbia, all grown by a habit of their own (see
//! [`crate::treegen::habit`]): the coast's giant cedars, spruces and
//! Douglas-firs, the interior's pines and larches, the mountains' firs and
//! hemlocks, and the broadleaves of the valleys and the understorey.
//!
//! Every tool offers them after the built-in species and grows them by
//! their ids; [`super::builtin`] and [`super::all`] do not have them, so
//! that a tool that mixes the species there are goes on as it did.

use super::*;
use crate::treegen::habit;

/// Their ids, which are their habits' names, and their names.
const KINDS: [(&str, &str); 41] = [
    ("western_redcedar", "Western redcedar"),
    ("yellow_cedar", "Yellow-cedar"),
    ("rocky_mountain_juniper", "Rocky Mountain juniper"),
    ("lodgepole_pine", "Lodgepole pine"),
    ("ponderosa_pine", "Ponderosa pine"),
    ("whitebark_pine", "Whitebark pine"),
    ("limber_pine", "Limber pine"),
    ("western_white_pine", "Western white pine"),
    ("western_larch", "Western larch"),
    ("tamarack", "Tamarack"),
    ("alpine_larch", "Alpine larch"),
    ("white_spruce", "White spruce"),
    ("engelmann_spruce", "Engelmann spruce"),
    ("sitka_spruce", "Sitka spruce"),
    ("black_spruce", "Black spruce"),
    ("grand_fir", "Grand fir"),
    ("amabilis_fir", "Amabilis fir"),
    ("subalpine_fir", "Subalpine fir"),
    ("western_hemlock", "Western hemlock"),
    ("mountain_hemlock", "Mountain hemlock"),
    ("douglas_fir", "Douglas-fir"),
    ("western_yew", "Western yew"),
    ("pacific_dogwood", "Pacific dogwood"),
    ("bigleaf_maple", "Bigleaf maple"),
    ("douglas_maple", "Douglas maple"),
    ("vine_maple", "Vine maple"),
    ("arbutus", "Arbutus"),
    ("black_hawthorn", "Black hawthorn"),
    ("cascara", "Cascara"),
    ("garry_oak", "Garry oak"),
    ("pacific_crab_apple", "Pacific crab apple"),
    ("choke_cherry", "Choke cherry"),
    ("pin_cherry", "Pin cherry"),
    ("bitter_cherry", "Bitter cherry"),
    ("red_alder", "Red alder"),
    ("mountain_alder", "Mountain alder"),
    ("paper_birch", "Paper birch"),
    ("water_birch", "Water birch"),
    ("black_cottonwood", "Black cottonwood"),
    ("balsam_poplar", "Balsam poplar"),
    ("trembling_aspen", "Trembling aspen"),
];

/// Whether `id` names one of them.
pub fn is_british(id: &str) -> bool {
    KINDS.iter().any(|k| k.0 == id)
}

/// The species, each a grown tree of it: in the blocks of `set`, or in the
/// game's.
pub fn british_columbia(set: Option<&Arc<BlockSet>>) -> Vec<Species> {
    KINDS.iter().filter_map(|k| made(k, set)).collect()
}

/// The one that `is` holds true for, by its id and its name.
pub(super) fn one(is: impl Fn(&str, &str) -> bool, set: Option<&Arc<BlockSet>>) -> Option<Species> {
    made(KINDS.iter().find(|k| is(k.0, k.1))?, set)
}

fn made(&(id, name): &(&str, &str), set: Option<&Arc<BlockSet>>) -> Option<Species> {
    Some(Species { id: id.to_owned(), name: name.to_owned(), recipe: Recipe::Grown(of_habit(id, habit::grown(id)?, set)?) })
}
