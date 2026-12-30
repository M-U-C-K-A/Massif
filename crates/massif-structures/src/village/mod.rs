//! Villages: an area filled with a village — a square in each district,
//! main roads that follow the land and join them, side roads off them,
//! plots along both, buildings of a theme on them facing the road, on
//! levelled ground, props along the roads and by the buildings, and walls
//! round it all if asked.
//!
//! The work is done in six stages, each a function of plain data to plain
//! data, so that each can be tested on its own and become a node of the
//! terrain graph's Village Generator:
//!
//! 1. [`site::site`] — the squares of the districts, in the area;
//! 2. [`roads::roads`] — main roads joining them, side roads off them;
//! 3. [`walls::walls`] — the ramparts' line, towers and gates (before the
//!    plots, which keep clear of it);
//! 4. [`plots::plots`] — plots along both sides of the roads, each its size
//!    and the side its door faces;
//! 5. [`buildings::buildings`] — a building of the theme on each plot that
//!    has room, turned to face the road, the land levelled under it, a
//!    field beside a farm;
//! 6. [`props::props`] — market stalls round the square, lampposts and
//!    benches along the roads, hay and carts by the farms, fences round
//!    the fields.
//!
//! No stage reads the disk: a theme's schematics are read with its pack
//! ([`pack::read_pack`]) and their blocks handed to [`lay::lay`] through a
//! [`lay::PlanSource`], which turns the stages into blocks. [`build`] runs them all, as
//! the village brush does.
//!
//! A theme is either one of the game's villages, assembled by the jigsaw
//! engine in each district, or a builder's pack ([`pack`], documented in
//! `docs/village-packs.md`).

pub mod buildings;
pub mod culture;
pub mod edits;
pub mod from_game;
pub mod from_world;
pub mod geometry;
pub mod graph;
pub mod land;
pub mod lay;
pub mod layout;
pub mod medieval;
pub mod plan;
pub mod pack;
pub mod plots;
pub mod props;
pub mod roads;
pub mod realm;
pub mod site;
pub mod survey;
pub mod japanese;
pub mod testpack;
pub mod walls;

pub use pack::{BuildingType, Problem, RoadStyle, SizeClass, Theme, Variant, WallStyle, built_in, read_pack, read_pack_checked};

use crate::geom::Dir;
use crate::ground::{Ground, Paths};
use crate::library::Library;
use crate::vanilla::{Adapted, Built};
use std::collections::{HashMap, HashSet};
use massif_core::coords::BlockRect;
use serde::{Deserialize, Serialize};

/// A side of a building or of a road, on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    North,
    East,
    South,
    West,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::North, Side::East, Side::South, Side::West];

    pub fn parse(s: &str) -> Option<Side> {
        Some(match s.to_ascii_lowercase().as_str() {
            "north" | "n" => Side::North,
            "east" | "e" => Side::East,
            "south" | "s" => Side::South,
            "west" | "w" => Side::West,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::North => "north",
            Side::East => "east",
            Side::South => "south",
            Side::West => "west",
        }
    }

    /// One block that way, in x and z.
    pub fn step(self) -> [i32; 2] {
        match self {
            Side::North => [0, -1],
            Side::East => [1, 0],
            Side::South => [0, 1],
            Side::West => [-1, 0],
        }
    }

    pub fn opposite(self) -> Side {
        match self {
            Side::North => Side::South,
            Side::East => Side::West,
            Side::South => Side::North,
            Side::West => Side::East,
        }
    }

    /// Quarter turns clockwise from north.
    pub fn quarter(self) -> u8 {
        match self {
            Side::North => 0,
            Side::East => 1,
            Side::South => 2,
            Side::West => 3,
        }
    }

    pub fn dir(self) -> Dir {
        match self {
            Side::North => Dir::North,
            Side::East => Dir::East,
            Side::South => Dir::South,
            Side::West => Dir::West,
        }
    }
}

/// The area a village may take: a rectangle of the map and which of its
/// columns are in (a selection, a mask of the graph).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    /// x0, z0, x1, z1, the ends excluded.
    pub rect: [i32; 4],
    /// Row by row (z, then x), one bit a column.
    bits: Vec<u64>,
    /// The paths of the Path tool across it, which a village built there
    /// keeps as they are: its roads join them, everything else of it goes
    /// round them.
    #[serde(skip)]
    pub paths: Paths,
}

impl Area {
    /// The columns of `rect` for which `inside` holds.
    pub fn new(rect: BlockRect, inside: &(dyn Fn(i32, i32) -> bool + Sync)) -> Area {
        let (w, h) = ((rect.x1 - rect.x0).max(0) as usize, (rect.z1 - rect.z0).max(0) as usize);
        let mut bits = vec![0u64; (w * h).div_ceil(64)];
        for z in 0..h {
            for x in 0..w {
                if inside(rect.x0 + x as i32, rect.z0 + z as i32) {
                    let k = z * w + x;
                    bits[k / 64] |= 1 << (k % 64);
                }
            }
        }
        Area { rect: [rect.x0, rect.z0, rect.x1, rect.z1], bits, paths: Paths::default() }
    }

    /// The whole rectangle.
    pub fn full(rect: BlockRect) -> Area {
        Area::new(rect, &|_, _| true)
    }

    pub fn block_rect(&self) -> BlockRect {
        BlockRect::new(self.rect[0], self.rect[1], self.rect[2], self.rect[3])
    }

    /// How many columns are in it.
    pub fn count(&self) -> usize {
        self.bits.iter().map(|b| b.count_ones() as usize).sum()
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        let [x0, z0, x1, z1] = self.rect;
        if x < x0 || z < z0 || x >= x1 || z >= z1 {
            return false;
        }
        let k = (z - z0) as usize * (x1 - x0) as usize + (x - x0) as usize;
        self.bits[k / 64] >> (k % 64) & 1 == 1
    }

    /// The columns in, every `step` blocks.
    pub fn samples(&self, step: i32) -> Vec<[i32; 2]> {
        let [x0, z0, x1, z1] = self.rect;
        (z0..z1).step_by(step as usize).flat_map(|z| (x0..x1).step_by(step as usize).map(move |x| [x, z])).filter(|&[x, z]| self.contains(x, z)).collect()
    }
}

/// The blocks roads are laid in: the theme's own, or one of four styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RoadType {
    /// The theme's (the pack's manifest, or the game's dirt path).
    #[default]
    Theme,
    /// Dirt path, a little coarse dirt.
    Dirt,
    /// Dirt path and gravel, coarse dirt on the edges.
    Premium,
    /// Cobblestone, andesite and stone bricks.
    Stone,
    /// Spruce and oak planks.
    Planks,
}

/// Which mill a village has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MillMode {
    /// A watermill when there is water near and the pack has one, else a
    /// windmill.
    #[default]
    Auto,
    Wind,
    Water,
    None,
}

/// What the village is to be like: the settings the Village Generator
/// shows (plan §7.1), with the brush's defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// How many houses (buildings that are not wells, stalls, mills or
    /// towers), 3 to 120; `None`: as many as the area holds.
    #[serde(alias = "size")]
    pub houses: Option<u32>,
    /// From small houses (−1) to large ones and manors (+1).
    pub size_bias: f32,
    pub road: RoadType,
    /// Whether something runs round it, and what (`enclosure`).
    pub walls: bool,
    /// What runs round it when `walls`: a fence, a hedge, a low wall… or
    /// the theme's ramparts (which villages placed before 1.2.1 had).
    #[serde(default = "walls::Enclosure::before")]
    pub enclosure: walls::Enclosure,
    /// Optional override of the request seed for reusable recipes.
    pub seed: Option<u64>,
    /// Mean prosperity, 0 to 1, before the local gradient.
    pub wealth: f32,
    /// Plant behind houses. None follows the village pack.
    pub gardens: Option<bool>,
    /// How built up: 0 (airy) to 1 (tight).
    pub density: f32,
    /// From a compact hamlet (0) to a village strung out along its roads
    /// (1).
    pub spread: f32,
    /// How much the squares prefer flat land (0–1).
    pub flat: f32,
    /// The share of farms that keep a field (0 for no fields), 0–1; of a
    /// village laid out from its pack's steps, the share of the open land
    /// round its houses that is worked.
    pub fields: f32,
    /// How many props: none (0) to many (1).
    pub props: f32,
    pub mill: MillMode,
    /// The steepest a plot may be: its highest and lowest columns apart.
    pub max_slope: i32,
    /// Blocks kept free round each building, at least.
    pub margin: i32,
    /// The width of the main roads, if not the theme's.
    #[serde(alias = "road_width")]
    pub street_width: Option<i32>,
    /// How the houses are laid along the streets: 1 (the default) on every
    /// stretch of curb each bank has left, the margin counted once between
    /// neighbours; 0 as the graph's released village nodes lay them (a plot
    /// every 9 to 15 blocks, a margin kept round each house and the next).
    pub spacing: u8,
    /// Layers of foundation, if not the theme's.
    pub foundation: Option<i32>,
    /// Villagers in each house, if not the theme's.
    pub villagers: Option<u32>,
    /// How many buildings of each type (`church`, `farm`, `market`…) the
    /// village has, where told: those many, as far as there is room, rather
    /// than as the pack's shares draw them.
    pub counts: Vec<(String, u32)>,
    /// Whether `houses` was typed by hand (kept as the village is resized),
    /// rather than worked out from its area and density.
    pub houses_by_hand: bool,
    /// Its houses, where its pack's house type has both houses of its
    /// grammar (`house_*`, of cells) and houses built by hand: "editable"
    /// the former, "hand-built" the latter; none or "mixed" both, as the
    /// pack draws them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub house_kind: Option<String>,
    /// Changes made by hand to single buildings, made again each time it
    /// is built.
    pub edits: Vec<edits::BuildingEdit>,
    /// What was drawn for the steps of its pack's layout: built from when
    /// it has a main road, in place of roads of its own.
    pub plan: Option<Box<plan::Plan>>,
    /// Built of what the ground round it has, in place of its pack's stone
    /// and wood; none: its pack's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materials: Option<survey::Ask>,
    /// The mod whose blocks it is built with (`conquest`), as far as its
    /// people's houses have rules for them ([`culture::of`]); none: its
    /// pack's buildings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modded: Option<String>,
    /// Whose village it is where a mod's own rules draw it: "medieval",
    /// "desert" or "japanese"; "pack": its pack's buildings, by no such
    /// rules; none: as its pack and its land say ([`culture::of`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<String>,
}

/// How many houses a village of `area` holds at `density` (0.2 sparse … 1
/// tight): about one for every 1,800 blocks of its area at full density, as
/// many as its roads find room for on flat land (a square of 112 blocks at
/// 0.35, 3; of 192 at 0.6, 12; of 320 at 0.85, 48).
pub fn houses_for(area: massif_core::coords::BlockRect, density: f32) -> u32 {
    let blocks = ((area.x1 - area.x0).max(0) as f32) * ((area.z1 - area.z0).max(0) as f32);
    ((blocks * density.clamp(0.2, 1.0) / 1800.0).round() as u32).clamp(3, 120)
}

impl Default for Params {
    fn default() -> Self {
        Params { seed: None, wealth: 0.5, gardens: None, houses: None, size_bias: 0.0, road: RoadType::Theme, walls: false, enclosure: walls::Enclosure::WoodenFence, density: 0.6, spread: 0.5, flat: 0.7, fields: 1.0, props: 0.5, mill: MillMode::Auto, max_slope: 10, margin: 1, street_width: None, spacing: 1, foundation: None, villagers: None, counts: Vec::new(), houses_by_hand: false, house_kind: None, edits: Vec::new(), plan: None, materials: None, modded: None, people: None }
    }
}

/// What to build, and where: the village brush's request.
pub struct Request<'a> {
    pub theme: &'a Theme,
    /// The selection: its bounds and whether a column is in it.
    pub rect: BlockRect,
    pub inside: &'a (dyn Fn(i32, i32) -> bool + Sync),
    pub seed: u64,
    pub params: Params,
    pub id: u32,
}

/// Every stage's result, for one village.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stages {
    pub area: Area,
    pub site: site::Site,
    pub roads: roads::Roads,
    pub walls: Option<walls::Walls>,
    pub plots: Vec<plots::Plot>,
    pub buildings: buildings::Buildings,
    pub props: props::Props,
    /// Its gardens, its fields and the ground between, of a village laid
    /// out from its pack's steps.
    #[serde(default)]
    pub land: land::Land,
}

/// A cell's height (the first free block above the ground) and whether
/// water lies on it.
pub(crate) fn height(ground: &dyn Ground, x: i32, z: i32) -> (i32, bool) {
    let (f, s) = (ground.floor(x, z), ground.surface(x, z));
    (f, s > f)
}

pub(crate) fn dist2(a: [i32; 2], b: [i32; 2]) -> i64 {
    let (dx, dz) = ((a[0] - b[0]) as i64, (a[1] - b[1]) as i64);
    dx * dx + dz * dz
}

/// Run the six stages for `req` on `ground` (`lib`: the game's files, for
/// the game's themes).
/// Theme `theme` with the houses of `kind` alone ("editable": its
/// grammar's, of cells; "hand-built": the others), where its house type
/// has both.
pub fn house_kind(theme: &Theme, kind: &str) -> Theme {
    let mut t = theme.clone();
    let grammar = |v: &pack::Variant| v.file.file_stem().is_some_and(|n| n.to_string_lossy().starts_with("house_"));
    for ty in t.types.iter_mut().filter(|ty| ty.name == "house") {
        let n = ty.variants.iter().filter(|v| grammar(v)).count();
        if n == 0 || n == ty.variants.len() {
            continue;
        }
        if kind == "hand-built" {
            ty.variants.retain(|v| !grammar(v));
        } else {
            ty.variants.retain(grammar);
        }
    }
    t
}

pub fn stages(lib: Option<&Library>, ground: &dyn Ground, req: &Request) -> Result<(Stages, Option<buildings::Jigsaw>), String> {
    let kept;
    let theme = match req.params.house_kind.as_deref() {
        Some(kind) if kind != "mixed" => {
            kept = house_kind(req.theme, kind);
            &kept
        }
        _ => req.theme,
    };
    let seed = req.params.seed.unwrap_or(req.seed);
    let p = &req.params;
    let mut area = Area::new(req.rect, req.inside);
    // (A little past it too, where its slopes, its branches reach.)
    area.paths = Paths::of(ground, req.rect.expand(16));
    let first = site::site(ground, &area, p, seed)?;
    // The game's villages: assembled in each district first, their
    // buildings then kept clear of by the roads.
    let jigsaw = match &theme.vanilla {
        Some(kind) => Some(buildings::game_districts(lib.ok_or("the game's villages need the game: no Minecraft was found")?, ground, &area, &first, kind, seed)?),
        None => None,
    };
    let blocked = jigsaw.as_ref().map(|j| j.taken.clone()).unwrap_or_default();
    // With a number of houses asked for, the village reaches further until
    // it holds them (or the area is full).
    // What was drawn for the pack's layout, if enough to build from.
    let plan = p.plan.as_deref().filter(|pl| pl.usable() && theme.vanilla.is_none());
    let mut drawn = 0;
    let mut k = 0;
    let mut best = None;
    let mut most = 0;
    // Grown from the trips of its people (plan::traffic_plan).
    let mut grew = false;
    let (site, roads, walls, plots, buildings) = loop {
        let mut site = first.clone();
        site.reach = (site.reach as f32 * 1.4f32.powi(k)) as i32;
        let mut civic = Vec::new();
        // The room of the square's market rows, which the houses keep out
        // of too.
        let mut market_room = roads::Cells::default();
        // The homes a village grown from its trips placed, if it was.
        let mut grown: Vec<plan::Home> = Vec::new();
        let mut roads = match plan {
            Some(pl) => {
                if pl.squares.iter().any(|&[x, z]| !area.contains(x, z) || height(ground, x, z).1) {
                    return Err("the rallying point needs dry land inside the village".into());
                }
                site.centres = pl.centres();
                let main_w = p.street_width.unwrap_or(theme.main.width).clamp(1, 9);
                let side_w = theme.side.width.clamp(1, main_w.min(3));
                let (mut r, n) = plan::roads(ground, &area, &blocked, pl, &site.centres, main_w, side_w, theme.square_width());
                if !pl.squares.is_empty() {
                    civic = plan::fit_centre(ground, &area, theme, &r, site.centres[0], plan::centre_sides(&pl.centre, seed));
                }
                drawn = n;
                if !pl.squares.is_empty() && pl.side.iter().all(|l| l.len() < 2) {
                    // Grown round its square: winding lanes out of it,
                    // between the buildings of the centre, and one to the
                    // main road if it does not pass by.
                    let taken: Vec<Side> = civic.iter().map(|c| c.1).collect();
                    let c = site.centres[0];
                    let mains: Vec<[i32; 2]> = r.lines.iter().filter(|l| l.kind == roads::RoadKind::Main).flat_map(|l| l.points.iter().copied()).collect();
                    if let Some(m) = mains.iter().copied().min_by_key(|m| dist2(*m, c))
                        && dist2(m, c) > 12 * 12
                    {
                        let link = roads::route(ground, &area, &blocked, c, m, 2);
                        if link.len() >= 2 {
                            r.lines.push(roads::Road { points: link, kind: roads::RoadKind::Main, width: side_w });
                        }
                    }
                    // The lanes go round the ground kept for the centre's
                    // buildings: their largest, in front of the square.
                    let mut kept = blocked.clone();
                    let all = &taken;
                    for (kind, side) in &civic {
                        let Some(t) = theme.kind(kind) else { continue };
                        // Reserve only the rotated variants. Using the
                        // church's length as its width closes two lanes.
                        let door = plan::centre_door(c, *side, all, theme.square_width());
                        let pad = main_w / 2 + 2;
                        for v in &t.variants {
                            let b = buildings::fit(v, door, 0, side.opposite()).2;
                            for x in b.min[0] - pad..=b.max[0] + pad {
                                for z in b.min[2] - pad..=b.max[2] + pad {
                                    kept.insert((x, z));
                                }
                            }
                        }
                    }
                    // With a paved square, the sides its market's rows
                    // stand on keep their room, which the lanes go round,
                    // leaving by the corners.
                    if theme.paving.is_some() && theme.kind("market").is_some() {
                        let h = theme.square_width() / 2;
                        for side in props::market_sides(all) {
                            let (n, l) = (side.step(), [side.step()[1].abs(), side.step()[0].abs()]);
                            for d in 1..=h + 2 {
                                for along in -h..=h {
                                    kept.insert((c[0] + n[0] * d + l[0] * along, c[1] + n[1] * d + l[1] * along));
                                    market_room.insert((c[0] + n[0] * d + l[0] * along, c[1] + n[1] * d + l[1] * along));
                                }
                            }
                        }
                    }
                    // Streets first: houses stand in rows along straight streets.
                    // Roads from the trips of its people, and the homes they
                    // lead to (see plan::traffic_plan): a few more than the
                    // houses asked for, some lots going to its other
                    // buildings; a lane no door opens on goes below.
                    // (As many as its Density asks, unless counted: 30 at
                    // the packs' 60 %; in a painted Area, as many as it
                    // holds, one to 500 blocks of it at 60 %, 120 at most.)
                    let d = p.density.clamp(0.2, 1.0);
                    let by_area = if pl.painted { area.count() as f32 * d / 300.0 } else { 0.0 };
                    let asked = p.houses.unwrap_or_else(|| (30.0 * d / 0.6).max(by_area).min(120.0).round() as u32) as usize;
                    // In a painted Area, it grows out to the Area's
                    // farthest edge (its lobes too), 400 blocks at most:
                    // its lots and paths sought in all of it, the nearer
                    // the square the likelier; its ways out as long as
                    // before. Else as before, round its square.
                    let [ax0, az0, ax1, az1] = area.rect;
                    let span = if pl.painted { (c[0] - ax0).max(ax1 - 1 - c[0]).max(c[1] - az0).max(az1 - 1 - c[1]).min(400) } else { 0 };
                    let given: Vec<[i32; 2]> = r.lines.iter().filter(|l| l.kind != roads::RoadKind::Square).flat_map(|l| l.points.iter().copied()).collect();
                    let (lanes, homes) = plan::traffic_plan(ground, &area, &kept, &given, c, (pl.reach.max(40) as f32 * 1.15f32.powi(k)) as i32, span, main_w, theme.square_width(), asked + asked * (3 + k as usize) / 10 + 6, p.max_slope, p.density, seed.wrapping_add(k as u64 * 0x9e37_79b9));
                    grown = homes;
                    grew = true;
                    for mut lane in lanes {
                        if lane.kind == roads::RoadKind::Side {
                            lane.width = lane.width.min(side_w).min((main_w - 1).max(1));
                            if lane.points.first().is_none_or(|a| !r.lines.iter().any(|l| l.points.contains(a))) {
                                continue;
                            }
                        }
                        r.lines.push(lane);
                    }
                    // Lanes running beside another end where they meet it.
                    roads::merge_side_by_side(&mut r.lines, drawn, 4);
                } else if pl.side.iter().all(|l| l.len() < 2) {
                    let lanes = roads::side_roads(ground, &area, &blocked, &r.lines, p.spread.clamp(0.0, 1.0), side_w, seed);
                    r.lines.extend(lanes);
                }
                r
            }
            None => roads::roads(ground, &area, &site, &blocked, theme, p, seed),
        };
        // A village laid out from a plan: its roads' columns side by side.
        roads.joined = plan.is_some();
        if let Some(j) = &jigsaw {
            roads.extra.extend(j.streets.iter().copied());
        }
        let walls = match plan {
            Some(pl) => plan::walls(&area, &roads, pl),
            None => p.walls.then(|| walls::walls(&area, &roads, p.houses.is_some().then_some(&site))),
        };
        if let Some(w) = &walls {
            walls::trim(&mut roads, w);
        }
        let mut plots = if theme.vanilla.is_some() { Vec::new() } else if !grown.is_empty() { plots::grown(&grown, &site, p, seed) } else { plots::plots(&roads, &site, p, seed) };
        // The buildings of the centre first, each on its side of the
        // first square, its door to it.
        if !civic.is_empty() {
            let c = site.centres[0];
            let sides = civic;
            let all: Vec<Side> = sides.iter().map(|s| s.1).collect();
            let centre: Vec<plots::Plot> = sides
                .into_iter()
                .filter(|(kind, _)| theme.kind(kind).is_some())
                .map(|(kind, side)| {
                    plots::Plot { door: plan::centre_door(c, side, &all, theme.square_width()), side, size: pack::SizeClass::Large, district: 0, from_centre: 0.0, main: true, kind: Some(kind) }
                })
                .collect();
            plots.splice(0..0, centre);
        }
        let mut reserved = walls.as_ref().map(|w| w.reserved()).unwrap_or_default();
        reserved.extend(market_room.iter().copied());
        // Drawn walls keep what is built outside them: the town's suburbs.
        let within = match (&walls, plan) {
            (Some(w), None) => w.plots_within(&plots),
            _ => plots.clone(),
        };
        // A village laid from its steps: its paths at the land's height,
        // smoothed, and its doors at their level.
        let path_h = if plan.is_some() { roads::path_heights(ground, &roads.cells(&area), &area.paths.held(ground)) } else { HashMap::new() };
        let pathed = Adapted { inner: ground, heights: path_h };
        let buildings = buildings::buildings(&pathed, &area, &site, &roads, &reserved, &blocked, &within, theme, p, seed);
        let short = buildings.notes.iter().any(|n| n.contains("houses asked for"));
        k += 1;
        let retry = short && k < 4 && theme.vanilla.is_none() && plan.is_none_or(|pl| !pl.squares.is_empty() && p.houses.is_some());
        // More lanes can also consume otherwise buildable land. Never
        // discard a better result just because it came from an earlier try.
        let count = buildings.placed.iter().filter(|b| theme.kind(&b.kind).is_some_and(|t| t.is_dwelling() && !t.middle)).count();
        let attempt = (site, roads, walls, plots, buildings);
        if !retry {
            break if short && most > count { best.unwrap_or(attempt) } else { attempt };
        }
        if count > most {
            most = count;
            best = Some(attempt);
        }
    };
    // The changes made by hand to single buildings.
    let mut roads = roads;
    let mut buildings = buildings;
    let notes = edits::apply(&p.edits, ground, &area, &mut roads, theme, p.villagers.unwrap_or(theme.villagers), seed, &mut buildings);
    buildings.notes.extend(notes);
    // Walls drawn again round what was built (moved by hand included), so
    // that they enclose every building rather than the area's ring; round
    // a village laid out from its pack's steps too, by its Walls setting,
    // unless walls are drawn for it.
    let mut walls = walls;
    if p.walls && theme.vanilla.is_none() && (plan.is_none() || walls.is_none()) {
        let mut boxes: Vec<([i32; 2], [i32; 2])> = buildings.placed.iter().map(|b| ([b.min[0], b.min[2]], [b.max[0], b.max[2]])).collect();
        boxes.extend(buildings.fields.iter().map(|f| ([f.rect[0] - 1, f.rect[1] - 1], [f.rect[2] + 1, f.rect[3] + 1])));
        if let Some(w) = walls::round_buildings(&area, &roads, &boxes) {
            walls::trim(&mut roads, &w);
            walls = Some(w);
        }
    }
    // Side roads no door opens on go (the game's villages keep their own).
    if theme.vanilla.is_none() {
        let mut doors: Vec<[i32; 2]> = buildings.placed.iter().map(|b| [b.door[0], b.door[2]]).collect();
        // (A grown village's paths end at their houses' lots, before a
        // door set back or recessed.)
        if grew {
            doors.extend(plots.iter().filter(|p| p.kind.is_none()).map(|p| p.door).filter(|d| buildings.placed.iter().any(|b| d[0] >= b.min[0] - 2 && d[0] <= b.max[0] + 2 && d[1] >= b.min[2] - 2 && d[1] <= b.max[2] + 2)));
        }
        // Those drawn stay as drawn.
        let kept: Vec<roads::Road> = roads.lines.drain(..drawn.min(roads.lines.len())).collect();
        roads::prune(&mut roads, &doors);
        roads.lines.splice(0..0, kept);
    }
    if plan.is_some() {
        // Lanes cut where a building of the centre stands over them, the
        // pieces long enough kept.
        let mut cut = Vec::new();
        for (i, r) in std::mem::take(&mut roads.lines).into_iter().enumerate() {
            // Match Roads::cells exactly. An even street has one more
            // block to the south and east. A centred buffer would erase a
            // lane next to its northern houses and clip wide roads too late.
            let (lo, hi) = (-(r.width - 1) / 2, r.width / 2);
            let inside = |p: &[i32; 2]| buildings.placed.iter().any(|b| p[0] + hi >= b.min[0] && p[0] + lo <= b.max[0] && p[1] + hi >= b.min[2] && p[1] + lo <= b.max[2]);
            if i < drawn || r.kind == roads::RoadKind::Square || !r.points.iter().any(inside) {
                cut.push(r);
                continue;
            }
            for piece in r.points.split(inside) {
                if piece.len() >= 6 {
                    cut.push(roads::Road { points: piece.to_vec(), kind: r.kind, width: r.width });
                }
            }
        }
        // After clipping and pruning, a short residual spur running
        // inside another street's frontage no longer serves a new block.
        // Leave authored strokes intact and reconnect doors below.
        for (i, mut lane) in cut.into_iter().enumerate() {
            // (A grown village's path to a door serves it, however short.)
            let serves = grew && lane.points.last().is_some_and(|e| buildings.placed.iter().any(|b| (b.door[0] - e[0]).abs().max((b.door[2] - e[1]).abs()) <= 6));
            if i >= drawn && lane.kind != roads::RoadKind::Square && lane.points.len() < 15 && !serves {
                let parallel = roads.lines.iter().filter(|l| l.kind != roads::RoadKind::Square).any(|l| {
                    let close = lane.points.iter().filter(|p| l.points.iter().any(|q| dist2(**p, *q) <= 25)).count();
                    close * 3 >= lane.points.len()
                });
                if parallel {
                    continue;
                }
            }
            // A clipped junction may start a step short of
            // the parent street. Join its centre line on free, dry ground.
            if i >= drawn && lane.kind == roads::RoadKind::Side && let Some(&head) = lane.points.first() {
                let nearest = roads.lines.iter().filter(|l| l.kind != roads::RoadKind::Square)
                    .flat_map(|l| &l.points).min_by_key(|p| dist2(**p, head)).copied();
                if let Some(q) = nearest.filter(|&p| (p[0] - head[0]).abs().max((p[1] - head[1]).abs()) == 2) {
                    let step = [(q[0] - head[0]).signum(), (q[1] - head[1]).signum()];
                    let join = [head[0] + step[0], head[1] + step[1]];
                    let clear = |[x, z]: [i32; 2]| area.contains(x, z) && !blocked.contains(&(x, z)) && !height(ground, x, z).1
                        && !buildings.placed.iter().any(|b| x >= b.min[0] && x <= b.max[0] && z >= b.min[2] && z <= b.max[2]);
                    let lo = -(lane.width - 1) / 2;
                    let hi = lane.width / 2;
                    if (lo..=hi).all(|dx| (lo..=hi).all(|dz| clear([join[0] + dx, join[1] + dz]))) {
                        lane.points.insert(0, join);
                    }
                }
            }
            roads.lines.push(lane);
        }
        // A door with no path at it: a path to the nearest road.
        let cells = roads.cells(&area);
        // Walk from each door to the public street. A doorstep is a
        // one-block access path, never a new street for frontage or props.
        // (Round the buildings, and round what stands beside a path of the
        // Path tool.)
        let taken: roads::Cells = buildings.placed.iter().flat_map(|p| (p.min[2]..=p.max[2]).flat_map(move |z| (p.min[0]..=p.max[0]).map(move |x| (x, z)))).chain(area.paths.stands()).collect();
        // A door on the square's corner gets its path to a street too (in
        // a village laid out from a plan): the square's edge is not always
        // laid joined to the streets there.
        let street = |c: &(i32, i32)| cells.get(c).is_some_and(|k| plan.is_none() || *k != roads::RoadKind::Square);
        for b in &buildings.placed {
            let front = b.front();
            if street(&(front[0], front[1])) {
                continue;
            }
            let [dx, dz] = b.facing.step();
            let ahead = (1..=6).map(|k| (front[0] + dx * k, front[1] + dz * k)).find(|p| street(p));
            // The road ahead of the door, else the nearest ones: the first a
            // way on free, dry land reaches.
            let mut near: Vec<(i32, i32)> = cells.keys().copied().filter(|c| street(c) && dist2([c.0, c.1], front) <= 40 * 40).collect();
            near.sort_unstable_by_key(|c| (dist2([c.0, c.1], front), *c));
            let free = |[x, z]: [i32; 2]| area.contains(x, z) && !taken.contains(&(x, z)) && !height(ground, x, z).1;
            for (x, z) in ahead.into_iter().chain(near.into_iter().step_by(7).take(8)) {
                let path = roads::route(ground, &area, &taken, front, [x, z], 1);
                if path.is_empty() || !path.iter().all(|&c| free(c)) {
                    continue;
                }
                // Side by side, not corner to corner: a step across is
                // walked round one of its two sides.
                let mut prev: Option<[i32; 2]> = None;
                for c in path {
                    if let Some(p) = prev
                        && p[0] != c[0]
                        && p[1] != c[1]
                    {
                        let side = [[c[0], p[1]], [p[0], c[1]]].into_iter().find(|&s| free(s)).unwrap_or([c[0], p[1]]);
                        roads.extra.push((side[0], side[1]));
                    }
                    roads.extra.push((c[0], c[1]));
                    prev = Some(c);
                }
                // Its end beside the road it meets, not at its corner.
                if let Some(e) = prev
                    && ![[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| cells.contains_key(&(e[0] + d[0], e[1] + d[1])))
                    && let Some(d) = [[1, 1], [1, -1], [-1, 1], [-1, -1]].into_iter().find(|d| cells.contains_key(&(e[0] + d[0], e[1] + d[1])))
                {
                    let side = [[e[0] + d[0], e[1]], [e[0], e[1] + d[1]]].into_iter().find(|&s| free(s)).unwrap_or([e[0] + d[0], e[1]]);
                    roads.extra.push((side[0], side[1]));
                }
                break;
            }
        }
        // The centre's buildings (a church, a town hall): a walk three
        // blocks wide straight out of each door to the square or the street
        // it faces, so that one goes from one to the other on the paving.
        let civic: Vec<String> = plan.map_or(Vec::new(), |pl| plan::centre_sides(&pl.centre, seed).into_iter().map(|c| c.0).collect());
        let cells = roads.cells(&area);
        // The roads joined to the square (or the first main road): a bit of
        // path by a door is not yet the way to the rest.
        let start = roads.lines.iter().find(|r| r.kind == roads::RoadKind::Square).or_else(|| roads.lines.iter().find(|r| r.kind == roads::RoadKind::Main)).and_then(|r| r.points.first().copied());
        let mut joined: HashSet<(i32, i32)> = HashSet::new();
        if let Some(st) = start.filter(|p| cells.contains_key(&(p[0], p[1]))) {
            let mut todo = vec![(st[0], st[1])];
            joined.insert((st[0], st[1]));
            while let Some((x, z)) = todo.pop() {
                for n in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                    if cells.contains_key(&n) && joined.insert(n) {
                        todo.push(n);
                    }
                }
            }
        }
        let cells: HashMap<(i32, i32), roads::RoadKind> = cells.into_iter().filter(|(c, _)| joined.is_empty() || joined.contains(c)).collect();
        for b in buildings.placed.iter().filter(|b| civic.contains(&b.kind)) {
            let f = b.front();
            // (Even where a lane passes its door: the lanes are narrow and
            // worn, the way from the church to the town hall a street.)
            if cells.get(&(f[0], f[1])) == Some(&roads::RoadKind::Square) {
                continue;
            }
            // The square nearest (else the nearest road joined to it), and
            // a street three blocks wide there, laid whole.
            let square: Vec<(i32, i32)> = cells.iter().filter(|(_, k)| **k == roads::RoadKind::Square).map(|(c, _)| *c).collect();
            let mut near: Vec<(i32, i32)> = if square.is_empty() { cells.keys().copied().collect() } else { square };
            near.sort_by_key(|&(x, z)| ((x - f[0]).pow(2) + (z - f[1]).pow(2), x, z));
            for &(x, z) in near.iter().take(6) {
                let path = roads::route(ground, &area, &taken, f, [x, z], 1);
                if path.len() < 2 || path.len() > 80 || !path.iter().all(|&[x, z]| area.contains(x, z) && !taken.contains(&(x, z)) && !height(ground, x, z).1) {
                    continue;
                }
                roads.lines.push(roads::Road { points: path, kind: roads::RoadKind::Main, width: 3 });
                break;
            }
        }
        // Roads that come within two blocks of each other meet in one
        // junction: no sliver of grass between them. (A path of the Path
        // tool keeps its ragged edge.)
        if plan.is_some() {
            let cells = roads.cells(&area);
            let road = |x: i32, z: i32| cells.contains_key(&(x, z));
            let way = |x: i32, z: i32| area.paths.is_way((x, z));
            let mut fill: Vec<(i32, i32)> = Vec::new();
            for &(x, z) in cells.keys() {
                for (dx, dz) in [(1, 0), (0, 1)] {
                    for gap in 1..=2 {
                        let (ex, ez) = (x + dx * (gap + 1), z + dz * (gap + 1));
                        if road(ex, ez) && !(way(x, z) && way(ex, ez)) && (1..=gap).all(|g| !road(x + dx * g, z + dz * g)) {
                            for g in 1..=gap {
                                let c = (x + dx * g, z + dz * g);
                                if area.contains(c.0, c.1) && !taken.contains(&c) && !height(ground, c.0, c.1).1 {
                                    fill.push(c);
                                }
                            }
                        }
                    }
                }
            }
            fill.sort_unstable();
            fill.dedup();
            roads.extra.extend(fill);
        }
        // Every piece of road joined to the rest: a lane cut where buildings
        // stand, a doorstep's path, each led to the nearest other piece. (A
        // path of the Path tool that none of them meets, only from close
        // by: it was not laid for the village.)
        for _ in 0..12 {
            let cells = roads.cells(&area);
            let mut part: HashMap<(i32, i32), usize> = HashMap::new();
            let mut sizes: Vec<usize> = Vec::new();
            let mut own: Vec<bool> = Vec::new();
            let mut keys: Vec<(i32, i32)> = cells.keys().copied().collect();
            keys.sort_unstable();
            for &c in &keys {
                if part.contains_key(&c) {
                    continue;
                }
                let k = sizes.len();
                let mut todo = vec![c];
                part.insert(c, k);
                let mut n = 0;
                let mut laid = false;
                while let Some((x, z)) = todo.pop() {
                    n += 1;
                    laid |= !area.paths.is_way((x, z));
                    for d in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let q = (x + d.0, z + d.1);
                        if cells.contains_key(&q) && !part.contains_key(&q) {
                            part.insert(q, k);
                            todo.push(q);
                        }
                    }
                }
                sizes.push(n);
                own.push(laid);
            }
            if sizes.len() < 2 {
                break;
            }
            let Some(main) = (0..sizes.len()).filter(|&k| own[k]).max_by_key(|&k| (sizes[k], std::cmp::Reverse(k))) else { break };
            let free = |[x, z]: [i32; 2]| area.contains(x, z) && !taken.contains(&(x, z)) && !height(ground, x, z).1;
            let mut joined = false;
            for k in (0..sizes.len()).filter(|&k| k != main) {
                // The closest pair of columns between it and the rest.
                let its: Vec<(i32, i32)> = keys.iter().copied().filter(|c| part[c] == k).collect();
                let Some((a, b)) = its.iter().step_by((its.len() / 24).max(1)).flat_map(|&a| keys.iter().filter(|c| part[*c] != k).map(move |&b| (a, b))).min_by_key(|&(a, b)| (dist2([a.0, a.1], [b.0, b.1]), a, b)) else { continue };
                let far = if own[k] { 40 } else { 6 };
                if dist2([a.0, a.1], [b.0, b.1]) > far * far {
                    continue;
                }
                let path = roads::route(ground, &area, &taken, [a.0, a.1], [b.0, b.1], 1);
                if path.is_empty() || !path.iter().all(|&c| free(c) || cells.contains_key(&(c[0], c[1]))) {
                    continue;
                }
                let mut prev: Option<[i32; 2]> = None;
                for c in path {
                    if let Some(p) = prev
                        && p[0] != c[0]
                        && p[1] != c[1]
                    {
                        let side = [[c[0], p[1]], [p[0], c[1]]].into_iter().find(|&s| free(s)).unwrap_or([c[0], p[1]]);
                        roads.extra.push((side[0], side[1]));
                    }
                    roads.extra.push((c[0], c[1]));
                    prev = Some(c);
                }
                joined = true;
            }
            if !joined {
                break;
            }
        }
        // In an Area painted, whatever its shape: every door has its path to
        // the square inside it, however long; one no path reaches is left
        // out, and so are the bits of road that lead nowhere.
        if plan.is_some_and(|pl| pl.painted) {
            reach_all(ground, &area, &mut roads, &mut buildings, theme, drawn);
        }
        roads.extra.sort_unstable();
        roads.extra.dedup();
        // The paths at their smoothed heights, whatever the land under the
        // buildings beside them was levelled to.
        // Each building's door at the height of the path, as smoothed, in
        // front of it (a block or two up or down), the land under it
        // levelled again.
        let cells = roads.cells(&area);
        let smooth = roads::path_heights(ground, &cells, &area.paths.held(ground));
        let mut moved = false;
        for b in buildings.placed.iter_mut() {
            let f = b.front();
            let at = std::iter::once((f[0], f[1])).chain((-1..=1).flat_map(|k| (-1..=1).map(move |j| (f[0] + k, f[1] + j)))).find(|c| cells.contains_key(c));
            let Some(c) = at else { continue };
            let dy = smooth.get(&c).copied().unwrap_or_else(|| ground.floor(c.0, c.1)) - b.door[1];
            if dy != 0 && dy.abs() <= 2 {
                b.origin[1] += dy;
                b.min[1] += dy;
                b.max[1] += dy;
                b.door[1] += dy;
                moved = true;
            }
        }
        if moved {
            buildings.heights = buildings::levelled(&buildings.placed, &buildings.fields, ground);
        }
        // The slopes round them stop at the paths of the Path tool.
        buildings.heights.retain(|e| !area.paths.has((e.0[0], e.0[1])));
        // Round each house its garden, on the land as it is levelled; none
        // with Gardens off.
        let style = theme.land.clone().unwrap_or_default().of_wealth(req.params.wealth);
        let mut walled = walls.as_ref().map(|w| w.reserved()).unwrap_or_default();
        walled.extend(area.paths.stands());
        let gardens = if theme.land.is_none() || req.params.gardens == Some(false) {
            Vec::new()
        } else {
            let mut heights = buildings.height_map();
            heights.extend(smooth.iter().map(|(c, h)| (*c, *h)));
            land::plan_gardens(&Adapted { inner: ground, heights }, &land::Village { area: &area, placed: &buildings.placed, props: &[], roads: &cells, kept: &walled, theme, density: p.density, seed }, &style)
        };
        // The path at each door, and the land just in front of it, at the
        // door's level. (A path of the Path tool at its own.)
        let mut pins: HashMap<(i32, i32), i32> = area.paths.held(ground);
        let mut beside = Vec::new();
        for b in &buildings.placed {
            let s = b.facing.step();
            let f = b.front();
            let front = (f[0], f[1]);
            for (k, c) in [front, (front.0 + s[0], front.1 + s[1]), (front.0 + s[1].abs(), front.1 + s[0].abs()), (front.0 - s[1].abs(), front.1 - s[0].abs())].into_iter().enumerate() {
                // Beside the door, not where it would stand two blocks or
                // more from a neighbour's pinned path (houses side by side
                // at different heights): the path steps between them.
                // Nor beside it more than a block off the land, which the path
                // beyond could not climb to.
                let clash = k > 1 && (ground.floor(c.0, c.1) - b.door[1]).abs() > 1 || k > 0 && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| pins.get(&(c.0 + dx, c.1 + dz)).is_some_and(|h| (h - b.door[1]).abs() >= 2));
                if !clash && !pins.contains_key(&c) {
                    pins.insert(c, b.door[1]);
                    if k > 1 {
                        beside.push(c);
                    }
                }
            }
        }
        // (And none left so by a door pinned after it.)
        for c in beside {
            let h = pins[&c];
            if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| pins.get(&(c.0 + dx, c.1 + dz)).is_some_and(|o| (o - h).abs() >= 2)) {
                pins.remove(&c);
            }
        }
        // The stalls on the square as it is graded, each on its floor; no
        // prop in a garden.
        let mut reserved = walls.as_ref().map(|w| w.reserved()).unwrap_or_default();
        reserved.extend(gardens.iter().flat_map(|g| &g.cells).map(|c| (c[0], c[1])));
        let mut graded = buildings.height_map();
        graded.extend(roads::path_heights(ground, &cells, &pins));
        let mut props = props::props(&Adapted { inner: ground, heights: graded.clone() }, &area, &site, &roads, &reserved, &buildings, theme, p, seed);
        // Each stall at the mean height of the square under it: the least
        // cut and fill.
        for b in props.placed.iter_mut().filter(|b| b.kind == "market").chain(buildings.placed.iter_mut().filter(|b| theme.kind(&b.kind).is_some_and(|t| t.middle))) {
            let (mut sum, mut n) = (0, 0);
            for z in b.min[2]..=b.max[2] {
                for x in b.min[0]..=b.max[0] {
                    sum += graded.get(&(x, z)).copied().unwrap_or_else(|| ground.floor(x, z));
                    n += 1;
                }
            }
            let dy = (sum as f32 / n.max(1) as f32).round() as i32 - b.door[1];
            b.origin[1] += dy;
            b.min[1] += dy;
            b.max[1] += dy;
            b.door[1] += dy;
        }
        for b in props.placed.iter().filter(|b| b.kind == "market").chain(buildings.placed.iter().filter(|b| theme.kind(&b.kind).is_some_and(|t| t.middle))) {
            for z in b.min[2]..=b.max[2] {
                for x in b.min[0]..=b.max[0] {
                    pins.insert((x, z), b.door[1]);
                }
            }
        }
        let path_h = roads::path_heights(ground, &cells, &pins);
        buildings.heights.retain(|e| !cells.contains_key(&(e.0[0], e.0[1])) && !pins.contains_key(&(e.0[0], e.0[1])));
        buildings.heights.extend(path_h.iter().map(|(c, h)| ([c.0, c.1], *h)));
        buildings.heights.extend(pins.iter().filter(|(c, h)| !cells.contains_key(c) && ground.floor(c.0, c.1) != **h).map(|(c, h)| ([c.0, c.1], *h)));
        // Its fields, on what is left, and the ground worn between.
        let mut kept = walled;
        kept.extend(props.builtin.iter().map(|b| (b.at[0], b.at[2])));
        let mut heights = buildings.height_map();
        let mut worked = HashMap::new();
        let land = land::plan_fields(
            &Adapted { inner: ground, heights: heights.clone() },
            &land::Village { area: &area, placed: &buildings.placed, props: &props.placed, roads: &cells, kept: &kept, theme, density: p.density, seed },
            &style,
            gardens,
            if theme.land.is_none() { 0.0 } else { p.fields.clamp(0.0, 1.0) },
            plan.is_some_and(|pl| pl.painted),
            &mut worked,
        );
        heights.extend(worked);
        buildings.heights = heights.into_iter().filter(|(c, h)| ground.floor(c.0, c.1) != *h && !area.paths.has(*c)).map(|(c, h)| ([c.0, c.1], h)).collect();
        buildings.heights.sort();
        return Ok((Stages { area, site, roads, walls, plots, buildings, props, land }, jigsaw));
    }
    let reserved = walls.as_ref().map(|w| w.reserved()).unwrap_or_default();
    let props = props::props(ground, &area, &site, &roads, &reserved, &buildings, theme, p, seed);
    Ok((Stages { area, site, roads, walls, plots, buildings, props, land: Default::default() }, jigsaw))
}

/// Lead every building of a village to its square by the roads of `area`:
/// a path from the door of one that is not, over free dry land, however
/// long; those none reaches taken out ([`buildings::Buildings::cut_off`]),
/// then every bit of road that does not join the square, but for the first
/// `drawn` lines, the user's.
fn reach_all(ground: &dyn Ground, area: &Area, roads: &mut roads::Roads, buildings: &mut buildings::Buildings, theme: &Theme, drawn: usize) {
    let four = |(x, z): (i32, i32)| [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)];
    let Some(start) = roads.lines.iter().find(|r| r.kind == roads::RoadKind::Square).or_else(|| roads.lines.iter().find(|r| r.kind == roads::RoadKind::Main)).and_then(|r| r.points.first().copied()) else { return };
    // The road's columns the square's own lead to, each side by side with
    // the next (the paths of the Path tool among them).
    let joined = |roads: &roads::Roads| -> HashSet<(i32, i32)> {
        let cells = roads.cells(area);
        let first = (start[0], start[1]);
        let mut out: HashSet<(i32, i32)> = HashSet::new();
        let mut todo = Vec::new();
        if cells.contains_key(&first) {
            out.insert(first);
            todo.push(first);
        }
        while let Some(c) = todo.pop() {
            for n in four(c) {
                if cells.contains_key(&n) && out.insert(n) {
                    todo.push(n);
                }
            }
        }
        out
    };
    let mut have = joined(roads);
    if have.is_empty() {
        return;
    }
    let taken: roads::Cells = buildings.placed.iter().flat_map(|p| (p.min[2]..=p.max[2]).flat_map(move |z| (p.min[0]..=p.max[0]).map(move |x| (x, z)))).chain(area.paths.stands()).collect();
    let free = |[x, z]: [i32; 2]| area.contains(x, z) && !taken.contains(&(x, z)) && !height(ground, x, z).1;
    let middle = |b: &buildings::Placement| theme.kind(&b.kind).is_some_and(|t| t.middle);
    let met = |have: &HashSet<(i32, i32)>, f: [i32; 2]| have.contains(&(f[0], f[1])) || four((f[0], f[1])).iter().any(|c| have.contains(c));
    let mut lost: HashSet<[i32; 3]> = HashSet::new();
    for b in buildings.placed.iter().filter(|b| !middle(b)) {
        let f = b.front();
        if met(&have, f) {
            continue;
        }
        let mut near: Vec<(i32, i32)> = have.iter().copied().collect();
        near.sort_unstable_by_key(|c| (dist2([c.0, c.1], f), *c));
        let way = if free(f) { near.first().map(|&(x, z)| roads::route(ground, area, &taken, f, [x, z], 1)).filter(|p| !p.is_empty() && p.iter().all(|&c| free(c) || have.contains(&(c[0], c[1])))) } else { None };
        let Some(way) = way else {
            lost.insert(b.origin);
            continue;
        };
        // Side by side, never corner to corner.
        let mut prev: Option<[i32; 2]> = None;
        for c in way {
            if let Some(p) = prev
                && p[0] != c[0]
                && p[1] != c[1]
            {
                let side = [[c[0], p[1]], [p[0], c[1]]].into_iter().find(|&s| free(s)).unwrap_or([c[0], p[1]]);
                roads.extra.push((side[0], side[1]));
            }
            roads.extra.push((c[0], c[1]));
            prev = Some(c);
        }
        have = joined(roads);
        if !met(&have, f) {
            lost.insert(b.origin);
        }
    }
    if !lost.is_empty() {
        buildings.drop_those(&|b| lost.contains(&b.origin), ground);
        buildings.cut_off = lost.len();
    }
    roads.extra.retain(|c| have.contains(c));
    let mut k = 0;
    roads.lines.retain(|r| {
        k += 1;
        k <= drawn || r.kind == roads::RoadKind::Square || r.points.iter().any(|p| have.contains(&(p[0], p[1])))
    });
}

/// Build the village `req` asks for on `ground`: the six stages, laid.
pub fn build(lib: Option<&Library>, ground: &dyn Ground, req: &Request) -> Result<Built, String> {
    // Of what the ground has (not the game's own villages, whose pieces are
    // the game's): the pack made over before anything is laid.
    if let Some(ask) = &req.params.materials
        && req.theme.vanilla.is_none()
        && req.theme.local.is_none()
    {
        let centre = req.params.plan.as_ref().and_then(|p| p.squares.first().copied()).unwrap_or([(req.rect.x0 + req.rect.x1) / 2, (req.rect.z0 + req.rect.z1) / 2]);
        let theme = survey::localised(req.theme, survey::palette(ground, centre, req.params.houses, ask));
        return build(lib, ground, &Request { theme: &theme, rect: req.rect, inside: req.inside, seed: req.seed, params: req.params.clone(), id: req.id });
    }
    if let Some(culture) = culture::of(req.theme, &req.params) {
        return culture::build(ground, req, culture);
    }
    let (stages, jigsaw) = stages(lib, ground, req)?;
    lay::lay(lib, &lay::DiskPlans::default(), ground, req.theme, &req.params, &stages, jigsaw.as_ref(), req.params.seed.unwrap_or(req.seed), req.id)
}

#[cfg(test)]
mod tests;
