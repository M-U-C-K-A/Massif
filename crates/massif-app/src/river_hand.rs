//! A river laid by hand: points clicked on the map or in the 3D views, a
//! river along the very line through them. Its gestures are the Path tool's,
//! by the Path tool's own code: the draft and the settings of a path are lent
//! to it for the time of a call ([`lend`]). What is a river's own is here:
//! its water, worked out as the line moves ([`massif_core::hydro::hand`]),
//! where it cannot run shown in red, its looks, its bar.

use crate::doc::Document;
use crate::path_draft::{self, RoadDraft, RoadHit, RoadSettings, Screen};
use crate::theme::{self, Icon, Palette};
use crate::tools::{Feedback, RiverSettings, Tool, ToolState};
use egui::{Color32, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use massif_core::hydro::hand::{self, Plan, Trouble, Why};
use massif_core::hydro::look::{Look, looks};
use massif_core::path::{CurveKind, PathPoint};
use massif_core::structures::Structure;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// How long the pointer rests before the blocks are worked out, where they
/// take longer than [`QUICK`]: a drag then moves the line alone.
pub const PAUSE: Duration = Duration::from_millis(120);
pub const QUICK: Duration = Duration::from_millis(80);
/// How wide a river is at most, in blocks: as it is set, and at each point.
pub const WIDEST: f32 = 256.0;
/// How far Run on to water looks for some, in blocks.
const ONWARD: f32 = 600.0;

/// A river being laid by hand.
#[derive(Debug, Clone, Default)]
pub struct HandDraft {
    /// Its points and the line through them, as a path's.
    pub road: RoadDraft,
    /// The river of the map being changed, and the map without it, taken
    /// away beside the interface.
    pub editing: Option<u32>,
    bare: Option<(u64, Arc<OnceLock<Arc<massif_core::World>>>)>,
    /// Its water along the line, of `planned`.
    pub plan: Plan,
    planned: Option<u64>,
    land: (u64, hand::Strip),
    /// When it last changed.
    moved: Option<Instant>,
    /// The view its bar shows in.
    held_in: Option<egui::Id>,
    /// Whether a change of its line can be undone, and redone.
    steps: (bool, bool),
}

impl PartialEq for HandDraft {
    fn eq(&self, other: &Self) -> bool {
        self.road == other.road && self.editing == other.editing && self.plan == other.plan
    }
}

/// What laying it takes, for the preview's thread.
pub struct Laid {
    pub points: Vec<PathPoint>,
    pub settings: RiverSettings,
    pub editing: Option<u32>,
}

/// How a river of `r` is made, beside its line.
pub fn settings_of(r: &RiverSettings) -> hand::Settings {
    hand::Settings { width: r.width, depth: r.depth, deepest: r.deepest, look: r.look.clone(), plants: r.plants, rocks: r.rocks, islands: r.islands, biome: r.biome, seed: r.seed }
}

/// Whether the first and the last of `points` have a width of their own.
fn told(points: &[PathPoint]) -> [bool; 2] {
    [points.first(), points.last()].map(|p| p.is_some_and(|p| p.width.is_some()))
}

/// The depth a river has by itself where it is `width` blocks wide: its
/// Depth goes with its Width until one sets it.
pub fn depth_for(width: f32) -> f32 {
    (3.0 * (width / 6.0).max(0.4).powf(0.4)).round().clamp(1.0, 30.0)
}

impl Laid {
    /// Lay it on dimension `dim` of `world`, in the place of the one being
    /// changed, in the step open in `history`: what Dig river and the
    /// preview both do.
    pub fn lay(&self, history: &mut massif_core::history::History, world: &mut massif_core::World, dim: usize, cat: Option<&massif_assets::Catalogue>) -> Option<Plan> {
        if let Some(id) = self.editing {
            massif_core::hydro::tool::remove(&mut history.edit(world, 0), id);
        }
        let set = settings_of(&self.settings);
        let (line, stops) = massif_core::path::course::course(&self.points, CurveKind::Smooth, set.width);
        let widths = massif_core::path::course::widths(&self.points, &stops, line.len(), set.width.max(1.0));
        let plan = hand::plan(world.dims[dim].ground(), &line, &widths, told(&self.points), world.meta.sea_level as f32, &set);
        if !plan.trouble.is_empty() {
            return None;
        }
        let kept = serde_json::json!({ "settings": self.settings, "hand": self.points });
        let colours = |s: &mut Structure| crate::structure_tool::colors_of(s, cat);
        hand::lay(history, world, dim, &plan, &set, self.points.iter().map(|p| p.at).collect(), kept, &|b| path_draft::has_block(cat, b), &colours)?;
        Some(plan)
    }
}

impl HandDraft {
    /// One through `points`.
    pub fn through(points: Vec<PathPoint>) -> Self {
        let mut out = Self::default();
        out.road.points = points;
        out
    }

    /// Take up river `id` of the map again, if it was laid by hand.
    pub fn of(doc: &Document, id: u32) -> Option<(Self, RiverSettings)> {
        let made = doc.dimension().rivers.iter().find(|r| r.id == id)?;
        let points: Vec<PathPoint> = serde_json::from_value(made.settings.get("hand")?.clone()).ok()?;
        let mut settings: RiverSettings = serde_json::from_value(made.settings.get("settings")?.clone()).unwrap_or_default();
        settings.bound();
        settings.follow_land = false;
        let sound = points.len() >= 2 && points.iter().all(|p| p.at.0.is_finite() && p.at.1.is_finite() && p.width.is_none_or(f32::is_finite) && p.bend.is_none_or(f32::is_finite));
        sound.then(|| (Self { editing: Some(id), ..Self::through(points) }, settings))
    }

    /// The map without the river being changed: `None` until it is there, or
    /// when none is.
    fn base(&mut self, doc: &Document, ctx: Option<&egui::Context>) -> Option<Arc<massif_core::World>> {
        let id = self.editing?;
        if self.bare.as_ref().is_none_or(|b| b.0 != doc.revision) {
            let slot = Arc::new(OnceLock::new());
            self.bare = Some((doc.revision, slot.clone()));
            let (mut world, dim, ctx) = (doc.world.copy_unfrozen(), doc.dim, ctx.cloned());
            rayon::spawn(move || {
                let mut history = massif_core::history::History::new(1);
                history.begin("River", dim);
                massif_core::hydro::tool::remove(&mut history.edit(&mut world, 0), id);
                history.commit();
                let _ = slot.set(Arc::new(world));
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            });
        }
        self.bare.as_ref().and_then(|b| b.1.get().cloned())
    }

    /// What it lays out, with these settings.
    pub fn key(&self, doc: &Document, settings: &RiverSettings) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}{:?}{:?}", self.road.points, settings_of(settings), self.editing).hash(&mut h);
        (doc.generation, doc.revision, doc.dim).hash(&mut h);
        crate::true_color::catalogue().map(|c| Arc::as_ptr(&c) as usize).hash(&mut h);
        h.finish()
    }

    /// Work out its line and its water again if anything changed.
    pub fn work(&mut self, doc: &Document, settings: &RiverSettings, ctx: Option<&egui::Context>) {
        let key = self.key(doc, settings);
        if self.planned == Some(key) {
            return;
        }
        self.road.plan(doc, &lent(settings));
        self.moved = Some(Instant::now());
        let bare = self.base(doc, ctx);
        if self.editing.is_some() && bare.is_none() {
            // (Its own bed is still there: worked out once it is not.)
            self.plan = Plan::default();
            return;
        }
        if self.land.0 != doc.revision {
            self.land = (doc.revision, hand::Strip::default());
        }
        let level = bare.as_ref().map_or(doc.dimension(), |w| &w.dims[doc.dim]).ground();
        let line = &self.road.plan;
        self.plan = hand::plan_on(&mut self.land.1, level, &line.course, &line.widths, told(&self.road.points), doc.world.meta.sea_level as f32, &settings_of(settings));
        self.planned = Some(key);
    }

    /// Whether its blocks may be worked out now: at once where they are
    /// quick to (`took`, the last time), else when the hand pauses.
    pub fn rests(&self, took: Duration, ctx: &egui::Context) -> bool {
        let still = took < QUICK || !self.road.held() || self.moved.is_none_or(|m| m.elapsed() >= PAUSE);
        if !still {
            ctx.request_repaint_after(PAUSE);
        }
        still
    }

    /// What it takes to lay it, if it can be.
    pub fn laid(&self, settings: &RiverSettings) -> Option<Laid> {
        (self.road.points.len() >= 2 && self.plan.trouble.is_empty() && !self.plan.net.rivers.is_empty()).then(|| Laid { points: self.road.points.clone(), settings: settings.clone(), editing: self.editing })
    }

    /// The points a place along its line lies between, counted from 1, `at`
    /// a share of its length.
    fn between(&self, at: f32) -> (usize, usize) {
        let i = (at * self.road.plan.course.len().saturating_sub(1) as f32).round() as usize;
        let b = self.road.stops.iter().position(|&s| s >= i).unwrap_or(self.road.stops.len().saturating_sub(1)).max(1);
        (b, b + 1)
    }

    /// Where and why it cannot run, in words.
    fn says(&self, t: &Trouble, settings: &RiverSettings) -> String {
        let (a, b) = self.between(0.5 * (t.from + t.to));
        match t.why {
            Why::TooDeep => tr!("Too deep a cut between points {a} and {b}: {by:.0} blocks, {most:.0} at most", a, b, by = t.by.ceil(), most = settings.deepest),
            Why::Climbs => tr!("Its water would have to climb {by:.0} blocks between points {a} and {b}", a, b, by = t.by.ceil()),
        }
    }

    /// Its length, its drop and its falls, or what is wrong with it.
    pub fn summary(&self, settings: &RiverSettings) -> String {
        if self.road.points.len() < 2 {
            return tr!("Click where the river goes next").to_owned();
        }
        let worst = |why: Why| self.plan.trouble.iter().filter(|t| t.why == why).max_by(|a, b| a.by.total_cmp(&b.by));
        if let Some(t) = worst(Why::Climbs).or(worst(Why::TooDeep)) {
            return self.says(t, settings);
        }
        let mut s = tr!("{length:.0} blocks", length = self.road.plan.length());
        let [from, to] = self.plan.levels;
        if from > to {
            s += &tr!(" · goes down {n}", n = from - to);
        }
        if self.plan.falls > 0 {
            s += &trn!(" · {n} fall", " · {n} falls", n = self.plan.falls);
            s += &tr!(", the highest {n} blocks", n = self.plan.highest);
        }
        s += match self.plan.ends {
            hand::Ending::Water => "",
            hand::Ending::Pond => tr!(" · ends in a pond"),
            hand::Ending::Marsh => tr!(" · ends in a marsh"),
            hand::Ending::Dry => tr!(" · runs dry"),
            hand::Ending::Basin => tr!(" · ends in a basin"),
        };
        if self.plan.shrinks {
            s += tr!(" · wider at its source than below");
        }
        s
    }
}

/// The settings of a path as the river's gestures need them.
fn lent(r: &RiverSettings) -> RoadSettings {
    RoadSettings { width: r.width.clamp(1.0, WIDEST), curve: CurveKind::Smooth, ..RoadSettings::default() }
}

/// Call the Path tool on the river being laid, as if it were a path. With
/// no river, one is begun if the call places a point; one that loses its
/// last point is dropped.
fn lend<R>(tools: &mut ToolState, f: impl FnOnce(&mut ToolState) -> R) -> R {
    let mut hand = tools.river_hand.take().unwrap_or_default();
    let path = (std::mem::replace(&mut tools.road, lent(&tools.river)), tools.road_draft.take(), std::mem::replace(&mut tools.tool, Tool::Road), tools.road_note.take());
    hand.road.widest = Some(WIDEST);
    // (One of no points still: with nothing in hand the Path tool would take
    // up the path of the map there, or the bridge.)
    tools.road_draft = Some(std::mem::take(&mut hand.road));
    let out = f(tools);
    if let Some(road) = tools.road_draft.take().filter(|d| !d.points.is_empty()) {
        hand.road = road;
        tools.river_hand = Some(hand);
    }
    (tools.road, tools.road_draft, tools.tool, tools.road_note) = path;
    out
}

/// The handle of its width at `p`, at its first or its last point: these show
/// whichever point is picked.
fn end_handle(road: &RoadDraft, screen: Screen, width: f32, p: Pos2) -> Option<(usize, bool)> {
    if road.held() || road.points.len() < 2 || matches!(road.hit(screen, width, p), Some(RoadHit::Point(_) | RoadHit::Edge(..))) {
        return None;
    }
    let near = |k: usize, right: bool| road.edge(screen, k, right).map(|s| s.distance(p)).filter(|d| *d <= 11.0);
    [0, road.points.len() - 1].into_iter().flat_map(|k| [(k, false), (k, true)]).filter_map(|(k, right)| near(k, right).map(|d| (d, k, right))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k, right)| (k, right))
}

/// Pick the end whose handle is at `p`, if there is one: the path's gestures
/// then take hold of it.
fn pick_end(tools: &mut ToolState, screen: Screen, width: f32, p: Pos2) {
    if let Some(h) = &mut tools.river_hand
        && let Some((k, _)) = end_handle(&h.road, screen, width, p)
    {
        h.road.picked = Some(k);
        h.road.also.clear();
    }
}

/// Whether the river in hand ends on dry land, with room to run on.
fn may_run_on(draft: &HandDraft) -> bool {
    draft.plan.ends != hand::Ending::Water && draft.road.points.len() >= 2 && draft.plan.trouble.is_empty() && !draft.road.held()
}

/// Have the river in hand run on from its lower end to the nearest water.
pub fn run_on(doc: &Document, tools: &mut ToolState) -> Feedback {
    let set = settings_of(&tools.river);
    let draft = tools.river_hand.as_mut()?;
    let bare = draft.base(doc, None);
    let level = bare.as_ref().map_or(doc.dimension(), |w| &w.dims[doc.dim]).ground();
    let Some(to) = hand::onward(level, &draft.road.plan.course, &draft.plan, &set, ONWARD) else {
        return Some(tr!("No water lower than its end within {n} blocks", n = ONWARD as i32));
    };
    let at = if draft.plan.back { 0 } else { draft.road.points.len() };
    draft.road.points.insert(at, PathPoint::new(to));
    (draft.road.picked, draft.road.grab) = (Some(at), None);
    draft.road.also.clear();
    settle(doc, tools, None);
    None
}

/// Whether the River tool lays by hand: the river in hand, or the next one.
pub fn active(tools: &ToolState) -> bool {
    tools.tool == Tool::River && tools.river_draft.is_none() && (tools.river_hand.is_some() || !tools.river.follow_land)
}

/// A press in view `id` (see [`path_draft::press`]). With nothing in hand,
/// the river of the map there, within `reach` blocks of its water, is taken
/// up again, or one begins.
#[allow(clippy::too_many_arguments)]
pub fn press(doc: &Document, tools: &mut ToolState, at: Option<(f32, f32)>, p: Pos2, secondary: bool, more: bool, screen: Screen, width: f32, reach: f32, id: egui::Id, feedback: &mut Feedback) {
    if tools.river_hand.is_none() {
        let Some(q) = at.filter(|_| !secondary) else { return };
        if crate::tools::take_up_river(doc, tools, q, reach) {
            return;
        }
        if crate::tools::probe(doc, q.0.floor() as i32, q.1.floor() as i32).is_none() {
            *feedback = Some(tr!("That is off the map: click on land").into());
            return;
        }
    }
    if !secondary && !more {
        pick_end(tools, screen, width, p);
    }
    lend(tools, |t| path_draft::press(doc, t, at, p, secondary, more, screen, width, id));
    settle(doc, tools, None);
    match &mut tools.river_hand {
        Some(h) => h.held_in = Some(id),
        None => *feedback = Some(tr!("River dropped").into()),
    }
}

/// After anything that may have changed it.
fn settle(doc: &Document, tools: &mut ToolState, ctx: Option<&egui::Context>) {
    if tools.river_hand.is_none() {
        return;
    }
    let steps = lend(tools, |t| (path_draft::undoes(t, doc).is_some(), path_draft::redoes(t, doc).is_some()));
    if let Some(h) = &mut tools.river_hand {
        h.steps = steps;
        h.work(doc, &tools.river, ctx);
    }
}

/// Enter and Escape, before the path's gestures see them: whether they were
/// taken.
fn keys(doc: &mut Document, tools: &mut ToolState, ui: &Ui, feedback: &mut Feedback) -> bool {
    if tools.river_hand.is_none() || ui.ctx().egui_wants_keyboard_input() || ui.ctx().any_popup_open() || egui::Popup::is_any_open(ui.ctx()) {
        return false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        *feedback = dig(doc, tools);
        return true;
    }
    if crate::keymap::peek(ui.ctx(), crate::keymap::Action::Cancel) {
        tools.river_hand = None;
        *feedback = Some(tr!("River dropped").into());
        return true;
    }
    false
}

/// Each frame of the tool on the map, in view `id` (see
/// [`path_draft::follow`]).
pub fn follow(doc: &mut Document, tools: &mut ToolState, at: Option<(f32, f32)>, held: bool, ui: &Ui, id: egui::Id, feedback: &mut Feedback) {
    if tools.river_hand.is_none() || keys(doc, tools, ui, feedback) {
        return;
    }
    lend(tools, |t| path_draft::follow(doc, t, at, held, ui, id));
    settle(doc, tools, Some(ui.ctx()));
    if tools.river_hand.is_none() {
        *feedback = Some(tr!("River dropped").into());
    }
}

/// The wheel over a point (see [`path_draft::wheel`]).
pub fn wheel(doc: &Document, tools: &mut ToolState, p: Pos2, screen: Screen, width: f32, ui: &Ui, id: egui::Id) -> bool {
    if tools.river_hand.is_none() {
        return false;
    }
    let took = lend(tools, |t| path_draft::wheel(doc, t, p, screen, width, ui, id));
    settle(doc, tools, Some(ui.ctx()));
    took
}

/// The pointer of a frame in a 3D view (see [`crate::path_3d::pointer`]).
pub fn pointer_3d(ui: &Ui, response: &egui::Response, sight: crate::path_3d::Sight, doc: &mut Document, tools: &mut ToolState, land: &dyn Fn(&Document, Pos2) -> Option<[f64; 3]>, feedback: &mut Option<String>) -> crate::path_3d::Taken {
    if keys(doc, tools, ui, feedback) {
        return Default::default();
    }
    if tools.river_hand.is_none() {
        let plain = ui.input(|i| !i.modifiers.any());
        if response.clicked()
            && plain
            && let Some(p) = response.interact_pointer_pos()
            && let Some(q) = land(doc, p)
        {
            let screen = |p: (f32, f32), y: f32| sight.screen(p, y);
            press(doc, tools, Some((q[0] as f32, q[2] as f32)), p, false, false, &screen, 0.0, 2.0, response.id, feedback);
        }
        return Default::default();
    }
    if ui.input(|i| i.pointer.primary_pressed() && !i.modifiers.any())
        && response.hovered()
        && let Some(p) = ui.input(|i| i.pointer.interact_pos())
    {
        pick_end(tools, &|p, y| sight.screen(p, y), 0.0, p);
    }
    let taken = lend(tools, |t| crate::path_3d::pointer(ui, response, sight, doc, t, land, &mut None));
    settle(doc, tools, Some(ui.ctx()));
    match &mut tools.river_hand {
        // (Held in this view: it may be in another.)
        Some(h) if response.clicked() || response.is_pointer_button_down_on() => h.held_in = Some(response.id),
        Some(_) => {}
        None => *feedback = Some(tr!("River dropped").into()),
    }
    taken
}

fn in_hand(tools: &ToolState) -> Option<&HandDraft> {
    tools.river_hand.as_ref().filter(|_| tools.tool == Tool::River)
}

/// What Undo would undo of the river being laid (see
/// [`path_draft::undoes`]).
pub fn undoes(tools: &ToolState) -> Option<&'static str> {
    in_hand(tools).filter(|h| h.steps.0).map(|_| tr!("Change to the river being laid"))
}

/// The same of Redo.
pub fn redoes(tools: &ToolState) -> Option<&'static str> {
    in_hand(tools).filter(|h| h.steps.1).map(|_| tr!("Change to the river being laid"))
}

pub fn undo(tools: &mut ToolState, doc: &Document) -> bool {
    let done = in_hand(tools).is_some() && lend(tools, |t| path_draft::undo(t, doc));
    settle(doc, tools, None);
    done
}

pub fn redo(tools: &mut ToolState, doc: &Document) -> bool {
    let done = in_hand(tools).is_some() && lend(tools, |t| path_draft::redo(t, doc));
    settle(doc, tools, None);
    done
}

/// Dig the river being laid (one undoable step).
pub fn dig(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let mut draft = tools.river_hand.take()?;
    if draft.editing.is_some() && draft.base(doc, None).is_none() {
        // (The map without it is a moment away: it is made as part of the
        // step just as well.)
        draft.plan = Plan::default();
    } else {
        draft.work(doc, &tools.river, None);
    }
    let refused = if draft.road.points.len() < 2 {
        Some(tr!("A river needs two points at least").to_owned())
    } else {
        (!draft.plan.trouble.is_empty()).then(|| draft.summary(&tools.river))
    };
    if refused.is_none() {
        let laid = Laid { points: draft.road.points.clone(), settings: tools.river.clone(), editing: draft.editing };
        let cat = crate::true_color::catalogue();
        doc.history.begin(tr!("River"), doc.dim);
        let done = laid.lay(&mut doc.history, &mut doc.world, doc.dim, cat.as_deref());
        doc.commit();
        if let Some(plan) = done {
            draft.plan = plan;
            let note = tr!("Dug a river of {summary}", summary = draft.summary(&tools.river));
            tools.river_note = Some(note.clone());
            return Some(note);
        }
        // Taken off the map to be made again, and it could not be.
        if draft.editing.is_some() {
            doc.undo();
        }
    }
    let note = refused.unwrap_or_else(|| tr!("Too short to dig: drag its end further").to_owned());
    tools.river_note = Some(note.clone());
    tools.river_hand = Some(draft);
    Some(note)
}

/// Change between the two ways, the river in hand kept: its points go from
/// one to the other.
pub fn change_way(doc: &Document, tools: &mut ToolState, follow: bool) {
    tools.river.follow_land = follow;
    if follow {
        let Some(h) = tools.river_hand.take() else { return };
        let mut at = h.road.points.iter().map(|p| p.at);
        let Some(source) = at.next() else { return };
        let mut draft = crate::tools::RiverDraft::new(source);
        draft.layout.through = at.collect();
        draft.layout.end = draft.layout.through.pop();
        draft.editing = h.editing;
        let own = tools.river.width.max(1.0);
        draft.layout.wide = h.road.points.iter().map(|p| (p.width.unwrap_or(own) / own).clamp(0.4, 3.0)).collect();
        // The line there is until its way is found.
        (draft.plan.course, draft.stops) = (h.road.plan.course, h.road.stops);
        draft.plan_soon(doc, &tools.river);
        tools.river_draft = Some(draft);
    } else if let Some(d) = tools.river_draft.take() {
        // The way it found, by few points: those it was given, and where it
        // strays from the line through them.
        let line = &d.plan.course;
        let mut keep: Vec<usize> = d.stops.iter().copied().filter(|&s| s < line.len()).chain([0, line.len().saturating_sub(1)]).collect();
        keep.sort_unstable();
        keep.dedup();
        let off = |a: usize, b: usize| {
            let (p, q) = (line[a], line[b]);
            let l = (q.0 - p.0).hypot(q.1 - p.1).max(1e-3);
            (a + 1..b).map(|k| (((line[k].0 - p.0) * (q.1 - p.1) - (line[k].1 - p.1) * (q.0 - p.0)).abs() / l, k)).max_by(|x, y| x.0.total_cmp(&y.0))
        };
        while keep.len() < 40 && !line.is_empty() {
            let Some((far, k)) = keep.windows(2).filter_map(|w| off(w[0], w[1])).max_by(|x, y| x.0.total_cmp(&y.0)) else { break };
            if far < (1.5 * tools.river.width).max(10.0) {
                break;
            }
            keep.insert(keep.partition_point(|&s| s < k), k);
        }
        let points: Vec<PathPoint> = keep.into_iter().filter_map(|k| line.get(k)).map(|&p| PathPoint::new(p)).collect();
        if !points.is_empty() {
            let mut h = HandDraft { editing: d.editing, ..HandDraft::through(points) };
            h.work(doc, &tools.river, None);
            tools.river_hand = Some(h);
        }
    }
}

/// Draw the river being laid, its handles and its bar; before a first point,
/// a hint. `scale` as in [`path_draft::draw`].
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, painter: &egui::Painter, canvas: Rect, id: egui::Id, screen: Screen, scale: Option<f32>, hover: Option<Pos2>, doc: &mut Document, tools: &mut ToolState, feedback: &mut Option<String>) {
    let Some(draft) = &tools.river_hand else {
        path_draft::hint(painter, canvas, tr!("Click where the river starts"));
        if hover.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        return;
    };
    let road = &draft.road;
    let own = tools.river.width.max(1.0);
    let line = &road.plan;
    let n = line.course.len();
    let shown = tools.path_preview.shows_now(draft.key(doc, &tools.river));
    let water = Color32::from_rgb(56, 146, 255);
    let red = Color32::from_rgb(235, 64, 52);
    // Its line, a pixel and a half apart at least, broken where the eyes do
    // not see it: each place with where along it is and how wide.
    let mut runs: Vec<Vec<(Pos2, f32, f32)>> = vec![Vec::new()];
    for (k, (&c, &y)) in line.course.iter().zip(&line.profile).enumerate() {
        let Some(p) = screen(c, y) else {
            runs.push(Vec::new());
            continue;
        };
        let run = runs.last_mut().expect("a run");
        if k + 1 == n || run.last().is_none_or(|q| q.0.distance(p) >= 1.5) {
            run.push((p, k as f32 / (n - 1).max(1) as f32, line.half(k, own)));
        }
    }
    let half = |run: &[(Pos2, f32, f32)], k: usize| match scale {
        Some(s) => (run[k].2 * s).max(1.25),
        None => 2.0,
    };
    for run in runs.iter().filter(|r| r.len() >= 2) {
        let all: Vec<Pos2> = run.iter().map(|p| p.0).collect();
        if shown || scale.is_none() {
            // Its blocks show it: a line says where to take hold of it.
            painter.add(egui::Shape::line(all.clone(), Stroke::new(3.5, Color32::from_black_alpha(90))));
            painter.add(egui::Shape::line(all, Stroke::new(1.5, Color32::from_white_alpha(220))));
        } else {
            let band: Vec<(Pos2, f32)> = (0..run.len()).map(|k| (run[k].0, half(run, k))).collect();
            painter.add(ribbon(&band, 1.0, Color32::from_black_alpha(130)));
            painter.add(ribbon(&band, 0.0, water.gamma_multiply(0.85)));
        }
        for t in &draft.plan.trouble {
            // (Long enough to be seen, however short it is.)
            let pad = 3.0 / n as f32;
            let part: Vec<(Pos2, f32)> = (0..run.len()).filter(|&k| run[k].1 >= t.from - pad && run[k].1 <= t.to + pad).map(|k| (run[k].0, half(run, k).max(2.5))).collect();
            if part.len() >= 2 {
                painter.add(ribbon(&part, 1.5, Color32::from_black_alpha(150)));
                painter.add(ribbon(&part, 0.0, red));
            }
        }
        // The way it flows.
        if draft.plan.levels[0] != draft.plan.levels[1] || road.points.len() >= 2 {
            let mut since = 50.0;
            for w in run.windows(2) {
                since += w[0].0.distance(w[1].0);
                let d = (w[1].0 - w[0].0).normalized() * if draft.plan.back { -1.0 } else { 1.0 };
                if since >= 90.0 && d.is_finite() {
                    since = 0.0;
                    let (tip, side) = (w[1].0 + d * 4.0, d.rot90() * 4.0);
                    for (wide, ink) in [(4.0, Color32::from_black_alpha(110)), (2.0, Color32::WHITE)] {
                        painter.add(egui::Shape::line(vec![tip - d * 6.0 + side, tip, tip - d * 6.0 - side], Stroke::new(wide, ink)));
                    }
                }
            }
        }
    }
    let width = own * scale.unwrap_or(0.0);
    let hit = hover.filter(|_| !road.held()).and_then(|p| end_handle(road, screen, width, p).map(|(k, right)| RoadHit::Edge(k, right)).or_else(|| road.hit(screen, width, p)));
    let accent = theme::accent();
    let mut handles = road.selected();
    if road.points.len() >= 2 {
        handles.extend([0, road.points.len() - 1].iter().filter(|k| !road.selected().contains(k)));
    }
    for k in handles {
        for right in [false, true] {
            let (Some(p), Some(o)) = (road.edge(screen, k, right), road.edge(screen, k, !right)) else { continue };
            let lit = hit == Some(RoadHit::Edge(k, right));
            let along = (p - o).normalized().rot90() * if lit { 9.0 } else { 7.0 };
            painter.line_segment([o + (p - o) * 0.5, p], Stroke::new(1.5, accent.gamma_multiply(0.8)));
            painter.line_segment([p - along, p + along], Stroke::new(8.0, Color32::from_black_alpha(110)));
            painter.line_segment([p - along, p + along], Stroke::new(if lit { 6.0 } else { 5.0 }, if lit { accent } else { Color32::WHITE }));
        }
    }
    let troubled: Vec<usize> = draft.plan.trouble.iter().map(|t| draft.between(0.5 * (t.from + t.to))).flat_map(|(a, b)| [a, b]).collect();
    for (k, a) in road.points.iter().enumerate() {
        let Some(p) = screen(a.at, road.feet.get(k).copied().unwrap_or(0.0)) else { continue };
        let grow = if hit == Some(RoadHit::Point(k)) || road.grab == Some(k) { 2.0 } else { 0.0 };
        painter.circle_filled(p + vec2(0.0, 1.0), 8.0 + grow, Color32::from_black_alpha(70));
        if road.picked == Some(k) || road.also.contains(&k) {
            painter.circle(p, 6.0 + grow, accent, Stroke::new(2.0, Color32::WHITE));
        } else {
            painter.circle(p, 5.0 + grow, Color32::WHITE, Stroke::new(2.0, accent));
        }
        // The numbers the bar speaks of.
        if troubled.contains(&(k + 1)) {
            let at = p + vec2(0.0, -20.0);
            painter.circle_filled(at, 9.0, red);
            painter.text(at, egui::Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(11.5), Color32::WHITE);
        }
    }
    if let Some(RoadHit::Course(i)) = hit
        && let Some(p) = screen(line.course[i], line.profile[i])
    {
        painter.circle(p, 4.0, Color32::from_white_alpha(150), Stroke::new(1.5, accent));
    }
    // How wide it is there, beside the pointer.
    let wide = match hit {
        Some(RoadHit::Edge(k, _)) => Some(k),
        Some(RoadHit::Point(k)) if ui.input(|i| i.modifiers.alt) => Some(k),
        None if road.held() && road.grab.is_none() => road.picked,
        _ => None,
    };
    if let (Some(k), Some(p)) = (wide, hover) {
        let text = trn!("{n} block", "{n} blocks", n = road.width_at(k, own).round() as usize);
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.5), Color32::from_gray(235));
        let mut back = Rect::from_min_size(p + vec2(16.0, -30.0), galley.size() + vec2(16.0, 8.0));
        back = back.translate(vec2((canvas.right() - 6.0 - back.right()).min(0.0), (canvas.top() + 6.0 - back.top()).max(0.0)));
        painter.rect(back, theme::TILE_RADIUS, Color32::from_rgba_unmultiplied(20, 22, 27, 235), Stroke::new(1.0, Color32::from_white_alpha(18)), StrokeKind::Inside);
        painter.galley(back.min + vec2(8.0, 4.0), galley, Color32::from_gray(235));
    }
    if hover.is_some() {
        ui.ctx().set_cursor_icon(match (road.held(), hit) {
            (true, _) => CursorIcon::Grabbing,
            (false, Some(_)) => CursorIcon::Grab,
            (false, None) => CursorIcon::Crosshair,
        });
    }
    if draft.held_in.is_some_and(|v| v != id) {
        return;
    }
    let verb = if draft.editing.is_some() { tr!("Update river") } else { tr!("Dig river") };
    let (done, bar) = path_draft::draft_bar_at(ui, painter, canvas, id, &draft.summary(&tools.river), verb, road.points.len() >= 2 && draft.plan.trouble.is_empty());
    match done {
        Some(true) => *feedback = dig(doc, tools),
        Some(false) => {
            tools.river_hand = None;
            *feedback = Some(tr!("River dropped").into());
        }
        None => {}
    }
    if tools.river_hand.as_ref().is_some_and(may_run_on) && run_on_button(ui, painter, bar, id) {
        *feedback = run_on(doc, tools);
    }
}

/// Over the bar: have it run on to the nearest water.
fn run_on_button(ui: &mut Ui, painter: &egui::Painter, bar: Rect, id: egui::Id) -> bool {
    let text = painter.layout_no_wrap(tr!("Run on to water").to_owned(), FontId::proportional(12.5), Color32::from_gray(225));
    let rect = Rect::from_center_size(bar.center_top() - vec2(0.0, 22.0), text.size() + vec2(24.0, 12.0));
    let hit = ui.interact(rect, id.with("run on"), Sense::click_and_drag());
    painter.rect(rect, theme::TILE_RADIUS, if hit.hovered() { Color32::from_rgb(44, 48, 58) } else { Color32::from_rgba_unmultiplied(19, 21, 26, 242) }, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
    painter.galley(rect.center() - text.size() / 2.0, text, Color32::from_gray(225));
    if hit.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    hit.on_hover_text(tr!("Adds a point in the nearest water its end can run down to")).clicked()
}

/// A band along `line`, as far to each side as each point says, and `more`.
fn ribbon(line: &[(Pos2, f32)], more: f32, color: Color32) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    let mut across = vec2(0.0, 1.0);
    for (k, &(p, half)) in line.iter().enumerate() {
        let d = line[(k + 1).min(line.len() - 1)].0 - line[k.saturating_sub(1)].0;
        if d.length() > 1e-3 {
            across = d.normalized().rot90();
        }
        mesh.colored_vertex(p + across * (half + more), color);
        mesh.colored_vertex(p - across * (half + more), color);
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    egui::Shape::mesh(mesh)
}

// ---------------------------------------------------------- Tool Settings --

/// How many blocks a look's picture shows, across and down.
const PICTURE: (usize, usize) = (10, 7);

/// The blocks of a stretch of a river of `look` from above, a row after the
/// other, and what stands on each.
fn picture(look: &Look, cat: Option<&massif_assets::Catalogue>) -> Vec<(String, Option<String>, bool)> {
    use massif_core::packs::MATERIAL_MIXES;
    let (w, h) = PICTURE;
    let land = match look.id {
        "oasis" => "minecraft:sand",
        "snow" => "minecraft:snow_block",
        _ => "minecraft:grass_block",
    };
    // A block of a terrain: of its mix, or the block it is called after.
    let of = |name: &str, n: usize| -> String {
        match MATERIAL_MIXES.iter().find(|m| m.name == name) {
            Some(m) => {
                let total: usize = m.blocks.iter().map(|b| b.1 as usize).sum();
                let mut k = n * 7919 % total.max(1);
                m.blocks.iter().find(|b| b.1 as usize > k || { k -= b.1 as usize; false }).map_or_else(String::new, |b| format!("minecraft:{}", b.0))
            }
            None => format!("minecraft:{}", name.to_lowercase().replace(' ', "_")),
        }
    };
    let one = |mix: massif_core::hydro::look::Mix, n: usize| mix.get(n % mix.len().max(1)).map(|m| massif_core::path::style::resolve(m.0, &|b| path_draft::has_block(cat, b)));
    let bend: [i32; 10] = [2, 2, 2, 1, 1, 1, 2, 2, 3, 3];
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h as i32 {
        for (x, &from) in bend.iter().enumerate().take(w) {
            let from = if look.built { 2 } else { from };
            let n = x * 5 + y as usize * 11;
            let (in_water, shore) = ((from..from + 3).contains(&y), y == from - 1 || y == from + 3);
            out.push(if in_water {
                let float = one(look.floating, 0).filter(|_| n % 13 == 4);
                let rock = one(look.rocks, n).filter(|_| look.stony > 1.0 && n % 7 == 3);
                (rock.unwrap_or_else(|| if look.ice && (y == from || y == from + 2) && !n.is_multiple_of(3) { "minecraft:ice".into() } else { of(look.bed, n) }), float, true)
            } else if shore && (look.built || !n.is_multiple_of(5)) {
                (of(if look.built { look.rock } else if look.beach > 2.0 || n.is_multiple_of(2) { look.shallows } else { look.bed }, n), one(look.edge, 0).filter(|_| n % 4 == 1), false)
            } else if !look.built && look.beach > 3.0 && (y == from - 2 || y == from + 4) && !n.is_multiple_of(3) {
                (of(look.shallows, n), None, false)
            } else {
                let plant = if n % 9 == 2 { one(look.bushes, n) } else { one(look.plants, n).filter(|_| (n % 10) as f32 <= 4.0 * look.green) };
                (land.into(), plant, false)
            });
        }
    }
    out
}

/// Draw the picture of a look in `rect`, its corners rounded by `round`.
pub fn paint_picture(ui: &Ui, rect: Rect, round: u8, look: &Look, blocks: &mut crate::blocks::BlockLibrary) {
    let cat = blocks.catalogue.clone();
    let cell = vec2(rect.width() / PICTURE.0 as f32, rect.height() / PICTURE.1 as f32);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for (i, (ground, on, wet)) in picture(look, cat.as_deref()).iter().enumerate() {
        let (x, y) = (i % PICTURE.0, i / PICTURE.0);
        let at = Rect::from_min_size(rect.min + vec2(x as f32 * cell.x, y as f32 * cell.y), cell);
        let corner = |a: bool, b: bool| if a && b { round } else { 0 };
        let (l, r, t, b) = (x == 0, x + 1 == PICTURE.0, y == 0, y + 1 == PICTURE.1);
        let corners = egui::CornerRadius { nw: corner(l, t), ne: corner(r, t), sw: corner(l, b), se: corner(r, b) };
        let mut paint = |state: &str, at: Rect| {
            let block = cat.as_ref().and_then(|c| c.block(state.split('[').next().unwrap_or(state))).cloned();
            let shape = match block.and_then(|b| blocks.top(ui.ctx(), &b)) {
                Some(t) => egui::epaint::RectShape::filled(at, corners, Color32::WHITE).with_texture(t, uv),
                None => egui::epaint::RectShape::filled(at, corners, theme::rgb(massif_core::objects::guess_color(state))),
            };
            ui.painter().add(shape);
        };
        paint(ground, at);
        if *wet && !ground.ends_with(":ice") {
            ui.painter().rect_filled(at, corners, Color32::from_rgba_unmultiplied(44, 104, 220, 150));
        }
        if let Some(s) = on {
            paint(s, at);
        }
    }
}

/// The look in hand as a button, the others under it with their pictures.
fn look_button(ui: &mut Ui, now: &'static Look, blocks: &mut crate::blocks::BlockLibrary) -> Option<&'static Look> {
    let pal = Palette::of(ui);
    const PAD: f32 = 4.0;
    let name = crate::i18n::tr_name(now.name);
    let round = theme::inner_radius(theme::TILE_RADIUS, vec2(PAD, PAD), theme::TILE_RADIUS);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Look: {name}", name)));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let fill = theme::mix(pal.panel, pal.text, if open || response.hovered() { 0.08 } else { 0.04 });
    ui.painter().rect(rect, theme::TILE_RADIUS, fill, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let pic = Rect::from_min_size(rect.min + vec2(PAD, PAD), vec2(40.0, 28.0));
    paint_picture(ui, pic, round, now, blocks);
    let left = pic.right() + 10.0;
    ui.painter().text(pos2(left, rect.center().y), egui::Align2::LEFT_CENTER, name, FontId::proportional(13.5), pal.text);
    ui.painter().text(pos2(rect.right() - 12.0, rect.center().y), egui::Align2::RIGHT_CENTER, theme::glyph(Icon::ChevronDown), FontId::proportional(13.0), pal.weak);
    egui::Popup::from_toggle_button_response(&response).show(|ui| {
        const GAP: f32 = 6.0;
        ui.set_width(312.0);
        let w = ((ui.available_width() - GAP) / 2.0).floor();
        let size = vec2(w - 2.0 * PAD, (w - 2.0 * PAD) * PICTURE.1 as f32 / PICTURE.0 as f32);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let mut clicked = None;
        egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| {
            for row in looks().chunks(2) {
                ui.horizontal(|ui| {
                    for look in row {
                        let (on, name) = (look.id == now.id, crate::i18n::tr_name(look.name));
                        let (rect, response) = ui.allocate_exact_size(vec2(w, PAD + size.y + 20.0), Sense::click());
                        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
                        let line = if on { Stroke::new(1.5, theme::accent()) } else { Stroke::new(1.0, pal.border) };
                        ui.painter().rect(rect, theme::TILE_RADIUS, if on || response.hovered() { pal.accent_soft } else { pal.well() }, line, StrokeKind::Inside);
                        paint_picture(ui, Rect::from_min_size(rect.min + vec2(PAD, PAD), size), round, look, blocks);
                        ui.painter().text(pos2(rect.center().x, rect.bottom() - 10.0), egui::Align2::CENTER_CENTER, name, FontId::proportional(11.5), if on { pal.text } else { pal.weak });
                        if response.clicked() {
                            clicked = Some(look);
                        }
                    }
                });
            }
        });
        clicked
    })?.inner
}

/// The three ways to make a river, first in Tool Settings: drawn by hand,
/// finding its own way down the land, or painted with the brush (which is
/// [`Tool::Stream`]). Whether it is by hand.
pub fn way(ui: &mut Ui, tools: &mut ToolState, doc: &Document) -> bool {
    let brush = tools.tool == Tool::Stream;
    let hand = !brush && active(tools);
    if let Some(k) = crate::widgets::button_group(ui, "river way", &[tr!("Draw"), tr!("Follow the land"), tr!("Brush")], &[hand, !hand && !brush, brush]) {
        if (k == 2) != brush {
            tools.select(if k == 2 { Tool::Stream } else { Tool::River });
        }
        if k < 2 && active(tools) != (k == 0) {
            change_way(doc, tools, k == 1);
        }
    }
    crate::panels::hint(ui, if brush {
        tr!("Paint small brooks and ponds like a layer: rub them out as you paint, the land under them is never dug.")
    } else if hand {
        tr!("Click points: the river runs along your line, as wide as you pull it, and digs its bed.")
    } else {
        tr!("Click a source: the water finds its own way down to the sea, by the points you give it.")
    });
    ui.add_space(6.0);
    hand
}

/// The levels of the plants, the rocks and the islands.
const LEVELS: [f32; 3] = [0.0, 0.5, 1.0];

/// The tool's settings by hand, in Tool Settings.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut crate::blocks::BlockLibrary) {
    use crate::panels::hint;
    use crate::widgets::{self, Field, row, well};
    let now = massif_core::hydro::look::look(&tools.river.look);
    if let Some(look) = look_button(ui, now, blocks) {
        tools.river.look = look.id.into();
    }
    ui.add_space(6.0);
    let r = &mut tools.river;
    let built = massif_core::hydro::look::look(&r.look).built;
    let field = |ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>| {
        ui.add(Field::new(v, range).suffix(tr!(" blocks")).max_decimals(0).width((ui.available_width() * 0.55).min(120.0)))
    };
    well(ui, |ui| {
        let was = r.width;
        row(ui, tr!("Width"), |ui| _ = field(ui, &mut r.width, 2.0..=WIDEST));
        if r.width != was && r.depth.round() == depth_for(was) {
            r.depth = depth_for(r.width);
        }
        row(ui, tr!("Depth"), |ui| _ = field(ui, &mut r.depth, 1.0..=30.0));
        row(ui, tr!("Deepest cut"), |ui| {
            field(ui, &mut r.deepest, 1.0..=128.0).on_hover_text(tr!("How deep it may cut through land that stands in its way. Where it would have to cut deeper, it shows in red."));
        });
    });
    let levels = [(tr!("Plants"), tr!("Some"), r.plants), (tr!("Rocks"), tr!("Some"), r.rocks), (tr!("Islands"), tr!("Few"), r.islands)];
    let mut picked = None;
    for (i, (name, some, v)) in levels.into_iter().enumerate().take(if built { 1 } else { 3 }) {
        let near = (0..3).min_by(|&a, &b| (LEVELS[a] - v).abs().total_cmp(&(LEVELS[b] - v).abs()));
        ui.add_space(6.0);
        ui.label(RichText::new(name).size(12.0).color(Palette::of(ui).weak));
        if let Some(k) = widgets::button_group(ui, name, &[tr!("None"), some, tr!("Many")], &[near == Some(0), near == Some(1), near == Some(2)]) {
            picked = Some((i, LEVELS[k]));
        }
    }
    if let Some((i, v)) = picked {
        *[&mut r.plants, &mut r.rocks, &mut r.islands][i] = v;
    }
    ui.add_space(6.0);
    widgets::checkbox(ui, &mut r.biome, tr!("River biome on its water"));
    if widgets::button(ui, theme::with_icon(Icon::Dices, tr!("Shuffle"))).on_hover_text(tr!("Other plants, rocks and islands, along the same line")).clicked() {
        r.seed = r.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    }
    ui.add_space(4.0);
    settle(doc, tools, Some(ui.ctx()));
    match tools.river_hand.as_ref().map(|d| (d.summary(&tools.river), d.editing.is_some(), d.road.points.len() >= 2 && d.plan.trouble.is_empty(), !d.plan.trouble.is_empty())) {
        None => {
            if !doc.dimension().rivers.is_empty() {
                hint(ui, tr!("Click a river made with this tool to change it or take it away."));
            }
        }
        Some((summary, editing, ready, wrong)) => {
            let color = if wrong { Palette::of(ui).danger } else { Palette::of(ui).text };
            ui.label(RichText::new(summary).strong().color(color));
            if wrong {
                hint(ui, tr!("Move the line where it is red, or let it cut deeper."));
            } else {
                hint(ui, tr!("Pull the river to bend it · wheel over a point: rounder or sharper · Alt and the wheel, or the edges of a point picked: wider or narrower there · right-click a point: remove it."));
            }
            if tools.river_hand.as_ref().is_some_and(may_run_on) && widgets::button(ui, theme::with_icon(Icon::Waves, tr!("Run on to water"))).on_hover_text(tr!("Adds a point in the nearest water its end can run down to")).clicked() {
                tools.river_note = run_on(doc, tools);
            }
            ui.horizontal(|ui| {
                let verb = if editing { tr!("Update river") } else { tr!("Dig river") };
                if ui.add_enabled_ui(ready, |ui| widgets::button(ui, theme::with_icon(Icon::Route, verb)).on_hover_text(tr!("Enter")).clicked()).inner {
                    dig(doc, tools);
                }
                if widgets::button(ui, tr!("Cancel")).on_hover_text(tr!("Esc")).clicked() {
                    tools.river_hand = None;
                }
                if editing && widgets::button(ui, tr!("Remove")).on_hover_text(tr!("Take it off the map: the land is again as it was before it")).clicked() {
                    tools.river_note = crate::tools::remove_river(doc, tools);
                }
            });
        }
    }
}
