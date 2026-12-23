//! Massif Preview: the app of a change that has not passed its checks yet, to
//! look at (`tools/task.sh preview`, docs/development.md). Built with
//! `MASSIF_PREVIEW`, what it holds, it keeps its settings, automatic saves,
//! packages, logs and cache in folders of its own, out of Massif's, and says
//! in its title and in a tag at the top of the window that it is not checked.

use std::path::PathBuf;
use std::sync::OnceLock;

use egui::{Align2, FontId, vec2};

use crate::theme::{self, Palette};

/// What the preview holds; none in Massif itself.
const HOLDS: Option<&str> = option_env!("MASSIF_PREVIEW");

/// The app's name for the system, that of its folder of settings too.
pub const APP_ID: &str = if HOLDS.is_some() { "massif-preview" } else { "massif" };

/// Its folder of logs and automatic saves, and of caches.
pub const FOLDER: &str = if HOLDS.is_some() { "Massif Preview" } else { "Massif" };

/// The folder of the settings, packages, brushes and all the app keeps.
pub fn storage_dir() -> Option<PathBuf> {
    eframe::storage_dir(APP_ID)
}

/// Whether this is Massif Preview.
pub fn is() -> bool {
    HOLDS.is_some()
}

/// The app's name in its window's title.
pub fn name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| HOLDS.map_or_else(|| "Massif".to_owned(), |what| format!("Massif Preview ({what}, not checked)")))
}

/// Before anything is drawn: the shaders read from `shaders` in the preview's
/// folder, when `tools/task.sh preview` put it there.
pub fn start() {
    if HOLDS.is_some()
        && let Some(dir) = storage_dir()
    {
        massif_render::shaders::read_from(dir.join("shaders"));
    }
}

/// The tag at the very top of the window, over the map's name: what the
/// preview holds is in the title. None in Massif itself.
pub fn tag(ctx: &egui::Context) {
    if HOLDS.is_none() {
        return;
    }
    let visuals = &ctx.global_style().visuals;
    let pal = Palette::themed(visuals.dark_mode, theme::is_high(visuals));
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("preview tag")));
    let text = painter.layout_no_wrap("Preview, not checked".to_owned(), FontId::proportional(9.0), pal.accent);
    let rect = Align2::CENTER_TOP.anchor_size(ctx.content_rect().center_top(), text.size() + vec2(12.0, 0.0));
    painter.rect_filled(rect, theme::PILL, pal.header);
    painter.galley(rect.min + vec2(6.0, 0.0), text, pal.accent);
}
