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
use super::{Engine, Rng, TreeParams};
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
    /// How many of the lowest leaves let a strand hang, and how far down it
    /// may, as a share of the way to the ground: at 0 a leaf or two.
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
            point: 0.8,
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
            whorl: 0.0,
            full: 0.9,
            settle: 0.34,
            lift: 0.5,
            rise: 0.42,
            fan: 0.27,
            spire: 0.12,
            twigs: 0.0,
            young: None,
        }
    }
}

/// The habits there are, by the name a species' settings give
/// ([`TreeParams::habit`]).
pub const NAMES: [&str; 10] = ["paper_birch", "water_birch", "red_alder", "mountain_alder", "oak", "beech", "pine", "willow", "spruce", "larch"];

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
        "water_birch" => Habit { bole: 0.2, wide: 0.27, belly: 0.4, low: 0.7, top: 0.4, elev: 60.0, tip: 5.0, up: 0.9, down: 0.95, hang: 0.2, crest: 0.62, ..shrub },
        // Broad domes on a stem that forks early.
        "red_alder" => raised(
            Habit { bole: 0.3, wide: 0.2, belly: 0.42, low: 0.62, top: 0.5, round: 2.4, elev: 46.0, tip: 4.0, mass: 1.0, up: 1.12, down: 0.78, hang: 0.1, gap: 0.4, girth: 0.68, part: 0.115, fork: 0.64, spread: 1.0, sag: 0.35, ..Habit::default() },
            6.0,
            17.0,
            |k| (k.bole, k.belly, k.low, k.top, k.round, k.fork) = (0.2, 0.2, 0.85, 0.25, 1.3, 0.8),
        ),
        // A shrub of several stems, low and wide.
        "mountain_alder" => Habit { bole: 0.16, wide: 0.3, belly: 0.35, low: 0.8, top: 0.45, elev: 52.0, tip: 8.0, up: 0.82, down: 0.8, hang: 0.1, crest: 0.6, ..shrub },
        // A thick trunk, stout level limbs and a crown wider than it is tall.
        "oak" => raised(
            Habit { bole: 0.25, wide: 0.41, belly: 0.45, low: 0.8, top: 0.62, round: 2.8, elev: 34.0, tip: 16.0, mass: 1.08, up: 1.0, down: 0.7, hang: 0.1, gap: 0.95, girth: 1.4, lean: 0.045, fork: 0.56, spread: 1.0, sag: 0.35, ..Habit::default() },
            5.0,
            20.0,
            |k| (k.bole, k.wide, k.belly, k.low, k.top, k.round, k.elev, k.girth, k.fork, k.mass) = (0.2, 0.25, 0.35, 0.8, 0.3, 1.7, 46.0, 0.75, 0.74, 0.95),
        ),
        // A tall dome on a smooth stem.
        "beech" => raised(
            Habit { bole: 0.28, wide: 0.29, belly: 0.42, low: 0.72, top: 0.55, round: 2.5, elev: 48.0, tip: 8.0, mass: 1.02, up: 1.0, down: 0.72, hang: 0.1, gap: 0.8, girth: 1.15, lean: 0.03, fork: 0.62, spread: 1.0, sag: 0.25, ..Habit::default() },
            5.0,
            20.0,
            |k| (k.bole, k.wide, k.belly, k.low, k.top, k.round, k.elev, k.girth, k.fork, k.mass) = (0.2, 0.2, 0.3, 0.8, 0.25, 1.5, 54.0, 0.7, 0.76, 0.95),
        ),
        // Flat pads of needles at the top of a long bare stem.
        "pine" => raised(
            Habit { bole: 0.52, wide: 0.2, belly: 0.4, low: 0.75, top: 0.72, round: 2.6, elev: 30.0, tip: 12.0, mass: 1.0, up: 0.72, down: 0.5, gap: 0.75, girth: 0.85, lean: 0.05, wander: 0.5, fork: 0.7, spread: 0.9, sag: 0.2, ..Habit::default() },
            6.0,
            18.0,
            |k| (k.bole, k.wide, k.belly, k.top, k.round, k.elev, k.fork, k.up, k.down, k.gap, k.mass) = (0.18, 0.24, 0.25, 0.25, 1.3, 42.0, 0.84, 0.85, 0.6, 0.5, 0.9),
        ),
        // A leaning trunk that parts low, under a dome whose strands hang
        // near to the ground.
        "willow" => raised(
            Habit { bole: 0.24, wide: 0.42, belly: 0.5, low: 0.85, top: 0.7, round: 2.8, elev: 46.0, tip: -6.0, mass: 1.05, up: 0.95, down: 0.8, hang: 0.0, gap: 0.7, girth: 1.35, lean: 0.08, fork: 0.45, spread: 0.9, sag: 0.4, weep: 0.8, strand: 0.85, ..Habit::default() },
            5.0,
            14.0,
            |k| (k.wide, k.fork, k.girth, k.strand) = (0.34, 0.55, 1.0, 0.7),
        ),
        // A cone of boughs that sink and lift again, down almost to the foot.
        "spruce" => raised(Habit { bole: 0.1, wide: 0.185, whorl: 1.75, girth: 0.88, lean: 0.0, wander: 0.0, twigs: 0.3, ..Habit::default() }, 5.0, 14.0, |k| (k.bole, k.wide, k.whorl, k.settle) = (0.06, 0.24, 1.4, 0.2)),
        // An airy one, fewer boughs with more sky between.
        "larch" => raised(Habit { bole: 0.2, wide: 0.17, whorl: 2.1, full: 0.8, dense: 0.8, girth: 0.85, lean: 0.0, wander: 0.0, settle: 0.45, lift: 0.6, odd: 0.3, ..Habit::default() }, 5.0, 14.0, |k| (k.bole, k.wide, k.whorl) = (0.1, 0.22, 1.7)),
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
    let shaped = |k: Habit| Habit { bole: cl(k.bole * start, 0.02, 0.85), wide: cl(k.wide * length, 0.03, 0.8), girth: cl(k.girth * trunk, 0.1, 6.0), dense: cl(k.dense * density, 0.2, 2.0), ..k };
    let young = own.young.clone().map(|y| Box::new(Young { habit: shaped(y.habit.clone()), ..*y }));
    Some(Habit { young, ..shaped(own) })
}

/// The smooth tree that [`grow`](super::grow) lays for these settings, the
/// same height, stems and all. None unless they are laid by hand, the tree
/// stands alive and its habit is known.
pub fn plan_of(p: &TreeParams) -> Option<Plan> {
    if p.engine != Engine::Hand || !p.form.is_alive() {
        return None;
    }
    let habit = of(p)?;
    let height = (p.height as f64 * (0.95 + 0.1 * Rng(p.seed ^ 0x4A2D_1A1D).f() as f64)).max(2.0);
    // (A small one has one stem only.)
    let stems = if height > 6.0 { p.stems.max(1) } else { 1 };
    Some(plan(&habit, height, p.seed, stems as usize, 0))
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
        _ => crate::species::BRITISH_COLUMBIA_SIZES.iter().find(|s| s.0 == name && NAMES.contains(&name)).map_or(&[], |s| s.1),
    }
}

impl Habit {
    /// How a tree of it grows that is `height` blocks tall: as a young one,
    /// as a grown one or in between.
    pub fn at(&self, height: f64) -> Habit {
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
            whorl: mix(|k| k.whorl),
            full: mix(|k| k.full),
            settle: mix(|k| k.settle),
            lift: mix(|k| k.lift),
            rise: mix(|k| k.rise),
            fan: mix(|k| k.fan),
            spire: mix(|k| k.spire),
            twigs: mix(|k| k.twigs),
            young: None,
        }
    }

    /// Whether it is a conifer, with boughs in place of masses and limbs.
    pub fn conifer(&self) -> bool {
        self.whorl > 0.0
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
    /// straightens up `out` away at the height `to`.
    Parted { round: f64, out: f64, to: f64, turn: f64, sway: f64, height: f64 },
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
            Line::Parted { round, out, to, turn, sway, height } => {
                let t = cl(z / to, 0.0, 1.0);
                let s = 0.3 + (out - 0.3) * (1.0 - (1.0 - t).powf(2.8));
                let v = sway * (turn + z / height * 5.0).sin() * cl((z - 0.4 * height) / (0.3 * height), 0.0, 1.0);
                [round.cos() * s + v * turn.cos(), round.sin() * s + v * turn.sin()]
            }
        }
    }
}

impl Stem {
    fn new(height: f64, girth: f64, foot: (i32, i32), line: Line) -> Stem {
        Stem { height, girth, foot, fork: height - 1.0, end: height - 1.0, split: false, aside: [0.0; 2], line }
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

    /// Its half width at the height `z`: it never grows going up.
    pub fn radius(&self, z: f64) -> f64 {
        let t = cl(z / self.height, 0.0, 1.0);
        let foot = self.girth * 0.42 * (-z.max(0.0) / (0.45 + 0.02 * self.height)).exp();
        if !self.split {
            return (self.girth * (1.0 - t.powf(1.15)).powf(0.9) + foot).max(0.045);
        }
        // (A stem that parts carries all its limbs up to there: it thins by
        // less, then parts.)
        if z <= self.fork {
            return self.girth * (1.0 - 0.42 * (cl(z, 0.0, self.height) / self.fork).powf(1.1)) + foot;
        }
        (self.girth * 0.47 * (1.0 - cl((z - self.fork) / (self.height - self.fork), 0.0, 1.0)).powf(0.8)).max(0.045)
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
}

impl Mass {
    /// Where the point `v` is in it: 0 at its middle, 1 at its edge, more
    /// outside, were it `more` blocks larger all round. Its top is a dome
    /// that draws in, not a shelf.
    pub fn depth(&self, habit: &Habit, v: [f64; 3], more: f64) -> f64 {
        let (d, dz) = (flat(v[0] - self.at[0], v[1] - self.at[1]), v[2] - self.at[2]);
        if dz >= 0.0 {
            let q = dz / (self.up + more);
            if self.crest {
                let w = (self.wide + more) * (1.0 - habit.point * cl(q, 0.0, 1.0).powf(1.1));
                return (sq(d / w.max(0.3)) + q.powf(5.0)).sqrt();
            }
            return ((d / (self.wide + more)).powf(1.4) + q.powf(1.45)).powf(0.71);
        }
        let q = -dz / (self.down + more);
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

/// A smooth tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// How it grows at its height.
    pub habit: Habit,
    pub height: f64,
    pub seed: u64,
    pub stems: Vec<Stem>,
    /// A broadleaf's or a pine's leaves, and the limbs that hold them.
    pub masses: Vec<Mass>,
    pub limbs: Vec<Limb>,
    /// A conifer's boughs, from the lowest up.
    pub boughs: Vec<Bough>,
}

impl Plan {
    /// How low a strand of leaves over (x, y) may hang: near the ground in
    /// places, well over it in others.
    pub fn hangs(&self, x: f64, y: f64) -> f64 {
        1.3 + (0.12 + 0.5 * noise(x * 0.55, y * 0.55, 3.1, self.seed ^ 0x3B4).powf(1.5)) * self.height * 0.62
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
    /// under the outside of a mass, and not under all there.
    pub(super) fn strand(&self, k: Key) -> i32 {
        let (kd, v) = (&self.habit, middle(k));
        let mut best: Option<(f64, &Mass)> = None;
        for m in &self.masses {
            let d = m.depth(kd, v, 0.0);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, m));
            }
        }
        let Some((_, m)) = best.filter(|b| !b.1.crest) else { return 0 };
        if flat(v[0] - m.at[0], v[1] - m.at[1]) < 0.5 * m.wide || chance(k, self.seed ^ 0x3B1) > kd.weep {
            return 0;
        }
        1 + (chance(k, self.seed ^ 0x3B2) * if kd.strand > 0.0 { kd.strand * (k.2 - 1) as f64 } else { 0.6 + self.height / 22.0 }) as i32
    }

    /// The lowest level that a strand over the column (x, y) hangs to.
    pub(super) fn lowest(&self, x: i32, y: i32) -> f64 {
        if self.habit.strand > 0.0 { self.hangs(x as f64, y as f64) } else { (0.62 * self.habit.bole * self.height).max(1.0) }
    }
}

/// The golden angle: ways round that never line up.
pub(super) const GOLD: f64 = 2.399963;
/// The half width at the foot from which a trunk stands round the corner of
/// four blocks.
const GREAT: f64 = 0.58;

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
    let parts = kd.fork < 1.0 && height > 6.5;
    let mut p = Plan { habit: kd, height, seed, stems, masses: Vec::new(), limbs: Vec::new(), boughs: Vec::new() };
    if p.habit.conifer() {
        whorls(&mut p, &mut rng);
        return p;
    }
    let crown = Crown { wide, size, mid };
    if parts {
        lobes(&mut p, &crown, &mut rng);
    } else {
        body(&mut p, &crown, &mut rng);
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
            let foot = (if side[0] > 0.0 { 0 } else { -1 }, if side[1] > 0.0 { 0 } else { -1 });
            Stem::new(height, girth * if i == 0 { 0.88 } else { 0.78 }, foot, Line::Parted { round, out, to, turn, sway, height })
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
    let wide = (h * kd.wide).max(1.2);
    let (mut z, mut turn) = (foot, f() * TAU);
    while z < h - 2.4 - 0.3 {
        let u = up(z);
        let r = wide * (1.0 - u).powf(kd.full) * (1.0 - 0.22 * (1.0 - u / 0.1).max(0.0).powf(1.5));
        let many = [(1.7, 4.0), (2.7, 5.0), (3.8, 6.0), (5.0, 7.0)].into_iter().find(|n| r < n.0).map_or(9.0, |n| n.1);
        let n = ((many * kd.dense + 0.5) as usize).max(3);
        for i in 0..n {
            let way = turn + TAU * (i as f64 + (f() * 2.0 - 1.0) * 0.22) / n as f64;
            let length = r * (1.0 + (f() * 2.0 - 1.0) * kd.odd) + 0.35;
            let from = z + (f() * 2.0 - 1.0) * 0.35 * kd.whorl * if r > 1.6 { 1.0 } else { 0.5 };
            p.boughs.push(Bough { at: st.point(from), way, length, up: u, chance: f(), settle: kd.settle, lift: kd.lift, rise: kd.rise, fan: kd.fan });
        }
        turn += GOLD + (f() * 2.0 - 1.0) * 0.3;
        z += lerp(kd.whorl, 1.0, u.powf(0.8)) * (0.9 + 0.2 * f());
    }
}

/// One more mass of half width `k`, the stem's `stem`, with its middle at
/// `at`.
fn put(masses: &mut Vec<Mass>, kd: &Habit, stem: usize, at: P3, k: f64) {
    masses.push(Mass { at, wide: k, up: k * kd.up, down: k * kd.down, stem, limb: None, crest: false, top: 0 });
}

/// The crown of a broadleaf whose stem parts: two or three uneven domes at
/// the top of each stem, then a few large masses and smaller ones where
/// there is room, none of one size with its neighbour, some hanging out and
/// down.
fn lobes(p: &mut Plan, crown: &Crown, rng: &mut Rng) {
    let (h, n, kd) = (p.height, p.stems.len(), p.habit.clone());
    let mut f = || rng.f() as f64;
    let mut highest = Vec::new();
    for (si, st) in p.stems.iter().enumerate() {
        let (tall, low) = (st.height, kd.bole * st.height);
        let fork = lerp(tall, kd.fork * tall, cl((h - 6.5) / 5.0, 0.0, 1.0));
        let (k, a) = (crown.size * (0.95 + 0.25 * f()), f() * TAU);
        let domes = if h > 14.0 { (2 + (f() * 1.6) as usize).min(3) } else { 2 };
        // One a little aside of the stem, then one or two lower round it.
        for j in 0..domes {
            let nth = j as f64;
            let q = (k * if j == 0 { 1.0 } else { 0.92 - 0.16 * nth + 0.12 * (f() * 2.0 - 1.0) }).max(1.05);
            let z = tall - q * kd.up - if j == 0 { 0.0 } else { (0.1 + 0.09 * nth) * (tall - low) * (0.8 + 0.5 * f()) };
            let [x, y] = st.at(z.min(fork));
            let e = if j == 0 { q * (0.35 + 0.25 * f()) } else { q * (0.95 + 0.3 * f()) };
            let mut b = a + nth * (2.3 + 0.5 * (f() * 2.0 - 1.0));
            if n > 1 {
                // (Away from the other stems, turned at least across.)
                let away = (y - crown.mid[1]).atan2(x - crown.mid[0]);
                b = away + ((b - away + PI).rem_euclid(TAU) - PI) * 0.55;
            }
            if j == 0 {
                highest.push((fork, p.masses.len()));
            }
            put(&mut p.masses, &kd, si, [x + b.cos() * e, y + b.sin() * e, z], q);
            p.masses.last_mut().unwrap().top = j as u8 + 1;
        }
    }
    // Each stem parts under its highest dome and goes on into it.
    for (st, (fork, m)) in p.stems.iter_mut().zip(highest) {
        let m = &p.masses[m];
        let end = m.at[2] + 0.15 * m.up;
        let [x, y] = st.line.at(end);
        (st.fork, st.end, st.aside, st.split) = (fork.min(end - 1.6), end, [m.at[0] - x, m.at[1] - y], true);
    }
    for (go, (size, tries, sky)) in [(1.38, 70.0, 1.0), (1.05, 130.0, 0.8), (0.78, 200.0, 0.55), (0.6, 160.0, 0.45)].into_iter().enumerate() {
        for _ in 0..(tries * (0.6 + 0.4 * n as f64) * kd.dense) as usize {
            let si = (f() * n as f64) as usize % n;
            let st = &p.stems[si];
            let (tall, low) = (st.height, kd.bole * st.height);
            let (u, a) = (f().powf(if go == 0 { 1.15 } else { 0.9 }), f() * TAU);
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
            if z - k * kd.down < (low - 1.3 - 0.05 * h).max(0.8) || z + k * kd.up > tall - 0.25 {
                continue;
            }
            // (Leaves set denser or sparser bring the masses nearer or
            // farther apart.)
            let (at, sky) = ([x + a.cos() * e, y + a.sin() * e, z], kd.gap * sky / kd.dense);
            if p.masses.iter().all(|m| m.sky(&kd, at, k) >= sky) {
                put(&mut p.masses, &kd, si, at, k);
            }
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
        p.masses.push(Mass { at: [x, y, z], wide: (reach * 0.9).min(0.62 * long).max(1.35), up: long * 0.62, down: long * 0.38, stem: si, limb: None, crest: true, top: 0 });
    }
    if h <= 6.5 {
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
                    if cost < best {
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
    use crate::blockset::BlockSet;
    use crate::species::british_columbia;
    use crate::treegen::hand::tests::{At, blocks, reached, whole};
    use crate::treegen::{TreePreset, TreeScale, grow};
    use std::collections::{HashMap, HashSet};

    /// The set of the mod whose own pieces trees are laid in.
    fn mods() -> BlockSet {
        serde_json::from_str(include_str!("../../../massif-app/assets/workshop/conquest_trees.json")).unwrap()
    }

    /// The settings of a species of the habit `name`, those that shape it
    /// left as the habit has them.
    fn species(name: &str, height: f32, seed: u64, stems: u8) -> TreeParams {
        let (own, look) = (named(name).unwrap(), &BlockSet::vanilla(true).looks[name]);
        TreeParams {
            engine: Engine::Hand,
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

    /// Trees of every habit at every size it comes in, `seeds` of each, every
    /// other one a clump of three stems, with what to call each.
    fn trees(set: Option<&BlockSet>, seeds: u64) -> Vec<(String, TreeParams)> {
        let mut all = Vec::new();
        for name in NAMES {
            let clumps = !named(name).unwrap().conifer();
            for (&h, seed) in sizes(name).iter().flat_map(|h| (0..seeds).map(move |s| (h, s))) {
                let p = species(name, h, seed, if clumps && seed % 2 == 1 { 3 } else { 1 });
                all.push((format!("{name}, {h} blocks tall, seed {seed}"), TreeParams { block_set: set.map(|s| Box::new(s.clone())), ..p }));
            }
        }
        all
    }

    /// Whether a block of the mod's is leaves or twigs rather than wood.
    fn leafy(block: &str) -> bool {
        ["_leaves", "_leaf_", "needles", "_dead_"].iter().any(|s| block.contains(s))
    }

    /// How a tree's leaves fill the room they take: how many there are over
    /// the ball that fits the box round them, how much of the crown's outline
    /// seen from its two sides is sky, and the widest patch of leaves, face
    /// to face, on the highest level.
    fn crown(at: &HashMap<At, &str>) -> (f64, f64, usize) {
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
        (leaves.len() as f64 / (room * std::f64::consts::FRAC_PI_6), sky as f64 / all as f64, flat)
    }

    #[test]
    fn every_habit_has_its_look_and_its_sizes() {
        let set = mods();
        for name in NAMES {
            assert!(sizes(name).len() > 1 && sizes(name).is_sorted(), "{name}: {:?}", sizes(name));
            let (look, game) = (&set.looks[name], &BlockSet::vanilla(true).looks[name]);
            for wood in look.bands.iter().map(|b| &b.wood).chain([&look.wood]) {
                assert!(set.resolve_look(look, wood).tubes().is_some_and(|t| t.lays_habits()), "{name}: no pieces of {wood} to lay it in");
            }
            assert!(!game.wood.is_empty() && !game.leaves.is_empty(), "{name}: no blocks of the game's");
        }
        for name in ["", "bamboo"] {
            assert!(named(name).is_none() && sizes(name).is_empty());
        }
    }

    #[test]
    fn settings_left_alone_are_the_habits_own() {
        for name in NAMES {
            assert_eq!(of(&species(name, 20.0, 1, 1)), named(name));
        }
        // The species that have a habit: their settings are its own, their
        // blocks its look's. The others grow as they did.
        let mut with = Vec::new();
        for s in british_columbia() {
            let p = s.recipe.clone().grown().unwrap();
            if p.habit.is_empty() {
                assert!(plan_of(&p).is_none());
                continue;
            }
            let look = &BlockSet::vanilla(true).looks[&p.habit];
            assert_eq!((of(&p), &p.wood, &p.leaves), (named(&p.habit), &look.wood, &look.leaves), "{}", s.name);
            assert_eq!(s.id, p.habit);
            with.push(s.id);
        }
        with.sort();
        assert_eq!(with, ["mountain_alder", "paper_birch", "red_alder", "water_birch"]);
        // One by another engine, or dead, has none either.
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
        for block_set in [None, Some(Box::new(mods()))] {
            let leaves = |leaf_density: f32| blocks(&grow(&TreeParams { leaf_density, block_set: block_set.clone(), ..p.clone() }, "")).values().filter(|b| leafy(b)).count();
            let (bare, thin, full) = (leaves(0.0), leaves(0.3), leaves(DENSITY));
            assert!(bare == 0 && thin > 0 && thin * 10 < full * 9, "{bare}, {thin} and {full} leaves");
        }
    }

    #[test]
    fn a_smooth_tree_stands_on_one_foot_and_thins_out() {
        for (what, p) in trees(None, 6) {
            let plan = plan_of(&p).unwrap();
            for (i, s) in plan.stems.iter().enumerate() {
                let beside = |o: &Stem| (o.foot.0 - s.foot.0).abs().max((o.foot.1 - s.foot.1).abs()) == 1;
                assert!(plan.stems.len() == 1 || plan.stems.iter().enumerate().any(|(j, o)| j != i && beside(o)), "{what}: a stem stands apart");
                let girths: Vec<f64> = (0..=(s.end * 4.0) as usize).map(|z| s.radius(z as f64 / 4.0)).collect();
                assert!(girths.is_sorted_by(|a, b| a >= b), "{what}: a stem thickens going up");
                assert!(s.radius(s.end) < 0.2, "{what}: a stem ends {} wide", 2.0 * s.radius(s.end));
                assert!(plan.height < 16.0 || s.radius(0.0) > 1.2 * s.radius(1.3), "{what}: no wider at its foot than at breast height");
            }
            for l in &plan.limbs {
                let [x, y, z, r] = l.line[0];
                let s = &plan.stems[l.stem];
                let [a, b] = s.at(z);
                assert!(l.of.is_some() || flat(x - a, y - b) < 0.01 && r < s.radius(z), "{what}: a limb that does not start in its stem's wood");
                assert!(l.line.is_sorted_by(|a, b| a[3] >= b[3]), "{what}: a limb thickens going out");
            }
        }
    }

    #[test]
    fn smooth_trees_hold_together_in_the_games_blocks() {
        for (what, p) in trees(None, 4) {
            let def = grow(&p, "");
            whole(&what, &def);
            let at = blocks(&def);
            assert!(at.values().all(|b| b.starts_with(&format!("minecraft:{}_", if leafy(b) { &p.leaves } else { &p.wood }))), "{what}: blocks of another species");
            let highest = |leaves: bool| at.iter().filter(|(_, b)| leafy(b) == leaves).map(|(k, _)| k[1]).max().unwrap();
            assert!(highest(true) > highest(false), "{what}: its wood shows on its top");
            let (full, _, _) = crown(&at);
            assert!(p.height < 14.0 || full < 0.65, "{what}: its crown is a ball");
        }
    }

    #[test]
    fn smooth_trees_hold_together_in_a_mods_pieces() {
        let set = mods();
        let near: Vec<At> = (0..125).map(|i| [i % 5 - 2, i / 5 % 5 - 2, i / 25 - 2]).collect();
        for (what, p) in trees(Some(&set), 4) {
            let def = grow(&p, "");
            let at = blocks(&def);
            let (leaves, wood): (Vec<At>, Vec<At>) = at.keys().copied().partition(|k| leafy(at[k]));
            // Wood and leaves of one species.
            let (look, own) = (&set.looks[&p.habit], named(&p.habit).unwrap());
            for b in at.values() {
                let mut woods = look.bands.iter().map(|b| &b.wood).chain([&look.wood, &look.limbs]).filter(|w| !w.is_empty());
                let fits = if leafy(b) { [&look.leaves, &look.second].iter().any(|l| b.split('[').next() == Some(l.as_str())) || b.contains(&p.habit) } else { woods.any(|w| b.contains(w.as_str())) };
                assert!(fits, "{what}: {b} is not of its species");
            }
            assert!((def.size[1] as f32 - p.height).abs() <= 0.1 * p.height + 2.0, "{what}: {} blocks tall", def.size[1]);
            assert!(at.get(&[0; 3]).is_some_and(|b| !leafy(b)), "{what}: no wood at its foot");
            // Each leaf holds to wood: a tuft is two blocks wide, so that it
            // still touches what stands two blocks away.
            let held = reached(wood.clone(), &near, |k| at.get(k).is_some_and(|b| leafy(b)));
            assert_eq!(held.len(), at.len(), "{what}: leaves that hold to nothing");
            // No log ends under bare sky.
            for k in wood.iter().filter(|k| k[1] > 2 && at[*k].contains("_log")) {
                assert!(near.iter().filter(|d| d[1] > 0 && d[0].abs() < 2 && d[2].abs() < 2).any(|d| at.contains_key(&[k[0] + d[0], k[1] + d[1], k[2] + d[2]])), "{what}: the cut end of the log at {k:?} shows");
            }
            let (full, sky, flat) = crown(&at);
            assert!(p.height < 14.0 || full < 0.5, "{what}: its crown is a ball");
            // (A pine's pads and a conifer's sprays are laid side by side, a
            // willow's strands one under the other.)
            if own.conifer() || p.habit == "pine" {
                continue;
            }
            let faces = leaves.iter().flat_map(|k| [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map(|d| [k[0] + d[0], k[1] + d[1], k[2] + d[2]])).filter(|n| at.get(n).is_some_and(|b| leafy(b))).count();
            assert!(faces * 20 <= leaves.len() * 11, "{what}: {faces} faces between {} tufts", leaves.len());
            assert!(flat <= 4, "{what}: {flat} tufts side by side on its top");
            assert!(p.height < 14.0 || sky > 0.02, "{what}: no sky inside its crown");
        }
    }

    #[test]
    fn the_same_settings_give_the_same_smooth_tree() {
        let set = mods();
        for name in NAMES {
            for block_set in [None, Some(Box::new(set.clone()))] {
                let p = TreeParams { block_set, ..species(name, 17.0, 5, 1) };
                let (a, b, other) = (grow(&p, ""), grow(&p, ""), grow(&TreeParams { seed: 6, ..p.clone() }, ""));
                assert!(a.size == b.size && a.anchor == b.anchor && a.palette == b.palette && a.blocks == b.blocks, "{name}");
                assert!(a.blocks != other.blocks, "{name}: another seed gives the same tree");
            }
        }
    }

    #[test]
    fn a_smooth_tree_grows_at_any_settings() {
        let set = mods();
        for (n, name) in NAMES.into_iter().enumerate() {
            for (i, height) in [2.0, 5.0, 12.0, 32.0].into_iter().enumerate() {
                for (j, far) in [0.0, 1.0].into_iter().enumerate() {
                    let own = species(name, height, 11 + n as u64, [0, 2, 4, 9][(i + n) % 4]);
                    let p = TreeParams { trunk: 1.0 + 8.0 * far, start: far, length: 1.0 - far, leaf_density: far.max(0.2), ..own };
                    let block_set = ((i + j + n) % 2 == 0).then(|| Box::new(set.clone()));
                    let def = grow(&TreeParams { block_set, ..p }, "");
                    assert!(def.size[1] >= 2 && blocks(&def).len() > 1, "{name}, {height} blocks tall: nothing grew");
                }
            }
        }
    }
}
