//! A multi-selection of the open world's layers, in the order picked.
use crate::{doc::Document, layers::Kind, panels};
use egui::{Popup, PopupCloseBehavior, RectAlign, Ui};
use massif_script::LayerRef;

#[derive(Default)]
pub(super) struct Picker {
    pub selected: Vec<LayerRef>,
    query: String,
    creating: bool,
    generation: Option<u64>,
    species: String,
}

fn entries(doc: &Document) -> Vec<LayerRef> {
    let reg = &doc.world.registry;
    let mut list = Vec::new();
    macro_rules! collect {
        ($items:expr, $kind:literal) => {
            for (i, item) in $items.iter().enumerate() {
                if !item.removed {
                    list.push(LayerRef {
                        kind: $kind,
                        id: (i + 1) as u16,
                        name: item.name.clone(),
                    });
                }
            }
        };
    }
    collect!(reg.covers, "cover");
    collect!(reg.object_layers, "trees");
    collect!(reg.pockets, "pockets");
    collect!(reg.combined, "combined");
    list
}

impl Picker {
    pub fn ui(&mut self, ui: &mut Ui, doc: &mut Document, settings: Option<&mut Option<(Kind, usize)>>) {
        self.show(ui, doc, settings, false);
    }

    pub fn insert(&mut self, ui: &mut Ui, doc: &mut Document, settings: &mut Option<(Kind,usize)>) -> Option<String> {
        if !self.show(ui, doc, Some(settings), true) { return None; }
        let mut refs = self.selected.iter().map(|layer| {
            let name = layer.name.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r");
            format!("massif.map:layer(\"{name}\", \"{}\")", layer.kind)
        }).collect::<Vec<_>>();
        self.selected.clear();
        Some(if refs.len() == 1 { refs.pop().unwrap() } else { format!("{{ {} }}", refs.join(", ")) })
    }

    fn show(&mut self, ui: &mut Ui, doc: &mut Document, settings: Option<&mut Option<(Kind,usize)>>, insert: bool) -> bool {
        let mut confirmed = false;
        if self.generation != Some(doc.generation) {
            self.selected.clear();
            self.generation = Some(doc.generation);
            self.species = "oak".into();
        }
        let list = entries(doc);
        self.selected.retain_mut(|picked| {
            if let Some(layer) = list.iter().find(|l| l.kind == picked.kind && l.id == picked.id) {
                picked.name.clone_from(&layer.name);
                true
            } else {
                false
            }
        });
        let caption = match self.selected.as_slice() {
            [] => "Choose layers…".into(),
            [one] => one.name.clone(),
            many => format!("{} layers selected", many.len()),
        };
        let response = if insert {
            ui.button("Insert layers").on_hover_text("Insert at the Lua cursor or replace selected code")
        } else { ui.add(egui::Button::new(caption).truncate().min_size(egui::vec2(180., 24.))) };
        if response.clicked() {
            self.query.clear();
            self.creating = false;
        }
        let viewport = ui.ctx().content_rect();
        let below = viewport.bottom() - response.rect.bottom();
        let above = response.rect.top() - viewport.top();
        let row_height = 24.;
        let list_height = 6. * row_height + 5. * 2.;
        let open_up = below < list_height + 108. && above > below;
        let room = if open_up { above } else { below };
        let width = (viewport.width() - 32.).clamp(280., 360.);
        Popup::from_toggle_button_response(&response)
            .align(if open_up { RectAlign::TOP_END } else { RectAlign::BOTTOM_END })
            .align_alternatives(&[])
            .width(width)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(width);
                let mut create = None;
                if !self.creating {
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .desired_width(f32::INFINITY)
                            .hint_text("Search layers"),
                    );
                    if response.clicked() {
                        search.request_focus();
                    }
                    let query = self.query.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .auto_shrink([false, false])
                        .min_scrolled_height(36.)
                        .max_height((room - 108.).clamp(36., list_height))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.spacing_mut().interact_size.y = row_height;
                            let mut any = false;
                            for layer in &list {
                                if !layer.name.to_lowercase().contains(&query) && !layer.kind.contains(&query) {
                                    continue;
                                }
                                any = true;
                                ui.horizontal(|ui| {
                                    let mut checked = self.selected.contains(layer);
                                    if ui.checkbox(&mut checked, &layer.name).changed() {
                                        if checked {
                                            self.selected.push(layer.clone());
                                        } else {
                                            self.selected.retain(|l| l != layer);
                                        }
                                    }
                                    ui.weak(match layer.kind {
                                        "cover" => "Ground cover",
                                        "trees" => "Trees and objects",
                                        "pockets" => "Pockets",
                                        _ => "Combined",
                                    });
                                });
                            }
                            if !any {
                                ui.weak("No matching layers");
                            }
                        });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.weak("New");
                        for (kind, label) in [(Kind::Cover, "Cover"), (Kind::Pockets, "Pockets"), (Kind::Combined, "Combined")] {
                            if ui.button(label).clicked() {
                                create = Some(kind);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if let Some(s) = crate::species_ui::script_picker(ui, "layer species", &self.species) {
                            self.species = s;
                        }
                        if ui.button("+ Trees").clicked() {
                            create = Some(Kind::Objects);
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if settings.is_some() && ui.button(if self.creating { "Back" } else { "+ New layer" }).clicked() {
                        self.creating = !self.creating;
                    }
                    if ui.button("Clear").clicked() {
                        self.selected.clear();
                    }
                    ui.label(format!("{} selected", self.selected.len()));
                    if ui.add_enabled(!insert || !self.selected.is_empty(), egui::Button::new(if insert {"Insert"} else {"Done"})).clicked() {
                        confirmed = true;
                        ui.close();
                    }
                });
                if let (Some(kind), Some(open)) = (create, settings) {
                    let mut reg = doc.world.registry.clone();
                    let (key, id) = match kind {
                        Kind::Cover => ("cover", panels::new_cover(&mut reg)),
                        Kind::Pockets => ("pockets", panels::new_pockets(&mut reg, doc.dimension())),
                        Kind::Combined => ("combined", panels::new_combined(&mut reg)),
                        Kind::Objects => {
                            let Some(s) = massif_core::species::find(&reg.species, &self.species) else {
                                return;
                            };
                            ("trees", massif_core::species::install(&s, &mut reg))
                        }
                        _ => unreachable!(),
                    };
                    if doc.history.set_registry(&mut doc.world, "Add script layer", reg) {
                        doc.mark_changed();
                    }
                    if let Some(layer) = entries(doc).into_iter().find(|l| l.kind == key && l.id == id)
                        && !self.selected.contains(&layer)
                    {
                        self.selected.push(layer);
                    }
                    *open = Some((kind, id as usize));
                    ui.close();
                }
            });
        confirmed
    }
}
