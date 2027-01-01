//! Preview-only marks. The worker reduces changed columns to the map texture's resolution.
use massif_core::{
    coords::{TILE_AREA, TILE_SIZE, TilePos},
    level::Level,
    tile::Tile,
};
use std::collections::BTreeMap;

pub const COLORS: &[(&str, [u8; 3])] = &[
    ("BLUE", [36, 112, 255]),
    ("RED", [255, 54, 68]),
    ("GREEN", [24, 242, 105]),
    ("YELLOW", [255, 226, 32]),
    ("ORANGE", [255, 112, 40]),
    ("PURPLE", [163, 76, 255]),
    ("CYAN", [0, 237, 255]),
    ("PINK", [255, 63, 180]),
    ("WHITE", [255; 3]),
    ("BLACK", [0; 3]),
];

#[derive(Default)]
pub struct Overlay {
    pub pixels: Vec<u8>,
    pub used: Vec<u8>,
}

pub(crate) struct Tracker {
    pub dim: usize,
    pub color: u8,
    before: Level,
    tiles: BTreeMap<(i32, i32), Box<[u8]>>,
}

impl Tracker {
    pub fn new(dim: usize, level: &Level) -> Self {
        Self {
            dim,
            color: 1,
            before: level.copy_unfrozen(),
            tiles: Default::default(),
        }
    }

    pub fn tile(&mut self, pos: TilePos) -> &mut [u8] {
        self.tiles
            .entry((pos.z, pos.x))
            .or_insert_with(|| vec![0; TILE_AREA].into_boxed_slice())
    }

    pub fn finish(self, after: &Level, lo: TilePos, hi: TilePos) -> Overlay {
        let lod = lod(lo, hi);
        let width = (((hi.x >> lod) - (lo.x >> lod) + 1) * TILE_SIZE) as usize;
        let height = (((hi.z >> lod) - (lo.z >> lod) + 1) * TILE_SIZE) as usize;
        let mut pixels = vec![0; width * height];
        let mut used = vec![];
        for ((z, x), marks) in self.tiles {
            let pos = TilePos { x, z };
            let (Some(a), Some(b)) = (self.before.view(pos), after.view(pos)) else {
                continue;
            };
            let ox = (x - ((lo.x >> lod) << lod)) as usize * TILE_SIZE as usize;
            let oz = (z - ((lo.z >> lod) << lod)) as usize * TILE_SIZE as usize;
            for (i, c) in marks.into_vec().into_iter().enumerate() {
                if c == 0 || !changed(&a, &b, i) {
                    continue;
                }
                let u = (ox + i % TILE_SIZE as usize) >> lod;
                let v = (oz + i / TILE_SIZE as usize) >> lod;
                pixels[v * width + u] = c;
            }
        }
        for c in 1..=COLORS.len() as u8 + 1 {
            if pixels.contains(&c) {
                used.push(c);
            }
        }
        Overlay { pixels, used }
    }
}

pub fn lod(lo: TilePos, hi: TilePos) -> u8 {
    (0..20)
        .find(|l| (hi.x >> l) - (lo.x >> l) < 4 && (hi.z >> l) - (lo.z >> l) < 4)
        .unwrap_or(20)
}

fn changed(a: &Tile, b: &Tile, i: usize) -> bool {
    macro_rules! differs { ($($field:ident),*) => { $(a.$field.get(i) != b.$field.get(i))||* }; }
    differs!(
        top,
        fluid,
        terrain,
        biome,
        annotations,
        cover,
        objects,
        understory,
        pockets,
        sizes
    )
}
