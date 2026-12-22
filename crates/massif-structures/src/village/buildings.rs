//! Stage 5, the buildings: on each plot that has room, a building of the
//! theme — its type by the theme's rules, a variant of the size the plot
//! likes, turned so its entrance faces the road — the land levelled under
//! it, and a field beside a farm. For the game's themes, its villages
//! assembled by the jigsaw engine in each district ([`game_districts`]).

use super::pack::{BuildingType, SizeClass, Variant};
use super::plots::{Plot, class_weight};
use super::roads::{Cells, Roads};
use super::site::Site;
use super::{Area, MillMode, Params, Side, Theme, dist2, height};
use crate::build;
use crate::geom::{BBox, turn_xz};
use crate::ground::Ground;
use crate::jigsaw::Placed;
use crate::library::Library;
use crate::rng::Rng;
use crate::vanilla;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// A schematic placed: what it is, where, turned how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    /// Its type (`house`, `church`), or `prop:<name>` for a prop.
    pub kind: String,
    pub file: PathBuf,
    /// Where its corner (0, 0, 0) goes.
    pub origin: [i32; 3],
    /// Quarter turns clockwise.
    pub turn: u8,
    /// Its box on the map, the ends included.
    pub min: [i32; 3],
    pub max: [i32; 3],
    /// Its door's lower half on the map.
    pub door: [i32; 3],
    /// The side its door faces, on the map.
    pub facing: Side,
    pub size: SizeClass,
    /// Villagers to put inside its door.
    pub villagers: u32,
    /// The building of the village it is: the column before its door the
    /// draw gave it, which changes made to it by hand name it by (none for
    /// props).
    #[serde(default)]
    pub key: Option<[i32; 2]>,
}

impl Placement {
    /// The first column out of its box in front of its door: where its
    /// path starts.
    pub fn front(&self) -> [i32; 2] {
        let s = self.facing.step();
        let mut c = [self.door[0] + s[0], self.door[2] + s[1]];
        while c[0] >= self.min[0] && c[0] <= self.max[0] && c[1] >= self.min[2] && c[1] <= self.max[2] {
            c = [c[0] + s[0], c[1] + s[1]];
        }
        c
    }

    pub fn bbox(&self) -> BBox {
        BBox { min: self.min, max: self.max }
    }
}

/// A field of crops beside a farm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// x0, z0, x1, z1, the ends included.
    pub rect: [i32; 4],
    /// The height of its farmland's top + 1 (where the crops stand).
    pub floor: i32,
    pub crop: String,
    /// The farm it belongs to (its index in [`Buildings::placed`]).
    pub farm: usize,
}

/// The buildings of a village.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Buildings {
    pub placed: Vec<Placement>,
    pub fields: Vec<Field>,
    /// The land levelled under them: each column's new height (the first
    /// free block over it).
    pub heights: Vec<([i32; 2], i32)>,
    /// What could not be used, in plain words.
    pub notes: Vec<String>,
    /// The fenced gardens behind the houses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gardens: Vec<Garden>,
}

/// A house's plot behind it: a yard against its back wall, then beds, a
/// fence round the three other sides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Garden {
    /// x0, z0, x1, z1, the ends included: its fence's line.
    pub rect: [i32; 4],
    /// The height it is levelled to, 2 blocks at most off its house's floor.
    pub floor: i32,
    /// The way from its house into it.
    pub back: Side,
}

/// The gardens behind the houses among `placed`, each as wide as its
/// house and 6 to 11 blocks deep, as far as free, dry land not 8 blocks
/// off its floor goes, a terrace at most 2 blocks off it: never on a road or a block from one, nor on
/// another building, field or garden. A garden of less than 4 deep is
/// none.
pub fn gardens(placed: &[Placement], fields: &[Field], roads: &HashMap<(i32, i32), super::roads::RoadKind>, ground: &dyn Ground, area: &Area, theme: &Theme, seed: u64) -> Vec<Garden> {
    let built: Vec<[i32; 4]> = placed.iter().map(|p| [p.min[0] - 1, p.min[2] - 1, p.max[0] + 1, p.max[2] + 1]).chain(fields.iter().map(|f| [f.rect[0] - 1, f.rect[1] - 1, f.rect[2] + 1, f.rect[3] + 1])).collect();
    let mut taken: Cells = Cells::new();
    let mut out = Vec::new();
    for (k, p) in placed.iter().enumerate() {
        if !theme.kind(&p.kind).is_some_and(|t| t.has_garden()) {
            continue;
        }
        let back = p.facing.opposite();
        let s = back.step();
        // Across its back, from wall to wall, and where it starts.
        let (lo, hi, start) = match back {
            Side::North => (p.min[0], p.max[0], p.min[2] - 1),
            Side::South => (p.min[0], p.max[0], p.max[2] + 1),
            Side::West => (p.min[2], p.max[2], p.min[0] - 1),
            Side::East => (p.min[2], p.max[2], p.max[0] + 1),
        };
        let at = |d: i32, a: i32| if s[0] == 0 { (a, start + s[1] * d) } else { (start + s[0] * d, a) };
        let free = |(x, z): (i32, i32), taken: &Cells| {
            area.contains(x, z)
                && !taken.contains(&(x, z))
                && !(-1..=1).any(|dx| (-1..=1).any(|dz| roads.contains_key(&(x + dx, z + dz))))
                && !built.iter().enumerate().any(|(j, b)| j != k && x >= b[0] && x <= b[2] && z >= b[1] && z <= b[3])
                && { let (h, wet) = super::height(ground, x, z); !wet && (h - p.door[1]).abs() <= 8 }
        };
        let want = 6 + Rng::at(seed, [p.door[0], 31, p.door[2]]).below(6) as i32;
        let deep = (0..want).take_while(|&d| (lo..=hi).all(|a| free(at(d, a), &taken))).count() as i32;
        if deep < 4 || hi - lo < 2 {
            continue;
        }
        let (a, b) = (at(0, lo), at(deep - 1, hi));
        let rect = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        for z in rect[1]..=rect[3] {
            for x in rect[0]..=rect[2] {
                taken.insert((x, z));
            }
        }
        // A terrace at the land's middle height, 2 blocks at most off its
        // house's floor.
        let mut hs: Vec<i32> = (rect[1]..=rect[3]).flat_map(|z| (rect[0]..=rect[2]).map(move |x| (x, z))).map(|(x, z)| super::height(ground, x, z).0).collect();
        hs.sort_unstable();
        let floor = hs[hs.len() / 2].clamp(p.door[1] - 2, p.door[1] + 2);
        out.push(Garden { rect, floor, back });
    }
    out
}

impl Buildings {
    pub fn height_map(&self) -> HashMap<(i32, i32), i32> {
        self.heights.iter().map(|&([x, z], h)| ((x, z), h)).collect()
    }
}

/// The game's villages assembled in each district.
pub struct Jigsaw {
    pub pieces: Vec<Vec<Placed>>,
    /// Their buildings' columns: roads keep out of them.
    pub taken: Cells,
    /// Their streets' columns.
    pub streets: Vec<(i32, i32)>,
    pub heights: HashMap<(i32, i32), i32>,
}

/// The game's village `kind` (`village_plains`) assembled at each square
/// of `site`, within the area.
pub fn game_districts(lib: &Library, ground: &dyn Ground, area: &Area, site: &Site, kind: &str, seed: u64) -> Result<Jigsaw, String> {
    let mut rng = Rng::new(seed ^ 0x7669_6c6c);
    let kind = vanilla::kind(kind).ok_or("an unknown village")?;
    let vanilla::Recipe::Jigsaw(id) = kind.recipe else { return Err("not a jigsaw village".into()) };
    let (spec, game_height, _, _) = vanilla::jigsaw_spec(lib, id).ok_or("the game's files have no villages")?;
    let mut boxes: Vec<BBox> = Vec::new();
    let mut pieces = Vec::new();
    for &c in &site.centres {
        let within = |b: &BBox| [(b.min[0], b.min[2]), (b.max[0], b.min[2]), (b.min[0], b.max[2]), (b.max[0], b.max[2])].iter().all(|&(x, z)| area.contains(x, z)) && !boxes.iter().any(|o: &BBox| o.overlaps(b));
        let mut sub = rng.fork();
        let p = crate::jigsaw::assemble_within(lib, &spec, [c[0], game_height, c[1]], None, &mut sub, ground, &within);
        boxes.extend(p.iter().map(|p| p.bbox));
        pieces.push(p);
    }
    let all: Vec<_> = pieces.iter().flatten().cloned().collect();
    let heights = build::flatten_under(&all, ground, 4);
    let mut taken = Cells::new();
    let mut streets = Vec::new();
    for p in &all {
        let street = p.element.projection() == crate::pool::Projection::TerrainMatching;
        for z in p.bbox.min[2]..=p.bbox.max[2] {
            for x in p.bbox.min[0]..=p.bbox.max[0] {
                if street {
                    streets.push((x, z));
                } else {
                    taken.insert((x, z));
                }
            }
        }
    }
    Ok(Jigsaw { pieces, taken, streets, heights })
}

/// The quarter turns that bring a schematic's entrance, on side
/// `entrance`, round to face `to`.
pub fn turn_for(entrance: Side, to: Side) -> u8 {
    (to.quarter() + 4 - entrance.quarter()) % 4
}

/// Where variant `v` goes so that its door stands at `door` (a column, its
/// floor `floor`) facing `facing`: its origin, turn and box.
///
/// A door set back from its front (a porch, steps before it) stands as far
/// back from `door`: the front of the building is what meets the road.
pub fn fit(v: &Variant, door: [i32; 2], floor: i32, facing: Side) -> ([i32; 3], u8, BBox) {
    let turn = turn_for(v.entrance, facing);
    let depth = match v.entrance {
        Side::South => v.size[2] - 1 - v.door[2],
        Side::North => v.door[2],
        Side::East => v.size[0] - 1 - v.door[0],
        Side::West => v.door[0],
    }
    .max(0);
    let back = facing.opposite().step();
    let door = [door[0] + back[0] * depth, door[1] + back[1] * depth];
    let (dx, dz) = turn_xz(v.door[0], v.door[2], turn);
    let origin = [door[0] - dx, floor - v.door[1], door[1] - dz];
    (origin, turn, BBox::of_template(v.size, origin, turn))
}

/// Level the land under each box to its floor (the first free block over
/// it), with a slope of `margin` blocks to the land around.
pub fn level_under(boxes: impl Iterator<Item = (BBox, i32)>, ground: &dyn Ground, margin: i32) -> HashMap<(i32, i32), i32> {
    let mut best: HashMap<(i32, i32), (f32, i32)> = HashMap::new();
    for (b, floor) in boxes {
        for z in b.min[2] - margin..=b.max[2] + margin {
            for x in b.min[0] - margin..=b.max[0] + margin {
                let dx = (b.min[0] - x).max(x - b.max[0]).max(0);
                let dz = (b.min[2] - z).max(z - b.max[2]).max(0);
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                let w = if d <= 0.0 { 1.0 } else { 1.0 - d / (margin as f32 + 1.0) };
                if w <= 0.0 {
                    continue;
                }
                let e = best.entry((x, z)).or_insert((0.0, floor));
                if w > e.0 {
                    *e = (w, floor);
                }
            }
        }
    }
    best.into_iter()
        .filter_map(|((x, z), (w, floor))| {
            let here = ground.floor(x, z);
            let h = if w >= 1.0 { floor } else { (here as f32 + (floor - here) as f32 * w).round() as i32 };
            (h != here).then_some(((x, z), h))
        })
        .collect()
}

/// Whether there is water within `r` blocks of `(x, z)`.
fn water_near(ground: &dyn Ground, x: i32, z: i32, r: i32) -> bool {
    (-r..=r).step_by(2).any(|dz| (-r..=r).step_by(2).any(|dx| height(ground, x + dx, z + dz).1))
}

/// Draw one of `items` by weight.
fn draw<T>(rng: &mut Rng, items: &[(T, f32)]) -> Option<usize> {
    let sum: f32 = items.iter().map(|w| w.1).sum();
    if items.is_empty() || sum <= 0.0 {
        return None;
    }
    let mut pick = rng.float() * sum;
    for (k, w) in items.iter().enumerate() {
        if pick < w.1 {
            return Some(k);
        }
        pick -= w.1;
    }
    Some(items.len() - 1)
}

/// How well a variant suits a plot of `wealth` (0 poor to 1 rich, the
/// village's Wealth leaned richer by the square and poorer at the edge):
/// its tier from the pack's manifest, else from its file's name (poor,
/// middle, medium, rich, w1–w3, bois, chaux, colombages split on `_` or
/// `-`); untagged variants suit every plot, the size bias alone weighing
/// them.
fn prosperity(v: &Variant, wealth: f32) -> f32 {
    let rank = match v.wealth {
        Some(w) => (w.clamp(-1, 1) as f32 + 1.0) / 2.0,
        None => {
            let name = v.file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let Some(rank) = name.split(['_', '-']).find_map(|token| match token {
                "poor" | "w1" | "bois" => Some(0.0),
                "middle" | "medium" | "w2" | "chaux" => Some(0.5),
                "rich" | "w3" | "colombages" => Some(1.0),
                _ => None,
            }) else {
                return 1.0;
            };
            rank
        }
    };
    (-7.0 * (rank - wealth).powi(2)).exp()
}

/// Stage 5: the buildings of a pack's theme on `plots`. `reserved`: what
/// they keep out of (the walls), `blocked`: what is built already.
#[allow(clippy::too_many_arguments)]
pub fn buildings(ground: &dyn Ground, area: &Area, site: &Site, roads: &Roads, reserved: &Cells, blocked: &Cells, plots: &[Plot], theme: &Theme, params: &Params, seed: u64) -> Buildings {
    let mut out = Buildings::default();
    if theme.vanilla.is_some() {
        return out;
    }
    let mut rng = Rng::new(seed ^ 0x6275_696c);
    let road_cells = roads.cells(area);
    let mut taken: Cells = reserved.union(blocked).copied().collect();
    let mut counts: HashMap<(u16, String), u32> = HashMap::new();
    // Village-wide, against the counts asked for.
    let mut totals: HashMap<String, u32> = HashMap::new();
    // The counts asked for: the user's, else those the pack's rules draw
    // for this village, its size the plots it has room for.
    let mut drawn = Rng::new(seed ^ 0x636f_756e);
    // The released village nodes keep the spacing they were made with.
    let legacy = params.spacing == 0;
    // A curb sample is a candidate, not an extra house for count rules
    // (the released nodes: a plot is one).
    let frontage = roads.lines.iter().filter(|l| l.kind != super::roads::RoadKind::Square).map(|l| l.points.len()).sum::<usize>();
    let size = if legacy { plots.len() as u32 } else { params.houses.unwrap_or_else(|| (frontage as f32 * (0.05 + params.density.clamp(0.0, 1.0) * 0.12)).round() as u32) };
    let targets: HashMap<String, u32> = theme
        .types
        .iter()
        .filter(|t| !t.rules.is_empty())
        .map(|t| {
            let mut n = 0u32;
            for r in &t.rules {
                if size < r.min_village_size || r.max_village_size.is_some_and(|m| size > m) || !drawn.chance(r.chance) {
                    continue;
                }
                n += drawn.between(r.count[0] as i32, r.count[1] as i32) as u32 + r.per.map_or(0, |m| size / m);
            }
            (t.name.clone(), t.max_village.map_or(n, |m| n.min(m)))
        })
        .collect();
    let wanted = |name: &str| params.counts.iter().find(|(k, _)| k == name).map(|c| c.1).or_else(|| targets.get(name).copied());
    // The schematics built once at most, built already.
    let mut used: std::collections::HashSet<std::path::PathBuf> = std::collections::HashSet::new();
    let mut dwellings = 0u32;
    // The centre's buildings, which come first.
    let centre = plots.iter().filter(|p| p.kind.is_some()).count();
    let want = params.houses.map(|n| n.clamp(3, 120));
    let bias = (params.size_bias + (params.wealth - 0.5) * 0.6).clamp(-1.0, 1.0);
    let total_share: f32 = theme.types.iter().map(|t| t.share).sum::<f32>().max(0.001);
    let villagers = params.villagers.unwrap_or(theme.villagers);
    // The median height of the squares: what "high ground" is above.
    let median = {
        let mut h: Vec<i32> = site.centres.iter().map(|c| ground.floor(c[0], c[1])).collect();
        h.sort();
        h[h.len() / 2]
    };
    let edge_from = (site.reach as f32 * 0.45).max(24.0);
    // A type for the middle of the square, if the rules ask for it: its
    // first variant centred on it, at the land's height there.
    for t in theme.types.iter().filter(|t| t.middle && wanted(&t.name).is_some_and(|n| n > 0)) {
        let (Some(v), Some(&c)) = (t.variants.first(), site.centres.first()) else { continue };
        let floor = ground.floor(c[0], c[1]);
        let (origin, turn, b) = fit(v, c, floor, Side::South);
        let mid = [(b.min[0] + b.max[0]) / 2, (b.min[2] + b.max[2]) / 2];
        let d = [c[0] - mid[0], 0, c[1] - mid[1]];
        let (origin, b) = ([origin[0] + d[0], origin[1], origin[2] + d[2]], BBox { min: [b.min[0] + d[0], b.min[1], b.min[2] + d[2]], max: [b.max[0] + d[0], b.max[1], b.max[2] + d[2]] });
        if !legacy && (b.min[2]..=b.max[2]).any(|z| (b.min[0]..=b.max[0]).any(|x| !area.contains(x, z) || height(ground, x, z).1 || taken.contains(&(x, z)))) {
            continue;
        }
        for z in b.min[2] - 1..=b.max[2] + 1 {
            for x in b.min[0] - 1..=b.max[0] + 1 {
                taken.insert((x, z));
            }
        }
        *totals.entry(t.name.clone()).or_default() += 1;
        let door = crate::geom::place(v.door, origin, turn);
        out.placed.push(Placement { kind: t.name.clone(), file: v.file.clone(), origin, turn, min: b.min, max: b.max, door, facing: Side::South, size: v.class, villagers: 0, key: None });
    }
    'plots: for plot in plots {
        if want.is_some_and(|n| dwellings >= n) && theme.types.iter().all(|t| t.is_dwelling() || t.max.is_none()) {
            break;
        }
        let (floor, wet) = height(ground, plot.door[0], plot.door[1]);
        // A village laid from its steps: the door at the level of the path
        // beside it.
        let floor = if params.plan.is_some() {
            [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dz)| (plot.door[0] + dx, plot.door[1] + dz)).find(|c| road_cells.contains_key(c)).map_or(floor, |c| ground.floor(c.0, c.1))
        } else {
            floor
        };
        if wet {
            continue;
        }
        // The zone painted where the building would stand: its types and
        // its variants there, and the variants of zones only in theirs.
        let into = plot.side.step();
        let zone = params.plan.as_ref().and_then(|pl| pl.zone_at(plot.door[0] + into[0] * 4, plot.door[1] + into[1] * 4));
        let radius = params.plan.as_ref().map_or(site.reach, |p| p.reach).max(1) as f32;
        let edge = (plot.from_centre / radius).clamp(0.0, 1.0);
        let wealth = (params.wealth + 0.65 * (0.5 - edge) + if plot.main { 0.05 } else { -0.05 }).clamp(0.0, 1.0);
        let density = zone.and_then(|z| z.density).unwrap_or(params.density).clamp(0.0, 1.0);
        if plot.kind.is_none() && !legacy && taken.contains(&(plot.door[0], plot.door[1])) {
            continue;
        }
        let zoned = params.plan.is_some();
        let suits = |v: &Variant| !zoned || v.zones.is_empty() || zone.is_some_and(|z| v.zones.contains(&z.tag));
        let owed: u32 = params.counts.iter().filter(|(k, _)| theme.kind(k).is_some_and(|t| t.is_dwelling()))
            .map(|(k, n)| n.saturating_sub(totals.get(k).copied().unwrap_or(0))).sum();
        // A type, by share, among those this plot suits.
        let mut weights: Vec<(usize, f32)> = Vec::new();
        for (i, t) in theme.types.iter().enumerate() {
            if !t.variants.iter().any(suits) {
                continue;
            }
            if t.middle {
                continue;
            }
            // A plot kept for one of the centre's buildings takes it alone.
            if let Some(k) = &plot.kind {
                if &t.name == k {
                    weights.push((i, 1.0));
                }
                continue;
            }
            let zone_weight = zone.filter(|z| !z.types.is_empty()).map(|z| z.types.iter().find(|(n, _)| *n == t.name).map_or(0.0, |w| w.1));
            if zone_weight == Some(0.0) {
                continue;
            }
            let n = counts.get(&(plot.district, t.name.clone())).copied().unwrap_or(0);
            // Market stalls round the squares are the props' (a market with
            // no share of its own).
            if t.name == "market" && t.share <= 0.0 {
                continue;
            }
            let asked = wanted(&t.name);
            let so_far = totals.get(&t.name).copied().unwrap_or(0);
            if asked.is_some_and(|a| so_far >= a) || t.max_village.is_some_and(|m| so_far >= m) || (asked.is_none() && t.max.is_some_and(|m| n >= m)) || (t.centre && (plot.from_centre > 48.0 || (!legacy && plot.district != 0 && matches!(t.name.as_str(), "well" | "church")))) || (t.edge && plot.from_centre < edge_from) {
                continue;
            }
            // (A type asked for so many, farms say, has them all the same.)
            if t.is_dwelling() && want.is_some_and(|w| dwellings >= w || (dwellings.saturating_add(owed) >= w && !params.counts.iter().any(|(k, _)| k == &t.name))) && !asked.is_some_and(|a| so_far < a) {
                continue;
            }
            if let Some(near) = &t.near
                && let Some(nt) = theme.kind(near)
            {
                // A market of stalls stands round the square: near it is
                // near the square.
                let by_square = nt.share <= 0.0 && near == "market";
                let close = if by_square { plot.from_centre < 80.0 } else { out.placed.iter().any(|p| &p.kind == near && dist2([p.door[0], p.door[2]], plot.door) < 56 * 56) };
                if !close {
                    continue;
                }
            }
            let mut share = t.share;
            if t.name == "mill" {
                if params.mill == MillMode::None || out.placed.iter().any(|p| p.kind == "mill") {
                    continue;
                }
                // One mill: as likely as a farm, once; by the water, where
                // a watermill may stand, most likely.
                let by_water = params.mill != MillMode::Wind && t.variants.iter().any(|v| v.water) && water_near(ground, plot.door[0], plot.door[1], 10);
                share = share.max(if by_water { 0.6 } else { 0.08 });
            }
            // Those that keep to the middle come first there.
            // A type asked for so many comes first until it has them.
            let mut w = if asked.is_some_and(|a| so_far < a) { share.max(0.05) / total_share * 6.0 } else { share / total_share * if t.centre && n == 0 { 20.0 } else { 1.0 } };
            // Manors and large buildings as the bias asks; a manor on a
            // height.
            if t.name == "manor" {
                w *= (bias * 1.2).exp();
            }
            if t.high_ground {
                w *= 1.0 + ((floor - median) as f32 / 6.0).clamp(0.0, 3.0);
            }
            // In a zone, its weights rather than the village's shares.
            if let Some(zw) = zone_weight {
                w = zw;
            }
            if w > 0.0 {
                weights.push((i, w));
            }
        }
        let mut skip_owed = false;
        let (t, v, origin, turn, b, facing, margin) = loop {
            // A type the pack's rules still ask for comes before the others.
            // (Never at the houses' cost: one building of the rules for each
            // house at most, outside the centre.)
            let others = out.placed.iter().filter(|p| theme.kind(&p.kind).is_some_and(|t| !t.is_dwelling())).count().saturating_sub(centre) as u32;
            let all = weights.clone();
            let mut weights = all.clone();
            let mut owing = false;
            if !skip_owed && !targets.is_empty() && params.counts.is_empty() && (plot.kind.is_some() || others <= dwellings) {
                let owed: Vec<(usize, f32)> = weights.iter().copied().filter(|(i, _)| {
                    let t = &theme.types[*i];
                    targets.get(&t.name).is_some_and(|a| totals.get(&t.name).copied().unwrap_or(0) < *a)
                }).collect();
                if !owed.is_empty() {
                    weights = owed;
                    owing = true;
                }
            }
            let Some(k) = draw(&mut rng, &weights) else { continue 'plots };
            let t: &BuildingType = &theme.types[weights[k].0];
            // A variant: the plot's size first, then as the bias weighs.
            let water = water_near(ground, plot.door[0], plot.door[1], 10);
            // Penalise an immediately repeated facade, including fallback
            // choices in tight plots. No extra random draws.
            let recent = |v: &Variant| !legacy && t.name == "house" && out.placed.iter().rev().take(7).any(|p| {
                p.file == v.file && dist2([p.door[0], p.door[2]], plot.door) < 30 * 30
            });
            // Never the same house twice in a row.
            let last_house = out.placed.iter().rev().find(|p| p.kind == "house").map(|p| p.file.clone());
            let variants: Vec<(&Variant, f32)> = t
                .variants
                .iter()
                .filter(|v| suits(v))
                // In a zone with variants of its own for this type, only those.
                .filter(|v| !zone.is_some_and(|z| t.variants.iter().any(|w| w.zones.contains(&z.tag)) && !v.zones.contains(&z.tag)))
                .filter(|v| {
                    t.name != "mill"
                        || match params.mill {
                            MillMode::Water => v.water && water,
                            MillMode::Wind => !v.water,
                            _ => !v.water || water,
                        }
                })
                .filter(|v| !(v.unique && used.contains(&v.file)))
                .map(|v| (v, v.weight * (if !legacy && t.name == "house" && last_house.as_ref() == Some(&v.file) { 0.0 } else if recent(v) { 0.06 } else { 1.0 }) * (if legacy { 1.0 } else { prosperity(v, wealth) }) * class_weight(v.class, bias) * (if v.class == plot.size { 3.0 } else { 1.0 }) * (if zone.is_some_and(|z| v.zones.contains(&z.tag)) { 8.0 } else { 1.0 })))
                .collect();
            let Some(k) = draw(&mut rng, &variants) else { continue 'plots };
            // The variant drawn, else the type's smaller ones in turn: a plot
            // too tight for one may hold another.
            let mut tries: Vec<&Variant> = vec![variants[k].0];
            let mut smaller: Vec<&Variant> = variants.iter().map(|w| w.0).filter(|w| !std::ptr::eq(*w, variants[k].0)).collect();
            // In a zone, its own variants first.
            smaller.sort_by_key(|w| (!zone.is_some_and(|z| w.zones.contains(&z.tag)), recent(w), w.size[0] * w.size[2]));
            // With a strong size preference wait for the next frontage
            // instead of filling the street with tiny fallback variants.
            tries.extend(smaller.into_iter().filter(|v| bias < 0.6 || v.class >= variants[k].0.class).take(3));
            let facing = plot.side.opposite();
            // The gap to the next: wider where the village is airier and
            // out at its edge.
            let gap = if legacy { rng.between(0, 2) } else { ((1.0 - density).powi(2) * 6.0 + edge * edge * 0.94 + rng.float()) as i32 };
            let margin = params.margin.clamp(0, 8) + if plot.kind.is_some() && !legacy { 0 } else { gap };
            // On free land of the area, apart from the others, not too steep.
            // Never over a road drawn by hand.
            let drawn_cells: std::collections::HashSet<(i32, i32)> = if plot.kind.is_some() { super::roads::Roads { lines: roads.lines[..roads.drawn.min(roads.lines.len())].to_vec(), extra: Vec::new(), drawn: 0, joined: roads.joined, rounded: roads.rounded }.cells(area).into_keys().collect() } else { Default::default() };
            let free = |b: &BBox| -> bool {
                let (mut lo, mut hi) = (i32::MAX, i32::MIN);
                for z in b.min[2] - margin..=b.max[2] + margin {
                    for x in b.min[0] - margin..=b.max[0] + margin {
                        let inner = x >= b.min[0] && x <= b.max[0] && z >= b.min[2] && z <= b.max[2];
                        // The centre's buildings stand over a lane (which then
                        // goes round them), never over the square.
                        let road = road_cells.get(&(x, z)).is_some_and(|k| plot.kind.is_none() || *k == super::roads::RoadKind::Square) || (plot.kind.is_some() && drawn_cells.contains(&(x, z)));
                        if taken.contains(&(x, z)) || (inner && (!area.contains(x, z) || road)) {
                            return false;
                        }
                        if inner {
                            let (h, wet) = height(ground, x, z);
                            if wet {
                                return false;
                            }
                            (lo, hi) = (lo.min(h), hi.max(h));
                        }
                    }
                }
                // The centre's buildings stand on steeper land, levelled under
                // them, rather than not at all.
                hi - lo <= params.max_slope.max(1) + if plot.kind.is_some() { 6 } else { 0 }
            };
            // Along a road drawn by hand, which runs at any angle, a building
            // may stand back from it a few blocks rather than across its edge.
            let back = if plot.kind.is_some() { 10 } else if zoned { 4 } else { 0 };
            // A house of a village laid out from a plan stands on the street
            // line or a block back from it, at random, for a less even row.
            let first = if params.plan.is_some() && plot.kind.is_none() && !zoned { Rng::at(seed, [plot.door[0], 37, plot.door[1]]).below(2) as i32 } else { 0 };
            let back = back.max(first);
            let step = plot.side.step();
            // Reserve a straight approach to the original curb. Reject
            // blocked or wet thresholds before choosing a variant.
            let clear = |d: i32| {
                let (x, z) = (plot.door[0] + step[0] * d, plot.door[1] + step[1] * d);
                area.contains(x, z) && !taken.contains(&(x, z)) && !height(ground, x, z).1
            };
            let Some((v, (origin, turn, b))) = tries.iter().flat_map(|v| (first..=back).map(move |k| (*v, [plot.door[0] + step[0] * k, plot.door[1] + step[1] * k]))).map(|(v, door)| (v, fit(v, door, floor, facing))).find(|(_, f)| {
                let b = &f.2;
                let d = match plot.side {
                    Side::North => plot.door[1] - b.max[2],
                    Side::East => b.min[0] - plot.door[0],
                    Side::South => b.min[2] - plot.door[1],
                    Side::West => plot.door[0] - b.max[0],
                };
                (legacy || plot.kind.is_some() || (0..d).all(clear)) && free(b)
            }) else {
                // A building the rules ask for that does not fit leaves the plot
                // to the others.
                if owing {
                    skip_owed = true;
                    continue;
                }
                continue 'plots;
            };
            break (t, v, origin, turn, b, facing, margin);
        };
        // The next candidate checks its own margin: storing this one's
        // halo too would charge the empty frontage twice (the released
        // nodes keep it).
        if plot.kind.is_none() && !legacy {
            for k in 0..=4 {
                let (x, z) = (plot.door[0] + into[0] * k, plot.door[1] + into[1] * k);
                if x >= b.min[0] && x <= b.max[0] && z >= b.min[2] && z <= b.max[2] {
                    break;
                }
                taken.insert((x, z));
            }
        }
        let kept = if legacy { margin } else { 0 };
        for z in b.min[2] - kept..=b.max[2] + kept {
            for x in b.min[0] - kept..=b.max[0] + kept {
                taken.insert((x, z));
            }
        }
        // A house of a village laid out from a plan keeps its plot behind
        // it, 6 blocks deep, for its garden: no other building stands there.
        if params.plan.is_some() && !legacy && t.has_garden() {
            let s = plot.side.step();
            let (lo, hi, start) = match plot.side {
                Side::North => (b.min[0], b.max[0], b.min[2] - 1),
                Side::South => (b.min[0], b.max[0], b.max[2] + 1),
                Side::West => (b.min[2], b.max[2], b.min[0] - 1),
                Side::East => (b.min[2], b.max[2], b.max[0] + 1),
            };
            let at = |d: i32, a: i32| if s[0] == 0 { (a, start + s[1] * d) } else { (start + s[0] * d, a) };
            for d in 0..6 {
                let row: Vec<(i32, i32)> = (lo..=hi).map(|a| at(d, a)).collect();
                if row.iter().any(|&(x, z)| !area.contains(x, z) || taken.contains(&(x, z)) || height(ground, x, z).1) {
                    break;
                }
                taken.extend(row);
            }
        }
        // A farm's field, behind it (away from the road), on free dry land.
        if let Some(spec) = &t.field
            && rng.chance(params.fields.clamp(0.0, 1.0))
        {
            let (lo_s, hi_s) = (spec.size[0].clamp(4, 64), spec.size[1].clamp(4, 64).max(spec.size[0].clamp(4, 64)));
            let (fw, fd) = (rng.between(lo_s, hi_s), rng.between(lo_s, hi_s));
            // Behind it (away from the road), else beside it; smaller if
            // need be, down to the least size.
            let back = plot.side;
            let sides = [back, if matches!(back, Side::North | Side::South) { Side::East } else { Side::North }, if matches!(back, Side::North | Side::South) { Side::West } else { Side::South }];
            let rect_on = |side: Side, fw: i32, fd: i32| -> [i32; 4] {
                // Past the farm's margin, a path's width between.
                let g = margin + 2;
                match side {
                    Side::North => [b.min[0], b.min[2] - g - fd, b.min[0] + fw - 1, b.min[2] - g - 1],
                    Side::South => [b.min[0], b.max[2] + g + 1, b.min[0] + fw - 1, b.max[2] + g + fd],
                    Side::East => [b.max[0] + g + 1, b.min[2], b.max[0] + g + fd, b.min[2] + fw - 1],
                    Side::West => [b.min[0] - g - fd, b.min[2], b.min[0] - g - 1, b.min[2] + fw - 1],
                }
            };
            let fits = |rect: [i32; 4]| -> Option<i32> {
                let mut hs = Vec::new();
                for z in rect[1] - 1..=rect[3] + 1 {
                    for x in rect[0] - 1..=rect[2] + 1 {
                        let (h, wet) = height(ground, x, z);
                        if !area.contains(x, z) || taken.contains(&(x, z)) || road_cells.contains_key(&(x, z)) || wet {
                            return None;
                        }
                        hs.push(h);
                    }
                }
                hs.sort();
                (hs[hs.len() - 1] - hs[0] <= params.max_slope.clamp(1, 10) * 3 / 4).then(|| hs[hs.len() / 2])
            };
            let found = sides.iter().flat_map(|&side| [(fw, fd), ((fw + lo_s) / 2, (fd + lo_s) / 2), (lo_s, lo_s)].map(move |(w, d)| (side, w, d))).find_map(|(side, w, d)| {
                let r = rect_on(side, w, d);
                fits(r).map(|floor| (r, floor))
            });
            if let Some((rect, floor)) = found {
                for z in rect[1] - 1..=rect[3] + 1 {
                    for x in rect[0] - 1..=rect[2] + 1 {
                        taken.insert((x, z));
                    }
                }
                let crop = rng.pick(&spec.crops).cloned().unwrap_or_else(|| "wheat".into());
                out.fields.push(Field { rect, floor, crop, farm: out.placed.len() });
            }
        }
        *counts.entry((plot.district, t.name.clone())).or_default() += 1;
        *totals.entry(t.name.clone()).or_default() += 1;
        if v.unique {
            used.insert(v.file.clone());
        }
        if t.is_dwelling() {
            dwellings += 1;
        }
        let door = crate::geom::place(v.door, origin, turn);
        out.placed.push(Placement {
            kind: t.name.clone(),
            file: v.file.clone(),
            origin,
            turn,
            min: b.min,
            max: b.max,
            door,
            facing,
            size: v.class,
            villagers: if t.has_villagers() { villagers } else { 0 },
            key: Some(plot.door),
        });
    }
    out.heights = levelled(&out.placed, &out.fields, ground);
    if let Some(n) = want
        && dwellings < n
    {
        out.notes.push(format!("{dwellings} of the {n} houses asked for: the area has no room for more"));
    }
    out
}

/// [`levelled`], and the land under `gardens` to their houses' floors,
/// sloping to the land round them over 3 blocks but for the `roads`' (the
/// buildings' and the fields' heights winning where they meet).
pub fn levelled_with(placed: &[Placement], fields: &[Field], gardens: &[Garden], roads: &HashMap<(i32, i32), super::roads::RoadKind>, ground: &dyn Ground) -> Vec<([i32; 2], i32)> {
    let mut heights: HashMap<(i32, i32), i32> = level_under(gardens.iter().map(|g| (BBox { min: [g.rect[0], g.floor, g.rect[1]], max: [g.rect[2], g.floor, g.rect[3]] }, g.floor)), ground, 3);
    for g in gardens {
        for z in g.rect[1]..=g.rect[3] {
            for x in g.rect[0]..=g.rect[2] {
                if ground.floor(x, z) == g.floor {
                    heights.remove(&(x, z));
                }
            }
        }
    }
    // The paths keep their own heights.
    heights.retain(|c, _| !roads.contains_key(c));
    let own = levelled(placed, fields, ground);
    for (c, _) in &own {
        heights.remove(&(c[0], c[1]));
    }
    let mut hv: Vec<([i32; 2], i32)> = heights.into_iter().map(|((x, z), h)| ([x, z], h)).chain(own).collect();
    hv.sort();
    hv
}

/// The land under each of `placed`, to its floor (its door's), and under
/// `fields` to theirs: each column's new height, in order.
pub fn levelled(placed: &[Placement], fields: &[Field], ground: &dyn Ground) -> Vec<([i32; 2], i32)> {
    // The fields flat to a block round them, sloping to the land over 8
    // more; the buildings' slopes of 4 winning where they meet.
    let mut heights = level_under(fields.iter().map(|f| (BBox { min: [f.rect[0] - 1, f.floor, f.rect[1] - 1], max: [f.rect[2] + 1, f.floor, f.rect[3] + 1] }, f.floor)), ground, 8);
    heights.extend(level_under(placed.iter().map(|p| (p.bbox(), p.door[1])), ground, 4));
    for f in fields {
        for z in f.rect[1] - 1..=f.rect[3] + 1 {
            for x in f.rect[0] - 1..=f.rect[2] + 1 {
                if ground.floor(x, z) != f.floor {
                    heights.insert((x, z), f.floor);
                } else {
                    heights.remove(&(x, z));
                }
            }
        }
    }
    let mut hv: Vec<([i32; 2], i32)> = heights.into_iter().map(|((x, z), h)| ([x, z], h)).collect();
    hv.sort();
    hv
}
