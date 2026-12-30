//! The carpentry of the houses of `massif_core::facade`: every wooden
//! piece, every lantern and all the masonry is joined to the ground through pieces that
//! really touch, as their models have them (a quarter of a block that stops
//! short of a post does not touch it), and no beam sticks out into the air.
//!
//! It reads Conquest Reforged's own models, from its instance found here or
//! at MASSIF_CONQUEST_INSTANCE: without it, it says so and passes.
//! MASSIF_FRAMES=<file>: what is wrong is written there, a line a piece.

#[path = "../../massif-core/src/facade/mod.rs"]
#[allow(dead_code, unused_imports)]
mod facade;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

type P = [i32; 3];

/// What a state fills: the sixteenths of a block just inside its faces.
type Shape = HashSet<P>;

fn shape(lib: &massif_render::models::Library, state: &str) -> Shape {
    let (name, props) = match state.split_once('[') {
        Some((n, rest)) => (n, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
        None => (state, Vec::new()),
    };
    let mut out = Shape::new();
    for q in lib.quads(name, &props) {
        let cross = [q.u[1] * q.v[2] - q.u[2] * q.v[1], q.u[2] * q.v[0] - q.u[0] * q.v[2], q.u[0] * q.v[1] - q.u[1] * q.v[0]];
        let long = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let area = long(cross);
        if area < 1e-6 {
            continue;
        }
        // (Its corners go round so that the cross looks into the solid; the
        // triangles' of a mesh the other way.)
        let inward = cross.map(|c| c / area / 16.0 * if q.triangle { -0.3 } else { 0.3 });
        let steps = |v: [f32; 3]| (long(v) * 32.0).ceil().max(1.0) as i32;
        let (nu, nv) = (steps(q.u), steps(q.v));
        for a in 0..nu {
            for b in 0..nv {
                let (s, t) = ((a as f32 + 0.5) / nu as f32, (b as f32 + 0.5) / nv as f32);
                if q.triangle && s + t > 1.0 {
                    continue;
                }
                out.insert([0, 1, 2].map(|k| ((q.origin[k] + q.u[k] * s + q.v[k] * t + inward[k]) * 16.0).floor() as i32));
            }
        }
    }
    out
}

/// The sixteenths of `a` that lie against `b`, `at` blocks from it.
fn contact(a: &Shape, b: &Shape, at: P) -> Vec<P> {
    let off = at.map(|v| v * 16);
    a.iter()
        .filter(|p| {
            let q = [0, 1, 2].map(|k| p[k] - off[k]);
            b.contains(&q) || (0..3).any(|k| [-1, 1].iter().any(|d| { let mut n = q; n[k] += d; b.contains(&n) }))
        })
        .copied()
        .collect()
}

fn is(state: &str, of: &[&str]) -> bool {
    let name = state.split('[').next().unwrap_or(state);
    of.iter().any(|w| name.contains(w))
}

/// Carpentry, and what hangs from it.
fn wooden(s: &str) -> bool {
    is(s, &["beam", "wood", "plank", "corbel", "log", "lintel", "painted", "lantern"]) && !living(s)
}

/// What grows is not built.
fn living(s: &str) -> bool {
    // (Ground under moss is ground.)
    // (A tree's boughs are Minecraft's own bark, which no house has.)
    s.starts_with("minecraft:oak_wood[") || !is(s, &["block", "dirt", "covered"]) && is(s, &["leaves", "branch", "pine_log", "blossoms", "grass", "fern", "flower", "vine", "ivy", "moss_", "bush", "daisy", "bamboo", "lily", "water", ":cabbage", ":barley"])
}

/// What carries nothing: tiles lie on the wood, they do not hold it. (A
/// floor of tiles is ground.)
fn borne(s: &str) -> bool {
    // (A full block of tiles holds a finial, as tracery its glass.)
    living(s) || !is(s, &["sandstone_tiles", "stone_tiles", "circular_glass"]) && !(s.ends_with("roof_tiles") && !s.contains('[')) && is(s, &["tile", "lantern", "curtain", "glass", "pane", "shutters"])
}

/// What must be carried: the wood and what hangs from it, and all that is
/// built but what only lies on it (tiles; dates hang among the fronds; the
/// light behind a pane is not seen).
fn laid(s: &str) -> bool {
    wooden(s) || !borne(s) && !is(s, &["cocoa", "glowstone", "moss"])
}

struct Wrong {
    at: P,
    state: String,
    why: &'static str,
}

fn judge(blocks: &BTreeMap<P, String>, shapes: &mut HashMap<String, Shape>, lib: &massif_render::models::Library) -> Vec<Wrong> {
    for s in blocks.values() {
        if !shapes.contains_key(s) {
            shapes.insert(s.clone(), shape(lib, s));
        }
    }
    let mut known: HashMap<(&str, &str, P), i32> = HashMap::new();
    let shapes = &*shapes;
    let around: Vec<P> = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z]))).filter(|d| *d != [0, 0, 0]).collect();
    let mut touches = |a: P, d: P| -> bool {
        let (Some(s), Some(t)) = (blocks.get(&a), blocks.get(&[a[0] + d[0], a[1] + d[1], a[2] + d[2]])) else { return false };
        // (Four sixteenths square: a corner or an edge joins nothing. A
        // lantern hangs from a ring or a chain, finer than that.)
        let need = if is(s, &["lantern", "rope", "chain", "bell"]) || is(t, &["lantern", "rope", "chain", "bell"]) { 1 } else { 4 };
        *known.entry((s, t, d)).or_insert_with(|| contact(&shapes[s], &shapes[t], d).len() as i32) >= need
    };
    // From the ground up through what can carry.
    let mut held: HashSet<P> = HashSet::new();
    let mut next: Vec<P> = blocks.iter().filter(|(p, s)| !borne(s) && !blocks.contains_key(&[p[0], p[1] - 1, p[2]]) && !wooden(s) && p[1] <= 8).map(|(p, _)| *p).collect();
    held.extend(&next);
    while let Some(p) = next.pop() {
        if borne(&blocks[&p]) {
            continue;
        }
        for &d in &around {
            let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if !held.contains(&q) && touches(p, d) {
                held.insert(q);
                next.push(q);
            }
        }
    }
    let mut out: Vec<Wrong> = blocks.iter().filter(|(p, s)| laid(s) && !shapes[*s].is_empty() && !held.contains(*p)).map(|(p, s)| Wrong { at: *p, state: s.clone(), why: "nothing carries it" }).collect();
    // Slender pieces, end to end: how far they go past what they touch.
    let slender = |p: &P| -> Option<usize> {
        let s = blocks.get(p).filter(|s| wooden(s) && !borne(s))?;
        let range = |k: usize| (shapes[s].iter().map(|v| v[k]).min().unwrap_or(0), shapes[s].iter().map(|v| v[k]).max().unwrap_or(0) + 1);
        let r = [range(0), range(1), range(2)];
        let long: Vec<usize> = (0..3).filter(|&k| r[k].1 - r[k].0 >= 14).collect();
        (long.len() == 1 && (0..3).all(|k| k == long[0] || r[k].1 - r[k].0 <= 10)).then(|| long[0])
    };
    let mut seen: HashSet<P> = HashSet::new();
    for p in blocks.keys() {
        let Some(k) = slender(p) else { continue };
        if !seen.insert(*p) {
            continue;
        }
        let mut run = vec![*p];
        loop {
            let mut d = [0; 3];
            d[k] = 1;
            let last = *run.last().unwrap();
            let q = [last[0] + d[0], last[1] + d[1], last[2] + d[2]];
            if slender(&q) != Some(k) || !touches(last, d) {
                break;
            }
            seen.insert(q);
            run.push(q);
        }
        let (mut lo, mut hi, mut from, mut to) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for r in &run {
            let s = &shapes[&blocks[r]];
            for v in s {
                lo = lo.min(r[k] * 16 + v[k]);
                hi = hi.max(r[k] * 16 + v[k]);
            }
            for &d in &around {
                let q = [r[0] + d[0], r[1] + d[1], r[2] + d[2]];
                let Some(t) = blocks.get(&q).filter(|t| !run.contains(&q) && (!borne(t) || k == 1) && held.contains(&q)) else { continue };
                let c = contact(s, &shapes[t], d);
                if c.len() >= 4 {
                    from = from.min(c.iter().map(|v| r[k] * 16 + v[k]).min().unwrap());
                    to = to.max(c.iter().map(|v| r[k] * 16 + v[k]).max().unwrap());
                }
            }
        }
        if !held.contains(p) {
            continue;
        }
        let why = match k {
            1 if to < hi - 1 => "a post that reaches nothing",
            1 if from > lo + 1 => "a post on nothing",
            // (A gutter comes out of its wall by a block; the end of a laid
            // beam is five sixteenths longer than its block.)
            0 | 2 if run.len() == 1 && blocks[p].contains("beam_horizontal") && from <= to => continue,
            0 | 2 if from - lo > 11 || hi - to > 11 => "an end in the air",
            _ => continue,
        };
        out.push(Wrong { at: *p, state: blocks[p].clone(), why });
    }
    out
}

/// A scene of a seed.
type Draw = fn(u64) -> facade::Scene;

/// The third all poor, the fourth all rich.
fn ask(seed: u64) -> facade::town::Ask {
    facade::town::Ask { seed, houses: 40, wealth: match seed { 3 => 0.0, 4 => 1.0, _ => 0.5 }, slope: 5 }
}

/// Towns laid on lanes as the village generator's are, on their land.
fn sand(seed: u64) -> facade::Scene {
    on_land(facade::desert_town_on(facade::town::trial(), &ask(seed)))
}

fn japan(seed: u64) -> facade::Scene {
    on_land(facade::japanese_town_on(facade::town::trial(), &ask(seed)))
}

fn medieval(seed: u64) -> facade::Scene {
    on_land(facade::medieval_town_on(facade::town::trial(), &ask(seed)))
}

fn on_land(t: facade::town::Town) -> facade::Scene {
    let land = facade::town::trial();
    let floors: HashMap<[i32; 2], i32> = t.floors.iter().copied().collect();
    let mut blocks = t.blocks();
    for (k, &floor) in land.floor.iter().enumerate() {
        let [x, z] = [land.at[0] + k as i32 % land.size[0], land.at[1] + k as i32 / land.size[0]];
        for y in 0..floors.get(&[x, z]).copied().unwrap_or(floor) {
            blocks.entry([x, y, z]).or_insert_with(|| "minecraft:dirt".into());
        }
    }
    facade::Scene { blocks, views: Vec::new() }
}

#[test]
fn every_piece_of_wood_is_carried() {
    let instance = match std::env::var_os("MASSIF_CONQUEST_INSTANCE") {
        Some(dir) => massif_assets::instance::Instance::read(Path::new(&dir)),
        None => massif_assets::instance::find_with_mod("conquest"),
    };
    let Some(instance) = instance else {
        eprintln!("no Conquest Reforged instance here: skipping");
        return;
    };
    let Some(jar) = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()) else { return };
    let files = instance.files();
    let lib = massif_render::models::Library::open(std::iter::once(jar.path.as_path()).chain(files.iter().map(|p| p.as_path())));
    let mut shapes = HashMap::new();
    let mut all = String::new();
    let mut wrong = 0;
    let scenes: Vec<(&str, Draw)> = vec![("yashiki", facade::yashiki), ("machi", facade::machi), ("corner_house", facade::corner_house), ("terrace", facade::terrace), ("rue", facade::rue), ("cells", facade::cells), ("desert", facade::desert_town), ("a desert town on lanes", sand), ("a Japanese town on lanes", japan), ("a medieval town on lanes", medieval), ("houses of cells changed", facade::homes::trials), ("the works of a medieval town", facade::medieval_works::works)];
    for (name, scene) in scenes {
        // (Four sizes of cells.)
        for seed in 1..=match name { "cells" => 4, "houses of cells changed" => 2, "the works of a medieval town" => 1, "desert" => 2, "a desert town on lanes" | "a Japanese town on lanes" | "a medieval town on lanes" => 4, _ => 3 } {
            let found = judge(&scene(seed).blocks, &mut shapes, &lib);
            wrong += found.len();
            let mut kinds: BTreeMap<(&str, String), (usize, P)> = BTreeMap::new();
            for w in &found {
                kinds.entry((w.why, w.state.split('[').next().unwrap().to_owned())).or_insert((0, w.at)).0 += 1;
                all += &format!("{name} {seed} {:?} {} {}\n", w.at, w.why, w.state);
            }
            eprintln!("{name}, seed {seed}: {} pieces", found.len());
            for ((why, state), (n, at)) in kinds {
                eprintln!("  {n:4} {why}: {state}, as at {at:?}");
            }
        }
    }
    if let Some(file) = std::env::var_os("MASSIF_FRAMES") {
        std::fs::write(file, all).unwrap();
    }
    assert_eq!(wrong, 0, "pieces that nothing carries");
}

/// The houses of cells, in every style, size, plan and turn: each state is
/// one the mod (or the game) has.
#[test]
fn every_state_of_a_house_of_cells_is_known() {
    use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
    let instance = match std::env::var_os("MASSIF_CONQUEST_INSTANCE") {
        Some(dir) => massif_assets::instance::Instance::read(Path::new(&dir)),
        None => massif_assets::instance::find_with_mod("conquest"),
    };
    let Some(instance) = instance else {
        eprintln!("no Conquest Reforged instance here: skipping");
        return;
    };
    let Some(jar) = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()) else { return };
    let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap();
    let mut states: HashSet<String> = HashSet::new();
    states.extend((1..=3).flat_map(|seed| sand(seed).blocks.into_values().chain(japan(seed).blocks.into_values()).chain(medieval(seed).blocks.into_values())));
    states.extend((1..=2).flat_map(|seed| facade::desert_town(seed).blocks.into_values()));
    let mut houses = 0;
    for (style, _) in massif_core::facade::STYLES {
        for (n, plan) in massif_core::facade::plans().into_iter().enumerate() {
            for k in 0..16 {
                let mut b = Building::new(1, [0; 3], BuildingSource::Architecture { pack: String::new(), style: if k == 15 { "Tower" } else { "House" }.into() });
                b.cells = plan
                    .iter()
                    .map(|&(at, kind)| Cell {
                        at,
                        kind: match kind {
                            massif_core::facade::Kind::Room => CellKind::Room,
                            massif_core::facade::Kind::Canopy => CellKind::Canopy,
                            massif_core::facade::Kind::Arch => CellKind::Arch,
                            massif_core::facade::Kind::Garden => CellKind::Garden,
                            massif_core::facade::Kind::Terrace => CellKind::Terrace,
                        },
                    })
                    .collect();
                let size = 5 + k % 4;
                b.cell = [size, 5, size];
                b.seed = (n * 16) as u64 + k as u64;
                b.params.extend([("wealth", 1.0 + (k % 3) as f32), ("jetty", (k % 2) as f32), ("dormer", 1.0), ("wall", (k / 4) as f32), ("windows", (k / 2 % 4) as f32), ("roof", (k / 3 % 4) as f32), ("foundation", 2.0)].map(|(k, v)| (k.to_owned(), v)));
                massif_core::facade_house::set_style(&mut b, Some(style));
                let blocks = b.blocks();
                assert!(blocks.iter().any(|(_, s)| s.starts_with("conquest:")));
                houses += 1;
                for turns in 0..4 {
                    states.extend(blocks.iter().map(|(_, s)| massif_core::settlements::turn_state(s, turns)));
                }
            }
        }
    }
    eprintln!("{houses} houses, {} states", states.len());
    let mut wrong: Vec<_> = states.iter().filter(|s| cat.block(s.split('[').next().unwrap()).is_none() || cat.check_state(s).is_err()).collect();
    wrong.sort();
    assert!(wrong.is_empty(), "{} states nobody has: {:?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}
