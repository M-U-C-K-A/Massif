//! The built-in species as they grow by the habit of their kind (see
//! [`crate::treegen::habit`]): what Grow trees offers, and what every tool
//! grows on a map played with Conquest Reforged, in the mod's own pieces of
//! wood and sprigs of leaves, at the trees' real sizes.
//!
//! [`builtin`] stays as it was: a map of the game's blocks, its graphs and
//! its scripts keep their trees, block for block.

use super::*;
use crate::blockset::Tubes;
use crate::treegen::{Crown, Form, habit};

/// What a built-in species grows as.
struct Kind {
    id: &'static str,
    habit: &'static str,
    /// How tall a grown one is, in blocks.
    height: f32,
    /// How wide its crown is, against its habit's own.
    wide: f32,
    stems: u8,
    /// Whether it stands dead.
    dead: bool,
}

const fn kind(id: &'static str, habit: &'static str, height: f32) -> Kind {
    Kind { id, habit, height, wide: 1.0, stems: 1, dead: false }
}

/// The built-in species that have a habit. (A habit this version does not
/// know leaves its species as it was.)
const KINDS: [Kind; 30] = [
    kind("oak", "oak", 18.0),
    kind("big_oaks", "oak", 20.0),
    kind("great_oak", "oak", 26.0),
    kind("pale_oaks", "pale_oak", 17.0),
    kind("beech", "beech", 20.0),
    kind("birch", "paper_birch", 16.0),
    kind("birches", "paper_birch", 18.0),
    kind("poplar", "poplar", 19.0),
    kind("cherry", "cherry", 9.0),
    kind("cherry_trees", "cherry", 9.0),
    kind("willow", "willow", 14.0),
    kind("willows", "willow", 14.0),
    kind("acacia", "acacia", 9.0),
    kind("acacias", "acacia", 9.0),
    kind("rainforest_giants", "kapok", 30.0),
    kind("spruce", "spruce", 21.0),
    kind("tall_spruces", "spruce", 25.0),
    Kind { wide: 0.7, ..kind("slender_spruces", "spruce", 21.0) },
    kind("fir", "fir", 20.0),
    kind("firs", "fir", 20.0),
    kind("larches", "larch", 20.0),
    kind("pine", "pine", 19.0),
    kind("giant_sequoia", "redwood", 44.0),
    kind("giant_redwoods", "redwood", 44.0),
    Kind { dead: true, ..kind("dead", "oak", 13.0) },
    Kind { dead: true, ..kind("dead_trees", "oak", 13.0) },
    Kind { stems: 4, ..kind("bush", "bush", 3.5) },
    Kind { stems: 4, ..kind("bushes", "bush", 3.5) },
    Kind { stems: 4, ..kind("azalea_bushes", "azalea", 3.0) },
    kind("palm_trees", "palm", 12.0),
];

/// How tall each of a species' variants grows against it, where it has a
/// habit: a wood of trees of one height is a plantation. The first is as
/// tall as the species, and no other.
const HEIGHTS: [f32; VARIANTS] = [1.0, 0.8, 1.12, 0.66, 0.92, 0.74, 1.06, 0.86];

/// Whether block set `set` has all that trees of a habit are laid with.
pub fn lays_habits(set: &BlockSet) -> bool {
    set.tubes.as_ref().is_some_and(Tubes::lays_habits)
}

/// The settings of a tree of habit `name`, `height` blocks tall, in the wood
/// and the leaves of its kind: in the blocks of `set`, or in the game's.
/// None for a habit that is not known, or that `set` cannot lay.
pub fn of_habit(name: &str, height: f32, set: Option<&Arc<BlockSet>>) -> Option<TreeParams> {
    if set.is_some_and(|s| !lays_habits(s)) {
        return None;
    }
    let own = habit::named(name)?;
    let blocks: &BlockSet = match set {
        Some(s) => s,
        None => BlockSet::vanilla(true),
    };
    let look = blocks.looks.get(name)?;
    Some(TreeParams {
        habit: name.to_owned(),
        engine: Engine::Habit,
        height,
        trunk: habit::TRUNK,
        start: own.bole as f32,
        length: own.wide as f32,
        leaf_density: habit::DENSITY,
        // (A shrub that grows from a stool has several.)
        stems: if own.stool > 0.0 && height as f64 > own.stool { 3 } else { 0 },
        crown: if own.strand > 0.0 { Crown::Weeping } else if own.conifer() { Crown::Cone } else { Crown::Round },
        wood: look.wood.clone(),
        leaves: look.leaves.clone(),
        survival: set.is_none(),
        block_set: set.cloned(),
        ..TreePreset::Oak.params_at(TreeScale::Game)
    })
}

/// How built-in species `id` grows by its habit: in the blocks of `set`, at
/// its real size, or in the game's, at the size it has in the game. One of
/// British Columbia's is of its real size in both. None for one that has no
/// habit there.
fn by_habit(id: &str, set: Option<&Arc<BlockSet>>) -> Option<TreeParams> {
    let Some(k) = KINDS.iter().find(|k| k.id == id) else {
        return british_columbia::one(|i, _| i == id, set)?.recipe.grown();
    };
    let game = || TreePreset::ALL.into_iter().find(|&p| preset_id(p) == id).map(|p| p.params_at(TreeScale::Game).height);
    let height = if set.is_none() { game().unwrap_or(k.height) } else { k.height };
    let mut p = of_habit(k.habit, height, set)?;
    if k.dead {
        p.form = Form::Dead;
        // (Of the greyest bark that has all the pieces.)
        if set.is_some() {
            p.wood = "acacia".into();
        }
    }
    Some(TreeParams { length: p.length * k.wide, stems: if k.stems > 1 { k.stems } else { p.stems }, ..p })
}

/// How built-in species `s` was laid in the blocks of a mod before it had a
/// habit: by the rules, at the game's size, the tree pack's kinds from the
/// nearest of the generator's.
fn before(s: &Species) -> TreeParams {
    let mut p = match &s.recipe {
        Recipe::Grown(p) => p.clone(),
        Recipe::Pack(k) => match k {
            TreeKind::TallSpruce | TreeKind::SlenderSpruce | TreeKind::Larch => TreePreset::Spruce,
            TreeKind::Fir => TreePreset::Fir,
            TreeKind::Redwood => TreePreset::GiantSequoia,
            TreeKind::BigOak | TreeKind::Rainforest | TreeKind::Azalea | TreeKind::Bush | TreeKind::PaleOak => TreePreset::Oak,
            TreeKind::Birch => TreePreset::Birch,
            TreeKind::Cherry => TreePreset::Cherry,
            TreeKind::Dead => TreePreset::Dead,
            TreeKind::Palm => TreePreset::Palm,
            TreeKind::Acacia => TreePreset::Acacia,
            TreeKind::Willow => TreePreset::Willow,
        }
        .params_at(TreeScale::Game),
    };
    swap(&mut p);
    p
}

/// The mod's wood and leaves for the game's, which the mod keeps; the
/// palm's and the cherry's have none.
fn swap(p: &mut TreeParams) {
    let (wood, leaves) = match p.wood.as_str() {
        "oak" => ("beech", "conquest:beech_tree_leaves"),
        "dark_oak" => ("horse_chestnut", "conquest:horse_chestnut_leaves"),
        "spruce" => ("norway_spruce", "conquest:dark_spruce_needles"),
        "birch" => ("aspen", "conquest:aspen_leaves"),
        "acacia" => ("olive", "conquest:cypress_leaves"),
        "mangrove" => ("willow", "conquest:weeping_willow_leaves"),
        _ => return,
    };
    p.wood = wood.into();
    if !matches!(p.leaves.as_str(), "azalea" | "flowering_azalea") {
        p.leaves = leaves.into();
    }
}

/// Lay `p` in the blocks of the mod of `set`: in the wood and the leaves its
/// habit has there when it is in its own, else in the mod's own trees' for
/// the game's.
pub fn lay_in(p: &mut TreeParams, set: &Arc<BlockSet>) {
    let looks = p.blocks().looks.get(&p.habit).zip(set.looks.get(&p.habit)).map(|(a, b)| (a.clone(), b.clone()));
    let (wood, leaves) = (p.wood.clone(), p.leaves.clone());
    swap(p);
    if let Some((from, to)) = looks {
        if wood == from.wood {
            p.wood = to.wood;
        }
        if leaves == from.leaves {
            p.leaves = to.leaves;
        }
    }
    p.survival = false;
    p.block_set = Some(set.clone());
}

/// Whether `a` and `b` are the same settings, their seeds and the block
/// sets they carry aside (a map keeps the one of when it was made).
fn alike(a: &TreeParams, b: &TreeParams) -> bool {
    let bare = |p: &TreeParams| TreeParams { block_set: None, seed: 0, survival: true, ..p.clone() };
    bare(a) == bare(b)
}

/// Whether species `s` of a map is the map's own: one it made, or a built-in
/// one with settings of its own. One that is as this version or one before
/// grows it, in whichever blocks, is not.
pub fn is_edited(s: &Species) -> bool {
    let Some(b) = builtin().into_iter().find(|b| b.id == s.id) else {
        let Recipe::Grown(p) = &s.recipe else { return true };
        return !by_habit(&s.id, p.block_set.as_ref()).is_some_and(|q| alike(p, &q));
    };
    let Recipe::Grown(p) = &s.recipe else { return s.recipe != b.recipe };
    let grand = TreePreset::ALL.into_iter().find(|&k| preset_id(k) == s.id).map(|k| k.params_at(TreeScale::Grand));
    let laid = grand.clone().filter(|_| p.block_set.is_some()).map(|mut q| {
        swap(&mut q);
        q
    });
    let known = [b.recipe.clone().grown(), grand, laid, p.block_set.is_some().then(|| before(&b)), by_habit(&s.id, p.block_set.as_ref())];
    !known.iter().flatten().any(|q| alike(p, q))
}

/// Species `s` as Grow trees and the tools show and grow it: in the blocks
/// of `set` on a map of its mod, in the game's without one. A built-in one
/// grows by its habit, where it has one; the map's own keep their settings,
/// laid in the mod's blocks.
pub fn renewed(s: &Species, set: Option<&Arc<BlockSet>>) -> Species {
    let recipe = if is_edited(s) {
        let mut recipe = s.recipe.clone();
        if let (Recipe::Grown(p), Some(set)) = (&mut recipe, set)
            && p.block_set.is_none()
        {
            lay_in(p, set);
        }
        recipe
    } else {
        match (by_habit(&s.id, set), set) {
            (Some(p), _) => Recipe::Grown(p),
            (None, set) => match builtin().into_iter().find(|b| b.id == s.id).zip(set) {
                Some((b, set)) => Recipe::Grown(TreeParams { block_set: Some(set.clone()), ..before(&b) }),
                None => s.recipe.clone(),
            },
        }
    };
    Species { recipe, ..s.clone() }
}

/// The settings of species `id`, grown by `p`, by the habit it has now: its
/// built-in one's, or for a species of the map's own that of its wood, as
/// tall as it is and of its wood and leaves. None when `p` has one, or none
/// is known for it.
pub fn grown_anew(id: &str, p: &TreeParams) -> Option<TreeParams> {
    if !p.habit.is_empty() || p.crown == Crown::Palm {
        return None;
    }
    let set = p.block_set.as_ref().filter(|s| lays_habits(s));
    let mut q = match by_habit(id, set) {
        Some(q) => q,
        None => {
            let has = |names: &[&str]| names.iter().any(|n| p.wood.contains(n));
            let habit = match p.crown {
                Crown::Weeping => "willow",
                Crown::Umbrella if has(&["spruce", "pine"]) => "pine",
                _ if has(&["larch"]) => "larch",
                _ if has(&["spruce", "pine", "fir"]) => "spruce",
                _ if has(&["birch", "aspen"]) => "paper_birch",
                _ if has(&["beech", "ash"]) => "beech",
                _ => "oak",
            };
            let mut q = of_habit(habit, p.height, set)?;
            (q.wood, q.leaves) = (p.wood.clone(), p.leaves.clone());
            q
        }
    };
    (q.seed, q.form, q.foliage, q.snow, q.moss, q.lean) = (p.seed, p.form, p.foliage, p.snow, p.moss, p.lean);
    Some(q)
}

/// Every species of a map of species `own`, as they grow in the blocks of
/// `set` (see [`renewed`]).
pub fn all_in(own: &[Species], set: &Arc<BlockSet>) -> Vec<Species> {
    every(own).iter().map(|s| renewed(s, Some(set))).collect()
}

/// Keep in `reg` every species as it grows in the blocks of `set`: what the
/// trees that a tool adds from then on are made of. Gives the ids of those
/// that changed.
pub fn renew(reg: &mut Registry, set: &Arc<BlockSet>) -> Vec<String> {
    let new = all_in(&reg.species, set);
    let changed = new.iter().filter(|s| find(&reg.species, &s.id).is_none_or(|had| had.recipe != s.recipe)).map(|s| s.id.clone()).collect();
    reg.species = new;
    changed
}

/// Whether object layer `k` of `reg` has trees of a species that grows
/// otherwise in the blocks of `set`: of the game's blocks, or as the mod's
/// were laid before.
pub fn outgrown(reg: &Registry, k: usize, set: &Arc<BlockSet>) -> bool {
    let Some(layer) = reg.object_layers.get(k).filter(|l| !l.removed) else { return false };
    let mut known: std::collections::HashMap<&str, bool> = Default::default();
    layer.objects.iter().filter_map(|o| reg.objects.get(o.0 as usize)).any(|o| {
        let Some(origin) = o.origin.as_deref() else { return false };
        // (Of the mod's blocks, by the wood of its name.)
        !o.palette.iter().any(|b| set.requires.iter().any(|m| b.strip_prefix(m.as_str()).is_some_and(|rest| rest.starts_with(':'))))
            || *known.entry(origin.species.as_str()).or_insert_with(|| find(&reg.species, &origin.species).is_some_and(|s| renewed(&s, Some(set)).recipe != s.recipe))
    })
}

impl Species {
    /// Whether it grows by a habit (see [`crate::treegen::habit`]).
    pub fn has_habit(&self) -> bool {
        matches!(&self.recipe, Recipe::Grown(p) if p.engine == Engine::Habit && !p.habit.is_empty())
    }

    /// How tall its variant `k` grows against the species.
    pub(super) fn variant_height(&self, k: usize) -> f32 {
        if self.has_habit() { HEIGHTS[k % VARIANTS] } else { 1.0 }
    }

    /// `origin` of a tree this species did not grow before, for it: of its
    /// variant's height.
    pub(super) fn of_its_height(&self, origin: Origin) -> Origin {
        let scale = if origin.scale == 1.0 { self.variant_height(origin.variant as usize) } else { origin.scale };
        Origin { scale, ..origin }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> Arc<BlockSet> {
        Arc::new(serde_json::from_str(include_str!("../../../massif-app/assets/workshop/conquest_trees.json")).unwrap())
    }

    #[test]
    fn built_in_species_grow_by_their_habit_in_the_mods_blocks() {
        let set = set();
        assert!(lays_habits(&set));
        let ids: Vec<String> = builtin().into_iter().map(|s| s.id).collect();
        for k in &KINDS {
            assert!(ids.iter().any(|i| i == k.id), "{} is no built-in species", k.id);
        }
        let species = all_in(&[], &set);
        assert_eq!(species.iter().map(|s| &s.id).collect::<Vec<_>>(), ids.iter().collect::<Vec<_>>());
        for s in &species {
            let Recipe::Grown(p) = &s.recipe else { panic!("{} is of the game's blocks", s.id) };
            assert!(p.block_set.as_ref().is_some_and(|s| Arc::ptr_eq(s, &set)), "{}: a copy of the set of its own", s.id);
            let known = KINDS.iter().find(|k| k.id == s.id).is_some_and(|k| habit::named(k.habit).is_some());
            assert_eq!(s.has_habit(), known, "{}", s.id);
            if known {
                let look = &set.looks[&p.habit];
                let wood = if p.form == Form::Dead { "acacia" } else { look.wood.as_str() };
                assert_eq!((p.wood.as_str(), &p.leaves), (wood, &look.leaves), "{}", s.id);
                assert!(p.height >= 3.0 && !p.survival, "{}", s.id);
            }
        }
        // British Columbia's are found in them too, on such a map alone.
        for s in british_columbia(None) {
            let Recipe::Grown(p) = find(&species, &s.id).expect("on every map").recipe else { panic!() };
            assert_eq!((p.block_set.is_some(), &p.wood), (true, &set.looks[&s.id].wood), "{}", s.id);
            assert_eq!(offered(&species).iter().find(|o| o.id == s.id), find(&species, &s.id).as_ref());
            assert_eq!(renewed(&s, Some(&set)).recipe, Recipe::Grown(p));
        }
        assert_eq!(offered(&species).len(), species.len() + 41);
        // The common ones have.
        for id in ["oak", "big_oaks", "birch", "birches", "beech", "spruce", "tall_spruces", "pine", "willow", "willows", "larches"] {
            assert!(species.iter().any(|s| s.id == id && s.has_habit()), "{id}");
        }
    }

    #[test]
    fn a_maps_own_species_keep_their_settings() {
        let set = set();
        // The built-in ones as this version, one before or an older map has
        // them are nobody's own.
        let grand = Species { recipe: Recipe::Grown(TreePreset::Oak.params_at(TreeScale::Grand)), ..find(&[], "oak").unwrap() };
        for s in builtin().into_iter().chain([grand]) {
            assert!(!is_edited(&s), "{}", s.id);
            let was = Species { recipe: Recipe::Grown(TreeParams { block_set: Some(set.clone()), ..before(&s) }), ..s.clone() };
            assert!(!is_edited(&was), "{} as it was laid", s.id);
            let now = renewed(&s, Some(&set));
            assert!(!is_edited(&now), "{} as it is laid", s.id);
            assert_eq!(renewed(&was, Some(&set)), now, "{}", s.id);
            assert_eq!(renewed(&now, Some(&set)), now, "{}: once is enough", s.id);
            assert!(!is_edited(&renewed(&s, None)), "{} in the game's blocks", s.id);
        }
        // One it edited is, and is laid in the mod's blocks as it is.
        let mut oak = find(&[], "oak").unwrap();
        let Recipe::Grown(p) = &mut oak.recipe else { panic!() };
        p.height = 7.0;
        assert!(is_edited(&oak));
        let Recipe::Grown(p) = renewed(&oak, Some(&set)).recipe else { panic!() };
        assert_eq!((p.height, p.engine, p.wood.as_str(), p.block_set.is_some()), (7.0, Engine::Rules, "beech", true));
        assert_eq!(renewed(&oak, None), oak);
        let mine = Species { id: "my_oak".into(), ..oak };
        assert!(is_edited(&mine));
    }

    #[test]
    fn a_maps_trees_are_renewed_where_they_stand() {
        let set = set();
        let mut reg = Registry::vanilla();
        let n = install(&find(&[], "big_oaks").unwrap(), &mut reg) as usize - 1;
        assert!(outgrown(&reg, n, &set));
        assert!(renew(&mut reg, &set).iter().any(|id| id == "big_oaks"));
        assert!(renew(&mut reg, &set).is_empty(), "once is enough");
        let count = reg.object_layers[n].objects.len();
        assert_eq!(regrow_layer(&mut reg, n), count);
        assert!(!outgrown(&reg, n, &set));
        // Of several heights, the small ones smaller, all of one wood.
        let trees: Vec<&ObjectDef> = reg.object_layers[n].objects.iter().map(|o| &reg.objects[o.0 as usize]).collect();
        let tall: Vec<i32> = trees.iter().map(|d| d.size[1].into()).collect();
        let (full, small) = tall.split_at(VARIANTS);
        assert!(full.iter().max().unwrap() - full.iter().min().unwrap() >= 6, "{tall:?}");
        assert!(small.iter().max() < full.iter().max(), "{tall:?}");
        for d in &trees {
            assert!(d.palette.iter().any(|b| b.starts_with("conquest:")), "{}", d.name);
        }
        let again: Vec<ObjectDef> = reg.objects.clone();
        regrow_layer(&mut reg, n);
        assert!(again == reg.objects, "the same trees again");
    }
}
