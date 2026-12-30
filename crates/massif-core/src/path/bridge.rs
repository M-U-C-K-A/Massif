//! The bridges of a path: where it needs one, of what kind, and the blocks
//! of each.
//!
//! A bridge is worked out along the path and across it (blocks from its
//! start, blocks aside of its middle), never along the axes of the map, so
//! that it follows a bend and widens with the path. It begins a little
//! before the gap and ends a little after, at the path's own height at both
//! ends; its deck rises between them by half blocks, by stairs where it is
//! steep; what carries it goes down to the bed or to the land.

use super::course::STEP;
use super::lay::{AROUND, Cell, Layer, PathReport, PathSpec, PathPlan, SIDES, along, facing, heading, name_of, slab_state, unit};
use super::style::Style;
use crate::compose::{block_top, hash3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The kinds of bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeKind {
    /// Of stone, on arches that rest on piers.
    Arches,
    /// The same, a gate between two towers at each end.
    Towers,
    /// Of wood, its back high.
    Humpback,
    /// Of wood, level, on piles.
    Flat,
    /// Of wood, under a roof.
    Covered,
    /// Planks hung between two banks.
    Rope,
    /// Of stone, wide arches, a balustrade and pillars with lamps.
    Monumental,
}

impl BridgeKind {
    pub const ALL: [BridgeKind; 7] = [BridgeKind::Arches, BridgeKind::Towers, BridgeKind::Monumental, BridgeKind::Humpback, BridgeKind::Flat, BridgeKind::Covered, BridgeKind::Rope];

    fn stone(self) -> bool {
        matches!(self, BridgeKind::Arches | BridgeKind::Towers | BridgeKind::Monumental)
    }

    /// Whether one may stand over a gap `span` blocks long on a way `width`
    /// blocks wide: far wider than what the style asks one for by itself.
    pub fn fits(self, span: f32, width: f32) -> bool {
        match self {
            BridgeKind::Arches | BridgeKind::Flat => true,
            BridgeKind::Towers => span >= 9.0,
            BridgeKind::Monumental => span >= 12.0,
            BridgeKind::Humpback => span <= 44.0,
            BridgeKind::Covered => width >= 2.0 && span <= 80.0,
            BridgeKind::Rope => width <= 7.0,
        }
    }

    /// Blocks past the way's edge that belong to it.
    pub(super) fn beyond(self) -> f32 {
        match self {
            BridgeKind::Towers => 4.6,
            BridgeKind::Monumental => 4.1,
            BridgeKind::Covered | BridgeKind::Arches => 2.6,
            _ => 1.8,
        }
    }
}

/// A bridge of a path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// Its first and its last point of the course.
    pub from: usize,
    pub to: usize,
    /// Those of the gap it crosses.
    pub a: usize,
    pub b: usize,
    pub kind: BridgeKind,
    /// Whether that kind was chosen for this bridge alone.
    pub own: bool,
    /// Its middle, which a choice is kept by.
    pub at: (f32, f32),
    /// The level of the water under it, if there is any.
    pub water: Option<f32>,
    /// The kind it was and has no room for any more.
    pub instead: Option<BridgeKind>,
    /// How many arches it has, or spaces between its piles, and gates.
    pub bays: u16,
    pub gates: u8,
    /// How high it was chosen to stand, if it was.
    pub height: Option<super::plan::Height>,
}

/// How wide the arches of a bridge of stone are and how thick its piers; how
/// far apart the piles of one of wood stand.
fn pitch(kind: BridgeKind, gap: f32) -> (f32, f32) {
    match kind {
        BridgeKind::Monumental => (13.0, 4.0),
        BridgeKind::Humpback => (6.0, 0.0),
        BridgeKind::Flat | BridgeKind::Covered | BridgeKind::Rope => (5.0, 0.0),
        _ if gap <= 12.0 => (12.0, 2.0),
        _ if gap <= 30.0 => (7.0, 2.0),
        _ => (9.0, 3.0),
    }
}

/// How many arches (or spaces between piles) a bridge has over `gap` blocks:
/// as many as it had, `was` (0: unknown), while they are neither too narrow
/// nor too wide.
pub(super) fn bays(kind: BridgeKind, gap: f32, was: u16) -> u16 {
    let (clear, thick) = pitch(kind, gap);
    let (least, most) = match kind {
        BridgeKind::Monumental => (7.0, 25.0),
        k if k.stone() => (4.5, 17.0),
        _ => (3.2, 7.6),
    };
    if was > 0 && (least..=most).contains(&((gap + thick) / was as f32 - thick)) {
        return was;
    }
    let n = (((gap + thick) / (clear + thick)).round() as u16).max(1);
    // (Of arches an odd number, one in the middle.)
    if kind.stone() && n.is_multiple_of(2) && gap / (n + 1) as f32 > 5.0 + thick { n + 1 } else { n }
}

/// How many gates a bridge with towers has.
pub(super) fn gates(kind: BridgeKind, gap: f32, was: u8) -> u8 {
    match (kind, was) {
        (BridgeKind::Towers, 1 | 2) if (11.0..=20.0).contains(&gap) => was,
        (BridgeKind::Towers, _) => 1 + (gap >= 14.0) as u8,
        _ => 0,
    }
}

impl Span {
    /// The gap's length in blocks.
    pub fn length(&self) -> f32 {
        (self.b - self.a + 1) as f32 * STEP
    }
}

/// The blocks a bridge is built of, from the path's style.
struct Kit {
    /// The stones of its body, and those that edge its arches.
    body: String,
    trim: String,
    wall: String,
    /// Upright and lying timbers, boards, a fence.
    log: String,
    beam: String,
    planks: String,
    slab: String,
    stairs: String,
    fence: String,
    light: String,
    /// The cut stones as slabs and stairs; a tower's roof.
    trim_slab: String,
    trim_stairs: String,
    roof: String,
    roof_stairs: String,
}

/// Whether a style's bridges are of stone.
pub(super) fn stone_built(style: &Style) -> bool {
    let b = name_of(&style.bridge.beam);
    !(b.is_empty() || ["_log", "_wood", "_planks", "_stem", "_hyphae", "bamboo_block"].iter().any(|e| b.ends_with(e)))
}

/// The kind a style and the gap ask for: `span` blocks long, the deck
/// `high` blocks over what it crosses, the way `width` wide.
pub fn automatic(style: &Style, span: f32, high: f32, width: f32, dry: bool) -> BridgeKind {
    let of = if style.base.is_empty() { style.id.as_str() } else { style.base.as_str() };
    if stone_built(style) {
        return match of {
            "royal" if span > 30.0 => BridgeKind::Monumental,
            "town" | "stone" | "brick" | "nether" if span > 30.0 => BridgeKind::Towers,
            _ => BridgeKind::Arches,
        };
    }
    if dry && high >= 8.0 && width <= 3.6 && span >= 12.0 {
        return BridgeKind::Rope;
    }
    match of {
        "japanese" | "cherry" | "flower" if span <= 26.0 => BridgeKind::Humpback,
        "country" | "autumn" | "snow" | "mountain" if (9.0..=34.0).contains(&span) && width >= 2.6 => BridgeKind::Covered,
        _ if span <= 8.0 && !dry => BridgeKind::Humpback,
        _ => BridgeKind::Flat,
    }
}

impl Kit {
    fn of(style: &Style, kind: BridgeKind, exists: &dyn Fn(&str) -> bool) -> Kit {
        let first = |of: &[&str]| of.iter().map(|s| format!("minecraft:{s}")).find(|s| exists(s)).unwrap_or_else(|| format!("minecraft:{}", of[of.len() - 1]));
        let b = &style.bridge;
        let stone = stone_built(style);
        // A bridge of stone on a path whose bridges are of wood, and the
        // other way round.
        let (body, wall) = if stone { (name_of(&b.beam).to_owned(), name_of(&b.rail).to_owned()) } else { (first(&["cobblestone"]), first(&["cobblestone_wall"])) };
        let trim = match body.trim_start_matches("minecraft:") {
            "cobblestone" | "mossy_stone_bricks" => first(&["stone_bricks"]),
            // Rubble walls, dressed stones where they are cut: the arches,
            // the parapet, the corners.
            "stone_bricks" if style.id != "royal" && style.base != "royal" => body.clone(),
            "cut_sandstone" => first(&["smooth_sandstone"]),
            "bricks" => first(&["stone_bricks"]),
            "nether_bricks" => first(&["polished_blackstone", "red_nether_bricks"]),
            "purpur_block" => first(&["purpur_pillar"]),
            "stone_bricks" => first(&["smooth_quartz"]),
            _ => body.clone(),
        };
        let body = if trim == body && body == "minecraft:stone_bricks" && exists("minecraft:cobblestone") { "minecraft:cobblestone".to_owned() } else { body };
        let wood = if stone { if exists("minecraft:dark_oak_planks") { "dark_oak".to_owned() } else { "oak".to_owned() } } else { name_of(&b.deck).trim_start_matches("minecraft:").trim_end_matches("_slab").to_owned() };
        let known = |end: &str, or: &str| {
            let s = format!("minecraft:{wood}{end}");
            if exists(&s) { s } else { first(&[or]) }
        };
        let (log, beam, fence) = if stone { (known("_log", "oak_log"), format!("minecraft:stripped_{wood}_log"), known("_fence", "oak_fence")) } else { (b.pile.clone(), b.beam.clone(), b.rail.clone()) };
        let of_stone = |form: &str| form_of(&body, form, exists);
        let (slab, stairs) = if kind.stone() {
            (of_stone("slab").unwrap_or_else(|| if stone { b.deck.clone() } else { "minecraft:cobblestone_slab".into() }), of_stone("stairs").unwrap_or_else(|| "minecraft:stone_brick_stairs".into()))
        } else {
            (if stone { known("_slab", "oak_slab") } else { b.deck.clone() }, known("_stairs", "oak_stairs"))
        };
        let light = style.lamp.as_ref().map(|l| l.light.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| "minecraft:lantern".into());
        let trim_slab = form_of(&trim, "slab", exists).unwrap_or_else(|| slab.clone());
        let trim_stairs = form_of(&trim, "stairs", exists).unwrap_or_else(|| stairs.clone());
        let roof = first(&["deepslate_tiles", "dark_oak_planks"]);
        let roof_stairs = first(&["deepslate_tile_stairs", "dark_oak_stairs"]);
        Kit { trim_slab, trim_stairs, roof, roof_stairs, body, trim, wall, planks: known("_planks", "oak_planks"), log, beam, slab, stairs, fence, light }
    }
}

/// The surface of a stone deck: the path's own where it is paved, the
/// bridge's stones where it is of earth.
fn paving(style: &Style, kit: &Kit, c: Cell, seed: u64) -> String {
    const SOFT: [&str; 12] = ["dirt", "mud", "sand", "grass", "podzol", "gravel", "leaves", "moss", "mycelium", "soul", "snow", "rooted"];
    let s = super::lay::choose(&style.surface, c.0, c.1, seed ^ 0xb10c, false);
    let n = name_of(s).trim_start_matches("minecraft:");
    if n.is_empty() || SOFT.iter().any(|w| n.contains(w)) && !n.contains("sandstone") && !n.contains("mud_brick") || n.contains("log") || n.contains("planks") { kit.body.clone() } else { s.to_owned() }
}

/// The slab of a stone, where there is one.
fn slab_of(stone: &str, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    form_of(stone, "slab", exists)
}

/// The slab or the stairs (`form`) of a stone.
fn form_of(stone: &str, form: &str, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    let n = name_of(stone);
    [format!("{n}_{form}"), format!("{}_{form}", n.trim_end_matches('s')), format!("{}_{form}", n.trim_end_matches("_block"))].into_iter().find(|s| exists(s))
}

fn log_up(state: &str) -> String {
    let n = name_of(state);
    if n.ends_with("_log") || n.ends_with("_stem") || n.ends_with("_pillar") { format!("{n}[axis=y]") } else { state.to_owned() }
}

fn stairs(state: &str, to: (i32, i32), top: bool) -> String {
    format!("{}[facing={},half={},shape=straight,waterlogged=false]", name_of(state), facing(to), if top { "top" } else { "bottom" })
}

/// A column of a bridge: its point of the course, how far aside it is (to
/// the right: more than 0) and how far past the way's edge.
#[derive(Clone, Copy)]
struct Col {
    k: usize,
    t: f32,
    over: f32,
    way: bool,
}

/// Build the bridges of `plan`: `cols` are the columns near the path (each
/// with its nearest point and how far that is), `way` those of the way. The
/// height one stands at on each column of their decks is noted in `walk`.
pub(super) fn build(l: &mut Layer, spec: &PathSpec, plan: &PathPlan, near: &[(Cell, usize, f32)], way: &HashMap<Cell, (usize, f32)>, walk: &mut HashMap<Cell, i16>, report: &mut PathReport) {
    for span in &plan.spans {
        one(l, spec, plan, span, near, way, walk, report);
    }
}

#[allow(clippy::too_many_arguments)]
fn one(l: &mut Layer, spec: &PathSpec, plan: &PathPlan, span: &Span, near: &[(Cell, usize, f32)], way: &HashMap<Cell, (usize, f32)>, walk: &mut HashMap<Cell, i16>, report: &mut PathReport) {
    let course = &plan.road.course;
    let kind = span.kind;
    let kit = Kit::of(&spec.style, kind, l.exists);
    let seed = spec.seed ^ 0xb71d;
    let n = course.len();
    let half = |k: usize| (plan.road.profile[k] * 2.0).round() as i32;
    let top = |k: usize| half(k).div_euclid(2);
    // Its columns, by place.
    let mut cols: BTreeMap<Cell, Col> = BTreeMap::new();
    for &(c, k, dist) in near {
        if k < span.from || k > span.to {
            continue;
        }
        let h = heading(course, k);
        let (dx, dz) = (c.0 as f32 + 0.5 - course[k].0, c.1 as f32 + 0.5 - course[k].1);
        let (along, t) = (h.0 * dx + h.1 * dz, h.0 * dz - h.1 * dx);
        // Past the end of the whole path there is nothing beside it.
        if (k == 0 || k == n - 1) && along.abs() > 0.6 {
            continue;
        }
        let over = dist - plan.road.half(k, spec.width);
        let own = way.contains_key(&c);
        if own || over <= kind.beyond() {
            cols.insert(c, Col { k, t, over, way: own });
        }
    }
    // The ring round the deck: every column by a side or a corner of it that
    // is not on the way itself.
    let mut ring: BTreeMap<Cell, usize> = BTreeMap::new();
    let mut corners: Vec<(Cell, Col)> = Vec::new();
    for (&c, col) in cols.iter().filter(|c| c.1.way) {
        for a in AROUND {
            let o = (c.0 + a.0, c.1 + a.1);
            if way.contains_key(&o) || l.there.walk.contains_key(&o) && !clears(l, o, top(col.k)) || l.there.built.contains(&o) {
                continue;
            }
            if let Some(q) = cols.get(&o).filter(|q| !q.way) {
                ring.insert(o, q.k);
            } else if !cols.contains_key(&o) && (span.from + 3..span.to.saturating_sub(2)).contains(&col.k) {
                // (Inside a sharp bend, nearer to another stretch.)
                ring.insert(o, col.k);
                corners.push((o, Col { k: col.k, t: col.t + 0.7 * col.t.signum(), over: 0.7, way: false }));
            }
        }
    }
    cols.extend(corners);
    let free = |l: &Layer, c: Cell| !l.there.built.contains(&c) && l.lets(c);
    let ground = |l: &mut Layer, c: Cell| l.ground.at(c.0, c.1).map(|g| block_top(g.0));
    // Nothing stands under another way it passes over.
    let floor_of = |l: &Layer, c: Cell| l.there.walk.get(&c).map(|w| (w.0 + 4.0).ceil() as i32);
    let gap = span.length();
    let (sa, sb) = (span.a as f32 * STEP, (span.b + 1) as f32 * STEP);
    let at = |k: usize| k as f32 * STEP + STEP / 2.0;

    // Where its piers stand, along it: their middles.
    let thick = if kind.stone() { pitch(kind, gap).1 } else { 2.0 };
    let arches = if kind.stone() { span.bays.max(1) as usize } else { 1 };
    // The widest arch in the middle.
    let share: Vec<f32> = (0..arches).map(|i| if arches < 3 { 1.0 } else { 1.0 + 0.45 * (1.0 - (2.0 * i as f32 / (arches - 1) as f32 - 1.0).abs()) }).collect();
    let open = (gap - thick * (arches - 1) as f32) / share.iter().sum::<f32>();
    let mut piers: Vec<f32> = Vec::new();
    let mut end = sa;
    for w in &share[..arches - 1] {
        end += open * w + thick;
        piers.push(end - thick / 2.0);
    }
    if kind.stone() {
        // One that would stand on another way goes: the arch is the wider.
        piers.retain(|&m| !cols.iter().any(|(c, q)| (at(q.k) - m).abs() <= thick / 2.0 + 0.5 && l.there.ways.contains(c)));
    }
    let mut openings: Vec<(f32, f32)> = Vec::new();
    let mut from = sa;
    for &m in &piers {
        openings.push((from, m - thick / 2.0));
        from = m + thick / 2.0;
    }
    openings.push((from, sb));
    let water = span.water;
    // How high the hollow under it reaches at a place along it (`None`: it
    // is solid there).
    let lowest = {
        let mut low = f32::MAX;
        for (c, _) in cols.iter().filter(|c| c.1.way) {
            low = low.min(ground(l, *c).unwrap_or(0) as f32);
        }
        water.map_or(low, |w| w.max(low))
    };
    let under = |s: f32| -> Option<f32> {
        let &(p, q) = openings.iter().find(|o| s >= o.0 && s <= o.1)?;
        let (m, r) = ((p + q) / 2.0, ((q - p) / 2.0).max(0.5));
        let k = ((m / STEP) as usize).min(n - 1);
        // Its crown a block under the deck's own, lower where the deck is.
        let crown = plan.road.profile[k] - 1.75;
        let rise = r.min(crown - lowest).max(0.0) * if r > 5.0 && crown - lowest > r { 0.95 } else { 1.0 };
        let x = ((s - m) / r).clamp(-1.0, 1.0);
        Some(crown - rise + rise * (1.0 - x * x).sqrt())
    };

    let mut taken: Vec<Cell> = Vec::new();
    // The deck, and the body under it.
    for (&c, col) in cols.iter().filter(|c| c.1.way) {
        if !free(l, c) {
            continue;
        }
        let (h, y) = (half(col.k), top(col.k));
        let Some(g) = ground(l, c) else { continue };
        walk.insert(c, h as i16);
        report.deck += 1;
        // The next column up the deck, where it is a whole block higher.
        let head = heading(course, col.k);
        let up = SIDES
            .iter()
            .filter_map(|s| Some((*s, half(cols.get(&(c.0 + s.0, c.1 + s.1)).filter(|q| q.way)?.k))))
            .filter(|u| u.1 >= h + 2)
            .max_by(|a, b| (head.0 * a.0.0 as f32 + head.1 * a.0.1 as f32).abs().total_cmp(&(head.0 * b.0.0 as f32 + head.1 * b.0.1 as f32).abs()))
            .map(|u| u.0);
        let odd = h.rem_euclid(2) == 1;
        // The land over it is cut.
        if g > y {
            l.tops.insert(c, y as f32);
        }
        l.bare.insert(c);
        if kind.stone() {
            let pave = paving(&spec.style, &kit, c, spec.seed);
            if let Some(to) = up {
                l.put(c.0, y, c.1, stairs(&kit.stairs, to, false));
            } else if odd {
                // A half step in the stone it is paved with.
                let slab = slab_of(&pave, l.exists).unwrap_or_else(|| kit.slab.clone());
                l.put(c.0, y, c.1, slab_state(&slab, false));
            }
            l.put(c.0, y - 1, c.1, pave);
            let s = at(col.k);
            let hollow = under(s);
            let low = match hollow {
                Some(_) => curved(l, c, (under(s - 0.25), under(s + 0.25)), back(head), (&kit.slab, &kit.stairs), y - 1),
                None => g - 1,
            };
            let low = floor_of(l, c).map_or(low, |f| low.max(f)).max(g - 1);
            for by in low..y - 1 {
                l.put(c.0, by, c.1, weathered(&kit, c, by, water, seed));
            }
        } else {
            if let Some(to) = up {
                l.put(c.0, y, c.1, stairs(&kit.stairs, to, false));
                l.put(c.0, y - 1, c.1, slab_state(&kit.slab, true));
            } else if odd {
                l.put(c.0, y, c.1, slab_state(&kit.slab, false));
            } else {
                l.put(c.0, y - 1, c.1, slab_state(&kit.slab, true));
            }
            // On land it lies on it.
            if g >= y - 1 && !l.blocks.contains_key(&[c.0, y - 1, c.1]) {
                l.put(c.0, y - 1, c.1, kit.planks.clone());
            }
            if g < y - 1 && (col.k < span.a || col.k > span.b) {
                for by in g..y - 1 {
                    l.put(c.0, by, c.1, kit.planks.clone());
                }
                if odd {
                    l.put(c.0, y - 1, c.1, kit.planks.clone());
                }
            }
        }
        taken.push(c);
    }

    // Beside it, all along: its faces, and the railing.
    let reach_y = |k: usize| (half(k) + 1).div_euclid(2) - 1;
    let mut rail: BTreeMap<Cell, i32> = BTreeMap::new();
    for (&c, &k) in &ring {
        if !free(l, c) {
            continue;
        }
        let Some(g) = ground(l, c) else { continue };
        let y = reach_y(k);
        if g > y + 1 {
            l.tops.insert(c, (y + 1) as f32);
        }
        l.bare.insert(c);
        let head = heading(course, k);
        let along_x = head.0.abs() >= head.1.abs();
        if kind.stone() {
            let s = at(k);
            let low = match under(s) {
                Some(_) => curved(l, c, (under(s - 0.25), under(s + 0.25)), back(head), (&kit.trim_slab, &kit.trim_stairs), y),
                None => g - 1,
            };
            let low = floor_of(l, c).map_or(low, |f| low.max(f)).max(g - 1).min(y);
            let key = openings.iter().any(|o| ((o.0 + o.1) / 2.0 - s).abs() < 0.6);
            for by in low..=y {
                // The stones round the arch, side by side up the curve, not
                // corner to corner; its keystone; a string course where the
                // bridge is grand.
                let edge = low > g && under(s).is_some() && (by <= low + key as i32 || [-1.0, 1.0].iter().filter_map(|d| under(s + d)).any(|u| (by as f32) < u + 0.3));
                let t = if edge || by == y && kind == BridgeKind::Monumental { kit.trim.clone() } else { weathered(&kit, c, by, water, seed) };
                l.put(c.0, by, c.1, t);
            }
        } else if kind == BridgeKind::Rope {
            // (Its ropes hold to the planks.)
        } else {
            l.put(c.0, y, c.1, along(&kit.beam, along_x));
            if k < span.a || k > span.b {
                for by in g..y {
                    l.put(c.0, by, c.1, kit.planks.clone());
                }
            }
        }
        rail.insert(c, y);
        taken.push(c);
    }
    // The railing steps up without a gap: as high as its neighbours' foot.
    for (&c, &y) in &rail {
        let k = ring[&c];
        let next = AROUND.iter().filter_map(|a| rail.get(&(c.0 + a.0, c.1 + a.1))).copied().max().unwrap_or(y).max(y);
        let even = half(k).rem_euclid(2) == 0;
        match kind {
            BridgeKind::Arches | BridgeKind::Towers | BridgeKind::Monumental => {
                // A parapet whose top rises by half blocks, as the way does,
                // a block and a half over it. Between towers it is a block
                // high, its merlons two blocks in four.
                let merlon = kind == BridgeKind::Towers && (at(k) / 2.0).floor() as i32 % 2 == 0;
                let top = half(k) + if kind != BridgeKind::Towers { 3 } else if merlon { 4 } else { 2 };
                // Where a grand bridge is level, a balustrade under its coping.
                let level = kind == BridgeKind::Monumental && even && (k.saturating_sub(3)..=(k + 3).min(n - 1)).all(|j| half(j) == half(k));
                for by in y + 1..top.div_euclid(2) {
                    l.put(c.0, by, c.1, if level { kit.wall.clone() } else { kit.trim.clone() });
                }
                if top.rem_euclid(2) == 1 {
                    l.put(c.0, top.div_euclid(2), c.1, slab_state(&kit.trim_slab, false));
                }
            }
            BridgeKind::Rope => {
                // Two ropes: a fence along the planks and no more.
                let foot = half(k).div_euclid(2) - even as i32;
                let hand = half(k).div_euclid(2) + (!even) as i32;
                for by in foot..=hand.max(foot) {
                    if ground(l, c).is_none_or(|g| by >= g) {
                        l.put(c.0, by, c.1, kit.fence.clone());
                    }
                }
            }
            _ => {
                for by in y + 1..=next + 1 {
                    l.put(c.0, by, c.1, kit.fence.clone());
                }
            }
        }
    }

    // What stands on both sides at a place along it, in pairs.
    let pair = |cols: &BTreeMap<Cell, usize>, s: f32, right: bool| -> Option<Cell> {
        let k = ((s / STEP) as usize).min(n - 1);
        let h = heading(course, k);
        let o = (plan.road.half(k, spec.width) + 0.5) * if right { 1.0 } else { -1.0 };
        let p = (course[k].0 - h.1 * o, course[k].1 + h.0 * o);
        let far = |c: &Cell| (c.0 as f32 + 0.5 - p.0).hypot(c.1 as f32 + 0.5 - p.1);
        cols.keys().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|c| far(c) < 1.6).copied()
    };
    let lit = spec.lamps > 0;
    let down = |l: &mut Layer, c: Cell, from: i32, state: &str| {
        // To the bed, a block into it.
        let Some(g) = l.ground.at(c.0, c.1).map(|g| block_top(g.0)) else { return };
        if l.there.ways.contains(&c) {
            return;
        }
        for by in g - 1..=from {
            l.put(c.0, by, c.1, state.to_owned());
        }
    };
    let (s0, s1) = (at(span.from), at(span.to));
    match kind {
        BridgeKind::Arches | BridgeKind::Towers | BridgeKind::Monumental => {
            // The piers' noses, up to a block over the water, a slope on top.
            for (&c, col) in cols.iter().filter(|c| !c.1.way && !ring.contains_key(c.0)) {
                let s = at(col.k);
                let Some(m) = piers.iter().find(|m| (s - **m).abs() <= thick / 2.0) else { continue };
                if !free(l, c) || l.there.ways.contains(&c) {
                    continue;
                }
                let Some(g) = ground(l, c) else { continue };
                let (deck, off) = (reach_y(col.k), (s - m).abs());
                if kind == BridgeKind::Monumental {
                    // A buttress as high as the deck, a pillar on it.
                    if col.over <= 2.6 {
                        for by in g - 1..=deck {
                            l.put(c.0, by, c.1, if by == deck { kit.trim.clone() } else { weathered(&kit, c, by, water, seed) });
                        }
                        l.put(c.0, deck + 1, c.1, slab_state(&kit.trim_slab, false));
                        taken.push(c);
                    }
                    continue;
                }
                let nose = col.over + off;
                if nose <= 2.6 + thick / 4.0 {
                    let up = (water.unwrap_or(g as f32) as i32 + 1).min(deck - 2);
                    // (Their tops slope up to the pier.)
                    let up = if col.over < 2.0 { (up + 1).min(deck - 2) } else { up };
                    let head = heading(course, col.k);
                    let to = if head.0.abs() >= head.1.abs() { (0, -(col.t * head.0).signum() as i32) } else { ((col.t * head.1).signum() as i32, 0) };
                    for by in g - 1..=up {
                        l.put(c.0, by, c.1, weathered(&kit, c, by, water, seed));
                    }
                    if up >= g {
                        l.put(c.0, up + 1, c.1, stairs(&kit.trim_stairs, to, false));
                    }
                    taken.push(c);
                }
            }
            // Over each pier and at both ends, a pillar in the railing.
            let mut posts: Vec<f32> = piers.clone();
            posts.extend([s0 + 0.5, s1 - 0.5]);
            for (i, &s) in posts.iter().enumerate() {
                for right in [false, true] {
                    let Some(c) = pair(&ring, s, right).filter(|c| rail.contains_key(c)) else { continue };
                    let y = rail[&c];
                    let end = i + 2 >= posts.len();
                    if kind == BridgeKind::Monumental {
                        if end {
                            l.put(c.0, y + 1, c.1, kit.trim.clone());
                            l.put(c.0, y + 2, c.1, kit.trim.clone());
                            // An obelisk on either side of the way in.
                            let m = if s < (s0 + s1) / 2.0 { s + 1.5 } else { s - 1.5 };
                            report.lamps += obelisk(l, &kit, plan, spec, way, (m, right), (seed, lit), &mut taken) as usize;
                        } else {
                            pylon(l, &kit, c, y + 1, lit);
                            report.lamps += lit as usize;
                        }
                    } else if kind == BridgeKind::Arches {
                        l.put(c.0, y + 1, c.1, kit.trim.clone());
                        l.put(c.0, y + 2, c.1, kit.trim.clone());
                        // (The same from either end.)
                        let lamp = lit && (end || i.min(piers.len() - 1 - i) % 2 == 0);
                        l.put(c.0, y + 3, c.1, if lamp { kit.wall.clone() } else { slab_state(&kit.trim_slab, false) });
                        if lamp {
                            l.put(c.0, y + 4, c.1, kit.light.clone());
                            report.lamps += 1;
                        }
                    }
                }
            }
            if kind == BridgeKind::Towers {
                let ends: &[bool] = if span.gates == 2 { &[true, false] } else { &[true] };
                for &first in ends {
                    gate(l, &kit, plan, spec, way, span, &cols, first, (water, seed, lit), &mut taken, report);
                }
            }
        }
        BridgeKind::Flat | BridgeKind::Covered | BridgeKind::Humpback => {
            // Piles two by two, a beam between them under the deck.
            let count = span.bays.max(1) as usize;
            for i in 0..=count {
                let s = sa + gap * i as f32 / count as f32;
                let mut feet = Vec::new();
                for right in [false, true] {
                    let Some(c) = pair(&ring, s, right).filter(|c| rail.contains_key(c)) else { continue };
                    down(l, c, rail[&c], &log_up(&kit.log));
                    feet.push(c);
                    if kind != BridgeKind::Covered {
                        // Its head over the railing.
                        let y = rail[&c];
                        l.put(c.0, y + 1, c.1, log_up(&kit.log));
                        let lamp = lit && i % 2 == 0;
                        l.put(c.0, y + 2, c.1, if lamp { kit.fence.clone() } else { slab_state(&kit.slab, false) });
                        if lamp {
                            l.put(c.0, y + 3, c.1, kit.light.clone());
                            report.lamps += 1;
                        }
                    }
                }
                if let [p, q] = feet[..] {
                    let steps = (p.0 - q.0).abs().max((p.1 - q.1).abs());
                    for j in 1..steps {
                        let c = (p.0 + (q.0 - p.0) * j / steps, p.1 + (q.1 - p.1) * j / steps);
                        let y = cols.get(&c).map_or(rail[&p], |q| top(q.k)) - 2;
                        if ground(l, c).is_some_and(|g| g <= y) && !l.blocks.contains_key(&[c.0, y, c.1]) && !l.there.walk.contains_key(&c) {
                            l.put(c.0, y, c.1, along(&kit.beam, (p.0 - q.0).abs() >= (p.1 - q.1).abs()));
                            l.put(c.0, y + 1, c.1, l.blocks.get(&[c.0, y + 1, c.1]).cloned().unwrap_or_else(|| slab_state(&kit.slab, true)));
                            // A wide one stands on its middle too.
                            if steps >= 7 && j == steps / 2 {
                                down(l, c, y, &log_up(&kit.log));
                            }
                        }
                    }
                }
            }
            if kind == BridgeKind::Covered {
                roof(l, &kit, plan, span, &cols, &rail, (s0, s1), lit, &mut taken, report);
            }
        }
        BridgeKind::Rope => {
            // Two posts at each end, in the ground.
            for s in [sa - 0.6, sb + 0.6] {
                for right in [false, true] {
                    let Some(c) = pair(&ring, s, right).filter(|c| rail.contains_key(c)) else { continue };
                    let y = rail[&c];
                    down(l, c, y + 2, &log_up(&kit.log));
                    if ground(l, c).is_none_or(|g| g > y + 2) {
                        continue;
                    }
                    l.put(c.0, y + 3, c.1, kit.fence.clone());
                    if lit {
                        l.put(c.0, y + 4, c.1, kit.light.clone());
                        report.lamps += 1;
                    }
                }
            }
        }
    }
    for c in taken {
        l.taken.insert(c);
    }
    // Nothing of the path's is set beside it.
    for &(c, k, dist) in near {
        if (span.from..=span.to).contains(&k) && dist <= plan.road.half(k, spec.width) + 6.0 {
            l.taken.insert(c);
        }
    }
}

/// Whether what stands in column `c` leaves the height of the deck clear.
fn clears(l: &Layer, c: Cell, y: i32) -> bool {
    l.there.walk.get(&c).is_none_or(|w| w.0 + 4.0 <= y as f32)
}

/// The way back along a course, as a side of a block.
fn back(head: (f32, f32)) -> Option<(i32, i32)> {
    if head.0.abs().max(head.1.abs()) < 0.8 {
        // Across the axes, stairs would show their teeth.
        None
    } else if head.0.abs() >= head.1.abs() {
        Some((-head.0.signum() as i32, 0))
    } else {
        Some((0, -head.1.signum() as i32))
    }
}

/// Round off a hollow over a column, which reaches up to `u` on either half
/// of it (`None`: solid there), the first half on the side `to`: a slab or
/// stairs, upside down, where it ends within a block. Returns the first
/// whole block over it.
fn curved(l: &mut Layer, c: Cell, u: (Option<f32>, Option<f32>), to: Option<(i32, i32)>, (slab, steps): (&str, &str), most: i32) -> i32 {
    let (a, b) = (u.0.unwrap_or(f32::MIN), u.1.unwrap_or(f32::MIN));
    let (a, b) = if to.is_some() { (a, b) } else { (a.max(b), a.max(b)) };
    let from = a.min(b).max(a.max(b) - 6.0).floor() as i32;
    for by in from..most {
        let y = by as f32;
        let (low, high) = ((a <= y + 0.25, b <= y + 0.25), (a <= y + 0.75, b <= y + 0.75));
        match (low, high) {
            ((true, true), _) => return by,
            ((true, false), (_, true)) => l.put(c.0, by, c.1, stairs(steps, to.unwrap_or((1, 0)), true)),
            ((false, true), (true, _)) => {
                let t = to.unwrap_or((1, 0));
                l.put(c.0, by, c.1, stairs(steps, (-t.0, -t.1), true));
            }
            (_, (true, true)) => l.put(c.0, by, c.1, slab_state(slab, true)),
            _ => {}
        }
    }
    most
}

/// A stone of the body: mossy by the water, cracked here and there.
fn weathered(kit: &Kit, c: Cell, y: i32, water: Option<f32>, seed: u64) -> String {
    let near = water.is_some_and(|w| (y as f32) < w + 1.0);
    let draw = unit(hash3(c.0, y, c.1, seed));
    match kit.body.as_str() {
        "minecraft:stone_bricks" if near && draw < 0.55 => "minecraft:mossy_stone_bricks".into(),
        "minecraft:stone_bricks" if draw < 0.1 => "minecraft:cracked_stone_bricks".into(),
        "minecraft:cobblestone" if near && draw < 0.6 => "minecraft:mossy_cobblestone".into(),
        "minecraft:cobblestone" if draw < 0.18 => "minecraft:andesite".into(),
        _ => kit.body.clone(),
    }
}

/// A pillar in a balustrade.
fn pylon(l: &mut Layer, kit: &Kit, c: Cell, y: i32, lit: bool) {
    l.put(c.0, y, c.1, kit.trim.clone());
    l.put(c.0, y + 1, c.1, kit.trim.clone());
    l.put(c.0, y + 2, c.1, kit.wall.clone());
    if lit {
        l.put(c.0, y + 3, c.1, kit.light.clone());
    }
}

/// An obelisk beside the way into a grand bridge, on a base of three blocks
/// by three that goes down to the land. Whether it was built with a light.
#[allow(clippy::too_many_arguments)]
fn obelisk(l: &mut Layer, kit: &Kit, plan: &PathPlan, spec: &PathSpec, way: &HashMap<Cell, (usize, f32)>, (s, right): (f32, bool), (seed, lit): (u64, bool), taken: &mut Vec<Cell>) -> bool {
    let course = &plan.road.course;
    let k = ((s / STEP) as usize).min(course.len() - 1);
    let h = heading(course, k);
    let o = (plan.road.half(k, spec.width) + 2.6) * if right { 1.0 } else { -1.0 };
    let m = ((course[k].0 - h.1 * o).floor() as i32, (course[k].1 + h.0 * o).floor() as i32);
    let foot: Vec<Cell> = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (m.0 + dx, m.1 + dz))).collect();
    if foot.iter().any(|c| way.contains_key(c) || l.there.built.contains(c) || l.there.walk.contains_key(c) || !l.lets(*c)) {
        return false;
    }
    let Some(lands) = foot.iter().map(|c| l.ground.at(c.0, c.1).map(|g| block_top(g.0))).collect::<Option<Vec<i32>>>() else { return false };
    let y = (plan.road.profile[k].floor() as i32).max(lands.iter().copied().max().unwrap_or(0));
    let y = y + 2;
    for (c, g) in foot.iter().zip(&lands) {
        for by in g - 1..=y {
            l.put(c.0, by, c.1, if by == y || by == y - 2 { kit.trim.clone() } else { weathered(kit, *c, by, None, seed) });
        }
        let d = (c.0 - m.0, c.1 - m.1);
        if d.0 == 0 || d.1 == 0 {
            if d != (0, 0) {
                l.put(c.0, y + 1, c.1, stairs(&kit.trim_stairs, (-d.0, -d.1), false));
            }
        } else {
            l.put(c.0, y + 1, c.1, slab_state(&kit.trim_slab, false));
        }
        taken.push(*c);
    }
    for by in y + 1..=y + 9 {
        l.put(m.0, by, m.1, if by == y + 2 || by == y + 9 { kit.body.clone() } else { kit.trim.clone() });
    }
    l.put(m.0, y + 10, m.1, kit.wall.clone());
    if lit {
        l.put(m.0, y + 11, m.1, kit.light.clone());
    }
    lit
}

/// A gate between two towers at an end of a bridge.
#[allow(clippy::too_many_arguments)]
fn gate(l: &mut Layer, kit: &Kit, plan: &PathPlan, spec: &PathSpec, way: &HashMap<Cell, (usize, f32)>, span: &Span, cols: &BTreeMap<Cell, Col>, first: bool, (water, seed, lit): (Option<f32>, u64, bool), taken: &mut Vec<Cell>, report: &mut PathReport) {
    let course = &plan.road.course;
    // Four blocks along, its middle on the bank by the gap.
    let deep = 4.0;
    let edge = if first { (span.a as f32 * STEP - 0.5).max(span.from as f32 * STEP + deep) } else { ((span.b + 1) as f32 * STEP + 0.5).min(span.to as f32 * STEP - deep) };
    let (p, q) = if first { (edge - deep, edge) } else { (edge, edge + deep) };
    let within = |k: usize| (p..=q).contains(&(k as f32 * STEP + STEP / 2.0));
    let y = (0..course.len()).filter(|&k| within(k)).map(|k| (plan.road.profile[k] * 2.0).round() as i32 / 2).max().unwrap_or(0);
    let wide = cols.values().filter(|c| c.way && within(c.k)).map(|c| c.t.abs()).fold(0.0f32, f32::max) + 0.5;
    let side = 3.2f32;
    // The arch over the way, a little pointed: near four blocks high at its
    // sides, open over the whole width.
    let rise = wide.min(4.0) + 0.6;
    let bow = |t: f32| Some(y as f32 + 2.25 + rise * (1.0 - (t.abs() / (wide + 0.6)).min(1.0).powf(1.6)));
    let storey = (2.25 + rise).ceil() as i32 + 2;
    let high = storey + 4;
    let mut middle: Option<(Cell, f32)> = None;
    // The towers are square to the blocks, whichever way the bridge goes.
    let mid = (((p + q) / 2.0 / STEP) as usize).min(course.len() - 1);
    let head = heading(course, mid);
    let aside = plan.road.half(mid, spec.width) + 2.5 * (head.0.abs() + head.1.abs()) + 0.2;
    let towers = [-aside, aside].map(|o| ((course[mid].0 - head.1 * o).floor() as i32, (course[mid].1 + head.0 * o).floor() as i32));
    let of_tower = |c: Cell| towers.iter().any(|t| (c.0 - t.0).abs() <= 2 && (c.1 - t.1).abs() <= 2);
    for (&c, col) in cols {
        let s = col.k as f32 * STEP + STEP / 2.0;
        if !within(col.k) || !l.lets(c) || l.there.built.contains(&c) || l.there.walk.contains_key(&c) {
            continue;
        }
        let Some(g) = l.ground.at(c.0, c.1).map(|g| block_top(g.0)) else { continue };
        let rim = (s - p).min(q - s) < 1.0;
        let head = heading(course, col.k);
        if col.way {
            // Over the way: the arch, a chamber, a walk with its merlons.
            let forms = if rim { (kit.trim_slab.as_str(), kit.trim_stairs.as_str()) } else { (kit.slab.as_str(), kit.stairs.as_str()) };
            let low = curved(l, c, (bow(col.t - 0.25), bow(col.t + 0.25)), back((-head.1, head.0)), forms, y + storey);
            for by in low..=y + storey {
                let ring = rim && (by == low || by as f32 <= bow(col.t.abs() - 1.0).unwrap_or(0.0) + 0.3) || by == y + storey;
                l.put(c.0, by, c.1, if ring { kit.trim.clone() } else { weathered(kit, c, by, water, seed) });
            }
            if rim {
                l.put(c.0, y + storey + 1, c.1, kit.trim.clone());
                if col.t.abs().floor() as i32 % 2 == 0 {
                    l.put(c.0, y + storey + 2, c.1, kit.trim.clone());
                }
            }
            let far = col.t.abs() + (s - (p + q) / 2.0).abs();
            if middle.is_none_or(|m| far < m.1) {
                middle = Some((c, far));
            }
            continue;
        }
        if col.over > side || of_tower(c) {
            continue;
        }
        // The wall between the arch and its towers.
        for by in g - 1..=y + storey {
            l.put(c.0, by, c.1, if by == y + storey { kit.trim.clone() } else { weathered(kit, c, by, water, seed) });
        }
        taken.push(c);
    }
    for t in towers {
        let mut tower: BTreeSet<Cell> = BTreeSet::new();
        for (dx, dz) in (-2..=2).flat_map(|dz| (-2..=2).map(move |dx| (dx, dz))) {
            let c = (t.0 + dx, t.1 + dz);
            if way.contains_key(&c) || !l.lets(c) || l.there.built.contains(&c) || l.there.walk.contains_key(&c) {
                continue;
            }
            let Some(g) = l.ground.at(c.0, c.1).map(|g| block_top(g.0)) else { continue };
            let corner = dx.abs() == 2 && dz.abs() == 2;
            // A window in the middle of each face, over two storeys, none
            // against the wall over the way.
            let face = if dz == 0 && dx.abs() == 2 { Some((dx.signum(), 0)) } else if dx == 0 && dz.abs() == 2 { Some((0, dz.signum())) } else { None };
            let open = |up: i32| face.is_some_and(|f| up > storey || !(1..=2).any(|i| way.contains_key(&(c.0 + f.0 * i, c.1 + f.1 * i))));
            for by in g - 1..=y + high {
                let up = by - y;
                let state = if matches!(up, 3 | 4) && open(up) || (up == storey + 2 || up == storey + 3) && open(up) {
                    "minecraft:iron_bars".to_owned()
                } else if up == storey || up == high || corner || face.is_some() && matches!(up, 2 | 5) {
                    kit.trim.clone()
                } else {
                    weathered(kit, c, by, water, seed)
                };
                l.put(c.0, by, c.1, state);
            }
            tower.insert(c);
            taken.push(c);
        }
        spire(l, kit, &tower, y + high);
    }
    if let Some((c, _)) = middle.filter(|_| lit) {
        // Hung from the arch.
        if let Some(by) = (y + 2..=y + storey).find(|by| l.blocks.contains_key(&[c.0, *by, c.1])) {
            l.put(c.0, by - 1, c.1, hung(&kit.light));
            report.lamps += 1;
        }
    }
}

/// The crown of a tower whose top row is `y`: a cornice a block out, and a
/// steep roof on it.
fn spire(l: &mut Layer, kit: &Kit, tower: &BTreeSet<Cell>, y: i32) {
    let mut left = tower.clone();
    for &c in tower {
        for a in AROUND {
            let o = (c.0 + a.0, c.1 + a.1);
            if tower.contains(&o) || !l.lets(o) || l.there.built.contains(&o) || l.there.walk.get(&o).is_some_and(|w| w.0 + 3.0 > y as f32) {
                continue;
            }
            match SIDES.iter().find(|s| tower.contains(&(o.0 + s.0, o.1 + s.1))) {
                Some(&to) => l.put(o.0, y, o.1, stairs(&kit.trim_stairs, to, true)),
                None => l.put(o.0, y, o.1, slab_state(&kit.trim_slab, true)),
            }
            left.insert(o);
        }
    }
    let mut up = 0;
    while !left.is_empty() {
        let rim: Vec<Cell> = left.iter().copied().filter(|c| SIDES.iter().any(|s| !left.contains(&(c.0 + s.0, c.1 + s.1)))).collect();
        let inside: BTreeSet<Cell> = left.iter().copied().filter(|c| !rim.contains(c)).collect();
        for &c in &rim {
            for by in y + 1..y + 1 + 2 * up {
                l.put(c.0, by, c.1, kit.roof.clone());
            }
            let to = SIDES.iter().find(|s| inside.contains(&(c.0 + s.0, c.1 + s.1))).or_else(|| SIDES.iter().find(|s| left.contains(&(c.0 + s.0, c.1 + s.1)) && !left.contains(&(c.0 - s.0, c.1 - s.1))));
            l.put(c.0, y + 1 + 2 * up, c.1, to.map_or_else(|| kit.roof.clone(), |t| stairs(&kit.roof_stairs, *t, false)));
        }
        up += 1;
        left = inside;
    }
}

fn hung(light: &str) -> String {
    if light.ends_with("lantern") && !light.ends_with("sea_lantern") { format!("{light}[hanging=true,waterlogged=false]") } else { light.to_owned() }
}

/// The roof of a covered bridge: posts in the railing, a plate on them, two
/// slopes meeting over its middle.
#[allow(clippy::too_many_arguments)]
fn roof(l: &mut Layer, kit: &Kit, plan: &PathPlan, span: &Span, cols: &BTreeMap<Cell, Col>, rail: &BTreeMap<Cell, i32>, (s0, s1): (f32, f32), lit: bool, taken: &mut Vec<Cell>, report: &mut PathReport) {
    let course = &plan.road.course;
    let (p, q) = (s0.max(span.a as f32 * STEP - 1.5), s1.min((span.b + 1) as f32 * STEP + 1.5));
    let at = |k: usize| k as f32 * STEP + STEP / 2.0;
    // One plate all along, over the highest of the deck.
    let plate = (span.from..=span.to).filter(|&k| (p..=q).contains(&at(k))).map(|k| (plan.road.profile[k] * 2.0).round() as i32).max().unwrap_or(0).div_euclid(2) + 4;
    let count = (((q - p) / 4.0).round() as i32).max(1);
    for (&c, &y) in rail {
        let Some(col) = cols.get(&c) else { continue };
        let s = at(col.k);
        if s < p || s > q {
            continue;
        }
        let head = heading(course, col.k);
        let post = (0..=count).any(|i| (s - (p + (q - p) * i as f32 / count as f32)).abs() <= 0.5);
        for by in y + 1..plate {
            if post {
                l.put(c.0, by, c.1, log_up(&kit.log));
            }
        }
        l.put(c.0, plate, c.1, along(&kit.beam, head.0.abs() >= head.1.abs()));
    }
    let edge = cols.values().filter(|c| c.over <= 2.4).map(|c| c.t.abs()).fold(0.0f32, f32::max).floor() as i32;
    let mut high: BTreeMap<Cell, i32> = BTreeMap::new();
    for (&c, col) in cols.iter().filter(|c| c.1.over <= 2.4) {
        let s = at(col.k);
        if s < p - 0.6 || s > q + 0.6 {
            continue;
        }
        if !l.lets(c) || l.there.built.contains(&c) {
            continue;
        }
        let head = heading(course, col.k);
        let straight = head.0.abs().max(head.1.abs()) > 0.93;
        let into = (edge as f32 - col.t.abs()).max(0.0);
        let to = if head.0.abs() >= head.1.abs() { (0, -(col.t * head.0).signum() as i32) } else { ((col.t * head.1).signum() as i32, 0) };
        let mid = col.t.abs() <= 0.55;
        let end = s < p + 0.4 || s > q - 0.4;
        let y = if straight {
            let up = into.floor() as i32;
            let y = plate + up;
            if mid {
                l.put(c.0, y, c.1, slab_state(&kit.slab, false));
                l.put(c.0, y - 1, c.1, along(&kit.beam, head.0.abs() >= head.1.abs()));
            } else {
                l.put(c.0, y, c.1, stairs(&kit.stairs, to, false));
            }
            y
        } else {
            // Across the axes, by half blocks: stairs would show their teeth.
            let h = (into * 1.2).floor() as i32;
            let y = plate + h.div_euclid(2) + 1;
            l.put(c.0, y, c.1, slab_state(&kit.slab, h % 2 == 1));
            y
        };
        high.insert(c, y);
        // Its ends boarded, from the plate to the roof.
        if end && (col.way || rail.contains_key(&c)) {
            for by in plate + 1..y {
                l.put(c.0, by, c.1, kit.planks.clone());
            }
            if col.way {
                l.put(c.0, plate, c.1, l.blocks.get(&[c.0, plate, c.1]).cloned().unwrap_or_else(|| along(&kit.beam, head.0.abs() < head.1.abs())));
            }
        }
        taken.push(c);
    }
    // Lined under, so that each row holds to the one below.
    for (&c, &y) in &high {
        let low = SIDES.iter().filter_map(|d| high.get(&(c.0 + d.0, c.1 + d.1))).min().copied().unwrap_or(y).min(y - 1).max(plate);
        for by in low..y {
            if !l.blocks.contains_key(&[c.0, by, c.1]) {
                l.put(c.0, by, c.1, slab_state(&kit.slab, true));
            }
        }
    }
    // Tie beams from plate to plate, a lantern under one in two.
    for i in 0..=count {
        let (s, q1) = (p + (q - p) * i as f32 / count as f32, q);
        let foot = |right: bool| rail.keys().filter_map(|c| cols.get(c).map(|q| (*c, q))).filter(|q| (q.1.t > 0.0) == right && (p..=q1).contains(&at(q.1.k))).min_by(|a, b| (at(a.1.k) - s).abs().total_cmp(&(at(b.1.k) - s).abs())).map(|q| q.0);
        let (Some(from), Some(to)) = (foot(false), foot(true)) else { continue };
        // From side to side of a column to the next.
        let (dx, dz) = (to.0 - from.0, to.1 - from.1);
        let (mut c, mut beam) = (from, Vec::new());
        while c != to && beam.len() < 40 {
            let (ax, az) = ((to.0 - c.0).abs(), (to.1 - c.1).abs());
            c = if ax * dz.abs().max(1) >= az * dx.abs().max(1) && ax > 0 || az == 0 { (c.0 + dx.signum(), c.1) } else { (c.0, c.1 + dz.signum()) };
            if c != to {
                beam.push(c);
            }
        }
        for &c in &beam {
            l.put(c.0, plate, c.1, along(&kit.beam, dx.abs() >= dz.abs()));
        }
        if lit && i % 2 == 1 && let Some(c) = beam.get(beam.len() / 2) {
            l.put(c.0, plate - 1, c.1, hung(&kit.light));
            report.lamps += 1;
        }
    }
}
