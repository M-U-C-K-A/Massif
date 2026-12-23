//! A smooth tree ([`habit`](super::habit)) laid in a mod's own pieces of
//! wood, as a builder of the mod lays one. The stem goes up through whole
//! logs, round posts, quarters of a log and steep pieces, by the way that
//! keeps nearest its line and its girth. Its foot steps down in roots and
//! low slabs. Each limb starts with a piece whose root stands in the wood
//! it leaves, follows its line in a chain of slanted pieces and ends in a
//! spray of twigs. The leaves follow in [`tufts`](super::tufts).
//!
//! What the pieces are called and how they are measured comes from the
//! set's file ([`Tubes`]), never from here.

use super::habit::{Limb, Mass, Plan, Stem};
use super::space::*;
use super::{Rng, TreeParams, tubes, tufts};
use crate::blockset::{BlockSet, Cell, Faced, Form, Look, Resolved, Role, Tubes, facing_name};
use crate::objects::ObjectDef;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The corners of its block a quarter of a log may stand in.
const CORNERS: [[i8; 2]; 4] = [[1, 1], [-1, 1], [-1, -1], [1, -1]];
/// The blocks round a corner where four quarters make one stem, in the same
/// order.
const ROUND: [(i32, i32); 4] = [(-1, -1), (0, -1), (0, 0), (-1, 0)];

/// A measure of the set's file, which gives them to the thousandth.
fn exact(v: f32) -> f64 {
    (v as f64 * 1000.0).round() / 1000.0
}
fn exact3(v: [f32; 3]) -> P3 {
    v.map(exact)
}
/// The half width of an upright piece: sixteenths of a block, which the file
/// rounds.
fn sixteenths(v: f32) -> f64 {
    (v as f64 * 16.0).round() / 16.0
}

/// `state` with its property `key` set to `value`.
fn with(state: &str, key: &str, value: &str) -> String {
    let Some((block, rest)) = state.split_once('[') else { return state.to_owned() };
    let set: Vec<String> = rest.trim_end_matches(']').split(',').map(|p| if p.split_once('=').is_some_and(|(k, _)| k == key) { format!("{key}={value}") } else { p.to_owned() }).collect();
    format!("{block}[{}]", set.join(","))
}

/// A piece a limb is laid with, one way round: the point of its block it
/// starts at and the one it ends at.
struct Bit<'a> {
    a: P3,
    b: P3,
    way: P3,
    long: f64,
    r: f64,
    block: &'a str,
    /// The same number for the pieces of one block.
    id: usize,
    form: Option<&'a Form>,
}

impl<'a> Bit<'a> {
    fn new(a: P3, b: P3, r: f64, block: &'a str, id: usize, form: Option<&'a Form>) -> Bit<'a> {
        let d = sub(b, a);
        let long = len(d);
        Bit { a, b, way: mul(d, 1.0 / long.max(1e-6)), long, r, block, id, form }
    }
}

/// A steep piece a stem leans through a block in: where its middle comes in
/// under the block, where it goes out over it, and its half width.
struct Slant<'a> {
    low: [f64; 2],
    high: [f64; 2],
    r: f64,
    block: &'a str,
}

/// The upright pieces of one bark: a whole log, round posts and quarters of
/// a log in each corner, by the sizes the kit gives.
struct Bark {
    /// The share of the tree's height it starts at.
    from: f64,
    log: String,
    posts: Vec<String>,
    quarters: [Vec<String>; 4],
}

impl Bark {
    fn new(from: f64, set: &Resolved, tubes: &Tubes) -> Bark {
        let none = |_: usize| None;
        let log = set.state(Role::Trunk, Cell { axis: 2, ..Cell::default() }, &none, false).unwrap_or_default();
        Bark { from, log, posts: posts(tubes).into_iter().map(|p| p.1.to_owned()).collect(), quarters: CORNERS.map(|c| quarters(tubes, c).into_iter().map(|q| q.1.to_owned()).collect()) }
    }
}

/// The round posts by their half widths, the thinnest first.
fn posts(tubes: &Tubes) -> Vec<(f64, &str)> {
    let mut out: Vec<(f64, &str)> = tubes.pillars.iter().map(|p| (sixteenths(p.half), p.block.as_str())).collect();
    out.sort_by(|a, b| by(a.0, b.0));
    out
}
/// The quarters of a log in one corner, by how wide they are, the thinnest
/// first. (That of three eighths is missing from older versions of the mod.)
fn quarters(tubes: &Tubes, corner: [i8; 2]) -> Vec<(f64, &str)> {
    let mut out: Vec<(f64, &str)> = tubes.quarters.iter().filter(|q| q.corner == corner).map(|q| (sixteenths(q.half), q.block.as_str())).filter(|q| q.0 != 0.375).collect();
    out.sort_by(|a, b| by(a.0, b.0));
    out
}

/// The pieces of a set, measured, in the order they are tried.
pub(super) struct Kit<'a> {
    pub tubes: &'a Tubes,
    /// The barks up the stem, the lowest first, one at least.
    barks: Vec<Bark>,
    /// The half widths of their round posts and the widths of their quarters.
    posts: Vec<f64>,
    quarters: Vec<f64>,
    slants: Vec<Slant<'a>>,
    /// The pieces of a limb, and the upright ones that serve one that stands.
    bits: Vec<Bit<'a>>,
    uprights: Vec<Bit<'a>>,
    /// The sprays that go on from a limb: where, which way.
    sprays: Vec<(P3, P3, &'a str)>,
    /// Whether the slanted pieces are of the trunk's own wood.
    one_wood: bool,
}

impl<'a> Kit<'a> {
    fn new(set: &Resolved, tubes: &'a Tubes) -> Kit<'a> {
        let cut = |a: P3, b: P3, z: f64| {
            let t = (z - a[2]) / (b[2] - a[2]);
            [lerp(a[0], b[0], t), lerp(a[1], b[1], t)]
        };
        let slant = |s: &'a crate::blockset::Piece| {
            let (a, b) = (exact3(s.a), exact3(s.b));
            Slant { low: cut(a, b, 0.0), high: cut(a, b, 1.0), r: exact(s.r), block: &s.block }
        };
        // Each piece both ways round. (The steep ones that are not among a
        // limb's pieces serve limbs as well.)
        let known: HashSet<&str> = tubes.pieces.iter().map(|p| p.block.as_str()).collect();
        let mut ids: HashMap<&str, usize> = HashMap::new();
        let mut bits = Vec::new();
        for p in tubes.pieces.iter().chain(tubes.steep.iter().filter(|s| !known.contains(s.block.as_str()))) {
            let (a, b, r) = (exact3(p.a), exact3(p.b), exact(p.r));
            let next = ids.len();
            let (id, form) = (*ids.entry(&p.block).or_insert(next), form_of(tubes, &p.block));
            bits.push(Bit::new(a, b, r, &p.block, id, form));
            bits.push(Bit::new(b, a, r, &p.block, id, form));
        }
        let bark = Bark::new(0.0, set, tubes);
        let sizes = quarters(tubes, CORNERS[0]).iter().map(|q| q.0).take(bark.quarters.iter().map(Vec::len).min().unwrap_or(0)).collect();
        Kit {
            tubes,
            barks: vec![bark],
            posts: posts(tubes).iter().map(|p| p.0).collect(),
            quarters: sizes,
            slants: tubes.steep.iter().map(slant).collect(),
            bits,
            uprights: tubes.pillars.iter().enumerate().map(|(i, x)| Bit::new([0.5, 0.5, 0.0], [0.5, 0.5, 1.0], exact(x.half), &x.block, usize::MAX - i, None)).collect(),
            sprays: tubes.sprays.iter().map(|s| (exact3(s.at), norm(exact3(s.way)), s.block.as_str())).collect(),
            one_wood: set.one_wood(),
        }
    }

    /// The bark of a tree `height` blocks tall at the level `z`.
    fn bark(&self, z: i32, height: f64) -> usize {
        self.barks.iter().rposition(|b| z as f64 >= b.from * height).unwrap_or(0)
    }

    /// The spray that goes on best from a limb that ends at `end`, going
    /// `way`: how far it is from fitting, its place and its block.
    fn spray(&self, end: P3, way: P3, free: &dyn Fn(Key) -> bool) -> Option<(f64, Key, &'a str)> {
        let mut best: Option<(f64, Key, &str)> = None;
        for &(at, goes, block) in &self.sprays {
            let k = nearest(end, at);
            let gap = dist(of(k, at), end);
            if gap > 0.6 || !free(k) {
                continue;
            }
            let cost = gap * 1.6 + (1.0 - dot(goes, way)) * 0.8;
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, k, block));
            }
        }
        best
    }
}

/// The other forms of a piece, by its block and `toggle`.
fn form_of<'a>(tubes: &'a Tubes, state: &str) -> Option<&'a Form> {
    let (block, rest) = state.split_once('[')?;
    let toggle: u8 = rest.trim_end_matches(']').split(',').find_map(|p| p.strip_prefix("toggle="))?.parse().ok()?;
    tubes.forms.iter().find(|f| f.block == block && f.toggle == toggle)
}

/// The block that brings its point `a` nearest to `p`.
fn nearest(p: P3, a: P3) -> Key {
    let r = |i: usize| (p[i] - a[i] + 0.5).floor() as i32;
    (r(0), r(1), r(2))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Stem,
    Root,
    Limb,
    Tip,
}

/// A piece laid: the line of its middle and its half width.
#[derive(Debug, Clone)]
pub(super) struct Wood {
    pub block: String,
    pub kind: Kind,
    pub ends: [P3; 2],
    pub r: f64,
    /// Of a quarter of a log in a stem: the bark of that log.
    quarter: Option<usize>,
}

/// What fills a stem's cross-section through one level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Log,
    /// A round post, by its size among the kit's.
    Post(usize),
    /// A quarter of a log, by its corner and its size.
    Quarter(usize, usize),
    /// Four round the corner their blocks share, by the size of two across
    /// from each other and that of the two others: one more than the
    /// largest quarter is a whole log.
    Four(usize, usize),
    Slant(usize),
}

/// A stem's cross-section through one level: the block it is in (for
/// [`Fill::Four`] the one to the south-east of the corner), where its
/// middle comes in under it and goes out over it, and its half width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Section {
    at: (i32, i32),
    fill: Fill,
    pub low: [f64; 2],
    pub high: [f64; 2],
    half: f64,
}

impl Section {
    fn slanted(&self) -> bool {
        matches!(self.fill, Fill::Slant(_))
    }
    fn four(&self) -> bool {
        matches!(self.fill, Fill::Four(..))
    }
    /// The blocks it stands in.
    fn cells(&self) -> impl Iterator<Item = (i32, i32)> {
        let ((x, y), four) = (self.at, self.four());
        ROUND.iter().filter(move |d| four || **d == (0, 0)).map(move |d| (x + d.0, y + d.1))
    }
    /// The block its middle is in halfway up.
    pub fn mid(&self) -> (i32, i32) {
        (((self.low[0] + self.high[0]) / 2.0).floor() as i32, ((self.low[1] + self.high[1]) / 2.0).floor() as i32)
    }
    /// The block over it.
    pub fn over(&self) -> (i32, i32) {
        (self.high[0].floor() as i32, self.high[1].floor() as i32)
    }
}

/// The cross-sections a stem can have near (x, y), steep pieces among them
/// when `lean`.
fn sections(kit: &Kit, x: f64, y: f64, lean: bool) -> Vec<Section> {
    let (bx, by) = (x.floor() as i32, y.floor() as i32);
    let mut out = Vec::new();
    let mut put = |at: (i32, i32), fill: Fill, low: [f64; 2], high: [f64; 2], half: f64| out.push(Section { at, fill, low, high, half });
    for cx in bx - 1..=bx + 1 {
        for cy in by - 1..=by + 1 {
            let mid = [cx as f64 + 0.5, cy as f64 + 0.5];
            let off = (mid[0] - x).abs().max((mid[1] - y).abs());
            if off < 0.8 {
                for (i, &half) in kit.posts.iter().enumerate() {
                    put((cx, cy), Fill::Post(i), mid, mid, half);
                }
                put((cx, cy), Fill::Log, mid, mid, 0.5);
                for (c, corner) in CORNERS.iter().enumerate() {
                    for (i, &w) in kit.quarters.iter().enumerate() {
                        let side = |v: i32, s: i8| v as f64 + if s > 0 { 1.0 } else { 0.0 } - s as f64 * w / 2.0;
                        let at = [side(cx, corner[0]), side(cy, corner[1])];
                        put((cx, cy), Fill::Quarter(c, i), at, at, w / 2.0);
                    }
                }
            }
            if lean && off < 1.1 {
                for (i, s) in kit.slants.iter().enumerate() {
                    let shift = |v: [f64; 2]| [cx as f64 + v[0], cy as f64 + v[1]];
                    put((cx, cy), Fill::Slant(i), shift(s.low), shift(s.high), s.r);
                }
            }
        }
    }
    let whole = kit.quarters.len();
    if whole == 0 {
        return out;
    }
    let wide = |size: usize| kit.quarters.get(size).copied().unwrap_or(1.0);
    for vx in bx - 1..=bx + 2 {
        for vy in by - 1..=by + 2 {
            let at = [vx as f64, vy as f64];
            if (at[0] - x).abs() < 0.7 && (at[1] - y).abs() < 0.7 {
                // Four of a size, or two across from each other a size
                // thinner: half a step of girth, and a bark that is not a
                // square's.
                let mut four = |a: usize, b: usize| put((vx, vy), Fill::Four(a, b), at, at, (wide(a) + wide(b)) / 2.0);
                four(whole, whole);
                four(whole, whole - 1);
                four(whole - 1, whole);
                for i in 0..whole {
                    four(i, i);
                    if i > 0 {
                        four(i, i - 1);
                        four(i - 1, i);
                    }
                }
            }
        }
    }
    out
}

/// What a stem must stand on, at its first two levels.
#[derive(Debug, Clone, Copy)]
enum Foot {
    /// Anything.
    Free,
    /// A whole log.
    Log,
    /// The quarter of this corner and size in this block, then anything in
    /// that block alone.
    Quarter((i32, i32), usize, usize),
}

impl Foot {
    fn takes(self, z: usize, s: &Section) -> bool {
        match (self, z) {
            (Foot::Log, 0) => s.fill == Fill::Log,
            (Foot::Quarter(at, corner, size), 0) => s.at == at && s.fill == Fill::Quarter(corner, size),
            (Foot::Quarter(at, ..), 1) => s.at == at && !s.four(),
            _ => true,
        }
    }
}

/// A limb laid: where it ends, the way it goes there, and the blocks of its
/// pieces, from the wood it leaves on.
pub(super) struct Reached {
    pub end: P3,
    pub way: P3,
    pub cells: Vec<Key>,
}

/// A limb found: it, its pieces with their places, and the quarter of its
/// stem that becomes a whole log for its root to stand in.
struct Found<'a> {
    reached: Reached,
    pieces: Vec<(Key, Wood, Option<&'a Form>)>,
    collar: Option<Key>,
}

/// A piece of a chain, and the one before it.
struct Link {
    at: Key,
    bit: usize,
    ends: [P3; 2],
    before: Option<usize>,
}

/// A chain of pieces under way: how far from its line it was, how far along
/// it is, where it ends, which way, and its last piece.
#[derive(Clone)]
struct Chain {
    cost: f64,
    along: f64,
    port: P3,
    way: Option<P3>,
    last: Option<usize>,
}

/// A point of a line: its half width, and how far along the line it is.
struct Mark {
    at: P3,
    r: f64,
    along: f64,
}

/// Points of a line a fifth of a block apart.
fn marks(line: &[[f64; 4]]) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut along = 0.0;
    for w in line.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let long = dist(point(a), point(b));
        let n = ((long / 0.2).ceil() as usize).max(1);
        for i in 0..n {
            let s = i as f64 / n as f64;
            out.push(Mark { at: [lerp(a[0], b[0], s), lerp(a[1], b[1], s), lerp(a[2], b[2], s)], r: lerp(a[3], b[3], s), along: along + long * s });
        }
        along += long;
    }
    if let Some(e) = line.last() {
        out.push(Mark { at: point(e), r: e[3], along });
    }
    out
}

/// The point of a line nearest to `p`, from `from` along it on: how far
/// along it is, and how far from `p`.
fn near(line: &[Mark], p: P3, from: f64) -> (f64, f64) {
    let mut best = (from, 1e9);
    for q in line {
        if q.along < from - 0.4 {
            continue;
        }
        if q.along > from + 5.0 {
            break;
        }
        let v = sub(q.at, p);
        let d = dot(v, v);
        if d < best.1 {
            best = (q.along, d);
        }
    }
    (best.0, best.1.sqrt())
}

/// How far `v` is from the line between two points.
fn aside(v: P3, ends: &[P3; 2]) -> f64 {
    let d = sub(ends[1], ends[0]);
    let l = dot(d, d);
    let t = if l > 1e-6 { cl(dot(sub(v, ends[0]), d) / l, 0.0, 1.0) } else { 0.0 };
    dist(v, add(ends[0], mul(d, t)))
}

/// The tree as it is laid.
pub(super) struct Tree<'a> {
    pub kit: Kit<'a>,
    pub plan: &'a Plan,
    pub put: HashMap<Key, Wood>,
    /// The sections of each stem, from the ground up, and those it would go
    /// on in where it parts into limbs.
    pub stems: Vec<Vec<Section>>,
    rest: Vec<Vec<Section>>,
    /// The limbs laid, by their place in the plan.
    pub limbs: BTreeMap<usize, Reached>,
}

/// Lay a smooth tree in the pieces of `blocks`, `set` being those of its
/// `look` and `tubes` among them.
pub(super) fn lay(plan: &Plan, blocks: &BlockSet, look: &Look, set: &Resolved, tubes: &Tubes, p: &TreeParams, name: &str) -> ObjectDef {
    let mut kit = Kit::new(set, tubes);
    for band in &look.bands {
        let of = blocks.resolve_look(look, &band.wood);
        if let Some(t) = of.tubes() {
            kit.barks.push(Bark::new(exact(band.from), &of, t));
        }
    }
    let mut t = Tree { kit, plan, put: HashMap::new(), stems: Vec::new(), rest: Vec::new(), limbs: BTreeMap::new() };
    t.stand();
    t.roots();
    if !plan.habit.conifer() {
        t.branch();
    }
    t.drop_loose();
    let leaves = if plan.habit.conifer() { tufts::boughs(&t, look, set, p) } else { tufts::masses(&t, look, set, p) };
    let mut states: Vec<(Key, String)> = t.put.into_iter().map(|(k, w)| (k, w.block)).collect();
    states.extend(leaves);
    tubes::object(states, name)
}

impl<'a> Tree<'a> {
    pub fn free(&self, k: Key) -> bool {
        !self.put.contains_key(&k)
    }
    fn many(&self) -> bool {
        self.plan.stems.len() > 1
    }

    /// Lay the section `s` at the level `z`.
    fn section(&mut self, z: i32, s: &Section) {
        let ends = [[s.low[0], s.low[1], z as f64], [s.high[0], s.high[1], z as f64 + 1.0]];
        let b = self.kit.bark(z, self.plan.height);
        let bark = &self.kit.barks[b];
        let whole = self.kit.quarters.len();
        for (n, (x, y)) in s.cells().enumerate() {
            let (block, quarter) = match s.fill {
                Fill::Log => (bark.log.as_str(), None),
                Fill::Post(i) => (bark.posts[i].as_str(), None),
                Fill::Quarter(c, i) => (bark.quarters[c][i].as_str(), Some(b)),
                Fill::Four(i, j) => match if n % 2 == 0 { i } else { j } {
                    size if size == whole => (bark.log.as_str(), None),
                    size => (bark.quarters[n][size].as_str(), Some(b)),
                },
                Fill::Slant(i) => (self.kit.slants[i].block, None),
            };
            self.put.insert((x, y, z), Wood { block: block.to_owned(), kind: Kind::Stem, ends, r: s.half, quarter });
        }
    }

    /// The stems, and what is left of the quarters round the corner that
    /// those of a clump leave, no two alike.
    fn stand(&mut self) {
        let (plan, h) = (self.plan, self.plan.height);
        let tall = h >= 16.0;
        let size = if tall { 3 } else { 2 };
        for (i, st) in plan.stems.iter().enumerate() {
            let joints: HashSet<i32> = plan.limbs.iter().filter(|l| l.stem == i && l.of.is_none()).map(|l| l.line[0][2] as i32).collect();
            let foot = if self.many() {
                let corner = [if st.foot.0 == 0 { -1 } else { 1 }, if st.foot.1 == 0 { -1 } else { 1 }];
                Foot::Quarter(st.foot, CORNERS.iter().position(|c| *c == corner).unwrap_or(0), size)
            } else if tall && !st.great() {
                Foot::Log
            } else {
                Foot::Free
            };
            // (Under the tip of a conifer its needles are all there is.)
            let top = if plan.habit.conifer() { (h - 2.4 - plan.habit.spire * (h - 6.0).max(0.0)).round_ties_even() } else { st.end };
            let lean = self.kit.one_wood && (self.many() || st.fork < st.end - 0.5);
            let mut s = self.fit(st, (top as usize).max(2), &joints, foot, lean);
            let cut = if st.split { (st.fork as usize + 1).max(2) } else { s.len() };
            let rest = s.split_off(cut.min(s.len()));
            for (z, s) in s.iter().enumerate() {
                self.section(z as i32, s);
            }
            self.stems.push(s);
            self.rest.push(rest);
        }
        if self.many() {
            let odd = (chance((1, 2, 3), plan.seed ^ 0x900C) * 2.0) as usize;
            let mut n = 0;
            for (x, y, corner) in [(0, 0, 2), (-1, 0, 3), (0, -1, 1), (-1, -1, 0)] {
                let Some(q) = self.kit.barks[0].quarters[corner].get(size - 1 - (n + odd) % 2) else { continue };
                if self.free((x, y, 0)) {
                    let block = q.clone();
                    self.put.insert((x, y, 0), Wood { block, kind: Kind::Stem, ends: [[0.0; 3], [0.0, 0.0, 1.0]], r: 0.3, quarter: None });
                    n += 1;
                }
            }
        }
    }

    /// The way up of a stem `top` blocks tall: at each level the section
    /// that keeps nearest its line and its girth, never thicker going up,
    /// no part of it hanging out over what is below. Limbs leave it at the
    /// levels of `joints`.
    fn fit(&self, st: &Stem, top: usize, joints: &HashSet<i32>, foot: Foot, lean: bool) -> Vec<Section> {
        let whole = self.kit.quarters.len();
        let mut rows: Vec<Vec<(f64, Section)>> = Vec::new();
        for z in 0..top {
            let h = z as f64;
            let ([x, y], [xa, ya], [xb, yb]) = (st.at(h + 0.5), st.at(h), st.at(h + 1.0));
            let r = st.radius(h + 0.5).max(if st.split { 0.17 } else { 0.0 });
            let joint = joints.contains(&(z as i32));
            let mut row: Vec<(f64, Section)> = sections(&self.kit, x, y, lean && z > 0)
                .into_iter()
                .filter(|s| s.cells().all(|(x, y)| self.free((x, y, z as i32))))
                .map(|s| {
                    let mut off = (sq(s.low[0] - xa) + sq(s.low[1] - ya) + sq(s.high[0] - xb) + sq(s.high[1] - yb)) / 2.0 / sq(0.22) + sq((s.half - r) / (0.05 + 0.12 * r));
                    off += if s.four() { 0.25 } else { 0.0 };
                    off += if s.slanted() { 0.35 } else { 0.0 };
                    // (A limb's root wants a log, a post or a thick stem to
                    // stand in.)
                    off += match s.fill {
                        _ if !joint => 0.0,
                        Fill::Log | Fill::Post(_) => 0.0,
                        Fill::Four(size, _) if size == whole => 0.0,
                        Fill::Four(..) if s.half > 0.49 => 0.3,
                        Fill::Four(..) => 7.0,
                        _ => 1.6,
                    };
                    (off, s)
                })
                .collect();
            if row.iter().any(|(_, s)| foot.takes(z, s)) {
                row.retain(|(_, s)| foot.takes(z, s));
            }
            // (No room left here: the stem ends below.)
            if row.is_empty() {
                break;
            }
            row.sort_by(|a, b| by(a.0, b.0));
            row.truncate(60);
            rows.push(row);
        }
        // The best way up to each section, from one of those below it.
        let mut best: Vec<Vec<(f64, usize)>> = Vec::new();
        for (z, row) in rows.iter().enumerate() {
            let Some(below) = z.checked_sub(1).map(|b| &rows[b]) else {
                best.push(row.iter().map(|q| (q.0, 0)).collect());
                continue;
            };
            let ways = row
                .iter()
                .map(|(off, s)| {
                    let mut from = (1e9, usize::MAX);
                    for (i, (_, q)) in below.iter().enumerate() {
                        let (dx, dy) = ((s.low[0] - q.high[0]).abs(), (s.low[1] - q.high[1]).abs());
                        if dx >= s.half + q.half - 0.02 || dy >= s.half + q.half - 0.02 {
                            continue;
                        }
                        let d = dx.max(dy);
                        let over = d + s.half - q.half - 0.03;
                        let mut cost = best[z - 1][i].0 + if over > 0.0 { 2.2 * sq(over / 0.2) } else { 0.0 } + if s.half > q.half + 0.015 { 30.0 } else { 0.0 } + if d > 0.06 { 0.5 } else { 0.0 } + 0.9 * sq(((d + (s.half - q.half).abs() - 0.13) / 0.125).max(0.0));
                        let (leans, leant) = (s.slanted(), q.slanted());
                        // (A slanted piece goes on from the one below, it
                        // does not jump aside, nor turn back.)
                        if (leans || leant) && d > 0.15 {
                            continue;
                        }
                        if leans && leant && (s.high[0] - s.low[0]) * (q.high[0] - q.low[0]) + (s.high[1] - s.low[1]) * (q.high[1] - q.low[1]) <= 0.0 {
                            continue;
                        }
                        if leans != leant {
                            cost += 0.25;
                        }
                        if cost < from.0 {
                            from = (cost, i);
                        }
                    }
                    (from.0 + off, from.1)
                })
                .collect();
            best.push(ways);
        }
        let least = |row: &[(f64, usize)]| (0..row.len()).fold(0, |b, i| if row[i].0 < row[b].0 { i } else { b });
        let mut out = Vec::new();
        let mut i = best.last().map_or(0, |row| least(row));
        for z in (0..rows.len()).rev() {
            out.push(rows[z][i].1);
            // (No way led there: from the best one below.)
            i = match best[z][i].1 {
                usize::MAX => least(&best[z - 1]),
                from => from,
            };
        }
        out.reverse();
        out
    }

    /// The foot steps down unevenly: a short root or two that thin out, low
    /// steps of bark on other sides, a lump in a corner; never the same on
    /// all sides.
    fn roots(&mut self) {
        #[derive(Clone, Copy, PartialEq)]
        enum Part {
            Step(usize),
            Thick,
            Thin,
            Long,
        }
        use Part::*;
        let Some(set) = &self.kit.tubes.roots else { return };
        let h = self.plan.height;
        let want: &[Part] = match (self.many(), h) {
            (true, h) if h < 11.0 => &[Step(1), Step(1)],
            (true, h) if h < 16.0 => &[Step(2), Step(1), Step(1)],
            (true, h) if h < 25.0 => &[Step(2), Thick, Step(1), Thin, Step(1)],
            (true, _) => &[Step(3), Thick, Step(2), Thick, Thin, Step(1), Step(1)],
            (_, h) if h < 9.0 => &[],
            (_, h) if h < 16.0 => &[Step(1)],
            (_, h) if h < 19.0 => &[Thick, Step(1), Step(1)],
            (_, h) if h < 25.0 => &[Thick, Step(2), Thin],
            _ => &[Long, Step(2), Thick, Step(1), Thin],
        };
        let mut rng = Rng(self.plan.seed ^ 0x900D);
        let mut logs: Vec<Key> = self.put.iter().filter(|(k, w)| k.2 == 0 && w.kind == Kind::Stem).map(|(&k, _)| k).collect();
        logs.sort_unstable();
        // The free sides of its foot: each its chance, the block it is a
        // side of, the way out and the block there.
        let mut sides: Vec<(f64, Key, (i32, i32), Key)> = Vec::new();
        for &c in &logs {
            for d in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let k = step(c, (d.0, d.1, 0));
                if self.free(k) {
                    sides.push((rng.f() as f64, c, d, k));
                }
            }
        }
        let facing = |of: &[Faced], d: (i32, i32)| of.iter().find(|f| (f.out[0] as i32, f.out[1] as i32) == d).map(|f| f.block.clone());
        let mut used: HashMap<(i32, i32), usize> = HashMap::new();
        for &part in want {
            // The side least used so far; a root never beside another of
            // the same way.
            let mut side: Option<(f64, Key, (i32, i32), Key)> = None;
            for &(share, c, d, k) in &sides {
                let n = used.get(&d).copied().unwrap_or(0);
                if !self.free(k) || n >= 1 && !matches!(part, Step(_)) {
                    continue;
                }
                if side.is_none_or(|s| n as f64 + share < s.0) {
                    side = Some((n as f64 + share, c, d, k));
                }
            }
            let Some((_, c, d, k)) = side else { continue };
            *used.entry(d).or_default() += 1;
            let (dx, dy) = (d.0 as f64, d.1 as f64);
            let ends = [of(c, [0.5 + dx * 0.5, 0.5 + dy * 0.5, 0.2]), of(k, [0.5, 0.5, 0.0])];
            // (Roots of another wood than the trunk's would show as such.)
            let low = match part {
                Step(l) => Some(l),
                _ if !self.kit.one_wood => Some(1),
                _ => None,
            };
            if let Some(l) = low {
                if let Some(block) = set.steps.get(l - 1).and_then(|s| facing(s, d)) {
                    self.put.insert(k, Wood { block, kind: Kind::Root, ends, r: 0.2, quarter: None });
                }
                continue;
            }
            let Some(block) = facing(if part == Thin { &set.thin } else { &set.thick }, d) else { continue };
            self.put.insert(k, Wood { block, kind: Kind::Root, ends, r: 0.19, quarter: None });
            let o = step(k, (d.0, d.1, 0));
            if part == Long
                && self.free(o)
                && let Some(block) = facing(&set.thin, d)
            {
                self.put.insert(o, Wood { block, kind: Kind::Root, ends: [of(k, [0.5, 0.5, 0.1]), of(o, [0.5 + dx * 0.5, 0.5 + dy * 0.5, 0.0])], r: 0.12, quarter: None });
            }
        }
        // Lumps in the corners between two of them.
        let most = if h < 14.0 { 0 } else if h < 24.0 { 1 } else { 2 };
        let mut n = 0;
        for &c in &logs {
            let o = (rng.f() * 4.0) as usize;
            for j in 0..set.corners.len() {
                let lump = &set.corners[(o + j) % set.corners.len()];
                let (dx, dy) = (lump.out[0] as i32, lump.out[1] as i32);
                let k = step(c, (dx, dy, 0));
                if n >= most || !self.free(k) || self.free(step(c, (dx, 0, 0))) || self.free(step(c, (0, dy, 0))) {
                    continue;
                }
                let ends = [of(c, [0.5 + dx as f64 * 0.5, 0.5 + dy as f64 * 0.5, 0.2]), of(k, [0.5, 0.5, 0.0])];
                self.put.insert(k, Wood { block: lump.block.clone(), kind: Kind::Root, ends, r: 0.2, quarter: None });
                n += 1;
            }
        }
    }

    /// The limbs: those of the top first, then the longest, each before
    /// those that fork from it.
    fn branch(&mut self) {
        let (plan, seed) = (self.plan, self.plan.seed);
        // The wood a limb may leave: points of its middle and their half
        // widths, along each stem and each limb laid.
        let bars = |s: &[Section], z0: usize| -> Vec<[f64; 4]> { s.iter().enumerate().flat_map(|(z, s)| [0.25, 0.75].map(|f| [lerp(s.low[0], s.high[0], f), lerp(s.low[1], s.high[1], f), (z0 + z) as f64 + f, s.half])).collect() };
        let mut stems: Vec<Vec<[f64; 4]>> = self.stems.iter().map(|s| bars(s.get(1..).unwrap_or_default(), 1)).collect();
        let mut wood: Vec<Vec<[f64; 4]>> = vec![Vec::new(); plan.limbs.len()];
        let long = |l: &Limb| dist(point(&l.line[0]), point(&l.line[l.line.len() - 1]));
        let top = |l: &Limb| match plan.masses[l.mass].top {
            0 => 9,
            n => n,
        };
        let mut order: Vec<usize> = (0..plan.limbs.len()).collect();
        order.sort_by(|&a, &b| {
            let (p, q) = (&plan.limbs[a], &plan.limbs[b]);
            top(p).cmp(&top(q)).then(p.of.is_some().cmp(&q.of.is_some())).then(by(long(q), long(p))).then(a.cmp(&b))
        });
        for i in order {
            let l = &plan.limbs[i];
            let m = &plan.masses[l.mass];
            // It ends a little short of the middle of its mass, and lower.
            let (from, to) = (point(&l.line[0]), point(&l.line[l.line.len() - 1]));
            let (ux, uy) = (to[0] - from[0], to[1] - from[1]);
            let out = flat(ux, uy).max(0.01);
            let short = (0.35 * m.wide + 0.25).min(0.35 * out);
            let to = [to[0] - ux / out * short, to[1] - uy / out * short, to[2] - 0.15 * m.down];
            let held = l.of.map(|o| &wood[o]).filter(|w| !w.is_empty());
            let mut found = self.reach(l, m, to, held.unwrap_or(&stems[l.stem]));
            if found.is_none() && l.of.is_some() {
                found = self.reach(l, m, to, &stems[l.stem]);
            }
            let Some(Found { reached, pieces, collar }) = found else {
                // (No limb goes on from the fork that way: the stem does.)
                if m.top == 1 {
                    let z0 = self.stems[l.stem].len();
                    for (z, s) in std::mem::take(&mut self.rest[l.stem]).into_iter().enumerate() {
                        let z = (z0 + z) as i32;
                        if !s.cells().all(|(x, y)| self.free((x, y, z))) {
                            break;
                        }
                        self.section(z, &s);
                        self.stems[l.stem].push(s);
                    }
                    stems[l.stem].extend(bars(&self.stems[l.stem][z0..], z0));
                }
                continue;
            };
            if let Some(w) = collar.and_then(|k| self.put.get_mut(&k))
                && let Some(b) = w.quarter.take()
            {
                w.block = self.kit.barks[b].log.clone();
            }
            let last = pieces.len() - 1;
            for (j, (k, mut w, form)) in pieces.into_iter().enumerate() {
                // Twigs on the side of a thin piece here and there.
                if j > 0
                    && w.r < 0.2
                    && chance(k, seed ^ 0x7B5) < 0.35
                    && let Some(twigs) = form.map(|f| &f.twigs).filter(|t| !t.is_empty())
                {
                    w.block = with(&w.block, "toggle", &twigs[(chance(k, seed ^ 0x7B6) * twigs.len() as f64) as usize % twigs.len()].to_string());
                }
                if j < last || last == 0 {
                    let [u, v] = w.ends;
                    wood[i].push([lerp(u[0], v[0], 0.6), lerp(u[1], v[1], 0.6), lerp(u[2], v[2], 0.6), 0.17]);
                    wood[i].push([v[0], v[1], v[2], 0.17]);
                }
                self.put.insert(k, w);
            }
            // A spray of twigs goes on from its end, inside the leaves.
            if let Some((_, k, block)) = self.kit.spray(reached.end, reached.way, &|k| self.free(k))
                && plan.depth(middle(k), 0.0) < 0.72
            {
                self.put.insert(k, Wood { block: block.to_owned(), kind: Kind::Tip, ends: [reached.end, middle(k)], r: 0.1, quarter: None });
            }
            self.limbs.insert(i, reached);
        }
    }

    /// A limb out to `to`: a first piece whose root stands in the wood it
    /// leaves (`from`), then the chain that follows the bend from there.
    fn reach(&self, l: &Limb, m: &Mass, to: P3, from: &[[f64; 4]]) -> Option<Found<'a>> {
        struct Start {
            cost: f64,
            at: Key,
            bit: usize,
            root: Option<u8>,
            /// Where its root is and where it ends.
            ends: [P3; 2],
            collar: Option<Key>,
        }
        let p0 = point(&l.line[0]);
        let v = sub(to, p0);
        let (round, tip) = (v[1].atan2(v[0]), self.plan.habit.tip.to_radians());
        let want = norm(sub(point(&l.line[3]), p0));
        let (r0, far) = (l.line[0][3], dist(p0, to));
        let mut starts: Vec<Start> = Vec::new();
        for (i, b) in self.kit.bits.iter().enumerate() {
            // (A piece that has a form with a root starts further back, as
            // that goes on into the wood.)
            let root = b.form.and_then(|f| f.root).filter(|_| b.a[2] <= b.b[2] + 0.05);
            let a = if root.is_some() { sub(b.a, mul(b.way, 0.45)) } else { b.a };
            let along = dot(b.way, want);
            if along < 0.55 {
                continue;
            }
            for &[x, y, z, r] in from {
                if (z - p0[2]).abs() > 3.2 || b.r > r + 0.13 || b.r > 0.2 && far < 3.4 {
                    continue;
                }
                let at = nearest([x, y, z], a);
                let f = of(at, a);
                let gap = flat(f[0] - x, f[1] - y);
                if (f[2] - z).abs() > 0.5 || !self.free(at) {
                    continue;
                }
                // (Beyond the bark of a thick stem laid in quarters: the
                // quarter it would stand in becomes a whole log.)
                let mut collar = None;
                if gap > r + 0.1 {
                    let k = cell(f);
                    if r < 0.45 || !self.put.get(&k).is_some_and(|w| w.quarter.is_some() && w.r >= 0.45) {
                        continue;
                    }
                    collar = Some(k);
                }
                let end = of(at, b.b);
                let left = dist(end, to);
                // (It must go towards its mass, not past it.)
                if left > far + 0.4 {
                    continue;
                }
                let goes = norm(sub(to, f));
                if dot(b.way, goes) < 0.45 || b.way[0] * goes[0] + b.way[1] * goes[1] < 0.0 {
                    continue;
                }
                let mut cost = if collar.is_some() { 0.4 } else { 0.0 } + (1.0 - along) * 4.0 + (z - p0[2]).abs() * 0.45 + (b.r - r0.max(0.17)).abs() * 3.0 + (gap - r * 0.5).max(0.0) * 1.5;
                if left > 0.9 {
                    cost += (1.0 - dot(b.way, norm(sub(to, end)))) * 2.2;
                }
                starts.push(Start { cost, at, bit: i, root, ends: [f, end], collar });
            }
        }
        starts.sort_by(|a, b| by(a.cost, b.cost).then(a.at.cmp(&b.at)));
        let mut seen: HashSet<(Key, usize)> = HashSet::new();
        let mut best: Option<(f64, Found)> = None;
        for s in &starts {
            let bit = &self.kit.bits[s.bit];
            if !seen.insert((s.at, bit.id)) {
                continue;
            }
            if seen.len() > 18 {
                break;
            }
            let [f, q] = s.ends;
            let mut block = bit.block.to_owned();
            if let Some(root) = s.root {
                // (A level piece looks away from the wood it leaves.)
                if bit.form.is_some_and(|f| f.away) {
                    let mut away = (f64::NEG_INFINITY, "");
                    for (dx, dy) in [(0, -1), (0, 1), (1, 0), (-1, 0i8)] {
                        let d = dx as f64 * (q[0] - f[0]) + dy as f64 * (q[1] - f[1]);
                        if d > away.0 {
                            away = (d, facing_name(dx, dy));
                        }
                    }
                    block = with(&block, "facing", away.1);
                }
                block = with(&block, "toggle", &root.to_string());
            }
            let mut pieces = vec![(s.at, Wood { block, kind: Kind::Limb, ends: s.ends, r: bit.r, quarter: None }, bit.form)];
            let left = dist(q, to);
            let (mut end, mut goes) = (q, bit.way);
            let mut cost = s.cost + 2.0 * left;
            if left >= 0.8 {
                let line = curve(q, bit.way, to, way(round, tip), (r0 * 0.8).max(0.1), 0.1);
                let Some(more) = self.chain(&marks(&line), s.at, to[2] - q[2] > 2.2 * flat(to[0] - q[0], to[1] - q[1])) else { continue };
                pieces.extend(more);
                let (_, w, _) = &pieces[pieces.len() - 1];
                (end, goes) = (w.ends[1], norm(sub(w.ends[1], w.ends[0])));
                if dist(end, to) > (0.75 * m.wide).max(1.35) {
                    continue;
                }
                // (Never one that turns back or winds.)
                let straight = norm(sub(to, f));
                let mut long = 0.0;
                let mut back = false;
                for (_, w, _) in &pieces {
                    let [u, v] = w.ends;
                    long += dist(u, v);
                    let y = norm(sub(v, u));
                    back |= dot(y, straight) < 0.25 || y[0] * straight[0] + y[1] * straight[1] < -0.05;
                }
                let direct = dist(f, end);
                if back || long > 1.22 * direct + 0.35 {
                    continue;
                }
                cost = s.cost + 2.0 * dist(end, to) + (long / direct.max(0.5) - 1.0) * 4.0 + if w.r > 0.2 { 2.5 } else { 0.0 };
            }
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, Found { reached: Reached { end, way: goes, cells: pieces.iter().map(|c| c.0).collect() }, pieces, collar: s.collar }));
            }
            if best.as_ref().is_some_and(|b| b.0 < s.cost + 0.9) || seen.len() > 11 {
                break;
            }
        }
        best.map(|b| b.1)
    }

    /// The chain of pieces that keeps nearest to a line, from its start on,
    /// in blocks that are free and not `but`; `stand` when it goes up more
    /// than out, so that upright pieces serve it too.
    fn chain(&self, line: &[Mark], but: Key, stand: bool) -> Option<Vec<(Key, Wood, Option<&'a Form>)>> {
        const BEAM: usize = 20;
        let kit = &self.kit;
        let bit = |i: usize| kit.bits.get(i).unwrap_or_else(|| &kit.uprights[i - kit.bits.len()]);
        let whole = line.last()?.along;
        let at = |s: f64| line.iter().find(|q| q.along >= s).unwrap_or(&line[line.len() - 1]);
        let mut links: Vec<Link> = Vec::new();
        let on = |links: &[Link], last: Option<usize>, k: Key| {
            let mut l = last;
            while let Some(i) = l {
                if links[i].at == k {
                    return true;
                }
                l = links[i].before;
            }
            false
        };
        let mut chains = vec![Chain { cost: 0.0, along: 0.0, port: line[0].at, way: None, last: None }];
        let mut done: Vec<(f64, usize)> = Vec::new();
        for _ in 0..26 {
            let mut next: Vec<Chain> = Vec::new();
            for c in &chains {
                if c.along >= whole - 0.55 {
                    if let Some(l) = c.last {
                        done.push((c.cost + (whole - c.along) * 0.4, l));
                    }
                    continue;
                }
                let (here, ahead) = (at(c.along), at(c.along + 0.9));
                let goes = norm(sub(ahead.at, c.port));
                let first = c.last.is_none();
                let mut grew = false;
                let uprights: &[Bit] = if stand && goes[2] > 0.86 { &kit.uprights } else { &[] };
                for (i, b) in kit.bits.iter().chain(uprights).enumerate() {
                    if dot(b.way, goes) < 0.5 {
                        continue;
                    }
                    let k = nearest(c.port, b.a);
                    let gap = dist(of(k, b.a), c.port);
                    if gap > 0.36 || !self.free(k) || k == but || on(&links, c.last, k) {
                        continue;
                    }
                    let far = of(k, b.b);
                    let (along, off) = near(line, far, c.along);
                    if off > 0.95 || along <= c.along + 0.25 {
                        continue;
                    }
                    let (_, mid) = near(line, of(k, mul(add(b.a, b.b), 0.5)), c.along);
                    let bend = c.way.map_or(0.0, |w| 1.0 - dot(b.way, w));
                    if bend > 0.34 {
                        continue;
                    }
                    let cost = c.cost + (gap * if first { 0.5 } else { 1.1 } + off * 0.9 + mid * 0.5 + (b.r - here.r).abs() * 2.2) * b.long * 0.6 + bend * 2.4;
                    links.push(Link { at: k, bit: i, ends: [c.port, far], before: c.last });
                    next.push(Chain { cost, along, port: far, way: Some(b.way), last: Some(links.len() - 1) });
                    grew = true;
                }
                if !grew && let Some(l) = c.last {
                    done.push((c.cost + (whole - c.along) * 1.6 + 0.6, l));
                }
            }
            if next.is_empty() {
                chains.clear();
                break;
            }
            // The best by their cost against how far along they are.
            next.sort_by(|a, b| by(a.cost + (whole - a.along) * 0.55, b.cost + (whole - b.along) * 0.55));
            let mut seen: HashSet<(Key, usize)> = HashSet::new();
            next.retain(|c| {
                seen.len() < BEAM && c.last.is_some_and(|l| seen.insert((links[l].at, bit(links[l].bit).id)))
            });
            chains = next;
        }
        done.extend(chains.iter().filter_map(|c| Some((c.cost + (whole - c.along) * 1.6 + 0.6, c.last?))));
        // Best is an end that a spray of twigs goes on from.
        let mut best: Option<(f64, usize)> = None;
        for (cost, l) in done {
            let [u, v] = links[l].ends;
            let spray = kit.spray(v, norm(sub(v, u)), &|k| self.free(k) && k != but && !on(&links, Some(l), k));
            let cost = cost + spray.map_or(2.5, |s| s.0);
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, l));
            }
        }
        let mut out = Vec::new();
        let mut l = Some(best?.1);
        while let Some(i) = l {
            let b = bit(links[i].bit);
            out.push((links[i].at, Wood { block: b.block.to_owned(), kind: Kind::Limb, ends: links[i].ends, r: b.r, quarter: None }, b.form));
            l = links[i].before;
        }
        out.reverse();
        Some(out)
    }

    /// Take away the wood that no piece joins to the stems.
    fn drop_loose(&mut self) {
        let touch = |p: &Wood, q: &Wood| p.ends.iter().any(|&e| aside(e, &q.ends) <= q.r + 0.42) || q.ends.iter().any(|&e| aside(e, &p.ends) <= p.r + 0.42);
        let mut held: HashSet<Key> = self.put.iter().filter(|(_, w)| matches!(w.kind, Kind::Stem | Kind::Root)).map(|(&k, _)| k).collect();
        let mut next: Vec<Key> = held.iter().copied().collect();
        while let Some(k) = next.pop() {
            let p = &self.put[&k];
            for n in around(k, 2) {
                let Some(q) = self.put.get(&n).filter(|_| !held.contains(&n)) else { continue };
                let beside = (n.0 - k.0).abs().max((n.1 - k.1).abs()).max((n.2 - k.2).abs()) == 1;
                if q.kind == Kind::Tip && beside || touch(p, q) {
                    held.insert(n);
                    next.push(n);
                }
            }
        }
        self.put.retain(|k, _| held.contains(k));
    }
}
