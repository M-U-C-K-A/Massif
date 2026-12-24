//! What the eyes of a 3D view see and bump into ([`crate::nav::Land`]): the
//! ground, caves and sculpted matter, the structures' blocks, and the
//! trunks of the trees near them.

use crate::doc::Document;
use crate::player::{Blocks, MapBlocks};
use massif_core::compose::{Materializer, TileStack};
use massif_core::coords::TilePos;
use massif_core::world::Dimension;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// The trunks are known this far around the eyes.
const TRUNKS: f64 = 48.0;
/// The trees of an edited map are looked at again at most this often.
const AGAIN: Duration = Duration::from_millis(1500);

type Trunk = Arc<HashSet<[i32; 3]>>;

/// The solid blocks of the objects standing round the eyes (trunks, rocks),
/// found away from the frames, tile by tile.
#[derive(Default)]
pub struct Trunks {
    /// By tile, and the map (generation, dimension) and revision they are of.
    tiles: HashMap<TilePos, (u64, Trunk)>,
    of: (u64, usize),
    job: Option<Receiver<(TilePos, u64, Trunk)>>,
    asked: Option<Instant>,
}

impl Trunks {
    /// Keep the trunks round `eye` known.
    pub fn follow(&mut self, doc: &Document, eye: [f64; 3], ctx: &egui::Context) {
        let of = (doc.generation, doc.dim);
        if self.of != of {
            *self = Self { of, ..Self::default() };
        }
        if let Some(job) = &self.job {
            loop {
                match job.try_recv() {
                    Ok((tile, revision, found)) => {
                        self.tiles.insert(tile, (revision, found));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => return,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                }
            }
            self.job = None;
        }
        let reg = &doc.world.registry;
        if !reg.object_layers.iter().any(|l| !l.removed && !l.hidden && !l.objects.is_empty()) {
            self.tiles.clear();
            return;
        }
        if self.asked.is_some_and(|t| t.elapsed() < AGAIN) && !self.tiles.is_empty() {
            return;
        }
        let at = |v: f64| v.floor() as i32;
        let dim = doc.dimension();
        // High over the land, no tree is near.
        let near = MapBlocks::new(dim).top(at(eye[0]), at(eye[2])).is_none_or(|top| eye[1] < top as f64 + 2.0 * TRUNKS);
        if !near {
            return;
        }
        let (lo, hi) = (TilePos::containing(at(eye[0] - TRUNKS), at(eye[2] - TRUNKS)), TilePos::containing(at(eye[0] + TRUNKS), at(eye[2] + TRUNKS)));
        let wanted: Vec<TilePos> = (lo.z..=hi.z).flat_map(|z| (lo.x..=hi.x).map(move |x| TilePos::new(x, z))).filter(|t| dim.ground().contains(*t)).collect();
        self.tiles.retain(|t, _| wanted.contains(t));
        let missing: Vec<TilePos> = wanted.into_iter().filter(|t| self.tiles.get(t).is_none_or(|(r, _)| *r != doc.revision)).collect();
        if missing.is_empty() {
            return;
        }
        self.asked = Some(Instant::now());
        let (tx, rx) = std::sync::mpsc::channel();
        let (copy, reg, meta, revision, ctx) = (dim.copy_unfrozen(), reg.clone(), (doc.world.meta.seed, doc.world.meta.lava, doc.world.meta.smooth.clone()), doc.revision, ctx.clone());
        let spawned = std::thread::Builder::new().name("massif trunks".into()).spawn(move || {
            let mut copy = copy;
            let dim = copy.snapshot();
            let mat = Materializer::new(&reg, meta.0, dim.min_y).with_smooth(&meta.2);
            for tile in missing {
                if tx.send((tile, revision, Arc::new(trunks_of(&dim, &reg, &mat, meta.0 as u64, meta.1, tile)))).is_err() {
                    return;
                }
            }
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.job = Some(rx);
        }
    }

    pub fn solid(&self, p: [i32; 3]) -> bool {
        // (A tree stands in its trunk's tile but for a leaning one's top.)
        let t = TilePos::containing(p[0], p[2]);
        [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(x, z)| self.tiles.get(&TilePos::new(t.x + x, t.z + z)).is_some_and(|(_, s)| s.contains(&p)))
    }
}

/// Whether an object's block stops the eyes: wood and stone, not leaves,
/// vines nor what hangs or grows on them.
fn stops(state: &str) -> bool {
    let name = state.split('[').next().unwrap_or(state);
    let soft = ["leaves", "leaf", "vine", "moss_carpet", "branch", "twig", "petal", "litter", "roots", "cobweb"].iter().any(|s| name.contains(s));
    !soft && !massif_core::objects::is_nothing(state) && crate::player::stops_eyes(state)
}

/// The solid blocks of the objects whose foot is in `tile`.
fn trunks_of(dim: &Dimension, reg: &massif_core::registry::Registry, mat: &Materializer, seed: u64, lava: bool, tile: TilePos) -> HashSet<[i32; 3]> {
    let mut out = HashSet::new();
    let Some(stack) = TileStack::from_above(dim, tile, false) else { return out };
    let mut solids: HashMap<u32, Vec<bool>> = HashMap::new();
    for p in massif_core::objects::tile_placements(reg, mat, seed, lava, &stack, tile) {
        let Some(def) = reg.objects.get(p.object as usize) else { continue };
        if reg.object_layer(p.layer).is_none_or(|l| l.hidden) {
            continue;
        }
        let solid = solids.entry(p.object).or_insert_with(|| def.palette.iter().map(|s| stops(s)).collect());
        // (A grown tree's roots, under its foot, are in the ground.)
        let foot = if massif_core::treegen::is_grown(&def.source) { def.anchor[1] as usize } else { 0 };
        let [w, h, l] = def.size.map(usize::from);
        for bz in 0..l {
            for bx in 0..w {
                for by in foot..h {
                    let k = def.at(bx, by, bz);
                    if k != 0 && solid.get(k as usize).copied().unwrap_or(false) {
                        let (x, y, z) = p.world(def, bx as i32, by as i32, bz as i32);
                        out.insert([x, y, z]);
                    }
                }
            }
        }
    }
    out
}

/// The map as the eyes meet it.
pub struct MapLand<'a> {
    dim: &'a Dimension,
    blocks: MapBlocks<'a>,
    trunks: Option<&'a Trunks>,
    water: bool,
    ghost: bool,
}

impl<'a> MapLand<'a> {
    /// `trunks`: the objects shown; `water`: it hides its bed; `ghost`: the
    /// ground the eyes are in is seen through.
    pub fn new(dim: &'a Dimension, trunks: Option<&'a Trunks>, water: bool, ghost: bool) -> Self {
        Self { dim, blocks: MapBlocks::for_eyes(dim), trunks, water, ghost }
    }
}

impl Blocks for MapLand<'_> {
    fn solid(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.blocks.solid(x, y, z) || self.trunks.is_some_and(|t| t.solid([x, y, z]))
    }

    fn fluid(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.blocks.fluid(x, y, z)
    }

    fn bottom(&self) -> i32 {
        self.blocks.bottom()
    }
}

impl crate::nav::Land for MapLand<'_> {
    fn cast(&mut self, o: [f64; 3], d: [f64; 3], most: f64) -> Option<f64> {
        let hit = if self.ghost { massif_core::voxel::raycast_out(self.dim, o, d, most) } else { massif_core::voxel::raycast(self.dim, o, d, most) };
        let mut best = hit.map(|h| h.distance);
        // The water over it, seen from above.
        if self.water
            && let Some(h) = hit
            && d[1] < 0.0
            && let Some(level) = massif_core::ops::water_at(self.dim, h.block.0, h.block.2)
        {
            let t = (level as f64 - o[1]) / d[1];
            if t > 0.0 && t < h.distance {
                best = Some(t);
            }
        }
        if self.ghost {
            return best;
        }
        // The trunks round the eyes, then the structures on the way.
        if self.trunks.is_some() {
            best = first_solid(self, o, d, 0.0, best.unwrap_or(most).min(TRUNKS)).or(best);
        }
        for s in &self.dim.structures {
            let (lo, hi) = (s.min.map(f64::from), s.max.map(|c| c as f64 + 1.0));
            if let Some((a, b)) = crossed(o, d, lo, hi)
                && a < best.unwrap_or(most)
            {
                best = first_solid(&mut self.blocks, o, d, a, b.min(best.unwrap_or(most))).or(best);
            }
        }
        best
    }

    fn floor(&mut self, eye: [f64; 3]) -> Option<f64> {
        self.blocks.floor_under(eye[0].floor() as i32, eye[1], eye[2].floor() as i32)
    }

    fn top(&mut self, x: i32, z: i32) -> Option<f64> {
        self.blocks.top(x, z).map(f64::from)
    }

    fn roof(&self) -> f64 {
        self.dim.max_y as f64
    }
}

/// Where the ray from `o` along `d` enters and leaves the box `lo`..`hi`.
fn crossed(o: [f64; 3], d: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> Option<(f64, f64)> {
    let (mut a, mut b) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        if d[i] == 0.0 {
            if o[i] < lo[i] || o[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (s, t) = ((lo[i] - o[i]) / d[i], (hi[i] - o[i]) / d[i]);
        a = a.max(s.min(t));
        b = b.min(s.max(t));
    }
    (a < b).then_some((a, b))
}

/// The first solid block the ray from `o` along `d` enters between `from`
/// and `to`, block after block.
pub fn first_solid(blocks: &mut impl Blocks, o: [f64; 3], d: [f64; 3], from: f64, to: f64) -> Option<f64> {
    let start: [f64; 3] = std::array::from_fn(|i| o[i] + d[i] * (from + 1e-9));
    let mut cell = start.map(|c| c.floor() as i32);
    let mut next: [f64; 3] = std::array::from_fn(|i| if d[i] > 0.0 { ((cell[i] + 1) as f64 - o[i]) / d[i] } else if d[i] < 0.0 { (cell[i] as f64 - o[i]) / d[i] } else { f64::INFINITY });
    let mut t = from;
    while t <= to {
        if blocks.solid(cell[0], cell[1], cell[2]) {
            return Some(t);
        }
        let axis = (0..3).min_by(|&a, &b| next[a].total_cmp(&next[b])).unwrap_or(1);
        t = next[axis];
        next[axis] += 1.0 / d[axis].abs();
        cell[axis] += d[axis].signum() as i32;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_and_stone_stop_the_eyes_and_leaves_do_not() {
        for s in ["minecraft:oak_log[axis=y]", "minecraft:spruce_wood", "minecraft:mossy_cobblestone", "minecraft:oak_fence[east=true,north=false,south=false,west=true,waterlogged=false]"] {
            assert!(stops(s), "{s}");
        }
        for s in ["minecraft:oak_leaves[distance=1]", "minecraft:vine[east=true]", "minecraft:short_grass", "minecraft:air", "minecraft:hanging_roots"] {
            assert!(!stops(s), "{s}");
        }
        assert!(crate::player::stops_eyes("minecraft:oak_door[facing=east,open=false]") && !crate::player::stops_eyes("minecraft:oak_door[facing=east,open=true]"), "an open door lets the eyes in");
    }
    /// The trunks of the trees painted round the eyes stop them, their
    /// leaves do not, nor a layer hidden.
    #[test]
    fn trunks_stop_the_eyes_and_leaves_let_them_through() {
        use massif_core::generate::{GenParams, Landform, generate};
        use massif_core::objects::{ObjectDef, ObjectLayerDef};
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Flat, ..GenParams::default() });
        // A trunk of five blocks, a square of leaves round its top one.
        let mut blocks = vec![0u16; 3 * 5 * 3];
        blocks[4 * 9..].fill(2);
        for y in 0..5 {
            blocks[y * 9 + 4] = 1;
        }
        let k = w.registry.objects.len() as u32;
        w.registry.objects.push(ObjectDef::new("Oak", [3, 5, 3], vec![String::new(), "minecraft:oak_log[axis=y]".into(), "minecraft:oak_leaves[distance=1,persistent=false,waterlogged=false]".into()], blocks));
        let mut layer = ObjectLayerDef::new("Oaks", &[k], &w.registry);
        (layer.spacing, layer.density, layer.soil_only) = (12, 1.0, false);
        let n = w.registry.add_object_layer(layer);
        let mut h = massif_core::history::History::new(4);
        h.begin("oaks", 0);
        let brush = massif_core::Brush { radius: 30.0, profile: massif_core::Profile::Constant, strength: 1.0, ..massif_core::Brush::default() };
        massif_core::ops::paint_objects(&mut h.edit(&mut w, 0), &brush, 0.0, 0.0, n, 1);
        h.commit();
        let mut doc = Document::new(w, None, 900);
        let tree = {
            let (dim, reg, meta) = (doc.dimension(), &doc.world.registry, &doc.world.meta);
            let mat = Materializer::new(reg, meta.seed, dim.min_y).with_smooth(&meta.smooth);
            let tile = TilePos::new(0, 0);
            massif_core::objects::tile_placements(reg, &mat, meta.seed as u64, meta.lava, &TileStack::from_above(dim, tile, false).unwrap(), tile)[0]
        };
        let known = |doc: &Document| {
            let mut trunks = Trunks::default();
            for _ in 0..2000 {
                trunks.follow(doc, [0.0, 80.0, 0.0], &egui::Context::default());
                if trunks.job.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(trunks.job.is_none());
            trunks
        };
        let def = doc.world.registry.objects[k as usize].clone();
        let (x, y, z) = tree.world(&def, 1, 2, 1);
        let through = |doc: &Document, trunks: &Trunks, up: i32, aside: f64| {
            let from = [x as f64 - 2.5, (y + up) as f64 + 0.5, z as f64 + 0.5 + aside];
            crate::nav::go(&mut MapLand::new(doc.dimension(), Some(trunks), false, false), from, [from[0] + 6.0, from[1], from[2]], false)[0] - x as f64
        };
        let trunks = known(&doc);
        assert!((through(&doc, &trunks, 0, 0.0) + crate::nav::EYE_RADIUS).abs() < 1e-6, "stopped at the trunk: {}", through(&doc, &trunks, 0, 0.0));
        assert!((through(&doc, &trunks, 2, 1.0) - 3.5).abs() < 1e-6, "through the leaves beside it");
        let seen = crate::nav::Land::cast(&mut MapLand::new(doc.dimension(), Some(&trunks), false, false), [x as f64 - 2.5, y as f64 + 0.5, z as f64 + 0.5], [1.0, 0.0, 0.0], 100.0);
        assert!(seen.is_some_and(|t| (t - 2.5).abs() < 1e-6), "the wheel aims at it: {seen:?}");
        doc.world.registry.object_layers[n as usize - 1].hidden = true;
        let none = known(&doc);
        assert!((through(&doc, &none, 0, 0.0) - 3.5).abs() < 1e-6, "a hidden layer's stop nothing");
    }
}
