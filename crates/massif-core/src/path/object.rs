//! A path built stays an object of the map, as a river does: its structure
//! keeps the points it was drawn through and all it was built with
//! ([`Laid`]), and what the land lost to it, so that it is taken up again,
//! built again elsewhere or taken away, the land under it given back as it
//! was, with what was sculpted or painted since.
//!
//! Paths lie one over the other: a path built over another joins it and
//! takes some of its blocks. Changing the one below therefore takes off
//! those over it, the last built first, and lays them again over the new
//! one. All of it is part of one step of the history.

use super::course::PathPoint;
use super::lay::{PathPlan, PathReport, PathSpec, build_path, plan_path};
use super::plan::{Crossing, Works};
use crate::coords::{TilePos, local_index};
use crate::forest::{Forest, Tree};
use crate::history::{Edit, History};
use crate::layer_stack::{Entry, Kind};
use crate::structures::{Piece, Section, Structure, take_away};
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// What a path keeps of how it was built.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laid {
    pub points: Vec<PathPoint>,
    pub spec: PathSpec,
    /// How high one walks on each column of its way, in half blocks, in the
    /// order of [`Structure::way`].
    #[serde(default)]
    pub walk: Vec<i16>,
    #[serde(default, skip_serializing_if = "Took::is_empty")]
    pub took: Took,
}

/// What the land and the structures there lost to a path.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Took {
    /// The height it left each column of [`Structure::ground`], in its
    /// order: sculpted since, the column keeps the difference.
    pub left: Vec<f32>,
    /// The layers it cleared: a column's cover, objects and understory.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plants: Vec<(i32, i32, [u16; 3])>,
    /// And those stacked over them: the slot, the layer and its strength.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stacked: Vec<(i32, i32, u8, u16, u8)>,
    /// The trees standing by themselves it felled.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trees: Vec<(i32, i32, u32, u16, u8, bool)>,
    /// Blocks of other structures.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lent: Vec<Lent>,
}

/// The blocks one structure lost to a path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lent {
    pub id: u32,
    /// Tells the structure from another made since under its number.
    pub mark: u64,
    pub blocks: Vec<([i32; 3], String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
}

/// What a structure is known by as long as it is not made again.
fn mark(s: &Structure) -> u64 {
    let own = s.pieces.iter().filter(|p| p.template != super::lay::BESIDE).count();
    format!("{}|{}|{own}|{:?}", s.name, s.seed, s.recipe).bytes().fold(0xcbf2_9ce4_8422_2325u64, |n, b| (n ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

fn by_place(s: &Structure) -> BTreeMap<[i32; 3], &str> {
    s.sections.iter().flat_map(|sec| sec.blocks.iter().map(|&(i, k)| (sec.block(i), s.palette[k as usize].as_str()))).collect()
}

impl Took {
    pub fn is_empty(&self) -> bool {
        *self == Took::default()
    }

    /// Note that `old` became `new`, the blocks missing taken from it.
    pub(super) fn lend(&mut self, old: &Structure, new: &Structure) {
        let left = by_place(new);
        let blocks: Vec<([i32; 3], String)> = by_place(old).into_iter().filter(|(p, _)| !left.contains_key(p)).map(|(p, s)| (p, s.to_owned())).collect();
        let pieces: Vec<Piece> = old.pieces.iter().filter(|p| !new.pieces.contains(p)).cloned().collect();
        if blocks.is_empty() && pieces.is_empty() {
            return;
        }
        match self.lent.iter_mut().find(|l| l.id == old.id) {
            Some(l) => {
                l.blocks.extend(blocks);
                l.pieces.extend(pieces);
            }
            None => self.lent.push(Lent { id: old.id, mark: mark(old), blocks, pieces }),
        }
    }

    /// The layers of a column, before they are cleared.
    pub(super) fn plants_of(tile: &crate::tile::Tile, (x, z): (i32, i32), cover: bool, plants: &mut Vec<(i32, i32, [u16; 3])>, stacked: &mut Vec<(i32, i32, u8, u16, u8)>) {
        let i = local_index(x, z);
        let was = [if cover { tile.cover.get(i) } else { 0 }, tile.objects.get(i), tile.understory.get(i)];
        if was != [0; 3] {
            plants.push((x, z, was));
        }
        if tile.stacked.has(i) {
            stacked.extend(tile.stacked.entries(i).filter(|e| matches!(e.kind, Kind::Objects | Kind::Understory) || cover && e.kind == Kind::Cover).map(|e| (x, z, e.kind as u8, e.layer, e.strength)));
        }
    }
}

/// Put back what structure `s`, just taken off the list, had taken but the
/// land's heights and water: where nothing has come in its place.
pub(crate) fn give_back(edit: &mut Edit, s: &Structure) {
    let Some(laid) = &s.laid else { return };
    let took = &laid.took;
    // Not under a path that is still there.
    let held: HashSet<(i32, i32)> = {
        let r = s.columns();
        let near = |c: (i32, i32)| (r.x0 - 24..r.x1 + 24).contains(&c.0) && (r.z0 - 24..r.z1 + 24).contains(&c.1);
        edit.dim().structures.iter().filter(|o| o.is_path()).flat_map(|o| o.tops().into_keys()).filter(|c| near(*c)).collect()
    };
    type Of = (Vec<((i32, i32), [u16; 3])>, Vec<((i32, i32), Entry)>);
    let mut tiles: HashMap<TilePos, Of> = HashMap::new();
    for &(x, z, was) in took.plants.iter().filter(|p| !held.contains(&(p.0, p.1))) {
        tiles.entry(TilePos::containing(x, z)).or_default().0.push(((x, z), was));
    }
    for &(x, z, kind, layer, strength) in took.stacked.iter().filter(|p| !held.contains(&(p.0, p.1))) {
        if let Some(e) = Entry::unpack((kind as u32) << 24 | (strength as u32) << 16 | layer as u32) {
            tiles.entry(TilePos::containing(x, z)).or_default().1.push(((x, z), e));
        }
    }
    if let Some(rect) = tiles.keys().map(|t| t.rect()).reduce(|a, b| a.union(&b)) {
        edit.par_tiles(tiles.keys().copied().collect::<Vec<_>>(), rect, false, |pos, _, tile| {
            let (plants, stacked) = &tiles[&pos];
            // What was painted there since stays, alone.
            let mut open: HashMap<((i32, i32), usize), bool> = HashMap::new();
            for &(c, _) in stacked {
                let i = local_index(c.0, c.1);
                open.extend([(Kind::Cover, tile.cover.get(i)), (Kind::Objects, tile.objects.get(i)), (Kind::Understory, tile.understory.get(i))].map(|(k, v)| ((c, k as usize), v == 0)));
            }
            for &(c, was) in plants {
                let i = local_index(c.0, c.1);
                for (plane, was) in [&mut tile.cover, &mut tile.objects, &mut tile.understory].into_iter().zip(was) {
                    if was != 0 && plane.get(i) == 0 {
                        plane.set(i, was);
                    }
                }
            }
            for &(c, e) in stacked {
                if open.get(&(c, e.kind as usize)) == Some(&true) {
                    tile.stacked.add(local_index(c.0, c.1), e);
                }
            }
            tile.compact();
        });
    }
    if !took.trees.is_empty() {
        let mut forest: Forest = (*edit.dim().forest).clone();
        let there: HashSet<(i32, i32)> = forest.trees().map(|t| (t.x, t.z)).collect();
        let back = took.trees.iter().map(|&(x, z, object, layer, turn, mirror)| Tree { x, z, object, layer, turn, mirror }).filter(|t| !there.contains(&(t.x, t.z)) && !held.contains(&(t.x, t.z)));
        forest.extend(Forest::new(back));
        edit.set_forest(forest);
    }
    for l in &took.lent {
        let Some(n) = edit.dim().structures.iter().position(|o| o.id == l.id && mark(o) == l.mark) else { continue };
        let mut o = (*edit.dim().structures[n]).clone();
        o.set_blocks(&l.blocks);
        o.pieces.extend(l.pieces.iter().filter(|p| !o.pieces.contains(p)).cloned().collect::<Vec<_>>());
        edit.structures_mut()[n] = Arc::new(o);
    }
}

impl Structure {
    /// Set blocks of its own, where it has none.
    pub(crate) fn set_blocks(&mut self, blocks: &[([i32; 3], String)]) {
        let mut numbers: HashMap<String, u16> = self.palette.iter().enumerate().map(|(k, s)| (s.clone(), k as u16)).collect();
        let mut at: BTreeMap<[i32; 3], usize> = self.sections.iter().enumerate().map(|(k, s)| (s.pos, k)).collect();
        for ([x, y, z], state) in blocks {
            let k = *numbers.entry(state.clone()).or_insert_with(|| {
                self.palette.push(state.clone());
                self.palette.len() as u16 - 1
            });
            let pos = [x >> 4, y >> 4, z >> 4];
            let n = *at.entry(pos).or_insert_with(|| {
                self.sections.push(Section { pos, blocks: Vec::new() });
                self.sections.len() - 1
            });
            let i = Section::index(*x, *y, *z);
            let list = &mut self.sections[n].blocks;
            if let Err(place) = list.binary_search_by_key(&i, |b| b.0) {
                list.insert(place, (i, k));
            }
        }
        // (The colours follow the palette: without them, they are known by
        // the blocks' names.)
        if self.colors.len() != self.palette.len() {
            self.colors.clear();
        }
        self.finish();
    }

    /// The columns of its way and how high one walks there, a path's that
    /// kept them.
    pub fn walked(&self) -> Option<HashMap<(i32, i32), f32>> {
        let laid = self.laid.as_ref()?;
        let cells = self.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z)));
        (self.way.iter().map(|r| r[2] as usize).sum::<usize>() == laid.walk.len()).then(|| cells.zip(laid.walk.iter().map(|h| *h as f32 / 2.0)).collect())
    }
}

/// Where a path lies, its blocks and the land it moved, in squares of 4
/// blocks.
fn squares(s: &Structure) -> HashSet<(i32, i32)> {
    s.tops().into_keys().chain(s.ground.iter().map(|g| (g.0, g.1))).map(|c| (c.0 >> 2, c.1 >> 2)).collect()
}

/// The paths built over path `k` of `list`, or over one that is: those to be
/// laid again when it changes. One that only comes to it is one of them, though
/// they have no column in common: what stands beside a path makes way
/// for the other, and the plants there went with the first. (A path of before
/// paths were objects stays where it is.)
pub fn over(list: &[Arc<Structure>], k: usize) -> Vec<usize> {
    // (As far as the banks and what stands on them.)
    let around = |own: &HashSet<(i32, i32)>| own.iter().flat_map(|c| (-2..=2).flat_map(move |dz| (-2..=2).map(move |dx| (c.0 + dx, c.1 + dz)))).collect::<Vec<_>>();
    let mut under: HashSet<(i32, i32)> = around(&squares(&list[k])).into_iter().collect();
    let mut out = Vec::new();
    for (n, s) in list.iter().enumerate().skip(k + 1).filter(|(_, s)| s.laid.is_some()) {
        let own = squares(s);
        if own.iter().any(|c| under.contains(c)) {
            under.extend(around(&own));
            out.push(n);
        }
    }
    out
}

/// Take path `id` off the map with those over it: these, in the order they
/// were built, to lay again. `None` when it is not there.
pub fn take_off(edit: &mut Edit, id: u32) -> Option<Vec<Arc<Structure>>> {
    let list = &edit.dim().structures;
    let k = list.iter().position(|s| s.id == id)?;
    let above = over(list, k);
    let out = above.iter().map(|&n| list[n].clone()).collect();
    for &n in above.iter().rev() {
        take_away(edit, n);
    }
    take_away(edit, k);
    Some(out)
}

/// What laying paths asks of who does it: whether the map's version has a
/// block, and what a structure is given (its colours).
pub struct With<'a> {
    pub exists: &'a dyn Fn(&str) -> bool,
    pub dress: &'a dyn Fn(&mut Structure),
}

/// Lay a path worked out under number `id`.
pub fn lay_plan(history: &mut History, world: &mut World, dim: usize, plan: &PathPlan, spec: &PathSpec, id: Option<u32>, with: &With) -> PathReport {
    let mut report = build_path(history, world, dim, plan, spec, with.exists, with.dress);
    if let Some(id) = id.filter(|&id| report.id > 0 && world.dims[dim].structures.iter().all(|s| s.id != id)) {
        let mut edit = history.edit(world, 0);
        if let Some(s) = edit.structures_mut().last_mut() {
            Arc::make_mut(s).id = id;
        }
        report.id = id;
    }
    report
}

/// Lay a path through `points` under number `id`.
pub fn lay_as(history: &mut History, world: &mut World, dim: usize, points: &[PathPoint], spec: &PathSpec, id: Option<u32>, with: &With) -> PathReport {
    let plan = plan_path(world, dim, points, spec);
    lay_plan(history, world, dim, &plan, spec, id, with)
}

/// Lay the paths `off` ([`take_off`]) again, as they were drawn: where they
/// meet what is there now.
pub fn lay_again(history: &mut History, world: &mut World, dim: usize, off: &[Arc<Structure>], with: &With) -> Vec<Crossing> {
    let mut met = Vec::new();
    for s in off {
        let Some(laid) = &s.laid else { continue };
        let plan = plan_path(world, dim, &laid.points, &laid.spec);
        lay_plan(history, world, dim, &plan, &laid.spec, Some(s.id), with);
        met.extend(plan.crossings);
    }
    met
}

/// What was chosen for a crossing since `was` holds for the paths over this
/// one too: they forget what they had there.
pub fn chosen_since(off: &mut [Arc<Structure>], was: &Works, now: &Works) {
    for &(at, centre) in now.centres.iter().filter(|c| !was.centres.contains(c)) {
        for s in off.iter_mut().filter(|s| s.laid.as_ref().is_some_and(|l| l.spec.works.centre_at(at).is_some_and(|c| c != centre))) {
            if let Some(l) = &mut Arc::make_mut(s).laid {
                l.spec.works.drop_centre(at);
            }
        }
    }
}

/// Build path `id` again through `points`, as `spec` has it, in the step
/// `history` is recording.
pub fn update(history: &mut History, world: &mut World, dim: usize, id: u32, points: &[PathPoint], spec: &PathSpec, with: &With) -> PathReport {
    let was = world.dims[dim].structures.iter().find(|s| s.id == id).and_then(|s| s.laid.as_ref()).map(|l| l.spec.works.clone()).unwrap_or_default();
    let off = take_off(&mut history.edit(world, 0), id);
    let report = lay_as(history, world, dim, points, spec, off.is_some().then_some(id), with);
    let mut off = off.unwrap_or_default();
    chosen_since(&mut off, &was, &spec.works);
    lay_again(history, world, dim, &off, with);
    report
}

/// Take path `id` away, in the step `history` is recording: whether it was
/// there.
pub fn remove(history: &mut History, world: &mut World, dim: usize, id: u32, with: &With) -> bool {
    let Some(off) = take_off(&mut history.edit(world, 0), id) else { return false };
    lay_again(history, world, dim, &off, with);
    true
}
