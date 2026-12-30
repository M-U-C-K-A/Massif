//! The blocks and the style of a house of cells in the Building Designer:
//! the game's, or Conquest Reforged's as its facades' rules draw them.

use crate::settlements_ui::mod_of_villages;
use crate::widgets;
use egui::Ui;
use massif_core::facade::STYLES;
use massif_core::facade_house::{self, MOD};
use massif_core::settlements::Building;

fn style_name(style: u8) -> &'static str {
    match style {
        1 => tr!("Medieval"),
        2 => tr!("Japanese"),
        3 => tr!("Desert"),
        _ => tr!("None"),
    }
}

/// The rows Blocks and Style: the style chosen (none: the game's blocks), if
/// one was. Shown where the mod is read, and for a house that has its blocks
/// already.
pub fn rows(ui: &mut Ui, b: &Building, cat: Option<&massif_assets::Catalogue>) -> Option<Option<u8>> {
    let read = cat.and_then(mod_of_villages).is_some_and(|m| m.namespace == MOD);
    let now = facade_house::style(b);
    if !read && now.is_none() {
        return None;
    }
    let mut chosen = None;
    widgets::row(ui, tr!("Blocks"), |ui| {
        if let Some(i) = widgets::button_group(ui, "designer blocks", &["Minecraft", "Conquest"], &[now.is_none(), now.is_some()])
            && (i == 1) != now.is_some()
        {
            chosen = Some((i == 1).then_some(STYLES[0].0));
        }
    });
    if let Some(now) = now {
        widgets::row(ui, tr!("Style"), |ui| {
            let names: Vec<&str> = STYLES.iter().map(|s| style_name(s.0)).collect();
            let on: Vec<bool> = STYLES.iter().map(|s| s.0 == now).collect();
            if let Some(i) = widgets::button_group(ui, "designer facade", &names, &on) {
                chosen = Some(Some(STYLES[i].0));
            }
        });
        if !read {
            crate::panels::hint(ui, &tr!("The blocks of {name} are not read: add the mod in the Blocks panel to see them.", name = "Conquest Reforged"));
        }
    }
    chosen
}

/// Whether a building is one a village's rules draw whole in the mod's blocks
/// (a church, a market stall, a caravanserai): no plan of cells is behind it.
pub fn drawn_whole(b: &Building) -> bool {
    b.model.as_ref().is_some_and(|m| m.palette.iter().any(|s| s.strip_prefix(MOD).is_some_and(|r| r.starts_with(':'))))
}

/// What a room's wall can be of, in the words of its house's blocks.
pub fn walls(b: &Building) -> Vec<&'static str> {
    match facade_house::style(b) {
        Some(2) => vec![tr!("Auto"), tr!("Boards"), tr!("Plaster")],
        Some(_) => vec![tr!("Auto"), tr!("Timber"), tr!("Plaster"), tr!("Stone")],
        None => vec![tr!("Auto"), tr!("Oak"), tr!("Calcite"), tr!("Stone")],
    }
}

/// A house of cells of a village just built in the mod's blocks is drawn by
/// the rules of its style, each in the colours of its place.
pub fn of_village(b: &mut Building) {
    if b.cells.is_empty() || b.materials.as_ref().and_then(|m| m.modded.as_deref()) != Some(MOD) {
        return;
    }
    facade_house::set_style(b, Some(STYLES[0].0));
    b.seed ^= (b.origin[0].rem_euclid(1 << 16) as u64) << 16 | b.origin[2].rem_euclid(1 << 16) as u64;
}
