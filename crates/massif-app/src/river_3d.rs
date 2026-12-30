//! The River tool in the 3D views: the same draft and settings as on the
//! map. A click on the land places a point, the river is pulled where it
//! should pass, the wheel over a point makes it wider or narrower there;
//! what is neither turns and moves the view.

use crate::doc::Document;
use crate::path_3d::{Sight, Taken};
use crate::tools::{self, RiverDraft, RiverHit, Tool, ToolState};
use egui::{Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Response, Stroke, Ui, vec2};
use massif_core::TilePos;
use std::cell::RefCell;
use std::collections::HashMap;

/// Whether the tool in hand is this one, in a view that takes it.
pub fn active(tools: &ToolState, walking: bool) -> bool {
    tools.tool == Tool::River && !walking && tools.filter_pick.is_none()
}

/// How near the pointer takes hold of a point or of the course.
const REACH: f32 = 10.0;

/// Where a place of the river shows, on the land or on its water.
fn shown(doc: &Document, sight: Sight, p: (f32, f32)) -> Option<Pos2> {
    stands(doc, &[p])[0].and_then(|y| sight.screen(p, y + 0.5))
}

/// The columns looked at last, and the map they are of.
type Seen = (Option<crate::path_preview::State>, HashMap<(i32, i32), Option<f32>>);

/// The ground, or the water over it, at each of `points`: a frame asks for
/// hundreds of them, the same as the one before but where the river moved.
fn stands(doc: &Document, points: &[(f32, f32)]) -> Vec<Option<f32>> {
    thread_local!(static SEEN: RefCell<Seen> = RefCell::default());
    SEEN.with_borrow_mut(|(of, seen)| {
        let now = Some(crate::path_preview::state(doc));
        if *of != now || seen.len() > 1 << 16 {
            seen.clear();
            *of = now;
        }
        let mut tiles = HashMap::new();
        let mut sampler = crate::map_render::ColumnSampler::default();
        let mut look = |(x, z): (i32, i32)| {
            let pos = TilePos::containing(x, z);
            let stack = tiles.entry(pos).or_insert_with(|| massif_core::TileStack::from_above(doc.dimension(), pos, false)).as_ref()?;
            let s = sampler.sample(stack, massif_core::coords::local_index(x, z));
            (!s.is_empty()).then(|| if s.fluid == massif_core::tile::NO_FLUID { s.height } else { s.height.max(s.fluid as f32) })
        };
        points.iter().map(|p| (p.0.floor() as i32, p.1.floor() as i32)).map(|c| *seen.entry(c).or_insert_with(|| look(c))).collect()
    })
}

/// Its course on the screen, thinned to what a view can tell apart, with
/// the place of each point in it.
fn line(doc: &Document, sight: Sight, draft: &RiverDraft) -> Vec<(usize, Option<Pos2>)> {
    let n = draft.plan.course.len();
    let step = (n / 700).max(1);
    let at: Vec<usize> = (0..n).step_by(step).chain(n.checked_sub(1).filter(|k| k % step != 0)).collect();
    let points: Vec<(f32, f32)> = at.iter().map(|&k| draft.plan.course[k]).collect();
    at.iter().zip(points.iter().zip(stands(doc, &points))).map(|(&k, (&p, y))| (k, y.and_then(|y| sight.screen(p, y + 0.5)))).collect()
}

fn hit(doc: &Document, sight: Sight, draft: &RiverDraft, p: Pos2) -> Option<RiverHit> {
    let near = |q: (f32, f32)| shown(doc, sight, q).is_some_and(|s| s.distance(p) <= REACH);
    if let Some(k) = draft.layout.anchors().iter().rposition(|&a| near(a)) {
        return Some(RiverHit::Anchor(k));
    }
    if draft.layout.end.is_none() && draft.plan.course.last().is_some_and(|&m| near(m)) {
        return Some(RiverHit::Mouth);
    }
    let line = line(doc, sight, draft);
    let mut best: Option<(usize, f32)> = None;
    for w in line.windows(2) {
        let ((i, Some(a)), (_, Some(b))) = (w[0], w[1]) else { continue };
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_sq().max(1e-3)).clamp(0.0, 1.0);
        let d = (a + ab * t).distance(p);
        if d <= REACH && best.is_none_or(|b| d < b.1) {
            best = Some((i, d));
        }
    }
    best.map(|b| RiverHit::Course(b.0))
}

/// The pointer of a frame; `land` is where it meets the land. Called before
/// the camera takes what is left.
pub fn pointer(ui: &Ui, response: &Response, sight: Sight, doc: &mut Document, tools: &mut ToolState, land: &dyn Fn(&Document, Pos2) -> Option<[f64; 3]>, feedback: &mut Option<String>) -> Taken {
    if crate::river_hand::active(tools) {
        return crate::river_hand::pointer_3d(ui, response, sight, doc, tools, land, feedback);
    }
    let at = |doc: &Document, p: Pos2| land(doc, p).map(|q| (q[0] as f32, q[2] as f32));
    let (pressed, down, plain) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Primary), i.pointer.button_down(PointerButton::Primary), !i.modifiers.any()));
    let over = |doc: &Document, tools: &ToolState, p: Pos2| tools.river_draft.as_ref().and_then(|d| hit(doc, sight, d, p));
    let held = |tools: &ToolState| tools.river_draft.as_ref().and_then(|d| d.grab);
    if let Some(p) = response.interact_pointer_pos().or(response.hover_pos()) {
        let wants = (pressed && response.is_pointer_button_down_on()) || response.clicked() || response.secondary_clicked();
        let on = if wants && held(tools).is_none() { over(doc, tools, p) } else { None };
        // On the river: taken hold of at once, the view stays. Elsewhere, a
        // click: a drag still turns the view.
        if pressed && plain && response.is_pointer_button_down_on() && on.is_some() {
            if let Some(q) = at(doc, p) {
                let grab = tools::press_river(doc, tools, on, q, false, 0.0, feedback);
                if let Some(d) = &mut tools.river_draft {
                    d.grab = grab;
                }
            }
        } else if response.clicked() && plain && held(tools).is_none() && on.is_none() {
            if let Some(q) = at(doc, p) {
                tools::press_river(doc, tools, None, q, false, 2.0, feedback);
                if let Some(d) = &mut tools.river_draft {
                    d.plan_soon(doc, &tools.river);
                }
            }
        } else if response.secondary_clicked() && on.is_some() {
            tools::press_river(doc, tools, on, (0.0, 0.0), true, 0.0, feedback);
        }
    }
    let moved = response.dragged_by(PointerButton::Primary) && response.drag_delta() != egui::Vec2::ZERO;
    let to = response.interact_pointer_pos().filter(|_| moved && held(tools).is_some()).and_then(|p| at(doc, p));
    let drag = held(tools).is_some() && down;
    if let Some(d) = &mut tools.river_draft
        && let Some(k) = d.grab
    {
        if let Some(q) = to {
            d.layout.set(k, q);
        }
        if down {
            d.plan(doc, &tools.river, Some(k));
        } else {
            d.grab = None;
            d.plan_soon(doc, &tools.river);
        }
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    let mut wheel = false;
    if scroll != 0.0
        && let Some(p) = response.hover_pos()
        && let Some(RiverHit::Anchor(k)) = over(doc, tools, p)
        && let Some(d) = &mut tools.river_draft
    {
        d.layout.widen(k, (scroll * 0.004).exp());
        d.plan_soon(doc, &tools.river);
        wheel = true;
    }
    Taken { drag, wheel }
}

/// Its line, its points and its bar, over the view.
pub fn draw(ui: &mut Ui, response: &Response, sight: Sight, doc: &mut Document, tools: &mut ToolState, feedback: &mut Option<String>) {
    let painter = ui.painter_at(sight.rect);
    // (Its bar over the flight's, where the view is too narrow for both.)
    let mut canvas = sight.rect;
    if canvas.width() < 960.0 {
        canvas.max.y -= 46.0;
    }
    let hover = response.hover_pos().filter(|_| response.hovered());
    if crate::river_hand::active(tools) {
        crate::river_hand::draw(ui, &painter, canvas, response.id, &|p, y| sight.screen(p, y), None, hover, doc, tools, feedback);
        return;
    }
    let Some(draft) = &tools.river_draft else {
        crate::path_draft::hint(&painter, canvas, tr!("Click on land: where the river springs"));
        if hover.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        return;
    };
    for part in line(doc, sight, draft).split(|p| p.1.is_none()).filter(|p| p.len() >= 2) {
        let pts: Vec<Pos2> = part.iter().filter_map(|p| p.1).collect();
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(3.5, Color32::from_black_alpha(90))));
        painter.add(egui::Shape::line(pts, Stroke::new(1.5, Color32::from_white_alpha(220))));
    }
    let on = match (draft.grab, hover) {
        (None, Some(p)) => hit(doc, sight, draft, p),
        _ => None,
    };
    let water = Color32::from_rgb(56, 146, 255);
    if draft.layout.end.is_none()
        && let Some(p) = draft.plan.course.last().and_then(|&m| shown(doc, sight, m))
    {
        painter.circle_stroke(p, 6.5, Stroke::new(3.0, Color32::from_black_alpha(90)));
        painter.circle_stroke(p, 5.5, Stroke::new(2.0, Color32::WHITE));
    }
    for (k, &a) in draft.layout.anchors().iter().enumerate() {
        let Some(p) = shown(doc, sight, a) else { continue };
        let r = if on == Some(RiverHit::Anchor(k)) || draft.grab == Some(k) { 9.5 } else { 8.0 };
        let (fill, ink) = if k == 0 { (water, Color32::WHITE) } else { (Color32::WHITE, Color32::from_rgb(6, 24, 56)) };
        painter.circle_filled(p + vec2(0.0, 1.0), r + 1.5, Color32::from_black_alpha(70));
        painter.circle(p, r, fill, Stroke::new(2.0, if k == 0 { Color32::WHITE } else { water }));
        painter.text(p + vec2(0.0, 0.5), Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(if k >= 9 { 9.0 } else { 10.5 }), ink);
    }
    if hover.is_some() {
        ui.ctx().set_cursor_icon(match (draft.grab, on) {
            (Some(_), _) => CursorIcon::Grabbing,
            (None, Some(_)) => CursorIcon::Grab,
            (None, None) => CursorIcon::Crosshair,
        });
    }
    let go = tools::river_verb(draft, &tools.river);
    let keys = hover.is_some() && !ui.ctx().egui_wants_keyboard_input();
    let (enter, escape) = (keys && ui.input(|i| i.key_pressed(egui::Key::Enter)), keys && crate::keymap::peek(ui.ctx(), crate::keymap::Action::Cancel));
    let summary = draft.summary();
    let bar = crate::path_draft::draft_bar(ui, &painter, canvas, response.id, &summary, go, true);
    if enter || bar == Some(true) {
        *feedback = tools::dig_draft(doc, tools);
    } else if escape || bar == Some(false) {
        tools.river_draft = None;
        *feedback = Some(tr!("River dropped").into());
    }
}
