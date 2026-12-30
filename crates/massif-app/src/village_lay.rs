//! A village built, put in the map: worked out away from the interface, on
//! a copy of the map, so that the window stays live however large the
//! village. The interface only puts what changed in place
//! ([`massif_core::history::History::put`]).

use massif_assets::Catalogue;
use massif_core::World;
use massif_core::history::{History, Worked};
use massif_core::settlements::{Footprint, Item, Settlements, Shape, Village, bounds};
use massif_core::structures::Structure;
use massif_structures::placed::Recipe;
use massif_structures::vanilla::Built;
use std::sync::Arc;

/// A village built, to be laid.
pub struct Laying {
    pub built: Built,
    pub dim: usize,
    pub replace: Option<u32>,
    pub recipe: Recipe,
    /// The village of the Village tool that owns it, if any.
    pub village: Option<u32>,
    /// Its districts of a pack of their own: each district, what was
    /// built in it, its recipe and what it replaces.
    pub parts: Vec<(u32, Built, Recipe, Option<u32>)>,
    /// Structures to take away.
    pub remove: Vec<u32>,
    /// The village as it was when this was asked.
    pub drawn: Option<Box<Village>>,
    /// The game's blocks, for its colours.
    pub catalogue: Option<Arc<Catalogue>>,
}

/// A village laid on a copy of the map.
pub struct Laid {
    pub worked: Worked,
    /// The number of its structure, and what is said of it.
    pub id: u32,
    pub buildings: usize,
    pub blocks: usize,
    pub villagers: usize,
}

/// The box of what village `v`, `built` its structure, has built, a little
/// round it, where its outline was fitted round its steps (not drawn by
/// hand, nor its Area painted) and is larger.
fn fitted(s: &Settlements, v: u32, built: &Structure) -> Option<Footprint> {
    let village = s.village(v)?;
    let o = bounds(&village.outline)?;
    let corners = [o.min, [o.max[0], o.min[1]], o.max, [o.min[0], o.max[1]]];
    let auto = !village.marks.is_empty() && village.outline.len() == 4 && corners.iter().all(|c| village.outline.contains(c)) && !village.marks.iter().any(|m| matches!(m.shape, Shape::Cells { .. }) && m.step == massif_structures::village::layout::AREA);
    if !auto {
        return None;
    }
    let r = built.columns();
    let mut all = vec![[r.x0, r.z0], [r.x1 - 1, r.z1 - 1]];
    all.extend(s.buildings.iter().filter(|b| b.village == Some(v)).map(|b| b.footprint()).flat_map(|f| [f.min, f.max]));
    all.extend(village.districts.iter().flat_map(|d| d.outline.iter().copied()));
    all.extend(village.marks.iter().filter_map(|m| m.shape.bounds()).flat_map(|(a, b)| [a, b]));
    let f = bounds(&all)?;
    let f = Footprint { min: [0, 1].map(|k| (f.min[k] - AROUND).max(o.min[k])), max: [0, 1].map(|k| (f.max[k] + AROUND).min(o.max[k] - 1)) };
    (f.min != o.min || f.max != [o.max[0] - 1, o.max[1] - 1]).then_some(f)
}

/// How far round what it built a village is framed, in blocks.
const AROUND: i32 = 6;

/// How long the last one took to be laid, in milliseconds.
#[cfg(test)]
pub static TOOK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Laying {
    /// The village of `world` it was built for, or that owned the one it
    /// replaces.
    pub fn owner(&self, world: &World) -> Option<u32> {
        self.village.or_else(|| self.replace.and_then(|r| world.dims.get(self.dim)?.structures.iter().find(|s| s.id == r)).and_then(|s| match s.owner {
            Some(Item::Village(v)) => Some(v),
            _ => None,
        }))
    }

    /// Lay it on a copy of `world`, which stays as it is.
    pub fn lay(&self, world: &World) -> Laid {
        #[cfg(test)]
        let started = std::time::Instant::now();
        let dim = self.dim;
        let owner = self.owner(world);
        let mut map = world.copy_unfrozen();
        let mut history = History::new(1);
        let catalogue = self.catalogue.as_deref();
        let mut built = self.built.clone();
        // What it found round it, and the draw of its houses.
        let local = |b: &Built, r: &Recipe| b.palette.clone().zip(match r {
            Recipe::Village { seed, .. } => Some(*seed),
            _ => None,
        });
        crate::structure_tool::colors_of(&mut built.structure, catalogue);
        built.structure.id = map.dims[dim].next_structure_id();
        built.structure.recipe = Some(self.recipe.to_json());
        let id = built.structure.id;
        built.structure.owner = owner.map(Item::Village);
        if let Some(v) = owner {
            built.structure.name = map.dims[dim].settlements.village(v).map(|v| v.name.clone()).unwrap_or_else(|| built.structure.name.clone());
        }
        // A village of the Village tool: each of its buildings one
        // of the map's, to select, move, turn and delete.
        let homes = owner.map(|_| crate::settlements_ui::take_homes(&mut built)).unwrap_or_default();
        let pieces = owner.map(|_| crate::settlements_ui::take_buildings(&mut built)).unwrap_or_default();
        let streets = if owner.is_some() { crate::settlements_ui::streets_of(&built) } else { Vec::new() };
        let modded = owner.and_then(|v| map.dims[dim].settlements.village(v)).and_then(|v| v.settings.modded.clone());
        crate::settlements_ui::pave(&mut built.structure, modded.as_deref());
        crate::structure_tool::colors_of(&mut built.structure, catalogue);
        history.begin("Village", dim);
        {
            let mut edit = history.edit(&mut map, 0);
            for r in &self.remove {
                if let Some(k) = edit.dim().structures.iter().position(|s| s.id == *r) {
                    massif_core::structures::take_away(&mut edit, k);
                }
            }
            crate::structure_tool::apply_placed(&mut edit, &mut built, self.replace);
            if let Some(v) = owner {
                let mut s = (*edit.dim().settlements).clone();
                crate::settlements_ui::settle_built(&mut s, v, None, (homes, pieces), streets, local(&built, &self.recipe), self.drawn.as_deref());
                if let Some(v) = s.village_mut(v) {
                    v.cut_off = built.cut_off as u32;
                    // Its outline fitted round its steps, as far as a town
                    // may reach: the map frames what stands.
                    v.frame = None;
                }
                if let Some(f) = fitted(&s, v, &built.structure)
                    && let Some(v) = s.village_mut(v)
                {
                    v.frame = Some(f);
                }
                // Its districts of a pack of their own, each
                // a structure the district owns.
                for (d, part, recipe, replace) in &self.parts {
                    let d = *d;
                    if s.district(d).is_none() {
                        continue;
                    }
                    let mut part = part.clone();
                    crate::structure_tool::colors_of(&mut part.structure, catalogue);
                    part.structure.id = edit.dim().next_structure_id();
                    part.structure.recipe = Some(recipe.to_json());
                    part.structure.owner = Some(Item::District(d));
                    part.structure.name = s.district(d).map(|(_, d)| d.name.clone()).unwrap_or_default();
                    let homes = crate::settlements_ui::take_homes(&mut part);
                    let pieces = crate::settlements_ui::take_buildings(&mut part);
                    let streets = crate::settlements_ui::streets_of(&part);
                    crate::settlements_ui::pave(&mut part.structure, modded.as_deref());
                    crate::structure_tool::colors_of(&mut part.structure, catalogue);
                    crate::structure_tool::apply_placed(&mut edit, &mut part, *replace);
                    crate::settlements_ui::settle_built(&mut s, v, Some(d), (homes, pieces), streets, local(&part, recipe), self.drawn.as_deref());
                }
                edit.set_settlements(s);
            }
        }
        // Its fashion reaches the smaller villages built before
        // it, and larger ones' reach it.
        if owner.is_some() {
            let mut s = (*map.dims[dim].settlements).clone();
            crate::village_links::pass_on(&massif_structures::ground::MapGround::new(&map, dim), &mut s);
            history.edit(&mut map, 0).set_settlements(s);
        }
        history.commit();
        let buildings = match owner {
            Some(v) => map.dims[dim].settlements.buildings.iter().filter(|b| b.village == Some(v) && b.of_pack()).count(),
            None => built.structure.pieces.len(),
        };
        let tiles = massif_core::history::changed(&mut map.dims[dim]);
        let worked = Worked::between(world, &mut map, dim, tiles);
        #[cfg(test)]
        TOOK.store(started.elapsed().as_millis() as u64, std::sync::atomic::Ordering::Relaxed);
        Laid { worked, id, buildings, blocks: built.structure.block_count(), villagers: built.structure.entities.len() }
    }
}
