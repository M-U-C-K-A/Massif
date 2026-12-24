//! Objects ▸ Grow trees: the dialog of the tree generator. A kind of tree
//! to start from, a few settings, a picture of the tree they grow, then as
//! many variants as asked added to the object layer picked or to a new one.

use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::tools::ToolState;
use crate::widgets::{Field, row, well};
use crate::tree_view::stage;
use egui::{RichText, Ui, vec2};
use massif_core::objects::{ObjectDef, ObjectLayerDef};
use massif_core::species::{Origin, Recipe, Species};
use massif_core::blockset::BlockSet;
use massif_core::treegen::{Crown, Engine, Form, TreeParams, TreeScale, grow, variants};
use crate::doc::Document;
use std::sync::Arc;

/// The woods offered, as the game names them.
const WOODS: [&str; 9] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak"];
/// The leaves offered.
const LEAVES: [&str; 11] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "azalea", "flowering_azalea"];

/// Conquest Reforged's blocks for trees: its logs, branches, bark, leaves
/// and needle plates by the part of the tree they make.
pub fn conquest_set() -> &'static Arc<BlockSet> {
    static SET: std::sync::OnceLock<Arc<BlockSet>> = std::sync::OnceLock::new();
    SET.get_or_init(|| Arc::new(serde_json::from_str(include_str!("../assets/workshop/conquest_trees.json")).expect("the Conquest Trees block set reads")))
}

/// Lay `p` in Conquest Reforged's blocks (see
/// [`massif_core::species::lay_in`]).
pub fn in_conquest(p: &mut TreeParams) {
    massif_core::species::lay_in(p, conquest_set());
}

/// Lay `p` in the game's blocks: for a wood or leaves of the mod, the
/// game's nearest.
pub fn in_minecraft(p: &mut TreeParams) {
    // (A species that has a habit has its own in both.)
    let look = |b: &BlockSet| b.looks.get(&p.habit).map(|l| (l.wood.clone(), l.leaves.clone()));
    let (from, own) = (look(p.blocks()), look(BlockSet::vanilla(true)));
    p.block_set = None;
    if let Some((from, own)) = from.zip(own.as_ref()) {
        p.survival = true;
        if p.wood == from.0 {
            p.wood = own.0.clone();
        }
        if p.leaves == from.1 {
            p.leaves = own.1.clone();
        }
    }
    if !WOODS.contains(&p.wood.as_str()) && own.is_none_or(|o| o.0 != p.wood) {
        p.wood = match p.wood.as_str() {
            "aspen" | "ash" => "birch",
            "horse_chestnut" | "burnt" => "dark_oak",
            "norway_spruce" | "dark_spruce" | "larch" | "pine" | "light_pine" | "orange_pine" => "spruce",
            "olive" => "acacia",
            "willow" | "goat_sallow" => "mangrove",
            "palm" => "jungle",
            _ => "oak",
        }
        .into();
    }
    if !LEAVES.contains(&p.leaves.as_str()) {
        let l = p.leaves.as_str();
        let has = |names: &[&str]| names.iter().any(|n| l.contains(n));
        p.leaves = match () {
            _ if has(&["needles", "cypress"]) && p.wood != "acacia" => "spruce",
            _ if has(&["cypress", "olive"]) => "acacia",
            _ if has(&["aspen", "birch"]) => "birch",
            _ if has(&["willow"]) => "mangrove",
            _ if has(&["palm", "banana"]) => "jungle",
            _ if has(&["chestnut", "dark_"]) => "dark_oak",
            _ if has(&["cherry", "plum"]) => "cherry",
            _ => "oak",
        }
        .into();
    }
}

/// The woods and the leaves offered to `p`: the game's, or those of the mod
/// it is laid in (its own leaves and needles by their ids), and its habit's.
fn offered(p: &TreeParams) -> (Vec<String>, Vec<String>) {
    let (mut woods, mut leaves) = match p.block_set.as_deref() {
        None => (WOODS.map(str::to_owned).to_vec(), LEAVES.map(str::to_owned).to_vec()),
        Some(s) => {
            let woods = s.woods.keys().filter(|w| !matches!(w.as_str(), "spruce" | "jungle")).cloned().collect();
            let mut leaves: Vec<String> = s.props.keys().filter(|b| b.starts_with("conquest:") && (b.ends_with("_leaves") || b.ends_with("_needles"))).cloned().collect();
            leaves.extend(s.leaves.keys().filter(|l| !l.contains(':')).cloned());
            (woods, leaves)
        }
    };
    if let Some(look) = p.blocks().looks.get(&p.habit) {
        for (own, all) in [(&look.wood, &mut woods), (&look.leaves, &mut leaves)] {
            if !all.contains(own) {
                all.push(own.clone());
            }
        }
    }
    (woods, leaves)
}

/// The width of the column of settings, and of the fields in it.
const COLUMN: f32 = 360.0;
const FIELD: f32 = 190.0;

/// What the picture shows: the tree as it grows, before it is laid in
/// blocks, or its blocks, of the game or of Conquest Reforged as its block
/// set says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shown {
    #[default]
    Procedural,
    Minecraft,
    Conquest,
}

/// The dialog of Grow trees.
pub struct GrowForm {
    /// The species edited, by its id (see `massif_core::species`).
    pub species: String,
    /// Its name, as shown.
    pub name: String,
    pub params: TreeParams,
    /// The map is played with Conquest Reforged: its trees are the mod's.
    conquest: bool,
    /// The species' settings when it was picked or saved: Reset goes back
    /// to them, and trees grown of them stay of the species.
    base: TreeParams,
    /// The name of a new species to save the settings as.
    pub new_name: String,
    /// What the last save did.
    pub said: Option<String>,
    /// How many variants to add.
    pub count: usize,
    more: bool,
    /// What the picture shows, and where it is seen from: the same place
    /// whatever it shows.
    pub shown: Shown,
    pub seat: stage::Seat,
    /// The tree of this seed and the next ones', made in the background.
    pub nursery: stage::Nursery,
    /// The tests wait for the trees, but for the one of the wait itself.
    #[cfg(test)]
    pub hurry: bool,
    #[cfg(test)]
    pub stage: egui::Rect,
}

/// What the dialog wants done.
pub enum Choice {
    Keep,
    Close,
    /// Add the trees to the layer picked (`false`) or to a new one.
    Add(bool),
    /// Keep the settings as the species (`None`), or as a new one of this
    /// name: every tree of it in the map grows again.
    Save(Option<String>),
}

impl GrowForm {
    /// The built-in oak to start from; `conquest`, on a map played with
    /// Conquest Reforged, in its blocks, seen in them.
    pub fn new(conquest: bool) -> Self {
        let oak = renewed(&massif_core::species::find(&[], "oak").expect("a built-in species"), conquest);
        let mut form = Self {
            species: String::new(),
            name: String::new(),
            params: oak_params(),
            conquest,
            base: oak_params(),
            new_name: String::new(),
            said: None,
            count: 6,
            more: false,
            shown: Shown::Procedural,
            seat: Default::default(),
            nursery: Default::default(),
            #[cfg(test)]
            hurry: false,
            #[cfg(test)]
            stage: egui::Rect::NOTHING,
        };
        form.pick(&oak);
        if conquest {
            form.shown = Shown::Conquest;
        }
        form
    }

    /// Edit species `s` (one the generator grows), the seed kept.
    pub fn pick(&mut self, s: &Species) {
        let Recipe::Grown(p) = &s.recipe else { return };
        let seed = self.params.seed;
        self.species = s.id.clone();
        self.name = s.name.clone();
        self.base = p.clone();
        self.params = p.clone();
        if !self.species.is_empty() {
            self.params.seed = seed;
        }
    }

    /// Whether the settings are the species' own (the seed aside).
    pub fn unchanged(&self) -> bool {
        TreeParams { seed: self.base.seed, ..self.params.clone() } == self.base
    }

    /// Whether they are those the map's tools grow the species by: there is
    /// nothing to save. (A built-in one is offered as it grows now, which
    /// a map of before has not.)
    fn kept(&self, ctx: &egui::Context) -> bool {
        self.unchanged() && massif_core::species::find(&crate::species_ui::own(ctx), &self.species).is_none_or(|s| s.recipe == Recipe::Grown(self.base.clone()))
    }

    /// The settings saved: they are the species' now.
    pub fn saved(&mut self, s: &Species, regrown: usize) {
        self.species = s.id.clone();
        self.name = s.name.clone();
        self.base = self.params.clone();
        self.new_name.clear();
        self.said = Some(trn!("Saved {name}: {n} tree of the map grown again", "Saved {name}: {n} trees of the map grown again", n = regrown, name = crate::i18n::tr_name(&s.name)));
    }

    /// The dialog; `catalogue`, the game's and the mods' blocks, draws the
    /// trees with their textures (without it, in their colours).
    pub fn ui(&mut self, ui: &mut Ui, layer: Option<&str>, catalogue: Option<&std::sync::Arc<massif_assets::Catalogue>>) -> Choice {
        let pal = Palette::of(ui);
        let mut choice = Choice::Keep;
        // The settings as narrow as they read well, the tree all the rest.
        let width = (ui.ctx().content_rect().width() - 96.0).clamp(660.0, 1840.0);
        ui.set_width(width);
        ui.horizontal(|ui| {
            ui.label(RichText::new(theme::glyph(Icon::TreeDeciduous).to_string()).size(17.0).color(pal.accent));
            ui.label(RichText::new(tr!("Grow trees")).size(16.0).bold());
            info(ui, tr!("Trees grown from a few settings: a trunk that flares at its foot, limbs that bend under their weight and turn to the sun, leaves where the twigs end. Each seed grows another tree."));
        });
        ui.add_space(8.0);
        let room = (crate::app::modal_room(ui.ctx()) - 96.0 - if self.said.is_some() { 20.0 } else { 0.0 }).max(200.0);
        let conquest = conquest_loaded(catalogue.map(|c| &**c));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(COLUMN + 12.0);
                egui::ScrollArea::vertical().id_salt("grow trees settings").max_height(room).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(COLUMN);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        self.settings(ui, conquest, room);
                    });
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                self.preview(ui, room, catalogue, conquest);
            });
        });
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let n = self.count;
            let add = ui.add(theme::primary_button(ui, trn!("Add {n} tree to a new layer", "Add {n} trees to a new layer", n = n)));
            if add.on_hover_text(tr!("Smaller trees for Tree sizes are grown with them. The trees are part of the map; nothing is written to disk.")).clicked() {
                choice = Choice::Add(true);
            }
            if let Some(name) = layer
                && ui.button(tr!("Add to {name}", name)).clicked()
            {
                choice = Choice::Add(false);
            }
            if ui.button(tr!("Cancel")).clicked() {
                choice = Choice::Close;
            }
            let new_name = self.new_name.trim();
            if !new_name.is_empty() {
                if ui.button(tr!("Save as {name}", name = new_name)).on_hover_text(tr!("Keep these settings as a new species of the map, for the Forest node, Populate and the Packs panel")).clicked() {
                    choice = Choice::Save(Some(new_name.to_owned()));
                }
            } else if ui.add_enabled(!self.kept(ui.ctx()), egui::Button::new(tr!("Save species"))).on_hover_text(tr!("Keep these settings as this species in the map: every tree of it grows again")).clicked() {
                choice = Choice::Save(None);
            }
            if ui.button(theme::with_icon(Icon::FileBox, &trn!("Export {n} as .schem…", "Export {n} as .schem…", n = n))).on_hover_text(tr!("Each as a Sponge schematic of its own, its anchor the origin: to paste with WorldEdit or bring into another map")).clicked() {
                let (trees, _) = trees(&self.params, &self.name, n);
                let refs: Vec<&ObjectDef> = trees.iter().collect();
                if let Some(said) = crate::object_list::export_schematics(&refs) {
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("grow trees schematics said"), said));
                }
            }
        });
        if let Some(said) = &self.said {
            ui.label(RichText::new(said).size(11.5).color(pal.weak));
        }
        if let Some(said) = ui.ctx().data(|d| d.get_temp::<String>(egui::Id::unique("grow trees schematics said"))) {
            ui.label(RichText::new(said).size(11.5).color(pal.weak));
        }
        choice
    }

    /// The few settings that matter, in the order they are chosen; the rest
    /// under More settings.
    fn settings(&mut self, ui: &mut Ui, conquest_loaded: bool, room: f32) {
        head(ui, tr!("Species"), Some(tr!("A species is what the Forest node, Populate, vegetation groups and the Packs panel grow: saving it grows every tree of it in the map again.")));
        // (All of the list the window has room for.)
        if let Some(id) = crate::species_ui::list(ui, &self.species, (room - 450.0).clamp(132.0, 300.0))
            && let Some(s) = massif_core::species::find(&crate::species_ui::own(ui.ctx()), &id)
        {
            // (In the mod's blocks, the next one is too.)
            self.pick(&renewed(&s, self.params.block_set.is_some()));
            self.said = None;
        }
        self.engine(ui);
        self.size(ui);
        head(ui, tr!("Blocks"), (!conquest_loaded).then(|| tr!("Conquest Reforged's trees need the mod's blocks: load it in File ▸ Game & mods….")));
        well(ui, |ui| {
            row(ui, tr!("Block set"), |ui| {
                let conquest = self.params.block_set.is_some();
                // (Conquest Reforged only with its blocks loaded; a species
                // of them can always go back to the game's.)
                let group = ui.add_enabled_ui(conquest_loaded || conquest, |ui| crate::widgets::button_group(ui, "grow set", &["Minecraft", "Conquest Reforged"], &[!conquest, conquest]));
                group.response.on_disabled_hover_text(tr!("Load Conquest Reforged in File ▸ Game & mods… to grow its trees."));
                if let Some(k) = group.inner {
                    if (k == 1) != conquest {
                        self.lay(k == 1);
                    }
                    // (And seen.)
                    self.shown = if k == 1 { Shown::Conquest } else { Shown::Minecraft };
                }
            });
            let p = &mut self.params;
            let (woods, leaves) = offered(p);
            row(ui, tr!("Wood"), |ui| {
                crate::widgets::combo("grow wood").selected_text(pretty(&p.wood)).width(FIELD).show_ui(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for w in &woods {
                            ui.selectable_value(&mut p.wood, w.clone(), pretty(w));
                        }
                    });
                });
            });
            row(ui, tr!("Leaves"), |ui| {
                crate::widgets::combo("grow leaves").selected_text(pretty(&p.leaves)).width(FIELD).show_ui(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for l in &leaves {
                            ui.selectable_value(&mut p.leaves, l.clone(), pretty(l));
                        }
                    });
                });
            });
        });
        ui.add_space(8.0);
        well(ui, |ui| {
            let p = &mut self.params;
            row(ui, tr!("Form"), |ui| {
                let names: Vec<&str> = Form::ALL.iter().map(|f| tr(f.name())).collect();
                let on: Vec<bool> = Form::ALL.iter().map(|&f| f == p.form).collect();
                if let Some(k) = crate::widgets::button_group(ui, "grow form", &names, &on) {
                    p.form = Form::ALL[k];
                }
            });
            row(ui, tr!("Seed"), |ui| {
                crate::widgets::seed(ui, &mut p.seed, 999_999, 120.0);
            });
            row(ui, tr!("Trees"), |ui| {
                slide(ui, Field::new(&mut self.count, 1..=32)).on_hover_text(tr!("How many to add, each of its own seed after this one"));
            });
        });
        ui.add_space(8.0);
        crate::widgets::checkbox(ui, &mut self.more, tr!("More settings"));
        if self.more {
            self.more_settings(ui);
        }
    }

    /// A species saved with an older way of growing: the present one, on
    /// offer. It is never changed by itself, as the map's trees follow it.
    fn engine(&mut self, ui: &mut Ui) {
        let Some(now) = massif_core::species::grown_anew(&self.species, &self.params) else { return };
        let pal = Palette::of(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr!("Grown the old way.")).size(12.0).color(pal.weak));
            if ui.small_button(tr!("Grow it the new way")).on_hover_text(tr!("Its limbs, wood and leaves as the built-in species grow now. The map's trees follow once the species is saved.")).clicked() {
                self.params = now;
            }
        });
    }

    /// How tall it is: of the sizes its species comes in, or between them;
    /// at the game's scale or a grand one for a species without a habit.
    fn size(&mut self, ui: &mut Ui) {
        let p = &mut self.params;
        let sizes = massif_core::treegen::habit::sizes(&p.habit);
        if sizes.is_empty() {
            head(ui, tr!("Size"), Some(tr!("Game grows the game's sizes, an oak 5 to 8 blocks tall with its leaves within reach; Grand, trees two to four times as tall.")));
        } else {
            head(ui, tr!("Size"), Some(tr!("A species comes in several sizes, from a sapling to a great tree: a taller one is older, its trunk wider and its crown broader and more open.")));
        }
        well(ui, |ui| {
            if sizes.is_empty() {
                row(ui, tr!("Scale"), |ui| {
                    let labels: Vec<&str> = TreeScale::ALL.iter().map(|s| tr(s.name())).collect();
                    let on: Vec<bool> = TreeScale::ALL.iter().map(|&s| s == p.scale).collect();
                    if let Some(k) = crate::widgets::button_group(ui, "grow scale", &labels, &on) {
                        *p = massif_core::species::rescale(p, TreeScale::ALL[k]);
                    }
                });
            } else {
                row(ui, tr!("Size"), |ui| {
                    let on: Vec<bool> = sizes.iter().map(|&h| (h - p.height).abs() < 0.5).collect();
                    if let Some(k) = crate::widgets::button_group(ui, "grow size", &SIZES[..sizes.len().min(SIZES.len())], &on) {
                        p.height = sizes[k];
                    }
                });
            }
            row(ui, tr!("Height"), |ui| {
                let unit = blocks_of(p.height);
                let most = if sizes.is_empty() { 128.0 } else { 64.0f32.max(sizes[sizes.len() - 1]) };
                slide(ui, Field::new(&mut p.height, 4.0..=most).max_decimals(0).suffix(unit));
            });
        });
    }

    /// In Conquest Reforged's blocks, or in the game's: with a wood and
    /// leaves that are offered there.
    fn lay(&mut self, conquest: bool) {
        let p = &mut self.params;
        if conquest { in_conquest(p) } else { in_minecraft(p) }
        let (woods, leaves) = offered(p);
        if !woods.contains(&p.wood) {
            p.wood = "oak".into();
        }
        if !leaves.contains(&p.leaves) {
            p.leaves = "oak".into();
        }
    }

    /// All the rest: its name as a new species, its trunk, limbs and leaves.
    fn more_settings(&mut self, ui: &mut Ui) {
        let p = &mut self.params;
        ui.add_space(4.0);
        well(ui, |ui| {
            row(ui, tr!("New species"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text(tr!("Name, to save as a new species")).desired_width(FIELD));
            });
            if p.block_set.is_none() && p.engine == Engine::Rules {
                row(ui, tr!("Blocks"), |ui| {
                    let on = crate::widgets::button_group(ui, "grow blocks", &[tr!("Survival"), tr!("Detailed")], &[p.survival, !p.survival]);
                    if let Some(k) = on {
                        p.survival = k == 0;
                    }
                    info(ui, tr!("Survival keeps to logs and leaves; Detailed adds thin branches of fences, walls and slabs."));
                });
            }
        });
        if !p.habit.is_empty() {
            habit_settings(ui, p);
        } else {
            head(ui, tr!("Shape"), None);
            let crowns: Vec<&str> = Crown::ALL.iter().map(|c| tr(c.name())).collect();
            let on: Vec<bool> = Crown::ALL.iter().map(|&c| c == p.crown).collect();
            if let Some(k) = crate::widgets::button_rows(ui, "grow crown", &crowns, &on) {
                p.crown = Crown::ALL[k];
            }
            ui.add_space(6.0);
            well(ui, |ui| {
                row(ui, tr!("Trunk width"), |ui| {
                    let unit = blocks_of(p.trunk);
                    slide(ui, Field::new(&mut p.trunk, 1.0..=9.0).max_decimals(1).suffix(unit));
                });
                row(ui, tr!("Flare"), |ui| {
                    slide(ui, percent(&mut p.flare)).on_hover_text(tr!("How much the trunk widens at its foot"));
                });
                row(ui, tr!("Trunk up to"), |ui| {
                    slide(ui, percent(&mut p.trunk_share)).on_hover_text(tr!("How far up the trunk goes before it ends in its limbs"));
                });
                row(ui, tr!("First limb at"), |ui| {
                    slide(ui, percent(&mut p.start)).on_hover_text(tr!("Where on the trunk the limbs begin"));
                });
                row(ui, tr!("Branch levels"), |ui| {
                    slide(ui, Field::new(&mut p.levels, 1..=4));
                });
                row(ui, tr!("Angle"), |ui| {
                    slide(ui, Field::new(&mut p.angle, 5.0..=120.0).max_decimals(0).suffix("°")).on_hover_text(tr!("Between a branch and what it grows from"));
                });
                row(ui, tr!("Limb length"), |ui| {
                    slide(ui, percent(&mut p.length)).on_hover_text(tr!("The longest limbs, as a share of the height"));
                });
                row(ui, tr!("Each level"), |ui| {
                    slide(ui, percent(&mut p.falloff)).on_hover_text(tr!("Each level of branches as long as this share of the one it grows from"));
                });
                row(ui, tr!("Crooked"), |ui| {
                    slide(ui, percent(&mut p.crook));
                });
                row(ui, tr!("Limbs"), |ui| {
                    slide(ui, Field::new(&mut p.branches, 1..=48));
                });
                row(ui, tr!("Droop"), |ui| {
                    slide(ui, percent(&mut p.gravity)).on_hover_text(tr!("How much branches bend down under their weight"));
                });
                row(ui, tr!("Reach for the sun"), |ui| {
                    slide(ui, percent(&mut p.sun)).on_hover_text(tr!("How much branches turn up towards the light"));
                });
            });
        }
        head(ui, tr!("Leaves"), None);
        well(ui, |ui| {
            if p.habit.is_empty() {
                row(ui, tr!("Clump size"), |ui| {
                    let unit = blocks_of(p.leaf_size);
                    slide(ui, Field::new(&mut p.leaf_size, 0.0..=6.0).max_decimals(1).suffix(unit));
                });
            }
            row(ui, tr!("Fullness"), |ui| {
                slide(ui, percent(&mut p.leaf_density)).on_hover_text(tr!("0% for a bare tree"));
            });
            row(ui, tr!("Leaf colour"), |ui| {
                let field = Field::new(&mut p.foliage, -1.0..=1.0).custom_parser(crate::widgets::parse_percent).custom_formatter(|v, _| {
                    let n = (v.abs() * 100.0).round() as i64;
                    if n == 0 {
                        tr!("Its own").to_string()
                    } else if v < 0.0 {
                        tr!("{n}% yellower", n).to_string()
                    } else {
                        tr!("{n}% greener", n).to_string()
                    }
                });
                slide(ui, field).on_hover_text(tr!("Some of the leaves of a yellower or a darker kind, in patches: the game's birch or dark oak leaves, the mod's autumn or dark ones"));
            });
            // (The mod's sprays and tufts have no top for it to lie on.)
            if p.habit.is_empty() || p.block_set.is_none() {
                row(ui, tr!("Snow"), |ui| {
                    slide(ui, percent(&mut p.snow)).on_hover_text(tr!("Layers of snow on the tops of the leaves and limbs"));
                });
            }
        });
        ui.add_space(6.0);
        if ui.small_button(theme::with_icon(Icon::RotateCcw, tr!("Reset"))).clicked() {
            let (seed, conquest) = (p.seed, p.block_set.is_some());
            *p = self.base.clone();
            p.seed = seed;
            if conquest && p.block_set.is_none() {
                self.lay(true);
            }
        }
    }

    /// The tree of this seed in 3D, on its stage, and the next seeds'
    /// smaller under it: grown again in the background when the settings
    /// change, those there staying until then. Picking one takes its seed.
    fn preview(&mut self, ui: &mut Ui, height: f32, catalogue: Option<&std::sync::Arc<massif_assets::Catalogue>>, conquest: bool) {
        let pal = Palette::of(ui);
        let width = ui.available_width().max(300.0);
        let top = ui.cursor().top();
        // In blocks, those of the block set: Conquest's only when they are
        // loaded, otherwise they would be the game's.
        let blocks = if conquest && self.params.block_set.is_some() { Shown::Conquest } else { Shown::Minecraft };
        if self.shown != Shown::Procedural {
            self.shown = blocks;
        }
        let still = theme::reduce_motion(ui.ctx());
        ui.horizontal(|ui| {
            let all = [Shown::Procedural, blocks];
            if let Some(k) = crate::widgets::button_group(ui, "grow shown", &[tr!("Procedural"), tr!("In blocks")], &all.map(|s| s == self.shown)) {
                self.shown = all[k];
            }
            info(ui, tr!("Procedural is the tree as it grows, before it is laid in blocks. Drag to turn it, right-drag or Shift-drag to move it, scroll to come nearer, double-click to see all of it. The person is 1.8 blocks tall."));
            // (Never with Reduce motion.)
            if !still {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::toggle_button(ui, theme::with_icon(Icon::RotateCw, tr!("Turn")), self.seat.turning).on_hover_text(tr!("Let it turn slowly by itself")).clicked() {
                        self.seat.turning = !self.seat.turning;
                    }
                });
            }
        });
        ui.add_space(6.0);
        let order = stage::Order { params: self.params.clone(), shown: self.shown, catalogue: catalogue.cloned(), conquest, seeds: NEXT };
        self.nursery.ask(ui.ctx(), order);
        #[cfg(test)]
        if !self.hurry {
            self.nursery.settle();
        }
        let gap = 6.0;
        let side = (width - gap * (NEXT as f32 - 1.0)) / NEXT as f32;
        let small = (side * 0.7).clamp(64.0, (height * 0.2).clamp(64.0, 132.0));
        let used = ui.cursor().top() - top;
        let (rect, response) = ui.allocate_exact_size(vec2(width, (height - used - small - 34.0).max(200.0)), egui::Sense::click_and_drag());
        #[cfg(test)]
        {
            self.stage = rect;
        }
        let radius = theme::TILE_RADIUS;
        if let Some(tree) = &self.nursery.main {
            self.seat.follow(&tree.shape, self.nursery.number, rect.size());
            self.seat.moved_by(ui, &response);
            tree.paint(ui, rect, Some(&self.seat), radius as f32);
            let [tall, wide] = tree.shape.size.map(|v| v.round().max(1.0) as i64);
            tag(ui, rect.left_bottom() + vec2(8.0, -8.0), &tr!("{tall} blocks tall, {wide} wide", tall, wide));
        } else {
            // (The very first tree is on its way.)
            ui.painter().rect_filled(rect, radius, stage::SKY);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tr!("Grow trees")));
        ui.add_space(6.0);
        ui.label(RichText::new(tr!("Other seeds: click one to take it")).size(11.5).color(pal.weak).medium());
        ui.add_space(2.0);
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (k, next) in self.nursery.next.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(side, small), egui::Sense::click());
                let seed = self.params.seed.wrapping_add(k as u64 + 1);
                match next {
                    Some(tree) => tree.paint(ui, rect, None, radius as f32),
                    None => {
                        ui.painter().rect_filled(rect, radius, stage::SKY);
                    }
                }
                let name = tr!("Seed {seed}", seed).to_string();
                tag(ui, rect.left_bottom() + vec2(6.0, -6.0), &name);
                let hot = response.hovered() || response.has_focus();
                ui.painter().rect_stroke(rect, radius, if hot { egui::Stroke::new(2.0, pal.accent) } else { egui::Stroke::new(1.0, pal.border) }, egui::StrokeKind::Inside);
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                if response.clicked() {
                    picked = Some(seed);
                }
            }
        });
        if let Some(seed) = picked {
            self.params.seed = seed;
        }
    }
}

/// The settings of the shape of a species with a habit: few, each against
/// the species' own.
fn habit_settings(ui: &mut Ui, p: &mut TreeParams) {
    head(ui, tr!("Shape"), None);
    well(ui, |ui| {
        row(ui, tr!("Trunk width"), |ui| {
            let field = Field::new(&mut p.trunk, 0.5..=2.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(crate::widgets::parse_percent);
            slide(ui, field).on_hover_text(tr!("Against its species' own, which grows with its height"));
        });
        row(ui, tr!("Crown from"), |ui| {
            slide(ui, Field::new(&mut p.start, 0.02..=0.8).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(crate::widgets::parse_percent)).on_hover_text(tr!("How far up the trunk its leaves begin"));
        });
        row(ui, tr!("Crown width"), |ui| {
            slide(ui, Field::new(&mut p.length, 0.05..=0.7).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(crate::widgets::parse_percent)).on_hover_text(tr!("From its trunk to its edge, as a share of the height"));
        });
        let mut stems = p.stems.max(1);
        row(ui, tr!("Stems"), |ui| {
            if slide(ui, Field::new(&mut stems, 1..=5)).on_hover_text(tr!("Several leave one foot and lean apart, each with a crown of its own")).changed() {
                p.stems = if stems > 1 { stems } else { 0 };
            }
        });
    });
}

/// A word over a picture, from its lower left corner, as in the 3D views.
fn tag(ui: &Ui, at: egui::Pos2, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(11.0), egui::Color32::WHITE);
    let bg = egui::Rect::from_min_size(at - vec2(0.0, galley.size().y + 6.0), galley.size() + vec2(12.0, 6.0));
    ui.painter().rect_filled(bg, theme::MIN_RADIUS, egui::Color32::from_black_alpha(130));
    ui.painter().galley(bg.min + vec2(6.0, 3.0), galley, egui::Color32::WHITE);
}

/// A mark that says `text` when pointed at.
fn info(ui: &mut Ui, text: &str) {
    let pal = Palette::of(ui);
    let r = ui.add(egui::Label::new(RichText::new(theme::glyph(Icon::Info).to_string()).size(12.5).color(pal.weak)).sense(egui::Sense::hover()));
    r.on_hover_text(text);
}

/// The name of a group of settings, and what there is to say of it behind a
/// mark.
fn head(ui: &mut Ui, name: &str, about: Option<&str>) {
    let pal = Palette::of(ui);
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(RichText::new(name).size(11.5).color(pal.weak).medium());
        if let Some(text) = about {
            info(ui, text);
        }
    });
    ui.add_space(1.0);
}

/// Whether Conquest Reforged's blocks are loaded (File ▸ Game & mods…):
/// its trees are offered only then.
pub fn conquest_loaded(catalogue: Option<&massif_assets::Catalogue>) -> bool {
    catalogue.is_some_and(|c| c.mods.iter().any(|m| m.namespaces.iter().any(|n| n == "conquest")))
}

/// The built-in oak's settings.
fn oak_params() -> TreeParams {
    massif_core::treegen::TreePreset::Oak.params_at(TreeScale::Game)
}

/// Keep `form`'s settings as its species in the map (or as a new species
/// of name `new`), every tree of it grown again, as one step to undo.
pub fn save(form: &mut GrowForm, new: Option<String>, doc: &mut Document) {
    let mut reg = doc.world.registry.clone();
    let (id, name) = match new {
        Some(name) => (massif_core::species::new_id(&reg.species, &name), name),
        None => (form.species.clone(), form.name.clone()),
    };
    let s = Species { id, name, recipe: Recipe::Grown(TreeParams { seed: form.base.seed, ..form.params.clone() }) };
    let regrown = massif_core::species::save(&mut reg, s.clone());
    doc.history.begin(tr!("Save species"), 0);
    doc.history.set_settings(&mut doc.world, None, Some(reg));
    doc.history.commit();
    doc.mark_changed();
    form.saved(&s, regrown);
}

/// How many of the next seeds' trees are shown under the tree.
const NEXT: usize = 4;

/// The names of a species' sizes, from the smallest up.
const SIZES: [&str; 5] = ["XS", "S", "M", "L", "XL"];

/// Species `s` as it is grown now: in Conquest Reforged's blocks or in the
/// game's (see [`massif_core::species::renewed`]).
fn renewed(s: &Species, conquest: bool) -> Species {
    massif_core::species::renewed(s, conquest.then(conquest_set))
}

fn tr(s: &'static str) -> &'static str {
    crate::i18n::tr(s)
}

fn percent(v: &mut f32) -> Field<'_> {
    Field::new(v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(crate::widgets::parse_percent)
}

/// A slider in a row, its value as far from the well's edge as the row's
/// name.
fn slide(ui: &mut Ui, field: Field<'_>) -> egui::Response {
    ui.add_space(8.0);
    ui.add(field)
}

/// The unit after `v` blocks, as shown with a decimal.
fn blocks_of(v: f32) -> &'static str {
    if (v - 1.0).abs() < 0.05 { tr!(" block") } else { tr!(" blocks") }
}

/// `dark_oak` as `Dark oak`.
fn pretty(id: &str) -> String {
    let id = id.rsplit(':').next().unwrap_or(id);
    let s = id.replace('_', " ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The trees asked for, and their smaller ones for Tree sizes: as many
/// bushes (two fifths of the height) and small trees (two thirds), grown
/// rather than shrunk.
pub fn trees(p: &TreeParams, name: &str, count: usize) -> (Vec<ObjectDef>, Vec<ObjectDef>) {
    let full = variants(p, name, count);
    let half = count.div_ceil(2);
    let small = (0..count)
        .map(|k| {
            let mut q = p.clone();
            q.seed = p.seed.wrapping_add(k as u64);
            let (scale, what) = if k < half { (0.4, "bush") } else { (0.66, "small") };
            if p.habit.is_empty() {
                q.height = (p.height * scale).max(4.0);
                q.trunk = (p.trunk * scale.sqrt()).max(1.0);
                q.leaf_size = p.leaf_size * scale.sqrt();
            } else {
                // (All the rest follows.)
                q.height = (p.height * scale).max(2.5);
            }
            grow(&q, &format!("{name} {} ({what})", k + 1))
        })
        .collect();
    (full, small)
}

/// Add the trees of `form` to the object layer `into` (its number), or to a
/// new layer when `None`; the layer they went to is picked.
pub fn add(form: &GrowForm, into: Option<u16>, doc: &mut Document, tools: &mut ToolState) {
    let name = form.name.as_str();
    let (mut full, mut small) = trees(&form.params, name, form.count);
    // (On a map of Conquest Reforged, its species are the mod's.)
    if form.conquest {
        crate::populate_ui::conquest_species(&mut doc.world.registry);
    }
    // Of the species as it is saved: they grow again when it changes. (A
    // built-in one the map has as it was before is the one of its habit.)
    let base = TreeParams { seed: form.base.seed, ..form.params.clone() };
    let of = [form.species.clone(), format!("{}@habit", form.species)];
    let species = of.into_iter().find(|id| massif_core::species::find(&doc.world.registry.species, id).is_some_and(|s| matches!(&s.recipe, Recipe::Grown(p) if TreeParams { seed: form.base.seed, ..p.clone() } == base)));
    if let Some(species) = species {
        let half = form.count.div_ceil(2);
        for (k, d) in full.iter_mut().enumerate() {
            d.origin = Some(Box::new(Origin { species: species.clone(), variant: k as u16, scale: 1.0, shrink: 1.0, seed: form.params.seed.wrapping_add(k as u64) }));
        }
        for (k, d) in small.iter_mut().enumerate() {
            d.origin = Some(Box::new(Origin { species: species.clone(), variant: k as u16, scale: 1.0, shrink: if k < half { 0.4 } else { 0.66 }, seed: form.params.seed.wrapping_add(k as u64) }));
        }
    }
    let reg = &mut doc.world.registry;
    let first = reg.objects.len() as u32;
    let (n_full, n_small) = (full.len() as u32, small.len() as u32);
    reg.objects.extend(full);
    reg.objects.extend(small);
    // The smaller ones only where Tree sizes ask for them.
    let objects: Vec<(u32, u16)> = (first..first + n_full).map(|k| (k, 1)).chain((first + n_full..first + n_full + n_small).map(|k| (k, 0))).collect();
    let layer = into.and_then(|n| n.checked_sub(1)).map(|k| k as usize).filter(|&k| reg.object_layers.get(k).is_some_and(|l| !l.removed));
    let n = match layer {
        Some(k) => {
            reg.object_layers[k].objects.extend(objects);
            k as u16 + 1
        }
        None => {
            let indices: Vec<u32> = objects.iter().map(|o| o.0).collect();
            let mut layer = ObjectLayerDef::new(&format!("{name} (grown)"), &indices, reg);
            layer.objects = objects;
            let reach = (first..first + n_full).map(|k| reg.objects[k as usize].reach()).max().unwrap_or(2);
            layer.spacing = ((reach as f32 * 1.3) as u16 + 2).clamp(3, 256);
            layer.density = 0.75;
            let leaves = if form.params.leaf_density > 0.0 { format!("minecraft:{}_leaves", form.params.leaves) } else { format!("minecraft:{}_log", form.params.wood) };
            layer.color = massif_core::objects::guess_color(&leaves);
            reg.add_object_layer(layer)
        }
    };
    tools.object_layer = n;
    tools.objects_note = Some(trn!("Grew {n} tree", "Grew {n} trees", n = form.count));
    doc.mark_changed();
}
