//! The Dress a cave tool: a click on a cave of the map, on the 2D map, cut at
//! a height or not, or where a 3D view points, picks it; the cave is dressed
//! as its panel says (see [`massif_core::rock::dress`]), away from the interface's
//! thread, on a copy of the map, and the views draw it so, as they do a
//! building about to be placed ([`crate::structure_ghost`]). Nothing is in
//! the map before “Put it in the map”, one step to undo.
//!
//! Until one is picked, the 2D map shows where the caves are, through the
//! ground, the taller the brighter, and a click takes the tallest there; the
//! cave is then drawn over the land, dimmed around it. See it in 3D stands the
//! 3D view in it.
//!
//! Where there is no cave, a click makes one: a hall under the point
//! ([`massif_core::rock::dress::hall`]), shown and put in the map with what
//! dresses it, in the same step to undo.
//!
//! A cave dressed keeps how it was in the structure that dresses it: a click
//! in it takes its settings back, and changes it rather than dress it twice.

use crate::doc::Document;
use crate::panels::hint;
use crate::theme::{self, Icon, Palette};
use crate::tools::ToolState;
use crate::widgets::{Field, button, button_group, row, switch, well};
use egui::{Color32, ColorImage, Pos2, Rect, RichText, Stroke, TextureHandle, TextureOptions, Ui};
use massif_core::rock::dress::hall::{Hall, NoHall};
use massif_core::rock::dress::here::{Not, Part, REACH, Spot, beside, dress_here, nearest, plan, tallest};
use massif_core::rock::dress::{Dressing, Inside, LOOKS, Look};
use massif_core::structures::Structure;
use massif_core::voxel::{ChunkPos, VoxelChunk};
use massif_core::{TilePos, World};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The state of the map a copy was taken of.
type State = (u64, u64, usize);

fn state(doc: &Document) -> State {
    (doc.generation, doc.revision, doc.dim)
}

/// The water a cave is given, or the lava, as its look has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Water {
    None,
    #[default]
    Pools,
    Lake,
    /// Basins one under the other, that run over.
    Terraces,
}

/// How a cave is dressed: the settings of the tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct How {
    /// One of [`LOOKS`].
    pub look: String,
    /// In percent.
    pub plants: i32,
    pub water: Water,
    pub light: i32,
    pub reach: i32,
    pub seed: u64,
}

impl Default for How {
    fn default() -> Self {
        How { look: LOOKS[0].0.into(), plants: 100, water: Water::Pools, light: 100, reach: 64, seed: 1 }
    }
}

/// How large a cave made is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

    /// Its hall's three half-widths.
    fn half(self) -> [f32; 3] {
        match self {
            Size::Small => [14.0, 8.0, 11.0],
            Size::Medium => [24.0, 12.0, 18.0],
            Size::Large => [38.0, 17.0, 28.0],
        }
    }
}

/// The cave a click makes where there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Made {
    /// Whether it makes one.
    pub on: bool,
    pub size: Size,
    /// The rock over it, in blocks.
    pub roof: i32,
}

/// The least and the most rock over a cave made.
const ROOF: (i32, i32) = (8, 120);

impl Default for Made {
    fn default() -> Self {
        Made { on: true, size: Size::Medium, roof: 12 }
    }
}

/// What a dressing is made from, kept in its structure's recipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Recipe {
    dressing: How,
    at: [i32; 3],
    /// Whether the cave was made by the tool: closed all round.
    #[serde(default)]
    made: bool,
}

/// What is asked for: a cave, how, on which map, in the place of which
/// structure.
#[derive(Debug, Clone, PartialEq)]
struct Ask {
    of: State,
    how: How,
    at: [i32; 3],
    old: Option<u32>,
    /// The cave to dig first.
    hall: Option<Hall>,
}

struct Ghost {
    of: State,
    world: World,
    tiles: Vec<TilePos>,
    structure: Arc<Structure>,
    /// What digging its cave changed.
    dug: Vec<(ChunkPos, Arc<VoxelChunk>)>,
    /// The blocks of its lake's surface, at its widest.
    lake: Option<usize>,
    /// The basins of its terraces.
    basins: usize,
}

/// Where a cave is best seen from: an eye, and which way it looks.
pub type Sight = ([f32; 3], [f32; 3]);

struct Done {
    ask: Ask,
    sight: Option<Sight>,
    ghost: Result<Ghost, Not>,
    took: Duration,
}

/// The tool: its settings, the cave picked, and what is worked out of it.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CaveDress {
    pub how: How,
    /// The cave a click makes where there is none.
    pub making: Made,
    /// That made, about to be in the map, or why there is none.
    #[serde(skip)]
    hall: Option<Result<Hall, NoHall>>,
    /// Where it was asked for, and as what.
    #[serde(skip)]
    asked_for: Option<((i32, i32), Made)>,
    #[serde(skip)]
    picked: Option<([i32; 3], Option<u32>)>,
    /// The map as it was when it was picked.
    #[serde(skip)]
    of: Option<State>,
    #[serde(skip)]
    base: Option<(State, Arc<World>)>,
    #[serde(skip)]
    work: Option<(Receiver<Done>, Arc<AtomicBool>, Instant)>,
    /// What the views show, or what is in the map already.
    #[serde(skip)]
    made: Option<Ask>,
    #[serde(skip)]
    ghost: Option<Box<Ghost>>,
    /// What is being worked out.
    #[serde(skip)]
    asked: Option<Ask>,
    /// What there is to say of what was just done.
    #[serde(skip)]
    pub said: Option<String>,
    #[serde(skip)]
    failed: bool,
    #[serde(skip)]
    pub took: Duration,
    #[serde(skip)]
    pictures: Vec<Picture>,
    /// The height the map is cut at, as last drawn or clicked in 3D; none
    /// while it shows where the caves are.
    #[serde(skip)]
    pub level: Option<i32>,
    #[serde(skip)]
    plans: Plans,
    #[serde(skip)]
    pub sight: Option<Sight>,
    /// To see it in 3D, or to come back.
    #[serde(skip)]
    pub see: Option<bool>,
    /// Whether the 3D view stands in it.
    #[serde(skip)]
    pub inside: bool,
}

impl Clone for CaveDress {
    fn clone(&self) -> Self {
        CaveDress { how: self.how.clone(), making: self.making, ..Self::default() }
    }
}

impl PartialEq for CaveDress {
    fn eq(&self, other: &Self) -> bool {
        self.how == other.how && self.making == other.making
    }
}

impl std::fmt::Debug for CaveDress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CaveDress({:?}, picked {:?}, working {})", self.how, self.picked, self.work.is_some())
    }
}

impl CaveDress {
    /// The map as the views show it, with the cave dressed.
    pub fn world(&self, doc: &Document) -> Option<&World> {
        self.ghost.as_ref().filter(|g| g.of == state(doc)).map(|g| &g.world)
    }

    /// Put it in the place of the map, or back.
    pub fn swap(&mut self, doc: &mut Document) {
        let of = state(doc);
        if let Some(g) = self.ghost.as_mut().filter(|g| g.of == of) {
            std::mem::swap(&mut g.world, &mut doc.world);
        }
    }

    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.work.is_some() || self.picked.is_some() && self.made.is_none() && !self.failed
    }

    #[cfg(test)]
    pub fn plans_busy(&self) -> bool {
        // (Left as they are while a cave is picked.)
        !self.picked() && !self.plans.work.is_empty()
    }

    fn drop_ghost(&mut self, dirty: &mut Vec<TilePos>) {
        if let Some(old) = self.ghost.take() {
            dirty.extend(old.tiles.iter().copied());
            rayon::spawn(move || drop(old));
        }
    }

    /// Whether a cave is picked.
    pub fn picked(&self) -> bool {
        self.picked.is_some()
    }

    fn stop(&mut self) {
        if let Some((_, stop, _)) = self.work.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Lets the cave go.
    pub fn let_go(&mut self) {
        self.stop();
        (self.picked, self.made, self.failed, self.sight, self.hall, self.asked_for) = (None, None, false, None, None, None);
    }

    /// Once a frame: take what was worked out, ask for what is not. The
    /// tiles to draw again.
    pub fn tick(&mut self, doc: &Document, in_hand: bool, ctx: &egui::Context) -> Vec<TilePos> {
        let mut dirty = Vec::new();
        let now = state(doc);
        if !in_hand && self.plans.of.is_some() {
            self.plans = Plans::default();
        }
        // Another tool, or the map changed under it.
        if !in_hand || self.of.is_some_and(|of| of != now) {
            self.let_go();
            self.base = None;
            self.of = None;
        }
        if let Some((rx, ..)) = &self.work {
            match rx.try_recv() {
                Ok(done) => {
                    self.work = None;
                    self.took = done.took;
                    self.drop_ghost(&mut dirty);
                    self.failed = done.ghost.is_err();
                    if let Ok(g) = done.ghost {
                        dirty.extend(g.tiles.iter().copied());
                        self.ghost = Some(Box::new(g));
                    }
                    self.made = Some(done.ask);
                    self.sight = done.sight;
                    ctx.request_repaint();
                }
                Err(TryRecvError::Disconnected) => (self.work, self.failed) = (None, true),
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some((at, old)) = self.picked else {
            self.drop_ghost(&mut dirty);
            return dirty;
        };
        // (Another variation is of the hall too.)
        let hall = self.hall.and_then(Result::ok).map(|h| Hall { seed: self.how.seed, ..h });
        let ask = Ask { of: now, how: self.how.clone(), at, old, hall };
        if self.made.as_ref() != Some(&ask) && !ctx.input(|i| i.pointer.any_down()) {
            match &self.work {
                None => self.ask(doc, ask, ctx),
                // (A setting changed since: what is under way is of no use.)
                Some((_, stop, _)) if self.asked.as_ref() != Some(&ask) => stop.store(true, Ordering::Relaxed),
                Some(_) => {}
            }
        }
        dirty
    }

    fn ask(&mut self, doc: &Document, ask: Ask, ctx: &egui::Context) {
        if self.base.as_ref().is_none_or(|b| b.0 != ask.of) {
            self.base = Some((ask.of, Arc::new(doc.world.copy_unfrozen())));
        }
        let Some((_, base)) = &self.base else { return };
        let (base, ctx, stop) = (base.clone(), ctx.clone(), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = channel();
        self.asked = Some(ask.clone());
        self.work = Some((rx, stop.clone(), Instant::now()));
        std::thread::spawn(move || {
            let started = Instant::now();
            let ghost = make(&base, &ask, &stop);
            let took = started.elapsed();
            let sight = ghost.as_ref().ok().and_then(|g| sight(&g.world.dims[ask.of.2], ask.at));
            let _ = tx.send(Done { ask, sight, ghost, took });
            ctx.request_repaint();
        });
    }

    /// Puts the cave shown dressed in the map, in one step to undo.
    pub fn apply(&mut self, doc: &mut Document) -> Option<String> {
        let ghost = self.ghost.take().filter(|g| g.of == state(doc))?;
        let ask = self.made.take()?;
        let mut s = (*ghost.structure).clone();
        doc.history.begin(if ask.hall.is_some() { tr!("Make a cave") } else { tr!("Dress a cave") }, doc.dim);
        {
            let mut edit = doc.history.edit(&mut doc.world, 0);
            edit.set_voxels(ghost.dug);
            if let Some(k) = ask.old.and_then(|id| edit.dim().structures.iter().position(|s| s.id == id)) {
                massif_core::structures::take_away(&mut edit, k);
            }
            s.id = edit.dim().next_structure_id();
            edit.structures_mut().push(Arc::new(s.clone()));
        }
        doc.commit();
        let of = state(doc);
        (self.of, self.picked) = (Some(of), Some((ask.at, Some(s.id))));
        self.made = Some(Ask { of, old: Some(s.id), hall: None, ..ask });
        (self.hall, self.asked_for) = (None, None);
        Some(tr!("Cave dressed: {blocks} blocks, y {y0}…{y1}, in {secs:.1} s", blocks = s.block_count(), y0 = s.min[1], y1 = s.max[1], secs = self.took.as_secs_f32()))
    }

    /// Takes away what dresses the cave picked.
    pub fn undress(&mut self, doc: &mut Document) -> Option<String> {
        let id = self.picked.and_then(|p| p.1)?;
        let k = doc.dimension().structures.iter().position(|s| s.id == id)?;
        doc.history.begin(tr!("Undress a cave"), doc.dim);
        massif_core::structures::take_away(&mut doc.history.edit(&mut doc.world, 0), k);
        doc.commit();
        self.let_go();
        Some(tr!("The cave is bare again").to_owned())
    }
}

/// The map with the cave dressed.
fn make(base: &World, ask: &Ask, stop: &AtomicBool) -> Result<Ghost, Not> {
    let (_, _, n) = ask.of;
    let mut world = base.copy_unfrozen();
    let mut dug = Vec::new();
    if let Some(hall) = &ask.hall {
        let mut history = massif_core::history::History::new(1);
        history.begin("Hall", n);
        hall.dig(&mut history.edit(&mut world, 0));
        history.commit();
        let was = &base.dims[n].voxels;
        dug = world.dims[n].voxels.iter().filter(|(p, c)| was.get_shared(*p).is_none_or(|w| !Arc::ptr_eq(&w, c))).map(|(p, c)| (p, c.clone())).collect();
    }
    let dim = &world.dims[n];
    let mut how = ask.how.clone();
    let look = Look::named(&how.look).unwrap_or_else(Look::lush);
    if base.meta.lava && !look.lava {
        // (Water there boils away in the game.)
        how.water = Water::None;
    }
    let dressing = Dressing { density: how.plants as f32 / 100.0, water: if how.water == Water::None { 0.0 } else { 0.5 }, lake: how.water == Water::Lake, stepped: how.water == Water::Terraces, light: how.light as f32 / 100.0, ..Dressing::new(how.seed, look) };
    let within = |x: i32, z: i32| dim.selection.as_ref().is_none_or(|s| s.get(x, z) > 127);
    let Part { mut structure, did, .. } = dress_here(dim, Spot { at: ask.at, reach: how.reach }, within, &dressing, ask.old, stop)?;
    crate::structure_tool::colors_of(&mut structure, crate::true_color::catalogue().as_deref());
    structure.recipe = serde_json::to_string(&Recipe { dressing: ask.how.clone(), at: ask.at, made: ask.hall.is_some() || ask.old.and_then(|id| recipe(dim, id)).is_some_and(|r| r.made) }).ok();
    structure.id = dim.next_structure_id();
    let structure = Arc::new(structure);
    let d = &mut world.dims[n];
    let mut tiles: Vec<TilePos> = structure.columns().tiles().chain(dug.iter().map(|c| c.0.tile())).collect();
    if let Some(old) = ask.old {
        tiles.extend(d.structures.iter().filter(|s| s.id == old).flat_map(|s| s.columns().tiles()));
        d.structures.retain(|s| s.id != old);
    }
    d.structures.push(structure.clone());
    tiles.sort_unstable();
    tiles.dedup();
    tiles.retain(|t| d.ground().contains(*t));
    Ok(Ghost { of: ask.of, world, tiles, structure, dug, lake: did.level.map(|_| did.wide), basins: did.basins })
}

/// What structure `id` of the map was made from, if it dresses a cave.
fn recipe(dim: &massif_core::Dimension, id: u32) -> Option<Recipe> {
    serde_json::from_str(dim.structures.iter().find(|s| s.id == id)?.recipe.as_deref()?).ok()
}

/// The best place near `at` to see the cave from.
fn sight(dim: &massif_core::Dimension, at: [i32; 3]) -> Option<Sight> {
    Inside::here(dim, Spot { at, reach: 48 })?.views(at, 28, 1).pop()
}

/// Why no cave can be made there.
fn why_none(no: NoHall) -> &'static str {
    match no {
        NoHall::Edge => tr!("Too close to the edge of the map to make a cave here."),
        NoHall::Outside => tr!("No room for a cave inside the selection here."),
        NoHall::Shallow => tr!("Not enough ground here to make a cave: less rock over it, or higher land."),
        NoHall::Built => tr!("Something is built where the cave would be: click farther from it."),
    }
}

/// A click of the tool at column `(x, z)` of the map: the cave there, the
/// nearest to the height the map is cut at; one made, where there is none.
pub fn click(doc: &Document, tools: &mut ToolState, x: i32, z: i32, inverse: bool) -> Option<String> {
    // (The tallest there, or that beside; cut at a height, the cave there.)
    let there = tallest(doc.dimension(), x, z, ABOUT).map(|[x, y, z]| [x, if tools.cave_dress.level.is_some() { tools.layer_y } else { y }, z]);
    pick(doc, tools, there, (x, z), inverse)
}

/// A click of the tool in a 3D view, on the surface at `at`: the cave whose
/// wall it is, else that under the land there, else one made.
pub fn click_3d(doc: &Document, tools: &mut ToolState, at: [f32; 3], inverse: bool) -> Option<String> {
    let at = at.map(|v| v.floor() as i32);
    let there = beside(doc.dimension(), at, 3).or_else(|| tallest(doc.dimension(), at[0], at[2], ABOUT));
    let said = pick(doc, tools, there, (at[0], at[2]), inverse);
    // (Under the ground, nothing of it shows from here.)
    let dress = &tools.cave_dress;
    said.or_else(|| dress.picked.map(|_| tr!("Cave picked. “See it in 3D”, in Tool Settings, takes you into it.").to_owned()))
}

/// How far from a click a cave is still the one meant.
const ABOUT: i32 = 6;

fn pick(doc: &Document, tools: &mut ToolState, there: Option<[i32; 3]>, column: (i32, i32), inverse: bool) -> Option<String> {
    let dress = &mut tools.cave_dress;
    let had = dress.picked();
    dress.let_go();
    if inverse {
        return (!had).then(|| tr!("The left button picks a cave, or makes one; the right one lets it go.").to_owned());
    }
    let Some((at, old)) = there.and_then(|[x, y, z]| nearest(doc.dimension(), x, y, z)) else {
        if !dress.making.on {
            return Some(tr!("No cave under here. Turn on “Make one where there is none”, in Tool Settings, and click again.").to_owned());
        }
        return match dress.make_at(doc, column) {
            Ok(y) => {
                tools.layer_y = y;
                Some(tr!("A new cave under here, not in the map yet: choose its look, then “Put it in the map”, in Tool Settings.").to_owned())
            }
            Err(no) => Some(why_none(no).to_owned()),
        };
    };
    tools.layer_y = at[1];
    (dress.of, dress.picked) = (Some(state(doc)), Some((at, old)));
    // Dressed already: as it was, to change it.
    if let Some(r) = old.and_then(|id| recipe(doc.dimension(), id)) {
        dress.how = r.dressing;
        dress.picked = Some((r.at, old));
        dress.made = Some(Ask { of: state(doc), how: dress.how.clone(), at: r.at, old, hall: None });
        dress.sight = sight(doc.dimension(), r.at);
    }
    None
}

impl CaveDress {
    /// Makes a cave under a column, as the settings have it: picked, and dug
    /// in the map as the views show it. The height of its middle.
    fn make_at(&mut self, doc: &Document, column: (i32, i32)) -> Result<i32, NoHall> {
        let dim = doc.dimension();
        let within = |x: i32, z: i32| dim.selection.as_ref().is_none_or(|s| s.get(x, z) > 127);
        let hall = Hall::under(dim, column, self.making.size.half(), self.making.roof, within, self.how.seed);
        self.let_go();
        (self.of, self.hall, self.asked_for) = (Some(state(doc)), Some(hall), Some((column, self.making)));
        let hall = hall?;
        self.picked = Some((hall.heart(), None));
        Ok(hall.heart()[1])
    }
}

fn look_name(id: &str) -> &'static str {
    match id {
        "lush" => tr!("Lush"),
        "dripstone" => tr!("Dripstone"),
        "volcanic" => tr!("Volcanic"),
        _ => tr!("Other"),
    }
}

/// The heading of a step, in the text's own colour when it is the one to do.
fn step(ui: &mut Ui, n: usize, name: &str, now: bool) {
    let pal = Palette::of(ui);
    let color = if now { pal.text } else { pal.weak };
    ui.label(RichText::new(format!("{n}. {name}")).size(12.5).color(color).strong());
    ui.add_space(2.0);
}

/// The settings of the tool, in Tool Settings: three steps, where, its look,
/// into the map; the rest is folded under More.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    let picked = tools.cave_dress.picked;
    let dress = &mut tools.cave_dress;
    match picked {
        None => {
            step(ui, 1, if dress.making.on { tr!("Click where you want a cave") } else { tr!("Click a cave") }, true);
            if let Some(Err(no)) = dress.hall {
                hint(ui, why_none(no));
            } else if dress.making.on {
                hint(ui, tr!("On the map, or on the land in 3D Sculpt. The caves the map has show in colour: click one to dress it."));
            } else {
                hint(ui, tr!("On the map, where they show in colour, or in 3D Sculpt."));
            }
            ui.add_space(4.0);
            if !dress.making.on {
                make_one(ui, dress);
            }
        }
        // (Done, in a line.)
        Some(([_, y, _], _)) if dress.hall.is_some() => step(ui, 1, &tr!("A new cave, at y {y}", y), false),
        Some(([_, y, _], Some(_))) => step(ui, 1, &tr!("A cave already dressed, at y {y}", y), false),
        Some(([_, y, _], None)) => step(ui, 1, &tr!("A cave of the map, at y {y}", y), false),
    }
    // (Those of the map have theirs.)
    let sized = dress.making.on && (picked.is_none() || dress.hall.is_some());
    if sized {
        let on = Size::ALL.map(|s| s == dress.making.size);
        if let Some(k) = button_group(ui, "cave size", &[tr!("Small"), tr!("Medium"), tr!("Large")], &on) {
            dress.making.size = Size::ALL[k];
        }
    }
    ui.add_space(10.0);
    step(ui, 2, tr!("Choose its look"), picked.is_some());
    let names: Vec<&str> = LOOKS.iter().map(|l| look_name(l.0)).collect();
    let on: Vec<bool> = LOOKS.iter().map(|l| l.0 == dress.how.look).collect();
    if let Some(k) = button_group(ui, "cave look", &names, &on) {
        dress.how.look = LOOKS[k].0.into();
    }
    ui.add_space(10.0);
    let there = matches!(picked, Some((_, Some(_)))) && dress.ghost.is_none();
    step(ui, 3, if there { tr!("It is in the map") } else { tr!("Keep it") }, picked.is_some() && !there);
    actions(ui, dress, doc, picked);
    ui.add_space(6.0);
    if well(ui, |ui| crate::widgets::fold(ui, egui::Id::unique("cave more"), tr!("More"), "", false)) {
        ui.add_space(6.0);
        more(ui, dress, doc, sized);
    }
    // Another size, or deeper: made again under the same point.
    if let Some((column, was)) = dress.asked_for
        && dress.making != was
        && !ui.input(|i| i.pointer.any_down())
    {
        if !dress.making.on {
            dress.let_go();
        } else if let Ok(y) = dress.make_at(doc, column) {
            tools.layer_y = y;
        }
    }
}

fn make_one(ui: &mut Ui, dress: &mut CaveDress) {
    well(ui, |ui| row(ui, tr!("Make one where there is none"), |ui| { switch(ui, &mut dress.making.on); }));
}

/// What one can do without: its water, how much of everything.
fn more(ui: &mut Ui, dress: &mut CaveDress, doc: &Document, sized: bool) {
    if dress.picked() && button(ui, theme::with_icon(Icon::Dices, tr!("New variation"))).clicked() {
        dress.how.seed = dress.how.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1) % 1_000_000;
    }
    let how = &mut dress.how;
    let (lush, lava) = (how.look == "lush", how.look == "volcanic");
    const WATERS: [Water; 4] = [Water::None, Water::Pools, Water::Lake, Water::Terraces];
    // (A world of lava, the Nether, takes none.)
    if lava || !doc.world.meta.lava {
        ui.label(if lava { tr!("Lava") } else { tr!("Water") });
        let on = WATERS.map(|w| w == how.water);
        if let Some(k) = button_group(ui, "cave water", &[tr!("Dry"), tr!("Pools"), tr!("Lake"), tr!("Terraces")], &on) {
            how.water = WATERS[k];
        }
        ui.add_space(6.0);
    }
    well(ui, |ui| {
        row(ui, if lush { tr!("Plants") } else if lava { tr!("Basalt spikes") } else { tr!("Stalactites") }, |ui| {
            ui.add(Field::new(&mut how.plants, 0..=200).suffix(" %"));
        });
        row(ui, tr!("Glow"), |ui| {
            ui.add(Field::new(&mut how.light, 0..=250).suffix(" %"));
        });
        row(ui, tr!("Reach"), |ui| {
            ui.add(Field::new(&mut how.reach, REACH.0..=REACH.1).suffix(tr!(" blocks"))).on_hover_text(tr!("How far from the click the cave is dressed: the caves of a map join into one another"));
        });
        if sized {
            row(ui, tr!("Rock over it"), |ui| {
                ui.add(Field::new(&mut dress.making.roof, ROOF.0..=ROOF.1).suffix(tr!(" blocks")));
            });
        }
    });
    if dress.making.on {
        ui.add_space(6.0);
        make_one(ui, dress);
    }
}

/// What can be done with the cave picked, and what there is to know of it.
fn actions(ui: &mut Ui, dress: &mut CaveDress, doc: &mut Document, picked: Option<([i32; 3], Option<u32>)>) {
    let Some((_, old)) = picked else {
        ui.add_enabled(false, theme::primary_button(ui, tr!("Put it in the map")));
        return;
    };
    let (shown, working) = (dress.ghost.is_some(), dress.work.is_some());
    let mut say = None;
    ui.horizontal_wrapped(|ui| {
        // (In the map as it is, there is nothing to put there.)
        let there = old.is_some() && !shown && !working;
        if !there && ui.add_enabled(shown && !working, theme::primary_button(ui, if old.is_some() { tr!("Dress it again") } else { tr!("Put it in the map") })).clicked() {
            say = dress.apply(doc);
        }
        if dress.sight.is_some() && button(ui, theme::with_icon(Icon::Box, if dress.inside { tr!("Leave the cave") } else { tr!("See it in 3D") })).clicked() {
            dress.see = Some(!dress.inside);
        }
        if button(ui, if there { tr!("Another cave") } else { tr!("Cancel") }).on_hover_text(tr!("Lets this cave go, to pick another")).clicked() {
            dress.see = dress.inside.then_some(false);
            dress.let_go();
        }
        if old.is_some() && button(ui, theme::with_icon(Icon::Trash2, tr!("Undress it"))).clicked() {
            say = dress.undress(doc);
        }
    });
    if say.is_some() {
        dress.said = say;
    }
    ui.add_space(4.0);
    if let Some((.., since)) = &dress.work {
        if since.elapsed().as_millis() > 300 {
            crate::widgets::progress(ui, None, ui.available_width());
        }
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    } else if dress.failed {
        hint(ui, tr!("Nothing to dress here"));
    } else if let Some(g) = &dress.ghost {
        let wet = !doc.world.meta.lava || dress.how.look == "volcanic";
        let none = match dress.how.water {
            Water::Lake if g.lake.is_none() => Some(tr!("No room for a lake here.")),
            Water::Terraces if g.basins == 0 => Some(tr!("No room for terraces here.")),
            _ => None,
        };
        if let Some(none) = none.filter(|_| wet) {
            ui.horizontal_wrapped(|ui| {
                hint(ui, none);
                if button(ui, tr!("Pools instead")).clicked() {
                    dress.how.water = Water::Pools;
                }
            });
        } else if let Some(wide) = g.lake {
            hint(ui, &tr!("Shown in the views, not in the map yet. Its lake covers {wide} blocks.", wide = wide));
        } else if g.basins > 0 {
            hint(ui, &tr!("Shown in the views, not in the map yet. Terraces: {n} basins.", n = g.basins));
        } else {
            hint(ui, tr!("Shown in the views, not in the map yet."));
        }
    } else if old.and_then(|id| recipe(doc.dimension(), id)).is_some_and(|r| r.made) {
        hint(ui, tr!("This cave was made closed. To get in, dig an entrance in 3D Sculpt: Raise / Lower, with the right button."));
    }
}

// ------------------------------------------------------------ on the map --

/// What dresses a cave, as seen on the map cut at a height.
struct Picture {
    of: usize,
    cut: i32,
    at: massif_core::BlockRect,
    texture: TextureHandle,
}

/// How far under the cut one sees into a cave.
const DEEP: i32 = 40;

fn picture(ctx: &egui::Context, s: &Arc<Structure>, cut: i32) -> Picture {
    Picture { of: Arc::as_ptr(s) as usize, cut, at: s.columns(), texture: ctx.load_texture("cave dressed", plan_of(s, cut), TextureOptions::NEAREST) }
}

/// What one sees of it looking down from the height `cut`, a pixel a block.
fn plan_of(s: &Structure, cut: i32) -> ColorImage {
    let r = s.columns();
    let (w, h) = (r.width() as usize, r.depth() as usize);
    let mut top = vec![i32::MIN; w * h];
    let mut image = ColorImage::filled([w, h], Color32::TRANSPARENT);
    for sec in s.sections.iter().filter(|c| c.pos[1] * 16 <= cut && c.pos[1] * 16 + 16 > cut - DEEP) {
        for &(i, k) in &sec.blocks {
            let [x, y, z] = sec.block(i);
            let c = (z - r.z0) as usize * w + (x - r.x0) as usize;
            if y > cut || y <= cut - DEEP || y < top[c] || s.is_air(k) {
                continue;
            }
            top[c] = y;
            let light = 1.0 - 0.6 * (cut - y) as f32 / DEEP as f32;
            let rgb = s.colors.get(k as usize).copied().unwrap_or([128; 3]).map(|v| (v as f32 * light) as u8);
            image.pixels[c] = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        }
    }
    image
}

/// The same to be drawn over the land: its bare floor filled in, and a dark
/// line a block wide around it.
fn over_land(ctx: &egui::Context, s: &Arc<Structure>, cut: i32) -> Picture {
    let r = s.columns();
    let at = massif_core::BlockRect::new(r.x0 - 1, r.z0 - 1, r.x1 + 1, r.z1 + 1);
    let (w, h) = (at.width() as usize, at.depth() as usize);
    let mut image = ColorImage::filled([w, h], Color32::TRANSPARENT);
    let inner = plan_of(s, cut);
    for (from, to) in inner.pixels.chunks_exact(w - 2).zip(image.pixels.chunks_exact_mut(w).skip(1)) {
        to[1..w - 1].copy_from_slice(from);
    }
    // What the land around does not reach is the cave's own floor.
    let sides = |c: usize| {
        let (x, z) = (c % w, c / w);
        [(x > 0).then(|| c - 1), (x + 1 < w).then_some(c + 1), (z > 0).then(|| c - w), (z + 1 < h).then_some(c + w)].into_iter().flatten()
    };
    let mut land = vec![false; w * h];
    land[0] = true;
    let mut next = vec![0];
    while let Some(c) = next.pop() {
        for q in sides(c) {
            if image.pixels[q] == Color32::TRANSPARENT && !std::mem::replace(&mut land[q], true) {
                next.push(q);
            }
        }
    }
    let line: Vec<usize> = (0..w * h).filter(|&c| land[c] && sides(c).any(|q| !land[q])).collect();
    image.pixels.iter_mut().zip(&land).filter(|(p, land)| !**land && **p == Color32::TRANSPARENT).for_each(|(p, _)| *p = Color32::from_gray(62));
    line.into_iter().for_each(|c| image.pixels[c] = Color32::from_black_alpha(210));
    Picture { of: Arc::as_ptr(s) as usize, cut, at, texture: ctx.load_texture("cave over the land", image, TextureOptions::NEAREST) }
}

/// Draws the caves dressed on the map cut at `cut`, that about to be too,
/// and the block picked.
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &Ui, painter: &egui::Painter, canvas: Rect, screen: &dyn Fn((f32, f32)) -> Pos2, cut: i32, hover: Option<(i32, i32)>, doc: &Document, dress: &mut CaveDress) {
    dress.level = Some(cut);
    if let Some(at) = hover {
        look_around(ui, at, doc, dress);
        say_click(ui, screen((at.0 as f32 + 0.5, at.1 as f32 + 0.5)), at, doc, dress);
    }
    let shown = dress.ghost.as_ref().filter(|g| g.of == state(doc));
    let old = shown.and(dress.picked).and_then(|p| p.1);
    let all: Vec<Arc<Structure>> = doc.dimension().structures.iter().filter(|s| s.dresses() && Some(s.id) != old).cloned().chain(shown.map(|g| g.structure.clone())).collect();
    let mut kept = std::mem::take(&mut dress.pictures);
    for s in &all {
        let r = s.columns();
        let at = Rect::from_two_pos(screen((r.x0 as f32, r.z0 as f32)), screen((r.x1 as f32, r.z1 as f32)));
        if !at.intersects(canvas) {
            continue;
        }
        let p = match kept.iter().position(|p| p.of == Arc::as_ptr(s) as usize && p.cut == cut && p.at == r) {
            Some(k) => kept.swap_remove(k),
            None => picture(ui.ctx(), s, cut),
        };
        debug_assert_eq!(p.at, r);
        painter.image(p.texture.id(), at, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        dress.pictures.push(p);
    }
    if let Some(([x, _, z], _)) = dress.picked {
        here(ui, painter, screen((x as f32 + 0.5, z as f32 + 0.5)));
    }
}

/// Where the caves are, tile by tile, worked out away from the interface's
/// thread for the tiles the map shows, those in its middle first.
#[derive(Default)]
struct Plans {
    of: Option<State>,
    base: Option<Arc<World>>,
    done: HashMap<TilePos, Option<TextureHandle>>,
    /// The columns of each tile with a cave one could stand in, a bit each.
    there: HashMap<TilePos, [u64; 256]>,
    work: HashMap<TilePos, Receiver<Vec<(u16, i16)>>>,
    /// The tiles not looked at yet.
    wanted: std::collections::HashSet<TilePos>,
}

/// How many tiles are worked out at once, and how many are kept: 25 MB of
/// work each, 64 KB of picture.
const AT_ONCE: usize = 4;
const KEPT: usize = 1024;
/// Caves lower than this are not worth dressing: the map leaves them out.
const LOW: u16 = 5;

impl Plans {
    fn tick(&mut self, doc: &Document, tiles: &[TilePos], ctx: &egui::Context, accent: Color32) {
        let now = state(doc);
        if self.of != Some(now) {
            *self = Plans { of: Some(now), base: Some(Arc::new(doc.world.copy_unfrozen())), ..Plans::default() };
        }
        let Some(base) = &self.base else { return };
        let (done, there) = (&mut self.done, &mut self.there);
        self.work.retain(|&t, rx| match rx.try_recv() {
            Ok(caves) => {
                let mut bits = [0u64; 256];
                caves.iter().enumerate().filter(|(_, c)| c.0 > 1).for_each(|(k, _)| bits[k / 64] |= 1 << (k % 64));
                there.insert(t, bits);
                let picture = caves.iter().any(|c| c.0 >= LOW).then(|| {
                    let pixels = caves.iter().map(|&(tall, _)| if tall < LOW { Color32::TRANSPARENT } else { accent.gamma_multiply(0.06 + 0.84 * (tall as f32 / 40.0).min(1.0).powf(1.5)) }).collect();
                    ctx.load_texture("caves seen", ColorImage::new([128, 128], pixels), TextureOptions::NEAREST)
                });
                done.insert(t, picture);
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
        // (Some to spare: the pointer in 3D asks for others than the map does.)
        if done.len() > KEPT + 64 {
            let near: std::collections::HashSet<TilePos> = tiles.iter().take(KEPT).copied().collect();
            done.retain(|t, _| near.contains(t));
            there.retain(|t, _| near.contains(t));
        }
        self.wanted = tiles.iter().take(KEPT).filter(|t| !done.contains_key(t)).copied().collect();
        for &t in tiles.iter().take(KEPT).filter(|t| !done.contains_key(t)) {
            if self.work.len() >= AT_ONCE {
                break;
            }
            if self.work.contains_key(&t) {
                continue;
            }
            let (tx, rx) = channel();
            let (base, ctx) = (base.clone(), ctx.clone());
            rayon::spawn(move || {
                let _ = tx.send(plan(&base.dims[now.2], t));
                ctx.request_repaint();
            });
            self.work.insert(t, rx);
        }
    }
}

impl Plans {
    /// Whether a click at a column takes a cave; none until it is known.
    fn cave_at(&self, (x, z): (i32, i32)) -> Option<bool> {
        let mut known = true;
        for (i, j) in (-ABOUT..=ABOUT).flat_map(|i| (-ABOUT..=ABOUT).map(move |j| (i, j))).filter(|(i, j)| i * i + j * j <= ABOUT * ABOUT) {
            let t = TilePos::containing(x + i, z + j);
            let c = massif_core::coords::local_index(x + i, z + j);
            match self.there.get(&t) {
                Some(bits) if bits[c / 64] >> (c % 64) & 1 == 1 => return Some(true),
                Some(_) => {}
                None => known &= !self.work.contains_key(&t) && !self.wanted.contains(&t),
            }
        }
        known.then_some(false)
    }
}

impl CaveDress {
    /// What a click at a column of the map does; none while the caves there
    /// are looked for.
    pub fn click_does(&self, at: (i32, i32)) -> Option<&'static str> {
        Some(match self.plans.cave_at(at)? {
            true => tr!("Click: this cave"),
            false if self.making.on => tr!("No cave here. Click: make one"),
            false => tr!("No cave here"),
        })
    }
}

/// Says beside the pointer what a click there does.
fn say_click(ui: &Ui, p: Pos2, at: (i32, i32), doc: &Document, dress: &CaveDress) {
    if dress.picked() || !doc.dimension().ground().contains(TilePos::containing(at.0, at.1)) {
        return;
    }
    let text = dress.click_does(at).unwrap_or(tr!("Looking for caves…"));
    crate::grow_trees::tag(ui, p + egui::vec2(14.0, -8.0), text);
}

/// The same in 3D Sculpt, the pointer at `p` on the land at `at`.
pub fn say_click_3d(ui: &Ui, p: Pos2, at: [f32; 3], doc: &Document, dress: &mut CaveDress) {
    let at = (at[0].floor() as i32, at[2].floor() as i32);
    look_around(ui, at, doc, dress);
    say_click(ui, p, at, doc, dress);
}

/// Finds the caves of the tiles around a column alone.
fn look_around(ui: &Ui, (x, z): (i32, i32), doc: &Document, dress: &mut CaveDress) {
    if dress.picked.is_none() {
        let near: Vec<TilePos> = massif_core::BlockRect::new(x - ABOUT, z - ABOUT, x + ABOUT + 1, z + ABOUT + 1).tiles().filter(|t| doc.dimension().ground().contains(*t)).collect();
        dress.plans.tick(doc, &near, ui.ctx(), Palette::of(ui).accent);
    }
}

/// Draws the cave picked over the land, which stays in sight, dimmed around it
/// until the cave is in the map.
fn draw_picked(ui: &Ui, painter: &egui::Painter, canvas: Rect, screen: &dyn Fn((f32, f32)) -> Pos2, tiles: &[TilePos], doc: &Document, dress: &mut CaveDress) {
    let Some(([x, y, z], old)) = dress.picked else { return };
    let shown = dress.ghost.as_ref().filter(|g| g.of == state(doc)).map(|g| g.structure.clone());
    if shown.is_some() || old.is_none() {
        for t in tiles {
            let r = t.rect();
            let at = Rect::from_two_pos(screen((r.x0 as f32, r.z0 as f32)), screen((r.x1 as f32, r.z1 as f32)));
            painter.rect_filled(at.intersect(canvas), 0, Color32::from_black_alpha(120));
        }
    }
    let kept = std::mem::take(&mut dress.pictures);
    if let Some(s) = shown.or_else(|| doc.dimension().structures.iter().find(|s| Some(s.id) == old).cloned()) {
        let p = kept.into_iter().find(|p| p.of == Arc::as_ptr(&s) as usize && p.cut == y && p.at != s.columns()).unwrap_or_else(|| over_land(ui.ctx(), &s, y));
        let r = p.at;
        let at = Rect::from_two_pos(screen((r.x0 as f32, r.z0 as f32)), screen((r.x1 as f32, r.z1 as f32)));
        painter.image(p.texture.id(), at, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        dress.pictures.push(p);
    }
    here(ui, painter, screen((x as f32 + 0.5, z as f32 + 0.5)));
}

/// The block picked.
fn here(ui: &Ui, painter: &egui::Painter, c: Pos2) {
    painter.circle_stroke(c, 5.0, Stroke::new(3.0, Color32::from_black_alpha(150)));
    painter.circle_stroke(c, 5.0, Stroke::new(1.5, Palette::of(ui).accent));
}

/// Draws where the caves are on the map as it is, dimmed under them, and a
/// ring under the pointer; once one is picked, that one alone.
#[allow(clippy::too_many_arguments)]
pub fn draw_plan(ui: &Ui, painter: &egui::Painter, canvas: Rect, screen: &dyn Fn((f32, f32)) -> Pos2, seen: massif_core::BlockRect, hover: Option<(i32, i32)>, doc: &Document, dress: &mut CaveDress) {
    dress.level = None;
    let ground = doc.dimension().ground();
    let (cx, cz) = ((seen.x0 + seen.x1) / 2, (seen.z0 + seen.z1) / 2);
    let mut tiles: Vec<TilePos> = ground.positions().filter(|t| !t.rect().intersect(&seen).is_empty()).collect();
    tiles.sort_by_key(|t| { let o = t.origin(); ((o.0 + 64 - cx).pow(2) as i64 + (o.1 + 64 - cz).pow(2) as i64, t.x, t.z) });
    if dress.picked() {
        return draw_picked(ui, painter, canvas, screen, &tiles, doc, dress);
    }
    let accent = Palette::of(ui).accent;
    dress.plans.tick(doc, &tiles, ui.ctx(), accent);
    // (No cave at all: the map stays as it is.)
    let any = tiles.iter().any(|t| matches!(dress.plans.done.get(t), Some(Some(_))));
    for t in tiles.iter().filter(|_| any) {
        let r = t.rect();
        let at = Rect::from_two_pos(screen((r.x0 as f32, r.z0 as f32)), screen((r.x1 as f32, r.z1 as f32)));
        let Some(picture) = dress.plans.done.get(t) else { continue };
        painter.rect_filled(at.intersect(canvas), 0, Color32::from_black_alpha(150));
        if let Some(p) = picture {
            painter.image(p.id(), at, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
    }
    if let Some((x, z)) = hover {
        painter.circle_stroke(screen((x as f32 + 0.5, z as f32 + 0.5)), 7.0, Stroke::new(1.5, Color32::WHITE));
        say_click(ui, screen((x as f32 + 0.5, z as f32 + 0.5)), (x, z), doc, dress);
    }
}
