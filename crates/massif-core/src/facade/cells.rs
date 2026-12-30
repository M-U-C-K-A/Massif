//! Houses of cells, the Building Designer's, in the mod's blocks: the walls,
//! the openings and the roofs of any plan of cells, in one of the [`STYLES`].
//!
//! Everything is laid in the grid's own columns (cell 0 starts at column 0
//! whatever stands west of it), so that a cell added to the west or the
//! north changes nothing of the rest. Each storey's wall is the outline of
//! its rooms, a post wherever two cells meet; its roofs are one field of
//! heights, one height a column, the highest slope kept where two cross.

use super::house::{LANTERN, Look, dormer};
use super::japan::{self, Fill, Timber, brackets, framed, quarters, steep};
use super::street::{chalk, ochre, russet};
use super::{Dir, Site, Wall};
use std::collections::{BTreeMap, BTreeSet};

/// The styles a house of cells is drawn in, by the number a building keeps.
pub const STYLES: [(u8, &str); 3] = [(1, "Medieval"), (2, "Japanese"), (3, "Desert")];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Room,
    Canopy,
    Arch,
    Garden,
    Terrace,
}

/// A cell, and what was asked of it (0: as the house has it).
#[derive(Debug, Clone, Copy, Default)]
pub struct Unit {
    pub kind: Kind,
    /// 1 timber, 2 plaster, 3 stone.
    pub wall: u8,
    /// 1 none, 2 short, 3 tall.
    pub windows: u8,
    /// 1 its ridge along x, 2 along z, 3 a half hip.
    pub roof: u8,
    /// 1 a kitchen, 2 a bedroom.
    pub room: u8,
}

/// A house of cells.
#[derive(Clone)]
pub struct Cells {
    pub at: BTreeMap<[i32; 3], Unit>,
    /// A cell's size, walls included: cells side by side share a wall.
    pub size: [i32; 3],
    pub style: u8,
    /// 1 to 3.
    pub wealth: f32,
    /// The storeys over the ground stand out over the front and the back.
    pub jetty: bool,
    pub dormer: bool,
    /// Of stone up to its roof: a chapel, a tower.
    pub stone: bool,
    pub seed: u64,
    /// Drawn by the rules of a town's houses where they can be: the bits of
    /// [`super::homes`]. 0: cell by cell.
    pub rule: u32,
}

pub(super) type Columns = BTreeSet<[i32; 2]>;

/// A column of a roof: how high its tiles lie, the side they rise to (none:
/// the ridge), and whether it stands out past a gable.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Slope {
    high: i32,
    up: Option<Dir>,
    over: bool,
    /// The slope as high as it that it meets there, in a valley or (true) on
    /// a hip.
    meets: Option<(Dir, bool)>,
}

impl Slope {
    /// What its stair is of the game's five shapes.
    fn shape(&self) -> &'static str {
        // Whether the other slope rises to the left of this one.
        let turn = |d: Dir| [Dir::North, Dir::West, Dir::South, Dir::East].iter().position(|&o| o == d).unwrap();
        match (self.up, self.meets) {
            (Some(up), Some((other, hip))) if (turn(up) + 1) % 4 == turn(other) => if hip { "outer_left" } else { "inner_left" },
            (Some(up), Some((other, hip))) if (turn(other) + 1) % 4 == turn(up) => if hip { "outer_right" } else { "inner_right" },
            _ => "straight",
        }
    }
}

/// A stretch of wall between two posts.
pub(super) struct Bay {
    /// Its columns, posts apart.
    pub(super) from: i32,
    pub(super) to: i32,
    pub(super) cell: [i32; 3],
}

impl Bay {
    pub(super) fn wide(&self) -> i32 {
        self.to - self.from + 1
    }

    /// The columns in its middle: one, or two where it is even.
    pub(super) fn middle(&self) -> std::ops::RangeInclusive<i32> {
        (self.from + self.to) / 2..=(self.from + self.to + 1) / 2
    }
}

/// The walls round `cols`, each seen from outside, from corner to corner.
pub(super) fn outline(cols: &Columns) -> Vec<Wall> {
    let mut walls = Vec::new();
    for out in Dir::ALL {
        let open = |[x, z]: [i32; 2]| cols.contains(&[x, z]) && !cols.contains(&[x + out.step()[0], z + out.step()[1]]);
        let along = out.left().step();
        for &p in cols.iter().filter(|p| open(**p)) {
            if open([p[0] - along[0], p[1] - along[1]]) {
                continue;
            }
            let at = |k: i32| [p[0] + along[0] * k, p[1] + along[1] * k];
            let width = (1..).find(|&k| !open(at(k))).unwrap();
            // An inner corner is of both its walls.
            let (a, b) = (i32::from(cols.contains(&at(-1))), i32::from(cols.contains(&at(width))));
            walls.push(Wall { left: at(-a), out, width: width + a + b });
        }
    }
    walls
}

/// The cells of a storey as rectangles, the largest there is first.
pub(super) fn rectangles(cells: &Columns) -> Vec<([i32; 2], [i32; 2])> {
    let mut left = cells.clone();
    let mut out = Vec::new();
    while !left.is_empty() {
        let mut best: Option<(i32, [i32; 2], [i32; 2])> = None;
        for &a in &left {
            // As many rows as go on, for each width from this corner.
            let mut rows = i32::MAX;
            for x in a[0].. {
                let down = (0..rows).take_while(|z| left.contains(&[x, a[1] + z])).count() as i32;
                if down == 0 {
                    break;
                }
                rows = down;
                let area = (x - a[0] + 1) * rows;
                if best.is_none_or(|b| area > b.0) {
                    best = Some((area, a, [x, a[1] + rows - 1]));
                }
            }
        }
        let (_, a, b) = best.unwrap();
        left.retain(|c| !(a[0]..=b[0]).contains(&c[0]) || !(a[1]..=b[1]).contains(&c[1]));
        out.push((a, b));
    }
    out
}

impl Cells {
    /// Its blocks: its columns are the grid's times the cells' pitch, its
    /// lowest storey's floor at 0.
    pub fn build(&self) -> BTreeMap<[i32; 3], String> {
        let mut site = Site { seed: self.seed, ..Site::default() };
        if self.at.is_empty() {
            return site.blocks;
        }
        if let Some(site) = self.by_rule() {
            return site.blocks;
        }
        if self.style == 3 {
            return self.of_mud();
        }
        let highest = self.at.keys().map(|c| c[1]).max().unwrap();
        for f in 0..=highest {
            self.roof(&mut site, f);
        }
        let japanese = self.style == 2;
        for f in 0..=highest {
            self.floor(&mut site, f);
            let rooms = self.rooms(f);
            for w in outline(&rooms) {
                // (Before an inner corner stands the other wall.)
                let kept: Vec<_> = [0, w.width - 1].into_iter().flat_map(|i| [w.at(i, 0, 1), w.at(i, 0, 2)]).filter(|p| rooms.contains(&[p[0], p[2]])).flat_map(|p| (0..self.size[1]).map(move |r| [p[0], f * self.size[1] + r, p[2]])).map(|p| (p, site.blocks.get(&p).cloned())).collect();
                if japanese { self.wall_of_paper(&mut site, &w, f) } else { self.wall(&mut site, &w, f) }
                for (p, s) in kept {
                    site.put(p, s.unwrap_or_default());
                }
            }
            self.inner_corners(&mut site, f);
            self.open_cells(&mut site, f);
        }
        if !japanese && self.look_of().1 && !self.stone {
            self.chimney(&mut site);
        }
        self.furnish(&mut site);
        site.trim();
        site.blocks
    }

    pub(super) fn pitch(&self) -> [i32; 2] {
        [(self.size[0] - 1).max(2), (self.size[2] - 1).max(2)]
    }

    pub(super) fn kind(&self, at: [i32; 3]) -> Option<Kind> {
        self.at.get(&at).map(|u| u.kind)
    }

    /// The colours of the house, and whether it has a chimney.
    fn look_of(&self) -> (Look, bool) {
        (self.colours(), self.wealth >= 1.75)
    }

    pub(super) fn colours(&self) -> Look {
        if self.rule > 0 {
            let look = super::homes::look(self.seed);
            // (The poor live under thatch.)
            return if self.wealth < 1.25 { Look { roof: "brown_thatch", mended: "gray_thatch", ..look } } else { look };
        }
        [ochre(), chalk(), russet()][(self.seed % 3) as usize]
    }

    pub(super) fn timber(&self) -> Timber {
        if self.rule > 0 {
            let t = super::homes::timber(self.seed);
            // Thatch and bare boards for the poor, white plaster for the rich.
            return if self.wealth < 1.5 { Timber { tiles: japan::THATCH, plaster: "brown_plaster", boards: japan::CYPRESS.boards, ..t } } else if self.wealth >= 2.5 { Timber { plaster: japan::CEDAR.plaster, ..t } } else { t };
        }
        if self.wealth >= 1.75 { japan::CYPRESS } else { japan::CEDAR }
    }

    /// How far a storey stands out, to the front and the back.
    fn grown(&self, f: i32) -> i32 {
        i32::from(self.style == 1 && self.jetty && f > 0 && !self.stone)
    }

    /// The columns of the cells of `f` that `keep` keeps.
    pub(super) fn columns(&self, f: i32, keep: impl Fn(Kind) -> bool) -> Columns {
        let [px, pz] = self.pitch();
        self.at.iter().filter(|(c, u)| c[1] == f && keep(u.kind)).flat_map(|(c, _)| (0..=px).flat_map(move |x| (0..=pz).map(move |z| [c[0] * px + x, c[2] * pz + z]))).collect()
    }

    /// The columns of a storey's rooms, its jetty's with them.
    pub(super) fn rooms(&self, f: i32) -> Columns {
        let mut cols = self.columns(f, |k| k == Kind::Room);
        if self.grown(f) > 0 {
            for [x, z] in cols.clone() {
                cols.extend([[x, z - 1], [x, z + 1]]);
            }
        }
        cols
    }

    /// The cell behind column `i` of a wall of storey `f`.
    fn behind(&self, w: &Wall, i: i32, f: i32) -> [i32; 3] {
        let [px, pz] = self.pitch();
        let g = if matches!(w.out, Dir::North | Dir::South) { self.grown(f) } else { 0 };
        let p = w.at(i, 0, -1 - g);
        [p[0].div_euclid(px), f, p[2].div_euclid(pz)]
    }

    /// The posts of a wall (its ends, and where two cells meet) and the bays
    /// between them.
    pub(super) fn bays(&self, w: &Wall, f: i32) -> (Vec<i32>, Vec<Bay>) {
        let [px, pz] = self.pitch();
        let on = |i: i32| {
            let p = w.at(i, 0, 0);
            if w.along().axis() == "x" { p[0].rem_euclid(px) == 0 } else { p[2].rem_euclid(pz) == 0 }
        };
        let last = w.width - 1;
        let posts: Vec<i32> = (0..w.width).filter(|&i| i == 0 || i == last || (on(i) && i > 1 && i < last - 1)).collect();
        let bays = posts.windows(2).filter(|p| p[1] - p[0] > 1).map(|p| Bay { from: p[0] + 1, to: p[1] - 1, cell: self.behind(w, (p[0] + p[1]) / 2, f) }).collect();
        (posts, bays)
    }

    /// Where the front door is: in the middle cell of the northernmost row of
    /// rooms on the ground.
    pub(super) fn front(&self) -> Option<[i32; 3]> {
        let ground: BTreeSet<[i32; 2]> = self.at.iter().filter(|(c, u)| c[1] == 0 && u.kind == Kind::Room).map(|(c, _)| [c[2], c[0]]).collect();
        let &[z, x] = ground.first()?;
        let long = (0..).take_while(|k| ground.contains(&[z, x + k])).count() as i32;
        Some([x + (long - 1) / 2, 0, z])
    }

    /// Whether a wall's bay has a door: the house's, or one to a terrace
    /// beside it.
    pub(super) fn door(&self, w: &Wall, b: &Bay) -> bool {
        let [x, f, z] = b.cell;
        if w.out == Dir::North && Some(b.cell) == self.front() {
            return true;
        }
        // (One a room: the first terrace round it.)
        let to = |d: Dir| self.kind([x + d.step()[0], f, z + d.step()[1]]) == Some(Kind::Terrace);
        Dir::ALL.into_iter().find(|&d| to(d)) == Some(w.out)
    }

    /// Whether a light burns in the room of a cell.
    fn awake(&self, site: &Site, cell: [i32; 3]) -> bool {
        site.chance(cell, 400) < 0.6
    }

    // ---- Medieval

    /// What a storey's wall is of: 1 timber, 2 plaster, 3 stone.
    fn finish(&self, cell: [i32; 3]) -> u8 {
        let asked = self.at.get(&cell).map_or(0, |u| u.wall);
        // (Never by how many storeys there are: one added leaves the others
        // as they were.)
        match (asked, cell[1]) {
            _ if self.stone => 3,
            (1..=3, _) => asked,
            (_, 0) if self.wealth >= 1.75 => 3,
            (_, 0) => 2,
            (_, 1) if (self.seed / 3).is_multiple_of(4) => 2,
            _ => 1,
        }
    }

    fn wall(&self, site: &mut Site, w: &Wall, f: i32) {
        let (l, _) = self.look_of();
        let ch = self.size[1];
        let y0 = f * ch;
        let (out, along) = (w.out.name(), w.along().axis());
        let (posts, bays) = self.bays(w, f);
        let beam = |axis: &str| format!("{}[axis={axis}]", l.log);
        // Its courses.
        let of = |i: i32| bays.iter().min_by_key(|b| (b.from - i).max(i - b.to)).map_or([0; 3], |b| b.cell);
        for i in 0..w.width {
            let finish = self.finish(of(i));
            for r in 0..ch {
                let p = w.at(i, y0 + r, 0);
                let end = i == 0 || i == w.width - 1;
                let post = posts.contains(&i);
                let s = match finish {
                    3 if end && r < ch - 1 => l.quoin.to_owned(),
                    3 => {
                        let foot = (y0 + r) as f64;
                        let wet = f == 0 && site.patch(p, 2.4, 11) + site.chance(p, 12) * 0.3 > 0.52 + 0.17 * foot && foot < 3.0;
                        if wet { l.foot } else if site.patch(p, 3.0, 1) > 0.56 + 0.05 * foot { l.worn } else { l.stone }.to_owned()
                    }
                    _ if r == 0 && f == 0 => if site.patch(p, 2.4, 11) > 0.5 { l.foot } else { l.stone }.to_owned(),
                    _ if post && r > 0 && r < ch - 1 => beam("y"),
                    _ if r == 0 || r == ch - 1 => beam(along),
                    2 => if site.patch(p, 2.2, 9) > 0.6 { l.bare } else { l.plaster }.to_owned(),
                    _ => format!("{}_box_frame_1", l.panel),
                };
                site.put(p, s);
            }
        }
        // The braces of the timber bays without a window, all to the middle
        // of the wall; the openings.
        let glazed = |b: &Bay| self.at.get(&b.cell).is_some_and(|u| u.windows != 1) && !self.blind(site, w, b, y0) && b.wide() > 2;
        let open: Vec<bool> = bays.iter().map(glazed).collect();
        for (b, open) in bays.iter().zip(open) {
            let finish = self.finish(b.cell);
            if self.door(w, b) {
                self.doorway(site, w, b, y0, finish);
            } else if open {
                self.window(site, w, b, y0, finish);
            } else if finish == 1 && b.wide() <= ch - 2 {
                let left = b.from + b.to < w.width - 1;
                for (n, i) in (b.from..=b.to).enumerate() {
                    let r = 1 + if left { n as i32 } else { b.wide() - 1 - n as i32 };
                    site.put(w.at(i, y0 + r, 0), format!("{}_diagonal_frame_{}", l.panel, if left { 2 } else { 1 }));
                }
            }
        }
        // The sill stands out; what stands out over the storey below lies on
        // its joists.
        let below = if f > 0 { self.rooms(f - 1) } else { Columns::new() };
        for i in 0..w.width {
            let p = w.at(i, y0, 0);
            if f > 0 && self.finish(of(i)) != 3 {
                site.fill(w.at(i, y0, 1), format!("{}_quarter_slab[facing={out},layer=2,type=bottom]", l.beam));
            }
            let under = w.at(i, 0, -1);
            if f > 0 && !below.contains(&[p[0], p[2]]) && below.contains(&[under[0], under[2]]) {
                let along = if along == "x" { p[0] } else { p[2] };
                if along.rem_euclid(2) == 1 {
                    site.put([p[0], y0 - 1, p[2]], format!("{}_stairs[facing={},half=top,shape=straight]", l.beam, w.out.back().name()));
                    site.fill(w.at(i, y0 - 1, 1), format!("{}_eighth_slab[facing={out},type=top]", l.beam));
                    let here = [p[0], y0 - 2, p[2]];
                    if site.chance(here, 401) < 0.2 {
                        site.fill(here, LANTERN);
                    }
                }
            }
        }
        // The rafters' feet over the posts.
        for &i in &posts {
            let eave = site.blocks.get(&w.at(i, y0 + ch - 1, 1)).is_some_and(|s| s.contains("tiles_stairs"));
            if eave && i > 0 && i < w.width - 1 {
                site.fill(w.at(i, y0 + ch - 2, 1), format!("wooden_fancy_corbel[facing={out},toggle=1]"));
            }
        }
    }

    /// Whether a roof stands before a bay's window.
    fn blind(&self, site: &Site, w: &Wall, b: &Bay, y0: i32) -> bool {
        b.middle().any(|i| (1..self.size[1] - 1).any(|r| site.blocks.contains_key(&w.at(i, y0 + r, 1)) && r < self.size[1] - 2)) || self.chimney_at().is_some_and(|c| c.0 == b.cell && w.out == Dir::South && b.cell[1] == 0)
    }

    fn window(&self, site: &mut Site, w: &Wall, b: &Bay, y0: i32, finish: u8) {
        let (l, _) = self.look_of();
        let ch = self.size[1];
        let top = y0 + ch - 2;
        let tall = self.at.get(&b.cell).is_some_and(|u| u.windows == 3);
        let sill = if tall { y0 + 1 } else { y0 + 2 };
        let (right, left) = (w.along().name(), w.along().back().name());
        let two = b.middle().count() == 2;
        for (n, i) in b.middle().enumerate() {
            for y in sill..=top {
                site.put(w.at(i, y, 0), "");
                site.put(w.at(i, y, -1), l.glass);
            }
            if finish == 3 {
                let (shape, facing) = if two { ("two", if n == 0 { right } else { left }) } else { ("one", right) };
                site.put(w.at(i, top, 0), format!("{}_round_arch[facing={facing},shape={shape}]", l.arch));
                site.put(w.at(i, sill - 1, 1), format!("{}_quarter_slab[facing={},layer=1,type=top]", l.dressed, w.out.name()));
            } else {
                site.fill(w.at(i, sill - 1, 1), format!("{}_lintel[facing={},toggle=1,type=top]", l.beam, w.out.name()));
                if finish == 1 && !tall {
                    site.put(w.at(i, sill - 1, 0), format!("{}_cross_frame", l.panel));
                }
                if !two {
                    for y in sill..=top {
                        site.fill(w.at(i, y, 1), format!("{}[activated=5,facing={}]", l.shutters, w.out.name()));
                    }
                }
            }
        }
        // Its reveal, and shutters folded back beside a wide one.
        for i in [*b.middle().start() - 1, *b.middle().end() + 1] {
            for y in sill - 1..=top {
                site.put(w.at(i, y, -1), if finish == 3 { l.dressed.to_owned() } else { l.planks.to_owned() + "s" });
                if two && finish != 3 && y >= sill {
                    site.fill(w.at(i, y, 1), format!("oak_wood_shutters[facing={},hinge=left,toggle=1]", w.out.back().name()));
                }
            }
        }
    }

    fn doorway(&self, site: &mut Site, w: &Wall, b: &Bay, y0: i32, finish: u8) {
        let (l, _) = self.look_of();
        let i = *b.middle().start();
        for u in 1..=2 {
            let half = if u == 1 { "lower" } else { "upper" };
            site.put(w.at(i, y0 + u, 0), "");
            site.put(w.at(i, y0 + u, 1), "");
            site.put(w.at(i, y0 + u, -1), format!("minecraft:spruce_door[facing={},half={half},hinge=left,open=false,powered=false]", w.out.back().name()));
        }
        let frame = if finish == 3 { l.quoin.to_owned() } else { format!("{}[axis=y]", l.log) };
        for side in [-1, 1] {
            for u in 1..=2 {
                site.put(w.at(i + side, y0 + u, 0), &frame);
            }
            for u in 1..=3 {
                site.put(w.at(i + side, y0 + u, -1), if finish == 3 { l.dressed.to_owned() } else { l.planks.to_owned() + "s" });
            }
        }
        site.put(w.at(i, y0 + 3, -1), if finish == 3 { l.dressed.to_owned() } else { l.planks.to_owned() + "s" });
        if finish == 3 {
            site.put(w.at(i, y0 + 3, 0), format!("{}_round_arch[facing={},shape=one]", l.arch, w.along().name()));
        } else {
            for a in -1..=1 {
                site.put(w.at(i + a, y0 + 3, 0), format!("{}[axis={}]", l.log, w.along().axis()));
            }
        }
        if y0 == 0 {
            site.put(w.at(i, 0, 0), l.dressed);
            for a in -1..=1 {
                site.fill(w.at(i + a, 0, 1), format!("{}_stairs[facing={},half=bottom,shape=straight]", l.dressed, w.out.back().name()));
            }
            // A lantern under the joists beside it.
            let p = w.at(i, 0, 0);
            let k = if (if w.along().axis() == "x" { p[0] } else { p[2] }).rem_euclid(2) == 1 { 0 } else { 1 };
            if self.kind([b.cell[0], 1, b.cell[2]]) == Some(Kind::Room) && self.grown(1) > 0 {
                site.fill(w.at(i + k, self.size[1] - 2, 1), LANTERN);
            }
        }
    }

    // ---- Japanese

    fn wall_of_paper(&self, site: &mut Site, w: &Wall, f: i32) {
        let t = self.timber();
        let ch = self.size[1];
        let y0 = f * ch;
        let [px, pz] = self.pitch();
        let pitch = if w.along().axis() == "x" { px } else { pz };
        let cells: Vec<[i32; 3]> = (0..w.width / pitch).map(|k| self.behind(w, k * pitch + pitch / 2, f)).collect();
        for i in 0..w.width {
            // On stones, or behind the pent roof under it.
            site.put(w.at(i, y0, 0), if f == 0 { t.stone.to_owned() } else { format!("{}[axis={}]", t.log, w.along().axis()) });
        }
        let front = matches!(w.out, Dir::North | Dir::South);
        let bay = |k: i32| Bay { from: k * pitch + 1, to: (k + 1) * pitch - 1, cell: cells[k as usize] };
        let fills: Vec<Fill> = (0..cells.len() as i32)
            .map(|k| {
                let u = self.at[&cells[k as usize]];
                let closed = if u.wall == 1 { Fill::Boards } else { Fill::Plaster };
                if self.door(w, &bay(k)) {
                    Fill::Door
                } else if u.windows == 1 || (1..ch - 2).any(|r| site.blocks.contains_key(&w.at(k * pitch + pitch / 2, y0 + r, 1))) {
                    closed
                } else {
                    match (u.windows, u.wall, (site.chance([cells[k as usize][0], f, cells[k as usize][2]], 402 + w.out as u64) * 4.0) as i32) {
                        (3, ..) => Fill::Shoji,
                        (2, ..) | (0, 1, _) => Fill::Slats,
                        (_, _, 0) => Fill::Lattice,
                        (_, _, 1) if !front => closed,
                        (_, _, 1 | 2) if f > 0 => Fill::Slats,
                        _ => Fill::Shoji,
                    }
                }
            })
            .collect();
        framed(site, &t, w, y0 + 1, ch - 2, true, pitch, &|k| fills[(k as usize).min(fills.len() - 1)], &|k| {
            // (A room one cell deep has no place for a screen.)
            let ([x, _, z], [dx, dz]) = (cells[(k as usize).min(cells.len() - 1)], w.out.back().step());
            self.kind([x + dx, f, z + dz]) == Some(Kind::Room)
        });
        for (k, _) in fills.iter().enumerate().filter(|(_, f)| **f == Fill::Door) {
            // Its screens are open.
            let i = k as i32 * pitch + pitch / 2;
            for u in 1..=2 {
                site.put(w.at(i, y0 + u, -2), "");
            }
            if f == 0 {
                site.fill(w.at(i, 0, 1), format!("{}_slab[layers=4,type=bottom]", t.stone.trim_end_matches('s')));
            }
        }
        // The arms that carry the eaves, in line with the posts.
        let eaves = |i: i32| site.blocks.get(&w.at(i, y0 + ch, 1)).is_some_and(|s| s.contains("tile"));
        let on: Vec<bool> = (0..w.width).map(|i| i % pitch == 0 && eaves(i)).collect();
        brackets(site, &t, w, y0 + ch - 1, &|i| on[i as usize]);
    }

    // ---- Both

    /// The posts in the inner corners of a storey, which no wall has.
    fn inner_corners(&self, site: &mut Site, f: i32) {
        let cols = self.rooms(f);
        let ch = self.size[1];
        for &[x, z] in &cols {
            let has = |a: i32, b: i32| cols.contains(&[x + a, z + b]);
            if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|d| has(d.0, d.1)) && [(1, 1), (-1, 1), (1, -1), (-1, -1)].iter().any(|d| !has(d.0, d.1)) {
                let post = if self.style == 2 { format!("{}[axis=y]", self.timber().log) } else if f == 0 && self.wealth >= 1.75 { self.look_of().0.quoin.to_owned() } else { format!("{}[axis=y]", self.look_of().0.log) };
                for r in 0..ch {
                    site.put([x, f * ch + r, z], &post);
                }
            }
        }
    }

    /// The floors of a storey's rooms.
    fn floor(&self, site: &mut Site, f: i32) {
        let (l, t) = (self.look_of().0, self.timber());
        let s = match (self.style, f) {
            (2, _) => t.planks.to_owned() + "s",
            (_, 0) => l.foot.to_owned(),
            _ => l.planks.to_owned() + "s",
        };
        for [x, z] in self.rooms(f) {
            site.fill([x, f * self.size[1], z], &s);
            if self.style == 2 {
                // Its ceiling, between the plates.
                site.fill([x, (f + 1) * self.size[1] - 1, z], t.planks.to_owned() + "s");
            }
        }
    }

    /// The cells that are not rooms.
    pub(super) fn open_cells(&self, site: &mut Site, f: i32) {
        let ch = self.size[1];
        let y0 = f * ch;
        let (l, t) = (self.look_of().0, self.timber());
        let japanese = self.style == 2;
        let log = if japanese { t.log } else { l.log };
        let (planks, stone) = if japanese { (t.planks, t.stone) } else { (l.planks, l.foot) };
        let rooms = self.rooms(f);
        let [px, pz] = self.pitch();
        // Covered areas: a post at each corner under a plate.
        let canopy = self.columns(f, |k| k == Kind::Canopy);
        for &[x, z] in &canopy {
            site.fill([x, y0, z], if f == 0 { stone.to_owned() } else { planks.to_owned() + "s" });
            if japanese {
                site.fill([x, y0 + ch - 1, z], planks.to_owned() + "s");
            }
        }
        for w in outline(&canopy) {
            for i in 0..w.width {
                let p = w.at(i, 0, 0);
                let corner = p[0].rem_euclid(px) == 0 && p[2].rem_euclid(pz) == 0;
                if corner && !rooms.contains(&[p[0], p[2]]) {
                    for r in 1..ch - 1 {
                        site.put([p[0], y0 + r, p[2]], format!("{log}[axis=y]"));
                    }
                }
                if !rooms.contains(&[p[0], p[2]]) {
                    site.put([p[0], y0 + ch - 1, p[2]], format!("{log}[axis={}]", w.along().axis()));
                }
            }
            if japanese {
                let eaves: Vec<bool> = (0..w.width).map(|i| self.posted(&w, i) && site.blocks.get(&w.at(i, y0 + ch, 1)).is_some_and(|s| s.contains("tile"))).collect();
                brackets(site, &t, &w, y0 + ch - 1, &|i| eaves[i as usize]);
            }
        }
        // Passages: piers under arches, or posts under a beam.
        let arch = self.columns(f, |k| k == Kind::Arch);
        for &[x, z] in &arch {
            site.fill([x, y0, z], stone);
            site.fill([x, y0 + ch - 1, z], planks.to_owned() + "s");
        }
        for w in outline(&arch) {
            for i in 0..w.width {
                let p = w.at(i, 0, 0);
                if rooms.contains(&[p[0], p[2]]) {
                    continue;
                }
                let post = self.posted(&w, i);
                for r in 1..ch {
                    let s = match (japanese, post) {
                        (true, true) if r < ch - 1 => format!("{log}[axis=y]"),
                        (true, _) if r >= ch - 1 => format!("{log}[axis={}]", w.along().axis()),
                        (true, _) if r == ch - 2 => t.plaster.to_owned(),
                        (false, true) => if r % 3 == 0 { l.dressed } else { l.quoin }.to_owned(),
                        (false, _) if r == ch - 1 => l.stone.to_owned(),
                        (false, _) if r == ch - 2 => {
                            let pitch = if w.along().axis() == "x" { px } else { pz };
                            let k = i.rem_euclid(pitch) - 1;
                            let (a, b) = (w.along().name(), w.along().back().name());
                            let (shape, facing) = match pitch {
                                4 if k == 0 => ("three", a),
                                4 if k == 1 => ("three_middle", a),
                                4 => ("three", b),
                                _ => ("", a),
                            };
                            if shape.is_empty() { l.dressed.to_owned() } else { format!("{}_round_arch[facing={facing},shape={shape}]", l.arch) }
                        }
                        _ => continue,
                    };
                    site.put([p[0], y0 + r, p[2]], s);
                }
            }
        }
        // Gardens: grass and what grows in it behind a low wall, a gap in the
        // middle of each cell's front.
        let garden = self.columns(f, |k| k == Kind::Garden);
        let edge: BTreeSet<[i32; 2]> = outline(&garden).iter().flat_map(|w| (0..w.width).map(|i| { let p = w.at(i, 0, 0); [p[0], p[2]] }).collect::<Vec<_>>()).collect();
        let north = garden.iter().map(|p| p[1]).min().unwrap_or(0);
        for &[x, z] in garden.iter().filter(|p| !rooms.contains(*p) && !canopy.contains(*p) && !arch.contains(*p)) {
            if edge.contains(&[x, z]) && !(z == north && x.rem_euclid(px) == px / 2) {
                site.fill([x, y0, z], stone);
                site.fill([x, y0 + 1, z], if japanese { t.plaster } else if site.patch([x, 0, z], 2.4, 1) > 0.5 { l.worn } else { l.stone });
                site.fill([x, y0 + 2, z], if japanese { quarters(&t.tiles, 2) } else { format!("{}_slab[layers=2,type=bottom]", l.dressed) });
            } else {
                site.fill([x, y0, z], "minecraft:grass_block[snowy=false]");
                if site.chance([x, 1, z], 403) < 0.45 && !edge.contains(&[x, z]) {
                    let plants = ["lush_grass", "common_meadow_grass", "thick_fern", "lobelia_flowers", "wild_daisy"];
                    site.fill([x, y0 + 1, z], format!("{}[layers=8]", plants[(site.chance([x, 2, z], 404) * 5.0) as usize % 5]));
                }
            }
        }
        // Terraces: a deck on the room below, a rail round it.
        let deck = self.columns(f, |k| k == Kind::Terrace);
        for &[x, z] in &deck {
            site.fill([x, y0, z], planks.to_owned() + "s");
        }
        for w in outline(&deck) {
            for i in 0..w.width {
                let p = w.at(i, 0, 0);
                if rooms.contains(&[p[0], p[2]]) {
                    continue;
                }
                let post = self.posted(&w, i);
                let s = match (japanese, post) {
                    (true, true) => format!("{log}[axis=y]"),
                    (false, true) => l.dressed.to_owned(),
                    _ => format!("{}[facing={},half=bottom,open=true,powered=false,waterlogged=false]", l.baluster, w.out.back().name()),
                };
                if !japanese {
                    site.put([p[0], y0, p[2]], l.dressed);
                    if post {
                        site.put([p[0], y0 + 2, p[2]], format!("{}_capital[facing=flat,type=bottom]", l.dressed));
                    }
                }
                site.put([p[0], y0 + 1, p[2]], s);
            }
        }
    }

    /// Whether two cells meet at column `i` of a wall that is not of rooms.
    fn posted(&self, w: &Wall, i: i32) -> bool {
        let [px, pz] = self.pitch();
        let p = w.at(i, 0, 0);
        if w.along().axis() == "x" { p[0].rem_euclid(px) == 0 } else { p[2].rem_euclid(pz) == 0 }
    }

    /// What is in the rooms: a light under the ceiling, a bed, a table.
    pub(super) fn furnish(&self, site: &mut Site) {
        let [px, pz] = self.pitch();
        let ch = self.size[1];
        for (&at, u) in self.at.iter().filter(|(_, u)| u.kind == Kind::Room) {
            let (x, y, z) = (at[0] * px, at[1] * ch, at[2] * pz);
            // (The ceiling: the floor of the next storey, or boards laid
            // under the roof.)
            let beam = [x + px / 2, y + ch, z + pz / 2];
            let beam = [beam[0], if site.blocks.contains_key(&[beam[0], beam[1] - 1, beam[2]]) { beam[1] - 1 } else { beam[1] }, beam[2]];
            if self.awake(site, at) && site.blocks.get(&beam).is_some_and(|s| s.contains("plank")) {
                site.fill([beam[0], beam[1] - 1, beam[2]], LANTERN);
            }
            if self.stone || self.chimney_at().is_some_and(|c| c.0 == at) {
                continue;
            }
            if u.room == 2 || (u.room == 0 && (at[1] > 0 || site.chance(at, 405) < 0.3)) {
                let color = ["red", "white", "brown"][(self.style as usize).saturating_sub(1).min(2)];
                // (Whole, where neither a wall's reveal nor a stair is.)
                let bed = [(1, 1), (px - 1, 1), (1, pz - 2), (px - 1, pz - 2), (2, 1), (2, pz - 2)].into_iter().find(|&(i, j)| (0..2).all(|k| !site.blocks.contains_key(&[x + i, y + 1, z + j + k])));
                for (k, part) in [(0, "head"), (1, "foot")] {
                    if let Some((i, j)) = bed {
                        site.fill([x + i, y + 1, z + j + k], format!("minecraft:{color}_bed[facing=north,occupied=false,part={part}]"));
                    }
                }
            } else {
                site.fill([x + 1, y + 1, z + 1], "minecraft:furnace[facing=south,lit=false]");
                site.fill([x + 1, y + 1, z + 2], "minecraft:crafting_table");
            }
            site.fill([x + px - 1, y + 1, z + pz - 1], "minecraft:barrel[facing=up,open=false]");
        }
    }

    /// The cell whose back wall has the chimney, and its north-west column.
    fn chimney_at(&self) -> Option<([i32; 3], [i32; 2])> {
        if self.style != 1 || self.stone || self.wealth < 1.75 {
            return None;
        }
        let [px, pz] = self.pitch();
        let c = self.at.iter().filter(|(c, u)| c[1] == 0 && u.kind == Kind::Room).map(|(c, _)| *c).max_by_key(|c| (c[2], -c[0]))?;
        Some((c, [c[0] * px + 1, (c[2] + 1) * pz - 2]))
    }

    fn chimney(&self, site: &mut Site) {
        let Some((_, [x, z])) = self.chimney_at() else { return };
        let (l, _) = self.look_of();
        let columns = [[x, z], [x + 1, z], [x, z + 1], [x + 1, z + 1]];
        let top = site.blocks.keys().filter(|p| columns.contains(&[p[0], p[2]])).map(|p| p[1]).max().unwrap_or(0) + 2;
        for [x, z] in columns {
            for y in 1..=top {
                site.put([x, y, z], l.worn);
            }
            site.put([x, top + 1, z], format!("{}_slab[layers=3,type=bottom]", l.dressed));
        }
    }

    // ---- Roofs

    /// The roofs over the cells of storey `f` that have none above them: how
    /// high each column's lies.
    fn roof(&self, site: &mut Site, f: i32) -> BTreeMap<[i32; 2], Slope> {
        let [px, pz] = self.pitch();
        let japanese = self.style == 2;
        let g = self.grown(f);
        let roofed = |k: Kind| matches!(k, Kind::Room | Kind::Canopy | Kind::Arch);
        let top: BTreeMap<[i32; 2], u8> = self.at.iter().filter(|(c, u)| c[1] == f && roofed(u.kind) && !self.at.contains_key(&[c[0], f + 1, c[2]])).map(|(c, u)| ([c[0], c[2]], u.roof.min(3))).collect();
        // What stands over it: no tile there.
        let mut taken = self.columns(f + 1, |_| true);
        taken.extend(self.rooms(f + 1));
        let mut field: BTreeMap<[i32; 2], Slope> = BTreeMap::new();
        let mut rects = Vec::new();
        for mode in 0..=3 {
            rects.extend(rectangles(&top.iter().filter(|(_, m)| **m == mode).map(|(c, _)| *c).collect()).into_iter().map(|r| (r, mode)));
        }
        // The largest is the main roof; the others are its wings, their ridge
        // away from it.
        let area = |r: &([i32; 2], [i32; 2])| (r.1[0] - r.0[0] + 1) * (r.1[1] - r.0[1] + 1);
        rects.sort_by_key(|(r, _)| -area(r));
        let past = if japanese { 2 } else { 1 };
        let mut wings = Vec::new();
        let mut walls = Columns::new();
        for (n, &((a, b), mode)) in rects.iter().enumerate() {
            let beside = |d: Dir| {
                let [dx, dz] = d.step();
                (a[0]..=b[0]).any(|x| (a[1]..=b[1]).any(|z| (if dx != 0 { x == if dx > 0 { b[0] } else { a[0] } } else { z == if dz > 0 { b[1] } else { a[1] } }) && top.contains_key(&[x + dx, z + dz])))
            };
            let (across, deep) = (b[0] - a[0] + 1, b[1] - a[1] + 1);
            let (ns, we) = (beside(Dir::North) || beside(Dir::South), beside(Dir::West) || beside(Dir::East));
            let along_z = match mode {
                1 => false,
                2 => true,
                // (A wing broader than the main roof is long would stand over
                // it: its ridge runs beside.)
                _ if n > 0 && ns != we => {
                    let span = |z: bool| if z { across * px } else { deep * pz };
                    if span(ns) / 2 > wings.first().map_or(0, |w: &(bool, [i32; 4], [bool; 2], i32, [Dir; 2])| w.3) { !ns } else { ns }
                }
                _ => deep > across,
            };
            let (x0, x1, z0, z1) = (a[0] * px, (b[0] + 1) * px, a[1] * pz - g, (b[1] + 1) * pz + g);
            walls.extend((x0..=x1).flat_map(|x| (z0..=z1).map(move |z| [x, z])));
            // Across the ridge (u) and along it (v).
            let (u0, u1, v0, v1) = if along_z { (x0, x1, z0, z1) } else { (z0, z1, x0, x1) };
            // (An end against a taller wall stops there, with no gable.)
            let against = |d: Dir| {
                let [dx, dz] = d.step();
                (a[0]..=b[0]).all(|x| (a[1]..=b[1]).all(|z| (if dx != 0 { x != if dx > 0 { b[0] } else { a[0] } } else { z != if dz > 0 { b[1] } else { a[1] } }) || self.kind([x + dx, f + 1, z + dz]) == Some(Kind::Room)))
            };
            let into = if along_z { [Dir::South, Dir::North] } else { [Dir::East, Dir::West] };
            let ends = if n == 0 { [true, true] } else if along_z { [!beside(Dir::North), !beside(Dir::South)] } else { [!beside(Dir::West), !beside(Dir::East)] };
            let ends = [ends[0] && !against(into[1]), ends[1] && !against(into[0])];
            let half = (u1 - u0) / 2;
            let sides = if along_z { [Dir::East, Dir::West] } else { [Dir::South, Dir::North] };
            let put = |field: &mut BTreeMap<[i32; 2], Slope>, u: i32, v: i32, s: Slope| {
                let p = if along_z { [u, v] } else { [v, u] };
                if taken.contains(&p) {
                    return;
                }
                match field.get_mut(&p) {
                    // (The boards past a gable give way to a roof.)
                    Some(o) if o.over != s.over => {
                        if o.over {
                            *o = s;
                        }
                    }
                    Some(o) if o.high > s.high => {}
                    // The bottom of a valley.
                    Some(o) if o.high == s.high => o.meets = o.meets.or(s.up.map(|d| (d, false))),
                    _ => _ = field.insert(p, s),
                }
            };
            let slope = |u: i32, v: Option<i32>| -> Slope {
                // From the eaves, and from the nearer end.
                let e = (u - u0).min(u1 - u) + past;
                let up = if e == half + past { None } else { Some(if u - u0 < u1 - u { sides[0] } else { sides[1] }) };
                let near = v.map(|v| if v - v0 < v1 - v { (v - v0 + past, into[0], ends[0]) } else { (v1 - v + past, into[1], ends[1]) }).filter(|n| n.2);
                if japanese {
                    let ridge = if e == half + past { 2 } else { 0 };
                    match near {
                        // Hipped at its foot, a small gable over it.
                        Some((n, dir, _)) if n <= 3 || (e <= 3 && n < e) => {
                            let lift = [3, 2, 2, 1, 1].get(n.max(e) as usize).copied().unwrap_or(0);
                            Slope { high: steep(n.min(e)) + lift, up: Some(if n < e { dir } else { up.unwrap_or(dir) }), over: false, meets: None }
                        }
                        _ => Slope { high: steep(e) + ridge, up, over: false, meets: None },
                    }
                } else {
                    let over = v.is_some_and(|v| v < v0 || v > v1);
                    match near {
                        Some((n, dir, _)) if mode == 3 && half >= 2 && n + half - 3 == e - 1 => Slope { high: e - 1, up, over, meets: Some((dir, true)) },
                        Some((n, dir, _)) if mode == 3 && half >= 2 && n + half - 3 < e - 1 => Slope { high: n + half - 3, up: Some(dir), over, meets: None },
                        _ => Slope { high: e - 1, up, over, meets: None },
                    }
                }
            };
            for u in u0 - past..=u1 + past {
                for v in v0 - if ends[0] { past } else { 0 }..=v1 + if ends[1] { past } else { 0 } {
                    put(&mut field, u, v, slope(u, Some(v)));
                }
            }
            wings.push((along_z, [u0, u1, v0, v1], ends, half, sides));
        }
        // A wing's roof runs on until it meets a higher slope.
        let main = wings.first().map_or(0, |w| w.3);
        for &(along_z, [u0, u1, v0, v1], ends, half, sides) in &wings {
            for (end, from, step) in [(0, v0, -1), (1, v1, 1)] {
                if ends[end] {
                    continue;
                }
                for u in u0 - past..=u1 + past {
                    let e = (u - u0).min(u1 - u) + past;
                    let up = if e == half + past { None } else { Some(if u - u0 < u1 - u { sides[0] } else { sides[1] }) };
                    let high = if japanese { steep(e) + if up.is_none() { 2 } else { 0 } } else { e - 1 };
                    for k in 1..=(half + past + 2).min(main + 1) {
                        let v = from + k * step;
                        let p = if along_z { [u, v] } else { [v, u] };
                        match field.get_mut(&p) {
                            Some(o) if o.high == high && !o.over => {
                                o.meets = o.meets.or(up.map(|d| (d, false)));
                                break;
                            }
                            Some(o) if o.high < high || o.over => _ = field.insert(p, Slope { high, up, over: false, meets: None }),
                            _ => break,
                        }
                    }
                }
            }
        }
        let y = (f + 1) * self.size[1];
        if japanese {
            // The pent roof round a storey that has another over it.
            let under = self.rooms(f);
            let above = self.rooms(f + 1);
            for &[x, z] in under.intersection(&above) {
                for a in -2..=2i32 {
                    for b in -2..=2i32 {
                        let p = [x + a, z + b];
                        let d = a.abs().max(b.abs());
                        if d == 0 || under.contains(&p) || taken.contains(&p) || self.columns_at(p, f) {
                            continue;
                        }
                        let high = if d == 1 { 3 } else { 2 };
                        if field.get(&p).is_none_or(|o| o.high < high) {
                            let up = Dir::ALL.into_iter().find(|n| n.step() == [-a.signum(), 0] && a != 0 || n.step() == [0, -b.signum()] && a == 0);
                            field.insert(p, Slope { high, up, over: false, meets: None });
                        }
                    }
                }
            }
            self.tiles(site, &field, y);
        } else {
            self.stairs(site, &field, &walls, y);
            if self.dormer && self.kind_above(f).is_empty() {
                self.dormers(site, &wings, &field, y);
            }
        }
        field
    }

    /// Whether a cell of storey `f` that is not a room covers a column.
    fn columns_at(&self, [x, z]: [i32; 2], f: i32) -> bool {
        let [px, pz] = self.pitch();
        let on = |v: i32, p: i32| if v.rem_euclid(p) == 0 { vec![v.div_euclid(p), v.div_euclid(p) - 1] } else { vec![v.div_euclid(p)] };
        on(x, px).into_iter().any(|a| on(z, pz).into_iter().any(|b| self.kind([a, f, b]).is_some_and(|k| k != Kind::Garden)))
    }

    /// The cells over storey `f`.
    fn kind_above(&self, f: i32) -> Vec<[i32; 3]> {
        self.at.keys().filter(|c| c[1] > f).copied().collect()
    }

    /// Medieval roofs: stairs of tiles over boards, framed gables, boards
    /// along their edges.
    fn stairs(&self, site: &mut Site, field: &BTreeMap<[i32; 2], Slope>, walls: &Columns, y: i32) {
        let (l, _) = self.look_of();
        let boards = l.planks.to_owned() + "s";
        for (&[x, z], s) in field {
            let p = [x, y + s.high, z];
            let tiles = if site.patch(p, 3.0, 3) > 0.62 { l.mended } else { l.roof };
            site.put(p, match s.up {
                None => format!("{tiles}_slab[layer=2,type=bottom]"),
                Some(d) => format!("{tiles}_stairs[facing={},half=bottom,shape={}]", d.name(), s.shape()),
            });
            if s.over {
                continue;
            }
            // What shows under it from beside: the gable, or the foot of a
            // slope against another.
            let inside = walls.contains(&[x, z]);
            for d in Dir::ALL {
                let q = [x + d.step()[0], z + d.step()[1]];
                let low = match field.get(&q) {
                    Some(o) if !o.over => o.high,
                    _ => -1,
                };
                if s.high < 1 || s.high <= low + 1 {
                    continue;
                }
                let centre = s.up.is_none();
                // (Down to beside the lower tiles: nothing slips by an edge.)
                for u in low.max(0)..s.high {
                    let at = [x, y + u, z];
                    let state = if !inside {
                        boards.clone()
                    } else if self.stone {
                        l.stone.to_owned()
                    } else if u == s.high - 1 || u % 4 == 3 {
                        format!("{}[axis={}]", l.log, d.left().axis())
                    } else if centre && (1..3).contains(&u) && s.high > 3 {
                        l.glass.to_owned()
                    } else {
                        format!("{}_box_frame_1", l.panel)
                    };
                    site.put(at, state);
                }
            }
            // Boards under the tiles, two deep, and a ceiling.
            if s.high >= 1 {
                for u in (s.high - 2).max(0)..s.high {
                    site.fill([x, y + u, z], &boards);
                }
                if inside {
                    site.fill([x, y, z], &boards);
                }
            }
        }
        // The boards along the gables' edges.
        for (&[x, z], s) in field.iter().filter(|(_, s)| s.over && s.high >= 1) {
            let up = s.up.unwrap_or_else(|| Dir::ALL.into_iter().find(|d| field.get(&[x + d.step()[0], z + d.step()[1]]).is_some_and(|o| !o.over)).map_or(Dir::North, |d| d.left()));
            site.fill([x, y + s.high - 1, z], format!("{}_stairs[facing={},half=top,shape=straight]", l.beam, up.back().name()));
        }
    }

    /// Japanese roofs: tiles by the quarter of a block, plaster in the
    /// gables.
    fn tiles(&self, site: &mut Site, field: &BTreeMap<[i32; 2], Slope>, y: i32) {
        let t = self.timber();
        for (&[x, z], s) in field {
            let cell = (s.high - 1).div_euclid(4);
            let low = Dir::ALL.iter().filter_map(|d| field.get(&[x + d.step()[0], z + d.step()[1]])).map(|o| o.high).min().unwrap_or(s.high);
            let gable = s.high - low > 6;
            for u in (low - 1).div_euclid(4).max(0)..cell {
                site.put([x, y + u, z], if !gable || u == cell - 1 { t.tiles.whole.to_owned() } else if s.up.is_none() { format!("{}[axis=y]", t.log) } else { t.plaster.to_owned() });
            }
            site.put([x, y + cell, z], quarters(&t.tiles, s.high - 4 * cell));
        }
    }

    /// Dormers over the front cells of the main roof, where its ridge runs
    /// along the front.
    #[allow(clippy::type_complexity)]
    fn dormers(&self, site: &mut Site, wings: &[(bool, [i32; 4], [bool; 2], i32, [Dir; 2])], field: &BTreeMap<[i32; 2], Slope>, y: i32) {
        let (l, _) = self.look_of();
        let Some(&(false, [u0, u1, v0, v1], _, half, _)) = wings.first() else { return };
        let [px, _] = self.pitch();
        if u1 - u0 < 8 || self.stone {
            return;
        }
        for (out, front) in [(Dir::North, u0), (Dir::South, u1)] {
            let w = if out == Dir::North { Wall { left: [v1, front], out, width: v1 - v0 + 1 } } else { Wall { left: [v0, front], out, width: v1 - v0 + 1 } };
            for k in 0..(v1 - v0) / px {
                let i = k * px + px / 2 - 1;
                // One cell in two, on a slope that nothing crosses.
                if (v1 - v0) / px > 2 && k % 2 == 1 {
                    continue;
                }
                let clear = (-1..=3).all(|a| (0..half.min(4)).all(|d| { let p = w.at(i + a, 0, -d); field.get(&[p[0], p[2]]).is_some_and(|s| s.high == d) }));
                if clear {
                    dormer(&l, site, &w, i, y, half + 1);
                }
            }
        }
    }
}

/// Plans of cells that try every rule: one room, long, tall, corners, a
/// cross, a court, setbacks, and every kind of cell.
pub fn plans() -> Vec<Vec<([i32; 3], Kind)>> {
    use Kind::{Arch, Canopy, Garden, Room, Terrace};
    let rooms = |c: &[[i32; 3]]| c.iter().map(|&a| (a, Room)).collect::<Vec<_>>();
    let mut out = vec![
        rooms(&[[0, 0, 0]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0], [1, 2, 0]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 1, 0], [1, 1, 0], [0, 1, 1]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1], [0, 1, 0], [1, 1, 0], [0, 1, 1], [1, 1, 1], [0, 2, 0], [1, 2, 0]]),
        rooms(&[[1, 0, 0], [0, 0, 1], [1, 0, 1], [2, 0, 1], [1, 0, 2]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 0, 1], [2, 0, 1], [0, 0, 2], [1, 0, 2], [2, 0, 2], [0, 1, 0], [1, 1, 0], [2, 1, 0], [0, 1, 1], [0, 1, 2]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 0, 1], [1, 0, 1], [3, 0, 0], [3, 0, 1], [3, 1, 1], [0, 1, 0], [0, 1, 1]]),
        rooms(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1], [0, 0, 2], [1, 0, 2], [0, 1, 0]]),
        rooms(&[[0, 0, 0], [0, 0, 1], [0, 0, 2], [0, 0, 3], [1, 0, 1], [1, 0, 2], [0, 1, 3]]),
    ];
    out.push(vec![([0, 0, 0], Room), ([1, 0, 0], Room), ([2, 0, 0], Canopy), ([0, 1, 0], Room), ([1, 1, 0], Terrace), ([0, 0, 1], Garden), ([1, 0, 1], Garden)]);
    out.push(vec![([0, 0, 0], Room), ([1, 0, 0], Arch), ([2, 0, 0], Room), ([0, 1, 0], Room), ([1, 1, 0], Room), ([2, 1, 0], Room), ([0, 0, 1], Canopy)]);
    out
}

/// The plans side by side on a square, in every style; their cells five
/// blocks across, or more with other seeds.
pub fn cells(seed: u64) -> super::Scene {
    let mut scene = super::Scene::default();
    let ground = 8;
    let size = 5 + (seed.max(1) - 1) as i32 % 4;
    let mut z0 = 6;
    for (style, name) in STYLES {
        let mut x0 = 6;
        let mut views = Vec::new();
        for (n, plan) in plans().into_iter().enumerate() {
            let c = Cells { at: plan.iter().map(|&(a, kind)| (a, Unit { kind, ..Unit::default() })).collect(), size: [size, 5, size], style, wealth: [3.0, 2.0, 1.0][n % 3], jetty: true, dormer: n % 3 == 0, stone: false, seed: seed + n as u64, rule: 0 };
            let wide = plan.iter().map(|p| p.0[0]).max().unwrap() * (size - 1) + size;
            for ([x, y, z], s) in c.build() {
                scene.blocks.insert([x0 + x, ground + y, z0 + z], s);
            }
            let eye = [x0 as f64 - 5.0, ground as f64 + 5.0, z0 as f64 - 13.0];
            let to = [x0 as f64 + wide as f64 / 2.0, ground as f64 + 5.0, z0 as f64 + 4.0];
            views.push((format!("{}-{n}", name.to_lowercase()), eye, to, 60.0));
            views.push((format!("{}-{n}-above", name.to_lowercase()), [eye[0] + wide as f64 + 9.0, eye[1] + 15.0, eye[2] + 2.0], to, 60.0));
            x0 += wide + 9;
        }
        let wide = x0 as f64;
        views.push((name.to_lowercase(), [wide * 0.5, ground as f64 + 36.0, z0 as f64 - 60.0], [wide * 0.5, ground as f64 + 2.0, z0 as f64 + 4.0], 75.0));
        scene.views.extend(views);
        for x in 0..x0 {
            for z in z0 - 6..z0 + 29 {
                for y in 0..ground {
                    scene.blocks.insert([x, y, z], if y == ground - 1 { "conquest:dirty_dark_gray_limestone_cobbles" } else { "minecraft:dirt" }.to_owned());
                }
            }
        }
        z0 += 35;
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house(plan: &[([i32; 3], Kind)], style: u8, size: i32, roof: u8) -> Cells {
        Cells { at: plan.iter().map(|&(a, kind)| (a, Unit { kind, roof, ..Unit::default() })).collect(), size: [size, 5, size], style, wealth: 2.0, jetty: true, dormer: true, stone: false, seed: 5, rule: 0 }
    }

    /// The screen at the back of a Japanese room stays in the house where a
    /// cell taken away leaves a wing one cell deep.
    #[test]
    fn no_screen_stands_outside_a_shallow_wing() {
        let mut plan: Vec<([i32; 3], Kind)> = (0..2).flat_map(|y| [[0, y, 0], [0, y, 1], [0, y, 2], [1, y, 0], [1, y, 1]]).map(|a| (a, Kind::Room)).collect();
        let outside = |plan: &[([i32; 3], Kind)], rule: u32| Cells { rule, ..house(plan, 2, 4, 0) }.build().into_iter().filter(|(p, s)| (p[0] < 0 || p[2] < 0) && s.ends_with("plaster")).collect::<Vec<_>>();
        // (By the Designer's rules, and by a village's.)
        assert_eq!((outside(&plan, 0), outside(&plan, 13)), (vec![], vec![]));
        plan.extend((0..2).map(|y| ([1, y, 2], Kind::Room)));
        assert_eq!((outside(&plan, 0), outside(&plan, 13)), (vec![], vec![]));
    }

    /// From outside, nothing gets under the roofs of any plan, not even
    /// between two blocks that touch by an edge.
    #[test]
    fn no_roof_of_any_plan_has_a_hole() {
        for (style, _) in STYLES {
            for size in 5..=8 {
                for roof in 0..=3 {
                    for (n, plan) in plans().iter().enumerate() {
                        let c = house(plan, style, size, roof);
                        let blocks = c.build();
                        if style == 3 {
                            // (Flat: each room under a deck or a storey.)
                            for (at, _) in plan.iter().filter(|p| p.1 == Kind::Room) {
                                for (x, z) in (0..size).flat_map(|x| (0..size).map(move |z| (x, z))) {
                                    let p = [at[0] * (size - 1) + x, (at[1] + 1) * 5, at[2] * (size - 1) + z];
                                    assert!(blocks.get(&p).is_some_and(|s| !s.contains('[') || s.contains("log")), "plan {n}, {size} wide: open at {p:?}, {:?}", blocks.get(&p));
                                }
                            }
                            continue;
                        }
                        let fields: Vec<_> = (0..4).map(|f| c.roof(&mut Site::default(), f)).collect();
                        let bound = |k: usize, by: i32| (blocks.keys().map(|p| p[k]).min().unwrap() - by, blocks.keys().map(|p| p[k]).max().unwrap() + by);
                        let (xs, ys, zs) = (bound(0, 1), bound(1, 1), bound(2, 1));
                        let start = [xs.0, ys.1, zs.0];
                        let mut seen = BTreeSet::from([start]);
                        let mut next = vec![start];
                        while let Some(p) = next.pop() {
                            for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1], [1, 1, 0], [-1, 1, 0], [0, 1, 1], [0, 1, -1], [1, -1, 0], [-1, -1, 0], [0, -1, 1], [0, -1, -1]] {
                                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                                if (xs.0..=xs.1).contains(&q[0]) && (ys.0..=ys.1).contains(&q[1]) && (zs.0..=zs.1).contains(&q[2]) && !blocks.contains_key(&q) && seen.insert(q) {
                                    next.push(q);
                                }
                            }
                        }
                        // Under the roof of each room that has one: over its
                        // ceiling.
                        for (&at, _) in plan.iter().map(|(a, k)| (a, k)).filter(|(a, k)| **k == Kind::Room && c.kind([a[0], a[1] + 1, a[2]]).is_none()) {
                            let y = (at[1] + 1) * 5;
                            for x in at[0] * (size - 1) + 1..(at[0] + 1) * (size - 1) {
                                for z in at[2] * (size - 1) + 1..(at[2] + 1) * (size - 1) {
                                    // (Under a storey that stands out over it.)
                                    if c.rooms(at[1] + 1).contains(&[x, z]) {
                                        continue;
                                    }
                                    let s = fields[at[1] as usize].get(&[x, z]).unwrap_or_else(|| panic!("plan {n}, style {style}, {size} wide, roof {roof}: no roof at {x} {z}"));
                                    let top = y + if style == 2 { (s.high - 1).div_euclid(4) } else { s.high };
                                    let open: Vec<_> = (y..top).filter(|&y| seen.contains(&[x, y, z])).collect();
                                    assert!(open.is_empty(), "plan {n}, style {style}, {size} wide, roof {roof}: open at {x} {z}, {open:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// A cell added over one end leaves the other end's storeys as they were.
    #[test]
    fn a_storey_added_changes_nothing_elsewhere() {
        for (style, _) in STYLES {
            for plan in plans() {
                let c = house(&plan, style, 5, 0);
                let blocks = c.build();
                let beds = |part: &str| blocks.values().filter(|s| s.contains("_bed[") && s.contains(part)).count();
                assert_eq!(beds("head"), beds("foot"), "whole beds");
            }
            let long: Vec<_> = (0..4).flat_map(|x| [([x, 0, 0], Kind::Room), ([x, 1, 0], Kind::Room)]).collect();
            let mut more = long.clone();
            more.push(([0, 2, 0], Kind::Room));
            let (a, b) = (house(&long, style, 5, 0).build(), house(&more, style, 5, 0).build());
            let far = |m: &BTreeMap<[i32; 3], String>| m.iter().filter(|(p, _)| p[0] > 8 && p[1] < 10).map(|(p, s)| (*p, s.clone())).collect::<Vec<_>>();
            assert_eq!(far(&a), far(&b));
            assert!(b.keys().map(|p| p[1]).max() > a.keys().map(|p| p[1]).max());
        }
    }
}
