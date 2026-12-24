//! The trees of the species that have a habit, laid in the game's blocks and
//! in Conquest Reforged's: what a tree must never look like. No wood cut
//! open under the sky, the wood and the leaves of its own species, limbs to
//! be seen between its masses of leaves, a crown neither a ball nor a box, a
//! foot wider than the trunk over it, one stool for several stems, and the
//! same tree again when it is older, dead, cut down or fallen.

use massif_core::blockset::BlockSet;
use massif_core::objects::ObjectDef;
use massif_core::species::of_habit;
use massif_core::treegen::habit::{NAMES, grown, named, sizes};
use massif_core::treegen::{Form, TreeParams, grow, plant};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

type Key = (i32, i32, i32);

/// A habit, its woods and leaves in Conquest Reforged's blocks, then in the
/// game's (a part of their names).
type Made = (&'static str, &'static [&'static str], &'static [&'static str], &'static str, &'static str);
const OF: [Made; 56] = [
    ("paper_birch", &["birch"], &["minecraft:birch_leaves", "conquest:beech_tree_leaves"], "birch", "birch"),
    ("water_birch", &["orange_pine"], &["conquest:ash_tree_leaves"], "spruce", "birch"),
    ("red_alder", &["acacia"], &["minecraft:dark_oak_leaves"], "acacia", "oak"),
    ("mountain_alder", &["oak"], &["conquest:beech_tree_leaves", "minecraft:dark_oak_leaves"], "oak", "oak"),
    ("oak", &["oak"], &["minecraft:dark_oak_leaves", "minecraft:oak_leaves"], "oak", "oak"),
    ("beech", &["beech"], &["conquest:beech_tree_leaves"], "acacia", "oak"),
    ("pine", &["pine"], &["conquest:pine_needles"], "spruce", "spruce"),
    ("willow", &["willow", "acacia"], &["conquest:weeping_willow_leaves", "conquest:downy_willow_leaves"], "oak", "oak"),
    ("spruce", &["spruce"], &["minecraft:spruce_leaves", "conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_"], "spruce", "spruce"),
    ("larch", &["larch", "beech"], &["conquest:larch_"], "spruce", "spruce"),
    ("pale_oak", &["ash", "beech"], &["conquest:downy_willow_leaves"], "birch", "birch"),
    ("poplar", &["alder", "acacia"], &["conquest:beech_tree_leaves"], "birch", "birch"),
    ("cherry", &["cherry", "oak"], &["conquest:pink_cherry_blossoms"], "cherry", "cherry"),
    ("acacia", &["acacia"], &["minecraft:acacia_leaves"], "acacia", "acacia"),
    ("kapok", &["beech"], &["minecraft:jungle_leaves"], "jungle", "jungle"),
    ("bush", &["oak"], &["conquest:beech_tree_leaves", "minecraft:oak_leaves"], "oak", "oak"),
    ("azalea", &["oak"], &["minecraft:azalea_leaves", "minecraft:flowering_azalea_leaves"], "oak", "azalea"),
    ("fir", &["spruce"], &["minecraft:spruce_leaves", "conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_"], "spruce", "spruce"),
    ("redwood", &["orange_pine", "spruce_dead"], &["minecraft:spruce_leaves", "conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_"], "mangrove", "spruce"),
    ("western_redcedar", &["mangrove", "norway_spruce_dead"], &["conquest:light_spruce_", "conquest:larch_"], "mangrove", "spruce"),
    ("yellow_cedar", &["acacia", "norway_spruce_dead"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "acacia", "spruce"),
    ("rocky_mountain_juniper", &["mangrove", "acacia"], &["conquest:olive_tree_leaves"], "mangrove", "spruce"),
    ("lodgepole_pine", &["light_pine", "acacia"], &["conquest:pine_needles"], "acacia", "spruce"),
    ("ponderosa_pine", &["orange_pine"], &["conquest:pine_needles"], "oak", "spruce"),
    ("whitebark_pine", &["ash", "beech"], &["conquest:pine_needles"], "acacia", "spruce"),
    ("limber_pine", &["light_pine", "acacia"], &["conquest:pine_needles"], "spruce", "spruce"),
    ("western_white_pine", &["acacia"], &["conquest:pine_needles"], "spruce", "spruce"),
    ("western_larch", &["orange_pine", "norway_spruce_dead"], &["conquest:larch_"], "mangrove", "spruce"),
    ("tamarack", &["norway_spruce"], &["conquest:larch_"], "spruce", "spruce"),
    ("alpine_larch", &["acacia", "norway_spruce_dead"], &["conquest:larch_"], "oak", "spruce"),
    ("white_spruce", &["acacia", "norway_spruce_dead"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "acacia", "spruce"),
    ("engelmann_spruce", &["norway_spruce"], &["conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_", "minecraft:spruce_leaves"], "spruce", "spruce"),
    ("sitka_spruce", &["norway_spruce"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "acacia", "spruce"),
    ("black_spruce", &["dark_oak", "norway_spruce_dead"], &["conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_"], "spruce", "spruce"),
    ("grand_fir", &["acacia", "norway_spruce_dead"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "acacia", "spruce"),
    ("amabilis_fir", &["acacia", "norway_spruce_dead"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "acacia", "spruce"),
    ("subalpine_fir", &["acacia", "norway_spruce_dead"], &["conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_", "minecraft:spruce_leaves"], "acacia", "spruce"),
    ("western_hemlock", &["norway_spruce"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "dark_oak", "spruce"),
    ("mountain_hemlock", &["cherry", "norway_spruce_dead"], &["conquest:dark_spruce_needles", "conquest:spruce_leaf", "conquest:light_spruce_", "minecraft:spruce_leaves"], "dark_oak", "spruce"),
    ("douglas_fir", &["oak", "norway_spruce_dead"], &["conquest:light_spruce_", "conquest:larch_", "minecraft:spruce_leaves"], "spruce", "spruce"),
    ("western_yew", &["orange_pine", "oak"], &["conquest:dark_spruce_needles", "minecraft:spruce_leaves"], "mangrove", "spruce"),
    ("pacific_dogwood", &["rowan", "acacia"], &["conquest:beech_tree_leaves", "conquest:white_cherry_blossoms"], "oak", "oak"),
    ("bigleaf_maple", &["oak"], &["conquest:horse_chestnut_leaves", "conquest:ash_tree_leaves"], "acacia", "oak"),
    ("douglas_maple", &["acacia"], &["conquest:ash_tree_leaves"], "spruce", "oak"),
    ("vine_maple", &["beech"], &["conquest:horse_chestnut_leaves", "conquest:beech_tree_leaves"], "oak", "oak"),
    ("arbutus", &["orange_pine"], &["conquest:dark_beech_tree_leaves", "conquest:holly_leaves"], "stripped_mangrove", "azalea"),
    ("black_hawthorn", &["acacia"], &["conquest:dark_beech_tree_leaves"], "spruce", "oak"),
    ("cascara", &["ash", "beech"], &["conquest:dark_beech_tree_leaves", "conquest:ash_tree_leaves"], "spruce", "oak"),
    ("garry_oak", &["acacia"], &["minecraft:dark_oak_leaves", "minecraft:oak_leaves"], "dark_oak", "oak"),
    ("pacific_crab_apple", &["apple", "acacia"], &["conquest:apple_tree_leaves"], "spruce", "oak"),
    ("choke_cherry", &["oak"], &["conquest:dark_beech_tree_leaves", "conquest:ash_tree_leaves"], "spruce", "oak"),
    ("pin_cherry", &["cherry", "oak"], &["conquest:dark_beech_tree_leaves", "conquest:horse_chestnut_leaves"], "mangrove", "oak"),
    ("bitter_cherry", &["cherry", "oak"], &["conquest:dark_beech_tree_leaves", "conquest:white_cherry_blossoms"], "mangrove", "oak"),
    ("black_cottonwood", &["acacia"], &["conquest:dark_beech_tree_leaves", "conquest:beech_tree_leaves"], "spruce", "oak"),
    ("balsam_poplar", &["alder", "acacia"], &["conquest:beech_tree_leaves", "conquest:ash_tree_leaves"], "oak", "oak"),
    ("trembling_aspen", &["aspen", "birch"], &["conquest:ash_tree_leaves", "conquest:beech_tree_leaves"], "birch", "birch"),
];

/// Those whose crown is a column a few blocks wide, which has no room for
/// masses apart.
const SLIM: [&str; 2] = ["poplar", "lodgepole_pine"];

fn leafy(state: &str) -> bool {
    let name = state.split('[').next().unwrap();
    ["leaves", "needles", "_leaf", "blossoms"].iter().any(|w| name.contains(w))
}

/// How wide a piece of wood stands, seen from over it.
fn thick(state: &str) -> f32 {
    let layer = state.split("layer=").nth(1).and_then(|s| s[..1].parse::<usize>().ok()).unwrap_or(0);
    if state.contains("vertical_quarter") {
        [0.0, 0.125, 0.25, 0.5, 0.75][layer]
    } else if state.contains("_log_pillar") {
        [0.0, 0.25, 0.5, 0.75, 0.375, 0.125][layer]
    } else if state.contains("vertical_slab") {
        // (A log cut on one side, or a plank at a trunk's foot.)
        if layer == 4 { 0.875 } else { 0.25 }
    } else if state.contains("_branch") || state.contains("slab") {
        0.3
    } else {
        1.0
    }
}

struct Tree {
    habit: &'static str,
    modded: bool,
    height: f32,
    wood: HashMap<Key, String>,
    leaves: HashMap<Key, String>,
}

impl Tree {
    /// East, up and south of its anchor.
    fn of(habit: &'static str, p: &TreeParams, def: &ObjectDef) -> Tree {
        let [w, h, l] = def.size.map(|v| v as i32);
        assert_eq!(def.blocks.len() as i32, w * h * l);
        let (mut wood, mut leaves) = (HashMap::new(), HashMap::new());
        for (i, &b) in def.blocks.iter().enumerate().filter(|b| *b.1 != 0) {
            let i = i as i32;
            let k = (i % w - def.anchor[0] as i32, i / (w * l) - def.anchor[1] as i32, i / w % l - def.anchor[2] as i32);
            let state = def.palette[b as usize].clone();
            if leafy(&state) { leaves.insert(k, state) } else { wood.insert(k, state) };
        }
        Tree { habit, modded: p.block_set.is_some(), height: p.height, wood, leaves }
    }

    fn any(&self, k: Key) -> bool {
        self.wood.contains_key(&k) || self.leaves.contains_key(&k)
    }

    /// How many blocks tall it stands.
    fn high(&self) -> i32 {
        self.wood.keys().chain(self.leaves.keys()).map(|k| k.1 + 1).max().unwrap_or(0)
    }

    /// Its leaves' outline seen along an axis: how long it is against that
    /// of a box round it (1 for a ball or a box), the share of the box it
    /// fills, and how wide the box is.
    fn outline(&self, east: bool) -> (f32, f32, i32) {
        let s: HashSet<(i32, i32)> = self.leaves.keys().map(|k| (if east { k.0 } else { k.2 }, k.1)).collect();
        let round: usize = s.iter().map(|&(a, y)| [(a + 1, y), (a - 1, y), (a, y + 1), (a, y - 1)].iter().filter(|q| !s.contains(q)).count()).sum();
        let span = |v: Vec<i32>| v.iter().max().unwrap() - v.iter().min().unwrap() + 1;
        let (w, h) = (span(s.iter().map(|q| q.0).collect()), span(s.iter().map(|q| q.1).collect()));
        (round as f32 / (2 * (w + h)) as f32, s.len() as f32 / (w * h) as f32, w)
    }
}

type Check = fn(&Tree) -> Result<(), String>;

/// What is said of a tree that fails it, and the check.
const CHECKS: [(&str, Check); 8] = [
    ("limbs bare on its leaves", sheltered),
    ("wood cut open under the sky", closed),
    ("another species' blocks", of_its_species),
    ("a crown of one lump", lobed),
    ("a mass on a pole", limbs_show),
    ("a foot no wider than the trunk", flared),
    ("feet apart", on_one_foot),
    ("a foot over the ground", grounded),
];

fn closed(t: &Tree) -> Result<(), String> {
    let mut top: HashMap<(i32, i32), i32> = HashMap::new();
    for &(x, y, z) in t.wood.keys().chain(t.leaves.keys()) {
        let high = top.entry((x, z)).or_insert(y);
        *high = y.max(*high);
    }
    let open: Vec<_> = t.wood.iter().filter(|(k, s)| k.1 > 1 && top[&(k.0, k.2)] == k.1 && thick(s) >= 0.5).collect();
    if open.is_empty() { Ok(()) } else { Err(format!("{open:?}")) }
}

fn of_its_species(t: &Tree) -> Result<(), String> {
    let (_, woods, leaves, wood, leaf) = OF.iter().find(|o| o.0 == t.habit).expect("every habit is in the table");
    let strange = |s: &&String| match (t.modded, leafy(s)) {
        (true, false) => !woods.iter().any(|w| s.contains(w)),
        (true, true) => !leaves.iter().any(|l| s.starts_with(l)),
        (false, false) => ![format!("minecraft:{wood}_log["), format!("minecraft:{wood}_wood[")].iter().any(|w| s.starts_with(w)),
        (false, true) => !s.starts_with(&format!("minecraft:{leaf}_leaves")),
    };
    let mut found: Vec<&String> = t.wood.values().chain(t.leaves.values()).filter(strange).collect();
    found.sort();
    found.dedup();
    if found.is_empty() { Ok(()) } else { Err(format!("{found:?}")) }
}

fn lobed(t: &Tree) -> Result<(), String> {
    let (a, b) = (t.outline(true), t.outline(false));
    // (In the game's whole blocks its lobes may show from one side only.)
    let edge = if t.modded { a.0.min(b.0) } else { a.0.max(b.0) };
    // (A shrub is a few tufts, a sapling has one body yet, and where it is
    // a few blocks wide only a crown has no room for less.)
    if let Some((_, fill, wide)) = [a, b].into_iter().find(|s| t.height >= 9.0 && s.1 > 0.88 && s.2 > 6) {
        return Err(format!("its box is {fill} full, {wide} blocks wide"));
    }
    // (Those blocks show less, and a cone's or a column's outline is no
    // longer than its box's.)
    let slender = named(t.habit).unwrap().conifer() || SLIM.contains(&t.habit);
    let least = if t.height < 16.0 || slender && !t.modded { 0.0 } else if slender { 1.0 } else if t.modded { 1.12 } else { 1.04 };
    if edge < least { Err(format!("its outline is {edge} of a box's")) } else { Ok(()) }
}

fn limbs_show(t: &Tree) -> Result<(), String> {
    if t.height < 16.0 || !t.modded || named(t.habit).unwrap().conifer() {
        return Ok(());
    }
    let base = t.leaves.keys().map(|k| k.1).min().unwrap();
    let wide = t.leaves.keys().map(|k| k.0.abs().max(k.2.abs())).max().unwrap() + 1;
    let shows = |k: Key| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| (1..=2 * wide).all(|i| !t.any((k.0 + d.0 * i, k.1, k.2 + d.1 * i))));
    let n = t.wood.keys().filter(|k| k.1 > base + 1 && shows(**k)).count();
    if n < if SLIM.contains(&t.habit) { 3 } else { 10 } { Err(format!("{n} pieces of its wood show")) } else { Ok(()) }
}

/// Seen from over it, no limb lies on the leaves it comes out of, nor a step
/// from them, like a log thrown there: but for one or two, leaves are over it.
fn sheltered(t: &Tree) -> Result<(), String> {
    if !t.modded || named(t.habit).unwrap().conifer() {
        return Ok(());
    }
    let top = t.leaves.keys().map(|k| k.1).max().unwrap();
    // Leaves so many blocks round it, from one level to another over it.
    let leaves = |k: Key, by: i32, from: i32, to: i32| (from..=to).any(|y| (-by..=by).any(|x| (-by..=by).any(|z| t.leaves.contains_key(&(k.0 + x, k.1 + y, k.2 + z)))));
    let bare = |k: Key| (k.1 + 1..=top).all(|y| !t.any((k.0, y, k.2))) && !leaves(k, 1, 1, 2) && leaves(k, 2, -2, 1);
    let bare: Vec<_> = t.wood.iter().filter(|(k, s)| s.contains("_branch") && k.1 < top && bare(**k)).collect();
    if bare.len() > 2 { Err(format!("{bare:?}")) } else { Ok(()) }
}

fn flared(t: &Tree) -> Result<(), String> {
    // (A small kind's grown tree has a flare too.)
    let from = if matches!(t.habit, "acacia" | "cherry" | "willow") { grown(t.habit).unwrap() } else { 16.0 };
    if t.height < from || !t.modded {
        return Ok(());
    }
    // (The ground its wood takes up, level by level: of the trunk alone over
    // the foot, not of a limb that leaves it there.)
    let at = |y: i32, limbs: bool| t.wood.iter().filter(|(k, s)| k.1 == y && (limbs || s.contains("_log"))).map(|(_, s)| thick(s) * thick(s).max(0.5)).sum::<f32>();
    let (foot, over) = (at(0, true), at(2, false).min(at(3, false)));
    if foot <= over { Err(format!("{foot} square blocks of wood at the ground, {over} over it")) } else { Ok(()) }
}

fn on_one_foot(t: &Tree) -> Result<(), String> {
    let foot: HashSet<(i32, i32)> = t.wood.keys().filter(|k| k.1 == 0).map(|k| (k.0, k.2)).collect();
    let mut todo: Vec<_> = foot.iter().take(1).copied().collect();
    let mut one: HashSet<_> = todo.iter().copied().collect();
    while let Some((x, z)) = todo.pop() {
        for q in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (x + a, z + b))) {
            if foot.contains(&q) && one.insert(q) {
                todo.push(q);
            }
        }
    }
    if foot.is_empty() || one.len() < foot.len() { Err(format!("{} of {} blocks together", one.len(), foot.len())) } else { Ok(()) }
}

/// On a slope the blocks under a foot are what the ground is not: each root
/// and the trunk go on down.
fn grounded(t: &Tree) -> Result<(), String> {
    let over: Vec<_> = t.wood.keys().filter(|k| k.1 == 0 && !t.wood.contains_key(&(k.0, -1, k.2))).collect();
    if t.height >= 9.0 && !over.is_empty() { Err(format!("{over:?}")) } else { Ok(()) }
}

/// What lies of a fallen tree lies whole before its stump: its trunk along
/// the ground without a gap, limbs on it that hold to it, and nothing that
/// goes down into the ground as a foot does.
fn lies(t: &Tree) -> Result<(), String> {
    let trunk: HashSet<i32> = t.wood.iter().filter(|(k, s)| k.0 >= 2 && k.1 == 0 && (!t.modded || s.contains("axis=x") || s.contains("quarter_slab"))).map(|(k, _)| k.0).collect();
    let end = trunk.iter().max().copied().unwrap_or(0);
    let mut todo: Vec<Key> = t.wood.keys().copied().filter(|k| k.0 == 2 && k.1 == 0).collect();
    let mut one: HashSet<Key> = todo.iter().copied().collect();
    // (A piece of the mod's may reach half a block out of its own.)
    let by = if t.modded { 2 } else { 1 };
    while let Some((x, y, z)) = todo.pop() {
        for q in (-by..=by).flat_map(|a| (-by..=by).flat_map(move |b| (-by..=by).map(move |c| (x + a, y + b, z + c)))) {
            if t.wood.contains_key(&q) && one.insert(q) {
                todo.push(q);
            }
        }
    }
    let shrub = matches!(t.habit, "bush" | "azalea");
    match () {
        _ if !t.leaves.is_empty() => Err("leaves on it".into()),
        _ if end < 3 || (2..=end).any(|x| !trunk.contains(&x)) => Err(format!("a gap in its trunk, {end} blocks long")),
        _ if t.wood.keys().any(|k| k.0 >= 2 && k.1 < 0) => Err("wood under the ground it lies on".into()),
        _ if t.wood.keys().any(|k| !one.contains(k) && k.0 >= 2) => Err("wood that lies apart from its trunk".into()),
        _ if t.modded && !shrub && !named(t.habit).unwrap().conifer() && !t.wood.values().any(|s| s.contains("_branch")) => Err("a bare pole".into()),
        _ => Ok(()),
    }
}

/// Dead, a tree has the wood of the living one and none of its leaves; cut
/// down, no more than its foot; fallen, it lies.
fn withered(habit: &'static str, set: Option<&Arc<BlockSet>>, seed: u64) -> Result<(), String> {
    let height = grown(habit).unwrap().max(9.0);
    let tree = |form: Form| {
        let p = TreeParams { form, seed, ..of_habit(habit, height, set).unwrap() };
        Tree::of(habit, &p, &grow(&p, habit))
    };
    let long = |t: &Tree| t.wood.keys().map(|k| k.0).max().unwrap_or(0) - t.wood.keys().map(|k| k.0).min().unwrap_or(0) + 1;
    let [alive, dead, stump, fallen] = [Form::Alive, Form::Dead, Form::Stump, Form::Fallen].map(tree);
    match () {
        _ if !dead.leaves.is_empty() || !stump.leaves.is_empty() => Err("leaves on a dead tree".into()),
        _ if dead.high() > alive.high() + 1 || (dead.high() as f32) < 0.4 * height => Err(format!("{} blocks tall dead, {} alive", dead.high(), alive.high())),
        _ if !(1..=4).contains(&stump.high()) => Err(format!("a stump {} blocks tall", stump.high())),
        _ if long(&fallen) <= fallen.high() => Err(format!("fallen, {} blocks long and {} tall", long(&fallen), fallen.high())),
        _ => lies(&fallen).map_err(|e| format!("fallen: {e}")),
    }
}

/// All that is wrong with the trees of a habit: at every size it comes in, a
/// few of each, then dead, cut down and fallen.
fn faults(habit: &'static str, set: Option<&Arc<BlockSet>>) -> Vec<String> {
    let mut out = Vec::new();
    let mut younger = (0, 0);
    for &height in sizes(habit) {
        // (A great tree is long to grow; some species are clumps as well.)
        let seeds = if height > 40.0 { 1 } else if height > 25.0 { 2 } else { 3 };
        let clump = height >= 10.0 && ["birch", "alder", "aspen", "whitebark"].iter().any(|w| habit.contains(w));
        for (seed, stems) in (1..=seeds).map(|s| (s, 0)).chain(clump.then_some((4, 3))) {
            let p = TreeParams { seed, stems, ..of_habit(habit, height, set).expect("a habit") };
            let t = Tree::of(habit, &p, &grow(&p, habit));
            let named = |what: &str, e: String| format!("{habit} {height}, seed {seed}{}: {what}: {e}", if stems > 0 { ", a clump" } else { "" });
            out.extend(CHECKS.iter().filter_map(|(what, check)| check(&t).err().map(|e| named(what, e))));
            if seed == 1 {
                let now = (t.wood.len(), t.leaves.len());
                if now.0 < younger.0 || now.1 <= younger.1 {
                    out.push(named("no older than the size before", format!("{now:?} pieces of wood and leaves, {younger:?} in that one")));
                }
                younger = now;
            }
        }
    }
    out.extend((1..3).filter_map(|seed| withered(habit, set, seed).err().map(|e| format!("{habit}, seed {seed}: {e}"))));
    out
}

/// Grows and checks every habit, on every processor.
fn all(set: Option<Arc<BlockSet>>) {
    let (next, wrong) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()).min(8) {
            s.spawn(|| {
                while let Some(&habit) = NAMES.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = faults(habit, set.as_ref());
                    wrong.lock().unwrap().extend(found);
                }
            });
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    assert!(wrong.is_empty(), "{} faults:\n{}", wrong.len(), wrong.join("\n"));
}

/// A birch in the mod's tufts ends in a tip, not in a lump on a neck: about as
/// many of them on its highest level as right under it, or fewer.
#[test]
fn a_birch_ends_in_a_tip() {
    let set = Arc::new(serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap());
    let mut wrong = Vec::new();
    for (height, seed) in [12.0, 18.0, 26.0].into_iter().flat_map(|h| (1..=6).map(move |s| (h, s))) {
        let p = TreeParams { seed, stems: 1, ..of_habit("paper_birch", height, Some(&set)).unwrap() };
        let t = Tree::of("paper_birch", &p, &grow(&p, "paper_birch"));
        let top = t.leaves.keys().map(|k| k.1).max().unwrap();
        let on = |level: i32| t.leaves.keys().filter(|k| k.1 == level).count();
        if on(top) * 3 > on(top - 1).max(1) * 4 {
            wrong.push(format!("{height} blocks, seed {seed}: {} over {}", on(top), on(top - 1)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A dead tree in the game's blocks shows its limbs apart, where no leaves hide
/// them, and no lump of logs: away from what stands upright, next to none has
/// three others against its faces. It is as tall as in the mod's blocks. (Of
/// one stem: those of a clump lean, and go up by steps of logs side by side.)
#[test]
fn a_dead_tree_shows_its_limbs_in_the_games_blocks() {
    let set = Arc::new(serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap());
    let mut wrong = Vec::new();
    for habit in ["oak", "beech", "willow", "bigleaf_maple", "garry_oak", "cherry", "acacia", "pale_oak", "arbutus", "vine_maple", "limber_pine"] {
        let (mut lumps, mut apart) = (0, 0);
        for (height, seed) in [12.0, 18.0, 26.0].into_iter().flat_map(|h| (1..=3).map(move |s| (h, s))) {
            let of = |set: Option<&Arc<BlockSet>>| {
                let p = TreeParams { form: Form::Dead, seed, stems: 1, ..of_habit(habit, height, set).unwrap() };
                Tree::of(habit, &p, &grow(&p, habit))
            };
            let (t, modded) = (of(None), of(Some(&set)));
            if (t.high() - modded.high()).abs() > 2 {
                wrong.push(format!("{habit} {height}, seed {seed}: {} blocks tall, {} in the mod's", t.high(), modded.high()));
            }
            // The logs that stand four high or more: the trunk, and the ends
            // that go straight up.
            let runs = |k: Key, by: i32| (1..).take_while(|n| t.wood.contains_key(&(k.0, k.1 + by * n, k.2))).count();
            let post: HashSet<Key> = t.wood.keys().copied().filter(|&k| runs(k, 1) + runs(k, -1) >= 3).collect();
            let beside = |k: Key| (-1..=1).any(|x| (-1..=1).any(|z| post.contains(&(k.0 + x, k.1, k.2 + z))));
            for &k in t.wood.keys().filter(|k| k.1 > 1 && !beside(**k)) {
                let against = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)].iter().filter(|d| t.wood.contains_key(&(k.0 + d.0, k.1 + d.1, k.2 + d.2))).count();
                apart += 1;
                lumps += (against >= 3) as usize;
            }
        }
        if lumps * 100 > apart * 3 || apart < 60 {
            wrong.push(format!("{habit}: {lumps} logs in lumps, of the {apart} away from the trunk"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Snow lies on the tops open to the sky of a tree in the game's blocks, and
/// changes nothing else of it; the mod's sprays and tufts hold none.
#[test]
fn snow_lies_on_the_tops_of_the_games_blocks() {
    let set = Arc::new(serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap());
    for habit in ["oak", "spruce", "pine"] {
        let of = |snow: f32, set: Option<&Arc<BlockSet>>| {
            let p = TreeParams { snow, seed: 3, ..of_habit(habit, 14.0, set).unwrap() };
            let t = Tree::of(habit, &p, &grow(&p, habit));
            let (snow, wood): (HashMap<Key, String>, HashMap<Key, String>) = t.wood.into_iter().partition(|(_, s)| s.starts_with("minecraft:snow["));
            (snow, wood, t.leaves)
        };
        let ((none, wood, leaves), (snow, same, too)) = (of(0.0, None), of(0.6, None));
        assert!(none.is_empty() && wood == same && leaves == too, "{habit}: snow changes the tree");
        assert!(snow.len() > 8, "{habit}: snow on {} of its tops", snow.len());
        for (k, s) in &snow {
            assert!(leaves.contains_key(&(k.0, k.1 - 1, k.2)) || wood.contains_key(&(k.0, k.1 - 1, k.2)), "{habit}: snow at {k:?} on nothing");
            assert!(!wood.keys().chain(leaves.keys()).any(|q| (q.0, q.2) == (k.0, k.2) && q.1 > k.1), "{habit}: snow at {k:?} under the tree");
            assert!(["layers=1", "layers=2", "layers=3"].iter().any(|l| s.contains(l)), "{habit}: {s}");
        }
        assert!(of(0.6, Some(&set)).0.is_empty(), "{habit}: snow on the mod's tufts");
    }
}

#[test]
fn trees_of_every_habit_in_the_games_blocks() {
    all(None);
}

#[test]
fn trees_of_every_habit_in_conquest_reforgeds_blocks() {
    all(Some(Arc::new(serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap())));
}

/// A grown kapok stands on buttresses: walls that go down in steps from its
/// trunk, the same in the game's blocks, in the mod's and in the smooth tree.
#[test]
fn a_kapok_stands_on_buttresses() {
    let set: Arc<BlockSet> = Arc::new(serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap());
    let kapok = |height: f32, seed: u64, set: Option<&Arc<BlockSet>>| TreeParams { seed, ..of_habit("kapok", height, set).unwrap() };
    assert!(plant(&kapok(8.0, 1, None)).fins.is_empty(), "a young one has none");
    let mut faults = Vec::new();
    for (height, seed) in [18.0, 21.0, 30.0, 38.0].into_iter().flat_map(|h| (0..4).map(move |s| (h, s))) {
        let smooth = plant(&kapok(height, seed, None));
        let [x, z, _] = smooth.limbs[0][0].at;
        if !(3..=6).contains(&smooth.fins.len()) {
            faults.push(format!("{height} blocks tall, seed {seed}: {} buttresses", smooth.fins.len()));
        }
        for set in [None, Some(&set)] {
            let p = kapok(height, seed, set);
            let t = Tree::of("kapok", &p, &grow(&p, "kapok"));
            let up = |(x, z): (i32, i32)| (0..).take_while(|&y| t.wood.contains_key(&(x, y, z))).count() as i32;
            for b in &smooth.fins {
                // Out from the trunk by the side that it leaves.
                let (east, south) = (b.way.cos(), b.way.sin());
                let d = if east.abs() > south.abs() { (east.signum() as i32, 0) } else { (0, south.signum() as i32) };
                let row = if d.0 != 0 { (x.floor() as i32, (z + b.to * south).floor() as i32) } else { ((x + b.to * east).floor() as i32, z.floor() as i32) };
                let highs = (0..).map(|i| up((row.0 + d.0 * i, row.1 + d.1 * i))).take_while(|&h| h > 0);
                let wall: Vec<i32> = highs.skip_while(|&h| h > 8).collect();
                let long = b.to - b.from;
                let well = !wall.is_empty() && wall.is_sorted_by(|a, b| a >= b) && (wall.len() as f32 - long).abs() <= 1.0 && wall[0] as f32 <= b.height + 1.0 && wall[0] as f32 >= 0.4 * b.height;
                if !well {
                    faults.push(format!("{height} blocks tall, seed {seed}, {}: {wall:?} blocks high for {b:?}", if t.modded { "the mod's" } else { "the game's" }));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A great trunk in the mod's blocks is round: the outer corners of its four
/// logs are cut in, none less than under it but where a limb or a buttress
/// leaves by it.
#[test]
fn a_great_trunk_is_round() {
    let set: Arc<BlockSet> = Arc::new(serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap());
    let mut wrong = Vec::new();
    for (habit, seed) in ["kapok", "redwood", "douglas_fir"].into_iter().flat_map(|h| (0..4).map(move |s| (h, s))) {
        let p = TreeParams { seed, ..of_habit(habit, 34.0, Some(&set)).unwrap() };
        let t = Tree::of(habit, &p, &grow(&p, habit));
        let mut cut = 0;
        for ((x, z), facing) in [((-1, -1), "north"), ((0, -1), "east"), ((0, 0), "south"), ((-1, 0), "west")] {
            // Its outer corner.
            let (east, south) = (2 * x + 1, 2 * z + 1);
            let mut under = 0;
            for y in 0.. {
                let deep = match t.wood.get(&(x, y, z)) {
                    // (With bark on its end where the next one is cut.)
                    Some(s) if ["_log[axis=y]", "_log_bark[axis=y]", "_wood[axis=y]"].iter().any(|w| s.ends_with(w)) => 0,
                    Some(s) if s.contains("_log_vertical_corner[") => {
                        if !s.contains(&format!("facing={facing},")) {
                            wrong.push(format!("{habit}, seed {seed}: {s} at {:?}", (x, y, z)));
                        }
                        if s.contains("layer=4") { 1 } else { 2 }
                    }
                    _ => break,
                };
                let leaves = [(east, 0), (0, south), (east, south)].iter().any(|d| t.wood.contains_key(&(x + d.0, y, z + d.1)));
                if deep < under && !leaves {
                    wrong.push(format!("{habit}, seed {seed}: a corner at {:?} is cut less than under it", (x, y, z)));
                }
                under = under.max(deep);
                cut += deep.min(1);
            }
        }
        if cut < 12 {
            wrong.push(format!("{habit}, seed {seed}: {cut} corners are cut"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A tree stands turned and mirrored on a map: each piece of the mod's lies,
/// its state turned with the tree's, where the drawing of the state it became
/// says it does (the set's own measures of the mod's models).
#[test]
fn the_mods_pieces_follow_a_tree_turned_or_mirrored() {
    use serde_json::Value;
    let set: Value = serde_json::from_str(include_str!("../../massif-app/assets/workshop/conquest_trees.json")).unwrap();
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let point = |v: &Value, mid: f64| -> [f64; 3] { std::array::from_fn(|i| v.get(i).and_then(Value::as_f64).unwrap_or(0.0) - if i < 2 { mid } else { 0.0 }) };
    let mut lies: std::collections::BTreeMap<(&str, String), Vec<[f64; 3]>> = Default::default();
    let tubes = &set["tubes"];
    // (Some are named by a word that stands for a whole block: as on a map,
    // where they are turned under the block's own name.)
    let words: Vec<(String, &str)> = set["vars"].as_object().unwrap().iter().filter_map(|(k, v)| Some((format!("{{{k}}}"), v.as_str().filter(|v| v.starts_with("conquest:"))?))).collect();
    let mut put = |kind: &'static str, p: &Value, points: Vec<[f64; 3]>| {
        let block = words.iter().fold(p["block"].as_str().unwrap().to_owned(), |b, (word, block)| b.replace(word, block));
        lies.entry((kind, block)).or_insert(points);
    };
    for p in ["pieces", "steep"].iter().flat_map(|k| list(&tubes[k])) {
        put("limb", &p, vec![point(&p["a"], 0.5), point(&p["b"], 0.5)]);
    }
    for p in list(&tubes["quarters"]) {
        put("quarter", &p, vec![point(&p["corner"], 0.0)]);
    }
    for (kind, items) in [("root", ["corners", "steps", "walls", "planks"].iter().flat_map(|k| list(&tubes["roots"][k])).flat_map(|v| if v.is_array() { list(&v) } else { vec![v] }).collect::<Vec<_>>()), ("slab", list(&tubes["slabs"])), ("notch", list(&tubes["notches"]).iter().flat_map(&list).collect())] {
        for p in &items {
            put(kind, p, vec![point(&p["out"], 0.0)]);
        }
    }
    for p in list(&tubes["roots"]["stepped"]) {
        put("stepped", &p, vec![point(&p["out"], 0.0), point(&p["high"], 0.0)]);
    }
    for p in list(&tubes["needles"]).iter().flat_map(|n| ["rim", "under", "up"].map(|k| list(&n[k])).concat()) {
        put("needles", &p, vec![point(&p["out"], 0.0)]);
    }
    for p in list(&tubes["sprays"]) {
        put("spray", &p, vec![point(&p["at"], 0.5), point(&p["way"], 0.0)]);
    }
    let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.12);
    let (mut held, mut wrong) = (0, Vec::new());
    for ((kind, block), points) in &lies {
        for (turn, mirror) in (0..4).flat_map(|t| [(t, false), (t, true)]) {
            let state = massif_core::objects::transform_state(block, turn, mirror);
            // (Two of its limbs are drawn in two of their facings alone.)
            let Some(is) = lies.get(&(*kind, state.clone())) else { continue };
            let goes: Vec<[f64; 3]> = points.iter().map(|&[x, z, up]| {
                let (mut x, mut z) = (if mirror { -x } else { x }, z);
                for _ in 0..turn {
                    (x, z) = (-z, x);
                }
                [x, z, up]
            }).collect();
            // A limb is the same from one end or the other.
            if goes.iter().zip(is).all(|(a, b)| near(a, b)) || *kind == "limb" && goes.iter().rev().zip(is).all(|(a, b)| near(a, b)) {
                held += 1;
            } else {
                wrong.push(format!("{block} turned {turn}, mirrored {mirror}: {state} goes {is:.2?}, the tree {goes:.2?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} pieces of {}:\n{}", wrong.len(), wrong.len() + held, wrong.join("\n"));
    assert!(held > 1000, "{held} pieces read");
}
