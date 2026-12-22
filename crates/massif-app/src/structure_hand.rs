//! Buildings placed by hand, changed on the map and in the 3D views: one
//! clicked or several (⇧ click, ⇧ drag), carried with the pointer, turned,
//! mirrored, spread from their middle, raised, set back on the ground,
//! copied, the land under them levelled or a foundation built. A box round
//! those selected holds the handles. The work is [`massif_structures::hand`]'s;
//! what it leaves shows as it is made ([`crate::structure_ghost`]). Villages
//! are the settlements' ([`crate::settlements_ui`]) and are built again
//! instead.

use crate::doc::Document;
use crate::path_3d::{Sight, Taken};
use crate::structure_ghost::Want;
use crate::structure_tool::{Gesture, label};
use crate::theme::{self, Icon, Palette};
use crate::tools::{Feedback, Tool, ToolState};
use egui::{Color32, PointerButton, Pos2, Rect, Response, Stroke, StrokeKind, Ui, vec2};
use massif_core::structures::Structure;
use massif_structures::hand::{self, Ask, Change, Hand, Stand};
use massif_structures::placed::Recipe;
use massif_structures::vanilla::Height;

/// How far the turning handle stands out of the box, on the screen.
const OUT: f32 = 24.0;

/// How near a handle takes the pointer, on the screen.
const NEAR: f32 = 11.0;

/// A drag of those selected, in blocks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    /// Carried along by the pointer.
    Carry { from: (f64, f64), to: (f64, f64) },
    /// The handle over the box, turned round its middle (radians).
    Spin { centre: (f64, f64), from: f64, now: f64 },
    /// A corner pulled out or in: how far from the middle.
    Spread { centre: (f64, f64), from: f64, now: f64 },
    /// A rectangle that takes those it touches.
    Lasso { from: (f64, f64), to: (f64, f64) },
}

/// The numbers of those selected, the last one clicked first: none, unless
/// they are buildings placed by hand.
pub fn group(doc: &Document, tools: &ToolState) -> Vec<u32> {
    let Some(last) = tools.structure.selected else { return Vec::new() };
    let all = &doc.dimension().structures;
    let ours = |id: u32| all.iter().any(|s| s.id == id && hand::takes(s));
    if !ours(last) {
        return Vec::new();
    }
    let mut out = vec![last];
    if tools.structure.group.contains(&last) {
        out.extend(tools.structure.group.iter().copied().filter(|&id| id != last && ours(id)));
    }
    out
}

fn of_group<'a>(doc: &'a Document, ids: &'a [u32]) -> impl Iterator<Item = &'a Structure> {
    doc.dimension().structures.iter().filter(|s| ids.contains(&s.id)).map(|s| &**s)
}

fn select(tools: &mut ToolState, ids: Vec<u32>) {
    tools.structure.selected = ids.first().copied();
    tools.structure.group = ids;
}

/// The building placed by hand at column `(x, z)`, the last placed first.
pub fn hit(doc: &Document, x: i32, z: i32) -> Option<u32> {
    doc.dimension().structures.iter().rev().find(|s| s.columns().contains(x, z) && hand::takes(s)).map(|s| s.id)
}

/// The point they turn about: their middle, the same through a turn whose
/// box has no middle on a block, so that four turns bring them back.
fn pivot(doc: &Document, tools: &ToolState, ids: &[u32]) -> [i32; 2] {
    let p = hand::bounds(of_group(doc, ids)).map_or([1, 1], |b| b.1);
    match tools.structure.rt.pivot() {
        Some((of, q)) if of.len() == ids.len() && ids.iter().all(|i| of.contains(i)) && (p[0] - q[0]).abs() <= 2 && (p[1] - q[1]).abs() <= 2 => q,
        _ => p,
    }
}

/// Ask for `change` of those selected, as one step to undo.
fn ask(doc: &Document, tools: &mut ToolState, change: Change) -> Feedback {
    let ids = group(doc, tools);
    if ids.is_empty() || change.is_none() {
        return None;
    }
    let pivot = pivot(doc, tools, &ids);
    tools.structure.rt.set_pivot(ids.clone(), [pivot[0] + 2 * change.shift[0], pivot[1] + 2 * change.shift[1]]);
    tools.structure.rt.ask(Ask::Change(ids, Change { pivot, ..change }));
    None
}

/// Turn those selected `turns` quarters clockwise.
pub fn turn(doc: &Document, tools: &mut ToolState, turns: u8) -> Feedback {
    ask(doc, tools, Change { turns, ..Change::default() })
}

/// Whether R turns something of this tool rather than the map's light.
pub fn takes_r(tools: &ToolState) -> bool {
    match tools.tool {
        Tool::Structure => !crate::settlements_ui::laying(tools) && !tools.structure.village,
        Tool::Building => tools.building.selected.is_some(),
        Tool::BuildingPlace => true,
        Tool::Selection => tools.structure.selected.is_some() || tools.building.selected.is_some() || !tools.settle.selected.is_empty(),
        _ => false,
    }
}

/// The keys of the tool, wherever the pointer is: R turns the one in hand
/// (or, away from free land, those selected) clockwise, ⇧ R the other way;
/// Esc lets a drag go, then what is selected.
pub fn keys(ctx: &egui::Context, doc: &Document, tools: &mut ToolState) -> Feedback {
    use crate::keymap::{Action, take};
    if !matches!(tools.tool, Tool::Structure | Tool::Selection) || crate::settlements_ui::laying(tools) {
        return None;
    }
    let ids = group(doc, tools);
    if tools.tool == Tool::Selection && ids.is_empty() || tools.structure.village && ids.is_empty() {
        return None;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && tools.tool == Tool::Structure {
        if !tools.structure.rt.drop_gesture() {
            select(tools, Vec::new());
        }
        return None;
    }
    // (The Selection tool's own keys turn one with the bare R too.)
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::R));
    let turns = if take(ctx, Action::ObjectTurn).is_some() {
        1
    } else if take(ctx, Action::ObjectTurnBack).is_some() {
        3
    } else {
        return None;
    };
    let placing = tools.tool == Tool::Structure && !tools.structure.village && (ids.is_empty() || tools.structure.rt.hovered().is_some());
    if placing {
        // (Drawn, the game's own say how they stand only once assembled.)
        let now = if tools.structure.schematic.is_some() { hand::turn_now(tools.structure.turn, tools.structure.seed) } else { tools.structure.turn.unwrap_or(0) };
        tools.structure.turn = Some((now + turns) % 4);
        ctx.request_repaint();
        return None;
    }
    tools.structure.rt.rest(ctx.input(|i| i.pointer.latest_pos()));
    turn(doc, tools, turns)
}

/// The handles of the box round those selected, on the screen: its corners
/// north-west first, clockwise, and the one that turns it.
struct Handles {
    corners: [Pos2; 4],
    turn: Pos2,
    centre: (f64, f64),
}

/// A place on the screen: a column, and a height for the 3D views.
type Screen<'a> = &'a dyn Fn((f32, f32), f32) -> Option<Pos2>;

fn box_of(doc: &Document, ids: &[u32]) -> Option<([i32; 4], f32)> {
    let (b, _) = hand::bounds(of_group(doc, ids))?;
    let line = of_group(doc, ids).map(|s| Hand::kept(s).map_or(s.min[1] + 1, |h| h.line)).max()?;
    Some((b, line as f32))
}

fn handles(b: [f64; 4], line: f32, screen: Screen) -> Option<Handles> {
    let at = |x: f64, z: f64| screen((x as f32, z as f32), line);
    let corners = [at(b[0], b[1])?, at(b[2], b[1])?, at(b[2], b[3])?, at(b[0], b[3])?];
    let centre = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let (middle, top) = (at(centre.0, centre.1)?, at(centre.0, b[1])?);
    let out = (top - middle).normalized();
    let out = if out == vec2(0.0, 0.0) { vec2(0.0, -1.0) } else { out };
    Some(Handles { corners, turn: top + out * OUT, centre })
}

/// The pointer pressed at `at` (blocks; `pointer` on the screen): a handle
/// of the box, a building, or with ⇧ one more of them. None: not for this.
pub fn press(doc: &Document, tools: &mut ToolState, at: (f64, f64), pointer: Pos2, screen: Screen, under: Option<u32>, shift: bool) -> Option<Feedback> {
    let mut ids = group(doc, tools);
    if let Some((b, line)) = box_of(doc, &ids)
        && let Some(h) = handles(b.map(f64::from), line, screen)
    {
        let away = |c: (f64, f64)| ((at.0 - c.0).powi(2) + (at.1 - c.1).powi(2)).sqrt().max(1.0);
        if h.turn.distance(pointer) <= NEAR {
            let a = (at.1 - h.centre.1).atan2(at.0 - h.centre.0);
            tools.structure.rt.set_gesture(Some(Gesture::Hand(Drag::Spin { centre: h.centre, from: a, now: a })));
            return Some(None);
        }
        if ids.len() > 1 && h.corners.iter().any(|c| c.distance(pointer) <= NEAR) {
            let d = away(h.centre);
            tools.structure.rt.set_gesture(Some(Gesture::Hand(Drag::Spread { centre: h.centre, from: d, now: d })));
            return Some(None);
        }
    }
    let Some(id) = under else {
        // ⇧ and a drag over free land: those the rectangle touches.
        if shift && tools.tool == Tool::Structure && !tools.structure.village {
            tools.structure.rt.set_gesture(Some(Gesture::Hand(Drag::Lasso { from: at, to: at })));
            return Some(None);
        }
        return None;
    };
    if shift {
        match ids.iter().position(|i| *i == id) {
            Some(k) => {
                ids.remove(k);
            }
            None => ids.insert(0, id),
        }
        let n = ids.len();
        select(tools, ids);
        return Some((n > 1).then(|| trn!("{n} building selected", "{n} buildings selected", n = n)));
    }
    let known = ids.contains(&id);
    if !known {
        select(tools, vec![id]);
    }
    tools.structure.rt.set_gesture(Some(Gesture::Hand(Drag::Carry { from: at, to: at })));
    let name = of_group(doc, &[id]).next().map(|s| crate::i18n::tr_name(&s.name).to_owned()).unwrap_or_default();
    Some((!known).then(|| tr!("{name} selected: drag it to move it, R turns it, ⇧ click takes more", name)))
}

/// The pointer, held, at `at`.
pub fn drag(d: &mut Drag, at: (f64, f64)) {
    match d {
        Drag::Carry { to, .. } | Drag::Lasso { to, .. } => *to = at,
        Drag::Spin { centre, now, .. } => *now = (at.1 - centre.1).atan2(at.0 - centre.0),
        Drag::Spread { centre, now, .. } => *now = ((at.0 - centre.0).powi(2) + (at.1 - centre.1).powi(2)).sqrt().max(1.0),
    }
}

/// What a drag does to those selected.
fn change_of(d: &Drag) -> Change {
    match *d {
        Drag::Carry { from, to } => Change { shift: [(to.0 - from.0).round() as i32, (to.1 - from.1).round() as i32], ..Change::default() },
        Drag::Spin { from, now, .. } => Change { turns: ((now - from) / std::f64::consts::FRAC_PI_2).round().rem_euclid(4.0) as u8, ..Change::default() },
        // In steps of a twentieth, so that it holds still under the hand.
        Drag::Spread { from, now, .. } => Change { spread: ((now / from * 20.0).round() / 20.0).clamp(0.2, 8.0) as f32, ..Change::default() },
        Drag::Lasso { .. } => Change::default(),
    }
}

/// The pointer let go.
pub fn release(doc: &Document, tools: &mut ToolState, d: Drag) -> Feedback {
    if let Drag::Lasso { from, to } = d {
        let r = massif_core::BlockRect::new(from.0.min(to.0).floor() as i32, from.1.min(to.1).floor() as i32, from.0.max(to.0).ceil() as i32, from.1.max(to.1).ceil() as i32);
        let mut ids = group(doc, tools);
        for s in doc.dimension().structures.iter().rev() {
            let c = s.columns().intersect(&r);
            if !c.is_empty() && !ids.contains(&s.id) && hand::takes(s) {
                ids.push(s.id);
            }
        }
        let n = ids.len();
        select(tools, ids);
        return (n > 0).then(|| trn!("{n} building selected", "{n} buildings selected", n = n));
    }
    ask(doc, tools, change_of(&d))
}

/// Take those selected away, the land they levelled given back, as one step
/// to undo.
pub fn remove(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let ids = group(doc, tools);
    if ids.len() < 2 {
        return crate::structure_tool::remove(doc, tools, *ids.first()?);
    }
    let (n, dim) = (ids.len(), doc.dim);
    doc.history.begin(trn!("Remove {n} building", "Remove {n} buildings", n = n), dim);
    hand::apply(&mut doc.history.edit(&mut doc.world, 0), &hand::Laid { built: Vec::new(), gone: ids });
    doc.commit();
    select(tools, Vec::new());
    Some(trn!("{n} building taken away", "{n} buildings taken away", n = n))
}

/// What the views are to show of what the tool is about to do; `hover` is
/// the free column under the pointer.
pub fn wanted(doc: &Document, tools: &ToolState) -> Want {
    let rt = &tools.structure.rt;
    if !matches!(tools.tool, Tool::Structure | Tool::Selection) || crate::settlements_ui::laying(tools) {
        return Want::Nothing;
    }
    if rt.is_busy() {
        return Want::Keep;
    }
    match rt.gesture() {
        Some(Gesture::Hand(d)) => {
            let (c, ids) = (change_of(&d), group(doc, tools));
            if c.is_none() || ids.is_empty() { Want::Nothing } else { Want::Show(Ask::Change(ids.clone(), Change { pivot: pivot(doc, tools, &ids), ..c })) }
        }
        Some(Gesture::Place { from, .. }) if !tools.structure.village => new_at(tools, from.0.floor() as i32, from.1.floor() as i32),
        Some(_) => Want::Nothing,
        None => match rt.hovered() {
            Some((x, z)) if tools.tool == Tool::Structure && !tools.structure.village => new_at(tools, x, z),
            _ => Want::Nothing,
        },
    }
}

/// One placed at `(x, z)`, if it shows: those that go under the land do not.
fn new_at(tools: &ToolState, x: i32, z: i32) -> Want {
    let s = &tools.structure;
    let deep = s.schematic.is_none() && matches!(s.kind().height, Height::Depth(_));
    if deep || s.schematic.is_none() && s.rt.library().is_none() { Want::Nothing } else { Want::Show(s.asked(x, z)) }
}

/// What the map's history calls `ask`.
pub fn step_name(laid: &hand::Laid, ask: &Ask) -> String {
    let name = laid.built.first().map(|b| crate::i18n::tr_name(&b.structure.name).to_owned()).unwrap_or_default();
    let Ask::Change(_, c) = ask else { return tr!("Place {name}", name) };
    let n = laid.built.len();
    let what = if n > 1 { trn!("{n} building", "{n} buildings", n = n) } else { name };
    if c.copy {
        tr!("Duplicate {what}", what)
    } else if c.mirror {
        tr!("Mirror {what}", what)
    } else if c.turns > 0 {
        tr!("Turn {what}", what)
    } else if c.spread != 1.0 {
        tr!("Spread {what}", what)
    } else if c.shift != [0; 2] {
        tr!("Move {what}", what)
    } else {
        tr!("Set {what} on the land", what)
    }
}

/// The settings of those selected.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    use crate::panels::hint;
    use crate::widgets::{button, button_group, row, well};
    let ids = group(doc, tools);
    let Some(first) = of_group(doc, &ids[..1.min(ids.len())]).next() else { return };
    let ground = Hand::kept(first);
    let (stand, material) = ground.as_ref().map_or((if first.ground.is_empty() { Stand::Leave } else { Stand::Level }, String::new()), |h| (h.stand, h.material.clone()));
    let deep = matches!(hand::recipe_of(first), Some(Recipe::Game { kind, .. }) if massif_structures::vanilla::kind(&kind).is_some_and(|k| matches!(k.height, Height::Depth(_))));
    let mut change: Option<Change> = None;
    ui.horizontal_wrapped(|ui| {
        if button(ui, theme::with_icon(Icon::RotateCw, tr!("Turn"))).on_hover_text(tr!("A quarter turn clockwise: R. The other way: ⇧ R")).clicked() {
            change = Some(Change { turns: 1, ..Change::default() });
        }
        if button(ui, theme::with_icon(Icon::FlipHorizontal, tr!("Mirror"))).clicked() {
            change = Some(Change { mirror: true, ..Change::default() });
        }
        if button(ui, theme::with_icon(Icon::Copy, tr!("Duplicate"))).on_hover_text(tr!("The same beside, selected")).clicked()
            && let Some((b, _)) = hand::bounds(of_group(doc, &ids))
        {
            change = Some(Change { copy: true, shift: [b[2] - b[0] + 2, 0], ..Change::default() });
        }
        if !deep && button(ui, theme::with_icon(Icon::ArrowDownToLine, tr!("On the ground"))).on_hover_text(tr!("Each back on the land as it is now under it")).clicked() {
            change = Some(Change { align: true, ..Change::default() });
        }
    });
    well(ui, |ui| {
        row(ui, tr!("Height"), |ui| {
            if button(ui, theme::with_icon(Icon::ArrowUp, "")).on_hover_text(tr!("A block up")).clicked() {
                change = Some(Change { up: 1, ..Change::default() });
            }
            if button(ui, theme::with_icon(Icon::ArrowDown, "")).on_hover_text(tr!("A block down")).clicked() {
                change = Some(Change { up: -1, ..Change::default() });
            }
        });
        if !deep && stand == Stand::Found {
            row(ui, tr!("Foundation"), |ui| {
                if let Some(m) = material_combo(ui, "selected foundation", &material) {
                    change = Some(Change { stand: Some((Stand::Found, m)), ..Change::default() });
                }
            });
        }
    });
    if !deep {
        ui.label(egui::RichText::new(tr!("The land under it")).small().weak());
        if let Some(s) = stand_group(ui, "selected land", stand, true, button_group) {
            change = Some(Change { stand: Some((s, material.clone())), ..Change::default() });
        }
    }
    hint(ui, tr!("Drag to move, the handle over the box to turn, its corners to spread several. ⇧ click takes one more, ⇧ drag those of a rectangle."));
    if let Some(c) = change
        && let Some(note) = ask(doc, tools, c)
    {
        tools.structure.rt.say(note);
    }
}

/// How the land under a building is made: the one picked.
pub fn stand_group(ui: &mut Ui, id: &str, now: Stand, levels: bool, group: impl Fn(&mut Ui, &str, &[&str], &[bool]) -> Option<usize>) -> Option<Stand> {
    let mut all = vec![(Stand::Level, tr!("Flatten")), (Stand::Found, tr!("Foundation")), (Stand::Leave, tr!("Leave as is"))];
    if !levels {
        all.remove(0);
    }
    let labels: Vec<&str> = all.iter().map(|a| a.1).collect();
    let on: Vec<bool> = all.iter().map(|a| a.0 == now).collect();
    let picked = group(ui, id, &labels, &on).map(|k| all[k].0);
    crate::panels::hint(
        ui,
        match now {
            Stand::Level => tr!("The land is raised or cut to its floor, sloping back round it."),
            Stand::Found => tr!("Walls go down from it to the land; what would come in is cut."),
            Stand::Leave => tr!("The land stays as it is."),
        },
    );
    picked.filter(|s| *s != now)
}

/// The blocks a foundation is offered in (none: the building's own stone).
fn materials() -> [(&'static str, &'static str); 8] {
    [
        ("", tr!("Its own stone")),
        ("minecraft:cobblestone", tr!("Cobblestone")),
        ("minecraft:mossy_cobblestone", tr!("Mossy cobblestone")),
        ("minecraft:stone_bricks", tr!("Stone bricks")),
        ("minecraft:deepslate_bricks", tr!("Deepslate bricks")),
        ("minecraft:sandstone", tr!("Sandstone")),
        ("minecraft:blackstone", tr!("Blackstone")),
        ("minecraft:dirt", tr!("Dirt")),
    ]
}

/// A menu of the foundation's blocks: the one picked.
pub fn material_combo(ui: &mut Ui, id: &str, now: &str) -> Option<String> {
    let all = materials();
    let shown = all.iter().find(|m| m.0 == now).map_or(now, |m| m.1);
    let mut picked = None;
    crate::widgets::combo(id.to_owned()).selected_text(shown).width((ui.available_width() * 0.72).min(190.0)).show_ui(ui, |ui| {
        for (block, name) in all {
            if ui.selectable_label(block == now, name).clicked() && block != now {
                picked = Some(block.to_owned());
            }
        }
    });
    picked
}

/// Draw the box round those selected, its handles, and what a drag makes of
/// it.
pub fn draw(painter: &egui::Painter, pal: &Palette, screen: Screen, doc: &Document, tools: &ToolState) {
    let drag = match tools.structure.rt.gesture() {
        Some(Gesture::Hand(d)) => Some(d),
        _ => None,
    };
    if let Some(Drag::Lasso { from, to }) = drag {
        let q = [(from.0, from.1), (to.0, from.1), (to.0, to.1), (from.0, to.1)].map(|p| screen((p.0 as f32, p.1 as f32), ground_line(doc, p)));
        if let [Some(a), Some(b), Some(c), Some(d)] = q {
            painter.add(egui::Shape::convex_polygon(vec![a, b, c, d], pal.accent.gamma_multiply(0.12), Stroke::new(1.5, pal.accent)));
        }
        return;
    }
    let ids = group(doc, tools);
    let Some((b, line)) = box_of(doc, &ids) else { return };
    let c = drag.as_ref().map(change_of).unwrap_or_default();
    // The box as the drag leaves it.
    let mut b = b.map(f64::from);
    let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let mut half = [(b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0];
    if c.turns % 2 == 1 {
        half.swap(0, 1);
    }
    if c.spread != 1.0 {
        half = half.map(|h| h * c.spread as f64);
    }
    let mid = [mid[0] + c.shift[0] as f64, mid[1] + c.shift[1] as f64];
    if drag.is_some() {
        b = [mid[0] - half[0], mid[1] - half[1], mid[0] + half[0], mid[1] + half[1]];
    }
    // (Its own outline round each, when they are several.)
    if ids.len() > 1 && drag.is_none() {
        for s in of_group(doc, &ids) {
            let r = s.columns();
            let y = Hand::kept(s).map_or(s.min[1] + 1, |h| h.line) as f32;
            outline(painter, [(r.x0, r.z0), (r.x1, r.z0), (r.x1, r.z1), (r.x0, r.z1)].map(|p| screen((p.0 as f32, p.1 as f32), y)), Stroke::new(1.0, pal.accent.gamma_multiply(0.7)));
        }
    }
    let Some(h) = handles(b, line, screen) else { return };
    outline(painter, h.corners.map(Some), Stroke::new(2.0, pal.accent));
    let dark = Stroke::new(1.0, Color32::from_black_alpha(160));
    if !matches!(drag, Some(Drag::Carry { .. })) {
        painter.line_segment([h.corners[0] + (h.corners[1] - h.corners[0]) * 0.5, h.turn], Stroke::new(1.5, pal.accent));
        painter.circle(h.turn, 6.0, pal.accent, dark);
        if ids.len() > 1 {
            for p in h.corners {
                let r = Rect::from_center_size(p, vec2(9.0, 9.0));
                painter.rect_filled(r, theme::TILE_RADIUS / 4, pal.accent);
                painter.rect_stroke(r, theme::TILE_RADIUS / 4, dark, StrokeKind::Outside);
            }
        }
    }
    let low = h.corners.iter().fold(h.corners[0], |a, p| Pos2::new(a.x.min(p.x), a.y.max(p.y)));
    let text = match drag {
        Some(Drag::Carry { .. }) => format!("{:+} · {:+}", c.shift[0], c.shift[1]),
        Some(Drag::Spin { .. }) => format!("{}°", c.turns as u32 * 90),
        Some(Drag::Spread { .. }) => format!("{:.0} %", c.spread * 100.0),
        _ if ids.len() > 1 => trn!("{n} building", "{n} buildings", n = ids.len()),
        _ => return,
    };
    label(painter, low + vec2(0.0, 6.0), &text);
}

fn outline(painter: &egui::Painter, q: [Option<Pos2>; 4], stroke: Stroke) {
    if let [Some(a), Some(b), Some(c), Some(d)] = q {
        painter.add(egui::Shape::closed_line(vec![a, b, c, d], Stroke::new(stroke.width + 1.5, Color32::from_black_alpha(90))));
        painter.add(egui::Shape::closed_line(vec![a, b, c, d], stroke));
    }
}

fn ground_line(doc: &Document, p: (f64, f64)) -> f32 {
    massif_core::ops::height_at(doc.dimension(), 0, p.0.floor() as i32, p.1.floor() as i32, massif_core::ops::Surface::Top).unwrap_or(64.0)
}

/// Whether the tool works in a 3D view.
pub fn active_3d(tools: &ToolState, walking: bool) -> bool {
    tools.tool == Tool::Structure && !walking && tools.filter_pick.is_none() && !crate::settlements_ui::laying(tools)
}

/// Where the ray through `p` meets height `y`.
fn on_plane(sight: &Sight, p: Pos2, y: f64) -> Option<(f64, f64)> {
    use glam::DVec3;
    let (eye, target) = (DVec3::from(sight.eye), DVec3::from(sight.target));
    let f = (target - eye).normalize();
    let s = f.cross(DVec3::Y).normalize();
    let u = s.cross(f);
    let k = (sight.fov as f64 * 0.5).tan() / (sight.rect.height() as f64 * 0.5);
    let d = f + s * ((p.x - sight.rect.center().x) as f64 * k) - u * ((p.y - sight.rect.center().y) as f64 * k);
    let t = (y - eye.y) / d.y;
    (t.is_finite() && t > 0.0 && t < 1e5).then_some((eye.x + d.x * t, eye.z + d.z * t))
}

/// The building placed by hand whose box is under `p`, the nearest.
fn hit_3d(doc: &Document, sight: &Sight, p: Pos2) -> Option<u32> {
    let near = |s: &Structure| {
        let mid = [(s.min[0] + s.max[0]) as f64 / 2.0, s.max[1] as f64, (s.min[2] + s.max[2]) as f64 / 2.0];
        (0..3).map(|k| (mid[k] - sight.eye[k]).powi(2)).sum::<f64>()
    };
    let over = |s: &Structure| {
        let line = Hand::kept(s).map_or(s.min[1], |h| h.line - 1).max(s.min[1]);
        // Through the box: where the ray is at its two heights, and between.
        let (Some(a), b) = (on_plane(sight, p, line as f64), on_plane(sight, p, s.max[1] as f64 + 1.0)) else { return false };
        let b = b.unwrap_or(a);
        let c = s.columns();
        (0..=32).any(|k| {
            let t = k as f64 / 32.0;
            c.contains((a.0 + (b.0 - a.0) * t).floor() as i32, (a.1 + (b.1 - a.1) * t).floor() as i32)
        })
    };
    doc.dimension().structures.iter().filter(|s| over(s) && hand::takes(s)).min_by(|a, b| near(a).total_cmp(&near(b))).map(|s| s.id)
}

/// The pointer of a frame over a 3D view, before the camera takes what is
/// left; `land` is where it meets the land.
#[allow(clippy::too_many_arguments)]
pub fn pointer_3d(ui: &Ui, response: &Response, sight: Sight, doc: &mut Document, tools: &mut ToolState, land: &dyn Fn(&Document, Pos2) -> Option<[f64; 3]>, feedback: &mut Option<String>) -> Taken {
    let (pressed, down, m) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Primary), i.pointer.button_down(PointerButton::Primary), i.modifiers));
    let screen = |p: (f32, f32), y: f32| sight.screen(p, y);
    let held = |tools: &ToolState| matches!(tools.structure.rt.gesture(), Some(Gesture::Hand(_)));
    let ids = group(doc, tools);
    let line = box_of(doc, &ids).map(|b| b.1 as f64);
    if let Some(p) = response.interact_pointer_pos().or(response.hover_pos()).filter(|_| !(m.alt || m.command || m.ctrl)) {
        let under = hit_3d(doc, &sight, p);
        let plane = under.and_then(|id| of_group(doc, &[id]).next().map(|s| Hand::kept(s).map_or(s.min[1] + 1, |h| h.line) as f64)).or(line);
        let at = plane.and_then(|y| on_plane(&sight, p, y));
        // A handle, or one selected already: taken hold of at once, the view
        // stays. Another is selected by a click: a drag turns the view.
        let ours = under.is_some_and(|id| ids.contains(&id));
        if pressed && !m.shift && response.is_pointer_button_down_on() && let Some(at) = at {
            let grabs = if ours { under } else { None };
            tools.structure.rt.set_plane(plane);
            if let Some(note) = press(doc, tools, at, p, &screen, grabs, false) {
                *feedback = note.or(feedback.take());
            }
        } else if response.clicked() && !held(tools) {
            if let (Some(id), Some(at)) = (under, at) {
                if !ours || m.shift {
                    let note = press(doc, tools, at, p, &screen, Some(id), m.shift);
                    tools.structure.rt.set_gesture(None);
                    *feedback = note.flatten().or(feedback.take());
                }
            } else if !m.shift && let Some(q) = land(doc, p) {
                *feedback = crate::structure_tool::click(doc, tools, q[0].floor() as i32, q[2].floor() as i32, false).or(feedback.take());
            }
        } else if response.secondary_clicked() && !m.shift && let Some(id) = under {
            select(tools, vec![id]);
            *feedback = remove(doc, tools).or(feedback.take());
        }
        if response.hovered() && under.is_none() && !held(tools) {
            let free = land(doc, p).map(|q| (q[0].floor() as i32, q[2].floor() as i32)).filter(|&(x, z)| crate::structure_tool::hit(doc, None, x, z).is_none());
            tools.structure.rt.hover(free);
        }
    }
    let drag = held(tools) && down;
    if held(tools) {
        if !down {
            *feedback = crate::structure_tool::release(doc, tools).or(feedback.take());
        } else if let Some(at) = response.interact_pointer_pos().and_then(|p| on_plane(&sight, p, tools.structure.rt.plane().or(line).unwrap_or(64.0))) {
            crate::structure_tool::drag(tools, at);
            ui.ctx().request_repaint();
        }
    }
    if response.hovered() && !group(doc, tools).is_empty() && ui.ctx().memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
        *feedback = remove(doc, tools).or(feedback.take());
    }
    Taken { drag, wheel: false }
}

/// The box and its handles over a 3D view, and the outline of a new one
/// until its blocks show.
pub fn draw_3d(ui: &Ui, sight: Sight, doc: &Document, tools: &ToolState) {
    let painter = ui.painter_at(sight.rect);
    let pal = Palette::of(ui);
    let screen = |p: (f32, f32), y: f32| sight.screen(p, y);
    draw(&painter, &pal, &screen, doc, tools);
    let Some((x, z)) = tools.structure.rt.hovered().filter(|_| !tools.structure.village && tools.structure.rt.gesture().is_none()) else { return };
    if let Some(boxes) = tools.structure.rt.layout(ui.ctx(), &tools.structure)
        && let Some(b) = boxes.iter().copied().reduce(|a, b| a.union(&b))
    {
        let y = ground_line(doc, (x as f64, z as f64));
        let q = [(b.min[0], b.min[2]), (b.max[0] + 1, b.min[2]), (b.max[0] + 1, b.max[2] + 1), (b.min[0], b.max[2] + 1)];
        outline(&painter, q.map(|p| screen(((p.0 + x) as f32, (p.1 + z) as f32), y)), Stroke::new(1.5, pal.accent));
    }
}
