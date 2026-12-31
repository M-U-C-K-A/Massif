use super::assist::Assist;
use super::*;
use crate::doc::Document;
use crate::map_render::{MapStyle, render_region};
use egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
use massif_core::World;
use std::fs;

const STARTERS: &[(&str, &str)] = &[
    ("plant-forest.lua", include_str!("starters/plant-forest.lua")),
    ("map-report.lua", include_str!("starters/map-report.lua")),
    ("sand-belt.lua", include_str!("starters/sand-belt.lua")),
    ("snow-caps.lua", include_str!("starters/snow-caps.lua")),
    ("terraces.lua", include_str!("starters/terraces.lua")),
];

fn install_starters(folder: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(folder)?;
    for (name, source) in STARTERS {
        match fs::File::create_new(folder.join(name)) {
            Ok(mut file) => file.write_all(source.as_bytes())?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

const PREVIEW_WIDTH: f32 = 440.;
const MIN_SIZE: egui::Vec2 = egui::vec2(620., 480.);
const MIN_CONTROLS_WIDTH: f32 = 360.;

fn controls_width(available: f32, gap: f32) -> Option<f32> {
    let width = available - gap - PREVIEW_WIDTH;
    (width >= MIN_CONTROLS_WIDTH).then_some(width)
}

type Revision = (u64, u64, usize);

pub struct ScriptsPage {
    folder: PathBuf,
    files: Vec<PathBuf>,
    search: String,
    form: Option<ScriptForm>,
    draft: String,
    assist: Assist,
    staged: Option<(Box<World>, String)>,
    revision: Option<Revision>,
    image: Option<egui::TextureHandle>,
    now: bool,
    picker: terrain_picker::Picker,
    highlight: bool,
    colors: Vec<[u8; 3]>,
    mask: Option<egui::TextureHandle>,
    message: String,
    pub(crate) marketplace: bool,
    pub(crate) grow_trees: bool,
    pub(crate) layer_settings: Option<(crate::layers::Kind, usize)>,
    detached: bool,
    expanded: bool,
    editing: bool,
    layers: layer_picker::Picker,
    shown_revision: Option<Revision>,
}

fn insert_code(ui: &Ui, id: egui::Id, source: &mut String, code: &str) {
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let range = state.cursor.char_range().map(|r| r.as_sorted_char_range());
    let byte = |index: usize| source.char_indices().nth(index).map_or(source.len(), |(b, _)| b);
    let span = range.map_or(source.len()..source.len(), |r| byte(r.start.0)..byte(r.end.0));
    let end = source[..span.start].chars().count() + code.chars().count();
    source.replace_range(span, code);
    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
    state.store(ui.ctx(), id);
    ui.memory_mut(|m| m.request_focus(id));
}

impl ScriptsPage {
    pub fn new() -> Self {
        Self::open(crate::preview::storage_dir().unwrap_or_else(std::env::temp_dir).join("scripts"))
    }

    pub(crate) fn open(folder: PathBuf) -> Self {
        let mut page = Self {
            folder,
            files: vec![],
            search: String::new(),
            form: None,
            draft: String::new(),
            assist: Assist::default(),
            staged: None,
            revision: None,
            image: None,
            now: true,
            picker: Default::default(),
            highlight: false,
            colors: std::iter::once([255, 42, 149]).chain(massif_script::overlay::COLORS.iter().map(|c| c.1)).collect(),
            mask: None,
            message: String::new(),
            marketplace: false,
            grow_trees: false,
            layer_settings: None,
            detached: false,
            expanded: false,
            editing: false,
            layers: Default::default(),
            shown_revision: None,
        };
        let installed = install_starters(&page.folder);
        page.refresh();
        if let Some(path) = page.files.first().cloned() {
            page.select(path);
        }
        if let Err(e) = installed {
            page.message = format!("Could not install starter scripts: {e}");
        }
        page
    }

    fn refresh(&mut self) {
        match fs::create_dir_all(&self.folder).and_then(|_| fs::read_dir(&self.folder)) {
            Ok(entries) => {
                self.files = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("lua") || s.eq_ignore_ascii_case("luau")))
                    .collect();
                self.files.sort();
            }
            Err(e) => self.message = e.to_string(),
        }
    }

    fn clear(&mut self) {
        self.picker = Default::default();
        self.staged = None;
        self.mask = None;
        self.image = None;
        self.now = true;
        self.revision = None;
        if let Some(f) = &mut self.form {
            f.state = State::Ready;
        }
    }

    fn select(&mut self, path: PathBuf) {
        match Script::load(&path) {
            Ok(script) => {
                self.clear();
                let mut form = ScriptForm::new(path);
                self.assist = Assist::default();
                self.layers = Default::default();
                self.editing = false;
                self.draft = script.source;
                form.preview_source = Some(self.draft.clone());
                self.form = Some(form);
                self.message.clear();
            }
            Err(e) => self.message = e,
        }
    }

    fn save(&mut self) -> bool {
        let Some(form) = &self.form else { return false };
        let path = form.path.clone();
        if let Err(e) = fs::write(&path, &self.draft) {
            self.message = e.to_string();
            return false;
        }
        self.select(path);
        self.editing = true;
        self.message = "Saved".into();
        true
    }

    fn create(&mut self, name: &std::ffi::OsStr, source: &str) {
        use std::io::Write;
        let path = self.folder.join(name);
        match fs::File::create_new(&path).and_then(|mut f| f.write_all(source.as_bytes())) {
            Ok(()) => {
                self.refresh();
                self.search.clear();
                self.select(path);
            }
            Err(e) => self.message = e.to_string(),
        }
    }

    pub fn running(&self) -> bool {
        self.form.as_ref().is_some_and(ScriptForm::running)
    }

    pub(crate) fn dirty(&self) -> bool {
        self.form.as_ref().is_some_and(|f| f.preview_source.as_ref() != Some(&self.draft))
    }

    pub fn show(&mut self, ctx: &egui::Context, doc: &mut Document, trees: Option<Arc<massif_core::blockset::BlockSet>>, enabled: bool) -> bool {
        let detached = self.detached;
        let mut close = false;
        let mut draw = |ui: &mut Ui| {
            if !enabled {
                ui.disable();
            }
            close |= self.ui(ui, doc, trees.clone());
        };
        if detached {
            let builder = egui::ViewportBuilder::default()
                .with_title("Scripts — Massif")
                .with_app_id(crate::preview::APP_ID)
                .with_inner_size([1380., 900.])
                .with_min_inner_size(MIN_SIZE + egui::Vec2::splat(2. * theme::PAD))
                .with_resizable(true);
            let requested = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("massif-scripts"), builder, |ui, _| {
                let requested = ui.ctx().input(|i| i.viewport().close_requested());
                if requested {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(Palette::of(ui).panel).inner_margin(theme::PAD as i8))
                    .show(ui, &mut draw);
                requested
            });
            close |= requested;
        } else {
            let size = (ctx.content_rect().size() - egui::vec2(40., 60.)).min(egui::vec2(1440., 950.));
            egui::Window::new("Scripts")
                .id(egui::Id::unique("local-scripts-workspace"))
                .default_pos(ctx.content_rect().center() - size * 0.5)
                .default_size(size)
                .min_size(MIN_SIZE)
                .title_bar(false)
                .frame(
                    egui::Frame::window(&ctx.global_style())
                        .inner_margin(theme::PAD as i8)
                        .corner_radius(theme::card_radius(ctx)),
                )
                .resizable(true)
                .collapsible(false)
                .show(ctx, &mut draw);
        }
        if self.detached != detached {
            ctx.request_repaint();
        }
        if close && (self.running() || self.dirty()) {
            self.message = if self.running() {
                "Stop the preview before closing."
            } else {
                "Save or revert your edits before closing."
            }
            .into();
            return false;
        }
        close
    }

    fn ui(&mut self, ui: &mut Ui, doc: &mut Document, trees: Option<Arc<massif_core::blockset::BlockSet>>) -> bool {
        let revision = (doc.generation, doc.revision, doc.dim);
        let width = ui.available_width();
        if self.shown_revision != Some(revision) {
            self.image = None;
            self.picker = Default::default();
            self.shown_revision = Some(revision);
        }
        let mut close = false;
        let busy = self.running();
        let dirty = self.dirty();
        if !busy && self.revision.is_some_and(|r| r != revision) {
            self.clear();
            self.message = "World changed. Preview again.".into();
        }
        let pal = Palette::of(ui);
        ui.horizontal(|ui| {
            theme::header_style(ui);
            ui.set_height(theme::HEADER_CONTROL_H);
            ui.add(egui::Label::new(RichText::new(theme::with_icon(Icon::FileCode, "Scripts")).medium()).selectable(false))
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(self.folder.display().to_string());
            ui.add_space(8.);
            let marketplace = egui::Button::new(RichText::new("Marketplace").color(egui::Color32::BLACK))
                .fill(egui::Color32::from_rgb(255, 112, 40));
            if ui.add(marketplace).on_hover_text("Open Massif Workshop").clicked() {
                self.marketplace = true;
            }
            if !busy && self.staged.is_none() && ui.button(theme::with_icon(Icon::TreePine, "Trees")).on_hover_text("Grow trees").clicked() {
                self.grow_trees = true;
            }
            if self.editing && self.form.is_some() {
                let toggle = if dirty { "Save & close" } else { "Show output" };
                if ui.add_enabled(!busy, egui::Button::new(toggle).selected(true)).clicked()
                    && (!dirty || self.save())
                {
                    self.editing = false;
                    self.expanded = false;
                }
            }
            if self.editing && !busy && self.form.is_some() {
                let (icon, label) = if self.expanded {
                    (Icon::Minimize2, "Show controls")
                } else {
                    (Icon::Maximize2, "Expand editor")
                };
                if crate::widgets::row_button(ui, icon, label, pal.text).clicked() {
                    self.expanded = !self.expanded;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui
                    .add_enabled_ui(!busy && !dirty, |ui| crate::widgets::row_button(ui, Icon::X, "Close", pal.danger))
                    .inner
                    .clicked();
                if !ui.ctx().embed_viewports() {
                    let (icon, label) = if self.detached {
                        (Icon::Minimize2, "Move back")
                    } else {
                        (Icon::PictureInPicture2, "Pop out")
                    };
                    if crate::widgets::row_button(ui, icon, label, pal.text).clicked() {
                        self.detached = !self.detached;
                    }
                }
                if !self.message.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&self.message).color(pal.weak)).truncate().selectable(false))
                        .on_hover_text(&self.message);
                }
            });
        });
        ui.separator();
        let left = (width * 0.21).clamp(150., 225.);
        let height = ui.available_height().max(200.);
        ui.horizontal_top(|ui| {
            if !self.expanded {
                ui.vertical(|ui| {
                    ui.set_width(left);
                    ui.add_enabled_ui(!busy && !dirty, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("New script").clicked() {
                                let name = (1..).map(|i| format!("untitled_{i}.lua")).find(|s| !self.folder.join(s).exists()).unwrap();
                                self.create(name.as_ref(), "-- script.hideCmdLineParams=true\n\nprint('Hello, Massif!')\n");
                                self.editing = true;
                            }
                            if ui.button("Import…").clicked()
                                && let Some(path) = rfd::FileDialog::new().add_filter("Lua", &["lua", "luau"]).pick_file()
                            {
                                match Script::load(&path) {
                                    Ok(s) => self.create(path.file_name().unwrap(), &s.source),
                                    Err(e) => self.message = e,
                                }
                            }
                        });
                        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search scripts"));
                        let query = self.search.to_lowercase();
                        let mut pick = None;
                        egui::ScrollArea::vertical()
                            .id_salt("library")
                            .scroll_bar_visibility(AlwaysHidden)
                            .max_height((height - 115.).max(80.))
                            .show(ui, |ui| {
                                for path in &self.files {
                                    let name = path.file_name().unwrap().to_string_lossy();
                                    if name.to_lowercase().contains(&query) && ui.selectable_label(self.form.as_ref().is_some_and(|f| f.path == *path), name.as_ref()).clicked() {
                                        pick = Some(path.clone());
                                    }
                                }
                            });
                        if let Some(path) = pick {
                            self.select(path);
                        }
                    });
                });
            }
            let available = ui.available_width();
            let split = controls_width(available, ui.spacing().item_spacing.x)
                .filter(|_| !self.expanded && self.form.is_some());
            let compact = split.is_none() && !self.expanded;
            ui.vertical(|ui| {
                ui.set_width(split.unwrap_or(available));
                egui::ScrollArea::vertical()
                    .id_salt(("script-controls", self.expanded, self.editing))
                    .max_height(if self.editing { height - 32. } else { height })
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(AlwaysHidden)
                    .show(ui, |ui| {
                        let bottom = ui.cursor().top() + height;
                        let Some(form) = self.form.as_mut() else {
                            ui.heading("Start with a local script");
                            ui.label("Import a Lua file or create a script. Preview runs on a copy of the world with file access disabled.");
                            return;
                        };
                        if !self.expanded {
                            let mut action = Choice::Keep;
                            ui.add_enabled_ui(self.staged.is_none() && !dirty, |ui| {
                                action = form.ui(ui, doc, Some(&mut self.layer_settings), Some(&mut self.editing));
                            });
                            match action {
                                Choice::Run => {
                                    self.revision = Some((doc.generation, doc.revision, doc.dim));
                                    self.message.clear();
                                    form.start(doc.world.snapshot(), doc.dim, None, trees);
                                }
                                Choice::Apply(world, label) if self.revision == Some(revision) => {
                                    self.mask = None;
                                    self.staged = Some((world, label));
                                    self.now = false;
                                    self.image = None;
                                }
                                _ => {}
                            }
                            ui.separator();
                        }
                        if !self.editing {
                            if !compact { form.output(ui, Some(bottom)); }
                        } else {
                            let editor_id = egui::Id::unique(("script-source", &form.path));
                            ui.add_enabled_ui(!busy && self.staged.is_none() && !form.running(), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong("Lua source");
                                    self.assist.button(ui, &self.draft);
                                    if let Some(code) = self.layers.insert(ui, doc, &mut self.layer_settings) {
                                        self.assist = Assist::default();
                                        insert_code(ui, editor_id, &mut self.draft, &code);
                                    }
                                    if ui.add_enabled(dirty, egui::Button::new("Save")).clicked() {
                                        self.save();
                                    }
                                    if dirty && ui.button("Revert").clicked() {
                                        self.assist = Assist::default();
                                        self.draft = self.form.as_ref().unwrap().preview_source.clone().unwrap();
                                    }
                                });
                                self.assist.form(ui, &mut self.draft);
                                let rows = ((height - if self.expanded { 100. } else { 290. }) / ui.text_style_height(&egui::TextStyle::Monospace)).max(12.) as usize;
                                ui.scope(|ui| {
                                    // The default pill-shaped input frame overlaps multiline text.
                                    let id = editor_id;
                                    let pal = Palette::of(ui);
                                    let focused = ui.memory(|m| m.has_focus(id));
                                    let frame = egui::Frame::new()
                                        .fill(pal.well())
                                        .stroke(egui::Stroke::new(1.0, if focused { pal.accent } else { pal.border }))
                                        .corner_radius(theme::GROUP_RADIUS)
                                        .inner_margin(egui::Margin::symmetric(11, 8));
                                    self.assist.before_edit(ui, id, &mut self.draft);
                                    let output = egui::TextEdit::multiline(&mut self.draft)
                                        .id(id)
                                        .frame(frame)
                                        .code_editor()
                                        .desired_rows(rows)
                                        .desired_width(f32::INFINITY)
                                        .show(ui);
                                    self.assist.after_edit(ui, id, &self.draft, output);
                                });
                            });
                        }
                        if compact {
                            ui.horizontal(|ui| self.actions(ui, doc));
                            ui.columns(2, |cols| {
                                if let Some(form) = &self.form {
                                    form.output(&mut cols[0], Some(bottom));
                                }
                                self.map(&mut cols[1], doc, bottom, false);
                            });
                        }
                    });
                if self.editing {
                    egui::ScrollArea::horizontal()
                        .id_salt("completion-strip")
                        .scroll_bar_visibility(AlwaysHidden)
                        .show(ui, |ui| {
                            self.assist.suggestions(ui, &mut self.draft);
                        });
                }
            });
            if split.is_some() {
                ui.vertical(|ui| {
                    ui.set_width(PREVIEW_WIDTH);
                    egui::ScrollArea::vertical()
                        .id_salt("preview-map")
                        .max_height(height)
                        .scroll_bar_visibility(AlwaysHidden)
                        .show(ui, |ui| self.map(ui, doc, ui.cursor().top() + height, true));
                });
            }
        });
        close
    }

    fn actions(&mut self, ui: &mut Ui, doc: &mut Document) {
        let ready = self.staged.is_some();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            theme::header_style(ui);
            let pal = Palette::of(ui);
            let busy = self.running();
            if ui
                .add_enabled(ready && !self.dirty() && !busy, theme::primary_button(ui, "Run"))
                .on_disabled_hover_text("Preview the script first")
                .clicked()
            {
                if let Some((world, label)) = self.staged.take() {
                    doc.apply_script(*world, &label);
                    self.clear();
                    self.message = format!("{label} applied");
                }
            }
            if ui
                .add_enabled_ui(!busy && doc.history.can_redo(), |ui| crate::widgets::row_button(ui, Icon::Redo2, "Redo", pal.text))
                .inner
                .on_hover_text(doc.history.redo_label().unwrap_or_default())
                .clicked()
            {
                doc.redo();
                self.clear();
                self.message = "World change restored".into();
            }
            if ui
                .add_enabled_ui(!busy && doc.history.can_undo(), |ui| crate::widgets::row_button(ui, Icon::Undo2, "Undo", pal.text))
                .inner
                .on_hover_text(doc.history.undo_label().unwrap_or_default())
                .clicked()
            {
                doc.undo();
                self.clear();
                self.message = "World change undone".into();
            }
        });
    }

    fn map(&mut self, ui: &mut Ui, doc: &mut Document, bottom: f32, sidebar: bool) {
        let ready = self.staged.is_some();
        ui.horizontal(|ui| {
            if ui.selectable_value(&mut self.now, true, "Now").changed() {
                self.image = None;
            }
            ui.add_enabled_ui(ready, |ui| {
                if ui.selectable_value(&mut self.now, false, "After").changed() {
                    self.image = None;
                }
            });
            ui.add_enabled_ui(ready, |ui| {
                if ui.selectable_label(self.highlight && !self.now, "Overlay")
                    .on_hover_text("Highlight changed columns on After").clicked()
                {
                    self.highlight = self.now || !self.highlight;
                    if self.now {
                        self.now = false;
                        self.image = None;
                    }
                }
            });
            if sidebar { self.actions(ui, doc); }
        });
        let ready = self.staged.is_some();
        let can_pick = !ready && !self.running() && !self.dirty();
        let world = if self.now { &doc.world } else { &self.staged.as_ref().unwrap().0 };
        if let Some(dim) = world.dims.get(doc.dim)
            && let Some((lo, hi)) = dim.bounds()
        {
            let lod = massif_script::overlay::lod(lo, hi);
            let nx = (hi.x >> lod) - (lo.x >> lod) + 1;
            let nz = (hi.z >> lod) - (lo.z >> lod) + 1;
            let image = self.image.get_or_insert_with(|| {
                let style = MapStyle {
                    layered: world.meta.smooth.on,
                    ..Default::default()
                };
                let pixels = render_region(dim, &world.registry, world.meta.sea_level as f32, style, lod, lo.x * 128, lo.z * 128, nx, nz);
                ui.ctx().load_texture("script preview", pixels, Default::default())
            });
            // The renderer rounds outwards to whole chunks. Only show the map tiles inside them.
            let span = 1 << lod;
            let tiles = egui::vec2((hi.x - lo.x + 1) as f32, (hi.z - lo.z + 1) as f32);
            let padded = egui::vec2((nx * span) as f32, (nz * span) as f32);
            let offset = egui::vec2(lo.x.rem_euclid(span) as f32, lo.z.rem_euclid(span) as f32);
            let uv = egui::Rect::from_min_size((offset / padded).to_pos2(), tiles / padded);
            let width = ui.available_width();
            let mut size = egui::vec2(width, width * tiles.y / tiles.x);
            if !sidebar {
                let footer = if ready { 64. } else { 32. };
                let room = (bottom - ui.cursor().top() - footer).max(160.);
                size *= (room / size.y).min(1.);
            }
            let image_widget = egui::Image::new(&*image).uv(uv).maintain_aspect_ratio(false).fit_to_exact_size(size);
            let rect = ui.vertical_centered(|ui| ui.add(image_widget)).inner.rect;
            if can_pick && let Some(form) = &mut self.form {
                self.picker.show(ui, form, dim.ground(), world.meta.sea_level, lo, hi, rect, &mut self.colors[0]);
            }
            if self.highlight && !self.now && let Some(form) = &self.form {
                let overlay = &form.overlay;
                ui.horizontal_wrapped(|ui| {
                    if overlay.used.is_empty() {
                        ui.weak("No changed columns");
                    }
                    for &id in &overlay.used {
                        let label = if id == 1 { "Default" } else { massif_script::overlay::COLORS[id as usize - 2].0 };
                        if ui.color_edit_button_srgb(&mut self.colors[id as usize - 1])
                            .on_hover_text("Change this preview color").changed() {
                            self.mask = None;
                        }
                        ui.label(label);
                    }
                });
                if !overlay.used.is_empty() {
                    let mask = self.mask.get_or_insert_with(|| {
                        let mut pixels = egui::ColorImage::filled(image.size(), egui::Color32::TRANSPARENT);
                        for (pixel, &id) in pixels.pixels.iter_mut().zip(&overlay.pixels) {
                            if id != 0 {
                                let [r, g, b] = self.colors[id as usize - 1];
                                *pixel = egui::Color32::from_rgba_unmultiplied(r, g, b, 175);
                            }
                        }
                        ui.ctx().load_texture("script changes", pixels, egui::TextureOptions::NEAREST)
                    });
                    ui.painter().image(mask.id(), rect, uv, egui::Color32::WHITE);
                }
            }
        }
        if ready {
            ui.label("Preview ready · not applied");
            ui.horizontal(|ui| {
                if ui.button("Discard").clicked() {
                    self.clear();
                }
            });
        } else {
            ui.weak("Preview runs on a copy. File access is disabled.");
        }
        ui.add_space(10.);
        if self.editing && sidebar
            && let Some(form) = &self.form
        {
            form.output(ui, Some(bottom));
        }
    }
}

#[test]
fn scripts_page_starters_are_editable_and_run_offline() {
    use massif_core::generate::{GenParams, generate};
    let folder = std::env::temp_dir().join(format!("massif-starters-{}", std::process::id()));
    let page = ScriptsPage::open(folder.clone());
    assert_eq!(page.files.len(), STARTERS.len());
    let mut world = generate(&GenParams {
        tiles_x: 2,
        tiles_z: 2,
        ..Default::default()
    });
    for path in &page.files {
        let script = Script::load(path).unwrap();
        let mut params = script.descriptor().defaults();
        for (name, value) in &mut params {
            if name == "height" || name == "base" {
                *value = ParamValue::Integer(0);
            }
            if name == "above" || name == "below" {
                *value = ParamValue::Integer(256);
            }
        }
        let outcome = massif_script::preview(
            &script,
            massif_script::Options {
                args: vec![],
                params,
                base: folder.clone(),
                allow: vec![],
                world: Some((world.snapshot(), 0)),
                world_path: None,
                trees: None,
                out: Arc::new(|_| {}),
                progress: Default::default(),
                cancel: Default::default(),
            },
        );
        assert_eq!(outcome.ending, Ending::Done, "{}", path.display());
        assert_eq!(outcome.changed, script.file_name() != "map-report.lua", "{}", path.display());
    }
    fs::write(&page.files[0], "-- My edits").unwrap();
    fs::remove_file(&page.files[1]).unwrap();
    let reopened = ScriptsPage::open(folder.clone());
    assert_eq!(reopened.files, page.files);
    assert_eq!(fs::read_to_string(&page.files[0]).unwrap(), "-- My edits");
    for path in page.files {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(folder).unwrap();
}

#[test]
fn scripts_page_overlay_ignores_unchanged_and_restored_columns() {
    use massif_core::generate::{GenParams, generate};
    let world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..Default::default() });
    let script = Script {
        path: "colors.lua".into(),
        source: r#"
            local m = massif.map
            local x,z = m:bounds()
            local h = m:height(x,z)
            preview_color = RED
            m:set_height(x,z,75)
            m:set_height(x,z,h)
            preview_color = BLUE
            m:set_height(x+1,z,81)
            preview_color = GREEN
            m:set_height(x+1,z,81)
            preview_color = nil
            m:set_height(x+2,z,82)
        "#.into(),
    };
    let result = massif_script::preview(&script, massif_script::Options {
        args: vec![], params: vec![], base: std::env::temp_dir(), allow: vec![],
        world: Some((world, 0)), world_path: None, trees: None,
        out: Arc::new(|_| {}), progress: Default::default(), cancel: Default::default(),
    });
    assert_eq!(result.ending, Ending::Done);
    assert_eq!(&result.overlay.pixels[..3], &[0, 2, 1]);
    assert!(result.overlay.pixels[3..].iter().all(|&id| id == 0));
}

#[test]
fn scripts_page_terrain_filters_example() {
    use massif_core::generate::{GenParams, generate};
    let world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..Default::default() });
    let script = Script {
        path: "terrain-filters.lua".into(),
        source: include_str!("../../../../docs/terrain-filters.lua").into(),
    };
    let result = massif_script::preview(&script, massif_script::Options {
        args: vec![], params: script.descriptor().defaults(), base: std::env::temp_dir(), allow: vec![],
        world: Some((world, 0)), world_path: None, trees: None,
        out: Arc::new(|_| {}), progress: Default::default(), cancel: Default::default(),
    });
    assert_eq!(result.ending, Ending::Done);
}

#[test]
fn scripts_page_keeps_preview_width_until_controls_need_the_space() {
    for available in [1200., 960., 808.] {
        let center = controls_width(available, 8.).unwrap();
        assert_eq!(available - center - 8., 440.);
    }
    assert_eq!(controls_width(807., 8.), None);
}
