//! The bridges and the crossings of a path laid out: a handle over each,
//! and the choices it opens, each with its picture
//! ([`crate::path_pictures`]).

use crate::path_draft::{RoadSettings, Screen, Work};
use crate::path_pictures::Shows;
use crate::theme::{self, Palette};
use crate::tools::ToolState;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use massif_core::path::{BridgeKind, Centre, Crossing, Height, How, PathPlan, Works};

/// What a handle is of, and what it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum What {
    Bridge(BridgeKind),
    Crossing(Centre),
}

impl What {
    /// Whether both are bridges, or both crossings.
    pub fn same(&self, other: &What) -> bool {
        matches!((self, other), (What::Bridge(_), What::Bridge(_)) | (What::Crossing(_), What::Crossing(_)))
    }
}

pub fn bridge_name(k: BridgeKind) -> &'static str {
    match k {
        BridgeKind::Arches => tr!("Stone arches"),
        BridgeKind::Towers => tr!("Arches and towers"),
        BridgeKind::Monumental => tr!("Monumental"),
        BridgeKind::Humpback => tr!("Wooden humpback"),
        BridgeKind::Flat => tr!("Flat, on piles"),
        BridgeKind::Covered => tr!("Under a roof"),
        BridgeKind::Rope => tr!("Rope and planks"),
    }
}

pub fn centre_name(c: Centre) -> &'static str {
    match c {
        Centre::Nothing => tr!("Plain crossing"),
        Centre::Fountain => tr!("Fountain"),
        Centre::Tree => tr!("Tree"),
        Centre::Lamp => tr!("Lamp"),
        Centre::Monument => tr!("Monument"),
        Centre::Garden => tr!("Garden"),
        Centre::Well => tr!("Well"),
        Centre::Signpost => tr!("Signpost"),
    }
}

/// The handles of a path worked out; `met`: where the paths over it cross it.
pub fn works(plan: &PathPlan, met: &[Crossing], chosen: &Works) -> Vec<Work> {
    let c = &plan.road.course;
    let end = |k: usize| (c.get(k).copied().unwrap_or_default(), plan.road.profile.get(k).copied().unwrap_or(0.0));
    let mut out: Vec<Work> = plan
        .spans
        .iter()
        .map(|s| Work { at: s.at, y: plan.road.profile.get((s.from + s.to) / 2).copied().unwrap_or(0.0), what: What::Bridge(s.kind), own: s.own, room: true, instead: s.instead, ends: [end(s.from), end(s.to)], height: s.height })
        .collect();
    let on = |p: (f32, f32)| c.iter().any(|q| (q.0 - p.0).hypot(q.1 - p.1) < 6.0);
    for x in plan.crossings.iter().chain(met.iter().filter(|x| on(x.at))).filter(|x| x.how == How::Join && x.able) {
        if out.iter().all(|w| (w.at.0 - x.at.0).hypot(w.at.1 - x.at.1) > 6.0 || matches!(w.what, What::Bridge(_))) {
            out.push(Work { at: x.at, y: x.level, what: What::Crossing(x.centre), own: chosen.centre_at(x.at).is_some(), room: x.centre == Centre::Nothing || x.radius > 0.0, instead: None, ends: [(x.at, x.level); 2], height: None });
        }
    }
    out
}

/// Where the handle of `w` shows: over its middle.
pub fn handle(w: &Work, screen: Screen) -> Option<Rect> {
    screen(w.at, w.y).map(|p| Rect::from_center_size(p - vec2(0.0, 30.0), vec2(26.0, 26.0)))
}

/// Draw it: a small tile with a bridge or a crossing, on a stem.
pub fn draw_handle(painter: &egui::Painter, w: &Work, screen: Screen, lit: bool) {
    let Some(r) = handle(w, screen) else { return };
    let accent = theme::accent();
    let (fill, ink) = if lit { (accent, Color32::WHITE) } else { (Color32::from_rgba_unmultiplied(20, 22, 27, 240), Color32::from_gray(235)) };
    painter.line_segment([r.center_bottom(), r.center_bottom() + vec2(0.0, 13.0)], Stroke::new(2.0, Color32::from_white_alpha(210)));
    painter.rect_filled(r.translate(vec2(0.0, 1.5)), theme::TILE_RADIUS, Color32::from_black_alpha(90));
    painter.rect(r, theme::TILE_RADIUS, fill, Stroke::new(1.0, if lit { Color32::WHITE } else { Color32::from_white_alpha(70) }), StrokeKind::Inside);
    glyph(painter, r.shrink(6.0), w.what, ink);
}

/// A bridge of one arch, or two ways that cross round what stands there.
fn glyph(painter: &egui::Painter, r: Rect, what: What, ink: Color32) {
    let line = Stroke::new(1.8, ink);
    match what {
        What::Bridge(_) => {
            let y = r.top() + r.height() * 0.3;
            painter.line_segment([pos2(r.left() - 1.0, y), pos2(r.right() + 1.0, y)], line);
            let arc: Vec<Pos2> = (0..=10).map(|k| std::f32::consts::PI * k as f32 / 10.0).map(|a| pos2(r.center().x - a.cos() * r.width() * 0.36, r.bottom() - a.sin() * r.height() * 0.46)).collect();
            painter.add(egui::Shape::line(arc, line));
            for x in [r.left() + 0.5, r.right() - 0.5] {
                painter.line_segment([pos2(x, y), pos2(x, r.bottom())], line);
            }
        }
        What::Crossing(c) => {
            let gap = if c == Centre::Nothing { 0.0 } else { 4.5 };
            let m = r.center();
            for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                painter.line_segment([m + d * gap, m + d * r.width() * 0.52], line);
            }
            if gap > 0.0 {
                painter.circle_filled(m, 2.4, ink);
            }
        }
    }
}

/// Tiles of pictures with their names, `across` in a row: the one clicked.
fn tiles(ui: &mut Ui, across: usize, style: &massif_core::path::Style, of: &[(Shows, &str, bool)]) -> Option<usize> {
    let pal = Palette::of(ui);
    let gap = 6.0;
    let size = vec2(112.0, 84.0);
    let rows = of.len().div_ceil(across);
    let (all, _) = ui.allocate_exact_size(vec2(across as f32 * (size.x + gap) - gap, rows as f32 * (size.y + gap) - gap), Sense::hover());
    let mut clicked = None;
    for (k, (shows, name, on)) in of.iter().enumerate() {
        let r = Rect::from_min_size(all.min + vec2((k % across) as f32 * (size.x + gap), (k / across) as f32 * (size.y + gap)), size);
        let response = ui.interact(r, ui.scope_id().with(("path work", k)), Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *on, *name));
        let lit = response.hovered() || response.has_focus();
        let painter = ui.painter();
        let fill = if *on { theme::mix(pal.control(), pal.accent, 0.22) } else if lit { theme::mix(pal.control(), pal.text, 0.08) } else { pal.control() };
        painter.rect(r, theme::TILE_RADIUS, fill, Stroke::new(if *on { 1.5 } else { 1.0 }, if *on { pal.accent } else { pal.control_border() }), StrokeKind::Inside);
        let picture = Rect::from_min_max(r.min + vec2(4.0, 4.0), pos2(r.max.x - 4.0, r.max.y - 20.0));
        crate::path_pictures::paint(ui, picture, theme::TILE_RADIUS - 4, style, *shows);
        painter.text(pos2(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, name, FontId::proportional(11.0), pal.text);
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            clicked = Some(k);
        }
    }
    clicked
}

/// The kinds of bridge, `first` before them (for none of them).
fn bridges(ui: &mut Ui, road: &RoadSettings, first: &str, now: Option<BridgeKind>) -> Option<Option<BridgeKind>> {
    let style = road.path_style()?.clone();
    let mut of = vec![(Shows::Automatic, first, now.is_none())];
    of.extend(BridgeKind::ALL.map(|k| (Shows::Bridge(k), bridge_name(k), now == Some(k))));
    tiles(ui, 4, &style, &of).map(|k| k.checked_sub(1).map(|k| BridgeKind::ALL[k]))
}

fn centres(ui: &mut Ui, road: &RoadSettings, now: Centre, of: &[Centre]) -> Option<Centre> {
    let style = road.path_style()?.clone();
    let shown: Vec<_> = of.iter().map(|&c| (Shows::Centre(c), centre_name(c), now == c)).collect();
    tiles(ui, 4, &style, &shown).map(|k| of[k])
}

/// Where a panel of `size` goes in `canvas` beside `of`, which it does not
/// hide where there is room: to its right, its left, under it or over it,
/// else in the corner where it hides the least.
fn beside(canvas: Rect, of: Rect, size: egui::Vec2) -> Pos2 {
    let room = canvas.shrink(8.0);
    let fit = |p: Pos2| pos2(p.x.clamp(room.min.x, (room.max.x - size.x).max(room.min.x)), p.y.clamp(room.min.y, (room.max.y - size.y).max(room.min.y)));
    let c = of.center() - size / 2.0;
    let places = [pos2(of.max.x, c.y), pos2(of.min.x - size.x, c.y), pos2(c.x, of.max.y), pos2(c.x, of.min.y - size.y), room.left_top(), room.right_top(), room.left_bottom(), room.right_bottom()];
    let hides = |p: Pos2| {
        let r = Rect::from_min_size(p, size).intersect(of);
        if r.is_positive() { r.area() } else { 0.0 }
    };
    // (The first of those that hide as little.)
    places.map(fit).into_iter().reduce(|a, b| if hides(b) + 1.0 < hides(a) { b } else { a }).expect("a place")
}

/// The choices of the handle open, beside it.
pub fn choices_at(ui: &mut Ui, id: egui::Id, canvas: Rect, w: Work, screen: Screen, tools: &mut ToolState) {
    let Some(r) = handle(&w, screen) else { return };
    let mut close = false;
    let size = vec2(490.0, if matches!(w.what, What::Bridge(_)) { 276.0 } else { 236.0 });
    // The whole of what it changes stays in sight.
    let of = w.ends.iter().filter_map(|&(p, y)| screen(p, y)).chain(screen(w.at, w.y)).fold(r, |r, p| r.union(Rect::from_center_size(p, vec2(48.0, 48.0))));
    let at = beside(canvas, of.expand(8.0), size);
    egui::Area::new(id.with("path choices")).order(egui::Order::Foreground).fixed_pos(at).constrain_to(canvas).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            let pal = Palette::of(ui);
            let title = |ui: &mut Ui, text: &str, detail: &str| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(text).strong().color(pal.text));
                    ui.label(egui::RichText::new(detail).size(11.5).color(pal.weak));
                });
                ui.add_space(4.0);
            };
            let (road, draft) = (&mut tools.road, &mut tools.road_draft);
            match w.what {
                What::Bridge(kind) => {
                    title(ui, tr!("This bridge"), if w.own { "" } else { bridge_name(kind) });
                    let height = w.height.unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(tr!("Height"));
                        let of = [Height::Lower, Height::Auto, Height::Higher];
                        if let Some(k) = crate::widgets::button_group(ui, "bridge height", &[tr!("Lower"), tr!("Automatic"), tr!("Higher")], &of.map(|h| h == height)) {
                            // (The panel stays, to try another.)
                            road.works.set_height(w.at, of[k]);
                        }
                    })
                    .response
                    .on_hover_text(tr!("Automatic: low over water, high enough where another path passes under it."));
                    ui.add_space(6.0);
                    if let Some(k) = bridges(ui, road, tr!("As the path's"), w.own.then_some(kind)) {
                        road.works.set_height(w.at, height);
                        if let Some(d) = draft {
                            d.forget(w.at);
                        }
                        match k {
                            Some(k) => road.works.set_bridge(w.at, Some(k)),
                            None => road.works.drop_bridge(w.at),
                        }
                        close = true;
                    }
                }
                What::Crossing(now) => {
                    title(ui, tr!("This crossing"), if w.room { "" } else { tr!("No room for it here: water or a building stands too near") });
                    if let Some(c) = centres(ui, road, now, &Centre::ALL) {
                        road.works.set_centre(w.at, c);
                        close = true;
                    }
                }
            }
        });
    });
    if close && let Some(d) = &mut tools.road_draft {
        d.open = None;
    }
}

/// The part of Tool Settings: the kind of its bridges, what stands at all
/// its crossings.
pub fn settings(ui: &mut Ui, road: &mut RoadSettings) {
    use crate::widgets::{checkbox, form_menu_button, row, well};
    if road.bridges {
        ui.add_space(4.0);
        well(ui, |ui| {
            row(ui, tr!("Bridges"), |ui| {
                let now = road.works.bridge;
                form_menu_button(ui, now.map_or(tr!("Automatic"), bridge_name), |ui| {
                    if let Some(k) = bridges(ui, road, tr!("Automatic"), now) {
                        road.works.bridge = k;
                        // (Its bridges all made anew.)
                        road.works.tall = false;
                        ui.close();
                    }
                })
                .response
                .on_hover_text(tr!("Automatic: as the style and the length of each bridge ask. One bridge alone is changed by its handle on the map."));
            });
        });
        ui.add_space(4.0);
    }
    let mut every = road.works.centre != Centre::Nothing;
    if checkbox(ui, &mut every, tr!("Something at every crossing")).on_hover_text(tr!("Off, crossings are plain; each has a handle on the map to choose what stands there.")).changed() {
        road.works.centre = if every { Centre::Fountain } else { Centre::Nothing };
    }
    if every {
        ui.add_space(4.0);
        well(ui, |ui| {
            row(ui, tr!("In the middle"), |ui| {
                let now = road.works.centre;
                form_menu_button(ui, centre_name(now), |ui| {
                    if let Some(c) = centres(ui, road, now, &Centre::ALL[1..]) {
                        road.works.centre = c;
                        ui.close();
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel of a bridge's choices hides none of it where there is room
    /// on one of its sides, and as little as may be elsewhere.
    #[test]
    fn a_panel_stands_beside_what_it_changes() {
        let canvas = Rect::from_min_size(pos2(100.0, 50.0), vec2(1200.0, 800.0));
        let size = vec2(490.0, 276.0);
        for (x, y, w, h) in [(300.0, 300.0, 200.0, 60.0), (900.0, 300.0, 200.0, 60.0), (150.0, 400.0, 1100.0, 80.0), (150.0, 100.0, 1100.0, 80.0), (150.0, 700.0, 1100.0, 80.0), (600.0, 60.0, 60.0, 780.0)] {
            let of = Rect::from_min_size(pos2(x, y), vec2(w, h));
            let r = Rect::from_min_size(beside(canvas, of, size), size);
            assert!(canvas.contains_rect(r) && !r.intersect(of).is_positive(), "{of:?}: {r:?}");
        }
        // (No room at all: in the view still.)
        let r = Rect::from_min_size(beside(canvas, canvas.shrink(20.0), size), size);
        assert!(canvas.contains_rect(r));
    }
}
