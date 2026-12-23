//! The Workshop's cards: a picture of what the package does, 16:9, over its
//! kind, name, author, facts and action, the same on every card (see
//! `docs/workshop-design.md`).
//!
//! The picture is the one the index names for the package (`card.picture`,
//! rendered by Massif's Render side for the official ones), with the two
//! colours it is on until it is read. A package without one has its own
//! drawn by Massif from what it holds (see `cover_render`): its brushes on a
//! piece of land, a grove of its trees, its building on its ground, its map
//! seen from above, its grounds side by side; a node graph shows its
//! creator's picture, an extension its first lines. All is read and drawn on
//! threads and kept: in memory for the window, in the packages folder's
//! `covers/` for the next start.
//!
//! Hovered, a card shows the package's own first picture in a popover beside
//! it (a brush pack's brushes, three a row), read as soon as the card shows
//! and kept in `covers/` too, so that it is there when the card is hovered.

use crate::theme::{self, Palette, WGHT};
use egui::epaint::Mesh;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, ColorImage, FontFamily, FontId, Pos2, Rect, Shape, Stroke, TextureHandle, Ui, pos2, vec2};
use massif_packages::index::CardNode;
use massif_core::package::Kind;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The widest a card's picture is kept in memory.
const CARD_WIDTH: u32 = 720;
/// The most of a package's archive read for its cover, when it is not
/// installed.
const MAX_ARCHIVE: u64 = 64 << 20;
/// Bumped when what is kept in `covers/` changes.
const CACHE_FORMAT: u32 = 12;

// ------------------------------------------------------------------ kinds

/// The kind's colour: one per kind, the card's only colour.
pub fn accent(kind: Kind) -> Color32 {
    match kind {
        Kind::Map => Color32::from_rgb(0x58, 0xB3, 0x9A),
        Kind::BrushPack => Color32::from_rgb(0xF0, 0x8A, 0x3C),
        Kind::TreePack => Color32::from_rgb(0x5F, 0xB8, 0x78),
        Kind::MaterialPack => Color32::from_rgb(0xB0, 0x7A, 0x55),
        Kind::GraphTemplate => Color32::from_rgb(0x8B, 0x7C, 0xF6),
        Kind::Structure => Color32::from_rgb(0x8F, 0xA3, 0xB8),
        Kind::VillagePack => Color32::from_rgb(0xD9, 0xA4, 0x41),
        Kind::ArchitecturePack => Color32::from_rgb(0xC9, 0xB4, 0x8A),
        Kind::Preset => Color32::from_rgb(0x4F, 0xB3, 0xB0),
        Kind::Shader => Color32::from_rgb(0xE0, 0x7A, 0xB8),
        Kind::Extension => Color32::from_rgb(0x5B, 0x9B, 0xE8),
    }
}

/// The kind as the cover names it, above the title.
pub fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Map => tn!("Map"),
        Kind::BrushPack => tn!("Brushes"),
        Kind::TreePack => tn!("Trees"),
        Kind::MaterialPack => tn!("Materials"),
        Kind::GraphTemplate => tn!("Node graph"),
        Kind::Structure => tn!("Structures"),
        Kind::VillagePack => tn!("Village pack"),
        Kind::ArchitecturePack => tn!("Architecture"),
        Kind::Preset => tn!("Preset"),
        Kind::Shader => tn!("Shader"),
        Kind::Extension => tn!("Extension"),
    }
}

/// A fact every package of the kind shares, when the creator gave none.
fn kind_fact(kind: Kind) -> &'static str {
    match kind {
        Kind::Map => tn!("Ready to export"),
        Kind::BrushPack => tn!("Sculpt + paint"),
        Kind::TreePack => tn!("Object layers"),
        Kind::MaterialPack => tn!("Terrains"),
        Kind::GraphTemplate => tn!("Terrain graph"),
        Kind::Structure => tn!("Schematics"),
        Kind::VillagePack => tn!("Villages"),
        Kind::ArchitecturePack => tn!("Buildings"),
        Kind::Preset => tn!("Settings"),
        Kind::Shader => tn!("Render"),
        Kind::Extension => tn!("Luau"),
    }
}

/// A licence as a chip says it: `CC0`, `CC BY-SA`, `MIT`.
pub fn short_licence(licence: &str) -> String {
    let l = licence.trim();
    if l == "CC0-1.0" {
        return "CC0".into();
    }
    if let Some(rest) = l.strip_prefix("CC-") {
        let parts: Vec<&str> = rest.split('-').filter(|p| !p.contains('.')).collect();
        return format!("CC {}", parts.join("-"));
    }
    l.split('-').next().unwrap_or(l).to_owned()
}

/// A version range as a chip says it: `>=1.20.0` → `1.20+`.
pub fn short_range(range: &str) -> String {
    let first = range.split(' ').next().unwrap_or(range).trim_start_matches(['>', '=', '^', '~']);
    let v = first.strip_suffix(".0").unwrap_or(first);
    if range.starts_with(">=") || range.starts_with('^') { format!("{v}+") } else { v.to_owned() }
}

// --------------------------------------------------------------- the data

/// What a cover says, from the manifest or the index.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// `id@version`: what its drawing is kept under.
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub creator: String,
    /// The creator's facts (none: Massif finds its own, see [`facts`]).
    pub facts: Vec<String>,
    /// Facts Massif adds when the creator gave none: the game version, the
    /// licence.
    pub extra: Vec<String>,
    /// The tree shown, a tree pack's (or its name and tags, to tell a
    /// conifer from a broadleaf).
    pub hint: String,
    /// What the card's popover says under the package's name: its
    /// summary, then the version, when it came out, its rating.
    pub blurb: String,
    pub about: Vec<String>,
    pub art: Source,
}

/// Where the drawing's data is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Source {
    /// The installed package's folder.
    pub dir: Option<PathBuf>,
    /// The file of the folder the creator picked (`cover.show`).
    pub show: Option<String>,
    /// The file the index names (`cover.art`), resolved.
    pub url: Option<String>,
    /// The card's picture the index names, resolved, and the two colours,
    /// its top's and its foot's, a card has until it is read.
    pub made: Option<String>,
    pub tint: Option<[Color32; 2]>,
    /// The nodes the index names, drawn over a graph's picture.
    pub nodes: Vec<CardNode>,
    /// The package's icon, resolved: a brush pack's brush when nothing else.
    pub icon: Option<String>,
    /// The package's archive, resolved, its size and its SHA-256 as the
    /// index says: read for a cover when the package is not installed.
    pub archive: Option<String>,
    pub archive_size: u64,
    pub archive_sha256: String,
    /// The package's first picture, resolved, shown when its card is
    /// hovered (an installed package's own `previews/` first).
    pub picture: Option<String>,
}

impl Spec {
    /// A number from the id: the same drawing each time.
    pub fn seed(&self) -> u64 {
        let id = self.key.split('@').next().unwrap_or(&self.key);
        id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
    }
}

/// The facts the chips show: the creator's, or the count found in the
/// package (or the kind's), then the game version and the licence.
pub fn facts(spec: &Spec, count: Option<&str>) -> Vec<String> {
    let creators: Vec<String> = spec.facts.iter().map(|f| f.trim().to_owned()).filter(|f| !f.is_empty()).take(3).collect();
    if !creators.is_empty() {
        return creators;
    }
    let mut out = vec![count.map_or_else(|| crate::i18n::tr_name(kind_fact(spec.kind)).to_owned(), str::to_owned)];
    out.extend(spec.extra.iter().filter(|e| !e.is_empty()).cloned());
    out.truncate(3);
    out
}

/// What the thread read for a drawing.
#[derive(Default)]
pub struct Prepared {
    /// The card's picture.
    pub image: Option<ColorImage>,
    /// An extension's first lines.
    pub lines: Vec<String>,
    /// What the package holds, counted: `6 brushes`.
    pub count: Option<String>,
    /// Some of its graph's nodes, when the index names none.
    pub nodes: Vec<CardNode>,
}

enum State {
    Loading(Receiver<Prepared>),
    Ready(Ready),
}

/// A drawing's data, ready to draw.
pub struct Ready {
    pub texture: Option<TextureHandle>,
    pub lines: Vec<String>,
    pub count: Option<String>,
    nodes: Vec<CardNode>,
    /// When it was read: the picture comes in over the card's colours.
    since: f64,
}

/// The covers' drawings, read once each.
#[derive(Default)]
pub struct Covers {
    /// Where the drawings are kept between starts (`<packages>/covers`).
    pub dir: Option<PathBuf>,
    states: HashMap<String, State>,
    pictures: HashMap<String, Picture>,
}

/// A package's first picture, read the first time its card shows.
enum Picture {
    Loading(Receiver<Option<ColorImage>>),
    Ready(Option<TextureHandle>),
}

impl Covers {
    /// The drawing's data for `spec`, read on a thread the first time.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn get(&mut self, ctx: &egui::Context, spec: &Spec) -> Option<&Ready> {
        get(&mut self.states, self.dir.clone(), ctx, spec)
    }

    /// The drawing's data, and the package's first picture when `hovered`
    /// (read as soon as the card shows, so that it is ready when hovered).
    /// None for a card with a picture made for it: that one says it all, but
    /// for a brush pack's brushes.
    pub fn get_hovered(&mut self, ctx: &egui::Context, spec: &Spec, hovered: bool) -> (Option<&Ready>, Option<&TextureHandle>) {
        if spec.art.made.is_some() && spec.kind != Kind::BrushPack {
            return (get(&mut self.states, self.dir.clone(), ctx, spec), None);
        }
        if !self.pictures.contains_key(&spec.key) {
            let (tx, rx) = channel();
            let (one, ctx2, dir) = (spec.clone(), ctx.clone(), self.dir.clone());
            std::thread::spawn(move || {
                let _ = tx.send(picture(&one, dir.as_deref()));
                ctx2.request_repaint();
            });
            self.pictures.insert(spec.key.clone(), Picture::Loading(rx));
        }
        if let Some(state) = self.pictures.get_mut(&spec.key)
            && let Picture::Loading(rx) = state
        {
            match rx.try_recv() {
                Ok(img) => *state = Picture::Ready(img.map(|i| ctx.load_texture(format!("picture {}", spec.key), i, egui::TextureOptions::LINEAR))),
                Err(TryRecvError::Disconnected) => *state = Picture::Ready(None),
                Err(TryRecvError::Empty) => {}
            }
        }
        let picture = match self.pictures.get(&spec.key) {
            Some(Picture::Ready(t)) if hovered => t.as_ref(),
            _ => None,
        };
        (get(&mut self.states, self.dir.clone(), ctx, spec), picture)
    }

    /// The popover's picture of the package `id`, once read: its size.
    #[cfg(test)]
    pub fn picture_size(&self, id: &str) -> Option<[usize; 2]> {
        self.pictures.iter().find(|(k, _)| k.split('@').next() == Some(id)).and_then(|(_, p)| match p {
            Picture::Ready(Some(t)) => Some(t.size()),
            _ => None,
        })
    }

    /// How many cards wait for their picture.
    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        self.states.values().filter(|s| matches!(s, State::Loading(_))).count()
    }

    /// Whether a card has asked for its picture yet.
    #[cfg(test)]
    pub fn asked(&self) -> bool {
        !self.states.is_empty()
    }

    /// Forget the drawings of `id` (installed or removed: read again).
    pub fn forget(&mut self, id: &str) {
        self.states.retain(|k, _| k.split('@').next() != Some(id));
        self.pictures.retain(|k, _| k.split('@').next() != Some(id));
    }
}

fn get<'a>(states: &'a mut HashMap<String, State>, cache: Option<PathBuf>, ctx: &egui::Context, spec: &Spec) -> Option<&'a Ready> {
    let state = states.entry(spec.key.clone()).or_insert_with(|| {
        let (tx, rx) = channel();
        let (spec, dir, ctx) = (spec.clone(), cache, ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(prepare(&spec, dir.as_deref()));
            ctx.request_repaint();
        });
        State::Loading(rx)
    });
    if let State::Loading(rx) = state {
        match rx.try_recv() {
            Ok(p) => *state = State::Ready(ready(ctx, spec, p)),
            Err(TryRecvError::Disconnected) => *state = State::Ready(ready(ctx, spec, Prepared::default())),
            Err(TryRecvError::Empty) => {}
        }
    }
    match state {
        State::Ready(r) => Some(r),
        State::Loading(_) => None,
    }
}

/// The widest a popover's picture is kept: twice the popover's width.
const PICTURE_WIDTH: u32 = 800;
/// The most brushes a brush pack's popover shows, and how many a row.
pub const POPOVER_BRUSHES: usize = 6;
pub const BRUSHES_A_ROW: usize = 3;

/// The popover's picture, at most [`PICTURE_WIDTH`] pixels wide: a brush
/// pack's brushes, three a row; else an installed package's own first
/// picture, else the index's. Kept in `cache` (`covers/`) when read from
/// the network, so that the next start shows it at once.
fn picture(spec: &Spec, cache: Option<&Path>) -> Option<ColorImage> {
    let kept = cache.map(|c| c.join("pictures").join(cache_file(Path::new(""), spec)));
    let own = spec.art.dir.as_ref().and_then(|d| first_file(&d.join("previews"), &["png", "jpg", "jpeg"])).and_then(|f| image::open(f).ok());
    let img = match kept.as_ref().filter(|_| spec.art.dir.is_none()).and_then(|f| image::open(f).ok()) {
        Some(img) => img,
        None => {
            let grid = (spec.kind == Kind::BrushPack).then(|| brush_grid(&popover_brushes(spec))).flatten();
            let img = grid.or(own).or_else(|| spec.art.picture.as_deref().and_then(crate::workshop::fetch_picture).and_then(|b| image::load_from_memory(&b).ok()))?;
            // A tree pack's sheet on a plain ground: the ground made clear,
            // the popover's own colour behind it in either theme.
            let img = if spec.kind == Kind::TreePack { clear_ground(img) } else { img };
            let img = if img.width() > PICTURE_WIDTH { img.resize(PICTURE_WIDTH, PICTURE_WIDTH, image::imageops::FilterType::Triangle) } else { img };
            if let Some(f) = kept.as_ref().filter(|_| spec.art.dir.is_none()) {
                let _ = std::fs::create_dir_all(f.parent().expect("a folder"));
                let _ = img.save(f);
            }
            img
        }
    };
    let rgba = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// `img` with its black sky made a sky: a relief pictured on black (the
/// Generator Viewer's) shows as land in daylight. The black joined to the
/// top edge, as long as nearly all of that edge is black; a picture with a
/// sky of its own is left as it is.
fn light_sky(img: image::DynamicImage) -> image::DynamicImage {
    const BLACK: u8 = 22;
    let mut rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let black = |p: &image::Rgba<u8>| p[3] == 255 && p[0].max(p[1]).max(p[2]) <= BLACK;
    if h < 2 || (0..w).filter(|&x| black(rgba.get_pixel(x, 0))).count() * 10 < w as usize * 9 {
        return image::DynamicImage::ImageRgba8(rgba);
    }
    let mut stack: Vec<(u32, u32)> = (0..w).map(|x| (x, 0)).collect();
    while let Some((x, y)) = stack.pop() {
        if !black(rgba.get_pixel(x, y)) {
            continue;
        }
        let t = (y as f32 / h as f32 * 1.6).min(1.0);
        let c = |a: f32, b: f32| (a + (b - a) * t) as u8;
        // (Never black again: a pixel is done once.)
        rgba.put_pixel(x, y, image::Rgba([c(112.0, 214.0), c(156.0, 220.0), c(204.0, 222.0), 255]));
        if x > 0 { stack.push((x - 1, y)); }
        if y > 0 { stack.push((x, y - 1)); }
        if x + 1 < w { stack.push((x + 1, y)); }
        if y + 1 < h { stack.push((x, y + 1)); }
    }
    image::DynamicImage::ImageRgba8(rgba)
}

/// `img` with its plain ground made clear: the pixels joined to its edges
/// that are of the corners' colour (within a few levels).
fn clear_ground(img: image::DynamicImage) -> image::DynamicImage {
    let mut rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w < 2 || h < 2 {
        return image::DynamicImage::ImageRgba8(rgba);
    }
    let ground = *rgba.get_pixel(0, 0);
    if [rgba.get_pixel(w - 1, 0), rgba.get_pixel(0, h - 1), rgba.get_pixel(w - 1, h - 1)].iter().any(|p| near(p, &ground) > 24) {
        return image::DynamicImage::ImageRgba8(rgba);
    }
    let mut seen = vec![false; (w * h) as usize];
    let mut stack: Vec<(u32, u32)> = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)])).collect();
    while let Some((x, y)) = stack.pop() {
        let i = (y * w + x) as usize;
        if seen[i] || near(rgba.get_pixel(x, y), &ground) > 24 {
            continue;
        }
        seen[i] = true;
        rgba.get_pixel_mut(x, y)[3] = 0;
        if x > 0 { stack.push((x - 1, y)); }
        if y > 0 { stack.push((x, y - 1)); }
        if x + 1 < w { stack.push((x + 1, y)); }
        if y + 1 < h { stack.push((x, y + 1)); }
    }
    image::DynamicImage::ImageRgba8(rgba)
}

fn near(a: &image::Rgba<u8>, b: &image::Rgba<u8>) -> u32 {
    (0..3).map(|k| (a[k] as i32 - b[k] as i32).unsigned_abs()).max().unwrap_or(0)
}

/// The first brushes of a brush pack, at most [`POPOVER_BRUSHES`]: its
/// installed folder's, else its archive's.
fn popover_brushes(spec: &Spec) -> Vec<image::DynamicImage> {
    let exts = ["png", "jpg", "jpeg"];
    if let Some(dir) = spec.art.dir.as_deref() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("brushes")).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.iter().any(|w| x.eq_ignore_ascii_case(w)))).collect()).unwrap_or_default();
        files.sort();
        return files.iter().take(POPOVER_BRUSHES).filter_map(|f| image::open(f).ok()).collect();
    }
    let Some(a) = archive(spec) else { return Vec::new() };
    archive_files(&a, &exts).into_iter().filter(|(n, _)| n.split('/').any(|part| part == "brushes")).take(POPOVER_BRUSHES).filter_map(|(_, b)| image::load_from_memory(&b).ok()).collect()
}

/// Brushes side by side, [`BRUSHES_A_ROW`] a row: each as white on a dark
/// square, as the brushes panel shows them. None for fewer than two.
pub fn brush_grid(brushes: &[image::DynamicImage]) -> Option<image::DynamicImage> {
    if brushes.len() < 2 {
        return None;
    }
    let (tile, gap) = (256u32, 12u32);
    let cols = brushes.len().min(BRUSHES_A_ROW) as u32;
    let rows = brushes.len().div_ceil(BRUSHES_A_ROW) as u32;
    let mut out = image::RgbaImage::new(cols * tile + (cols - 1) * gap, rows * tile + (rows - 1) * gap);
    for (k, b) in brushes.iter().enumerate() {
        let (x0, y0) = ((k % BRUSHES_A_ROW) as u32 * (tile + gap), (k / BRUSHES_A_ROW) as u32 * (tile + gap));
        let b = b.resize_exact(tile - 24, tile - 24, image::imageops::FilterType::Triangle).to_luma_alpha8();
        for y in 0..tile {
            for x in 0..tile {
                let v = if (12..tile - 12).contains(&x) && (12..tile - 12).contains(&y) {
                    let p = b.get_pixel(x - 12, y - 12);
                    p[0] as f32 / 255.0 * p[1] as f32 / 255.0
                } else {
                    0.0
                };
                let g = (30.0 + v * 205.0) as u8;
                out.put_pixel(x0 + x, y0 + y, image::Rgba([g, g, g, 255]));
            }
        }
    }
    Some(image::DynamicImage::ImageRgba8(out))
}

fn ready(ctx: &egui::Context, spec: &Spec, p: Prepared) -> Ready {
    let texture = p.image.map(|img| ctx.load_texture(format!("cover {}", spec.key), img, egui::TextureOptions::LINEAR));
    Ready { texture, lines: p.lines, count: p.count, nodes: p.nodes, since: ctx.input(|i| i.time) }
}

// ------------------------------------------------------ reading, on a thread

fn cache_file(dir: &Path, spec: &Spec) -> PathBuf {
    let safe: String = spec.key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    dir.join(format!("{safe}.v{CACHE_FORMAT}.png"))
}

/// The bytes of the picture the index names for the card: kept in `cache`
/// under its address (another picture has another), else fetched and kept.
pub fn made(url: &str, cache: Option<&Path>) -> Option<Vec<u8>> {
    let kept = cache.map(|c| c.join("cards").join(format!("{}.img", &massif_packages::sha256_hex(url.as_bytes())[..24])));
    if let Some(bytes) = kept.as_ref().and_then(|f| std::fs::read(f).ok()) {
        return Some(bytes);
    }
    let bytes = crate::workshop::fetch_picture(url)?;
    image::guess_format(&bytes).ok()?;
    if let Some(f) = &kept {
        let _ = std::fs::create_dir_all(f.parent().expect("a folder"));
        let _ = std::fs::write(f, &bytes);
    }
    Some(bytes)
}

/// Read what the card of `spec` shows (`cache`: where pictures are kept).
pub fn prepare(spec: &Spec, cache: Option<&Path>) -> Prepared {
    let mut p = Prepared::default();
    let dir = spec.art.dir.as_deref();
    if let Some(dir) = dir {
        p.count = count(spec.kind, dir);
    }
    if spec.kind == Kind::GraphTemplate && spec.art.nodes.is_empty() {
        p.nodes = nodes(spec, cache);
    }
    if let Some(img) = spec.art.made.as_deref().and_then(|u| made(u, cache)).and_then(|b| image::load_from_memory(&b).ok()) {
        place(&mut p, img);
        return p;
    }
    if matches!(spec.kind, Kind::Extension | Kind::ArchitecturePack) {
        p.lines = match (dir, spec.art.url.as_deref()) {
            (Some(d), _) => first_lines(d, spec.art.show.as_deref()),
            (None, Some(url)) => massif_packages::fetch::fetch(url, 256 << 10, &mut |_| {}).ok().and_then(|b| String::from_utf8(b).ok()).map(|t| code_lines(&t)).unwrap_or_default(),
            _ => Vec::new(),
        };
        return p;
    }
    if !matches!(spec.kind, Kind::BrushPack | Kind::MaterialPack | Kind::Map | Kind::TreePack | Kind::Structure | Kind::GraphTemplate | Kind::Preset) {
        return p;
    }
    // Kept from before?
    let kept = cache.map(|c| cache_file(c, spec));
    if let Some(img) = kept.as_ref().and_then(|f| image::open(f).ok()) {
        place(&mut p, img);
        return p;
    }
    let made = drawn(spec);
    if let Some(img) = made {
        if let Some(f) = &kept {
            let _ = std::fs::create_dir_all(f.parent().expect("a folder"));
            let _ = img.save(f);
        }
        place(&mut p, img);
    }
    p
}

/// The picture Massif draws of a package from what it holds, one at a time
/// however many cards want theirs.
fn drawn(spec: &Spec) -> Option<image::DynamicImage> {
    use crate::cover_render as draw;
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let turn = || ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = spec.art.dir.as_deref();
    let img = match spec.kind {
        Kind::BrushPack => {
            const SIDE: usize = 512;
            let mut brushes = popover_brushes(spec);
            if brushes.is_empty() {
                brushes.extend(brush_source(spec));
            }
            let heights: Vec<Vec<f32>> = brushes.iter().map(|b| draw::brush_heights(b, SIDE as u32)).collect();
            let _turn = turn();
            draw::brushes(&heights, SIDE)?
        }
        Kind::MaterialPack => {
            let pack = pack_file(spec)?;
            let mixes: Vec<Vec<([u8; 3], u16)>> = pack.content.terrains.iter().filter_map(|t| t.strata.first()).map(|s| s.blocks.iter().map(|b| (b.color, b.weight)).collect()).collect();
            let _turn = turn();
            match draw::grounds(&mixes) {
                Some(img) => img,
                // No ground of its own: the texture its creator picked.
                None => return dir.zip(spec.art.show.as_deref()).and_then(|(d, s)| image::open(d.join(s)).ok()).or_else(|| spec.art.url.as_deref().and_then(fetched)),
            }
        }
        Kind::GraphTemplate => {
            // The creator's picture; a pack of palettes without one, a range
            // in its colours.
            let read = |rel: &str| dir.and_then(|d| image::open(d.join(rel)).ok());
            let picture = || dir.and_then(|d| first_file(&d.join("previews"), &["png", "jpg", "jpeg"])).and_then(|f| image::open(f).ok()).or_else(|| spec.art.picture.as_deref().and_then(fetched));
            let shown = spec.art.show.as_deref().and_then(read).or_else(|| spec.art.url.as_deref().and_then(fetched));
            if shown.is_none() && let Some(img) = { let all = palettes(spec); let _turn = turn(); draw::palettes(&all, spec.seed()) } {
                return Some(image::DynamicImage::ImageRgba8(img));
            }
            return shown.or_else(picture).map(|img| light_sky(img.resize(CARD_WIDTH, CARD_WIDTH, image::imageops::FilterType::Triangle)));
        }
        Kind::Preset => {
            let reg = massif_core::Registry::vanilla();
            let all: Vec<Vec<[u8; 3]>> = patterns(spec).iter().map(|p| squares(p).into_iter().map(|k| reg.terrains.iter().find(|t| t.name == p.terrains[k].0).map_or([128; 3], |t| t.color)).collect()).collect();
            let _turn = turn();
            draw::patterns(&all)?
        }
        Kind::Map => {
            let c = draw::columns(&map_world(spec)?, 224)?;
            let _turn = turn();
            draw::land(&c)
        }
        Kind::TreePack => {
            let trees = grove(spec);
            let _turn = turn();
            draw::grove(&trees)?
        }
        _ => {
            let o = structure(spec)?;
            let _turn = turn();
            draw::building(&o)
        }
    };
    Some(image::DynamicImage::ImageRgba8(img))
}

/// The palettes of a node graph that has no node of its own (its folder or
/// archive holds no composite), each one's colours in the order its file
/// names them, once each (sixteen at most); four palettes at most.
fn palettes(spec: &Spec) -> Vec<Vec<[u8; 3]>> {
    let files: Vec<Vec<u8>> = match spec.art.dir.as_deref() {
        Some(d) => {
            if files_in(&d.join("composites"), &["json"]) > 0 {
                return Vec::new();
            }
            let mut names: Vec<PathBuf> = std::fs::read_dir(d.join("palettes")).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect()).unwrap_or_default();
            names.sort();
            names.iter().filter_map(|f| std::fs::read(f).ok()).collect()
        }
        None => {
            let Some(a) = archive(spec) else { return Vec::new() };
            let files = archive_files(&a, &["json"]);
            if files.iter().any(|(n, _)| n.contains("composites/")) {
                return Vec::new();
            }
            files.into_iter().filter(|(n, _)| n.contains("palettes/")).map(|(_, b)| b).collect()
        }
    };
    fn colours(v: &serde_json::Value, out: &mut Vec<[u8; 3]>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, v) in m {
                    if k == "color"
                        && let Some(c) = v.as_str().and_then(|s| Color32::from_hex(s).ok()).map(|c| [c.r(), c.g(), c.b()])
                    {
                        if !out.contains(&c) {
                            out.push(c);
                        }
                    } else {
                        colours(v, out);
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| colours(v, out)),
            _ => {}
        }
    }
    files.iter().filter_map(|b| serde_json::from_slice::<serde_json::Value>(b).ok()).map(|v| {
        let mut out = Vec::new();
        colours(&v, &mut out);
        out.truncate(16);
        out
    }).filter(|c| !c.is_empty()).take(4).collect()
}

fn fetched(url: &str) -> Option<image::DynamicImage> {
    crate::workshop::fetch_picture(url).and_then(|b| image::load_from_memory(&b).ok())
}

/// The package's archive, when it is not installed and not too large: the
/// file the index names and no other, as an install checks it.
fn archive(spec: &Spec) -> Option<Vec<u8>> {
    let url = spec.art.archive.as_deref().filter(|_| spec.art.archive_size <= MAX_ARCHIVE)?;
    let bytes = massif_packages::fetch::fetch(url, spec.art.archive_size, &mut |_| {}).ok()?;
    if bytes.len() as u64 != spec.art.archive_size || !massif_packages::sha256_hex(&bytes).eq_ignore_ascii_case(&spec.art.archive_sha256) {
        log::warn!("the cover of {}: its archive is not what the index says", spec.key);
        return None;
    }
    Some(bytes)
}

/// The files of the archive with one of `exts`, sorted, read: those within
/// what a package may hold.
fn archive_files(archive: &[u8], exts: &[&str]) -> Vec<(String, Vec<u8>)> {
    let Ok(zip) = massif_core::zip::Reader::new(archive, massif_core::package::ZIP_LIMITS) else { return Vec::new() };
    let mut names: Vec<&str> = zip.names().filter(|n| n.rsplit('.').next().is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))).collect();
    names.sort_unstable();
    names.into_iter().filter_map(|n| zip.read(n).ok().flatten().map(|b| (n.to_owned(), b))).collect()
}

/// The brush a brush pack's cover shows: the one picked, its first, the
/// index's, its icon.
fn brush_source(spec: &Spec) -> Option<image::DynamicImage> {
    let dir = spec.art.dir.as_deref();
    let read = |rel: &str| dir.and_then(|d| image::open(d.join(rel)).ok());
    spec.art.show.as_deref().and_then(read)
        .or_else(|| dir.and_then(|d| first_file(&d.join("brushes"), &["png", "jpg", "jpeg"])).and_then(|f| image::open(f).ok()))
        .or_else(|| spec.art.url.as_deref().and_then(fetched))
        .or_else(|| spec.art.icon.as_deref().and_then(fetched))
}

/// A map package's map: installed, or read from its archive.
fn map_world(spec: &Spec) -> Option<massif_core::World> {
    if let Some(f) = spec.art.dir.as_deref().and_then(|d| first_file(d, &["massif"])) {
        return massif_format::load(&f).ok();
    }
    let a = archive(spec)?;
    let (_, bytes) = archive_files(&a, &["massif"]).into_iter().next()?;
    massif_format::read(&bytes).ok()
}

/// A preset package's patterns, as many as a picture shows.
fn patterns(spec: &Spec) -> Vec<crate::tools::PatternPreset> {
    let files: Vec<Vec<u8>> = match spec.art.dir.as_deref() {
        Some(d) => {
            let mut names: Vec<PathBuf> = std::fs::read_dir(d.join("presets/pattern")).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect()).unwrap_or_default();
            names.sort();
            names.iter().filter_map(|f| std::fs::read(f).ok()).collect()
        }
        None => archive(spec).map(|a| archive_files(&a, &["json"]).into_iter().filter(|(n, _)| n.contains("presets/pattern/")).map(|(_, b)| b).collect()).unwrap_or_default(),
    };
    files.iter().filter_map(|b| serde_json::from_slice::<crate::tools::PatternPreset>(b).ok()).filter(|p| !p.terrains.is_empty()).take(crate::cover_render::PATTERNS).collect()
}

/// A square of a pattern: the place of each column's terrain in its list.
fn squares(p: &crate::tools::PatternPreset) -> Vec<usize> {
    let side = crate::cover_render::PATTERN_SIDE as i32;
    let shares: Vec<(massif_core::TerrainId, f32)> = p.terrains.iter().enumerate().map(|(k, t)| (massif_core::TerrainId(k as u16), t.1)).collect();
    let sampler = p.pattern.sampler(&shares);
    (0..side * side).map(|k| sampler.terrain(k % side, k / side).map_or(0, |t| t.0 as usize)).collect()
}

/// The trees a tree pack's card shows, ten at most: the one its creator
/// named first (else the tallest that is no giant beside the others), then
/// one of each layer in turn.
fn grove(spec: &Spec) -> Vec<massif_core::objects::ObjectDef> {
    let Some(pack) = pack_file(spec) else { return Vec::new() };
    let hint = spec.hint.trim().to_lowercase();
    let objects = &pack.content.objects;
    let mut heights: Vec<u16> = objects.iter().map(|o| o.size[1]).collect();
    heights.sort_unstable();
    // Giants would leave the others too small to see.
    let most = heights.get(heights.len() / 2).map_or(0, |h| h * 2).max(12);
    let fits = |k: &usize| objects.get(*k).is_some_and(|o| o.size[1] <= most && o.size[1] > 3);
    let layers: Vec<Vec<usize>> = if pack.content.object_layers.is_empty() { vec![(0..objects.len()).filter(fits).collect()] } else { pack.content.object_layers.iter().map(|l| l.objects.iter().filter(|c| c.weight > 0).map(|c| c.object as usize).filter(fits).collect()).collect() };
    let named = (0..objects.len()).filter(fits).filter(|&k| !hint.is_empty() && { let n = objects[k].name.to_lowercase(); n.contains(&hint) || hint.contains(&n) }).max_by_key(|&k| objects[k].size[1]);
    let first = named.or_else(|| (0..objects.len()).filter(fits).max_by_key(|&k| objects[k].size[1]));
    let mut picked: Vec<usize> = first.into_iter().collect();
    for turn in 0..10 {
        for l in &layers {
            if let Some(&k) = l.get(turn) && !picked.contains(&k) {
                picked.push(k);
            }
        }
    }
    picked.truncate(10);
    picked.into_iter().map(|k| {
        let o = &objects[k];
        let mut def = massif_core::objects::ObjectDef::new(&o.name, o.size, o.palette.clone(), o.blocks.clone());
        def.colors = o.colors.clone();
        def
    }).collect()
}

/// A package's `.massifpack`: the installed one, else the archive's.
fn pack_file(spec: &Spec) -> Option<massif_core::pack_file::Pack> {
    let bytes = match spec.art.dir.as_deref() {
        Some(d) => std::fs::read(first_file(d, &["massifpack"])?).ok()?,
        None => archive_files(&archive(spec)?, &["massifpack"]).into_iter().next()?.1,
    };
    massif_core::pack_file::Pack::from_bytes(&bytes).ok()
}

/// Every tree of a tree pack, in its order: its name, the layer it is in
/// (empty when none), its picture.
pub fn trees(spec: &Spec) -> Vec<PackTree> {
    let Some(pack) = pack_file(spec) else { return Vec::new() };
    let layers = &pack.content.object_layers;
    let sizes = other_sizes(&pack.content.objects.iter().map(|o| o.name.as_str()).collect::<Vec<_>>());
    pack.content.objects.iter().zip(sizes).enumerate().map(|(i, (o, size))| {
        let layer = layers.iter().find(|l| l.objects.iter().any(|c| c.object as usize == i)).map(|l| l.name.clone()).unwrap_or_default();
        let mut def = massif_core::objects::ObjectDef::new(&o.name, o.size, o.palette.clone(), o.blocks.clone());
        def.colors = o.colors.clone();
        (o.name.clone(), layer, size, crate::panels::object_picture(&def))
    }).collect()
}

/// A tree of a pack: its name, its layer, whether it is another's other size,
/// its picture.
pub type PackTree = (String, String, bool, ColorImage);

/// Which of a pack's objects are another's other size: `Old fir 3 (small)`
/// beside `Old fir 3`, as the species name the sizes they grow.
fn other_sizes(names: &[&str]) -> Vec<bool> {
    let all: std::collections::HashSet<&str> = names.iter().copied().collect();
    names.iter().map(|n| n.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).is_some_and(|(tree, _)| all.contains(tree))).collect()
}

/// The structure a structures package's cover shows: the one picked, the
/// index's, else its largest.
fn structure(spec: &Spec) -> Option<massif_core::objects::ObjectDef> {
    let schematics = massif_objects::EXTENSIONS;
    let largest = |files: Vec<(String, Vec<u8>)>| files.iter().filter_map(|(n, b)| massif_objects::read_bytes(n, b).ok()).map(|i| i.object).max_by_key(|o| o.count());
    if let Some(d) = spec.art.dir.as_deref() {
        if let Some(o) = spec.art.show.as_deref().and_then(|s| massif_objects::read(&d.join(s)).ok()) {
            return Some(o.object);
        }
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for folder in [d.join("structures"), d.to_path_buf()] {
            for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = e.path();
                if path.extension().and_then(|x| x.to_str()).is_some_and(|x| schematics.iter().any(|w| x.eq_ignore_ascii_case(w))) && let Ok(b) = std::fs::read(&path) {
                    files.push((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), b));
                }
            }
        }
        if let Some(o) = largest(files) {
            return Some(o);
        }
    }
    if let Some(url) = spec.art.url.as_deref()
        && let Some(b) = massif_packages::fetch::fetch(url, 8 << 20, &mut |_| {}).ok()
        && let Ok(i) = massif_objects::read_bytes(url.rsplit('/').next().unwrap_or(url), &b)
    {
        return Some(i.object);
    }
    largest(archive_files(&archive(spec)?, &schematics))
}

fn place(p: &mut Prepared, img: image::DynamicImage) {
    let img = if img.width() > CARD_WIDTH { img.resize(CARD_WIDTH, CARD_WIDTH, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    p.image = Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()));
}

/// Some of the nodes of a package's first graph; kept once picked.
fn nodes(spec: &Spec, cache: Option<&Path>) -> Vec<CardNode> {
    let kept = cache.map(|c| cache_file(c, spec).with_extension("json"));
    if let Some(n) = kept.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()) {
        return n;
    }
    // The files of its folders, by name.
    let read = |folder: &str| -> Vec<Vec<u8>> {
        let Some(d) = spec.art.dir.as_deref() else { return Vec::new() };
        let mut files: Vec<PathBuf> = std::fs::read_dir(d.join(folder)).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect()).unwrap_or_default();
        files.sort();
        files.iter().take(crate::workshop_nodes::MOST).filter_map(|f| std::fs::read(f).ok()).collect()
    };
    let (mut graphs, mut composites, mut palettes) = (read("graphs"), read("composites"), read("palettes"));
    if spec.art.dir.is_none() && let Some(a) = archive(spec) {
        for (n, b) in archive_files(&a, &["json"]) {
            match n.rsplit('/').nth(1) {
                Some("graphs") => graphs.push(b),
                Some("composites") => composites.push(b),
                Some("palettes") => palettes.push(b),
                _ => {}
            }
        }
    }
    let mut found = graphs.into_iter().next().and_then(|b| String::from_utf8(b).ok()).and_then(|t| massif_terrain::model::Graph::from_json(&t).ok()).map(|g| crate::workshop_nodes::of_graph(&g)).unwrap_or_default();
    if found.is_empty() {
        // No graph: the nodes it adds to the library, its composites and
        // each of its palettes.
        let named = |b: &Vec<u8>, family: Option<&str>| {
            let v: serde_json::Value = serde_json::from_slice(b).ok()?;
            let family = family.map_or_else(|| format!("{:?}", crate::terrain::shape::family_of_category(v["category"].as_str().unwrap_or_default())).to_lowercase(), str::to_owned);
            Some(CardNode { name: v["label"].as_str()?.to_owned(), family, wire: None })
        };
        found = composites.iter().filter_map(|b| named(b, None)).chain(palettes.iter().filter_map(|b| named(b, Some("color")))).take(3).collect();
    }
    if let Some(f) = kept {
        let _ = std::fs::create_dir_all(f.parent().expect("a folder"));
        let _ = std::fs::write(f, serde_json::to_vec(&found).unwrap_or_default());
    }
    found
}

fn first_file(dir: &Path, exts: &[&str]) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| exts.contains(&e.to_ascii_lowercase().as_str()))).collect();
    files.sort();
    files.into_iter().next()
}

fn files_in(dir: &Path, exts: &[&str]) -> usize {
    std::fs::read_dir(dir).map_or(0, |r| r.flatten().filter(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| exts.iter().any(|w| x.eq_ignore_ascii_case(w)))).count())
}

/// What an installed package holds, counted for a chip.
fn count(kind: Kind, dir: &Path) -> Option<String> {
    let schematics = ["schem", "schematic", "nbt", "litematic"];
    let (n, text) = match kind {
        Kind::BrushPack => {
            let n = files_in(&dir.join("brushes"), &["png", "jpg", "jpeg"]);
            (n, trn!("{n} brush", "{n} brushes", n = n))
        }
        Kind::GraphTemplate => match files_in(&dir.join("composites"), &["json"]) {
            0 => {
                let n = files_in(&dir.join("graphs"), &["json"]);
                (n, trn!("{n} graph", "{n} graphs", n = n))
            }
            n => (n, trn!("{n} composite", "{n} composites", n = n)),
        },
        Kind::Structure => {
            let n = files_in(&dir.join("structures"), &schematics).max(files_in(dir, &schematics));
            (n, trn!("{n} structure", "{n} structures", n = n))
        }
        _ => return None,
    };
    (n > 0).then_some(text)
}

/// The first lines of the script shown (or the package's entry).
fn first_lines(dir: &Path, show: Option<&str>) -> Vec<String> {
    let manifest = std::fs::read(dir.join(massif_core::package::MANIFEST)).ok().and_then(|b| massif_core::package::Manifest::parse(&b).ok());
    let file = show.map(str::to_owned).or_else(|| manifest.and_then(|m| m.entry));
    let Some(text) = file.and_then(|f| std::fs::read_to_string(dir.join(f)).ok()) else { return Vec::new() };
    code_lines(&text)
}

/// The lines of a script a card shows: its first ones that do something.
fn code_lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("--")).take(CODE_LINES).map(|l| l.chars().take(80).collect()).collect()
}

// ----------------------------------------------------------------- layout

/// The most lines of code an extension's card shows.
const CODE_LINES: usize = 9;
/// Around the text of a card.
pub const PAD: f32 = 14.0;
/// A card's bottom row: the facts, and the action.
pub const ROW: f32 = 28.0;
const KIND_SIZE: f32 = 10.0;
const TITLE_SIZE: f32 = 15.5;
const CREDIT_SIZE: f32 = 12.0;
const BLURB_SIZE: f32 = 11.5;
const CHIP_SIZE: f32 = 10.5;
const CHIP_HEIGHT: f32 = 20.0;
/// From the picture to the card's foot.
const TEXT: f32 = 134.0;

/// The height of a card `width` wide: its picture, 16:9, and its text.
pub fn height(width: f32) -> f32 {
    (width * 9.0 / 16.0).round() + TEXT
}

/// Where the bottom row of a card is.
pub fn row(card: Rect) -> Rect {
    Rect::from_min_max(pos2(card.left() + PAD, card.bottom() - PAD + 2.0 - ROW), pos2(card.right() - PAD, card.bottom() - PAD + 2.0))
}

// ---------------------------------------------------------------- drawing

/// A card's colours, plainer with high contrast.
struct Ink {
    bg: Color32,
    title: Color32,
    credit: Color32,
    chip: Color32,
    chip_fill: Color32,
    chip_line: Color32,
    accent: Color32,
}

/// The kind's colour, as the cards write it.
pub fn accent_on(pal: &Palette, kind: Kind) -> Color32 {
    ink(pal, kind).accent
}

fn ink(pal: &Palette, kind: Kind) -> Ink {
    let c = accent(kind);
    match (pal.dark, pal.high) {
        (true, true) => Ink { bg: Color32::BLACK, title: Color32::WHITE, credit: Color32::WHITE, chip: Color32::WHITE, chip_fill: Color32::BLACK, chip_line: Color32::WHITE, accent: mix(c, Color32::WHITE, 0.25) },
        (false, true) => Ink { bg: Color32::WHITE, title: Color32::BLACK, credit: Color32::BLACK, chip: Color32::BLACK, chip_fill: Color32::WHITE, chip_line: Color32::BLACK, accent: mix(c, Color32::BLACK, 0.55) },
        (true, false) => Ink { bg: Color32::from_rgb(24, 24, 26), title: Color32::from_rgb(246, 246, 247), credit: Color32::from_gray(160), chip: Color32::from_gray(206), chip_fill: Color32::from_gray(36), chip_line: Color32::from_gray(52), accent: mix(c, Color32::WHITE, 0.12) },
        // Darker on the light card, to read as well as on the dark one.
        (false, false) => Ink { bg: Color32::WHITE, title: Color32::from_rgb(24, 24, 27), credit: Color32::from_gray(98), chip: Color32::from_gray(64), chip_fill: Color32::from_gray(246), chip_line: Color32::from_gray(222), accent: mix(c, Color32::BLACK, 0.34) },
    }
}

fn text(ui: &Ui, s: &str, size: f32, weight: f32, colour: Color32, spacing: f32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut format = TextFormat { font_id: FontId::new(size, FontFamily::Proportional), color: colour, extra_letter_spacing: spacing, ..Default::default() };
    format.coords.push(WGHT, weight);
    let mut job = LayoutJob::single_section(s.to_owned(), format);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

/// Draw the card of `spec` but its bottom row: `marks` at the end of the
/// kind's line, `data` what was read of it.
pub fn paint(ui: &Ui, card: Rect, spec: &Spec, data: Option<&Ready>, marks: &[&str], hovered: bool) {
    let pal = Palette::of(ui);
    let ink = ink(&pal, spec.kind);
    let radius = theme::CARD_RADIUS;
    let p = ui.painter().with_clip_rect(card.intersect(ui.clip_rect()));
    p.rect_filled(card, radius, ink.bg);
    picture_ui(ui, &p, Rect::from_min_size(card.min, vec2(card.width(), card.height() - TEXT)), egui::CornerRadius { nw: radius, ne: radius, sw: 0, se: 0 }, spec, data);
    // The kind, after its icon, and the marks at the line's end.
    let (left, right) = (card.left() + PAD, card.right() - PAD);
    let top = card.bottom() - TEXT;
    let line = top + 20.0;
    let kind = crate::i18n::tr_name(label(spec.kind)).to_uppercase();
    p.text(pos2(left + 7.0, line), egui::Align2::CENTER_CENTER, theme::glyph(crate::workshop::kind_icon(spec.kind)), FontId::proportional(13.0), ink.accent);
    let word = left + 19.0;
    let g = text(ui, &kind, KIND_SIZE, 640.0, ink.accent, KIND_SIZE * 0.1, right - word);
    let mut x = right;
    let kind_ends = word + g.size().x + 8.0;
    p.galley(pos2(word, line - g.size().y / 2.0), g, ink.accent);
    for m in marks {
        let g = text(ui, m, CHIP_SIZE, 480.0, ink.credit, 0.0, right - left);
        if x - g.size().x < kind_ends {
            break;
        }
        x -= g.size().x;
        p.galley(pos2(x, line - g.size().y / 2.0), g, ink.credit);
        x -= 10.0;
    }
    let g = text(ui, &spec.title, TITLE_SIZE, 680.0, ink.title, 0.0, right - left);
    p.galley(pos2(left, top + 41.0 - g.size().y / 2.0), g, ink.title);
    let g = text(ui, &tr!("by {author}", author = spec.creator), CREDIT_SIZE, 420.0, ink.credit, 0.0, right - left);
    p.galley(pos2(left, top + 61.0 - g.size().y / 2.0), g, ink.credit);
    // What it is, on one line: whole in the popover.
    let blurb = spec.blurb.trim();
    if !blurb.is_empty() {
        let g = text(ui, blurb, BLURB_SIZE, 400.0, ink.credit, 0.0, right - left);
        p.galley(pos2(left, top + 80.0 - g.size().y / 2.0), g, ink.credit);
    }
    let frame = if hovered {
        ink.accent
    } else if pal.high {
        ink.title
    } else if pal.dark {
        Color32::from_gray(48)
    } else {
        pal.border
    };
    p.rect_stroke(card, radius, Stroke::new(1.0, frame), egui::StrokeKind::Inside);
}

/// The facts that fit whole on the card's bottom row, up to `until`, where
/// its action starts.
pub fn facts_ui(ui: &Ui, card: Rect, spec: &Spec, count: Option<&str>, until: f32) {
    let ink = ink(&Palette::of(ui), spec.kind);
    let row = row(card);
    let mut x = row.left();
    for f in facts(spec, count) {
        let g = text(ui, &f, CHIP_SIZE, 500.0, ink.chip, 0.0, f32::INFINITY);
        let w = g.size().x + 14.0;
        if x + w > until - 8.0 {
            break;
        }
        let chip = Rect::from_min_size(pos2(x, row.center().y - CHIP_HEIGHT / 2.0), vec2(w, CHIP_HEIGHT));
        ui.painter().rect(chip, theme::PILL, ink.chip_fill, Stroke::new(1.0, ink.chip_line), egui::StrokeKind::Inside);
        ui.painter().galley(pos2(chip.left() + 7.0, chip.center().y - g.size().y / 2.0), g, ink.chip);
        x += w + 5.0;
    }
}

/// The part of a texture that fills `rect`, cropped about its middle.
pub fn filling(size: egui::Vec2, rect: Rect) -> Rect {
    let (fit, have) = (rect.width() / rect.height().max(1.0), size.x / size.y.max(1.0));
    let (u, v) = if have > fit { (fit / have, 1.0) } else { (1.0, have / fit) };
    Rect::from_center_size(pos2(0.5, 0.5), vec2(u, v))
}

/// Whether packages of `kind` are shown by things cut out, on the card's own
/// ground, rather than by a picture that fills it.
pub fn stands_alone(kind: Kind) -> bool {
    matches!(kind, Kind::BrushPack | Kind::MaterialPack | Kind::TreePack | Kind::Structure | Kind::Preset)
}

/// The ground things cut out stand on: near flat, of the theme's grey, with
/// a faint glow of the kind's colour in its middle.
pub fn studio(p: &egui::Painter, rect: Rect, radius: egui::CornerRadius, pal: &Palette, kind: Kind) {
    let ground = if pal.high { pal.panel } else if pal.dark { Color32::from_rgb(30, 31, 34) } else { Color32::from_rgb(236, 237, 239) };
    p.rect_filled(rect, radius, ground);
    if pal.high {
        return;
    }
    // Rings from the middle out, clear where it meets the ground.
    const AROUND: u32 = 40;
    const RINGS: u32 = 8;
    let glow = accent(kind).gamma_multiply(if pal.dark { 0.10 } else { 0.12 });
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), glow);
    for r in 1..=RINGS {
        let t = r as f32 / RINGS as f32;
        let c = glow.gamma_multiply((1.0 - t * t).powi(2));
        for k in 0..AROUND {
            let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(rect.center() + vec2(a.cos() * rect.width(), a.sin() * rect.height()) * 0.5 * t, c);
        }
    }
    for k in 0..AROUND {
        let next = (k + 1) % AROUND;
        mesh.add_triangle(0, 1 + k, 1 + next);
        for r in 0..RINGS - 1 {
            let (a, b) = (1 + r * AROUND, 1 + (r + 1) * AROUND);
            mesh.add_triangle(a + k, b + k, b + next);
            mesh.add_triangle(a + k, b + next, a + next);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// The two colours of a card without its picture yet: the index's, else the
/// kind's own, quiet.
pub fn tint(spec: &Spec, dark: bool) -> [Color32; 2] {
    spec.art.tint.unwrap_or_else(|| {
        let c = accent(spec.kind);
        if dark { [mix(Color32::from_gray(40), c, 0.22), mix(Color32::from_gray(26), c, 0.12)] } else { [mix(Color32::from_gray(244), c, 0.16), mix(Color32::from_gray(228), c, 0.24)] }
    })
}

/// A quiet ground from one colour to the other, top to foot.
pub fn wash(p: &egui::Painter, rect: Rect, radius: egui::CornerRadius, [top, foot]: [Color32; 2]) {
    // The rounded top in one colour, then the blend under it.
    let r = radius.nw.max(radius.ne) as f32;
    p.rect_filled(rect, radius, top);
    if radius.sw > 0 || radius.se > 0 {
        return;
    }
    let mut mesh = Mesh::default();
    for (y, c) in [(rect.top() + r, top), (rect.bottom(), foot)] {
        mesh.colored_vertex(pos2(rect.left(), y), c);
        mesh.colored_vertex(pos2(rect.right(), y), c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(Shape::mesh(mesh));
}

/// The card's picture in `rect`: the package's, over its colours until it is
/// read; for the kinds that have none, a drawing of theirs.
fn picture_ui(ui: &Ui, p: &egui::Painter, rect: Rect, radius: egui::CornerRadius, spec: &Spec, data: Option<&Ready>) {
    let pal = Palette::of(ui);
    let dark = pal.dark;
    let tint = tint(spec, dark);
    let alone = stands_alone(spec.kind);
    let shown = data.map(|d| if theme::reduce_motion(ui.ctx()) { 1.0 } else { ((ui.input(|i| i.time) - d.since) / 0.18).clamp(0.0, 1.0) as f32 });
    if shown.is_some_and(|s| s < 1.0) {
        ui.ctx().request_repaint();
    }
    match data.and_then(|d| d.texture.as_ref()) {
        Some(t) => {
            let shown = shown.unwrap_or(1.0);
            let whole = shown >= 1.0;
            if alone {
                studio(p, rect, radius, &pal, spec.kind);
            } else if shown < 1.0 {
                wash(p, rect, radius, tint);
            }
            let image = egui::epaint::RectShape::filled(rect, radius, Color32::WHITE.gamma_multiply(shown)).with_texture(t.id(), filling(t.size_vec2(), rect));
            p.add(image);
            if whole {
                sign(ui, p, rect, spec, data);
            }
        }
        None => {
            if alone { studio(p, rect, radius, &pal, spec.kind) } else { wash(p, rect, radius, tint) }
            if let Some(d) = data {
                art(p, rect, spec, &d.lines, dark);
            }
        }
    }
}

/// A drawing of the kind, in the middle of the picture's place.
/// What tells a picture's kind from a landscape's, before a word is read: a
/// graph's nodes, joined, and a map's frame.
pub fn sign(ui: &Ui, p: &egui::Painter, rect: Rect, spec: &Spec, data: Option<&Ready>) {
    match spec.kind {
        Kind::GraphTemplate => {
            let nodes = if spec.art.nodes.is_empty() { data.map_or(&[][..], |d| d.nodes.as_slice()) } else { spec.art.nodes.as_slice() };
            crate::workshop_nodes::paint(p, rect, nodes, &Palette::of(ui));
        }
        Kind::Map => {
            // The ruled frame of a printed map: black and white by turns.
            let z = (rect.width() / 268.0).clamp(0.85, 1.7);
            let (inside, thick) = (rect.shrink(8.0 * z), 3.0 * z);
            let (nx, ny) = ((inside.width() / (22.0 * z)).round().max(2.0) as i32 | 1, (inside.height() / (22.0 * z)).round().max(2.0) as i32 | 1);
            p.rect_stroke(inside, 0.0, Stroke::new(thick + 1.5, Color32::from_gray(24)), egui::StrokeKind::Middle);
            for k in (0..nx).step_by(2) {
                let (a, b) = (inside.left() + inside.width() * k as f32 / nx as f32, inside.left() + inside.width() * (k + 1) as f32 / nx as f32);
                for y in [inside.top(), inside.bottom()] {
                    p.line_segment([pos2(a, y), pos2(b, y)], Stroke::new(thick, Color32::from_gray(246)));
                }
            }
            for k in (0..ny).step_by(2) {
                let (a, b) = (inside.top() + inside.height() * k as f32 / ny as f32, inside.top() + inside.height() * (k + 1) as f32 / ny as f32);
                for x in [inside.left(), inside.right()] {
                    p.line_segment([pos2(x, a), pos2(x, b)], Stroke::new(thick, Color32::from_gray(246)));
                }
            }
        }
        _ => {}
    }
}

fn art(p: &egui::Painter, rect: Rect, spec: &Spec, lines: &[String], dark: bool) {
    let c = accent(spec.kind);
    let h = rect.height();
    match spec.kind {
        Kind::Extension | Kind::ArchitecturePack if !lines.is_empty() => {
            // Its first lines, on a page that goes on under the edge.
            let size = (h / 17.5).clamp(8.0, 20.0);
            let page = Rect::from_min_max(rect.min + vec2(rect.width() * 0.07, h * 0.13), pos2(rect.right() - rect.width() * 0.07, rect.bottom()));
            let (fill, edge, plain, faint) = if dark { (Color32::from_rgb(19, 20, 23), Color32::from_gray(58), Color32::from_gray(208), Color32::from_gray(92)) } else { (Color32::from_rgb(252, 252, 253), Color32::from_gray(214), Color32::from_gray(52), Color32::from_gray(168)) };
            p.rect(page, egui::CornerRadius { nw: theme::TILE_RADIUS, ne: theme::TILE_RADIUS, sw: 0, se: 0 }, fill, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            let pp = p.with_clip_rect(page.shrink2(vec2(size * 0.9, 1.0)).intersect(p.clip_rect()));
            let c = if dark { c } else { mix(c, Color32::BLACK, 0.25) };
            // Whole lines only.
            let room = ((page.height() - size * 1.4) / (size * 1.52)).max(0.0) as usize;
            for (k, l) in lines.iter().take(room).enumerate() {
                let y = page.top() + size * 0.95 + k as f32 * size * 1.52;
                pp.text(pos2(page.left() + size * 2.1, y), egui::Align2::RIGHT_TOP, k + 1, FontId::monospace(size), faint);
                pp.add(Shape::galley(pos2(page.left() + size * 3.0, y), p.layout_job(coloured(l, size, plain, c, faint)), plain));
            }
            // The long ones fade out at the page's side.
            let side = Rect::from_min_max(pos2(page.right() - size * 6.0, page.top() + 1.0), page.max - vec2(1.0, 0.0));
            let mut fade = egui::Mesh::default();
            for (at, c) in [(side.left_top(), Color32::TRANSPARENT), (pos2(side.right() - size, side.top()), fill), (side.right_top(), fill), (side.left_bottom(), Color32::TRANSPARENT), (pos2(side.right() - size, side.bottom()), fill), (side.right_bottom(), fill)] {
                fade.colored_vertex(at, c);
            }
            for t in [[0, 1, 3], [1, 4, 3], [1, 2, 4], [2, 5, 4]] {
                fade.add_triangle(t[0], t[1], t[2]);
            }
            p.add(fade);
        }
        Kind::Shader => sphere(p, rect.center(), h * 0.34, c, if dark { Color32::from_gray(20) } else { Color32::from_gray(90) }),
        Kind::Preset => {
            // Its settings, as sliders.
            let mut seed = spec.seed();
            for k in 0..4 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let v = 0.2 + (seed >> 40) as f32 / (1u64 << 24) as f32 * 0.65;
                let y = rect.top() + h * (0.26 + 0.16 * k as f32);
                let (x0, x1) = (rect.left() + rect.width() * 0.24, rect.right() - rect.width() * 0.24);
                let knob = x0 + (x1 - x0) * v;
                p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(3.0, c.gamma_multiply(0.3)));
                p.line_segment([pos2(x0, y), pos2(knob, y)], Stroke::new(3.0, c));
                p.circle_filled(pos2(knob, y), h * 0.036, if dark { Color32::WHITE } else { Color32::from_gray(30) });
            }
        }
        _ => {
            // Nothing could be read: the kind's icon, quiet.
            p.text(rect.center(), egui::Align2::CENTER_CENTER, theme::glyph(crate::workshop::kind_icon(spec.kind)), FontId::proportional(h * 0.26), c.gamma_multiply(0.7));
        }
    }
}

/// A line of code: its keywords and its strings in the accent, its comments
/// faint.
fn coloured(line: &str, size: f32, plain: Color32, accent: Color32, faint: Color32) -> LayoutJob {
    const WORDS: [&str; 16] = ["and", "do", "else", "elseif", "end", "for", "function", "if", "in", "local", "nil", "not", "or", "return", "then", "while"];
    let mut job = LayoutJob::default();
    let mut put = |s: &str, colour: Color32| job.append(s, 0.0, TextFormat { font_id: FontId::monospace(size), color: colour, ..Default::default() });
    let (code, comment) = line.find("--").map_or((line, ""), |k| line.split_at(k));
    let mut rest = code;
    while let Some(first) = rest.chars().next() {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let end = if first == '"' { rest[1..].find('"').map_or(rest.len(), |k| k + 2) } else if word(first) { rest.find(|c| !word(c)).unwrap_or(rest.len()) } else { rest.find(|c| word(c) || c == '"').unwrap_or(rest.len()) };
        let (this, after) = rest.split_at(end);
        put(this, if first == '"' || WORDS.contains(&this) { accent } else { plain });
        rest = after;
    }
    put(comment, faint);
    job.wrap.max_width = f32::INFINITY;
    job
}

/// A lit sphere in the colour.
fn sphere(p: &egui::Painter, centre: Pos2, r: f32, c: Color32, bg: Color32) {
    let light = egui::Vec2::new(-0.45, -0.55);
    let lz = (1.0 - light.length_sq()).max(0.0).sqrt();
    let shade = |q: egui::Vec2| {
        let z = (1.0 - q.length_sq()).max(0.0).sqrt();
        let lambert = (q.x * light.x + q.y * light.y + z * lz).max(0.0);
        let spec = lambert.powf(24.0);
        let base = mix(mix(bg, c, 0.35), c, lambert);
        mix(base, Color32::WHITE, spec * 0.85)
    };
    let (rings, segs) = (24, 72);
    let mut m = Mesh::default();
    m.colored_vertex(centre, shade(egui::Vec2::ZERO));
    for i in 1..=rings {
        let t = i as f32 / rings as f32;
        for j in 0..segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let q = vec2(a.cos(), a.sin()) * t;
            m.colored_vertex(centre + q * r, shade(q));
        }
    }
    for j in 0..segs {
        m.add_triangle(0, 1 + j, 1 + (j + 1) % segs);
    }
    for i in 0..rings - 1 {
        let (a, b) = (1 + i * segs, 1 + (i + 1) * segs);
        for j in 0..segs {
            let k = (j + 1) % segs;
            m.add_triangle(a + j, b + j, b + k);
            m.add_triangle(a + j, b + k, a + k);
        }
    }
    p.add(Shape::mesh(m));
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(kind: Kind) -> Spec {
        Spec { key: "massif.test@1.0.0".into(), kind, title: "Winter Brushes".into(), creator: "Massif".into(), facts: Vec::new(), extra: vec!["Massif 1.4+".into(), "CC0".into()], hint: String::new(), blurb: String::new(), about: Vec::new(), art: Source::default() }
    }

    /// A cover is drawn from the archive the index names, and no other: one
    /// changed since (another SHA-256 or size), or that inflates past what
    /// a package may hold, is not read.
    #[test]
    fn a_cover_reads_only_the_archive_of_the_index() {
        let dir = std::env::temp_dir().join(format!("massif-cover-archive-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let palettes = |name: &str, files: &[(&str, &[u8])], sha256: Option<String>, off: u64| {
            let mut z = massif_core::zip::Writer::default();
            files.iter().for_each(|(n, b)| z.add(n, b));
            let bytes = z.finish();
            let path = dir.join(name);
            std::fs::write(&path, &bytes).unwrap();
            let mut s = spec(Kind::GraphTemplate);
            s.art = Source { archive: Some(path.to_string_lossy().into_owned()), archive_size: bytes.len() as u64 + off, archive_sha256: sha256.unwrap_or_else(|| massif_packages::sha256_hex(&bytes)), ..Source::default() };
            super::palettes(&s).len()
        };
        let red: (&str, &[u8]) = ("palettes/red.json", br##"{"color": "#ff0000"}"##);
        assert_eq!(palettes("good.zip", &[red], None, 0), 1);
        assert_eq!(palettes("changed.zip", &[red], Some("0".repeat(64)), 0), 0, "not the file of the index");
        assert_eq!(palettes("larger.zip", &[red], None, 1), 0, "not the size of the index");
        // Whitespace that inflates past the largest file of a package.
        let mut large = vec![b' '; massif_core::package::MAX_FILE_BYTES as usize + 1];
        large.extend_from_slice(red.1);
        assert_eq!(palettes("bomb.zip", &[("palettes/large.json", &large), red], None, 0), 1, "the file past the limit left out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn facts_are_the_creators_or_found() {
        let mut s = spec(Kind::BrushPack);
        assert_eq!(facts(&s, None), ["Sculpt + paint", "Massif 1.4+", "CC0"]);
        assert_eq!(facts(&s, Some("6 brushes")), ["6 brushes", "Massif 1.4+", "CC0"]);
        s.facts = vec!["One".into(), " ".into(), "Two".into(), "Three".into(), "Four".into()];
        assert_eq!(facts(&s, Some("6 brushes")), ["One", "Two", "Three"]);
        assert_eq!(short_licence("CC0-1.0"), "CC0");
        assert_eq!(short_licence("CC-BY-SA-4.0"), "CC BY-SA");
        assert_eq!(short_licence("MIT"), "MIT");
        assert_eq!(short_range(">=1.20.0"), "1.20+");
        assert_eq!(short_range("1.21.4"), "1.21.4");
    }

    #[test]
    fn every_kind_has_its_colour_and_words() {
        let mut colours: Vec<Color32> = Kind::ALL.iter().map(|&k| accent(k)).collect();
        colours.sort_by_key(|c| c.to_array());
        colours.dedup();
        assert_eq!(colours.len(), Kind::ALL.len());
        assert!(Kind::ALL.iter().all(|&k| !label(k).is_empty()));
        assert_eq!(accent(Kind::Map), Color32::from_rgb(0x58, 0xB3, 0x9A));
    }

    /// A tree and its small one are one tree, as a card's facts count them; a
    /// name in brackets alone is a tree.
    #[test]
    fn a_trees_other_sizes_are_not_counted_as_trees() {
        assert_eq!(other_sizes(&["Old fir 1", "Old fir 3", "Old fir 1 (bush)", "Old fir 3 (small)", "Oak (old)", "Old fir 3 (small"]), [false, false, true, true, false, false]);
    }

    #[test]
    fn brushes_are_three_a_row() {
        let brush = image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(64, 64, |x, y| image::Luma([if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) < 400 { 255 } else { 0 }])));
        assert!(brush_grid(std::slice::from_ref(&brush)).is_none(), "one brush: the picture instead");
        let two = brush_grid(&vec![brush.clone(); 2]).unwrap();
        assert_eq!((two.width(), two.height()), (2 * 256 + 12, 256));
        let six = brush_grid(&vec![brush; 6]).unwrap();
        assert_eq!((six.width(), six.height()), (3 * 256 + 2 * 12, 2 * 256 + 12), "three a row, two rows");
        let px = six.to_rgba8();
        assert!(px.get_pixel(128, 128)[0] > 200 && px.get_pixel(20, 20)[0] < 40, "white on dark");
    }

    #[test]
    fn a_package_folder_gives_its_count_and_drawing() {
        let d = std::env::temp_dir().join(format!("massif-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("brushes")).unwrap();
        let disc = image::RgbImage::from_fn(32, 32, |x, y| if (x as i32 - 16).pow(2) + (y as i32 - 16).pow(2) < 64 { image::Rgb([255, 255, 255]) } else { image::Rgb([0, 0, 0]) });
        for name in ["a.png", "b.png", "c.png"] {
            disc.save(d.join("brushes").join(name)).unwrap();
        }
        let mut s = spec(Kind::BrushPack);
        s.art.dir = Some(d.clone());
        let cache = d.join("covers");
        let p = prepare(&s, Some(&cache));
        assert_eq!(p.count.as_deref(), Some("3 brushes"));
        assert_eq!(p.image.as_ref().map(|i| i.size), Some(crate::cover_render::SIZE.map(|v| v as usize)));
        // Kept for the next start, read from there.
        assert!(cache_file(&cache, &s).is_file());
        std::fs::remove_dir_all(d.join("brushes")).unwrap();
        assert!(prepare(&s, Some(&cache)).image.is_some());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// The picture the index names is the card's, read from `covers/` once
    /// it was fetched; one that is no picture leaves the card its drawing.
    #[test]
    fn the_index_picture_is_the_cards_and_is_kept() {
        let d = std::env::temp_dir().join(format!("massif-cover-made-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("card.png");
        image::RgbImage::from_pixel(1280, 720, image::Rgb([10, 200, 30])).save(&file).unwrap();
        let cache = d.join("covers");
        let mut s = spec(Kind::Extension);
        s.art.made = Some(file.to_string_lossy().into_owned());
        assert_eq!(prepare(&s, Some(&cache)).image.map(|i| i.size), Some([720, 405]), "no larger than a card shows");
        std::fs::remove_file(&file).unwrap();
        assert!(prepare(&s, Some(&cache)).image.is_some(), "offline, the one kept");
        std::fs::write(d.join("page.html"), "<html>not found</html>").unwrap();
        s.art.made = Some(d.join("page.html").to_string_lossy().into_owned());
        assert!(prepare(&s, Some(&cache)).image.is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Text has its own place under the picture at every width, and a
    /// picture is cropped, never stretched.
    #[test]
    fn a_card_keeps_its_text_clear_of_its_picture() {
        for width in [230.0, 260.0, 344.0, 520.0] {
            let card = Rect::from_min_size(pos2(10.0, 10.0), vec2(width, height(width)));
            assert!(row(card).top() - (card.top() + width * 9.0 / 16.0) > 88.0, "the name, the author and a line fit over the row");
            assert!(card.bottom() - row(card).bottom() >= 10.0);
        }
        let wide = filling(vec2(2000.0, 500.0), Rect::from_min_size(pos2(0.0, 0.0), vec2(160.0, 90.0)));
        assert!((wide.width() - 16.0 / 9.0 / 4.0).abs() < 1e-4 && wide.height() == 1.0);
    }

    /// The cards of the packages in MASSIF_WORKSHOP_CONTENT (a folder of
    /// packages) as Massif draws them itself, without the index's pictures,
    /// one PNG each, and what each took (MASSIF_SNAPSHOT_DIR).
    #[test]
    fn packages_drawn_from_what_they_hold() {
        let (Some(dir), Some(all)) = (std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from), std::env::var_os("MASSIF_WORKSHOP_CONTENT").map(PathBuf::from)) else { return };
        let mut folders: Vec<PathBuf> = std::fs::read_dir(all).unwrap().flatten().map(|e| e.path()).filter(|p| p.join(massif_core::package::MANIFEST).is_file()).collect();
        folders.sort();
        let mut all_nodes = std::collections::BTreeMap::new();
        for f in folders {
            let m = massif_core::package::Manifest::parse(&std::fs::read(f.join(massif_core::package::MANIFEST)).unwrap()).unwrap();
            let mut s = spec(m.kind);
            s.key = format!("{}@{}", m.id, m.version);
            s.art.dir = Some(f.clone());
            s.hint = m.name.clone();
            // The terrains of each pattern, for a picture of them made elsewhere.
            for p in patterns(&s).iter().filter(|_| m.kind == Kind::Preset) {
                let side = crate::cover_render::PATTERN_SIDE as u32;
                image::GrayImage::from_raw(side, side, squares(p).into_iter().map(|k| k as u8).collect()).unwrap().save(dir.join(format!("pattern-{}.png", p.name))).unwrap();
            }
            if m.kind == Kind::GraphTemplate {
                all_nodes.insert(m.id.to_string(), nodes(&s, None));
            }
            let t = std::time::Instant::now();
            let drawn = drawn(&s);
            eprintln!("{}: {:.0} ms", m.id, t.elapsed().as_secs_f64() * 1000.0);
            if let Some(img) = drawn {
                img.to_rgba8().save(dir.join(format!("drawn-{}.png", f.file_name().unwrap().to_string_lossy()))).unwrap();
            }
        }
        // The nodes the index gives them.
        std::fs::write(dir.join("nodes.json"), serde_json::to_vec_pretty(&all_nodes).unwrap()).unwrap();
    }

    /// A relief on black gets a sky; black in the land stays, and so does a
    /// picture with a sky of its own.
    #[test]
    fn a_black_sky_is_made_a_sky() {
        let relief = |sky: [u8; 4]| image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(32, 32, |x, y| image::Rgba(if y < 12 { sky } else if (x, y) == (16, 24) { [0, 0, 0, 255] } else { [40, 120, 50, 255] })));
        let out = light_sky(relief([3, 3, 3, 255])).to_rgba8();
        assert!(out.get_pixel(5, 5)[2] > 150);
        assert_eq!((out.get_pixel(16, 24)[1], out.get_pixel(5, 20)[1]), (0, 120));
        let blue = relief([120, 170, 230, 255]);
        assert_eq!(light_sky(blue.clone()).to_rgba8(), blue.to_rgba8());
    }

    /// A tree sheet's plain ground is made clear, the trees kept.
    #[test]
    fn a_sheet_ground_is_made_clear() {
        let mut img = image::RgbaImage::from_pixel(32, 32, image::Rgba([20, 20, 22, 255]));
        for y in 10..20 {
            for x in 12..18 {
                img.put_pixel(x, y, image::Rgba([40, 120, 50, 255]));
            }
        }
        let out = clear_ground(image::DynamicImage::ImageRgba8(img)).to_rgba8();
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(15, 15)[3], 255);
    }
}
