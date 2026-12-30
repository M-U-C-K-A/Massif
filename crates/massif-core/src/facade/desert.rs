//! The desert style: closed houses of mud round a patio. Blind walls to the
//! lane, thick at their foot, few openings and those high; flat roofs with
//! parapets, each part of a house at a height of its own, so that its roofs
//! are terraces for the rooms beside them; an entrance that never looks into
//! the patio. The plan comes first (rooms round a court, by the lot's size
//! and the owner's means), then the mass, then what is hung on its faces
//! where there is room for it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{Dir, Site, Wall};

/// From a floor to the next.
pub const STOREY: i32 = 5;

/// What a house is plastered with.
#[derive(Clone, Copy, Debug)]
pub struct Earth {
    pub wall: &'static str,
    /// The same, mended or washed by the rain.
    pub worn: &'static str,
    /// The bricks or stones that show where the plaster has gone at the foot.
    pub foot: &'static str,
    /// The nearest plaster that has pointed arches.
    pub arch: &'static str,
    /// The band painted round openings.
    pub lime: &'static str,
    pub roof: &'static str,
}

pub const SAND: Earth = Earth { wall: "tan_stucco", worn: "tan_stucco", foot: "small_brown_sandstone_brick", arch: "tan_stucco", lime: "off_white_stucco", roof: "dusty_yellow_dirt" };
pub const BROWN: Earth = Earth { wall: "brown_plaster", worn: "brown_plaster", foot: "mud_brick", arch: "brown_plaster", lime: "stained_white_stucco", roof: "medium_yellow_dirt" };
pub const RED: Earth = Earth { wall: "clay_mud_wall", worn: "clay_mud_wall", foot: "brown_sandstone_cobble", arch: "clay_mud_wall", lime: "stained_white_stucco", roof: "medium_yellow_dirt" };
pub const MUD: Earth = Earth { wall: "medium_yellow_dirt", worn: "dusty_yellow_dirt", foot: "mud_brick", arch: "tan_stucco", lime: "off_white_stucco", roof: "dusty_yellow_dirt" };
pub const OCHRE: Earth = Earth { wall: "yellow_plaster", worn: "worn_yellow_plaster_on_brick", foot: "tan_sandstone_cobble", arch: "yellow_plaster", lime: "off_white_stucco", roof: "fine_yellow_dirt" };

pub const WHITE: Earth = Earth { wall: "off_white_stucco", worn: "stained_white_stucco", foot: "tan_sandstone_cobble", arch: "off_white_stucco", lime: "tan_stucco", roof: "dusty_yellow_dirt" };
pub const ROSE: Earth = Earth { wall: "peach_plaster", worn: "peach_plaster", foot: "brown_sandstone_cobble", arch: "peach_plaster", lime: "off_white_stucco", roof: "medium_yellow_dirt" };
pub const SIENNA: Earth = Earth { wall: "light_sienna_stucco", worn: "light_sienna_stucco", foot: "mud_brick", arch: "light_sienna_stucco", lime: "off_white_stucco", roof: "fine_yellow_dirt" };

/// The earths of a place: most houses of the ground they stand on, some
/// limed white, washed with ochre or with rose.
pub fn earth(c: f64) -> Earth {
    match c {
        c if c < 0.26 => BROWN,
        c if c < 0.36 => SAND,
        c if c < 0.5 => MUD,
        c if c < 0.66 => RED,
        c if c < 0.76 => OCHRE,
        c if c < 0.9 => WHITE,
        c if c < 0.96 => ROSE,
        _ => SIENNA,
    }
}

/// Dark, tarred wood: what those who can pay have brought from far.
pub const DARK: &str = "tarred_spruce_wood_beam";
/// Boards of the same tone.
pub const BOARD: &str = "rustic_spruce_wood_plank";
pub const BEAM: &str = "palm_wood_beam";

/// `n` eighths of a block of a family, from its foot (`bottom`) or from its
/// top: the mod's plasters come in quarters, its sands in layers.
pub fn slab(family: &str, n: i32, from: &str) -> String {
    if family.ends_with("_sand") {
        format!("{family}_layer[layers={n},waterlogged=false]")
    } else if ["stucco", "plaster", "clay_mud", "beam", "palm_log", "plank"].iter().any(|k| family.contains(k)) {
        format!("{family}_slab[layer={},type={from},waterlogged=false]", match n { ..=1 => 1, 2..=3 => 2, 4..=5 => 3, _ => 4 })
    } else {
        format!("{family}_slab[layers={n},type={from},waterlogged=false]")
    }
}

/// Whether a block is a whole one of a wall.
pub fn walled(s: &str) -> bool {
    !s.contains('[') && ["stucco", "plaster", "clay_mud", "dirt", "brick", "cobble"].iter().any(|k| s.contains(k))
}

/// A sheet `layer` quarters thick against the wall behind it.
pub fn sheet(family: &str, out: Dir, layer: i32) -> String {
    format!("{family}_vertical_slab[facing={},layer={layer},waterlogged=false]", out.name())
}

pub fn post(wood: &str, layer: i32) -> String {
    format!("{wood}_pillar[layer={layer},waterlogged=false]")
}

/// A beam that runs along `d`, in the top half of its block.
pub fn beam(wood: &str, d: Dir) -> String {
    format!("{wood}_horizontal[activated=1,facing={},type=top]", d.name())
}

/// A carved console under what stands out of the wall behind it.
pub fn corbel(out: Dir) -> String {
    format!("wooden_fancy_corbel[facing={},toggle=1]", out.name())
}

/// The end of a beam that comes out of the wall behind it by half a block,
/// high in its block.
pub fn stub(wood: &str, out: Dir) -> String {
    format!("{wood}_eighth_slab[facing={},type=top,waterlogged=false]", out.name())
}

/// An arch's head over an opening 1, 2 or 3 wide, whose springing is at `y`:
/// pointed, but for the widest (the mod's pointed head of three leaves a
/// notch at its crown, its round one none).
pub fn arch(site: &mut Site, family: &str, w: &Wall, i: i32, y: i32, open: i32, d: i32) {
    let (right, left) = (w.along().name(), w.along().back().name());
    for k in 0..open {
        let (shape, facing) = match (open, k) {
            (1, _) => ("one", right),
            (2, 0) => ("two", right),
            (2, _) => ("two", left),
            (_, 0) => ("three", right),
            (_, 1) => ("three_middle", right),
            _ => ("three", left),
        };
        let kind = if open == 3 { "round" } else { "gothic" };
        site.put(w.at(i + k, y, d), format!("{family}_{kind}_arch[facing={facing},shape={shape}]"));
    }
}

/// A part of a house under one roof: its columns, both ends in, and how many
/// storeys it has.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub rect: [i32; 4],
    pub storeys: i32,
    /// A wall only, three blocks high, its yard behind it.
    pub fence: bool,
}

/// A house in its lot.
#[derive(Clone, Debug)]
pub struct Dar {
    /// The lot, both ends in: x0, z0, x1, z1.
    pub lot: [i32; 4],
    /// The first block of air over its floor.
    pub ground: i32,
    /// The side of its door.
    pub front: Dir,
    /// 0: poor, 1: of some means, 2: rich.
    pub wealth: i32,
    pub earth: Earth,
    /// A tower that catches the wind.
    pub wind: bool,
    /// The wood of its beams, its frames and its shades.
    pub wood: &'static str,
    /// Its parapets carry a coping of dark boards.
    pub coped: bool,
    /// Lamps are lit.
    pub lit: bool,
    pub rooms: Vec<Room>,
    /// The columns under the sky, both ends in.
    pub court: [i32; 4],
    /// The sides of the court that have an arcade.
    pub arcade: Vec<Dir>,
    /// Where its door is, along the front's wall.
    pub door: i32,
    /// The side of the court its stairs climb along.
    pub stairs: Option<Dir>,
    /// The sides against a neighbour.
    pub party: Vec<Dir>,
    /// Columns of the lot that are not of the house.
    pub gone: BTreeSet<[i32; 2]>,
}

/// What a face of a house looks on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Onto {
    Street,
    /// A neighbour's wall, or what is over it.
    Party,
    Court,
    /// A roof of the same house, at this height.
    Roof(i32),
}

/// A stretch of outer wall under one parapet.
#[derive(Clone, Copy)]
pub struct Face {
    pub wall: Wall,
    pub lo: i32,
    pub hi: i32,
    pub onto: Onto,
    pub room: usize,
}

fn inside([x0, z0, x1, z1]: [i32; 4], x: i32, z: i32) -> bool {
    (x0..=x1).contains(&x) && (z0..=z1).contains(&z)
}

/// The wall of a side of a box, seen from outside.
pub fn side([x0, z0, x1, z1]: [i32; 4], out: Dir) -> Wall {
    match out {
        Dir::South => Wall { left: [x0, z1], out, width: x1 - x0 + 1 },
        Dir::East => Wall { left: [x1, z1], out, width: z1 - z0 + 1 },
        Dir::North => Wall { left: [x1, z0], out, width: x1 - x0 + 1 },
        Dir::West => Wall { left: [x0, z0], out, width: z1 - z0 + 1 },
    }
}

/// How high a wind tower's shaft stands under its slits, on the house of
/// `seed`.
pub(super) fn shaft(seed: u64) -> i32 {
    1 + (Site { seed, ..Site::default() }.chance([0; 3], 551) * 6.0) as i32
}

impl Dar {
    /// The plan of a house for a lot: which sides have rooms, how deep, how
    /// high. The same lot and seed give the same plan.
    pub fn plan(seed: u64, lot: [i32; 4], ground: i32, front: Dir, wealth: i32, wind: bool, lit: bool) -> Dar {
        let of = Site { seed, ..Site::default() };
        let key = [lot[0], ground, lot[1]];
        let c = |k: u64| of.chance(key, k);
        let [x0, z0, x1, z1] = lot;
        let size = [x1 - x0 + 1, z1 - z0 + 1];
        // How deep the rooms are on each side; none: a yard's wall.
        let mut deep = [0; 4];
        for (a, &wide) in size.iter().enumerate() {
            let (n, s) = if a == 0 { (Dir::West as usize, Dir::East as usize) } else { (Dir::North as usize, Dir::South as usize) };
            let both = wide >= 16 || wide >= 15 && wealth > 0;
            let depth = |k: u64| 5 + i32::from(wide >= 19 && c(k) < 0.6);
            if both {
                (deep[n], deep[s]) = (depth(500), depth(501));
            } else {
                // One side only: more often the front's, where it is one.
                let first = if front as usize == n { true } else if front as usize == s { false } else { c(502 + a as u64) < 0.5 };
                let first = first != (c(504 + a as u64) < 0.25);
                let d = (wide - 6).clamp(4, 6);
                deep[if first { n } else { s }] = d;
            }
        }
        let edge = |d: Dir| if deep[d as usize] == 0 { 1 } else { deep[d as usize] };
        let court = [x0 + edge(Dir::West), z0 + edge(Dir::North), x1 - edge(Dir::East), z1 - edge(Dir::South)];
        // North and south rooms run the whole width or stop at those of the
        // sides, and a corner may stand higher by itself.
        let mut rooms = Vec::new();
        let long = c(506) < 0.5;
        for d in Dir::ALL {
            let ns = matches!(d, Dir::North | Dir::South);
            let mut r = match d {
                Dir::North => [x0, z0, x1, court[1] - 1],
                Dir::South => [x0, court[3] + 1, x1, z1],
                Dir::West => [x0, z0, court[0] - 1, z1],
                Dir::East => [court[2] + 1, z0, x1, z1],
            };
            // Who gives way at a corner: a yard's wall always does.
            for (k, e) in [(0, if ns { Dir::West } else { Dir::North }), (2, if ns { Dir::East } else { Dir::South })] {
                let (mine, theirs) = (deep[d as usize] > 0, deep[e as usize] > 0);
                let gives = if mine == theirs { ns != long } else { !mine };
                if gives {
                    let a = if ns { k } else { k + 1 };
                    r[a] += if k == 0 { edge(e) } else { -edge(e) };
                }
            }
            rooms.push(Room { rect: r, storeys: 1, fence: deep[d as usize] == 0 });
        }
        // Heights: the owner's means, never all of one height.
        let built: Vec<usize> = (0..4).filter(|&k| !rooms[k].fence).collect();
        for (n, &k) in built.iter().enumerate() {
            let h = c(510 + k as u64);
            rooms[k].storeys = match wealth {
                0 => 1 + i32::from(h < 0.25),
                1 => 1 + i32::from(h < 0.62),
                _ => 2 + i32::from(h < 0.3),
            };
            if n + 1 == built.len() && built.len() > 1 && built.iter().all(|&j| rooms[j].storeys == rooms[built[0]].storeys) {
                rooms[k].storeys += if rooms[k].storeys == 1 { 1 } else { -1 };
            }
        }
        // The stairs climb to the lowest roof, from the court's longest side
        // that leaves them the room.
        let low = built.iter().copied().min_by_key(|&k| rooms[k].storeys).unwrap();
        rooms[low].storeys = 1;
        let run = |d: Dir| if matches!(d, Dir::North | Dir::South) { court[2] - court[0] + 1 } else { court[3] - court[1] + 1 };
        let stairs = Some(Dir::ALL[low]).filter(|&d| run(d) > STOREY);
        // An end of a long room raised as a tower.
        let raised = if wealth == 2 { 0.95 } else { 0.4 };
        if c(515) < raised && let Some(&k) = built.iter().filter(|&&k| k != low).max_by_key(|&&k| rooms[k].storeys) {
            let r = rooms[k];
            let along = usize::from(r.rect[3] - r.rect[1] > r.rect[2] - r.rect[0]);
            let end = c(516) < 0.5;
            let cut = 5 + i32::from(c(517) < 0.4);
            if r.rect[along + 2] - r.rect[along] + 1 >= cut + 5 {
                let mut tower = Room { storeys: r.storeys + 1, ..r };
                if end {
                    tower.rect[along + 2] = r.rect[along] + cut - 1;
                    rooms[k].rect[along] += cut;
                } else {
                    tower.rect[along] = r.rect[along + 2] - cut + 1;
                    rooms[k].rect[along + 2] -= cut;
                }
                rooms.push(tower);
            }
        }
        // Arcades where the court is wide enough and nothing climbs.
        let mut arcade = Vec::new();
        for d in Dir::ALL {
            let across = if matches!(d, Dir::North | Dir::South) { court[3] - court[1] + 1 } else { court[2] - court[0] + 1 };
            let twice = arcade.contains(&d.back());
            if wealth == 2 && deep[d as usize] > 0 && stairs != Some(d) && across >= if twice { 11 } else { 8 } && run(d) >= 5 {
                arcade.push(d);
            }
        }
        let mut dar = Dar { lot, ground, front, wealth, earth: earth(c(520)), wood: if c(523) < [0.35, 0.6, 1.0][wealth as usize] { DARK } else { BEAM }, coped: c(524) < [0.0, 0.4, 0.55][wealth as usize] && c(523) < [0.35, 0.6, 1.0][wealth as usize], wind, lit, rooms, court, arcade, door: 0, stairs, party: Vec::new(), gone: BTreeSet::new() };
        // The door: off the middle of the front, in a room where there is
        // one, and never in line with the court's own.
        let w = dar.side(front);
        let mid = w.width / 2;
        let shift = 2 + (c(521) * 2.0) as i32;
        dar.door = if c(522) < 0.5 { mid - shift - 1 } else { mid + shift }.clamp(2, w.width - 5);
        // Nor behind the stairs, where it opens on the court itself.
        let blocked = |i: i32| (-1..=1).any(|a| { let p = w.at(i + a, 0, -1); dar.under_stairs([p[0], p[2]]) });
        if blocked(dar.door) && let Some(i) = (2..=w.width - 3).filter(|&i| !blocked(i)).min_by_key(|i| (i - dar.door).abs()) {
            dar.door = i;
        }
        dar
    }

    /// The outer wall of a side.
    pub fn side(&self, out: Dir) -> Wall {
        side(self.lot, out)
    }

    fn has(&self, x: i32, z: i32) -> bool {
        inside(self.lot, x, z) && !self.gone.contains(&[x, z])
    }

    fn room_at(&self, x: i32, z: i32) -> Option<usize> {
        self.rooms.iter().position(|r| inside(r.rect, x, z))
    }

    /// The first air over a room's roof.
    pub fn top(&self, room: usize) -> i32 {
        let r = &self.rooms[room];
        if r.fence { self.ground + 3 } else { self.ground + STOREY * r.storeys }
    }

    /// The plaster at a place: washed by patches, gone from the foot of the
    /// wall in some.
    fn mud(&self, site: &Site, p: [i32; 3], street: i32) -> &'static str {
        let e = &self.earth;
        let foot = (p[1] - street).max(0) as f64;
        let n = site.patch(p, 3.0, 530) + (site.chance(p, 531) - 0.5) * 0.16;
        if foot < 3.0 && n > 0.76 + 0.07 * foot + if self.wealth == 2 { 0.12 } else { 0.0 } {
            e.foot
        } else if site.patch([p[0], p[1] * 2, p[2]], 4.5, 532) > 0.60 {
            e.worn
        } else {
            e.wall
        }
    }

    /// Whether a column of a room is in its wall.
    fn in_wall(&self, k: usize, x: i32, z: i32) -> bool {
        let r = self.rooms[k].rect;
        self.rooms[k].fence || x == r[0] || x == r[2] || z == r[1] || z == r[3]
    }

    /// Walls, floors, roofs and parapets, and the doors between the rooms.
    pub fn mass(&self, site: &mut Site, street: &dyn Fn(i32, i32) -> (i32, i32)) {
        let g = self.ground;
        let [x0, z0, x1, z1] = self.lot;
        let low = (x0..=x1).flat_map(|x| [(x, z0 - 1), (x, z1 + 1)]).chain((z0..=z1).flat_map(|z| [(x0 - 1, z), (x1 + 1, z)])).map(|(x, z)| street(x, z).0).min().unwrap_or(g).min(g);
        for x in x0..=x1 {
            for z in z0..=z1 {
                if self.gone.contains(&[x, z]) {
                    continue;
                }
                let Some(k) = self.room_at(x, z) else {
                    self.patio_floor(site, x, z, low);
                    continue;
                };
                let top = self.top(k);
                let wall = self.in_wall(k, x, z);
                for y in low - 3..top {
                    let floor = y >= g - 1 && (y - g).rem_euclid(STOREY) == STOREY - 1;
                    let p = [x, y, z];
                    if wall || y < g {
                        site.put(p, if wall { self.mud(site, p, g) } else { self.earth.worn });
                    } else if y == top - 1 {
                        site.put(p, self.roofing(site, x, z));
                    } else if floor {
                        site.put(p, "minecraft:jungle_planks");
                    } else {
                        site.put(p, "");
                    }
                }
                if wall && y_edge(self, k, x, z) {
                    let p = [x, top, z];
                    site.put(p, self.mud(site, p, g));
                }
            }
        }
        self.passages(site);
    }

    /// The mud of a roof, trodden and mended.
    fn roofing(&self, site: &Site, x: i32, z: i32) -> &'static str {
        if site.patch([x, 7, z], 3.0, 533) > 0.56 { self.earth.worn } else { self.earth.roof }
    }

    fn patio_floor(&self, site: &mut Site, x: i32, z: i32, low: i32) {
        let g = self.ground;
        for y in low - 3..g - 1 {
            site.put([x, y, z], self.earth.worn);
        }
        let s = match self.wealth {
            2 => "irregular_sandstone_tiles",
            _ if site.patch([x, g, z], 3.0, 535) > 0.6 => "light_cracked_dirt",
            _ => "fine_yellow_dirt",
        };
        site.put([x, g - 1, z], s);
    }

    /// Doors: from the lane into the front room, from each room to the
    /// court, or to the room beside it where it has no side on the court.
    fn passages(&self, site: &mut Site) {
        let g = self.ground;
        let mut open: BTreeSet<usize> = BTreeSet::new();
        let court = self.court;
        for (k, r) in self.rooms.iter().enumerate() {
            if r.fence {
                open.insert(k);
                continue;
            }
            // Its inner columns that look on the court through its wall.
            let mut at: Vec<([i32; 2], [i32; 2])> = Vec::new();
            for d in Dir::ALL {
                let s = d.step();
                for x in r.rect[0] + 1..r.rect[2] {
                    for z in r.rect[1] + 1..r.rect[3] {
                        let (w, o) = ([x + s[0], z + s[1]], [x + 2 * s[0], z + 2 * s[1]]);
                        if self.in_wall(k, w[0], w[1]) && inside(court, o[0], o[1]) && !self.under_stairs(o) {
                            at.push((w, o));
                        }
                    }
                }
            }
            // Not where the end pier of an arcade stands.
            let pier = |o: [i32; 2]| self.arcade.iter().any(|a| match a {
                Dir::West => o[0] == court[0] + 1,
                Dir::East => o[0] == court[2] - 1,
                Dir::North => o[1] == court[1] + 1,
                Dir::South => o[1] == court[3] - 1,
            });
            if at.iter().any(|(_, o)| !pier(*o)) {
                at.retain(|(_, o)| !pier(*o));
            }
            if !at.is_empty() {
                let (w, _) = at[(site.chance([k as i32, g, court[0]], 540) * at.len() as f64) as usize % at.len()];
                for y in g..g + 2 {
                    site.put([w[0], y, w[1]], "");
                }
                open.insert(k);
            }
        }
        if open.iter().all(|&k| self.rooms[k].fence) {
            // (A house without a court opens on its lane.)
            let p = self.side(self.front).at(self.door, 0, -1);
            open.extend(self.room_at(p[0], p[2]));
        }
        // The others, through a wall they share with a room that is open.
        let mut shut: VecDeque<usize> = (0..self.rooms.len()).filter(|k| !open.contains(k)).collect();
        let mut tries = 0;
        while let Some(k) = shut.pop_front() {
            let r = self.rooms[k].rect;
            // As far as may be from the front door, whose bay stands in.
            let door = self.side(self.front).at(self.door, 0, 0);
            let mut best: Option<(i32, [i32; 2], [i32; 2])> = None;
            for d in Dir::ALL {
                let s = d.step();
                for x in r[0] + 1..r[2] {
                    for z in r[1] + 1..r[3] {
                        let (a, b, c) = ([x + s[0], z + s[1]], [x + 2 * s[0], z + 2 * s[1]], [x + 3 * s[0], z + 3 * s[1]]);
                        let to = self.room_at(c[0], c[1]);
                        if self.in_wall(k, a[0], a[1]) && to.is_some_and(|j| j != k && open.contains(&j) && !self.in_wall(j, c[0], c[1])) {
                            let far = (c[0] - door[0]).abs().max((c[1] - door[2]).abs());
                            if best.is_none_or(|(f, ..)| far > f) {
                                best = Some((far, a, b));
                            }
                        }
                    }
                }
            }
            if let Some((_, a, b)) = best {
                for y in g..g + 2 {
                    site.put([a[0], y, a[1]], "");
                    site.put([b[0], y, b[1]], "");
                }
                open.insert(k);
                tries = 0;
            } else {
                // Later, perhaps, through one that is opened meanwhile.
                shut.push_back(k);
                tries += 1;
                if tries > shut.len() {
                    break;
                }
            }
        }
    }

    /// Whether the court's column is one the stairs stand on.
    pub(super) fn under_stairs(&self, [x, z]: [i32; 2]) -> bool {
        self.stair_wall().is_some_and(|w| (0..=STOREY).any(|i| { let p = w.at(i, 0, 0); [p[0], p[2]] == [x, z] }))
    }

    /// The court's columns along the side its stairs climb, seen from the
    /// middle of the court.
    fn stair_wall(&self) -> Option<Wall> {
        let [x0, z0, x1, z1] = self.court;
        self.stairs.map(|d| match d {
            // (`out` looks into the court, so away from the side.)
            Dir::North => Wall { left: [x0, z0], out: Dir::South, width: x1 - x0 + 1 },
            Dir::South => Wall { left: [x1, z1], out: Dir::North, width: x1 - x0 + 1 },
            Dir::West => Wall { left: [x0, z1], out: Dir::East, width: z1 - z0 + 1 },
            Dir::East => Wall { left: [x1, z0], out: Dir::West, width: z1 - z0 + 1 },
        })
    }

    /// The faces of the house: every stretch of wall over the lane, the
    /// court or a lower roof.
    pub fn faces(&self) -> Vec<Face> {
        let mut out = Vec::new();
        for (k, r) in self.rooms.iter().enumerate() {
            let hi = self.top(k);
            for d in Dir::ALL {
                let w = side(r.rect, d);
                let mut from: Option<(i32, Onto)> = None;
                for i in 0..=w.width {
                    let onto = (i < w.width).then(|| {
                        let p = w.at(i, 0, 1);
                        if !self.has(p[0], p[2]) {
                            return Some(if self.party.contains(&d) { Onto::Party } else { Onto::Street });
                        }
                        match self.room_at(p[0], p[2]) {
                            None => Some(Onto::Court),
                            Some(j) => (self.top(j) < hi).then(|| Onto::Roof(self.top(j))),
                        }
                    }).flatten();
                    if let Some((a, o)) = from && onto != Some(o) {
                        let p = w.at(a, 0, 0);
                        let lo = if let Onto::Roof(y) = o { y } else { self.ground };
                        out.push(Face { wall: Wall { left: [p[0], p[2]], out: d, width: i - a }, lo, hi, onto: o, room: k });
                        from = None;
                    }
                    if from.is_none() && let Some(o) = onto {
                        from = Some((i, o));
                    }
                }
            }
        }
        out
    }

    /// Everything hung on the faces, once all the houses stand: `street`
    /// gives the first air over the lane, and how full the block under it is.
    pub fn dress(&self, site: &mut Site, street: &dyn Fn(i32, i32) -> (i32, i32)) {
        self.entrance(site, street);
        self.patio(site);
        let faces = self.faces();
        let of = Site { seed: site.seed, ..Site::default() };
        let key = [self.lot[0], self.ground, self.lot[1]];
        let vigas = of.chance(key, 541);
        for f in &faces {
            self.parapet(site, f);
            if self.rooms[f.room].fence || f.onto == Onto::Party {
                continue;
            }
            self.windows(site, f, street);
            self.beam_ends(site, f, vigas);
        }
        // The top storey limed white, as in Shibam, down to a string course.
        let washed = of.chance(key, 544);
        if self.earth.wall != WHITE.wall && washed < [0.45, 0.4, 0.35][self.wealth as usize] {
            let paint = if self.earth.wall == BROWN.wall { "stained_white_stucco" } else { "off_white_stucco" };
            for f in faces.iter().filter(|f| self.rooms[f.room].storeys > 1 && !self.rooms[f.room].fence) {
                let line = f.hi - STOREY;
                for (i, y) in (0..f.wall.width).flat_map(|i| (line..=f.hi).map(move |y| (i, y))) {
                    let p = f.wall.at(i, y, 0);
                    if y >= f.lo && site.blocks.get(&p).is_some_and(|s| *s == self.earth.wall || *s == self.earth.worn || s.ends_with(self.earth.wall) || s.ends_with(self.earth.worn)) {
                        site.put(p, if y == line { "carved_palm_wood" } else { paint });
                    }
                }
            }
        }
        for f in &faces {
            if f.onto == Onto::Street {
                self.batter(site, f, street);
            }
        }
        for f in &faces {
            if f.onto == Onto::Street {
                self.batter_corners(site, f);
            }
        }
        self.terraces(site, &faces);
        if self.wind {
            self.wind_tower(site);
        }
    }

    /// The wall's cap, and what the owner makes of its corners.
    fn parapet(&self, site: &mut Site, f: &Face) {
        let e = &self.earth;
        let of = Site { seed: site.seed, ..Site::default() };
        let style = of.chance([self.lot[0], self.ground, self.lot[1]], 542);
        let w = &f.wall;
        let tower = !self.rooms[f.room].fence && self.rooms[f.room].storeys > 2 || self.wealth == 2 && style < 0.5;
        for i in 0..w.width {
            let p = w.at(i, f.hi, 0);
            if self.rooms[f.room].fence {
                site.fill(p, slab(e.wall, 2 + 2 * i32::from(site.patch(p, 2.6, 543) > 0.6), "bottom"));
                continue;
            }
            if !site.blocks.contains_key(&p) {
                continue;
            }
            let up = [p[0], p[1] + 1, p[2]];
            let end = i.min(w.width - 1 - i);
            if self.coped {
                site.fill(up, slab(BOARD, 2, "bottom"));
            } else if tower {
                // Stepped horns at the corners, teeth between them.
                if end == 0 {
                    site.put(up, e.wall);
                    site.put([up[0], up[1] + 1, up[2]], format!("{}_capital[facing=flat,type=bottom,waterlogged=false]", e.arch));
                } else if end == 1 || end % 3 == 0 && w.width > 7 {
                    site.fill(up, slab(e.wall, 4, "bottom"));
                } else {
                    site.fill(up, slab(e.wall, 2, "bottom"));
                }
            } else {
                // Rounded by hand and by the rain: never quite level.
                let n = 2 + 2 * i32::from(site.patch(up, 2.6, 543) > 0.62);
                site.fill(up, slab(if style > 0.86 && self.wealth > 0 { e.lime } else { e.wall }, n, "bottom"));
            }
        }
    }

    /// Whether nothing stands before a face at a place, `reach` blocks out.
    fn clear(site: &Site, w: &Wall, i: i32, y: i32, reach: i32) -> bool {
        (1..=reach).all(|d| !site.blocks.contains_key(&w.at(i, y, d)))
    }

    /// The beams of the roofs come through the wall, in a row; gutters of
    /// split palm throw the rain clear of it.
    fn beam_ends(&self, site: &mut Site, f: &Face, vigas: f64) {
        let w = &f.wall;
        let last = (f.hi - self.ground) / STOREY;
        for s in 1..=last {
            let y = self.ground + STOREY * s - 1;
            if y <= f.lo + 2 || vigas > 0.7 || s < last && vigas > 0.35 {
                continue;
            }
            // Stubs of palm logs, one to a block, the whole length or none.
            if w.width > 5 && (1..w.width - 1).all(|i| Dar::clear(site, w, i, y, 1)) {
                for i in 1..w.width - 1 {
                    site.put(w.at(i, y, 1), stub(self.wood, w.out));
                }
            }
        }
        if w.width > 5 && f.onto != Onto::Court {
            let i = 2 + (site.chance(w.at(0, f.hi, 0), 544) * (w.width - 4) as f64) as i32;
            if (1..=2).all(|d| Dar::clear(site, w, i, f.hi, d)) {
                site.put(w.at(i, f.hi, 1), format!("{}_horizontal[activated=1,facing={},type=bottom]", self.wood, w.out.name()));
            }
        }
    }

    /// The foot of a wall is thicker than its head: sheets of mud against
    /// it, thinner as they rise.
    fn batter(&self, site: &mut Site, f: &Face, street: &dyn Fn(i32, i32) -> (i32, i32)) {
        let w = &f.wall;
        let e = &self.earth;
        for i in 0..w.width {
            let p = w.at(i, 0, 1);
            for y in street(p[0], p[2]).0..(self.ground + self.thick(f)[1]).min(f.hi) {
                let at = w.at(i, y, 1);
                let layer = if y < self.ground + self.thick(f)[0] { 2 } else { 1 };
                let of = site.blocks.get(&w.at(i, y, 0)).and_then(|s| [e.wall, e.worn, e.foot].into_iter().find(|k| s.strip_prefix("conquest:") == Some(*k)));
                if let Some(of) = of {
                    site.fill(at, sheet(of, w.out, layer));
                }
            }
        }
    }

    /// Up to where the foot of a face is half a block thicker, and a
    /// quarter.
    fn thick(&self, f: &Face) -> [i32; 2] {
        if self.rooms[f.room].fence { [0, 1] } else if f.hi - self.ground > 9 { [1, 5] } else { [0, 2] }
    }

    /// The corners between two sheets.
    fn batter_corners(&self, site: &mut Site, f: &Face) {
        let w = &f.wall;
        let sheet_at = |site: &Site, p: [i32; 3]| site.blocks.get(&p).filter(|s| s.contains("_vertical_slab[") && [self.earth.wall, self.earth.worn, self.earth.foot].iter().any(|k| s.starts_with(&format!("conquest:{k}_v")))).and_then(|s| s.split("layer=").nth(1)).and_then(|s| s[..1].parse::<i32>().ok());
        for y in self.ground - 12..f.hi {
            for (i, q, d) in [(-1, 0, w.out.right()), (w.width, w.width - 1, w.out)] {
                if let (Some(a), Some(b)) = (sheet_at(site, w.at(q, y, 1)), sheet_at(site, w.at(i, y, 0))) {
                    site.fill(w.at(i, y, 1), format!("{}_vertical_quarter[facing={},layer={},waterlogged=false]", self.earth.wall, d.name(), a.min(b)));
                }
            }
        }
    }

    /// The openings of a face: hardly any near the ground on the lane, small
    /// ones high up, lattices for those who can pay; wide ones on the court.
    fn windows(&self, site: &mut Site, f: &Face, street: &dyn Fn(i32, i32) -> (i32, i32)) {
        let w = &f.wall;
        if w.width < 4 {
            return;
        }
        let e = &self.earth;
        let of = Site { seed: site.seed, ..Site::default() };
        let key = [self.lot[0], self.ground, self.lot[1]];
        let limed = of.chance(key, 545) < [0.08, 0.2, 0.3][self.wealth as usize];
        let c = |i: i32, s: i32, k: u64| of.chance([w.left[0] + i * 7, s, w.left[1] + w.out as i32], k);
        let n = ((w.width - 1) / 4).max(1);
        let storeys = (f.hi - self.ground) / STOREY;
        // One bay of lattice over the lane, on the best storey.
        let mut bay = f.onto == Onto::Street && self.wealth > 0 && w.width >= 7 && c(0, 9, 546) < [0.0, 0.5, 0.95][self.wealth as usize];
        for s in (0..storeys).rev() {
            let y = self.ground + STOREY * s;
            if y < f.lo {
                continue;
            }
            // The door out to a terrace.
            let terrace = matches!(f.onto, Onto::Roof(r) if r == y);
            for b in 0..n {
                let i = (w.width * (2 * b + 1) / (2 * n) + (c(b, s, 547) * 2.99) as i32 - 1).clamp(1, w.width - 2);
                let p = w.at(i, y, 1);
                let above = y - street(p[0], p[2]).0;
                if terrace && b == n / 2 {
                    for u in 0..2 {
                        site.put(w.at(i, y + u, 0), "");
                        site.put(w.at(i, y + u, -1), "");
                    }
                    arch(site, e.arch, w, i, y + 1, 1, 0);
                    site.put(w.at(i, y, 0), door("simple_worn_wooden_door", w.out.back(), "lower", "left"));
                    site.put(w.at(i, y + 1, 0), door("simple_worn_wooden_door", w.out.back(), "upper", "left"));
                    continue;
                }
                if f.onto == Onto::Street && self.wealth > 0 && self.wood == DARK && s > 0 && above >= 4 && c(b, s, 554) < 0.3 && {
                    let long = if w.width > 9 { 5 } else { 3 };
                    self.balcony(site, w, i - long / 2, y, long)
                } {
                    continue;
                }
                if bay && s > 0 && above >= 4 && i > 1 && i < w.width - 2 && self.bay(site, w, i - 1, y) {
                    bay = false;
                    continue;
                }
                let see = c(b, s, 548);
                match f.onto {
                    Onto::Street if s == 0 => {
                        // A slit under the ceiling, where one is needed.
                        if see < 0.28 && above > -2 && Dar::clear(site, w, i, y + 3, 1) && self.solid(site, w, i, y + 3) {
                            site.put(w.at(i, y + 3, 0), format!("{}_small_window[down=false,up=false,waterlogged=false]", e.arch));
                        }
                    }
                    Onto::Court if s == 0 => {
                        if see < 0.5 && Dar::clear(site, w, i, y + 1, 1) && self.solid(site, w, i, y + 1) && self.solid(site, w, i, y) {
                            self.window(site, w, i, y + 1, limed);
                        }
                    }
                    _ => {
                        if see < if self.wealth == 2 { 0.8 } else { 0.62 } && above >= 2 && (1..3).all(|u| Dar::clear(site, w, i, y + u, 1)) && self.solid(site, w, i, y + 1) {
                            self.window(site, w, i, y + 1, limed);
                        } else if f.onto == Onto::Street && see < 0.92 && above >= 3 {
                            self.niche(site, w, i, y);
                        } else if see > 0.8 && Dar::clear(site, w, i, y + 3, 1) && self.solid(site, w, i, y + 3) {
                            site.put(w.at(i, y + 3, 0), format!("{}_small_window[down=false,up=false,waterlogged=false]", e.arch));
                        }
                    }
                }
            }
        }
        // The top of a rich tower: a row of blind slits under its teeth.
        if storeys > 2 && f.onto == Onto::Street {
            for i in (1..w.width - 1).step_by(2) {
                // (Nor under a lintel, which rests on whole wall.)
                if self.solid(site, w, i, f.hi - 2) && !site.blocks.contains_key(&w.at(i, f.hi - 2, 1)) {
                    site.put(w.at(i, f.hi - 2, 0), format!("{}_arrowslit[facing={},waterlogged=false]", e.arch, w.out.name()));
                    site.put(w.at(i, f.hi - 2, -1), e.worn);
                }
            }
        }
    }

    /// Whether the wall is whole at a place.
    fn solid(&self, site: &Site, w: &Wall, i: i32, y: i32) -> bool {
        let e = &self.earth;
        site.blocks.get(&w.at(i, y, 0)).is_some_and(|s| [e.wall, e.worn, e.foot].contains(&s.trim_start_matches("conquest:")))
    }

    /// A window two high under a small arch, its lattice deep in the wall.
    fn window(&self, site: &mut Site, w: &Wall, i: i32, y: i32, limed: bool) {
        let e = &self.earth;
        if limed {
            for a in -1..=1 {
                for u in 0..=2 {
                    if self.solid(site, w, i + a, y + u) && (a != 0 || u == 2) {
                        site.put(w.at(i + a, y + u, 0), e.lime);
                    }
                }
            }
        }
        for u in 0..2 {
            site.put(w.at(i, y + u, 0), if self.wealth == 0 { format!("minecraft:dark_oak_trapdoor[facing={},half=bottom,open=true,powered=false,waterlogged=false]", w.out.name()) } else { format!("oak_wood_trellis[facing={}]", w.out.name()) });
        }
        if self.lit && site.chance(w.at(i, y, 0), 549) < 0.55 {
            site.fill(w.at(i, y + 2, -2), "hanging_oil_lamp[facing=down,light=3,offset_toggle=false,waterlogged=false]");
        }
        // A lintel over it that rests on the wall on either side, a sill,
        // and shutters folded back.
        if self.wealth > 0 || self.wood == DARK {
            let free = |site: &Site, a: i32, u: i32| !site.blocks.contains_key(&w.at(i + a, y + u, 1)) && self.solid(site, w, i + a, y + u);
            for a in -1..=1 {
                if free(site, a, 2) {
                    site.put(w.at(i + a, y + 2, 1), format!("{}_quarter_slab[facing={},layer=1,type=bottom,waterlogged=false]", self.wood, w.out.name()));
                }
            }
            site.fill(w.at(i, y - 1, 1), format!("{}_quarter_slab[facing={},layer=1,type=top,waterlogged=false]", self.wood, w.out.name()));
            if self.wood == DARK && site.chance(w.at(i, y, 0), 553) < 0.6 && [-1, 1].iter().all(|&a| (0..2).all(|u| free(site, a, u))) {
                for (a, hinge) in [(-1, "right"), (1, "left")] {
                    for u in 0..2 {
                        site.put(w.at(i + a, y + u, 1), format!("spruce_wood_panel_shutters[facing={},hinge={hinge},toggle=1,waterlogged=false]", w.out.back().name()));
                    }
                }
            }
        }
    }

    /// A bay of lattice on beam ends, three wide and three high.
    fn bay(&self, site: &mut Site, w: &Wall, i: i32, y: i32) -> bool {
        if (-1..=3).any(|a| (0..=3).any(|u| !Dar::clear(site, w, i + a, y + u, 2))) {
            return false;
        }
        for a in 0..3 {
            site.put(w.at(i + a, y - 1, 1), corbel(w.out));
            site.put(w.at(i + a, y, 1), "carved_palm_wood");
            for u in 1..3 {
                site.put(w.at(i + a, y + u, 1), format!("oak_wood_trellis[facing={}]", w.out.back().name()));
                site.put(w.at(i + a, y + u, 0), "");
            }
        }
        for u in 1..3 {
            site.put(w.at(i - 1, y + u, 1), format!("oak_wood_trellis[facing={}]", w.along().back().name()));
            site.put(w.at(i + 3, y + u, 1), format!("oak_wood_trellis[facing={}]", w.along().name()));
        }
        for a in -1..=3 {
            site.put(w.at(i + a, y + 3, 1), slab(self.wood, 2, "bottom"));
        }
        true
    }

    /// An open balcony before a door high in a wall: boards on brackets, a
    /// rail between two posts, slats over them.
    fn balcony(&self, site: &mut Site, w: &Wall, i: i32, y: i32, long: i32) -> bool {
        if i < 1 || i + long > w.width - 1 || (-1..=long).any(|a| (-2..=3).any(|u| !Dar::clear(site, w, i + a, y + u, 1))) || (0..long).any(|a| (-2..=3).any(|u| !self.solid(site, w, i + a, y + u))) {
            return false;
        }
        let back = w.out.back().name();
        for a in 0..long {
            let end = a == 0 || a == long - 1;
            site.put(w.at(i + a, y - 2, 1), corbel(w.out));
            site.put(w.at(i + a, y - 1, 1), "carved_palm_wood");
            if end {
                for u in 0..3 {
                    site.put(w.at(i + a, y + u, 1), post(self.wood, 1));
                }
            } else {
                site.put(w.at(i + a, y, 1), format!("horizontal_spruce_wood_railing[facing={back},half=bottom,open=true,powered=false,waterlogged=false]"));
            }
            site.put(w.at(i + a, y + 3, 1), slab(BOARD, 1, "bottom"));
        }
        let m = i + long / 2;
        for u in 0..2 {
            site.put(w.at(m, y + u, 0), door("fancy_oak_door", w.out.back(), if u == 0 { "lower" } else { "upper" }, "left"));
            site.put(w.at(m, y + u, -1), "");
        }
        if long > 4 {
            for a in [1, long - 2] {
                self.pane(site, w, i + a, y + 1);
            }
        }
        true
    }

    fn pane(&self, site: &mut Site, w: &Wall, i: i32, y: i32) {
        site.put(w.at(i, y, 0), format!("oak_wood_trellis[facing={}]", w.out.name()));
    }

    /// Relief where a wall would stand blank: a tall niche with a pointed
    /// head, its back a block deep.
    fn niche(&self, site: &mut Site, w: &Wall, i: i32, y: i32) {
        if (-1..=1).all(|a| (-1..=4).all(|u| self.solid(site, w, i + a, y + u) && Dar::clear(site, w, i + a, y + u, 1))) {
            for u in 0..3 {
                site.put(w.at(i, y + u, 0), format!("{}_arrowslit[facing={},waterlogged=false]", self.earth.arch, w.out.name()));
                site.put(w.at(i, y + u, -1), self.earth.worn);
            }
            arch(site, self.earth.arch, w, i, y + 3, 1, 0);
            site.put(w.at(i, y + 3, -1), self.earth.worn);
        }
    }

    /// The door: deep in the wall, under an arch, a frame round it.
    fn entrance(&self, site: &mut Site, street: &dyn Fn(i32, i32) -> (i32, i32)) {
        let e = &self.earth;
        let (w, i, g) = (self.side(self.front), self.door, self.ground);
        let open = if self.wealth == 2 { 2 } else { 1 };
        let fence = { let p = w.at(i, 0, 0); self.room_at(p[0], p[2]).is_none_or(|k| self.rooms[k].fence) };
        for a in -1..=open {
            for u in -1..=3 {
                let hole = (0..open).contains(&a) && (0..2).contains(&u);
                for d in -1..=0 {
                    if d == -1 && fence {
                        continue;
                    }
                    site.put(w.at(i + a, g + u, d), if u < 0 { "irregular_sandstone_tiles" } else if hole { "" } else if d < 0 { e.worn } else { e.wall });
                }
                // Nothing of the plan's stands in the way behind it.
                if (0..2).contains(&u) && !fence {
                    site.put(w.at(i + a, g + u, -2), "");
                }
            }
        }
        let kinds: &[&str] = match self.wealth {
            0 => &["simple_worn_wooden_door", "weathered_cyan_painted_plank_door", "simple_worn_wooden_door", "weathered_green_painted_plank_door"],
            1 => &["black_studded_door", "weathered_dark_blue_painted_plank_door", "fancy_oak_door", "weathered_cyan_painted_plank_door"],
            _ => &["fancy_oak_door", "black_studded_door"],
        };
        let kind = kinds[(site.chance(w.at(i, g, 0), 550) * kinds.len() as f64) as usize % kinds.len()];
        let back = if fence { 0 } else { -1 };
        for a in 0..open {
            for (u, half) in ["lower", "upper"].into_iter().enumerate() {
                site.put(w.at(i + a, g + u as i32, back), door(kind, w.out.back(), half, if a == 0 { "left" } else { "right" }));
            }
        }
        arch(site, e.arch, &w, i, g + 2, open, 0);
        if !fence {
            for a in 0..open {
                site.put(w.at(i + a, g + 2, -1), "carved_palm_wood");
            }
        }
        // The frame, in relief: lime for some, a band of brick for others.
        let of = if self.wood == DARK && site.chance(w.at(i, g, 0), 555) < 0.6 { BOARD } else if self.wealth == 0 { e.wall } else if site.chance(w.at(i, g, 0), 551) < 0.5 { e.lime } else { "small_brown_sandstone_brick" };
        let high = if fence { 2 } else { 4 };
        for a in -1..=open {
            for u in 0..high {
                let p = w.at(i + a, g + u, 1);
                if a == -1 || a == open || u == 3 {
                    site.put(p, sheet(of, w.out, if self.wealth == 2 { 2 } else { 1 }));
                }
            }
        }
        // A step, where the lane is lower.
        for a in 0..open {
            let p = w.at(i + a, 0, 1);
            if street(p[0], p[2]).0 < g {
                site.put([p[0], g - 1, p[2]], "small_brown_sandstone_brick_slab[layers=4,type=bottom,waterlogged=false]");
            }
        }
        // A lamp beside it, on its bracket.
        let a = if i > w.width / 2 { -2 } else { open + 1 };
        let p = w.at(i + a, g + 2, 1);
        if self.wealth > 0 && !site.blocks.contains_key(&p) && site.blocks.get(&w.at(i + a, g + 2, 0)).is_some_and(|s| walled(s)) {
            site.put(p, format!("copper_candle_lantern[facing={},light={},toggle=2,waterlogged=false]", w.out.name(), if self.lit { 3 } else { 0 }));
        }
        // What stands by a door.
        let q = w.at(i + if i > w.width / 2 { -3 } else { open + 2 }, 0, 1);
        let (y, part) = street(q[0], q[2]);
        let what = ["clay_pot[offset_toggle=false]", "large_amphora", "small_bench", "large_clay_pot", "", "terracotta_urn", ""][(site.chance(w.at(i, g, 0), 552) * 7.0) as usize % 7];
        if !what.is_empty() && part == 8 {
            site.fill([q[0], y, q[2]], thing(what, w.out));
        }
    }

    /// The court: its stairs, its arcade, its water and its tree.
    fn patio(&self, site: &mut Site) {
        if self.court[2] < self.court[0] {
            return;
        }
        let (g, e) = (self.ground, &self.earth);
        let [x0, z0, x1, z1] = self.court;
        let of = Site { seed: site.seed, ..Site::default() };
        let key = [x0, g, z0];
        let c = |k: u64| of.chance(key, k);
        if let Some(w) = self.stair_wall() {
            for i in 0..STOREY {
                for y in g..g + i {
                    site.put(w.at(i, y, 0), e.wall);
                }
                site.put(w.at(i, g + i, 0), format!("{}_stairs[facing={},half=bottom,shape=straight,waterlogged=false]", e.arch, w.along().name()));
            }
            // A landing, and the way through the parapet.
            for y in g..g + STOREY {
                site.put(w.at(STOREY, y, 0), e.wall);
            }
            for y in g + STOREY..g + STOREY + 2 {
                site.put(w.at(STOREY, y, -1), "");
                site.put(w.at(STOREY, y, 0), "");
            }
        }
        for &d in &self.arcade {
            self.arcade_side(site, d);
        }
        // What is left under the sky.
        let inset = |d: Dir| if self.arcade.contains(&d) { 2 } else if self.stairs == Some(d) { 1 } else { 0 };
        let sky = [x0 + inset(Dir::West), z0 + inset(Dir::North), x1 - inset(Dir::East), z1 - inset(Dir::South)];
        let (w, l) = (sky[2] - sky[0] + 1, sky[3] - sky[1] + 1);
        let mid = [(sky[0] + sky[2]) / 2, (sky[1] + sky[3]) / 2];
        let tile = "gold_blue_arabian_mosaic";
        if self.wealth == 2 && w >= 5 && l >= 5 {
            // A basin behind a raised edge of tiles, a channel that fills it.
            let big = i32::from(w >= 7 && l >= 7);
            for x in mid[0] - 1 - big..=mid[0] + 1 + big {
                for z in mid[1] - 1 - big..=mid[1] + 1 + big {
                    let rim = (x - mid[0]).abs().max((z - mid[1]).abs()) == 1 + big;
                    site.put([x, g - 2, z], tile);
                    site.put([x, g - 1, z], if rim { tile } else { "minecraft:water[level=0]" });
                    site.put([x, g, z], if rim { format!("{tile}_slab[layers=4,type=bottom,waterlogged=false]") } else { String::new() });
                }
            }
            for x in sky[0]..mid[0] - 1 - big {
                site.put([x, g - 2, mid[1]], tile);
                site.put([x, g - 1, mid[1]], "minecraft:water[level=0]");
            }
            // A palm in a bed of earth at a corner, ferns round its foot, and
            // a second bed across from it.
            for (cx, cz, sx, sz, tree) in [(sky[0], sky[3], 1, -1, true), (sky[2], sky[3], -1, -1, false)] {
                if w < 6 || l < 6 {
                    continue;
                }
                for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
                    let p = [cx + dx * sx, g, cz + dz * sz];
                    if site.blocks.contains_key(&p) || self.beside_door(site, p) {
                        continue;
                    }
                    if tree && (dx, dz) == (0, 0) {
                        palm(site, p, 9 + (c(560) * 4.0) as i32);
                    } else if self.set_down(site, p, slab("medium_yellow_dirt", 4, "bottom")) {
                        site.put([p[0], g + 1, p[2]], format!("{}[layers=4,waterlogged=false]", if (dx + dz) % 2 == 0 { "thick_fern" } else { "fern" }));
                    }
                }
            }
        } else if c(561) < 0.45 && w >= 3 && l >= 3 {
            palm(site, [mid[0], g, mid[1]], 8 + (c(562) * 5.0) as i32);
        }
        // Tiles to the breast on every side of a rich court, a carved line
        // over them.
        if self.wealth == 2 {
            for f in self.faces().iter().filter(|f| f.onto == Onto::Court && !self.rooms[f.room].fence) {
                for i in 0..f.wall.width {
                    for y in g..g + 3 {
                        let p = f.wall.at(i, y, 0);
                        if site.blocks.get(&p).is_some_and(|s| walled(s)) {
                            site.put(p, if y == g + 2 { "carved_palm_wood" } else { tile });
                        }
                    }
                }
            }
        }
        // Where they sit in the evening: a rug, cushions along it, tea.
        if self.wealth > 0 && w >= 4 && l >= 4 {
            let rug = ["red_oriental_carpet", "blue_nain_rug", "red_pazyryk_rug"][(c(565) * 3.0) as usize % 3];
            for x in sky[2] - 2..=sky[2] {
                for z in sky[1]..=sky[1] + 1 {
                    let what = match (sky[2] - x, z - sky[1]) {
                        (0, 0) => "red_cushion",
                        (1, 0) => "berber_pillow",
                        (0, 1) => "linen_cushion",
                        (1, 1) => "moroccan_table_stool",
                        _ => "",
                    };
                    let p = [x, g, z];
                    if site.blocks.contains_key(&p) {
                        continue;
                    }
                    let thing = if what.is_empty() || self.beside_door(site, p) { format!("{rug}_cover") } else if what == "moroccan_table_stool" { "moroccan_table_stool[offset_toggle=false]".to_owned() } else { thing(what, Dir::South) };
                    if !self.set_down(site, p, thing) {
                        site.put(p, format!("{rug}_cover"));
                    }
                }
            }
        }
        // What is kept in a yard, against its walls, out of the doors' way.
        let mut n = 0;
        for (x, z) in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))) {
            let p = [x, g, z];
            let edge = x == x0 || x == x1 || z == z0 || z == z1;
            let walled = Dir::ALL.iter().find(|d| site.blocks.get(&[x + d.step()[0], g, z + d.step()[1]]).is_some_and(|s| !s.contains('[')));
            if let Some(&d) = walled && edge && n < 9 && !site.blocks.contains_key(&p) && !site.blocks.get(&[x, g - 1, z]).is_some_and(|s| s.contains("water")) && !self.beside_door(site, p) && site.chance(p, 563) < 0.4 {
                let all = ["large_amphora", "large_clay_pot", "clay_pot", "tall_woven_basket", "egyptian_flower_pot", "terracotta_urn", "terracotta_urn", "small_bench", "woven_basket"];
                n += i32::from(self.set_down(site, p, thing(all[(site.chance(p, 564) * 9.0) as usize % 9], d.back())));
            }
        }
    }

    /// Puts a thing on the ground, unless it would cut a room off.
    fn set_down(&self, site: &mut Site, p: [i32; 3], what: String) -> bool {
        let rooms = |been: &BTreeSet<[i32; 2]>| self.rooms.iter().filter(|r| been.iter().any(|q| inside(r.rect, q[0], q[1]))).count();
        let before = rooms(&self.reached(site));
        site.put(p, what);
        let ok = rooms(&self.reached(site)) == before;
        if !ok {
            site.put(p, "");
        }
        ok
    }

    fn beside_door(&self, site: &Site, [x, y, z]: [i32; 3]) -> bool {
        Dir::ALL.iter().any(|d| {
            let s = d.step();
            (-1..=1).any(|k| {
                let q = [x + s[0] + k * s[1], z + s[1] + k * s[0]];
                self.room_at(q[0], q[1]).is_some() && !site.blocks.contains_key(&[q[0], y + 1, q[1]]) || site.blocks.get(&[q[0], y, q[1]]).is_some_and(|s| s.contains("door"))
            })
        })
    }

    /// Piers and pointed arches two columns into the court, a gallery over
    /// them behind a rail.
    fn arcade_side(&self, site: &mut Site, d: Dir) {
        let (g, e) = (self.ground, &self.earth);
        let [x0, z0, x1, z1] = self.court;
        // The line of the piers, as the court sees it.
        let w = match d {
            Dir::North => Wall { left: [x0, z0 + 1], out: Dir::South, width: x1 - x0 + 1 },
            Dir::South => Wall { left: [x1, z1 - 1], out: Dir::North, width: x1 - x0 + 1 },
            Dir::West => Wall { left: [x0 + 1, z1], out: Dir::East, width: z1 - z0 + 1 },
            Dir::East => Wall { left: [x1 - 1, z0], out: Dir::West, width: z1 - z0 + 1 },
        };
        // Its ends stop at the arcades it meets.
        let cut = |s: Dir| if self.arcade.contains(&s) { 1 } else { i32::from(self.stairs == Some(s)) };
        let (from, to) = (cut(w.along().back()), w.width - 1 - cut(w.along()));
        let n = ((to - from) / 3).max(1);
        // Piers shared out, the openings two or three wide.
        let pier: Vec<i32> = (0..=n).map(|k| from + (to - from) * k / n).collect();
        for i in from..=to {
            for y in g..g + STOREY {
                let p = w.at(i, y, 0);
                if site.blocks.get(&p).is_none_or(|s| !s.contains(e.arch)) {
                    site.put(p, if y >= g + 3 || pier.contains(&i) { e.arch } else { "" });
                }
            }
            for k in [0, -1] {
                site.fill(w.at(i, g + STOREY - 1, k), e.roof);
            }
        }
        // Slim columns between the ends, each on its base.
        for &i in &pier[1..pier.len() - 1] {
            for (u, part) in ["_with_sandstone_base", "", "_with_sandstone_doric_capital"].into_iter().enumerate() {
                if u < 2 || !site.blocks.get(&w.at(i, g + 2, 0)).is_some_and(|s| s.contains("arch")) {
                    site.put(w.at(i, g + u as i32, 0), format!("sandstone_column{}_pillar[layer=2,waterlogged=false]", if u == 1 { "_with_sandstone_doric_capital" } else { part }));
                }
            }
            site.put(w.at(i, g + 2, 0), e.arch);
        }
        for p in pier.windows(2) {
            let open = p[1] - p[0] - 1;
            if (1..=2).contains(&open) {
                arch(site, e.arch, &w, p[0] + 1, g + 2, open, 0);
            } else if open == 3 {
                arch(site, e.arch, &w, p[0] + 1, g + 2, 3, 0);
            }
            if self.lit {
                site.put(w.at((p[0] + p[1]) / 2, g + STOREY - 2, -1), "hanging_oil_lamp[facing=down,light=3,offset_toggle=false,waterlogged=false]");
            }
        }
        for i in from..=to {
            // The walk's ceiling, its beams, the rail of the gallery.
            site.put(w.at(i, g + STOREY - 1, -1), e.roof);
            site.fill(w.at(i, g + STOREY - 2, -1), beam(self.wood, w.out));
            site.fill(w.at(i, g + STOREY, 0), if pier.contains(&i) { e.arch.to_owned() } else { format!("horizontal_fancy_wood_railing[facing={},half=bottom,open=true,powered=false,waterlogged=false]", w.out.back().name()) });
        }
        // Upstairs, posts and a roof of boards over the gallery, where the
        // wall behind goes that high.
        let high = g + 2 * STOREY - 2;
        let clear = (from..=to).all(|i| (0..5).all(|u| (-1..=0).all(|d| u == 0 && d == 0 || !site.blocks.contains_key(&w.at(i, g + STOREY + u, d)))) && site.blocks.get(&w.at(i, high + 1, -2)).is_some_and(|s| walled(s)));
        if clear && to - from >= 4 {
            for i in from..=to {
                if pier.contains(&i) {
                    for y in g + STOREY..=high {
                        site.put(w.at(i, y, 0), post(self.wood, 2));
                    }
                } else {
                    site.put(w.at(i, high, 0), beam(self.wood, w.along()));
                }
                for d in [0, -1] {
                    site.put(w.at(i, high + 1, d), slab(BOARD, 2, "bottom"));
                }
            }
        }
        // Tiles low on the wall behind.
        for i in from..=to {
            let p = w.at(i, g, -2);
            if site.blocks.get(&p).is_some_and(|s| [e.wall, e.worn, e.foot].contains(&s.trim_start_matches("conquest:"))) {
                site.put(p, "gold_blue_arabian_mosaic");
            }
        }
    }

    /// Life on the roofs: a slatted shade with a divan under it, or a cloth
    /// on four posts, rugs aired over the parapet, jars, cushions.
    fn terraces(&self, site: &mut Site, faces: &[Face]) {
        for (k, r) in self.rooms.iter().enumerate() {
            let y = self.top(k);
            let [x0, z0, x1, z1] = r.rect;
            if r.fence || x1 - x0 < 2 || z1 - z0 < 2 {
                continue;
            }
            let c = site.chance([x0, y, z0], 570);
            // Boards underfoot, for a few.
            if self.wealth > 0 && self.wood == DARK && site.chance([x0, y, z0], 574) < 0.4 {
                for x in x0 + 1..x1 {
                    for z in z0 + 1..z1 {
                        site.put([x, y - 1, z], format!("{BOARD}s"));
                    }
                }
            }
            let (a, b) = ([x0 + 1, z0 + 1], [(x0 + 5).min(x1 - 1), (z0 + 4).min(z1 - 1)]);
            let used = c < [0.5, 0.65, 0.75][self.wealth as usize] && (!self.wind || k > 0) && x1 - x0 >= 4 && z1 - z0 >= 4;
            if used {
                let cloth = (c < 0.36).then(|| CLOTHS[(site.chance([x0, y, z0], 571) * CLOTHS.len() as f64) as usize % CLOTHS.len()]);
                shade(site, [a[0], a[1], b[0], b[1]], y, self.wood, cloth);
            }
            let rugs = ["red_oriental_carpet", "kilim_rug", "berber_rug", "kazakh_rug", "blue_nain_rug", "red_pazyryk_rug"];
            let rug = rugs[(site.chance([x0, y, z0], 575) * 6.0) as usize % 6];
            if !used && site.chance([x0, y, z0], 576) < 0.8 {
                for x in (x1 - 3).max(x0 + 1)..x1 {
                    for z in (z1 - 2).max(z0 + 1)..z1 {
                        if site.blocks.get(&[x, y - 1, z]).is_some_and(|s| walled(s) || s.ends_with("planks")) {
                            site.fill([x, y, z], format!("{rug}_cover"));
                        }
                    }
                }
            }
            let jars = ["large_amphora", "clay_pot", "woven_basket", "large_clay_pot", "crate_of_grapes", "burlap_sack", "red_cushion", "berber_pillow", "tall_woven_basket", "terracotta_urn"];
            for x in x0 + 1..x1 {
                for z in z0 + 1..z1 {
                    let edge = x == x0 + 1 || x == x1 - 1 || z == z0 + 1 || z == z1 - 1;
                    let p = [x, y, z];
                    let door = Dir::ALL.iter().any(|d| {
                        let q = [x + d.step()[0], z + d.step()[1]];
                        site.blocks.get(&[q[0], y, q[1]]).is_some_and(|s| s.contains("door") || s.contains("stairs")) || !site.blocks.contains_key(&[q[0], y, q[1]]) && !site.blocks.contains_key(&[q[0], y - 1, q[1]])
                    });
                    if edge && !door && site.chance(p, 572) < 0.3 && site.blocks.contains_key(&[x, y - 1, z]) {
                        site.fill(p, thing(jars[(site.chance(p, 573) * 10.0) as usize % 10], Dir::South));
                    }
                }
            }
        }
        // Rugs and washing hung to air from the parapets.
        for f in faces {
            let w = &f.wall;
            if self.rooms[f.room].fence || w.width < 5 || site.chance(w.at(1, f.hi, 0), 577) > 0.4 {
                continue;
            }
            let of = ["red_oriental_carpet", "blue_nain_rug", "white_canvas", "red_oriental_carpet", "nahavand_rug", "blue_nain_rug", "white_canvas", "red_pazyryk_rug"][(site.chance(w.at(2, f.hi, 0), 578) * 8.0) as usize % 8];
            let at = 1 + (site.chance(w.at(3, f.hi, 0), 579) * (w.width - 4) as f64) as i32;
            for i in at..at + 2 {
                if (-1..2).all(|u| Dar::clear(site, w, i, f.hi - u, 1) && (u < 0 || self.solid(site, w, i, f.hi - u))) {
                    if !site.blocks.get(&w.at(i, f.hi + 1, 0)).is_some_and(|s| walled(s)) {
                        continue;
                    }
                    for u in -1..2 {
                        site.put(w.at(i, f.hi - u, 1), sheet(of, w.out, 1));
                    }
                }
            }
        }
    }

    /// A tower that takes the wind down into the rooms: a shaft, slits on
    /// its four sides, the ends of its poles, a cap that overhangs.
    fn wind_tower(&self, site: &mut Site) {
        let e = &self.earth;
        let Some(k) = (0..self.rooms.len()).filter(|&k| { let r = self.rooms[k]; !r.fence && r.rect[2] - r.rect[0] >= 4 && r.rect[3] - r.rect[1] >= 4 }).max_by_key(|&k| self.rooms[k].storeys) else { return };
        let r = self.rooms[k].rect;
        let y = self.top(k);
        let (x, z) = ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2);
        let (shaft, vent) = (shaft(site.seed), 4);
        for u in -1..shaft + vent + 2 {
            for dx in -2..=2i32 {
                for dz in -2..=2i32 {
                    let p = [x + dx, y + u, z + dz];
                    let (a, b) = (dx.abs().max(dz.abs()), dx.abs().min(dz.abs()));
                    if a < 2 && u >= 0 {
                        // Its two walls cross inside, so that no light comes
                        // through.
                        site.put(p, if u < 0 || dx == 0 || dz == 0 { e.worn } else { "" });
                        continue;
                    }
                    if u < shaft || u >= shaft + vent || b == 2 {
                        site.put(p, e.wall);
                    } else if a == 2 {
                        let out = Dir::ALL.into_iter().find(|d| [2 * d.step()[0], 2 * d.step()[1]] == [if dx.abs() == 2 { dx } else { 0 }, if dz.abs() == 2 { dz } else { 0 }]).unwrap();
                        site.put(p, if u == shaft + vent - 1 { format!("{}_gothic_arch[facing={},shape=one]", e.arch, out.left().name()) } else { format!("{}_arrowslit[facing={},waterlogged=false]", e.arch, out.name()) });
                    }
                }
            }
        }
        let cap = y + shaft + vent + 2;
        for dx in -3..=3i32 {
            for dz in -3..=3i32 {
                let a = dx.abs().max(dz.abs());
                if a < 3 {
                    site.put([x + dx, cap, z + dz], slab(e.wall, 4, "bottom"));
                }
            }
        }
        for d in Dir::ALL {
            let s = d.step();
            for k in [-1, 1] {
                for u in [shaft - 1, shaft + vent] {
                    site.fill([x + 3 * s[0] + k * s[1], y + u, z + 3 * s[1] + k * s[0]], stub(self.wood, d));
                }
            }
        }
    }

    /// The ground-floor columns one can walk to from the lane, through the
    /// door: every room's, if the plan is sound.
    pub fn reached(&self, site: &Site) -> BTreeSet<[i32; 2]> {
        let w = self.side(self.front);
        let g = self.ground;
        let free = |x: i32, z: i32| {
            let ok = |s: Option<&String>| s.is_none_or(|s| s.contains("door") || s.contains("vertical_slab") || s.contains("slab[layers=3") || s.contains("arch") || s.contains("_cover") || s.contains("mosaic_slab") || s.contains("lamp") || s.contains("beam") || s.contains("lantern"));
            ok(site.blocks.get(&[x, g, z])) && ok(site.blocks.get(&[x, g + 1, z]))
        };
        let p = w.at(self.door, 0, 0);
        let mut seen = BTreeSet::from([[p[0], p[2]]]);
        let mut next = VecDeque::from([[p[0], p[2]]]);
        while let Some([x, z]) = next.pop_front() {
            for d in Dir::ALL {
                let q = [x + d.step()[0], z + d.step()[1]];
                if self.has(q[0], q[1]) && !seen.contains(&q) && free(q[0], q[1]) {
                    seen.insert(q);
                    next.push_back(q);
                }
            }
        }
        seen
    }
}

/// Whether a column of a room's wall stands over something lower outside it,
/// so that it carries a parapet.
fn y_edge(dar: &Dar, k: usize, x: i32, z: i32) -> bool {
    let top = dar.top(k);
    !dar.rooms[k].fence
        && (-1..=1).any(|dx| {
            (-1..=1).any(|dz| {
                let q = [x + dx, z + dz];
                !dar.has(q[0], q[1]) || dar.room_at(q[0], q[1]).is_none_or(|j| dar.top(j) < top)
            })
        })
}

pub fn door(kind: &str, facing: Dir, half: &str, hinge: &str) -> String {
    format!("{kind}[facing={},half={half},hinge={hinge},open=false,powered=false]", facing.name())
}

pub const CLOTHS: [&str; 5] = ["orange_canvas", "red_canvas", "white_canvas", "yellow_canvas", "blue_canvas"];

/// The cloth of a strip: every other one white, but for a white cloth's.
pub fn strip(cloth: &'static str, k: i32) -> &'static str {
    if k.rem_euclid(2) == 0 { cloth } else if cloth == "white_canvas" { "light_gray_canvas" } else { "white_canvas" }
}

/// A shade on four posts: beams from post to post, and over them slats of
/// dark wood, or strips of cloth. A rug and
/// cushions under it.
pub fn shade(site: &mut Site, [x0, z0, x1, z1]: [i32; 4], y: i32, wood: &str, cloth: Option<&'static str>) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            let (ex, ez) = (x == x0 || x == x1, z == z0 || z == z1);
            if ex && ez {
                // (A thinner post stops short of the beams beside its head.)
                for u in 0..3 {
                    site.put([x, y + u, z], post(wood, 2));
                }
            } else {
                if ex || ez {
                    site.put([x, y + 2, z], beam(wood, if ez { Dir::East } else { Dir::South }));
                }
                if site.chance([x, y, z], 581) < 0.3 && ez != ex {
                    site.fill([x, y, z], thing(["red_cushion", "berber_pillow", "linen_cushion", "blue_cushion"][(site.chance([x, y, z], 582) * 4.0) as usize % 4], Dir::South));
                } else if !ex && !ez {
                    site.fill([x, y, z], "red_oriental_carpet_cover");
                }
            }
            match cloth {
                None if (x - x0) % 2 == 0 || ex => site.put([x, y + 3, z], format!("{wood}_horizontal[activated=1,facing=south,type=bottom]")),
                None => {}
                Some(c) => site.put([x, y + 3, z], slab(strip(c, x - x0), 1, "bottom")),
            }
        }
    }
}

/// A thing that stands on the ground, turned toward `to` where it has a
/// face.
pub fn thing(what: &str, to: Dir) -> String {
    let f = to.name();
    match what {
        "small_bench" => format!("small_bench[facing={f},offset_toggle=false,shape=one]"),
        "burlap_sack" => format!("burlap_sack[facing={f},offset_toggle=false,toggle=2]"),
        "commercial_amphora" => format!("commercial_amphora[facing={f},offset_toggle=false,toggle=2,waterlogged=false]"),
        "small_hand_cart" => format!("small_hand_cart[facing={f},offset_toggle=false,toggle=1]"),
        "crate_of_apples" | "crate_of_cabbages" | "crate_of_grapes" | "crate_of_beetroot" => format!("{what}[facing={f},offset_toggle=false,toggle=1]"),
        "large_amphora" | "large_clay_pot" | "clay_pot" | "terracotta_urn" | "clay_jug" | "amphora" => format!("{what}[offset_toggle=false]"),
        _ => what.to_owned(),
    }
}

/// A date palm: a stem still rough with the feet of its old leaves, that
/// leans as it grows, a crown that arches and hangs, bunches of dates under
/// it.
pub fn palm(site: &mut Site, [mut x, y, mut z]: [i32; 3], high: i32) {
    let root = [x, y, z];
    let lean = Dir::ALL[(site.chance(root, 583) * 4.0) as usize % 4];
    let bends = if site.chance(root, 584) < 0.25 && high > 7 { 1 } else { 0 };
    let quarter = |f: Dir| format!("palm_log_vertical_quarter[facing={},layer=3,waterlogged=false]", f.name());
    let mut u = -1;
    let mut bent = 0;
    while u < high {
        // Where it leans: against one side of its block, then against the
        // near side of the next.
        if bent < bends && u == (bent + 1) * (high - 2) / (bends + 1) {
            let s = lean.step();
            let next = [x + s[0], z + s[1]];
            if (0..3).all(|k| !site.blocks.contains_key(&[next[0], y + u + k, next[1]])) {
                site.put([x, y + u, z], quarter(lean.left()));
                site.put([next[0], y + u + 1, next[1]], quarter(lean));
                // (The two halves meet over the edge between the blocks.)
                site.put([x, y + u + 1, z], quarter(lean.left()));
                [x, z] = next;
                u += 2;
                bent += 1;
                continue;
            }
            bent += 1;
        }
        // (The crown grows out of a thicker head.)
        site.put([x, y + u, z], if u == high - 2 { "palm_tree_trunk".to_owned() } else { format!("palm_log_pillar[layer={},waterlogged=false]", if u < 1 || u > high - 3 { 3 } else { 2 }) });
        u += 1;
    }
    let leaf = |f: Dir, corner: bool| format!("caribbean_royal_palm_leaves{}[facing={}]", if corner { "_corner" } else { "" }, f.name());
    let t = y + high - 1;
    for d in Dir::ALL {
        let (s, r) = (d.step(), d.left().step());
        site.fill([x + s[0], t, z + s[1]], leaf(d, false));
        site.fill([x + s[0] + r[0], t, z + s[1] + r[1]], leaf(d, true));
        // Dates, or the year's dead leaves, hang under the crown.
        let c = site.chance([root[0] + d as i32, y, root[2]], 580);
        if c < 0.8 {
            site.fill([x + s[0], t - 1, z + s[1]], format!("minecraft:cocoa[age=1,facing={}]", d.back().name()));
        } else {
            site.fill([x + s[0], t - 1, z + s[1]], format!("old_caribbean_royal_palm_leaves[facing={}]", d.name()));
        }
    }
    site.put([x, t + 1, z], "date_palm_leaves[age=0,distance=1,persistent=true]");
}

/// A dome in quarters of a block over a round drum, `r` its radius.
pub fn dome(site: &mut Site, [x, y, z]: [i32; 3], r: f64, of: &str) {
    let n = r.ceil() as i32;
    let mut field: BTreeMap<[i32; 2], i32> = BTreeMap::new();
    for dx in -n..=n {
        for dz in -n..=n {
            let far = ((dx * dx + dz * dz) as f64).sqrt() / (r + 0.3);
            if far < 1.0 {
                // Pointed a little at its crown.
                let h = r * 1.12 * ((1.0 - far * far).sqrt() * 0.88 + (1.0 - far) * 0.18);
                field.insert([dx, dz], (h * 4.0).round().max(1.0) as i32);
            }
        }
    }
    for (&[dx, dz], &h) in &field {
        let low = Dir::ALL.iter().map(|d| field.get(&[dx + d.step()[0], dz + d.step()[1]]).copied().unwrap_or(0)).min().unwrap_or(0);
        let cell = (h - 1) / 4;
        for u in (low / 4 - 1).max(0)..=cell {
            let part = h - 4 * u;
            site.put([x + dx, y + u, z + dz], if part >= 4 { of.to_owned() } else { slab(of, part * 2, "bottom") });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Houses of many sizes, seeds and fortunes on level ground.
    fn houses() -> Vec<(Dar, Site)> {
        let mut all = Vec::new();
        for seed in 0..12 {
            for (n, (w, l)) in [(8, 9), (10, 12), (12, 11), (14, 16), (18, 15), (21, 20)].into_iter().enumerate() {
                for wealth in 0..3 {
                    let front = Dir::ALL[(seed as usize + n) % 4];
                    let dar = Dar::plan(seed, [4, 4, 3 + w, 3 + l], 10, front, wealth, wealth == 2, true);
                    let mut site = Site { seed, ..Site::default() };
                    let street = |_: i32, _: i32| (10, 8);
                    dar.mass(&mut site, &street);
                    dar.dress(&mut site, &street);
                    all.push((dar, site));
                }
            }
        }
        all
    }

    /// The ground floor, to read in a failure.
    fn map(dar: &Dar, site: &Site) -> String {
        let been = dar.reached(site);
        let row = |z: i32| (dar.lot[0]..=dar.lot[2]).map(|x| if been.contains(&[x, z]) { '.' } else if site.blocks.contains_key(&[x, dar.ground, z]) { '#' } else { '?' }).collect::<String>();
        let what: Vec<_> = site.blocks.iter().filter(|(p, _)| p[1] == dar.ground && inside(dar.court, p[0], p[2])).collect();
        (dar.lot[1]..=dar.lot[3]).map(|z| row(z) + "\n").collect::<String>() + &format!("{:?} {what:?}", dar.stairs)
    }

    #[test]
    fn the_same_seed_gives_the_same_house() {
        for ((_, a), (_, b)) in houses().iter().zip(&houses()) {
            assert!(a.blocks == b.blocks);
        }
    }

    #[test]
    fn no_roof_and_no_street_wall_has_a_hole() {
        for (dar, site) in houses() {
            for (k, r) in dar.rooms.iter().enumerate().filter(|(_, r)| !r.fence) {
                for (x, z) in (r.rect[0]..=r.rect[2]).flat_map(|x| (r.rect[1]..=r.rect[3]).map(move |z| (x, z))) {
                    let p = [x, dar.top(k) - 1, z];
                    assert!(site.blocks.contains_key(&p), "lot {:?} seed {}: open roof at {p:?}", dar.lot, site.seed);
                }
            }
            for f in dar.faces().iter().filter(|f| f.onto == Onto::Street) {
                for (i, y) in (0..f.wall.width).flat_map(|i| (dar.ground..f.hi).map(move |y| (i, y))) {
                    let p = f.wall.at(i, y, 0);
                    // (The door stands deep in its bay: its leaf is a block in; a bay's
                    // lattice is a block out.)
                    let shut = (-1..=1).any(|d| site.blocks.contains_key(&f.wall.at(i, y, d)));
                    assert!(shut, "lot {:?} seed {}: open wall at {p:?} wealth {}: {:?}", dar.lot, site.seed, dar.wealth, site.blocks.iter().filter(|(q, _)| (0..3).map(|k| (q[k] - p[k]).abs()).max() < Some(2)).collect::<Vec<_>>());
                }
            }
        }
    }

    #[test]
    fn every_room_is_reached_from_the_lane() {
        for (dar, site) in houses() {
            let been = dar.reached(&site);
            for r in dar.rooms.iter().filter(|r| !r.fence) {
                assert!(been.iter().any(|p| inside(r.rect, p[0], p[1])), "lot {:?} seed {} wealth {}: no way to {:?}\n{}", dar.lot, site.seed, dar.wealth, r.rect, map(&dar, &site));
            }
        }
    }
}
