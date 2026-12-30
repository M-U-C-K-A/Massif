//! Objects ▸ Make rocks: the dialog of the rock maker. Ice spikes or a
//! boulder, a few settings, a picture of the rock they make on the stage of
//! Grow trees, then as many as asked, made in the background, added to the
//! object layer picked or to a new one.

use crate::doc::Document;
use crate::grow_trees::{COLUMN, FIELD, NEXT, blocks_of, head, info, percent, slide};
use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::tools::ToolState;
use crate::tree_view::stage;
use crate::widgets::{Field, row, well};
use egui::{RichText, Ui};
use massif_core::objects::ObjectDef;
use massif_core::rock::boulder::{Kind, MOST_SPIKES, Material, RockRecipe};
use massif_core::rock::strew;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The kinds offered: those whose look is good enough at every size they
/// come in.
const KINDS: [Kind; 2] = [Kind::Ice, Kind::Boulder];
/// The stones a boulder can be of.
const STONES: [Material; 7] = [Material::Granite, Material::PinkGranite, Material::Limestone, Material::Sandstone, Material::RedSandstone, Material::Basalt, Material::Slate];
/// How wide each kind goes, in blocks: narrower, it does not hold; wider, a
/// boulder is too plain for its size.
fn widths(kind: Kind) -> std::ops::RangeInclusive<f32> {
    if kind == Kind::Ice { 8.0..=MOST_SPIKES } else { 4.0..=24.0 }
}

fn kind_name(kind: Kind) -> &'static str {
    if kind == Kind::Ice { tr!("Ice spikes") } else { tr!("Boulder") }
}

/// A stone by the block most of it is laid in.
fn stone_name(m: Material) -> &'static str {
    match m {
        Material::Granite => tr!("Andesite"),
        Material::PinkGranite => tr!("Granite"),
        Material::Limestone => tr!("Calcite"),
        Material::Sandstone => tr!("Sandstone"),
        Material::RedSandstone => tr!("Red sandstone"),
        Material::Basalt => tr!("Basalt"),
        Material::Slate => tr!("Deepslate"),
        Material::Ice => tr!("Ice"),
        Material::Amethyst => tr!("Amethyst"),
        Material::Quartz => tr!("Quartz"),
    }
}

/// What is chosen for one kind.
#[derive(Debug, Clone, PartialEq)]
pub struct Set {
    pub recipe: RockRecipe,
    /// Great ones and smaller ones together.
    pub mixed: bool,
    pub count: usize,
}

/// The settings a kind starts from, the first one the kind's own.
fn presets(kind: Kind) -> [(&'static str, Set); 3] {
    let ice = |width: f32, height: f32, seed: u64, spikes: u16| RockRecipe { height, spikes, snow: 0.35, fallen: 0.8, ..RockRecipe::new(Kind::Ice, Material::Ice, width, seed) };
    let stone = |width: f32, moss: f32, fallen: f32| RockRecipe { height: (width * 0.5).round(), moss, fallen, ..RockRecipe::new(Kind::Boulder, Material::Granite, width, 14) };
    match kind {
        Kind::Ice => [
            (tr!("Ice field"), Set { recipe: ice(76.0, 74.0, 3, 11), mixed: true, count: strew::PIECES }),
            (tr!("Great burst"), Set { recipe: ice(72.0, 62.0, 6, 11), mixed: false, count: 4 }),
            (tr!("Single spikes"), Set { recipe: ice(10.0, 16.0, 20, 1), mixed: false, count: 6 }),
        ],
        _ => [
            (tr!("Mossy boulders"), Set { recipe: stone(15.0, 0.32, 0.35), mixed: false, count: 6 }),
            (tr!("Bare boulders"), Set { recipe: stone(15.0, 0.0, 0.35), mixed: false, count: 6 }),
            (tr!("Boulder field"), Set { recipe: stone(20.0, 0.32, 0.35), mixed: true, count: strew::PIECES }),
        ],
    }
}

/// The rocks made, and where they go.
pub struct Made {
    pub rocks: Vec<(ObjectDef, u16)>,
    pub set: Set,
    pub into: Option<u16>,
}

/// Rocks being made in the background.
struct Making {
    total: usize,
    done: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    out: Receiver<Vec<(ObjectDef, u16)>>,
    set: Set,
    into: Option<u16>,
}

impl Drop for Making {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The dialog of Make rocks.
pub struct RockForm {
    /// The kind shown, and what is chosen for each: one gone back to is as
    /// it was left.
    pub kind: usize,
    pub sets: [Set; KINDS.len()],
    pub seat: stage::Seat,
    pub nursery: stage::Nursery,
    making: Option<Making>,
}

/// What the dialog wants done.
pub enum Choice {
    Keep,
    Close,
    Add(Box<Made>),
}

impl Default for RockForm {
    fn default() -> Self {
        let first = |kind| {
            let [(_, set), ..] = presets(kind);
            set
        };
        Self { kind: 0, sets: KINDS.map(first), seat: Default::default(), nursery: Default::default(), making: None }
    }
}

impl RockForm {
    pub fn set(&mut self) -> &mut Set {
        &mut self.sets[self.kind]
    }

    /// The dialog; `layer`, the one picked: its number and its name.
    pub fn ui(&mut self, ui: &mut Ui, layer: Option<(u16, &str)>, catalogue: Option<&Arc<massif_assets::Catalogue>>) -> Choice {
        let pal = Palette::of(ui);
        let mut choice = Choice::Keep;
        let width = (ui.ctx().content_rect().width() - 96.0).clamp(660.0, 1840.0);
        ui.set_width(width);
        ui.horizontal(|ui| {
            ui.label(RichText::new(theme::glyph(Icon::Mountain).to_string()).size(17.0).color(pal.accent));
            ui.label(RichText::new(tr!("Make rocks")).size(16.0).bold());
            info(ui, tr!("Rocks made from a few settings, to paint as the map's other objects. Each seed makes another one."));
        });
        ui.add_space(8.0);
        let room = (crate::app::modal_room(ui.ctx()) - 96.0).max(200.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(COLUMN + 12.0);
                egui::ScrollArea::vertical().id_salt("make rocks settings").max_height(room).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(COLUMN);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        self.settings(ui);
                    });
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                self.preview(ui, room, catalogue);
            });
        });
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(m) = &self.making {
                let done = m.done.load(Ordering::Relaxed);
                if ui.button(tr!("Cancel")).clicked() {
                    self.making = None;
                    return;
                }
                crate::widgets::progress(ui, Some(done as f32 / m.total.max(1) as f32), 160.0);
                ui.label(RichText::new(tr!("Making {done} of {total}…", done, total = m.total)).size(12.0).color(pal.weak));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                match m.out.try_recv() {
                    Ok(rocks) => choice = Choice::Add(Box::new(Made { rocks, set: m.set.clone(), into: m.into })),
                    // (The thread died: the settings are still there.)
                    Err(TryRecvError::Disconnected) => self.making = None,
                    Err(TryRecvError::Empty) => {}
                }
                return;
            }
            let n = self.sets[self.kind].count;
            if ui.add(theme::primary_button(ui, trn!("Add {n} rock to a new layer", "Add {n} rocks to a new layer", n = n))).on_hover_text(tr!("The rocks are part of the map; nothing is written to disk.")).clicked() {
                self.start(ui.ctx(), None);
            }
            if let Some((k, name)) = layer
                && ui.button(tr!("Add to {name}", name)).clicked()
            {
                self.start(ui.ctx(), Some(k));
            }
            if ui.button(tr!("Cancel")).clicked() {
                choice = Choice::Close;
            }
        });
        choice
    }

    /// Make the rocks asked for on threads of their own: a great burst takes
    /// long enough for the window to stand still otherwise.
    fn start(&mut self, ctx: &egui::Context, into: Option<u16>) {
        use rayon::prelude::*;
        let set = self.sets[self.kind].clone();
        let all = strew::recipes(&set.recipe, set.count, set.mixed);
        let name = kind_name(set.recipe.kind);
        let (done, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (send, out) = channel();
        self.making = Some(Making { total: all.len(), done: done.clone(), stop: stop.clone(), out, set, into });
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("make rocks".into())
            .spawn(move || {
                let made: Option<Vec<(ObjectDef, u16)>> = all
                    .into_par_iter()
                    .enumerate()
                    .map(|(k, (r, often))| {
                        if stop.load(Ordering::Relaxed) {
                            return None;
                        }
                        let def = r.make(&format!("{name} {}", k + 1));
                        done.fetch_add(1, Ordering::Relaxed);
                        Some((def, often))
                    })
                    .collect();
                if let Some(made) = made {
                    let _ = send.send(made);
                    ctx.request_repaint();
                }
            })
            .expect("a thread");
    }

    fn settings(&mut self, ui: &mut Ui) {
        head(ui, tr!("Kind"), None);
        let names = KINDS.map(kind_name);
        let on: Vec<bool> = (0..KINDS.len()).map(|k| k == self.kind).collect();
        if let Some(k) = crate::widgets::button_group(ui, "rock kind", &names, &on) {
            self.kind = k;
        }
        let kind = KINDS[self.kind];
        let set = &mut self.sets[self.kind];
        head(ui, tr!("Presets"), None);
        let ready = presets(kind);
        // (Of any seed.)
        let is = |p: &Set| Set { recipe: RockRecipe { seed: set.recipe.seed, ..p.recipe.clone() }, ..p.clone() } == *set;
        if let Some(k) = crate::widgets::button_rows(ui, "rock presets", &ready.each_ref().map(|p| p.0), &ready.each_ref().map(|p| is(&p.1))) {
            *set = ready[k].1.clone();
        }
        head(ui, tr!("Size"), None);
        let r = &mut set.recipe;
        well(ui, |ui| {
            row(ui, tr!("Width"), |ui| {
                let (unit, was) = (blocks_of(r.width), r.width);
                if slide(ui, Field::new(&mut r.width, widths(kind)).max_decimals(0).suffix(unit)).on_hover_text(tr!("The height follows")).changed() {
                    r.height = (r.height * r.width / was).round().clamp(2.0, *widths(kind).end());
                }
            });
            row(ui, tr!("Height"), |ui| {
                let unit = blocks_of(r.height);
                slide(ui, Field::new(&mut r.height, 2.0..=*widths(kind).end()).max_decimals(0).suffix(unit));
            });
            row(ui, tr!("Sizes"), |ui| {
                if let Some(k) = crate::widgets::button_group(ui, "rock sizes", &[tr!("One size"), tr!("Mixed")], &[!set.mixed, set.mixed]) {
                    set.mixed = k == 1;
                }
                info(ui, tr!("Mixed makes a field: one great rock here and there, clusters of a third to half its size round it, small ones between them, each as far from the next as they are wide."));
            });
        });
        ui.add_space(8.0);
        well(ui, |ui| {
            if kind == Kind::Ice {
                row(ui, tr!("Spikes"), |ui| {
                    let field = Field::new(&mut r.spikes, 0..=14).custom_formatter(|v, _| if v < 0.5 { tr!("By its width").to_string() } else { format!("{v:.0}") });
                    slide(ui, field).on_hover_text(tr!("How many great spikes burst from one root; small ones stand round them"));
                });
            } else {
                row(ui, tr!("Stone"), |ui| {
                    crate::widgets::combo("rock stone").selected_text(stone_name(r.material)).width(FIELD).show_ui(ui, |ui| {
                        for m in STONES {
                            ui.selectable_value(&mut r.material, m, stone_name(m));
                        }
                    });
                });
                row(ui, tr!("Wear"), |ui| {
                    slide(ui, percent(&mut r.wear)).on_hover_text(tr!("From just broken, with sharp edges, to long rounded by the weather"));
                });
                row(ui, tr!("Moss"), |ui| {
                    slide(ui, percent(&mut r.moss));
                });
            }
            row(ui, tr!("Snow"), |ui| {
                slide(ui, percent(&mut r.snow));
            });
            row(ui, tr!("Root depth"), |ui| {
                slide(ui, percent(&mut r.sink)).on_hover_text(tr!("How much deeper its root goes: for steep slopes, where the foot would show"));
            });
            row(ui, if kind == Kind::Ice { tr!("Fallen shards") } else { tr!("Fallen stones") }, |ui| {
                slide(ui, percent(&mut r.fallen)).on_hover_text(tr!("Pieces of it lying against its foot"));
            });
        });
        ui.add_space(8.0);
        well(ui, |ui| {
            row(ui, tr!("Seed"), |ui| {
                crate::widgets::seed(ui, &mut r.seed, 999_999, 120.0);
            });
            row(ui, tr!("Rocks"), |ui| {
                slide(ui, Field::new(&mut set.count, 1..=32)).on_hover_text(tr!("How many to add, each of its own seed after this one"));
            });
        });
    }

    /// The rock on the stage of Grow trees, and under it the next seeds', or
    /// those of the field that go with it.
    fn preview(&mut self, ui: &mut Ui, height: f32, catalogue: Option<&Arc<massif_assets::Catalogue>>) {
        let top = ui.cursor().top();
        let set = &self.sets[self.kind];
        ui.horizontal(|ui| {
            info(ui, tr!("Drag to turn it, right-drag or Shift-drag to move it, scroll to come nearer, double-click to see all of it. The person is 1.8 blocks tall."));
            if !theme::reduce_motion(ui.ctx()) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::toggle_button(ui, theme::with_icon(Icon::RotateCw, tr!("Turn")), self.seat.turning).on_hover_text(tr!("Let it turn slowly by itself")).clicked() {
                        self.seat.turning = !self.seat.turning;
                    }
                });
            }
        });
        ui.add_space(6.0);
        let shown = if set.mixed { set.count.min(NEXT + 1) } else { NEXT + 1 };
        let rocks: Vec<RockRecipe> = strew::recipes(&set.recipe, shown, set.mixed).into_iter().map(|r| r.0).collect();
        let others: Vec<String> = rocks[1..]
            .iter()
            .map(|r| if set.mixed { tr!("{wide} wide, {tall} tall", wide = r.width, tall = r.height).to_string() } else { tr!("Seed {seed}", seed = r.seed).to_string() })
            .collect();
        let (heading, takes) = if set.mixed { (tr!("Some of the smaller ones that go with it"), false) } else { (tr!("Other seeds: click one to take it"), true) };
        self.nursery.ask(ui.ctx(), stage::Order { seeds: rocks.len() - 1, what: stage::What::Rocks(rocks), shown: Default::default(), catalogue: catalogue.cloned(), conquest: false });
        #[cfg(test)]
        self.nursery.settle();
        let used = ui.cursor().top() - top;
        let (_, picked) = stage::show(ui, &self.nursery, &mut self.seat, height - used, tr!("Make rocks"), heading, &others, takes);
        if let Some(k) = picked {
            let set = self.set();
            set.recipe.seed = set.recipe.seed.wrapping_add(k as u64 + 1);
        }
    }
}

/// Add the rocks made to their object layer, or to a new one, as one step to
/// undo; the layer they went to is picked.
pub fn add(made: Made, doc: &mut Document, tools: &mut ToolState) {
    let Made { rocks, set, into } = made;
    let count = rocks.len();
    let mut reg = doc.world.registry.clone();
    let name = kind_name(set.recipe.kind);
    let n = strew::put(&mut reg, rocks, &set.recipe, set.mixed, name, into);
    doc.history.begin(tr!("Make rocks"), 0);
    doc.history.set_settings(&mut doc.world, None, Some(reg));
    doc.history.commit();
    tools.object_layer = n;
    tools.objects_note = Some(trn!("Made {n} rock", "Made {n} rocks", n = count));
    doc.mark_changed();
}
