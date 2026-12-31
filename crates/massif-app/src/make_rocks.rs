//! Objects ▸ Make rocks: the dialog of the rock maker. Spikes, of ice or of
//! a stone, or a boulder, a few settings, a picture of the rock they make on the stage of
//! Grow trees, then as many as asked, made in the background, added to the
//! object layer picked or to a new one.

use crate::blocks::BlockLibrary;
use crate::doc::Document;
use crate::grow_trees::{COLUMN, FIELD, NEXT, blocks_of, head, info, percent, slide};
use crate::path_styles::{Allow, block_button, block_popup};
use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::tools::ToolState;
use crate::tree_view::stage;
use crate::widgets::{Field, row, well};
use egui::{RichText, Ui};
use massif_core::objects::ObjectDef;
use massif_core::rock::boulder::{Kind, LARGEST, MOST_SPIKES, Material, RockRecipe, Shape};
use massif_core::rock::masonry::{self, Family};
use massif_core::rock::strew;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The kinds offered: those whose look is good enough at every size they
/// come in. Spikes of a stone ([`Kind::Needle`]) are chosen under the first.
const KINDS: [Kind; 2] = [Kind::Ice, Kind::Boulder];
/// The stones a boulder or spikes can be of.
const STONES: [Material; 7] = [Material::Granite, Material::PinkGranite, Material::Limestone, Material::Sandstone, Material::RedSandstone, Material::Basalt, Material::Slate];
/// The narrowest each kind goes, in blocks: under that, it does not hold.
fn narrowest(kind: Kind) -> f32 {
    match kind {
        Kind::Ice => 8.0,
        Kind::Needle => 6.0,
        _ => 4.0,
    }
}

/// How far the sliders go; up to [`LARGEST`] can be typed.
const SLIDE: f32 = 256.0;

/// The most memory the rocks of one layer may take, in bytes: they stay in the
/// map, and in every step to undo that comes before them.
const ROOM: usize = 2 << 30;

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Boulder => tr!("Boulder"),
        Kind::Ice => tr!("Ice spikes"),
        _ => tr!("Spikes"),
    }
}

/// Gives `r` spikes of a shape: `None`, sharp ones that burst from one root.
fn shaped(r: &mut RockRecipe, shape: Option<Shape>) {
    let kind = if shape.is_none() { Kind::Ice } else { Kind::Needle };
    if kind != r.kind {
        r.wear = if kind == Kind::Ice { 0.5 } else { 0.35 };
        r.width = r.width.max(narrowest(kind));
    }
    (r.kind, r.shape) = (kind, shape);
}

/// How much snow lies on ice until the user says.
const ICE_SNOW: f32 = 0.35;

/// Makes `r` of `m`, and changes nothing else of it but the snow that came
/// with the ice.
fn made_of(r: &mut RockRecipe, m: Material) {
    let (was, now) = [r.material, m].map(|m| if m == Material::Ice { ICE_SNOW } else { 0.0 }).into();
    if r.kind != Kind::Boulder && r.snow == was {
        r.snow = now;
    }
    if r.kind == Kind::Needle {
        r.shape = r.shape.or(Some(r.material.shape()));
    }
    (r.material, r.blocks) = (m, None);
}

fn shape_name(s: Option<Shape>) -> &'static str {
    match s {
        None => tr!("Sharp"),
        Some(Shape::Columns) => tr!("Columns"),
        Some(Shape::Needles) => tr!("Needles"),
        Some(Shape::Blunt) => tr!("Blunt"),
    }
}

/// Block `state` as a rock is laid in it, with the slab, the stairs and the
/// smaller parts of its name among the blocks read.
fn family(state: &str, blocks: &BlockLibrary) -> Family {
    let id = state.split('[').next().unwrap_or(state);
    let cut = |shape: &str| {
        let cat = blocks.catalogue.as_ref()?;
        let bare = ["_block", "s", "_planks"].iter().filter_map(|e| id.strip_suffix(e));
        std::iter::once(id).chain(bare).map(|n| format!("{n}_{shape}")).find(|n| cat.block(n).is_some())
    };
    let parts = ["vertical_slab", "vertical_quarter", "vertical_corner", "eighth_slab", "quarter_slab", "corner_slab"];
    let fine = blocks.catalogue.as_ref().is_some_and(|c| parts.iter().all(|p| c.block(&format!("{id}_{p}")).is_some()));
    Family { block: state.to_owned(), slab: cut("slab"), stairs: cut("stairs"), parts: fine.then(|| id.to_owned()) }
}

/// The blocks chosen for a rock in place of its stone's own: most of it, and
/// its soft beds, nooks and foot.
pub(crate) fn own_blocks(most: Family, rest: Family) -> masonry::Palette {
    let one = |f: &Family| vec![(f.clone(), 1)];
    masonry::Palette { face: one(&most), soft: one(&rest), top: one(&most), crack: one(&rest), foot: one(&rest), mossy: None }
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

impl Set {
    /// How many bytes its rocks would take in the map, about.
    pub fn weight(&self) -> usize {
        strew::recipes(&self.recipe, self.count, self.mixed).iter().map(|r| r.0.bytes()).sum()
    }

    /// What the size asked for brings with it, `sky` blocks being free over
    /// the sea.
    pub fn remarks(&self, sky: f32) -> Vec<String> {
        let (r, weight, mut said) = (&self.recipe, self.weight(), Vec::new());
        if weight > ROOM {
            said.push(tr!("These rocks would take {size} GB of memory in the map, over the {most} GB a layer may take: ask for fewer or for smaller ones.", size = format!("{:.1}", weight as f32 / (1u64 << 30) as f32), most = ROOM >> 30).to_string());
        }
        if r.width.max(r.height) >= LARGEST {
            said.push(tr!("{most} blocks is the largest: one twice as large would need over 10 GB of memory to be made.", most = LARGEST).to_string());
        }
        if r.height > sky {
            said.push(tr!("Taller than the {sky} blocks between the sea and the top of this map: where it does not fit, it is left out.", sky).to_string());
        }
        said
    }

    /// These settings laid out as `p`, a preset, says, of the same material.
    fn laid_out(&self, p: &Set) -> Set {
        let was = &self.recipe;
        let snow = if p.recipe.kind == Kind::Boulder { p.recipe.snow } else { was.snow };
        Set { recipe: RockRecipe { material: was.material, blocks: was.blocks.clone(), snow, ..p.recipe.clone() }, ..p.clone() }
    }
}

/// The arrangements a kind starts from, the first one the kind's own. They
/// say its shape and size, not what it is made of.
fn presets(kind: Kind) -> Vec<(&'static str, Set)> {
    let ice = |width: f32, height: f32, seed: u64, spikes: u16| RockRecipe { height, spikes, snow: ICE_SNOW, fallen: 0.8, ..RockRecipe::new(Kind::Ice, Material::Ice, width, seed) };
    let spikes = |shape: Shape, width: f32, height: f32, seed: u64| Set { recipe: RockRecipe { height, wear: 0.35, fallen: 0.6, snow: ICE_SNOW, shape: Some(shape), ..RockRecipe::new(Kind::Needle, Material::Ice, width, seed) }, mixed: false, count: 5 };
    let stone = |width: f32, moss: f32, fallen: f32| RockRecipe { height: (width * 0.5).round(), moss, fallen, ..RockRecipe::new(Kind::Boulder, Material::Granite, width, 14) };
    match kind {
        Kind::Ice => vec![
            (tr!("Field"), Set { recipe: ice(76.0, 74.0, 3, 11), mixed: true, count: strew::PIECES }),
            (tr!("Great burst"), Set { recipe: ice(72.0, 62.0, 6, 11), mixed: false, count: 4 }),
            (tr!("Single"), Set { recipe: ice(10.0, 16.0, 20, 1), mixed: false, count: 6 }),
            (tr!("Columns"), spikes(Shape::Columns, 34.0, 38.0, 3)),
            (tr!("Needles"), spikes(Shape::Needles, 34.0, 40.0, 3)),
            (tr!("Fangs"), spikes(Shape::Blunt, 32.0, 32.0, 5)),
        ],
        _ => vec![
            (tr!("Mossy"), Set { recipe: stone(15.0, 0.32, 0.35), mixed: false, count: 6 }),
            (tr!("Bare"), Set { recipe: stone(15.0, 0.0, 0.35), mixed: false, count: 6 }),
            (tr!("Field"), Set { recipe: stone(20.0, 0.32, 0.35), mixed: true, count: strew::PIECES }),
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
    /// Shown on the ground its material belongs on, rather than in the ruled
    /// studio of the Building Designer; read from what was kept at first.
    pub on_ground: Option<bool>,
    making: Option<Making>,
}

/// Where the choice of what the rocks are shown on is kept.
fn on_ground_key() -> egui::Id {
    egui::Id::unique("make rocks on ground")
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
            presets(kind).swap_remove(0).1
        };
        Self { kind: 0, sets: KINDS.map(first), seat: Default::default(), nursery: Default::default(), on_ground: None, making: None }
    }
}

impl RockForm {
    pub fn set(&mut self) -> &mut Set {
        &mut self.sets[self.kind]
    }

    /// The dialog; `layer`, the one picked: its number and its name; `sky`: how
    /// many blocks the map has over its sea.
    pub fn ui(&mut self, ui: &mut Ui, layer: Option<(u16, &str)>, sky: i32, blocks: &mut BlockLibrary) -> Choice {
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
                        self.settings(ui, sky as f32, blocks);
                    });
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                self.preview(ui, room, blocks.catalogue.as_ref());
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
            if self.sets[self.kind].weight() > ROOM {
                ui.add_enabled(false, theme::primary_button(ui, trn!("Add {n} rock to a new layer", "Add {n} rocks to a new layer", n = n)));
                if ui.button(tr!("Cancel")).clicked() {
                    choice = Choice::Close;
                }
                return;
            }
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
                let one = |(k, (r, often)): (usize, (RockRecipe, u16))| {
                    if stop.load(Ordering::Relaxed) {
                        return None;
                    }
                    let def = r.make(&format!("{name} {}", k + 1));
                    done.fetch_add(1, Ordering::Relaxed);
                    Some((k, def, often))
                };
                // (The great ones one after the other: each takes hundreds of
                // megabytes while it is made, on every core by itself.)
                let (great, small): (Vec<_>, Vec<_>) = all.into_iter().enumerate().partition(|(_, (r, _))| r.width.max(r.height) > MOST_SPIKES);
                let great: Option<Vec<_>> = great.into_iter().map(one).collect();
                let small: Option<Vec<_>> = small.into_par_iter().map(one).collect();
                if let (Some(mut made), Some(small)) = (great, small) {
                    made.extend(small);
                    made.sort_by_key(|m| m.0);
                    let made: Vec<(ObjectDef, u16)> = made.into_iter().map(|(_, def, often)| (def, often)).collect();
                    let _ = send.send(made);
                    ctx.request_repaint();
                }
            })
            .expect("a thread");
    }

    fn settings(&mut self, ui: &mut Ui, sky: f32, blocks: &mut BlockLibrary) {
        let pal = Palette::of(ui);
        let remarks = self.sets[self.kind].remarks(sky);
        head(ui, tr!("Kind"), None);
        let names = [tr!("Spikes"), tr!("Boulder")];
        let on: Vec<bool> = (0..KINDS.len()).map(|k| k == self.kind).collect();
        if let Some(k) = crate::widgets::button_group(ui, "rock kind", &names, &on) {
            self.kind = k;
        }
        let set = &mut self.sets[self.kind];
        head(ui, tr!("Presets"), Some(tr!("How the rocks are shaped and laid out. The material stays the one chosen.")));
        let ready = presets(KINDS[self.kind]);
        // (Of any seed and any material, however much snow lies on it.)
        let is = |p: &Set| {
            let p = set.laid_out(p);
            Set { recipe: RockRecipe { seed: set.recipe.seed, snow: set.recipe.snow, ..p.recipe }, ..p } == *set
        };
        if let Some(k) = crate::widgets::button_rows(ui, "rock presets", &ready.iter().map(|p| p.0).collect::<Vec<_>>(), &ready.iter().map(|p| is(&p.1)).collect::<Vec<_>>()) {
            *set = set.laid_out(&ready[k].1);
        }
        head(ui, tr!("Size"), None);
        let r = &mut set.recipe;
        let kind = r.kind;
        let spikes = kind != Kind::Boulder;
        well(ui, |ui| {
            row(ui, tr!("Width"), |ui| {
                let (unit, was) = (blocks_of(r.width), r.width);
                let field = Field::new(&mut r.width, narrowest(kind)..=SLIDE).clamping(egui::SliderClamping::Never).max_decimals(0).suffix(unit);
                if slide(ui, field).on_hover_text(tr!("The height follows. Up to {most} can be typed.", most = LARGEST)).changed() {
                    r.width = r.width.clamp(narrowest(kind), LARGEST);
                    // (No taller than the map has room for, but for one already so.)
                    r.height = (r.height * r.width / was).round().clamp(2.0, LARGEST.min(sky.max(r.height)));
                }
            });
            row(ui, tr!("Height"), |ui| {
                let unit = blocks_of(r.height);
                if slide(ui, Field::new(&mut r.height, 2.0..=SLIDE).clamping(egui::SliderClamping::Never).max_decimals(0).suffix(unit)).changed() {
                    r.height = r.height.clamp(2.0, LARGEST);
                }
            });
            row(ui, tr!("Sizes"), |ui| {
                if let Some(k) = crate::widgets::button_group(ui, "rock sizes", &[tr!("One size"), tr!("Mixed")], &[!set.mixed, set.mixed]) {
                    set.mixed = k == 1;
                }
                info(ui, tr!("Mixed makes a field: one great rock here and there, clusters of a third to half its size round it, small ones between them, each as far from the next as they are wide."));
            });
        });
        for text in &remarks {
            ui.add_space(4.0);
            ui.label(RichText::new(text).size(11.5).color(pal.weak));
        }
        ui.add_space(8.0);
        well(ui, |ui| {
            // Of one of the stones, or of any block.
            let own = r.blocks.as_ref().map(|p| [&p.face, &p.crack].map(|m| m[0].0.clone()));
            row(ui, tr!("Material"), |ui| {
                let name = if own.is_some() { tr!("Any block") } else { stone_name(r.material) };
                crate::widgets::combo("rock stone").selected_text(name).width(FIELD).show_ui(ui, |ui| {
                    for m in spikes.then_some(Material::Ice).into_iter().chain(STONES) {
                        if ui.selectable_label(own.is_none() && r.material == m, stone_name(m)).clicked() {
                            made_of(r, m);
                        }
                    }
                    if ui.selectable_label(own.is_some(), tr!("Any block")).clicked() && own.is_none() {
                        let p = r.material.palette();
                        r.blocks = Some(own_blocks(p.face[0].0.clone(), p.crack[0].0.clone()));
                    }
                });
            });
            if let Some([most, rest]) = own {
                row(ui, tr!("Block"), |ui| {
                    let chip = block_button(ui, blocks, &most.block, "", FIELD);
                    if let Some(state) = block_popup(&chip, blocks, Allow::Ground, None) {
                        r.blocks = Some(own_blocks(family(&state, blocks), rest.clone()));
                    }
                });
                row(ui, tr!("Beds and nooks"), |ui| {
                    let chip = block_button(ui, blocks, &rest.block, "", FIELD);
                    if let Some(state) = block_popup(&chip, blocks, Allow::Ground, None) {
                        r.blocks = Some(own_blocks(most.clone(), family(&state, blocks)));
                    }
                });
            }
            if spikes {
                row(ui, tr!("Shape"), |ui| {
                    crate::widgets::combo("spike shape").selected_text(shape_name(r.shape)).width(FIELD).show_ui(ui, |ui| {
                        for s in [None, Some(Shape::Columns), Some(Shape::Needles), Some(Shape::Blunt)] {
                            if ui.selectable_label(r.shape == s, shape_name(s)).clicked() {
                                shaped(r, s);
                            }
                        }
                    });
                });
            }
            if spikes {
                row(ui, tr!("Great spikes"), |ui| {
                    let field = Field::new(&mut r.spikes, 0..=14).custom_formatter(|v, _| if v < 0.5 { tr!("By its width").to_string() } else { format!("{v:.0}") });
                    slide(ui, field).on_hover_text(tr!("How many great spikes burst from one root; small ones stand round them"));
                });
            }
            if kind != Kind::Ice {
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
        let kept = on_ground_key();
        let ground = *self.on_ground.get_or_insert_with(|| ui.data_mut(|d| d.get_persisted::<bool>(kept)).unwrap_or(false));
        let set = &self.sets[self.kind];
        ui.horizontal(|ui| {
            info(ui, tr!("Drag to turn it, right-drag or Shift-drag to move it, scroll to come nearer, double-click to see all of it. The person is 1.8 blocks tall."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !theme::reduce_motion(ui.ctx())
                    && crate::widgets::toggle_button(ui, theme::with_icon(Icon::RotateCw, tr!("Turn")), self.seat.turning).on_hover_text(tr!("Let it turn slowly by itself")).clicked()
                {
                    self.seat.turning = !self.seat.turning;
                }
                let names = [tr!("Grid"), tr!("Ground")];
                ui.allocate_ui_with_layout(egui::vec2(crate::widgets::button_group_width(ui, &names), 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(k) = crate::widgets::button_group(ui, "rock ground", &names, &[!ground, ground]) {
                        self.on_ground = Some(k == 1);
                        ui.data_mut(|d| d.insert_persisted(kept, k == 1));
                    }
                });
            });
        });
        ui.add_space(6.0);
        let shown = if set.mixed { set.count.min(NEXT + 1) } else { NEXT + 1 };
        let rocks: Vec<RockRecipe> = strew::recipes(&set.recipe, shown, set.mixed).into_iter().map(|r| r.0).collect();
        let others: Vec<String> = rocks[1..]
            .iter()
            .map(|r| if set.mixed { tr!("{wide} wide, {tall} tall", wide = r.width, tall = r.height).to_string() } else { tr!("Seed {seed}", seed = r.seed).to_string() })
            .collect();
        // (A great one's small pictures: the same rocks, as small as they are
        // made.)
        let rocks: Vec<RockRecipe> = rocks.into_iter().enumerate().map(|(k, r)| if k == 0 { r } else { r.small() }).collect();
        let (heading, takes) = if set.mixed { (tr!("Some of the smaller ones that go with it"), false) } else { (tr!("Other seeds: click one to take it"), true) };
        self.nursery.ask(ui.ctx(), stage::Order { seeds: rocks.len() - 1, what: stage::What::Rocks(rocks), shown: Default::default(), catalogue: catalogue.cloned(), conquest: false });
        #[cfg(test)]
        self.nursery.settle();
        let used = ui.cursor().top() - top;
        let (_, picked) = stage::show(ui, &self.nursery, &mut self.seat, height - used, tr!("Make rocks"), heading, &others, takes, !self.on_ground.unwrap_or(false));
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
    // (Ready to be painted, wherever the dialog was opened from.)
    tools.select(crate::tools::Tool::Objects);
    tools.objects_note = Some(trn!("Made {n} rock", "Made {n} rocks", n = count));
    doc.mark_changed();
}
