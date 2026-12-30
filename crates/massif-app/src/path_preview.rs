//! The path or the river being laid out, shown as it will be built: laid by
//! the very functions Build and Dig river call, on a copy of the map, away from the interface's
//! thread. The map and the 3D views draw the tiles it changes from that
//! copy ([`Preview::swap`]); the map itself is not touched.

use crate::doc::Document;
use crate::path_draft::{RoadDraft, RoadSettings};
use crate::tools::{RiverDraft, RiverSettings};
use massif_core::path::{Crossing, PathPlan, object};
use massif_core::structures::Structure;
use massif_core::{TilePos, World};
use std::sync::{Arc, OnceLock};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// How far what stands on a block reaches past it, in blocks.
const CROWN: i32 = 32;

/// The state of the map a copy was taken of.
type State = (u64, u64, usize);

fn state(doc: &Document) -> State {
    (doc.generation, doc.revision, doc.dim)
}

/// The map with the path on it.
struct Ghost {
    of: State,
    world: World,
    /// The tiles that are not the map's, and those beside them where they
    /// show in it.
    tiles: Vec<TilePos>,
}

/// What was laid out.
enum Plan {
    /// And where the paths laid again over it cross it.
    Path(Box<PathPlan>, Vec<Crossing>),
    River(Arc<massif_core::hydro::shape::Net>),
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
    /// The time the last one took, away from the frames.
    pub took: Duration,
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

    /// Whether one is being worked out.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.work.is_some()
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
    pub fn tick(&mut self, doc: &Document, draft: Option<&mut RoadDraft>, settings: &RoadSettings, river: Option<(&mut RiverDraft, &RiverSettings)>, ctx: &egui::Context) -> Vec<TilePos> {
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
        let river = river.filter(|(d, s)| !s.draw_only && d.found().found.len() >= 3);
        let settling = draft.is_none() && river.as_ref().is_some_and(|(d, _)| d.settling());
        let key = draft.as_ref().map(|d| d.key(doc, settings)).or(river.as_ref().map(|(d, s)| d.key(doc, s)));
        if let Some(rx) = &self.work {
            match rx.try_recv() {
                Ok(done) => {
                    self.work = None;
                    let same = matches!((&done.plan, &draft, &river), (Plan::Path(..), Some(_), _) | (Plan::River(_), None, Some(_)));
                    if let Some(key) = key
                        && same
                        && done.ghost.of == now
                    {
                        dirty.extend(done.ghost.tiles.iter().copied());
                        self.drop_ghost(&mut dirty);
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
        } else if let Some(key) = key.filter(|k| self.shown != Some(*k) && !settling) {
            match (draft, river) {
                (Some(d), _) => self.ask(doc, d, settings, key, ctx),
                (None, Some((d, s))) => self.ask_river(doc, d, s, key, ctx),
                _ => {}
            }
        }
        // Dropped, built, or the map changed under it.
        if key.is_none() || self.ghost.as_ref().is_some_and(|g| g.of != now) {
            self.drop_ghost(&mut dirty);
            self.shown = None;
        }
        if key.is_none() {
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
                    let mut tiles: Vec<TilePos> = d.levels.iter_mut().flat_map(|l| l.take_dirty()).collect();
                    for s in off.iter().chain(base.dims[dim].structures.iter().filter(|s| s.id == *id)) {
                        tiles.extend(s.columns().tiles());
                    }
                    Bare { world, off, tiles }
                })
            });
            let base = bare.map_or(&*base, |b| &b.world);
            let plan = massif_core::path::plan_path(base, dim, &points, &spec);
            let mut world = base.copy_unfrozen();
            let before = world.dims[dim].structures.clone();
            let mut history = massif_core::history::History::new(1);
            history.begin("Path", dim);
            let met = crate::path_draft::with(cat.as_deref(), |w| {
                object::lay_plan(&mut history, &mut world, dim, &plan, &spec, editing, w);
                let Some(b) = bare else { return Vec::new() };
                let mut off = b.off.clone();
                object::chosen_since(&mut off, &was, &spec.works);
                object::lay_again(&mut history, &mut world, dim, &off, w)
            });
            history.commit();
            let d = &mut world.dims[dim];
            let mut tiles: Vec<TilePos> = d.levels.iter_mut().flat_map(|l| l.take_dirty()).collect();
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
            let _ = tx.send(Done { key, ghost: Ghost { of, world, tiles }, plan: Plan::Path(Box::new(plan), met), took: started.elapsed() });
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
            let _ = tx.send(Done { key, ghost: Ghost { of, world, tiles }, plan: Plan::River(net), took: started.elapsed() });
            ctx.request_repaint();
        });
    }
}
