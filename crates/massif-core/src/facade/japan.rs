//! The Japanese style: a frame of dark posts on a regular bay, white plaster,
//! lattice and paper between them, a raised floor on stones, a veranda under
//! deep eaves, and tiled roofs drawn as one height a column, so that they
//! sag, turn at the hips and lift at the corners.

use std::collections::BTreeMap;

use super::{Dir, Site, Wall};
use super::desert::side;

/// From a post to the next.
pub const BAY: i32 = 3;

/// The wood, the plaster and the tiles of a house.
#[derive(Clone, Copy)]
pub struct Timber {
    /// Beams and posts, a family of the mod's.
    pub beam: &'static str,
    /// The same wood as whole blocks that lie along an axis.
    pub log: &'static str,
    /// The floors' and the veranda's planks.
    pub planks: &'static str,
    pub plaster: &'static str,
    /// Boards that cover a wall's foot, or the whole of a poor wall.
    pub boards: &'static str,
    pub stone: &'static str,
    /// The cloth over a shop's door.
    pub cloth: &'static str,
    pub tiles: Tiles,
}

/// Roof tiles: a whole block, quarters of one in layers.
#[derive(Clone, Copy)]
pub struct Tiles {
    pub whole: &'static str,
    pub layers: &'static str,
}

pub const KAWARA: Tiles = Tiles { whole: "minecraft:deepslate_tiles", layers: "deepslate_tile_slab" };

/// Thatch gone brown, a poor house's.
pub const THATCH: Tiles = Tiles { whole: "brown_thatch", layers: "brown_thatch_slab" };

/// Brown wood and white plaster, as a house of some means.
pub const CYPRESS: Timber = Timber { beam: "dark_oak_wood_beam", log: "minecraft:stripped_dark_oak_log", boards: "minecraft:dark_oak_planks", ..CEDAR };

/// Tarred black.
pub const CEDAR: Timber = Timber { beam: "tarred_dark_oak_wood_beam", log: "tarred_dark_oak_wood_beam", planks: "norway_spruce_wood_plank", plaster: "white_plaster", boards: "tarred_dark_oak_wood_beam_bark[axis=y]", stone: "dirty_dark_gray_limestone_cobbles", cloth: "blue_curtain", tiles: KAWARA };

/// A roof's plan: hipped, hipped with a small gable high in each end (`n`
/// columns in), or gabled; or a skirt round a storey that rises out of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plan {
    Irimoya(i32),
    /// Its gables at the ends along x or z.
    Gable(&'static str),
    Skirt([i32; 4]),
}

/// How high the tiles stand `d` columns in from the eaves, in quarters of a
/// block: thin and nearly flat at the eaves, half a block a column further
/// up.
pub fn sag(d: i32) -> i32 {
    if d < 4 { d + 1 } else { 2 * d - 2 }
}

/// The same for the high roof of a house of rank, steeper toward its ridge.
pub(super) fn steep(d: i32) -> i32 {
    if d < 3 { d + 1 } else { 3 * d - 5 }
}

/// How many whole blocks high a roof is `d` columns in.
pub fn risen(d: i32) -> i32 {
    (sag(d) + 3) / 4
}

/// `n` quarters of a block of tiles (the mod's thinnest slab is an eighth,
/// the next one the first quarter).
pub(super) fn quarters(tiles: &Tiles, n: i32) -> String {
    // (Slabs of thatch come in all eighths.)
    if n == 4 { tiles.whole.to_owned() } else if tiles.layers.contains("thatch") { format!("{}[layers={},type=bottom,waterlogged=false]", tiles.layers, 2 * n) } else { format!("{}[layer={},type=bottom,waterlogged=false]", tiles.layers, n + 1) }
}

/// Lays tiles over a field of heights, in quarters of a block over `y`, and
/// closes what would stand open where a column rises over its neighbour.
pub fn tiled(site: &mut Site, tiles: &Tiles, y: i32, field: &BTreeMap<[i32; 2], i32>) {
    for (&[x, z], &h) in field {
        let cell = (h - 1).div_euclid(4);
        let low = Dir::ALL.iter().filter_map(|d| field.get(&[x + d.step()[0], z + d.step()[1]])).min().copied().unwrap_or(h);
        // (From the tile beside it, whole ones too: at a corner of the eaves it
        // has nothing else to lie on.)
        for u in (low - 1).div_euclid(4)..cell {
            // (Where the plate of a wall is there for it to lie on, the plate
            // stays: the beams of the lamps in the room are let into it.)
            if u < low.div_euclid(4) && site.blocks.get(&[x, y + u, z]).is_some_and(|s| s.contains("[axis=")) {
                continue;
            }
            site.put([x, y + u, z], tiles.whole);
        }
        site.put([x, y + cell, z], quarters(tiles, h - 4 * cell));
    }
}

/// What carries the eaves: at each post `at` of a wall, an arm out of the
/// plate at height `y`, a strut from the plate's foot to its end.
pub(super) fn brackets(site: &mut Site, t: &Timber, w: &Wall, y: i32, at: &dyn Fn(i32) -> bool) {
    for i in (0..w.width).filter(|&i| at(i)) {
        site.put(w.at(i, y, 1), format!("{}_vertical[facing={},toggle=2]", t.beam, w.out.name()));
    }
}

/// A roof over the columns `x0..=x1`, `z0..=z1`, its eaves at height `y`:
/// two columns past the walls, on the course over their plate.
pub fn roof(site: &mut Site, t: &Timber, [x0, z0, x1, z1]: [i32; 4], y: i32, plan: Plan) {
    let along_x = match plan {
        Plan::Gable(axis) => axis == "x",
        _ => x1 - x0 >= z1 - z0,
    };
    let sag = if matches!(plan, Plan::Irimoya(_)) { steep } else { sag };
    let half = if along_x { z1 - z0 } else { x1 - x0 } / 2;
    let (mut skirt, mut gable) = (BTreeMap::new(), BTreeMap::new());
    for x in x0..=x1 {
        for z in z0..=z1 {
            // How far from the ends of the ridge, and from the eaves.
            let (a, b) = ((x - x0).min(x1 - x), (z - z0).min(z1 - z));
            let (a, b) = if along_x { (a, b) } else { (b, a) };
            // The corners of a hipped roof turn up a little.
            let lift = [3, 2, 2, 1, 1].get(a.max(b) as usize).copied().unwrap_or(0);
            let hip = sag(a.min(b)) + lift;
            match plan {
                Plan::Skirt([ax, az, bx, bz]) if (ax..=bx).contains(&x) && (az..=bz).contains(&z) => (),
                Plan::Skirt(_) => _ = skirt.insert([x, z], hip),
                // (A gabled one lifts at its ends.)
                Plan::Gable(_) => _ = gable.insert([x, z], sag(b) + i32::from(a == 0)),
                Plan::Irimoya(n) => {
                    if a <= n || b <= n {
                        skirt.insert([x, z], hip);
                    }
                    if a >= n && b >= n {
                        gable.insert([x, z], sag(b) + i32::from(a == n && b > n));
                    }
                    if a == n + 1 {
                        // The gable's face, a column behind its roof's edge:
                        // it stands in the roof, on the plate of the wall.
                        // (Nothing of it under the eaves, past the walls.)
                        for u in if b <= 2 { 0 } else { -1 }..(sag(b) - 1) / 4 {
                            site.put([x, y + u, z], if (half - b) % 2 == 0 { format!("{}[axis=y]", t.log) } else { t.plaster.into() });
                        }
                    }
                }
            }
        }
    }
    tiled(site, &t.tiles, y, &skirt);
    tiled(site, &t.tiles, y, &gable);
    // The ridge: a course of tiles over the last ones, narrower at its ends.
    if !matches!(plan, Plan::Skirt(_)) {
        let from = if let Plan::Irimoya(n) = plan { n } else { 0 };
        let (lo, hi) = if along_x { (x0 + from, x1 - from) } else { (z0 + from, z1 - from) };
        for k in lo..=hi {
            let [x, z] = if along_x { [k, z0 + half] } else { [x0 + half, k] };
            // Its ends sweep up.
            let end = (k - lo).min(hi - k);
            let h = sag(half) + 2 + (2 - end).max(0);
            let (below, u) = ((sag(half) - 1) / 4, (h - 1) / 4);
            for v in below..u {
                site.put([x, y + v, z], t.tiles.whole);
            }
            site.put([x, y + u, z], quarters(&t.tiles, h - 4 * u));
        }
    }
}

/// What fills a bay between two posts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fill {
    /// Paper screens that slide.
    Shoji,
    /// White plaster over a foot of boards.
    Plaster,
    /// A lattice of close bars, paper behind it.
    Lattice,
    /// Boards from top to bottom.
    Boards,
    /// Open, a cloth over it.
    Door,
    /// Slats of dark wood before a paper window, plaster under it.
    Slats,
    /// Plaster with narrow upright slits.
    Slits,
}

/// A wall of posts and what is between them: its foot at `y`, `rows` high,
/// then the plate. A lamp stands in the room, so that its paper glows. The
/// wall across is `across` blocks behind it.
#[allow(clippy::too_many_arguments)]
pub fn frame(site: &mut Site, t: &Timber, w: &Wall, y: i32, rows: i32, lit: bool, across: i32, fill: &dyn Fn(i32) -> Fill) {
    framed(site, t, w, y, rows, lit, BAY, fill, &|_| across > 4);
}

/// The same, `pitch` blocks from a post to the next. (The room behind is
/// closed by a screen only on the style's own bay, and in the bays `deep`
/// enough for one: elsewhere it would stand outside the wall across.)
#[allow(clippy::too_many_arguments)]
pub fn framed(site: &mut Site, t: &Timber, w: &Wall, y: i32, rows: i32, lit: bool, pitch: i32, fill: &dyn Fn(i32) -> Fill, deep: &dyn Fn(i32) -> bool) {
    let hall = lit && pitch == BAY;
    let out = w.out.name();
    // Some houses are asleep, some have a light in most of their rooms.
    let awake = [0.0, 0.3, 0.55, 0.9][(site.chance(w.at(0, 0, 0), 307) * 4.0) as usize % 4];
    for i in 0..w.width {
        let bay = (i.min(w.width - 2)) / pitch;
        let post = i % pitch == 0 || i == w.width - 1;
        // Behind a post, what is on the side of it that has more to show.
        let f = fill(bay);
        // One screen in some bays is slid open on the lit room.
        let open = lit && !post && f == Fill::Shoji && i % pitch == 1 && site.chance(w.at(i, y, 0), 305) < 0.3;
        for r in 0..rows {
            let p = w.at(i, y + r, 0);
            let panel = (r < rows - 1).then_some(f);
            let s = match panel {
                None => t.plaster.to_owned(),
                Some(Fill::Shoji) if open => String::new(),
                Some(Fill::Shoji) => if r < 2 { "shoji".into() } else { "vertical_shoji".into() },
                Some(Fill::Lattice) if post => t.boards.into(),
                Some(Fill::Lattice) => format!("lattice_window_panel_vertical_slab[facing={out},layer=1,waterlogged=false]"),
                Some(Fill::Plaster) if r == 0 && rows > 3 => t.boards.into(),
                Some(Fill::Boards) => t.boards.into(),
                Some(Fill::Slats) if !post && (r > 0 || rows < 4) => format!("horizontal_spruce_wood_railing[facing={},half=bottom,open=true,powered=false,waterlogged=false]", w.out.back().name()),
                Some(Fill::Slits) if !post && (r > 0 || rows < 3) => format!("{}_arrowslit[facing={out},waterlogged=false]", t.plaster),
                Some(Fill::Door) => if post { t.boards.into() } else { String::new() },
                _ => t.plaster.into(),
            };
            site.put(p, s);
            let back = w.at(i, y + r, -1);
            match panel {
                // (Its neighbours' walls stand behind its ends.)
                _ if i == 0 || i == w.width - 1 => (),
                // Paper behind the bars, aglow where someone is in.
                Some(Fill::Lattice | Fill::Slats | Fill::Slits) => {
                    let glow = lit && !post && r > 0 && site.chance(w.at(bay * 5, y, 0), 306) < awake;
                    site.put(back, if glow { "minecraft:glowstone" } else { "shoji" });
                }
                Some(Fill::Door) if !post => {
                    // A step inside, the shop's screens; its cloth hangs from
                    // the rail.
                    site.put(back, "");
                    site.put(w.at(i, y + r, -2), "shoji");
                    if r == rows - 2 {
                        site.put(p, super::house::rail(t.cloth, w));
                    }
                }
                _ => (),
            }
            if post {
                site.put(w.at(i, y + r, 1), format!("{}_vertical[facing={out},toggle=1]", t.beam));
            }
        }
        // The rail over the openings, and the plate.
        site.put(w.at(i, y + rows - 1, 1), format!("{}_quarter_slab[facing={out},layer=1,type=bottom,waterlogged=false]", t.beam));
        site.put(w.at(i, y + rows, 0), format!("{}[axis={}]", t.log, w.along().axis()));
        if hall && i % BAY == 1 && i < w.width - 1 {
            // Lamps hang in the room from beams let into the plate, and a
            // screen stands behind them.
            for d in 1..=2 {
                site.put(w.at(i, y + rows, -d), format!("{}[axis={}]", t.log, w.out.axis()));
            }
            site.put(w.at(i, y + rows - 1, -2), "yellow_paper_lantern[light=1,waterlogged=false]");
        }
        if hall && deep(bay) && i > 0 && i < w.width - 1 {
            for r in 0..rows {
                site.fill(w.at(i, y + r, -4), if (i + r) % 7 == 0 { t.boards } else { t.plaster });
            }
        }
    }
}

/// From wall `w` of a rectangle to the one across.
fn thick([x0, z0, x1, z1]: [i32; 4], w: &Wall) -> i32 {
    if w.along().axis() == "x" { z1 - z0 } else { x1 - x0 }
}

/// The four walls of a box, each seen from outside.
pub fn walls([x0, z0, x1, z1]: [i32; 4]) -> [Wall; 4] {
    [
        Wall { left: [x0, z1], out: Dir::South, width: x1 - x0 + 1 },
        Wall { left: [x1, z1], out: Dir::East, width: z1 - z0 + 1 },
        Wall { left: [x1, z0], out: Dir::North, width: x1 - x0 + 1 },
        Wall { left: [x0, z0], out: Dir::West, width: z1 - z0 + 1 },
    ]
}

pub fn grown([x0, z0, x1, z1]: [i32; 4], by: i32) -> [i32; 4] {
    [x0 - by, z0 - by, x1 + by, z1 + by]
}

/// A house of some rank in its garden: rooms round which a veranda runs, on
/// a floor raised over stones, and a second storey set back in its roof.
/// `x`, `z`: its rooms' north-west corner; `bays`: how many each way.
pub struct Yashiki {
    pub corner: [i32; 2],
    pub bays: [i32; 2],
    pub ground: i32,
    pub timber: Timber,
    pub lit: bool,
    /// The side of its steps.
    pub front: Dir,
    /// Whole storeys under the one in its roof, past the first.
    pub more: i32,
}

impl Yashiki {
    pub fn rooms(&self) -> [i32; 4] {
        let [x, z] = self.corner;
        [x, z, x + self.bays[0] * BAY, z + self.bays[1] * BAY]
    }

    pub fn build(&self, site: &mut Site) {
        let t = &self.timber;
        let rooms = self.rooms();
        let floor = self.ground + 1;
        let deck = grown(rooms, 2);
        // The floor, on its stones, dark beneath.
        for x in deck[0]..=deck[2] {
            for z in deck[1]..=deck[3] {
                let edge = x == deck[0] || x == deck[2] || z == deck[1] || z == deck[3];
                site.put([x, floor, z], format!("{}s", t.planks));
                if !edge {
                    site.put([x, floor - 1, z], if (x + z) % 2 == 0 { t.stone } else { "minecraft:black_concrete" });
                }
            }
        }
        for w in walls(deck) {
            for i in 0..w.width {
                // (Over every other post of the rooms, and at the corners.)
                let post = i == 0 || i == w.width - 1 || (i - 2) % (2 * BAY) == 0 && i > 2 && i < w.width - 3;
                site.put(w.at(i, floor, 1), format!("{}_quarter_slab[facing={},layer=1,type=top,waterlogged=false]", t.beam, w.out.name()));
                if post {
                    site.put(w.at(i, floor - 1, 0), format!("{}_pillar[down=true,layer=2,waterlogged=false]", t.beam));
                    for r in 1..=3 {
                        site.put(w.at(i, floor + r, 0), format!("{}_pillar[down=false,layer=1,waterlogged=false]", t.beam));
                    }
                }
                site.put(w.at(i, floor + 4, 0), format!("{}[axis={}]", t.log, w.along().axis()));
                // Paper lanterns under the eaves, between the posts: they
                // light the screens from the veranda.
                if self.lit && !post && (i - 2) % (2 * BAY) == BAY {
                    site.put(w.at(i, floor + 3, 0), "round_bronze_lantern[facing=south,light=1,toggle=3,waterlogged=false]");
                }
            }
        }
        // The rooms.
        for w in walls(rooms) {
            let seed = w.out as i32;
            let level = Site { seed: site.seed, ..Site::default() };
            frame(site, t, &w, floor + 1, 4, self.lit, thick(rooms, &w), &|bay| {
                let c = level.chance([bay, seed, 0], 300);
                match w.out {
                    // (Its way in, over the steps.)
                    o if o == self.front && bay == (w.width - 1) / BAY / 2 => Fill::Door,
                    o if o == self.front => Fill::Shoji,
                    o if o != self.front.back() => if c < 0.55 { Fill::Shoji } else { Fill::Plaster },
                    _ => if c < 0.3 { Fill::Lattice } else { Fill::Plaster },
                }
            });
        }
        // The storey above, and the two roofs.
        // (With a whole storey more, as large as the rooms under it.)
        let up = if self.more > 0 { rooms } else { grown(rooms, -BAY) };
        let e = floor + 5;
        for w in walls(deck) {
            brackets(site, t, &w, e - 1, &|i| (i - 2) % (2 * BAY) == 0 && i > 2 && i < w.width - 3);
        }
        roof(site, t, grown(deck, 2), e, Plan::Skirt(up));
        let foot = e + risen(6);
        for w in walls(up) {
            for i in 0..w.width {
                for y in e..foot {
                    site.put(w.at(i, y, 0), t.plaster);
                }
            }
            let front = w.out == self.front;
            let last = foot + 5 * (self.more - 1).max(0);
            for y in (foot..last).step_by(5) {
                frame(site, t, &w, y, 4, self.lit, thick(up, &w), &|bay| if bay % 2 == 0 { Fill::Slats } else { Fill::Plaster });
            }
            frame(site, t, &w, last, 3, self.lit, thick(up, &w), &|bay| if front && bay % 2 == 1 { Fill::Shoji } else if front { Fill::Slats } else if bay % 2 == 1 { Fill::Lattice } else { Fill::Plaster });
            brackets(site, t, &w, last + 3, &|i| i % BAY == 0);
        }
        roof(site, t, grown(up, 2), foot + 5 * (self.more - 1).max(0) + 4, Plan::Irimoya(3));
        // Steps up to the veranda, a stone to leave one's shoes on.
        let w = walls(deck).into_iter().find(|w| w.out == self.front).unwrap();
        for i in w.width / 2 - 1..=w.width / 2 + 1 {
            for d in 1..=2 {
                site.put(w.at(i, self.ground, d), "dirty_dark_gray_limestone_cobbles");
            }
            site.put(w.at(i, self.ground, 3), "dirty_dark_gray_limestone_cobble_slab[layers=4,type=bottom]");
        }
        // Nothing across the room behind the way in.
        let w = walls(rooms).into_iter().find(|w| w.out == self.front).unwrap();
        let bay = (w.width - 1) / BAY / 2;
        for i in bay * BAY + 1..(bay + 1) * BAY {
            for (y, d) in (1..=3).flat_map(|y| (2..5).map(move |d| (y, d))) {
                site.put(w.at(i, floor + y, -d), "");
            }
        }
    }
}

/// The rafters' feet and a lamp under the eaves are what one sees from
/// below: a lamp hung at `p`.
pub fn lamp(site: &mut Site, p: [i32; 3]) {
    site.put(p, "small_red_paper_lantern[light=1,waterlogged=false]");
}

/// A town house, narrow and deep, wall to wall with its neighbours: a shop
/// behind lattice, a pent roof over it, a low storey under the roof, or the
/// roof's eaves right over the shop.
pub struct Machiya {
    /// In a row of houses, not a part of a larger one.
    pub row: bool,
    /// Its front.
    pub front: Wall,
    pub deep: i32,
    pub ground: i32,
    /// The upper storey's rows, 0 without one, and how far back it stands.
    pub upper: i32,
    pub back: i32,
    pub timber: Timber,
    /// Its door at the right.
    pub right: bool,
    pub lit: bool,
    /// Whole storeys over the upper one.
    pub more: i32,
    /// One walks in: no screen across the shop, behind its door.
    pub open: bool,
    /// Its other sides that stand free, not against a neighbour.
    pub sides: Vec<Dir>,
}

impl Machiya {
    pub fn build(&self, site: &mut Site) {
        let (t, w, g) = (&self.timber, &self.front, self.ground);
        let last = (w.width - 2) / BAY;
        let out = w.out.name();
        let key = w.at(0, 0, 0);
        let level = Site { seed: site.seed, ..Site::default() };
        let c = |k: u64| level.chance(key, k);
        let (kind, high, back) = (c(310), c(311), if self.upper > 0 { self.back } else { 0 });
        // Where the roof's eaves rest.
        let e = if self.upper > 0 { g + 6 + self.upper + 5 * self.more } else { g + 5 };
        let across = self.deep - back + 4;
        // Its body, dark inside, on a course of stone; its party walls go up
        // to the tiles.
        // Its ends show their frame: posts, and a beam at each floor; or are
        // boarded up to the storey.
        let clad = if c(315) < 0.35 { e } else { g + 5 };
        let framed = |y: i32, d: i32, top: i32| {
            let beam = y >= g + 5 && (y - g) % 5 == 0 && self.upper > 0 || y == e - 1 && self.upper == 0;
            let post = d == 0 || d == 1 - self.deep || d % BAY == 0;
            if y < g + 2 || (y < clad || y < e && matches!((y - g) % 5, 1 | 2)) && !post { t.boards.to_owned() } else if beam && y < top { format!("{}[axis={}]", t.log, w.out.axis()) } else if post { format!("{}[axis=y]", t.log) } else { t.plaster.to_owned() }
        };
        let behind = |y: i32, i: i32| {
            if i % BAY == 0 || i == w.width - 1 { format!("{}[axis=y]", t.log) } else if y < clad { t.boards.to_owned() } else if (y - g) % 5 == 0 { format!("{}[axis={}]", t.log, w.along().axis()) } else { t.plaster.to_owned() }
        };
        for i in 0..w.width {
            let side = i == 0 || i == w.width - 1;
            for d in 1 - self.deep..=0 {
                site.put(w.at(i, g - 1, d), t.stone);
                let k = (2 - back - d).min(across - 1 - (2 - back - d));
                let top = if d > -back { g + 5 } else if side { e + sag(k) / 4 } else { e };
                if side || d == 1 - self.deep {
                    for y in g..top {
                        let of = if side { framed(y, d, top) } else { behind(y, i) };
                        site.put(w.at(i, y, d), of);
                    }
                } else if d < 0 {
                    for k in 0..=self.more {
                        site.put(w.at(i, g + 4 + 5 * k, d), format!("{}s", t.planks));
                    }
                }
            }
        }
        let door = if self.right { last } else { 0 };
        frame(site, t, w, g, 4, self.lit, self.deep - 1, &|bay| if bay.min(last) == door { Fill::Door } else if kind < 0.3 && bay % 2 == 1 { Fill::Shoji } else if kind > 0.75 { Fill::Slats } else { Fill::Lattice });
        // The storey over it: slits in its plaster, or a window of slats or
        // two between plaster.
        if self.upper > 0 {
            let up = Wall { left: { let p = w.at(0, 0, -back); [p[0], p[2]] }, ..*w };
            frame(site, t, &up, g + 5, self.upper, self.lit, self.deep - 1 - back, &|bay| match bay.min(last) {
                _ if self.upper < 3 => Fill::Slits,
                b if high < 0.3 => if b % 2 == 0 { Fill::Slats } else { Fill::Plaster },
                b if b == last / 2 => if high < 0.6 { Fill::Shoji } else { Fill::Slats },
                _ => Fill::Plaster,
            });
            for k in 1..=self.more {
                frame(site, t, &up, g + 5 + 5 * k, 4, self.lit, self.deep - 1 - back, &|bay| if (bay + k) % 2 == 0 { Fill::Slats } else { Fill::Plaster });
            }
            // The pent roof, on brackets.
            let mut pent = BTreeMap::new();
            for i in 0..w.width {
                for d in 1 - back..=2 {
                    let p = w.at(i, 0, d);
                    pent.insert([p[0], p[2]], 1 + 2 * (2 - d));
                }
                if i % BAY == 0 || i == w.width - 1 {
                    site.put(w.at(i, g + 3, 1), format!("{}_vertical[facing={out},toggle=2]", t.beam));
                }
            }
            tiled(site, &t.tiles, g + 4, &pent);
            // The house's sign stands on it.
            if c(314) < 0.45 && back == 0 {
                let at = if self.right { 1 } else { w.width - 4 };
                for i in at..at + 3 {
                    site.put(w.at(i, g + 5, 1), format!("{}_vertical_slab[extension_toggle=false,facing={},layer=1,waterlogged=false]", t.planks, w.out.name()));
                }
            }
        }
        // (Its corner posts stand whole, whatever the bays were filled with.)
        for i in [0, w.width - 1] {
            for y in g + 2..e {
                if back == 0 && site.blocks.get(&w.at(i, y, 0)).is_some_and(|s| s.contains("plaster") && !s.contains('[')) {
                    site.put(w.at(i, y, 0), format!("{}[axis=y]", t.log));
                }
            }
        }
        // Along the front, under the eaves, a purlin on the ends of the arms:
        // what hangs before the shop hangs from it.
        let y = g + if self.upper > 0 { 3 } else { 4 };
        for i in 0..w.width {
            let post = i % BAY == 0 || i == w.width - 1;
            let (kind, facing) = if post { (3, w.out.right()) } else { (1, w.along()) };
            site.put(w.at(i, y, 2), format!("{}_horizontal[activated={kind},facing={},type=top]", t.beam, facing.name()));
        }
        // The roof.
        let (a, b) = (w.at(0, 0, 2 - back), w.at(w.width - 1, 0, -self.deep - 1));
        roof(site, t, [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])], e, Plan::Gable(w.along().axis()));
        let up = Wall { left: { let p = w.at(0, 0, -back); [p[0], p[2]] }, ..*w };
        let rear = Wall { left: { let p = w.at(w.width - 1, 0, 1 - self.deep); [p[0], p[2]] }, out: w.out.back(), width: w.width };
        for w in [up, rear] {
            for i in 0..w.width {
                site.put(w.at(i, e - 1, 0), format!("{}[axis={}]", t.log, w.along().axis()));
            }
            brackets(site, t, &w, e - 1, &|i| i % BAY == 0);
        }
        // What stands free has windows over a small roof of its own, boards
        // under it.
        for w in self.sides.iter().filter(|_| self.upper > 0).map(|&d| {
            let (l, s) = (self.front.at(0, 0, 1 - self.deep), self.front.at(self.front.width - 1, 0, 0));
            side([l[0].min(s[0]), l[2].min(s[2]), l[0].max(s[0]), l[2].max(s[2])], d)
        }) {
            let mid = (w.width - 1) / BAY / 2;
            for k in 0..=self.more {
                let rows = if k == 0 && self.more == 0 { self.upper } else { 4 };
                frame(site, t, &w, g + 5 + 5 * k, rows, self.lit, self.front.width - 1, &|bay| if rows > 2 && (bay + k - mid) % 2 == 0 && c(316 + bay as u64) < 0.8 { Fill::Slats } else if clad == e { Fill::Boards } else { Fill::Plaster });
            }
            let pent = (0..w.width).map(|i| { let p = w.at(i, 0, 1); ([p[0], p[2]], 2) }).collect();
            tiled(site, &t.tiles, g + 4, &pent);
        }
        // A fire wall that stands out between two houses.
        if self.row && c(312) < 0.35 && self.sides.is_empty() && self.upper > 0 && back == 0 {
            for y in g + 5..e {
                site.put(w.at(0, y, 1), if y == e - 1 { t.boards } else { t.plaster });
            }
        }
        if self.open {
            for i in door * BAY + 1..(door * BAY + BAY).min(w.width - 1) {
                for (y, d) in (g..g + 3).flat_map(|y| (2..5).map(move |d| (y, -d))) {
                    site.put(w.at(i, y, d), "");
                }
            }
        }
        // Lamps by the door, and what stands before the shop.
        let at = if self.right { w.width - 5 } else { 4 };
        if self.lit && at > 0 && at < w.width {
            site.put(w.at(at, y - 1, 2), "round_bronze_lantern[facing=south,light=1,toggle=4,waterlogged=false]");
        }
        // Red paper lanterns in a row along the shops that keep open late,
        // each from the end of a beam.
        if self.lit && c(314) < 0.6 {
            for i in (2..w.width - 1).step_by(BAY as usize).filter(|i| (i - at).abs() > 1) {
                if !site.blocks.contains_key(&w.at(i, y - 1, 2)) {
                    for d in 1..=2 {
                        site.put(w.at(i, y, d), format!("{}[axis={}]", t.log, w.out.axis()));
                    }
                    lamp(site, w.at(i, y - 1, 2));
                }
            }
        }
        let i = if self.right { 1 } else { w.width - 2 };
        match (c(313) * 6.0) as i32 {
            0 => {
                site.fill(w.at(i, g, 1), "tall_barrel[half=lower,open=false]");
                site.fill(w.at(i, g + 1, 1), "large_wooden_bucket[facing=south,offset_toggle=false,toggle=1]");
            }
            1 => site.fill(w.at(i, g, 1), format!("wooden_washing_tub[facing={out},level=3,offset_toggle=false]")),
            2 => site.fill(w.at(i, g, 1), format!("small_bench[facing={out},offset_toggle=false,shape=one]")),
            3 => {
                site.fill(w.at(i, g, 1), "clay_pot");
                site.fill(w.at(i, g + 1, 1), "minecraft:fern");
            }
            4 => site.fill(w.at(i, g, 1), "full_barrel_of_fish"),
            _ => (),
        }
    }
}

/// A garden's wall: plaster on a stone foot, a small roof of tiles along it.
pub fn garden_wall(site: &mut Site, t: &Timber, w: &Wall, y: i32, high: i32) {
    let slab = format!("{}[layer=2,type=bottom,waterlogged=false]", t.tiles.layers);
    for i in 0..w.width {
        for u in 0..high {
            site.put(w.at(i, y + u, 0), if u == 0 { t.stone.to_owned() } else if i % (2 * BAY) == 0 { format!("{}[axis=y]", t.log) } else { t.plaster.to_owned() });
        }
        for d in [-1, 1] {
            site.fill(w.at(i, y + high, d), &slab);
        }
        site.put(w.at(i, y + high, 0), t.tiles.whole);
        site.put(w.at(i, y + high + 1, 0), &slab);
    }
}

/// A roofed gate, `wide` between its posts, from column `i` of a wall.
pub fn gate(site: &mut Site, t: &Timber, w: &Wall, i: i32, y: i32, wide: i32) {
    for a in 0..wide + 2 {
        let post = a == 0 || a == wide + 1;
        for u in 0..5 {
            for d in -1..=1 {
                site.put(w.at(i + a, y + u, d), "");
            }
            if post {
                site.put(w.at(i + a, y + u, 0), format!("{}[axis=y]", t.log));
                site.put(w.at(i + a, y + u, -1), format!("{}_pillar[down=false,layer=1,waterlogged=false]", t.beam));
            }
        }
        site.put(w.at(i + a, y + 4, 0), format!("{}[axis={}]", t.log, w.along().axis()));
        site.put(w.at(i + a, y, 0), if post { t.stone } else { "" });
    }
    let (a, b) = (w.at(i - 1, 0, 2), w.at(i + wide + 2, 0, -2));
    roof(site, t, [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])], y + 5, Plan::Gable(w.along().axis()));
    brackets(site, t, w, y + 4, &|k| k == i || k == i + wide + 1);
    lamp(site, w.at(i + wide / 2 + 1, y + 3, 0));
}

/// A stone lantern.
pub fn toro(site: &mut Site, [x, y, z]: [i32; 3]) {
    for (u, s) in ["andesite_capital[facing=flat,type=bottom,waterlogged=false]", "andesite_pillar[layer=1,waterlogged=false]", "big_lantern[light=1,offset_toggle=false,waterlogged=false]"].into_iter().enumerate() {
        site.put([x, y + u as i32, z], s);
    }
}

/// An old pine as gardeners train it: its trunk leans one way and back, its
/// needles lie in flat clouds with air between them.
pub fn pine(site: &mut Site, [x, y, z]: [i32; 3], high: i32) {
    let turn = site.chance([x, y, z], 320) * std::f64::consts::TAU;
    let at = |u: i32| {
        let s = u as f64 / high as f64;
        let bow = (s * std::f64::consts::PI * 1.6).sin() * high as f64 * 0.2;
        [x + (bow * turn.cos()).round() as i32, y + u, z + (bow * turn.sin()).round() as i32]
    };
    for u in -1..high {
        site.put(at(u), "pine_log_bark[axis=y]");
        // (A step sideways keeps hold of the wood under it.)
        if u > 0 && at(u)[0] != at(u - 1)[0] && at(u)[2] != at(u - 1)[2] {
            site.put([at(u)[0], y + u, at(u - 1)[2]], "pine_log_bark[axis=y]");
        }
    }
    let mut limbs = std::collections::BTreeSet::new();
    let clouds = 2 + high / 3;
    for n in 0..clouds {
        let u = high * 2 / 5 + n * (high * 3 / 5) / (clouds - 1);
        let a = turn + 1.2 + n as f64 * 2.5;
        let from = at(u.min(high - 1));
        let far = if n == clouds - 1 { 0.0 } else { (clouds - n) as f64 * 0.9 + 1.5 };
        // The limb, a block at a time along one axis or the other.
        let to = [from[0] + (far * a.cos()).round() as i32, from[2] + (far * a.sin()).round() as i32];
        let mut p = [from[0], from[2]];
        while p != to {
            let (dx, dz) = (to[0] - p[0], to[1] - p[1]);
            if dx.abs() >= dz.abs() { p[0] += dx.signum() } else { p[1] += dz.signum() }
            limbs.insert([p[0], y + u, p[1]]);
        }
        let (long, wide) = (3.4 - n as f64 * 0.8 / clouds as f64, 2.4);
        for dx in -4..=4i32 {
            for dz in -4..=4i32 {
                let (p, q) = (dx as f64 * a.cos() + dz as f64 * a.sin(), dz as f64 * a.cos() - dx as f64 * a.sin());
                let c = [to[0] + dx, y + u + 1, to[1] + dz];
                let f = ((p / long).powi(2) + (q / wide).powi(2)).sqrt() + site.chance(c, 322) * 0.2;
                if f < 1.05 {
                    site.fill(c, "minecraft:spruce_leaves[distance=1,persistent=true,waterlogged=false]");
                }
                if f < 0.5 {
                    site.fill([c[0], c[1] + 1, c[2]], "minecraft:spruce_leaves[distance=1,persistent=true,waterlogged=false]");
                }
            }
        }
    }
    let wood: Vec<[i32; 3]> = limbs.iter().copied().collect();
    for p in wood {
        let joins = |site: &Site, d: [i32; 3]| {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            limbs.contains(&q) || site.blocks.get(&q).is_some_and(|s| s.contains("pine_log_bark"))
        };
        let [e, n, s, w] = [[1, 0, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0]].map(|d| joins(site, d));
        site.fill(p, format!("pine_log_large_branch[east={e},north={n},south={s},up=true,waterlogged=false,west={w}]"));
    }
}

/// A rock half in the ground, its back rounded: `r` across, `high` over it.
pub fn rock(site: &mut Site, [x, y, z]: [i32; 3], [rx, rz]: [f64; 2], high: f64) {
    let n = rx.max(rz).ceil() as i32 + 1;
    let lean = site.chance([x, y, z], 323) - 0.5;
    for dx in -n..=n {
        for dz in -n..=n {
            let far = (dx as f64 / rx).powi(2) + (dz as f64 / rz).powi(2);
            if far >= 1.0 {
                continue;
            }
            let h = (high * (1.0 - far).sqrt() * (1.0 + lean * dx as f64 / rx) * 8.0).round() as i32;
            for u in 0..=h.max(1) / 8 {
                let layers = (h - 8 * u).min(8);
                if layers == 8 {
                    site.fill([x + dx, y + u, z + dz], "mossy_blue_schist");
                } else if layers > 0 {
                    site.fill([x + dx, y + u, z + dz], format!("mossy_blue_schist_slab[layers={layers},type=bottom,waterlogged=false]"));
                }
            }
        }
    }
}

/// A well: a ring of stone, a roof on two posts, a bucket.
pub fn well(site: &mut Site, t: &Timber, [x, y, z]: [i32; 3]) {
    for dx in -1..=1 {
        for dz in -1..=1 {
            let rim = dx != 0 || dz != 0;
            site.put([x + dx, y, z + dz], if rim { t.stone } else { "minecraft:water[level=0]" });
            site.put([x + dx, y - 1, z + dz], t.stone);
        }
    }
    for dx in [-1, 1] {
        for u in 1..=3 {
            site.put([x + dx, y + u, z], format!("{}_pillar[down=false,layer=1,waterlogged=false]", t.beam));
        }
    }
    for dx in -1..=1 {
        site.put([x + dx, y + 4, z], format!("{}[axis=x]", t.log));
    }
    site.put([x, y + 1, z + 1], "empty_bucket");
    roof(site, t, [x - 2, z - 2, x + 2, z + 2], y + 5, Plan::Gable("x"));
}

/// A small shrine by the way, `w` its lot's front: a gate of two posts and
/// two beams, a lantern each side, a little house on stones.
pub fn shrine(site: &mut Site, t: &Timber, w: &Wall, y: i32) {
    let m = w.width / 2;
    let red = "weathered_red_painted_plank";
    for i in [m - 2, m + 2] {
        for u in 0..5 {
            site.put(w.at(i, y + u, -1), format!("{red}_pillar[layer=3,waterlogged=false]"));
        }
        toro(site, w.at(i + (i - m).signum(), y, -4));
    }
    for i in m - 3..=m + 3 {
        // The tie beam, then the lintel, its ends lifted.
        let end = (i - m).abs() == 3;
        // (They go half a block past the posts.)
        let side = if i < m { w.along().back() } else { w.along() };
        for u in [3, 5] {
            site.put(w.at(i, y + u, -1), if end { format!("{red}_vertical_slab[extension_toggle=false,facing={},layer=3,waterlogged=false]", side.name()) } else { format!("{red}s") });
        }
        site.put(w.at(i, y + 6, -1), format!("{}[layer={},type=bottom,waterlogged=false]", t.tiles.layers, if end { 2 } else { 1 }));
    }
    for i in m - 1..=m + 1 {
        for d in -8..=-6 {
            site.put(w.at(i, y, d), t.stone);
            for u in 1..4 {
                let post = i != m && d != -7;
                site.put(w.at(i, y + u, d), if post { format!("{}[axis=y]", t.log) } else if i == m && d == -6 { "lattice_window_panel".into() } else { t.plaster.into() });
            }
        }
        site.put(w.at(i, y, -5), format!("{}_slab[layers=4,type=bottom]", "dirty_dark_gray_limestone_cobble"));
    }
    let (a, b) = (w.at(m - 3, 0, -4), w.at(m + 3, 0, -10));
    roof(site, t, [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])], y + 4, Plan::Irimoya(1));
}

/// A grove of bamboo's stalk at a place: taller toward its middle.
pub fn bamboo(site: &mut Site, [x, y, z]: [i32; 3]) {
    let high = 7 + (site.chance([x, 0, z], 330) * 6.0) as i32;
    for u in 0..high {
        let leaves = if u > high - 3 { "large" } else if u > high / 2 && (u + x) % 2 == 0 { "small" } else { "none" };
        site.fill([x, y + u, z], format!("dark_bamboo[age=1,leaves={leaves},stage=0]"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The steps of a house of rank rise a block at a time, and the bay over
    /// them is open to a man's height.
    #[test]
    fn one_steps_up_into_a_residence() {
        for bays in [[3, 3], [4, 3], [7, 5], [8, 4]] {
            let mut site = Site::default();
            Yashiki { corner: [0, 0], bays, ground: 1, timber: CYPRESS, lit: true, front: Dir::North, more: 0 }.build(&mut site);
            let through = |x: i32, z: i32, y: i32| site.blocks.get(&[x, y, z]).is_none_or(|s| s.contains("curtain") || s.contains("rail"));
            let ways = (1..bays[0] * BAY).filter(|&x| {
                site.blocks.get(&[x, 1, -4]).is_some_and(|s| s.ends_with("cobbles")) && site.blocks.get(&[x, 2, -2]).is_some_and(|s| s.ends_with("planks")) && (-4..=-1).all(|z| (3..5).all(|y| through(x, z, y))) && (0..=2).all(|z| (3..5).all(|y| through(x, z, y)))
            }).count();
            assert!(ways > 0, "{bays:?}");
        }
    }

    /// The beams a room's lamps hang from are let into the plate of its walls,
    /// or into the plaster of the storey on them, at the corners of the roof
    /// too.
    #[test]
    fn the_lamps_of_a_room_hang_from_its_plates() {
        for (bays, timber) in [([3, 3], CYPRESS), ([7, 5], CYPRESS), ([8, 4], CEDAR)] {
            for more in 0..2 {
                let mut site = Site::default();
                Yashiki { corner: [0, 0], bays, ground: 1, timber, lit: true, front: Dir::North, more }.build(&mut site);
                let lamps: Vec<[i32; 3]> = site.blocks.iter().filter(|(_, s)| s.contains("yellow_paper_lantern")).map(|(p, _)| *p).collect();
                assert!(!lamps.is_empty(), "{bays:?}");
                for [x, y, z] in lamps {
                    let mut held = std::collections::BTreeSet::new();
                    let mut next = vec![[x, z]];
                    while let Some([x, z]) = next.pop() {
                        if site.blocks.get(&[x, y + 1, z]).is_some_and(|s| s.contains("[axis=") || s.ends_with(timber.plaster)) && held.insert([x, z]) {
                            next.extend(Dir::ALL.map(|d| [x + d.step()[0], z + d.step()[1]]));
                        }
                    }
                    assert!(held.len() >= 8, "the lamp at {:?} of {bays:?}, {more} storeys more, hangs from {} blocks of wall", [x, y, z], held.len());
                }
            }
        }
    }

    /// Air from outside, a quarter of a block at a time, finds no way under
    /// the tiles but past the eaves.
    #[test]
    fn no_japanese_roof_has_a_hole() {
        for (w, l) in [(7, 9), (8, 8), (12, 7), (15, 22), (22, 15), (30, 17), (17, 17)] {
            for plan in [Plan::Irimoya(1), Plan::Irimoya(3), Plan::Gable("x"), Plan::Gable("z")] {
                if matches!(plan, Plan::Irimoya(n) if w.min(l) < 2 * n + 5) {
                    continue;
                }
                let mut site = Site::default();
                roof(&mut site, &CEDAR, [0, 0, w - 1, l - 1], 0, plan);
                let full = |x: i32, q: i32, z: i32| {
                    // Party walls close a gabled roof's ends.
                    if matches!(plan, Plan::Gable(a) if if a == "x" { x < 0 || x >= w } else { z < 0 || z >= l }) {
                        return q < 200;
                    }
                    site.blocks.get(&[x, q.div_euclid(4), z]).is_some_and(|s| match s.split_once("layer=") {
                        Some((_, n)) => q.rem_euclid(4) < i32::from(n.as_bytes()[0] - b'0'),
                        None => true,
                    })
                };
                let top = 4 * w.max(l);
                let mut seen = std::collections::HashSet::from([[-1, top, -1]]);
                let mut next = vec![[-1, top, -1]];
                while let Some([x, q, z]) = next.pop() {
                    for [a, b, c] in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                        let p = [x + a, q + b, z + c];
                        if (-1..=w).contains(&p[0]) && (-1..=l).contains(&p[2]) && (0..=top).contains(&p[1]) && !full(p[0], p[1], p[2]) && seen.insert(p) {
                            next.push(p);
                        }
                    }
                }
                for x in 0..w {
                    for z in 0..l {
                        assert!(!seen.contains(&[x, 0, z]), "{w} x {l}, {plan:?}: open at {x}, {z}");
                    }
                }
            }
        }
    }
}
