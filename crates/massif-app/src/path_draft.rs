//! The Path tool: points clicked on the map or in the 3D views, a path
//! through them to edit (drag a point, pull the path itself to add one, the
//! wheel over a point bends it, Alt and the wheel or the handles at the
//! edges of the way make it wider there, right-click or Delete takes one
//! off), each change a step to undo ([`RoadDraft::settle`]), shown
//! as it will be built ([`crate::path_preview`]) and built with Enter
//! ([`massif_core::path`]), dropped with Escape. Its settings, in Tool
//! Settings. (It was the Road tool: a road graded and painted as it was
//! then is one of its styles, [`PAINTED`].)

use crate::doc::Document;
use crate::theme::{self, Icon, Palette};
use crate::tools::{Feedback, ToolState};
use egui::{Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke as Line, StrokeKind, Ui, pos2, vec2};
use massif_core::path::{BridgeKind, CurveKind, Crossing, Kept, PathPlan, PathPoint, PathSpec, Style, Works};
use massif_core::registry::{Registry, TerrainId};
use massif_core::road::{RoadPlan, RoadSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How near a point of the path the pointer takes hold of it, in points.
const HANDLE_REACH: f32 = 11.0;
/// How far from its point a handle of the way's edge is at least, in points:
/// both can be taken hold of however narrow the way shows.
const EDGE_APART: f32 = 26.0;
/// How wide a path is at most, in blocks.
const WIDEST: f32 = 64.0;
/// Points of scrolling a block of width, about a notch of the wheel.
const WIDTH_STEP: f32 = 20.0;
/// How long the points stay as they are before a change is a step to undo,
/// in seconds: a turn of the wheel is one, not one for each frame of it.
const SETTLED: f64 = 0.4;

/// The style of a road graded into the land and painted with a terrain, as
/// the Road tool built them.
pub const PAINTED: &str = "painted";

/// The surfaces offered first, from the material mixes: added to the map
/// when a road is built with one.
pub const SURFACES: [&str; 5] = [tn!("Trodden path"), tn!("Gravel mix"), tn!("Cobblestone mix"), tn!("Stone bricks"), tn!("Wooden deck")];
/// The decks of bridges.
pub const DECKS: [&str; 2] = [tn!("Wooden deck"), tn!("Stone bricks")];

/// What a painted road is paved with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RoadSurface {
    /// The ground left as it is.
    Keep,
    /// A terrain by name: one of the map's, or one of [`SURFACES`].
    Terrain(String),
    /// The noise of the Paint tool.
    Noise,
}

/// The settings of the Path tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct RoadSettings {
    /// The style, one of [`massif_core::path::styles`], or [`PAINTED`].
    pub style: String,
    /// Width of the way, in blocks.
    pub width: f32,
    pub curve: CurveKind,
    /// How natural its edges are, 0 (clean) to 1.
    pub edges: f32,
    /// How much stands beside it, 0 to 1.
    pub decoration: f32,
    /// How many lamps light it: 0 none, 1 one every [`LIT`] blocks.
    pub lights: f32,
    /// Go round the trees in its way.
    pub avoid_trees: bool,
    pub seed: u64,
    /// Width of each bank, in blocks.
    pub banks: f32,
    /// The steepest it climbs, in percent (blocks up per 100 along).
    pub slope: f32,
    /// Cross water on a bridge rather than filling it.
    pub bridges: bool,
    /// What a painted road is paved with, and its bridges' deck, one of
    /// [`DECKS`].
    pub surface: RoadSurface,
    pub deck: String,
    /// The kinds of its bridges, what stands at its crossings: all of them,
    /// and those chosen for one alone on the path in hand.
    pub works: Works,
    /// The style in hand when it is one of the user's own (see
    /// [`crate::path_styles::load`]).
    #[serde(skip)]
    pub own: crate::path_styles::InHand,
}

impl Default for RoadSettings {
    fn default() -> Self {
        Self {
            style: "country".into(),
            width: 3.0,
            curve: CurveKind::Smooth,
            edges: 0.75,
            decoration: 0.5,
            lights: 0.0,
            avoid_trees: true,
            seed: 1,
            banks: 5.0,
            slope: 40.0,
            bridges: true,
            surface: RoadSurface::Terrain(tn!("Trodden path").into()),
            deck: DECKS[0].into(),
            works: Works::default(),
            own: Default::default(),
        }
    }
}

/// The settings as they are saved: those of the Road tool have no style.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Saved {
    style: Option<String>,
    width: Option<f32>,
    edges: Option<f32>,
    decoration: Option<f32>,
    /// The blocks between its lamps, as it was saved before.
    lamps: Option<u16>,
    lights: Option<f32>,
    avoid_trees: Option<bool>,
    seed: Option<u64>,
    banks: Option<f32>,
    slope: Option<f32>,
    bridges: Option<bool>,
    surface: Option<RoadSurface>,
    deck: Option<String>,
    works: Option<Works>,
}

impl From<Saved> for RoadSettings {
    fn from(s: Saved) -> Self {
        let d = Self::default();
        // The Road tool's settings: a surface of the user's own is painted
        // as it was; what was left as it came takes the new tool's.
        let old = s.style.is_none();
        let own = old && s.surface.as_ref().is_some_and(|t| *t != d.surface);
        let kept = |v: Option<f32>, was: f32, now: f32| v.filter(|v| !old || own || *v != was).unwrap_or(if own { was } else { now });
        Self {
            style: s.style.unwrap_or(if own { PAINTED.into() } else { d.style }),
            width: kept(s.width, 5.0, d.width),
            banks: kept(s.banks, 6.0, d.banks),
            slope: kept(s.slope, 12.0, d.slope),
            // (A path starts curved: right angles are chosen for one, not
            // found there another day.)
            curve: d.curve,
            edges: s.edges.unwrap_or(d.edges),
            decoration: s.decoration.unwrap_or(d.decoration),
            lights: s.lights.or(s.lamps.map(|l| if l == 0 { 0.0 } else { (LIT / l as f32).min(1.0) })).unwrap_or(d.lights),
            avoid_trees: s.avoid_trees.unwrap_or(d.avoid_trees),
            seed: s.seed.unwrap_or(d.seed),
            bridges: s.bridges.unwrap_or(d.bridges),
            surface: s.surface.unwrap_or(d.surface),
            deck: s.deck.unwrap_or(d.deck),
            // (What was chosen for one bridge alone was for a path drawn.)
            works: s.works.map(|w| Works { bridge: w.bridge, centre: w.centre, ..Works::default() }).unwrap_or_default(),
            own: d.own,
        }
    }
}

/// The terrain called `name` in `reg`, the mix of that name added if the
/// map has none.
fn terrain_named(reg: &mut Registry, name: &str) -> Option<TerrainId> {
    if let Some(t) = reg.terrain_by_name(name) {
        return Some(t);
    }
    massif_core::packs::MATERIAL_MIXES.iter().find(|m| m.name == name).map(|m| m.install(reg))
}

/// Whether the game has a block: the version whose blocks are read, else
/// the oldest one maps are made for.
pub fn has_block(cat: Option<&massif_assets::Catalogue>, state: &str) -> bool {
    let id = state.split('[').next().unwrap_or(state);
    match cat {
        Some(c) => c.block(id).is_some(),
        None => massif_anvil::Target::default().has_block(id.trim_start_matches("minecraft:")),
    }
}

/// Blocks between the lamps of a path lit as much as can be, in a style that
/// says nothing of it.
const LIT: f32 = 14.0;

/// The same in `style`: half as far apart as it has them.
fn lit(style: &Style) -> f32 {
    match style.lamp.as_ref().map_or(0, |l| l.every) {
        0 => LIT,
        every => every as f32 / 2.0,
    }
}

impl RoadSettings {
    /// The style it is laid in; `None`: a painted road.
    pub fn path_style(&self) -> Option<&Style> {
        (self.style != PAINTED).then(|| massif_core::path::style(&self.style).or_else(|| self.own.of(&self.style)).unwrap_or(&massif_core::path::styles()[0]))
    }

    /// Take style `id`, as wide and as worn as it is meant.
    pub fn pick(&mut self, id: &str) {
        self.style = id.into();
        if let Some((width, edges)) = self.path_style().map(|s| (s.width, s.edges)) {
            self.width = width;
            self.edges = EDGES.iter().copied().min_by(|a, b| (a - edges).abs().total_cmp(&(b - edges).abs())).unwrap_or(edges);
        }
    }

    /// How the path is laid, `None` for a painted road.
    pub fn path_spec(&self, cat: Option<&massif_assets::Catalogue>) -> Option<PathSpec> {
        let style = self.path_style()?.resolved(&|b| has_block(cat, b));
        let lamps = if self.lights <= 0.0 { 0 } else { (lit(&style) / self.lights - 0.01).round().clamp(1.0, 4000.0) as u16 };
        Some(PathSpec {
            style,
            width: self.width.max(1.0),
            curve: self.curve,
            edges: self.edges,
            decoration: self.decoration,
            lamps,
            bridges: self.bridges,
            avoid_trees: self.avoid_trees,
            banks: self.banks.max(0.0),
            grade: (self.slope / 100.0).max(0.005),
            seed: self.seed,
            works: self.works.clone(),
        })
    }

    /// The settings that lay a path as `spec` does, what is not in it as it
    /// is `now`.
    pub fn of(spec: &PathSpec, now: &Self) -> Self {
        // (More than all, one laid with them nearer: as it is until moved.)
        let lights = if spec.lamps == 0 { 0.0 } else { lit(&spec.style) / spec.lamps as f32 };
        let mut works = spec.works.clone();
        works.kept.clear();
        let mut own = now.own.clone();
        own.take((massif_core::path::style(&spec.style.id).is_none()).then_some(&spec.style));
        Self {
            style: spec.style.id.clone(),
            width: spec.width,
            curve: spec.curve,
            edges: spec.edges,
            decoration: spec.decoration,
            lights,
            avoid_trees: spec.avoid_trees,
            seed: spec.seed,
            banks: spec.banks,
            slope: spec.grade * 100.0,
            bridges: spec.bridges,
            works,
            own,
            ..now.clone()
        }
    }

    /// How a painted road is built, leaving the deck to [`Self::resolve`].
    pub fn spec(&self) -> RoadSpec {
        RoadSpec {
            width: self.width.max(1.0),
            banks: self.banks.max(0.0),
            grade: (self.slope / 100.0).max(0.005),
            bridges: self.bridges,
            deck: None,
        }
    }

    /// The spec with its deck, and the terrain of the surface, the mixes
    /// they name added to the map if need be.
    fn resolve(&self, reg: &mut Registry) -> (RoadSpec, Option<TerrainId>) {
        let mut spec = self.spec();
        if spec.bridges {
            spec.deck = terrain_named(reg, &self.deck);
        }
        let surface = match &self.surface {
            RoadSurface::Terrain(name) => terrain_named(reg, name),
            _ => None,
        };
        (spec, surface)
    }
}

/// A path being laid out: its points, and the way they give.
#[derive(Debug, Clone, Default)]
pub struct RoadDraft {
    pub points: Vec<PathPoint>,
    /// The way: its line at once, on the land as it is; the whole of it,
    /// graded, once worked out.
    pub plan: RoadPlan,
    /// The last one worked out, while the next is.
    last: Option<RoadPlan>,
    /// Where each point lies on the course (indices into it).
    pub stops: Vec<usize>,
    /// The height of the land at each point.
    pub feet: Vec<f32>,
    /// Whether the plan is the whole of it.
    pub graded: bool,
    /// The point being dragged, and the one last taken hold of (Delete
    /// takes it off).
    pub grab: Option<usize>,
    pub picked: Option<usize>,
    /// The points picked with it (Shift + click): their widths are set
    /// together.
    pub also: BTreeSet<usize>,
    /// How wide it may be made, where it is no path (a river): else
    /// [`WIDEST`].
    pub widest: Option<f32>,
    /// The edge of the way being dragged.
    stretch: Option<Stretch>,
    /// How far from the pointer the point held is: in blocks on the map, in
    /// points on the screen in a 3D view, where its foot on the land follows
    /// the pointer, however high over it the path is.
    offset: (f32, f32),
    pub foot: egui::Vec2,
    /// Its bridges as they were last shown, which they stay as
    /// ([`Works::keep`]), and the style they were in.
    kept: Vec<Kept>,
    kept_in: String,
    /// A bridge to open the choices of, once worked out.
    pub opens: Option<(f32, f32)>,
    /// To be built as soon as it is worked out, and the frames it has waited
    /// for nothing.
    builds: Option<u8>,
    /// Where a point was pressed, until the pointer moves away: a click
    /// picks it, and leaves it where it is.
    pressed: Option<Pos2>,
    /// The width it was worked out with, that of points without their own.
    own: f32,
    /// The view a point was last taken hold of in: it is dragged there, and
    /// the bar shows there.
    held_in: Option<egui::Id>,
    planned: Option<u64>,
    /// The path of the map being changed, if it is one.
    pub editing: Option<Box<Editing>>,
    /// Its bridges and its crossings, where their handles are; the one whose
    /// choices are open.
    pub works: Vec<Work>,
    pub open: Option<Work>,
    /// The points before each change, and after each one undone, with how
    /// many steps the map had to undo then.
    past: Vec<(usize, Vec<PathPoint>)>,
    future: Vec<(usize, Vec<PathPoint>)>,
    /// The points as of the last step; as of the last frame, and since when.
    settled: Vec<PathPoint>,
    seen: (f64, Vec<PathPoint>),
}

/// A path of the map taken up to be changed.
#[derive(Debug, Clone)]
pub struct Editing {
    pub id: u32,
    /// How it was laid, and the settings that say so.
    points: Vec<PathPoint>,
    spec: PathSpec,
    was: RoadSettings,
    /// Those of the tool before, put back once it is done.
    before: RoadSettings,
    generation: u64,
    /// Taken up by a click of the Selection tool, which is in hand again once
    /// it is done.
    pub back: bool,
}

/// A bridge or a crossing of the path laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Work {
    /// What its choice is kept by, and how high it is.
    pub at: (f32, f32),
    pub y: f32,
    pub what: crate::path_works::What,
    /// Chosen for this one alone.
    pub own: bool,
    /// What was chosen has room to stand.
    pub room: bool,
    /// The kind a bridge was and has no room for here.
    pub instead: Option<BridgeKind>,
    /// Where a bridge begins and ends.
    pub ends: [((f32, f32), f32); 2],
    /// How high a bridge was chosen to stand, if it was.
    pub height: Option<massif_core::path::Height>,
}

/// An edge of the way held: at a point, how far aside of it the pointer took
/// hold (known once it is on the land), and the width there then.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    point: usize,
    right: bool,
    middle: (f32, f32),
    /// Across the way, towards the edge held.
    aside: (f32, f32),
    from: Option<f32>,
    width: f32,
}

impl PartialEq for RoadDraft {
    fn eq(&self, other: &Self) -> bool {
        self.points == other.points
    }
}

/// What the pointer is over, on a path being laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RoadHit {
    Point(usize),
    /// The edge of the way at a point picked, on its right or its left.
    Edge(usize, bool),
    /// The handle of a bridge or a crossing.
    Work(usize),
    /// The path, at this point of its course.
    Course(usize),
}

/// Where a place `(x, z)` of the map, at a height, shows in a view.
pub type Screen<'a> = &'a dyn Fn((f32, f32), f32) -> Option<Pos2>;

impl RoadDraft {
    /// One through `points`.
    #[cfg(test)]
    pub fn of(points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        Self { points: points.into_iter().map(PathPoint::new).collect(), ..Self::default() }
    }

    /// What the draft lays out on the map as it is.
    pub fn key(&self, doc: &Document, settings: &RoadSettings) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}{settings:?}", self.points).hash(&mut h);
        self.editing.as_ref().map(|e| e.id).hash(&mut h);
        (doc.generation, doc.revision, doc.dim).hash(&mut h);
        // (Blocks the game read does not have are replaced.)
        crate::true_color::catalogue().map(|c| std::sync::Arc::as_ptr(&c) as usize).hash(&mut h);
        h.finish()
    }

    /// Work out its line again if its points, its settings or the map
    /// changed.
    pub fn plan(&mut self, doc: &Document, settings: &RoadSettings) {
        let key = self.key(doc, settings);
        if self.planned == Some(key) {
            return;
        }
        self.planned = Some(key);
        let mut tops = Tops::default();
        self.feet = self.points.iter().map(|p| tops.at(doc, p.at)).collect();
        let (course, stops) = massif_core::path::course::course(&self.points, settings.curve, settings.width);
        let widths = massif_core::path::course::widths(&self.points, &stops, course.len(), settings.width.max(1.0));
        self.stops = stops;
        self.own = settings.width.max(1.0);
        let was = std::mem::take(&mut self.graded).then(|| std::mem::take(&mut self.plan)).or(self.last.take());
        self.graded = settings.path_style().is_none();
        self.plan = if self.graded {
            massif_core::road::plan_course(doc.dimension(), course, widths, &settings.spec(), &[])
        } else {
            // Until it is worked out, at the height the last one shown is
            // at, where it goes by it: on its bridges, not under them.
            let mut from = 0;
            let mut bridge = vec![false; course.len()];
            let profile = course
                .iter()
                .zip(&mut bridge)
                .map(|(&c, on)| {
                    if let Some(w) = &was {
                        let far = |k: usize| (w.course[k].0 - c.0).hypot(w.course[k].1 - c.1);
                        let near = (from..(from + 160).min(w.course.len())).min_by(|&a, &b| far(a).total_cmp(&far(b)));
                        if let Some(k) = near.filter(|&k| far(k) <= 10.0) {
                            from = k.saturating_sub(8);
                            *on = w.bridge.get(k).copied().unwrap_or(false);
                            return w.profile[k];
                        }
                    }
                    tops.at(doc, c)
                })
                .collect();
            self.last = was;
            RoadPlan { bridge, profile, course, widths, within: true, ..RoadPlan::default() }
        };
    }

    /// The whole plan of what `key` lays out, worked out.
    /// (`met`: where the paths laid again over it cross it.)
    pub fn planned(&mut self, key: u64, plan: &PathPlan, met: &[Crossing], works: &Works) {
        // (What shows while a point is held stays as it shows, though the
        // hand is farther by now.)
        if self.planned == Some(key) || self.held() {
            Works::keep(&mut self.kept, works.bridge, &plan.spans);
            if !self.graded {
                self.last = Some(plan.road.clone());
            }
        }
        if self.planned == Some(key) && !self.graded {
            self.plan = plan.road.clone();
            self.last = None;
            self.stops.clone_from(&plan.stops);
            self.graded = true;
            self.works = crate::path_works::works(plan, met, works);
            if let Some(at) = self.opens.take() {
                let far = |w: &Work| (w.at.0 - at.0).hypot(w.at.1 - at.1);
                self.open = self.works.iter().filter(|w| matches!(w.what, crate::path_works::What::Bridge(_))).min_by(|a, b| far(a).total_cmp(&far(b))).copied();
            }
            if let Some(o) = self.open {
                self.open = self.works.iter().find(|w| w.what.same(&o.what) && (w.at.0 - o.at.0).hypot(w.at.1 - o.at.1) < 10.0).copied();
            }
        }
    }

    /// How it is laid with `settings`, its bridges as they were last shown.
    pub fn spec(&self, settings: &RoadSettings, cat: Option<&massif_assets::Catalogue>) -> Option<PathSpec> {
        let mut spec = settings.path_spec(cat)?;
        spec.works.kept.clone_from(&self.kept);
        // (Another style has its own kinds.)
        if self.kept_in != settings.style {
            spec.works.kept.iter_mut().filter(|k| !k.own).for_each(|k| k.kind = None);
        }
        Some(spec)
    }

    /// The same, for the plan about to be worked out.
    pub fn asked(&mut self, settings: &RoadSettings, cat: Option<&massif_assets::Catalogue>) -> Option<PathSpec> {
        let spec = self.spec(settings, cat)?;
        self.kept.clone_from(&spec.works.kept);
        self.kept_in.clone_from(&settings.style);
        Some(spec)
    }

    /// Forget how the bridge at a place was: it is chosen anew.
    pub fn forget(&mut self, at: (f32, f32)) {
        let near = (0..self.kept.len()).min_by(|&a, &b| {
            let far = |k: usize| (self.kept[k].at.0 - at.0).hypot(self.kept[k].at.1 - at.1);
            far(a).total_cmp(&far(b))
        });
        if let Some(k) = near {
            self.kept.remove(k);
        }
    }

    /// Where point `k` shows: on the path as it is drawn, which passes
    /// beside a corner it rounds or a tree, and over a river.
    pub fn spot(&self, k: usize) -> ((f32, f32), f32) {
        let at = self.points[k].at;
        match self.stops.get(k).and_then(|&s| Some((*self.plan.course.get(s)?, *self.plan.profile.get(s)?))) {
            Some(on) if self.stops.len() == self.points.len() => on,
            _ => (at, self.feet.get(k).copied().unwrap_or(0.0)),
        }
    }

    /// Its length, steepest climb and bridges, in words.
    pub fn summary(&self) -> String {
        if self.points.len() < 2 {
            return tr!("Click where the path goes next").to_owned();
        }
        if !self.graded {
            return tr!("{length:.0} blocks", length = self.plan.length());
        }
        let mut s = tr!("{length:.0} blocks · steepest {value:.0}%", length = self.plan.length(), value = self.plan.steepest * 100.0);
        let bridged = self.plan.bridged();
        if bridged >= 1.0 {
            s += &tr!(" · {bridged:.0} on bridges", bridged);
        }
        for w in &self.works {
            if let (Some(was), crate::path_works::What::Bridge(now)) = (w.instead, w.what) {
                s += &tr!(" · no room for “{was}” here: “{now}”", was = crate::path_works::bridge_name(was), now = crate::path_works::bridge_name(now));
            }
        }
        if !self.plan.within {
            s += tr!(" · too steep between bridges");
        }
        s
    }

    /// What the pointer at `p` is over.
    pub fn hit(&self, screen: Screen, width: f32, p: Pos2) -> Option<RoadHit> {
        for k in (0..self.points.len()).rev() {
            let (at, y) = self.spot(k);
            if screen(at, y).is_some_and(|s| s.distance(p) <= HANDLE_REACH) {
                return Some(RoadHit::Point(k));
            }
        }
        if let Some(k) = self.works.iter().rposition(|w| crate::path_works::handle(w, screen).is_some_and(|r| r.expand(2.0).contains(p))) {
            return Some(RoadHit::Work(k));
        }
        for k in self.selected() {
            for right in [false, true] {
                if self.edge(screen, k, right).is_some_and(|s| s.distance(p) <= HANDLE_REACH) {
                    return Some(RoadHit::Edge(k, right));
                }
            }
        }
        let mut best: Option<(usize, f32)> = None;
        for (i, (&c, &y)) in self.plan.course.iter().zip(&self.plan.profile).enumerate() {
            let Some(d) = screen(c, y).map(|s| s.distance(p)) else { continue };
            let reach = (width * self.plan.half(i, self.own) / self.own.max(1.0)).max(8.0);
            if d <= reach && best.is_none_or(|b| d < b.1) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| RoadHit::Course(i))
    }

    /// Take point `k` off.
    fn remove(&mut self, k: usize) {
        if k < self.points.len() {
            self.points.remove(k);
        }
        self.grab = None;
        self.picked = None;
        self.also.clear();
        self.stretch = None;
    }

    /// Whether a path of the map is in hand, as it was taken up.
    pub fn untouched(&self, settings: &RoadSettings) -> bool {
        self.editing.as_ref().is_some_and(|e| e.points == self.points && e.was == *settings)
    }

    /// Whether the last or the first point is the one picked: where a click
    /// goes on from (`true`: the last).
    fn end(&self) -> Option<bool> {
        match self.picked {
            Some(k) if k + 1 == self.points.len() => Some(true),
            Some(0) => Some(false),
            _ => None,
        }
    }

    /// Whether a point or an edge is held.
    pub fn held(&self) -> bool {
        self.grab.is_some() || self.stretch.is_some()
    }

    /// The points picked, in order.
    pub fn selected(&self) -> Vec<usize> {
        let mut all = self.also.clone();
        all.extend(self.picked);
        all.into_iter().filter(|&k| k < self.points.len()).collect()
    }

    /// Pick point `k` too, or no longer.
    fn toggle(&mut self, k: usize) {
        if self.picked == Some(k) {
            self.picked = self.also.pop_last();
        } else if !self.also.remove(&k) {
            self.also.extend(self.picked.replace(k));
        }
    }

    /// How wide the way is at point `k`.
    pub fn width_at(&self, k: usize, path: f32) -> f32 {
        self.points.get(k).and_then(|p| p.width).unwrap_or(path)
    }

    /// Give the points picked `width` blocks, or the path's own.
    pub fn widen(&mut self, width: Option<f32>) {
        for k in self.selected() {
            self.points[k].width = width.map(|w| w.round().clamp(1.0, self.widest.unwrap_or(WIDEST)));
        }
    }

    /// Across the way at point `k`, to its right or its left.
    fn aside(&self, k: usize, right: bool) -> Option<(f32, f32)> {
        let (c, i) = (&self.plan.course, *self.stops.get(k)?);
        let (a, b) = (c.get(i.saturating_sub(2))?, c.get((i + 2).min(c.len().checked_sub(1)?))?);
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dz) * if right { 1.0 } else { -1.0 };
        (l != 0.0).then(|| (-dz / l, dx / l))
    }

    /// Where the handle of an edge at point `k` shows.
    pub fn edge(&self, screen: Screen, k: usize, right: bool) -> Option<Pos2> {
        let (i, n) = (*self.stops.get(k)?, self.aside(k, right)?);
        let (&c, &y, o) = (self.plan.course.get(i)?, self.plan.profile.get(i)?, self.plan.half(i, self.own));
        let (from, to) = (screen(c, y)?, screen((c.0 + n.0 * o, c.1 + n.1 * o), y)?);
        let d = to - from;
        Some(if d.length() >= EDGE_APART { to } else { from + d.normalized() * EDGE_APART })
    }

    /// The points were put back as they were.
    fn changed(&mut self) {
        self.settled.clone_from(&self.points);
        (self.grab, self.stretch) = (None, None);
        let n = self.points.len();
        self.picked = self.picked.filter(|&k| k < n);
        self.also.retain(|&k| k < n);
    }

    /// Note a change of the points as a step to undo, `depth` being how many
    /// the map has.
    fn settle(&mut self, depth: usize) {
        if self.points != self.settled {
            let was = std::mem::replace(&mut self.settled, self.points.clone());
            self.past.push((depth, was));
            self.future.clear();
        }
    }

    /// Bend point `k` by `by` more (rounder) or less (sharper).
    fn bend(&mut self, k: usize, by: f32, curve: CurveKind) {
        if let Some(p) = self.points.get_mut(k) {
            p.bend = Some((p.bend.unwrap_or(curve.bend()) + by).clamp(0.0, 1.0));
        }
    }
}

/// The heights of the land, a tile looked up once.
#[derive(Default)]
struct Tops(std::collections::HashMap<massif_core::TilePos, Vec<f32>>);

impl Tops {
    /// The land's or the water's top at a place.
    fn at(&mut self, doc: &Document, p: (f32, f32)) -> f32 {
        let (x, z) = (p.0.floor() as i32, p.1.floor() as i32);
        let pos = massif_core::TilePos::containing(x, z);
        let t = self.0.entry(pos).or_insert_with(|| {
            let Some(v) = doc.dimension().ground().view(pos) else { return Vec::new() };
            (0..128 * 128)
                .map(|i| {
                    let (h, f) = (v.top.get(i), v.fluid.get(i));
                    if f == massif_core::tile::NO_FLUID { h } else { h.max(f as f32) }
                })
                .collect()
        });
        t.get(massif_core::coords::local_index(x, z)).copied().unwrap_or(0.0)
    }
}

/// A press of a button in view `id` at block `at`, the pointer at `p`.
/// `more` (Shift): a point is picked with those picked already. `width`: that
/// of the way on the screen.
#[allow(clippy::too_many_arguments)]
pub fn press(doc: &Document, tools: &mut ToolState, at: Option<(f32, f32)>, p: Pos2, secondary: bool, more: bool, screen: Screen, width: f32, id: egui::Id) {
    // (A bridge clicked with the Selection tool, its choices about to open:
    // the second click of two is nothing more.)
    if tools.road_draft.as_ref().is_some_and(|d| d.opens.is_some()) {
        return;
    }
    // A click beside the choices open closes them.
    if let Some(d) = &mut tools.road_draft
        && d.open.take().is_some()
        && !matches!(d.hit(screen, width, p), Some(RoadHit::Work(_)))
    {
        return;
    }
    // A path of the map clicked is taken up; with Shift a new one starts
    // there.
    let free = match &tools.road_draft {
        None => true,
        Some(d) => d.untouched(&tools.road) && d.end().is_none() && d.hit(screen, width, p).is_none(),
    };
    if free && !secondary && !more && at.is_some() {
        if let Some(other) = crate::path_pick::hit(doc, screen, p) {
            take_up(doc, tools, other, id);
            return;
        }
        if tools.road_draft.is_some() {
            drop_draft(tools);
            return;
        }
    }
    let draft = tools.road_draft.get_or_insert_with(RoadDraft::default);
    draft.plan(doc, &tools.road);
    draft.settle(doc.history.undo_count());
    let mut held = None;
    match (draft.hit(screen, width, p), secondary, at) {
        (Some(RoadHit::Point(k)), false, _) if more => {
            draft.toggle(k);
            draft.held_in = Some(id);
        }
        (Some(RoadHit::Point(k)), false, _) => held = Some(k),
        (Some(RoadHit::Edge(k, right)), false, at) => {
            if let Some(aside) = draft.aside(k, right) {
                let middle = draft.points[k].at;
                let from = at.map(|a| (a.0 - middle.0) * aside.0 + (a.1 - middle.1) * aside.1);
                draft.stretch = Some(Stretch { point: k, right, middle, aside, from, width: draft.width_at(k, tools.road.width) });
                draft.held_in = Some(id);
            }
        }
        (Some(RoadHit::Point(k)), true, _) => draft.remove(k),
        (Some(RoadHit::Work(k)), ..) => {
            draft.open = draft.works.get(k).copied();
            draft.held_in = Some(id);
            return;
        }
        // The path itself, held: a point it passes, to pull.
        (Some(RoadHit::Course(i)), false, _) => {
            let k = draft.stops.iter().filter(|&&s| s <= i).count().clamp(1, draft.points.len());
            draft.points.insert(k, PathPoint::new(draft.plan.course[i]));
            held = Some(k);
        }
        // (One of the map goes on from the end picked.)
        (None, false, Some(at)) if draft.editing.is_none() || draft.end().is_some() => {
            let k = if draft.editing.is_some() && draft.end() == Some(false) { 0 } else { draft.points.len() };
            draft.points.insert(k, PathPoint::new(at));
            held = Some(k);
        }
        _ => {}
    }
    if held.is_some() {
        (draft.grab, draft.picked, draft.held_in, draft.pressed) = (held, held, Some(id), Some(p));
        draft.offset = held.zip(at).map_or((0.0, 0.0), |(k, at)| (draft.points[k].at.0 - at.0, draft.points[k].at.1 - at.1));
        draft.also.clear();
    }
    if draft.points.is_empty() {
        drop_draft(tools);
        return;
    }
    draft.plan(doc, &tools.road);
}

/// Point just taken hold of in a 3D view, the pointer at `p`: its foot on the
/// land follows the pointer from here on.
pub fn stand(tools: &mut ToolState, p: Pos2, screen: Screen) {
    let Some(d) = &mut tools.road_draft else { return };
    let Some(k) = d.grab.filter(|_| d.pressed == Some(p)) else { return };
    d.foot = screen(d.points[k].at, d.feet.get(k).copied().unwrap_or(0.0)).map_or(egui::Vec2::ZERO, |f| f - p);
    d.offset = (0.0, 0.0);
}

/// Take path `id` of the map up in view `view`: its points, its style and
/// its settings are those of the tool until it is done.
pub fn take_up(doc: &Document, tools: &mut ToolState, id: u32, view: egui::Id) -> bool {
    let Some(laid) = doc.dimension().structures.iter().find(|s| s.id == id).and_then(|s| s.laid.clone()) else { return false };
    drop_draft(tools);
    tools.path_work.open = None;
    let before = std::mem::take(&mut tools.road);
    tools.road = RoadSettings::of(&laid.spec, &before);
    crate::path_styles::load(tools, doc);
    let editing = Editing { id, points: laid.points.clone(), spec: laid.spec.clone(), was: tools.road.clone(), before, generation: doc.generation, back: false };
    let (kept, kept_in) = (laid.spec.works.kept.clone(), tools.road.style.clone());
    tools.road_draft = Some(RoadDraft { settled: laid.points.clone(), points: laid.points, editing: Some(Box::new(editing)), held_in: Some(view).filter(|v| *v != egui::Id::NULL), kept, kept_in, ..RoadDraft::default() });
    if let Some(d) = &mut tools.road_draft {
        d.plan(doc, &tools.road);
    }
    tools.road_note = None;
    true
}

/// Let the path in hand go: one of the map stays as it is, and the tool has
/// its own settings back.
pub fn drop_draft(tools: &mut ToolState) {
    let Some(d) = tools.road_draft.take() else { return };
    done(tools, d.editing);
}

fn done(tools: &mut ToolState, editing: Option<Box<Editing>>) {
    match editing {
        Some(e) => {
            tools.road = e.before;
            if e.back && tools.tool == crate::tools::Tool::Road {
                tools.structure.selected = Some(e.id);
                tools.select(crate::tools::Tool::Selection);
            }
        }
        None => {
            tools.road.works.bridges.clear();
            tools.road.works.centres.clear();
            tools.road.works.heights.clear();
        }
    }
}

/// The path of the map in hand is there no more (undone, taken away), or was
/// laid otherwise since: let go, or taken up as it is now.
fn check(doc: &Document, tools: &mut ToolState) {
    let Some(d) = &tools.road_draft else { return };
    let Some(e) = &d.editing else { return };
    let laid = doc.dimension().structures.iter().find(|s| s.id == e.id).and_then(|s| s.laid.as_ref()).filter(|_| doc.generation == e.generation);
    match laid {
        None => drop_draft(tools),
        Some(l) if l.points != e.points || l.spec != e.spec => {
            let (id, view) = (e.id, d.held_in.unwrap_or(egui::Id::NULL));
            take_up(doc, tools, id, view);
        }
        _ => {}
    }
}

/// Each frame of the Path tool in view `id`: a point held in it follows the
/// pointer (at block `at`); Enter builds the path, Escape drops it, Delete
/// takes off the point last taken hold of.
pub fn follow(doc: &mut Document, tools: &mut ToolState, at: Option<(f32, f32)>, held: bool, ui: &Ui, id: egui::Id) -> Feedback {
    check(doc, tools);
    let draft = tools.road_draft.as_mut()?;
    if draft.pressed.is_some_and(|p| ui.input(|i| i.pointer.latest_pos()).is_some_and(|q| q.distance(p) > 3.0)) {
        draft.pressed = None;
    }
    if let Some(s) = draft.stretch
        && draft.held_in == Some(id)
    {
        if !held {
            draft.stretch = None;
        } else if let Some(at) = at {
            let far = (at.0 - s.middle.0) * s.aside.0 + (at.1 - s.middle.1) * s.aside.1;
            let from = s.from.unwrap_or(far);
            draft.stretch = Some(Stretch { from: Some(from), ..s });
            let width = (s.width + 2.0 * (far - from)).round().clamp(1.0, draft.widest.unwrap_or(WIDEST));
            if width != draft.width_at(s.point, tools.road.width) {
                draft.widen(Some(width));
            }
        }
        ui.ctx().request_repaint();
    }
    if let Some(k) = draft.grab
        && draft.held_in == Some(id)
    {
        if held && draft.pressed.is_some() {
            // Not moved yet: only picked.
        } else if held {
            if let (Some(at), true) = (at, k < draft.points.len()) {
                draft.points[k].at = (at.0 + draft.offset.0, at.1 + draft.offset.1);
            }
            ui.ctx().request_repaint();
        } else {
            draft.grab = None;
        }
    }
    // What changed, once it has stopped changing: a step to undo.
    let (now, down) = ui.input(|i| (i.time, i.pointer.any_down()));
    if draft.seen.1 != draft.points {
        draft.seen = (now, draft.points.clone());
    }
    if draft.settled != draft.points && !down {
        if now - draft.seen.0 >= SETTLED {
            draft.settle(doc.history.undo_count());
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(SETTLED));
        }
    }
    draft.plan(doc, &tools.road);
    // (Escape in a menu or the blocks to pick closes that alone.)
    if ui.ctx().egui_wants_keyboard_input() || ui.ctx().any_popup_open() || egui::Popup::is_any_open(ui.ctx()) {
        return None;
    }
    use crate::keymap::{Action, peek, take};
    let (enter, escape) = (ui.input(|i| i.key_pressed(egui::Key::Enter)), peek(ui.ctx(), Action::Cancel));
    if enter {
        build_soon(doc, tools)
    } else if escape {
        if draft.open.take().is_some() {
            return None;
        }
        let kept = draft.editing.is_some();
        drop_draft(tools);
        Some(if kept { tr!("Path left as it is") } else { tr!("Path dropped") }.into())
    } else if take(ui.ctx(), Action::Delete).is_some() {
        // (Taken: once a press, whichever of the views on screen sees it first.)
        let mut gone = draft.selected();
        // A path of the map with no point picked: the whole of it.
        if gone.is_empty()
            && let Some(id) = draft.editing.as_ref().map(|e| e.id)
        {
            return crate::path_pick::remove(doc, tools, id);
        }
        if gone.is_empty() {
            gone.push(draft.points.len().saturating_sub(1));
        }
        gone.into_iter().rev().for_each(|k| draft.remove(k));
        if draft.points.is_empty() {
            drop_draft(tools);
        } else {
            draft.plan(doc, &tools.road);
        }
        None
    } else {
        None
    }
}

/// The wheel in view `id`, the pointer at `p`: over a point of the path (or
/// one held) it bends it, rounder up, sharper down; with Alt, the way is
/// wider or narrower there, at the points picked with it too. Whether it
/// did, the view then left as it is. What a turn of the wheel does is settled as it
/// begins: a view zooming does not stop on a point that comes by.
pub fn wheel(doc: &Document, tools: &mut ToolState, p: Pos2, screen: Screen, width: f32, ui: &Ui, id: egui::Id) -> bool {
    let (scroll, zoom, now, keys) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.time, i.modifiers));
    if scroll == 0.0 && zoom == 1.0 {
        return false;
    }
    let slot = id.with("path wheel");
    // The point it is over, whether it widens it, and what it turned that
    // makes no whole block yet.
    let last: Option<(f64, Option<usize>, bool, f32)> = ui.data(|d| d.get_temp(slot));
    let last = last.filter(|l| now - l.0 < SETTLED);
    let (widens, turned) = last.map_or((keys.alt, 0.0), |l| (l.2, l.3));
    let on = match last {
        Some(l) => l.1,
        None if keys.any() && !keys.alt || keys.command || keys.shift || zoom != 1.0 => None,
        None => tools.road_draft.as_ref().and_then(|d| {
            d.grab.or(match d.hit(screen, width, p) {
                Some(RoadHit::Point(k)) => Some(k),
                _ => None,
            })
        }),
    };
    let turned = turned + scroll;
    let blocks = (turned / WIDTH_STEP).trunc();
    ui.data_mut(|d| d.insert_temp(slot, (now, on, widens, turned - blocks * WIDTH_STEP)));
    let (Some(k), Some(draft)) = (on, &mut tools.road_draft) else { return false };
    if !draft.selected().contains(&k) {
        draft.also.clear();
        draft.picked = Some(k);
    }
    if !widens {
        draft.bend(k, scroll * 0.004, tools.road.curve);
    } else if blocks != 0.0 {
        for k in draft.selected() {
            draft.points[k].width = Some((draft.width_at(k, tools.road.width) + blocks).round().clamp(1.0, draft.widest.unwrap_or(WIDEST)));
        }
    }
    // (Its turn is still going, however little of it is left.)
    draft.seen.0 = now;
    draft.plan(doc, &tools.road);
    ui.ctx().request_repaint();
    true
}

/// What Undo would undo of the path being laid out, if that is what comes
/// next: a change of the map made since (a style of its own) comes first.
pub fn undoes(tools: &ToolState, doc: &Document) -> Option<&'static str> {
    let d = tools.road_draft.as_ref().filter(|_| tools.tool == crate::tools::Tool::Road)?;
    let depth = doc.history.undo_count();
    (d.points != d.settled || d.past.last().is_some_and(|p| p.0 >= depth)).then_some(tr!("Change to the path being laid out"))
}

/// The same of Redo.
pub fn redoes(tools: &ToolState, doc: &Document) -> Option<&'static str> {
    let d = tools.road_draft.as_ref().filter(|_| tools.tool == crate::tools::Tool::Road)?;
    let depth = doc.history.undo_count();
    (d.points == d.settled && d.future.last().is_some_and(|p| p.0 <= depth || !doc.history.can_redo())).then_some(tr!("Change to the path being laid out"))
}

/// Undo the last change of the points being laid out: whether there was one.
/// The first of them undone, there is no path any more.
pub fn undo(tools: &mut ToolState, doc: &Document) -> bool {
    if undoes(tools, doc).is_none() {
        return false;
    }
    let Some(d) = &mut tools.road_draft else { return false };
    d.settle(doc.history.undo_count());
    if let Some((depth, points)) = d.past.pop() {
        d.future.push((depth, std::mem::replace(&mut d.points, points)));
    }
    d.changed();
    if d.points.is_empty() {
        drop_draft(tools);
    }
    true
}

/// Redo it.
pub fn redo(tools: &mut ToolState, doc: &Document) -> bool {
    if redoes(tools, doc).is_none() {
        return false;
    }
    let Some(d) = &mut tools.road_draft else { return false };
    if let Some((depth, points)) = d.future.pop() {
        d.past.push((depth, std::mem::replace(&mut d.points, points)));
    }
    d.changed();
    true
}

/// Build the path being laid out, once it is worked out as it is now: while
/// it is, the frames go on.
pub fn build_soon(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let long = |d: &RoadDraft| d.points.len() >= 2 && crate::path_pick::long(d.plan.length(), tools.road.width, tools.road.banks);
    let waits = tools.road_draft.as_ref().is_some_and(long) && tools.road.path_style().is_some();
    if !waits || tools.path_preview.has(doc, tools.road_draft.as_ref().map_or(0, |d| d.key(doc, &tools.road))) {
        return build(doc, tools);
    }
    if let Some(d) = &mut tools.road_draft {
        d.builds = Some(0);
    }
    None
}

/// Each frame: a path to be built as soon as it is worked out.
pub fn build_due(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let (settings, preview) = (&tools.road, &tools.path_preview);
    let d = tools.road_draft.as_mut()?;
    let idle = d.builds?;
    // (Nothing works it out: built here and now.)
    if preview.has(doc, d.key(doc, settings)) || idle > 2 {
        return build(doc, tools);
    }
    d.builds = Some(if preview.busy() { 0 } else { idle + 1 });
    None
}

/// Build the path being laid out (one undoable step).
pub fn build(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let mut draft = tools.road_draft.take()?;
    draft.plan(doc, &tools.road);
    if draft.points.len() < 2 || draft.plan.course.len() < 3 {
        tools.road_draft = Some(draft);
        let note = tr!("A path needs two points at least").to_owned();
        tools.road_note = Some(note.clone());
        return Some(note);
    }
    // Shown already as it is built: what is shown is put in the map.
    if tools.road.path_style().is_some()
        && let Some((worked, id)) = tools.path_preview.take(doc, draft.key(doc, &tools.road))
    {
        let label = if draft.editing.is_some() { tr!("Change path") } else { tr!("Path") };
        if doc.history.put(&mut doc.world, label, worked) {
            doc.mark_changed();
        }
        // The map keeps the styles its paths are built in.
        if let Some(step) = doc.history.last_id() {
            doc.history.begin(label, doc.dim);
            crate::path_styles::keep(doc, &tools.road);
            doc.commit();
            doc.history.join_last(step);
        }
        let mut note = if draft.editing.is_none() {
            tr!("Built a path of {length:.0} blocks", length = draft.plan.length())
        } else if id == 0 {
            tr!("The path is no longer there").to_owned()
        } else {
            tr!("Path changed · {length:.0} blocks", length = draft.plan.length())
        };
        if draft.editing.is_none() && draft.plan.bridged() > 0.0 {
            note += &tr!(" · {bridged:.0} on bridges", bridged = draft.plan.bridged());
        }
        done(tools, draft.editing.take());
        tools.road_note = Some(note.clone());
        return Some(note);
    }
    let cat = crate::true_color::catalogue();
    if let Some(spec) = draft.spec(&tools.road, cat.as_deref()) {
        if let Some(id) = draft.editing.as_ref().map(|e| e.id) {
            doc.history.begin(tr!("Change path"), doc.dim);
            crate::path_styles::keep(doc, &tools.road);
            let dim = doc.dim;
            let report = with(cat.as_deref(), |w| massif_core::path::object::update(&mut doc.history, &mut doc.world, dim, id, &draft.points, &spec, w));
            doc.commit();
            done(tools, draft.editing.take());
            let note = if report.id == 0 { tr!("The path is no longer there").to_owned() } else { tr!("Path changed · {length:.0} blocks", length = draft.plan.length()) };
            tools.road_note = Some(note.clone());
            return Some(note);
        }
        let plan = massif_core::path::plan_path(&doc.world, doc.dim, &draft.points, &spec);
        doc.history.begin(tr!("Path"), doc.dim);
        // The map keeps the styles its paths are built in.
        crate::path_styles::keep(doc, &tools.road);
        let report = lay(&mut doc.history, &mut doc.world, doc.dim, &plan, &spec, cat.as_deref());
        doc.commit();
        done(tools, None);
        let mut note = tr!("Built a path of {length:.0} blocks", length = plan.road.length());
        if report.deck > 0 {
            note += &tr!(" · {bridged:.0} on bridges", bridged = plan.road.bridged());
        }
        tools.road_note = Some(note.clone());
        return Some(note);
    }
    let (spec, surface) = tools.road.resolve(&mut doc.world.registry);
    let noise = matches!(tools.road.surface, RoadSurface::Noise).then(|| tools.pattern.sampler(&doc.world.registry)).flatten();
    let paint = |x: i32, z: i32| match &noise {
        Some(n) => n.terrain(x, z),
        None => surface,
    };
    let filter = tools.filter.clone();
    doc.history.begin(tr!("Path"), doc.dim);
    let report = massif_core::road::build_road(&mut doc.history, &mut doc.world, doc.dim, &draft.plan, &spec, &paint, Some(&filter));
    doc.commit();
    let mut note = tr!("Built a path of {length:.0} blocks · {cut:.0} blocks cut, {fill:.0} filled", length = draft.plan.length(), cut = report.cut, fill = report.fill);
    if report.deck > 0 {
        note += &tr!(" · {bridged:.0} on bridges", bridged = draft.plan.bridged());
    }
    tools.road_note = Some(note.clone());
    Some(note)
}

/// Lay a path worked out: what Build does and what the preview shows.
pub fn lay(history: &mut massif_core::history::History, world: &mut massif_core::World, dim: usize, plan: &PathPlan, spec: &PathSpec, cat: Option<&massif_assets::Catalogue>) -> massif_core::path::PathReport {
    massif_core::path::build_path(history, world, dim, plan, spec, &|b| has_block(cat, b), &|s| crate::structure_tool::colors_of(s, cat))
}

/// What laying a path asks of the app.
pub fn with<R>(cat: Option<&massif_assets::Catalogue>, f: impl FnOnce(&massif_core::path::object::With) -> R) -> R {
    f(&massif_core::path::object::With { exists: &|b| has_block(cat, b), dress: &|s| crate::structure_tool::colors_of(s, cat) })
}

/// What a click would do, the pointer over `hit` (`None`: free land).
fn says(draft: &RoadDraft, settings: &RoadSettings, hit: Option<RoadHit>, other: bool) -> Option<&'static str> {
    use crate::path_works::What;
    Some(match hit {
        Some(RoadHit::Point(_)) => tr!("Drag: move this point · Scroll: bend the path here · Right-click: take the point off"),
        Some(RoadHit::Edge(..)) => tr!("Drag: make the path wider or narrower here"),
        Some(RoadHit::Work(k)) => match draft.works.get(k)?.what {
            What::Bridge(_) => tr!("Click: choose the kind of this bridge"),
            What::Crossing(_) => tr!("Click: choose what stands at this crossing"),
        },
        Some(RoadHit::Course(_)) => tr!("Drag: pull the path to curve it here"),
        None if draft.editing.is_none() => tr!("Click: the path goes on to here"),
        None if draft.end().is_some() => tr!("Click: the path goes on to here from the end picked"),
        None if draft.untouched(settings) && other => tr!("Click: change this path instead"),
        None if draft.untouched(settings) => tr!("Click: let go of the path · Click one of its ends to make it longer"),
        None => tr!("Enter: update the path · Esc: leave it as it was"),
    })
}

/// Draw the path being laid out, its handles and its bar; before a first
/// point, a hint. `scale`: points a block on the screen (`None` in 3D, where
/// it changes over the view); `hover`: the pointer, when it is over the view.
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, painter: &egui::Painter, canvas: Rect, id: egui::Id, screen: Screen, scale: Option<f32>, hover: Option<Pos2>, doc: &mut Document, tools: &mut ToolState, feedback: &mut Option<String>) {
    let other = hover.filter(|_| tools.road_draft.as_ref().is_none_or(|d| d.untouched(&tools.road) && !d.held())).and_then(|p| crate::path_pick::hit(doc, screen, p));
    if let Some(s) = other.and_then(|id| doc.dimension().structures.iter().find(|s| s.id == id)) {
        crate::path_pick::outline(painter, screen, s, (0.0, 0.0), Line::new(2.0, theme::accent().gamma_multiply(0.8)));
    }
    let Some(draft) = &tools.road_draft else {
        if other.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        hint(painter, canvas, if other.is_some() { tr!("Click: change this path · Shift + click: start another from here") } else { tr!("Click where the path starts") });
        return;
    };
    let settings = &tools.road;
    let width = settings.width.max(1.0) * scale.unwrap_or(0.0);
    let plan = &draft.plan;
    let n = plan.course.len();
    // Its blocks are drawn by the view itself: a line over them says where
    // to take hold of it. A painted road, or blocks not worked out yet, as a
    // ribbon.
    let shown = settings.path_style().is_some() && tools.path_preview.shows();
    if n >= 2 {
        // Points a pixel and a half apart at least, each with whether it is
        // on a bridge; in runs, broken where the eyes do not see it.
        let mut runs: Vec<Vec<(Pos2, bool, f32)>> = vec![Vec::new()];
        for (k, (&c, &y)) in plan.course.iter().zip(&plan.profile).enumerate() {
            let Some(p) = screen(c, y) else {
                runs.push(Vec::new());
                continue;
            };
            let run = runs.last_mut().expect("a run");
            if k + 1 == n || run.last().is_none_or(|q| q.0.distance(p) >= 1.5) {
                run.push((p, plan.bridge.get(k).copied().unwrap_or(false), plan.half(k, settings.width) * scale.unwrap_or(0.0)));
            }
        }
        for pts in runs.iter().filter(|r| r.len() >= 2) {
            let all: Vec<Pos2> = pts.iter().map(|p| p.0).collect();
            if shown || scale.is_none() {
                painter.add(egui::Shape::line(all.clone(), Line::new(3.5, Color32::from_black_alpha(90))));
                painter.add(egui::Shape::line(all, Line::new(1.5, Color32::from_white_alpha(220))));
                continue;
            }
            let road = Color32::from_rgb(226, 210, 168);
            let deck = Color32::from_rgb(176, 124, 70);
            if !plan.widths.is_empty() {
                // As wide as it is at each point.
                let line: Vec<(Pos2, f32)> = pts.iter().map(|p| (p.0, p.2.max(1.25))).collect();
                painter.add(ribbon(&line, settings.banks * scale.unwrap_or(0.0), Color32::from_white_alpha(26)));
                painter.add(ribbon(&line, 1.0, Color32::from_black_alpha(150)));
                painter.add(ribbon(&line, 0.0, road.gamma_multiply(0.92)));
                for over in pts.chunk_by(|a, b| a.1 == b.1).filter(|r| r[0].1 && r.len() >= 2) {
                    painter.add(ribbon(&over.iter().map(|p| (p.0, p.2.max(1.25))).collect::<Vec<_>>(), 0.0, deck));
                }
                continue;
            }
            let banks = width + 2.0 * settings.banks * scale.unwrap_or(0.0);
            painter.add(egui::Shape::line(all.clone(), Line::new(banks, Color32::from_white_alpha(26))));
            painter.add(egui::Shape::line(all.clone(), Line::new(width.max(2.5) + 2.0, Color32::from_black_alpha(150))));
            painter.add(egui::Shape::line(all, Line::new(width.max(2.5), road.gamma_multiply(0.92))));
            // Bridges over it, in the colour of their deck.
            let mut run: Vec<Pos2> = Vec::new();
            for (k, &(p, on, _)) in pts.iter().enumerate() {
                if on {
                    run.push(p);
                }
                if (!on || k + 1 == pts.len()) && run.len() >= 2 {
                    painter.add(egui::Shape::line(std::mem::take(&mut run), Line::new(width.max(2.5), deck)));
                } else if !on {
                    run.clear();
                }
            }
        }
    }
    let hit = match (draft.held(), hover) {
        (false, Some(p)) => draft.hit(screen, width, p),
        _ => None,
    };
    let accent = theme::accent();
    // The handles of its edges, at the points picked: a grip along the way,
    // on a line from its middle.
    for k in draft.selected() {
        for right in [false, true] {
            let (Some(p), Some(o)) = (draft.edge(screen, k, right), draft.edge(screen, k, !right)) else { continue };
            let lit = hit == Some(RoadHit::Edge(k, right)) || draft.stretch.is_some_and(|s| s.point == k && s.right == right);
            let along = (p - o).normalized().rot90() * if lit { 9.0 } else { 7.0 };
            painter.line_segment([o + (p - o) * 0.5, p], Line::new(1.5, accent.gamma_multiply(0.8)));
            painter.line_segment([p - along, p + along], Line::new(8.0, Color32::from_black_alpha(110)));
            painter.line_segment([p - along, p + along], Line::new(if lit { 6.0 } else { 5.0 }, if lit { accent } else { Color32::WHITE }));
        }
    }
    for k in 0..draft.points.len() {
        let (at, y) = draft.spot(k);
        let Some(p) = screen(at, y) else { continue };
        let lit = hit == Some(RoadHit::Point(k)) || draft.grab == Some(k);
        let grow = if lit { 2.0 } else { 0.0 };
        painter.circle_filled(p + vec2(0.0, 1.0), 8.0 + grow, Color32::from_black_alpha(70));
        if draft.picked == Some(k) || draft.also.contains(&k) {
            painter.circle(p, 6.0 + grow, accent, Line::new(2.0, Color32::WHITE));
        } else {
            painter.circle(p, 5.0 + grow, Color32::WHITE, Line::new(2.0, accent));
        }
    }
    for (k, w) in draft.works.iter().enumerate() {
        crate::path_works::draw_handle(painter, w, screen, hit == Some(RoadHit::Work(k)) || draft.open.is_some_and(|o| o.at == w.at && o.what.same(&w.what)));
    }
    // Where a pull would take hold of it.
    if let Some(RoadHit::Course(i)) = hit
        && let Some(p) = screen(plan.course[i], plan.profile[i])
    {
        painter.circle(p, 4.0, Color32::from_white_alpha(150), Line::new(1.5, accent));
    }
    // How wide it is where it is being made wider, beside the pointer.
    let edge = draft.stretch.map(|s| (s.point, s.right)).or(match hit {
        Some(RoadHit::Edge(k, right)) => Some((k, right)),
        _ => None,
    });
    let wide = edge.map(|e| e.0).or(match hit {
        Some(RoadHit::Point(k)) if ui.input(|i| i.modifiers.alt) => Some(k),
        _ => None,
    });
    if let (Some(k), Some(p)) = (wide, hover.or(edge.and_then(|(k, right)| draft.edge(screen, k, right)))) {
        let blocks = draft.width_at(k, settings.width);
        let text = trn!("{n} block", "{n} blocks", n = blocks.round() as usize);
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.5), Color32::from_gray(235));
        let mut back = Rect::from_min_size(p + vec2(16.0, -30.0), galley.size() + vec2(16.0, 8.0));
        back = back.translate(vec2((canvas.right() - 6.0 - back.right()).min(0.0), (canvas.top() + 6.0 - back.top()).max(0.0)));
        painter.rect(back, theme::TILE_RADIUS, Color32::from_rgba_unmultiplied(20, 22, 27, 235), Line::new(1.0, Color32::from_white_alpha(18)), StrokeKind::Inside);
        painter.galley(back.min + vec2(8.0, 4.0), galley, Color32::from_gray(235));
    }
    if hover.is_some() {
        let across = edge.and_then(|(k, right)| Some(draft.edge(screen, k, right)? - draft.edge(screen, k, !right)?));
        ui.ctx().set_cursor_icon(match (draft.grab, hit, across) {
            (_, _, Some(d)) => {
                let (x, y) = (d.x.abs(), d.y.abs());
                if x > 2.4 * y {
                    CursorIcon::ResizeHorizontal
                } else if y > 2.4 * x {
                    CursorIcon::ResizeVertical
                } else if (d.x > 0.0) == (d.y > 0.0) {
                    CursorIcon::ResizeNwSe
                } else {
                    CursorIcon::ResizeNeSw
                }
            }
            (Some(_), _, _) => CursorIcon::Grabbing,
            (None, Some(RoadHit::Work(_)), _) => CursorIcon::PointingHand,
            (None, Some(_), _) => CursorIcon::Grab,
            (None, None, _) => CursorIcon::Crosshair,
        });
    }
    // One bar, in the view it was last laid out in.
    if draft.held_in.is_some_and(|v| v != id) {
        return;
    }
    let editing = draft.editing.is_some();
    let ready = draft.points.len() >= 2 && !draft.untouched(settings);
    let mut summary = draft.summary();
    if draft.builds.is_some() {
        summary += tr!(" · building…");
    } else if tools.path_preview.slow() {
        summary += tr!(" · working it out…");
    }
    let (done, bar) = draft_bar_at(ui, painter, canvas, id, &summary, if editing { tr!("Update path") } else { tr!("Build path") }, ready);
    if hover.is_some()
        && !draft.held()
        && draft.open.is_none()
        && let Some(text) = says(draft, settings, hit, other.is_some())
    {
        hint(painter, canvas.with_max_y(bar.min.y + 2.0), text);
    }
    match done {
        Some(true) => *feedback = build_soon(doc, tools),
        Some(false) => {
            drop_draft(tools);
            *feedback = Some(if editing { tr!("Path left as it is") } else { tr!("Path dropped") }.into());
        }
        None => {}
    }
    if let Some(w) = tools.road_draft.as_ref().and_then(|d| d.open) {
        // (Over the bar where the view is high enough for both.)
        let over = canvas.with_max_y(bar.min.y);
        crate::path_works::choices_at(ui, id, if over.height() > 300.0 { over } else { canvas }, w, screen, tools);
    }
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

/// A hint at the foot of the map.
pub(crate) fn hint(painter: &egui::Painter, canvas: Rect, text: &str) {
    let at = canvas.center_bottom() - vec2(0.0, 22.0);
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.5), Color32::from_gray(235));
    let back = Rect::from_center_size(at, galley.size() + vec2(24.0, 12.0));
    painter.rect_filled(back.translate(vec2(0.0, 2.0)), theme::TILE_RADIUS, Color32::from_black_alpha(60));
    painter.rect(back, theme::TILE_RADIUS, Color32::from_rgba_unmultiplied(20, 22, 27, 235), Line::new(1.0, Color32::from_white_alpha(18)), StrokeKind::Inside);
    painter.galley(back.min + vec2(12.0, 6.0), galley, Color32::from_gray(235));
}

/// The bar over a draft laid out on the map (a road, a curve): what it
/// gives, its button `go` (Enter) and Cancel (Escape). `Some(true)`: go;
/// `Some(false)`: drop it.
pub(crate) fn draft_bar(ui: &mut Ui, painter: &egui::Painter, canvas: Rect, id: egui::Id, summary: &str, go: &str, ready: bool) -> Option<bool> {
    draft_bar_at(ui, painter, canvas, id, summary, go, ready).0
}

/// What stands at the foot of a view (its camera's controls, its line of
/// figures), told each frame so that a draft's bar keeps clear of it.
pub(crate) fn at_foot(ctx: &egui::Context, canvas: Rect, what: Vec<Rect>) {
    ctx.data_mut(|d| {
        // (A narrow view's bar may be laid out over its last line.)
        d.insert_temp(foot_id(canvas.with_max_y(canvas.max.y - 46.0)), what.clone());
        d.insert_temp(foot_id(canvas), what);
    });
}

fn foot_id(canvas: Rect) -> egui::Id {
    egui::Id::unique(("at the foot of a view", canvas.max.x.round() as i32, canvas.max.y.round() as i32))
}

/// Where a bar `size` large goes in `canvas`: in the middle of its foot, or
/// over what stands there where it would come within a few points of it.
fn bar_place(canvas: Rect, size: egui::Vec2, foot: &[Rect]) -> Rect {
    let mut bar = Rect::from_center_size(canvas.center_bottom() - vec2(0.0, 10.0 + size.y / 2.0), size);
    // From the lowest up, each once.
    let mut foot: Vec<Rect> = foot.to_vec();
    foot.sort_by(|a, b| b.max.y.total_cmp(&a.max.y));
    for r in foot {
        if bar.expand(8.0).intersects(r) {
            bar = bar.translate(vec2(0.0, r.min.y - 8.0 - bar.max.y));
        }
    }
    bar
}

/// The same, with the place it takes.
pub(crate) fn draft_bar_at(ui: &mut Ui, painter: &egui::Painter, canvas: Rect, id: egui::Id, summary: &str, go: &str, ready: bool) -> (Option<bool>, Rect) {
    let font = FontId::proportional(12.5);
    let mut text = painter.layout_no_wrap(summary.to_owned(), font.clone(), Color32::from_gray(225));
    let go = painter.layout_no_wrap(go.to_owned(), font.clone(), Color32::WHITE);
    let enter = painter.layout_no_wrap("⏎".to_owned(), FontId::proportional(11.0), Color32::from_white_alpha(170));
    let cancel = painter.layout_no_wrap(tr!("Cancel").to_owned(), font, Color32::from_gray(210));
    let esc = painter.layout_no_wrap("esc".to_owned(), FontId::proportional(10.5), Color32::from_gray(130));
    let (pad, gap, h) = (12.0, 8.0, 28.0);
    let go_w = go.size().x + enter.size().x + 26.0;
    let cancel_w = cancel.size().x + esc.size().x + 24.0;
    let wide = |text: &egui::Galley| pad + text.size().x + 16.0 + go_w + gap + cancel_w + 6.0;
    // A narrow view keeps the buttons.
    if wide(&text) > canvas.width() - 16.0 {
        text = painter.layout_no_wrap(String::new(), FontId::proportional(12.5), Color32::from_gray(225));
    }
    let foot = ui.ctx().data(|d| d.get_temp::<Vec<Rect>>(foot_id(canvas))).unwrap_or_default();
    let bar = bar_place(canvas, vec2(wide(&text), h + 12.0), &foot);
    painter.rect_filled(bar.translate(vec2(0.0, 3.0)).expand(1.0), theme::CARD_RADIUS, Color32::from_black_alpha(70));
    painter.rect(bar, theme::CARD_RADIUS, Color32::from_rgba_unmultiplied(19, 21, 26, 242), Line::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
    let mid = bar.center().y;
    painter.galley(pos2(bar.min.x + pad, mid - text.size().y / 2.0), text.clone(), Color32::from_gray(225));
    let go_rect = Rect::from_min_size(pos2(bar.min.x + pad + text.size().x + 16.0, mid - h / 2.0), vec2(go_w, h));
    let cancel_rect = Rect::from_min_size(pos2(go_rect.max.x + gap, mid - h / 2.0), vec2(cancel_w, h));
    // The bar takes the pointer, under its buttons too: a click or a drag
    // begun on it never reaches the map.
    ui.interact(bar, id.with("road bar"), Sense::click_and_drag());
    let go_hit = ui.interact(go_rect, id.with("build road"), if ready { Sense::click() } else { Sense::hover() });
    let cancel_hit = ui.interact(cancel_rect, id.with("drop road"), Sense::click());
    let accent = theme::accent();
    let fill = match (ready, go_hit.hovered()) {
        (false, _) => accent.gamma_multiply(0.4),
        (true, true) => theme::mix(accent, Color32::WHITE, 0.15),
        (true, false) => accent,
    };
    painter.rect_filled(go_rect, theme::TILE_RADIUS, fill);
    painter.galley(pos2(go_rect.min.x + 12.0, mid - go.size().y / 2.0), go, Color32::WHITE);
    painter.galley(pos2(go_rect.max.x - 12.0 - enter.size().x, mid - enter.size().y / 2.0), enter, Color32::from_white_alpha(170));
    if cancel_hit.hovered() {
        painter.rect_filled(cancel_rect, theme::TILE_RADIUS, Color32::from_white_alpha(16));
    }
    painter.galley(pos2(cancel_rect.min.x + 10.0, mid - cancel.size().y / 2.0), cancel, Color32::from_gray(210));
    painter.galley(pos2(cancel_rect.max.x - 10.0 - esc.size().x, mid - esc.size().y / 2.0 + 0.5), esc, Color32::from_gray(130));
    if (ready && go_hit.hovered()) || cancel_hit.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let done = if go_hit.clicked() {
        Some(true)
    } else if cancel_hit.clicked() {
        Some(false)
    } else {
        None
    };
    (done, bar)
}

/// The choices of Tool Settings: how natural the edges are.
const EDGES: [f32; 3] = [0.0, 0.35, 0.75];

/// One of `values`, the nearest to `now` raised, as a segmented control
/// under its name.
fn choice(ui: &mut Ui, name: &str, labels: &[&str], values: &[f32], now: f32) -> Option<usize> {
    let near = (0..values.len()).min_by(|&a, &b| (values[a] - now).abs().total_cmp(&(values[b] - now).abs()));
    let on: Vec<bool> = (0..values.len()).map(|k| Some(k) == near).collect();
    ui.add_space(6.0);
    ui.label(egui::RichText::new(name).size(12.0).color(Palette::of(ui).weak));
    crate::widgets::button_group(ui, name, labels, &on)
}

/// How many blocks a style's picture shows, across and down.
pub const PICTURE: (usize, usize) = (8, 6);

/// The blocks of a stretch of `style` seen from above, for its picture, a
/// row after the other.
fn picture(style: &Style, cat: Option<&massif_assets::Catalogue>) -> Vec<String> {
    use massif_core::path::style::{Mix, Pattern};
    let style = style.resolved(&|b| has_block(cat, b));
    let (w, h) = PICTURE;
    let from = |mix: &Mix, at: usize| -> String {
        let total: usize = mix.iter().map(|m| m.1 as usize).sum();
        let mut k = at * 7 % total.max(1);
        for (b, n) in mix {
            if k < *n as usize {
                return b.clone();
            }
            k -= *n as usize;
        }
        String::new()
    };
    let shift = [0, 0, 0, 1, 1, 1, 0, 0];
    let ground = match if style.base.is_empty() { style.id.as_str() } else { style.base.as_str() } {
        "desert" => "minecraft:sand",
        "snow" => "minecraft:snow_block",
        _ => "minecraft:grass_block",
    };
    let mut out = vec![ground.to_owned(); w * h];
    for (x, &down) in shift.iter().enumerate() {
        for v in 0..4 {
            let rim = v == 0 || v == 3;
            let b = if let Some(b) = style.border.as_ref().filter(|_| rim) {
                from(&b.blocks, x + v)
            } else {
                match style.pattern {
                    Pattern::Stepping if x % 3 < 2 && !rim => from(&style.surface, x / 3),
                    Pattern::Stepping => from(&style.sides, x + v),
                    Pattern::Tiles if v == 1 && !style.middle.is_empty() => style.middle[0].0.clone(),
                    Pattern::Tiles => style.surface.get((x / 2) % style.surface.len().max(1)).map(|b| b.0.clone()).unwrap_or_default(),
                    Pattern::Boards => from(&style.surface, x),
                    _ if rim && style.edges > 0.3 && (x * 5 + v) % 7 == 0 => String::new(),
                    _ if rim && !style.sides.is_empty() => from(&style.sides, x / 2 + v),
                    _ => from(&style.surface, x / 2 + v * 3),
                }
            };
            if !b.is_empty() {
                out[(v + down) * w + x] = b;
            }
        }
    }
    out
}

/// The blocks of the picture of a style (`None`: [`PAINTED`], the noise of a
/// terrain on grass).
fn pictured(style: Option<&Style>, cat: Option<&massif_assets::Catalogue>) -> Vec<String> {
    match style {
        Some(s) => picture(s, cat),
        None => (0..PICTURE.0 * PICTURE.1).map(|i| if (PICTURE.0..PICTURE.0 * 5).contains(&i) { ["minecraft:dirt_path", "minecraft:coarse_dirt", "minecraft:dirt"][(i * 7 + i / 8) % 3] } else { "minecraft:grass_block" }.to_owned()).collect(),
    }
}

/// Draw the picture of a style in `rect`, its corners rounded by `round`.
pub fn paint_picture(ui: &Ui, rect: Rect, round: u8, style: Option<&Style>, blocks: &mut crate::blocks::BlockLibrary) {
    let cat = blocks.catalogue.clone();
    let cell = vec2(rect.width() / PICTURE.0 as f32, rect.height() / PICTURE.1 as f32);
    for (i, state) in pictured(style, cat.as_deref()).iter().enumerate() {
        let (x, y) = (i % PICTURE.0, i / PICTURE.0);
        let at = Rect::from_min_size(rect.min + vec2(x as f32 * cell.x, y as f32 * cell.y), cell);
        let corner = |a: bool, b: bool| if a && b { round } else { 0 };
        let (l, r, t, b) = (x == 0, x + 1 == PICTURE.0, y == 0, y + 1 == PICTURE.1);
        let corners = egui::CornerRadius { nw: corner(l, t), ne: corner(r, t), sw: corner(l, b), se: corner(r, b) };
        let block = cat.as_ref().and_then(|c| c.block(state.split('[').next().unwrap_or(state))).cloned();
        let shape = match block.and_then(|b| blocks.top(ui.ctx(), &b)) {
            Some(t) => egui::epaint::RectShape::filled(at, corners, Color32::WHITE).with_texture(t, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))),
            None => egui::epaint::RectShape::filled(at, corners, theme::rgb(massif_core::objects::guess_color(state))),
        };
        ui.painter().add(shape);
    }
}

/// The Path tool's part of Tool Settings.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut crate::blocks::BlockLibrary) {
    use crate::panels::{hint, section};
    use crate::widgets::{Field, button_group, checkbox, combo, row, well};
    let pal = Palette::of(ui);
    crate::path_styles::settings(ui, tools, doc, blocks);
    let r = &mut tools.road;
    let painted = r.path_style().is_none();
    let shape = (r.width, r.edges);
    ui.add_space(8.0);
    let field = |ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str| {
        ui.add(Field::new(v, range).suffix(unit).max_decimals(0).width((ui.available_width() * 0.55).min(120.0)));
    };
    well(ui, |ui| {
        row(ui, tr!("Width"), |ui| field(ui, &mut r.width, 1.0..=WIDEST, tr!(" blocks")));
        row(ui, tr!("Banks"), |ui| field(ui, &mut r.banks, 0.0..=64.0, tr!(" blocks")));
        row(ui, tr!("Steepest slope"), |ui| field(ui, &mut r.slope, 1.0..=100.0, "%"));
        if painted {
            row(ui, tr!("Surface"), |ui| {
                let shown = match &r.surface {
                    RoadSurface::Keep => tr!("As it is").to_owned(),
                    RoadSurface::Noise => tr!("Paint tool's noise").to_owned(),
                    RoadSurface::Terrain(name) => name.clone(),
                };
                combo("road surface").selected_text(shown).width((ui.available_width() * 0.55).min(150.0)).truncate().show_ui(ui, |ui| {
                    let mut pick = |ui: &mut Ui, s: RoadSurface, label: &str| {
                        if ui.selectable_label(r.surface == s, label).clicked() {
                            r.surface = s;
                        }
                    };
                    for name in SURFACES {
                        pick(ui, RoadSurface::Terrain(name.into()), name);
                    }
                    pick(ui, RoadSurface::Noise, tr!("Paint tool's noise"));
                    pick(ui, RoadSurface::Keep, tr!("As it is"));
                    ui.separator();
                    for t in &doc.world.registry.terrains {
                        if !SURFACES.contains(&t.name.as_str()) {
                            pick(ui, RoadSurface::Terrain(t.name.clone()), &t.name);
                        }
                    }
                });
            });
        }
    });
    // The points picked on the map or in 3D: their own width, under the
    // path's, and their bend.
    let (curve, path) = (r.curve, r.width);
    if let Some(draft) = &mut tools.road_draft {
        let chosen = draft.selected();
        if let Some(k) = draft.picked.filter(|k| chosen.contains(k)) {
            let count = draft.points.len();
            let name = match chosen.len() {
                1 => tr!("Point {n} of {count}", n = k + 1, count),
                n => tr!("{n} points of {count}", n, count),
            };
            ui.add_space(8.0);
            ui.label(egui::RichText::new(name).size(12.0).color(pal.weak));
            well(ui, |ui| {
                row(ui, tr!("Width"), |ui| {
                    let was = draft.width_at(k, path);
                    let mut v = was;
                    field(ui, &mut v, 1.0..=WIDEST, tr!(" blocks"));
                    if v != was {
                        draft.widen(Some(v));
                    }
                });
                row(ui, tr!("Bend of the point"), |ui| {
                    let was = draft.points[k].bend.unwrap_or(curve.bend()) * 100.0;
                    let mut v = was;
                    field(ui, &mut v, 0.0..=100.0, "%");
                    if v != was {
                        chosen.iter().for_each(|&k| draft.points[k].bend = Some(v / 100.0));
                    }
                });
            });
            if chosen.iter().any(|&k| draft.points[k].width.is_some()) {
                ui.add_space(4.0);
                if crate::widgets::button(ui, tr!("As wide as the path")).clicked() {
                    draft.widen(None);
                }
            }
        }
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new(tr!("Curves")).size(12.0).color(pal.weak));
    let kinds = [CurveKind::Smooth, CurveKind::Straight, CurveKind::RightAngles];
    if let Some(k) = button_group(ui, "path curves", &[tr!("Curved"), tr!("Straight"), tr!("Angled")], &kinds.map(|k| k == r.curve)) {
        r.curve = kinds[k];
    }
    if !painted {
        if let Some(k) = choice(ui, tr!("Edges"), &[tr!("Clean"), tr!("Worn"), tr!("Natural")], &EDGES, r.edges) {
            r.edges = EDGES[k];
        }
        ui.add_space(8.0);
        well(ui, |ui| {
            let much = |ui: &mut Ui, v: &mut f32| {
                let mut now = (*v * 100.0).round() as i32;
                if ui.add(Field::new(&mut now, 0..=100).suffix(" %")).changed() {
                    *v = now as f32 / 100.0;
                }
            };
            row(ui, tr!("Decoration"), |ui| much(ui, &mut r.decoration));
            row(ui, tr!("Lights"), |ui| much(ui, &mut r.lights));
        });
    }
    ui.add_space(8.0);
    checkbox(ui, &mut r.bridges, if painted { tr!("Bridges over water") } else { tr!("Bridges over water and ravines") });
    if painted {
        if r.bridges {
            ui.add_space(4.0);
            well(ui, |ui| {
                row(ui, tr!("Deck"), |ui| {
                    combo("bridge deck").selected_text(r.deck.clone()).width((ui.available_width() * 0.55).min(150.0)).truncate().show_ui(ui, |ui| {
                        for d in DECKS {
                            if ui.selectable_label(r.deck == d, d).clicked() {
                                r.deck = d.into();
                            }
                        }
                    });
                });
            });
            hint(ui, tr!("A deck a block over the water, on a level of its own (Bridges); the water stays under it."));
        } else {
            hint(ui, tr!("Over water, the road is built up a block over it."));
        }
        if tools.filter.is_active() {
            hint(ui, tr!("The brush filters choose where its surface is painted."));
        }
    } else {
        crate::path_works::settings(ui, r);
        checkbox(ui, &mut r.avoid_trees, tr!("Avoid trees")).on_hover_text(tr!("The path goes round the trees in its way. Off, those on it are cleared."));
        ui.add_space(6.0);
        if crate::widgets::button(ui, theme::with_icon(Icon::Dices, tr!("Shuffle"))).on_hover_text(tr!("Its blocks and what stands beside it, drawn anew")).clicked() {
            r.seed = r.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        }
    }
    if (tools.road.width, tools.road.edges) != shape {
        crate::path_styles::shaped(tools);
    }
    if doc.selection().is_some() {
        hint(ui, tr!("It changes only what is selected."));
    }

    section(ui, Icon::Signpost, tr!("Path"));
    if let Some(draft) = &mut tools.road_draft {
        draft.plan(doc, &tools.road);
    }
    match &mut tools.road_draft {
        None => hint(ui, tr!("Click where the path starts, then where it goes, on the map or in a 3D view. Click a path already built to change it.")),
        Some(draft) => {
            ui.label(egui::RichText::new(draft.summary()).strong().color(pal.text));
            hint(ui, tr!("Drag a point to move it, scroll over it to bend it rounder or sharper, with Alt to make the path wider or narrower there · Shift + click picks several · pull the path anywhere to curve it · right-click or Delete: take a point off."));
            let ready = draft.points.len() >= 2 && !draft.untouched(&tools.road);
            let editing = draft.editing.as_ref().map(|e| e.id);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(ready, egui::Button::new(theme::with_icon(Icon::Signpost, if editing.is_some() { tr!("Update path") } else { tr!("Build path") }))).on_hover_text(tr!("Enter")).clicked() {
                    crate::path_draft::build(doc, tools);
                }
                match editing {
                    Some(id) => {
                        if crate::widgets::button(ui, tr!("Cancel")).on_hover_text(tr!("Esc")).clicked() {
                            drop_draft(tools);
                        }
                        if crate::widgets::button(ui, theme::with_icon(Icon::Copy, tr!("Duplicate path"))).on_hover_text(tr!("Another like it beside it, in hand to be changed")).clicked() {
                            crate::path_pick::duplicate(doc, tools, id);
                        }
                        if crate::widgets::button(ui, theme::with_icon(Icon::Trash2, tr!("Remove path"))).on_hover_text(tr!("The land, the water, the trees and the plants are as before it")).clicked() {
                            crate::path_pick::remove(doc, tools, id);
                        }
                    }
                    None => {
                        if crate::widgets::button(ui, tr!("Clear points")).on_hover_text(tr!("Esc")).clicked() {
                            drop_draft(tools);
                        }
                    }
                }
            });
        }
    }
    if let Some(note) = &tools.road_note {
        hint(ui, note);
    }
    if tools.road_draft.is_none() && doc.history.undo_label() == Some(tr!("Path")) && crate::widgets::button(ui, theme::with_icon(Icon::Undo2, tr!("Undo last path"))).clicked() {
        doc.undo();
        tools.road_note = None;
    }
}

#[cfg(test)]
mod foot_tests {
    use super::*;

    /// A draft's bar never touches what stands at the foot of its view,
    /// whatever the width of the view and of the bar.
    #[test]
    fn a_bar_keeps_clear_of_the_foot_of_its_view() {
        for w in (200..2400).step_by(7) {
            let canvas = Rect::from_min_size(pos2(40.0, 60.0), vec2(w as f32, 700.0));
            let pill = Rect::from_min_size(canvas.right_bottom() - vec2(300.0, 40.0), vec2(290.0, 30.0));
            for (note, high) in [(180.0, 24.0), (420.0, 24.0), (420.0, 62.0)] {
                let note = Rect::from_min_size(canvas.left_bottom() + vec2(6.0, -high), vec2(note, 18.0));
                for size in [vec2(200.0, 40.0), vec2(434.0, 40.0)] {
                    let bar = bar_place(canvas, size, &[pill, note]);
                    assert!(!bar.expand(7.0).intersects(pill) && !bar.expand(7.0).intersects(note), "{w} wide: {bar:?}, {pill:?}, {note:?}");
                    assert!(bar.max.y <= canvas.max.y && bar.min.y > canvas.max.y - 130.0);
                }
            }
        }
    }
}
