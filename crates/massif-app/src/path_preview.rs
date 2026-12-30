//! The path or the river being laid out, shown as it will be built: laid by
//! the very functions Build and Dig river call, on a copy of the map, away from the interface's
//! thread. The map and the 3D views draw the tiles it changes from that
//! copy ([`Preview::swap`]); the map itself is not touched.

use crate::doc::Document;
use crate::path_draft::{RoadDraft, RoadSettings};
use crate::river_hand::HandDraft;
use crate::tools::{RiverDraft, RiverSettings};
use massif_core::history::Worked;
use massif_core::level::LevelId;
use massif_core::path::{Crossing, PathPlan, object};
use massif_core::structures::Structure;
use massif_core::{TilePos, World};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// How far what stands on a block reaches past it, in blocks.
const CROWN: i32 = 32;

/// The state of the map a copy was taken of.
pub type State = (u64, u64, usize);

pub fn state(doc: &Document) -> State {
    (doc.generation, doc.revision, doc.dim)
}

/// The map with the path on it.
struct Ghost {
    of: State,
    world: World,
    /// The tiles that are not the map's, and those beside them where they
    /// show in it.
    tiles: Vec<TilePos>,
    /// What each of them holds, to draw again only those that change from
    /// one to the next. (None: a river's, always drawn again.)
    holds: HashMap<TilePos, u64>,
    /// What Build puts in the map, and the number of the path in it.
    worked: Option<(Worked, u32)>,
}

/// A number for what the tiles of `d` hold: their land and what stands of
/// the structures `of` in each.
fn held(d: &mut massif_core::world::Dimension, tiles: &[TilePos], of: &[Arc<Structure>]) -> HashMap<TilePos, u64> {
    use std::hash::{Hash, Hasher};
    type Hash64 = std::collections::hash_map::DefaultHasher;
    let mut out: HashMap<TilePos, Hash64> = tiles.iter().map(|&t| (t, Hash64::new())).collect();
    for level in &mut d.levels {
        for (t, h) in &mut out {
            level.blob(*t).as_deref().hash(h);
        }
    }
    let mut trees: Vec<_> = d.forest.trees().filter(|t| out.contains_key(&TilePos::containing(t.x, t.z))).map(|t| (t.x, t.z, t.object)).collect();
    trees.sort_unstable();
    for t in trees {
        if let Some(h) = out.get_mut(&TilePos::containing(t.0, t.1)) {
            t.hash(h);
        }
    }
    for s in of {
        for sec in &s.sections {
            if let Some(h) = out.get_mut(&TilePos::containing(sec.pos[0] * 16, sec.pos[2] * 16)) {
                sec.pos.hash(h);
                for (i, p) in &sec.blocks {
                    (i, &s.palette[*p as usize]).hash(h);
                }
            }
        }
    }
    out.into_iter().map(|(t, h)| (t, h.finish())).collect()
}

/// The tiles to draw again from one path shown to the next: those that hold
/// something else, and those beside them.
fn differ(was: &Ghost, now: &Ghost) -> Vec<TilePos> {
    let all = was.tiles.iter().chain(&now.tiles).copied();
    if was.holds.is_empty() || now.holds.is_empty() {
        return all.collect();
    }
    let new: std::collections::HashSet<TilePos> = all.clone().filter(|t| was.holds.get(t) != now.holds.get(t)).collect();
    all.filter(|t| (-1..=1).any(|dz| (-1..=1).any(|dx| new.contains(&TilePos::new(t.x + dx, t.z + dz))))).collect()
}

/// What was laid out.
enum Plan {
    /// And where the paths laid again over it cross it.
    Path(Box<PathPlan>, Vec<Crossing>),
    River(Arc<massif_core::hydro::shape::Net>),
    Hand,
}

/// A path or a river worked out.
struct Done {
    key: u64,
    ghost: Ghost,
    plan: Plan,
    took: Duration,
}

/// The map without the path being changed: those over it, to lay again, and
/// the tiles that are no longer the map's.
struct Bare {
    world: World,
    off: Vec<Arc<Structure>>,
    tiles: Vec<TilePos>,
    changed: Vec<(LevelId, TilePos)>,
}

/// See the module.
#[derive(Default)]
pub struct Preview {
    /// The map the path is laid on, copied once for each state of it.
    base: Option<(State, Arc<World>)>,
    /// It without the path of the map in hand, by its number.
    bare: Option<(State, u32, Arc<OnceLock<Bare>>)>,
    ghost: Option<Box<Ghost>>,
    /// What the ghost shows, and what is being worked out.
    shown: Option<u64>,
    work: Option<Receiver<Done>>,
    /// Since when.
    since: Option<std::time::Instant>,
    /// The time the last one took, away from the frames.
    pub took: Duration,
    /// The last river asked about that follows the land, and since when.
    river: Option<(u64, std::time::Instant)>,
}

impl Clone for Preview {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Preview {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Preview({:?})", self.took)
    }
}

impl Preview {
    /// Whether the views show the path's blocks.
    pub fn shows(&self) -> bool {
        self.ghost.is_some()
    }

    /// Whether they show the very blocks of what `key` lays out.
    pub fn shows_now(&self, key: u64) -> bool {
        self.ghost.is_some() && self.shown == Some(key)
    }

    /// Whether one is being worked out.
    pub fn busy(&self) -> bool {
        self.work.is_some() || self.waits() && self.shown != self.river.map(|r| r.0)
    }

    /// Whether a river that follows the land is still being moved.
    fn waits(&self) -> bool {
        self.took >= crate::river_hand::QUICK && self.river.is_some_and(|r| r.1.elapsed() < crate::river_hand::PAUSE)
    }

    /// Whether one has been for long enough to say so.
    pub fn slow(&self) -> bool {
        self.busy() && self.since.is_some_and(|s| s.elapsed() > Duration::from_millis(300))
    }

    /// Whether what `key` lays out on the map as it is has been worked out.
    pub fn has(&self, doc: &Document, key: u64) -> bool {
        self.shown == Some(key) && self.ghost.as_ref().is_some_and(|g| g.of == state(doc) && g.worked.is_some())
    }

    /// What Build puts in the map for the path `key` lays out on it as it
    /// is, once: already worked out where it is the one shown.
    pub fn take(&mut self, doc: &Document, key: u64) -> Option<(Worked, u32)> {
        let of = state(doc);
        self.ghost.as_mut().filter(|g| g.of == of && self.shown == Some(key))?.worked.take()
    }

    /// The map as the views show it, while it is as the path was laid on it.
    pub fn world(&self, doc: &Document) -> Option<&World> {
        self.ghost.as_ref().filter(|g| g.of == state(doc)).map(|g| &g.world)
    }

    /// Put the map with the path in the place of the map, or back: called
    /// before and after what draws the views' tiles.
    pub fn swap(&mut self, doc: &mut Document) {
        let of = state(doc);
        if let Some(g) = self.ghost.as_mut().filter(|g| g.of == of) {
            std::mem::swap(&mut g.world, &mut doc.world);
        }
    }

    /// Once a frame: take what was worked out, ask for what is not. The
    /// tiles to draw again.
    pub fn tick(&mut self, doc: &Document, draft: Option<&mut RoadDraft>, settings: &RoadSettings, river: Option<(&mut RiverDraft, &RiverSettings)>, hand: Option<(&HandDraft, &RiverSettings)>, ctx: &egui::Context) -> Vec<TilePos> {
        let mut dirty = Vec::new();
        let now = state(doc);
        let draft = draft.filter(|d| d.points.len() >= 2 && settings.path_style().is_some());
        // (A river drawn on the land, or that has no way yet, has no blocks
        // of its own.)
        let mut river = river;
        if let Some((d, s)) = &mut river {
            d.settle(doc, s);
            if d.settling() {
                ctx.request_repaint();
            }
        }
        // A river laid by hand: its blocks when it can be, once the hand
        // that moves it leaves the time.
        let laying = hand.is_some();
        let hand = hand.filter(|(d, s)| draft.is_none() && river.is_none() && d.laid(s).is_some());
        let river = river.filter(|(d, s)| !s.draw_only && d.found().found.len() >= 3);
        let settling = draft.is_none() && river.as_ref().is_some_and(|(d, _)| d.settling());
        let key = draft.as_ref().map(|d| d.key(doc, settings)).or(river.as_ref().map(|(d, s)| d.key(doc, s))).or(hand.as_ref().map(|(d, s)| d.key(doc, s)));
        let settling = settling || hand.as_ref().is_some_and(|(d, _)| !d.rests(self.took, ctx));
        // One that follows the land: once it has been still a moment, where
        // its blocks are long to work out.
        let river_key = key.filter(|_| draft.is_none() && river.is_some());
        if river_key != self.river.map(|r| r.0) {
            self.river = river_key.map(|k| (k, std::time::Instant::now()));
        }
        let waits = self.waits();
        if waits {
            ctx.request_repaint_after(crate::river_hand::PAUSE);
        }
        let settling = settling || waits;
        if let Some(rx) = &self.work {
            match rx.try_recv() {
                Ok(done) => {
                    self.work = None;
                    let same = matches!((&done.plan, &draft, &river, &hand), (Plan::Path(..), Some(_), ..) | (Plan::River(_), None, Some(_), _) | (Plan::Hand, None, None, Some(_)));
                    if let Some(key) = key
                        && same
                        && done.ghost.of == now
                    {
                        match self.ghost.take() {
                            Some(old) if old.of == now => {
                                dirty.extend(differ(&old, &done.ghost));
                                // (A map's worth of tiles to free.)
                                rayon::spawn(move || drop(old));
                            }
                            old => {
                                self.ghost = old;
                                dirty.extend(done.ghost.tiles.iter().copied());
                                self.drop_ghost(&mut dirty);
                            }
                        }
                        self.ghost = Some(Box::new(done.ghost));
                        self.shown = Some(done.key);
                        self.took = done.took;
                        match (done.plan, draft, river) {
                            (Plan::Path(p, met), Some(d), _) => d.planned(done.key, &p, &met, &settings.works),
                            (Plan::River(net), _, Some((d, _))) => d.planned(done.key, key, net),
                            _ => {}
                        }
                    }
                    ctx.request_repaint();
                }
                Err(TryRecvError::Disconnected) => self.work = None,
                Err(TryRecvError::Empty) => {}
            }
        } else if let Some(key) = key.filter(|k| (self.shown != Some(*k) || draft.is_none() && river.as_ref().is_some_and(|(d, _)| d.made.is_none())) && !settling) {
            match (draft, river) {
                (Some(d), _) => self.ask(doc, d, settings, key, ctx),
                (None, Some((d, s))) => self.ask_river(doc, d, s, key, ctx),
                (None, None) => {
                    if let Some(laid) = hand.and_then(|(d, s)| d.laid(s)) {
                        self.ask_hand(doc, laid, key, ctx);
                    }
                }
            }
        }
        if self.busy() {
            ctx.request_repaint_after(Duration::from_millis(320));
        }
        // Dropped, built, or the map changed under it.
        if key.is_none() || self.ghost.as_ref().is_some_and(|g| g.of != now) {
            self.drop_ghost(&mut dirty);
            self.shown = None;
        }
        // (The copy of the map stays while a river cannot run where it is
        // being dragged.)
        if key.is_none() && !laying {
            self.bare = None;
            self.base = None;
        }
        dirty.sort_unstable();
        dirty.dedup();
        dirty
    }

    fn drop_ghost(&mut self, dirty: &mut Vec<TilePos>) {
        if let Some(old) = self.ghost.take() {
            dirty.extend(old.tiles.iter().copied());
            // (A map's worth of tiles to free.)
            rayon::spawn(move || drop(old));
        }
    }

    fn ask(&mut self, doc: &Document, draft: &mut RoadDraft, settings: &RoadSettings, key: u64, ctx: &egui::Context) {
        let cat = crate::true_color::catalogue();
        let Some(spec) = draft.asked(settings, cat.as_deref()) else { return };
        let of = state(doc);
        if self.base.as_ref().is_none_or(|b| b.0 != of) {
            self.base = Some((of, Arc::new(doc.world.copy_unfrozen())));
        }
        let Some((_, base)) = &self.base else { return };
        let (base, points, dim, ctx) = (base.clone(), draft.points.clone(), doc.dim, ctx.clone());
        let editing = draft.editing.as_ref().map(|e| e.id);
        if self.bare.as_ref().is_none_or(|b| b.0 != of || Some(b.1) != editing) {
            self.bare = editing.map(|id| (of, id, Arc::default()));
        }
        let bare = self.bare.clone();
        let was = editing.and_then(|id| doc.dimension().structures.iter().find(|s| s.id == id)).and_then(|s| s.laid.as_ref()).map(|l| l.spec.works.clone()).unwrap_or_default();
        let (tx, rx) = channel();
        self.work = Some(rx);
        self.since = Some(std::time::Instant::now());
        rayon::spawn(move || {
            let started = std::time::Instant::now();
            // One of the map: laid on the map without it, those over it anew.
            let bare = bare.as_ref().map(|(_, id, b)| {
                b.get_or_init(|| {
                    let mut world = base.copy_unfrozen();
                    let mut history = massif_core::history::History::new(1);
                    history.begin("Path", dim);
                    let off = object::take_off(&mut history.edit(&mut world, 0), *id).unwrap_or_default();
                    history.commit();
                    let d = &mut world.dims[dim];
                    let changed = massif_core::history::changed(d);
                    let mut tiles: Vec<TilePos> = changed.iter().map(|c| c.1).collect();
                    for s in off.iter().chain(base.dims[dim].structures.iter().filter(|s| s.id == *id)) {
                        tiles.extend(s.columns().tiles());
                    }
                    Bare { world, off, tiles, changed }
                })
            });
            let map = &*base;
            let base = bare.map_or(map, |b| &b.world);
            let plan = massif_core::path::plan_path(base, dim, &points, &spec);
            let mut world = base.copy_unfrozen();
            let before = world.dims[dim].structures.clone();
            let mut history = massif_core::history::History::new(1);
            history.begin("Path", dim);
            let mut id = 0;
            let met = crate::path_draft::with(cat.as_deref(), |w| {
                id = object::lay_plan(&mut history, &mut world, dim, &plan, &spec, editing, w).id;
                let Some(b) = bare else { return Vec::new() };
                let mut off = b.off.clone();
                object::chosen_since(&mut off, &was, &spec.works);
                object::lay_again(&mut history, &mut world, dim, &off, w)
            });
            history.commit();
            let mut changed = massif_core::history::changed(&mut world.dims[dim]);
            let mut tiles: Vec<TilePos> = changed.iter().map(|c| c.1).collect();
            changed.extend(bare.iter().flat_map(|b| b.changed.iter().copied()));
            let worked = Worked::between(map, &mut world, dim, changed);
            let d = &mut world.dims[dim];
            for s in d.structures.iter().filter(|s| !before.iter().any(|b| Arc::ptr_eq(b, s))) {
                tiles.extend(s.columns().tiles());
            }
            tiles.extend(bare.iter().flat_map(|b| b.tiles.iter().copied()));
            // Those near enough for its banks, or for the crown of a tree
            // it fells: not every neighbour of the tiles it changes, which
            // the 3D views would build again at every move of the hand.
            let reach = (plan.road.widest(spec.width) + spec.banks).ceil() as i32 + CROWN;
            let ground = d.ground();
            tiles.extend(plan.road.course.iter().flat_map(|&(x, z)| {
                let (x, z) = (x.floor() as i32, z.floor() as i32);
                [(-reach, -reach), (reach, -reach), (-reach, reach), (reach, reach)].map(|(dx, dz)| TilePos::containing(x + dx, z + dz))
            }));
            tiles.sort_unstable();
            tiles.dedup();
            tiles.retain(|t| ground.contains(*t));
            // Of the structures of this map alone: what stays is the same
            // from one path shown to the next.
            let new: Vec<Arc<Structure>> = d.structures.iter().filter(|s| !map.dims[dim].structures.iter().any(|b| Arc::ptr_eq(b, s))).cloned().collect();
            let holds = held(d, &tiles, &new);
            let _ = tx.send(Done { key, ghost: Ghost { of, world, tiles, holds, worked: Some((worked, id)) }, plan: Plan::Path(Box::new(plan), met), took: started.elapsed() });
            ctx.request_repaint();
        });
    }

    fn ask_river(&mut self, doc: &Document, draft: &RiverDraft, settings: &RiverSettings, key: u64, ctx: &egui::Context) {
        let of = state(doc);
        if self.base.as_ref().is_none_or(|b| b.0 != of) {
            self.base = Some((of, Arc::new(doc.world.copy_unfrozen())));
        }
        let Some((_, base)) = &self.base else { return };
        let (base, dim, ctx) = (base.clone(), doc.dim, ctx.clone());
        let (mut draft, settings) = (draft.clone(), settings.clone());
        let (tx, rx) = channel();
        self.work = Some(rx);
        self.since = Some(std::time::Instant::now());
        rayon::spawn(move || {
            let started = std::time::Instant::now();
            let mut world = base.copy_unfrozen();
            let mut history = massif_core::history::History::new(1);
            history.begin("River", dim);
            crate::tools::lay_river(&mut history, &mut world, &mut draft, key, &settings);
            history.commit();
            let mut tiles: Vec<TilePos> = world.dims[dim].levels.iter_mut().flat_map(|l| l.take_dirty()).collect();
            tiles.sort_unstable();
            tiles.dedup();
            let net = draft.made.unwrap_or_default();
            let _ = tx.send(Done { key, ghost: Ghost { of, world, tiles, holds: HashMap::new(), worked: None }, plan: Plan::River(net), took: started.elapsed() });
            ctx.request_repaint();
        });
    }

    fn ask_hand(&mut self, doc: &Document, laid: crate::river_hand::Laid, key: u64, ctx: &egui::Context) {
        let of = state(doc);
        if self.base.as_ref().is_none_or(|b| b.0 != of) {
            self.base = Some((of, Arc::new(doc.world.copy_unfrozen())));
        }
        let Some((_, base)) = &self.base else { return };
        let (base, dim, ctx, cat) = (base.clone(), doc.dim, ctx.clone(), crate::true_color::catalogue());
        let (tx, rx) = channel();
        self.work = Some(rx);
        self.since = Some(std::time::Instant::now());
        rayon::spawn(move || {
            let started = std::time::Instant::now();
            let mut world = base.copy_unfrozen();
            let mut history = massif_core::history::History::new(1);
            history.begin("River", dim);
            laid.lay(&mut history, &mut world, dim, cat.as_deref());
            history.commit();
            let d = &mut world.dims[dim];
            let mut tiles: Vec<TilePos> = d.levels.iter_mut().flat_map(|l| l.take_dirty()).collect();
            // Its plants, and those of the river it takes the place of.
            let differs = |a: &[Arc<Structure>], b: &[Arc<Structure>]| a.iter().filter(|s| !b.iter().any(|o| Arc::ptr_eq(o, s))).flat_map(|s| s.columns().tiles().collect::<Vec<_>>()).collect::<Vec<_>>();
            tiles.extend(differs(&d.structures, &base.dims[dim].structures).into_iter().chain(differs(&base.dims[dim].structures, &d.structures)).filter(|t| tiles.contains(t)).collect::<Vec<_>>());
            tiles.sort_unstable();
            tiles.dedup();
            let _ = tx.send(Done { key, ghost: Ghost { of, world, tiles, holds: HashMap::new(), worked: None }, plan: Plan::Hand, took: started.elapsed() });
            ctx.request_repaint();
        });
    }
}
