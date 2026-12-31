//! A worn rock laid in blocks: each block's material by where it is on the
//! form (an open face, a top, a soft bed, a crack, the damp foot), its shape
//! by how much of it the weather left (whole, a slab, stairs), then what
//! grows and falls on it.

use super::split::Draw;
use super::weather::{HALF, Lattice, Mass};
use crate::objects::ObjectDef;
use serde::{Deserialize, Serialize};

/// A block and the shapes it is cut in: its own, or those of the nearest in
/// colour, or none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Family {
    pub block: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stairs: Option<String>,
    /// The block whose name its smaller parts go by, where a mod cuts it in
    /// them: `<name>_vertical_slab`, `_vertical_quarter`, `_vertical_corner`,
    /// `_eighth_slab`, `_quarter_slab` and `_corner_slab`, as Conquest
    /// Reforged does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<String>,
}

impl Family {
    /// `block` of the game, cut as `shapes` is.
    pub fn new(block: &str, shapes: &str) -> Self {
        Family { block: format!("minecraft:{block}"), slab: Some(format!("minecraft:{shapes}_slab")), stairs: Some(format!("minecraft:{shapes}_stairs")), parts: None }
    }

    /// One that comes whole only.
    pub fn whole(block: &str) -> Self {
        Family { block: format!("minecraft:{block}"), slab: None, stairs: None, parts: None }
    }
}

/// Blocks by weight, in patches some blocks wide.
pub type Mix = Vec<(Family, u16)>;

/// What a rock is laid in, by the place on it. Another set of blocks (a
/// mod's) is another palette.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    /// The open faces, and the heart of the rock.
    pub face: Mix,
    /// Its soft beds.
    pub soft: Mix,
    /// Tops, bleached or grown with lichen.
    pub top: Mix,
    /// Nooks, open joints, the streaks where water runs down.
    pub crack: Mix,
    /// The damp foot.
    pub foot: Mix,
    /// Its blocks grown over with moss.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mossy: Option<Family>,
}

/// What lies on a rock, each 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Dress {
    pub moss: f32,
    pub snow: f32,
    /// Dark streaks down the steep faces.
    pub streaks: f32,
    /// Each bed its own block, rather than patches.
    pub beds: bool,
    /// Thin points are kept; otherwise lone blocks and pits are smoothed.
    pub points: bool,
    /// How many stones lie against its foot, 0 to 1, and in what soil.
    pub fallen: f32,
    pub soil: &'static [&'static str],
}

// The shapes of a block, by which of its eighths are full: x, then z, then y.
pub(super) const EMPTY: u8 = 0;
pub(super) const FULL: u8 = 1;
const SLAB: u8 = 2;
const SLAB_TOP: u8 = 3;
/// Stairs: this plus the way they climb (north, east, south, west) plus 4
/// for those upside down.
const STAIRS: u8 = 4;

/// A part of a block: this plus its place in [`PARTS`].
const PART: u8 = 12;

/// The parts a mod cuts its blocks in: the eighths each fills, the end of its
/// name, its state.
const PARTS: [(u8, &str, &str); 36] = {
    // The four corners seen from above, by the way that turns the part there.
    const NW: u8 = 1;
    const NE: u8 = 2;
    const SW: u8 = 4;
    const SE: u8 = 8;
    const ALL: u8 = 15;
    const fn tall(b: u8) -> u8 {
        b | b << 4
    }
    [
        (tall(SW | SE), "vertical_slab", "facing=north,layer=4"),
        (tall(NW | SW), "vertical_slab", "facing=east,layer=4"),
        (tall(NW | NE), "vertical_slab", "facing=south,layer=4"),
        (tall(NE | SE), "vertical_slab", "facing=west,layer=4"),
        (tall(NW), "vertical_quarter", "facing=south,layer=4"),
        (tall(NE), "vertical_quarter", "facing=west,layer=4"),
        (tall(SE), "vertical_quarter", "facing=north,layer=4"),
        (tall(SW), "vertical_quarter", "facing=east,layer=4"),
        (tall(ALL ^ NW), "vertical_corner", "facing=north,layer=4"),
        (tall(ALL ^ NE), "vertical_corner", "facing=east,layer=4"),
        (tall(ALL ^ SE), "vertical_corner", "facing=south,layer=4"),
        (tall(ALL ^ SW), "vertical_corner", "facing=west,layer=4"),
        (NW, "eighth_slab", "facing=south,type=bottom"),
        (NE, "eighth_slab", "facing=west,type=bottom"),
        (SE, "eighth_slab", "facing=north,type=bottom"),
        (SW, "eighth_slab", "facing=east,type=bottom"),
        (NW << 4, "eighth_slab", "facing=south,type=top"),
        (NE << 4, "eighth_slab", "facing=west,type=top"),
        (SE << 4, "eighth_slab", "facing=north,type=top"),
        (SW << 4, "eighth_slab", "facing=east,type=top"),
        (NW | NE, "quarter_slab", "facing=south,layer=2,type=bottom"),
        (NE | SE, "quarter_slab", "facing=west,layer=2,type=bottom"),
        (SE | SW, "quarter_slab", "facing=north,layer=2,type=bottom"),
        (SW | NW, "quarter_slab", "facing=east,layer=2,type=bottom"),
        ((NW | NE) << 4, "quarter_slab", "facing=south,layer=2,type=top"),
        ((NE | SE) << 4, "quarter_slab", "facing=west,layer=2,type=top"),
        ((SE | SW) << 4, "quarter_slab", "facing=north,layer=2,type=top"),
        ((SW | NW) << 4, "quarter_slab", "facing=east,layer=2,type=top"),
        (ALL ^ SE, "corner_slab", "facing=south,type=bottom"),
        (ALL ^ SW, "corner_slab", "facing=west,type=bottom"),
        (ALL ^ NW, "corner_slab", "facing=north,type=bottom"),
        (ALL ^ NE, "corner_slab", "facing=east,type=bottom"),
        ((ALL ^ SE) << 4, "corner_slab", "facing=south,type=top"),
        ((ALL ^ SW) << 4, "corner_slab", "facing=west,type=top"),
        ((ALL ^ NW) << 4, "corner_slab", "facing=north,type=top"),
        ((ALL ^ NE) << 4, "corner_slab", "facing=east,type=top"),
    ]
};

const WAYS: [(i32, i32, &str); 4] = [(0, -1, "north"), (1, 0, "east"), (0, 1, "south"), (-1, 0, "west")];
const TURNS: [&str; 5] = ["straight", "inner_left", "inner_right", "outer_left", "outer_right"];

/// The eighths stairs fill, by the way they climb, upside down, their turn.
const fn stairs(way: usize, over: bool, turn: usize) -> u8 {
    let mut bits = if over { 0xF0u8 } else { 0x0F };
    let mut k = 0;
    while k < 4 {
        let (x, z) = ((k & 1) * 2 - 1, (k >> 1) * 2 - 1);
        let (wx, wz) = (WAYS[way].0, WAYS[way].1);
        // Ahead, and to the left of one climbing.
        let ahead = x * wx + z * wz > 0;
        let left = x * wz - z * wx > 0;
        let on = match turn {
            0 => ahead,
            1 => ahead || left,
            2 => ahead || !left,
            3 => ahead && left,
            _ => ahead && !left,
        };
        if on {
            bits |= 1 << (k + if over { 0 } else { 4 });
        }
        k += 1;
    }
    bits
}

fn eighths(shape: u8, turn: usize) -> u8 {
    match shape {
        EMPTY => 0,
        FULL => 0xFF,
        SLAB => 0x0F,
        SLAB_TOP => 0xF0,
        s if s >= PART => PARTS[(s - PART) as usize].0,
        s => stairs(((s - STAIRS) & 3) as usize, s - STAIRS >= 4, turn),
    }
}

/// Blocks in a box, one on the ground at height 0.
pub(super) struct Blocks {
    pub n: [i32; 3],
    pub shape: Vec<u8>,
}

impl Blocks {
    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && z >= 0 && x < self.n[0] && y < self.n[1] && z < self.n[2]).then(|| (x + self.n[0] * (z + self.n[2] * y)) as usize)
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        self.at(x, y, z).map_or(EMPTY, |i| self.shape[i])
    }

    /// How stairs of `shape` turn there, as the game turns them by those
    /// before and behind them: what it would make of them is what is laid.
    fn turn(&self, [x, y, z]: [i32; 3], shape: u8) -> usize {
        if !(STAIRS..PART).contains(&shape) {
            return 0;
        }
        let (way, half) = ((shape - STAIRS) & 3, (shape - STAIRS) & 4);
        let next = |w: u8| {
            let (dx, dz, _) = WAYS[(w & 3) as usize];
            let s = self.get(x + dx, y, z + dz);
            ((STAIRS..PART).contains(&s) && (s - STAIRS) & 4 == half).then(|| (s - STAIRS) & 3)
        };
        let free = |w: u8| next(w) != Some(way);
        if let Some(f) = next(way)
            && f & 1 != way & 1
            && free(f + 2)
        {
            return if f == (way + 3) & 3 { 3 } else { 4 };
        }
        if let Some(f) = next(way + 2)
            && f & 1 != way & 1
            && free(f)
        {
            return if f == (way + 3) & 3 { 1 } else { 2 };
        }
        0
    }

    /// The shape nearest to what is left of a block: whole or none as it
    /// `was`, a slab or stairs, those as if they could turn any way if
    /// `any`, or as those beside them turn them.
    fn fit(&self, p: [i32; 3], of: &[f32; 8], over: bool, was: u8, any: bool) -> u8 {
        let miss = |bits: u8| -> f32 { (0..8).map(|k| (of[k] - (bits >> k & 1) as f32).abs()).sum() };
        let mut best = (miss(eighths(was, 0)) - 0.05, was);
        let slab = if over { SLAB_TOP } else { SLAB };
        if miss(eighths(slab, 0)) < best.0 {
            best = (miss(eighths(slab, 0)), slab);
        }
        for s in (STAIRS..STAIRS + 4).map(|s| if over { s + 4 } else { s }) {
            let e = if any { (0..5).map(|t| miss(eighths(s, t))).fold(9.0, f32::min) } else { miss(eighths(s, self.turn(p, s))) } + 0.12;
            if e < best.0 {
                best = (e, s);
            }
        }
        best.1
    }

    /// The shape or the part nearest to what is left of a block.
    fn cut(&self, p: [i32; 3], of: &[f32; 8]) -> u8 {
        let miss = |bits: u8| -> f32 { (0..8).map(|k| (of[k] - (bits >> k & 1) as f32).abs()).sum() };
        // (The plainer first: another must be nearer by something.)
        let plain = [EMPTY, FULL, SLAB, SLAB_TOP].into_iter().map(|s| (miss(eighths(s, 0)), s));
        let parts = (0..PARTS.len() as u8).map(|k| (miss(PARTS[k as usize].0) + 0.1, PART + k));
        let turned = (STAIRS..PART).map(|s| (miss(eighths(s, self.turn(p, s))) + 0.2, s));
        plain.chain(parts).chain(turned).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(EMPTY, |b| b.1)
    }

    /// Closes the notches one block wide and takes off the ribs one block
    /// wide: a plane a few degrees off the blocks is full of both, and rock
    /// has neither. Spikes keep their points.
    pub fn smooth(&mut self, points: bool) {
        const SIX: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0), (0, -1, 0)];
        use rayon::prelude::*;
        let n = self.n;
        for round in 0..6 {
            let fill = round % 2 == 0;
            if !fill && points {
                continue;
            }
            let from = if fill { EMPTY } else { FULL };
            let changes = |(y, z, x): (i32, i32, i32)| {
                if self.get(x, y, z) != from {
                    return None;
                }
                let full = SIX.map(|d| self.get(x + d.0, y + d.1, z + d.2) == FULL);
                let count = full.iter().filter(|f| **f).count();
                let change = if fill {
                    count >= 4 || !points && count >= 2 && (full[0] && full[1] || full[2] && full[3])
                } else {
                    count < 3 || !full[0] && !full[1] || !full[2] && !full[3]
                };
                change.then(|| self.at(x, y, z).unwrap())
            };
            let there: Vec<usize> = (0..n[1]).into_par_iter().flat_map_iter(|y| (0..n[2]).flat_map(move |z| (0..n[0]).map(move |x| (y, z, x))).filter_map(changes)).collect();
            // (Only filled, what was not filled now will not be the next time.)
            if points && there.is_empty() {
                return;
            }
            there.into_iter().for_each(|i| self.shape[i] = if fill { FULL } else { EMPTY });
        }
    }

    fn state(&self, f: &Family, p: [i32; 3], shape: u8) -> String {
        match shape {
            SLAB | SLAB_TOP if f.parts.is_some() => format!("{}[layers=4,type={}]", f.slab.as_deref().unwrap_or(&f.block), if shape == SLAB { "bottom" } else { "top" }),
            SLAB | SLAB_TOP => format!("{}[type={}]", f.slab.as_deref().unwrap_or(&f.block), if shape == SLAB { "bottom" } else { "top" }),
            s if s >= PART => {
                let (_, end, state) = PARTS[(s - PART) as usize];
                f.parts.as_ref().map_or_else(|| f.block.clone(), |n| format!("{n}_{end}[{state}]"))
            }
            s if s >= STAIRS => format!("{}[facing={},half={},shape={}]", f.stairs.as_deref().unwrap_or(&f.block), WAYS[((s - STAIRS) & 3) as usize].2, if s - STAIRS >= 4 { "top" } else { "bottom" }, TURNS[self.turn(p, s)]),
            _ => f.block.clone(),
        }
    }
}

/// One of a mix, by `t` from 0 to 1.
pub(super) fn pick(mix: &Mix, t: f32) -> &Family {
    let all: u32 = mix.iter().map(|m| m.1 as u32).sum();
    let mut left = (t.clamp(0.0, 0.9999) * all as f32) as u32;
    for (f, w) in mix {
        if left < *w as u32 {
            return f;
        }
        left -= *w as u32;
    }
    &mix[0].0
}

/// Lays the rock of `m` in blocks: an object standing at the middle of the
/// box, its foot where the ground's top is.
pub(super) fn lay(m: &Mass, pal: &Palette, how: &Dress, seed: u64, name: &str) -> ObjectDef {
    let n = m.n.map(|v| (v as f32 * m.step) as i32);
    // (Cells of half a block, or wider, with what lies between them.)
    let halves = m.step == HALF;
    let mut b = Blocks { n, shape: vec![EMPTY; (n[0] * n[1] * n[2]) as usize] };
    let shaped = pal.face.iter().chain(&pal.soft).chain(&pal.top).chain(&pal.crack).chain(&pal.foot).all(|(f, _)| f.slab.is_some() && f.stairs.is_some());
    // In parts of half a block every way, where all its blocks have them.
    let fine = shaped && pal.face.iter().chain(&pal.soft).chain(&pal.top).chain(&pal.crack).chain(&pal.foot).map(|(f, _)| f).chain(&pal.mossy).all(|f| f.parts.is_some());
    let plain = if halves { Vec::new() } else { m.plain() };
    let part = |x: i32, y: i32, z: i32| -> [f32; 8] {
        if halves {
            return std::array::from_fn(|k| m.rock[m.at(x as usize * 2 + (k & 1), y as usize * 2 + (k >> 2), z as usize * 2 + (k >> 1 & 1))]);
        }
        let p = [x, y, z].map(|v| v as f32);
        let c = m.cell(p.map(|v| v + 0.5));
        if plain[c] {
            return [m.rock[c]; 8];
        }
        std::array::from_fn(|k| m.between(&m.rock, [p[0] + 0.25 + 0.5 * (k & 1) as f32, p[1] + 0.25 + 0.5 * (k >> 2) as f32, p[2] + 0.25 + 0.5 * (k >> 1 & 1) as f32]))
    };
    let every = || (0..n[1]).flat_map(move |y| (0..n[2]).flat_map(move |z| (0..n[0]).map(move |x| [x, y, z])));
    let crowd = m.crowd(3);
    // Which way the surface looks there, as a whole: up is 1 on a level top,
    // −1 on an underside.
    let lie = |p: [i32; 3]| -> [f32; 3] {
        let c = p.map(|v| v * 2);
        let read = |k: usize, by: i32| {
            if !halves {
                let mut q = p.map(|v| v as f32 + 0.5);
                q[k] = (q[k] + (by as f32 - 0.5) * m.step).max(0.0);
                return m.between(&crowd, q);
            }
            let mut q = c;
            q[k] = (c[k] + by).clamp(0, m.n[k] as i32 - 1);
            crowd[m.at(q[0] as usize, q[1] as usize, q[2] as usize)]
        };
        let g = [0, 1, 2].map(|k| read(k, -1) - read(k, 2));
        let long = super::dot(g, g).sqrt().max(1e-4);
        g.map(|v| v / long)
    };
    // Whole blocks, and those the surface goes through.
    let mut cut: Vec<([i32; 3], [f32; 8])> = {
        use rayon::prelude::*;
        let wide = n[0] as usize;
        b.shape.par_chunks_mut(wide * n[2] as usize).enumerate().flat_map_iter(|(y, layer)| {
            let mut cut = Vec::new();
            for (i, shape) in layer.iter_mut().enumerate() {
                let p = [i % wide, y, i / wide].map(|v| v as i32);
                let of = part(p[0], p[1], p[2]);
                let sum: f32 = of.iter().sum();
                if sum >= if shaped { 4.0 } else { 3.8 } {
                    *shape = FULL;
                }
                if shaped && sum > 0.9 && sum <= 7.4 {
                    cut.push((p, of));
                }
            }
            cut
        }).collect()
    };
    if fine {
        for &(p, of) in &cut {
            let i = b.at(p[0], p[1], p[2]).unwrap();
            // (Stairs turn by those beside them, laid before.)
            b.shape[i] = b.cut(p, &of);
        }
        for &(p, of) in &cut {
            let i = b.at(p[0], p[1], p[2]).unwrap();
            if (STAIRS..PART).contains(&b.shape[i]) {
                b.shape[i] = b.cut(p, &of);
            }
        }
        cut.clear();
    } else {
        b.smooth(how.points);
    }
    // A step of the form is finished by a slab or stairs, on the rock and
    // open to the sky (or the other way up under an overhang); one in the
    // middle of a face would only be a hole.
    let mut steps: Vec<([i32; 3], [f32; 8], bool, u8)> = Vec::new();
    for round in 0..3 {
        if round == 0 {
            for &(p @ [x, y, z], of) in &cut {
                let (under, over) = (b.get(x, y - 1, z), b.get(x, y + 1, z));
                let up = lie(p)[1];
                let hangs = over == FULL && under == EMPTY && up < -0.25;
                if hangs || under == FULL && over == EMPTY && up > 0.12 {
                    steps.push((p, of, hangs, b.get(x, y, z)));
                    // (What is over it will not stand on half a block.)
                    let i = b.at(x, y, z).unwrap();
                    b.shape[i] = b.fit(p, &of, hangs, b.shape[i], true);
                }
            }
        } else {
            for &(p, ref of, hangs, was) in &steps {
                let i = b.at(p[0], p[1], p[2]).unwrap();
                b.shape[i] = b.fit(p, of, hangs, was, false);
            }
        }
    }
    hold(&mut b, -m.from[1], 7, !halves);
    // The material by the place.
    let (patches, wet, green) = (Lattice::new(seed ^ 0x7061, 4.6), Lattice::new(seed ^ 0x7765, 1.0), Lattice::new(seed ^ 0x6772, 6.5));
    let mut out = Laid { n, palette: vec!["minecraft:air".into()], blocks: vec![0; b.shape.len()] };
    // (Tops open to the sky: where a column of rock ends.)
    let ground = -m.from[1];
    let tall = (b.n[1] - ground) as f32;
    // (What its heart is laid in, once it was.)
    let mut heart = None;
    for p @ [x, y, z] in every() {
        let shape = b.get(x, y, z);
        if shape == EMPTY {
            continue;
        }
        let world = [x + m.from[0], y + m.from[1], z + m.from[2]].map(|v| v as f32 + 0.5);
        let open = shape != FULL || WAYS.iter().any(|w| b.get(x + w.0, y, z + w.1) != FULL) || b.get(x, y + 1, z) != FULL || b.get(x, y - 1, z) != FULL;
        if !open && let Some(k) = heart {
            let i = b.at(x, y, z).unwrap();
            out.blocks[i] = k;
            continue;
        }
        let family = if !open || y < ground - 1 {
            &pal.face[0].0
        } else {
            let mean = |of: &[f32]| if !halves { m.between(of, p.map(|v| v as f32 + 0.5)) } else { (0..8).map(|k| of[m.at(x as usize * 2 + (k & 1), y as usize * 2 + (k >> 2), z as usize * 2 + (k >> 1 & 1))]).sum::<f32>() / 8.0 };
            let (full, soft) = (mean(&crowd), mean(&m.soft));
            let above = b.get(x, y + 1, z);
            let steep = above != EMPTY;
            let high = y - ground;
            // Sheltered: an open joint, a nook.
            let nook = shape == FULL && (mean(&m.joint) > 0.45 && full > 0.5 || full > 0.88);
            let streak = how.streaks > 0.0 && steep && wet.get([world[0] * 0.55, world[1] * 0.07, world[2] * 0.55]) > 1.0 - how.streaks;
            let base = if soft > 0.5 {
                &pal.soft
            } else if nook || streak {
                &pal.crack
            } else if high < 1 && b.n[1] - ground > 8 && how.beds {
                &pal.foot
            } else if !steep && full < 0.62 && how.beds {
                &pal.top
            } else {
                &pal.face
            };
            // Each bed is of its own; a rock without any, in patches.
            let bed = m.bed[m.cell(p.map(|v| v as f32))];
            // Pale where the weather has washed it, on tops and edges; dark
            // where the wet stays, in hollows, under it and at its foot.
            let looks = lie(p);
            let tone = 0.42 - 0.30 * looks[1] + 1.5 * (full - 0.5) + 0.35 * (1.0 - high as f32 / (tall * 0.35)).max(0.0) + 0.42 * patches.get(world) + 0.12 * wet.get(world);
            let t = if how.beds { (crate::caves::noise::hash3(seed, bed as i32, 7, 7) >> 40) as f32 / 16777216.0 } else { tone };
            // Moss on tops and in nooks, on the side the sun does not dry
            // (north), and up from the foot.
            let shade = -0.3 * looks[2];
            let grown = how.moss * 0.95 - 0.85 + shade + 0.34 * (1.0 - high as f32 / (tall * 0.3)).max(0.0) * (tall / 8.0).min(1.0) + 0.5 * looks[1].max(0.0).powi(2) + if nook { 0.15 } else { 0.0 };
            match &pal.mossy {
                Some(f) if how.moss > 0.0 && 0.6 * green.get(world) < grown => f,
                _ => pick(base, t),
            }
        };
        let k = out.name(b.state(family, p, shape));
        let i = b.at(x, y, z).unwrap();
        out.blocks[i] = k;
        if !open {
            heart = Some(k);
        }
    }
    out.bank(&b, pal, how, ground, seed, m.from);
    out.dress(&b, how, ground, seed, m.from, &lie);
    out.object(ground, m.from, name)
}

/// Leaves only what holds: the pieces of the rock that go into the ground
/// and are at least one part in `share` of the largest. `whole`: each block is
/// taken as a whole one, which is as good where they all are, and takes an
/// eighth of the room.
pub(super) fn hold(b: &mut Blocks, ground: i32, share: usize, whole: bool) {
    if whole {
        let keep = held(b.n, b.shape.iter().map(|&s| s != EMPTY).collect(), ground - 2, share);
        b.shape.iter_mut().zip(keep).filter(|(_, k)| !k).for_each(|(s, _)| *s = EMPTY);
        return;
    }
    let n = b.n.map(|v| v * 2);
    let at = |x: i32, y: i32, z: i32| (x + n[0] * (z + n[2] * y)) as usize;
    let mut full = vec![false; (n[0] * n[1] * n[2]) as usize];
    for y in 0..b.n[1] {
        for z in 0..b.n[2] {
            for x in 0..b.n[0] {
                let s = b.get(x, y, z);
                if s != EMPTY {
                    let bits = eighths(s, b.turn([x, y, z], s));
                    (0..8).filter(|k| bits >> k & 1 == 1).for_each(|k| full[at(x * 2 + (k & 1), y * 2 + (k >> 2), z * 2 + (k >> 1 & 1))] = true);
                }
            }
        }
    }
    let stays = held(n, full, ground * 2 - 4, share);
    for y in 0..b.n[1] {
        for z in 0..b.n[2] {
            for x in 0..b.n[0] {
                let i = b.at(x, y, z).unwrap();
                if b.shape[i] != EMPTY && !(0..8).any(|k| stays[at(x * 2 + (k & 1), y * 2 + (k >> 2), z * 2 + (k >> 1 & 1))]) {
                    b.shape[i] = EMPTY;
                }
            }
        }
    }
}

/// Which cells of a box of `n` hold: those of the pieces of `full` that go
/// down to `deep` and are at least one part in `share` of the largest, and all
/// of the largest.
fn held(n: [i32; 3], full: Vec<bool>, deep: i32, share: usize) -> Vec<bool> {
    let at = |x: i32, y: i32, z: i32| (x + n[0] * (z + n[2] * y)) as usize;
    let mut piece = vec![0u16; full.len()];
    let mut sizes: Vec<(usize, i32)> = vec![(0, 0)];
    let mut todo = Vec::new();
    for start in 0..full.len() {
        if !full[start] || piece[start] != 0 || sizes.len() > 60000 {
            continue;
        }
        let id = sizes.len() as u16;
        let (mut size, mut low) = (0, i32::MAX);
        piece[start] = id;
        todo.push(start);
        while let Some(i) = todo.pop() {
            let (x, z, y) = (i as i32 % n[0], i as i32 / n[0] % n[2], i as i32 / (n[0] * n[2]));
            size += 1;
            low = low.min(y);
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let q = [x + dx, y + dy, z + dz];
                if (0..3).all(|k| q[k] >= 0 && q[k] < n[k]) {
                    let j = at(q[0], q[1], q[2]);
                    if full[j] && piece[j] == 0 {
                        piece[j] = id;
                        todo.push(j);
                    }
                }
            }
        }
        sizes.push((size, low));
    }
    let most = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    let stays: Vec<bool> = sizes.iter().map(|&(size, low)| size == most || (size.saturating_mul(share) > most && low <= deep)).collect();
    piece.into_iter().map(|p| stays[p as usize]).collect()
}

/// The states laid, by block of the box.
pub(super) struct Laid {
    pub n: [i32; 3],
    pub palette: Vec<String>,
    pub blocks: Vec<u16>,
}

impl Laid {
    pub fn name(&mut self, state: String) -> u16 {
        // (A few tens at most.)
        self.palette.iter().position(|p| *p == state).unwrap_or_else(|| { self.palette.push(state); self.palette.len() - 1 }) as u16
    }

    /// Moss, ferns and snow on the tops open to the sky.
    /// Soil gathered against the foot, in runs, and stones that came off.
    /// Each goes down as far as the ground may fall away there.
    fn bank(&mut self, b: &Blocks, pal: &Palette, how: &Dress, ground: i32, seed: u64, from: [i32; 3]) {
        if how.fallen <= 0.0 {
            return;
        }
        let run = Lattice::new(seed ^ 0x6261, 4.2);
        let d = Draw::new(seed, 0x6261);
        let near = |x: i32, z: i32, r: i32| (-r..=r).any(|i| (-r..=r).any(|j| i * i + j * j <= r * r + 1 && b.get(x + i, ground, z + j) != EMPTY));
        for z in 1..b.n[2] - 1 {
            for x in 1..b.n[0] - 1 {
                let (luck, which) = (d.f(), d.f());
                if b.get(x, ground, z) != EMPTY || !near(x, z, 2) {
                    continue;
                }
                let v = run.get([(x + from[0]) as f32, 0.0, (z + from[2]) as f32]);
                let by = near(x, z, 1);
                // (Earth lies flush with the ground: over it, it would stand in
                // pillars where the ground falls away.)
                let soil = !how.soil.is_empty() && by && v > 0.30 - 0.4 * how.fallen && luck >= how.fallen * 0.2;
                let top = if soil { ground - 1 } else { ground };
                let name: String = if soil {
                    how.soil[(which * how.soil.len() as f32) as usize % how.soil.len()].into()
                } else if luck < how.fallen * if by { 0.22 } else { 0.10 } {
                    let f = pick(&pal.face, 0.3 + 0.6 * which);
                    let shape = if luck < how.fallen * 0.04 { FULL } else if which < 0.6 { SLAB } else { STAIRS + (which * 97.0) as u8 % 4 };
                    if f.slab.is_none() || f.stairs.is_none() { f.block.clone() } else { b.state(f, [x, ground, z], shape) }
                } else {
                    continue;
                };
                let whole = if name.contains("[type") || name.contains("[facing") { pal.face[0].0.block.clone() } else { name.clone() };
                let out = ((x + from[0]) as f32).hypot((z + from[2]) as f32);
                let deep = (out * 0.6).ceil() as i32 + 1;
                for y in (ground - deep).max(0)..=top {
                    let i = b.at(x, y, z).unwrap();
                    // (Half a block under it would leave it in the air.)
                    if b.shape[i] != FULL {
                        self.blocks[i] = self.name(if y == top { name.clone() } else if whole.contains("grass_block") { "minecraft:coarse_dirt".into() } else { whole.clone() });
                    }
                }
            }
        }
    }

    fn dress(&mut self, b: &Blocks, how: &Dress, ground: i32, seed: u64, from: [i32; 3], lie: &dyn Fn([i32; 3]) -> [f32; 3]) {
        if how.moss <= 0.0 && how.snow <= 0.0 {
            return;
        }
        let noise = Lattice::new(seed ^ 0x6d6f, 3.9);
        let d = Draw::new(seed, 0x6d73);
        // The height each column ends at, in eighths of a block.
        let ends: Vec<i32> = (0..b.n[2]).flat_map(|z| (0..b.n[0]).map(move |x| (x, z))).map(|(x, z)| {
            (0..b.n[1]).rev().find(|&y| b.get(x, y, z) != EMPTY).map_or(-999, |y| {
                let s = b.get(x, y, z);
                let top = eighths(s, b.turn([x, y, z], s)) >> 4;
                y * 8 + 4 + top.count_ones() as i32
            })
        }).collect();
        let end = |x: i32, z: i32| if x < 0 || z < 0 || x >= b.n[0] || z >= b.n[2] { -999 } else { ends[(x + z * b.n[0]) as usize] };
        for z in 0..b.n[2] {
            for x in 0..b.n[0] {
                let e = end(x, z);
                let luck = d.f();
                let y = (e - 1).div_euclid(8);
                if e < 0 || y < ground || y + 1 >= b.n[1] {
                    continue;
                }
                // How many of the eight round it are about as high.
                let level = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))).filter(|&(i, j)| (end(x + i, z + j) - e).abs() <= 6 || end(x + i, z + j) > e).count() as f32 / 9.0;
                let v = noise.get([(x + from[0]) as f32, 0.0, (z + from[2]) as f32]);
                let whole = b.get(x, y, z) == FULL;
                if how.snow > 0.0 {
                    if level < 0.75 - 0.45 * how.snow || v * 0.4 > how.snow * 1.3 - 0.35 + (level - 0.6) {
                        continue;
                    }
                    let deep = (1.0 + how.snow * 3.5 * level * level + v).round().max(1.0) as i32;
                    // On a slab or stairs it fills the block they leave.
                    let (at, layers) = if whole { (y + 1, deep) } else if b.get(x, y - 1, z) == FULL { (y, (e - y * 8 + deep - 1).min(8)) } else { continue };
                    let k = self.name(if layers >= 8 { "minecraft:snow_block".into() } else { format!("minecraft:snow[layers={layers}]") });
                    let i = b.at(x, at, z).unwrap();
                    self.blocks[i] = k;
                } else if whole {
                    // Soil gathers where the rock as a whole lies level, not
                    // on every step of a steep side.
                    let flat = lie([x, y, z])[1];
                    // (On a slope in patches of its own, not along each tread.)
                    let even = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))).filter(|&(i, j)| (end(x + i, z + j) - e).abs() <= 4).count() as f32 / 9.0;
                    let on = how.moss * 1.5 - 0.72 + 0.7 * (level - 0.6) - 0.8 * v + 1.2 * (flat - 0.85).min(0.0) - 1.3 * (0.8 - even).max(0.0);
                    if on <= 0.0 || flat < 0.6 {
                        continue;
                    }
                    let i = b.at(x, y, z).unwrap();
                    let over = b.at(x, y + 1, z).unwrap();
                    if on > 0.22 {
                        self.blocks[i] = self.name("minecraft:moss_block".into());
                        if luck < 0.34 {
                            self.blocks[over] = self.name(if luck < 0.13 { "minecraft:fern".into() } else { "minecraft:short_grass".into() });
                        }
                    } else {
                        self.blocks[over] = self.name("minecraft:moss_carpet".into());
                    }
                }
            }
        }
    }

    /// The object, its box no larger than what it holds.
    pub fn object(self, ground: i32, from: [i32; 3], name: &str) -> ObjectDef {
        let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
        for (i, _) in self.blocks.iter().enumerate().filter(|b| *b.1 != 0) {
            let i = i as i32;
            let p = [i % self.n[0], i / (self.n[0] * self.n[2]), i / self.n[0] % self.n[2]];
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
            }
        }
        if lo[0] > hi[0] {
            (lo, hi) = ([0; 3], [0; 3]);
        }
        // (Its foot is of the box, whatever is there.)
        lo[1] = lo[1].min(ground);
        let size = [0, 1, 2].map(|k| hi[k] - lo[k] + 1);
        let mut blocks = Vec::with_capacity((size[0] * size[1] * size[2]) as usize);
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let row = lo[0] + self.n[0] * (z + self.n[2] * y);
                blocks.extend_from_slice(&self.blocks[row as usize..(row + size[0]) as usize]);
            }
        }
        let mut def = ObjectDef::new(name, size.map(|s| s as u16), self.palette, blocks);
        let middle = |k: usize| (-from[k] - lo[k]).clamp(0, size[k] - 1) as u16;
        def.anchor = [middle(0), (ground - lo[1]) as u16, middle(2)];
        def
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The eighths of stairs, as the game shapes them.
    #[test]
    fn stairs_fill_the_eighths_the_game_gives_them() {
        // Climbing north: the lower half, and the upper north half.
        assert_eq!(stairs(0, false, 0), 0b0011_1111);
        // Climbing east, upside down.
        assert_eq!(stairs(1, true, 0), 0b1111_1010);
        // North, with a corner to the left (west) only; with one to the west behind.
        assert_eq!(stairs(0, false, 3), 0b0001_1111);
        assert_eq!(stairs(0, false, 1), 0b0111_1111);
    }

    #[test]
    fn stairs_turn_by_those_beside_them() {
        let mut b = Blocks { n: [3, 1, 3], shape: vec![EMPTY; 9] };
        // One climbing north, one before it climbing west: an outer corner to
        // the left.
        let (mid, north, south) = (b.at(1, 0, 1).unwrap(), b.at(1, 0, 0).unwrap(), b.at(1, 0, 2).unwrap());
        b.shape[mid] = STAIRS;
        b.shape[north] = STAIRS + 3;
        assert_eq!(TURNS[b.turn([1, 0, 1], STAIRS)], "outer_left");
        (b.shape[north], b.shape[south]) = (EMPTY, STAIRS + 1);
        assert_eq!(TURNS[b.turn([1, 0, 1], STAIRS)], "inner_right");
    }
}
