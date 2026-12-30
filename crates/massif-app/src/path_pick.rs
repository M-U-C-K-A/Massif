//! The paths built, objects of the map: found under the pointer, outlined,
//! moved, copied, taken away. The Path tool changes them
//! ([`crate::path_draft::take_up`]); the Selection tool picks them as any
//! other thing placed.

use crate::doc::Document;
use crate::path_draft::Screen;
use crate::theme::{self, Icon};
use crate::tools::{Feedback, Tool, ToolState};
use egui::{Pos2, Stroke, Ui};
use massif_core::path::{PathPoint, PathSpec, object};
use massif_core::structures::Structure;
use std::collections::HashSet;

/// How near a path the pointer takes it, in points.
const NEAR: f32 = 9.0;

/// Path `id` of the map, if it is one that was kept as an object.
fn find(doc: &Document, id: u32) -> Option<&Structure> {
    doc.dimension().structures.iter().find(|s| s.id == id && s.laid.is_some()).map(|s| &**s)
}

pub fn is_path(doc: &Document, id: u32) -> bool {
    find(doc, id).is_some()
}

/// The columns of its way, each with how high one walks there.
fn cells(s: &Structure) -> impl Iterator<Item = ((i32, i32), f32)> {
    let walk = s.laid.as_ref().map_or(&[][..], |l| &l.walk);
    s.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))).enumerate().map(move |(k, c)| (c, walk.get(k).map_or(0.0, |h| *h as f32 / 2.0)))
}

/// Whether column `(x, z)` is of the way of `s`.
pub fn holds(s: &Structure, x: i32, z: i32) -> bool {
    s.way.iter().any(|r| r[1] == z && (r[0]..r[0] + r[2]).contains(&x))
}

/// Whether the pointer is near the box `s` takes in the view, when all of it
/// is before the eye: a map of many paths looks closely at few.
fn may_hit(s: &Structure, screen: Screen, p: Pos2) -> bool {
    let mut all = egui::Rect::NOTHING;
    for k in 0..8 {
        let at = |a: usize| if k >> a & 1 == 0 { s.min[a] as f32 - 1.0 } else { s.max[a] as f32 + 2.0 };
        let Some(q) = screen((at(0), at(2)), at(1)) else { return true };
        all.extend_with(q);
    }
    all.expand(NEAR).contains(p)
}

/// The path shown under the pointer, on the map or in a 3D view: the last
/// built, of two as near.
pub fn hit(doc: &Document, screen: Screen, p: Pos2) -> Option<u32> {
    let mut best: Option<(f32, u32)> = None;
    for s in doc.dimension().structures.iter().rev().filter(|s| s.laid.is_some() && may_hit(s, screen, p)) {
        for ((x, z), y) in cells(s) {
            let Some(q) = screen((x as f32 + 0.5, z as f32 + 0.5), y) else { continue };
            let d = q.distance(p);
            if d > 200.0 || best.is_some_and(|b| d >= b.0) {
                continue;
            }
            let block = screen((x as f32 + 1.5, z as f32 + 0.5), y).map_or(0.0, |r| r.distance(q));
            if d <= NEAR.max(block * 0.75) {
                best = Some((d, s.id));
            }
        }
    }
    best.map(|b| b.1)
}

/// The outline of the way of `s`, carried `by` blocks.
pub fn outline(painter: &egui::Painter, screen: Screen, s: &Structure, by: (f32, f32), line: Stroke) {
    let all: HashSet<(i32, i32)> = cells(s).map(|c| c.0).collect();
    let mut segments: Vec<[Pos2; 2]> = Vec::new();
    for ((x, z), y) in cells(s) {
        let at = |dx: i32, dz: i32| screen(((x + dx) as f32 + by.0, (z + dz) as f32 + by.1), y);
        for (beside, a, b) in [((x - 1, z), (0, 0), (0, 1)), ((x + 1, z), (1, 0), (1, 1)), ((x, z - 1), (0, 0), (1, 0)), ((x, z + 1), (0, 1), (1, 1))] {
            if !all.contains(&beside)
                && let (Some(a), Some(b)) = (at(a.0, a.1), at(b.0, b.1))
            {
                segments.push([a, b]);
            }
        }
    }
    let shown = painter.clip_rect().expand(4.0);
    segments.retain(|s| shown.intersects(egui::Rect::from_two_pos(s[0], s[1])));
    for (width, color) in [(line.width + 2.0, egui::Color32::from_black_alpha(110)), (line.width, line.color)] {
        painter.extend(segments.iter().map(|s| egui::Shape::line_segment(*s, Stroke::new(width, color))));
    }
}

/// The path selected with the Selection or the Structures tool: its outline
/// and its points, where a drag under way carries them.
pub fn draw_selected(painter: &egui::Painter, screen: Screen, s: &Structure, by: (f64, f64)) {
    let Some(laid) = &s.laid else { return };
    let by = (by.0.round() as f32, by.1.round() as f32);
    let accent = theme::accent();
    if by != (0.0, 0.0) {
        outline(painter, screen, s, (0.0, 0.0), Stroke::new(1.0, accent.gamma_multiply(0.4)));
    }
    outline(painter, screen, s, by, Stroke::new(2.0, accent));
    for p in &laid.points {
        if let Some(q) = screen((p.at.0 + by.0, p.at.1 + by.1), 0.0) {
            painter.circle(q, 4.5, egui::Color32::WHITE, Stroke::new(2.0, accent));
        }
    }
}

/// Take path `id` away as one step to undo: the land, the water, the trees
/// and the plants as they were before it, with what was done since.
pub fn remove(doc: &mut Document, tools: &mut ToolState, id: u32) -> Feedback {
    find(doc, id)?;
    crate::path_draft::drop_draft(tools);
    let (cat, dim) = (crate::true_color::catalogue(), doc.dim);
    doc.history.begin(tr!("Remove path"), dim);
    crate::path_draft::with(cat.as_deref(), |w| object::remove(&mut doc.history, &mut doc.world, dim, id, w));
    doc.commit();
    if tools.structure.selected == Some(id) {
        tools.structure.selected = None;
    }
    let note = tr!("Path removed: the land is as it was").to_owned();
    tools.road_note = Some(note.clone());
    Some(note)
}

/// Move path `id`, laid anew on the land it comes to.
pub fn carry(doc: &mut Document, id: u32, by: (f64, f64)) -> Feedback {
    let by = (by.0.round() as f32, by.1.round() as f32);
    if by == (0.0, 0.0) {
        return None;
    }
    let laid = find(doc, id)?.laid.clone()?;
    let (points, spec) = moved(&laid.points, &laid.spec, by);
    let (cat, dim) = (crate::true_color::catalogue(), doc.dim);
    doc.history.begin(tr!("Move path"), dim);
    let report = crate::path_draft::with(cat.as_deref(), |w| object::update(&mut doc.history, &mut doc.world, dim, id, &points, &spec, w));
    doc.commit();
    // (Off the map, for one, no block of it can be laid.)
    Some(if report.id == 0 { tr!("The path is no longer there") } else { tr!("Path moved") }.into())
}

fn moved(points: &[PathPoint], spec: &PathSpec, by: (f32, f32)) -> (Vec<PathPoint>, PathSpec) {
    let points = points.iter().map(|p| PathPoint { at: (p.at.0 + by.0, p.at.1 + by.1), ..*p }).collect();
    let mut spec = spec.clone();
    spec.works.moved(by);
    (points, spec)
}

/// Lay a path like `of`, `by` blocks from it, and select it.
fn lay_copy(doc: &mut Document, tools: &mut ToolState, of: &(Vec<PathPoint>, PathSpec), by: (f32, f32)) -> Option<u32> {
    let (points, spec) = moved(&of.0, &of.1, by);
    let (cat, dim) = (crate::true_color::catalogue(), doc.dim);
    doc.history.begin(tr!("Duplicate path"), dim);
    let report = crate::path_draft::with(cat.as_deref(), |w| object::lay_as(&mut doc.history, &mut doc.world, dim, &points, &spec, None, w));
    doc.commit();
    if report.id == 0 {
        return None;
    }
    tools.structure.selected = Some(report.id);
    Some(report.id)
}

/// How far beside it a copy of a path goes.
fn beside(doc: &Document, id: u32) -> (f32, f32) {
    find(doc, id).and_then(|s| s.laid.as_ref()).map_or((8.0, 8.0), |l| {
        let far = (l.spec.width + 2.0 * l.spec.banks + 4.0).ceil();
        let (a, b) = (l.points.first().map_or((0.0, 0.0), |p| p.at), l.points.last().map_or((1.0, 0.0), |p| p.at));
        if (b.0 - a.0).abs() >= (b.1 - a.1).abs() { (0.0, far) } else { (far, 0.0) }
    })
}

/// Another path like `id` beside it, in hand to be changed.
pub fn duplicate(doc: &mut Document, tools: &mut ToolState, id: u32) -> Feedback {
    let laid = find(doc, id)?.laid.clone()?;
    crate::path_draft::drop_draft(tools);
    let by = beside(doc, id);
    let new = lay_copy(doc, tools, &(laid.points, laid.spec), by)?;
    if tools.tool == Tool::Road {
        crate::path_draft::take_up(doc, tools, new, egui::Id::NULL);
    }
    Some(tr!("Path duplicated").into())
}

/// Change path `id` with the Path tool.
pub fn edit(doc: &Document, tools: &mut ToolState, id: u32) -> Feedback {
    find(doc, id)?;
    tools.select(Tool::Road);
    crate::path_draft::take_up(doc, tools, id, egui::Id::NULL);
    Some(tr!("Path in hand: drag its points, then Enter").into())
}

/// A click of the Selection tool at `(x, z)`, on path `id`: on one of its
/// bridges, the path is taken up with the choices of that bridge open.
pub fn click(doc: &Document, tools: &mut ToolState, id: u32, (x, z): (f64, f64)) -> Feedback {
    let c = (x.floor() as i32, z.floor() as i32);
    let y = cells(find(doc, id)?).find(|q| q.0 == c)?.1;
    let v = doc.dimension().ground().view(massif_core::TilePos::containing(c.0, c.1))?;
    let i = massif_core::coords::local_index(c.0, c.1);
    if v.fluid.get(i) == massif_core::tile::NO_FLUID && y - v.top.get(i) < 1.6 {
        return None;
    }
    tools.select(Tool::Road);
    crate::path_draft::take_up(doc, tools, id, egui::Id::NULL);
    let d = tools.road_draft.as_mut()?;
    d.opens = Some((x as f32, z as f32));
    if let Some(e) = &mut d.editing {
        e.back = true;
    }
    Some(tr!("Choose the kind of this bridge, then Enter").into())
}

/// Copy, cut and paste of the Selection tool, for a path. `None`: not for
/// one.
pub fn keys(doc: &mut Document, tools: &mut ToolState, hover: Option<(f64, f64)>, copy: bool, cut: bool, paste: bool) -> Option<Feedback> {
    if (copy || cut)
        && tools.settle.selected.is_empty()
        && let Some(id) = tools.structure.selected
        && let Some(laid) = find(doc, id).and_then(|s| s.laid.clone())
    {
        (tools.settle.structure_clip, tools.settle.clipboard) = (None, Default::default());
        tools.path_work.clip = Some((laid.points, laid.spec));
        return Some(if cut { remove(doc, tools, id) } else { Some(tr!("Path copied").into()) });
    }
    if paste
        && tools.settle.structure_clip.is_none()
        && tools.settle.clipboard.0.is_empty()
        && tools.settle.clipboard.1.is_empty()
        && let Some(clip) = tools.path_work.clip.clone()
    {
        let n = clip.0.len().max(1) as f32;
        let mid = clip.0.iter().fold((0.0, 0.0), |a, p| (a.0 + p.at.0 / n, a.1 + p.at.1 / n));
        let by = hover.map_or((8.0, 8.0), |h| ((h.0 as f32 - mid.0).round(), (h.1 as f32 - mid.1).round()));
        lay_copy(doc, tools, &clip, by)?;
        return Some(Some(tr!("Path pasted").into()));
    }
    None
}

/// Tool Settings of the path selected with the Selection tool.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, id: u32) {
    use crate::widgets::button;
    let Some(s) = find(doc, id) else { return };
    let Some(laid) = &s.laid else { return };
    crate::panels::hint(ui, &format!("{} · {}", crate::i18n::tr_name(&s.name), trn!("{n} block wide", "{n} blocks wide", n = laid.spec.width.round() as usize)));
    ui.horizontal_wrapped(|ui| {
        if ui.add(theme::primary_button(ui, theme::with_icon(Icon::Pencil, tr!("Change path")))).on_hover_text(tr!("Its points, its style and its settings, with the Path tool")).clicked() {
            edit(doc, tools, id);
        }
        if button(ui, theme::with_icon(Icon::Copy, tr!("Duplicate path"))).clicked() {
            duplicate(doc, tools, id);
        }
        if button(ui, theme::with_icon(Icon::Trash2, tr!("Remove path"))).on_hover_text(tr!("The land, the water, the trees and the plants are as before it")).clicked() {
            remove(doc, tools, id);
        }
    });
    crate::panels::hint(ui, tr!("Drag it to move it: it is laid anew where it comes. Double-click: change it. ⌘C and ⌘V copy and paste it, Delete removes it."));
}
