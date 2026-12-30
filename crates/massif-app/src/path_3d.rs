//! The Path tool in the 3D views: the same draft and the same settings as
//! on the map, its points placed on the land under the pointer, moved and
//! pulled there. What is neither a click nor on the path still turns and
//! moves the view.

use crate::doc::Document;
use crate::tools::{Tool, ToolState};
use egui::{PointerButton, Pos2, Rect, Response, Ui, pos2};
use glam::Vec3;

/// The camera's sight, to put a place of the map on the screen.
#[derive(Clone, Copy)]
pub struct Sight {
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub fov: f32,
    pub rect: Rect,
}

impl Sight {
    /// Where a place of the map shows, if it is before the eyes.
    pub fn screen(&self, p: (f32, f32), y: f32) -> Option<Pos2> {
        let to = |a: [f64; 3]| Vec3::new((a[0] - self.eye[0]) as f32, (a[1] - self.eye[1]) as f32, (a[2] - self.eye[2]) as f32);
        let f = to(self.target).normalize();
        let s = f.cross(Vec3::Y).normalize();
        let u = s.cross(f);
        let v = to([p.0 as f64, y as f64, p.1 as f64]);
        let deep = v.dot(f);
        if deep < 0.1 {
            return None;
        }
        let k = self.rect.height() * 0.5 / ((self.fov * 0.5).tan() * deep);
        Some(pos2(self.rect.center().x + v.dot(s) * k, self.rect.center().y - v.dot(u) * k))
    }
}

/// Whether the tool in hand is this one, in a view that takes it.
pub fn active(tools: &ToolState, walking: bool) -> bool {
    tools.tool == Tool::Road && !walking && tools.filter_pick.is_none()
}

/// What the tool takes of a frame's input: the drag, and the wheel.
#[derive(Clone, Copy, Default)]
pub struct Taken {
    pub drag: bool,
    pub wheel: bool,
}

/// The pointer of a frame; `land` is where it meets the land. Called before
/// the camera takes what is left.
pub fn pointer(ui: &Ui, response: &Response, sight: Sight, doc: &mut Document, tools: &mut ToolState, land: &dyn Fn(&Document, Pos2) -> Option<[f64; 3]>, feedback: &mut Option<String>) -> Taken {
    let id = response.id;
    let screen = |p: (f32, f32), y: f32| sight.screen(p, y);
    let at = |doc: &Document, p: Pos2| land(doc, p).map(|q| (q[0] as f32, q[2] as f32));
    let (pressed, down, plain) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Primary), i.pointer.button_down(PointerButton::Primary), !i.modifiers.any()));
    let more = ui.input(|i| i.modifiers.shift_only());
    let held = |tools: &ToolState| tools.road_draft.as_ref().is_some_and(|d| d.held());
    let over = |tools: &ToolState, p: Pos2| tools.road_draft.as_ref().is_some_and(|d| d.hit(&screen, 0.0, p).is_some());
    if let Some(p) = response.interact_pointer_pos().or(response.hover_pos()) {
        // On the path: taken hold of at once, the view stays. Elsewhere, a
        // click: a drag still turns the view.
        if pressed && (plain || more) && response.is_pointer_button_down_on() && over(tools, p) {
            let on = at(doc, p);
            crate::path_draft::press(doc, tools, on, p, false, more, &screen, 0.0, id);
            crate::path_draft::stand(tools, p, &screen);
        } else if response.clicked() && (plain || more && tools.road_draft.is_none()) && !held(tools) && !over(tools, p) {
            if let Some(q) = at(doc, p) {
                crate::path_draft::press(doc, tools, Some(q), p, false, more, &screen, 0.0, id);
            }
        } else if response.secondary_clicked() && over(tools, p) {
            crate::path_draft::press(doc, tools, None, p, true, false, &screen, 0.0, id);
        }
    }
    let moved = response.dragged_by(PointerButton::Primary) && response.drag_delta() != egui::Vec2::ZERO;
    let foot = tools.road_draft.as_ref().filter(|d| d.grab.is_some()).map_or(egui::Vec2::ZERO, |d| d.foot);
    let to = response.interact_pointer_pos().filter(|_| moved && held(tools)).and_then(|p| at(doc, p + foot));
    let drag = held(tools) && down;
    if let Some(note) = crate::path_draft::follow(doc, tools, to, down, ui, id) {
        *feedback = Some(note);
    }
    let wheel = response.hovered() && response.hover_pos().is_some_and(|p| crate::path_draft::wheel(doc, tools, p, &screen, 0.0, ui, id));
    Taken { drag, wheel }
}

/// Its line, its handles and its bar, over the view.
pub fn draw(ui: &mut Ui, response: &Response, sight: Sight, doc: &mut Document, tools: &mut ToolState, feedback: &mut Option<String>) {
    let painter = ui.painter_at(sight.rect);
    let hover = response.hover_pos().filter(|_| response.hovered());
    crate::path_draft::draw(ui, &painter, sight.rect, response.id, &|p, y| sight.screen(p, y), None, hover, doc, tools, feedback);
}
