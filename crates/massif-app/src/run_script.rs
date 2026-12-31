//! File ▸ Run Script…: a script run on the open map, Massif's in Lua or
//! WorldPainter's in JavaScript. The dialog asks for the parameters its
//! descriptor names (and its arguments, unless it hides them), runs it on
//! a thread of its own over a copy of the map, shows what it prints, its
//! progress and the line of its error, and stops it when asked. What it
//! changed comes back as one step to undo.

use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::widgets::{Field, row, switch, well};
use egui::{RichText, Ui};
use massif_script::{Descriptor, Ending, Line, ParamKind, ParamValue, Progress, Script};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

mod layer_picker;
mod terrain_picker;

/// A parameter's value as the dialog holds it.
enum Value {
    Layers(layer_picker::Picker),
    Text(String),
    Number(f64),
    Flag(bool),
    File(Option<PathBuf>),
}

struct Running {
    lines: Receiver<Line>,
    progress: Arc<Progress>,
    cancel: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<massif_script::Outcome>>,
    started: Instant,
}

enum State {
    Ready,
    Running(Running),
    Done { ending: Ending, elapsed: Duration, changed: bool },
}

/// The dialog.
pub struct ScriptForm {
    path: PathBuf,
    descriptor: Descriptor,
    values: Vec<Value>,
    args: String,
    console: Vec<Line>,
    state: State,
    /// The source could not be read.
    unreadable: Option<String>,
    preview_source: Option<String>,
    overlay: massif_script::overlay::Overlay,
}

/// What the dialog wants done.
pub enum Choice {
    Keep,
    Close,
    /// Run it on a copy of the map: the app hands the copy over.
    Run,
    /// What the script made of the map, to take as one step to undo.
    Apply(Box<massif_core::World>, String),
}

impl ScriptForm {
    pub fn new(path: PathBuf) -> Self {
        let (descriptor, unreadable) = match Script::load(&path) {
            Ok(s) => (s.descriptor(), None),
            Err(e) => (Descriptor::default(), Some(e)),
        };
        let values = descriptor
            .params
            .iter()
            .map(|p| match p.parse(p.default.as_deref().unwrap_or("")) {
                ParamValue::Layers(_) => Value::Layers(Default::default()),
                ParamValue::String(s) => Value::Text(s),
                ParamValue::Integer(i) => Value::Number(i as f64),
                ParamValue::Float(f) => Value::Number(f),
                ParamValue::Boolean(b) => Value::Flag(b),
                ParamValue::File(f) => Value::File(f),
            })
            .collect();
        Self { path, descriptor, values, args: String::new(), console: Vec::new(), state: State::Ready, unreadable, preview_source: None, overlay: Default::default() }
    }

    pub fn name(&self) -> String {
        self.descriptor.name.clone().unwrap_or_else(|| self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }

    pub fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    /// Start the script on `world` (a copy of the map), showing dimension
    /// `dim`; the trees it asks for laid in the blocks of `trees`, a mod's.
    pub fn start(&mut self, world: massif_core::World, dim: usize, world_path: Option<PathBuf>, trees: Option<Arc<massif_core::blockset::BlockSet>>) {
        let preview = self.preview_source.is_some();
        let script = match self.preview_source.as_ref().map(|source| Ok(Script { path: self.path.clone(), source: source.clone() })).unwrap_or_else(|| Script::load(&self.path)) {
            Ok(s) => s,
            Err(e) => {
                self.console.push(Line::Error(e));
                return;
            }
        };
        // Read again: the script may have been edited since.
        self.descriptor = script.descriptor();
        let params = self
            .descriptor
            .params
            .iter()
            .zip(&self.values)
            .map(|(p, v)| {
                let value = match (p.kind, v) {
                    (ParamKind::Integer | ParamKind::Percentage, Value::Number(n)) => ParamValue::Integer(n.round() as i64),
                    (ParamKind::Float, Value::Number(n)) => ParamValue::Float(*n),
                    (ParamKind::Boolean, Value::Flag(b)) => ParamValue::Boolean(*b),
                    (ParamKind::File, Value::File(f)) => ParamValue::File(f.clone()),
                    (_, Value::Layers(picker)) => ParamValue::Layers(picker.selected.clone()),
                    (_, Value::Text(t)) => p.parse(t),
                    _ => p.parse(p.default.as_deref().unwrap_or("")),
                };
                (p.name.clone(), value)
            })
            .collect();
        let args: Vec<String> = if self.descriptor.hide_command_line { Vec::new() } else { self.args.lines().map(str::to_owned).filter(|l| !l.is_empty()).collect() };
        let (tx, rx) = channel();
        let progress = Arc::new(Progress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let folder = script.folder();
        let options = massif_script::Options {
            args,
            params,
            base: folder,
            allow: Vec::new(),
            world: Some((world, dim)),
            world_path,
            trees,
            out: Arc::new(move |line| {
                let _ = tx.send(line);
            }),
            progress: progress.clone(),
            cancel: cancel.clone(),
        };
        self.console.clear();
        let handle = std::thread::Builder::new()
            .name("script".into())
            .stack_size(16 << 20)
            .spawn(move || if preview { massif_script::preview(&script, options) } else { massif_script::run(&script, options) })
            .ok();
        if handle.is_none() {
            self.console.push(Line::Error("Could not start script worker".into()));
            return;
        }
        self.state = State::Running(Running { lines: rx, progress, cancel, handle, started: Instant::now() });
    }

    pub fn ui(&mut self, ui: &mut Ui, doc: &mut crate::doc::Document, mut settings: Option<&mut Option<(crate::layers::Kind, usize)>>, editing: Option<&mut bool>) -> Choice {
        let pal = Palette::of(ui);
        let mut choice = Choice::Keep;
        let preview = self.preview_source.is_some();
        if !preview { ui.set_width(620.0); }
        let missing = self.descriptor.params.iter().zip(&self.values).any(|(p, v)| {
            !p.optional && matches!(v, Value::Layers(picker) if picker.selected.is_empty())
        });
        ui.horizontal(|ui| {
            let title = |ui: &mut Ui| {
                ui.label(RichText::new(theme::glyph(Icon::FileCode).to_string()).size(17.0).color(pal.accent));
                ui.add(egui::Label::new(RichText::new(self.name()).size(16.0).bold()).truncate())
                    .on_hover_text(self.path.display().to_string());
            };
            if preview {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    choice = self.run_button(ui, missing);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), title);
                });
            } else {
                title(ui);
            }
        });
        let about = self.descriptor.description.clone().unwrap_or_else(|| if preview { "Local Lua script".to_owned() } else { tr!("A script: one of Massif's, in Lua, or one of WorldPainter's, run as it is.").to_owned() });
        ui.add(egui::Label::new(RichText::new(about).size(12.0).color(pal.weak)).wrap());
        if !preview { ui.label(RichText::new(self.path.display().to_string()).size(11.0).color(pal.weak)); }
        ui.add_space(10.0);
        if let Some(e) = &self.unreadable {
            ui.label(RichText::new(e).color(pal.danger));
        }

        // Its parameters and arguments, while it is not running.
        let editable = !self.running();
        if !self.descriptor.params.is_empty() {
            ui.add_enabled_ui(editable, |ui| {
                well(ui, |ui| {
                    for (p, v) in self.descriptor.params.iter().zip(self.values.iter_mut()) {
                        let label = if p.optional { tr!("{name} (optional)", name = p.label()) } else { p.label().to_owned() };
                        if let Value::Layers(picker) = v {
                            row(ui, &label, |ui| picker.ui(ui, doc, settings.as_deref_mut()));
                            continue;
                        }
                        if p.kind == ParamKind::Species && let Value::Text(key) = v {
                            row(ui, &label, |ui| {
                                if let Some(picked) = crate::species_ui::script_picker(ui, ("script species", &p.name), key) {
                                    *key = picked;
                                }
                            });
                            continue;
                        }
                        row(ui, &label, |ui| {
                            let r = match v {
                                Value::Layers(_) => unreachable!(),
                                Value::Text(t) => ui.add(egui::TextEdit::singleline(t).desired_width(220.0)),
                                Value::Number(n) if p.bounds().is_some() => {
                                    let (lo, hi) = p.bounds().unwrap();
                                    let decimals = if p.kind == ParamKind::Integer { 0 } else { 4 };
                                    ui.add(Field::new(n, lo..=hi).max_decimals(decimals).width(210.0))
                                        .on_hover_text(format!("{lo} … {hi}"))
                                }
                                Value::Number(n) => match p.kind {
                                    ParamKind::Percentage => ui.add(Field::new(n, 0.0..=100.0).suffix(" %").max_decimals(0).width(140.0)),
                                    // Numbers without bounds: typed or dragged, no bar to fill.
                                    ParamKind::Integer => crate::widgets::drag(ui, egui::DragValue::new(n).speed(1.0).max_decimals(0)),
                                    _ => crate::widgets::drag(ui, egui::DragValue::new(n).speed(0.1).max_decimals(4)),
                                },
                                Value::Flag(b) => switch(ui, b),
                                Value::File(f) => {
                                    let shown = f.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| tr!("None").to_owned());
                                    let r = ui.button(theme::with_icon(Icon::FolderOpen, &shown));
                                    if r.clicked()
                                        && let Some(path) = rfd::FileDialog::new().set_title(p.label()).pick_file()
                                    {
                                        *f = Some(path);
                                    }
                                    r
                                }
                            };
                            if let Some(d) = &p.description {
                                r.on_hover_text(d);
                            }
                        });
                    }
                });
            });
            ui.add_space(8.0);
        }
        if !self.descriptor.hide_command_line {
            ui.label(RichText::new(tr!("Arguments, one a line")).size(11.5).color(pal.weak).medium());
            ui.add_enabled(editable, egui::TextEdit::multiline(&mut self.args).desired_rows(2).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
            ui.add_space(8.0);
        }

        if missing { ui.weak("Choose at least one layer for each required selection."); }
        // What it prints.
        self.receive(ui.ctx());
        if !preview {
            self.output(ui, None);
        }

        // How far it is, and how it ended.
        match &self.state {
            State::Running(run) => {
                let fraction = run.progress.fraction();
                let label = run.progress.label();
                let elapsed = run.started.elapsed().as_secs_f32();
                let text = if label.is_empty() { tr!("Running · {elapsed:.0} s", elapsed) } else { format!("{label} · {elapsed:.0} s") };
                // Until the script says how far it is, a wave.
                crate::widgets::progress(ui, (fraction > 0.0).then_some(fraction), ui.available_width());
                ui.label(RichText::new(text).size(11.5).color(pal.weak));
                // The output and the progress as they come.
                ui.ctx().request_repaint_after(Duration::from_millis(150));
            }
            State::Done { ending, elapsed, changed } => {
                let secs = elapsed.as_secs_f32();
                let (text, colour) = match ending {
                    Ending::Done | Ending::Exit(0) if *changed && preview => (tr!("Preview ready · no changes applied").to_owned(), pal.success),
                    Ending::Done | Ending::Exit(0) if *changed => (tr!("Done in {secs:.2} s: the map changed, one step to undo.", secs), pal.success),
                    Ending::Done | Ending::Exit(0) => (tr!("Done in {secs:.2} s: the map did not change.", secs), pal.success),
                    Ending::Exit(code) => (tr!("The script ended with code {code}; the map is as it was.", code), pal.danger),
                    Ending::Cancelled => (tr!("Stopped; the map is as it was.").to_owned(), pal.weak),
                    Ending::Failed(e) => (
                        match e.line {
                            Some(line) => tr!("Error at line {line}; the map is as it was.", line),
                            None => tr!("Error; the map is as it was.").to_owned(),
                        },
                        pal.danger,
                    ),
                };
                ui.label(RichText::new(text).size(12.0).color(colour));
            }
            State::Ready => {}
        }
        if !preview {
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                choice = self.run_button(ui, missing);
                if editable {
                    if ui.button(tr!("Close")).clicked() {
                        choice = Choice::Close;
                    }
                    self.copy_output(ui);
                }
            });
        } else if editable && let Some(editing) = editing && !*editing {
            ui.add_space(10.0);
            let edit = egui::Button::new(RichText::new("Edit code").color(egui::Color32::BLACK))
                .fill(egui::Color32::from_rgb(255, 112, 40));
            *editing = ui.add(edit).clicked();
        }
        if let Some(applied) = self.finish() {
            choice = applied;
        }
        choice
    }

    fn run_button(&self, ui: &mut Ui, missing: bool) -> Choice {
        if let State::Running(run) = &self.state {
            if ui.button(tr!("Stop")).clicked() {
                run.cancel.store(true, Ordering::Relaxed);
            }
        } else {
            let label = if self.preview_source.is_some() {
                tr!("Preview")
            } else if matches!(self.state, State::Done { .. }) {
                tr!("Run again")
            } else {
                tr!("Run")
            };
            if ui.add_enabled(!missing && self.unreadable.is_none(), theme::primary_button(ui, label)).clicked() {
                return Choice::Run;
            }
        }
        Choice::Keep
    }

    fn copy_output(&self, ui: &mut Ui) {
        if !self.console.is_empty() && ui.button(theme::with_icon(Icon::Copy, tr!("Copy output"))).clicked() {
            let text: Vec<&str> = self
                .console
                .iter()
                .map(|l| match l {
                    Line::Out(t) | Line::Warn(t) | Line::Error(t) => t.as_str(),
                })
                .collect();
            ui.ctx().copy_text(text.join("\n"));
        }
    }

    fn output(&self, ui: &mut Ui, bottom: Option<f32>) {
        let pal = Palette::of(ui);
        let preview = self.preview_source.is_some();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr!("Output")).size(11.5).color(pal.weak).medium());
            if preview { self.copy_output(ui); }
        });
        self.output_body(ui, bottom);
    }

    fn output_body(&self, ui: &mut Ui, bottom: Option<f32>) {
        let pal = Palette::of(ui);
        let preview = self.preview_source.is_some();
        let frame = egui::Frame::new().fill(pal.well()).stroke(egui::Stroke::new(1.0, pal.border)).corner_radius(theme::GROUP_RADIUS).inner_margin(egui::Margin::same(8));
        let height = bottom.map_or(220., |y| (y - ui.cursor().top() - frame.total_margin().sum().y).max(80.));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().scroll_bar_visibility(if preview { egui::scroll_area::ScrollBarVisibility::AlwaysHidden } else { egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded }).max_height(height).min_scrolled_height(height).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                if self.console.is_empty() {
                    let hint = if self.running() { tr!("Running…") } else { tr!("What the script prints shows here.") };
                    ui.label(RichText::new(hint).size(11.5).color(pal.weak));
                }
                for line in &self.console {
                    let (text, colour) = match line {
                        Line::Out(t) => (t.as_str(), pal.text),
                        Line::Warn(t) => (t.as_str(), pal.weak),
                        Line::Error(t) => (t.as_str(), pal.danger),
                    };
                    ui.add(egui::Label::new(RichText::new(text).monospace().size(11.5).color(colour)).wrap());
                }
            });
        });
        if !preview { ui.add_space(8.0); }
    }

    /// Take what the script printed.
    fn receive(&mut self, _ctx: &egui::Context) {
        if let State::Running(run) = &self.state {
            while let Ok(line) = run.lines.try_recv() {
                self.console.push(line);
            }
        }
    }

    /// Once the script is done: its ending, and the map to take back.
    fn finish(&mut self) -> Option<Choice> {
        let State::Running(run) = &mut self.state else { return None };
        if !run.handle.as_ref().is_some_and(|h| h.is_finished()) {
            return None;
        }
        let Ok(outcome) = run.handle.take()?.join() else {
            self.console.push(Line::Error("Script worker failed".into()));
            self.state = State::Ready;
            return None;
        };
        while let Ok(line) = run.lines.try_recv() {
            self.console.push(line);
        }
        if let Ending::Failed(e) = &outcome.ending {
            self.console.push(Line::Error(e.to_string()));
            if !e.stack.is_empty() {
                self.console.push(Line::Error(e.stack.clone()));
            }
        }
        let ok = matches!(outcome.ending, Ending::Done | Ending::Exit(0));
        let changed = ok && outcome.changed;
        self.overlay = outcome.overlay;
        self.state = State::Done { ending: outcome.ending, elapsed: outcome.elapsed, changed };
        match (changed, outcome.world) {
            (true, Some(world)) => Some(Choice::Apply(Box::new(world), tr!("Script {name}", name = self.name()))),
            _ => None,
        }
    }
}

mod page;
pub use page::ScriptsPage;
mod assist;
