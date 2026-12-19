//! Sculpting a Mesh Sculpt on the viewer in 3D: Grab pulls the surface
//! under the pointer where it is dragged, Smooth evens it out where the
//! pointer passes. Each stroke goes into the node's Strokes setting (see
//! `massif_terrain::mesh`), the one being made rewritten as it goes, so
//! that the graph evaluates it again and the view follows.

use super::panel::TerrainPanel;
use crate::theme::{self, Palette};
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke as Line, Ui, pos2, vec2};
use massif_terrain::mesh_nodes::{SCULPT, STROKES};
use massif_terrain::params::{Point, Value};

/// What the left button does while a Mesh Sculpt is selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Turns the view, as without a Mesh Sculpt.
    Orbit,
    #[default]
    Grab,
    Smooth,
}

/// The tool, its radius (blocks; 0 until the terrain's size sets it) and
/// the stroke under way.
#[derive(Debug, Clone, Copy, Default)]
struct State {
    tool: Tool,
    radius: f64,
    /// Grab: the anchor (shares of the side), how high it was drawn, and
    /// the stroke's index; Smooth: where the last stroke was laid.
    grab: Option<([f32; 2], f32, usize)>,
    last: Option<Pos2>,
}

fn state(ui: &Ui) -> State {
    ui.data(|d| d.get_temp(egui::Id::unique("mesh sculpt"))).unwrap_or_default()
}

fn set_state(ui: &Ui, s: State) {
    ui.data_mut(|d| d.insert_temp(egui::Id::unique("mesh sculpt"), s));
}

/// The selected node, when it is a Mesh Sculpt.
pub fn selected(p: &TerrainPanel) -> Option<String> {
    let id = p.selected.last()?;
    (p.spec(id)?.id == SCULPT.id).then(|| id.clone())
}

/// Whether the left button sculpts: a Mesh Sculpt is selected with a tool
/// other than Orbit. Called before the view takes the pointer.
pub fn active(p: &TerrainPanel, ui: &Ui) -> bool {
    selected(p).is_some() && state(ui).tool != Tool::Orbit
}

fn strokes_of(p: &TerrainPanel, id: &str) -> Vec<Point> {
    super::props::decoded(p, id).map(|q| q.points(STROKES).to_vec()).unwrap_or_default()
}

fn set_strokes(p: &mut TerrainPanel, id: &str, pts: Vec<Point>) {
    let Some(spec) = p.spec(id) else { return };
    let Some(q) = spec.params.iter().find(|q| q.name == STROKES) else { return };
    let j = super::props::encode(q, &Value::Points(pts));
    p.edit().set(id, STROKES, j);
}

/// The toolbar, the brush's circle and the strokes, over the 3D view.
pub fn overlay_3d(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect) {
    let Some(id) = selected(p) else {
        p.view3d.sculpting = false;
        return;
    };
    if !p.view3d.has_data() {
        return;
    }
    let pal = Palette::of(ui);
    let size = p.space.size as f64;
    let mut s = state(ui);
    if s.radius <= 0.0 {
        s.radius = (size / 24.0).round().max(4.0);
    }
    // The toolbar, at the view's top left.
    let bar = Rect::from_min_size(pic.min + vec2(12.0, 12.0), vec2(320.0, 34.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let tools = [Tool::Orbit, Tool::Grab, Tool::Smooth];
    let labels = [t!("Orbit"), t!("Grab"), t!("Smooth")];
    let on: Vec<bool> = tools.iter().map(|t| *t == s.tool).collect();
    if let Some(k) = crate::widgets::button_group(&mut child, "mesh sculpt tool", &labels, &on) {
        s.tool = tools[k];
    }
    child.add_space(8.0);
    child.label(egui::RichText::new(format!("{} {:.0}", t!("Radius"), s.radius)).color(pal.weak).size(12.0));
    let over_bar = child.min_rect().expand(4.0);
    // [ and ] make the brush smaller and larger.
    let (smaller, larger) = ui.input(|i| (i.key_pressed(egui::Key::OpenBracket), i.key_pressed(egui::Key::CloseBracket)));
    if smaller {
        s.radius = (s.radius / 1.25).max(2.0).round();
    }
    if larger {
        s.radius = (s.radius * 1.25).min(size).round();
    }
    p.view3d.sculpting = s.tool != Tool::Orbit;
    let painter = ui.painter_at(pic);
    let v = &p.view3d;
    let pick = |q: Pos2| v.pick(q);
    let (hover, pressed, down) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.pointer.primary_down()));
    let hover = hover.filter(|q| pic.contains(*q) && !over_bar.contains(*q));
    // The brush: a ring of the radius round the surface under the pointer
    // (round the anchor while grabbing).
    let centre = match s.grab {
        Some((a, _, _)) => Some(a),
        None => hover.and_then(pick),
    };
    if let Some(c) = centre
        && s.tool != Tool::Orbit
    {
        let r = (s.radius / size) as f32;
        let ring: Vec<Pos2> = (0..=64).filter_map(|k| {
            let a = k as f32 / 64.0 * std::f32::consts::TAU;
            v.project(c[0] + r * a.cos(), c[1] + r * a.sin())
        }).collect();
        if ring.len() > 2 {
            painter.add(egui::Shape::line(ring, Line::new(1.5, pal.accent)));
        }
    }
    let mut changed: Option<Vec<Point>> = None;
    match s.tool {
        Tool::Orbit => {}
        Tool::Grab => {
            if pressed
                && let Some(q) = hover
                && let Some(a) = pick(q)
                && let Some(y) = v.drawn_at(a[0], a[1])
            {
                let mut pts = strokes_of(p, &id);
                pts.push(Point { x: a[0] as f64, z: a[1] as f64, values: vec![0.0, s.radius, 0.0, 0.0, 0.0, 0.0] });
                s.grab = Some((a, y, pts.len() - 1));
                changed = Some(pts);
            } else if let Some((a, y, k)) = s.grab {
                if down {
                    if let Some(q) = ui.input(|i| i.pointer.interact_pos())
                        && let Some(d) = p.view3d.drag_to(a[0], a[1], y, q)
                    {
                        let mut pts = strokes_of(p, &id);
                        if let Some(pt) = pts.get_mut(k) {
                            let moved = [d[0].round() as f64, d[1].round() as f64, d[2].round() as f64];
                            if pt.values.get(2..5) != Some(&moved[..]) {
                                pt.values.resize(6, 0.0);
                                pt.values[2..5].copy_from_slice(&moved);
                                changed = Some(pts);
                            }
                        }
                    }
                } else {
                    s.grab = None;
                }
            }
        }
        Tool::Smooth => {
            if down
                && let Some(q) = hover
            {
                // A stroke each time the pointer moved a sixth of the brush.
                let step = s.last.is_none_or(|l| l.distance(q) > 12.0);
                if (pressed || step)
                    && let Some(a) = pick(q)
                {
                    let mut pts = strokes_of(p, &id);
                    pts.push(Point { x: a[0] as f64, z: a[1] as f64, values: vec![1.0, s.radius, 0.0, 0.0, 0.0, 0.5] });
                    changed = Some(pts);
                    s.last = Some(q);
                }
            } else {
                s.last = None;
            }
        }
    }
    if let Some(pts) = changed {
        set_strokes(p, &id, pts);
    }
    let hint = match s.tool {
        Tool::Orbit => t!("Left drag turns the view."),
        Tool::Grab => t!("Drag the surface to pull it; [ and ] change the radius."),
        Tool::Smooth => t!("Paint to smooth the surface; [ and ] change the radius."),
    };
    let at = pos2(pic.left() + 14.0, pic.bottom() - 14.0);
    let galley = painter.layout_no_wrap(hint.to_owned(), FontId::proportional(12.0), pal.text);
    let back = Rect::from_min_size(at - vec2(6.0, galley.size().y + 4.0), galley.size() + vec2(12.0, 8.0));
    painter.rect_filled(back, theme::TILE_RADIUS, pal.panel.gamma_multiply(0.85));
    painter.galley(back.min + vec2(6.0, 4.0), galley, Color32::PLACEHOLDER);
    let _ = Align2::LEFT_TOP;
    set_state(ui, s);
}
