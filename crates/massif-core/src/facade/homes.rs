//! Plans of cells drawn by the rules of a town's houses: the street house of
//! [`super::House`], the shop and the garden house of [`super::japan`], the
//! closed house of [`super::desert::Dar`]. The village generator lays plans
//! and nothing else, so that a house of a village is one the Building
//! Designer opens: a storey more, a cell less, and the same rules draw it
//! again. What no rule of theirs can hold (a room over nothing, a corner cut
//! from a shop) is drawn cell by cell, in the same wood and the same stone.

use super::cells::{Cells, Columns, Kind, Unit, rectangles};
use super::desert::{Dar, Room, STOREY};
use super::house::Lived;
use super::japan::{BAY, CEDAR, CYPRESS, Machiya, Timber, Yashiki};
use super::street::{chalk, ochre, russet};
use super::desert::side;
use super::{Dir, House, Look, Site, Storey, Top};
use std::collections::{BTreeMap, BTreeSet};

/// What a plan drawn by a town's rules carries beside its cells, as bits:
/// that it is one; the sides that look on open ground, before it is turned
/// (its north is always its front).
pub const RULE: u32 = 1;
pub const WEST: u32 = 2;
pub const EAST: u32 = 4;
pub const SOUTH: u32 = 8;
/// A desert house's tower that catches the wind.
pub const WIND: u32 = 16;
/// A Japanese house raised on its veranda, not a shop.
pub const VERANDA: u32 = 32;

/// A house of a town: its plan, and where it stands.
pub struct Home {
    pub cells: Cells,
    /// Its north-west column once turned, and its floor (a block).
    pub origin: [i32; 3],
    pub turns: u8,
    /// How far its foundation goes down under its floor.
    pub foundation: i32,
}

impl Home {
    /// The home of `cells` on lot `r`, its front to `front`, the first air
    /// over its floor `ground`.
    pub fn on(cells: Cells, r: [i32; 4], front: Dir, ground: i32, foundation: i32) -> Home {
        Home { cells, origin: [r[0], ground - 1, r[1]], turns: front as u8, foundation }
    }

    /// How many columns it covers, across and deep, before it is turned.
    pub fn size(&self) -> [i32; 2] {
        self.cells.across()
    }

    /// The columns it covers.
    pub fn rect(&self) -> [i32; 4] {
        let [w, d] = self.size();
        let (w, d) = if self.turns % 2 == 1 { (d, w) } else { (w, d) };
        [self.origin[0], self.origin[2], self.origin[0] + w - 1, self.origin[2] + d - 1]
    }

    /// The column before its door.
    pub fn door(&self) -> [i32; 2] {
        let blocks = self.cells.build();
        let [w, _] = self.size();
        let door = blocks.iter().filter(|(p, s)| p[1] == 1 && p[2] < 9 && s.contains("_door[")).map(|(p, _)| (p[2], (p[0] - w / 2).abs(), p[0])).min();
        let open = || (1..w - 1).filter(|&x| (1..3).all(|y| (0..3).all(|z| !blocks.contains_key(&[x, y, z])))).min_by_key(|x| (x - w / 2).abs());
        let x = door.map(|d| d.2).or_else(open).unwrap_or(w / 2);
        let front = Dir::ALL[self.turns as usize % 4];
        // (Seen from before it, its west is at the right.)
        let p = side(self.rect(), front).at(w - 1 - x, 0, 1);
        [p[0], p[2]]
    }

    /// Its blocks where it stands.
    pub fn blocks(&self) -> BTreeMap<[i32; 3], String> {
        let mut blocks = self.cells.build();
        found(&mut blocks, self.foundation, &self.cells.foundation());
        let [w, d] = self.size();
        let [ox, oy, oz] = self.origin;
        blocks
            .into_iter()
            .map(|([x, y, z], s)| {
                let [a, b] = match self.turns % 4 {
                    0 => [x, z],
                    1 => [d - 1 - z, x],
                    2 => [w - 1 - x, d - 1 - z],
                    _ => [z, w - 1 - x],
                };
                ([ox + a, oy + y, oz + b], turn_state(&s, self.turns))
            })
            .collect()
    }
}

/// `n` layers of `of` under what stands at height 0.
pub fn found(blocks: &mut BTreeMap<[i32; 3], String>, n: i32, of: &str) {
    let foot: Vec<[i32; 3]> = if n > 0 { blocks.keys().filter(|p| p[1] == 0).copied().collect() } else { Vec::new() };
    for [x, _, z] in foot {
        for y in -n..0 {
            blocks.entry([x, y, z]).or_insert_with(|| of.to_owned());
        }
    }
}

/// Block state `state` turned a quarter clockwise `turns` times (seen from
/// above): its facing, axis, rotation and the sides it joins.
pub fn turn_state(state: &str, turns: u8) -> String {
    let t = (turns % 4) as usize;
    let Some((name, rest)) = state.split_once('[') else { return state.to_owned() };
    if t == 0 {
        return state.to_owned();
    }
    const DIRS: [&str; 4] = ["north", "east", "south", "west"];
    let turned = |d: &str| DIRS.iter().position(|x| *x == d).map(|i| DIRS[(i + t) % 4]);
    let mut out: Vec<String> = rest.trim_end_matches(']').split(',').map(|kv| {
        let Some((k, v)) = kv.split_once('=') else { return kv.to_owned() };
        let key = turned(k).unwrap_or(k);
        let value = match k {
            "facing" => turned(v).unwrap_or(v).to_owned(),
            "axis" if t % 2 == 1 => match v {
                "x" => "z".to_owned(),
                "z" => "x".to_owned(),
                o => o.to_owned(),
            },
            "rotation" => v.parse::<usize>().map_or_else(|_| v.to_owned(), |r| ((r + 4 * t) % 16).to_string()),
            _ => v.to_owned(),
        };
        format!("{key}={value}")
    }).collect();
    out.sort();
    format!("{name}[{}]", out.join(","))
}

/// The side of a plan that looks to `to` once it is turned to `front`.
pub fn turned_from(to: Dir, front: Dir) -> Dir {
    Dir::ALL[(to as usize + 4 - front as usize) % 4]
}

/// The looks of a street's houses: no two plasters alike, most of one stone.
pub(super) fn look(seed: u64) -> Look {
    let of = [ochre(), chalk(), russet(), Look { plaster: "worn_peach_plaster", panel: "gray_plaster_with_tudor", roof: "red_clay_beaver_tail_tiles", mended: "orange_clay_beaver_tail_tiles", ..chalk() }][(seed % 4) as usize];
    let stone = [ochre(), chalk(), of, of][(seed / 4 % 4) as usize];
    Look { stone: stone.stone, worn: stone.worn, foot: stone.foot, ..of }
}

pub(super) fn timber(seed: u64) -> Timber {
    [CYPRESS, Timber { plaster: "yellow_plaster", cloth: "brown_curtain", ..CYPRESS }, CEDAR, Timber { plaster: "light_gray_plaster", ..CEDAR }, Timber { plaster: "brown_plaster", cloth: "brown_curtain", ..CYPRESS }][(seed % 5) as usize]
}

/// A part of a plan: its walls, its storeys, its blocks.
type Part = ([i32; 4], i32, BTreeMap<[i32; 3], String>);

impl Cells {
    pub(super) fn has(&self, bit: u32) -> bool {
        self.rule & RULE != 0 && self.rule & bit != 0
    }

    pub(super) fn bounds(&self) -> [i32; 4] {
        self.at.keys().fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, c| [b[0].min(c[0]), b[1].min(c[2]), b[2].max(c[0]), b[3].max(c[2])])
    }

    pub fn across(&self) -> [i32; 2] {
        let (b, [px, pz]) = (self.bounds(), self.pitch());
        [(b[2] - b[0] + 1) * px + 1, (b[3] - b[1] + 1) * pz + 1]
    }

    /// What is laid under it where the land falls away.
    pub fn foundation(&self) -> String {
        let of = match self.style {
            2 => self.timber().stone,
            3 => "mud_brick",
            _ => self.colours().foot,
        };
        format!("conquest:{of}")
    }

    /// How many storeys of rooms stand on each cell of the ground, if none
    /// hangs over nothing; a passage or an arcade counts where a room is over
    /// it.
    fn stacks(&self) -> Option<BTreeMap<[i32; 2], i32>> {
        let mut out: BTreeMap<[i32; 2], i32> = BTreeMap::new();
        for (c, u) in &self.at {
            if u.kind == Kind::Room || u.kind == Kind::Arch && c[1] == 0 {
                *out.entry([c[0], c[2]]).or_default() += 1;
            } else if u.kind == Kind::Canopy || self.style != 1 && (c[1] > 0 || u.kind != Kind::Garden) {
                return None;
            }
        }
        let stands = |f: i32, c: &[i32; 2]| self.at.get(&[c[0], f, c[1]]).is_some_and(|u| u.kind == Kind::Room || u.kind == Kind::Arch && f == 0);
        (!out.is_empty() && out.iter().all(|(c, &n)| (0..n).all(|f| stands(f, c)))).then_some(out)
    }

    /// The house as its town's rules draw it, if they can.
    pub(super) fn by_rule(&self) -> Option<Site> {
        if self.rule & RULE == 0 {
            return None;
        }
        let mut site = match self.style {
            1 => self.street_house()?,
            2 => self.timber_house()?,
            3 => self.closed_house()?,
            _ => return None,
        };
        site.trim();
        site.blocks.retain(|p, _| p[1] >= 0);
        self.ways(&mut site);
        if self.style != 3 {
            self.climbs(&mut site);
        }
        Some(site)
    }

    /// Every room of the ground is reached from before the door: what stands
    /// in the way is taken away, furniture first, then a wall between rooms;
    /// never a wall of the outside.
    fn ways(&self, site: &mut Site) {
        let through = |s: &String| ["door", "_cover", "carpet", "lamp", "lantern", "layers=", "curtain"].iter().any(|k| s.contains(k));
        let ([px, pz], b, [w, d]) = (self.pitch(), self.bounds(), self.across());
        // Within the plan, its outer walls apart.
        let room = |x: i32, z: i32| self.at.contains_key(&[x.div_euclid(px) + b[0], 0, z.div_euclid(pz) + b[1]]);
        let within = |x: i32, z: i32| (-1..=1).all(|a| (-1..=1).all(|e| [0, 1].iter().all(|k| room(x + a, z + e) || room(x + a - k, z + e) || room(x + a, z + e - k) || room(x + a - k, z + e - k))));
        let cost = |site: &Site, x: i32, z: i32| -> Option<u32> {
            let mut all = 0;
            for y in 1..3 {
                match site.blocks.get(&[x, y, z]) {
                    Some(s) if !through(s) => {
                        let light = ["bed[", "barrel", "furnace", "crafting_table", "pot", "basket", "urn", "amphora", "cushion", "stool", "slab"].iter().any(|k| s.contains(k));
                        all += if light { 1 } else if !within(x, z) { return None } else if s.contains("stairs") || s.contains("log") { 200 } else { 30 };
                    }
                    _ => {}
                }
            }
            Some(all)
        };
        let mut best: BTreeMap<[i32; 2], (u32, [i32; 2])> = BTreeMap::new();
        let mut open = BTreeSet::from([(0u32, [-2, -2], [-2, -2])]);
        while let Some((c, p, from)) = open.pop_first() {
            if best.contains_key(&p) {
                continue;
            }
            best.insert(p, (c, from));
            for s in Dir::ALL.map(Dir::step) {
                let q = [p[0] + s[0], p[1] + s[1]];
                if (-2..w + 2).contains(&q[0]) && (-2..d + 2).contains(&q[1]) && !best.contains_key(&q)
                    && let Some(more) = cost(site, q[0], q[1])
                {
                    open.insert((c + more, q, p));
                }
            }
        }
        for c in self.at.keys().filter(|c| c[1] == 0) {
            let [x, z] = [(c[0] - b[0]) * px, (c[2] - b[1]) * pz];
            let Some((_, mut p)) = (1..px).flat_map(|a| (1..pz).map(move |e| [x + a, z + e])).filter_map(|p| best.get(&p).map(|b| (b.0, p))).min() else { continue };
            while best[&p].1 != p {
                for y in 1..3 {
                    if let Some(s) = site.blocks.get(&[p[0], y, p[1]]).filter(|s| !through(s)) {
                        if s.contains("bed[") {
                            // (Both ends of it: its foot is south of its head.)
                            let other = p[1] + if s.contains("part=head") { 1 } else { -1 };
                            site.blocks.remove(&[p[0], y, other]);
                        }
                        site.blocks.remove(&[p[0], y, p[1]]);
                    }
                }
                p = best[&p].1;
            }
        }
    }

    // ---- Medieval

    /// What storey `f` of a street house is, by what was asked of its cells
    /// and by the house's seed (never by how many storeys there are).
    fn storey(&self, f: i32) -> Storey {
        let asked = self.at.iter().filter(|(c, _)| c[1] == f).map(|(_, u)| u.wall).find(|w| *w > 0);
        match (asked, f) {
            (Some(1), 1..) => Storey::Timber,
            (Some(2), _) => Storey::Plaster,
            (Some(3), _) => Storey::Stone,
            (_, 0) => if self.wealth >= 1.75 { Storey::Stone } else { Storey::Plaster },
            (_, 1) => match self.seed / 16 % 6 {
                0 | 1 if self.wealth >= 1.75 => Storey::Plaster,
                2 if self.wealth >= 2.5 && self.size[1] > 5 => Storey::Balcony,
                _ => Storey::Timber,
            },
            _ => Storey::Timber,
        }
    }

    fn street_house(&self) -> Option<Site> {
        let stacks = self.stacks()?;
        let ([px, pz], ch) = (self.pitch(), self.size[1]);
        if !(5..=8).contains(&ch) || px.min(pz) < 3 {
            return None;
        }
        // An arcade is the whole of the front, one cell deep, under rooms.
        let arches: BTreeSet<[i32; 2]> = self.at.iter().filter(|(_, u)| u.kind == Kind::Arch).map(|(c, _)| [c[0], c[2]]).collect();
        let mut wings: Vec<(i32, [i32; 2], [i32; 2])> = Vec::new();
        let heights: BTreeSet<i32> = stacks.values().copied().collect();
        for n in heights {
            let of: Columns = stacks.iter().filter(|(_, k)| **k == n).map(|(c, _)| *c).collect();
            wings.extend(rectangles(&of).into_iter().map(|(a, b)| (n, a, b)));
        }
        let area = |w: &(i32, [i32; 2], [i32; 2])| (w.2[0] - w.1[0] + 1) * (w.2[1] - w.1[1] + 1);
        let main = (0..wings.len()).max_by_key(|&k| (area(&wings[k]) * wings[k].0, wings[k].0))?;
        let (_, a, b) = wings[main];
        if !arches.is_empty() && !(ch > 5 && b[1] > a[1] && stacks[&a] > 1 && (b[0] - a[0] + 1) * px + 1 >= 9 && arches == (a[0]..=b[0]).map(|x| [x, a[1]]).collect()) {
            return None;
        }
        let door = if arches.is_empty() { self.front()? } else { [a[0], 0, a[1]] };
        let shut: Vec<[[i32; 3]; 2]> = self.at.iter().filter(|(_, u)| u.windows == 1).map(|(c, _)| [[c[0] * px, c[1] * ch, c[2] * pz], [(c[0] + 1) * px, (c[1] + 1) * ch, (c[2] + 1) * pz]]).collect();
        let look = self.colours();
        let mut site = Site { seed: self.seed, ..Site::default() };
        let order = |k: &usize| (wings[*k].0, *k == main, area(&wings[*k]));
        let mut by: Vec<usize> = (0..wings.len()).collect();
        by.sort_by_key(order);
        let mut built: Vec<(usize, House)> = Vec::new();
        for &k in &by {
            let (n, a, b) = wings[k];
            let of = |x: i32, z: i32| (a[0]..=b[0]).contains(&x) && (a[1]..=b[1]).contains(&z);
            // What stands on each side of it, as high as it or higher.
            let beside = |d: Dir| -> bool {
                let s = d.step();
                stacks.iter().any(|(c, &m)| of(c[0], c[1]) && !of(c[0] + s[0], c[1] + s[1]) && stacks.get(&[c[0] + s[0], c[1] + s[1]]).is_some_and(|&o| o >= n || m == 0))
            };
            let seen = |d: Dir| match d {
                Dir::North => true,
                Dir::West => self.has(WEST),
                Dir::East => self.has(EAST),
                Dir::South => self.has(SOUTH),
            };
            let party: Vec<Dir> = Dir::ALL.into_iter().filter(|&d| !seen(d) && self.outer(d, a, b) || beside(d)).collect();
            let fronts: Vec<Dir> = Dir::ALL.into_iter().filter(|d| !party.contains(d) && (seen(*d) || k != main)).collect();
            let size = [(b[0] - a[0] + 1) * px + 1, (b[1] - a[1] + 1) * pz + 1];
            let asked = self.at.iter().filter(|(c, _)| of(c[0], c[2])).map(|(_, u)| u.roof).find(|r| *r > 0);
            let touching = Dir::ALL.into_iter().find(|&d| k != main && beside(d));
            let ends = match (asked, touching) {
                (Some(1), _) => Top::GablesEastWest,
                (Some(2), _) => Top::GablesNorthSouth,
                // (A wing's ridge runs into the house.)
                (_, Some(Dir::North | Dir::South)) => Top::GablesNorthSouth,
                (_, Some(_)) => Top::GablesEastWest,
                _ if size[0] <= 13 && self.seed / 96 % 5 < 3 || size[0] < size[1] - 6 => Top::GablesNorthSouth,
                _ => Top::GablesEastWest,
            };
            let entered = of(door[0], door[2]);
            built.push((k, House {
                corner: [a[0] * px, a[1] * pz],
                size,
                ground: 1,
                storeys: (0..n).map(|f| (self.storey(f), ch)).collect(),
                top: ends,
                look,
                arcade: if entered && !arches.is_empty() { vec![Dir::North] } else { Vec::new() },
                dormers: if ends == Top::GablesEastWest && self.dormer { (size[0] - 3) / 6 } else { 0 },
                fronts,
                lit: true,
                lived: Some(Lived { party, porch: pz, door: entered, shut: shut.clone() }),
            }));
        }
        for (_, h) in &built {
            h.build(&mut site, &|_| 1);
        }
        // From a wing to the next: doors, and the wing's ridge over the slope
        // it runs into.
        for (i, (k, h)) in built.iter().enumerate() {
            for (j, _) in &built[i + 1..] {
                let ((n, a, b), (m, c, d)) = (wings[*k], wings[*j]);
                for s in Dir::ALL {
                    let near: Vec<[i32; 2]> = (a[0]..=b[0]).flat_map(|x| (a[1]..=b[1]).map(move |z| [x, z])).filter(|p| { let q = [p[0] + s.step()[0], p[1] + s.step()[1]]; (c[0]..=d[0]).contains(&q[0]) && (c[1]..=d[1]).contains(&q[1]) }).collect();
                    let Some(p) = near.get(near.len() / 2) else { continue };
                    let mid = [p[0] * px + px / 2, p[1] * pz + pz / 2];
                    let wall = match s {
                        Dir::North => [mid[0], p[1] * pz],
                        Dir::South => [mid[0], (p[1] + 1) * pz],
                        Dir::West => [p[0] * px, mid[1]],
                        Dir::East => [(p[0] + 1) * px, mid[1]],
                    };
                    for f in 0..n.min(m) {
                        for (u, e) in [(1, 0), (2, 0), (1, 1), (2, 1), (1, -1), (2, -1)] {
                            site.put([wall[0] + e * s.step()[0], f * ch + u, wall[1] + e * s.step()[1]], "");
                        }
                    }
                    if n == m {
                        self.valley(&mut site, h, s, n * ch + 1);
                    }
                }
            }
        }
        // The rest of the plan: yards, sheds and decks, cell by cell.
        let rest = Cells { at: self.at.iter().filter(|(_, u)| u.kind != Kind::Arch).map(|(c, u)| (*c, *u)).collect(), ..self.clone() };
        for f in 0..=self.at.keys().map(|c| c[1]).max()? {
            rest.open_cells(&mut site, f);
        }
        self.furnish(&mut site);
        // (A room's lamp under the tip of another wing's beam has nothing to
        // hang from.)
        let loose: Vec<[i32; 3]> = site.blocks.iter().filter(|(p, s)| s.contains("hanging=true") && site.blocks.get(&[p[0], p[1] + 1, p[2]]).is_none_or(|o| o.contains("_eighth_slab["))).map(|(p, _)| *p).collect();
        for p in loose {
            site.put(p, "");
        }
        Some(site)
    }

    /// Whether a side of cells `a` to `b` is on the plan's own edge.
    fn outer(&self, d: Dir, a: [i32; 2], b: [i32; 2]) -> bool {
        let r = self.bounds();
        match d {
            Dir::North => a[1] == r[1],
            Dir::South => b[1] == r[3],
            Dir::West => a[0] == r[0],
            Dir::East => b[0] == r[2],
        }
    }

    /// The ridge of wing `h` carried on over the slope of the house it
    /// touches on side `s`: each course until it meets the other's tiles.
    fn valley(&self, site: &mut Site, h: &House, s: Dir, y0: i32) {
        let across = h.wall(s, 0);
        let rise = (across.width + 1) / 2;
        for i in 0..across.width {
            let k = i.min(across.width - 1 - i);
            for e in 1..=k.min(rise) {
                let p = across.at(i, y0 + k, e);
                let l = &h.look;
                let to = if 2 * k + 1 == across.width { None } else if i < across.width / 2 { Some(across.along()) } else { Some(across.along().back()) };
                site.fill(p, match to {
                    None => super::house::ridge_of(l.roof),
                    Some(d) => format!("{}_stairs[facing={},half=bottom,shape=straight]", l.roof, d.name()),
                });
                if k > 0 {
                    site.fill([p[0], p[1] - 1, p[2]], l.planks.to_owned() + "s");
                }
            }
        }
    }

    // ---- Japanese

    fn timber_house(&self) -> Option<Site> {
        let stacks = self.stacks()?;
        let n = *stacks.values().next()?;
        let [x0, z0, x1, z1] = self.bounds();
        if self.pitch() != [BAY; 2] || self.size[1] != 5 || self.at.values().any(|u| u.kind != Kind::Room) {
            return None;
        }
        let whole = (x0..=x1).all(|x| (z0..=z1).all(|z| stacks.get(&[x, z]) == Some(&n)));
        if !whole {
            return self.timber_wings(&stacks);
        }
        let r = [x0 * BAY, z0 * BAY, (x1 + 1) * BAY, (z1 + 1) * BAY];
        let mut site = Site { seed: self.seed, ..Site::default() };
        if self.has(VERANDA) {
            Yashiki { corner: [r[0], r[1]], bays: [x1 - x0 + 1, z1 - z0 + 1], ground: 1, timber: self.timber(), lit: true, front: Dir::North, more: n - 1 }.build(&mut site);
            // (On its own stones, not on the land.)
            let deck = [r[0] - 2, r[1] - 2, r[2] + 2, r[3] + 2];
            for (x, z) in (deck[0]..=deck[2]).flat_map(|x| (deck[1]..=deck[3]).map(move |z| (x, z))) {
                site.fill([x, 0, z], self.timber().stone);
            }
            return Some(site);
        }
        let sides = [(WEST, Dir::West), (EAST, Dir::East), (SOUTH, Dir::South)].into_iter().filter(|(b, _)| self.has(*b)).map(|(_, d)| d).collect();
        self.machiya(r, Dir::North, n, sides, true).build(&mut site);
        self.furnish(&mut site);
        Some(site)
    }

    /// A town house of `n` storeys on the walls `r`.
    fn machiya(&self, r: [i32; 4], front: Dir, n: i32, sides: Vec<Dir>, open: bool) -> Machiya {
        let upper = if n > 2 { 4 } else if n == 2 { [2, 3, 2, 4, 3][(self.seed / 5 % 5) as usize] } else { 0 };
        let deep = if front.axis() == "z" { r[3] - r[1] } else { r[2] - r[0] } + 1;
        Machiya { row: true, front: side(r, front), deep, ground: 1, upper, back: 0, timber: self.timber(), right: (self.seed / 25).is_multiple_of(2), lit: true, more: (n - 2).max(0), open, sides }
    }

    /// A plan that is not one block of one height: town houses or large ones
    /// against each other, each as large as the plan lets it be, the tallest kept whole.
    fn timber_wings(&self, stacks: &BTreeMap<[i32; 2], i32>) -> Option<Site> {
        let bounds = self.bounds();
        let mut left = stacks.clone();
        let mut parts: Vec<([i32; 4], i32)> = Vec::new();
        while !left.is_empty() {
            let mut best: Option<([i32; 4], i32)> = None;
            for (&[x, z], &n) in &left {
                let same = |a: i32, b: i32| left.get(&[a, b]) == Some(&n);
                let mut wide = i32::MAX;
                for d in (0..).take_while(|d| same(x, z + d)) {
                    wide = wide.min((0..).take_while(|a| same(x + a, z + d)).count() as i32);
                    let area = |r: [i32; 4]| (r[2] - r[0] + 1) * (r[3] - r[1] + 1);
                    let r = [x, z, x + wide - 1, z + d];
                    if best.is_none_or(|b| area(r) > area(b.0)) {
                        best = Some((r, n));
                    }
                }
            }
            let (r, n) = best?;
            left.retain(|c, _| c[0] < r[0] || c[0] > r[2] || c[1] < r[1] || c[1] > r[3]);
            parts.push((r, n));
        }
        let drawn: Vec<Part> = parts
            .iter()
            .map(|&(c, n)| {
                // Which of its sides touch no other part.
                let free = |d: Dir| {
                    let s = d.step();
                    (c[1]..=c[3]).flat_map(|z| (c[0]..=c[2]).map(move |x| [x + s[0], z + s[1]])).all(|p| (p[0] >= c[0] && p[0] <= c[2] && p[1] >= c[1] && p[1] <= c[3]) || !stacks.contains_key(&p))
                };
                let first = c[1] == bounds[1];
                let front = if first { Dir::North } else { [Dir::North, Dir::South, Dir::West, Dir::East].into_iter().find(|&d| free(d)).unwrap_or(Dir::North) };
                let edge = |d: Dir| match d {
                    Dir::West => c[0] > bounds[0] || self.has(WEST),
                    Dir::East => c[2] < bounds[2] || self.has(EAST),
                    Dir::South => c[3] < bounds[3] || self.has(SOUTH),
                    Dir::North => true,
                };
                let sides = Dir::ALL.into_iter().filter(|&d| d != front && free(d) && edge(d)).collect();
                let [x, z] = [bounds[0], bounds[1]];
                let r = [(c[0] - x) * BAY, (c[1] - z) * BAY, (c[2] + 1 - x) * BAY, (c[3] + 1 - z) * BAY];
                let mut site = Site { seed: self.seed, ..Site::default() };
                // (A large house keeps its verandas round what is large.)
                let large = (c[2] - c[0]).min(c[3] - c[1]) >= 2;
                if self.has(VERANDA) && large {
                    Yashiki { corner: [r[0], r[1]], bays: [c[2] - c[0] + 1, c[3] - c[1] + 1], ground: 1, timber: self.timber(), lit: true, front, more: n - 1 }.build(&mut site);
                } else {
                    Machiya { row: false, ..self.machiya(r, front, n, sides, first) }.build(&mut site);
                }
                (r, n, site.blocks)
            })
            .collect();
        // What each part shows: nothing of it goes into another, under its
        // roof; on a wall they share, the tallest one's.
        let mut order: Vec<usize> = (0..drawn.len()).collect();
        order.sort_by_key(|&k| (drawn[k].1, std::cmp::Reverse(k)));
        let roofs: Vec<BTreeMap<[i32; 2], i32>> = drawn.iter().map(|(.., b)| b.keys().map(|p| ([p[0], p[2]], p[1])).fold(BTreeMap::new(), |mut m, (c, y)| { let e = m.entry(c).or_insert(y); *e = y.max(*e); m })).collect();
        let on = |r: [i32; 4], x: i32, z: i32| x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3];
        let mut site = Site { seed: self.seed, ..Site::default() };
        for &k in &order {
            for (p, s) in &drawn[k].2 {
                let own = on(drawn[k].0, p[0], p[2]);
                if (0..drawn.len()).all(|o| o == k || own || !on(drawn[o].0, p[0], p[2]) || roofs[o].get(&[p[0], p[2]]).is_none_or(|&y| p[1] > y)) {
                    site.blocks.insert(*p, s.clone());
                }
            }
        }
        if self.has(VERANDA) {
            // (On its own stones, not on the land.)
            for (x, z) in drawn.iter().flat_map(|(r, ..)| (r[0] - 2..=r[2] + 2).flat_map(move |x| (r[1] - 2..=r[3] + 2).map(move |z| (x, z)))) {
                site.fill([x, 0, z], self.timber().stone);
            }
        } else {
            self.furnish(&mut site);
        }
        Some(site)
    }

    // ---- Desert

    fn closed_house(&self) -> Option<Site> {
        let stacks = self.stacks()?;
        let [px, pz] = self.pitch();
        if self.size[1] != STOREY || px.min(pz) < 4 || self.at.values().any(|u| !matches!(u.kind, Kind::Room | Kind::Garden)) {
            return None;
        }
        let [x0, z0, x1, z1] = self.bounds();
        let cols = |a: [i32; 2], b: [i32; 2]| [a[0] * px, a[1] * pz, (b[0] + 1) * px, (b[1] + 1) * pz];
        let lot = cols([x0, z0], [x1, z1]);
        // The highest first: a wall two rooms share is the higher's.
        let mut rooms = Vec::new();
        let heights: BTreeSet<i32> = stacks.values().copied().collect();
        for &n in heights.iter().rev() {
            let of: Columns = stacks.iter().filter(|(_, k)| **k == n).map(|(c, _)| *c).collect();
            rooms.extend(rectangles(&of).into_iter().map(|(a, b)| Room { rect: cols(a, b), storeys: n, fence: false }));
        }
        let yards: Columns = self.at.iter().filter(|(_, u)| u.kind == Kind::Garden).map(|(c, _)| [c[0], c[2]]).collect();
        for (&[x, z], d) in yards.iter().flat_map(|c| Dir::ALL.map(|d| (c, d))) {
            if !self.at.contains_key(&[x + d.step()[0], 0, z + d.step()[1]]) {
                let w = side(cols([x, z], [x, z]), d);
                let (a, b) = (w.at(0, 0, 0), w.at(w.width - 1, 0, 0));
                rooms.push(Room { rect: [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])], storeys: 1, fence: true });
            }
        }
        let covered: BTreeSet<[i32; 2]> = self.at.keys().flat_map(|c| { let r = cols([c[0], c[2]], [c[0], c[2]]); (r[0]..=r[2]).flat_map(move |x| (r[1]..=r[3]).map(move |z| [x, z])) }).collect();
        let gone = (lot[0]..=lot[2]).flat_map(|x| (lot[1]..=lot[3]).map(move |z| [x, z])).filter(|p| !covered.contains(p)).collect();
        let open = rectangles(&yards).into_iter().max_by_key(|(a, b)| (b[0] - a[0] + 1) * (b[1] - a[1] + 1));
        let court = open.map_or([0, 0, -1, -1], |(a, b)| { let r = cols(a, b); [r[0] + 1, r[1] + 1, r[2] - 1, r[3] - 1] });
        // What stands on each side of the court: its storeys, if rooms do all
        // along.
        let along = |d: Dir| -> Option<i32> {
            let (a, b) = open?;
            let row: Vec<[i32; 2]> = match d {
                Dir::North => (a[0]..=b[0]).map(|x| [x, a[1] - 1]).collect(),
                Dir::South => (a[0]..=b[0]).map(|x| [x, b[1] + 1]).collect(),
                Dir::West => (a[1]..=b[1]).map(|z| [a[0] - 1, z]).collect(),
                Dir::East => (a[1]..=b[1]).map(|z| [b[0] + 1, z]).collect(),
            };
            let n = *stacks.get(row.first()?)?;
            row.iter().all(|c| stacks.get(c) == Some(&n)).then_some(n)
        };
        let run = |d: Dir| if d.axis() == "z" { court[2] - court[0] + 1 } else { court[3] - court[1] + 1 };
        let of = Site { seed: self.seed, ..Site::default() };
        let mut stairs = Dir::ALL.into_iter().filter(|&d| along(d) == Some(1) && run(d) > STOREY).collect::<Vec<_>>();
        stairs.sort_by_key(|&d| (d == Dir::North, d as usize));
        let stairs = stairs.first().copied();
        let wealth = (self.wealth - 1.0).round().clamp(0.0, 2.0) as i32;
        let mut arcade = Vec::new();
        for d in Dir::ALL {
            let across = run(d.right());
            if wealth == 2 && along(d).is_some() && stairs != Some(d) && across >= if arcade.contains(&d.back()) { 11 } else { 7 } && run(d) >= 5 {
                arcade.push(d);
            }
        }
        // Its door, in one of the cells of its front.
        let row: Vec<i32> = (x0..=x1).filter(|&x| self.at.contains_key(&[x, 0, z0])).collect();
        let front = side(lot, Dir::North);
        let mut dar = Dar { lot, ground: 1, front: Dir::North, wealth, earth: self.mud_of(), wood: if of.chance([0; 3], 523) < [0.35, 0.6, 1.0][wealth as usize] { super::desert::DARK } else { super::desert::BEAM }, coped: of.chance([0; 3], 524) < [0.0, 0.4, 0.55][wealth as usize] && of.chance([0; 3], 523) < [0.35, 0.6, 1.0][wealth as usize], wind: self.has(WIND) && wealth == 2, lit: true, rooms, court, arcade, door: 0, stairs, party: Vec::new(), gone };
        dar.party = [(Dir::West, WEST), (Dir::East, EAST), (Dir::South, SOUTH)].into_iter().filter(|(_, b)| !self.has(*b)).map(|(d, _)| d).collect();
        let clear = |i: i32| (-1..=1).all(|a| { let p = front.at(i + a, 0, -1); !dar.under_stairs([p[0], p[2]]) });
        let at: Vec<i32> = row.iter().map(|x| lot[2] - (x * px + px / 2)).filter(|&i| clear(i)).collect();
        // (Off the middle, where there is a choice.)
        dar.door = *at.get((of.chance([0; 3], 522) * at.len() as f64) as usize).or(at.first())?;
        let mut site = Site { seed: self.seed, ..Site::default() };
        let street = |_: i32, _: i32| (1, 8);
        dar.mass(&mut site, &street);
        dar.dress(&mut site, &street);
        // (What it sets down by its door stands on a stone of its own: the
        // lane there may be lower than its floor.)
        let set: Vec<[i32; 3]> = site.blocks.iter().filter(|(p, s)| p[1] == 1 && p[2] == lot[1] - 1 && ["pot[", "amphora", "small_bench", "_urn"].iter().any(|k| s.contains(k))).map(|(p, _)| *p).collect();
        for [x, _, z] in set {
            site.fill([x, 0, z], dar.earth.foot);
        }
        Some(site)
    }

    pub(super) fn mud_of(&self) -> super::desert::Earth {
        super::desert::earth(Site { seed: self.seed, ..Site::default() }.chance([0; 3], 520))
    }
}

/// The plan of a closed house of `n` cells across and deep: rooms on the
/// sides of a court, how high by its owner's means, a corner raised.
/// (Below 0: one storey all round.)
pub fn closed_plan(seed: u64, [nx, nz]: [i32; 2], wealth: i32) -> BTreeMap<[i32; 3], Unit> {
    let of = Site { seed, ..Site::default() };
    let c = |k: u64| of.chance([0; 3], k);
    // How many cells deep the rooms are on each side, by `Dir`.
    let mut deep = [0; 4];
    for (a, n) in [(0, nx), (1, nz)] {
        let (lo, hi) = if a == 0 { (Dir::West as usize, Dir::East as usize) } else { (Dir::North as usize, Dir::South as usize) };
        if n >= 4 || n == 3 && c(500 + a) < 0.25 {
            (deep[lo], deep[hi]) = (1, 1);
        } else {
            // One side only: more often the front's.
            let first = if a == 1 { c(502) < 0.75 } else { c(503) < 0.5 };
            deep[if first { lo } else { hi }] = 1;
        }
    }
    let court = [deep[Dir::West as usize], deep[Dir::North as usize], nx - 1 - deep[Dir::East as usize], nz - 1 - deep[Dir::South as usize]];
    let sides: Vec<usize> = (0..4).filter(|&d| deep[d] > 0).collect();
    let mut high = [0; 4];
    for &d in &sides {
        let h = c(510 + d as u64);
        high[d] = match wealth {
            ..0 => 1,
            0 => 1 + i32::from(h < 0.25),
            1 => 1 + i32::from(h < 0.62),
            _ => 2 + i32::from(h < 0.3),
        };
    }
    // The stairs climb to the lowest roof, along the court's longest side.
    let run = |d: usize| if d.is_multiple_of(2) { court[2] - court[0] } else { court[3] - court[1] };
    if let Some(&low) = sides.iter().filter(|&&d| run(d) >= 1).min_by_key(|&&d| (high[d], d == 0)) {
        high[low] = 1;
        if wealth >= 0 && sides.len() > 1 && sides.iter().all(|&d| high[d] == 1) {
            high[*sides.iter().find(|&&d| d != low).unwrap()] = 2;
        }
    }
    let mut out = BTreeMap::new();
    let mut tallest: Option<([i32; 2], i32)> = None;
    for (x, z) in (0..nx).flat_map(|x| (0..nz).map(move |z| (x, z))) {
        if (court[0]..=court[2]).contains(&x) && (court[1]..=court[3]).contains(&z) {
            out.insert([x, 0, z], Unit { kind: Kind::Garden, ..Unit::default() });
            continue;
        }
        let on = [(Dir::North, z < court[1]), (Dir::South, z > court[3]), (Dir::West, x < court[0]), (Dir::East, x > court[2])];
        let of = on.iter().filter(|o| o.1 && deep[o.0 as usize] > 0).map(|o| high[o.0 as usize]);
        // (A corner is of its lower side, but for the one raised.)
        let n = of.min().unwrap_or(1);
        let corner = on.iter().filter(|o| o.1).count() == 2;
        if corner && tallest.is_none_or(|t| n as f64 + c(520 + (x + 7 * z) as u64) > t.1 as f64 + 0.5) {
            tallest = Some(([x, z], n));
        }
        for f in 0..n {
            out.insert([x, f, z], Unit::default());
        }
    }
    if let Some(([x, z], n)) = tallest.filter(|_| wealth >= 0 && c(515) < if wealth == 2 { 0.95 } else { 0.4 }) {
        out.insert([x, n, z], Unit::default());
        if wealth == 2 && n < 3 && c(516) < 0.5 {
            out.insert([x, n + 1, z], Unit::default());
        }
    }
    out
}

/// The plan of a house `n` cells across and deep, `storeys` high; the front
/// row of its ground open under arches, if it has an arcade.
pub fn plain_plan([nx, nz]: [i32; 2], storeys: i32, arcade: bool) -> BTreeMap<[i32; 3], Unit> {
    let mut out = BTreeMap::new();
    for (x, z) in (0..nx).flat_map(|x| (0..nz).map(move |z| (x, z))) {
        for f in 0..storeys {
            out.insert([x, f, z], Unit { kind: if arcade && z == 0 && f == 0 { Kind::Arch } else { Kind::Room }, ..Unit::default() });
        }
    }
    out
}

/// The lengths a row of cells five or six blocks wide can have, and the
/// cell: the longest no longer than `most`.
pub fn cells_of(most: i32, sizes: std::ops::RangeInclusive<i32>) -> Option<(i32, i32)> {
    sizes.filter(|p| *p > 1).filter_map(|size| { let n = (most - 1) / (size - 1); (n > 0).then_some((n, size)) }).max_by_key(|&(n, size)| (n * (size - 1), -(size - 5).abs()))
}

/// Houses of the three towns side by side: as the generator lays them, then
/// each with a storey more, then with a cell of its front less.
pub fn trials(seed: u64) -> super::Scene {
    let mut scene = super::Scene::default();
    let ground = 8;
    let mut z0 = 12;
    for (style, name) in super::STYLES {
        let mut x0 = 12;
        for n in 0..5u64 {
            let s = seed * 31 + n * 7;
            let wealth = [3.0, 2.0, 1.0, 3.0, 2.0][n as usize];
            let (at, size, rule) = match style {
                1 => (plain_plan([[3, 3], [2, 3], [2, 2], [4, 3], [3, 2]][n as usize], [3, 2, 2, 3, 3][n as usize], n == 0 || n == 3), [[5, 6, 5], [6, 5, 5], [5, 5, 5], [5, 6, 5], [5, 6, 6]][n as usize], [WEST, EAST, WEST | EAST | SOUTH, 0, EAST][n as usize]),
                2 => (plain_plan([[3, 4], [2, 4], [4, 4], [6, 4], [3, 5]][n as usize], [2, 1, 2, 1, 2][n as usize], false), [4, 5, 4], if n == 3 { VERANDA } else { 0 }),
                _ => (closed_plan(s, [[4, 4], [3, 3], [2, 2], [4, 5], [3, 4]][n as usize], wealth as i32 - 1), [[5, 5, 5], [5, 5, 5], [5, 5, 5], [5, 5, 5], [6, 5, 5]][n as usize], WEST | EAST | SOUTH | WIND),
            };
            for change in 0..3 {
                let mut at = at.clone();
                let top = at.keys().map(|c| c[1]).max().unwrap();
                if change == 1 {
                    for c in at.keys().filter(|c| c[1] == top).copied().collect::<Vec<_>>() {
                        at.insert([c[0], top + 1, c[2]], Unit::default());
                    }
                } else if change == 2 {
                    let x = at.keys().map(|c| c[0]).max().unwrap();
                    at.retain(|c, _| (c[0], c[2]) != (x, 0));
                }
                let cells = Cells { at, size, style, wealth, jetty: true, dormer: true, stone: false, seed: s, rule: RULE | rule };
                let [w, d] = cells.across();
                let home = Home { cells, origin: [x0, ground - 1, z0 + change * 34], turns: 0, foundation: 2 };
                scene.blocks.extend(home.blocks());
                let (x, z) = (x0 as f64, (z0 + change * 34) as f64);
                let to = [x + w as f64 / 2.0, ground as f64 + 5.0, z + d as f64 / 3.0];
                scene.views.push((format!("u{style}-{n}-{change}"), [x + w as f64 + 9.0, ground as f64 + 26.0, z - 11.0], [to[0], to[1] + 3.0, z + d as f64 / 2.0], 50.0));
                scene.views.push((format!("h{style}-{n}-{change}"), [x - 7.0, ground as f64 + 6.0, z - 13.0], to, 62.0));
            }
            x0 += [30, 30, 28][style as usize - 1];
        }
        for (x, z) in (0..x0 + 6).flat_map(|x| (z0 - 12..z0 + 98).map(move |z| (x, z))) {
            for y in 0..ground {
                scene.blocks.entry([x, y, z]).or_insert_with(|| if y == ground - 1 { "conquest:dirty_dark_gray_limestone_cobbles" } else { "minecraft:dirt" }.to_owned());
            }
        }
        scene.views.push((name.to_lowercase(), [x0 as f64 * 0.4, ground as f64 + 46.0, z0 as f64 - 44.0], [x0 as f64 * 0.45, ground as f64 - 6.0, z0 as f64 + 34.0], 72.0));
        z0 += 110;
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::super::town::{Ask, Town, trial};
    use super::super::{desert_town_on, japanese_town_on, medieval_town_on};
    use super::*;

    fn towns() -> Vec<Town> {
        // (The last two all poor, and all rich.)
        let ask = |seed| Ask { seed, houses: 40, wealth: [0.55, 0.55, 0.55, 0.0, 1.0][seed as usize - 1], slope: 5 };
        (1..6).flat_map(|s| [medieval_town_on(trial(), &ask(s)), japanese_town_on(trial(), &ask(s)), desert_town_on(trial(), &ask(s))]).collect()
    }

    /// Each house of a town, as it is laid, then with a storey more on every
    /// column, then with a cell of its back less.
    fn changed(c: &Cells) -> Vec<Cells> {
        let mut out = vec![c.clone()];
        let rooms = |c: &Cells| c.at.iter().filter(|(_, u)| u.kind == Kind::Room).map(|(p, _)| *p).collect::<Vec<_>>();
        let mut more = c.clone();
        for [x, y, z] in rooms(c) {
            if !c.at.contains_key(&[x, y + 1, z]) {
                more.at.insert([x, y + 1, z], Unit::default());
            }
        }
        out.push(more);
        let mut less = c.clone();
        if let Some([x, _, z]) = rooms(c).into_iter().max_by_key(|p| (p[2], p[0]))
            && z > 0
        {
            less.at.retain(|p, _| (p[0], p[2]) != (x, z));
            out.push(less);
        }
        out
    }

    /// A lamp of a large Japanese house keeps the beam it hangs from when
    /// storeys are added.
    #[test]
    fn a_storey_more_leaves_the_beams_of_the_lamps() {
        for (n, storeys) in [[6, 4], [3, 4], [5, 5]].into_iter().flat_map(|n| (1..4).map(move |k| (n, k))) {
            let c = Cells { at: plain_plan(n, storeys, false), size: [4, 5, 4], style: 2, wealth: 3.0, jetty: true, dormer: true, stone: false, seed: 52, rule: RULE | VERANDA };
            let blocks = c.build();
            let lamps: Vec<_> = blocks.iter().filter(|(_, s)| s.contains("yellow_paper_lantern")).map(|(p, _)| *p).collect();
            let bare: Vec<_> = lamps.iter().filter(|p| !blocks.contains_key(&[p[0], p[1] + 1, p[2]])).collect();
            assert!(!lamps.is_empty() && bare.is_empty(), "{n:?}, {storeys} storeys: {bare:?}");
        }
    }

    /// The jars and benches of a desert town stand on something, by the
    /// doors above their lane as well.
    #[test]
    fn a_jar_by_a_door_stands_on_its_lane() {
        let mut jars = 0;
        for seed in 1..5 {
            let t = desert_town_on(trial(), &Ask { seed, houses: 40, wealth: [0.5, 0.5, 0.0, 1.0][seed as usize - 1], slope: 5 });
            let (blocks, floors) = (t.blocks(), t.floors.iter().copied().collect::<BTreeMap<[i32; 2], i32>>());
            for p in blocks.iter().filter(|(_, s)| ["amphora", "_urn", "clay_pot", "small_bench"].iter().any(|k| s.contains(k))).map(|(p, _)| p) {
                jars += 1;
                assert!(blocks.contains_key(&[p[0], p[1] - 1, p[2]]) || floors.get(&[p[0], p[2]]).is_some_and(|&y| y >= p[1]), "seed {seed}: {p:?} {}", blocks[p]);
            }
        }
        assert!(jars > 40, "{jars}");
    }

    /// Every house keeps its town's rules when a storey is added or a cell
    /// goes: over each of its rooms there is a roof, and one walks in.
    #[test]
    fn a_house_changed_keeps_its_style() {
        let (mut n, mut ruled) = ([0; 4], [0; 4]);
        for t in towns() {
            for h in &t.homes {
                for (k, c) in changed(&h.cells).into_iter().enumerate() {
                    n[c.style as usize] += 1;
                    ruled[c.style as usize] += usize::from(c.by_rule().is_some());
                    assert!(k == 2 && c.style == 1 || c.by_rule().is_some(), "style {} change {k}: {:?}", c.style, c.at.keys().collect::<Vec<_>>());
                    let blocks = c.build();
                    let ([px, pz], ch) = (c.pitch(), c.size[1]);
                    let b = c.bounds();
                    for ([x, z], high) in c.stacks().unwrap_or_default() {
                        for (a, e) in (1..px).flat_map(|a| (1..pz).map(move |e| (a, e))) {
                            let (q, r) = ((x - b[0]) * px + a, (z - b[1]) * pz + e);
                            assert!((high * ch - 1..high * ch + 24).any(|y| blocks.contains_key(&[q, y, r])), "style {} change {k}: no roof over {q} {r} of {:?}", c.style, c.at.keys().collect::<Vec<_>>());
                        }
                    }
                }
            }
        }
        eprintln!("houses {n:?}, by their town's rules {ruled:?}");
        assert!((1..4).all(|s| ruled[s] * 10 >= n[s] * 6), "{ruled:?} of {n:?}");
    }

    /// From the lane, through the door, one gets to every room of the ground.
    #[test]
    fn every_ground_room_is_reached() {
        let through = |s: Option<&String>| s.is_none_or(|s| ["door", "_cover", "carpet", "lamp", "lantern", "layers=", "curtain", "ladder"].iter().any(|k| s.contains(k)));
        let (mut n, mut shut) = ([0; 4], [0; 4]);
        for t in towns() {
            for h in t.homes.iter().filter(|h| h.cells.rule & VERANDA == 0) {
                let c = &h.cells;
                let blocks = c.build();
                let [w, d] = c.across();
                let free = |x: i32, z: i32| (1..3).all(|y| through(blocks.get(&[x, y, z])));
                let mut seen = BTreeSet::from([[-3, -3]]);
                let mut queue = vec![[-3, -3]];
                while let Some([x, z]) = queue.pop() {
                    for s in Dir::ALL.map(Dir::step) {
                        let q = [x + s[0], z + s[1]];
                        if (-3..w + 3).contains(&q[0]) && (-3..d + 3).contains(&q[1]) && free(q[0], q[1]) && seen.insert(q) {
                            queue.push(q);
                        }
                    }
                }
                let ([px, pz], b) = (c.pitch(), c.bounds());
                for [x, _, z] in c.at.keys().filter(|p| p[1] == 0) {
                    n[c.style as usize] += 1;
                    if !(1..px).any(|a| (1..pz).any(|e| seen.contains(&[(x - b[0]) * px + a, (z - b[1]) * pz + e]))) {
                        shut[c.style as usize] += 1;
                        if shut[c.style as usize] < 4 {
                            eprintln!("style {} {:?} cell {x} {z} of {:?}", c.style, c.size, c.at.keys().collect::<Vec<_>>());
                            let mut what: BTreeMap<String, Vec<[i32; 3]>> = BTreeMap::new();
                            for (p, s) in blocks.iter().filter(|(p, s)| (1..3).contains(&p[1]) && p[0] > 0 && p[0] < w - 1 && p[2] >= 0 && p[2] < d - 1 && !through(Some(s))) {
                                what.entry(s.split('[').next().unwrap().to_owned()).or_default().push(*p);
                            }
                            for (s, at) in what {
                                eprintln!("  {s}: {:?}", &at[..at.len().min(14)]);
                            }
                            for z in -1..d + 1 {
                                eprintln!("{}", (-1..w + 1).map(|x| if seen.contains(&[x, z]) { '.' } else if free(x, z) { 'o' } else { '#' }).collect::<String>());
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(shut, [0; 4], "cells no one gets to, of {n:?}");
    }

    /// Nothing of the town stands where one of its houses does, and each has
    /// its door on a lane.
    #[test]
    fn homes_are_not_the_towns() {
        for t in towns() {
            assert!(t.homes.len() > 33, "{} homes", t.homes.len());
            let floors: BTreeMap<[i32; 2], i32> = t.floors.iter().copied().collect();
            for h in &t.homes {
                let blocks = h.blocks();
                assert!(blocks.keys().all(|p| !t.site.blocks.contains_key(p)));
                let d = h.door();
                if h.cells.rule & VERANDA == 0 {
                    let f = floors.get(&d).copied().expect("a lane before its door");
                    assert!((f - h.origin[1] - 1).abs() <= 1, "its door {} over its lane", h.origin[1] + 1 - f);
                }
            }
        }
    }

    /// A poor town and a rich one of each people are told apart by their
    /// plans: how high their houses are, what lies on their roofs, how large
    /// they are.
    #[test]
    fn a_poor_town_is_not_a_rich_one() {
        let ask = |wealth| Ask { seed: 1, houses: 40, wealth, slope: 5 };
        for of in [medieval_town_on, japanese_town_on, desert_town_on] {
            let [poor, any, rich] = [0.0, 0.5, 1.0].map(|w| {
                let t = of(trial(), &ask(w));
                let n = t.homes.len() as f64;
                assert!(n > 25.0, "{n} homes at {w}");
                let high = t.homes.iter().map(|h| 1 + h.cells.at.keys().map(|c| c[1]).max().unwrap()).sum::<i32>() as f64 / n;
                let rooms = t.homes.iter().map(|h| h.cells.at.values().filter(|u| u.kind == Kind::Room).count()).sum::<usize>() as f64 / n;
                let thatch = t.homes.iter().filter(|h| h.blocks().iter().any(|b| b.1.contains("thatch"))).count() as f64 / n;
                (high, rooms, thatch)
            });
            eprintln!("storeys, rooms, thatched: {poor:.2?} {any:.2?} {rich:.2?}");
            assert!(poor.0 < 1.4 && poor.0 + 0.8 < rich.0 && poor.1 * 1.5 < rich.1 && poor.0 < any.0 && any.0 < rich.0);
            assert!(rich.2 == 0.0 && any.2 < 0.35);
        }
    }
}
