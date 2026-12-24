//! Working on one map with others at the same time, after Archietect's work
//! in Prometheus-Laboratories/Matlas.
//!
//! Each person has the whole map and changes their own copy at once, with
//! no wait for anyone. What changed is told to the others as a [`Change`]:
//! what each element of the map it touched *is* now. One of them, the host,
//! gives all changes an order, and every copy takes them in that order, so
//! that all end up the same.
//!
//! A [`Session`] keeps two copies of the map beside the user's:
//!
//! * `shared`, the map after every change the host has ordered: the same,
//!   element for element, on every computer;
//! * `last`, the map as it was when last looked at: `shared` with one's own
//!   changes the host has not ordered yet on top.
//!
//! What the user's map has that `last` has not is what they did since
//! ([`Session::collect`]). A change of another goes into `shared`, then the
//! places it touched are made anew in `last` (`shared`'s, with one's own
//! waiting changes on top) and in the user's map ([`Session::receive`]).
//!
//! Everything a step of the undo history can hold ([`crate::history`]) is
//! carried: the ground of every level, by cells of 4 × 4 columns; the
//! levels themselves, sculpted ground, caves, structures and paths, graph
//! areas, rivers, villages, buildings and walls, forests, the settings and graphs
//! of the map, and its lists of terrains, covers, layers and the rest. What
//! is each person's own is said in [`settings`]: how they look at the map,
//! where files are on their disk, their selection and their save points.
//!
//! Two people changing one element: the later one in the order stays. A
//! change to what another removed has nothing to go to: it is left out in
//! every copy, and its author is told ([`Outcome::notes`]).
//!
//! Undo takes back one's own steps alone, and leaves what others did to the
//! same places since ([`Session::undo`]).

mod change;
mod clean;
mod numbers;
mod settings;
#[cfg(test)]
mod tests;
mod wire;

pub use change::{Applied, Change, DropReason, Dropped, LevelInfo, Op, Place, Put, Spot, CELLS};
pub use numbers::{Field, Key, List, Numbers, Ring};
pub use wire::{Parts, Refused, FORMAT, MOST_BYTES};

use crate::coords::TilePos;
use crate::level::{Level, LevelId, LevelKind};
use crate::registry::Registry;
use crate::settlements::Item;
use crate::world::{Dimension, DimensionKind, Span, World, WorldMeta};
use change::{Both, Hints, Seen, Stands};
use numbers::Table;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// One's own change, for the host to order.
#[derive(Debug, Clone)]
pub struct Message {
    /// The how-manieth of one's own it is: what [`Session::confirmed`] is
    /// told.
    pub seq: u64,
    pub bytes: Arc<[u8]>,
}

/// An entry of a list that has another number in the user's map than it
/// had: what the interface has chosen by number follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    pub list: List,
    pub from: u32,
    /// `None`: it is gone.
    pub to: Option<u32>,
}

/// What came of a call: what to send, what to redraw, what to say.
#[derive(Debug, Default)]
pub struct Outcome {
    pub send: Vec<Message>,
    /// Where the user's map was changed by others (or by an undo).
    pub spots: HashSet<Spot>,
    /// What of one's own changes could not be kept.
    pub notes: Vec<Dropped>,
    pub moved: Vec<Moved>,
}

impl Outcome {
    fn add(&mut self, other: Outcome) {
        self.send.extend(other.send);
        self.spots.extend(other.spots);
        self.notes.extend(other.notes);
        self.moved.extend(other.moved);
    }
}

/// One step of one's own, to take back.
#[derive(Debug)]
struct Step {
    numbers: Numbers,
    there: Vec<Op>,
    back: Vec<Op>,
}

#[derive(Debug)]
struct Pending {
    seq: u64,
    change: Change,
}

/// The most steps kept to undo, and the most ops in them together.
const STEPS: usize = 200;
const STEP_OPS: usize = 1 << 20;

/// How a change found in the user's map is kept.
#[derive(Clone, Copy, PartialEq, Eq)]
enum As {
    Edit,
    Undo,
    Redo,
}

/// One person's part in working together (see the module's notes).
#[derive(Debug)]
pub struct Session {
    author: u32,
    span: Span,
    /// They look on: what they change is put back.
    viewer: bool,
    shared: World,
    ring: Ring,
    last: World,
    /// Where entries stand in `last`: `ring`, and one's own waiting.
    mine: Ring,
    seen: Vec<Seen>,
    /// The settings of the user's map as they were last looked at.
    meta: WorldMeta,
    pending: VecDeque<Pending>,
    next: u64,
    keys: u32,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

/// What someone who joins is given first; the map's content follows, as
/// changes.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Welcome {
    author: u32,
    viewer: bool,
    /// The first number of the host's own span.
    first: u32,
    map_id: Option<crate::versions::Id>,
    meta: serde_json::Value,
    registry: Registry,
    ring: Ring,
    dims: Vec<Floor>,
}

/// A dimension without its content.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Floor {
    kind: DimensionKind,
    heights: (i32, i32),
    ground: LevelId,
    name: String,
    visible: bool,
    caves: Vec<crate::caves::CaveDef>,
}

fn span_of(first: u32, author: u32) -> Option<Span> {
    let start = author.checked_mul(Span::SIZE)?.checked_add(first)?;
    Some(Span(Some((start, start.checked_add(Span::SIZE)?))))
}

fn give_span(world: &mut World, span: Span) {
    for d in &mut world.dims {
        d.span = span;
        if d.settlements.span.0 != span.0 {
            Arc::make_mut(&mut d.settlements).span = span;
        }
    }
}

/// The map without what is one person's own.
fn stripped(world: &mut World) -> World {
    let mut w = world.snapshot();
    w.points.clear();
    if let Some(meta) = settings::from_shared(&settings::shared(&w.meta)) {
        w.meta = WorldMeta { map_id: w.meta.map_id, ..meta };
    }
    // What names an object the map has not is nothing anyone can draw.
    let n = w.registry.objects.len();
    w.registry.object_layers.iter_mut().for_each(|l| l.objects.retain(|o| (o.0 as usize) < n));
    for d in &mut w.dims {
        if d.forest.trees().any(|t| t.object as usize >= n) {
            Arc::make_mut(&mut d.forest).retain(|t| (t.object as usize) < n);
        }
        d.selection = None;
        d.span = Span::default();
        d.structures.iter_mut().for_each(|s| *s = clean::structure(s));
        d.rivers.iter_mut().for_each(|r| *r = clean::river(r));
        let mut s = (*d.settlements).clone();
        s.span = Span::default();
        s.villages.iter_mut().for_each(|v| *v = clean::village(v));
        s.buildings.iter_mut().for_each(|b| *b = clean::building(b));
        d.settlements = Arc::new(s);
    }
    w
}

/// The same map with nothing in its dimensions.
fn emptied(world: &World) -> World {
    let dims = world.dims.iter().map(|d| {
        let g = d.ground();
        let mut ground = Level::new(g.id, g.name.clone(), LevelKind::Ground);
        ground.visible = g.visible;
        let mut new = Dimension::from_levels(d.kind, d.min_y, d.max_y, vec![ground]);
        new.caves = d.caves.clone();
        new
    }).collect();
    World { meta: world.meta.clone(), registry: world.registry.clone(), dims, points: Vec::new() }
}

/// Everything in the dimensions of `world`, as a change to the same map
/// with nothing in them.
fn content(world: &World) -> Parts {
    let numbers = Numbers { known: numbers::lens(world).map(|n| n as u32).to_vec(), tail: Vec::new() };
    Parts { numbers, ops: change::diff(&emptied(world), world, &Hints::default()).there.into() }
}

impl Session {
    /// Open `map` to others, as their host. An error names what of the map
    /// cannot be shared.
    pub fn host(map: &mut World) -> Result<Session, Vec<Dropped>> {
        use rayon::prelude::*;
        let first = map.dims.iter().flat_map(|d| {
            let s = &d.settlements;
            d.levels.iter().map(|l| l.id.0).chain(d.structures.iter().map(|s| s.id)).chain(d.areas.iter().map(|a| a.id)).chain(d.rivers.iter().map(|r| r.id)).chain(s.villages.iter().flat_map(|v| std::iter::once(v.id).chain(v.districts.iter().map(|d| d.id)))).chain(s.buildings.iter().map(|b| b.id)).chain(s.walls.iter().map(|w| w.id)).collect::<Vec<_>>()
        }).max().unwrap_or(0);
        let first = (first / Span::SIZE).saturating_add(1).saturating_mul(Span::SIZE);
        let shared = stripped(map);
        let bad: Vec<Dropped> = content(&shared).ops.par_iter().filter_map(|op| wire::check(op).err().map(|why| Dropped { what: change::name_of(op), why })).collect();
        if !bad.is_empty() {
            return Err(bad);
        }
        let Some(span) = span_of(first, 0) else { return Err(vec![Dropped { what: "the numbers of the map".into(), why: DropReason::TooMuch }]) };
        Ok(Session::over(map, shared, Ring::default(), 0, span, false))
    }

    fn over(map: &mut World, shared: World, ring: Ring, author: u32, span: Span, viewer: bool) -> Session {
        give_span(map, span);
        let mut s = Session { author, span, viewer, last: shared.clone(), shared, mine: ring.clone(), ring, seen: Vec::new(), meta: map.meta.clone(), pending: VecDeque::new(), next: 0, keys: 0, undo: Vec::new(), redo: Vec::new() };
        s.settle(map);
        s
    }

    /// Who one is in the session: 0 is the host.
    pub fn author(&self) -> u32 {
        self.author
    }

    pub fn is_viewer(&self) -> bool {
        self.viewer
    }

    /// Whether changes of one's own wait for the host's order.
    pub fn waits(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// A viewer is let change the map, or the other way round.
    pub fn set_viewer(&mut self, viewer: bool) {
        self.viewer = viewer;
    }

    /// What to send to someone who joins as `author` (a number never given
    /// before in the session): the welcome, then the map in parts. Every
    /// change ordered from now on goes after them.
    pub fn welcome(&self, author: u32, viewer: bool) -> Option<(Vec<u8>, Parts)> {
        let first = self.span.0?.0.checked_sub(self.author.checked_mul(Span::SIZE)?)?;
        span_of(first, author)?;
        let w = &self.shared;
        let dims = w.dims.iter().map(|d| Floor { kind: d.kind, heights: (d.min_y, d.max_y), ground: d.ground().id, name: d.ground().name.clone(), visible: d.ground().visible, caves: d.caves.to_vec() }).collect();
        let welcome = Welcome { author, viewer, first, map_id: w.meta.map_id, meta: settings::shared(&w.meta), registry: w.registry.clone(), ring: self.ring.clone(), dims };
        Some((crate::codec::zstd_compress(&serde_json::to_vec(&welcome).ok()?), content(w)))
    }

    /// The user's map is as `last`: what is asked of it next is what it
    /// does from now on.
    fn settle(&mut self, map: &mut World) {
        give_span(map, self.span);
        for d in &mut map.dims {
            d.levels.iter_mut().for_each(|l| drop(l.touched.take()));
            drop(d.voxels.touched.take());
        }
        self.seen = map.dims.iter().map(Seen::of).collect();
        self.meta = map.meta.clone();
    }

    /// Whether the ground, the structures and the villages of `map` are
    /// untouched since the last look: no more than a glance at each. The
    /// settings and the lists are compared by value, which on a map of many
    /// objects takes longer: [`Session::collect`] does.
    pub fn is_quiet(&self, map: &World) -> bool {
        self.seen.len() == map.dims.len() && self.seen.iter().zip(&map.dims).all(|(s, d)| s.is(d) && d.voxels.touched.is_quiet() && d.levels.iter().all(|l| l.touched.is_quiet()))
    }

    /// Find what the user changed in `map` since the last call, and keep it
    /// as one step to undo. To be called between two steps of the user, not
    /// within a stroke.
    pub fn collect(&mut self, map: &mut World) -> Outcome {
        self.collect_as(map, As::Edit)
    }

    fn collect_as(&mut self, map: &mut World, way: As) -> Outcome {
        let mut out = Outcome::default();
        if self.is_quiet(map) && self.meta == map.meta && self.last.registry == map.registry && self.last.dims.iter().zip(&map.dims).all(|(a, b)| a.caves == b.caves) {
            return out;
        }
        numbers::lengthen(&self.last, map);
        let mut hints = Hints { seen: std::mem::take(&mut self.seen), ..Hints::default() };
        for d in &mut map.dims {
            for l in &mut d.levels {
                let touched = l.touched.take();
                let look: Vec<TilePos> = match &touched {
                    Some(set) => set.iter().copied().collect(),
                    None => l.positions().collect(),
                };
                l.encode_blobs(&look);
                hints.tiles.extend(touched.map(|t| ((d.kind, l.id), t)));
            }
            hints.voxels.extend(d.voxels.touched.take().map(|t| (d.kind, t)));
        }
        let Both { there, back } = change::diff(&self.last, map, &hints);
        if there.is_empty() {
            self.settle(map);
            return out;
        }
        if self.viewer {
            out.notes.push(Dropped { what: change::name_of(&there[0]), why: DropReason::NotYours });
            self.bring(map, &mut out);
            return out;
        }
        out.notes.extend(there.iter().filter_map(|op| wire::check(op).err().map(|why| Dropped { what: change::name_of(op), why })));
        if !out.notes.is_empty() {
            self.bring(map, &mut out);
            return out;
        }
        let numbers = self.numbers_of(map);
        let (mut spots, mut whole) = (HashSet::new(), true);
        let before = self.mine.clone();
        for bytes in (Parts { numbers: numbers.clone(), ops: there.iter().cloned().collect() }) {
            // What the others will read of it is what goes into `last`.
            let Ok(change) = wire::decode(&bytes) else {
                out.notes.push(Dropped { what: "a change too large".into(), why: DropReason::TooMuch });
                whole = false;
                break;
            };
            let applied = change::apply(&mut self.last, &mut self.mine, &change, None);
            whole &= applied.dropped.is_empty();
            out.notes.extend(applied.dropped);
            spots.extend(change::spots(&change, &self.mine));
            let seq = self.next;
            self.next += 1;
            out.send.push(Message { seq, bytes: bytes.into() });
            self.pending.push_back(Pending { seq, change });
        }
        if !whole || numbers::lens(&self.last) != numbers::lens(map) {
            // Something of it did not go in, or was there already under
            // another number: the map takes what the others will have.
            for list in List::ALL {
                for (k, key) in numbers.tail.get(list as usize).into_iter().flatten().enumerate() {
                    let from = numbers.known[list as usize] + k as u32;
                    let to = self.mine.at(list, *key);
                    if before.at(list, *key).is_none_or(|b| b == from) && to != Some(from) {
                        out.moved.push(Moved { list, from, to });
                    }
                }
            }
            self.bring(map, &mut out);
        } else {
            self.settle(map);
        }
        let step = Step { numbers, there, back };
        match way {
            As::Undo => self.redo.push(step),
            As::Redo => self.undo.push(step),
            As::Edit => {
                self.redo.clear();
                self.undo.push(step);
            }
        }
        let mut ops = 0;
        let keep = self.undo.iter().rev().take_while(|s| { ops += s.there.len(); ops <= STEP_OPS || ops == s.there.len() }).take(STEPS).count();
        self.undo.drain(..self.undo.len() - keep);
        out
    }

    /// The lists of caves of the dimensions one has put in and that have not
    /// come back from the host yet: `shared`'s, if it has any, are of another
    /// dimension.
    fn fresh(&self) -> Vec<List> {
        let mut there: Vec<(DimensionKind, bool)> = self.shared.dims.iter().map(|d| (d.kind, false)).collect();
        for op in self.pending.iter().flat_map(|p| &p.change.ops) {
            match op {
                Op::Dimension { dim, heights: None, .. } => there.retain(|t| t.0 != *dim),
                // (One that was there already is not put in.)
                Op::Dimension { dim, new: true, .. } if there.iter().all(|t| t.0 != *dim) => there.push((*dim, true)),
                _ => {}
            }
        }
        there.into_iter().filter(|t| t.1).map(|t| List::caves(t.0)).collect()
    }

    /// The numbers `map` gives, whose entries past `shared`'s are one's own.
    fn numbers_of(&mut self, map: &World) -> Numbers {
        let mut known = numbers::lens(&self.shared);
        let last = numbers::lens(&self.last);
        let len = numbers::lens(map);
        self.fresh().iter().for_each(|&list| known[list as usize] = 0);
        for d in map.dims.iter().filter(|d| change::dimension_of(&self.last, d.kind).is_none()) {
            let k = List::caves(d.kind) as usize;
            known[k] = len[k];
        }
        let mut tail: Vec<Vec<Key>> = Vec::new();
        for list in List::ALL_BY_NUMBER {
            let k = list as usize;
            // The caves of a dimension just added are numbered with it.
            while known[k] < len[k].min(last[k]) && self.mine.key(list, known[k] as u32).is_none() {
                known[k] += 1;
            }
            tail.push((known[k]..len[k]).map(|i| self.mine.key(list, i as u32).unwrap_or_else(|| {
                self.keys += 1;
                (self.author as u64) << 32 | self.keys as u64
            })).collect());
        }
        if tail.iter().all(Vec::is_empty) {
            tail.clear();
        }
        Numbers { known: known.map(|n| n as u32).to_vec(), tail }
    }

    /// Make `map` what `last` is, wherever it is not.
    fn bring(&mut self, map: &mut World, out: &mut Outcome) {
        map.registry = self.last.registry.clone();
        for d in &mut map.dims {
            if let Some(l) = change::dimension_of(&self.last, d.kind) {
                d.caves = l.caves.clone();
            }
        }
        for d in &mut map.dims {
            for l in &mut d.levels {
                let all: Vec<TilePos> = l.positions().collect();
                l.encode_blobs(&all);
            }
        }
        let spots = change::differing(&self.last, map);
        self.lay(map, spots, out);
    }

    /// Copy `spots` of `last` to the user's map, which is then as `last`.
    fn lay(&mut self, map: &mut World, spots: HashSet<Spot>, out: &mut Outcome) {
        let mut order: Vec<Spot> = spots.iter().copied().collect();
        order.sort_unstable();
        for &spot in &order {
            change::copy(&self.last, map, spot);
        }
        out.spots.extend(spots);
        self.settle(map);
    }

    /// Take in the change `bytes` of `author`, the next in the host's
    /// order. An error leaves everything as it was: the host refuses such a
    /// change; from the host itself, it ends the session. What the user did
    /// meanwhile is in [`Outcome::send`], and goes after it.
    pub fn receive(&mut self, map: &mut World, author: u32, bytes: &[u8]) -> Result<Outcome, Refused> {
        let change = self.read(author, bytes)?;
        let mut out = self.collect(map);
        let applied = change::apply(&mut self.shared, &mut self.ring, &change, None);
        let mine = |f: &dyn Fn(&Op) -> bool| self.pending.iter().any(|p| p.change.ops.iter().any(f));
        let stack = applied.spots.iter().any(|s| matches!(s, Spot::Levels(_)));
        // A level that goes or comes back takes what one did on it with it.
        let slabs = |op: &Op| matches!(op, Op::Level { .. }) || matches!(op, Op::Tile { level, .. } if level.0 != 0);
        let dims = applied.spots.contains(&Spot::Dimensions);
        if dims || applied.added && mine(&|op| matches!(op, Op::Entry { new: true, .. })) || stack && mine(&slabs) {
            self.rebuild(map, &mut out);
            return Ok(out);
        }
        // (The caves of a dimension one has put back meanwhile are others.)
        let fresh = self.fresh();
        self.mine.merge(&self.ring, |list| !fresh.contains(&list));
        self.anew(map, applied.spots, &mut out);
        Ok(out)
    }

    /// Read a change of `author`, and see that it can be one.
    fn read(&self, author: u32, bytes: &[u8]) -> Result<Change, Refused> {
        let change = wire::decode(bytes)?;
        let own = change.numbers.tail.iter().flatten().all(|k| (k >> 32) as u32 == author);
        if !own || !change.numbers.check(&numbers::lens(&self.shared)) || change.numbers.tail.iter().any(|t| t.len() > 1 << 16) {
            return Err(Refused::Damaged);
        }
        Ok(change)
    }

    /// Make `spots` anew in `last` and in the user's map: `shared`'s, with
    /// what waits on top.
    fn anew(&mut self, map: &mut World, spots: HashSet<Spot>, out: &mut Outcome) {
        // A dimension or a level one has taken out and put back meanwhile
        // is another by now: nothing of `shared`'s goes into it, and it is
        // not made again without what one put in it.
        let replaced = |spot: &Spot| self.pending.iter().flat_map(|p| p.change.ops.iter()).any(|op| match (op, spot) {
            (Op::Dimension { dim, heights, new, .. }, _) if *new || heights.is_none() => *spot == Spot::Dimensions || spot.dimension() == Some(*dim),
            (Op::Level { dim, put }, Spot::Levels(d)) if put.new || put.value.is_none() => d == dim,
            (Op::Level { dim, put }, Spot::Tile(d, level, _)) if put.new || put.value.is_none() => d == dim && level.0 == put.id,
            _ => false,
        });
        if spots.iter().any(replaced) {
            return self.rebuild(map, out);
        }
        let mut order: Vec<Spot> = spots.iter().copied().collect();
        order.sort_unstable();
        for &spot in &order {
            change::copy(&self.shared, &mut self.last, spot);
        }
        for p in &self.pending {
            change::apply(&mut self.last, &mut self.mine, &p.change, Some(&spots));
        }
        self.lay(map, spots, out);
    }

    /// Make `last` again from `shared` and what waits, and the user's map
    /// with it.
    fn rebuild(&mut self, map: &mut World, out: &mut Outcome) {
        let before = std::mem::replace(&mut self.mine, self.ring.clone());
        self.last = self.shared.clone();
        for p in &self.pending {
            change::apply(&mut self.last, &mut self.mine, &p.change, None);
        }
        for (list, key, from) in before.all() {
            let to = self.mine.at(list, key);
            if to != Some(from) {
                out.moved.push(Moved { list, from, to });
            }
        }
        self.bring(map, out);
    }

    /// The host has ordered one's own change `seq`, the first that waits.
    pub fn confirmed(&mut self, map: &mut World, seq: u64) -> Result<Outcome, Refused> {
        if self.pending.front().is_none_or(|p| p.seq != seq) {
            return Err(Refused::Damaged);
        }
        let Some(p) = self.pending.pop_front() else { return Err(Refused::Damaged) };
        let applied = change::apply(&mut self.shared, &mut self.ring, &p.change, None);
        let mut out = Outcome::default();
        if !applied.dropped.is_empty() {
            // Someone was there before: one's copy takes what all have.
            let spots = change::spots(&p.change, &self.ring);
            out = self.collect(map);
            out.notes.extend(applied.dropped);
            if spots.iter().any(|s| matches!(s, Spot::Dimensions | Spot::Levels(_))) {
                self.rebuild(map, &mut out);
            } else {
                self.anew(map, spots, &mut out);
            }
        }
        Ok(out)
    }

    /// Order all that waits of one's own: the host's changes are in order as
    /// they are made.
    pub fn order_own(&mut self, map: &mut World) -> Outcome {
        let mut out = Outcome::default();
        while let Some(seq) = self.pending.front().map(|p| p.seq) {
            if let Ok(o) = self.confirmed(map, seq) {
                out.add(o);
            }
        }
        out
    }

    /// The host did not take one's own change `seq`: it is taken back.
    pub fn refused(&mut self, map: &mut World, seq: u64) -> Outcome {
        let mut out = self.collect(map);
        if let Some(i) = self.pending.iter().position(|p| p.seq == seq) {
            if let Some(p) = self.pending.remove(i) {
                out.notes.extend(p.change.ops.first().map(|op| Dropped { what: change::name_of(op), why: DropReason::Refused }));
            }
            self.rebuild(map, &mut out);
        }
        out
    }

    /// Take back one's own last step, where it still stands as one left it.
    pub fn undo(&mut self, map: &mut World) -> Outcome {
        self.turn(map, As::Undo)
    }

    /// Do again the step last taken back.
    pub fn redo(&mut self, map: &mut World) -> Outcome {
        self.turn(map, As::Redo)
    }

    fn turn(&mut self, map: &mut World, way: As) -> Outcome {
        let mut out = self.collect(map);
        let step = if way == As::Undo { self.undo.pop() } else { self.redo.pop() };
        let Some(step) = step else { return out };
        let Some(ops) = self.still(map, &step, &mut out.notes) else { return out };
        let change = Change { numbers: step.numbers, ops };
        let applied = change::apply(map, &mut self.mine.clone(), &change, None);
        out.notes.extend(applied.dropped);
        out.spots.extend(applied.spots);
        out.add(self.collect_as(map, way));
        out
    }

    /// What takes `step` back, but where others changed the ground since.
    /// `None`: it is refused whole, an element of it being another's now.
    fn still(&self, map: &World, step: &Step, notes: &mut Vec<Dropped>) -> Option<Vec<Op>> {
        let table = Table::new(&step.numbers, &self.mine);
        let meta = settings::shared(&map.meta);
        let mut left: HashMap<Spot, Option<Vec<u16>>> = HashMap::new();
        let mut say = |op: &Op| {
            let note = Dropped { what: change::name_of(op), why: DropReason::Changed };
            if !notes.contains(&note) {
                notes.push(note);
            }
        };
        let ground = |op: &Op| match op {
            Op::Tile { dim, level, pos, .. } => Some(Spot::Tile(*dim, *level, *pos)),
            Op::Voxels { dim, pos, .. } => Some(Spot::Voxels(*dim, *pos)),
            Op::Forest { dim, pos, .. } => Some(Spot::Forest(*dim, *pos)),
            _ => None,
        };
        for op in &step.there {
            match (change::stands(map, &meta, &table, op), ground(op)) {
                (Stands::Yes, _) => {}
                (Stands::Cells(c), Some(spot)) => {
                    let all = matches!(op, Op::Tile { cells, .. } if cells.len() == c.len());
                    if !all {
                        say(op);
                        left.insert(spot, Some(c));
                    }
                }
                (_, Some(spot)) => {
                    say(op);
                    left.insert(spot, None);
                }
                (_, None) => {
                    say(op);
                    return None;
                }
            }
        }
        if let Some(op) = step.there.iter().find(|op| holds_others(map, step, op, &left)) {
            say(op);
            return None;
        }
        Some(step.back.iter().filter_map(|op| {
            let Some(stays) = ground(op).and_then(|spot| left.get(&spot)) else { return Some(op.clone()) };
            match (op, stays) {
                (Op::Tile { dim, level, pos, tile: Some(t), new, .. }, Some(cells)) => Some(Op::Tile { dim: *dim, level: *level, pos: *pos, cells: cells.clone(), tile: Some(t.clone()), new: *new }),
                _ => None,
            }
        }).collect())
    }

    /// Stop working together: the map is the user's alone again.
    pub fn leave(self, map: &mut World) {
        give_span(map, Span::default());
        for d in &mut map.dims {
            d.levels.iter_mut().for_each(|l| l.touched.stop());
            d.voxels.touched.stop();
        }
    }
}

/// Whether what `op` made (a dimension, a level, a village) holds by now
/// what the step did not put there, which would go with it.
fn holds_others(map: &World, step: &Step, op: &Op, left: &HashMap<Spot, Option<Vec<u16>>>) -> bool {
    match op {
        Op::Level { dim, put } if put.new => {
            let Some(level) = change::dimension_of(map, *dim).and_then(|d| d.levels.iter().find(|l| l.id.0 == put.id)) else { return false };
            let made: HashSet<TilePos> = step.there.iter().filter_map(|o| match o { Op::Tile { dim: d, level: l, pos, .. } if d == dim && l.0 == put.id => Some(*pos), _ => None }).collect();
            level.positions().any(|p| !made.contains(&p) || left.contains_key(&Spot::Tile(*dim, level.id, p)))
        }
        Op::Village { dim, put } if put.new => {
            let Some(d) = change::dimension_of(map, *dim) else { return false };
            let mut parts: HashSet<u32> = d.settlements.village(put.id).into_iter().flat_map(|v| v.districts.iter().map(|d| d.id)).collect();
            parts.insert(put.id);
            let made = |f: &dyn Fn(&Op) -> bool| step.there.iter().any(f);
            d.settlements.buildings.iter().any(|b| b.village == Some(put.id) && !made(&|o| matches!(o, Op::Building { put: p, .. } if p.id == b.id)))
                || d.settlements.walls.iter().any(|w| w.village == Some(put.id) && !made(&|o| matches!(o, Op::Wall { put: p, .. } if p.id == w.id)))
                || d.structures.iter().any(|s| matches!(s.owner, Some(Item::Village(v) | Item::District(v)) if parts.contains(&v)) && !made(&|o| matches!(o, Op::Structure { put: p, .. } if p.id == s.id)))
        }
        Op::Dimension { dim, new: true, .. } => {
            let without = World { meta: map.meta.clone(), registry: map.registry.clone(), dims: map.dims.iter().filter(|d| d.kind != *dim).cloned().collect(), points: Vec::new() };
            let now = change::diff(&without, map, &Hints::default()).there.len();
            let then = step.there.iter().filter(|o| o.dimension() == Some(*dim)).count();
            now != then || left.keys().any(|s| matches!(s, Spot::Tile(d, ..) | Spot::Voxels(d, _) | Spot::Forest(d, _) if d == dim))
        }
        _ => false,
    }
}

/// A map being received by someone who joins.
#[derive(Debug)]
pub struct Joining {
    author: u32,
    viewer: bool,
    span: Span,
    world: World,
    ring: Ring,
}

/// The most bytes of a welcome once read.
const MOST_WELCOME: usize = 512 << 20;

impl Joining {
    pub fn new(welcome: &[u8]) -> Result<Joining, Refused> {
        match crate::codec::zstd_content_size(welcome) {
            Some(n) if n <= MOST_WELCOME => {}
            Some(_) => return Err(Refused::TooMuch),
            None => return Err(Refused::Damaged),
        }
        let raw = crate::codec::zstd_decompress_section(welcome).map_err(|_| Refused::Damaged)?;
        let w: Welcome = serde_json::from_slice(&raw).map_err(|_| Refused::Damaged)?;
        let sound = |ok: bool| if ok { Ok(()) } else { Err(Refused::Damaged) };
        let span = span_of(w.first, w.author).ok_or(Refused::Damaged)?;
        let meta = settings::from_shared(&w.meta).ok_or(Refused::Damaged)?;
        let meta = WorldMeta { map_id: w.map_id, ..meta };
        let r = &w.registry;
        sound(!r.blocks.is_empty() && !r.terrains.is_empty() && !r.biomes.is_empty() && !w.dims.is_empty() && w.dims.len() <= 3)?;
        let mut dims: Vec<Dimension> = Vec::new();
        for f in w.dims {
            sound(!dims.iter().any(|d| d.kind == f.kind) && f.heights.0 < f.heights.1 && f.heights.0 >= -4096 && f.heights.1 <= 4096 && f.ground.0 < u32::MAX)?;
            let mut ground = Level::new(f.ground, f.name, LevelKind::Ground);
            ground.visible = f.visible;
            let mut d = Dimension::from_levels(f.kind, f.heights.0, f.heights.1, vec![ground]);
            d.caves = crate::caves::CaveLayers::new(f.caves);
            dims.push(d);
        }
        let world = World { meta, registry: w.registry, dims, points: Vec::new() };
        // The lists hold no more than changes could have them hold.
        sound(List::ALL.iter().all(|&l| numbers::len(&world, l) <= 1 << 16) && w.ring.len() <= 1 << 20)?;
        for i in 0..world.registry.objects.len() {
            let o = &world.registry.objects[i];
            sound(o.blocks.len() == o.size.iter().map(|&s| s as usize).product::<usize>() && o.blocks.iter().all(|&b| (b as usize) < o.palette.len().max(1)))?;
        }
        let n = world.registry.objects.len();
        sound(world.registry.object_layers.iter().all(|l| l.objects.iter().all(|o| (o.0 as usize) < n)))?;
        Ok(Joining { author: w.author, viewer: w.viewer, span, world, ring: w.ring.index() })
    }

    /// The next part of the map.
    pub fn add(&mut self, part: &[u8]) -> Result<(), Refused> {
        let change = wire::decode(part)?;
        if !change.numbers.check(&numbers::lens(&self.world)) || !change.numbers.tail.is_empty() {
            return Err(Refused::Damaged);
        }
        let applied = change::apply(&mut self.world, &mut self.ring, &change, None);
        if applied.dropped.is_empty() { Ok(()) } else { Err(Refused::Damaged) }
    }

    /// The map, and one's part in it.
    pub fn finish(self) -> (Session, World) {
        let mut map = self.world.clone();
        for d in &mut map.dims {
            d.levels.iter_mut().for_each(Level::mark_all_dirty);
            d.voxels.mark_all_dirty();
        }
        let s = Session::over(&mut map, self.world, self.ring, self.author, self.span, self.viewer);
        (s, map)
    }
}
