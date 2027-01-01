//! The species of trees as the interface lists them: one picker for the
//! Forest node's species, Populate's families and Grow trees, from the
//! open map's species (see `massif_core::species`).

use egui::{Context, Id, Ui};
use massif_core::species::{Recipe, Species};
use std::sync::Arc;

fn key() -> Id {
    Id::unique("massif map species")
}

/// The open map's species as the pickers list them.
#[derive(Clone, Default)]
struct Published {
    /// What they were made from: the map's own, and whether it is played
    /// with Conquest Reforged.
    from: Arc<(Vec<Species>, bool)>,
    /// The state of the map they were read at.
    at: (u64, u64),
    own: Arc<Vec<Species>>,
    /// All of them (see [`massif_core::species::offered`]).
    every: Arc<Vec<Species>>,
    /// The ids of those with settings of the map's own.
    edited: Arc<Vec<String>>,
}

/// Make the open map's own species those the pickers list (each frame, `at`
/// the generation and revision of the map: kept only when they change); on a
/// map played with `conquest`, as they grow in the mod's blocks.
pub fn publish(ctx: &Context, own: &[Species], at: (u64, u64), conquest: bool) {
    let had = ctx.data(|d| d.get_temp::<Published>(key()));
    if had.as_ref().is_some_and(|h| h.at == at && h.from.1 == conquest) {
        return;
    }
    let new = match had.filter(|h| h.from.1 == conquest && h.from.0 == own) {
        Some(had) => Published { at, ..had },
        None => {
            let listed = if conquest { massif_core::species::all_in(own, crate::grow_trees::conquest_set()) } else { own.to_vec() };
            let edited = own.iter().filter(|s| massif_core::species::is_edited(s)).map(|s| s.id.clone()).collect();
            let every = massif_core::species::offered(&listed);
            Published { from: Arc::new((own.to_vec(), conquest)), at, own: Arc::new(listed), every: Arc::new(every), edited: Arc::new(edited) }
        }
    };
    ctx.data_mut(|d| d.insert_temp(key(), new));
}

/// The open map's own species.
pub fn own(ctx: &Context) -> Arc<Vec<Species>> {
    ctx.data(|d| d.get_temp::<Published>(key())).unwrap_or_default().own
}

/// All the species there are to pick from on the open map: the built-in
/// ones, its own and British Columbia's.
pub fn every(ctx: &Context) -> Arc<Vec<Species>> {
    match ctx.data(|d| d.get_temp::<Published>(key())) {
        Some(p) => p.every,
        None => Arc::new(massif_core::species::offered(&[])),
    }
}

/// Where a species is filed in the pickers.
pub fn family(ctx: &Context, s: &Species) -> &'static str {
    let edited = ctx.data(|d| d.get_temp::<Published>(key())).unwrap_or_default().edited;
    if edited.contains(&s.id) {
        if massif_core::species::is_builtin(&s.id) { tn!("Edited for this map") } else { tn!("This map's") }
    } else if massif_core::species::is_british(&s.id) {
        tn!("British Columbia")
    } else {
        match s.recipe {
            Recipe::Grown(_) => tn!("Tree generator"),
            Recipe::Pack(_) => tn!("Tree pack"),
        }
    }
}

/// The name a species is shown by, `key` naming it (an id or an older
/// name): its own, else the key as it is, said not found.
pub fn label(ctx: &Context, key: &str) -> String {
    if key.trim().is_empty() || key.eq_ignore_ascii_case("none") {
        return tr!("None").to_owned();
    }
    match massif_core::species::find(&own(ctx), key) {
        // With the choices a graph makes for it: `Oak · Grand`.
        Some(s) => std::iter::once(crate::i18n::tr_name(&s.name)).chain(choices(key).iter().map(|c| crate::i18n::tr(c))).collect::<Vec<_>>().join(" · "),
        None => tr!("{key} (not in this map)", key),
    }
}

/// The choices `key` makes after its `@` (`oak@grand+detailed`), by their
/// names in Grow trees.
fn choices(key: &str) -> Vec<&'static str> {
    let Some((_, made)) = key.split_once('@') else { return Vec::new() };
    made.split('+')
        .filter_map(|c| match c.trim().to_ascii_lowercase().as_str() {
            "game" => Some("Game"),
            "grand" => Some("Grand"),
            "habit" => Some(tn!("Natural")),
            "survival" => Some("Survival"),
            "detailed" => Some("Detailed"),
            c => massif_core::treegen::Form::ALL.into_iter().find(|f| f.id() == c).map(|f| f.name()),
        })
        .collect()
}

/// The species the generator grows, all in sight in a list `height` tall,
/// those of a kind together: gives the id picked.
pub fn list(ui: &mut Ui, current: &str, height: f32) -> Option<String> {
    let pal = crate::theme::Palette::of(ui);
    let every = every(ui.ctx());
    let mut picked = None;
    // (Scrolled to the one picked when the list opens.)
    let last_shown = Id::unique("species list shown").with(ui.scope_id());
    let frame = ui.ctx().cumulative_frame_nr();
    let opened = ui.data_mut(|d| {
        let before = d.get_temp::<u64>(last_shown);
        d.insert_temp(last_shown, frame);
        before.is_none_or(|f| f + 1 < frame)
    });
    crate::widgets::well(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("species list").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut last = "";
            for s in every.iter().filter(|s| s.is_grown()) {
                let f = family(ui.ctx(), s);
                if f != last {
                    if !last.is_empty() {
                        ui.add_space(6.0);
                    }
                    ui.label(egui::RichText::new(crate::i18n::tr_name(f)).size(11.0).color(pal.weak));
                    last = f;
                }
                let on = s.id == current;
                let row = ui.add_sized([ui.available_width() - 4.0, 24.0], egui::Button::selectable(on, crate::i18n::tr_name(&s.name)).right_text(""));
                if on && opened {
                    row.scroll_to_me(Some(egui::Align::Center));
                }
                if row.clicked() && !on {
                    picked = Some(s.id.clone());
                }
            }
            ui.add_space(6.0);
        });
    });
    picked
}

/// A picker of the map's species, `current` an id: gives the id picked.
/// `none` offers None (an empty id); `grown_only` lists only those the
/// tree generator grows (the ones Grow trees edits). Choices `current`
/// makes after an `@` (a graph's `oak@grand`) stay with the species
/// picked, until taken off.
pub fn picker(ui: &mut Ui, id: impl egui::AsIdSalt, current: &str, width: f32, none: bool, grown_only: bool) -> Option<String> {
    picker_ordered(ui, id, current, width, none, grown_only, false)
}

/// Scripts can refer to a species saved with Grow trees on the current map.
pub fn script_picker(ui: &mut Ui, id: impl egui::AsIdSalt, current: &str) -> Option<String> {
    picker_ordered(ui, id, current, 210., false, false, true)
}

fn picker_ordered(ui: &mut Ui, id: impl egui::AsIdSalt, current: &str, width: f32, none: bool, grown_only: bool, own_first: bool) -> Option<String> {
    let mut picked = None;
    let shown = label(ui.ctx(), current);
    crate::widgets::combo(Id::unique("species picker").with(id)).selected_text(shown).width(width).height(360.0).show_ui(ui, |ui| {
        if none && ui.selectable_label(current.trim().is_empty(), tr!("None")).clicked() {
            picked = Some(String::new());
        }
        if let Some((base, _)) = current.split_once('@')
            && ui.selectable_label(false, tr!("The species' own Scale and Blocks")).clicked()
        {
            picked = Some(base.to_owned());
        }
        let shown = massif_core::species::find(&own(ui.ctx()), current).map(|s| s.id);
        let shown = shown.as_deref().and_then(|id| id.split('@').next());
        let mut last = "";
        let all = every(ui.ctx());
        let mut choices: Vec<_> = all.iter().filter(|s| !grown_only || s.is_grown()).collect();
        if own_first {
            let saved = own(ui.ctx());
            choices.sort_by_key(|s| !saved.iter().any(|entry| entry.id == s.id));
        }
        for s in choices {
            let f = family(ui.ctx(), s);
            if f != last {
                ui.label(egui::RichText::new(crate::i18n::tr_name(f)).size(11.0).color(crate::theme::Palette::of(ui).weak));
                last = f;
            }
            if ui.selectable_label(shown == Some(s.id.as_str()), crate::i18n::tr_name(&s.name)).clicked() {
                picked = Some(match current.split_once('@') {
                    Some((_, made)) => format!("{}@{made}", s.id),
                    None => s.id.clone(),
                });
            }
        }
    });
    picked.filter(|p| p != current)
}
