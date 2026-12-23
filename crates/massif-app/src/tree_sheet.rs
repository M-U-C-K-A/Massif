//! Tree sheets: every species of one to three packs drawn side on, to the
//! same scale (one block a metre), in one picture, as a field guide's plate
//! of trees has them. Each species stands as a group of its sizes on a thin
//! ground line, under it the size class of each tree (see
//! [`massif_core::tree_class`]), its common name in bold and its scientific
//! name in italics; the species are sorted into sections by family when it
//! is known, else by pack, with a ten-metre scale bar at the top right.
//!
//! The trees are drawn on the processor, each block of its model and
//! textures (a mod's branches and leaf plates too, when its blocks are
//! loaded), three-quarters from the south-west without perspective, in the
//! game's light on their faces and the shadows the sun casts through the
//! leaves (see [`crate::tree_view::picture`]).

use crate::theme::RichTextExt;
use crate::share::Marks;
use egui::{RichText, Ui};
use image::{Rgba, RgbaImage};
use massif_core::objects::ObjectDef;
use massif_core::tree_class::{self, Family};
use std::collections::HashMap;

/// The background, the ground lines and the inks of a light sheet (cream,
/// as a printed plate) and of a dark one.
struct Inks {
    bg: [u8; 4],
    ground: [u8; 4],
    ink: [u8; 4],
    weak: [u8; 4],
}

const LIGHT: Inks = Inks { bg: [244, 241, 233, 255], ground: [150, 145, 135, 255], ink: [30, 30, 32, 255], weak: [112, 108, 102, 255] };
const DARK: Inks = Inks { bg: [27, 28, 34, 255], ground: [96, 99, 110, 255], ink: [238, 239, 243, 255], weak: [160, 163, 174, 255] };

/// How a sheet is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Its width in pixels.
    pub width: u32,
    /// On a dark background rather than a light one.
    pub dark: bool,
    /// Every tree of each species rather than one of each size class.
    pub all: bool,
    /// Each tree seen straight from the side, level, as a builder's
    /// elevation, rather than three-quarters from a little above.
    pub front: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { width: WIDTHS[0], dark: false, all: false, front: false }
    }
}

/// The widths a sheet can be drawn at, in pixels.
pub const WIDTHS: [u32; 3] = [2400, 4800, 9600];

/// A pack of trees to draw: its name, and its trees with the species each
/// is of (empty: from the tree's name, else the pack's).
#[derive(Clone)]
pub struct Pack {
    pub name: String,
    pub trees: Vec<(String, ObjectDef)>,
}

/// The generator's species, grown at the game's sizes, with their smaller
/// trees.
pub fn generator_pack() -> Pack {
    let trees = massif_core::species::builtin().into_iter().filter(|s| s.is_grown()).flat_map(|s| s.trees_and_sizes(1).into_iter().map(move |d| (s.name.clone(), d))).collect();
    Pack { name: tr!("Grown species").to_owned(), trees }
}

/// The heights a species is grown at on a sheet of a mod's trees: one tree
/// of each size class from S to XXL.
#[cfg(test)]
const SIZES: [f32; 5] = [3.8, 7.5, 12.0, 18.0, 25.0];

/// The generator's species in Conquest Reforged's blocks (`set`, the
/// Conquest Trees block set), each grown at every size class from S to XXL.
#[cfg(test)]
pub fn conquest_pack(set: &massif_core::blockset::BlockSet) -> Pack {
    let trees = massif_core::species::conquest(set)
        .into_iter()
        .flat_map(|s| {
            let full = s.recipe.clone().grown().map_or(1.0, |p| p.height);
            SIZES
                .iter()
                .enumerate()
                .map(move |(k, h)| {
                    // (Of a few seeds, the first whose tree is of the class
                    // asked for.)
                    let grow = |seed: u64| s.grow(&massif_core::species::Origin { species: s.id.clone(), variant: k as u16, scale: h / full, shrink: 1.0, seed });
                    let tree = (0..8u64).map(|n| grow(11 + k as u64 + 100 * n)).find(|d| tree_class::class(d) == k as u8 + 1).unwrap_or_else(|| grow(11 + k as u64));
                    (s.name.clone(), tree)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    Pack { name: "Conquest".to_owned(), trees }
}

/// A tree's name when it is the size it is drawn as on a sheet: a class's
/// letters (XS to 4XL…), with " multi" after them for a tree of several
/// stems.
fn size_label(name: &str) -> Option<&str> {
    let class = name.strip_suffix(" multi").unwrap_or(name);
    let letters = class.trim_start_matches(|c: char| c.is_ascii_digit());
    (["XS", "S", "M", "L"].contains(&letters) || (letters.ends_with('L') && letters.trim_end_matches('L').chars().all(|c| c == 'X') && letters.len() >= 2)).then_some(name)
}

/// British Columbia's trees laid by hand in the game's logs and leaves, at
/// the sizes each species grows at; `only`, when not empty, the ids of the species
/// to draw.
#[cfg(test)]
pub fn bc_pack(only: &[&str]) -> Pack {
    Pack { name: "British Columbia".to_owned(), trees: massif_core::species::british_columbia_trees(only, 0) }
}

/// The tree pack's sixteen kinds.
pub fn tree_pack() -> Pack {
    let trees = massif_core::treepack::TreeKind::ALL.iter().flat_map(|&k| k.trees_and_sizes().into_iter().map(move |d| (k.name().to_owned(), d))).collect();
    Pack { name: tr!("Tree pack").to_owned(), trees }
}

/// An object layer of the map, as a pack: its trees' species from their
/// names (`oak_large_2` is an Oak), else the layer's.
pub fn layer_pack(reg: &massif_core::registry::Registry, layer: &massif_core::objects::ObjectLayerDef) -> Pack {
    let trees = layer.objects.iter().filter_map(|o| reg.objects.get(o.0 as usize)).map(|d| (String::new(), d.clone())).collect();
    Pack { name: layer.name.clone(), trees }
}

/// One species on the sheet.
pub struct Entry {
    pub name: String,
    pub latin: Option<&'static str>,
    pub family: Family,
    pub pack: usize,
    /// One tree of each of its size classes (or all its trees), the
    /// smallest first.
    pub trees: Vec<(u8, ObjectDef)>,
    /// How many trees of it the packs have.
    pub count: usize,
}

/// The species of `packs`, each with one tree of each of its size classes
/// (all its trees with `all`), in the packs' order.
pub fn entries(packs: &[Pack], all: bool) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut at: HashMap<(usize, String), usize> = HashMap::new();
    for (p, pack) in packs.iter().enumerate() {
        for (species, def) in &pack.trees {
            let mut name = if species.is_empty() { tree_class::species_name(&def.name) } else { species.clone() };
            if name.is_empty() {
                name = pack.name.clone();
            }
            let k = *at.entry((p, name.clone())).or_insert_with(|| {
                let latin = tree_class::latin(&name);
                out.push(Entry { latin: latin.map(|l| l.0), family: latin.map_or_else(|| tree_class::family(&name, def), |l| l.1), name: name.clone(), pack: p, trees: Vec::new(), count: 0 });
                out.len() - 1
            });
            let class = tree_class::class(def);
            let e = &mut out[k];
            e.count += 1;
            if all || !e.trees.iter().any(|(c, _)| *c == class) {
                e.trees.push((class, def.clone()));
            }
        }
    }
    out.retain(|e| !e.trees.is_empty());
    for e in &mut out {
        // (Trees named by their size, as "S multi", after the others.)
        e.trees.sort_by_key(|(c, d)| (size_label(&d.name).is_some_and(|l| l.ends_with(" multi")), *c, d.size[1]));
    }
    out
}

/// A tree drawn for the sheet, and the row of the ground under its foot.
struct Sprite {
    img: RgbaImage,
    foot: f32,
}

fn sprite(def: &ObjectDef, cat: Option<&massif_assets::Catalogue>, ppb: f32, front: bool) -> Sprite {
    let (img, foot) = crate::tree_view::picture(def, cat, ppb, front);
    Sprite { img, foot }
}

/// The section a species goes in: its family when the packs' trees tell
/// any, else its pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Family(Family),
    Pack(usize),
}

fn family_title(f: Family) -> &'static str {
    match f {
        Family::Conifer => tr!("Conifers"),
        Family::Broadleaf => tr!("Deciduous and broadleaf"),
        Family::Palm => tr!("Palms"),
        Family::Other => tr!("Other trees"),
    }
}

/// The sheet of `packs`, `width` pixels wide; `cat`, the game's and the
/// mods' blocks, gives the trees their textures (without it, their
/// colours).
pub fn render(packs: &[Pack], cat: Option<&massif_assets::Catalogue>, options: Options) -> RgbaImage {
    let Options { width, dark, all, front } = options;
    let inks = if dark { &DARK } else { &LIGHT };
    let entries = entries(packs, all);
    let s = width as f32 / 2400.0;
    let margin = 80.0 * s;
    let room = width as f32 - 2.0 * margin;
    // The tallest tree is at most 640 pixels tall, a block at most 16 on
    // a sheet 2400 wide.
    let tallest = entries.iter().flat_map(|e| e.trees.iter().map(|(_, d)| tree_class::measure(d).0)).fold(1.0f32, f32::max);
    // (Seen three-quarters, a tree stands a little shorter than it is.)
    let ppb = (14.0 * s).min(600.0 * s / tallest).round().max(1.0);
    let sprites: Vec<Vec<Sprite>> = entries.iter().map(|e| e.trees.iter().map(|(_, d)| sprite(d, cat, ppb, front)).collect()).collect();
    let known = entries.iter().any(|e| tree_class::latin(&e.name).is_some() || e.family != Family::Other);
    let section = |e: &Entry| if known { Section::Family(e.family) } else { Section::Pack(e.pack) };
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&k| (section(&entries[k]), entries[k].pack, k));

    // Sizes of the text.
    let (title_px, sub_px, head_px, name_px, latin_px, class_px) = (54.0 * s, 22.0 * s, 26.0 * s, 20.0 * s, 17.0 * s, 15.0 * s);
    let gap = (ppb * 1.5).max(10.0 * s);
    let group_gap = 64.0 * s;
    // (What a tree's foot shows under its ground line, seen from above.)
    let deep = sprites.iter().flatten().map(|sp| sp.img.height() as f32 - sp.foot).fold(0.0, f32::max);
    let below = deep + 14.0 * s + class_px + 12.0 * s + name_px + 8.0 * s + latin_px + 10.0 * s;

    // Lay the groups out in rows, each section on rows of its own.
    struct Placed {
        k: usize,
        x: f32,
        width: f32,
    }
    struct Row {
        head: Option<String>,
        groups: Vec<Placed>,
        height: f32,
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut current: Option<Section> = None;
    for &k in &order {
        let e = &entries[k];
        let trees: f32 = sprites[k].iter().map(|sp| sp.img.width() as f32).sum::<f32>() + gap * (sprites[k].len().saturating_sub(1)) as f32;
        let label = Marks::measure(crate::i18n::tr_name(&e.name), name_px, 650.0).max(e.latin.map_or(0.0, |l| Marks::measure(l, latin_px, 400.0)));
        let width = trees.max(label).min(room);
        let tall = sprites[k].iter().map(|sp| sp.foot).fold(0.0, f32::max);
        let sec = section(e);
        let new_row = current != Some(sec) || rows.last().is_none_or(|r| r.groups.last().is_some_and(|g| g.x + g.width + group_gap + width > room));
        if new_row {
            let head = (current != Some(sec)).then(|| match sec {
                Section::Family(f) => family_title(f).to_owned(),
                Section::Pack(p) => packs[p].name.clone(),
            });
            rows.push(Row { head, groups: Vec::new(), height: 0.0 });
            current = Some(sec);
        }
        let row = rows.last_mut().expect("a row");
        let x = row.groups.last().map_or(0.0, |g| g.x + g.width + group_gap);
        row.groups.push(Placed { k, x, width });
        row.height = row.height.max(tall);
    }
    let header = margin + title_px + 18.0 * s + sub_px + 56.0 * s;
    let head_h = head_px + 30.0 * s;
    let row_gap = 44.0 * s;
    let height = header + rows.iter().map(|r| if r.head.is_some() { head_h + 16.0 * s } else { 0.0 } + r.height + below + row_gap).sum::<f32>() + margin;
    let height = (height.ceil() as u32).clamp(1, u16::MAX as u32);
    let mut img = RgbaImage::from_pixel(width, height, Rgba(inks.bg));

    // The trees first, then the marks over them.
    let mut lines: Vec<[f32; 4]> = Vec::new();
    // (Text, where, size, weight, colour, in italics.)
    type Text = (String, [f32; 2], f32, f32, [u8; 4], bool);
    let mut texts: Vec<Text> = Vec::new();
    let mut y = header;
    for row in &rows {
        if let Some(head) = &row.head {
            y += 16.0 * s;
            texts.push((head.clone(), [margin, y + head_px], head_px, 600.0, inks.ink, false));
            lines.push([margin, y + head_px + 14.0 * s, width as f32 - margin, y + head_px + 15.0 * s]);
            y += head_h;
        }
        let ground = y + row.height;
        for g in &row.groups {
            let e = &entries[g.k];
            let trees: f32 = sprites[g.k].iter().map(|sp| sp.img.width() as f32).sum::<f32>() + gap * (sprites[g.k].len().saturating_sub(1)) as f32;
            let mut x = margin + g.x + (g.width - trees).max(0.0) / 2.0;
            for ((class, def), sp) in e.trees.iter().zip(&sprites[g.k]) {
                let (w, h) = sp.img.dimensions();
                let _ = h;
                image::imageops::overlay(&mut img, &sp.img, x.round() as i64, (ground - sp.foot).round() as i64);
                let label = size_label(&def.name).map_or_else(|| tree_class::label(*class), str::to_owned);
                let lw = Marks::measure(&label, class_px, 500.0);
                texts.push((label, [x + w as f32 / 2.0 - lw / 2.0, ground + deep + 14.0 * s + class_px], class_px, 500.0, inks.weak, false));
                x += w as f32 + gap;
            }
            lines.push([margin + g.x, ground, margin + g.x + g.width, ground + (1.5 * s).max(1.0)]);
            let name_y = ground + deep + 14.0 * s + class_px + 12.0 * s + name_px;
            texts.push((crate::i18n::tr_name(&e.name).to_string(), [margin + g.x, name_y], name_px, 650.0, inks.ink, false));
            if let Some(latin) = e.latin {
                texts.push((latin.to_owned(), [margin + g.x, name_y + 8.0 * s + latin_px], latin_px, 400.0, inks.weak, true));
            }
        }
        y = ground + below + row_gap;
    }

    let mut marks = Marks::new(&img);
    let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
    marks.text(&names.join(" · "), [margin, margin + title_px * 0.8], title_px, 700.0, inks.ink);
    let designs: usize = entries.iter().map(|e| e.trees.len()).sum();
    let read: usize = entries.iter().map(|e| e.count).sum();
    let species = trn!("{n} species", "{n} species", n = entries.len());
    let shown = if designs < read { tr!("{n} designs of {m}, one of each size class", n = designs, m = read) } else { trn!("{n} design", "{n} designs", n = designs) };
    let sub = format!("{species}, {shown} | {}", tr!("all to the same scale, 1 block = 1 m"));
    marks.text(&sub, [margin, margin + title_px * 0.8 + 18.0 * s + sub_px], sub_px, 450.0, inks.weak);
    // Ten metres, at the top right.
    let bar = 10.0 * ppb;
    let (bx, by) = (width as f32 - margin - bar, margin + 10.0 * s);
    let t = (5.0 * s).max(2.0);
    marks.rect([bx, by, bx + bar, by + t], [inks.ink[0], inks.ink[1], inks.ink[2], 70], t / 2.0);
    marks.rect([bx, by, bx + bar / 2.0, by + t], inks.ink, t / 2.0);
    for x in [bx, bx + bar / 2.0, bx + bar - t] {
        marks.rect([x, by - 4.0 * s, x + t, by + t + 4.0 * s], inks.ink, 0.0);
    }
    let label = tr!("10 m");
    let lw = Marks::measure(label, 17.0 * s, 550.0);
    marks.text(label, [bx + bar - lw, by + t + 28.0 * s], 17.0 * s, 550.0, inks.ink);
    for r in lines {
        marks.rect(r, inks.ground, 0.0);
    }
    for (text, at, px, weight, c, italic) in texts {
        if italic {
            marks.italic(&text, at, px, weight, c);
        } else {
            marks.text(&text, at, px, weight, c);
        }
    }
    marks.finish(&mut img);
    img
}

// ------------------------------------------------------------ the dialog --

/// The most packs one sheet draws.
pub const MOST: usize = 3;

/// The dialog: the packs to draw (the generator's species, the tree pack
/// and the map's object layers), at most [`MOST`] of them, and the width.
pub struct SheetForm {
    packs: Vec<(Pack, bool)>,
    pub width: usize,
    pub dark: bool,
    pub all: bool,
    pub said: Option<String>,
}

/// What the dialog wants done.
pub enum Choice {
    Keep,
    Close,
    /// Draw these packs so.
    Export(Vec<Pack>, Options),
}

impl SheetForm {
    pub fn new(reg: &massif_core::registry::Registry) -> Self {
        let mut packs = vec![(generator_pack(), true), (tree_pack(), false)];
        for layer in &reg.object_layers {
            if !layer.objects.is_empty() {
                packs.push((layer_pack(reg, layer), false));
            }
        }
        SheetForm { packs, width: 0, dark: false, all: false, said: None }
    }

    pub fn ui(&mut self, ui: &mut Ui) -> Choice {
        let pal = crate::theme::Palette::of(ui);
        let mut choice = Choice::Keep;
        ui.set_width(460.0);
        ui.label(RichText::new(tr!("Export tree sheet")).size(16.0).bold());
        ui.add(egui::Label::new(RichText::new(tr!("The species of up to three packs side by side, each in its sizes, to the same scale: a picture to compare them or show them off.")).size(12.0).color(pal.weak)).wrap());
        ui.add_space(10.0);
        let ticked = self.packs.iter().filter(|p| p.1).count();
        crate::widgets::well(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("tree sheet packs").max_height(260.0).show(ui, |ui| {
                for (pack, on) in &mut self.packs {
                    let species = entries(std::slice::from_ref(pack), false).len();
                    let text = format!("{} · {}", crate::i18n::tr_name(&pack.name), trn!("{n} species", "{n} species", n = species));
                    ui.add_enabled_ui(*on || ticked < MOST, |ui| crate::widgets::checkbox(ui, on, text));
                }
            });
        });
        ui.add_space(8.0);
        crate::widgets::well(ui, |ui| {
            crate::widgets::row(ui, tr!("Width"), |ui| {
                let labels: Vec<String> = WIDTHS.iter().map(|w| format!("{w} px")).collect();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let on: Vec<bool> = (0..WIDTHS.len()).map(|k| k == self.width).collect();
                if let Some(k) = crate::widgets::button_group(ui, "tree sheet width", &labels, &on) {
                    self.width = k;
                }
            });
            crate::widgets::row(ui, tr!("Background"), |ui| {
                if let Some(k) = crate::widgets::button_group(ui, "tree sheet background", &[tr!("Light"), tr!("Dark")], &[!self.dark, self.dark]) {
                    self.dark = k == 1;
                }
            });
            crate::widgets::row(ui, tr!("Trees"), |ui| {
                if let Some(k) = crate::widgets::button_group(ui, "tree sheet trees", &[tr!("One per size class"), tr!("All")], &[!self.all, self.all]) {
                    self.all = k == 1;
                }
            });
        });
        if let Some(said) = &self.said {
            ui.add_space(6.0);
            ui.label(RichText::new(said).size(11.5).color(pal.weak));
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(ticked > 0, crate::theme::primary_button(ui, tr!("Export…"))).clicked() {
                choice = Choice::Export(self.packs.iter().filter(|p| p.1).map(|p| p.0.clone()).collect(), Options { width: WIDTHS[self.width.min(WIDTHS.len() - 1)], dark: self.dark, all: self.all, front: false });
            }
            if ui.button(tr!("Close")).clicked() {
                choice = Choice::Close;
            }
        });
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_are_grouped_with_one_tree_a_class() {
        let es = entries(&[tree_pack()], false);
        assert_eq!(es.len(), 16);
        for e in &es {
            let mut classes: Vec<u8> = e.trees.iter().map(|t| t.0).collect();
            classes.dedup();
            assert_eq!(classes.len(), e.trees.len(), "{}", e.name);
        }
        assert!(es.iter().any(|e| e.family == Family::Conifer));
    }

    /// Draws the sheets of the built-in species (and of a pack of
    /// schematics, `MASSIF_SHEET_SCHEMS`, a folder of them) into
    /// `MASSIF_SHEET_DIR`.
    #[test]
    fn tree_sheets() {
        let Some(dir) = std::env::var_os("MASSIF_SHEET_DIR").map(std::path::PathBuf::from) else { return };
        // The game's blocks, with Conquest Reforged's when MASSIF_CONQUEST_JAR names its jar.
        let cat = crate::gradient_ui::shots::catalogues().map(|(vanilla, modded)| modded.unwrap_or(vanilla));
        let options = Options { width: std::env::var("MASSIF_SHEET_WIDTH").ok().and_then(|w| w.parse().ok()).unwrap_or(WIDTHS[0]), dark: std::env::var_os("MASSIF_SHEET_DARK").is_some(), all: false, front: std::env::var_os("MASSIF_SHEET_FRONT").is_some() };
        // (MASSIF_SHEET_BC: British Columbia's trees laid by hand, all of
        // them, or the species MASSIF_SHEET_ONLY lists by id.)
        if std::env::var_os("MASSIF_SHEET_BC").is_some() {
            let only = std::env::var("MASSIF_SHEET_ONLY").unwrap_or_default();
            let only: Vec<&str> = only.split(',').filter(|s| !s.is_empty()).collect();
            let t = std::time::Instant::now();
            let packs = [bc_pack(&only)];
            // (The pixels a block is drawn at, as `render` reckons them.)
            let tallest = entries(&packs, true).iter().flat_map(|e| e.trees.iter().map(|(_, d)| tree_class::measure(d).0)).fold(1.0f32, f32::max);
            let s = options.width as f32 / 2400.0;
            eprintln!("bc: {} px a block", (14.0 * s).min(600.0 * s / tallest).round().max(1.0));
            let img = render(&packs, cat.as_ref(), Options { all: true, ..options });
            eprintln!("bc: {}×{} in {:.2?}", img.width(), img.height(), t.elapsed());
            img.save(dir.join(std::env::var("MASSIF_SHEET_NAME").unwrap_or_else(|_| "tree-sheet-bc".into()) + ".png")).unwrap();
            return;
        }
        // (MASSIF_SHEET_CONQUEST: the generator's Conquest species alone.)
        // (With MASSIF_SHEET_SCHEMS, beside the schematics of that folder.)
        if std::env::var_os("MASSIF_SHEET_CONQUEST").is_some() {
            let set: massif_core::blockset::BlockSet = serde_json::from_str(include_str!("../assets/workshop/conquest_trees.json")).unwrap();
            let mut packs = vec![conquest_pack(&set)];
            if let Some(schems) = std::env::var_os("MASSIF_SHEET_SCHEMS").map(std::path::PathBuf::from) {
                let mut files: Vec<_> = std::fs::read_dir(&schems).unwrap().flatten().map(|f| f.path()).collect();
                files.sort();
                let trees = files.iter().filter_map(|f| massif_objects::read(f).ok()).map(|i| (String::new(), i.object)).collect();
                packs.push(Pack { name: "Schematics".to_owned(), trees });
            }
            let t = std::time::Instant::now();
            let img = render(&packs, cat.as_ref(), options);
            eprintln!("conquest: {}×{} in {:.2?}", img.width(), img.height(), t.elapsed());
            img.save(dir.join("tree-sheet-conquest.png")).unwrap();
            return;
        }
        let t = std::time::Instant::now();
        let img = render(&[generator_pack(), tree_pack()], cat.as_ref(), options);
        eprintln!("built-in: {}×{} in {:.2?}", img.width(), img.height(), t.elapsed());
        img.save(dir.join("tree-sheet-builtin.png")).unwrap();
        if let Some(schems) = std::env::var_os("MASSIF_SHEET_SCHEMS").map(std::path::PathBuf::from) {
            let mut trees = Vec::new();
            let mut dirs = vec![schems.clone()];
            while let Some(dir) = dirs.pop() {
                let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).collect();
                files.sort();
                for f in files {
                    if f.is_dir() {
                        dirs.push(f);
                    } else if let Ok(d) = massif_objects::read(&f).map(|i| i.object) {
                        trees.push((String::new(), d));
                    }
                }
            }
            let name = std::env::var("MASSIF_SHEET_NAME").ok().or_else(|| schems.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
            let t = std::time::Instant::now();
            let img = render(&[Pack { name, trees }], cat.as_ref(), options);
            eprintln!("pack: {}×{} in {:.2?}", img.width(), img.height(), t.elapsed());
            img.save(dir.join("tree-sheet-pack.png")).unwrap();
        }
    }
}
