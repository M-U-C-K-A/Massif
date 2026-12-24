//! How a species grows, and the smooth tree it grows into: stems that thin
//! from the foot to the tip, masses of leaves apart from each other with a
//! limb out to each, or the boughs of a conifer in whorls round its stem.
//! Nothing of it is in blocks yet. The same [`Plan`] is drawn smooth, laid
//! in a mod's own pieces of wood or laid in the game's logs and leaves, so
//! that the three are one tree.
//!
//! Lengths are in blocks: x to the east, y to the south, z up from the top
//! of the ground, the tree's foot about 0, 0.

use super::space::*;
use super::withered::{self, Fallen};
use super::{Engine, Form, Rng, TreeParams};
use std::f64::consts::{PI, TAU};

/// How a species grows. Up the crown, 0 is its lowest leaves and 1 its top.
#[derive(Debug, Clone, PartialEq)]
pub struct Habit {
    /// The share of the height that is bare, under the crown.
    pub bole: f64,
    /// The crown's half width, against the height.
    pub wide: f64,
    /// Where up the crown it is widest.
    pub belly: f64,
    /// How wide it is at its bottom and at its top, against its widest.
    pub low: f64,
    pub top: f64,
    /// How it closes over its widest: 1 a cone, 2 and more a dome.
    pub round: f64,
    /// Its limbs in tiers with sky between, rather than one by one round
    /// the stem.
    pub tiers: bool,
    /// How steeply limbs leave the stem, and how they end, in degrees over
    /// the level.
    pub elev: f64,
    pub tip: f64,
    /// How large the masses of leaves are, against the usual.
    pub mass: f64,
    /// How far a mass goes over and under its middle, against its half
    /// width.
    pub up: f64,
    pub down: f64,
    /// How much a mass draws to a point underneath, as twigs that hang do.
    pub hang: f64,
    /// The sky between two masses, in blocks.
    pub gap: f64,
    /// How many masses there are, against the usual.
    pub dense: f64,
    /// The one body of leaves round the top of its stem: a sapling's whole
    /// crown, and `crest` of a tree's from `grown` blocks taller on.
    /// `point` is how pointed it is.
    pub crest: f64,
    pub grown: f64,
    pub point: f64,
    /// Where up its height a grown tree's stem ends in a fork; at 1 it runs
    /// to the top.
    pub fork: f64,
    /// How unequal the masses are: 0 all of one size, 1 from a half to
    /// twice.
    pub spread: f64,
    /// How many masses hang out and down past the crown's outline.
    pub sag: f64,
    /// How many of the lowest leaves let a strand of a leaf or two hang; and
    /// how far a weeping crown's curtain goes down, 1 to its hem near the
    /// ground, 0 for a tree that has none.
    pub weep: f64,
    pub strand: f64,
    /// How uneven the crown is.
    pub odd: f64,
    /// How thick the stem is, against the usual.
    pub girth: f64,
    /// How far a stem leans, against the height, and how far its line
    /// wanders, in blocks.
    pub lean: f64,
    pub wander: f64,
    /// How far the stems of a clump part, against the height.
    pub part: f64,
    /// How far aside they go for each block up as they leave their stool:
    /// the slant of Conquest's steep branches, or less where the wood has
    /// none and they are laid in upright pieces only.
    pub slant: f64,
    /// How tall it is, in blocks, from when it grows as several stems from
    /// one stool. 0 for a tree of one.
    pub stool: f64,
    /// Of a conifer, whose stem runs to its tip with boughs in whorls round
    /// it: how many blocks there are between two whorls, low down. 0 for a
    /// broadleaf.
    pub whorl: f64,
    /// Its outline: under 1 rounder than a cone, over 1 hollower.
    pub full: f64,
    /// How much a bough sinks along its length, how much its tip lifts
    /// again, and how steeply the topmost reach up.
    pub settle: f64,
    pub lift: f64,
    pub rise: f64,
    /// How wide a bough is, against its length.
    pub fan: f64,
    /// How much of a tall one's top is needles alone, without a trunk.
    pub spire: f64,
    /// How many dry twigs the bare trunk under the crown keeps.
    pub twigs: f64,
    /// How near its trunk its needles are thick: 1 for a crown whose inside
    /// is open, as a spruce's, less for one whose trunk goes unseen.
    pub close: f64,
    /// How many blocks of bare stem a young broadleaf shows at the least; 0 for
    /// a shrub, whose leaves go down to the ground.
    pub stem: f64,
    /// How high its crown starts at the least, against its height, once grown.
    pub walk: f64,
    /// How much its masses draw in where they are laid in full blocks, which
    /// hide the sky that a mod's tufts let through.
    pub sky: f64,
    /// How high its buttresses are against a kapok's: walls of root round the
    /// foot of a grown tree. 0 for none.
    pub fins: f64,
    /// How it grows while young.
    pub young: Option<Box<Young>>,
}

/// How a species grows while young: as `habit` up to `from` blocks tall, as
/// the grown one from `to` on, and in between from one to the other.
#[derive(Debug, Clone, PartialEq)]
pub struct Young {
    pub from: f64,
    pub to: f64,
    pub habit: Habit,
}

impl Default for Habit {
    fn default() -> Self {
        Habit {
            bole: 0.3,
            wide: 0.17,
            belly: 0.3,
            low: 0.6,
            top: 0.2,
            round: 1.4,
            tiers: false,
            elev: 52.0,
            tip: 0.0,
            mass: 1.0,
            up: 0.85,
            down: 1.0,
            hang: 0.0,
            gap: 0.8,
            dense: 1.0,
            crest: 0.3,
            grown: 9.0,
            point: 0.55,
            fork: 1.0,
            spread: 0.0,
            sag: 0.0,
            weep: 0.0,
            strand: 0.0,
            odd: 0.16,
            girth: 0.66,
            lean: 0.05,
            wander: 0.3,
            part: 0.12,
            slant: 0.68,
            stool: 0.0,
            whorl: 0.0,
            full: 0.9,
            settle: 0.34,
            lift: 0.5,
            rise: 0.42,
            fan: 0.27,
            spire: 0.12,
            twigs: 0.0,
            close: 1.0,
            stem: 2.05,
            walk: 0.26,
            sky: 0.45,
            fins: 0.0,
            young: None,
        }
    }
}

/// The habits there are, by the name a species' settings give
/// ([`TreeParams::habit`]).
pub const NAMES: [&str; 56] = ["paper_birch", "water_birch", "red_alder", "mountain_alder", "oak", "beech", "pine", "willow", "spruce", "larch", "pale_oak", "poplar", "cherry", "acacia", "kapok", "bush", "azalea", "fir", "redwood", "western_redcedar", "yellow_cedar", "rocky_mountain_juniper", "lodgepole_pine", "ponderosa_pine", "whitebark_pine", "limber_pine", "western_white_pine", "western_larch", "tamarack", "alpine_larch", "white_spruce", "engelmann_spruce", "sitka_spruce", "black_spruce", "grand_fir", "amabilis_fir", "subalpine_fir", "western_hemlock", "mountain_hemlock", "douglas_fir", "western_yew", "pacific_dogwood", "bigleaf_maple", "douglas_maple", "vine_maple", "arbutus", "black_hawthorn", "cascara", "garry_oak", "pacific_crab_apple", "choke_cherry", "pin_cherry", "bitter_cherry", "black_cottonwood", "balsam_poplar", "trembling_aspen"];

/// The habit of this name.
pub fn named(name: &str) -> Option<Habit> {
    let raised = |grown: Habit, from: f64, to: f64, young: fn(&mut Habit)| {
        let mut habit = grown.clone();
        young(&mut habit);
        Habit { young: Some(Box::new(Young { from, to, habit })), ..grown }
    };
    let shrub = Habit { round: 2.0, gap: 0.5, point: 0.7, girth: 0.6, lean: 0.02, part: 0.17, grown: 3.0, mass: 0.85, ..Habit::default() };
    Some(match name {
        // A white stem under a tall crown whose twigs hang.
        "paper_birch" => raised(
            Habit { bole: 0.27, wide: 0.18, belly: 0.42, low: 0.62, top: 0.45, round: 2.3, elev: 56.0, tip: -12.0, mass: 0.88, up: 1.1, down: 1.1, hang: 0.35, gap: 0.4, girth: 0.62, lean: 0.045, weep: 0.3, fork: 0.72, spread: 0.9, sag: 0.3, ..Habit::default() },
            5.0,
            16.0,
            |k| (k.bole, k.belly, k.top, k.round, k.down, k.hang, k.wide, k.fork) = (0.26, 0.3, 0.3, 1.6, 0.95, 0.15, 0.2, 0.68),
        ),
        // A shrub of several stems, steep and narrow.
        "water_birch" => Habit { stem: 0.0, bole: 0.2, wide: 0.27, belly: 0.4, low: 0.7, top: 0.4, elev: 60.0, tip: 5.0, up: 0.9, down: 0.95, hang: 0.2, crest: 0.62, stool: 6.0, ..shrub },
        // Broad domes on a stem that forks early.
        "red_alder" => raised(
            Habit { bole: 0.3, wide: 0.2, belly: 0.42, low: 0.62, top: 0.5, round: 2.4, elev: 46.0, tip: 4.0, mass: 1.0, up: 1.12, down: 0.6, hang: 0.1, gap: 0.55, girth: 0.68, part: 0.115, fork: 0.64, spread: 1.0, sag: 0.35, ..Habit::default() },
            6.0,
            17.0,
            |k| (k.bole, k.belly, k.low, k.top, k.round, k.fork) = (0.2, 0.2, 0.85, 0.25, 1.3, 0.8),
        ),
        // A shrub of several stems, low and wide.
        "mountain_alder" => Habit { stem: 0.0, bole: 0.16, wide: 0.3, belly: 0.35, low: 0.8, top: 0.45, elev: 52.0, tip: 8.0, up: 0.82, down: 0.8, hang: 0.1, crest: 0.6, stool: 6.0, ..shrub },
        // A thick trunk, stout level limbs and a crown wider than it is tall.
        "oak" => raised(
            Habit { bole: 0.32, wide: 0.385, belly: 0.45, low: 0.8, top: 0.62, round: 2.8, elev: 34.0, tip: 16.0, mass: 1.08, up: 1.0, down: 0.45, hang: 0.1, gap: 1.45, girth: 1.4, lean: 0.025, fork: 0.56, spread: 1.0, sag: 0.35, ..Habit::default() },
            5.0,
            20.0,
            |k| (k.bole, k.wide, k.belly, k.low, k.top, k.round, k.elev, k.girth, k.fork, k.mass) = (0.3, 0.3, 0.35, 0.8, 0.3, 1.7, 46.0, 0.75, 0.74, 0.95),
        ),
        // A tall dome on a smooth stem.
        "beech" => raised(
            Habit { bole: 0.28, wide: 0.29, belly: 0.42, low: 0.72, top: 0.55, round: 2.5, elev: 48.0, tip: 8.0, mass: 1.02, up: 1.0, down: 0.5, hang: 0.1, gap: 1.0, girth: 1.15, lean: 0.03, fork: 0.62, spread: 1.0, sag: 0.25, ..Habit::default() },
            5.0,
            20.0,
            |k| (k.bole, k.wide, k.belly, k.low, k.top, k.round, k.elev, k.girth, k.fork, k.mass) = (0.2, 0.2, 0.3, 0.8, 0.25, 1.5, 54.0, 0.7, 0.76, 0.95),
        ),
        // Flat pads of needles at the top of a long bare stem.
        "pine" => raised(
            Habit { stem: 1.05, bole: 0.52, wide: 0.2, belly: 0.4, low: 0.75, top: 0.72, round: 2.6, elev: 30.0, tip: 12.0, mass: 1.0, up: 0.72, down: 0.5, gap: 0.75, girth: 0.85, lean: 0.01, wander: 0.5, fork: 0.7, spread: 0.9, sag: 0.2, ..Habit::default() },
            6.0,
            18.0,
            |k| (k.bole, k.wide, k.belly, k.top, k.round, k.elev, k.fork, k.up, k.down, k.gap, k.mass) = (0.18, 0.24, 0.25, 0.25, 1.3, 42.0, 0.84, 0.85, 0.6, 0.5, 0.9),
        ),
        // A leaning trunk that parts low, under a dome whose strands hang
        // near to the ground.
        "willow" => raised(
            Habit { bole: 0.46, wide: 0.42, low: 0.92, top: 0.6, round: 2.3, elev: 56.0, tip: -10.0, down: 0.45, gap: 0.45, girth: 1.35, lean: 0.06, fork: 0.4, spread: 1.0, weep: 0.8, strand: 1.0, ..Habit::default() },
            5.0,
            14.0,
            |k| (k.bole, k.wide, k.fork, k.girth) = (0.4, 0.36, 0.5, 1.0),
        ),
        // A cone of boughs that sink and lift again, down almost to the foot.
        "spruce" => raised(Habit { bole: 0.1, wide: 0.185, whorl: 1.75, girth: 0.88, lean: 0.0, wander: 0.0, twigs: 0.3, ..Habit::default() }, 5.0, 14.0, |k| (k.bole, k.wide, k.whorl, k.settle) = (0.06, 0.24, 1.4, 0.2)),
        // An airy one, fewer boughs with more sky between.
        "larch" => raised(Habit { bole: 0.2, wide: 0.17, whorl: 2.1, full: 0.8, dense: 0.8, girth: 0.85, lean: 0.0, wander: 0.0, settle: 0.45, lift: 0.6, odd: 0.3, ..Habit::default() }, 5.0, 16.0, |k| (k.bole, k.wide, k.whorl, k.full) = (0.1, 0.27, 1.7, 1.15)),
        // A great oak of pale wood whose leaves hang.
        "pale_oak" => raised(
            Habit { bole: 0.24, wide: 0.34, belly: 0.5, low: 0.8, top: 0.6, round: 2.8, elev: 38.0, tip: 10.0, mass: 1.05, up: 1.0, down: 0.55, hang: 0.1, gap: 1.2, fork: 0.52, spread: 1.0, sag: 0.45, weep: 0.25, girth: 1.3, lean: 0.04, ..Habit::default() },
            5.0,
            20.0,
            |k| (k.bole, k.wide, k.belly, k.low, k.top, k.round, k.elev, k.girth, k.fork, k.mass) = (0.2, 0.24, 0.35, 0.8, 0.3, 1.7, 46.0, 0.75, 0.74, 0.95),
        ),
        // A flame: one close body of upright limbs, down almost to the ground.
        "poplar" => raised(
            Habit { stem: 0.0, bole: 0.09, wide: 0.125, belly: 0.4, top: 0.3, round: 1.6, elev: 72.0, tip: 62.0, mass: 0.72, up: 1.6, down: 1.3, gap: 0.0, dense: 1.6, crest: 0.95, grown: 1.0, point: 0.66, odd: 0.25, girth: 0.6, lean: 0.015, wander: 0.1, ..Habit::default() },
            5.0,
            16.0,
            |k| (k.bole, k.wide) = (0.09, 0.15),
        ),
        // A short trunk that parts low, under a broad crown.
        "cherry" => raised(
            Habit { wide: 0.46, belly: 0.45, low: 0.8, top: 0.5, round: 2.3, elev: 36.0, tip: 14.0, mass: 1.05, down: 0.45, gap: 0.7, fork: 0.4, spread: 0.8, sag: 0.35, girth: 1.2, lean: 0.06, ..Habit::default() },
            4.0,
            9.0,
            |k| (k.wide, k.girth, k.fork) = (0.36, 0.9, 0.55),
        ),
        // A bent stem under one wide flat roof of leaves.
        "acacia" => raised(
            Habit { bole: 0.56, wide: 0.52, belly: 0.7, low: 0.8, top: 0.95, round: 4.0, elev: 36.0, tip: 16.0, mass: 1.3, up: 0.42, down: 0.22, gap: 0.55, crest: 0.35, fork: 0.42, spread: 0.6, girth: 1.1, lean: 0.1, wander: 0.5, ..Habit::default() },
            4.0,
            9.0,
            |k| (k.wide, k.girth, k.up, k.down) = (0.4, 0.85, 0.6, 0.3),
        ),
        // A tall bare trunk on buttresses under a broad crown of flat masses.
        "kapok" => raised(
            Habit { fins: 1.0, bole: 0.58, wide: 0.27, belly: 0.5, low: 0.8, top: 0.8, round: 3.2, elev: 30.0, tip: 14.0, mass: 1.15, up: 0.7, down: 0.42, fork: 0.66, spread: 0.9, sag: 0.25, girth: 1.5, lean: 0.0, wander: 0.2, gap: 1.0, ..Habit::default() },
            8.0,
            24.0,
            |k| (k.bole, k.wide, k.girth) = (0.4, 0.22, 0.9),
        ),
        // A dome of leaves from the ground up.
        "bush" => Habit { stem: 0.0, bole: 0.06, wide: 0.5, belly: 0.4, low: 0.85, top: 0.55, round: 2.2, elev: 54.0, tip: 6.0, mass: 0.9, down: 0.8, gap: 0.3, crest: 0.75, grown: 2.0, point: 0.6, girth: 0.7, lean: 0.02, part: 0.2, ..Habit::default() },
        // The same, as wide as it is tall.
        "azalea" => Habit { stem: 0.0, bole: 0.06, wide: 0.5, belly: 0.4, low: 0.85, top: 0.55, round: 2.2, elev: 54.0, tip: 6.0, mass: 0.9, down: 0.8, gap: 0.3, crest: 0.75, grown: 2.0, point: 0.6, girth: 0.7, lean: 0.02, part: 0.2, ..Habit::default() },
        // A close, narrow cone, its boughs level, to the ground.
        "fir" => raised(
            Habit { bole: 0.05, wide: 0.165, dense: 1.25, girth: 0.85, lean: 0.0, wander: 0.0, whorl: 1.35, full: 0.92, settle: 0.12, lift: 0.3, rise: 0.35, close: 0.45, twigs: 0.15, ..Habit::default() },
            5.0,
            14.0,
            |k| (k.bole, k.wide, k.whorl, k.settle) = (0.05, 0.22, 1.2, 0.08),
        ),
        // A great bare trunk under a narrow cone.
        "redwood" => raised(
            Habit { bole: 0.4, wide: 0.105, odd: 0.3, girth: 1.75, lean: 0.0, wander: 0.0, whorl: 1.8, full: 0.7, settle: 0.4, lift: 0.4, close: 0.5, spire: 0.06, twigs: 0.12, ..Habit::default() },
            8.0,
            28.0,
            |k| (k.bole, k.wide, k.girth) = (0.12, 0.16, 1.0),
        ),
        // British Columbia's other trees.
        // A broad cone of hanging boughs that turn up at their tips, on a trunk
        // that swells.
        "western_redcedar" => raised(
            Habit { bole: 0.12, wide: 0.165, dense: 1.15, odd: 0.24, girth: 1.45, lean: 0.0, wander: 0.0, whorl: 1.9, full: 0.62, settle: 0.8, lift: 0.95, rise: 0.3, twigs: 0.12, ..Habit::default() },
            5.0,
            16.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.girth, k.lift) = (0.04, 0.235, 1.3, 0.35, 1.0, 0.5),
        ),
        // A loose cone of limp boughs.
        "yellow_cedar" => raised(
            Habit { bole: 0.16, wide: 0.16, dense: 0.85, odd: 0.34, girth: 1.05, lean: 0.0, wander: 0.0, whorl: 2.2, full: 0.8, settle: 1.0, lift: 0.35, rise: 0.25, close: 0.6, twigs: 0.1, ..Habit::default() },
            5.0,
            13.0,
            |k| (k.bole, k.wide, k.whorl, k.settle) = (0.05, 0.22, 1.5, 0.5),
        ),
        // A dense, upright little tree.
        "rocky_mountain_juniper" => Habit { stem: 0.0, bole: 0.12, wide: 0.26, belly: 0.36, low: 0.85, top: 0.5, round: 1.9, tip: 20.0, mass: 0.95, up: 1.0, down: 0.8, gap: 0.35, crest: 0.55, grown: 5.0, point: 0.6, spread: 0.7, girth: 1.15, wander: 0.4, ..Habit::default() },
        // A pole under a short, narrow crown.
        "lodgepole_pine" => raised(
            Habit { stem: 1.05, bole: 0.5, wide: 0.1, belly: 0.4, low: 0.7, top: 0.5, round: 2.0, elev: 38.0, tip: 20.0, mass: 0.72, up: 0.8, down: 0.55, gap: 0.3, dense: 1.6, crest: 0.5, spread: 0.6, girth: 0.72, lean: 0.0, wander: 0.1, ..Habit::default() },
            5.0,
            14.0,
            |k| (k.bole, k.wide, k.belly, k.top, k.round, k.gap, k.mass) = (0.16, 0.2, 0.25, 0.25, 1.3, 0.4, 0.85),
        ),
        // A straight trunk under a narrow crown of round pads.
        "ponderosa_pine" => raised(
            Habit { stem: 1.05, bole: 0.42, wide: 0.145, belly: 0.45, low: 0.75, top: 0.65, round: 2.5, elev: 30.0, tip: 18.0, down: 0.55, gap: 0.85, fork: 0.86, spread: 0.9, sag: 0.25, girth: 1.35, lean: 0.0, wander: 0.1, ..Habit::default() },
            5.0,
            18.0,
            |k| (k.bole, k.wide, k.belly, k.top, k.round, k.elev, k.fork, k.mass, k.girth, k.lean) = (0.18, 0.21, 0.25, 0.3, 1.4, 42.0, 1.0, 0.9, 0.95, 0.03),
        ),
        // A crooked trunk that parts low, its limbs reaching up.
        "whitebark_pine" => raised(
            Habit { stem: 1.05, bole: 0.22, wide: 0.26, belly: 0.65, low: 0.65, top: 0.85, round: 3.0, elev: 56.0, tip: 34.0, mass: 0.95, up: 0.75, down: 0.55, gap: 0.6, fork: 0.42, spread: 0.9, sag: 0.2, girth: 1.15, wander: 0.6, part: 0.15, slant: 0.25, ..Habit::default() },
            4.0,
            9.0,
            |k| (k.bole, k.wide, k.fork, k.girth) = (0.12, 0.3, 0.7, 0.9),
        ),
        // A low, leaning one, nearly as wide as it is tall.
        "limber_pine" => Habit { stem: 1.05, bole: 0.16, wide: 0.32, belly: 0.5, low: 0.8, top: 0.6, round: 2.3, elev: 36.0, tip: 24.0, mass: 0.95, up: 0.7, down: 0.5, gap: 0.5, crest: 0.35, grown: 4.0, fork: 0.6, spread: 0.9, girth: 1.2, lean: 0.1, wander: 0.6, ..Habit::default() },
        // Level limbs in tiers up a tall trunk.
        "western_white_pine" => raised(
            Habit { stem: 1.05, bole: 0.32, wide: 0.105, belly: 0.35, low: 0.75, top: 0.55, round: 2.2, tiers: true, elev: 12.0, tip: 22.0, mass: 0.95, up: 0.55, down: 0.32, gap: 0.9, crest: 0.2, spread: 0.8, odd: 0.3, girth: 1.15, lean: 0.0, wander: 0.0, ..Habit::default() },
            5.0,
            18.0,
            |k| (k.bole, k.wide, k.belly, k.top, k.round, k.mass, k.gap, k.girth, k.lean) = (0.1, 0.2, 0.2, 0.25, 1.2, 0.85, 0.5, 0.8, 0.03),
        ),
        // A tall bare trunk under a short, thin cone.
        "western_larch" => raised(
            Habit { bole: 0.36, wide: 0.085, dense: 0.8, odd: 0.32, girth: 1.2, lean: 0.0, wander: 0.0, whorl: 2.1, full: 0.7, settle: 0.42, twigs: 0.2, ..Habit::default() },
            5.0,
            18.0,
            |k| (k.bole, k.wide, k.whorl, k.girth) = (0.1, 0.21, 1.7, 0.85),
        ),
        // A slender one, with sky all through it.
        "tamarack" => raised(
            Habit { bole: 0.18, wide: 0.15, dense: 0.72, odd: 0.36, girth: 0.72, lean: 0.0, wander: 0.0, whorl: 1.8, full: 0.85, settle: 0.35, twigs: 0.2, ..Habit::default() },
            4.0,
            9.0,
            |k| (k.bole, k.wide, k.whorl) = (0.08, 0.22, 1.5),
        ),
        // A ragged one, its boughs uneven.
        "alpine_larch" => raised(
            Habit { bole: 0.2, wide: 0.2, dense: 0.75, odd: 0.55, girth: 1.05, lean: 0.0, wander: 0.0, whorl: 2.0, full: 0.62, settle: 0.25, lift: 0.6, twigs: 0.25, ..Habit::default() },
            4.0,
            9.0,
            |k| (k.bole, k.wide, k.whorl, k.odd) = (0.08, 0.24, 1.5, 0.3),
        ),
        // A narrow, close cone, to the ground.
        "white_spruce" => raised(
            Habit { bole: 0.08, wide: 0.135, dense: 1.1, odd: 0.18, girth: 0.88, lean: 0.0, wander: 0.0, whorl: 1.5, full: 0.85, settle: 0.3, close: 0.6, twigs: 0.25, ..Habit::default() },
            5.0,
            13.0,
            |k| (k.bole, k.wide, k.whorl, k.settle) = (0.05, 0.22, 1.3, 0.2),
        ),
        // Narrower still, its boughs hanging.
        "engelmann_spruce" => raised(
            Habit { bole: 0.09, wide: 0.1, dense: 1.05, odd: 0.2, girth: 0.95, lean: 0.0, wander: 0.0, whorl: 1.5, full: 0.82, settle: 0.62, lift: 0.45, close: 0.6, twigs: 0.25, ..Habit::default() },
            5.0,
            15.0,
            |k| (k.bole, k.wide, k.whorl, k.settle) = (0.05, 0.2, 1.3, 0.25),
        ),
        // A great trunk under an open cone of stout boughs.
        "sitka_spruce" => raised(
            Habit { bole: 0.32, wide: 0.125, dense: 0.95, odd: 0.3, girth: 1.3, lean: 0.0, wander: 0.0, whorl: 2.3, full: 0.72, settle: 0.3, lift: 0.35, rise: 0.5, close: 0.6, twigs: 0.2, ..Habit::default() },
            5.0,
            18.0,
            |k| (k.bole, k.wide, k.whorl, k.girth) = (0.06, 0.22, 1.5, 0.9),
        ),
        // A spindle of short, hanging boughs.
        "black_spruce" => raised(
            Habit { bole: 0.07, wide: 0.085, dense: 1.15, odd: 0.36, girth: 0.62, lean: 0.0, wander: 0.0, whorl: 1.15, full: 0.55, settle: 0.6, lift: 0.6, close: 0.45, twigs: 0.3, ..Habit::default() },
            2.0,
            8.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.full) = (0.04, 0.2, 1.1, 0.2, 0.8),
        ),
        // A tall, narrow cone of flat, level boughs.
        "grand_fir" => raised(
            Habit { bole: 0.24, wide: 0.092, dense: 1.15, odd: 0.2, girth: 1.1, lean: 0.0, wander: 0.0, whorl: 1.7, full: 0.6, settle: 0.18, lift: 0.3, close: 0.7, twigs: 0.12, ..Habit::default() },
            5.0,
            16.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.girth) = (0.05, 0.21, 1.3, 0.08, 0.85),
        ),
        // A close, even one.
        "amabilis_fir" => raised(
            Habit { bole: 0.13, wide: 0.12, dense: 1.25, odd: 0.14, girth: 1.0, lean: 0.0, wander: 0.0, whorl: 1.45, full: 0.78, settle: 0.22, lift: 0.25, close: 0.5, twigs: 0.12, ..Habit::default() },
            5.0,
            15.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.girth) = (0.05, 0.22, 1.2, 0.08, 0.85),
        ),
        // A spire.
        "subalpine_fir" => raised(
            Habit { bole: 0.04, wide: 0.072, dense: 1.15, odd: 0.2, girth: 0.9, lean: 0.0, wander: 0.0, whorl: 1.2, full: 0.8, settle: 0.4, lift: 0.3, close: 0.45, twigs: 0.1, ..Habit::default() },
            5.0,
            25.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.girth, k.full) = (0.03, 0.17, 1.15, 0.12, 0.8, 1.1),
        ),
        // A cone of fine boughs that hang.
        "western_hemlock" => raised(
            Habit { bole: 0.22, wide: 0.135, dense: 1.15, odd: 0.26, girth: 1.05, lean: 0.0, wander: 0.0, whorl: 1.7, full: 0.66, settle: 0.75, lift: 0.25, rise: 0.3, close: 0.6, twigs: 0.12, ..Habit::default() },
            5.0,
            14.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.girth) = (0.05, 0.22, 1.3, 0.42, 0.85),
        ),
        // The same, lower and rougher.
        "mountain_hemlock" => raised(
            Habit { bole: 0.12, wide: 0.15, dense: 1.1, odd: 0.4, girth: 1.15, lean: 0.0, wander: 0.0, whorl: 1.5, full: 0.66, settle: 0.6, lift: 0.45, close: 0.6, twigs: 0.15, ..Habit::default() },
            5.0,
            12.0,
            |k| (k.bole, k.wide, k.whorl, k.settle, k.girth) = (0.04, 0.22, 1.2, 0.3, 0.9),
        ),
        // A great bare trunk under a deep, uneven cone.
        "douglas_fir" => raised(
            Habit { bole: 0.42, wide: 0.092, dense: 1.05, odd: 0.36, girth: 1.6, lean: 0.0, wander: 0.0, whorl: 2.2, full: 0.55, settle: 0.45, lift: 0.45, rise: 0.55, close: 0.75, twigs: 0.15, ..Habit::default() },
            5.0,
            24.0,
            |k| (k.bole, k.wide, k.whorl, k.full, k.girth, k.odd) = (0.05, 0.2, 1.45, 0.85, 0.95, 0.2),
        ),
        // A leaning trunk under loose layers that hang.
        "western_yew" => Habit { bole: 0.2, wide: 0.29, belly: 0.42, low: 0.8, top: 0.45, round: 2.0, elev: 24.0, tip: -14.0, mass: 0.95, up: 0.5, down: 0.42, gap: 0.5, crest: 0.35, point: 0.5, fork: 0.62, spread: 0.8, sag: 0.6, weep: 0.4, girth: 1.05, lean: 0.09, wander: 0.6, ..Habit::default() },
        // Leaves in layers, white with bracts here and there.
        "pacific_dogwood" => Habit { bole: 0.26, wide: 0.28, belly: 0.45, low: 0.8, top: 0.5, round: 2.2, tiers: true, elev: 24.0, tip: 14.0, mass: 0.9, up: 0.55, down: 0.36, gap: 0.7, fork: 0.8, spread: 0.7, girth: 0.8, lean: 0.04, ..Habit::default() },
        // A trunk that parts low into great limbs, under a broad dome.
        "bigleaf_maple" => raised(
            Habit { bole: 0.2, wide: 0.33, belly: 0.52, low: 0.85, top: 0.68, round: 2.8, elev: 50.0, tip: 22.0, mass: 1.15, up: 0.95, down: 0.5, hang: 0.1, gap: 1.35, fork: 0.36, spread: 1.1, sag: 0.45, girth: 1.4, lean: 0.025, ..Habit::default() },
            5.0,
            16.0,
            |k| (k.bole, k.wide, k.girth, k.fork, k.gap) = (0.2, 0.26, 0.85, 0.62, 0.6),
        ),
        // An upright shrub of several stems.
        "douglas_maple" => Habit { stem: 0.0, bole: 0.14, wide: 0.36, belly: 0.5, low: 0.75, top: 0.6, round: 2.2, elev: 54.0, tip: 14.0, mass: 0.9, up: 0.8, down: 0.65, gap: 0.45, crest: 0.5, grown: 3.0, point: 0.6, girth: 0.7, lean: 0.03, part: 0.2, stool: 5.0, ..Habit::default() },
        // Arching stems that spread from one stool, under thin layers.
        "vine_maple" => Habit { stem: 0.0, bole: 0.2, wide: 0.46, belly: 0.65, low: 0.7, top: 0.75, round: 2.8, tiers: true, elev: 44.0, tip: -4.0, up: 0.5, down: 0.4, gap: 0.6, crest: 0.35, grown: 3.0, point: 0.5, spread: 0.8, sag: 0.4, girth: 0.72, lean: 0.1, part: 0.28, stool: 4.0, ..Habit::default() },
        // A twisted trunk that leans and parts low, leaves at the ends of bare
        // limbs.
        "arbutus" => raised(
            Habit { bole: 0.24, wide: 0.3, belly: 0.58, low: 0.7, top: 0.62, round: 2.4, elev: 50.0, tip: 32.0, mass: 0.95, up: 0.75, down: 0.5, gap: 1.05, fork: 0.38, spread: 1.0, sag: 0.2, girth: 1.15, lean: 0.15, wander: 1.0, ..Habit::default() },
            6.0,
            13.0,
            |k| (k.bole, k.wide, k.girth, k.fork, k.lean, k.gap) = (0.24, 0.28, 0.85, 0.6, 0.1, 0.7),
        ),
        // A dense, round shrub.
        "black_hawthorn" => Habit { stem: 0.0, bole: 0.16, wide: 0.44, belly: 0.5, low: 0.85, top: 0.65, round: 2.5, elev: 46.0, tip: 8.0, mass: 0.95, up: 0.8, down: 0.65, gap: 0.4, crest: 0.5, grown: 4.0, point: 0.6, spread: 0.6, girth: 0.75, lean: 0.03, part: 0.18, stool: 5.0, ..Habit::default() },
        // A small tree of upright limbs.
        "cascara" => Habit { bole: 0.26, wide: 0.28, belly: 0.45, low: 0.75, top: 0.5, round: 2.0, elev: 50.0, tip: 10.0, mass: 0.95, up: 0.9, down: 0.75, gap: 0.5, crest: 0.4, grown: 5.0, fork: 0.8, spread: 0.7, girth: 0.75, lean: 0.04, ..Habit::default() },
        // A gnarled oak, broad and open.
        "garry_oak" => raised(
            Habit { bole: 0.26, wide: 0.42, belly: 0.5, low: 0.8, top: 0.68, round: 3.0, elev: 34.0, tip: 20.0, mass: 1.05, up: 0.95, down: 0.48, hang: 0.05, gap: 1.35, fork: 0.46, spread: 1.1, sag: 0.4, girth: 1.45, lean: 0.08, wander: 0.9, ..Habit::default() },
            5.0,
            13.0,
            |k| (k.bole, k.wide, k.girth, k.fork, k.gap) = (0.24, 0.3, 0.95, 0.62, 0.7),
        ),
        // A small crooked tree, as wide as it is tall.
        "pacific_crab_apple" => Habit { bole: 0.2, wide: 0.42, belly: 0.5, low: 0.85, top: 0.65, round: 2.5, elev: 40.0, tip: 6.0, up: 0.8, down: 0.65, gap: 0.5, crest: 0.35, grown: 5.0, fork: 0.55, spread: 0.8, sag: 0.4, girth: 0.95, lean: 0.07, wander: 0.5, ..Habit::default() },
        // An upright shrub.
        "choke_cherry" => Habit { stem: 0.0, bole: 0.16, wide: 0.4, belly: 0.5, low: 0.8, top: 0.6, round: 2.3, elev: 54.0, tip: 10.0, mass: 0.95, up: 0.9, down: 0.7, gap: 0.4, crest: 0.5, grown: 3.0, point: 0.6, girth: 0.7, lean: 0.03, part: 0.18, stool: 5.0, ..Habit::default() },
        // A slim stem under a small round crown.
        "pin_cherry" => Habit { bole: 0.36, wide: 0.24, belly: 0.5, low: 0.75, top: 0.6, round: 2.4, elev: 50.0, tip: 12.0, mass: 0.9, up: 0.9, down: 0.7, gap: 0.5, crest: 0.4, fork: 0.7, spread: 0.8, sag: 0.2, girth: 0.72, lean: 0.04, ..Habit::default() },
        // The same, its crown pointed.
        "bitter_cherry" => Habit { bole: 0.26, wide: 0.27, belly: 0.35, low: 0.85, top: 0.35, round: 1.6, tip: 10.0, mass: 0.95, up: 0.95, down: 0.75, gap: 0.4, crest: 0.45, grown: 5.0, spread: 0.6, girth: 0.75, lean: 0.04, ..Habit::default() },
        // A great trunk that parts low into steep limbs, its masses far apart.
        "black_cottonwood" => raised(
            Habit { wide: 0.215, belly: 0.55, low: 0.78, top: 0.72, round: 2.7, elev: 58.0, tip: 36.0, mass: 1.12, up: 1.1, down: 0.65, hang: 0.1, gap: 1.25, fork: 0.4, spread: 1.15, sag: 0.35, girth: 1.2, lean: 0.02, wander: 0.6, ..Habit::default() },
            5.0,
            20.0,
            |k| (k.bole, k.wide, k.belly, k.top, k.round, k.girth, k.fork, k.gap) = (0.24, 0.18, 0.35, 0.35, 1.7, 0.72, 0.74, 0.6),
        ),
        // A narrower one.
        "balsam_poplar" => raised(
            Habit { bole: 0.32, belly: 0.45, low: 0.75, top: 0.55, round: 2.3, elev: 60.0, tip: 40.0, up: 1.15, down: 0.7, gap: 0.8, fork: 0.55, spread: 0.9, sag: 0.2, girth: 0.85, lean: 0.015, ..Habit::default() },
            6.0,
            14.0,
            |k| (k.bole, k.wide, k.girth, k.fork, k.gap) = (0.26, 0.18, 0.7, 0.74, 0.5),
        ),
        // A slim pale stem, bare for half its height, under a small round crown.
        "trembling_aspen" => raised(
            Habit { bole: 0.5, wide: 0.155, belly: 0.5, low: 0.72, top: 0.6, round: 2.5, elev: 50.0, tip: 16.0, mass: 0.85, up: 1.0, down: 0.6, gap: 0.6, fork: 0.78, spread: 0.85, sag: 0.2, girth: 0.64, lean: 0.015, part: 0.1, slant: 0.25, ..Habit::default() },
            6.0,
            13.0,
            |k| (k.bole, k.wide, k.fork) = (0.34, 0.19, 0.8),
        ),
        _ => return None,
    })
}

/// The width of the trunk and the density of the leaves in the settings of a
/// species that has a habit, when they leave it as it is.
pub const TRUNK: f32 = 1.0;
pub const DENSITY: f32 = 0.9;

/// The habit a tree's settings name, as they shape it: where the crown
/// starts, how long the limbs are, how wide the trunk is and how dense the
/// leaves are each act against the species' own, and leave the habit as it
/// is where they are equal. None when they name none, or one this version
/// does not know.
pub fn of(p: &TreeParams) -> Option<Habit> {
    let own = named(&p.habit)?;
    let (start, length) = ((p.start / own.bole as f32) as f64, (p.length / own.wide as f32) as f64);
    let (trunk, density) = ((p.trunk / TRUNK) as f64, (p.leaf_density / DENSITY) as f64);
    let shaped = |k: Habit| Habit { bole: cl(k.bole * start, 0.02, 0.85), stem: k.stem * start, wide: cl(k.wide * length, 0.03, 0.8), girth: cl(k.girth * trunk, 0.1, 6.0), dense: cl(k.dense * density, 0.2, 2.0), ..k };
    let young = own.young.clone().map(|y| Box::new(Young { habit: shaped(y.habit.clone()), ..*y }));
    Some(Habit { young, ..shaped(own) })
}

/// The smooth tree that [`grow`](super::grow) lays for these settings, the
/// same height, stems and all: alive, or what is left of that tree dead,
/// fallen or cut down. None unless they grow it by a habit that is known.
pub fn plan_of(p: &TreeParams) -> Option<Plan> {
    if p.engine != Engine::Habit {
        return None;
    }
    let habit = of(p)?;
    let height = (p.height as f64 * (0.95 + 0.1 * Rng(p.seed ^ 0x4A2D_1A1D).f() as f64)).max(2.0);
    // (A small one has one stem only.)
    let small = if habit.stool > 0.0 { habit.stool } else { 6.0 };
    let stems = if height > small { p.stems.max(1) } else { 1 };
    let mut plan = plan(&habit, height, p.seed, stems as usize, 0);
    match p.form {
        Form::Dead => withered::dead(&mut plan),
        Form::Stump => withered::stump(&mut plan),
        Form::Fallen => withered::fallen(&mut plan),
        Form::Alive => plan.bare = p.leaf_density <= 0.0,
    }
    Some(plan)
}

/// The heights a species of a habit comes in, from the smallest up. None for
/// a name that is not known.
pub fn sizes(name: &str) -> &'static [f32] {
    match name {
        "oak" => &[5.0, 11.0, 18.0, 26.0],
        "beech" => &[5.0, 12.0, 20.0, 29.0],
        "pine" => &[5.0, 11.0, 19.0, 27.0],
        "willow" => &[5.0, 9.0, 14.0, 19.0],
        "spruce" => &[5.0, 12.0, 21.0, 31.0],
        "larch" => &[5.0, 12.0, 20.0, 28.0],
        "pale_oak" => &[5.0, 10.0, 17.0, 24.0],
        "poplar" => &[5.0, 11.0, 19.0, 27.0],
        "cherry" => &[4.0, 7.0, 10.0],
        "acacia" => &[4.0, 7.0, 11.0],
        "kapok" => &[8.0, 18.0, 30.0],
        "bush" => &[2.4, 3.6, 5.0],
        "azalea" => &[2.4, 3.6],
        "fir" => &[5.0, 12.0, 20.0, 29.0],
        "redwood" => &[8.0, 20.0, 36.0],
        "western_redcedar" => &[5.0, 13.0, 25.0, 40.0, 56.0],
        "yellow_cedar" => &[5.0, 11.0, 22.0],
        "rocky_mountain_juniper" | "pin_cherry" => &[4.0, 10.0],
        "lodgepole_pine" => &[5.0, 11.0, 18.0, 26.0],
        "ponderosa_pine" => &[5.0, 12.0, 24.0, 41.0],
        "whitebark_pine" => &[4.0, 8.5, 17.0],
        "limber_pine" | "cascara" | "pacific_crab_apple" => &[4.0, 9.0],
        "western_white_pine" => &[5.0, 14.0, 25.0, 41.0, 56.0],
        "western_larch" => &[5.0, 15.0, 31.0, 50.0, 72.0],
        "tamarack" | "alpine_larch" => &[4.0, 8.0, 13.0],
        "white_spruce" => &[5.0, 11.0, 22.0, 36.0],
        "engelmann_spruce" => &[5.0, 13.0, 26.0, 38.0, 48.0],
        "sitka_spruce" => &[5.0, 15.0, 31.0, 49.0, 64.0],
        "black_spruce" => &[2.0, 8.0, 18.0],
        "grand_fir" => &[5.0, 15.0, 31.0, 52.0, 72.0],
        "amabilis_fir" => &[5.0, 13.0, 25.0, 36.0, 44.0],
        "subalpine_fir" => &[5.0, 9.0, 18.0, 27.0, 41.0],
        "western_hemlock" => &[5.0, 11.0, 23.0, 42.0],
        "mountain_hemlock" => &[5.0, 10.0, 19.0, 27.0],
        "douglas_fir" => &[5.0, 14.0, 33.0, 54.0, 76.0],
        "western_yew" => &[4.0, 8.0, 14.0],
        "pacific_dogwood" => &[4.0, 8.0, 15.0],
        "bigleaf_maple" => &[5.0, 10.0, 21.0, 33.0],
        "douglas_maple" => &[3.0, 6.0],
        "vine_maple" | "bitter_cherry" | "mountain_alder" | "water_birch" => &[4.0, 8.0],
        "arbutus" => &[6.0, 11.0, 19.0, 28.0],
        "black_hawthorn" => &[4.0, 7.0],
        "garry_oak" => &[5.0, 12.0, 19.0],
        "choke_cherry" => &[3.0, 5.0],
        "red_alder" => &[5.0, 11.0, 20.0],
        "paper_birch" => &[5.0, 12.0, 21.0, 30.0],
        "black_cottonwood" => &[5.0, 11.0, 28.0, 38.0, 50.0],
        "balsam_poplar" => &[6.0, 12.0, 26.0],
        "trembling_aspen" => &[6.0, 11.0, 25.0],
        _ => &[],
    }
}

/// How tall a grown tree of a habit is, neither its youngest nor its
/// greatest: the third of its [`sizes`], or the last of them.
pub fn grown(name: &str) -> Option<f32> {
    let all = sizes(name);
    all.get(2).or(all.last()).copied()
}

impl Habit {
    /// How a tree of it grows that is `height` blocks tall: as a young one,
    /// as a grown one or in between, on a stem that shows.
    pub fn at(&self, height: f64) -> Habit {
        let mut kd = self.aged(height);
        if !kd.conifer() {
            kd.bole = kd.bole.max((kd.stem / height).min(0.34));
        }
        kd
    }

    fn aged(&self, height: f64) -> Habit {
        let Some(young) = &self.young else { return self.clone() };
        let t = cl((height - young.from) / (young.to - young.from), 0.0, 1.0);
        let (a, b) = (&young.habit, self);
        let mix = |of: fn(&Habit) -> f64| lerp(of(a), of(b), t);
        Habit {
            bole: mix(|k| k.bole),
            wide: mix(|k| k.wide),
            belly: mix(|k| k.belly),
            low: mix(|k| k.low),
            top: mix(|k| k.top),
            round: mix(|k| k.round),
            tiers: b.tiers,
            elev: mix(|k| k.elev),
            tip: mix(|k| k.tip),
            mass: mix(|k| k.mass),
            up: mix(|k| k.up),
            down: mix(|k| k.down),
            hang: mix(|k| k.hang),
            gap: mix(|k| k.gap),
            dense: mix(|k| k.dense),
            crest: mix(|k| k.crest),
            grown: mix(|k| k.grown),
            point: mix(|k| k.point),
            fork: mix(|k| k.fork),
            spread: mix(|k| k.spread),
            sag: mix(|k| k.sag),
            weep: mix(|k| k.weep),
            strand: mix(|k| k.strand),
            odd: mix(|k| k.odd),
            girth: mix(|k| k.girth),
            lean: mix(|k| k.lean),
            wander: mix(|k| k.wander),
            part: mix(|k| k.part),
            slant: mix(|k| k.slant),
            stool: b.stool,
            whorl: mix(|k| k.whorl),
            full: mix(|k| k.full),
            settle: mix(|k| k.settle),
            lift: mix(|k| k.lift),
            rise: mix(|k| k.rise),
            fan: mix(|k| k.fan),
            spire: mix(|k| k.spire),
            twigs: mix(|k| k.twigs),
            close: mix(|k| k.close),
            stem: mix(|k| k.stem),
            walk: mix(|k| k.walk),
            sky: mix(|k| k.sky),
            fins: mix(|k| k.fins),
            young: None,
        }
    }

    /// Whether it is a conifer, with boughs in place of masses and limbs.
    pub fn conifer(&self) -> bool {
        self.whorl > 0.0
    }

    /// Whether its crown is a column, one close body of leaves from its tip
    /// down.
    pub(super) fn column(&self) -> bool {
        self.crest > 0.8
    }

    /// How high over the ground the masses of a tree `height` blocks tall
    /// start at the least: one walks under a grown one, but for a shrub.
    pub(super) fn clear(&self, height: f64) -> f64 {
        let grown = (if self.strand > 0.0 { 0.4 } else { self.walk } * height).max(3.0);
        match height {
            _ if self.stem <= 0.0 => 0.8,
            h if h < 6.0 => lerp(0.8, 1.6, cl((h - 3.2) / 1.3, 0.0, 1.0)),
            h => lerp(1.6, grown, cl((h - 6.0) / 7.0, 0.0, 1.0)),
        }
    }

    /// How far the longest boughs of a conifer reach, `height` blocks tall.
    pub(super) fn reach(&self, height: f64) -> f64 {
        (height * self.wide).max((0.3 * height).min(1.2))
    }

    /// How wide the crown is at `u` up it, against its widest.
    fn width(&self, u: f64) -> f64 {
        if u < self.belly { lerp(self.low, 1.0, cl(u / self.belly, 0.0, 1.0).sqrt()) } else { 1.0 - (1.0 - self.top) * ((u - self.belly) / (1.0 - self.belly)).powf(self.round) }
    }
}

/// A stem: a line up from the ground, and how thick it is at each height.
#[derive(Debug, Clone, PartialEq)]
pub struct Stem {
    /// How tall it is.
    pub height: f64,
    /// Its half width low down, over the flare of its foot.
    pub girth: f64,
    /// The block it stands in, a [great](Stem::great) one the south-east of
    /// its four. The stems of a clump stand round one corner.
    pub foot: (i32, i32),
    /// How high it parts into its topmost limbs.
    pub fork: f64,
    /// How high it goes on as one of them, into the highest mass of leaves.
    pub end: f64,
    /// Whether it does part, rather than run on to the top.
    pub split: bool,
    /// How high it goes up before its leaves start.
    pub leafless: f64,
    /// How far aside of its line it ends.
    aside: [f64; 2],
    line: Line,
}

/// The line a stem follows.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    /// A stem by itself. It leans by a step along a diagonal of the grid,
    /// taken little by little between two heights so that no elbow shows,
    /// and wanders over that.
    /// It starts from the middle of a block, or a great one from a corner of
    /// four.
    Lone { start: f64, side: [f64; 2], step: f64, from: f64, to: f64, turn: f64, sway: f64, height: f64 },
    /// One of a clump. It leaves the others low down, the way `round`, and
    /// straightens up `out` away at the height `to`, the sooner the higher
    /// `bend` is.
    Parted { round: f64, out: f64, to: f64, bend: f64, turn: f64, sway: f64, height: f64 },
}

impl Line {
    fn at(&self, z: f64) -> [f64; 2] {
        match *self {
            Line::Lone { start, side, step, from, to, turn, sway, height } => {
                let t = cl((z - from) / (to - from), 0.0, 1.0);
                let s = step * t * t * (3.0 - 2.0 * t);
                let v = sway * (turn + z / height * 5.0).sin() * cl((z - to) / (0.3 * height), 0.0, 1.0);
                [start + side[0] * s + v * turn.cos(), start + side[1] * s + v * turn.sin()]
            }
            Line::Parted { round, out, to, bend, turn, sway, height } => {
                let t = cl(z / to, 0.0, 1.0);
                let s = 0.3 + (out - 0.3) * (1.0 - (1.0 - t).powf(bend));
                let v = sway * (turn + z / height * 5.0).sin() * cl((z - 0.4 * height) / (0.3 * height), 0.0, 1.0);
                [round.cos() * s + v * turn.cos(), round.sin() * s + v * turn.sin()]
            }
        }
    }
}

impl Stem {
    fn new(height: f64, girth: f64, foot: (i32, i32), line: Line) -> Stem {
        Stem { height, girth, foot, fork: height - 1.0, end: height - 1.0, split: false, leafless: 0.0, aside: [0.0; 2], line }
    }

    /// Whether it is so thick that it stands round the corner of four
    /// blocks rather than in one.
    pub fn great(&self) -> bool {
        self.girth > GREAT
    }

    /// Where its middle is at the height `z`.
    pub fn at(&self, z: f64) -> [f64; 2] {
        let [x, y] = self.line.at(z.min(self.end));
        let t = cl((z - self.fork) / (self.end - self.fork).max(0.5), 0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        [x + self.aside[0] * t, y + self.aside[1] * t]
    }

    /// How far up it a point at `t` of `of` its height counts as, for its
    /// girth: a trunk keeps that as far as it is bare and thins among its
    /// leaves, where no step shows. (A slim one that leans draws in on the
    /// side that it leaves: at one width it would go up by steps.)
    fn held(&self, t: f64, of: f64) -> f64 {
        const HELD: f64 = 0.3;
        let bare = self.leafless / self.height / of;
        let leans = matches!(self.line, Line::Lone { step, .. } if step > 0.0);
        let most = if leans && self.girth < 0.62 { 0.0 } else { cl((bare * of - 0.12) / 0.13, 0.0, 1.0) };
        if most <= 0.0 || bare >= 0.97 {
            return t;
        }
        lerp(t, if t < bare { HELD * t } else { HELD * bare + (1.0 - HELD * bare) * (t - bare) / (1.0 - bare) }, most)
    }

    /// Its half width at the height `z`: it never grows going up.
    pub fn radius(&self, z: f64) -> f64 {
        let t = cl(z / self.height, 0.0, 1.0);
        let foot = self.girth * 0.42 * (-z.max(0.0) / (0.45 + 0.02 * self.height)).exp();
        if !self.split {
            return (self.girth * (1.0 - self.held(t, 1.0).powf(1.15)).powf(0.9) + foot).max(0.045);
        }
        // (A stem that parts carries all its limbs up to there: it thins by
        // less, then parts. One that parts near its top has let most of them
        // go by then.)
        let less = lerp(0.42, 0.74, cl((self.fork / self.height - 0.74) / 0.12, 0.0, 1.0));
        if z <= self.fork {
            return self.girth * (1.0 - less * self.held(cl(z, 0.0, self.height) / self.fork, self.fork / self.height).powf(1.1)) + foot;
        }
        (self.girth * 0.81 * (1.0 - less) * (1.0 - cl((z - self.fork) / (self.height - self.fork), 0.0, 1.0)).powf(0.8)).max(0.045)
    }

    /// The point of its middle at the height `z`.
    pub fn point(&self, z: f64) -> [f64; 3] {
        let [x, y] = self.at(z);
        [x, y, z]
    }
}

/// A mass of leaves.
#[derive(Debug, Clone, PartialEq)]
pub struct Mass {
    /// Its middle.
    pub at: [f64; 3],
    /// Its half width, and how far it goes over and under its middle.
    pub wide: f64,
    pub up: f64,
    pub down: f64,
    /// The stem it belongs to, and the limb that holds it: none for the
    /// body round a stem's top.
    pub stem: usize,
    pub limb: Option<usize>,
    /// Whether it is that body, which draws to a point.
    pub crest: bool,
    /// Its place among the domes a stem that parts ends in, 1 the highest; 0
    /// for any other.
    pub top: u8,
    /// Whether the crown of a broadleaf that thins upwards ends in it.
    pub tip: bool,
}

impl Mass {
    /// Where the point `v` is in it: 0 at its middle, 1 at its edge, more
    /// outside, were it `more` blocks larger all round. Its top is a dome
    /// that draws in, not a shelf.
    pub fn depth(&self, habit: &Habit, v: [f64; 3], more: f64) -> f64 {
        self.inside(habit, v, more, more)
    }

    /// The same, were it `more` blocks wider and `tall` blocks taller each
    /// way.
    pub(super) fn inside(&self, habit: &Habit, v: [f64; 3], more: f64, tall: f64) -> f64 {
        let (d, dz) = (flat(v[0] - self.at[0], v[1] - self.at[1]), v[2] - self.at[2]);
        if dz >= 0.0 {
            let q = dz / (self.up + tall);
            if self.crest {
                let w = (self.wide + more) * (1.0 - habit.point * cl(q, 0.0, 1.0).powf(1.1));
                return (sq(d / w.max(0.3)) + q.powf(5.0)).sqrt();
            }
            return ((d / (self.wide + more)).powf(1.4) + q.powf(1.45)).powf(0.71);
        }
        let q = -dz / (self.down + tall);
        let w = (self.wide + more) * (1.0 - habit.hang * cl(q, 0.0, 1.0).powf(1.3));
        (sq(d / w.max(0.25)) + q * q).sqrt()
    }

    /// The columns of blocks its leaves may be in, and the levels.
    pub(super) fn columns(&self) -> impl Iterator<Item = (i32, i32)> {
        let (n, (x, y, _)) = (self.wide as i32 + 2, cell(self.at));
        (x - n..=x + n).flat_map(move |x| (y - n..=y + n).map(move |y| (x, y)))
    }
    pub(super) fn levels(&self) -> std::ops::RangeInclusive<i32> {
        (self.at[2] - self.down).floor() as i32 - 2..=(self.at[2] + self.up).floor() as i32 + 2
    }

    /// How much sky lies between it and another of half width `k` that
    /// would stand at `v`; below 0 they run into each other.
    fn sky(&self, habit: &Habit, v: P3, k: f64) -> f64 {
        let (d, dz) = (flat(self.at[0] - v[0], self.at[1] - v[1]), v[2] - self.at[2]);
        let across = self.wide + k;
        let along = if dz > 0.0 { self.up + k * habit.down } else { self.down + k * habit.up };
        let far = (d * d + dz * dz).sqrt();
        far - if far > 1e-6 { 1.0 / (sq(d / far / across) + sq(dz / far / along)).sqrt() } else { across }
    }
}

/// A limb: a bent line from the wood it leaves out to its mass of leaves.
#[derive(Debug, Clone, PartialEq)]
pub struct Limb {
    /// The points of its line, the wood it leaves first: x, y, z and its
    /// half width there. The first lies inside that wood.
    pub line: Vec<[f64; 4]>,
    /// The mass it holds.
    pub mass: usize,
    pub stem: usize,
    /// The limb it forks from; none for one that leaves the stem.
    pub of: Option<usize>,
    /// How many limbs fork from it.
    pub forks: usize,
}

/// A conifer's bough: a fan of twigs along a line that leaves the stem,
/// sinks and lifts again at its tip.
#[derive(Debug, Clone, PartialEq)]
pub struct Bough {
    /// Where it leaves the stem, on its middle.
    pub at: [f64; 3],
    /// The way it goes, in radians from the east towards the south.
    pub way: f64,
    pub length: f64,
    /// How far up the crown it grows, 0 to 1.
    pub up: f64,
    /// A share of its own, 0 to 1, for what is left to chance along it.
    pub chance: f64,
    settle: f64,
    lift: f64,
    rise: f64,
    fan: f64,
}

impl Bough {
    /// The point of its line `d` blocks out from the stem.
    pub fn point(&self, d: f64) -> [f64; 3] {
        let f = d / self.length.max(1e-3);
        let sinks = self.settle * self.length * 0.55 * f * f * (1.15 - self.up);
        let z = self.at[2] + lerp(-0.04, self.rise, self.up) * d - sinks + self.lift * sq((f - 0.7).max(0.0)) * self.length * (1.0 - self.up * 0.6) * 1.6;
        [self.at[0] + self.way.cos() * d, self.at[1] + self.way.sin() * d, z]
    }

    /// How far its twigs reach to each side of its line, `d` blocks out.
    pub fn half(&self, d: f64) -> f64 {
        if self.length > 2.4 { self.length * self.fan * (PI * cl(d / self.length, 0.0, 1.0).powf(0.85)).sin() } else { 0.0 }
    }
}

/// A buttress: a thin wall of root that leaves the trunk over a man's head and
/// runs out along the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fin {
    /// The side of the trunk it leaves by, and how far across from the
    /// trunk's middle.
    pub way: (i32, i32),
    pub across: f64,
    /// How high it leaves the trunk, and how far out of its bark it ends.
    pub height: f64,
    pub reach: f64,
}

impl Fin {
    /// What is left of its height halfway through each of `n` steps out from
    /// the trunk: it falls steeply, then runs out.
    fn falls(&self, n: usize) -> impl Iterator<Item = f64> {
        let high = self.height;
        (0..n).map(move |i| high * (1.0 - (i as f64 + 0.5) / (n as f64 + 0.5)).powf(1.7))
    }

    /// How high it stands at each half block out from the trunk, in half
    /// blocks.
    pub(super) fn halves(&self) -> Vec<i32> {
        self.falls(((2.0 * self.reach + 0.5) as usize).max(1)).map(|h| ((2.0 * h + 0.5) as i32).max(1)).collect()
    }

    /// How high it stands at each block out from the trunk.
    pub(super) fn blocks(&self) -> Vec<i32> {
        self.falls(((self.reach + 0.4) as usize).max(1)).map(|h| ((h + 0.4) as i32).max(1)).collect()
    }

    /// Where it leaves the trunk of `stem`, on its foot.
    pub(super) fn foot(&self, stem: &Stem) -> [f64; 2] {
        let [x, y] = stem.at(0.5);
        [x + self.way.1.abs() as f64 * self.across, y + self.way.0.abs() as f64 * self.across]
    }
}

/// A smooth tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// How it grows at its height.
    pub habit: Habit,
    pub height: f64,
    /// Whether it is nearly past its young years, however small its kind.
    pub grown: bool,
    pub seed: u64,
    pub stems: Vec<Stem>,
    /// The buttresses its trunk stands on.
    pub fins: Vec<Fin>,
    /// A broadleaf's or a pine's leaves, and the limbs that hold them.
    pub masses: Vec<Mass>,
    pub limbs: Vec<Limb>,
    /// A conifer's boughs, from the lowest up.
    pub boughs: Vec<Bough>,
    /// Whether it has no leaves.
    pub bare: bool,
    /// How high its stems go where they are broken or cut.
    pub cut: Option<f64>,
    /// What lies on the ground of one that fell.
    pub fallen: Option<Fallen>,
}

impl Plan {
    /// The level whose logs show their rings: the top of a stump. (A tree
    /// that broke higher up is closed with bark there.)
    pub(super) fn sawn(&self) -> i32 {
        self.cut.filter(|&c| self.fallen.is_some() || c <= 0.5 * self.height).map_or(i32::MAX, |c| c.round() as i32 - 1)
    }

    /// How low the curtain of a weeping crown hangs at (x, y): to a block or
    /// two over the ground, ragged, but for a gap or two that open on the
    /// stem, and near the stem.
    pub fn hangs(&self, x: f64, y: f64) -> f64 {
        let [cx, cy] = self.stems[0].at(0.4 * self.height);
        let (round, out) = ((y - cy).atan2(x - cx), flat(x - cx, y - cy) / (self.height * self.habit.wide).max(1.0));
        let gap = noise(3.0 + 1.6 * round.cos(), 3.0 + 1.6 * round.sin(), 7.7, self.seed ^ 0x3B4);
        let ragged = noise((x - 0.5) * 0.9, (y - 0.5) * 0.9, 3.1, self.seed ^ 0x3B6).powf(1.5);
        0.5 + self.height * (0.1 * ragged + 0.4 * cl((gap - 0.6) / 0.08, 0.0, 1.0).max(cl((0.45 - out) / 0.2, 0.0, 1.0)))
    }

    /// Where the point `v` is in the mass that it is deepest in (see
    /// [`Mass::depth`]).
    pub(super) fn depth(&self, v: [f64; 3], more: f64) -> f64 {
        self.masses.iter().map(|m| m.depth(&self.habit, v, more)).fold(f64::INFINITY, f64::min)
    }

    /// How far the leaves of the mass `i` stand higher or lower over the
    /// column (x, y), by up to half of `most`: neither its top nor its
    /// underside is a level row.
    pub(super) fn ruffle(&self, i: usize, x: i32, y: i32, most: f64) -> f64 {
        if most == 0.0 { 0.0 } else { (noise(x as f64 * 0.8, y as f64 * 0.8, i as f64 * 7.3, self.seed ^ 0x3A7) - 0.5) * most }
    }

    /// How much farther out than its edge the leaves of a mass end at the
    /// block `k`, or less far.
    pub(super) fn grain(&self, k: Key) -> f64 {
        (noise(k.0 as f64 * 0.9, k.1 as f64 * 0.9, k.2 as f64 * 0.9, self.seed ^ 0x3A3) - 0.5) * 0.34
    }

    /// How many leaves may hang in a strand under the one at `k`: none but
    /// under the outside of a mass, and not under all there. In a weeping
    /// crown they hang from all of it but its middle, `rim` of the way out:
    /// some, none beside another, down to the hem of the curtain, the others
    /// less far, so that one sees between them.
    pub(super) fn strand(&self, k: Key, rim: f64) -> i32 {
        let (kd, v) = (&self.habit, middle(k));
        let mut best: Option<(f64, &Mass)> = None;
        for m in &self.masses {
            let d = m.depth(kd, v, 0.0);
            if best.is_none_or(|b| by(d, b.0).is_lt()) {
                best = Some((d, m));
            }
        }
        let Some((_, m)) = best else { return 0 };
        let out = flat(v[0] - m.at[0], v[1] - m.at[1]) / m.wide;
        if kd.strand > 0.0 {
            let of = |x: i32, y: i32| chance((k.0 + x, k.1 + y, 1), self.seed ^ 0x3B5);
            let q = of(0, 0);
            let leads = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(x, y)| q > of(x, y));
            let share = if leads { 1.0 } else { 0.25 + 0.5 * (q * 7.0).fract() };
            return if out < rim { 0 } else { ((k.2 as f64 - self.hangs(v[0], v[1])) * share * kd.strand).max(0.0) as i32 };
        }
        if m.crest || out < 0.5 || chance(k, self.seed ^ 0x3B1) > kd.weep {
            return 0;
        }
        1 + (chance(k, self.seed ^ 0x3B2) * (0.6 + self.height / 22.0)) as i32
    }

    /// The lowest level that a strand hangs to.
    pub(super) fn lowest(&self) -> f64 {
        if self.habit.strand > 0.0 { 1.0 } else { (0.62 * self.habit.bole * self.height).max(self.habit.clear(self.height) - 0.5).max(1.0) }
    }

    /// How far the edge of the large mass `i` bulges at the block `k`, or
    /// draws in: bays and knobs two or three blocks wide.
    pub(super) fn bulge(&self, i: usize, k: Key) -> f64 {
        let m = &self.masses[i];
        if m.crest || self.habit.strand > 0.0 {
            return 0.0;
        }
        (noise(k.0 as f64 * 0.42, k.1 as f64 * 0.42, k.2 as f64 * 0.5 + i as f64 * 5.1, self.seed ^ 0x3A9) - 0.5) * 0.75 * cl((m.wide - 1.3) / 1.2, 0.0, 1.0)
    }
}

/// How tall a broadleaf is at the most whose crown is one mass of leaves.
const SAPLING: f64 = 4.4;
/// How tall a young one is at the most, whose masses are few and low.
const YOUNG: f64 = 6.5;
/// The golden angle: ways round that never line up.
pub(super) const GOLD: f64 = 2.399963;
/// The half width at the foot from which a trunk stands round the corner of
/// four blocks.
const GREAT: f64 = 0.58;

/// The buttresses of a tree whose kind has them, once it is grown: three to
/// six, no two of one size, all round its trunk.
fn fins(kd: &Habit, height: f64, seed: u64, stem: &Stem) -> Vec<Fin> {
    if kd.fins <= 0.0 || height < 13.0 {
        return Vec::new();
    }
    let mut rng = Rng(seed ^ 0x900B);
    let mut draw = || rng.f() as f64;
    let first = (draw() * 4.0) as usize;
    let n = if stem.great() { 5 } else { 3 } + (draw() * 2.0) as usize;
    let mut own: [Option<f64>; 4] = [None; 4];
    (0..n)
        .map(|j| {
            let side = (first + j) % 4;
            // (A second one on a side stands apart from the first.)
            let across = own[side].map_or_else(|| if draw() < 0.5 { 0.25 } else { -0.25 }, |a: f64| -3.0 * a);
            own[side].get_or_insert(across);
            let high = kd.fins * height * (0.09 + 0.06 * draw()) * if j < 4 { 1.0 } else { 0.7 };
            Fin { way: [(1, 0), (0, 1), (-1, 0), (0, -1)][side], across, height: high, reach: (high * (0.6 + 0.25 * draw()) + 0.1).max(0.75) }
        })
        .collect()
}

/// The smooth tree of `habit`, `height` blocks tall, that grows from `seed`
/// on `stems` stems (1 to 4, a conifer always on one), turned by quarters of
/// a turn.
pub fn plan(habit: &Habit, height: f64, seed: u64, stems: usize, turn: usize) -> Plan {
    let mut kd = habit.at(height);
    let n = if kd.conifer() { 1 } else { stems.clamp(1, 4) };
    let mut rng = Rng(seed);
    let stems = stand(&kd, height, n, &mut rng, turn);
    // The crown's half width, the usual half width of a mass and the middle
    // of the clump.
    let wide = (height * kd.wide).max(1.75) * if n == 1 { 1.0 } else { 0.86 };
    kd.gap *= cl(0.25 + 0.75 * (height - 6.0) / 14.0, 0.25, 1.0);
    let size = kd.mass * cl(1.0 + 0.05 * height, 1.2, 2.6);
    let mid = [0, 1].map(|i| stems.iter().fold(0.0, |sum, s| sum + s.at(0.6 * s.height)[i]) / n as f64);
    // (A young willow is one little fountain.)
    let parts = kd.fork < 1.0 && height > if kd.strand > 0.0 { YOUNG } else { SAPLING };
    let fins = if n == 1 { fins(&kd, height, seed, &stems[0]) } else { Vec::new() };
    let grown = height >= habit.young.as_ref().map_or(7.0, |y| (0.85 * y.to).max(7.0));
    let mut p = Plan { habit: kd, height, grown, seed, stems, fins, masses: Vec::new(), limbs: Vec::new(), boughs: Vec::new(), bare: false, cut: None, fallen: None };
    if p.habit.conifer() {
        whorls(&mut p, &mut rng);
        let low = p.boughs.iter().map(|b| b.at[2]).reduce(f64::min).unwrap_or(0.0);
        p.stems.iter_mut().for_each(|s| s.leafless = low);
        return p;
    }
    let crown = Crown { wide, size, mid };
    if parts {
        lobes(&mut p, &crown, &mut rng);
    } else {
        body(&mut p, &crown, &mut rng);
    }
    for (i, s) in p.stems.iter_mut().enumerate() {
        s.leafless = p.masses.iter().filter(|m| m.stem == i).map(|m| m.at[2] - m.down + 0.4).reduce(f64::min).unwrap_or(0.0);
    }
    branch(&mut p, parts);
    p
}

/// What the masses of a crown are placed by: its half width, the usual half
/// width of a mass and the middle of the clump of stems.
struct Crown {
    wide: f64,
    size: f64,
    mid: [f64; 2],
}

impl Crown {
    /// How far out a mass of a stem that is at `x`, `y` stands, the way
    /// `round`: less on the side of the other stems.
    fn out(&self, stems: usize, x: f64, y: f64, round: f64) -> f64 {
        if stems < 2 {
            return 1.0;
        }
        let (tx, ty) = (self.mid[0] - x, self.mid[1] - y);
        1.0 - 0.42 * ((round.cos() * tx + round.sin() * ty) / flat(tx, ty).max(0.5)).max(0.0)
    }
}

/// The stems, from the ground up.
fn stand(kd: &Habit, h: f64, n: usize, rng: &mut Rng, turn: usize) -> Vec<Stem> {
    let mut f = || rng.f() as f64;
    let girth = cl((0.021 * h + 0.07) * kd.girth, 0.09, 1.2);
    if n == 1 {
        let q = (f() * 4.0) as usize;
        let side = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]][(q + turn) % 4];
        let step = kd.lean * h * (0.6 + 0.8 * f());
        let step = if step < 0.55 { 0.0 } else { step.min(1.0) };
        let (from, to, turn) = (0.06 * h, (0.5 + 0.12 * f()) * h, f() * TAU);
        let sway = kd.wander * cl((h - 9.0) / 12.0, 0.0, 1.0);
        let start = if girth > GREAT { 0.0 } else { 0.5 };
        return vec![Stem::new(h, girth, (0, 0), Line::Lone { start, side, step, from, to, turn, sway, height: h })];
    }
    // (Drawn and left: a clump's turn once came from here.)
    f();
    (0..n)
        .map(|i| {
            let mut side = [[1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, 1.0f64]][i];
            for _ in 0..turn % 4 {
                side = [-side[1], side[0]];
            }
            // (The first is the tallest.)
            let height = h * if i == 0 { 1.0 } else { lerp(0.7, 0.84, cl((h - 8.0) / 12.0, 0.0, 1.0)) + 0.12 * f() };
            let mut round = side[1].atan2(side[0]);
            if n > 2 {
                let aside = (f() * 2.0 - 1.0) * 0.3;
                round += if i % 3 == 2 { aside } else { 0.0 };
            }
            let out = kd.part * h * (0.85 + 0.3 * f()) * if n == 2 { 1.0 } else { 1.05 };
            let (to, turn) = ((0.62 + 0.1 * f()) * height, f() * TAU);
            let sway = kd.wander * 0.7 * cl((h - 9.0) / 12.0, 0.0, 1.0);
            let bend = cl(kd.slant * to / (out - 0.3).max(0.3), 1.3, 5.0);
            let foot = (if side[0] > 0.0 { 0 } else { -1 }, if side[1] > 0.0 { 0 } else { -1 });
            Stem::new(height, girth * if i == 0 { 0.88 } else { 0.78 }, foot, Line::Parted { round, out, to, bend, turn, sway, height })
        })
        .collect()
}

/// The boughs of a conifer, whorl after whorl up to its tip, none quite
/// level with its neighbour nor as long.
fn whorls(p: &mut Plan, rng: &mut Rng) {
    let (h, kd, st) = (p.height, &p.habit, &p.stems[0]);
    let mut f = || rng.f() as f64;
    let foot = (h * kd.bole).max(1.0);
    let up = |z: f64| cl((z - foot) / (h - foot), 0.0, 1.0);
    let wide = kd.reach(h);
    // (A small one's tip is as short as it is.)
    let top = h - lerp(0.5, 2.4, cl((h - 2.0) / 6.0, 0.0, 1.0));
    let (mut z, mut turn) = (foot, f() * TAU);
    while z < top - 0.3 {
        let u = up(z);
        let r = wide * (1.0 - u).powf(kd.full) * (1.0 - 0.22 * (1.0 - u / 0.1).max(0.0).powf(1.5));
        let many = [(1.7, 4.0), (2.7, 5.0), (3.8, 6.0), (5.0, 7.0)].into_iter().find(|n| r < n.0).map_or(9.0, |n| n.1);
        let n = ((many * kd.dense + 0.5) as usize).max(3);
        for i in 0..n {
            let way = turn + TAU * (i as f64 + (f() * 2.0 - 1.0) * 0.22) / n as f64;
            let length = r * (1.0 + (f() * 2.0 - 1.0) * kd.odd) + 0.35;
            let from = z + (f() * 2.0 - 1.0) * 0.35 * kd.whorl * if r > 1.6 { 1.0 } else { 0.5 };
            let mut b = Bough { at: st.point(from), way, length, up: u, chance: f(), settle: kd.settle, lift: kd.lift, rise: kd.rise, fan: kd.fan };
            // (The lowest ones hang to just over the ground, not into it.)
            let low = (1..=4).map(|j| b.point(length * j as f64 / 4.0)[2]).fold(f64::MAX, f64::min);
            if low < 1.08 {
                b.at = st.point(from + 1.08 - low);
            }
            p.boughs.push(b);
        }
        turn += GOLD + (f() * 2.0 - 1.0) * 0.3;
        z += lerp(kd.whorl, 1.0, u.powf(0.8)) * (0.9 + 0.2 * f());
    }
}

/// One more mass of half width `k`, the stem's `stem`, with its middle at
/// `at`.
fn put(masses: &mut Vec<Mass>, kd: &Habit, stem: usize, at: P3, k: f64) {
    masses.push(Mass { at, wide: k, up: k * kd.up, down: k * kd.down, stem, limb: None, crest: false, top: 0, tip: false });
}

/// The crown of a broadleaf whose stem parts: two or three uneven domes at
/// the top of each stem, then a few large masses and many smaller ones where
/// there is room, none of one size with its neighbour, some hanging out and
/// down, and openings between them where the limbs and the sky show.
fn lobes(p: &mut Plan, crown: &Crown, rng: &mut Rng) {
    let (h, n, kd) = (p.height, p.stems.len(), p.habit.clone());
    let mut f = || rng.f() as f64;
    let through = crown.wide > 2.6 * crown.size;
    // A narrow crown that thins upwards ends in a tip: its highest dome is
    // small and tall, the next one wider.
    let peak = h > 9.0 && !through && kd.top <= 0.6 && kd.strand == 0.0 && !kd.column();
    let mut tops = Vec::new();
    for (si, st) in p.stems.iter().enumerate() {
        let (tall, low) = (st.height, kd.bole * st.height);
        let fork = lerp(tall, kd.fork * tall, cl((h - YOUNG) / 5.0, 0.0, 1.0));
        let (k, a) = (crown.size * (0.95 + 0.25 * f()), f() * TAU);
        let domes = if h > 14.0 { (2 + (f() * 1.6) as usize).min(3) } else { 2 };
        // One a little aside of the stem, then one or two lower round it.
        for j in 0..domes {
            let nth = j as f64;
            let (first, next) = if peak { (0.62, 0.98) } else { (1.0, 0.92) };
            let q = (k * if j == 0 { first } else { next - 0.16 * nth + 0.12 * (f() * 2.0 - 1.0) }).max(1.05);
            let up = kd.up * if peak && j == 0 { 1.4 } else { 1.0 };
            let z = tall - q * up - if j == 0 { 0.0 } else { (0.1 + 0.09 * nth) * (tall - low) * (0.8 + 0.5 * f()) };
            let [x, y] = st.at(z.min(fork));
            let e = if j == 0 { q * (0.35 + 0.25 * f()) } else { q * (0.95 + 0.3 * f()) };
            let mut b = a + nth * (2.3 + 0.5 * (f() * 2.0 - 1.0));
            if n > 1 {
                // (Away from the other stems, turned at least across.)
                let away = (y - crown.mid[1]).atan2(x - crown.mid[0]);
                b = away + ((b - away + PI).rem_euclid(TAU) - PI) * 0.55;
            }
            if j == 0 {
                tops.push((fork, p.masses.len(), b));
            }
            put(&mut p.masses, &kd, si, [x + b.cos() * e, y + b.sin() * e, z], q);
            let m = p.masses.last_mut().unwrap();
            // (A pine's highest is a bunch on its bare stem.)
            (m.up, m.top, m.tip) = (q * up, j as u8 + 1, peak && j == 0 && kd.stem > 1.5);
        }
    }
    // Each stem parts under its highest dome and goes on into it.
    for (st, &(fork, m, _)) in p.stems.iter_mut().zip(&tops) {
        let m = &p.masses[m];
        let end = m.at[2] + 0.15 * m.up;
        let [x, y] = st.line.at(end);
        (st.fork, st.end, st.aside, st.split) = (fork.min(end - 1.6), end, [m.at[0] - x, m.at[1] - y], true);
    }
    // A young one has three more round its stem, from as low as one walks
    // under.
    if h <= YOUNG && kd.stem > 0.0 {
        let (turn, foot) = (f() * TAU, kd.clear(h));
        for (j, up) in [0.0, 0.4, 0.9].into_iter().enumerate() {
            let (nth, st) = (j as f64, &p.stems[j % n]);
            let k = (crown.wide * (0.6 - 0.05 * nth + 0.08 * (f() * 2.0 - 1.0))).max(0.95);
            let room = st.height - foot - k * (kd.up + kd.down) - 0.25;
            let z = (foot + k * kd.down + up * room * (0.8 + 0.4 * f())).min(st.height - 0.25 - k * kd.up);
            let [x, y] = st.at(z);
            let e = (crown.wide * (1.1 + 0.12 * (f() * 2.0 - 1.0)) - 0.6 * k).max(0.6 * k);
            let b = turn + nth * (2.1 + 0.25 * (f() * 2.0 - 1.0));
            put(&mut p.masses, &kd, j % n, [x + b.cos() * e, y + b.sin() * e, z], k);
        }
        return;
    }
    // The openings go from one side of the crown to the other, one above the
    // next and turned from it: the way of each, and how far up it is. A
    // narrow crown has bays on one side: right through, they would cut it in
    // storeys.
    let many = cl((h - 8.0) / 5.0 + 1.0, 0.0, 4.0) as usize;
    let (turn, highest) = if through { (PI * 0.38, 0.86) } else { (GOLD, 0.72) };
    let first = f() * TAU;
    let open: Vec<(f64, f64)> = (0..many).map(|j| (first + j as f64 * turn + 0.3 * (f() * 2.0 - 1.0), (j as f64 + 0.35 + 0.4 * f()) / many as f64 * highest)).collect();
    // (The way each mass lies out from its stem.)
    let mut ways: Vec<f64> = vec![0.0; p.masses.len()];
    for (go, (size, tries, sky)) in [(1.72, 22.0, 1.0), (1.1, 90.0, 0.8), (0.7, 220.0, 0.55), (0.5, 200.0, 0.45)].into_iter().enumerate() {
        for _ in 0..(tries * (0.6 + 0.4 * n as f64) * kd.dense) as usize {
            let si = (f() * n as f64) as usize % n;
            let st = &p.stems[si];
            let (tall, low) = (st.height, kd.bole * st.height);
            let (u, a) = (f().powf(if go == 0 { 1.3 } else { 0.9 }), f() * TAU);
            let k = (crown.size * lerp(1.0, size, kd.spread) * (1.0 + 0.12 * (f() * 2.0 - 1.0)) * (1.06 - 0.22 * u)).max(0.95);
            let mut z = low + u * (tall - low) * 0.93;
            let [x, y] = st.at(z.min(kd.fork * tall));
            let reach = crown.wide * kd.width(u) * (1.0 + kd.odd * (f() * 2.0 - 1.0));
            let k = k.min(0.45 + 0.62 * reach);
            let mut e = reach - 0.62 * k * (1.0 + 0.5 * f() * if go > 1 { 1.0 } else { 0.0 });
            // (Near the top of a wide crown they are spread over it.)
            let over = f();
            if u > 0.7 && reach > 2.5 * k {
                e *= over.sqrt();
            }
            e = e.max(0.55 * k);
            if (go == 1 || go == 2) && f() < kd.sag && u < 0.75 {
                e += 0.5 * k;
                z -= 0.55 * k;
            }
            e *= crown.out(n, x, y, a);
            // (No two one over the other reach as far out: that is a wall.)
            let asked = e;
            for (o, way) in p.masses.iter().zip(&ways) {
                if o.stem == si && o.top == 0 && (o.at[2] - z).abs() <= 1.6 * (o.wide + k) && (way - a).cos() >= 0.6 {
                    let past = e + k - flat(o.at[0] - x, o.at[1] - y) - o.wide;
                    // (One moved a block out from another often stands even
                    // with a third: the rounding of a machine must not
                    // choose which way it goes.)
                    if past.abs() < 0.999 {
                        e += if past > 0.001 { 1.0 - past } else { -1.0 - past };
                    }
                }
            }
            e = e.min(asked.max(1.25 * reach - 0.6 * k));
            if e < 0.4 * k {
                continue;
            }
            if z - k * kd.down < (low - 1.3 - 0.05 * h).max(kd.clear(h)) || z + k * kd.up > tall - 0.25 {
                continue;
            }
            let (dx, dy) = (a.cos() * e, a.sin() * e);
            let bare = |&(b, v): &(f64, f64)| {
                let (on, aside) = (b.cos() * dx + b.sin() * dy, b.cos() * dy - b.sin() * dx);
                (z - low - v * (tall - low)).abs() < 0.55 * k + 0.05 * h && aside.abs() < 0.7 * k + 0.05 * h && (through || on > 0.0)
            };
            if open.iter().any(bare) {
                continue;
            }
            // (Leaves set denser or sparser bring the masses nearer or
            // farther apart.)
            let (at, sky) = ([x + dx, y + dy, z], kd.gap * sky / kd.dense);
            if p.masses.iter().all(|m| m.sky(&kd, at, k) >= sky) {
                put(&mut p.masses, &kd, si, at, k);
                ways.push(a);
            }
        }
    }
    // Sprigs line the stem under a tip as far down as other leaves do: it
    // would be a ball on a mast.
    for &(fork, top, turn) in tops.iter().filter(|_| peak) {
        let (to, down, stem) = (p.masses[top].at, p.masses[top].down, p.masses[top].stem);
        let (st, mut a, mut z) = (&p.stems[stem], turn + PI, to[2] - down - 0.2);
        let from = st.at(fork);
        while z > fork - 0.1 * h {
            let t = cl((z - fork) / (to[2] - fork).max(0.1), 0.0, 1.0);
            let [x, y] = if z > fork { [from[0] + t * (to[0] - from[0]), from[1] + t * (to[1] - from[1])] } else { st.at(z) };
            if p.masses.iter().enumerate().any(|(i, o)| i != top && o.sky(&kd, [x, y, z], 0.5) <= 0.1) {
                break;
            }
            put(&mut p.masses, &kd, stem, [x + a.cos() * 0.75, y + a.sin() * 0.75, z], 1.0 + 0.15 * f());
            a += GOLD;
            z -= 1.15;
        }
    }
    // None stays by itself in the sky, far from the stem and from all the
    // others.
    let mut i = 0;
    while i < p.masses.len() {
        let (m, st) = (&p.masses[i], &p.stems[p.masses[i].stem]);
        let [x, y] = st.at(m.at[2].min(kd.fork * st.height));
        let near = |o: &Mass| o.sky(&kd, m.at, m.wide) <= 0.35 * m.wide + 0.6 * kd.gap / kd.dense + 0.35;
        if m.top == 0 && flat(m.at[0] - x, m.at[1] - y) > 2.2 * m.wide + 1.0 && !p.masses.iter().enumerate().any(|(j, o)| j != i && near(o)) {
            p.masses.remove(i);
        } else {
            i += 1;
        }
    }
}

/// The crown of a sapling, of a shrub or of a tree whose stem runs to the
/// top: one body of leaves round the top of each stem, all of a small one's
/// crown, and masses down the stem under it.
fn body(p: &mut Plan, crown: &Crown, rng: &mut Rng) {
    let (h, n, kd) = (p.height, p.stems.len(), p.habit.clone());
    let mut f = || rng.f() as f64;
    for (si, st) in p.stems.iter().enumerate() {
        let long = (st.height - kd.bole * st.height) * lerp(1.0, kd.crest, cl((h - 5.5) / kd.grown, 0.0, 1.0));
        let reach = crown.wide * kd.width(1.0 - 0.72 * long / (st.height * (1.0 - kd.bole)));
        let z = st.height - 0.15 - long * 0.62;
        let [x, y] = st.at(z + 0.3 * long);
        p.masses.push(Mass { at: [x, y, z], wide: (reach * 0.9).min(0.62 * long).max(1.35), up: long * 0.62, down: long * 0.38, stem: si, limb: None, crest: true, top: 0, tip: false });
    }
    if h <= SAPLING {
        return;
    }
    for si in 0..n {
        let st = &p.stems[si];
        let (tall, low) = (st.height, kd.bole * st.height);
        // Whether the crown's outline goes as far as `d` out at `u` up it.
        let within = |u: f64, d: f64| u < 1.0 && d <= (crown.wide * kd.width(cl(u, 0.0, 1.0)) * 1.12 + 0.2).max(0.9);
        let mut az = f() * TAU;
        let mut z = p.masses[si].at[2] - 0.55 * p.masses[si].down;
        loop {
            let u = cl((z - low) / (tall - low), 0.0, 1.0);
            let [x, y] = st.at(z);
            let k = crown.size * (1.12 - 0.4 * u + 0.14 * (f() * 2.0 - 1.0));
            let reach = crown.wide * kd.width(u);
            let k = k.min(0.5 + 0.62 * reach).max(1.0);
            let d = (0.55 * k).max(reach - 0.72 * k);
            let ring = k * (kd.up + kd.down) + kd.gap;
            if z - k * kd.down < low - 0.6 || z < (low * 0.8).max(1.4) {
                break;
            }
            let many = cl(TAU * d.max(0.8) / (2.0 * k + kd.gap) * kd.dense, 1.5, 5.0);
            // One limb after another round the stem, or a tier of them.
            let mut spots = Vec::new();
            let step = if kd.tiers {
                let count = cl((many * 0.92).round_ties_even(), 2.0, 5.0) as usize;
                az += GOLD * 0.5;
                for j in 0..count {
                    let a = az + TAU * j as f64 / count as f64 + (f() * 2.0 - 1.0) * 0.22;
                    spots.push((a, (f() * 2.0 - 1.0) * 0.32));
                }
                ring * (0.92 + 0.1 * f())
            } else {
                az += GOLD + (f() * 2.0 - 1.0) * 0.25;
                spots.push((az, (f() * 2.0 - 1.0) * 0.45));
                ring / many
            };
            for (a0, dz) in spots {
                let q = 1.0 + kd.odd * (f() * 2.0 - 1.0);
                let kk = (k * (1.0 + 0.12 * (f() * 2.0 - 1.0))).max(1.0);
                // (A little aside, lower or farther out where it does not
                // fit.)
                for (da, ds, dd) in [(0.0, 0.0, 1.0), (0.45, 0.0, 1.0), (-0.45, 0.0, 1.0), (0.0, -0.5, 1.0), (0.8, -0.3, 1.0), (-0.8, -0.3, 1.0), (0.0, -0.9, 1.1)] {
                    let (a, zz) = (a0 + da, z + dz + ds);
                    let e = d * q * dd * crown.out(n, x, y, a);
                    let at = [x + a.cos() * e, y + a.sin() * e, zz];
                    if zz - kk * kd.down < (low - 0.9).max(0.9) || !within((zz + 0.55 * kk * kd.up - low) / (tall - low), e + 0.35 * kk) {
                        continue;
                    }
                    if p.masses.iter().all(|m| m.sky(&kd, at, kk) >= kd.gap * if m.crest { 0.0 } else { 0.72 }) {
                        put(&mut p.masses, &kd, si, at, kk);
                        break;
                    }
                }
            }
            z -= step;
        }
        // What those left bare: masses thrown over the crown's shell where
        // there is room, then sprigs along the stem.
        for i in 0..500 {
            let (u, a) = (f().powf(0.85), f() * TAU);
            let k = (crown.size * (1.05 - 0.38 * u + 0.16 * (f() * 2.0 - 1.0)) * (1.0 - 0.3 * i as f64 / 500.0)).max(1.0);
            let z = low + u * (tall - 1.2 - low);
            let [x, y] = st.at(z);
            let reach = crown.wide * kd.width(u) * (1.0 + kd.odd * (f() * 2.0 - 1.0));
            let k = k.min(0.5 + 0.62 * reach).max(1.0);
            let e = (0.6 * k).max(reach - 0.72 * k) * crown.out(n, x, y, a);
            if z - k * kd.down < (low - 0.9).max(0.7) || z + k * kd.up > tall - 0.3 {
                continue;
            }
            let at = [x + a.cos() * e, y + a.sin() * e, z];
            if within((z + 0.55 * k * kd.up - low) / (tall - low), e + 0.35 * k) && p.masses.iter().all(|m| m.sky(&kd, at, k) >= kd.gap * if m.crest { 0.0 } else { 0.6 }) {
                put(&mut p.masses, &kd, si, at, k);
            }
        }
        let (mut z, mut a) = (tall - 1.5, f() * TAU);
        while z > low + 0.12 * tall {
            let [x, y] = st.at(z);
            if p.masses.iter().map(|m| m.sky(&kd, [x, y, z], 0.6)).fold(f64::INFINITY, f64::min) > -0.1 {
                a += GOLD;
                put(&mut p.masses, &kd, si, [x + a.cos() * 0.8, y + a.sin() * 0.8, z], 1.05);
            }
            z -= 0.6;
        }
    }
}

/// Each mass on its own limb: from its stem at the species' angle, or
/// forking from a limb that goes its way already.
fn branch(p: &mut Plan, parts: bool) {
    let (h, kd) = (p.height, p.habit.clone());
    // How far a mass is from its stem.
    let away = |st: &Stem, m: &Mass| {
        let [x, y] = st.at(m.at[2]);
        flat(m.at[0] - x, m.at[1] - y)
    };
    // (The domes of the top first, then the farthest out.)
    let mut order: Vec<(u8, f64, usize)> = p.masses.iter().enumerate().filter(|(_, m)| !m.crest).map(|(i, m)| (if m.top == 0 { 9 } else { m.top }, -away(&p.stems[m.stem], m), i)).collect();
    order.sort_by(|a, b| a.0.cmp(&b.0).then(by(a.1, b.1)).then(a.2.cmp(&b.2)));
    for (_, _, i) in order {
        let m = &p.masses[i];
        let st = &p.stems[m.stem];
        let d = away(st, m);
        let u = cl((m.at[2] - kd.bole * st.height) / (st.height * (1.0 - kd.bole)), 0.0, 1.0);
        let (mut rise, tip) = ((kd.elev + 14.0 * (u - 0.4)).to_radians(), kd.tip.to_radians());
        let to = [m.at[0], m.at[1], m.at[2] - 0.2 * m.down];
        let from;
        let mut fork = None;
        if m.top > 0 {
            from = st.point(st.fork - 0.35 - 0.55 * (m.top as f64 - 1.0));
            rise = 48f64.to_radians().max(0.96 * (to[2] - from[2]).atan2(flat(to[0] - from[0], to[1] - from[1])));
        } else {
            let z = cl(to[2] - d * (rise * 0.62 + tip * 0.38).tan(), (0.55 * kd.bole * st.height).max(1.1), if parts { st.fork - 0.6 } else { st.height - 1.6 });
            if parts {
                rise = rise.max(0.92 * (to[2] - z).atan2(d));
            }
            from = st.point(z);
            let mut best = dist(from, to);
            for (j, l) in p.limbs.iter().enumerate().filter(|(_, l)| d > 2.6 && l.stem == m.stem && l.forks < 2 && l.of.is_none()) {
                let last = l.line.len() - 1;
                let long = dist(point(&l.line[0]), point(&l.line[last]));
                for f in [0.4, 0.5, 0.6] {
                    let k = (f * last as f64) as usize;
                    let (a, goes) = (point(&l.line[k]), norm(sub(point(&l.line[k + 1]), point(&l.line[k]))));
                    let v = sub(to, a);
                    let far = len(v);
                    if far < 1.2 {
                        continue;
                    }
                    let bend = cl(dot(norm(v), goes), -1.0, 1.0).acos();
                    let cost = far + 0.35 * f * long + sq((bend - 0.6) / 0.4) * 0.8 + 0.5 + if v[2] < 0.0 { 3.0 } else { 0.0 };
                    if by(cost, best).is_lt() {
                        best = cost;
                        fork = Some((j, a, goes));
                    }
                }
            }
        }
        let from = fork.map_or(from, |(_, a, _)| a);
        let v = sub(to, from);
        let round = v[1].atan2(v[0]);
        let leaves = fork.map_or(way(round, rise), |(_, _, goes)| norm(add(mul(goes, 0.8), norm(v))));
        let r = match (m.top, fork) {
            (1..=3, _) => [0.8, 0.62, 0.55][m.top as usize - 1] * st.radius(from[2]),
            (_, Some((j, ..))) => 0.75 * p.limbs[j].line[p.limbs[j].line.len() / 2][3],
            _ => (0.5 * st.radius(from[2])).min(0.03 + 0.028 * len(v) + 0.004 * h),
        };
        let limb = Limb { line: curve(from, leaves, to, way(round, tip), r.max(0.05), 0.035), mass: i, stem: m.stem, of: fork.map(|(j, ..)| j), forks: 0 };
        if let Some((j, ..)) = fork {
            p.limbs[j].forks += 1;
        }
        p.masses[i].limb = Some(p.limbs.len());
        p.limbs.push(limb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blockset::{BlockSet, Look};
    use crate::species::british_columbia;
    use crate::treegen::blocks::tests::{At, blocks, reached, whole};
    use crate::treegen::{TreePreset, TreeScale, grow};
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;

    /// The set of the mod whose own pieces trees are laid in.
    fn mods() -> BlockSet {
        serde_json::from_str(include_str!("../../../massif-app/assets/workshop/conquest_trees.json")).unwrap()
    }

    /// The settings of a species of the habit `name`, those that shape it
    /// left as the habit has them.
    fn species(name: &str, height: f32, seed: u64, stems: u8) -> TreeParams {
        let (own, look) = (named(name).unwrap(), &BlockSet::vanilla(true).looks[name]);
        TreeParams {
            engine: Engine::Habit,
            habit: name.to_owned(),
            wood: look.wood.clone(),
            leaves: look.leaves.clone(),
            height,
            trunk: TRUNK,
            start: own.bole as f32,
            length: own.wide as f32,
            leaf_density: DENSITY,
            seed,
            stems,
            ..TreePreset::Oak.params_at(TreeScale::Game)
        }
    }

    /// Trees of every habit at every size it comes in, `seeds` of each but
    /// for the great ones, every other one a clump of three stems, with what
    /// to call each.
    fn trees(set: Option<&Arc<BlockSet>>, seeds: u64) -> Vec<(String, TreeParams)> {
        let mut all = Vec::new();
        for name in NAMES {
            let clumps = !named(name).unwrap().conifer();
            for (h, seed) in sizes(name).iter().flat_map(|&h| (0..if h > 30.0 { 1 } else { seeds }).map(move |s| (h, s))) {
                let p = species(name, h, seed, if clumps && seed % 2 == 1 { 3 } else { 1 });
                all.push((format!("{name}, {h} blocks tall, seed {seed}"), TreeParams { block_set: set.cloned(), ..p }));
            }
        }
        all
    }

    /// Notes what is wrong and goes on: one run tells every fault.
    macro_rules! check {
        ($faults:ident, $fine:expr, $($what:tt)+) => {{
            let fine: bool = $fine;
            if !fine {
                $faults.push(format!($($what)+));
            }
        }};
    }

    /// The names of the blocks that the leaves of a look are laid in.
    fn leaf_names<'a>(set: &'a BlockSet, look: &'a Look) -> HashSet<&'a str> {
        let own: Vec<&String> = [&look.leaves, &look.second].into_iter().chain(&look.sprays).filter(|l| !l.is_empty()).collect();
        let mut names: Vec<&String> = own.clone();
        if let Some(t) = &set.tubes {
            for q in t.plates.iter().filter(|q| own.contains(&&q.leaves)) {
                names.extend([&q.short, &q.long, &q.top, &q.core, &q.dead, &q.dead_long].into_iter().chain(&q.pad));
            }
            for n in t.needles.iter().filter(|n| own.contains(&&n.leaves)) {
                names.extend(n.pad.iter().chain(&n.top).chain(n.rim.iter().chain(&n.up).chain(&n.under).map(|f| &f.block)));
            }
        }
        names.into_iter().filter_map(|n| n.split('[').next()).collect()
    }

    /// Whether a block of the mod's is leaves or twigs rather than wood.
    fn leafy(block: &str) -> bool {
        ["_leaves", "_leaf_", "needles", "_dead_", "blossoms"].iter().any(|s| block.contains(s))
    }

    /// How a tree's leaves fill the room they take: how many there are over
    /// the ball that fits the box round them, how much of the crown's outline
    /// seen from its two sides is sky, the widest patch of leaves, face to
    /// face, on the highest level, and how wide it is, the narrower way (one
    /// a few blocks wide has no room for masses apart).
    fn crown(at: &HashMap<At, &str>) -> (f64, f64, usize, i32) {
        let leaves: HashSet<At> = at.iter().filter(|(_, b)| leafy(b)).map(|(k, _)| *k).collect();
        let span = |a: usize| (leaves.iter().map(|k| k[a]).min().unwrap(), leaves.iter().map(|k| k[a]).max().unwrap());
        let room: f64 = (0..3).map(span).map(|(a, b)| (b - a + 1) as f64).product();
        let (low, top) = span(1);
        let (mut sky, mut all) = (0, 0);
        for (side, y) in [0, 2].into_iter().flat_map(|a| (low..=top).map(move |y| (a, y))) {
            let row: HashSet<i32> = at.keys().filter(|k| k[1] == y).map(|k| k[side]).collect();
            let wide = row.iter().max().zip(row.iter().min()).map_or(0, |(b, a)| b - a + 1);
            sky += wide - row.len() as i32;
            all += wide;
        }
        let highest: Vec<At> = leaves.iter().copied().filter(|k| k[1] == top).collect();
        let beside = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
        let flat = highest.iter().map(|&k| reached(vec![k], &beside, |n| leaves.contains(n)).len()).max().unwrap();
        let wide = [0, 2].map(|a| span(a).1 - span(a).0 + 1).into_iter().min().unwrap();
        (leaves.len() as f64 / (room * std::f64::consts::FRAC_PI_6), sky as f64 / all as f64, flat, wide)
    }

    #[test]
    fn every_habit_has_its_look_and_its_sizes() {
        let set = mods();
        for name in NAMES {
            assert!(sizes(name).len() > 1 && sizes(name).is_sorted() && grown(name) > Some(sizes(name)[0]), "{name}: {:?}", sizes(name));
            let (look, game) = (&set.looks[name], &BlockSet::vanilla(true).looks[name]);
            for wood in look.bands.iter().map(|b| &b.wood).chain([&look.wood]) {
                assert!(set.resolve_look(look, wood).tubes().is_some_and(|t| t.lays_habits()), "{name}: no pieces of {wood} to lay it in");
            }
            assert!(!game.wood.is_empty() && !game.leaves.is_empty(), "{name}: no blocks of the game's");
        }
        for name in ["", "bamboo"] {
            assert!(named(name).is_none() && sizes(name).is_empty() && grown(name).is_none());
        }
    }

    #[test]
    fn settings_left_alone_are_the_habits_own() {
        for name in NAMES {
            assert_eq!(of(&species(name, 20.0, 1, 1)), named(name));
        }
        // British Columbia's species: the settings are their habit's own, the
        // blocks its look's.
        for s in british_columbia(None) {
            let p = s.recipe.grown().unwrap();
            let look = &BlockSet::vanilla(true).looks[&p.habit];
            assert_eq!((of(&p), &p.wood, &p.leaves), (named(&p.habit), &look.wood, &look.leaves), "{}", s.name);
            assert_eq!(s.id, p.habit);
        }
        // One by another engine has none.
        let p = species("oak", 18.0, 1, 1);
        assert!(plan_of(&p).is_some());
        assert!(plan_of(&TreeParams { engine: Engine::Growth, ..p.clone() }).is_none());
        assert!(plan_of(&TreeParams { habit: "bamboo".into(), ..p }).is_none());
    }

    #[test]
    fn settings_shape_the_tree() {
        let p = species("beech", 24.0, 3, 1);
        let plan = |p: TreeParams| plan_of(&p).unwrap();
        let wide = |t: &Plan| t.masses.iter().map(|m| flat(m.at[0], m.at[1]) + m.wide).fold(0.0, f64::max);
        let low = |t: &Plan| t.masses.iter().map(|m| m.at[2] - m.down).fold(f64::INFINITY, f64::min);
        let own = plan(p.clone());
        assert!(wide(&plan(TreeParams { length: p.length * 1.5, ..p.clone() })) > 1.2 * wide(&own));
        assert!(low(&plan(TreeParams { start: p.start * 2.0, ..p.clone() })) > 1.3 * low(&own));
        assert!((plan(TreeParams { trunk: 1.5, ..p.clone() }).stems[0].girth / own.stems[0].girth - 1.5).abs() < 1e-6);
        for block_set in [None, Some(Arc::new(mods()))] {
            let leaves = |leaf_density: f32| blocks(&grow(&TreeParams { leaf_density, block_set: block_set.clone(), ..p.clone() }, "")).values().filter(|b| leafy(b)).count();
            let (bare, thin, full) = (leaves(0.0), leaves(0.3), leaves(DENSITY));
            assert!(bare == 0 && thin > 0 && thin * 10 < full * 9, "{bare}, {thin} and {full} leaves");
        }
    }

    #[test]
    fn a_smooth_tree_stands_on_one_foot_and_thins_out() {
        let mut faults = Vec::new();
        for (what, p) in trees(None, 6) {
            let plan = plan_of(&p).unwrap();
            for (i, s) in plan.stems.iter().enumerate() {
                let beside = |o: &Stem| (o.foot.0 - s.foot.0).abs().max((o.foot.1 - s.foot.1).abs()) == 1;
                check!(faults, plan.stems.len() == 1 || plan.stems.iter().enumerate().any(|(j, o)| j != i && beside(o)), "{what}: a stem stands apart");
                let girths: Vec<f64> = (0..=(s.end * 4.0) as usize).map(|z| s.radius(z as f64 / 4.0)).collect();
                check!(faults, girths.is_sorted_by(|a, b| a >= b), "{what}: a stem thickens going up");
                check!(faults, s.radius(s.end) < 0.2, "{what}: a stem ends {} wide", 2.0 * s.radius(s.end));
                // (A great one widens from higher up.)
                check!(faults, plan.height < 16.0 || s.radius(0.0) > 1.2 * s.radius((plan.height / 25.0).max(1.3)), "{what}: no wider at its foot than at breast height");
            }
            for l in &plan.limbs {
                let [x, y, z, r] = l.line[0];
                let s = &plan.stems[l.stem];
                let [a, b] = s.at(z);
                check!(faults, l.of.is_some() || flat(x - a, y - b) < 0.01 && r < s.radius(z), "{what}: a limb that does not start in its stem's wood");
                check!(faults, l.line.is_sorted_by(|a, b| a[3] >= b[3]), "{what}: a limb thickens going out");
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn one_walks_under_a_trees_crown() {
        let mut faults = Vec::new();
        for name in NAMES {
            let own = named(name).unwrap();
            // (A shrub's leaves go down to the ground, a willow's hang to it.)
            if own.conifer() || own.stem <= 0.0 || own.strand > 0.0 {
                continue;
            }
            for (height, seed) in [(6.4, 1), (6.4, 2), (9.0, 3), (14.0, 1), (14.0, 2), (18.0, 3)] {
                let at = grow(&species(name, height, seed, 1), "");
                let low = blocks(&at).iter().filter(|(_, b)| leafy(b)).map(|(k, _)| k[1]).min().unwrap();
                check!(faults, low >= if height < 14.0 { 2 } else { 3 }, "{name}, {height} blocks tall, seed {seed}: its leaves come down to {low}");
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn a_grown_willow_weeps_down_to_the_ground() {
        let mut faults = Vec::new();
        let set = Arc::new(mods());
        for (kind, set) in [("the game's", None), ("the mod's", Some(set))] {
            for (height, seed) in [(14.0, 1), (14.0, 2), (14.0, 3), (19.0, 1), (19.0, 2), (19.0, 3)] {
                let def = grow(&TreeParams { block_set: set.clone(), ..species("willow", height, seed, 1) }, "");
                let at = blocks(&def);
                let leaves: Vec<&At> = at.iter().filter(|(_, b)| leafy(b)).map(|(k, _)| k).collect();
                let out = |k: &At| flat(k[0] as f64, k[2] as f64);
                let far = leaves.iter().map(|k| out(k)).fold(0.0, f64::max);
                // How low its curtain hangs, by sixteenths of a turn.
                let mut low = [i32::MAX; 16];
                for k in leaves.iter().filter(|k| out(k) > 0.45 * far) {
                    let i = (((k[2] as f64).atan2(k[0] as f64) / TAU).rem_euclid(1.0) * 16.0) as usize % 16;
                    low[i] = low[i].min(k[1]);
                }
                let down = low.iter().filter(|&&y| y as f32 <= 0.2 * height + 1.0).count();
                let open = low.iter().filter(|&&y| y as f32 >= 0.3 * height).count();
                // (Strands here and there, not a wall: some of them all round
                // reach down, the others end on the way.)
                check!(faults, down >= 3 && open >= 1, "{kind} blocks, {height} tall, seed {seed}: {down} sixteenths of its curtain hang low, {open} open on its trunk");
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn no_crown_is_made_of_masses_of_one_size() {
        let mut faults = Vec::new();
        for name in ["oak", "beech", "bigleaf_maple", "garry_oak", "black_cottonwood"] {
            for seed in 1..=4 {
                let mut wide: Vec<f64> = plan(&named(name).unwrap(), 20.0, seed, 1, 0).masses.iter().map(|m| m.wide).collect();
                wide.sort_by(f64::total_cmp);
                let (most, usual) = (wide[wide.len() - 1], wide[wide.len() / 2]);
                check!(faults, most > 1.25 * usual && most > 1.8 * wide[0], "{name}, seed {seed}: masses {:.2} to {most:.2} wide, {usual:.2} most of them", wide[0]);
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn a_trunk_keeps_its_girth_as_far_as_it_is_bare() {
        let mut faults = Vec::new();
        for name in NAMES {
            let height = grown(name).unwrap() as f64;
            for seed in 1..=3 {
                let p = plan(&named(name).unwrap(), height, seed, 1, 0);
                let s = &p.stems[0];
                if s.leafless < 0.26 * height || matches!(s.line, Line::Lone { step, .. } if step > 0.0) {
                    continue;
                }
                let (low, high) = (s.radius(0.12 * height), s.radius(s.leafless));
                check!(faults, high > 0.82 * low, "{name}, seed {seed}: {low:.2} thick low down, {high:.2} under its leaves");
                check!(faults, s.radius(0.9 * height) < 0.6 * low, "{name}, seed {seed}: still {:.2} thick near its top", s.radius(0.9 * height));
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn smooth_trees_hold_together_in_the_games_blocks() {
        let mut faults = Vec::new();
        for (what, p) in trees(None, 4) {
            let def = grow(&p, "");
            whole(&what, &def);
            let at = blocks(&def);
            check!(faults, at.values().all(|b| b.starts_with(&format!("minecraft:{}_", if leafy(b) { &p.leaves } else { &p.wood }))), "{what}: blocks of another species");
            let highest = |leaves: bool| at.iter().filter(|(_, b)| leafy(b) == leaves).map(|(k, _)| k[1]).max().unwrap();
            check!(faults, highest(true) > highest(false), "{what}: its wood shows on its top");
            let (full, _, _, wide) = crown(&at);
            check!(faults, p.height < 14.0 || wide < 7 || full < 0.65, "{what}: its crown is a ball");
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn smooth_trees_hold_together_in_a_mods_pieces() {
        let mut faults = Vec::new();
        let mut skies: HashMap<String, Vec<f64>> = HashMap::new();
        let set = Arc::new(mods());
        let near: Vec<At> = (0..125).map(|i| [i % 5 - 2, i / 5 % 5 - 2, i / 25 - 2]).collect();
        for (what, p) in trees(Some(&set), 4) {
            let def = grow(&p, "");
            let at = blocks(&def);
            let (leaves, wood): (Vec<At>, Vec<At>) = at.keys().copied().partition(|k| leafy(at[k]));
            // Wood and leaves of one species.
            let (look, own) = (&set.looks[&p.habit], named(&p.habit).unwrap());
            let names = leaf_names(&set, look);
            for b in at.values() {
                let mut woods = look.bands.iter().map(|b| &b.wood).chain([&look.wood, &look.limbs]).filter(|w| !w.is_empty());
                let fits = if leafy(b) { b.split('[').next().is_some_and(|b| names.contains(b)) || b.contains(&p.habit) } else { woods.any(|w| b.contains(w.as_str())) };
                check!(faults, fits, "{what}: {b} is not of its species");
            }
            // (Over the ground: what is under its foot is for a slope.)
            let tall = def.size[1] - def.anchor[1];
            check!(faults, (tall as f32 - p.height).abs() <= 0.1 * p.height + 2.0, "{what}: {tall} blocks tall");
            check!(faults, at.get(&[0; 3]).is_some_and(|b| !leafy(b)), "{what}: no wood at its foot");
            // Each leaf holds to wood: a tuft is two blocks wide, so that it
            // still touches what stands two blocks away.
            let held = reached(wood.clone(), &near, |k| at.get(k).is_some_and(|b| leafy(b)));
            check!(faults, held.len() == at.len(), "{what}: {} blocks of leaves that hold to nothing", at.len() - held.len());
            // No log shows its cut end, nor does one end under bare sky.
            let whole = |k: At| at.get(&k).is_some_and(|b| b.ends_with("_log[axis=y]") || b.ends_with("_wood[axis=y]") || b.ends_with("_log_bark[axis=y]"));
            for k in wood.iter().filter(|k| k[1] >= 0 && at[*k].ends_with("_log[axis=y]")) {
                check!(faults, whole([k[0], k[1] + 1, k[2]]), "{what}: the log at {k:?} shows its cut end");
            }
            for k in wood.iter().filter(|k| k[1] > 2 && at[*k].contains("_log")) {
                check!(faults, near.iter().filter(|d| d[1] > 0 && d[0].abs() < 2 && d[2].abs() < 2).any(|d| at.contains_key(&[k[0] + d[0], k[1] + d[1], k[2] + d[2]])), "{what}: the log at {k:?} ends under the sky");
            }
            let (full, sky, flat, wide) = crown(&at);
            // (A cone fills half of its ball without a gap.)
            check!(faults, p.height < 14.0 || wide < 6 || full < if own.conifer() { 0.65 } else { 0.5 }, "{what}: its crown is a ball");
            // (A pine's pads and a conifer's sprays are laid side by side.)
            if own.conifer() || look.leaves.ends_with("pine_needles") {
                continue;
            }
            let faces = leaves.iter().flat_map(|k| [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map(|d| [k[0] + d[0], k[1] + d[1], k[2] + d[2]])).filter(|n| at.get(n).is_some_and(|b| leafy(b))).count();
            // (The dozen tufts of a sapling stand closer, a willow's curtains
            // are strands side by side and a column is one close body.)
            check!(faults, own.strand > 0.0 || own.column() || faces * 5 <= leaves.len() * if p.height <= YOUNG as f32 { 5 } else { 3 }, "{what}: {faces} faces between {} tufts", leaves.len());
            check!(faults, flat as i32 <= (wide / 2).max(4), "{what}: {flat} tufts side by side on its top, in a crown {wide} blocks wide");
            if p.height >= 14.0 && wide >= 6 && !own.column() {
                // (The yew's crowns are the darkest: one of them may be closed
                // where its like are open.)
                check!(faults, sky > 0.01 || p.habit == "western_yew", "{what}: no sky inside its crown");
                skies.entry(p.habit.clone()).or_default().push(sky);
            }
        }
        for (name, seen) in skies {
            let mean = seen.iter().sum::<f64>() / seen.len() as f64;
            check!(faults, mean > 0.02, "{name}: {mean} of its crowns is sky");
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn the_same_settings_give_the_same_smooth_tree() {
        let set = Arc::new(mods());
        for name in NAMES {
            for block_set in [None, Some(set.clone())] {
                let p = TreeParams { block_set, ..species(name, 17.0, 5, 1) };
                let (a, b, other) = (grow(&p, ""), grow(&p, ""), grow(&TreeParams { seed: 6, ..p.clone() }, ""));
                assert!(a.size == b.size && a.anchor == b.anchor && a.palette == b.palette && a.blocks == b.blocks, "{name}");
                assert!(a.blocks != other.blocks, "{name}: another seed gives the same tree");
            }
        }
    }

    #[test]
    fn a_smooth_tree_grows_at_any_settings() {
        let set = Arc::new(mods());
        for (n, name) in NAMES.into_iter().enumerate() {
            for (i, height) in [2.0, 5.0, 12.0, 32.0].into_iter().enumerate() {
                for (j, far) in [0.0, 1.0].into_iter().enumerate() {
                    let own = species(name, height, 11 + n as u64, [0, 2, 4, 9][(i + n) % 4]);
                    let p = TreeParams { trunk: 1.0 + 8.0 * far, start: far, length: 1.0 - far, leaf_density: far.max(0.2), ..own };
                    let block_set = ((i + j + n) % 2 == 0).then(|| set.clone());
                    let def = grow(&TreeParams { block_set, ..p }, "");
                    assert!(def.size[1] >= 2 && blocks(&def).len() > 1, "{name}, {height} blocks tall: nothing grew");
                }
            }
        }
    }
}
