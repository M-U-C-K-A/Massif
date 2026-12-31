//! What a path is made of: a style is data, read from `styles.json` or
//! written by the user — the blocks of its surface and how they are laid,
//! its border, how it climbs, what stands beside it, its lamps and its
//! bridges.
//!
//! A block may be written with others to take in its place in a version of
//! the game without it: `"mud_brick_slab|granite_slab|stone_slab"`.
//!
//! The user's own styles are kept with the map
//! ([`crate::world::WorldMeta::path_styles`]) and in files ([`write`],
//! [`read`]). A path built keeps the blocks it was built of: it names no
//! style, so that nothing done to one changes it.

use crate::objects::ObjectDef;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Blocks and how much there is of each. A block left empty leaves the
/// land's own.
pub type Mix = Vec<(String, u16)>;

/// How the blocks of a surface are laid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    /// In patches running into each other, as earth wears.
    #[default]
    Patches,
    /// Each block drawn by itself, as stones are set.
    Set,
    /// In rows across the way, as boards are laid.
    Boards,
    /// In squares of two blocks, each block of the surface in turn.
    Tiles,
    /// Stones apart, the land showing between them.
    Stepping,
}

/// The border of a path on each side.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Border {
    /// The blocks of its ground.
    pub blocks: Mix,
    /// What stands on it, if anything (`cobblestone_wall`, `stone_slab`),
    /// all along or at posts only.
    pub raised: String,
    /// A post every so many blocks along (0: none).
    pub every: u16,
    pub post: Vec<String>,
}

/// Something standing beside a path.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prop {
    pub kind: PropKind,
    pub of: Vec<String>,
    /// What tops it, for the kinds with a top.
    pub top: Vec<String>,
    pub weight: u16,
    /// The object it is ([`PropKind::Object`]), whole: the style goes from
    /// map to map with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<Box<ObjectDef>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    /// A rock half in the ground.
    #[default]
    Boulder,
    /// Logs (or bales) lying side by side, one or two on top.
    Pile,
    /// A log upright, a block or two high.
    Stump,
    /// A bush of leaves.
    Bush,
    /// A few lengths of fence along the way.
    Fence,
    /// What is left of a wall along the way.
    Wall,
    /// A seat facing the way.
    Bench,
    /// One to three blocks set down together (barrels, pots).
    Crates,
    /// A clipped hedge along the way.
    Hedge,
    /// Blocks stacked one on the other, in the order given.
    Stack,
    /// An object of the user's own, its front to the way.
    Object,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LampKind {
    /// On top of a post.
    #[default]
    Post,
    /// Hung from an arm reaching over the way.
    Arm,
}

/// The lamps of a path.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lamp {
    pub kind: LampKind,
    /// The blocks of its post, from the ground up.
    pub post: Vec<String>,
    /// The arm it hangs from ([`LampKind::Arm`]).
    pub arm: String,
    pub light: String,
    /// What covers it, on a post.
    pub cap: String,
    /// Blocks along the way from one to the next where there are few of
    /// them, half as many where there are many (0: 28 and 14).
    #[serde(skip_serializing_if = "is_zero")]
    pub every: u16,
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// The bridges of a path.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bridge {
    /// The slab its deck is laid of.
    pub deck: String,
    /// The beam along each side, its railing and the piles down to the bed.
    pub beam: String,
    pub rail: String,
    pub pile: String,
}

/// A style of path.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub pattern: Pattern,
    pub surface: Mix,
    /// Its sides, worn less (none: as the surface).
    pub sides: Mix,
    /// Its very middle, a line one to three blocks wide.
    pub middle: Mix,
    /// Patches of ground spilt past its edges, where they are natural.
    pub spill: Mix,
    pub border: Option<Border>,
    /// The slab and the stairs it climbs by.
    pub slab: String,
    pub stairs: String,
    /// Plants beside it, by clumps, and how much of each.
    pub plants: Mix,
    /// Plants grow on its own ground too (sand, snow, nylium): not only on
    /// earth.
    pub plants_anywhere: bool,
    pub props: Vec<Prop>,
    pub lamp: Option<Lamp>,
    pub bridge: Bridge,
    /// Its width and how natural its edges are (0 to 1) as it is picked.
    pub width: f32,
    pub edges: f32,
    /// Not among the styles shown yet: a map that names it still finds it.
    pub hidden: bool,
    /// How much of it is worn to its sides, from its edges in (0: none of
    /// it, 1: all). `None`: as the styles Massif comes with, some 0.2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wear: Option<f32>,
    /// It climbs by its [`slab`](Self::slab) and [`stairs`](Self::stairs)
    /// everywhere. Off, by those of each block of it, and by these only
    /// where a block has none.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_steps: bool,
    /// The style it was made from, to go back to (one of the user's own).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub base: String,
}

/// The most of each thing a style may have: past them, a file was not
/// written by Massif.
const MOST_BLOCKS: usize = 24;
const MOST_PROPS: usize = 24;
const TALLEST_POST: usize = 8;
/// The largest object that stands beside a path, blocks a side.
pub const OBJECT_SIDE: u16 = 16;
/// The widest path.
pub const WIDEST: f32 = 64.0;

static STYLES: LazyLock<Vec<Style>> = LazyLock::new(|| {
    let mut all: Vec<Style> = serde_json::from_str(include_str!("styles.json")).expect("the styles are well written");
    all.sort_by_key(|s| s.hidden);
    all
});

/// The styles Massif comes with, in the order they are shown.
pub fn styles() -> &'static [Style] {
    &STYLES[..STYLES.iter().take_while(|s| !s.hidden).count()]
}

/// The style `id`, if there is one, shown or not.
pub fn style(id: &str) -> Option<&'static Style> {
    STYLES.iter().find(|s| s.id == id)
}

/// All of them, those not shown too.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn all() -> &'static [Style] {
    &STYLES
}

/// The state to write for `text`, the first of its blocks the map's version
/// has (the last one if none).
pub fn resolve(text: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let mut last = String::new();
    for one in text.split('|') {
        let one = one.trim();
        // `"moss_carpet|"`: that, or nothing.
        if one.is_empty() {
            return String::new();
        }
        last = if one.contains(':') { one.to_owned() } else { format!("minecraft:{one}") };
        if exists(last.split('[').next().unwrap_or(&last)) {
            break;
        }
    }
    last
}

impl Style {
    /// Every text of blocks it names.
    pub fn texts_mut(&mut self) -> Vec<&mut String> {
        let mut out: Vec<&mut String> = Vec::new();
        for m in [&mut self.surface, &mut self.sides, &mut self.middle, &mut self.spill, &mut self.plants] {
            out.extend(m.iter_mut().map(|e| &mut e.0));
        }
        if let Some(b) = &mut self.border {
            out.extend(b.blocks.iter_mut().map(|e| &mut e.0));
            out.push(&mut b.raised);
            out.extend(&mut b.post);
        }
        out.extend([&mut self.slab, &mut self.stairs]);
        for p in &mut self.props {
            out.extend(&mut p.of);
            out.extend(&mut p.top);
        }
        if let Some(l) = &mut self.lamp {
            out.extend(&mut l.post);
            out.extend([&mut l.arm, &mut l.light, &mut l.cap]);
        }
        out.extend([&mut self.bridge.deck, &mut self.bridge.beam, &mut self.bridge.rail, &mut self.bridge.pile]);
        out
    }

    /// The style with the blocks a version of the game has (see
    /// [`resolve`]).
    pub fn resolved(&self, exists: &dyn Fn(&str) -> bool) -> Style {
        let mut s = self.clone();
        for t in s.texts_mut() {
            *t = resolve(t, exists);
        }
        s
    }

    /// A copy of it to change, `id` and `name` its own, which goes back to
    /// the style it was made from.
    pub fn copy(&self, id: &str, name: &str) -> Style {
        Style { id: id.into(), name: name.into(), base: if style(&self.id).is_some() || self.base.is_empty() { self.id.clone() } else { self.base.clone() }, hidden: false, ..self.clone() }
    }

    /// The style as it can be laid, whatever a file or a map said: numbers
    /// within their bounds, texts that name blocks, lists and objects of a
    /// size to stand beside a path.
    pub fn checked(mut self) -> Style {
        let bound = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let name: String = self.name.chars().filter(|c| !c.is_control()).take(60).collect();
        self.name = name.trim().to_owned();
        self.id.truncate(self.id.char_indices().nth(80).map_or(self.id.len(), |c| c.0));
        self.width = bound(self.width, 1.0, WIDEST, 3.0);
        self.edges = bound(self.edges, 0.0, 1.0, 0.0);
        self.wear = self.wear.map(|w| bound(w, 0.0, 1.0, 0.2));
        for m in [&mut self.surface, &mut self.sides, &mut self.middle, &mut self.spill, &mut self.plants] {
            m.truncate(MOST_BLOCKS);
        }
        if let Some(b) = &mut self.border {
            b.blocks.truncate(MOST_BLOCKS);
            b.post.truncate(TALLEST_POST);
            b.every = b.every.min(64);
        }
        if let Some(l) = &mut self.lamp {
            l.post.truncate(TALLEST_POST);
            if l.every > 0 {
                l.every = l.every.clamp(6, 128);
            }
        }
        self.props.truncate(MOST_PROPS);
        self.props.retain_mut(|p| {
            p.of.truncate(MOST_BLOCKS);
            p.top.truncate(MOST_BLOCKS);
            match (p.kind, &mut p.object) {
                (PropKind::Object, Some(o)) => {
                    let whole = small(o) && o.blocks.len() == o.volume() && o.blocks.iter().all(|&b| (b as usize) < o.palette.len()) && (0..3).all(|a| o.anchor[a] < o.size[a]);
                    o.colors.truncate(o.palette.len());
                    // Only what it is made of: nothing here grows it again
                    // nor sets how it stands.
                    (o.rules, o.origin) = (None, None);
                    whole && o.palette.iter().all(|s| is_state(s))
                }
                (PropKind::Object, None) => false,
                (_, o) => {
                    *o = None;
                    true
                }
            }
        });
        for t in self.texts_mut() {
            if !t.split('|').all(|one| one.trim().is_empty() || is_state(one.trim())) {
                t.clear();
            }
        }
        // Those a shape is written after take a block's name alone.
        let mut named: Vec<&mut String> = vec![&mut self.slab, &mut self.stairs, &mut self.bridge.deck];
        named.extend(self.props.iter_mut().filter(|p| p.kind == PropKind::Bench).flat_map(|p| p.of.iter_mut().chain(&mut p.top)));
        for t in named {
            if let Some(at) = t.find('[') {
                t.truncate(at);
            }
        }
        self
    }
}

/// Whether an object is small enough to stand beside a path.
pub fn small(o: &ObjectDef) -> bool {
    o.size.iter().all(|&s| (1..=OBJECT_SIDE).contains(&s))
}

/// Whether `text` is written as a block's state is: `mod:block[key=value]`.
fn is_state(text: &str) -> bool {
    let (id, rest) = text.split_at(text.find('[').unwrap_or(text.len()));
    let plain = |s: &str, more: &str| s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || more.contains(c));
    text.len() <= 400 && !id.is_empty() && id.matches(':').count() <= 1 && plain(id, "_:./-") && (rest.is_empty() || rest.ends_with(']') && rest.matches(['[', ']']).count() == 2 && plain(&rest[1..rest.len() - 1], "_=,.-"))
}

/// A style as a file.
#[derive(Serialize, Deserialize)]
struct Shared {
    /// What the file is, and the version of how it is written.
    massif_path_style: u32,
    style: Style,
}

/// The extension of the files a style is kept in.
pub const EXTENSION: &str = "massifpath";
const VERSION: u32 = 1;
/// The largest file read.
const MOST_BYTES: usize = 8 << 20;

/// The file of a style.
pub fn write(style: &Style) -> Vec<u8> {
    serde_json::to_vec_pretty(&Shared { massif_path_style: VERSION, style: style.clone() }).unwrap_or_default()
}

/// Why a file is not a style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// Something else, or damaged.
    NotOne,
    /// Written by a later Massif.
    Newer,
}

/// The style of a file, checked.
pub fn read(bytes: &[u8]) -> Result<Style, Unread> {
    if bytes.len() > MOST_BYTES {
        return Err(Unread::NotOne);
    }
    let all: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Unread::NotOne)?;
    match all.get("massif_path_style").and_then(serde_json::Value::as_u64) {
        Some(v) if v > VERSION as u64 => return Err(Unread::Newer),
        Some(_) => {}
        None => return Err(Unread::NotOne),
    }
    let shared: Shared = serde_json::from_value(all).map_err(|_| Unread::NotOne)?;
    Ok(shared.style.checked())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Massif comes with passes its own check unchanged, and is
    /// written as it was: no new field shows in a style that has none.
    #[test]
    fn the_built_in_styles_are_left_as_they_are() {
        for s in STYLES.iter() {
            assert_eq!(s.clone().checked(), *s, "{}", s.id);
            let text = serde_json::to_string(s).unwrap();
            assert!(!text.contains("wear") && !text.contains("\"base\"") && !text.contains("\"object\""), "{}", s.id);
            assert!(s.lamp.as_ref().is_none_or(|l| l.every == 0));
        }
    }

    fn own() -> Style {
        let mut s = style("country").unwrap().copy("own-1", "Mill lane");
        s.wear = Some(0.5);
        s.surface.push(("conquest:cobbled_lane[layers=8]".into(), 3));
        s.props.push(Prop { kind: PropKind::Object, weight: 2, object: Some(Box::new(ObjectDef::new("Well", [2, 2, 1], vec!["minecraft:air".into(), "minecraft:stone".into()], vec![1, 1, 1, 0]))), ..Prop::default() });
        s
    }

    #[test]
    fn a_style_goes_through_a_file() {
        let s = own();
        assert_eq!(s.base, "country");
        assert_eq!(s.copy("own-2", "Other").base, "country");
        assert_eq!(read(&write(&s)), Ok(s));
        assert_eq!(read(b"{}"), Err(Unread::NotOne));
        assert_eq!(read(b"not a style"), Err(Unread::NotOne));
        assert_eq!(read(br#"{"massif_path_style": 9, "style": {"later": 1}}"#), Err(Unread::Newer));
    }

    /// A file written by hand, badly: what cannot be laid is left out.
    #[test]
    fn a_hostile_style_is_made_safe() {
        let mut s = own();
        s.width = f32::NAN;
        s.edges = 1e30;
        s.wear = Some(f32::INFINITY);
        s.name = format!("a\n{}", "b".repeat(500));
        s.id = "é".repeat(200);
        s.surface = vec![("../../etc/passwd\0".into(), 1), ("minecraft:stone[a=b][c=d]".into(), 1), ("minecraft:stone".into(), 1)];
        s.slab = "minecraft:oak_slab[type=top]".into();
        s.border = Some(Border { post: vec!["stone".into(); 900], every: 65000, ..Border::default() });
        s.lamp = Some(Lamp { every: 1, ..Lamp::default() });
        let mut broken = ObjectDef::new("Broken", [2, 1, 1], vec!["minecraft:air".into(), "minecraft:stone".into()], vec![1, 1]);
        broken.blocks = vec![700].into();
        s.props = vec![Prop { kind: PropKind::Object, object: Some(Box::new(broken)), ..Prop::default() }, Prop { kind: PropKind::Object, ..Prop::default() }];
        let s = s.checked();
        assert_eq!((s.width, s.edges, s.wear), (3.0, 1.0, Some(0.2)));
        assert_eq!(s.surface.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["", "", "minecraft:stone"]);
        assert_eq!(s.slab, "minecraft:oak_slab");
        assert!(s.name.len() <= 60 && !s.name.contains('\n') && s.id.chars().count() == 80 && s.props.is_empty());
        assert_eq!(s.border.map(|b| (b.post.len(), b.every)), Some((TALLEST_POST, 64)));
        assert_eq!(s.lamp.map(|l| l.every), Some(6));
    }
}
