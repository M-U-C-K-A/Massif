//! The headers of the views (Map, 3D View, 3D Sculpt, Render Viewport)
//! fitted to their room. What each thing takes is measured in the language
//! and the text size shown, before anything is drawn: the modes are tabs
//! where everything fits, else one select; where that is not enough, the
//! last commands go into a menu at the end of the row. How a header is laid
//! out depends on its width alone, so it never wavers between two ways.

use egui::{RichText, TextStyle, TextWrapMode, Ui, WidgetText, vec2};

use crate::i18n::tr_name;
use crate::layout::EditorKind;
use crate::map_render::MapMode;
use crate::theme::{self, Icon};

/// What egui rounds the widths of a whole row by, at most.
const ROUNDING: f32 = 1.0;
/// The space the app leaves between the title and the modes.
pub const AFTER_TITLE: f32 = 8.0;
/// The narrowest a title is still written.
pub const TITLE_LEAST: f32 = 24.0;

fn text(ui: &Ui, text: impl Into<WidgetText>) -> f32 {
    text.into().into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Button).size().x
}

/// The width of a button saying `label`.
pub fn button(ui: &Ui, label: &str) -> f32 {
    text(ui, label) + 2.0 * ui.spacing().button_padding.x
}

/// The width of a button of one icon.
pub fn icon(ui: &Ui, icon: Icon) -> f32 {
    button(ui, &theme::glyph(icon).to_string())
}

/// What a separator before a command adds to its width.
pub fn separator(ui: &Ui) -> f32 {
    6.0 + ui.spacing().item_spacing.x
}

/// The width of a select that shows any of `names` whole.
fn select<'a>(ui: &Ui, names: impl Iterator<Item = &'a str>) -> f32 {
    let widest = names.map(|n| text(ui, n)).fold(0.0, f32::max);
    (widest + 2.0 * crate::widgets::SELECT_PAD_X + ui.spacing().icon_spacing.max(4.0) + ui.spacing().icon_width).ceil()
}

fn modes(ui: &Ui) -> f32 {
    select(ui, MapMode::ALL.iter().map(|m| tr_name(m.label())))
}

fn more(ui: &Ui) -> f32 {
    icon(ui, Icon::SlidersHorizontal)
}

/// A command the app adds to a view's header: its width, and its drawing.
pub type Extra<'a> = (f32, &'a mut dyn FnMut(&mut Ui));

/// How a header is laid out in its room.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    /// The modes side by side, else in a select.
    tabs: bool,
    /// The select's width.
    select: f32,
    /// How many commands stand in the row; the others are in its menu.
    shown: usize,
}

/// The layout of modes `tabs` wide (`select` in a select) and `commands`,
/// `gap` apart, in `room`, with a menu's button `more` wide when needed.
fn fit(room: f32, gap: f32, tabs: f32, select: f32, commands: &[f32], more: f32) -> Fit {
    let all: f32 = commands.iter().map(|w| gap + w).sum::<f32>() + ROUNDING;
    if tabs + all <= room || select + all <= room {
        return Fit { tabs: tabs + all <= room, select, shown: commands.len() };
    }
    let select = select.min((room - gap - more - ROUNDING).max(0.0));
    let mut left = room - select - gap - more - ROUNDING;
    let shown = commands
        .iter()
        .take_while(|w| {
            left -= gap + **w;
            left >= 0.0
        })
        .count();
    Fit { tabs: false, select, shown }
}

fn fit_in(ui: &Ui, commands: &[f32]) -> Fit {
    let gap = ui.spacing().item_spacing.x;
    let tabs = MapMode::ALL.iter().map(|m| button(ui, tr_name(m.label())) + gap).sum::<f32>() - gap;
    fit(ui.available_width(), gap, tabs, modes(ui), commands, more(ui))
}

/// Whether the modes, side by side, and `commands` of these widths fit.
pub fn whole(ui: &Ui, commands: &[f32]) -> bool {
    fit_in(ui, commands).tabs
}

/// The room a view's header needs after its title at the least: its select
/// and its menu's button. 0 for the other areas.
pub fn least(ui: &Ui, editor: EditorKind) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    match editor {
        EditorKind::Map | EditorKind::View3d | EditorKind::Sculpt3d => gap + AFTER_TITLE + modes(ui) + gap + more(ui) + ROUNDING,
        EditorKind::RenderView => gap + text(ui, RichText::new(tr!("Beta")).size(10.5).strong()) + gap + AFTER_TITLE + select(ui, [tr!("Preview"), tr!("Rendered")].into_iter()) + gap + crate::panels::player_width(ui, true) + ROUNDING,
        _ => 0.0,
    }
}

/// The modes, then the commands of these `widths`, each drawn by `show`
/// (its number, and whether it is in the menu rather than in the row).
pub fn header(ui: &mut Ui, mode: &mut MapMode, id: &str, widths: &[f32], mut show: impl FnMut(&mut Ui, usize, bool)) {
    let fit = fit_in(ui, widths);
    if fit.tabs {
        for m in MapMode::ALL {
            if ui.selectable_label(*mode == m, tr_name(m.label())).clicked() {
                *mode = m;
            }
        }
    } else {
        select_ui(ui, id, fit.select, tr_name(mode.label()), |ui| {
            for m in MapMode::ALL {
                ui.selectable_value(mode, m, tr_name(m.label()));
            }
        });
    }
    for k in 0..fit.shown {
        show(ui, k, false);
    }
    if fit.shown < widths.len() {
        crate::widgets::form_menu_button(ui, theme::glyph(Icon::SlidersHorizontal).to_string(), |ui| {
            ui.set_max_width(268.0);
            ui.horizontal_wrapped(|ui| {
                for k in fit.shown..widths.len() {
                    show(ui, k, true);
                }
            });
        })
        .response
        .on_hover_text(tr!("More commands: those this area is too narrow for"));
    }
}

/// A select `width` wide, whatever it says.
fn select_ui(ui: &mut Ui, id: &str, width: f32, chosen: &str, menu: impl FnOnce(&mut Ui)) {
    ui.allocate_ui(vec2(width, ui.spacing().interact_size.y), |ui| {
        crate::widgets::combo(id).width(width).selected_text(chosen.to_owned()).truncate().show_ui(ui, menu);
    });
}

/// A segmented control of a header, or a select where it does not fit. The
/// choice made, by its index in `labels`; `kept` is the room of what follows.
pub fn choice(ui: &mut Ui, id: &str, labels: &[&str], chosen: usize, kept: f32) -> Option<usize> {
    let on: Vec<bool> = (0..labels.len()).map(|k| k == chosen).collect();
    let room = ui.available_width() - kept;
    if crate::widgets::button_group_width(ui, labels) <= room {
        return crate::widgets::button_group(ui, id, labels, &on);
    }
    let mut picked = None;
    let width = select(ui, labels.iter().copied()).min(room);
    select_ui(ui, id, width, labels[chosen], |ui| {
        for (k, label) in labels.iter().enumerate() {
            if ui.selectable_label(on[k], *label).clicked() {
                picked = Some(k);
            }
        }
    });
    picked
}

/// The button of the settings of the command before it: a chevron and its
/// menu; in the header's own menu (`menu`), a menu of that one.
pub fn settings(ui: &mut Ui, menu: bool, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let chevron = theme::glyph(Icon::ChevronDown).to_string();
    if menu { ui.menu_button(chevron, add).response } else { crate::widgets::form_menu_button(ui, chevron, add).response }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At every width the row fits its room, holds no less than in a
    /// narrower one, and folds its modes before any command.
    #[test]
    fn a_header_folds_its_modes_then_its_commands() {
        let commands = [40.0, 26.0, 26.0, 84.0, 26.0];
        let mut before = Fit { tabs: false, select: 0.0, shown: 0 };
        for w in 60..900 {
            let room = w as f32 / 1.5;
            let f = fit(room, 4.0, 330.0, 110.0, &commands, 26.0);
            let used = if f.tabs { 330.0 } else { f.select } + commands[..f.shown].iter().map(|w| w + 4.0).sum::<f32>() + if f.shown < commands.len() { 30.0 } else { 0.0 };
            assert!(used <= room, "{used} in {room}");
            assert!(f.shown >= before.shown && f.tabs >= before.tabs && f.select >= before.select, "{f:?} after {before:?}");
            assert!(!f.tabs || f.shown == commands.len());
            before = f;
        }
        assert!(before.tabs);
    }
}
