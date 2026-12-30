//! What carries the cells of a building laid over the void: a passage arch
//! where one bridges two parts, brackets where it hangs from a wall, posts
//! where it stands alone, a lantern under a covered way over a street.
//!
//! Only a building the Building Designer marked ([`PARAM`]) gets them:
//! those saved before are laid as they were.

use crate::house::{Style, rule_key, style};
use crate::settlements::{Building, CellKind};
use std::collections::{BTreeMap, BTreeSet};

/// The building's setting that says its cells over the void are carried.
pub const PARAM: &str = "supports";
/// The cell's setting (see [`rule_key`]) that asks for another support than
/// the one its place calls for: a [`Support`]'s number, 0 or none: by itself.
pub const RULE: &str = "support";

/// What stands under a cell over the void.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Support {
    /// A stone arch between the two walls it rests on, 3 high to walk under.
    Arch = 1,
    /// Timber brackets out of the wall it hangs from.
    Brackets = 2,
    /// Timber posts on stone feet, down to the ground.
    Posts = 3,
    /// Nothing: the user took it away.
    None = 4,
}

/// What carries a cell, and what else could.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub support: Support,
    /// What its place calls for, and all that can stand there.
    pub auto: Support,
    pub options: Vec<Support>,
    /// The cells it goes with, from one wall to the other for a bridge: one
    /// support for all of them.
    pub run: Vec<[i32; 3]>,
}

/// The side a wall is on: the axis (0 or 2) and the way along it.
type Side = (usize, i32);
const SIDES: [Side; 4] = [(0, -1), (0, 1), (2, -1), (2, 1)];

fn step(at: [i32; 3], (axis, way): Side) -> [i32; 3] {
    let mut p = at;
    p[axis] += way;
    p
}

/// A building's cells, as its supports see them.
struct Plan<'a> {
    b: &'a Building,
    cells: BTreeMap<[i32; 3], CellKind>,
    ground: i32,
}

impl<'a> Plan<'a> {
    fn new(b: &'a Building) -> Self {
        Self { b, cells: b.cells.iter().map(|c| (c.at, c.kind)).collect(), ground: b.cell_bounds().0[1] }
    }

    fn over_void(&self, at: [i32; 3]) -> bool {
        at[1] > self.ground && self.cells.contains_key(&at) && !self.cells.contains_key(&[at[0], at[1] - 1, at[2]])
    }

    /// Whether the cell under and to the `side` of `at` has a wall there.
    fn wall(&self, at: [i32; 3], side: Side) -> bool {
        let [x, y, z] = step(at, side);
        match self.cells.get(&[x, y - 1, z]) {
            Some(CellKind::Room) => true,
            Some(CellKind::Arch) => side.0 == 0,
            _ => false,
        }
    }

    /// How many cells from `at` on, itself counted, to the wall on `side`,
    /// all of them over the void; none where there is no wall.
    fn reach(&self, at: [i32; 3], side: Side) -> Option<i32> {
        let (mut p, mut n) = (at, 1);
        loop {
            if self.wall(p, side) {
                return Some(n);
            }
            p = step(p, side);
            if !self.over_void(p) {
                return None;
            }
            n += 1;
        }
    }

    /// The bridge `at` is in, along the axis it is shortest on: its cells.
    fn bridge(&self, at: [i32; 3]) -> Option<(usize, Vec<[i32; 3]>)> {
        [0, 2]
            .into_iter()
            .filter_map(|axis| {
                let (a, b) = (self.reach(at, (axis, -1))?, self.reach(at, (axis, 1))?);
                Some((axis, (1 - a..b).map(|k| step(at, (axis, k))).collect::<Vec<_>>()))
            })
            .min_by_key(|(axis, run)| (run.len(), *axis))
    }

    /// Whether one gets to `at` through the building's other cells.
    fn joined(&self, at: [i32; 3]) -> bool {
        let part = self.part(at);
        part.iter().any(|c| c[1] == self.ground)
    }

    /// The cells one gets to from `at`, itself included.
    fn part(&self, at: [i32; 3]) -> BTreeSet<[i32; 3]> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![at];
        while let Some(p) = stack.pop() {
            if self.cells.contains_key(&p) && seen.insert(p) {
                stack.extend(SIDES.iter().map(|s| step(p, *s)).chain([[p[0], p[1] - 1, p[2]], [p[0], p[1] + 1, p[2]]]));
            }
        }
        seen
    }

    fn held(&self, at: [i32; 3]) -> Option<Held> {
        if !self.over_void(at) {
            return None;
        }
        let walls = SIDES.iter().filter(|s| self.wall(at, **s)).count();
        let (auto, options, run) = match self.bridge(at) {
            Some((_, run)) => {
                let mut o = vec![Support::Arch];
                if run.len() <= 2 {
                    o.push(Support::Brackets);
                }
                if run.len() > 1 {
                    o.push(Support::Posts);
                }
                (Support::Arch, o, run)
            }
            None => {
                // (Brackets carry one cell out from one wall, no storey over
                // it nor cell beyond it: more stands on posts.)
                let light = walls == 1
                    && self.joined(at)
                    && !self.cells.contains_key(&[at[0], at[1] + 1, at[2]])
                    && SIDES.iter().find(|s| self.wall(at, **s)).is_some_and(|&(axis, way)| !self.over_void(step(at, (axis, -way))));
                let o = if walls > 0 { vec![Support::Brackets, Support::Posts] } else { vec![Support::Posts] };
                (if light { Support::Brackets } else { Support::Posts }, o, vec![at])
            }
        };
        let asked = run.iter().find_map(|c| match self.b.params.get(&rule_key(*c, RULE)).copied().unwrap_or(0.0) as i32 {
            1 => Some(Support::Arch),
            2 => Some(Support::Brackets),
            3 => Some(Support::Posts),
            4 => Some(Support::None),
            _ => None,
        });
        let options: Vec<Support> = options.into_iter().chain([Support::None]).collect();
        let support = asked.filter(|a| options.contains(a)).unwrap_or(auto);
        Some(Held { support, auto, options, run })
    }
}

/// Whether the cell at `at` of `b` has nothing under it, down to the ground.
pub fn over_void(b: &Building, at: [i32; 3]) -> bool {
    Plan::new(b).over_void(at)
}

/// What carries the cell at `at` of `b`; none when it is not over the void.
pub fn held(b: &Building, at: [i32; 3]) -> Option<Held> {
    Plan::new(b).held(at)
}

/// Whether `b`'s cells over the void are carried.
pub fn on(b: &Building) -> bool {
    b.params.get(PARAM).is_some_and(|v| *v > 0.0)
}

/// Marks `b` for its cells over the void to be carried, if it has some (or
/// a covered area upstairs, which gets the floor it lacked).
pub fn mark(b: &mut Building) {
    let p = Plan::new(b);
    if b.cells.iter().any(|c| p.over_void(c.at) || (c.kind == CellKind::Canopy && c.at[1] > p.ground)) {
        b.params.insert(PARAM.into(), 1.0);
    }
}

/// The columns under `b`'s cells over the void, from its corner before it is
/// turned, each with the height of the floor over it: a way to walk through,
/// that nothing of the house is to block.
pub fn passages(b: &Building) -> BTreeMap<[i32; 2], i32> {
    under(b, |_| true)
}

/// Those of [`passages`] under an arch.
pub fn arched(b: &Building) -> BTreeMap<[i32; 2], i32> {
    under(b, |held| held.support == Support::Arch)
}

/// The columns under the cells of `b` over the void held as `which` says.
fn under(b: &Building, which: impl Fn(&Held) -> bool) -> BTreeMap<[i32; 2], i32> {
    let mut out = BTreeMap::new();
    if !on(b) {
        return out;
    }
    let p = Plan::new(b);
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    for at in p.cells.keys().filter(|at| p.held(**at).is_some_and(|h| which(&h))) {
        let (x0, z0) = ((at[0] - lo[0]) * (cw - 1), (at[2] - lo[2]) * (cd - 1));
        for x in x0..x0 + cw {
            for z in z0..z0 + cd {
                let top = (at[1] - lo[1]) * ch;
                out.entry([x, z]).and_modify(|t: &mut i32| *t = (*t).min(top)).or_insert(top);
            }
        }
    }
    out
}

/// The first room of each part of the ground floor but the first (`first`):
/// one gets into it by a door of its own.
pub fn other_parts(b: &Building, first: [i32; 3]) -> Vec<Vec<[i32; 3]>> {
    if !on(b) {
        return Vec::new();
    }
    let g = b.cell_bounds().0[1];
    let mut left: BTreeSet<[i32; 3]> = b.cells.iter().filter(|c| c.kind == CellKind::Room && c.at[1] == g).map(|c| c.at).collect();
    let mut take = |from: [i32; 3]| {
        let (mut stack, mut part) = (vec![from], Vec::new());
        while let Some(p) = stack.pop() {
            if left.remove(&p) {
                part.push(p);
                stack.extend(SIDES.iter().map(|s| step(p, *s)));
            }
        }
        (part, left.first().copied())
    };
    let (_, mut next) = take(first);
    let mut out = Vec::new();
    while let Some(from) = next {
        let (part, more) = take(from);
        out.push(part);
        next = more;
    }
    out
}

/// The blocks that carry `b`'s cells over the void, from its corner before
/// it is turned; nothing for a building that is not marked.
pub fn blocks(b: &Building) -> BTreeMap<[i32; 3], String> {
    laid(b, i32::MIN)
}

/// Where the blocks stand that carry the cells of `b` over storey `most`
/// (0 on the ground), but for those in a room of the storeys up to it: what
/// is left out of a view of these alone.
pub fn over(b: &Building, most: i32) -> BTreeSet<[i32; 3]> {
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    let mut out: BTreeSet<[i32; 3]> = laid(b, most + lo[1] + 1).into_keys().collect();
    for c in b.cells.iter().filter(|c| c.kind == CellKind::Room && c.at[1] - lo[1] <= most) {
        let [x, y, z] = [(c.at[0] - lo[0]) * (cw - 1), (c.at[1] - lo[1]) * ch, (c.at[2] - lo[2]) * (cd - 1)];
        out.retain(|p| !((x..x + cw).contains(&p[0]) && (y..y + ch).contains(&p[1]) && (z..z + cd).contains(&p[2])));
    }
    out
}

/// [`blocks`] of the cells from storey `from` up.
fn laid(b: &Building, from: i32) -> BTreeMap<[i32; 3], String> {
    let mut out = BTreeMap::new();
    if !on(b) {
        return out;
    }
    let p = Plan::new(b);
    let s = style(b.params.get("wealth").copied().unwrap_or(2.0), b.seed);
    let mut l = Layer { out: &mut out, p: &p, s: &s, lo: b.cell_bounds().0 };
    // A covered area upstairs has a floor.
    let [cw, _, cd] = b.cell;
    for at in p.cells.iter().filter(|(at, k)| **k == CellKind::Canopy && at[1] > p.ground && at[1] >= from).map(|(at, _)| *at) {
        let [x0, y, z0] = l.corner(at);
        for x in x0..x0 + cw {
            for z in z0..z0 + cd {
                l.put([x, y, z], "minecraft:spruce_planks".into());
            }
        }
    }
    let over: Vec<[i32; 3]> = p.cells.keys().copied().filter(|at| at[1] >= from && p.over_void(*at)).collect();
    for (at, h) in over.iter().map(|at| (*at, p.held(*at).expect("over the void"))) {
        match h.support {
            Support::Posts => l.posts(at),
            Support::Brackets => SIDES.iter().filter(|side| p.wall(at, **side)).for_each(|side| l.brackets(at, *side)),
            Support::Arch => {
                let (axis, run) = p.bridge(at).expect("a bridge");
                l.arch(at, axis, &run);
            }
            Support::None => {}
        }
    }
    // One gets up to what no other cell leads to by a ladder.
    let mut done: BTreeSet<[i32; 3]> = BTreeSet::new();
    for at in over {
        if done.contains(&at) || p.joined(at) {
            continue;
        }
        let part = p.part(at);
        // (At the east end of its lowest storey: its east side is an
        // outer wall, or the edge of its floor.)
        let low = part.iter().filter(|c| p.over_void(**c)).min_by_key(|c| (c[1], -c[0], c[2])).copied().unwrap_or(at);
        done.extend(part);
        let [x, y, z] = l.corner(low);
        // (By its north side: a door opens on its south one.)
        let (x, z) = (x + cw - 1, z + 1);
        l.column(x, z, y);
        for h in 1..=y {
            l.out.insert([x - 1, h, z], "minecraft:ladder[facing=west,waterlogged=false]".into());
        }
    }
    out
}

/// The stone of an arch and its jambs, and the one in its middle.
pub(crate) const DRESSED: &str = "minecraft:polished_andesite";
const KEYSTONE: &str = "minecraft:chiseled_stone_bricks";

struct Layer<'a> {
    out: &'a mut BTreeMap<[i32; 3], String>,
    p: &'a Plan<'a>,
    s: &'a Style,
    lo: [i32; 3],
}

impl Layer<'_> {
    /// The lowest corner of cell `at`, in blocks: its floor's.
    fn corner(&self, at: [i32; 3]) -> [i32; 3] {
        let c = self.p.b.cell;
        [(at[0] - self.lo[0]) * (c[0] - 1), (at[1] - self.lo[1]) * c[1], (at[2] - self.lo[2]) * (c[2] - 1)]
    }

    fn put(&mut self, p: [i32; 3], state: String) {
        self.out.entry(p).or_insert(state);
    }

    /// An upside-down stair, its whole side towards `(axis, way)`.
    fn stair(of: &str, (axis, way): Side) -> String {
        let facing = match (axis, way > 0) {
            (0, true) => "east",
            (0, false) => "west",
            (_, true) => "south",
            _ => "north",
        };
        format!("{of}[facing={facing},half=top,shape=straight,waterlogged=false]")
    }

    /// A post from the ground to `top`: a stone foot, timber over it.
    fn column(&mut self, x: i32, z: i32, top: i32) {
        for y in 0..=top {
            let state = if y < 2 { self.s.corner_stone.to_owned() } else { format!("{}[axis=y]", self.s.frame) };
            self.out.insert([x, y, z], state);
        }
    }

    /// Posts at the corners of cell `at` no wall holds, a brace on each side.
    fn posts(&mut self, at: [i32; 3]) {
        let [x0, y, z0] = self.corner(at);
        let [cw, _, cd] = self.p.b.cell;
        // The corners' columns, and whether a wall is there down below.
        let corner = |i: i32, j: i32| ([x0 + i * (cw - 1), z0 + j * (cd - 1)], [(i - 1, j - 1), (i, j - 1), (i - 1, j), (i, j)].iter().any(|(dx, dz)| self.p.cells.get(&[at[0] + dx, at[1] - 1, at[2] + dz]) == Some(&CellKind::Room)));
        let corners = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
        let brace = "minecraft:spruce_stairs";
        for (k, (c, held)) in corners.iter().enumerate() {
            if *held {
                continue;
            }
            self.column(c[0], c[1], y - 1);
            for (o, _) in [corners[(k + 1) % 4], corners[(k + 3) % 4]] {
                let (dx, dz) = ((o[0] - c[0]).signum(), (o[1] - c[1]).signum());
                let to = if dx != 0 { (0, -dx) } else { (2, -dz) };
                self.put([c[0] + dx, y - 1, c[1] + dz], Self::stair(brace, to));
            }
        }
    }

    /// Timber brackets under cell `at`, out of the wall on `side`, along
    /// both its edges: 3 high left to walk between them.
    fn brackets(&mut self, at: [i32; 3], side: Side) {
        let c = self.corner(at);
        let size = self.p.b.cell;
        let (u, v) = (side.0, 2 - side.0);
        let wall = c[u] + if side.1 > 0 { size[u] - 1 } else { 0 };
        let brace = "minecraft:spruce_stairs";
        let beam = format!("{}[axis={}]", self.s.frame, if u == 0 { "x" } else { "z" });
        let long = if size[u] > 6 { 3 } else { 2 };
        for edge in [c[v], c[v] + size[v] - 1] {
            for d in 1..=long {
                let mut q = [0, c[1] - 1, 0];
                (q[u], q[v]) = (wall - side.1 * d, edge);
                self.put(q, if d < long { beam.clone() } else { Self::stair(brace, side) });
                if d == 1 {
                    q[1] -= 1;
                    self.put(q, Self::stair(brace, side));
                }
            }
        }
    }

    /// The arch of the bridge `run` along `axis`, under both edges of its
    /// cell `at`: from wall to wall, or on a pier at each cell of a long
    /// one, all of one dressed stone, its jambs up the walls and a keystone
    /// in its middle. A covered way has a lantern in its middle.
    fn arch(&mut self, at: [i32; 3], axis: usize, run: &[[i32; 3]]) {
        let (u, v) = (axis, 2 - axis);
        let size = self.p.b.cell;
        let pitch = size[u] - 1;
        let c = self.corner(at);
        let first = self.corner(run[0])[u];
        let last = first + run.len() as i32 * pitch;
        let spans: Vec<(i32, i32)> = if run.len() > 2 { (0..run.len() as i32).map(|k| (first + k * pitch, first + (k + 1) * pitch)).collect() } else { vec![(first, last)] };
        let place = |k: i32, y: i32, e: i32| {
            let mut q = [0, y, 0];
            (q[u], q[v]) = (k, e);
            q
        };
        let top = c[1] - 1;
        // Where the wall past `cell` starts: on the ground, or over the beam
        // of a storey itself over the void.
        let (cells, low) = (&self.p.cells, self.lo[1]);
        let foot = |cell: [i32; 3], way: i32| {
            let mut w = step(cell, (axis, way));
            w[1] -= 1;
            while cells.get(&[w[0], w[1] - 1, w[2]]) == Some(&CellKind::Room) {
                w[1] -= 1;
            }
            (w[1] - low) * size[1] + i32::from(w[1] > low)
        };
        for edge in [c[v], c[v] + size[v] - 1] {
            for (a, b) in &spans {
                for k in [*a, *b] {
                    // (Up the wall it stands against, or a pier.)
                    let from = if k == first { foot(run[0], -1) } else if k == last { foot(run[run.len() - 1], 1) } else { 0 };
                    for y in from..=top {
                        self.out.insert(place(k, y, edge), DRESSED.to_owned());
                    }
                }
                for k in a + 1..*b {
                    let q = place(k, top, edge);
                    self.put(q, if 2 * k == a + b { KEYSTONE } else { DRESSED }.to_owned());
                    let (d, way) = if k - a <= b - k { (k - a, -1) } else { (b - k, 1) };
                    let under = place(k, top - 1, edge);
                    if b - a >= 8 && d == 1 {
                        self.put(under, DRESSED.to_owned());
                    } else if (b - a >= 8 && d == 2) || (b - a < 8 && d == 1) {
                        self.put(under, Self::stair("minecraft:polished_andesite_stairs", (u, way)));
                    }
                }
            }
        }
        if run.len() == 2 && run[0] == at {
            self.put(place(last - pitch, top, c[v] + size[v] / 2), "minecraft:lantern[hanging=true,waterlogged=false]".into());
        }
    }
}
