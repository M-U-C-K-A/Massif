//! The game's own look for the player's view in 3D: the textures of
//! Minecraft's blocks, read from the player's installation of the game (see
//! `massif_assets`), gathered in one array the shaders sample, with the
//! game's clouds.
//!
//! Every face the 3D view draws says what it is made of: a block of the
//! registry, or a block of an object's palette (its *material*, see
//! `view3d::object_bases`). The atlas gives each material the layers of its
//! top, its sides and its bottom; layer 0 is plain white, for what has no
//! texture: such a face keeps its colour.

use massif_assets::{Catalogue, Texture, Tint};
use massif_core::registry::Registry;
use rayon::prelude::*;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Pixels on a side of a layer: the game's blocks are 16 × 16.
pub const SIDE: usize = 16;
/// The largest layers: a resource pack's textures larger than that are
/// made smaller.
pub const MOST_SIDE: usize = 128;
/// The most the layers may take on the graphics card, with their levels of
/// detail: past it, a resource pack's textures are made smaller.
pub const BUDGET: u64 = 256 << 20;
/// Pixels on a side of the clouds' map: one for 12 × 12 blocks, repeated
/// every 3,072 blocks.
pub const CLOUDS: usize = 256;

/// One layer: `side` × `side` pixels, RGBA, in sRGB. On a [`Kind::Grown`]
/// side, the alpha says what the biome does not tint: 0 on the grass laid over
/// it, 255 elsewhere.
pub type Layer = Vec<u8>;

/// The textures of the blocks a world's faces are made of.
pub struct Atlas {
    /// Pixels on a side of every layer: the resource pack's, 16 for the
    /// game's own textures.
    pub side: usize,
    /// The side of the pack's textures when they were made smaller to fit
    /// (see [`BUDGET`]).
    pub capped_from: Option<usize>,
    /// Layer 0 is plain white: a material without texture keeps its colour.
    /// The first [`Atlas::held`] are left empty.
    pub layers: Vec<Layer>,
    /// How many layers, from the first, the graphics card has already, as
    /// the [`Held`] given said: none of them is made again.
    pub held: usize,
    /// What the layers are, for the next atlas to go on from.
    pub made: Held,
    /// For every material: the layers of its top, its sides and its
    /// bottom, and the axis a log lies along (0: y, 1: x, 2: z).
    pub materials: Vec<[u16; 4]>,
    /// For every material, its own colour in the views (a block's, the
    /// mean of its top texture): a top drawn in another colour has
    /// something growing on it, and its texture takes that tint.
    pub colors: Vec<[u8; 3]>,
    /// The layers of still water and of lava.
    pub water: u16,
    pub lava: u16,
}

/// What a layer is made from: the texture's name, its tint, how its clear
/// pixels are drawn; of a [`Kind::Grown`], the two textures, `+` between them
/// (no texture's name has one).
type LayerKey = (String, [u8; 3], Kind);

/// The layers of an atlas on the graphics card: those of the catalogue (its
/// address), of this side, in this order.
#[derive(Clone, PartialEq, Default)]
pub struct Held {
    catalogue: usize,
    side: usize,
    layers: Vec<LayerKey>,
}

impl Atlas {
    /// No textures: every face keeps its colour.
    pub fn plain() -> Self {
        Self {
            side: SIDE,
            capped_from: None,
            layers: vec![vec![255; SIDE * SIDE * 4]],
            held: 0,
            made: Held::default(),
            materials: Vec::new(),
            colors: Vec::new(),
            water: 0,
            lava: 0,
        }
    }

    /// Levels of detail of its layers, down to a pixel.
    pub fn mips(&self) -> u32 {
        self.side.max(1).ilog2() + 1
    }

    /// `layers`, or as many of its side as the budget has room for.
    pub fn room(&self, layers: usize) -> usize {
        layers.min((BUDGET / layers_bytes(2, self.side) * 2) as usize)
    }
}

/// The last atlas made smaller to fit: the side of its pack's textures and
/// the side it took, for Settings ▸ Graphics ▸ Texture pack to say.
static CAPPED: std::sync::Mutex<Option<(usize, usize)>> = std::sync::Mutex::new(None);

/// See [`CAPPED`].
pub fn capped() -> Option<(usize, usize)> {
    *CAPPED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The side `layers` textures of `side` are drawn at within `budget`
/// bytes: halved until they fit, or are of the game's size; and the side
/// they had, if they were made smaller.
fn fitted(side: usize, layers: usize, budget: u64) -> (usize, Option<usize>) {
    let mut fits = side;
    while fits > SIDE && layers_bytes(layers, fits) > budget {
        fits /= 2;
    }
    (fits, (fits < side).then_some(side))
}

/// Bytes `layers` textures of `side` take on the graphics card, with their
/// levels of detail (a third more).
pub fn layers_bytes(layers: usize, side: usize) -> u64 {
    layers.max(2) as u64 * (side * side * 4) as u64 * 4 / 3
}

/// The side of the textures of `cat`'s resource pack: that of its stone
/// (16 for the game's own), a power of two from 16 to [`MOST_SIDE`].
pub fn pack_side(cat: &Catalogue) -> usize {
    let w = ["block/stone", "block/dirt", "block/oak_planks"].iter().find_map(|k| cat.texture(k)).map_or(SIDE, |t| t.width as usize);
    (w.max(1).next_power_of_two()).clamp(SIDE, MOST_SIDE)
}

/// The blocks of the structures the 3D views drew, by state, in the order
/// first met: the material of the `k`th is [`structure_base`] + `k`. Only
/// ever added to, so a material keeps its number while the registry's
/// blocks and objects stay the same.
static STRUCTURE_STATES: std::sync::RwLock<States> = std::sync::RwLock::new((Vec::new(), None));

/// States in order, and their numbers.
type States = (Vec<String>, Option<HashMap<String, u32>>);

/// The colour a structure's block is drawn in: the game's own, a plant
/// crossed over its block (grass, ferns) tinted as its faces are.
pub fn structure_color(cat: &Catalogue, state: &str) -> [u8; 3] {
    if let Some(c) = crop_color(cat, state) {
        return c;
    }
    match cat.drawn(state.split('[').next().unwrap_or(state)) {
        Some(b) if (crate::block_shapes::is_cross(state) || b.cross) && b.top_tint == Tint::None && b.side_tint != Tint::None => {
            let t = b.side_tint.color();
            std::array::from_fn(|k| (b.color[k] as u32 * t[k] as u32 / 255) as u8)
        }
        Some(b) => b.color,
        None => massif_core::objects::guess_color(state),
    }
}

/// The first material of the structures' blocks: after the registry's
/// blocks and its objects' palettes.
pub fn structure_base(reg: &Registry) -> u32 {
    reg.blocks.len() as u32 + reg.objects.iter().map(|o| o.palette.len() as u32).sum::<u32>()
}

/// The number of a structure's block among [`structure_states`], given
/// one the first time it is met.
pub fn structure_state(state: &str) -> u32 {
    if let Ok(s) = STRUCTURE_STATES.read()
        && let Some(&k) = s.1.as_ref().and_then(|m| m.get(state))
    {
        return k;
    }
    let mut s = STRUCTURE_STATES.write().unwrap_or_else(|e| e.into_inner());
    if let Some(&k) = s.1.as_ref().and_then(|m| m.get(state)) {
        return k;
    }
    let k = s.0.len() as u32;
    s.0.push(state.to_owned());
    s.1.get_or_insert_with(HashMap::new).insert(state.to_owned(), k);
    k
}

/// How many structures' blocks were met: when it grows, their textures are
/// added to the atlas (the faces' numbers stay).
pub fn structure_states_len() -> usize {
    STRUCTURE_STATES.read().map_or(0, |s| s.0.len())
}

fn structure_states() -> Vec<String> {
    STRUCTURE_STATES.read().map_or_else(|_| Vec::new(), |s| s.0.clone())
}

/// What the faces of `reg` are made of, with the game's textures from
/// `cat`; at most `most` layers (the graphics card's limit), the materials
/// past them keeping their colour.
#[cfg(test)]
pub fn atlas(reg: &Registry, cat: &Catalogue, most: usize) -> Atlas {
    atlas_after(reg, cat, most, None)
}

/// [`atlas`], but for the layers the graphics card holds: the pixels of
/// those that come first in both are not made again (see [`Atlas::held`]).
pub fn atlas_after(reg: &Registry, cat: &Catalogue, most: usize, held: Option<&Held>) -> Atlas {
    // Every layer is named first, and made once their number says at what
    // side.
    let mut keys: Vec<LayerKey> = vec![(String::new(), [255; 3], Kind::Solid)];
    let mut index: HashMap<LayerKey, u16> = HashMap::new();
    let mut layer = |key: &str, tint: Tint, kind: Kind| -> u16 {
        let named = (key.to_owned(), tint.color(), kind);
        if let Some(&k) = index.get(&named) {
            return k;
        }
        let k = if key.split('+').all(|t| cat.texture(t).is_some()) && keys.len() < most.min(u16::MAX as usize) {
            keys.push(named.clone());
            (keys.len() - 1) as u16
        } else {
            0
        };
        index.insert(named, k);
        k
    };
    // The fluids' first, so that they stay in place as blocks are added.
    let mut out = Atlas { water: layer("block/water_still", Tint::Water, Kind::Fluid), lava: layer("block/lava_still", Tint::None, Kind::Fluid), ..Atlas::plain() };
    let structures = structure_states();
    let states = reg.blocks.iter().map(|b| b.state.as_str()).chain(reg.objects.iter().flat_map(|o| o.palette.iter().map(String::as_str))).chain(structures.iter().map(String::as_str));
    // A structure's block in its colour read from the game, as the views
    // draw it (see `view3d::object_runs`).
    // A plant crossed over its block is tinted as its faces, its sides
    // (grass and ferns by the plains' grass), as its layer is.
    let structure_colors = structures.iter().map(|s| structure_color(cat, s));
    out.colors = reg.blocks.iter().map(|b| b.color).chain(reg.objects.iter().flat_map(|o| (0..o.palette.len()).map(|k| o.color(k as u16)))).chain(structure_colors).collect();
    let mut materials = Vec::with_capacity(reg.blocks.len());
    for state in states {
        let name = state.split('[').next().unwrap_or(state);
        let mut faces = [0u16; 4];
        if let Some(block) = cat.drawn(name) {
            // Leaves and glass dark between their leaves and panes: what
            // is behind them shows dark through them, as rooms do through
            // windows.
            let kind = if crate::block_shapes::is_cross(name) || block.cross {
                Kind::Cutout
            } else if name.ends_with("lantern") {
                Kind::Lantern
            } else if !name.starts_with("minecraft:") && ["leaves", "needles", "leaf"].iter().any(|w| name.contains(w)) {
                Kind::Sprigs
            } else if name.contains("leaves") || name.contains("glass") || name.ends_with("iron_bars") {
                Kind::Leaves
            } else {
                Kind::Solid
            };
            let water = name == "minecraft:water";
            let lava = name == "minecraft:lava";
            let mut get = |key: &Option<String>, tint: Tint| key.as_ref().map_or(0, |k| layer(k, tint, if water || lava { Kind::Fluid } else { kind }));
            // A crossed plant's faces are its sides: their tint.
            let top_tint = if kind == Kind::Cutout && block.top_tint == Tint::None { block.side_tint } else { block.top_tint };
            // The upper half of a two-block plant: its own texture
            // (tall_grass_top over tall_grass_bottom).
            let upper = |key: &Option<String>| -> Option<String> {
                let k = key.as_ref()?;
                (crate::block_shapes::is_double_plant(name) && state.contains("half=upper")).then(|| k.replace("_bottom", "_top")).filter(|t| cat.texture(t).is_some())
            };
            // A crop's texture at its age, farmland's as wet as it is (their
            // first model's otherwise).
            let wet = name == "minecraft:farmland" && state.contains("moisture=7");
            let grown = |key: &Option<String>| key.as_ref().and_then(|k| if wet && k == "block/farmland" { Some("block/farmland_moist".to_owned()) } else { at_age(state, k) }).filter(|t| cat.texture(t).is_some());
            let of_state = |key: &Option<String>| upper(key).or_else(|| grown(key)).or_else(|| key.clone());
            let (top_key, side_key) = (of_state(&block.top), of_state(&block.side));
            let top = get(&top_key, top_tint);
            let side = if water || lava { top } else { get(&side_key, block.side_tint) };
            // The bottom takes the tint of the top or the sides when it is
            // their texture (leaves, tinted all round): untinted, their
            // grey texture showed like stone under the trees.
            let bottom_tint = if block.bottom.is_some() && block.bottom == block.top {
                block.top_tint
            } else if block.bottom.is_some() && block.bottom == block.side {
                block.side_tint
            } else {
                Tint::None
            };
            let bottom = if water || lava { top } else { get(&block.bottom, bottom_tint) };
            let axis = match state.split_once("axis=").map(|(_, rest)| rest.as_bytes().first().copied()) {
                Some(Some(b'x')) => 1,
                Some(Some(b'z')) => 2,
                _ => 0,
            };
            // The turns the game picks among by position (grass, sand,
            // stone): four codes over the axis (see `turned_uv`).
            let turns = cat.turns.get(name).and_then(|t| massif_assets::turn_codes(t)).map_or(0, |c| 4 | c.iter().enumerate().fold(0u16, |acc, (k, &v)| acc | (v as u16 & 7) << (4 + 3 * k)));
            // Natural ground: its top shaded in wide patches (`ground_patch`).
            let natural = if massif_assets::natural_ground(name) { 8 } else { 0 };
            faces = [top, side, bottom, axis | natural | turns];
            // A face the model leaves out shows the top's texture.
            if faces[1] == 0 {
                faces[1] = top;
            }
            if faces[2] == 0 {
                faces[2] = faces[1];
            }
            if let (Some(under), Some(over)) = (&block.side, &block.overlay) {
                let k = layer(&format!("{under}+{over}"), block.top_tint, Kind::Grown);
                if k != 0 {
                    faces[1] = k;
                }
            }
        }
        materials.push(faces);
    }
    out.materials = materials;
    let pack = pack_side(cat);
    (out.side, out.capped_from) = fitted(pack, keys.len(), BUDGET);
    out.made = Held { catalogue: cat as *const Catalogue as usize, side: out.side, layers: keys };
    out.held = held.filter(|h| h.catalogue == out.made.catalogue && h.side == out.side).map_or(0, |h| h.layers.iter().zip(&out.made.layers).take_while(|(a, b)| a == b).count());
    let make = |k: usize, (key, tint, kind): &LayerKey| match cat.texture(key.split('+').next().unwrap_or(key)) {
        _ if k < out.held => Vec::new(),
        Some(tex) if k > 0 => {
            let made = match key.split_once('+').and_then(|(_, over)| cat.texture(over)) {
                Some(over) => lay_over(make_layer(tex, Tint::None.color(), Kind::Solid, pack), over, *tint, pack),
                None => make_layer(tex, *tint, *kind, pack),
            };
            if out.side == pack { made } else { mip_chain(&made, pack).swap_remove((pack / out.side).ilog2() as usize) }
        }
        _ => vec![255; out.side * out.side * 4],
    };
    out.layers = many(&out.made.layers, out.held, make);
    *CAPPED.lock().unwrap_or_else(|e| e.into_inner()) = out.capped_from.map(|from| (from, out.side));
    out
}

/// The colour of crop `state` at its age (ripe wheat is gold), if it is one.
pub fn crop_color(cat: &Catalogue, state: &str) -> Option<[u8; 3]> {
    let key = cat.block(state)?.side.as_ref()?;
    at_age(state, key).and_then(|t| cat.texture(&t)).map(|t| t.mean(Tint::None))
}

/// The texture of crop `state` at its age, `key` being its youngest's
/// (`block/wheat_stage0`), as the game's models name them: carrots and
/// potatoes show four of their eight ages, nether wart three of its four.
fn at_age(state: &str, key: &str) -> Option<String> {
    let stem = key.strip_suffix("_stage0")?;
    let age: usize = state.split_once("age=")?.1.split([',', ']']).next()?.parse().ok()?;
    let stage = match state.split('[').next()?.rsplit(':').next()? {
        "carrots" | "potatoes" => [0, 0, 1, 1, 2, 2, 2, 3][age.min(7)],
        "nether_wart" => [0, 1, 1, 2][age.min(3)],
        _ => age,
    };
    Some(format!("{stem}_stage{stage}"))
}

/// `make` of each of `items` with its place, the first `ready` of them
/// having next to nothing to do: on every core when there are many, on this
/// thread alone for the few a structure brings, which would otherwise wait
/// for the tiles being built.
pub fn many<T: Sync, R: Send>(items: &[T], ready: usize, make: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    if items.len() - ready.min(items.len()) > 16 {
        items.par_iter().enumerate().map(|(k, t)| make(k, t)).collect()
    } else {
        items.iter().enumerate().map(|(k, t)| make(k, t)).collect()
    }
}

/// How a texture's clear pixels are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    /// A whole block: what shows through is the block's own colour,
    /// darkened (glass, a few ores of mods).
    Solid,
    /// Leaves drawn whole, as the game's fast graphics do: dark between the
    /// leaves.
    Leaves,
    /// A mod's leaves, sprigs where its models are read: their colour kept
    /// between them.
    Sprigs,
    /// Water and lava keep their transparency.
    Fluid,
    /// A plant drawn as crossed faces: cut out where clear (its clear
    /// pixels in its mean colour, for what draws it whole).
    Cutout,
    /// A lantern: its texture holds its parts side by side, the side of
    /// its body (a sixteenth of 6 × 7 from 0, 2) stretched over the layer.
    Lantern,
    /// A side with tinted grass laid over it (see [`lay_over`]).
    Grown,
}

/// A texture as a layer: 16 × 16 (others are resampled), tinted, its clear
/// pixels filled but for fluids.
fn make_layer(tex: &Texture, tint: [u8; 3], kind: Kind, side: usize) -> Layer {
    // The first frame of an animated texture (frames one under another).
    let (w, h) = (tex.width.max(1) as usize, (tex.height as usize).min(tex.width as usize).max(1));
    let mut out = vec![0u8; side * side * 4];
    // The mean of the visible pixels, tinted: what clear pixels become.
    let (mut sum, mut n) = ([0u32; 3], 0u32);
    for p in tex.rgba.as_chunks::<4>().0 {
        if p[3] > 16 {
            for k in 0..3 {
                sum[k] += p[k] as u32;
            }
            n += 1;
        }
    }
    let mean: [u32; 3] = std::array::from_fn(|k| sum[k] / n.max(1) * tint[k] as u32 / 255);
    let under = match kind {
        Kind::Leaves => mean.map(|v| v * 2 / 5),
        Kind::Sprigs => mean,
        _ => mean.map(|v| v * 3 / 5),
    };
    for y in 0..side {
        for x in 0..side {
            let (sx, sy) = if kind == Kind::Lantern { (x * 6 * w / (16 * side), (2 * side + y * 7) * h / (16 * side)) } else { (x * w / side, y * h / side) };
            let i = (sy * w + sx) * 4;
            let p = tex.rgba.get(i..i + 4).unwrap_or(&[255, 0, 255, 255]);
            let o = (y * side + x) * 4;
            let a = p[3] as u32;
            for k in 0..3 {
                let c = p[k] as u32 * tint[k] as u32 / 255;
                out[o + k] = match kind {
                    Kind::Fluid => c,
                    Kind::Cutout if a <= 16 => mean[k],
                    Kind::Cutout => c,
                    // Over what shows through, as much as the pixel covers.
                    _ => ((c * a + under[k] * (255 - a)) / 255) as u8 as u32,
                } as u8;
            }
            out[o + 3] = if matches!(kind, Kind::Fluid | Kind::Cutout) { p[3] } else { 255 };
        }
    }
    out
}

/// `over`, tinted, laid over a side's layer as the game draws it, its pixels
/// marked in the alpha as the biome's to tint (see [`Layer`]).
fn lay_over(mut under: Layer, over: &Texture, tint: [u8; 3], side: usize) -> Layer {
    // The first frame of an animated texture, as in `make_layer`.
    let (w, h) = (over.width.max(1) as usize, (over.height as usize).min(over.width as usize).max(1));
    for (i, p) in under.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let at = ((i / side) * h / side * w + (i % side) * w / side) * 4;
        let Some(&[r, g, b, a]) = over.rgba.get(at..).and_then(|o| o.first_chunk::<4>()) else { continue };
        for (k, c) in [r, g, b].into_iter().enumerate() {
            let c = c as u32 * tint[k] as u32 / 255;
            p[k] = ((c * a as u32 + p[k] as u32 * (255 - a as u32)) / 255) as u8;
        }
        p[3] = 255 - a;
    }
    under
}

/// The levels of detail of a layer, from 16 pixels across down to 1: each
/// pixel the mean of four, in linear light.
pub fn mip_chain(layer: &[u8], side: usize) -> Vec<Vec<u8>> {
    static LINEAR: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| std::array::from_fn(|c| (c as f32 / 255.0).powf(2.2)));
    let linear = &*LINEAR;
    let to_lin = |c: u8| linear[c as usize];
    let to_srgb = |c: f32| (c.max(0.0).powf(1.0 / 2.2) * 255.0).round().clamp(0.0, 255.0) as u8;
    let mut levels = vec![layer.to_vec()];
    let mut side = side;
    while side > 1 {
        let prev = levels.last().expect("one level at least");
        let half = side / 2;
        let mut next = vec![0u8; half * half * 4];
        for y in 0..half {
            for x in 0..half {
                let px = |dx: usize, dy: usize| ((2 * y + dy) * side + 2 * x + dx) * 4;
                let quad = [px(0, 0), px(1, 0), px(0, 1), px(1, 1)];
                let o = (y * half + x) * 4;
                for k in 0..3 {
                    next[o + k] = to_srgb(quad.iter().map(|&i| to_lin(prev[i + k])).sum::<f32>() / 4.0);
                }
                next[o + 3] = (quad.iter().map(|&i| prev[i + 3] as u32).sum::<u32>() / 4) as u8;
            }
        }
        levels.push(next);
        side = half;
    }
    levels
}

/// The clouds' map, a byte a pixel (255: a cloud): the game's own, or one
/// made alike where the game is not installed.
pub fn clouds(cat: Option<&Catalogue>) -> Vec<u8> {
    if let Some(t) = cat.and_then(|c| c.texture("environment/clouds"))
        && t.width as usize == CLOUDS
        && t.height as usize == CLOUDS
    {
        return t.rgba.as_chunks::<4>().0.iter().map(|p| if p[3] > 127 { 255 } else { 0 }).collect();
    }
    // Blobs of a value noise that wraps around, as broken up as the game's.
    let lattice = |cells: usize, seed: u32| -> Vec<f32> {
        (0..cells * cells)
            .map(|i| {
                let mut h = (i as u32).wrapping_mul(0x9e37_79b9) ^ seed;
                h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
                h ^= h >> 12;
                (h & 0xffff) as f32 / 65535.0
            })
            .collect()
    };
    let octave = |values: &[f32], cells: usize, x: usize, y: usize| {
        let s = CLOUDS as f32 / cells as f32;
        let (fx, fy) = (x as f32 / s, y as f32 / s);
        let (x0, y0) = (fx.floor() as usize % cells, fy.floor() as usize % cells);
        let (x1, y1) = ((x0 + 1) % cells, (y0 + 1) % cells);
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let (tx, ty) = (smooth(fx.fract()), smooth(fy.fract()));
        let at = |i: usize, j: usize| values[j * cells + i];
        let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
        let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
        top + (bottom - top) * ty
    };
    let (coarse, fine) = (lattice(16, 0x51ed_270b), lattice(64, 0x2f2a_9d13));
    (0..CLOUDS * CLOUDS)
        .map(|i| {
            let (x, y) = (i % CLOUDS, i / CLOUDS);
            let v = 0.75 * octave(&coarse, 16, x, y) + 0.25 * octave(&fine, 64, x, y);
            if v > 0.58 { 255 } else { 0 }
        })
        .collect()
}

/// What the faces of a registry may be made of: its blocks and its
/// objects' palettes. When it changes, the atlas is made again (and the
/// numbering of objects' materials may have moved).
pub fn materials_key(reg: &Registry) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for b in &reg.blocks {
        b.state.hash(&mut h);
    }
    for o in &reg.objects {
        o.palette.hash(&mut h);
    }
    h.finish()
}

/// The colours of the materials (see [`Atlas::colors`]): when only they
/// change (the game's blocks read), the atlas is made again, the numbering
/// stays.
pub fn colors_key(reg: &Registry) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for b in &reg.blocks {
        b.color.hash(&mut h);
    }
    for o in &reg.objects {
        for k in 0..o.palette.len() {
            o.color(k as u16).hash(&mut h);
        }
    }
    h.finish()
}

/// The shaders' side: the atlas, the materials' layers and the clouds, and
/// how the game lights, fogs and marks what it draws. Shared by the tracer
/// and the meshes, after `GLOBALS_WGSL`.
pub const LOOK_WGSL: &str = r#"
@group(2) @binding(0) var atlas: texture_2d_array<f32>;
@group(2) @binding(1) var atlas_s: sampler;
// The top, side and bottom layers of every material, and its axis.
@group(2) @binding(2) var mats: texture_2d<u32>;
// The clouds' map: one texel for 12 × 12 blocks.
@group(2) @binding(3) var cloud_map: texture_2d<f32>;
// The own colour of every material (see `Atlas::colors`), laid out as `mats`.
@group(2) @binding(4) var mat_colors: texture_2d<f32>;

// The rock under the soil: stone, deepslate under y 0.
const ROCK: u32 = 65535u;

/// The layer of the texture on a face of material `m0` turned `n`, at
/// height `y`.
fn face_layer(m0: u32, n: vec3<f32>, y: f32) -> u32 {
    var m = m0;
    if (m == ROCK) {
        m = u32(select(g.rock.x, g.rock.y, y < 0.0));
    }
    if (g.look.x < 0.5 || m == 0u || f32(m) >= g.look.w) {
        return 0u;
    }
    let l = textureLoad(mats, vec2<i32>(i32(m & 1023u), i32(m >> 10u)), 0);
    // A log lying along x or z shows its rings at its ends.
    let axis = l.w & 3u;
    var end = abs(n.y) > 0.5;
    if (axis == 1u) {
        end = abs(n.x) > 0.5;
    } else if (axis == 2u) {
        end = abs(n.z) > 0.5;
    }
    if (!end) {
        return l.y;
    }
    if (axis == 0u && n.y < -0.5) {
        return l.z;
    }
    return l.x;
}

/// The tint of the texture on the top of material `m` drawn in colour `c`
/// (sRGB): what grows there (grass, flowers, snow) over the block's own
/// colour, in linear light; none for the rock, or past the atlas.
fn top_tint(m: u32, c: vec3<f32>) -> vec3<f32> {
    if (m == ROCK || f32(m) >= g.look.w) {
        return vec3<f32>(1.0);
    }
    let own = textureLoad(mat_colors, vec2<i32>(i32(m & 1023u), i32(m >> 10u)), 0).rgb;
    return clamp(to_linear(c) / max(to_linear(own), vec3<f32>(0.004)), vec3<f32>(0.25), vec3<f32>(4.0));
}

/// The texture `t` of a side, what the biome tints of it (see `Layer`) by
/// `tint`.
fn side_tinted(t: vec4<f32>, tint: vec3<f32>) -> vec3<f32> {
    return t.rgb * mix(tint, vec3<f32>(1.0), t.a);
}

/// Where on its face a point is, as the game lays its textures: tops with
/// x across and z down, sides upright.
fn face_uv(p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    if (abs(n.y) > 0.5) {
        return fract(p.xz);
    }
    if (abs(n.x) > 0.5) {
        return vec2<f32>(fract(-p.z * n.x), 1.0 - fract(p.y));
    }
    return vec2<f32>(fract(p.x * n.z), 1.0 - fract(p.y));
}

/// A hash of a block's position, the same in the 3D views and the Render:
/// which of its turns a block takes.
fn turn_hash(c: vec3<i32>) -> u32 {
    var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 19349663u) ^ (u32(c.z) * 83492791u);
    h ^= h >> 13u;
    h *= 0x5bd1e995u;
    h ^= h >> 15u;
    return h;
}

/// `uv` on a face turned `n` of a block of material `m0` at `p`, turned and
/// mirrored as the game picks for its position among the block's turns
/// (grass, sand, stone…): tops turned, every face mirrored.
fn turned_uv(m0: u32, p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    var uv = face_uv(p, n);
    var m = m0;
    if (m == ROCK) {
        m = u32(select(g.rock.x, g.rock.y, p.y < 0.0));
    }
    if (g.look.x < 0.5 || m == 0u || f32(m) >= g.look.w) {
        return uv;
    }
    let w = textureLoad(mats, vec2<i32>(i32(m & 1023u), i32(m >> 10u)), 0).w;
    if ((w & 4u) == 0u) {
        return uv;
    }
    // On the map, not from the frame's origin, which follows the camera.
    let cell = vec3<i32>(floor(p - n * 0.01)) + vec3<i32>(i32(g.eye.w), 0, i32(g.cam_k.w));
    let code = (w >> (4u + 3u * (turn_hash(cell) >> 30u))) & 7u;
    uv = turn_uv(uv, code & 3u, (code & 4u) != 0u, abs(n.y) > 0.5);
    // Natural ground's top shifted too (`ground_shift`).
    if ((w & 8u) != 0u && n.y > 0.5) {
        uv = fract(uv + ground_shift(cell.xz));
    }
    return uv;
}

/// What multiplies the colour of the top of material `m0` at `p`: natural
/// ground's shaded in wide patches (as the Render does). For tops only
/// (`n.y > 0.5`): testing that here again as well made Windows' shader
/// compiler (DirectX 12) call itself without end, and closed the app.
fn ground_shade(m0: u32, p: vec3<f32>) -> vec3<f32> {
    var m = m0;
    if (m == ROCK) {
        m = u32(select(g.rock.x, g.rock.y, p.y < 0.0));
    }
    if (m == 0u || f32(m) >= g.look.w) {
        return vec3<f32>(1.0);
    }
    let w = textureLoad(mats, vec2<i32>(i32(m & 1023u), i32(m >> 10u)), 0).w;
    if ((w & 8u) == 0u) {
        return vec3<f32>(1.0);
    }
    let d = distance(p, g.eye.xyz);
    let origin = vec2<f32>(g.eye.w, g.cam_k.w);
    return ground_patch(p.xz + origin, d) * ground_jitter(vec2<i32>(floor(p.xz)) + vec2<i32>(origin), d);
}

/// `uv` turned `quarters` (tops only: sides stay upright) and mirrored.
fn turn_uv(uv0: vec2<f32>, quarters: u32, mirrored: bool, top: bool) -> vec2<f32> {
    var uv = uv0;
    if (mirrored) {
        uv.x = 1.0 - uv.x;
    }
    if (top) {
        if (quarters == 1u) {
            uv = vec2<f32>(1.0 - uv.y, uv.x);
        } else if (quarters == 2u) {
            uv = vec2<f32>(1.0 - uv.x, 1.0 - uv.y);
        } else if (quarters == 3u) {
            uv = vec2<f32>(uv.y, 1.0 - uv.x);
        }
    }
    return uv;
}

/// The level of detail of a texture seen `t` blocks away on a face at
/// `cosv` to the eye: a texel a pixel at most, along the face as it
/// recedes too (up to 8 times as long: a grazing face is then a little
/// soft rather than in moiré, as water and grass far off were).
fn tex_lod(t: f32, cosv: f32) -> f32 {
    let side = f32(textureDimensions(atlas).x);
    let texels = side * t * g.cam_k.z / max(cosv, 0.12);
    return clamp(log2(max(texels, 1.0e-4)), 0.0, log2(side));
}

fn texel(layer: u32, uv: vec2<f32>, lod: f32) -> vec4<f32> {
    return textureSampleLevel(atlas, atlas_s, uv, i32(layer), lod);
}

/// The game's shade of a face, in its gamma: tops full, the sides along z
/// 0.8, along x 0.6, undersides 0.5; between them on a smooth slope.
fn game_face(n: vec3<f32>) -> f32 {
    let up = max(n.y, 0.0);
    let down = max(-n.y, 0.0);
    let flat = 1.0 - up - down;
    let side = mix(0.6, 0.8, abs(n.z) / max(abs(n.x) + abs(n.z), 1.0e-4));
    return up + 0.5 * down + side * flat;
}

/// Far away, the game's fog.
fn game_fog(c: vec3<f32>, d: f32) -> vec3<f32> {
    let f = clamp((d - g.fog.x) / max(g.fog.y - g.fog.x, 1.0), 0.0, 1.0);
    return mix(c, to_linear(g.mist.rgb), max(f * g.mist.w, edge_haze()));
}

/// A face of colour `c` (linear) lit as the game lights it at noon: its
/// shade, the shadow of the corners `ao` (1: none), then the fog.
fn game_light(c: vec3<f32>, n: vec3<f32>, ao: f32, d: f32) -> vec3<f32> {
    return game_fog(c * pow(game_face(n) * ao, 2.2), d);
}

/// The game's daytime sky: its blue overhead, the fog's paler blue at the
/// horizon and below; the square sun in its glow.
fn game_sky(d: vec3<f32>) -> vec3<f32> {
    var c = mix(to_linear(g.horizon.rgb), to_linear(g.sky.rgb), smoothstep(0.0, 0.42, d.y));
    let s = g.sun.xyz;
    let k = dot(d, s);
    if (k > 0.0) {
        let a = normalize(cross(s, vec3<f32>(0.0, 1.0, 0.0)));
        let b = cross(a, s);
        let q = vec2<f32>(dot(d, a), dot(d, b)) / k;
        let m = max(abs(q.x), abs(q.y));
        let glow = 1.0 - smoothstep(0.0, 0.17, m);
        c += vec3<f32>(1.0, 0.92, 0.7) * glow * glow * 0.55;
        if (m < 0.075) {
            c = vec3<f32>(1.0, 1.0, 0.9);
        }
    }
    return c;
}

fn cloud_at(c: vec2<i32>) -> bool {
    let q = ((c % vec2<i32>(256)) + vec2<i32>(256)) % vec2<i32>(256);
    return textureLoad(cloud_map, q, 0).r > 0.5;
}

/// The game's clouds along the ray `o + t d` (from the frame's origin) up to
/// `t_max`: a layer 4 blocks thick at height `g.look.z`, in cells of 12 × 12
/// blocks; their colour and how much they hide (0: none).
fn game_clouds(o: vec3<f32>, d: vec3<f32>, t_max: f32) -> vec4<f32> {
    let h = g.look.z;
    if (h <= 0.0) {
        return vec4<f32>(0.0);
    }
    var t0 = 0.0;
    var t1 = t_max;
    if (abs(d.y) < 1.0e-5) {
        if (o.y < h || o.y > h + 4.0) {
            return vec4<f32>(0.0);
        }
    } else {
        let ta = (h - o.y) / d.y;
        let tb = (h + 4.0 - o.y) / d.y;
        t0 = max(min(ta, tb), 0.0);
        t1 = min(max(ta, tb), t_max);
    }
    if (t1 <= t0) {
        return vec4<f32>(0.0);
    }
    // In cells, in the world's own coordinates.
    let w0 = vec2<f32>(o.x + g.eye.w, o.z + g.cam_k.w) / 12.0;
    var dd = d.xz / 12.0;
    dd = select(dd, vec2<f32>(1.0e-7), abs(dd) < vec2<f32>(1.0e-7));
    let inv = 1.0 / dd;
    let step = vec2<i32>(select(-1, 1, dd.x > 0.0), select(-1, 1, dd.y > 0.0));
    var cell = vec2<i32>(floor(w0 + dd * t0));
    var t = t0;
    // In through the bottom or the top of the layer, or a side.
    var n = vec3<f32>(0.0, select(1.0, -1.0, d.y > 0.0), 0.0);
    for (var i = 0; i < 48; i++) {
        if (cloud_at(cell)) {
            var shade = 1.0;
            if (n.y < -0.5) {
                shade = 0.7;
            } else if (abs(n.x) > 0.5) {
                shade = 0.9;
            } else if (abs(n.z) > 0.5) {
                shade = 0.8;
            }
            let fade = 1.0 - clamp((t - g.fog.x) / max(g.fog.y - g.fog.x, 1.0), 0.0, 1.0);
            return vec4<f32>(vec3<f32>(pow(shade, 2.2)), 0.8 * fade);
        }
        let next = (vec2<f32>(cell + max(step, vec2<i32>(0))) - w0) * inv;
        if (next.x < next.y) {
            t = next.x;
            cell.x += step.x;
            n = vec3<f32>(-f32(step.x), 0.0, 0.0);
        } else {
            t = next.y;
            cell.y += step.y;
            n = vec3<f32>(0.0, 0.0, -f32(step.y));
        }
        if (t >= t1) {
            break;
        }
    }
    return vec4<f32>(0.0);
}

/// Whether the middle of a block `p` (from the frame's origin) is under the
/// brush: a ball, or a box for a square brush; for the map's brushes,
/// which take whole columns, the columns of its footprint at any height.
fn in_brush(p: vec3<f32>) -> bool {
    var v = p - g.brush.xyz;
    let r = g.brush.w;
    if (g.brush_n.w > 2.5) {
        v.y = 0.0;
        if (g.brush_n.w > 3.5) {
            let a = vec3<f32>(g.brush_t.x, 0.0, g.brush_t.z);
            let b = vec3<f32>(-a.z, 0.0, a.x);
            return abs(dot(v, a)) <= r && abs(dot(v, b)) <= r;
        }
        return dot(v, v) <= r * r;
    }
    if (g.brush_n.w > 1.5) {
        let n = g.brush_n.xyz;
        let a = g.brush_t.xyz;
        let b = cross(n, a);
        return abs(dot(v, a)) <= r && abs(dot(v, b)) <= r && abs(dot(v, n)) <= r;
    }
    return dot(v, v) <= r * r;
}

/// What the player's view marks on a face: the blocks the brush takes, in
/// Axiom's lavender (brighter along the edge of what it takes), and the
/// outline of the block looked at, as the game draws it. Both are laid over
/// the face as the game lays its overlays: in its gamma.
fn game_marks(c: vec3<f32>, world: vec3<f32>, n: vec3<f32>, t: f32) -> vec3<f32> {
    let b = floor(world - n * 0.01);
    var a1 = vec3<f32>(1.0, 0.0, 0.0);
    var a2 = vec3<f32>(0.0, 0.0, 1.0);
    if (abs(n.x) > 0.5) {
        a1 = vec3<f32>(0.0, 0.0, 1.0);
        a2 = vec3<f32>(0.0, 1.0, 0.0);
    } else if (abs(n.z) > 0.5) {
        a2 = vec3<f32>(0.0, 1.0, 0.0);
    }
    let q = vec2<f32>(fract(dot(world, a1)), fract(dot(world, a2)));
    // A pixel, in blocks, there.
    let px = max(t * g.cam_k.z, 0.002);
    var out = pow(c, vec3<f32>(1.0 / 2.2));
    if (g.brush.w > 0.0 && in_brush(b + 0.5)) {
        let m = b + 0.5;
        let w = 2.0 * px;
        let edge = (q.x < w && !in_brush(m - a1)) || (q.x > 1.0 - w && !in_brush(m + a1)) || (q.y < w && !in_brush(m - a2)) || (q.y > 1.0 - w && !in_brush(m + a2));
        out = mix(out, vec3<f32>(0.74, 0.7, 1.0), select(0.2, 0.85, edge));
    }
    if (g.pick.w > 0.5 && all(b == g.pick.xyz)) {
        let e = min(min(q.x, 1.0 - q.x), min(q.y, 1.0 - q.y));
        let k = 1.0 - smoothstep(px * 1.1, px * 2.1, e);
        out *= 1.0 - 0.65 * k;
    }
    return pow(out, vec3<f32>(2.2));
}
"#;

/// The resource pack the tests read with the game: MASSIF_TEXTURE_PACK's,
/// or for `synthetic` one made from the game's own block textures at 64 ×
/// 64, each pixel 4 × 4 with a darker rim so that the larger size shows
/// (no pack is shipped with Massif's tests). None without the game.
#[cfg(test)]
pub fn test_pack() -> Option<std::path::PathBuf> {
    let wanted = std::env::var_os("MASSIF_TEXTURE_PACK")?;
    if wanted != "synthetic" {
        return Some(std::path::PathBuf::from(wanted));
    }
    let jar = massif_assets::find_jars().into_iter().next()?;
    let dir = std::env::temp_dir().join(format!("massif-synthetic-64x-{}", std::process::id()));
    let block = dir.join("assets/minecraft/textures/block");
    if block.join("stone.png").is_file() {
        return Some(dir);
    }
    std::fs::create_dir_all(&block).ok()?;
    std::fs::write(dir.join("pack.mcmeta"), br#"{"pack":{"pack_format":46,"description":"The game's textures, 4 x 4 a pixel"}}"#).ok()?;
    let archive = massif_assets::zip::Archive::open(&jar.path).ok()?;
    let prefix = "assets/minecraft/textures/block/";
    let names: Vec<String> = archive.names().filter(|n| n.starts_with(prefix) && (n.ends_with(".png") || n.ends_with(".mcmeta"))).map(str::to_owned).collect();
    for name in names {
        let Some(Ok(bytes)) = archive.read(&name) else { continue };
        let out = block.join(&name[prefix.len()..]);
        if name.ends_with(".mcmeta") {
            std::fs::write(out, bytes).ok()?;
            continue;
        }
        let Ok(img) = image::load_from_memory(&bytes) else { continue };
        let img = img.to_rgba8();
        let big = image::RgbaImage::from_fn(img.width() * 4, img.height() * 4, |x, y| {
            let mut p = *img.get_pixel(x / 4, y / 4);
            if x % 4 == 0 || y % 4 == 0 {
                for c in &mut p.0[..3] {
                    *c = (*c as u32 * 3 / 4) as u8;
                }
            }
            p
        });
        big.save(out).ok()?;
    }
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_takes_its_texture_at_its_age() {
        assert_eq!(at_age("minecraft:wheat[age=7]", "block/wheat_stage0").as_deref(), Some("block/wheat_stage7"));
        assert_eq!(at_age("minecraft:carrots[age=3]", "block/carrots_stage0").as_deref(), Some("block/carrots_stage1"));
        assert_eq!(at_age("minecraft:nether_wart[age=3]", "block/nether_wart_stage0").as_deref(), Some("block/nether_wart_stage2"));
        assert_eq!(at_age("minecraft:wheat", "block/wheat_stage0"), None);
        assert_eq!(at_age("minecraft:poppy", "block/poppy"), None);
    }

    #[test]
    fn mips_average_in_linear_light() {
        let mut layer = vec![0u8; SIDE * SIDE * 4];
        // Half white, half black, opaque.
        for (i, p) in layer.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i % 2 == 0 { 255 } else { 0 };
            *p = [v, v, v, 255];
        }
        let chain = mip_chain(&layer, SIDE);
        assert_eq!(chain.len(), 5, "16, 8, 4, 2 and 1 pixels across");
        assert_eq!(chain.iter().map(Vec::len).collect::<Vec<_>>(), [1024, 256, 64, 16, 4]);
        // Half the light: 186 in sRGB, not 128.
        let one = &chain[4];
        assert!((one[0] as i32 - 186).abs() <= 1, "{one:?}");
        assert_eq!(one[3], 255);
    }

    /// A pack's layers too large for the budget are halved until they fit,
    /// and say from what side; the game's size is never made smaller.
    #[test]
    fn large_textures_are_made_to_fit() {
        // 100 layers of 128 take 8.5 MB with their levels; 3 MB holds 64.
        assert_eq!(fitted(128, 100, 3 << 20), (64, Some(128)));
        assert_eq!(fitted(128, 100, BUDGET), (128, None));
        assert_eq!(fitted(SIDE, 100, 1), (SIDE, None));
    }

    #[test]
    fn the_grass_over_a_side_is_the_biomes_to_tint() {
        let dirt = [100u8, 80, 60, 255].repeat(SIDE * SIDE);
        // Grass, grey, on the top row only.
        let over = Texture { width: 16, height: 16, rgba: (0..256).flat_map(|i| if i < 16 { [200, 200, 200, 255] } else { [0; 4] }).collect() };
        let l = lay_over(dirt, &over, [0x91, 0xbd, 0x59], SIDE);
        assert_eq!(l[..4], [113, 148, 69, 0], "the plains' grass, the biome's to tint");
        assert_eq!(l[16 * 4..17 * 4], [100, 80, 60, 255], "the dirt under it, as it is");
    }

    #[test]
    fn clouds_are_patches() {
        let map = clouds(None);
        assert_eq!(map.len(), CLOUDS * CLOUDS);
        let share = map.iter().filter(|&&v| v > 0).count() as f32 / map.len() as f32;
        assert!((0.15..0.5).contains(&share), "{share}");
    }
}
