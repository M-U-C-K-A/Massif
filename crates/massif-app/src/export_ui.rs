//! The export dialog's profiles, the instance picked for its folder, and what
//! it says before exporting: the size, the time, the room on the disk, the
//! world replaced and what is missing. Its data is `export_profiles`'.

use super::*;
use crate::export_profiles::{Border, Existing, Facts, Games, Missing, Place};
use massif_anvil::estimate::Estimate;
use massif_core::world::ExportRules;

/// The profiles before they were last changed: what was done, said beside
/// Undo.
pub(super) struct ProfilesUndo {
    said: String,
    profiles: Vec<ExportProfile>,
    profile: Option<String>,
}

/// What is known of the export the dialog would make.
pub(super) struct Known {
    facts: Option<Facts>,
    /// `None` while it is measured, `Some(None)` when it could not be.
    estimate: Option<Option<Estimate>>,
    /// What the last export to this disk says the time is multiplied by.
    pace: Option<f32>,
}

/// The most letters of a profile's name shown on its button.
const NAME_SHOWN: usize = 32;

impl MassifApp {
    /// What the dialog's form asks of an export of the whole map.
    pub(super) fn export_options(&self, form: &ExportForm) -> ExportOptions {
        let mut options = ExportOptions {
            level_name: Some(form.name.trim().to_owned()),
            game_mode: form.game_mode,
            allow_commands: form.allow_cheats,
            surroundings: form.surroundings,
            generate_structures: form.structures,
            overwrite: form.overwrite,
            difficulty: form.difficulty,
            hardcore: form.hardcore,
            border: form.border,
            datapacks: form.datapacks.clone(),
            rules: form.rules,
            spawn: Some(form.spawn),
            target: form.target.clone(),
            selection_only: form.has_selection && form.selection_only,
            mod_blocks: crate::blocks::mod_block_ids(self.blocks.catalogue.as_deref()),
            families: crate::blocks::block_families(self.blocks.catalogue.as_deref()),
            hooks: crate::workshop::export_hooks(&self.settings.extensions_off),
            ..ExportOptions::default()
        };
        // Keeping to the selection, players appear in it.
        if options.selection_only
            && let Some(sel) = self.doc.selection()
            && sel.tile(TilePos::containing(form.spawn[0], form.spawn[2])).is_none()
            && let Some(b) = sel.bounds()
        {
            let centre = ((b.x0 + b.x1) / 2, (b.z0 + b.z1) / 2);
            let at = (0..64 * 64).map(|k| (centre.0 + (k % 64 - 32) * 16, centre.1 + (k / 64 - 32) * 16)).filter(|&(x, z)| sel.get(x, z) == massif_core::selection::IN).min_by_key(|&(x, z)| (x - centre.0).pow(2) + (z - centre.1).pow(2));
            if let Some((x, z)) = at {
                options.spawn = Some([x, form.spawn[1], z]);
            }
        }
        options
    }

    /// Look at the folder and measure the export, in the background, as the
    /// form changes. A test export says its own size: it is not measured.
    pub(super) fn export_forecast(&mut self, ctx: &egui::Context, form: &mut ExportForm) -> Known {
        form.missing = export_profiles::missing(&form.parent, form.instance.as_ref());
        if form.missing.is_some() && !theme::reduce_motion(ctx) {
            // A drive plugged in is seen without a move of the mouse.
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        form.games.get_or_insert_with(|| Games::find(ctx));
        let place = Place { world: form.parent.join(massif_anvil::folder_name(&form.name)), region_dir: form.target.region_dir().to_owned(), datapacks: form.datapacks.clone() };
        let facts = form.forecast.facts(ctx, place).cloned();
        let key = format!("{} {} {}", form.target.name, form.ores, form.has_selection && form.selection_only);
        let mut forecast = std::mem::take(&mut form.forecast);
        let estimate = if form.testing {
            None
        } else {
            forecast
                .estimate(ctx, &key, || {
                    let mut world = self.doc.world.snapshot();
                    world.meta.ores.on = form.ores;
                    (world, self.export_options(form))
                })
                .cloned()
        };
        form.forecast = forecast;
        Known { facts, estimate, pace: export_profiles::pace(&self.settings.world_export.paces, &form.parent) }
    }

    /// The profiles and the usual rules as the dialog left them, kept in the
    /// settings.
    pub(super) fn keep_export_profiles(&mut self, form: &ExportForm) {
        let prefs = &mut self.settings.world_export;
        prefs.default_rules = form.default_rules;
        if prefs.profiles != form.profiles {
            prefs.profiles = form.profiles.clone();
            // Renamed or deleted: the last one used follows.
            if !prefs.profiles.iter().any(|p| Some(&p.name) == prefs.profile.as_ref()) {
                prefs.profile = form.profile.clone();
            }
        }
    }
}

impl ExportForm {
    /// Export for `version`, when it is offered.
    pub(super) fn use_version(&mut self, version: &str) -> bool {
        let found = self.versions.iter().find(|(t, _)| t.name == version).map(|(t, _)| t.clone());
        found.map(|t| self.target = t).is_some()
    }

    fn played(&self) -> ExportRules {
        ExportRules { rules: self.rules, game_mode: self.game_mode as u8, difficulty: self.difficulty as u8 }
    }

    fn play(&mut self, r: ExportRules) {
        (self.rules, self.game_mode, self.difficulty) = (r.rules, game_mode_of(r.game_mode), difficulty_of(r.difficulty));
    }

    /// The form as a profile named `name`.
    pub(super) fn as_profile(&self, name: &str) -> ExportProfile {
        let border = if self.border == massif_anvil::WorldBorder::default() {
            Border::None
        } else if self.fit == Some((self.border.center, self.border.size)) {
            Border::Map
        } else {
            Border::At { center: self.border.center, size: self.border.size }
        };
        ExportProfile {
            name: name.to_owned(),
            folder: self.parent.clone(),
            instance: self.instance.clone(),
            version: self.target.name.clone(),
            game_mode: self.game_mode as u8,
            difficulty: self.difficulty as u8,
            hardcore: self.hardcore,
            allow_cheats: self.allow_cheats,
            structures: self.structures,
            void: self.surroundings == Surroundings::Void,
            rules: self.rules,
            border,
            datapacks: self.datapacks.clone(),
        }
    }

    /// Set the form as the profile says. What it names and is not here any
    /// more is said: its version and data packs in `notes`, its folder by
    /// `missing`.
    pub(super) fn use_profile(&mut self, p: &ExportProfile) {
        self.notes.clear();
        self.set_folder(p.folder.clone());
        self.instance = p.instance.clone();
        if !self.use_version(&p.version) {
            self.notes.push(tr!("The profile is for Java {version}, which is not known here any more: this export is for {now}.", version = p.version, now = self.target.name));
        }
        self.play(ExportRules { rules: p.rules, game_mode: p.game_mode, difficulty: p.difficulty });
        (self.hardcore, self.allow_cheats, self.structures) = (p.hardcore, p.allow_cheats, p.structures);
        self.surroundings = if p.void { Surroundings::Void } else { Surroundings::Vanilla };
        self.border = match (p.border, self.fit) {
            (Border::At { center, size }, _) | (Border::Map, Some((center, size))) => massif_anvil::WorldBorder { center, size },
            _ => massif_anvil::WorldBorder::default(),
        };
        let (there, gone): (Vec<PathBuf>, Vec<PathBuf>) = p.datapacks.iter().cloned().partition(|d| d.exists());
        if !gone.is_empty() {
            let names = gone.iter().map(|d| jobs::display_name(d)).collect::<Vec<_>>().join(", ");
            self.notes.push(trn!("{n} data pack of the profile is not there any more, and is left out: {names}.", "{n} data packs of the profile are not there any more, and are left out: {names}.", n = gone.len(), names));
        }
        (self.datapacks, self.selected_pack) = (there, None);
        // Replacing a world is asked for each time.
        self.overwrite = false;
        self.profile = Some(p.name.clone());
    }

    /// Export into the saves of an instance, for the version it plays.
    pub(super) fn use_instance(&mut self, g: &massif_assets::instance::GameFolder) {
        self.set_folder(g.dir.join("saves"));
        self.instance = Some(InstanceRef { dir: g.dir.clone(), name: g.name.clone() });
        if let Some(v) = &g.minecraft {
            self.use_version(v);
        }
        self.notes.clear();
    }

    fn chosen(&self) -> Option<usize> {
        self.profile.as_ref().and_then(|n| self.profiles.iter().position(|p| p.name == *n))
    }

    /// The form is no longer as its profile says.
    pub(super) fn profile_changed(&self) -> bool {
        self.chosen().is_some_and(|k| self.as_profile(&self.profiles[k].name) != self.profiles[k])
    }

    /// Keep the profiles as they are, to undo what is about to be done.
    fn before_change(&mut self, said: String) {
        self.profiles_undo = Some(ProfilesUndo { said, profiles: self.profiles.clone(), profile: self.profile.clone() });
    }

    /// Save the form as the profile `name`, over the one of that name.
    pub(super) fn save_profile(&mut self, name: &str) {
        let p = self.as_profile(name);
        match self.profiles.iter().position(|q| q.name == name) {
            Some(k) => {
                self.before_change(tr!("Updated “{name}”", name));
                self.profiles[k] = p;
            }
            None => {
                self.profiles_undo = None;
                self.profiles.push(p);
            }
        }
        self.notes.clear();
        self.profile = Some(name.to_owned());
    }

    /// Give the profile `k` the name `name`; one that had it gives way, as
    /// the menu said.
    pub(super) fn rename_profile(&mut self, k: usize, name: &str) {
        let old = self.profiles[k].name.clone();
        if old == name {
            return;
        }
        self.before_change(tr!("Renamed “{old}”", old));
        let other = self.profiles.iter().position(|p| p.name == name);
        self.profiles[k].name = name.to_owned();
        if let Some(other) = other {
            self.profiles.remove(other);
        }
        self.profile = Some(name.to_owned());
    }

    pub(super) fn delete_profile(&mut self, k: usize) {
        self.before_change(tr!("Deleted “{name}”", name = self.profiles[k].name));
        self.profiles.remove(k);
        self.profile = None;
    }

    pub(super) fn undo_profiles(&mut self) {
        if let Some(u) = self.profiles_undo.take() {
            (self.profiles, self.profile) = (u.profiles, u.profile);
        }
    }
}

/// Where a profile goes and how it is played, for its button's tooltip.
fn profile_about(p: &ExportProfile) -> String {
    let place = p.instance.as_ref().map_or_else(|| p.folder.display().to_string(), |i| i.name.clone());
    format!("{}\n{}", tr!("Java {version} · {place}", version = p.version, place), rules_summary(&p.rules))
}

/// The profiles, one click each; the one chosen can be updated, renamed,
/// deleted, and the last of these changes undone.
pub(super) fn profiles(ui: &mut Ui, form: &mut ExportForm) {
    let pal = Palette::of(ui);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr!("Profile")).size(12.0).color(pal.weak));
        let mut pick = None;
        for (k, p) in form.profiles.iter().enumerate() {
            let mut name: String = p.name.chars().take(NAME_SHOWN).collect();
            if name.len() < p.name.len() {
                name.push('…');
            }
            if crate::widgets::toggle_button(ui, name, form.chosen() == Some(k)).on_hover_text(profile_about(p)).clicked() {
                pick = Some(p.clone());
            }
        }
        if let Some(p) = pick {
            form.use_profile(&p);
        }
        let changed = form.profile_changed();
        if let Some(k) = form.chosen() {
            let name = form.profiles[k].name.clone();
            if changed && ui.button(tr!("Update")).on_hover_text(tr!("Keep the settings below in “{name}”", name)).clicked() {
                form.save_profile(&name);
            }
            crate::widgets::form_menu_button(ui, theme::glyph(Icon::Ellipsis).to_string(), |ui| {
                if let Some(new) = crate::widgets::name_prompt(ui, Id::unique("rename export profile"), tr!("Rename the profile"), &name, |n| n != name && form.profiles.iter().any(|p| p.name == n)) {
                    form.rename_profile(k, &new);
                    return;
                }
                ui.separator();
                if ui.button(theme::with_icon(Icon::Trash2, tr!("Delete the profile"))).clicked() {
                    form.delete_profile(k);
                    ui.close();
                }
            })
            .response
            .on_hover_text(tr!("Rename or delete “{name}”", name));
        }
        if form.chosen().is_none() || changed {
            let start = export_profiles::free_name(&form.profiles, form.instance.as_ref().map_or_else(|| tr!("My export"), |i| i.name.as_str()));
            crate::widgets::form_menu_button(ui, tr!("Save as profile…"), |ui| {
                if let Some(name) = crate::widgets::name_prompt(ui, Id::unique("save export profile"), tr!("Keep the folder, version and settings as"), &start, |n| form.profiles.iter().any(|p| p.name == n)) {
                    form.save_profile(&name);
                }
            })
            .response
            .on_hover_text(tr!("The folder, the version, the rules, the border and the data packs, picked again in one click for any map"));
        }
        let mut undo = false;
        if let Some(u) = &form.profiles_undo {
            ui.label(RichText::new(&u.said).size(11.5).color(pal.weak));
            undo = ui.button(theme::with_icon(Icon::Undo2, tr!("Undo"))).clicked();
        }
        if undo {
            form.undo_profiles();
        }
    });
    for note in &form.notes {
        ui.add(egui::Label::new(RichText::new(note).size(11.5).color(pal.danger)).wrap());
    }
}

/// The folder of the worlds, its button, and the instances installed here,
/// each its saves and its version at once.
pub(super) fn folder_row(ui: &mut Ui, form: &mut ExportForm) {
    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
        if ui.button(theme::glyph(Icon::FolderOpen).to_string()).on_hover_text(tr!("Choose the folder")).clicked() {
            choose_folder(form);
        }
        let games = form.games.as_mut().map(|g| g.list().to_vec()).unwrap_or_default();
        if !games.is_empty() {
            crate::widgets::menu_button(ui, tr!("Instances"), |ui| {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for g in &games {
                        let label = match &g.minecraft {
                            Some(v) => format!("{}  ·  {v}", g.name),
                            None => g.name.clone(),
                        };
                        let on = form.instance.as_ref().is_some_and(|i| i.dir == g.dir);
                        if ui.selectable_label(on, label).on_hover_text(g.dir.display().to_string()).clicked() {
                            form.use_instance(g);
                            ui.close();
                        }
                    }
                });
            })
            .on_hover_text(tr!("Export into an instance of your launchers, for the version it plays"));
        }
        ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
            let path = form.parent.display().to_string();
            ui.add(egui::Label::new(RichText::new(&path).size(11.5)).truncate()).on_hover_text(path);
        });
    });
}

fn choose_folder(form: &mut ExportForm) {
    let start = form.parent.ancestors().find(|p| p.is_dir()).map(PathBuf::from).unwrap_or_default();
    if let Some(dir) = rfd::FileDialog::new().set_directory(start).pick_folder() {
        form.notes.clear();
        form.set_folder(dir);
    }
}

/// Rules ▸ the rules, game mode and difficulty a map never exported opens
/// with.
pub(super) fn usual_rules(ui: &mut Ui, form: &mut ExportForm) {
    let now = form.played();
    ui.horizontal(|ui| {
        let mut on = form.default_rules == Some(now);
        if crate::widgets::checkbox(ui, &mut on, tr!("Use for new maps")).on_hover_text(tr!("A map never exported opens with this game mode, difficulty and rules. One exported before keeps its own, and a profile brings its own")).changed() {
            form.default_rules = on.then_some(now);
        }
        if let Some(usual) = form.default_rules.filter(|d| *d != now)
            && ui.button(tr!("Back to those of new maps")).on_hover_text(rules_summary(&usual.rules)).clicked()
        {
            form.play(usual);
        }
    });
    ui.add_space(8.0);
}

/// The box over the buttons: the summary, or why nothing can be exported.
fn block(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let pal = Palette::of(ui);
    egui::Frame::new().fill(pal.well()).stroke(Stroke::new(1.0, pal.border)).corner_radius(theme::GROUP_RADIUS).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, add);
}

/// What to know before exporting: whether the folder is there; the size, the
/// time, the disk's room and the version; the world replaced. Whether the
/// world's folder exists.
pub(super) fn before(ui: &mut Ui, form: &mut ExportForm, known: &Known) -> bool {
    let pal = Palette::of(ui);
    if let Some(missing) = form.missing.clone() {
        let folder = form.parent.display().to_string();
        let text = match &missing {
            Missing::Drive(name) => tr!("The drive “{name}” is not connected: plug it in, or choose another folder.", name),
            Missing::Instance(name) => tr!("The instance “{name}” is not there any more ({folder}): choose another folder.", name, folder),
            Missing::Folder => tr!("The folder {folder} is not there any more: make it again, or choose another.", folder),
        };
        block(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).color(pal.danger)).wrap());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if missing == Missing::Folder
                    && ui.button(tr!("Make it again")).clicked()
                    && let Err(e) = std::fs::create_dir_all(&form.parent)
                {
                    form.notes = vec![tr!("The folder could not be made: {e}", e)];
                }
                if ui.button(tr!("Choose another folder…")).clicked() {
                    choose_folder(form);
                }
            });
        });
        return false;
    }
    if !form.testing {
        summary(ui, form, known);
    }
    let exists = form.parent.join(massif_anvil::folder_name(&form.name)).exists();
    if exists {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.colored_label(pal.danger, tr!("This folder already exists."));
            crate::widgets::checkbox(ui, &mut form.overwrite, tr!("Replace its region files (everything else is kept)")).on_hover_text(tr!("The world there stays until the new one is complete: the disk needs room for both"));
        });
        let (text, bad) = match known.facts.as_ref().map(|f| &f.there) {
            Some(Some(e)) => replaced(form, e),
            _ => (tr!("Looking at the world there…").to_owned(), false),
        };
        ui.add(egui::Label::new(RichText::new(text).size(11.5).color(if bad { pal.danger } else { pal.weak })).wrap());
    }
    exists
}

/// What an export would replace, and whether to be careful: the folder holds
/// no world.
fn replaced(form: &ExportForm, e: &Existing) -> (String, bool) {
    if !e.world && e.regions == 0 {
        return (tr!("This folder holds no Minecraft world: the new one would be written among its files.").to_owned(), true);
    }
    let mut said = Vec::new();
    if let Some(saved) = e.saved {
        // The latest version its world can be of: that of its number, or the
        // one a snapshot came after.
        let version = e.data_version.and_then(|dv| form.versions.iter().filter(|(t, _)| t.data_version <= dv && t.data_version > 0).max_by_key(|(t, _)| t.data_version));
        let when = home::ago(saved);
        said.push(match version {
            Some((t, _)) => tr!("A world of Java {version}, last saved: {when}.", version = t.name, when),
            None => tr!("Last saved: {when}.", when),
        });
    }
    said.push(if e.regions == 0 {
        tr!("Replaced: its level.dat (its rules, its spawn, the player of a world played alone).").to_owned()
    } else {
        trn!("Replaced: {n} region file ({size}) and its level.dat (its rules, its spawn, the player of a world played alone).", "Replaced: {n} region files ({size}) and its level.dat (its rules, its spawn, the player of a world played alone).", n = e.regions, size = panels::human(e.bytes))
    });
    (said.join(" "), false)
}

/// The export in four figures.
fn summary(ui: &mut Ui, form: &ExportForm, known: &Known) {
    let pal = Palette::of(ui);
    let estimate = known.estimate.as_ref().and_then(Option::as_ref);
    let packs = known.facts.as_ref().map_or(0, |f| f.packs);
    let wait = || match &known.estimate {
        Some(None) => (tr!("Not known").to_owned(), tr!("the map could not be measured").to_owned()),
        _ => (tr!("Measuring…").to_owned(), tr!("a few tiles are exported to know").to_owned()),
    };
    let size = estimate.map_or_else(wait, |e| {
        let chunks = home::thousands(e.chunks.min(i32::MAX as usize) as i32);
        (tr!("About {size}", size = panels::human(e.bytes + packs)), trn!("{chunks} chunks, {n} region file", "{chunks} chunks, {n} region files", n = e.regions, chunks))
    });
    let time = estimate.map_or_else(wait, |e| {
        let time = export_profiles::about(e.time.mul_f32(known.pace.unwrap_or(1.0))).as_secs_f64();
        let from = match known.pace {
            Some(_) => tr!("as the last export to this disk went").to_owned(),
            None if e.measured == e.tiles => tr!("measured on the whole map").to_owned(),
            None => tr!("measured on {n} tiles of the map", n = e.measured),
        };
        (tr!("About {time}", time = crate::travel::duration(time)), from)
    });
    let disk = export_profiles::disk_name(&form.parent);
    let disk = if disk.is_empty() { tr!("this computer's disk").to_owned() } else { disk };
    let free = known.facts.as_ref().and_then(|f| f.free);
    let short = matches!((free, estimate), (Some(f), Some(e)) if f < e.bytes + packs);
    let room = match free {
        Some(f) if short => (tr!("Not enough room").to_owned(), tr!("{free} free on {disk}", free = panels::human(f), disk)),
        Some(f) => (tr!("{free} free", free = panels::human(f)), disk),
        None => ("–".to_owned(), disk),
    };
    let place = form.instance.as_ref().map_or_else(|| jobs::display_name(&form.parent), |i| i.name.clone());
    let game = (tr!("Java {name}", name = form.target.name), tr!("into {place}", place));
    block(ui, |ui| {
        ui.columns(4, |cols| {
            for (ui, (title, (value, from), bad)) in cols.iter_mut().zip([(tr!("Size"), size, false), (tr!("Duration"), time, false), (tr!("Disk"), room, short), (tr!("Game"), game, false)]) {
                ui.spacing_mut().item_spacing.y = 2.0;
                for text in [RichText::new(title).size(11.5).color(pal.weak), RichText::new(value).medium().color(if bad { pal.danger } else { pal.text }), RichText::new(from).size(11.5).color(pal.weak)] {
                    ui.add(egui::Label::new(text).truncate());
                }
            }
        });
    });
}

#[cfg(test)]
#[path = "export_ui_tests.rs"]
mod tests;
