//! What the Structures tool is about to do, shown as it will be: a new
//! building under the pointer, or those selected as they are carried,
//! turned or spread, laid by the very function that places them, on a copy
//! of the map, away from the interface's thread. The map and the 3D views
//! draw the tiles it changes from that copy, as they do for a path being
//! laid out ([`crate::path_preview`]); the map itself is not touched. What
//! was worked out for the view is what a click then places.

use crate::doc::Document;
use massif_core::{TilePos, World};
use massif_structures::Library;
use massif_structures::hand::{Ask, Laid};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Past this, what is shown is not kept behind the pointer: the outline
/// alone follows it, the blocks come once it rests.
const SLOW: Duration = Duration::from_millis(120);

/// The state of the map a copy was taken of.
type State = (u64, u64, usize);

fn state(doc: &Document) -> State {
    (doc.generation, doc.revision, doc.dim)
}

/// What to show.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Want {
    Nothing,
    /// Whatever is shown (it is being placed).
    Keep,
    Show(Ask),
}

/// The map with it done.
struct Ghost {
    of: State,
    world: World,
    /// The tiles that are not the map's.
    tiles: Vec<TilePos>,
    laid: Laid,
}

struct Done {
    ask: Ask,
    of: State,
    ghost: Option<Ghost>,
    took: Duration,
}

/// See the module.
#[derive(Default)]
pub struct StructureGhost {
    /// The map it is laid on, copied once for each state of it.
    base: Option<(State, Arc<World>)>,
    ghost: Option<Box<Ghost>>,
    /// What was worked out last, on which map (its ghost none when it could
    /// not be done).
    shown: Option<(State, Ask)>,
    work: Option<Receiver<Done>>,
    /// What is wanted, since when.
    want: Option<(Ask, Instant)>,
    /// The time the last one took, away from the frames.
    pub took: Duration,
}

impl Clone for StructureGhost {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for StructureGhost {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for StructureGhost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StructureGhost(working {}, wants {:?}, shows {:?}, took {:?})", self.work.is_some(), self.want.as_ref().map(|w| &w.0), self.shown, self.took)
    }
}

impl StructureGhost {
    /// Whether the views show `ask` done.
    pub fn shows(&self, doc: &Document, ask: &Ask) -> bool {
        self.ready(doc, ask).is_some()
    }

    /// What doing `ask` lays, when the views show it on the map as it is.
    pub fn ready(&self, doc: &Document, ask: &Ask) -> Option<&Laid> {
        let of = state(doc);
        self.shown.as_ref().filter(|(s, a)| *s == of && a == ask)?;
        self.ghost.as_ref().filter(|g| g.of == of).map(|g| &g.laid)
    }

    /// Whether the views show the map with something done.
    #[cfg(test)]
    pub fn is_up(&self, doc: &Document) -> bool {
        self.world(doc).is_some()
    }

    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.work.is_some() || self.want.as_ref().is_some_and(|w| self.shown.as_ref().is_none_or(|s| s.1 != w.0))
    }

    /// The map as the views show it, while it is as this was laid on it.
    pub fn world(&self, doc: &Document) -> Option<&World> {
        self.ghost.as_ref().filter(|g| g.of == state(doc)).map(|g| &g.world)
    }

    /// Put the map with it in the place of the map, or back (see
    /// [`crate::path_preview::Preview::swap`]).
    pub fn swap(&mut self, doc: &mut Document) {
        let of = state(doc);
        if let Some(g) = self.ghost.as_mut().filter(|g| g.of == of) {
            std::mem::swap(&mut g.world, &mut doc.world);
        }
    }

    /// Once a frame: take what was worked out, ask for what is not. The
    /// tiles to draw again.
    pub fn tick(&mut self, doc: &Document, want: Want, lib: Option<Arc<Library>>, ctx: &egui::Context) -> Vec<TilePos> {
        let mut dirty = Vec::new();
        let now = state(doc);
        // The map changed under it.
        if self.ghost.as_ref().is_some_and(|g| g.of != now) {
            self.drop_ghost(&mut dirty);
        }
        if self.shown.as_ref().is_some_and(|s| s.0 != now) {
            self.shown = None;
        }
        match want {
            Want::Keep => return sorted(dirty),
            Want::Nothing => {
                self.want = None;
                self.shown = None;
                self.drop_ghost(&mut dirty);
                self.base = None;
            }
            Want::Show(ask) => {
                if self.want.as_ref().is_none_or(|w| w.0 != ask) {
                    self.want = Some((ask, Instant::now()));
                }
            }
        }
        if let Some(rx) = &self.work {
            match rx.try_recv() {
                Ok(done) => {
                    self.work = None;
                    self.took = done.took;
                    if self.want.as_ref().is_some_and(|w| w.0 == done.ask || done.took < SLOW) && done.of == now {
                        self.drop_ghost(&mut dirty);
                        dirty.extend(done.ghost.iter().flat_map(|g| g.tiles.iter().copied()));
                        self.ghost = done.ghost.map(Box::new);
                        self.shown = Some((done.of, done.ask));
                    }
                    ctx.request_repaint();
                }
                Err(TryRecvError::Disconnected) => self.work = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some((ask, since)) = self.want.clone()
            && self.shown.as_ref().is_none_or(|s| s.1 != ask)
        {
            let slow = self.took >= SLOW;
            if slow {
                self.drop_ghost(&mut dirty);
            }
            let rest = if slow { SLOW } else { Duration::ZERO };
            if self.work.is_none() {
                if since.elapsed() >= rest {
                    self.ask(doc, ask, lib, ctx);
                } else {
                    ctx.request_repaint_after(rest);
                }
            }
        }
        sorted(dirty)
    }

    fn drop_ghost(&mut self, dirty: &mut Vec<TilePos>) {
        if let Some(old) = self.ghost.take() {
            dirty.extend(old.tiles.iter().copied());
            rayon::spawn(move || drop(old));
        }
    }

    fn ask(&mut self, doc: &Document, ask: Ask, lib: Option<Arc<Library>>, ctx: &egui::Context) {
        let of = state(doc);
        if self.base.as_ref().is_none_or(|b| b.0 != of) {
            self.base = Some((of, Arc::new(doc.world.copy_unfrozen())));
        }
        let Some((_, base)) = &self.base else { return };
        let (base, dim, ctx) = (base.clone(), doc.dim, ctx.clone());
        let (tx, rx) = channel();
        self.work = Some(rx);
        rayon::spawn(move || {
            let started = Instant::now();
            let ghost = lay(lib.as_deref(), &base, dim, &ask).ok().map(|laid| {
                let mut world = base.copy_unfrozen();
                let before = world.dims[dim].structures.clone();
                let mut history = massif_core::history::History::new(1);
                history.begin("", dim);
                massif_structures::hand::apply(&mut history.edit(&mut world, 0), &laid);
                history.commit();
                let d = &mut world.dims[dim];
                let mut tiles: Vec<TilePos> = d.levels.iter_mut().flat_map(|l| l.take_dirty()).collect();
                let theirs = |a: &Vec<Arc<massif_core::structures::Structure>>, b: &Vec<Arc<massif_core::structures::Structure>>| a.iter().filter(|s| !b.iter().any(|t| Arc::ptr_eq(s, t))).flat_map(|s| s.columns().tiles().collect::<Vec<_>>()).collect::<Vec<_>>();
                tiles.extend(theirs(&d.structures, &before));
                tiles.extend(theirs(&before, &d.structures));
                let ground = d.ground();
                tiles.retain(|t| ground.contains(*t));
                Ghost { of, world, tiles: sorted(tiles), laid }
            });
            let _ = tx.send(Done { ask, of, ghost, took: started.elapsed() });
            ctx.request_repaint();
        });
    }
}

fn sorted(mut tiles: Vec<TilePos>) -> Vec<TilePos> {
    tiles.sort_unstable();
    tiles.dedup();
    tiles
}

/// Work out what `ask` leaves, its blocks in the game's colours: for the
/// views, and for the click.
pub fn lay(lib: Option<&Library>, world: &World, dim: usize, ask: &Ask) -> Result<Laid, String> {
    let files = massif_structures::hand::Files { library: lib, schematic: &crate::structure_tool::schematic_def };
    let mut laid = massif_structures::hand::lay(&files, world, dim, ask)?;
    let cat = crate::true_color::catalogue();
    for b in &mut laid.built {
        crate::structure_tool::colors_of(&mut b.structure, cat.as_deref());
    }
    Ok(laid)
}
