//! The Dress a cave tool: a click on a cave of the map, on the 2D map cut at
//! a height or where a 3D view points, picks it; the cave is dressed as its
//! panel says (see [`massif_core::rock::dress`]), away from the interface's
//! thread, on a copy of the map, and the views draw it so, as they do a
//! building about to be placed ([`crate::structure_ghost`]). Nothing is in
//! the map before Dress it, one step to undo.
//!
//! Until one is picked, the 2D map shows where the caves are, through the
//! ground, the taller the brighter, and a click takes the tallest there; the
//! map is then cut at it. See it in 3D stands the 3D view in it.
//!
//! A cave dressed keeps how it was in the structure that dresses it: a click
//! in it takes its settings back, and changes it rather than dress it twice.

use crate::doc::Document;
use crate::panels::hint;
use crate::theme::{self, Icon, Palette};
use crate::tools::ToolState;
use crate::widgets::{Field, button, button_group, row, well};
use egui::{Color32, ColorImage, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Ui};
use massif_core::rock::dress::here::{Not, Part, REACH, Spot, dress_here, nearest, plan, tallest};
use massif_core::rock::dress::{Dressing, Inside, LOOKS, Look};
use massif_core::structures::Structure;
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

/// What a dressing is made from, kept in its structure's recipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Recipe {
    dressing: How,
    at: [i32; 3],
}

/// What is asked for: a cave, how, on which map, in the place of which
/// structure.
#[derive(Debug, Clone, PartialEq)]
struct Ask {
    of: State,
    how: How,
    at: [i32; 3],
    old: Option<u32>,
}

struct Ghost {
    of: State,
    world: World,
    tiles: Vec<TilePos>,
    structure: Arc<Structure>,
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
        CaveDress { how: self.how.clone(), ..Self::default() }
    }
}

impl PartialEq for CaveDress {
    fn eq(&self, other: &Self) -> bool {
        self.how == other.how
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
        !self.plans.work.is_empty()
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
        (self.picked, self.made, self.failed, self.sight) = (None, None, false, None);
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
        let ask = Ask { of: now, how: self.how.clone(), at, old };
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
        doc.history.begin(tr!("Dress a cave"), doc.dim);
        {
            let mut edit = doc.history.edit(&mut doc.world, 0);
            if let Some(k) = ask.old.and_then(|id| edit.dim().structures.iter().position(|s| s.id == id)) {
                massif_core::structures::take_away(&mut edit, k);
            }
            s.id = edit.dim().next_structure_id();
            edit.structures_mut().push(Arc::new(s.clone()));
        }
        doc.commit();
        let of = state(doc);
        (self.of, self.picked) = (Some(of), Some((ask.at, Some(s.id))));
        self.made = Some(Ask { of, old: Some(s.id), ..ask });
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
    let dim = &base.dims[n];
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
    structure.recipe = serde_json::to_string(&Recipe { dressing: ask.how.clone(), at: ask.at }).ok();
    structure.id = dim.next_structure_id();
    let structure = Arc::new(structure);
    let mut world = base.copy_unfrozen();
    let d = &mut world.dims[n];
    let mut tiles: Vec<TilePos> = structure.columns().tiles().collect();
    if let Some(old) = ask.old {
        tiles.extend(d.structures.iter().filter(|s| s.id == old).flat_map(|s| s.columns().tiles()));
        d.structures.retain(|s| s.id != old);
    }
    d.structures.push(structure.clone());
    tiles.sort_unstable();
    tiles.dedup();
    tiles.retain(|t| d.ground().contains(*t));
    Ok(Ghost { of: ask.of, world, tiles, structure, lake: did.level.map(|_| did.wide), basins: did.basins })
}

/// The best place near `at` to see the cave from.
fn sight(dim: &massif_core::Dimension, at: [i32; 3]) -> Option<Sight> {
    Inside::here(dim, Spot { at, reach: 48 })?.views(at, 28, 1).pop()
}

/// A click of the tool at column `(x, z)`: the cave there, the nearest to
/// the height the map is cut at.
pub fn click(doc: &Document, tools: &mut ToolState, x: i32, z: i32, inverse: bool) -> Option<String> {
    let dress = &mut tools.cave_dress;
    dress.let_go();
    if inverse {
        return None;
    }
    // (Cut at a height, the cave there; else the tallest, or that beside.)
    let there = match dress.level {
        Some(_) => Some([x, tools.layer_y, z]),
        None => tallest(doc.dimension(), x, z, 6),
    };
    let Some((at, old)) = there.and_then(|[x, y, z]| nearest(doc.dimension(), x, y, z)) else {
        return Some(tr!("No cave under here").to_owned());
    };
    tools.layer_y = at[1];
    (dress.of, dress.picked) = (Some(state(doc)), Some((at, old)));
    // Dressed already: as it was, to change it.
    let recipe = old.and_then(|id| doc.dimension().structures.iter().find(|s| s.id == id)).and_then(|s| serde_json::from_str::<Recipe>(s.recipe.as_deref()?).ok());
    if let Some(r) = recipe {
        dress.how = r.dressing;
        dress.picked = Some((r.at, old));
        dress.made = Some(Ask { of: state(doc), how: dress.how.clone(), at: r.at, old });
        dress.sight = sight(doc.dimension(), r.at);
    }
    None
}

fn look_name(id: &str) -> &'static str {
    match id {
        "lush" => tr!("Lush"),
        "dripstone" => tr!("Dripstone"),
        "volcanic" => tr!("Volcanic"),
        _ => tr!("Other"),
    }
}

/// The settings of the tool, in Tool Settings: the look, what to do with the
/// cave picked, then the rest.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    let dress = &mut tools.cave_dress;
    let names: Vec<&str> = LOOKS.iter().map(|l| look_name(l.0)).collect();
    let on: Vec<bool> = LOOKS.iter().map(|l| l.0 == dress.how.look).collect();
    if let Some(k) = button_group(ui, "cave look", &names, &on) {
        dress.how.look = LOOKS[k].0.into();
    }
    ui.add_space(6.0);
    if let Some((_, old)) = dress.picked {
        actions(ui, dress, doc, old);
    } else {
        hint(ui, tr!("The caves show through the ground on the map, the taller the brighter. Click one, or a cave in 3D Sculpt."));
    }
    ui.add_space(6.0);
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
    });
}

/// What can be done with the cave picked, and what there is to know of it.
fn actions(ui: &mut Ui, dress: &mut CaveDress, doc: &mut Document, old: Option<u32>) {
    let (shown, working) = (dress.ghost.is_some(), dress.work.is_some());
    let mut say = None;
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(shown && !working, theme::primary_button(ui, if old.is_some() { tr!("Dress it again") } else { tr!("Dress it") })).clicked() {
            say = dress.apply(doc);
        }
        if button(ui, tr!("Cancel")).on_hover_text(tr!("Lets this cave go, to pick another")).clicked() {
            dress.see = dress.inside.then_some(false);
            dress.let_go();
        }
        if button(ui, theme::with_icon(Icon::Dices, tr!("New variation"))).clicked() {
            dress.how.seed = dress.how.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1) % 1_000_000;
        }
        if dress.sight.is_some() && button(ui, theme::with_icon(Icon::Box, if dress.inside { tr!("Leave the cave") } else { tr!("See it in 3D") })).clicked() {
            dress.see = Some(!dress.inside);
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
            hint(ui, &tr!("Shown in the views, not in the map yet. Lake: {wide} blocks at its widest.", wide = wide));
        } else if g.basins > 0 {
            hint(ui, &tr!("Shown in the views, not in the map yet. Terraces: {n} basins.", n = g.basins));
        } else {
            hint(ui, tr!("Shown in the views, not in the map yet."));
        }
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
    Picture { of: Arc::as_ptr(s) as usize, cut, at: r, texture: ctx.load_texture("cave dressed", image, TextureOptions::NEAREST) }
}

/// Draws the caves dressed on the map cut at `cut`, that about to be too,
/// and the block picked.
pub fn draw(ui: &Ui, painter: &egui::Painter, canvas: Rect, screen: &dyn Fn((f32, f32)) -> Pos2, cut: i32, doc: &Document, dress: &mut CaveDress) {
    dress.level = Some(cut);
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
        let p = match kept.iter().position(|p| p.of == Arc::as_ptr(s) as usize && p.cut == cut) {
            Some(k) => kept.swap_remove(k),
            None => picture(ui.ctx(), s, cut),
        };
        debug_assert_eq!(p.at, r);
        painter.image(p.texture.id(), at, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        dress.pictures.push(p);
    }
    if let Some(([x, _, z], _)) = dress.picked {
        let c = screen((x as f32 + 0.5, z as f32 + 0.5));
        painter.circle_stroke(c, 5.0, Stroke::new(3.0, Color32::from_black_alpha(150)));
        painter.circle_stroke(c, 5.0, Stroke::new(1.5, Palette::of(ui).accent));
    }
}

/// Where the caves are, tile by tile, worked out away from the interface's
/// thread for the tiles the map shows, those in its middle first.
#[derive(Default)]
struct Plans {
    of: Option<State>,
    base: Option<Arc<World>>,
    done: HashMap<TilePos, Option<TextureHandle>>,
    work: HashMap<TilePos, Receiver<Vec<(u16, i16)>>>,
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
        let done = &mut self.done;
        self.work.retain(|&t, rx| match rx.try_recv() {
            Ok(caves) => {
                let picture = caves.iter().any(|c| c.0 >= LOW).then(|| {
                    let pixels = caves.iter().map(|&(tall, _)| if tall < LOW { Color32::TRANSPARENT } else { accent.gamma_multiply(0.06 + 0.84 * (tall as f32 / 40.0).min(1.0).powf(1.5)) }).collect();
                    ctx.load_texture("caves seen", ColorImage::new([128, 128], pixels), TextureOptions::NEAREST)
                });
                done.insert(t, picture);
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
        if done.len() > KEPT {
            let near: std::collections::HashSet<TilePos> = tiles.iter().take(KEPT).copied().collect();
            done.retain(|t, _| near.contains(t));
        }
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

/// Draws where the caves are on the map as it is, dimmed under them, and a
/// ring under the pointer.
#[allow(clippy::too_many_arguments)]
pub fn draw_plan(ui: &Ui, painter: &egui::Painter, canvas: Rect, screen: &dyn Fn((f32, f32)) -> Pos2, seen: massif_core::BlockRect, hover: Option<(i32, i32)>, doc: &Document, dress: &mut CaveDress) {
    dress.level = None;
    let ground = doc.dimension().ground();
    let (cx, cz) = ((seen.x0 + seen.x1) / 2, (seen.z0 + seen.z1) / 2);
    let mut tiles: Vec<TilePos> = ground.positions().filter(|t| !t.rect().intersect(&seen).is_empty()).collect();
    tiles.sort_by_key(|t| { let o = t.origin(); ((o.0 + 64 - cx).pow(2) as i64 + (o.1 + 64 - cz).pow(2) as i64, t.x, t.z) });
    let accent = Palette::of(ui).accent;
    dress.plans.tick(doc, &tiles, ui.ctx(), accent);
    for t in &tiles {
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
    }
}
