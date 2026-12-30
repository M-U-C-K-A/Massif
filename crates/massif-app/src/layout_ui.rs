//! The layout of a village from a pack that declares its steps (layout
//! format v1): the checklist in the Village tool's panel, and the marks the
//! user drew for the steps, on the map.

use crate::theme::{self, Icon, Palette};
use egui::{Color32, Pos2, Ui, pos2, vec2};
use massif_core::settlements::{Shape, Village};
use massif_structures::village::layout::{Check, Kind, Layout, Need, Note, State, Step, check_on};

/// A step's colour.
pub fn color_of(step: &Step) -> Color32 {
    Color32::from_rgb(step.color[0], step.color[1], step.color[2])
}

/// The mark of where a step stands.
fn state_icon(state: State) -> Icon {
    match state {
        State::Missing => Icon::CircleAlert,
        State::Off => Icon::TriangleAlert,
        State::Done => Icon::CircleCheck,
        State::Optional => Icon::CirclePlus,
    }
}

fn state_color(ui: &Ui, state: State) -> Color32 {
    let pal = Palette::of(ui);
    match state {
        State::Missing => pal.danger,
        State::Off => ui.visuals().warn_fg_color,
        State::Done => pal.success,
        State::Optional => pal.accent,
    }
}

/// A note in the user's language.
pub fn note_text(n: &Note) -> String {
    match n {
        Note::TooFew { have, least } => tr!("{have} drawn, the pack asks for at least {least}", have = *have, least = *least),
        Note::TooMany { have, most } => tr!("{have} drawn, the pack asks for at most {most}", have = *have, most = *most),
        Note::TooClose { gap, least } => tr!("Two are {gap} blocks apart, the pack asks for at least {least}", gap = *gap, least = *least),
        Note::TooShort { have, least } => tr!("One is {have} blocks long, the pack asks for at least {least}", have = *have, least = *least),
        Note::TooLong { have, most } => tr!("One is {have} blocks long, the pack asks for at most {most}", have = *have, most = *most),
        Note::PerMain { have, lo, hi } if hi.is_finite() => tr!("{have} for each main road, the pack asks for {lo} to {hi}", have = format!("{have:.1}"), lo = format!("{lo:.0}"), hi = format!("{hi:.0}")),
        Note::PerMain { have, lo, .. } => tr!("{have} for each main road, the pack asks for at least {lo}", have = format!("{have:.1}"), lo = format!("{lo:.0}")),
        Note::Share { have, lo, hi } => tr!("{have} % of the village, the pack asks for {lo} to {hi} %", have = format!("{:.0}", have * 100.0), lo = format!("{:.0}", lo * 100.0), hi = format!("{:.0}", hi.min(1.0) * 100.0)),
        Note::Outside => tr!("Some of it is out of the village, and is not built").to_owned(),
        Note::Unclosed => tr!("A line of fewer than three points closes nothing").to_owned(),
        Note::OverWater { blocks } => tr!("Crosses {blocks} blocks of water, filled until bridges come", blocks = *blocks),
    }
}

/// What to do with the tool of a step's kind.
pub fn how(kind: Kind) -> &'static str {
    match kind {
        Kind::Road => tr!("Click the points of a road on the map; double-click or press Enter to end it."),
        Kind::Zone => tr!("Paint the zone on the map; hold Shift to rub it out."),
        Kind::Enclosure => tr!("Click round the area to close; double-click or press Enter to close it."),
        Kind::Point => tr!("Click on the map to place it."),
    }
}

/// The checklist of `layout` for village `v`: a row for each step, the
/// one in hand picked by a click (again to put it down). Its checks.
pub fn checklist(ui: &mut Ui, step_in_hand: &mut Option<String>, v: &Village, layout: &Layout, water: &dyn Fn(i32, i32) -> bool) -> Vec<Check> {
    let pal = Palette::of(ui);
    let checks = check_on(layout, &v.marks, &v.outline, water);
    let done = checks.iter().zip(&layout.steps).filter(|(c, s)| c.state == State::Done && s.need != Need::Optional).count();
    let counted = layout.steps.iter().filter(|s| s.need != Need::Optional).count();
    crate::panels::section(ui, Icon::ListChecks, tr!("Layout"));
    crate::panels::hint(ui, &tr!("{done} of {n} steps ready", done, n = counted));
    crate::widgets::well(ui, |ui| {
        for (step, c) in layout.steps.iter().zip(&checks) {
            let on = step_in_hand.as_deref() == Some(step.id.as_str());
            let lines: Vec<(String, Color32)> = if on {
                let mut l: Vec<(String, Color32)> = c.notes.iter().map(|n| (note_text(n), ui.visuals().warn_fg_color)).collect();
                if !step.help.is_empty() {
                    l.push((step.help.clone(), pal.weak));
                }
                l.push((how(step.kind).to_owned(), pal.weak));
                l
            } else {
                c.notes.iter().take(2).map(|n| (note_text(n), ui.visuals().warn_fg_color)).collect()
            };
            // The lines under its name, wrapped to the row, laid out first
            // for the row's height.
            let wrap = (ui.available_width() - 32.0).max(40.0);
            let galleys: Vec<_> = lines.into_iter().map(|(text, color)| ui.painter().layout(text, egui::FontId::proportional(11.0), color, wrap)).collect();
            let h = 24.0 + galleys.iter().map(|g| g.size().y + 1.0).sum::<f32>() + if galleys.is_empty() { 0.0 } else { 4.0 };
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), egui::Sense::click());
            let back = r.expand2(vec2(6.0, -1.0));
            if on {
                ui.painter().rect(back, theme::MIN_RADIUS, pal.accent_soft, egui::Stroke::new(1.0, pal.accent), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(back, theme::MIN_RADIUS, crate::widgets::menu_row_fill(ui, false, true));
            }
            let mid = r.top() + 12.0;
            // Its own colour, a bar down its left; where it stands, one
            // mark; its name; how many.
            let bar = egui::Rect::from_min_max(pos2(r.left(), r.top() + 5.0), pos2(r.left() + 3.0, r.bottom() - 5.0));
            ui.painter().rect_filled(bar, theme::MIN_RADIUS / 2, color_of(step));
            ui.painter().text(pos2(r.left() + 15.0, mid), egui::Align2::CENTER_CENTER, theme::glyph(state_icon(c.state)), egui::FontId::proportional(13.0), state_color(ui, c.state));
            let move_point = step.kind == Kind::Point && c.marks > 0 && step.ideal.count.is_some_and(|n| n[1] == 1);
            let detail = match (c.state, step.need) {
                _ if move_point => if on { tr!("Cancel") } else { tr!("Move point") }.to_owned(),
                (State::Missing, _) => tr!("Required").to_owned(),
                (State::Optional, _) => tr!("Add").to_owned(),
                (State::Done, Need::Default) if c.marks == 0 => tr!("By Massif").to_owned(),
                _ => c.marks.to_string(),
            };
            let detail_color = match c.state {
                State::Missing => pal.danger,
                State::Optional => pal.accent,
                _ => pal.weak,
            };
            let dg = ui.painter().layout_no_wrap(detail, egui::FontId::proportional(11.0), detail_color);
            let dw = dg.size().x;
            ui.painter().galley(pos2(r.right() - 2.0 - dw, mid - dg.size().y / 2.0), dg, detail_color);
            let room = (r.width() - 30.0 - dw - 10.0).max(20.0);
            let name = ui.painter().layout(step.name.clone(), egui::FontId::proportional(12.5), pal.text, room);
            let name = if name.rows.len() > 1 { ui.painter().layout_no_wrap(step.name.chars().take(24).collect::<String>() + "…", egui::FontId::proportional(12.5), pal.text) } else { name };
            ui.painter().galley(pos2(r.left() + 30.0, mid - name.size().y / 2.0), name, pal.text);
            let mut y = r.top() + 22.0;
            for g in galleys {
                let gh = g.size().y + 1.0;
                ui.painter().galley(pos2(r.left() + 30.0, y), g, pal.text);
                y += gh;
            }
            if resp.clicked() {
                *step_in_hand = if on { None } else { Some(step.id.clone()) };
            }
        }
    });
    checks
}

/// What the packs Massif comes with call their steps, for the language
/// files: a pack's own texts are shown as it has them.
const _: [&str; 9] = [
    tn!("Village square"),
    tn!("Where the village square lies: the village grows round it."),
    tn!("Main road"),
    tn!("The road through, which the lanes join."),
    tn!("Area"),
    tn!("Where the village may grow, painted: left unpainted, it grows in a square round what is drawn."),
    tn!("Temple forecourt"),
    tn!("Where the temple's forecourt lies: the village grows round it."),
    tn!("The approach to the temple, through its torii, which the lanes join."),
];

/// The steps of `layout` for village `v` as rows of the well they are
/// drawn in, flat: a hairline above each, a dot of where it stands, its
/// name in its colour's bar, how many or Add at the right; the step in
/// hand highlighted, its notes and what to draw one muted line under it.
/// A row clicked takes its step in hand (again, puts it down).
pub fn step_rows(ui: &mut Ui, step_in_hand: &mut Option<String>, v: &Village, layout: &Layout, water: &dyn Fn(i32, i32) -> bool) -> Vec<Check> {
    let pal = Palette::of(ui);
    let checks = check_on(layout, &v.marks, &v.outline, water);
    for (k, (step, c)) in layout.steps.iter().zip(&checks).enumerate() {
        let on = step_in_hand.as_deref() == Some(step.id.as_str());
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), egui::Sense::click());
        if k > 0 {
            ui.painter().hline(r.x_range().expand(12.0), r.top(), egui::Stroke::new(1.0, pal.border));
        }
        let back = r.expand2(vec2(6.0, -2.0));
        if on {
            ui.painter().rect_filled(back, theme::MIN_RADIUS, pal.accent_soft);
        } else if resp.hovered() {
            ui.painter().rect_filled(back, theme::MIN_RADIUS, crate::widgets::menu_row_fill(ui, false, true));
        }
        let mid = r.center().y;
        let bar = egui::Rect::from_min_max(pos2(r.left() + 10.0, mid - 6.0), pos2(r.left() + 12.0, mid + 6.0));
        ui.painter().rect_filled(bar, theme::MIN_RADIUS, color_of(step));
        ui.painter().circle_filled(pos2(r.left() + 22.0, mid), 3.5, state_color(ui, c.state));
        let move_point = step.kind == Kind::Point && c.marks > 0 && step.ideal.count.is_some_and(|n| n[1] == 1);
        let detail = match (c.state, step.need) {
            _ if move_point => if on { tr!("Cancel") } else { tr!("Move point") }.to_owned(),
            (State::Missing, _) => tr!("Required").to_owned(),
            (State::Optional, _) => tr!("Add").to_owned(),
            (State::Done, Need::Default) if c.marks == 0 => tr!("By Massif").to_owned(),
            _ => c.marks.to_string(),
        };
        let detail_color = match c.state {
            State::Missing => pal.danger,
            State::Optional => pal.accent,
            State::Off => ui.visuals().warn_fg_color,
            _ => pal.weak,
        };
        let dg = ui.painter().layout_no_wrap(detail, egui::FontId::proportional(11.0), detail_color);
        // Where both do not fit (a narrow panel), its name alone: the dot
        // says where it stands.
        let whole = ui.painter().layout_no_wrap(crate::i18n::tr_name(&step.name).to_owned(), egui::FontId::proportional(12.5), pal.text).size().x;
        let beside = r.width() - 38.0 - dg.size().x;
        let (room, resp) = if whole <= beside {
            ui.painter().galley(pos2(r.right() - 2.0 - dg.size().x, mid - dg.size().y / 2.0), dg, detail_color);
            (beside.max(1.0), resp)
        } else {
            ((r.width() - 34.0).max(1.0), resp.on_hover_text(dg.text()))
        };
        let name = egui::WidgetText::from(egui::RichText::new(crate::i18n::tr_name(&step.name)).size(12.5).color(pal.text))
            .into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::FontSelection::Default);
        let resp = if name.elided { resp.on_hover_text(crate::i18n::tr_name(&step.name)) } else { resp };
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, crate::i18n::tr_name(&step.name)));
        ui.painter().galley(pos2(r.left() + 32.0, mid - name.size().y / 2.0), name, pal.text);
        if resp.clicked() {
            *step_in_hand = if on { None } else { Some(step.id.clone()) };
        }
        // The step in hand: its notes, else what to draw, one muted line.
        if on {
            let line = c.notes.first().map(note_text).unwrap_or_else(|| if move_point { tr!("Click its new position on the map.").to_owned() } else if step.help.is_empty() { how(step.kind).to_owned() } else { format!("{} {}", crate::i18n::tr_name(&step.help), how(step.kind)) });
            let color = if c.notes.is_empty() { pal.weak } else { ui.visuals().warn_fg_color };
            ui.horizontal(|ui| {
                ui.add_space(32.0);
                ui.add(egui::Label::new(egui::RichText::new(line).small().color(color)).wrap());
            });
            ui.add_space(4.0);
        }
    }
    checks
}

/// The marks of village `v` on the map, each in its step's colour: roads
/// as lines (main ones wider), enclosures closed, zones as tinted cells,
/// points as rings. `hot` is the step in hand, drawn over the others.
pub fn draw_marks(painter: &egui::Painter, screen: &dyn Fn(f64, f64) -> Pos2, v: &Village, layout: &Layout, hot: Option<&str>) {
    let order = |id: &str| (Some(id) == hot) as u8;
    let roads = shown_roads(v, layout);
    let mut marks: Vec<_> = v.marks.iter().enumerate().filter_map(|(k, m)| Some((k, m, layout.step(&m.step)?))).collect();
    marks.sort_by_key(|(_, m, s)| (s.kind != Kind::Zone, order(&m.step)));
    for (k, m, step) in marks {
        let c = color_of(step);
        let dim = hot.is_some() && hot != Some(step.id.as_str());
        let c = if dim { c.gamma_multiply(0.55) } else { c };
        match &m.shape {
            Shape::Line(ps) => {
                // (A road as it is built, its points where they were clicked.)
                let handles: Vec<Pos2> = ps.iter().map(|p| screen(p[0] as f64 + 0.5, p[1] as f64 + 0.5)).collect();
                let pts: Vec<Pos2> = roads.get(&k).map_or_else(|| handles.clone(), |l| l.iter().map(|p| screen(p[0] as f64 + 0.5, p[1] as f64 + 0.5)).collect());
                let closed = step.kind == Kind::Enclosure && pts.len() >= 3;
                let width = match (step.kind, step.role.as_str()) {
                    (Kind::Road, "main") => 4.0,
                    (Kind::Road, _) => 2.5,
                    _ => 3.0,
                };
                let shadow = Color32::from_black_alpha(110);
                let mut all = pts.clone();
                if closed {
                    all.push(pts[0]);
                }
                painter.add(egui::Shape::line(all.clone(), egui::Stroke::new(width + 2.0, shadow)));
                if step.kind == Kind::Enclosure {
                    painter.add(egui::Shape::dashed_line(&all, egui::Stroke::new(width, c), 9.0, 5.0));
                } else {
                    painter.add(egui::Shape::line(all, egui::Stroke::new(width, c)));
                }
                for p in &handles {
                    painter.circle(*p, 3.0, c, egui::Stroke::new(1.0, shadow));
                }
            }
            Shape::Cells { size, cells } => {
                let fill = c.gamma_multiply(0.35);
                for cell in cells {
                    let a = screen((cell[0] * size) as f64, (cell[1] * size) as f64);
                    let b = screen(((cell[0] + 1) * size) as f64, ((cell[1] + 1) * size) as f64);
                    painter.rect_filled(egui::Rect::from_two_pos(a, b), 0.0, fill);
                }
                // Its edge: the sides of its cells with no cell beside them.
                let set: std::collections::HashSet<[i32; 2]> = cells.iter().copied().collect();
                let stroke = egui::Stroke::new(1.5, c);
                for cell in cells {
                    let [x, z] = *cell;
                    let corner = |dx: i32, dz: i32| screen(((x + dx) * size) as f64, ((z + dz) * size) as f64);
                    for (n, a, b) in [([x, z - 1], (0, 0), (1, 0)), ([x, z + 1], (0, 1), (1, 1)), ([x - 1, z], (0, 0), (0, 1)), ([x + 1, z], (1, 0), (1, 1))] {
                        if !set.contains(&n) {
                            painter.line_segment([corner(a.0, a.1), corner(b.0, b.1)], stroke);
                        }
                    }
                }
            }
            Shape::Point(p) => {
                let at = screen(p[0] as f64 + 0.5, p[1] as f64 + 0.5);
                painter.circle(at, 7.0, c.gamma_multiply(0.5), egui::Stroke::new(2.5, c));
                painter.circle_stroke(at, 8.5, egui::Stroke::new(1.0, Color32::from_black_alpha(110)));
            }
        }
    }
}

// ------------------------------------------------------------ the tools --

/// The size in blocks of a zone's painted cells.
pub const CELL: i32 = 4;
/// How near, in blocks, a point clicked joins a road or wall already drawn.
const SNAP: f64 = 5.0;

/// The cells of `CELL` blocks within `r` blocks of `c`.
pub fn disc(c: [f64; 2], r: f64) -> Vec<[i32; 2]> {
    let lo = |v: f64| ((v - r) / CELL as f64).floor() as i32;
    let hi = |v: f64| ((v + r) / CELL as f64).floor() as i32;
    let mut out = Vec::new();
    for x in lo(c[0])..=hi(c[0]) {
        for z in lo(c[1])..=hi(c[1]) {
            let m = [(x * CELL) as f64 + CELL as f64 / 2.0, (z * CELL) as f64 + CELL as f64 / 2.0];
            if (m[0] - c[0]).hypot(m[1] - c[1]) <= r + CELL as f64 * 0.35 {
                out.push([x, z]);
            }
        }
    }
    out
}

/// `p` joined to the roads and walls already drawn: to a point of theirs
/// within [`SNAP`] blocks, else onto one of their lines (a lane meeting a
/// main road), else as it is.
pub fn snap(v: &Village, layout: &Layout, p: [f64; 2]) -> [i32; 2] {
    let lines: Vec<&Vec<[i32; 2]>> = v.marks.iter().filter(|m| layout.step(&m.step).is_some_and(|s| matches!(s.kind, Kind::Road | Kind::Enclosure))).filter_map(|m| if let Shape::Line(l) = &m.shape { Some(l) } else { None }).collect();
    let f = |q: [i32; 2]| [q[0] as f64 + 0.5, q[1] as f64 + 0.5];
    let mut best: Option<(f64, [f64; 2])> = None;
    for q in lines.iter().flat_map(|l| l.iter()) {
        let d = (f(*q)[0] - p[0]).hypot(f(*q)[1] - p[1]);
        if d <= SNAP && best.is_none_or(|b| d < b.0) {
            best = Some((d, f(*q)));
        }
    }
    if best.is_none() {
        // (Roads as they are shown, their corners rounded.)
        let roads = shown_roads(v, layout);
        let walls = v.marks.iter().enumerate().filter(|(k, m)| !roads.contains_key(k) && layout.step(&m.step).is_some_and(|s| s.kind == Kind::Enclosure)).filter_map(|(_, m)| if let Shape::Line(l) = &m.shape { Some(l.iter().map(|q| [q[0] as f32, q[1] as f32]).collect::<Vec<_>>()) } else { None });
        for l in walls.chain(roads.values().cloned()) {
            let (dist, q) = massif_structures::village::plan::nearest(&l, [p[0] as f32 - 0.5, p[1] as f32 - 0.5]);
            if dist as f64 <= SNAP * 0.8 && best.is_none_or(|b| (dist as f64) < b.0) {
                best = Some((dist as f64, [q[0] as f64 + 0.5, q[1] as f64 + 0.5]));
            }
        }
    }
    let q = best.map_or(p, |b| b.1);
    [q[0].floor() as i32, q[1].floor() as i32]
}

/// Points of a line kept where it turns: those within `tol` blocks of the
/// straight line between their neighbours dropped (Douglas–Peucker), so
/// that a wall clicked round an area runs in clean straight lengths.
pub fn simplify(pts: &[[i32; 2]], tol: f64) -> Vec<[i32; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let f = |q: [i32; 2]| [q[0] as f64, q[1] as f64];
    let (a, b) = (f(pts[0]), f(pts[pts.len() - 1]));
    let mut far = (0.0, 0);
    for (k, q) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let q = f(*q);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        let dist = if len > 0.0 { ((q[0] - a[0]) * d[1] - (q[1] - a[1]) * d[0]).abs() / len } else { (q[0] - a[0]).hypot(q[1] - a[1]) };
        if dist > far.0 {
            far = (dist, k);
        }
    }
    if far.0 <= tol {
        return vec![pts[0], pts[pts.len() - 1]];
    }
    let mut left = simplify(&pts[..=far.1], tol);
    left.pop();
    left.extend(simplify(&pts[far.1..], tol));
    left
}

/// How the corners of `lines`, roads drawn for village `v`, are rounded on
/// the map, as when it is built: by its Curves, within its painted Area,
/// if any, and by its squares and gates.
fn curves_of<R>(v: &Village, lines: &[Vec<[i32; 2]>], f: impl FnOnce(f32, &dyn Fn(i32, i32) -> bool, &[[i32; 2]]) -> R) -> R {
    // (Of an Area of thousands of cells, those round the corners alone:
    // this runs at every frame.)
    let reach = massif_structures::village::plan::BEND as i32 + 2;
    let painted = v.marks.iter().find(|m| m.step == massif_structures::village::layout::AREA).and_then(|m| match &m.shape {
        Shape::Cells { size, cells } => {
            let size = (*size).max(1);
            let near = |c: &[i32; 2]| lines.iter().flatten().any(|p| (0..2).all(|i| c[i] * size <= p[i] + reach && (c[i] + 1) * size >= p[i] - reach));
            Some((size, cells.iter().filter(|c| near(c)).copied().collect::<std::collections::HashSet<[i32; 2]>>()))
        }
        _ => None,
    });
    let inside = |x: i32, z: i32| painted.as_ref().is_none_or(|(size, cells)| cells.contains(&[x.div_euclid(*size), z.div_euclid(*size)]));
    let meets: Vec<[i32; 2]> = v.marks.iter().filter_map(|m| if let Shape::Point(q) = m.shape { Some(q) } else { None }).collect();
    f(v.settings.curves.unwrap_or(0.0), &inside, &meets)
}

/// The lines the roads drawn for village `v` take as they are built, by
/// the index of their marks: their corners rounded by its Curves, each
/// still meeting those it met.
pub fn shown_roads(v: &Village, layout: &Layout) -> std::collections::HashMap<usize, Vec<[f32; 2]>> {
    let (at, lines): (Vec<usize>, Vec<Vec<[i32; 2]>>) = v.marks.iter().enumerate().filter_map(|(k, m)| match &m.shape {
        Shape::Line(ps) if ps.len() >= 2 && layout.step(&m.step).is_some_and(|s| s.kind == Kind::Road) => Some((k, ps.clone())),
        _ => None,
    }).unzip();
    at.into_iter().zip(curves_of(v, &lines, |amount, inside, meets| massif_structures::village::plan::round_roads(&lines, amount, inside, meets))).collect()
}

/// How far in blocks `p` is from mark `k` of village `v` as the map shows
/// it: a road's line in `roads` (see [`shown_roads`]) and its points.
fn distance_shown(v: &Village, roads: &std::collections::HashMap<usize, Vec<[f32; 2]>>, k: usize, p: [f64; 2]) -> f64 {
    let Some(m) = v.marks.get(k) else { return f64::INFINITY };
    match (&m.shape, roads.get(&k)) {
        (Shape::Line(ps), Some(line)) => {
            let line = massif_structures::village::plan::nearest(line, [p[0] as f32 - 0.5, p[1] as f32 - 0.5]).0 as f64;
            ps.iter().map(|q| distance(&Shape::Point(*q), p)).fold(line, f64::min)
        }
        _ => distance(&m.shape, p),
    }
}

/// How far in blocks `p` is from a road, wall or point drawn (a zone's
/// cells are never near).
pub fn distance(shape: &Shape, p: [f64; 2]) -> f64 {
    let f = |q: [i32; 2]| [q[0] as f64 + 0.5, q[1] as f64 + 0.5];
    let d_seg = |a: [f64; 2], b: [f64; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        let t = if len2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
        (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
    };
    match shape {
        Shape::Line(l) if l.len() >= 2 => l.windows(2).map(|w| d_seg(f(w[0]), f(w[1]))).fold(f64::INFINITY, f64::min),
        Shape::Line(l) => l.first().map_or(f64::INFINITY, |q| d_seg(f(*q), f(*q))),
        Shape::Point(q) => d_seg(f(*q), f(*q)),
        Shape::Cells { .. } => f64::INFINITY,
    }
}

/// The first mark of village `v` within `reach` blocks of `p`, by index.
pub fn mark_at(v: &Village, layout: Option<&Layout>, p: [f64; 2], reach: f64) -> Option<usize> {
    let roads = layout.map(|l| shown_roads(v, l)).unwrap_or_default();
    (0..v.marks.len()).find(|&k| distance_shown(v, &roads, k, p) <= reach)
}

/// The mark of step `step` nearest `p` within `reach` blocks, by index.
pub fn nearest(v: &Village, layout: &Layout, step: &str, p: [f64; 2], reach: f64) -> Option<usize> {
    let roads = shown_roads(v, layout);
    v.marks.iter().enumerate().filter(|(_, m)| m.step == step).map(|(k, _)| (k, distance_shown(v, &roads, k, p))).filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
}

/// Paint (or, `erase`, rub out) `cells` into zone step `step` of village
/// `v`: one mark of cells for the step, cells painted taken from the
/// village's other zones (the last painted wins; its area apart), marks
/// left empty gone.
pub fn paint(v: &mut Village, layout: &Layout, step: &str, cells: &std::collections::BTreeSet<[i32; 2]>, erase: bool) {
    use massif_core::settlements::Mark;
    // (The village's area is painted apart from its districts, which lie
    // in it: neither takes the other's cells.)
    let area = layout.step(step).is_some_and(|s| s.role == massif_structures::village::layout::AREA);
    let zones: Vec<String> = layout.steps.iter().filter(|s| s.kind == Kind::Zone && (s.role == massif_structures::village::layout::AREA) == area).map(|s| s.id.clone()).collect();
    for m in v.marks.iter_mut().filter(|m| zones.contains(&m.step)) {
        if let Shape::Cells { size, cells: have } = &mut m.shape
            && *size == CELL
            && erase == (m.step == step)
        {
            have.retain(|c| !cells.contains(c));
        }
    }
    if !erase {
        match v.marks.iter_mut().find(|m| m.step == step && matches!(m.shape, Shape::Cells { size, .. } if size == CELL)) {
            Some(Mark { shape: Shape::Cells { cells: have, .. }, .. }) => {
                let mut all: std::collections::BTreeSet<[i32; 2]> = have.iter().copied().collect();
                all.extend(cells.iter().copied());
                *have = all.into_iter().collect();
            }
            _ => v.marks.push(Mark { step: step.to_owned(), shape: Shape::Cells { size: CELL, cells: cells.iter().copied().collect() } }),
        }
    }
    v.marks.retain(|m| !matches!(&m.shape, Shape::Cells { cells, .. } if cells.is_empty()));
}

/// A line of step `step` ended with `points`: kept as a mark of village
/// `v` if it is one (an enclosure of three points or more, closed and
/// simplified; a road of two or more). Whether it was.
pub fn end_line(v: &mut Village, step: &Step, points: &[[i32; 2]]) -> bool {
    let mut pts: Vec<[i32; 2]> = points.to_vec();
    pts.dedup();
    let pts = match step.kind {
        Kind::Enclosure => {
            if pts.len() >= 3 && pts.first() == pts.last() {
                pts.pop();
            }
            let mut closed = pts.clone();
            if let Some(f) = pts.first() {
                closed.push(*f);
            }
            let mut s = simplify(&closed, 1.5);
            s.pop();
            if s.len() < 3 {
                return false;
            }
            s
        }
        _ => {
            if pts.len() < 2 {
                return false;
            }
            pts
        }
    };
    v.marks.push(massif_core::settlements::Mark { step: step.id.clone(), shape: Shape::Line(pts) });
    true
}

/// A road, wall or point selected, outlined in the accent, its points
/// marked.
pub fn draw_selected(painter: &egui::Painter, screen: &dyn Fn(f64, f64) -> Pos2, v: &Village, layout: Option<&Layout>, k: usize, accent: Color32) {
    let Some(shape) = v.marks.get(k).map(|m| &m.shape) else { return };
    let at = |q: [i32; 2]| screen(q[0] as f64 + 0.5, q[1] as f64 + 0.5);
    let shadow = Color32::from_black_alpha(140);
    match shape {
        Shape::Line(l) => {
            let handles: Vec<Pos2> = l.iter().map(|q| at(*q)).collect();
            let pts: Vec<Pos2> = layout.and_then(|y| shown_roads(v, y).remove(&k)).map_or_else(|| handles.clone(), |l| l.iter().map(|q| screen(q[0] as f64 + 0.5, q[1] as f64 + 0.5)).collect());
            painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(7.0, shadow)));
            painter.add(egui::Shape::line(pts, egui::Stroke::new(3.0, accent)));
            for p in handles {
                painter.circle(p, 4.0, Color32::WHITE, egui::Stroke::new(1.5, accent));
            }
        }
        Shape::Point(q) => {
            painter.circle_stroke(at(*q), 9.0, egui::Stroke::new(4.0, shadow));
            painter.circle_stroke(at(*q), 9.0, egui::Stroke::new(2.0, accent));
        }
        Shape::Cells { .. } => {}
    }
}

/// What the step in hand draws as it is drawn: the road or wall clicked so
/// far (`line`) and on to the pointer, snapped as a click would be; a
/// zone's brush round the pointer, and the cells of the stroke under way
/// (`paint`: whether it rubs out, and the cells).
#[allow(clippy::too_many_arguments)]
pub fn draw_in_hand(painter: &egui::Painter, screen: &dyn Fn(f64, f64) -> Pos2, v: &Village, layout: &Layout, step: &Step, line: &[[i32; 2]], hover: Option<(f64, f64)>, radius: f64, paint: Option<(bool, &std::collections::BTreeSet<[i32; 2]>)>) {
    let c = color_of(step);
    let shadow = Color32::from_black_alpha(110);
    match step.kind {
        Kind::Road | Kind::Enclosure => {
            let at = |p: [f32; 2]| screen(p[0] as f64 + 0.5, p[1] as f64 + 0.5);
            let mut points = line.to_vec();
            let next = hover.map(|(x, z)| snap(v, layout, [x, z]));
            if let Some(q) = next {
                painter.circle(at([q[0] as f32, q[1] as f32]), 4.0, c, egui::Stroke::new(1.0, shadow));
                if !points.is_empty() {
                    points.push(q);
                }
            }
            // (A road with its corners rounded, as it will be.)
            let points = [points];
            let pts: Vec<Pos2> = if step.kind == Kind::Road {
                curves_of(v, &points, |amount, inside, meets| massif_structures::village::plan::curve(&points[0], amount, inside, meets)).into_iter().map(at).collect()
            } else {
                points[0].iter().map(|p| at([p[0] as f32, p[1] as f32])).collect()
            };
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(5.0, shadow)));
                painter.add(egui::Shape::dashed_line(&pts, egui::Stroke::new(3.0, c), 8.0, 4.0));
            }
            for p in line {
                painter.circle(at([p[0] as f32, p[1] as f32]), 3.5, c, egui::Stroke::new(1.0, shadow));
            }
        }
        Kind::Zone => {
            if let Some((erase, cells)) = paint {
                let fill = if erase { Color32::from_black_alpha(90) } else { c.gamma_multiply(0.45) };
                for cell in cells {
                    let a = screen((cell[0] * CELL) as f64, (cell[1] * CELL) as f64);
                    let b = screen(((cell[0] + 1) * CELL) as f64, ((cell[1] + 1) * CELL) as f64);
                    painter.rect_filled(egui::Rect::from_two_pos(a, b), 0.0, fill);
                }
            }
            if let Some((x, z)) = hover {
                let centre = screen(x, z);
                let r = (screen(x + radius, z).x - centre.x).abs();
                painter.circle_stroke(centre, r, egui::Stroke::new(2.5, shadow));
                painter.circle_stroke(centre, r, egui::Stroke::new(1.5, c));
            }
        }
        Kind::Point => {
            if let Some((x, z)) = hover {
                let q = snap(v, layout, [x, z]);
                let at = screen(q[0] as f64 + 0.5, q[1] as f64 + 0.5);
                painter.circle_stroke(at, 7.0, egui::Stroke::new(2.0, c));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_clicked_round_keeps_its_corners() {
        let pts = [[0, 0], [10, 1], [20, 0], [20, 10], [21, 20], [0, 20], [0, 0]];
        assert_eq!(simplify(&pts, 1.5), vec![[0, 0], [20, 0], [21, 20], [0, 20], [0, 0]]);
    }

    #[test]
    fn a_brush_disc_covers_its_radius_in_cells() {
        let cells = disc([50.0, 50.0], 10.0);
        // About π·10² blocks, in cells of 16.
        assert!((18..=30).contains(&cells.len()), "{}", cells.len());
        assert!(cells.contains(&[12, 12]));
        assert!(!cells.contains(&[9, 9]));
    }
}
