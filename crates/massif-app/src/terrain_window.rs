//! A terrain's settings, as WorldPainter's Custom Material dialog: its
//! name, its colour on the map, how its blocks mix at the surface (noise,
//! blobs or layers, with their settings), its blocks with their counts,
//! and a preview of the mix from above and from the side. Opened from a
//! terrain's menu in the Terrain panel ▸ Settings…; any terrain can be
//! edited, those a WorldPainter world brought too.

use crate::blocks::BlockLibrary;
use crate::theme::{self, Icon, Palette, RichTextExt as _};
use crate::widgets::{self, Field};
use egui::{Align, Color32, Layout, RichText, Sense, Ui, vec2};
use massif_core::registry::{Mix, Registry, Stratum, TerrainId};

/// How the blocks of the surface are laid out, as the dialog offers it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// Each block on its own, by its count.
    Noise,
    Blobs,
    Layers,
    /// Kept as they are, the dialog offering no settings for them.
    Patches(f32),
    Beds,
}

/// The dialog's state: the terrain as it is being edited, applied when
/// Apply is clicked.
pub struct TerrainWindow {
    pub terrain: u16,
    pub name: String,
    pub color: [u8; 3],
    pub mode: Mode,
    /// Blobs: their size in blocks, how much it varies (0 to 1) and how
    /// frayed their edges are (0 to 1).
    pub size: f32,
    pub variation: f32,
    pub roughness: f32,
    /// Layers: repeating, and their angles eastwards and southwards, in
    /// degrees.
    pub repeat: bool,
    pub angles: [f32; 2],
    /// The surface's blocks and their counts. In Layers and Beds, a pile:
    /// their thicknesses, from the top of the ground down, a block there as
    /// many times as it has layers.
    pub blocks: Vec<(String, u16)>,
    pub depth: (u16, u16),
    search: String,
    typed: String,
    problem: Option<String>,
    preview: Option<(u64, egui::TextureHandle)>,
    /// The blocks as the dialog opened on them, but for a pile's.
    opened: Vec<(String, u16)>,
    /// The row the next block picked takes the place of.
    replacing: Option<usize>,
    /// The row moved by its button from the keyboard, and whether up: the
    /// focus goes with it.
    follow: Option<(usize, bool)>,
}

/// A row of the pile being dragged: its number.
struct Dragged(usize);

/// What the dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancel,
    Apply,
}

impl TerrainWindow {
    pub fn new(reg: &Registry, terrain: u16) -> Self {
        let def = reg.terrain(TerrainId(terrain));
        let surface = def.strata.first();
        let mix = surface.map_or(Mix::Grain, |s| s.mix);
        let (mut size, mut variation, mut roughness, mut repeat, mut angles) = (8.0, 0.0, 0.0, false, [0.0; 2]);
        let mode = match mix {
            Mix::Grain => Mode::Noise,
            Mix::Blobs { size: s, variation: v, roughness: r } => {
                (size, variation, roughness) = (s, v, r);
                Mode::Blobs
            }
            Mix::Heights { repeat: r, slope } => {
                repeat = r;
                angles = slope.map(|s| s.atan().to_degrees());
                Mode::Layers
            }
            Mix::Patches { size } => Mode::Patches(size),
            Mix::Beds => Mode::Beds,
        };
        let mut blocks: Vec<(String, u16)> = surface.map(|s| s.blocks.iter().map(|&(b, w)| (reg.block(b).state.clone(), w)).collect()).unwrap_or_default();
        // Beds are kept from the lowest up.
        if mode == Mode::Beds {
            blocks.reverse();
        }
        Self {
            terrain,
            name: def.name.clone(),
            color: def.color,
            mode,
            size,
            variation,
            roughness,
            repeat,
            angles,
            opened: if matches!(mode, Mode::Layers | Mode::Beds) { Vec::new() } else { blocks.clone() },
            blocks,
            depth: surface.map_or((3, 4), |s| s.depth),
            search: String::new(),
            typed: String::new(),
            problem: None,
            preview: None,
            replacing: None,
            follow: None,
        }
    }

    /// Whether the blocks are a pile, in order, rather than shares of a mix.
    fn piled(&self) -> bool {
        matches!(self.mode, Mode::Layers | Mode::Beds)
    }

    /// The blocks as the terrain keeps them: a pile whole, in its order;
    /// the shares of a mix with a pile's repeated blocks added up (those of
    /// a terrain opened so and not touched stay as they are).
    fn made(&self) -> Vec<(String, u16)> {
        match self.mode {
            Mode::Beds => self.blocks.iter().rev().cloned().collect(),
            Mode::Layers => self.blocks.clone(),
            _ if self.blocks == self.opened => self.blocks.clone(),
            _ => {
                let mut sums: Vec<(String, u16)> = Vec::with_capacity(self.blocks.len());
                for (state, w) in &self.blocks {
                    match sums.iter_mut().find(|b| b.0 == *state) {
                        Some(b) => b.1 = b.1.saturating_add(*w),
                        None => sums.push((state.clone(), *w)),
                    }
                }
                sums
            }
        }
    }

    /// The block picked: in place of the row being replaced, else a layer
    /// more at the bottom of a pile, else one more of it in a mix.
    fn put(&mut self, state: String) {
        let piled = self.piled();
        if let Some(i) = self.replacing.take().filter(|&i| i < self.blocks.len()) {
            match self.blocks.iter().position(|b| b.0 == state).filter(|&k| !piled && k != i) {
                Some(k) => {
                    self.blocks[k].1 = self.blocks[k].1.saturating_add(self.blocks[i].1);
                    self.blocks.remove(i);
                }
                None => self.blocks[i].0 = state,
            }
            return;
        }
        match self.blocks.iter_mut().find(|b| !piled && b.0 == state) {
            Some(b) => b.1 = b.1.saturating_add(1),
            None => self.blocks.push((state, 1)),
        }
    }

    /// The mix of the surface as set.
    pub fn mix(&self) -> Mix {
        match self.mode {
            Mode::Noise => Mix::Grain,
            Mode::Blobs => Mix::Blobs { size: self.size.max(1.0), variation: self.variation.clamp(0.0, 1.0), roughness: self.roughness.clamp(0.0, 1.0) },
            Mode::Layers => Mix::Heights { repeat: self.repeat, slope: if self.repeat { self.angles.map(|a| a.clamp(-80.0, 80.0).to_radians().tan()) } else { [0.0; 2] } },
            Mode::Patches(size) => Mix::Patches { size },
            Mode::Beds => Mix::Beds,
        }
    }

    /// The terrain set in `reg`: its name, colour and surface. False if
    /// nothing changed (or it has no block).
    pub fn apply(&self, reg: &mut Registry, colour_of: &dyn Fn(&str) -> [u8; 3]) -> bool {
        if self.blocks.is_empty() || self.terrain as usize >= reg.terrains.len() {
            return false;
        }
        let before = reg.clone();
        let blocks: Vec<_> = self.made().iter().map(|(state, w)| (reg.intern_block(state, colour_of(state)), (*w).max(1))).collect();
        let stratum = Stratum { blocks, depth: (self.depth.0.max(1), self.depth.1.max(self.depth.0).max(1)), mix: self.mix() };
        let name = self.name.trim();
        let def = &mut reg.terrains[self.terrain as usize];
        if !name.is_empty() {
            def.name = name.to_owned();
        }
        match def.strata.first_mut() {
            Some(s) => *s = stratum,
            None => def.strata.push(stratum),
        }
        if self.color != def.color {
            reg.set_terrain_color(self.terrain, Some(self.color));
        }
        *reg != before
    }

    /// The dialog's content; what it asks for.
    pub fn ui(&mut self, ui: &mut Ui, reg: &Registry, blocks: &mut BlockLibrary) -> Outcome {
        let pal = Palette::of(ui);
        let mut outcome = Outcome::Open;
        // Escape leaves the replacing before it leaves the dialog.
        if self.replacing.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.replacing = None;
        }
        ui.set_width(560.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(theme::glyph(Icon::SlidersHorizontal).to_string()).size(17.0).color(pal.accent));
            ui.label(RichText::new(tr!("Terrain settings")).bold().size(15.0));
        });
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(360.0);
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Name"), |ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(200.0));
                    });
                    widgets::row(ui, tr!("Map colour"), |ui| {
                        ui.color_edit_button_srgb(&mut self.color);
                    });
                    widgets::row(ui, tr!("Mode"), |ui| {
                        let mut labels = vec![tr!("Noise"), tr!("Blobs"), tr!("Layers")];
                        let mut on = vec![self.mode == Mode::Noise, self.mode == Mode::Blobs, self.mode == Mode::Layers];
                        match self.mode {
                            Mode::Patches(_) => {
                                labels.push(tr!("Patches"));
                                on.push(true);
                            }
                            Mode::Beds => {
                                labels.push(tr!("Beds"));
                                on.push(true);
                            }
                            _ => {}
                        }
                        match widgets::button_group(ui, "terrain mode", &labels, &on) {
                            Some(0) => self.mode = Mode::Noise,
                            Some(1) => self.mode = Mode::Blobs,
                            Some(2) => self.mode = Mode::Layers,
                            _ => {}
                        }
                    });
                    match self.mode {
                        Mode::Blobs => {
                            widgets::row(ui, tr!("Blob size"), |ui| {
                                ui.add(Field::new(&mut self.size, 1.0..=256.0).suffix(tr!(" blocks")).max_decimals(1).width(120.0));
                            });
                            let mut variation = (self.variation * 100.0).round() as u8;
                            widgets::row(ui, tr!("Variation"), |ui| {
                                if ui.add(Field::new(&mut variation, 0..=100).suffix("%").width(120.0)).on_hover_text(tr!("Blobs larger here and smaller there")).changed() {
                                    self.variation = variation as f32 / 100.0;
                                }
                            });
                            let mut roughness = (self.roughness * 100.0).round() as u8;
                            widgets::row(ui, tr!("Roughness"), |ui| {
                                if ui.add(Field::new(&mut roughness, 0..=100).suffix("%").width(120.0)).on_hover_text(tr!("Frayed edges rather than round ones")).changed() {
                                    self.roughness = roughness as f32 / 100.0;
                                }
                            });
                        }
                        Mode::Layers => {
                            widgets::row(ui, tr!("Repeat"), |ui| {
                                widgets::switch(ui, &mut self.repeat);
                            });
                            if self.repeat {
                                widgets::row(ui, tr!("X angle"), |ui| {
                                    ui.add(Field::new(&mut self.angles[0], -80.0..=80.0).suffix("°").max_decimals(0).width(120.0));
                                });
                                widgets::row(ui, tr!("Z angle"), |ui| {
                                    ui.add(Field::new(&mut self.angles[1], -80.0..=80.0).suffix("°").max_decimals(0).width(120.0));
                                });
                            }
                        }
                        _ => {}
                    }
                    // Laid out from the right: the deepest last.
                    widgets::row(ui, tr!("Depth"), |ui| {
                        ui.add(Field::new(&mut self.depth.1, 1..=64).suffix(tr!(" blocks")).width(110.0));
                        ui.label(tr!("to"));
                        ui.add(Field::new(&mut self.depth.0, 1..=64).width(80.0));
                    });
                });
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(tr!("Preview")).size(11.5).color(pal.weak));
                self.preview(ui, reg, blocks);
            });
        });
        ui.add_space(8.0);
        self.rows(ui, blocks);
        if let Some(state) = self.pick(ui, blocks) {
            self.put(state);
        }
        ui.add_space(10.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled(!self.blocks.is_empty(), theme::primary_button(ui, tr!("Apply"))).clicked() {
                outcome = Outcome::Apply;
            }
            if widgets::button(ui, tr!("Cancel")).clicked() {
                outcome = Outcome::Cancel;
            }
        });
        outcome
    }

    /// The blocks with their counts, a row each; those of a pile from its
    /// top down, moved by their handle or their arrows. A click on a block
    /// is to put another in its place.
    fn rows(&mut self, ui: &mut Ui, blocks: &mut BlockLibrary) {
        let pal = Palette::of(ui);
        let (piled, n) = (self.piled(), self.blocks.len());
        if piled && n > 0 {
            let words = if self.mode == Mode::Layers && !self.repeat {
                tr!("The first row is the top. The pile stands on Y 0: above it the first block goes on, below it the last.")
            } else {
                tr!("The first row is the top. The pile is laid again and again, up and down.")
            };
            ui.label(RichText::new(words).size(11.5).color(pal.weak));
        }
        let count_label = if piled { tr!("Thickness") } else { tr!("Count") };
        let total: u32 = self.blocks.iter().map(|b| b.1 as u32).sum::<u32>().max(1);
        let replacing = self.replacing;
        let mut follow = self.follow.take();
        let (mut remove, mut moved, mut picked) = (None, None, None);
        let mut rects = Vec::with_capacity(n);
        widgets::well(ui, |ui| {
            if self.blocks.is_empty() {
                ui.label(RichText::new(tr!("No block yet: pick one below")).size(12.0).color(pal.weak));
            }
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(4.0);
            for (i, (state, count)) in self.blocks.iter_mut().enumerate() {
                let row = ui.push_id(("terrain block", i), |ui| {
                    ui.horizontal(|ui| {
                        if piled {
                            let what = tr!("Drag {block} up or down", block = state.as_str());
                            let (rect, grip) = ui.allocate_exact_size(vec2(14.0, 22.0), Sense::drag());
                            grip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &what));
                            let ink = if grip.hovered() || grip.dragged() { pal.text } else { pal.weak };
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, theme::glyph(Icon::GripVertical), egui::FontId::proportional(13.5), ink);
                            grip.dnd_set_drag_payload(Dragged(i));
                            grip.on_hover_text(what);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::remove_button(ui, &tr!("Remove {block}", block = state.as_str())).clicked() {
                                remove = Some(i);
                            }
                            if piled {
                                for up in [false, true] {
                                    let (can, icon) = if up { (i > 0, Icon::ArrowUp) } else { (i + 1 < n, Icon::ArrowDown) };
                                    let what = if up { tr!("Move {block} up", block = state.as_str()) } else { tr!("Move {block} down", block = state.as_str()) };
                                    let arrow = ui.add_enabled_ui(can, |ui| widgets::row_button(ui, icon, &what, pal.text)).inner;
                                    if follow == Some((i, up)) {
                                        arrow.request_focus();
                                        follow = None;
                                    }
                                    if can && arrow.clicked() {
                                        let to = if up { i - 1 } else { i + 1 };
                                        moved = Some((i, to, arrow.has_focus().then_some(up)));
                                    }
                                }
                            } else {
                                ui.label(RichText::new(format!("{}%", *count as u32 * 100 / total)).size(12.0).color(pal.weak));
                            }
                            ui.add(Field::new(count, 1..=1000).text(count_label).width(120.0));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                let shown = ui.scope(|ui| {
                                    icon(ui, blocks, state);
                                    ui.add(egui::Label::new(RichText::new(name(blocks, state)).size(12.5)).truncate().selectable(false));
                                });
                                let block = ui.interact(shown.response.rect, ui.scope_id().with("replace"), Sense::click());
                                block.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Replace {block}", block = state.as_str())));
                                if replacing == Some(i) || block.has_focus() {
                                    ui.painter().rect_stroke(block.rect.expand2(vec2(4.0, 1.0)), theme::TILE_RADIUS / 2, egui::Stroke::new(1.0, pal.accent), egui::StrokeKind::Outside);
                                }
                                if block.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{state}\n{}", tr!("Click to put another block in its place"))).clicked() {
                                    picked = Some(i);
                                }
                            });
                        });
                    })
                    .response
                    .rect
                });
                rects.push(row.inner);
            }
            ui.add_space(4.0);
        });
        if let Some(i) = picked {
            self.replacing = (replacing != Some(i)).then_some(i);
        }
        if piled && let Some((from, to)) = self.dragged(ui, blocks, &rects) {
            moved = Some((from, to, None));
        }
        if let Some((from, to, key)) = moved {
            let row = self.blocks.remove(from);
            self.blocks.insert(to, row);
            self.replacing = None;
            // At the end of its way, the other arrow is the one left.
            self.follow = key.map(|up| (to, if up { to > 0 } else { to + 1 == n }));
        } else if let Some(i) = remove {
            self.blocks.remove(i);
            self.replacing = None;
        }
    }

    /// The row held over the pile, its name by the pointer and a line where
    /// it would go; where it goes from and to, once it is let go there.
    fn dragged(&self, ui: &Ui, blocks: &BlockLibrary, rows: &[egui::Rect]) -> Option<(usize, usize)> {
        let from = egui::DragAndDrop::payload::<Dragged>(ui.ctx())?.0;
        let (state, _) = self.blocks.get(from)?;
        let at = ui.ctx().pointer_latest_pos()?;
        let pal = Palette::of(ui);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("dragged terrain block")));
        let galley = painter.layout_no_wrap(name(blocks, state), egui::FontId::proportional(12.5), pal.text);
        let rect = egui::Rect::from_min_size(at + vec2(12.0, 4.0), galley.size() + vec2(16.0, 8.0));
        painter.rect(rect, theme::TILE_RADIUS, pal.header, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        painter.galley(rect.left_top() + vec2(8.0, 4.0), galley, pal.text);
        let (first, last) = (rows.first()?, rows.last()?);
        if !first.union(*last).expand(16.0).contains(at) {
            return None;
        }
        let gap = rows.iter().filter(|r| r.center().y < at.y).count();
        let to = if gap > from { gap - 1 } else { gap };
        if to == from {
            return None;
        }
        let y = rows.get(gap).map_or(last.bottom() + 2.0, |r| r.top() - 2.0);
        ui.painter().hline(first.x_range(), y, egui::Stroke::new(2.0, pal.accent));
        ui.input(|i| i.pointer.any_released()).then_some((from, to))
    }

    /// The mix seen from above (left) and from the side (right), a pixel a
    /// block, drawn again when it changes.
    fn preview(&mut self, ui: &mut Ui, reg: &Registry, blocks: &BlockLibrary) {
        const N: usize = 64;
        let made = self.made();
        let colours: Vec<Color32> = made.iter().map(|(state, _)| theme::rgb(colour(reg, blocks, state))).collect();
        let mix = self.mix();
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            made.hash(&mut h);
            format!("{mix:?}").hash(&mut h);
            colours.iter().for_each(|c| c.to_array().hash(&mut h));
            h.finish()
        };
        if self.preview.as_ref().is_none_or(|p| p.0 != key) {
            let stratum = Stratum { blocks: made.iter().enumerate().map(|(k, b)| (massif_core::BlockId(k as u16), b.1.max(1))).collect(), depth: (1, 1), mix };
            // From the side, y from 96 down; a pile that does not repeat, from
            // a little over its top, as it is one block above that.
            let high = if matches!(mix, Mix::Heights { repeat: false, .. }) { made.iter().map(|b| b.1 as i32).sum::<i32>() + 8 } else { 96 };
            let mut image = egui::ColorImage::new([2 * N + 4, N], vec![Color32::TRANSPARENT; (2 * N + 4) * N]);
            if !colours.is_empty() {
                for row in 0..N {
                    for col in 0..N {
                        // From above at y 64, and from the side along z 0.
                        let top = massif_core::compose::stratum_block(&stratum, col as i32, 64, row as i32, 0);
                        let side = massif_core::compose::stratum_block(&stratum, col as i32, high - row as i32, 0, 0);
                        image.pixels[row * (2 * N + 4) + col] = colours[top.0 as usize];
                        image.pixels[row * (2 * N + 4) + N + 4 + col] = colours[side.0 as usize];
                    }
                }
            }
            let texture = ui.ctx().load_texture("terrain preview", image, egui::TextureOptions::NEAREST);
            self.preview = Some((key, texture));
        }
        if let Some((_, texture)) = &self.preview {
            let (rect, _) = ui.allocate_exact_size(vec2(2.0 * N as f32 * 1.4 + 6.0, N as f32 * 1.4), Sense::hover());
            ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            ui.painter().rect_stroke(rect, theme::TILE_RADIUS, egui::Stroke::new(1.0, Palette::of(ui).border), egui::StrokeKind::Outside);
        }
        ui.horizontal(|ui| {
            let weak = Palette::of(ui).weak;
            ui.label(RichText::new(tr!("From above")).size(11.0).color(weak));
            ui.add_space(46.0);
            ui.label(RichText::new(tr!("From the side")).size(11.0).color(weak));
        });
    }

    /// A block typed by its id, or found in the game's and the mods'.
    fn pick(&mut self, ui: &mut Ui, blocks: &mut BlockLibrary) -> Option<String> {
        let pal = Palette::of(ui);
        let mut picked = None;
        ui.add_space(6.0);
        let replaced = self.replacing.and_then(|i| Some((i + 1, name(blocks, &self.blocks.get(i)?.0))));
        if let Some((n, block)) = &replaced {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr!("Row {n}: pick the block to put in place of {block}", n = n, block = block)).size(12.0).color(pal.accent));
                if widgets::button(ui, tr!("Keep it")).clicked() {
                    self.replacing = None;
                }
            });
        }
        ui.horizontal(|ui| {
            let typed = ui.add(egui::TextEdit::singleline(&mut self.typed).hint_text(tr!("A block id: mod:block[property=value]")).desired_width(300.0));
            let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if widgets::button(ui, if replaced.is_some() { tr!("Replace").to_owned() } else { theme::with_icon(Icon::Plus, tr!("Add")) }).clicked() || enter {
                match massif_assets::parse_state(&self.typed) {
                    Ok(state) => {
                        picked = Some(state);
                        self.typed.clear();
                        self.problem = None;
                    }
                    Err(_) => self.problem = Some(tr!("“{text}” is not a block id", text = self.typed.trim())),
                }
            }
        });
        if let Some(p) = &self.problem {
            ui.label(RichText::new(p).size(11.5).color(pal.danger));
        }
        let Some(cat) = blocks.catalogue.clone() else { return picked };
        widgets::search(ui, &mut self.search, &tr!("Search {n} blocks", n = cat.blocks.len()), 300.0);
        let needle = self.search.to_lowercase();
        if needle.is_empty() {
            return picked;
        }
        let found: Vec<u32> = blocks.sections(&needle).iter().flat_map(|s| s.blocks.iter().copied()).take(48).collect();
        const CELL: f32 = 34.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let ctx = ui.ctx().clone();
            for i in found {
                let block = &cat.blocks[i as usize];
                let (rect, response) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(rect, theme::TILE_RADIUS, pal.header);
                }
                if let Some(texture) = blocks.icon(&ctx, block) {
                    ui.painter().image(texture, rect.shrink(4.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                }
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &block.name));
                if response.on_hover_text(format!("{}\n{}", block.name, block.id)).clicked() {
                    picked = Some(block.id.clone());
                }
            }
        });
        picked
    }
}

/// A block's colour: the map's, the game's, else a guess from its name.
pub fn colour(reg: &Registry, blocks: &BlockLibrary, state: &str) -> [u8; 3] {
    if let Some(b) = reg.blocks.iter().find(|b| b.state == state) {
        return b.color;
    }
    let id = state.split('[').next().unwrap_or(state);
    blocks.catalogue.as_ref().and_then(|c| c.block(id)).map_or_else(|| massif_core::objects::guess_color(id), |b| b.color)
}

fn name(blocks: &BlockLibrary, state: &str) -> String {
    let id = state.split('[').next().unwrap_or(state);
    blocks.catalogue.as_ref().and_then(|c| c.block(id)).map_or_else(|| state.to_owned(), |b| b.name.clone())
}

fn icon(ui: &mut Ui, blocks: &mut BlockLibrary, state: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
    let id = state.split('[').next().unwrap_or(state);
    let ctx = ui.ctx().clone();
    let block = blocks.catalogue.clone().and_then(|c| c.block(id).cloned());
    if let Some(block) = block
        && let Some(texture) = blocks.icon(&ctx, &block)
    {
        ui.painter().image(texture, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use massif_core::registry::TerrainDef;

    /// A WorldPainter terrain of blobs, as the import brings it.
    fn imported() -> (Registry, u16) {
        let mut reg = Registry::vanilla();
        let blocks = [("conquest:loamy_dirt", [110, 80, 60], 600), ("conquest:mossy_soil", [80, 110, 60], 300), ("minecraft:gravel", [136, 126, 118], 100)].map(|(s, c, w)| (reg.intern_block(s, c), w)).to_vec();
        reg.terrains.push(TerrainDef { name: "Mixed Upland".into(), group: "Imported".into(), color: [100, 96, 70], strata: vec![Stratum { blocks, depth: (3, 4), mix: Mix::Blobs { size: 8.2, variation: 0.3, roughness: 0.0 } }], submerged_top: None, biome_hint: None });
        let t = reg.terrains.len() as u16 - 1;
        (reg, t)
    }

    /// Jack's imported terrains can be edited: the window opens on its
    /// blobs, a block is added by its id, the mode changed to Layers with
    /// its angles, and Apply sets the terrain. Rendered with
    /// MASSIF_SNAPSHOT_DIR (blobs and layers, dark and light).
    #[test]
    fn an_imported_terrain_is_edited() {
        let (reg, t) = imported();
        let window = TerrainWindow::new(&reg, t);
        assert_eq!((window.mode, window.size, window.blocks.len()), (Mode::Blobs, 8.2, 3));
        type S = (TerrainWindow, Registry, BlockLibrary, Outcome);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(620.0, 900.0)).with_accessibility_check(false).build_ui_state(
            |ui, s: &mut S| {
                crate::theme::install(ui.ctx());
                let o = s.0.ui(ui, &s.1, &mut s.2);
                if o != Outcome::Open {
                    s.3 = o;
                }
            },
            (window, reg, BlockLibrary::default(), Outcome::Open),
        );
        h.run_steps(2);
        h.get_by_label("Blob size").rect();
        h.get_by_label("Remove minecraft:gravel").click();
        h.run_steps(2);
        assert_eq!(h.state().0.blocks.len(), 2);
        h.state_mut().0.typed = "conquest:peat".into();
        h.get_by_label_contains("Add").click();
        h.run_steps(2);
        assert_eq!(h.state().0.blocks.last().map(|b| b.0.as_str()), Some("conquest:peat"), "{:?} {:?}", h.state().0.problem, h.state().0.typed);
        h.get_by_label("Layers").click();
        h.run_steps(2);
        h.state_mut().0.repeat = true;
        h.state_mut().0.angles = [45.0, 0.0];
        h.run_steps(2);
        h.get_by_label("X angle").rect();
        h.get_by_label("Apply").click();
        h.run_steps(2);
        assert_eq!(h.state().3, Outcome::Apply);
        let (window, mut reg) = (&h.state().0, h.state().1.clone());
        assert!(window.apply(&mut reg, &|_| [90, 60, 40]));
        let def = reg.terrain(TerrainId(t));
        let names: Vec<&str> = def.strata[0].blocks.iter().map(|b| reg.block(b.0).name()).collect();
        assert_eq!(names, ["conquest:loamy_dirt", "conquest:mossy_soil", "conquest:peat"]);
        match def.strata[0].mix {
            Mix::Heights { repeat: true, slope } => assert!((slope[0] - 1.0).abs() < 1e-4 && slope[1].abs() < 1e-6, "{slope:?}"),
            m => panic!("{m:?}"),
        }
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            for (mode, dark) in [(Mode::Blobs, true), (Mode::Blobs, false), (Mode::Layers, true)] {
                let (reg, t) = imported();
                let mut window = TerrainWindow::new(&reg, t);
                window.mode = mode;
                (window.repeat, window.angles) = (true, [30.0, 0.0]);
                let mut h = egui_kittest::Harness::builder().with_size(vec2(620.0, 640.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
                    move |ui, s: &mut S| {
                        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        crate::theme::install(ui.ctx());
                        let pal = Palette::of(ui);
                        egui::Frame::new().fill(pal.panel).inner_margin(22).show(ui, |ui| {
                            let _ = s.0.ui(ui, &s.1, &mut s.2);
                        });
                    },
                    (window, reg, BlockLibrary::default(), Outcome::Open),
                );
                h.run_steps(3);
                h.render().unwrap().save(dir.join(format!("terrain-window-{mode:?}-{}.png", if dark { "dark" } else { "light" }).to_lowercase())).unwrap();
            }
        }
    }

    type Shown = (TerrainWindow, Registry, BlockLibrary, bool);

    /// The dialog of a terrain of `rows` laid by `mix`, as the app shows
    /// it; whether it closed is the last of its state.
    fn dialog(rows: &[(&str, u16)], mix: Mix, picture: bool) -> egui_kittest::Harness<'static, Shown> {
        let mut reg = Registry::vanilla();
        let blocks = rows.iter().map(|&(s, w)| (reg.intern_block(s, massif_core::objects::guess_color(s)), w)).collect();
        reg.terrains.push(TerrainDef { name: "Canyon".into(), group: "Mine".into(), color: [150, 90, 60], strata: vec![Stratum { blocks, depth: (3, 4), mix }], submerged_top: None, biome_hint: None });
        let window = TerrainWindow::new(&reg, reg.terrains.len() as u16 - 1);
        let builder = egui_kittest::Harness::builder().with_size(vec2(680.0, 620.0)).with_accessibility_check(false);
        let builder = if picture { builder.with_pixels_per_point(2.0).wgpu() } else { builder };
        let mut h = builder.build_ui_state(
            |ui, s: &mut Shown| {
                crate::theme::install(ui.ctx());
                let ctx = ui.ctx().clone();
                let response = crate::app::modal(&ctx, "terrain settings").show(&ctx, |ui| {
                    let _ = s.0.ui(ui, &s.1, &mut s.2);
                });
                s.3 |= response.should_close();
            },
            (window, reg, BlockLibrary::default(), false),
        );
        h.run_steps(3);
        h
    }

    const PILE: Mix = Mix::Heights { repeat: false, slope: [0.0; 2] };
    const TERRACOTTA: &str = "minecraft:terracotta";
    const CLAY: &str = "minecraft:clay";

    fn add(h: &mut egui_kittest::Harness<'_, Shown>, id: &str) {
        h.state_mut().0.typed = id.into();
        if h.state().0.replacing.is_some() { h.get_by_label("Replace") } else { h.get_by_label_contains("Add") }.click();
        // The dialog, a row higher, settles in the middle again.
        h.run_steps(4);
    }

    fn rows<'a>(h: &'a egui_kittest::Harness<'_, Shown>) -> Vec<(&'a str, u16)> {
        h.state().0.blocks.iter().map(|b| (b.0.as_str(), b.1)).collect()
    }

    /// The rows the terrain has once applied.
    fn applied(h: &egui_kittest::Harness<'_, Shown>) -> (Registry, Stratum, Vec<(String, u16)>) {
        let (window, mut reg) = (&h.state().0, h.state().1.clone());
        window.apply(&mut reg, &|_| [90, 60, 40]);
        let s = reg.terrain(TerrainId(window.terrain)).strata[0].clone();
        let rows = s.blocks.iter().map(|&(b, w)| (reg.block(b).state.clone(), w)).collect();
        (reg, s, rows)
    }

    /// In Layers a block picked is a layer more, one already there too:
    /// terracotta 2, clay 1 and terracotta 1 lie so in the ground. Seen as
    /// Noise and back they are the same rows; applied as Noise, terracotta
    /// is added up.
    #[test]
    fn a_layer_of_a_block_already_there_is_a_layer_more() {
        let mut h = dialog(&[(TERRACOTTA, 2)], PILE, false);
        add(&mut h, CLAY);
        add(&mut h, TERRACOTTA);
        let pile = [(TERRACOTTA, 2), (CLAY, 1), (TERRACOTTA, 1)];
        assert_eq!(rows(&h), pile);
        let (reg, s, made) = applied(&h);
        assert_eq!(made, pile.map(|(b, w)| (b.to_owned(), w)));
        let at = |y: i32| reg.block(massif_core::compose::stratum_block(&s, 5, y, 9, 1)).state.as_str();
        assert_eq!([3, 2, 1, 0].map(at), [TERRACOTTA, TERRACOTTA, CLAY, TERRACOTTA]);
        assert_eq!(TerrainWindow::new(&reg, h.state().0.terrain).blocks, h.state().0.blocks, "opened again");
        h.get_by_label("Noise").click();
        h.run_steps(2);
        assert_eq!(rows(&h), pile, "kept while the dialog is open");
        assert_eq!(applied(&h).2, [(TERRACOTTA.to_owned(), 3), (CLAY.to_owned(), 1)]);
        h.get_by_label("Layers").click();
        h.run_steps(2);
        assert_eq!(applied(&h).2, pile.map(|(b, w)| (b.to_owned(), w)));
    }

    /// In a mix, a block already there counts one more, and a terrain that
    /// has a block twice (an imported one) is not changed by its settings.
    #[test]
    fn a_mix_adds_up_and_an_old_one_is_left_as_it_is() {
        let mut h = dialog(&[(TERRACOTTA, 2), (CLAY, 1)], Mix::Grain, false);
        assert!(h.query_by_label("Move minecraft:clay up").is_none(), "no order in a mix");
        add(&mut h, TERRACOTTA);
        assert_eq!(rows(&h), [(TERRACOTTA, 3), (CLAY, 1)]);
        for mix in [Mix::Grain, Mix::Blobs { size: 8.0, variation: 0.0, roughness: 0.0 }, Mix::Beds, PILE] {
            let h = dialog(&[(TERRACOTTA, 2), (CLAY, 1), (TERRACOTTA, 1)], mix, false);
            assert_eq!(applied(&h).0, h.state().1, "{mix:?}");
        }
        // Beds are kept from the lowest up, and shown from the top down.
        let h = dialog(&[(TERRACOTTA, 2), (CLAY, 1), ("minecraft:stone", 1)], Mix::Beds, false);
        assert_eq!(rows(&h), [("minecraft:stone", 1), (CLAY, 1), (TERRACOTTA, 2)]);
    }

    /// The rows of a pile are moved by their handle and by their arrows,
    /// from the keyboard too, and the one taken out is the one clicked.
    #[test]
    fn the_layers_are_moved_and_taken_out() {
        const STONE: &str = "minecraft:stone";
        let mut h = dialog(&[(TERRACOTTA, 2), (CLAY, 1), (TERRACOTTA, 1), (STONE, 5)], PILE, false);
        let drag = |h: &mut egui_kittest::Harness<'_, Shown>, from: usize, to: usize, below: bool| {
            let grips: Vec<egui::Rect> = {
                let mut all: Vec<egui::Rect> = h.query_all_by_label_contains("Drag ").map(|n| n.rect()).collect();
                all.sort_by(|a, b| a.top().total_cmp(&b.top()));
                all
            };
            let to = grips[to].center() + vec2(30.0, if below { 6.0 } else { -6.0 });
            h.drag_at(grips[from].center());
            h.run_steps(1);
            h.hover_at(grips[from].center() + vec2(0.0, 5.0));
            h.run_steps(1);
            h.hover_at(to);
            h.run_steps(2);
            h.drop_at(to);
            h.run_steps(2);
        };
        drag(&mut h, 3, 0, false);
        assert_eq!(rows(&h), [(STONE, 5), (TERRACOTTA, 2), (CLAY, 1), (TERRACOTTA, 1)]);
        drag(&mut h, 0, 2, true);
        assert_eq!(rows(&h), [(TERRACOTTA, 2), (CLAY, 1), (STONE, 5), (TERRACOTTA, 1)]);
        drag(&mut h, 1, 1, true);
        assert_eq!(rows(&h), [(TERRACOTTA, 2), (CLAY, 1), (STONE, 5), (TERRACOTTA, 1)], "let go where it was");
        h.get_by_label("Move minecraft:clay down").click();
        h.run_steps(2);
        assert_eq!(rows(&h), [(TERRACOTTA, 2), (STONE, 5), (CLAY, 1), (TERRACOTTA, 1)]);
        // From the keyboard, the focus goes with the row.
        h.get_by_label("Move minecraft:clay up").focus();
        h.run_steps(2);
        for _ in 0..2 {
            h.key_press(egui::Key::Enter);
            h.run_steps(3);
        }
        assert_eq!(rows(&h), [(CLAY, 1), (TERRACOTTA, 2), (STONE, 5), (TERRACOTTA, 1)]);
        let lowest = h.get_all_by_label("Remove minecraft:terracotta").max_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
        lowest.click();
        h.run_steps(2);
        assert_eq!(rows(&h), [(CLAY, 1), (TERRACOTTA, 2), (STONE, 5)]);
        assert!(!h.state().3);
    }

    /// A click on a row's block, then another block: it takes its place, at
    /// its thickness. Escape, Keep it or the row again leave it, and Escape
    /// closes the dialog only after that.
    #[test]
    fn a_block_is_replaced_in_its_place() {
        let mut h = dialog(&[(TERRACOTTA, 2), (CLAY, 3), (TERRACOTTA, 1)], PILE, false);
        let click = |h: &mut egui_kittest::Harness<'_, Shown>, label: &str| {
            h.get_by_label(label).click();
            h.run_steps(2);
        };
        click(&mut h, "Replace minecraft:clay");
        h.get_by_label_contains("Row 2: pick the block").rect();
        add(&mut h, TERRACOTTA);
        assert_eq!(rows(&h), [(TERRACOTTA, 2), (TERRACOTTA, 3), (TERRACOTTA, 1)]);
        assert_eq!(h.state().0.replacing, None);
        add(&mut h, CLAY);
        assert_eq!(rows(&h).len(), 4, "the next one is a layer more");
        click(&mut h, "Replace minecraft:clay");
        click(&mut h, "Keep it");
        assert_eq!(h.state().0.replacing, None);
        click(&mut h, "Replace minecraft:clay");
        assert_eq!(h.state().0.replacing, Some(3));
        click(&mut h, "Replace minecraft:clay");
        assert_eq!(h.state().0.replacing, None);
        click(&mut h, "Replace minecraft:clay");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert_eq!((h.state().0.replacing, h.state().3), (None, false));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(h.state().3, "nothing being replaced, Escape closes the dialog");
        // In a mix, replaced by a block it has: added up.
        let mut h = dialog(&[(TERRACOTTA, 2), (CLAY, 3)], Mix::Grain, false);
        click(&mut h, "Replace minecraft:clay");
        add(&mut h, TERRACOTTA);
        assert_eq!(rows(&h), [(TERRACOTTA, 5)]);
    }

    /// The layers of a canyon, a row being dragged and one being replaced,
    /// rendered with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn the_layers_render() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else { return };
        let mut h = dialog(&[(TERRACOTTA, 6), ("minecraft:white_terracotta", 2), (TERRACOTTA, 3), ("minecraft:orange_terracotta", 4), (CLAY, 1), ("minecraft:red_sandstone", 8)], Mix::Heights { repeat: true, slope: [0.1, 0.0] }, true);
        h.render().unwrap().save(dir.join("terrain-layers.png")).unwrap();
        let grip = h.get_by_label("Drag minecraft:clay up or down").rect().center();
        h.drag_at(grip);
        h.run_steps(1);
        h.hover_at(grip + vec2(0.0, -10.0));
        h.run_steps(1);
        let to = h.get_by_label("Drag minecraft:white_terracotta up or down").rect().center() + vec2(60.0, -8.0);
        h.hover_at(to);
        h.run_steps(2);
        h.render().unwrap().save(dir.join("terrain-layers-drag.png")).unwrap();
        h.drop_at(to);
        h.run_steps(2);
        h.get_by_label("Replace minecraft:orange_terracotta").click();
        h.run_steps(3);
        h.render().unwrap().save(dir.join("terrain-layers-replace.png")).unwrap();
    }

    /// The settings of Jack's own blob terrains, from his map's registry
    /// (`MASSIF_JACK_REGISTRY`, written by massif-anvil's jack_import test)
    /// rendered into MASSIF_SNAPSHOT_DIR.
    #[test]
    fn jacks_terrains_render() {
        let (Some(path), Some(dir)) = (std::env::var_os("MASSIF_JACK_REGISTRY"), std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from)) else { return };
        let reg: Registry = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        type S = (TerrainWindow, Registry, BlockLibrary);
        for (t, def) in reg.terrains.iter().enumerate().filter(|(_, d)| matches!(d.strata.first().map(|s| s.mix), Some(Mix::Blobs { .. }))).take(3) {
            let window = TerrainWindow::new(&reg, t as u16);
            assert_eq!(window.mode, Mode::Blobs, "{}", def.name);
            let mut h = egui_kittest::Harness::builder().with_size(vec2(620.0, 700.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
                |ui, s: &mut S| {
                    ui.ctx().set_theme(egui::Theme::Dark);
                    crate::theme::install(ui.ctx());
                    let pal = Palette::of(ui);
                    egui::Frame::new().fill(pal.panel).inner_margin(22).show(ui, |ui| {
                        let _ = s.0.ui(ui, &s.1, &mut s.2);
                    });
                },
                (window, reg.clone(), BlockLibrary::default()),
            );
            h.run_steps(3);
            h.render().unwrap().save(dir.join(format!("jack-terrain-{}.png", def.name.replace([' ', '/'], "-")))).unwrap();
        }
    }

    /// Blobs as WorldPainter lays them: each block about its weight's share
    /// of a large area, in blobs (a block's neighbours mostly the same
    /// block), not grains.
    #[test]
    fn blobs_keep_their_shares_and_clump() {
        let blocks = vec![(massif_core::BlockId(0), 600), (massif_core::BlockId(1), 300), (massif_core::BlockId(2), 100)];
        let s = Stratum { blocks, depth: (1, 1), mix: Mix::Blobs { size: 8.0, variation: 0.0, roughness: 0.0 } };
        let at = |x: i32, z: i32| massif_core::compose::stratum_block(&s, x, 64, z, 7).0;
        let (mut counts, mut same) = ([0usize; 3], 0usize);
        const N: i32 = 500;
        for z in 0..N {
            for x in 0..N {
                let b = at(x * 3, z * 3);
                counts[b as usize] += 1;
                same += usize::from(at(x * 3 + 1, z * 3) == b);
            }
        }
        let share = counts.map(|c| c as f64 / (N * N) as f64);
        assert!((share[0] - 0.6).abs() < 0.06 && (share[1] - 0.3).abs() < 0.06 && (share[2] - 0.1).abs() < 0.04, "{share:?}");
        assert!(same as f64 / (N * N) as f64 > 0.8, "clumped: {}", same as f64 / (N * N) as f64);
    }
}
