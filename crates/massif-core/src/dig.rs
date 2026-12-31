//! Sculpting in 3D with what it does to the water.
//!
//! A column of dry land holds the level of the sea all the same
//! ([`crate::Tile::fluid`]): open its ground to the sky under that level and
//! [`TileStack::fluids`] fills the hole, wherever it is. So a cave's entrance
//! dug in a hill, far from any shore, had a pool of the sea in it. Here a hole
//! dug in dry land stays dry, unless it touches water that is there: the
//! sea's, a lake's or a river's, which then runs into it, and from it into the
//! dry holes joined to it, up to its own level.
//!
//! It is done dab after dab, on the columns' own levels, in the step of the
//! stroke: the map, the 3D views and the export read the same thing, and one
//! undo takes it back. A hole of an earlier map stays as it is until it is
//! dug again.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

use rayon::prelude::*;

use crate::brush::Brush;
use crate::compose::{Span, TileStack, block_top, ground_floor};
use crate::coords::{BlockRect, TilePos, local_index};
use crate::history::Edit;
use crate::tile::NO_FLUID;
use crate::voxel::{self, ChunkPos, SculptMode};
use crate::world::Dimension;

/// [`voxel::displace_at`], dry land dug staying dry.
pub fn displace_at(edit: &mut Edit, brush: &Brush, center: [f32; 3], normal: [f32; 3], amount: f32, mode: SculptMode) -> usize {
    keeping_dry(edit, brush, center, amount.clamp(0.0, 64.0), mode, |edit| leaving_none_loose(edit, brush, center, amount.clamp(0.0, 64.0), mode, |edit| voxel::displace_at(edit, brush, center, normal, amount, mode)))
}

/// [`voxel::sculpt_at`], dry land dug staying dry.
pub fn sculpt_at(edit: &mut Edit, brush: &Brush, center: [f32; 3], normal: Option<[f32; 3]>, strength: f32, mode: SculptMode) -> usize {
    keeping_dry(edit, brush, center, 0.0, mode, |edit| leaving_none_loose(edit, brush, center, 0.0, mode, |edit| voxel::sculpt_at(edit, brush, center, normal, strength, mode)))
}

/// A column of the ground, as the levels compose it.
#[derive(Clone, Copy, PartialEq)]
struct Column {
    /// The block over the ground its level holds.
    land: i32,
    /// The block over what is left of it, where water would rest.
    floor: i32,
    /// Whether that ground was opened to the sky.
    open: bool,
    /// The level it holds.
    level: i16,
    /// Whether water stands in it.
    wet: bool,
}

impl Column {
    fn read(stack: &TileStack, cell: usize, spans: &mut Vec<Span>) -> Self {
        stack.spans(cell, spans);
        let tile = stack.ground();
        let (land, level) = (block_top(tile.top.get(cell)), tile.fluid.get(cell));
        let (open, floor) = ground_floor(spans, land, stack.min_y);
        let wet = level != NO_FLUID && air(spans, floor, level as i32).next().is_some();
        Self { land, floor, open, level, wet }
    }

    /// Whether water at `level` could come in: a hole open to the sky, dry,
    /// and dug in land that stood over that water.
    fn takes(&self, level: i32) -> bool {
        self.open && !self.wet && self.floor < level && level <= self.land
    }
}

/// The air between `spans`, from `lo` up to `hi`.
fn air(spans: &[Span], lo: i32, hi: i32) -> impl Iterator<Item = (i32, i32)> {
    let below = spans.iter().map(|s| s.y1).chain([hi]);
    let ends = std::iter::once(lo).chain(below);
    let starts = spans.iter().map(|s| s.y0).chain([hi, hi]);
    ends.zip(starts).map(move |(a, b)| (a.max(lo), b.min(hi))).filter(|(a, b)| a < b)
}

/// The columns of `rect`, row by row; `None` off the map.
fn columns(dim: &Dimension, rect: BlockRect) -> Vec<Option<Column>> {
    let width = (rect.x1 - rect.x0) as usize;
    let tiles: Vec<TilePos> = rect.tiles().collect();
    let read: Vec<Vec<(usize, Column)>> = tiles
        .par_iter()
        .filter_map(|&pos| {
            let stack = TileStack::new(dim, pos, false)?;
            let clip = rect.intersect(&pos.rect());
            let mut spans = Vec::new();
            Some((clip.z0..clip.z1).flat_map(|z| (clip.x0..clip.x1).map(move |x| (x, z))).map(|(x, z)| ((z - rect.z0) as usize * width + (x - rect.x0) as usize, Column::read(&stack, local_index(x, z), &mut spans))).collect())
        })
        .collect();
    let mut all = vec![None; width * (rect.z1 - rect.z0) as usize];
    for (i, c) in read.into_iter().flatten() {
        all[i] = Some(c);
    }
    all
}

/// Dig with `dig`, a dab of `brush` at `center` that reaches `more` blocks
/// past it, and settle the water of what it opened.
fn keeping_dry(edit: &mut Edit, brush: &Brush, center: [f32; 3], more: f32, mode: SculptMode, dig: impl FnOnce(&mut Edit) -> usize) -> usize {
    if mode == SculptMode::Add {
        return dig(edit);
    }
    let brush = voxel::within_reach(brush);
    let reach = brush.reach().max(brush.radius.max(0.5)) + more + 2.0;
    let rect = BlockRect::around(center[0], center[2], reach);
    // Where no column holds a level there is nothing to settle. (A dab high
    // over the water counts too: it may open the roof of a hollow that goes
    // down under it.)
    let ground = edit.dim().ground();
    if !rect.expand(1).tiles().any(|pos| ground.view(pos).is_some_and(|t| t.fluid.uniform_value() != Some(NO_FLUID))) {
        return dig(edit);
    }
    let before = columns(edit.dim(), rect);
    let changed = dig(edit);
    if changed == 0 {
        return 0;
    }
    let after = columns(edit.dim(), rect);
    let width = rect.x1 - rect.x0;
    // The dry columns whose ground was opened, or opened deeper.
    let dug: BTreeMap<(i32, i32), Column> = before
        .iter()
        .zip(&after)
        .enumerate()
        .filter_map(|(i, (b, a))| {
            let ((Some(b), Some(a)), i) = ((b, a), i as i32) else { return None };
            (a.open && !b.wet && (!b.open || a.floor < b.floor)).then_some(((rect.z0 + i / width, rect.x0 + i % width), Column { wet: false, ..*a }))
        })
        .collect();
    if dug.is_empty() {
        return changed;
    }
    let settled = settle(edit.dim(), &dug);
    let mut tiles: BTreeMap<(i32, i32), Vec<(usize, i16)>> = BTreeMap::new();
    for ((z, x), level) in settled {
        let pos = TilePos::containing(x, z);
        tiles.entry((pos.z, pos.x)).or_default().push((local_index(x, z), level));
    }
    edit.on_ground(|edit| {
        for ((z, x), cells) in tiles {
            if let Some(tile) = edit.tile_mut(TilePos::new(x, z)) {
                for (cell, level) in cells {
                    tile.fluid.set(cell, level);
                }
            }
        }
    });
    changed
}

/// The most blocks of a piece of land a dab leaves in the air that go with it.
const CRUMB: usize = 8;

/// The blocks of a box, solid or not, column by column from the bottom up, and
/// the block over the ground its columns hold.
struct Solids {
    lo: [i32; 3],
    size: [usize; 3],
    solid: Vec<bool>,
    land: Vec<i32>,
}

impl Solids {
    fn read(dim: &Dimension, lo: [i32; 3], hi: [i32; 3]) -> Self {
        let size: [usize; 3] = std::array::from_fn(|k| (hi[k] - lo[k]).max(0) as usize);
        let rect = BlockRect::new(lo[0], lo[2], hi[0], hi[2]);
        let tiles: Vec<TilePos> = rect.tiles().collect();
        // (Each column's land, and its runs in the box.)
        let read: Vec<(usize, i32, i32, i32)> = tiles
            .par_iter()
            .flat_map_iter(|&pos| {
                let mut out = Vec::new();
                if let Some(stack) = TileStack::new(dim, pos, false) {
                    let clip = rect.intersect(&pos.rect());
                    let mut spans = Vec::new();
                    for z in clip.z0..clip.z1 {
                        for x in clip.x0..clip.x1 {
                            let cell = local_index(x, z);
                            stack.spans(cell, &mut spans);
                            let column = (z - lo[2]) as usize * size[0] + (x - lo[0]) as usize;
                            let land = block_top(stack.ground().top.get(cell));
                            out.extend(spans.iter().map(|s| (column, land, s.y0.max(lo[1]) - lo[1], s.y1.min(hi[1]) - lo[1])).filter(|r| r.2 < r.3));
                        }
                    }
                }
                out
            })
            .collect();
        let mut all = Self { lo, size, solid: vec![false; size[0] * size[1] * size[2]], land: vec![i32::MIN; size[0] * size[2]] };
        for (column, land, y0, y1) in read {
            all.land[column] = land;
            all.solid[column * size[1] + y0 as usize..column * size[1] + y1 as usize].fill(true);
        }
        all
    }

    fn at(&self, i: usize) -> [i32; 3] {
        let (column, y) = (i / self.size[1], i % self.size[1]);
        [self.lo[0] + (column % self.size[0]) as i32, self.lo[1] + y as i32, self.lo[2] + (column / self.size[0]) as i32]
    }

    /// The six blocks beside one; none for a block of the box's rim.
    fn beside(&self, i: usize) -> Option<[usize; 6]> {
        let p = self.at(i);
        let inside = (0..3).all(|k| p[k] > self.lo[k] && p[k] < self.lo[k] + self.size[k] as i32 - 1);
        let (column, row) = (self.size[1], self.size[1] * self.size[0]);
        inside.then(|| [i - 1, i + 1, i - column, i + column, i - row, i + row])
    }

    /// The few blocks joined to `start` with nothing but air round them;
    /// `None` when there are more than a few.
    fn crumb(&self, start: usize) -> Option<Vec<usize>> {
        // (Most of the land goes on straight down.)
        if start % self.size[1] >= CRUMB && self.solid[start - CRUMB..=start].iter().all(|s| *s) {
            return None;
        }
        let (mut piece, mut k) = (vec![start], 0);
        while k < piece.len() {
            for i in self.beside(piece[k])? {
                if self.solid[i] && !piece.contains(&i) {
                    piece.push(i);
                }
            }
            if piece.len() > CRUMB {
                return None;
            }
            k += 1;
        }
        Some(piece)
    }
}

/// Dig with `dig` as [`keeping_dry`], and take away the few blocks of the
/// land it leaves with nothing but air around them. What was built is left:
/// matter with a terrain of its own, the other levels, whatever stands over
/// the ground.
fn leaving_none_loose(edit: &mut Edit, brush: &Brush, center: [f32; 3], more: f32, mode: SculptMode, dig: impl FnOnce(&mut Edit) -> usize) -> usize {
    if mode != SculptMode::Remove {
        return dig(edit);
    }
    let brush = voxel::within_reach(brush);
    let reach = brush.reach().max(brush.radius.max(0.5)) + more + 2.0 + CRUMB as f32;
    let (lo, hi): ([i32; 3], [i32; 3]) = (center.map(|c| (c - reach).floor() as i32), center.map(|c| (c + reach).ceil() as i32));
    let before = Solids::read(edit.dim(), lo, hi);
    let changed = dig(edit);
    if changed == 0 {
        return 0;
    }
    let after = Solids::read(edit.dim(), lo, hi);
    let mut loose = Vec::new();
    for gone in (0..after.solid.len()).filter(|&i| before.solid[i] && !after.solid[i]) {
        for start in after.beside(gone).into_iter().flatten().filter(|&i| after.solid[i]) {
            if loose.contains(&start) {
                continue;
            }
            let of_the_land = |i: usize| {
                let [x, y, z] = after.at(i);
                let l = [x, y, z].map(|v| v.rem_euclid(voxel::SIZE));
                let own = edit.dim().voxels.get(ChunkPos::containing(x, y, z)).is_some_and(|c| c.terrain(l[0], l[1], l[2]).is_some());
                y < after.land[i / after.size[1]] && !own && edit.dim().selection.as_ref().is_none_or(|s| s.get(x, z) >= crate::selection::HALF)
            };
            if let Some(piece) = after.crumb(start).filter(|p| p.iter().all(|&i| of_the_land(i))) {
                loose.extend(piece);
            }
        }
    }
    for i in loose.iter().copied() {
        let [x, y, z] = after.at(i);
        let l = [x, y, z].map(|v| v.rem_euclid(voxel::SIZE));
        edit.voxel_chunk_mut(ChunkPos::containing(x, y, z)).set(l[0], l[1], l[2], 0);
    }
    changed + loose.len()
}

/// The levels that change for the columns `dug` (by z, x): that of the water
/// they touch, the lowest first, which goes on into the dry holes joined to
/// them; none for those no water comes to.
fn settle(dim: &Dimension, dug: &BTreeMap<(i32, i32), Column>) -> BTreeMap<(i32, i32), i16> {
    const BESIDE: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];
    let mut stacks: HashMap<TilePos, Option<TileStack>> = HashMap::new();
    let mut read = |z: i32, x: i32| -> Option<(Column, Vec<Span>)> {
        let stack = stacks.entry(TilePos::containing(x, z)).or_insert_with_key(|pos| TileStack::new(dim, *pos, false)).as_ref()?;
        let mut spans = Vec::new();
        let read = Column::read(stack, local_index(x, z), &mut spans);
        Some((dug.get(&(z, x)).copied().unwrap_or(read), spans))
    };
    let mut filled: BTreeMap<(i32, i32), i16> = BTreeMap::new();
    let mut from = BinaryHeap::new();
    for &(z, x) in dug.keys() {
        for (dz, dx) in BESIDE {
            let at = (z + dz, x + dx);
            if let Some((c, _)) = read(at.0, at.1).filter(|(c, _)| c.wet) {
                from.push(Reverse((c.level, at)));
            }
        }
    }
    while let Some(Reverse((level, (z, x)))) = from.pop() {
        let Some((source, spans)) = read(z, x) else { continue };
        let water: Vec<(i32, i32)> = air(&spans, source.floor, level as i32).collect();
        for (dz, dx) in BESIDE {
            let at = (z + dz, x + dx);
            if filled.contains_key(&at) {
                continue;
            }
            let Some((c, spans)) = read(at.0, at.1).filter(|(c, _)| c.takes(level as i32)) else { continue };
            // (Side by side at some height, not one over a wall of the other.)
            if air(&spans, c.floor, level as i32).any(|a| water.iter().any(|w| a.0 < w.1 && w.0 < a.1)) {
                filled.insert(at, level);
                from.push(Reverse((level, at)));
            }
        }
    }
    for (at, c) in dug {
        // (Land lower than the level it holds, matter built in a sea and
        // dug again, keeps it: that sea is all round.)
        if !filled.contains_key(at) && c.level != NO_FLUID && c.level as i32 > c.floor && c.level as i32 <= c.land {
            filled.insert(*at, NO_FLUID);
        }
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{BrushShape, Profile};
    use crate::history::History;
    use crate::tile::Tile;
    use crate::world::World;

    /// Land at 72 over a sea at 62 that starts at x 40, its bed at 50; a pond
    /// at 70 round (-60, -40), its bed at 64. (Every column of the land holds
    /// the sea's level, as generated land does.)
    fn land() -> World {
        let mut w = crate::generate::generate(&crate::generate::GenParams { tiles_x: 2, tiles_z: 2, landform: crate::generate::Landform::Flat, sea_level: 62, ..Default::default() });
        let ground = w.dims[0].ground_mut();
        for pos in ground.positions().collect::<Vec<_>>() {
            let r = pos.rect();
            let mut t = Tile::ground(72.0, 1, 62);
            for (x, z) in (r.z0..r.z1).flat_map(|z| (r.x0..r.x1).map(move |x| (x, z))) {
                let c = local_index(x, z);
                if x >= 40 {
                    t.top.set(c, 50.0);
                } else if (x + 60).pow(2) + (z + 40).pow(2) < 100 {
                    t.top.set(c, 64.0);
                    t.fluid.set(c, 70);
                }
            }
            ground.insert(pos, t);
        }
        w
    }

    fn ball(radius: f32) -> Brush {
        Brush { shape: BrushShape::Circle, radius, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 }
    }

    fn dab(w: &mut World, h: &mut History, at: [f32; 3], r: f32, mode: SculptMode) {
        sculpt_at(&mut h.edit(w, 0), &ball(r), at, None, 1.0, mode);
    }

    /// The water of a column, and the top of its highest block.
    fn at(w: &World, x: i32, z: i32) -> (Vec<(i32, i32)>, i32) {
        let stack = TileStack::new(&w.dims[0], TilePos::containing(x, z), false).unwrap();
        let (mut spans, mut fluids) = (Vec::new(), Vec::new());
        stack.spans(local_index(x, z), &mut spans);
        stack.fluids(local_index(x, z), &spans, &mut fluids);
        (fluids, spans.last().unwrap().y1)
    }

    /// What every column holds, and the sculpted chunks, to compare.
    type Whole = (Vec<(u32, i16, u16)>, Vec<(ChunkPos, crate::voxel::VoxelChunk)>);

    fn whole(w: &World) -> Whole {
        let ground = w.dims[0].ground();
        let mut at: Vec<TilePos> = ground.positions().collect();
        at.sort_by_key(|p| (p.z, p.x));
        let mut voxels: Vec<_> = w.dims[0].voxels.iter().map(|(p, c)| (p, (**c).clone())).collect();
        voxels.sort_by_key(|v| v.0);
        let mut columns = Vec::new();
        for p in at {
            let t = ground.view(p).unwrap();
            columns.extend((0..crate::coords::TILE_AREA).map(|c| (t.top.get(c).to_bits(), t.fluid.get(c), t.terrain.get(c))));
        }
        (columns, voxels)
    }

    #[test]
    fn a_hole_in_dry_land_is_dry_until_it_reaches_the_sea() {
        let (mut w, mut h) = (land(), History::default());
        let start = whole(&w);
        // As it was: the hole fills with a sea 40 blocks away.
        h.begin("Before", 0);
        voxel::sculpt(&mut h.edit(&mut w, 0), &ball(6.0), [0.5, 66.0, 0.5], 1.0, SculptMode::Remove);
        voxel::sculpt(&mut h.edit(&mut w, 0), &ball(6.0), [0.5, 60.0, 0.5], 1.0, SculptMode::Remove);
        h.commit();
        assert_eq!(at(&w, 0, 0), (vec![(54, 62)], 54));
        // Such a hole of an older map is left alone by a dig that is not in it.
        let kept = whole(&w);
        h.begin("Elsewhere", 0);
        dab(&mut w, &mut h, [0.5, 70.0, 60.5], 5.0, SculptMode::Remove);
        h.commit();
        assert_eq!(at(&w, 0, 0).0, vec![(54, 62)]);
        h.undo(&mut w);
        assert!(whole(&w) == kept);
        h.undo(&mut w);
        assert!(whole(&w) == start, "undone");

        // Dug now: dry.
        h.begin("Dig", 0);
        for y in [68.0, 64.0, 60.0] {
            dab(&mut w, &mut h, [0.5, y, 0.5], 6.0, SculptMode::Remove);
        }
        h.commit();
        assert_eq!(at(&w, 0, 0), (vec![], 54));
        assert_eq!(w.dims[0].ground().view(TilePos::containing(20, 0)).unwrap().fluid.get(local_index(20, 0)), 62, "the land not dug holds what it held");
        let dry = whole(&w);
        // A trench from it toward the sea, a wall left: still dry.
        h.begin("Dig", 0);
        for x in (6..=30).step_by(3) {
            for y in [68.0, 63.0, 60.0] {
                dab(&mut w, &mut h, [x as f32 + 0.5, y, 0.5], 4.0, SculptMode::Remove);
            }
        }
        h.commit();
        for x in 0..34 {
            assert!(at(&w, x, 0).0.is_empty(), "x {x}");
        }
        // Joined: the sea runs in, to the far end of the first hole.
        h.begin("Dig", 0);
        for x in [33, 36, 39] {
            for y in [68.0, 63.0, 60.0] {
                dab(&mut w, &mut h, [x as f32 + 0.5, y, 0.5], 4.0, SculptMode::Remove);
            }
        }
        h.commit();
        for x in -4..60 {
            let (water, top) = at(&w, x, 0);
            assert!(top < 62 && water == [(top, 62)], "x {x}: {water:?} over {top}");
        }
        // One step takes the water back, one more the trench, and the last
        // the hole; and done again, it is all there.
        let joined = whole(&w);
        h.undo(&mut w);
        assert!((0..34).all(|x| at(&w, x, 0).0.is_empty()));
        h.undo(&mut w);
        assert!(whole(&w) == dry);
        h.undo(&mut w);
        assert!(whole(&w) == start);
        for _ in 0..3 {
            h.redo(&mut w);
        }
        assert!(whole(&w) == joined);
    }

    #[test]
    fn a_canal_dug_from_the_sea_fills_as_it_goes() {
        let (mut w, mut h) = (land(), History::default());
        h.begin("Dig", 0);
        for x in (10..=40).rev().step_by(3) {
            for y in [68.0, 63.0, 60.0] {
                dab(&mut w, &mut h, [x as f32 + 0.5, y, 0.5], 4.0, SculptMode::Remove);
            }
            let (water, top) = at(&w, x, 0);
            assert!(water == [(top, 62)], "x {x}: {water:?}");
        }
        // The right button fills it again with rock: no water is left in it,
        // and dug again by the sea, it fills.
        for x in (28..=40).step_by(2) {
            for y in [58.0, 62.0, 66.0, 70.0] {
                dab(&mut w, &mut h, [x as f32 + 0.5, y, 0.5], 5.0, SculptMode::Add);
            }
        }
        assert_eq!(at(&w, 32, 0).0, vec![]);
        assert_eq!(at(&w, 14, 0).0.len(), 1, "what is left of it keeps its water");
        for x in (28..=40).step_by(2) {
            for y in [72.0, 68.0, 63.0, 60.0] {
                dab(&mut w, &mut h, [x as f32 + 0.5, y, 0.5], 4.0, SculptMode::Remove);
            }
        }
        let (water, top) = at(&w, 32, 0);
        assert_eq!(water, [(top, 62)]);
        h.commit();
    }

    #[test]
    fn matter_added_changes_no_water() {
        let (mut w, mut h) = (land(), History::default());
        h.begin("Dig", 0);
        for y in [68.0, 63.0, 60.0] {
            dab(&mut w, &mut h, [0.5, y, 0.5], 6.0, SculptMode::Remove);
        }
        h.commit();
        let fluids = |w: &World| whole(w).0.into_iter().map(|c| c.1).collect::<Vec<_>>();
        let was = fluids(&w);
        h.begin("Add", 0);
        dab(&mut w, &mut h, [0.5, 57.0, 0.5], 4.0, SculptMode::Add);
        dab(&mut w, &mut h, [44.5, 58.0, 0.5], 6.0, SculptMode::Add);
        h.commit();
        assert!(fluids(&w) == was);
        assert!(at(&w, 0, 0).0.is_empty() && at(&w, 0, 0).1 > 58, "the hole partly filled: still dry");
    }

    #[test]
    fn a_hole_from_a_ponds_side_takes_the_ponds_water() {
        let (mut w, mut h) = (land(), History::default());
        assert_eq!(at(&w, -60, -40), (vec![(64, 70)], 64));
        h.begin("Dig", 0);
        for x in [-49, -46, -43] {
            for y in [70.0, 66.0] {
                dab(&mut w, &mut h, [x as f32 + 0.5, y, -39.5], 4.0, SculptMode::Remove);
            }
        }
        h.commit();
        for x in -60..-42 {
            let (water, top) = at(&w, x, -40);
            assert!(water == [(top, 70)], "x {x}: {water:?} over {top}");
        }
        // Not touching it: dry, though deeper than the pond.
        h.begin("Dig", 0);
        for y in [70.0, 64.0, 60.0] {
            dab(&mut w, &mut h, [-20.5, y, -39.5], 4.0, SculptMode::Remove);
        }
        h.commit();
        assert_eq!(at(&w, -21, -40), (vec![], 56));
    }

    /// A dab through the foot of a pinnacle takes its tip away with it, not a
    /// post built beside it cut the same way, nor a block built in the air.
    #[test]
    fn no_block_of_the_land_is_left_in_the_air() {
        let (mut w, mut h) = (land(), History::default());
        w.dims[0].ground_mut().tile_mut(TilePos::containing(0, 0)).unwrap().top.set(local_index(0, 0), 76.0);
        h.begin("Build", 0);
        {
            let mut edit = h.edit(&mut w, 0);
            for (x, y) in (72..76).map(|y| (20, y)).chain([(22, 77)]) {
                let chunk = edit.voxel_chunk_mut(ChunkPos::containing(x, y, 0));
                chunk.set(x & 15, y & 15, 0, 255);
                chunk.set_terrain(x & 15, y & 15, 0, Some(crate::registry::TerrainId(2)));
            }
        }
        h.commit();
        let was = whole(&w);
        h.begin("Dig", 0);
        dab(&mut w, &mut h, [0.5, 72.0, 0.5], 2.0, SculptMode::Remove);
        dab(&mut w, &mut h, [20.5, 72.0, 0.5], 2.0, SculptMode::Remove);
        h.commit();
        assert_eq!(at(&w, 0, 0).1, 70, "the tip went with its foot");
        assert_eq!(at(&w, 20, 0).1, 76, "the post was built");
        assert_eq!(at(&w, 22, 0).1, 78, "and so was the block");
        h.undo(&mut w);
        assert!(whole(&w) == was);
    }

    #[test]
    fn digging_from_another_level_and_over_the_tiles_borders_keeps_dry() {
        let (mut w, mut h) = (land(), History::default());
        let k = w.dims[0].add_level("Rock", crate::level::LevelKind::Solid);
        h.begin("Dig", 0);
        for y in [68.0, 63.0, 60.0] {
            sculpt_at(&mut h.edit(&mut w, k), &ball(8.0), [0.0, y, 0.0], None, 1.0, SculptMode::Remove);
        }
        h.commit();
        for (x, z) in [(-3, -3), (3, -3), (-3, 3), (3, 3)] {
            assert!(at(&w, x, z).0.is_empty() && at(&w, x, z).1 < 60, "{x}, {z}");
        }
    }
}
