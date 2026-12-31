//! The land a structure is placed in: its heights, where it is water, what
//! block is where. The map's own ([`MapGround`]), or a flat one for tests.

use massif_core::compose::{Materializer, Span, TileStack};
use massif_core::coords::{BlockRect, TilePos, local_index};
use massif_core::path::lay::BESIDE;
use massif_core::structures::{Section, Structure};
use massif_core::world::Dimension;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// What the world has at a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldBlock {
    Air,
    Water,
    Lava,
    Solid(String),
}

impl WorldBlock {
    /// Its block state, as rules match it.
    pub fn state(&self) -> &str {
        match self {
            WorldBlock::Air => "minecraft:air",
            WorldBlock::Water => "minecraft:water[level=0]",
            WorldBlock::Lava => "minecraft:lava[level=0]",
            WorldBlock::Solid(s) => s,
        }
    }

    pub fn is_solid(&self) -> bool {
        matches!(self, WorldBlock::Solid(_))
    }
}

/// The trees of the land about a column: their wood (one of
/// [`massif_core::local_materials::WOODS`]) and how much of the ground they
/// cover there, 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Growth {
    pub at: [i32; 2],
    pub wood: &'static str,
    pub cover: f32,
}

/// The land, as structures read it.
pub trait Ground: Sync {
    fn min_y(&self) -> i32;
    fn max_y(&self) -> i32;
    /// The first free block above the topmost block that is not air, water
    /// included (the game's `WORLD_SURFACE_WG`).
    fn surface(&self, x: i32, z: i32) -> i32;
    /// The first free block above the topmost solid block (the game's
    /// `OCEAN_FLOOR_WG`).
    fn floor(&self, x: i32, z: i32) -> i32;
    fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock;

    /// Whether the block at `(x, y, z)` is air (quicker than asking which
    /// block it is).
    fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        self.block(x, y, z) == WorldBlock::Air
    }

    /// What is placed on it already, which its heights and its blocks say
    /// nothing of.
    fn structures(&self) -> &[Arc<Structure>] {
        &[]
    }

    /// The woods of `rect`, read every `step` blocks: what is painted there,
    /// whether a village stands on it or not.
    fn woods(&self, _rect: BlockRect, _step: i32) -> Vec<Growth> {
        Vec::new()
    }
}

/// The land as it was before what stands on it levelled some of its columns:
/// each of those from its height then, soil over rock as it lay. (Read at
/// its height now, a column raised under a house would show its rock.)
pub struct Before<'a> {
    pub inner: &'a dyn Ground,
    pub heights: std::collections::HashMap<(i32, i32), i32>,
}

impl Before<'_> {
    /// How far up column `x`, `z` was levelled.
    fn raised(&self, x: i32, z: i32) -> Option<i32> {
        self.heights.get(&(x, z)).map(|h| self.inner.floor(x, z) - h)
    }
}

impl Ground for Before<'_> {
    fn min_y(&self) -> i32 {
        self.inner.min_y()
    }

    fn max_y(&self) -> i32 {
        self.inner.max_y()
    }

    fn surface(&self, x: i32, z: i32) -> i32 {
        self.heights.get(&(x, z)).copied().unwrap_or_else(|| self.inner.surface(x, z))
    }

    fn floor(&self, x: i32, z: i32) -> i32 {
        self.heights.get(&(x, z)).copied().unwrap_or_else(|| self.inner.floor(x, z))
    }

    fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        match self.heights.get(&(x, z)) {
            Some(&h) => y >= h,
            None => self.inner.is_air(x, y, z),
        }
    }

    fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
        match self.raised(x, z) {
            Some(up) if y + up >= self.inner.floor(x, z) => WorldBlock::Air,
            Some(up) => self.inner.block(x, (y + up).max(self.inner.min_y()), z),
            None => self.inner.block(x, y, z),
        }
    }

    fn structures(&self) -> &[Arc<Structure>] {
        self.inner.structures()
    }

    fn woods(&self, rect: BlockRect, step: i32) -> Vec<Growth> {
        self.inner.woods(rect, step)
    }
}

/// A column, x and z.
type Cell = (i32, i32);

/// The paths of the Path tool across an area, as they lie there: each of
/// their columns, with the height of the topmost block they set in it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paths {
    /// Where one walks: the way itself, the land between its stones with
    /// it.
    way: HashMap<Cell, i32>,
    /// What stands beside it (its lamps, its hedges, its flowers), the
    /// bits of its ground spilt past its edges, and its bridges.
    beside: HashMap<Cell, i32>,
}

/// The columns of `way` that lead nowhere: those of its parts, side by
/// side, of less than twelve.
fn bits(way: &HashMap<Cell, i32>) -> Vec<Cell> {
    let mut seen: HashSet<Cell> = HashSet::new();
    let mut out = Vec::new();
    for &c in way.keys() {
        if !seen.insert(c) {
            continue;
        }
        let mut part = vec![c];
        let mut n = 0;
        while let Some(&(x, z)) = part.get(n) {
            n += 1;
            part.extend([(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)].into_iter().filter(|q| way.contains_key(q) && seen.insert(*q)));
        }
        if n < 12 {
            out.extend(part);
        }
    }
    out
}

impl Paths {
    /// Those placed on `ground`, in `rect`.
    pub fn of(ground: &dyn Ground, rect: BlockRect) -> Paths {
        let mut out = Paths::default();
        let floor = |c: Cell| ground.floor(c.0, c.1);
        let dry = |c: Cell| ground.surface(c.0, c.1) == floor(c);
        for s in ground.structures().iter().filter(|s| s.is_path() && !s.columns().intersect(&rect).is_empty()) {
            // Its lowest and its topmost block in each column.
            let mut columns: HashMap<Cell, (i32, i32)> = HashMap::new();
            for sec in &s.sections {
                for &(i, k) in &sec.blocks {
                    let [x, y, z] = sec.block(i);
                    if rect.contains(x, z) && !s.is_air(k) {
                        let c = columns.entry((x, z)).or_insert((y, y));
                        *c = (c.0.min(y), c.1.max(y));
                    }
                }
            }
            // The way is what it says it is, on dry land; with it, its
            // ground spilt past the edges, in the top of the land. What
            // stands beside it is in boxes of its own, a bridge over the
            // water. (Buried since, it is no path any more.)
            let own: HashSet<Cell> = s.way.iter().filter(|r| r[1] >= rect.z0 && r[1] < rect.z1).flat_map(|&[x, z, n]| (x.max(rect.x0)..x.saturating_add(n).min(rect.x1)).map(move |x| (x, z))).collect();
            let boxes: HashSet<Cell> = s.pieces.iter().filter(|p| p.template == BESIDE).flat_map(|p| (p.min[2]..=p.max[2]).flat_map(move |z| (p.min[0]..=p.max[0]).map(move |x| (x, z)))).collect();
            for (&c, &(low, top)) in &columns {
                let y = floor(c);
                if top < y - 1 {
                    continue;
                }
                let part = if dry(c) && (own.contains(&c) || low < y && !boxes.contains(&c)) { &mut out.way } else { &mut out.beside };
                let t = part.entry(c).or_insert(top);
                *t = (*t).max(top);
            }
            // Between its stones, the land shows.
            for &c in own.iter().filter(|c| !columns.contains_key(*c) && dry(**c)) {
                out.way.entry(c).or_insert(floor(c) - 1);
            }
        }
        // Where two of them meet, one walks on.
        for (c, top) in &mut out.way {
            if let Some(t) = out.beside.remove(c) {
                *top = (*top).max(t);
            }
        }
        // The ground they spilt past their edges.
        for c in bits(&out.way) {
            out.beside.extend(out.way.remove_entry(&c));
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.way.is_empty() && self.beside.is_empty()
    }

    /// Whether one walks on one of them in column `c`.
    pub fn is_way(&self, c: Cell) -> bool {
        self.way.contains_key(&c)
    }

    /// Whether something of theirs stands in column `c`, off the way.
    pub fn stands_at(&self, c: Cell) -> bool {
        self.beside.contains_key(&c)
    }

    /// Whether column `c` is theirs.
    pub fn has(&self, c: Cell) -> bool {
        self.is_way(c) || self.stands_at(c)
    }

    /// Whether a column of the box between `min` and `max`, both inclusive,
    /// is theirs.
    pub fn under(&self, min: [i32; 3], max: [i32; 3]) -> bool {
        !self.is_empty() && (min[2]..=max[2]).any(|z| (min[0]..=max[0]).any(|x| self.has((x, z))))
    }

    /// The columns of their ways.
    pub fn ways(&self) -> impl Iterator<Item = Cell> + '_ {
        self.way.keys().copied()
    }

    /// The columns of what stands beside them.
    pub fn stands(&self) -> impl Iterator<Item = Cell> + '_ {
        self.beside.keys().copied()
    }

    /// The height of `ground` on their ways: what meets them there comes to
    /// it.
    pub fn held(&self, ground: &dyn Ground) -> HashMap<Cell, i32> {
        self.ways().map(|c| (c, ground.floor(c.0, c.1))).collect()
    }

    /// Whether they keep the block at `p` clear: in one of their columns,
    /// up to three blocks over what they set there.
    pub fn clears(&self, [x, y, z]: [i32; 3]) -> bool {
        self.way.get(&(x, z)).or_else(|| self.beside.get(&(x, z))).is_some_and(|top| y <= top + 3)
    }

    /// Take out of `s` what it sets where they keep clear: nothing in the
    /// place of one of their blocks, nor in the way of who walks there.
    pub fn clear(&self, s: &mut Structure) {
        if self.is_empty() || !s.sections.iter().any(|sec| sec.blocks.iter().any(|b| self.clears(sec.block(b.0)))) {
            return;
        }
        for sec in &mut s.sections {
            let at = Section { pos: sec.pos, blocks: Vec::new() };
            sec.blocks.retain(|b| !self.clears(at.block(b.0)));
        }
        s.block_entities.retain(|e| !self.clears(e.pos));
        s.finish();
    }
}

/// Flat land, for tests: stone up to `height` (exclusive), water up to
/// `water` above it.
pub struct Flat {
    pub height: i32,
    pub water: Option<i32>,
}

impl Ground for Flat {
    fn min_y(&self) -> i32 {
        -64
    }

    fn max_y(&self) -> i32 {
        320
    }

    fn surface(&self, _: i32, _: i32) -> i32 {
        self.water.map_or(self.height, |w| w.max(self.height))
    }

    fn floor(&self, _: i32, _: i32) -> i32 {
        self.height
    }

    fn block(&self, _: i32, y: i32, _: i32) -> WorldBlock {
        if y < self.height {
            WorldBlock::Solid(if y < 0 { "minecraft:deepslate".into() } else { "minecraft:stone".into() })
        } else if self.water.is_some_and(|w| y < w) {
            WorldBlock::Water
        } else {
            WorldBlock::Air
        }
    }
}

/// A column of the map as structures read it: its solid spans and the
/// water over them.
#[derive(Debug, Clone, Default)]
struct Column {
    spans: Vec<Span>,
    fluids: Vec<(i32, i32)>,
}

/// The map's land: what the export would write, read tile by tile (each
/// tile's columns composed once, when the structure first reaches it).
pub struct MapGround<'a> {
    dim: &'a Dimension,
    mat: Materializer<'a>,
    reg: &'a massif_core::registry::Registry,
    lava: bool,
    tiles: Mutex<HashMap<TilePos, Arc<Vec<Column>>>>,
}

impl<'a> MapGround<'a> {
    pub fn new(world: &'a massif_core::world::World, dim: usize) -> Self {
        let d = &world.dims[dim];
        Self {
            dim: d,
            mat: Materializer::new(&world.registry, world.meta.seed, d.min_y),
            reg: &world.registry,
            lava: world.meta.lava,
            tiles: Mutex::new(HashMap::new()),
        }
    }

    /// The columns of the tile holding `(x, z)`, and the index of that
    /// column among them.
    fn tile(&self, x: i32, z: i32) -> (Arc<Vec<Column>>, usize) {
        let pos = TilePos::containing(x, z);
        let cell = local_index(x, z);
        if let Some(t) = self.tiles.lock().unwrap_or_else(|e| e.into_inner()).get(&pos) {
            return (t.clone(), cell);
        }
        let n = (massif_core::coords::TILE_SIZE * massif_core::coords::TILE_SIZE) as usize;
        let columns: Vec<Column> = match TileStack::new(self.dim, pos, true) {
            Some(stack) => (0..n)
                .map(|c| {
                    let mut col = Column::default();
                    stack.spans(c, &mut col.spans);
                    stack.fluids(c, &col.spans, &mut col.fluids);
                    col
                })
                .collect(),
            None => vec![Column::default(); n],
        };
        let t = Arc::new(columns);
        let mut cache = self.tiles.lock().unwrap_or_else(|e| e.into_inner());
        // A structure reaches a few tiles; a village brush over a large
        // selection more: the memory kept stays bounded.
        if cache.len() > 256 {
            cache.clear();
        }
        cache.insert(pos, t.clone());
        (t, cell)
    }

    fn column(&self, x: i32, z: i32) -> Column {
        let (t, cell) = self.tile(x, z);
        t[cell].clone()
    }

    fn top(&self, col: &Column) -> i32 {
        col.spans.last().map_or(self.dim.min_y, |s| s.y1)
    }
}

impl Ground for MapGround<'_> {
    fn min_y(&self) -> i32 {
        self.dim.min_y
    }

    fn max_y(&self) -> i32 {
        self.dim.max_y
    }

    fn surface(&self, x: i32, z: i32) -> i32 {
        let col = self.column(x, z);
        let water = col.fluids.iter().map(|f| f.1).max().unwrap_or(i32::MIN);
        self.top(&col).max(water)
    }

    fn floor(&self, x: i32, z: i32) -> i32 {
        self.top(&self.column(x, z))
    }

    fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
        let col = self.column(x, z);
        for span in &col.spans {
            if y >= span.y0 && y < span.y1 {
                let wet = col.fluids.iter().any(|f| f.0 == span.y1);
                return WorldBlock::Solid(self.reg.block(self.mat.block(span, x, y, z, wet)).state.clone());
            }
        }
        if col.fluids.iter().any(|f| y >= f.0 && y < f.1) {
            return if self.lava { WorldBlock::Lava } else { WorldBlock::Water };
        }
        WorldBlock::Air
    }

    fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        let (t, cell) = self.tile(x, z);
        let col = &t[cell];
        !col.spans.iter().any(|s| y >= s.y0 && y < s.y1) && !col.fluids.iter().any(|f| y >= f.0 && y < f.1)
    }

    fn structures(&self) -> &[Arc<Structure>] {
        &self.dim.structures
    }

    fn woods(&self, rect: BlockRect, step: i32) -> Vec<Growth> {
        let layers: Vec<Vec<(&'static str, f32)>> = (1..=self.reg.object_layers.len() as u16).map(|n| layer_woods(self.reg, n)).collect();
        let t = massif_core::coords::TILE_SIZE;
        let mut out = Vec::new();
        for tz in rect.z0.div_euclid(t)..=(rect.z1 - 1).div_euclid(t) {
            for tx in rect.x0.div_euclid(t)..=(rect.x1 - 1).div_euclid(t) {
                let Some(stack) = TileStack::new(self.dim, TilePos::new(tx, tz), true) else { continue };
                for z in (tz * t..(tz + 1) * t).filter(|z| z.rem_euclid(step) == 0 && *z >= rect.z0 && *z < rect.z1) {
                    for x in (tx * t..(tx + 1) * t).filter(|x| x.rem_euclid(step) == 0 && *x >= rect.x0 && *x < rect.x1) {
                        let cell = local_index(x, z);
                        let Some(top) = stack.spans_top(cell) else { continue };
                        let mut found = false;
                        for (n, strength) in [false, true].into_iter().flat_map(|under| stack.surface_tree_layers(cell, &top, under)) {
                            for &(wood, cover) in layers.get(n as usize - 1).into_iter().flatten() {
                                found = true;
                                out.push(Growth { at: [x, z], wood, cover: cover * strength as f32 / 255.0 });
                            }
                        }
                        // No tree painted: what its biome, painted, says
                        // grows there.
                        let biome = stack.ground().biome.get(cell);
                        if !found && biome != 0 && let Some(wood) = biome_wood(&self.reg.biome(massif_core::registry::BiomeId(biome)).id) {
                            out.push(Growth { at: [x, z], wood, cover: 0.3 });
                        }
                    }
                }
            }
        }
        out
    }
}

/// The woods of object layer `n` of `reg` and how much of the ground each
/// covers where it is painted; none for rocks and bushes.
fn layer_woods(reg: &massif_core::registry::Registry, n: u16) -> Vec<(&'static str, f32)> {
    let Some(l) = reg.object_layer(n).filter(|l| !l.removed) else { return Vec::new() };
    let sum = l.objects.iter().map(|o| o.1 as f32).sum::<f32>().max(1.0);
    let mut out: Vec<(&'static str, f32)> = Vec::new();
    for &(o, w) in &l.objects {
        let Some(def) = reg.objects.get(o as usize).filter(|d| d.size[1] >= 4) else { continue };
        // The log it has most of.
        let mut count = vec![0u32; def.palette.len()];
        for &b in def.blocks.iter() {
            if let Some(c) = count.get_mut(b as usize) {
                *c += 1;
            }
        }
        let wood = def.palette.iter().zip(&count).filter(|(_, c)| **c > 0).filter_map(|(p, c)| Some((*c, massif_core::local_materials::wood_of(p)?))).max();
        if let Some((_, wood)) = wood {
            let share = w as f32 / sum * l.density.clamp(0.0, 1.0);
            match out.iter_mut().find(|e| e.0 == wood) {
                Some(e) => e.1 += share,
                None => out.push((wood, share)),
            }
        }
    }
    out
}

/// The wood of the trees of biome `id`, if trees make it.
fn biome_wood(id: &str) -> Option<&'static str> {
    let name = id.rsplit(':').next().unwrap_or(id);
    [("cherry", "cherry"), ("mangrove", "mangrove"), ("birch", "birch"), ("taiga", "spruce"), ("grove", "spruce"), ("pine", "spruce"), ("jungle", "jungle"), ("savanna", "acacia"), ("dark_forest", "dark_oak"), ("pale_garden", "pale_oak"), ("forest", "oak"), ("swamp", "oak")].into_iter().find(|(k, _)| name.contains(k)).map(|(_, w)| w)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use massif_core::generate::{GenParams, generate};
    use massif_core::history::History;
    use massif_core::path::{CurveKind, PathPoint, PathSpec, build_path, plan_path, style};
    use massif_core::tile::{NO_FLUID, Tile};
    use massif_core::world::{DimensionKind, World, WorldMeta};

    /// Flat grass at 70 over 2 × 2 tiles, paths laid across it one after
    /// the other: the style of each and the points it runs between.
    pub(crate) fn crossed(paths: &[(&str, [(f32, f32); 2])]) -> World {
        let mut world = World::new(WorldMeta::default());
        let grass = world.registry.terrain_by_name("Grass").expect("grass").0;
        let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
        for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            dim.ground_mut().insert(TilePos::new(x, z), Tile::ground(70.0, grass, NO_FLUID));
        }
        world.dims = vec![dim];
        for &(id, points) in paths {
            let spec = PathSpec { style: style(id).expect("a style").resolved(&|_| true), width: 3.0, curve: CurveKind::Smooth, edges: 0.5, decoration: 1.0, lamps: 16, bridges: true, avoid_trees: false, banks: 5.0, grade: 0.35, seed: 7, works: Default::default() };
            let plan = plan_path(&world, 0, &points.map(PathPoint::new), &spec);
            let mut history = History::new(1);
            history.begin("Path", 0);
            build_path(&mut history, &mut world, 0, &plan, &spec, &|_| true, &|_| {});
            history.commit();
        }
        world
    }

    /// A path is read as it lies: the whole of its way where one walks, the
    /// land showing between its stones or not, and what stands beside it
    /// apart.
    #[test]
    fn paths_are_read_as_they_lie() {
        let whole = BlockRect::new(0, 0, 256, 256);
        assert!(Paths::of(&Flat { height: 64, water: None }, whole).is_empty());
        for (id, shows) in [("town", false), ("country", false), ("japanese", true)] {
            let w = crossed(&[(id, [(20.0, 60.0), (230.0, 100.0)])]);
            let (g, s) = (MapGround::new(&w, 0), &w.dims[0].structures[0]);
            let paths = Paths::of(&g, whole);
            let way: HashSet<Cell> = s.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))).collect();
            assert!(way.len() > 400 && way.iter().all(|&c| paths.is_way(c)), "{id}: its way, {} columns", way.len());
            let tops = s.tops();
            assert_eq!(way.iter().any(|c| !tops.contains_key(c)), shows, "{id}: the land between its stones");
            // From end to end, one walks on it.
            let from = *way.iter().min().expect("a way");
            let (mut seen, mut todo) = (HashSet::from([from]), vec![from]);
            while let Some((x, z)) = todo.pop() {
                todo.extend([(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)].into_iter().filter(|q| paths.is_way(*q) && seen.insert(*q)));
            }
            assert!(seen.contains(way.iter().max().expect("a way")), "{id}: cut");
            // Its lamps, its hedges, its flowers, each in a box of its own.
            let boxes: Vec<_> = s.pieces.iter().filter(|p| p.template == BESIDE).collect();
            assert!(boxes.len() > 20, "{id}: {} things beside it", boxes.len());
            for &c in tops.keys().filter(|c| !way.contains(*c) && boxes.iter().any(|p| (p.min[0]..=p.max[0]).contains(&c.0) && (p.min[2]..=p.max[2]).contains(&c.1))) {
                assert!(paths.stands_at(c) && !paths.is_way(c), "{id}: beside it at {c:?}");
            }
            // None of it where it does not go.
            assert!(Paths::of(&g, BlockRect::new(0, 140, 256, 256)).is_empty(), "{id}");
        }
    }

    #[test]
    fn the_map_is_read_as_the_export_writes_it() {
        let w = generate(&GenParams { tiles_x: 2, tiles_z: 2, seed: 4, ..GenParams::default() });
        let g = MapGround::new(&w, 0);
        let mut seen_water = false;
        for x in (-120..120).step_by(7) {
            for z in (-120..120).step_by(11) {
                let (s, f) = (g.surface(x, z), g.floor(x, z));
                assert!(s >= f, "{x} {z}");
                assert!(g.block(x, f - 1, z).is_solid(), "{x} {z}: the floor stands on something");
                assert!(!g.block(x, f, z).is_solid());
                if s > f {
                    assert_eq!(g.block(x, s - 1, z), WorldBlock::Water);
                    seen_water = true;
                }
                assert_eq!(g.block(x, s, z), WorldBlock::Air);
            }
        }
        let _ = seen_water;
    }
}
