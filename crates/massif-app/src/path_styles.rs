//! The user's own styles of path: a copy of any style, changed in Tool
//! Settings (its surface, its edge, what stands beside it, then the rest
//! under a section to open), its picture laid by the very functions that
//! build it.
//!
//! They are kept with the map ([`massif_core::world::WorldMeta::path_styles`],
//! each change a step to undo), and from map to map in the user's library
//! ([`ToolState::path_library`]) or in files. A path built is blocks: it
//! names no style, so that a change to one shows in the path being laid out
//! and in those built after, never in those there already.

use crate::blocks::BlockLibrary;
use crate::doc::Document;
use crate::path_draft::{PAINTED, PICTURE, RoadSettings, has_block, paint_picture};
use crate::theme::{self, Icon, Palette};
use crate::tools::ToolState;
use crate::widgets::{self, Field, row, well};
use egui::{Color32, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use massif_core::objects::ObjectDef;
use massif_core::path::Style;
use massif_core::path::style::{self, Border, Lamp, LampKind, Mix, Pattern, Prop, PropKind};
use std::sync::Arc;

/// A style of the user's own as it is laid ([`Style::checked`]), with a
/// number that changes with it.
#[derive(PartialEq)]
struct Held {
    raw: Style,
    style: Style,
    stamp: u64,
}

/// The user's own style in hand, if it is one (see [`load`]).
#[derive(Clone, Default, PartialEq)]
pub struct InHand(Option<Arc<Held>>);

/// (What is shown follows from what the settings print as: see
/// [`crate::path_draft::RoadDraft::key`].)
impl std::fmt::Debug for InHand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "InHand({:?})", self.0.as_ref().map(|h| h.stamp))
    }
}

impl InHand {
    /// It, if it is the style `id`.
    pub fn of(&self, id: &str) -> Option<&Style> {
        self.0.as_ref().filter(|h| h.raw.id == id).map(|h| &h.style)
    }

    pub fn take(&mut self, style: Option<&Style>) {
        if self.0.as_ref().map(|h| &h.raw) == style {
            return;
        }
        self.0 = style.map(|s| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_string(s).unwrap_or_default().hash(&mut h);
            Arc::new(Held { raw: s.clone(), style: s.clone().checked(), stamp: h.finish() })
        });
    }
}

/// What is being done to the style in hand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Work {
    /// It, while a control is held: one step to undo once it is let go of.
    edit: Option<Style>,
    /// The thing beside the path whose settings are open.
    pub open: Option<usize>,
    /// The style last taken out of the library, to put back.
    removed: Option<Style>,
    /// What an import or an export did.
    note: Option<String>,
    sample: Option<Arc<Sample>>,
    /// The path copied: its points, and how it is laid.
    pub clip: Option<(Vec<massif_core::path::PathPoint>, massif_core::path::PathSpec)>,
}

/// Find the style in hand among the user's own: in the map, else in the
/// library. (Those Massif comes with are found by
/// [`RoadSettings::path_style`], and none takes the place of one.)
pub fn load(tools: &mut ToolState, doc: &Document) {
    let id = tools.road.style.as_str();
    let found = if id == PAINTED || style::style(id).is_some() {
        None
    } else {
        let own = |list: &'_ [Style]| list.iter().position(|s| s.id == id);
        let edit = tools.path_work.edit.as_ref().filter(|s| s.id == id);
        edit.or_else(|| own(&doc.world.meta.path_styles).map(|k| &doc.world.meta.path_styles[k])).or_else(|| own(&tools.path_library).map(|k| &tools.path_library[k]))
    };
    // (A path taken up in a style of which nothing else is left keeps it.)
    if found.is_none() && tools.road_draft.as_ref().is_some_and(|d| d.editing.is_some()) && tools.road.own.of(id).is_some() {
        return;
    }
    tools.road.own.take(found);
}

/// Once a frame: a change to the style is one step to undo when the pointer
/// lets go, and the style in hand is the map's as it is now (after an undo,
/// say).
pub fn settle(doc: &mut Document, tools: &mut ToolState, ctx: &egui::Context) {
    if !ctx.input(|i| i.pointer.any_down())
        && let Some(s) = tools.path_work.edit.take()
    {
        put(doc, s, tr!("Change path style"));
    }
    load(tools, doc);
}

/// Put a style in the map, in the place of the one it was: a step to undo.
fn put(doc: &mut Document, style: Style, label: &str) {
    let mut meta = doc.world.meta.clone();
    match meta.path_styles.iter_mut().find(|s| s.id == style.id) {
        Some(s) => *s = style,
        None => meta.path_styles.push(style),
    }
    if doc.history.set_meta(&mut doc.world, label, meta) {
        doc.mark_changed();
    }
}

/// Keep the style a path is built in with the map, as part of the step
/// being recorded.
pub fn keep(doc: &mut Document, road: &RoadSettings) {
    let Some(h) = road.own.0.as_ref().filter(|h| h.raw.id == road.style) else { return };
    if doc.world.meta.path_styles.iter().all(|s| s.id != h.raw.id) {
        let mut meta = doc.world.meta.clone();
        meta.path_styles.push(h.raw.clone());
        doc.history.set_settings(&mut doc.world, Some(meta), None);
    }
}

/// Take style `id`, as wide and as worn as it is meant.
pub fn pick(tools: &mut ToolState, doc: &Document, id: &str) {
    tools.path_work.open = None;
    tools.road.style = id.into();
    load(tools, doc);
    tools.road.pick(id);
}

/// Change the style in hand to `s`: shown at once, written when the pointer
/// lets go ([`settle`]).
pub fn hold(tools: &mut ToolState, s: Style) {
    tools.path_work.edit = Some(s);
}

/// The width or the edges were set: a style of the user's own keeps them.
pub fn shaped(tools: &mut ToolState) {
    let (width, edges) = (tools.road.width, tools.road.edges);
    if let Some(mut s) = in_hand(tools) {
        (s.width, s.edges) = (width, edges);
        hold(tools, s);
    }
}

/// The user's own style in hand, as it is written.
fn in_hand(tools: &ToolState) -> Option<Style> {
    tools.road.own.0.as_ref().filter(|h| h.raw.id == tools.road.style).map(|h| h.raw.clone())
}

/// An identifier no other style has.
fn fresh_id(tools: &ToolState, doc: &Document) -> String {
    use std::hash::{BuildHasher, Hasher};
    loop {
        // (Seeded by the system, anew for each.)
        let n = std::collections::hash_map::RandomState::new().build_hasher().finish();
        let id = format!("own-{n:016x}");
        if doc.world.meta.path_styles.iter().chain(&tools.path_library).all(|s| s.id != id) {
            return id;
        }
    }
}

/// `name`, or `name 2`…: one no style but `but` has.
fn free_name(tools: &ToolState, doc: &Document, name: &str, but: &str) -> String {
    let taken = |n: &str| {
        let own = doc.world.meta.path_styles.iter().chain(&tools.path_library).any(|s| s.id != but && s.name.eq_ignore_ascii_case(n));
        own || massif_core::path::styles().iter().any(|s| s.name.eq_ignore_ascii_case(n) || crate::i18n::tr_name(&s.name).eq_ignore_ascii_case(n))
    };
    let name = if name.trim().is_empty() { tr!("My path") } else { name.trim() };
    if !taken(name) {
        return name.to_owned();
    }
    // "Country 2" gives "Country 3", not "Country 2 2".
    let stem = name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(name, |(s, _)| s);
    (2..).map(|n| format!("{stem} {n}")).find(|n| !taken(n)).expect("a number free")
}

/// How much there is of each, in numbers fine enough to share anew; each as
/// often as before, to the block.
fn finer(weights: &mut [&mut u16]) {
    let total: u32 = weights.iter().map(|w| **w as u32).sum();
    let by = (200 / total.max(1)).max(1);
    if weights.iter().all(|w| **w as u32 * by <= u16::MAX as u32) {
        weights.iter_mut().for_each(|w| **w *= by as u16);
    }
}

/// Copy the style in hand into the map under a name of its own, and take
/// the copy.
pub fn duplicate(tools: &mut ToolState, doc: &mut Document) {
    let Some(from) = tools.road.path_style() else { return };
    let name = if style::style(&from.id).is_some() { crate::i18n::tr_name(&from.name) } else { from.name.as_str() };
    let mut s = from.copy(&fresh_id(tools, doc), &free_name(tools, doc, name, ""));
    (s.width, s.edges) = (tools.road.width, tools.road.edges);
    for m in [&mut s.surface, &mut s.sides, &mut s.middle, &mut s.spill, &mut s.plants] {
        finer(&mut m.iter_mut().map(|b| &mut b.1).collect::<Vec<_>>());
    }
    if let Some(b) = &mut s.border {
        finer(&mut b.blocks.iter_mut().map(|b| &mut b.1).collect::<Vec<_>>());
    }
    finer(&mut s.props.iter_mut().map(|p| &mut p.weight).collect::<Vec<_>>());
    let id = s.id.clone();
    put(doc, s, tr!("New path style"));
    (tools.road.style, tools.path_work.open) = (id, None);
    load(tools, doc);
}

/// Take a style read from a file into the map: the one there already if it
/// is the same, else one of its own.
pub fn take_in(tools: &mut ToolState, doc: &mut Document, mut s: Style) {
    let same = |list: &[Style]| list.contains(&s);
    if !same(&doc.world.meta.path_styles) {
        let taken = s.id.is_empty() || s.id == PAINTED || style::style(&s.id).is_some() || doc.world.meta.path_styles.iter().any(|o| o.id == s.id) || !same(&tools.path_library) && tools.path_library.iter().any(|o| o.id == s.id);
        if taken {
            s.id = fresh_id(tools, doc);
        }
        s.name = free_name(tools, doc, &s.name, &s.id);
        s.hidden = false;
        put(doc, s.clone(), tr!("Import path style"));
    }
    tools.path_work.edit = None;
    pick(tools, doc, &s.id);
}

/// Take the style out of the map (a step to undo) and go back to the one it
/// was made from.
pub fn delete(tools: &mut ToolState, doc: &mut Document) {
    let Some(s) = in_hand(tools) else { return };
    tools.path_work.edit = None;
    let mut meta = doc.world.meta.clone();
    meta.path_styles.retain(|o| o.id != s.id);
    if doc.history.set_meta(&mut doc.world, tr!("Delete path style"), meta) {
        doc.mark_changed();
    }
    go_back(tools, doc, &s);
}

fn go_back(tools: &mut ToolState, doc: &Document, from: &Style) {
    let base = style::style(&from.base).filter(|s| !s.hidden).unwrap_or(&massif_core::path::styles()[0]);
    pick(tools, doc, &base.id);
}

/// Put the style back as the one it was made from, its name kept.
pub fn reset(tools: &mut ToolState, doc: &mut Document) {
    let Some(s) = in_hand(tools) else { return };
    let Some(base) = style::style(&s.base) else { return };
    tools.path_work.edit = None;
    put(doc, base.copy(&s.id, &s.name), tr!("Reset path style"));
    pick(tools, doc, &s.id);
}

pub fn rename(tools: &mut ToolState, doc: &mut Document, name: &str) {
    let Some(mut s) = in_hand(tools) else { return };
    tools.path_work.edit = None;
    s.name = free_name(tools, doc, name, &s.id);
    put(doc, s, tr!("Rename path style"));
    load(tools, doc);
}

/// Keep the style in hand in the library, in the place of its older self.
pub fn save_to_library(tools: &mut ToolState) {
    let Some(s) = in_hand(tools) else { return };
    match tools.path_library.iter_mut().find(|o| o.id == s.id) {
        Some(o) => *o = s,
        None => tools.path_library.push(s),
    }
    tools.path_work.removed = None;
}

/// Take the style in hand out of the library: put back by a button, as the
/// library is not the map's to undo.
fn forget(tools: &mut ToolState, doc: &Document) {
    let Some(k) = tools.path_library.iter().position(|o| o.id == tools.road.style) else { return };
    let gone = tools.path_library.remove(k);
    load(tools, doc);
    if tools.road.own.of(&gone.id).is_none() {
        go_back(tools, doc, &gone);
    }
    tools.path_work.removed = Some(gone);
}

fn import_file(tools: &mut ToolState, doc: &mut Document) {
    let Some(path) = rfd::FileDialog::new().set_title(tr!("Import a path style")).add_filter(tr!("Path style"), &[style::EXTENSION]).pick_file() else { return };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    tools.path_work.note = match std::fs::read(&path) {
        Err(e) => Some(massif_core::atomic::describe(&e, &path)),
        Ok(bytes) => match style::read(&bytes) {
            Ok(s) => {
                take_in(tools, doc, s);
                None
            }
            Err(style::Unread::Newer) => Some(tr!("“{name}” was made by a later version of Massif.", name)),
            Err(style::Unread::NotOne) => Some(tr!("“{name}” is not a path style.", name)),
        },
    };
}

fn export_file(tools: &mut ToolState) {
    let Some(s) = in_hand(tools) else { return };
    let Some(path) = rfd::FileDialog::new().set_title(tr!("Export the path style")).add_filter(tr!("Path style"), &[style::EXTENSION]).set_file_name(format!("{}.{}", massif_core::pack_file::file_stem(&s.name), style::EXTENSION)).save_file() else { return };
    let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(style::EXTENSION)) { path } else { path.with_extension(style::EXTENSION) };
    tools.path_work.note = massif_core::atomic::write(&path, &style::write(&s), true).err().map(|e| massif_core::atomic::describe(&e, &path));
}

// ---------------------------------------------------------- blocks, picked --

/// Which blocks a place takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Allow {
    /// Whole blocks, and the ground's not quite whole (a path).
    Ground,
    Plants,
    Slabs,
    Stairs,
    Trapdoors,
    Any,
}

impl Allow {
    fn lets(self, b: &massif_assets::Block) -> bool {
        use massif_core::block_families::shape_of;
        use massif_core::shapes::Shape;
        match self {
            Allow::Ground => b.full_cube || b.id == "minecraft:dirt_path" || b.category == massif_assets::Category::Natural && !b.cross,
            Allow::Plants => b.category == massif_assets::Category::Plants,
            Allow::Slabs => shape_of(&b.id).is_some_and(|s| s.0 == Shape::Slab),
            Allow::Stairs => shape_of(&b.id).is_some_and(|s| s.0 == Shape::Stairs),
            Allow::Trapdoors => b.id.ends_with("_trapdoor"),
            Allow::Any => true,
        }
    }
}

/// A block as the map's version writes it, its name, and whether it is
/// missing from the blocks read.
struct Named {
    state: String,
    name: String,
    missing: bool,
}

fn named(blocks: &BlockLibrary, text: &str) -> Named {
    let cat = blocks.catalogue.as_deref();
    let state = style::resolve(text, &|b| has_block(cat, b));
    let id = state.split('[').next().unwrap_or(&state);
    let name = match cat.and_then(|c| c.block(id)) {
        Some(b) => b.name.clone(),
        // `minecraft:oak_log` as the game would name it.
        None => id.rsplit(':').next().unwrap_or(id).split('_').map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>()).collect::<Vec<_>>().join(" "),
    };
    // Without the game's files, nothing says what the mods have.
    let missing = !state.is_empty() && !has_block(cat, &state) && (cat.is_some() || id.starts_with("minecraft:"));
    Named { name, missing, state }
}

/// Draw a block's icon in `rect`: its colour where it has none.
fn paint_block(ui: &Ui, rect: Rect, blocks: &mut BlockLibrary, state: &str) {
    let id = state.split('[').next().unwrap_or(state);
    let block = blocks.catalogue.clone().and_then(|c| c.block(id).cloned());
    match block.and_then(|b| blocks.icon(ui.ctx(), &b)) {
        Some(t) => {
            ui.painter().image(t, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            ui.painter().rect_filled(rect.shrink(2.0), theme::MIN_RADIUS, theme::rgb(massif_core::objects::guess_color(state)));
        }
    }
}

/// A block to click to change: its icon and its name, `width` wide, marked
/// when it is of a mod that is not there. `nothing`: what it says when there
/// is none.
pub(crate) fn block_button(ui: &mut Ui, blocks: &mut BlockLibrary, text: &str, nothing: &str, width: f32) -> Response {
    let pal = Palette::of(ui);
    let n = named(blocks, text);
    let label = if n.state.is_empty() { nothing } else { n.name.as_str() };
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(40.0), theme::CONTROL_H), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), if n.missing { tr!("{block}, missing", block = label) } else { label.to_owned() }));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    if open || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, theme::TILE_RADIUS, theme::mix(pal.well(), pal.text, 0.08));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let icon = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(20.0, 20.0));
    if n.state.is_empty() {
        ui.painter().rect(icon.shrink(2.0), theme::MIN_RADIUS, Color32::TRANSPARENT, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    } else {
        paint_block(ui, icon, blocks, &n.state);
    }
    let mut right = rect.right() - 4.0;
    if n.missing {
        ui.painter().text(pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, theme::glyph(Icon::TriangleAlert), FontId::proportional(12.5), pal.danger);
        right -= 18.0;
    }
    let ink = if n.state.is_empty() { pal.weak } else { pal.text };
    let left = icon.right() + 6.0;
    let g = egui::WidgetText::from(RichText::new(label).size(12.5).color(ink)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (right - left).max(0.0), egui::TextStyle::Body);
    ui.painter().galley(pos2(left, rect.center().y - g.size().y / 2.0), g, ink);
    if n.state.is_empty() {
        response
    } else if n.missing {
        response.on_hover_text(tr!("{block}\nNot among the blocks of the game and the mods read. It is kept and written as it is.", block = n.state))
    } else {
        response.on_hover_text(n.state)
    }
}

/// The blocks to pick from in a popup under `chip`: found by a search, or an
/// id typed whole. `nothing`: a first choice that is no block, by its name.
pub(crate) fn block_popup(chip: &Response, blocks: &mut BlockLibrary, allow: Allow, nothing: Option<&str>) -> Option<String> {
    const CELL: f32 = 34.0;
    const COLUMNS: usize = 8;
    let id = chip.id.with("path block");
    egui::Popup::from_toggle_button_response(chip)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(CELL * COLUMNS as f32 + 12.0);
            let pal = Palette::of(ui);
            let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            let edit = widgets::search(ui, &mut text, tr!("Search blocks, or type an id"), CELL * COLUMNS as f32);
            edit.request_focus();
            let needle = text.trim().to_lowercase();
            let mut picked = None;
            if let Some(name) = nothing.filter(|_| needle.is_empty())
                && ui.selectable_label(false, name).clicked()
            {
                picked = Some(String::new());
            }
            // The list, made again when what it is of changes.
            let cat = blocks.catalogue.clone();
            let key = (cat.as_ref().map_or(0, |c| Arc::as_ptr(c) as usize), needle.clone(), allow);
            type Found = ((usize, String, Allow), Arc<Vec<u32>>);
            let kept: Option<Found> = ui.data(|d| d.get_temp(id.with("found")));
            let list = kept.filter(|k| k.0 == key).map(|k| k.1).unwrap_or_else(|| {
                let mut list: Vec<u32> = cat.iter().flat_map(|c| c.blocks.iter().enumerate()).filter(|(_, b)| allow.lets(b) && (needle.is_empty() || b.name.to_lowercase().contains(&needle) || b.id.contains(&needle))).map(|(i, _)| i as u32).collect();
                if let Some(c) = &cat {
                    // What starts with the words first, then as the Blocks
                    // panel orders them.
                    let order = |i: &u32| {
                        let b = &c.blocks[*i as usize];
                        (!needle.is_empty() && !b.name.to_lowercase().starts_with(&needle), !b.full_cube, massif_assets::Category::ALL.iter().position(|k| *k == b.category))
                    };
                    list.sort_by_key(order);
                }
                let list = Arc::new(list);
                ui.data_mut(|d| d.insert_temp(id.with("found"), (key, list.clone())));
                list
            });
            // An id typed whole, whatever the blocks read.
            if let Ok(state) = massif_assets::parse_state(&text)
                && (needle.contains(':') || needle.contains('['))
                && cat.as_ref().is_none_or(|c| c.block(&state).is_none() || state.contains('['))
                && ui.button(theme::with_icon(Icon::Plus, &tr!("Use {block}", block = state))).clicked()
            {
                picked = Some(state);
            }
            match &cat {
                None => crate::panels::hint(ui, tr!("The game's blocks are not read: type an id, or choose the game in the Blocks panel.")),
                Some(_) if list.is_empty() => crate::panels::hint(ui, tr!("No block found")),
                Some(cat) => {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    egui::ScrollArea::vertical().id_salt(id).max_height(CELL * 7.5).show_rows(ui, CELL, list.len().div_ceil(COLUMNS), |ui, rows| {
                        for r in rows {
                            let (line, _) = ui.allocate_exact_size(vec2(CELL * COLUMNS as f32, CELL), Sense::hover());
                            for (k, &i) in list.iter().enumerate().skip(r * COLUMNS).take(COLUMNS) {
                                let b = &cat.blocks[i as usize];
                                let rect = Rect::from_min_size(pos2(line.left() + (k % COLUMNS) as f32 * CELL, line.top()), vec2(CELL, CELL)).shrink(1.0);
                                let response = ui.interact(rect, id.with(i), Sense::click());
                                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &b.name));
                                if response.hovered() {
                                    ui.painter().rect_filled(rect, theme::TILE_RADIUS, theme::mix(pal.panel, pal.text, 0.1));
                                }
                                paint_block(ui, rect.shrink(4.0), blocks, &b.id);
                                if response.on_hover_text(format!("{}\n{}", b.name, b.id)).clicked() {
                                    picked = Some(b.id.clone());
                                }
                            }
                        }
                    });
                }
            }
            ui.data_mut(|d| d.insert_temp(id, text));
            if picked.is_some() {
                ui.data_mut(|d| d.remove::<String>(id));
                ui.close();
            }
            picked
        })
        .and_then(|r| r.inner)
}

/// A line of a well: `right` against its right edge, `left` in the room it
/// leaves; `salt` tells it from the others of the well.
fn line<R>(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, right: impl FnOnce(&mut Ui), left: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Palette::of(ui);
    let first = ui.cursor().top() <= ui.max_rect().top() + 0.5;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::CONTROL_H + 2.0 * widgets::ROW_INSET), Sense::hover());
    if !first {
        ui.painter().hline(rect.x_range().expand(12.0), rect.top(), Stroke::new(1.0, pal.border));
    }
    // (As far from the well's edges as from the line's top and bottom.)
    let room = rect.expand2(vec2(12.0 - widgets::ROW_INSET, 0.0));
    let salt = egui::Id::unique(("path line", salt));
    let mut r = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center)));
    r.spacing_mut().item_spacing.x = 4.0;
    right(&mut r);
    let used = r.min_rect();
    let end = if used.width() > 0.0 { used.left() - 4.0 } else { room.right() };
    let mut l = ui.new_child(egui::UiBuilder::new().id_salt(salt.with("left")).max_rect(Rect::from_min_max(room.min, pos2(end, room.bottom()))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    left(&mut l)
}

/// The share of one of several, in percent of the whole: `rest` is what the
/// others weigh.
fn share(ui: &mut Ui, weight: &mut u16, rest: u32) -> bool {
    if rest == 0 {
        return false;
    }
    let was = (*weight as f32 * 100.0 / (*weight as u32 + rest).max(1) as f32).round();
    let mut now = was;
    ui.add(Field::new(&mut now, 1.0..=99.0).suffix("%").max_decimals(0).width(58.0));
    if now == was {
        return false;
    }
    *weight = (now / (100.0 - now) * rest as f32).round().clamp(1.0, 20_000.0) as u16;
    true
}

/// Weights grown large by being shared anew, brought back.
fn settle_weights(weights: Vec<&mut u16>) {
    let total: u32 = weights.iter().map(|w| **w as u32).sum();
    if total > 5_000 {
        for w in weights {
            *w = ((*w as u32 * 1_000 / total) as u16).max(1);
        }
    }
}

/// A mix of blocks: a line for each, its share, a bin, and one to add.
fn mix(ui: &mut Ui, blocks: &mut BlockLibrary, salt: &str, mix: &mut Mix, allow: Allow, land: bool) {
    let nothing = land.then(|| tr!("The land as it is"));
    let mut gone = None;
    ui.push_id(salt, |ui| {
        well(ui, |ui| {
            let total: u32 = mix.iter().map(|b| b.1 as u32).sum();
            let mut shared = false;
            for (k, (text, weight)) in mix.iter_mut().enumerate() {
                let name = named(blocks, text).name;
                let picked = line(
                    ui,
                    k,
                    |ui| {
                        if widgets::remove_button(ui, &tr!("Remove {block}", block = name)).clicked() {
                            gone = Some(k);
                        }
                        let rest = total.saturating_sub(*weight as u32);
                        shared |= share(ui, weight, rest);
                    },
                    |ui| {
                        let chip = block_button(ui, blocks, text, tr!("The land as it is"), ui.available_width());
                        block_popup(&chip, blocks, allow, nothing)
                    },
                );
                if let Some(b) = picked {
                    *text = b;
                }
            }
            if shared {
                settle_weights(mix.iter_mut().map(|b| &mut b.1).collect());
            }
            if let Some(b) = add_line(ui, blocks, salt, allow, nothing).filter(|b| mix.iter().all(|o| o.0 != *b)) {
                // As much as the others have on average.
                let n = mix.len() as u32;
                mix.push((b, total.checked_div(n).unwrap_or(100).clamp(1, 20_000) as u16));
            }
        });
    });
    if let Some(k) = gone {
        mix.remove(k);
    }
}

/// The last line of a list: a button that picks a block to add.
fn add_line(ui: &mut Ui, blocks: &mut BlockLibrary, salt: &str, allow: Allow, nothing: Option<&str>) -> Option<String> {
    line(
        ui,
        (salt, "add"),
        |_| {},
        |ui| {
            let chip = widgets::button(ui, theme::with_icon(Icon::Plus, tr!("Add a block")));
            block_popup(&chip, blocks, allow, nothing)
        },
    )
}

/// Blocks in an order, one line each.
fn list(ui: &mut Ui, blocks: &mut BlockLibrary, salt: &str, of: &mut Vec<String>, allow: Allow, most: usize) {
    let mut gone = None;
    for (k, text) in of.iter_mut().enumerate() {
        let name = named(blocks, text).name;
        let picked = line(
            ui,
            (salt, k),
            |ui| {
                if widgets::remove_button(ui, &tr!("Remove {block}", block = name)).clicked() {
                    gone = Some(k);
                }
            },
            |ui| {
                let chip = block_button(ui, blocks, text, tr!("Nothing"), ui.available_width());
                block_popup(&chip, blocks, allow, None)
            },
        );
        if let Some(b) = picked {
            *text = b;
        }
    }
    if of.len() < most
        && let Some(b) = add_line(ui, blocks, salt, allow, None)
    {
        of.push(b);
    }
    if let Some(k) = gone {
        of.remove(k);
    }
}

/// A row for one block.
fn one(ui: &mut Ui, blocks: &mut BlockLibrary, label: &str, text: &mut String, allow: Allow, nothing: bool) {
    let mut picked = None;
    row(ui, label, |ui| {
        let width = (ui.available_width() * 0.62).min(190.0);
        let chip = block_button(ui, blocks, text, tr!("Nothing"), width);
        picked = block_popup(&chip, blocks, allow, nothing.then(|| tr!("Nothing")));
    });
    if let Some(b) = picked {
        *text = b;
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(12.0).color(Palette::of(ui).weak));
    ui.add_space(2.0);
}

/// A title with a switch at its right.
fn title_switch(ui: &mut Ui, text: &str, on: &mut bool) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(12.0).color(Palette::of(ui).weak));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = widgets::switch(ui, on);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, text));
        });
    });
    ui.add_space(2.0);
}

// -------------------------------------------------------------- the editor --

const KINDS: [(PropKind, &str); 11] = [
    (PropKind::Boulder, tn!("Rock")),
    (PropKind::Bush, tn!("Bush")),
    (PropKind::Hedge, tn!("Hedge")),
    (PropKind::Fence, tn!("Fence")),
    (PropKind::Wall, tn!("Low wall")),
    (PropKind::Bench, tn!("Bench")),
    (PropKind::Crates, tn!("Crates, barrels, pots")),
    (PropKind::Pile, tn!("Pile of logs")),
    (PropKind::Stump, tn!("Stump")),
    (PropKind::Stack, tn!("Blocks on one another")),
    (PropKind::Object, tn!("Object")),
];

fn kind_name(kind: PropKind) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("", |k| crate::i18n::tr_name(k.1))
}

/// A thing of a kind, of blocks every map has.
fn thing(kind: PropKind, weight: u16) -> Prop {
    let of: &[&str] = match kind {
        PropKind::Boulder => &["cobblestone", "mossy_cobblestone", "andesite"],
        PropKind::Bush | PropKind::Hedge => &["oak_leaves"],
        PropKind::Fence => &["oak_fence"],
        PropKind::Wall => &["cobblestone_wall"],
        PropKind::Bench => &["oak_stairs"],
        PropKind::Crates => &["barrel[facing=up]", "composter"],
        PropKind::Pile | PropKind::Stump => &["oak_log"],
        PropKind::Stack => &["stone_bricks", "lantern"],
        PropKind::Object => &[],
    };
    Prop { kind, of: of.iter().map(|b| format!("minecraft:{b}")).collect(), weight, ..Prop::default() }
}

/// The blocks a kind is made of, and those of its top if it has one.
fn allowed(kind: PropKind) -> (Allow, Option<Allow>) {
    match kind {
        PropKind::Bench => (Allow::Stairs, Some(Allow::Trapdoors)),
        PropKind::Stump => (Allow::Any, Some(Allow::Any)),
        PropKind::Boulder => (Allow::Ground, None),
        _ => (Allow::Any, None),
    }
}

/// An object as a thing beside a path, its colours known; why not when it is
/// too large.
pub fn object_thing(mut o: ObjectDef, weight: u16, cat: Option<&massif_assets::Catalogue>) -> Result<Prop, String> {
    if !style::small(&o) || o.count() == 0 {
        let [w, h, l] = o.size;
        return Err(tr!("“{name}” is {w} × {l} blocks, {h} high: beside a path, an object is {most} a side at most.", name = o.name, w, l, h, most = style::OBJECT_SIDE));
    }
    if o.colors.len() != o.palette.len() {
        o.colors = o.palette.iter().map(|s| cat.and_then(|c| c.block(s.split('[').next().unwrap_or(s))).map_or_else(|| massif_core::objects::guess_color(s), |b| b.color)).collect();
    }
    Ok(Prop { kind: PropKind::Object, weight, object: Some(Box::new(o)), ..Prop::default() })
}

/// What stands beside the path: a line for each thing, one open for its
/// blocks.
fn beside(ui: &mut Ui, blocks: &mut BlockLibrary, props: &mut Vec<Prop>, open: &mut Option<usize>, objects: &[ObjectDef], note: &mut Option<String>) {
    let mut gone = None;
    let total: u32 = props.iter().map(|p| p.weight as u32).sum();
    well(ui, |ui| {
        let mut shared = false;
        for (k, p) in props.iter_mut().enumerate() {
            let what = p.object.as_ref().map_or_else(|| kind_name(p.kind).to_owned(), |o| o.name.clone());
            let icon = p.object.as_ref().map(|o| o.palette.iter().find(|s| !massif_core::objects::is_nothing(s)).cloned().unwrap_or_default()).or_else(|| p.of.first().cloned()).unwrap_or_default();
            let texts = p.of.iter().chain(&p.top).chain(p.object.iter().flat_map(|o| o.palette.iter().skip(1)));
            let missing = texts.into_iter().any(|t| named(blocks, t).missing);
            let is_open = *open == Some(k);
            let clicked = line(
                ui,
                ("thing", k),
                |ui| {
                    if widgets::remove_button(ui, &tr!("Remove {block}", block = what)).clicked() {
                        gone = Some(k);
                    }
                    let rest = total.saturating_sub(p.weight as u32);
                    shared |= share(ui, &mut p.weight, rest);
                },
                |ui| thing_button(ui, blocks, &what, &icon, missing, p.object.is_none().then_some(is_open)),
            );
            if clicked && p.object.is_none() {
                *open = (!is_open).then_some(k);
            }
            if is_open && p.object.is_none() {
                let (of, top) = allowed(p.kind);
                row(ui, tr!("Kind"), |ui| {
                    widgets::combo("path thing kind").selected_text(kind_name(p.kind)).width((ui.available_width() * 0.62).min(190.0)).truncate().show_ui(ui, |ui| {
                        for (kind, name) in KINDS.iter().filter(|k| k.0 != PropKind::Object) {
                            if ui.selectable_label(p.kind == *kind, crate::i18n::tr_name(name)).clicked() && p.kind != *kind {
                                // Its blocks stay where the new kind takes them.
                                let new = thing(*kind, p.weight);
                                let keep = allowed(*kind).0 == of && !matches!(kind, PropKind::Fence | PropKind::Wall) && !matches!(p.kind, PropKind::Fence | PropKind::Wall);
                                *p = Prop { of: if keep { std::mem::take(&mut p.of) } else { new.of }, ..new };
                            }
                        }
                    });
                });
                list(ui, blocks, "of", &mut p.of, of, 8);
                if let Some(allow) = top {
                    let mut t = p.top.first().cloned().unwrap_or_default();
                    let was = t.clone();
                    one(ui, blocks, if p.kind == PropKind::Bench { tr!("Arms") } else { tr!("On top") }, &mut t, allow, true);
                    if t != was {
                        p.top = if t.is_empty() { Vec::new() } else { vec![t] };
                    }
                }
            }
        }
        if shared {
            settle_weights(props.iter_mut().map(|p| &mut p.weight).collect());
        }
        // As often as the others are on average.
        let weight = total.checked_div(props.len() as u32).unwrap_or(100).clamp(1, 20_000) as u16;
        let cat = blocks.catalogue.clone();
        let mut add = |p: Result<Prop, String>| match p {
            Ok(p) => {
                props.push(p);
                *note = None;
            }
            Err(e) => *note = Some(e),
        };
        line(ui, "add", |_| {}, |ui| {
            widgets::menu_button(ui, theme::with_icon(Icon::Plus, tr!("Add something")), |ui| {
                for (kind, name) in KINDS.iter().filter(|k| k.0 != PropKind::Object) {
                    if ui.button(crate::i18n::tr_name(name)).clicked() {
                        add(Ok(thing(*kind, weight)));
                    }
                }
                ui.separator();
                let small: Vec<&ObjectDef> = objects.iter().filter(|o| style::small(o) && o.count() > 0).collect();
                if !small.is_empty() {
                    ui.menu_button(tr!("An object of the map"), |ui| {
                        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                            for (k, o) in small.iter().enumerate() {
                                if ui.push_id(k, |ui| ui.button(o.name.as_str())).inner.clicked() {
                                    add(object_thing((*o).clone(), weight, cat.as_deref()));
                                    ui.close();
                                }
                            }
                        });
                    });
                }
                if ui.button(tr!("An object from a file…")).clicked()
                    && let Some(path) = rfd::FileDialog::new().set_title(tr!("An object to stand beside the path")).add_filter(tr!("Schematics"), &massif_objects::EXTENSIONS).pick_file()
                {
                    add(match massif_objects::read(&path) {
                        Ok(read) => object_thing(read.object, weight, cat.as_deref()),
                        Err(e) => Err(tr!("Could not read {join}", join = format!("{}: {e}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))),
                    });
                }
            });
        });
    });
    if let Some(k) = gone {
        props.remove(k);
        *open = None;
    }
}

/// The button of a thing beside the path: a chevron when it opens.
fn thing_button(ui: &mut Ui, blocks: &mut BlockLibrary, name: &str, icon: &str, missing: bool, open: Option<bool>) -> bool {
    let pal = Palette::of(ui);
    let state = named(blocks, icon).state;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), theme::CONTROL_H), if open.is_some() { Sense::click() } else { Sense::hover() });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if missing { tr!("{block}, missing", block = name) } else { name.to_owned() }));
    if open.is_some() && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(rect, theme::TILE_RADIUS, theme::mix(pal.well(), pal.text, 0.08));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let pic = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(20.0, 20.0));
    paint_block(ui, pic, blocks, &state);
    let mut right = rect.right() - 4.0;
    if let Some(open) = open {
        ui.painter().text(pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, theme::glyph(if open { Icon::ChevronDown } else { Icon::ChevronRight }), FontId::proportional(12.5), pal.weak);
        right -= 16.0;
    }
    if missing {
        ui.painter().text(pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, theme::glyph(Icon::TriangleAlert), FontId::proportional(12.5), pal.danger);
        right -= 18.0;
    }
    let left = pic.right() + 6.0;
    let g = egui::WidgetText::from(RichText::new(name).size(12.5).color(pal.text)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (right - left).max(0.0), egui::TextStyle::Body);
    ui.painter().galley(pos2(left, rect.center().y - g.size().y / 2.0), g, pal.text);
    let clicked = response.clicked();
    if missing {
        response.on_hover_text(tr!("Some of its blocks are not among those of the game and the mods read. They are kept and written as they are."));
    }
    clicked
}

/// The steps of a surface whose main block has none of its own named after
/// it: those the mods' recipes say.
fn match_steps(s: &mut Style, blocks: &BlockLibrary) {
    let Some(main) = s.surface.iter().filter(|b| !b.0.is_empty()).max_by_key(|b| b.1) else { return };
    let cat = blocks.catalogue.as_deref();
    let exists = |b: &str| has_block(cat, b);
    let state = style::resolve(&main.0, &exists);
    let id = state.split('[').next().unwrap_or(&state);
    let base = id.trim_end_matches("_planks");
    let families = crate::blocks::families();
    use massif_core::shapes::Shape;
    for (shape, form, to) in [(Shape::Slab, "slab", &mut s.slab), (Shape::Stairs, "stairs", &mut s.stairs)] {
        let named = [format!("{base}_{form}"), format!("{}_{form}", base.trim_end_matches('s'))].into_iter().find(|b| exists(b));
        if let Some(b) = named.or_else(|| families.shapes_of(id, shape).next().map(str::to_owned)) {
            *to = b;
        }
    }
}

/// Everything the style is made of.
fn editor(ui: &mut Ui, s: &mut Style, tools: &mut ToolState, objects: &[ObjectDef], blocks: &mut BlockLibrary) {
    use crate::panels::hint;
    title(ui, tr!("Surface"));
    let was = s.surface.clone();
    mix(ui, blocks, "surface", &mut s.surface, Allow::Ground, true);
    if s.surface != was && !s.own_steps {
        match_steps(s, blocks);
    }

    let mut edge = s.border.is_some();
    title_switch(ui, tr!("Edge"), &mut edge);
    if edge != s.border.is_some() {
        s.border = edge.then(|| Border { blocks: vec![("minecraft:stone_bricks".into(), 100)], ..Border::default() });
    }
    if let Some(b) = &mut s.border {
        mix(ui, blocks, "edge", &mut b.blocks, Allow::Ground, true);
        if tools.road.width < 2.8 {
            hint(ui, tr!("An edge shows on paths three blocks wide or more."));
        }
    }

    title(ui, tr!("Beside it"));
    let mut note = tools.path_work.note.take();
    beside(ui, blocks, &mut s.props, &mut tools.path_work.open, objects, &mut note);
    tools.path_work.note = note;
    if tools.road.decoration == 0.0 && !(s.props.is_empty() && s.plants.is_empty()) {
        hint(ui, tr!("Decoration is on None, below: nothing stands beside this path."));
    }

    ui.add_space(6.0);
    egui::CollapsingHeader::new(tr!("Wear, plants, lamps, steps, bridge")).id_salt("path style more").default_open(false).show(ui, |ui| more(ui, s, tools, blocks));
}

fn more(ui: &mut Ui, s: &mut Style, tools: &ToolState, blocks: &mut BlockLibrary) {
    use crate::panels::hint;
    const LAID: [(Pattern, &str); 5] = [(Pattern::Patches, tn!("In patches")), (Pattern::Set, tn!("Block by block")), (Pattern::Boards, tn!("In rows across")), (Pattern::Tiles, tn!("In squares")), (Pattern::Stepping, tn!("As stepping stones"))];
    let worn = matches!(s.pattern, Pattern::Patches | Pattern::Set);
    well(ui, |ui| {
        row(ui, tr!("Laid"), |ui| {
            let name = |p: Pattern| LAID.iter().find(|l| l.0 == p).map_or("", |l| crate::i18n::tr_name(l.1));
            widgets::combo("path pattern").selected_text(name(s.pattern)).width((ui.available_width() * 0.62).min(190.0)).truncate().show_ui(ui, |ui| {
                for (p, _) in LAID {
                    if ui.selectable_label(s.pattern == p, name(p)).clicked() {
                        s.pattern = p;
                    }
                }
            });
        });
        if worn && !s.sides.is_empty() {
            row(ui, tr!("Wear"), |ui| {
                let was = (s.wear.unwrap_or(0.2) * 100.0).round();
                let mut now = was;
                ui.add(Field::new(&mut now, 0.0..=100.0).suffix("%").max_decimals(0).width((ui.available_width() * 0.55).min(120.0))).on_hover_text(tr!("How far it is worn from its edges in: 0% nowhere, 100% all of it"));
                if now != was {
                    s.wear = Some(now / 100.0);
                }
            });
        }
    });
    if worn {
        title(ui, tr!("Where it is worn"));
        mix(ui, blocks, "sides", &mut s.sides, Allow::Ground, true);
    } else if s.pattern == Pattern::Stepping {
        title(ui, tr!("Between the stones"));
        mix(ui, blocks, "sides", &mut s.sides, Allow::Ground, true);
    }
    if s.pattern != Pattern::Stepping {
        title(ui, tr!("Line down its middle"));
        mix(ui, blocks, "middle", &mut s.middle, Allow::Ground, false);
    }
    title(ui, tr!("Ground spilt past its edges"));
    mix(ui, blocks, "spill", &mut s.spill, Allow::Ground, false);
    if tools.road.edges < 0.05 && !s.spill.is_empty() {
        hint(ui, tr!("None is spilt past clean edges."));
    }

    title(ui, tr!("Plants"));
    mix(ui, blocks, "plants", &mut s.plants, Allow::Plants, false);
    ui.add_space(4.0);
    widgets::checkbox(ui, &mut s.plants_anywhere, tr!("On any ground")).on_hover_text(tr!("On sand, snow or stone too. Off, they grow on soil only."));

    if let Some(b) = &mut s.border {
        title(ui, tr!("On the edge"));
        well(ui, |ui| {
            one(ui, blocks, tr!("All along"), &mut b.raised, Allow::Any, true);
            row(ui, tr!("A post every"), |ui| {
                ui.add(Field::new(&mut b.every, 0..=32).suffix(tr!(" blocks")).width((ui.available_width() * 0.5).min(140.0)));
            });
            if b.every > 0 {
                list(ui, blocks, "edge post", &mut b.post, Allow::Any, 6);
            }
        });
    }

    let mut lit = s.lamp.is_some();
    title_switch(ui, tr!("Lamps"), &mut lit);
    if lit != s.lamp.is_some() {
        s.lamp = lit.then(|| Lamp { post: vec!["minecraft:oak_fence".into(); 3], light: "minecraft:lantern".into(), arm: "minecraft:oak_fence".into(), ..Lamp::default() });
    }
    if let Some(l) = &mut s.lamp {
        well(ui, |ui| {
            row(ui, tr!("One every"), |ui| {
                let was = if l.every == 0 { 28 } else { l.every };
                let mut now = was;
                ui.add(Field::new(&mut now, 6..=64).suffix(tr!(" blocks")).width((ui.available_width() * 0.62).min(140.0))).on_hover_text(tr!("Where Lights are at 50 %. At 100 % they are twice as close."));
                if now != was {
                    l.every = now;
                }
            });
            one(ui, blocks, tr!("Light"), &mut l.light, Allow::Any, false);
            row(ui, tr!("Hung from an arm"), |ui| {
                let mut arm = l.kind == LampKind::Arm;
                widgets::switch(ui, &mut arm);
                l.kind = if arm { LampKind::Arm } else { LampKind::Post };
            });
            if l.kind == LampKind::Arm {
                if l.arm.is_empty() {
                    l.arm = l.post.last().cloned().unwrap_or_else(|| "minecraft:oak_fence".into());
                }
                one(ui, blocks, tr!("Arm"), &mut l.arm, Allow::Any, false);
            } else {
                one(ui, blocks, tr!("Roof over it"), &mut l.cap, Allow::Any, true);
            }
        });
        title(ui, tr!("Its post, from the ground up"));
        well(ui, |ui| list(ui, blocks, "lamp post", &mut l.post, Allow::Any, 8));
        if tools.road.lights <= 0.0 {
            hint(ui, tr!("Lights are at 0 %, below: this path has none."));
        }
    }

    title(ui, tr!("Steps, where it climbs"));
    if let Some(k) = widgets::button_group(ui, "path steps", &[tr!("Matching"), tr!("These")], &[!s.own_steps, s.own_steps]) {
        s.own_steps = k == 1;
    }
    ui.add_space(4.0);
    well(ui, |ui| {
        one(ui, blocks, tr!("Slabs"), &mut s.slab, Allow::Slabs, false);
        one(ui, blocks, tr!("Stairs"), &mut s.stairs, Allow::Stairs, false);
    });
    if !s.own_steps {
        hint(ui, tr!("Each block climbs by its own slab and stairs; these are for the blocks that have none."));
    }

    title(ui, tr!("Bridge"));
    well(ui, |ui| {
        one(ui, blocks, tr!("Deck"), &mut s.bridge.deck, Allow::Slabs, false);
        one(ui, blocks, tr!("Beams"), &mut s.bridge.beam, Allow::Any, true);
        one(ui, blocks, tr!("Railing"), &mut s.bridge.rail, Allow::Any, true);
        one(ui, blocks, tr!("Piles"), &mut s.bridge.pile, Allow::Any, true);
    });
}

// ----------------------------------------------------------- its own picture --

/// A stretch of a path in a style seen from above, laid as Build lays it on
/// flat grass: what is on the ground at each block, and over it.
#[derive(Debug, PartialEq)]
struct Sample {
    key: u64,
    /// Rows of blocks.
    rows: usize,
    cells: Vec<(String, Option<String>)>,
}

/// Blocks a sample shows along the path.
const ALONG: usize = 30;

impl Sample {
    fn of(road: &RoadSettings, cat: Option<&massif_assets::Catalogue>, key: u64) -> Option<Self> {
        use massif_core::tile::{NO_FLUID, Tile};
        use massif_core::world::{Dimension, DimensionKind, World, WorldMeta};
        static LAND: std::sync::OnceLock<World> = std::sync::OnceLock::new();
        let land = LAND.get_or_init(|| {
            let mut world = World::new(WorldMeta::default());
            let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
            let grass = world.registry.terrain_by_name("Grass").map_or(0, |t| t.0);
            dim.ground_mut().insert(massif_core::TilePos::new(0, 0), Tile::ground(70.0, grass, NO_FLUID));
            world.dims = vec![dim];
            world
        });
        let mut spec = road.path_spec(cat)?;
        spec.curve = massif_core::path::CurveKind::Straight;
        spec.decoration = spec.decoration.max(0.5);
        spec.width = spec.width.min(17.0);
        if let Some(l) = &spec.style.lamp {
            // One or two in sight, whatever the spacing.
            spec.lamps = if l.every == 0 { 14 } else { l.every.min(24) };
        }
        let rows = spec.width.ceil() as usize + 8;
        let points = [(28.0, 64.0), (100.0, 64.0)].map(massif_core::path::PathPoint::new);
        let mut world = land.copy_unfrozen();
        let plan = massif_core::path::plan_path(&world, 0, &points, &spec);
        let mut history = massif_core::history::History::new(1);
        history.begin("Path", 0);
        crate::path_draft::lay(&mut history, &mut world, 0, &plan, &spec, cat);
        history.commit();
        // The highest block of each column in the ground, and over it.
        let (x0, z0) = (64 - ALONG as i32 / 2, 64 - rows as i32 / 2);
        let mut tops: Vec<[Option<(i32, &str)>; 2]> = vec![[None; 2]; ALONG * rows];
        for s in &world.dims[0].structures {
            for sec in &s.sections {
                for &(i, k) in &sec.blocks {
                    let [x, y, z] = sec.block(i);
                    let (u, v) = (x - x0, z - z0);
                    if s.is_air(k) || !(0..ALONG as i32).contains(&u) || !(0..rows as i32).contains(&v) {
                        continue;
                    }
                    let t = &mut tops[v as usize * ALONG + u as usize][(y >= 70) as usize];
                    if t.is_none_or(|o| o.0 < y) {
                        *t = Some((y, s.palette[k as usize].as_str()));
                    }
                }
            }
        }
        let cells = tops.into_iter().map(|[ground, over]| (ground.map_or("minecraft:grass_block", |b| b.1).to_owned(), over.map(|b| b.1.to_owned()))).collect();
        Some(Self { key, rows, cells })
    }
}

/// Draw the stretch of path, as wide as the panel, laid again when anything
/// of it changed.
fn sample(ui: &mut Ui, tools: &mut ToolState, blocks: &mut BlockLibrary) {
    use std::hash::{Hash, Hasher};
    let cat = blocks.catalogue.clone();
    let r = &tools.road;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?} {} {} {} {}", r.own, r.width, r.edges, r.decoration, r.seed).hash(&mut h);
    cat.as_ref().map(|c| Arc::as_ptr(c) as usize).hash(&mut h);
    let key = h.finish();
    if tools.path_work.sample.as_ref().is_none_or(|s| s.key != key) {
        tools.path_work.sample = Sample::of(r, cat.as_deref(), key).map(Arc::new);
    }
    let Some(s) = tools.path_work.sample.clone() else { return };
    let cell = ui.available_width() / ALONG as f32;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), cell * s.rows as f32), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tr!("A stretch of the path, from above")));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let round = theme::GROUP_RADIUS;
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for (i, (ground, over)) in s.cells.iter().enumerate() {
        let (x, y) = (i % ALONG, i / ALONG);
        let at = Rect::from_min_size(rect.min + vec2(x as f32 * cell, y as f32 * cell), vec2(cell, cell));
        let corner = |a: bool, b: bool| if a && b { round } else { 0 };
        let (l, r, t, b) = (x == 0, x + 1 == ALONG, y == 0, y + 1 == s.rows);
        let corners = egui::CornerRadius { nw: corner(l, t), ne: corner(r, t), sw: corner(l, b), se: corner(r, b) };
        for (state, top) in [(Some(ground), false), (over.as_ref(), true)] {
            let Some(state) = state else { continue };
            let id = state.split('[').next().unwrap_or(state);
            let texture = cat.as_ref().and_then(|c| c.block(id)).cloned().and_then(|b| blocks.top(ui.ctx(), &b));
            // What is thin (a fence, a wall, a lantern) as wide as it is.
            let thin = top && ["_fence", "_wall", "lantern", "torch", "iron_bars", "chain"].iter().any(|e| id.ends_with(e));
            let place = if thin { at.shrink(cell * 0.22) } else { at };
            let shape = match texture {
                Some(t) => egui::epaint::RectShape::filled(place, corners, Color32::WHITE).with_texture(t, uv),
                None => egui::epaint::RectShape::filled(place, corners, theme::rgb(massif_core::objects::guess_color(state))),
            };
            ui.painter().add(shape);
        }
    }
}

// ------------------------------------------------------------- the styles --

/// A style to choose: its id, its name, and what it is made of (`None`: a
/// painted road).
type Choice<'a> = (&'a str, &'a str, Option<&'a Style>);

/// The styles by where they come from: the map's, the library's not in the
/// map, Massif's, painted roads last.
fn groups<'a>(tools: &'a ToolState, doc: &'a Document) -> Vec<(&'static str, Vec<Choice<'a>>)> {
    let map = &doc.world.meta.path_styles;
    let own = |s: &'a Style| (s.id.as_str(), s.name.as_str(), Some(s));
    let built_in = |s: &&Style| style::style(&s.id).is_none();
    // (One of the map stays one: painted ground is none.)
    let painted = tools.road_draft.as_ref().is_none_or(|d| d.editing.is_none());
    let mut out = vec![
        (tr!("In this map"), map.iter().filter(built_in).map(own).collect::<Vec<_>>()),
        (tr!("My library"), tools.path_library.iter().filter(built_in).filter(|s| map.iter().all(|o| o.id != s.id)).map(own).collect()),
        (tr!("Massif's"), massif_core::path::styles().iter().map(|s| (s.id.as_str(), crate::i18n::tr_name(&s.name), Some(s))).chain(painted.then(|| (PAINTED, crate::i18n::tr_name(tn!("Painted ground")), None))).collect()),
    ];
    out.retain(|g| !g.1.is_empty());
    out
}

/// What was clicked among the styles.
enum Clicked {
    Style(String),
    Import,
}

/// The styles shown under the one in hand, a click away.
const NEXT: usize = 6;

/// The style in hand, as a picker as wide as the panel under its name: its
/// picture, its name, how many others there are. A click opens them all,
/// each with its picture; the first of them are there already.
fn style_button(ui: &mut Ui, tools: &ToolState, doc: &Document, blocks: &mut BlockLibrary) -> Option<Clicked> {
    let pal = Palette::of(ui);
    const PAD: f32 = 4.0;
    let style = tools.road.path_style();
    let name = match style {
        None => crate::i18n::tr_name(tn!("Painted ground")),
        Some(s) if style::style(&s.id).is_some() => crate::i18n::tr_name(&s.name),
        Some(s) => s.name.as_str(),
    };
    ui.label(RichText::new(tr!("Style")).size(12.0).color(pal.weak));
    let groups = groups(tools, doc);
    let now = style.map_or(PAINTED, |s| s.id.as_str());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Style: {name}", name)));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let fill = if open || response.hovered() { theme::mix(pal.panel, pal.text, 0.08) } else { theme::mix(pal.panel, pal.text, 0.04) };
    ui.painter().rect(rect, theme::TILE_RADIUS, fill, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let pic = Rect::from_min_size(rect.min + vec2(PAD, PAD), vec2(38.0, 28.0));
    paint_picture(ui, pic, theme::inner_radius(theme::TILE_RADIUS, vec2(PAD, PAD), theme::TILE_RADIUS), style, blocks);
    let left = pic.right() + 10.0;
    let g = egui::WidgetText::from(RichText::new(name).size(13.5).color(pal.text)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (rect.right() - 30.0 - left).max(0.0), egui::TextStyle::Body);
    ui.painter().galley(pos2(left, rect.center().y - 7.0 - g.size().y / 2.0), g, pal.text);
    let others = groups.iter().map(|g| g.1.len()).sum::<usize>().saturating_sub(1);
    ui.painter().text(pos2(left, rect.center().y + 8.5), egui::Align2::LEFT_CENTER, trn!("Change · {n} other", "Change · {n} others", n = others), FontId::proportional(11.0), pal.weak);
    ui.painter().text(pos2(rect.right() - 12.0, rect.center().y), egui::Align2::RIGHT_CENTER, theme::glyph(Icon::ChevronsUpDown), FontId::proportional(14.0), pal.text);
    // The first of them, as they look, to pick at once.
    ui.add_space(2.0);
    let mut near = None;
    ui.horizontal(|ui| {
        const GAP: f32 = 4.0;
        ui.spacing_mut().item_spacing.x = GAP;
        let w = ((ui.available_width() - GAP * (NEXT - 1) as f32) / NEXT as f32).floor();
        for &(id, name, s) in groups.iter().flat_map(|g| &g.1).filter(|c| c.0 != PAINTED).take(NEXT) {
            let (r, response) = ui.allocate_exact_size(vec2(w, (w * 0.75).round()), Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, now == id, name));
            let checked = s.filter(|s| style::style(&s.id).is_none()).map(|s| s.clone().checked());
            paint_picture(ui, r, theme::TILE_RADIUS, checked.as_ref().or(s), blocks);
            let line = if now == id { Stroke::new(2.0, theme::accent()) } else if response.hovered() { Stroke::new(1.5, pal.text) } else { Stroke::new(1.0, pal.border) };
            ui.painter().rect_stroke(r, theme::TILE_RADIUS, line, StrokeKind::Inside);
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.on_hover_text(name).clicked() {
                near = Some(Clicked::Style(id.to_owned()));
            }
        }
    });
    egui::Popup::from_toggle_button_response(&response).show(|ui| {
        ui.set_width(312.0);
        let mut clicked = None;
        egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
            for (title, styles) in &groups {
                // (Massif's alone need no name.)
                if groups.len() > 1 {
                    ui.label(RichText::new(title.to_uppercase()).size(10.5).strong().color(pal.weak));
                }
                if let Some(id) = tiles(ui, now, styles, blocks) {
                    clicked = Some(Clicked::Style(id));
                }
                ui.add_space(4.0);
            }
        });
        if ui.button(theme::with_icon(Icon::FileInput, tr!("Import a style…"))).clicked() {
            clicked = Some(Clicked::Import);
        }
        clicked
    })
    .and_then(|r| r.inner)
    .or(near)
}

/// Styles side by side, each with its picture: the one clicked.
fn tiles(ui: &mut Ui, now: &str, styles: &[Choice], blocks: &mut BlockLibrary) -> Option<String> {
    let pal = Palette::of(ui);
    const GAP: f32 = 6.0;
    const PAD: f32 = 4.0;
    const COLUMNS: usize = 3;
    let w = ((ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32).floor();
    let pic = vec2(w - 2.0 * PAD, (w - 2.0 * PAD) * PICTURE.1 as f32 / PICTURE.0 as f32);
    let tall = PAD + pic.y + 20.0;
    let round = theme::inner_radius(theme::TILE_RADIUS, vec2(PAD, PAD), theme::TILE_RADIUS);
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for row in styles.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                for &(id, name, style) in row {
                    let on = now == id;
                    let (rect, response) = ui.allocate_exact_size(vec2(w, tall), Sense::click());
                    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
                    let fill = if on || response.hovered() { pal.accent_soft } else { pal.well() };
                    let line = if on { Stroke::new(1.5, theme::accent()) } else { Stroke::new(1.0, pal.border) };
                    ui.painter().rect(rect, theme::TILE_RADIUS, fill, line, StrokeKind::Inside);
                    let checked = style.filter(|s| style::style(&s.id).is_none()).map(|s| s.clone().checked());
                    paint_picture(ui, Rect::from_min_size(rect.min + vec2(PAD, PAD), pic), round, checked.as_ref().or(style), blocks);
                    let color = if on { pal.text } else { pal.weak };
                    let g = egui::WidgetText::from(RichText::new(name).size(11.5).color(color)).into_galley(ui, Some(egui::TextWrapMode::Truncate), w - 8.0, egui::TextStyle::Body);
                    ui.painter().galley(pos2((rect.center().x - g.size().x / 2.0).max(rect.left() + 4.0), rect.bottom() - 10.0 - g.size().y / 2.0), g, color);
                    if response.clicked() {
                        clicked = Some(id.to_owned());
                    }
                }
            });
        }
    });
    clicked
}

/// What a button of the style in hand asks for.
enum Ask {
    Duplicate,
    Rename(String),
    Library,
    FromLibrary,
    Forget,
    Export,
    Reset,
    Delete,
}

/// The style in hand, the others to choose from, and, of the user's own, all
/// it is made of.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    use crate::panels::hint;
    load(tools, doc);
    match style_button(ui, tools, doc, blocks) {
        Some(Clicked::Style(id)) => {
            pick(tools, doc, &id);
            tools.path_work.note = None;
        }
        Some(Clicked::Import) => import_file(tools, doc),
        None => {}
    }
    if tools.road.path_style().is_none() {
        return;
    }
    ui.add_space(6.0);
    let mut ask = None;
    match in_hand(tools) {
        None => {
            if widgets::button(ui, theme::with_icon(Icon::Copy, tr!("Duplicate to edit"))).on_hover_text(tr!("A copy of this style, yours to change: its blocks, its edge, what stands beside it…")).clicked() {
                ask = Some(Ask::Duplicate);
            }
        }
        Some(s) => {
            let kept = tools.path_library.iter().find(|o| o.id == s.id);
            let in_map = doc.world.meta.path_styles.iter().any(|o| o.id == s.id);
            ui.horizontal(|ui| {
                let renamed = widgets::form_menu_button(ui, theme::with_icon(Icon::PenLine, tr!("Rename")), |ui| widgets::name_prompt(ui, egui::Id::unique("path style name"), tr!("Name of the style"), &s.name, |_| false));
                if let Some(name) = renamed.inner.flatten() {
                    ask = Some(Ask::Rename(name));
                }
                widgets::menu_button(ui, theme::glyph(Icon::Ellipsis).to_string(), |ui| {
                    let mut item = |ui: &mut Ui, icon: Icon, label: &str, what: Ask| {
                        if ui.button(theme::with_icon(icon, label)).clicked() {
                            ask = Some(what);
                        }
                    };
                    item(ui, Icon::Copy, tr!("Duplicate"), Ask::Duplicate);
                    match kept {
                        None => item(ui, Icon::BookmarkPlus, tr!("Save to my library"), Ask::Library),
                        Some(k) if *k != s => {
                            item(ui, Icon::BookmarkPlus, tr!("Update it in my library"), Ask::Library);
                            item(ui, Icon::RotateCcw, tr!("Take my library's version"), Ask::FromLibrary);
                        }
                        _ => {}
                    }
                    if kept.is_some() {
                        item(ui, Icon::Trash2, tr!("Remove from my library"), Ask::Forget);
                    }
                    item(ui, Icon::FileDown, tr!("Export…"), Ask::Export);
                    if let Some(base) = style::style(&s.base) {
                        ui.separator();
                        item(ui, Icon::RotateCcw, &tr!("Reset to {name}", name = crate::i18n::tr_name(&base.name)), Ask::Reset);
                    }
                    if in_map {
                        item(ui, Icon::Trash2, tr!("Delete from this map"), Ask::Delete);
                    }
                })
                .on_hover_text(tr!("Duplicate, library, export, reset, delete"));
            });
        }
    }
    match ask {
        Some(Ask::Duplicate) => duplicate(tools, doc),
        Some(Ask::Rename(name)) => rename(tools, doc, &name),
        Some(Ask::Library) => save_to_library(tools),
        Some(Ask::FromLibrary) => {
            if let Some(s) = tools.path_library.iter().find(|o| o.id == tools.road.style).cloned() {
                let id = s.id.clone();
                tools.path_work.edit = None;
                put(doc, s, tr!("Change path style"));
                pick(tools, doc, &id);
            }
        }
        Some(Ask::Forget) => forget(tools, doc),
        Some(Ask::Export) => export_file(tools),
        Some(Ask::Reset) => reset(tools, doc),
        Some(Ask::Delete) => delete(tools, doc),
        None => {}
    }
    if let Some(gone) = tools.path_work.removed.clone() {
        ui.horizontal(|ui| {
            hint(ui, &tr!("“{name}” is out of your library.", name = gone.name));
            if ui.link(tr!("Put it back")).clicked() {
                tools.path_library.push(gone);
                tools.path_work.removed = None;
            }
        });
    }
    if let Some(note) = tools.path_work.note.clone() {
        ui.label(RichText::new(note).size(11.5).color(Palette::of(ui).danger));
    }
    if let Some(was) = in_hand(tools) {
        ui.add_space(4.0);
        sample(ui, tools, blocks);
        let mut s = was.clone();
        editor(ui, &mut s, tools, &doc.world.registry.objects, blocks);
        if s != was {
            hold(tools, s);
            load(tools, doc);
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
        hint(ui, tr!("Paths already built stay as they are: only the one you are laying out and the next ones follow a change."));
    }
}
