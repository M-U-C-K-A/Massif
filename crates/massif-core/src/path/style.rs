//! What a path is made of: a style is data, read from `styles.json` or
//! written by the user — the blocks of its surface and how they are laid,
//! its border, how it climbs, what stands beside it, its lamps and its
//! bridges.
//!
//! A block may be written with others to take in its place in a version of
//! the game without it: `"mud_brick_slab|granite_slab|stone_slab"`.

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
}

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
}
