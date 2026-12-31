use super::cave::{CaveShape, cut};
use super::dress::{Dressing, Look, Tiers, dress, faults, floor_of};
use super::*;
use crate::generate::{GenParams, Landform, generate};
use crate::history::History;
use crate::structures::Structure;
use crate::world::World;
use std::collections::BTreeMap;
use std::sync::Arc;

fn land() -> World {
    generate(&GenParams { tiles_x: 3, tiles_z: 3, landform: Landform::Hills, seed: 3, relief: 20.0, level: Some(120.0), sea_level: 30, ..GenParams::default() })
}

/// A chamber with a hole over it and a gallery, forty blocks under the land.
fn cave(seed: u64) -> CaveShape {
    let bed = |hard: f32| Bed { terrain: TerrainId::ROCK, thick: (3.0, 6.0), hard };
    let beds = Beds { beds: vec![bed(0.9), bed(0.3)], dip: [0.05, 0.02], waver: 1.0, round: 1.0, from: None, seed: None };
    let mut c = CaveShape::new(seed, 16.0, beds, TerrainId::ROCK).chamber([0.0, 14.0, 0.0], [38.0, 20.0, 28.0]).chimney([4.0, 26.0, 2.0], [6.0, 90.0, 4.0], 7.0).gallery(&[[30.0, 8.0, 4.0], [58.0, 14.0, 22.0]], 10.0, 9.0);
    c.floor.boulders = 0.0;
    c
}

const AT: [i32; 3] = [0, 70, 0];

/// A cave dressed, and what it was given.
fn dressed(seed: u64, dressing: &Dressing, tiers: bool) -> (World, Arc<Structure>, super::dress::Dressed) {
    let mut world = land();
    let mut history = History::new(4);
    let cave = cave(seed);
    history.begin("Cave", 0);
    cut(&mut history.edit(&mut world, 0), &cave, AT);
    history.commit();
    let floor = floor_of(&world.dims[0], &cave, AT).unwrap();
    // Steps of pools down a slope, each three blocks under the last, badly
    // made: no rim where they end.
    let n = floor.side as usize;
    let tiers = tiers.then(|| {
        let mut t = Tiers { x0: floor.x0, z0: floor.z0, side: floor.side, on: vec![false; n * n], ground: floor.height.clone(), water: vec![0.0; n * n] };
        for (i, h) in floor.height.iter().enumerate().filter(|(i, _)| floor.there[*i]) {
            let (x, z) = (floor.x0 + (i % n) as i32, floor.z0 + (i / n) as i32);
            if (-30..-2).contains(&x) && z.abs() < 9 {
                let step = (x + 30) / 7;
                let rim = (x + 30) % 7 > 4;
                t.on[i] = true;
                t.ground[i] = h.round() + (12 - 3 * step - if rim { 0 } else { 3 }) as f32;
                t.water[i] = if rim { 0.0 } else { t.ground[i] + 2.0 };
            }
        }
        t
    });
    history.begin("Dress", 0);
    let did = dress(&mut history.edit(&mut world, 0), &cave, AT, dressing, tiers.as_ref());
    history.commit();
    let s = world.dims[0].structures.last().expect("a structure").clone();
    (world, s, did)
}

fn count(s: &Structure) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for &(_, k) in s.sections.iter().flat_map(|s| &s.blocks) {
        *out.entry(s.palette[k as usize].split('[').next().unwrap().trim_start_matches("minecraft:").to_owned()).or_default() += 1;
    }
    out
}

#[test]
fn nothing_a_lush_cave_holds_would_pop_off_or_run_out() {
    for seed in [1, 2, 3] {
        for tiers in [false, true] {
            let (world, s, did) = dressed(seed, &Dressing { water: 0.7, ..Dressing::new(seed, Look::lush()) }, tiers);
            let bad = faults(&world.dims[0], &s);
            assert!(bad.is_empty(), "seed {seed}, tiers {tiers}: {} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
            let n = count(&s);
            assert!(did.level.is_some() && n["water"] > 200, "{did:?} {n:?}");
            for block in ["moss_block", "clay", "moss_carpet", "short_grass", "tall_grass", "azalea", "big_dripleaf", "small_dripleaf", "spore_blossom", "cave_vines", "cave_vines_plant", "glow_lichen", "vine"] {
                assert!(n.contains_key(block), "seed {seed}: no {block} in {n:?}");
            }
        }
    }
}

/// Water falls into the lake two to four blocks wide, never as a pole, and
/// no strand goes down a stair of blocks.
#[test]
fn waterfalls_are_wide_and_fall() {
    let mut all = 0;
    for seed in 1..=6 {
        let (_, s, did) = dressed(seed, &Dressing { water: 1.0, ..Dressing::new(seed, Look::lush()) }, false);
        let lips: Vec<[i32; 3]> = s.sections.iter().flat_map(|sec| sec.blocks.iter().filter(|b| s.palette[b.1 as usize] == "minecraft:water[level=1]").map(|b| sec.block(b.0))).collect();
        for at in &did.falls {
            let wide = lips.iter().filter(|p| p[1] == at[1] && (p[0] - at[0]).abs() + (p[2] - at[2]).abs() <= 6).count();
            assert!((2..=4).contains(&wide), "seed {seed}: the fall at {at:?} is {wide} wide");
            let ledges = lips.iter().filter(|p| p[1] <= at[1] && (p[0] - at[0]).abs() + (p[2] - at[2]).abs() <= 16).count();
            assert!(ledges <= wide * 3, "seed {seed}: the fall at {at:?} has {ledges} ledges");
        }
        all += did.falls.len();
    }
    assert!(all > 0, "no cave has a waterfall");
}

/// The bare columns of a dripstone cave are covered and spread out, and its
/// lichen is in spots of two blocks high at the most.
#[test]
fn columns_spread_and_lichen_is_in_spots() {
    use super::dress::here::{Spot, dress_here};
    let go = std::sync::atomic::AtomicBool::new(false);
    let world = caved(3);
    let look = Look::named("dripstone").unwrap();
    let (mut more, mut spots) = (0i64, 0);
    for at in halls(&world) {
        let [with, without] = [look.clone(), Look { columns: None, ..look.clone() }].map(|look| dress_here(&world.dims[0], Spot { at, reach: 48 }, |_, _| true, &Dressing { water: 0.0, ..Dressing::new(1, look) }, None, &go).unwrap().structure);
        assert!(faults(&world.dims[0], &with).is_empty());
        let of = |s: &Structure| count(s).get("dripstone_block").copied().unwrap_or(0) as i64;
        more += of(&with) - of(&without);
        let lichen: std::collections::BTreeSet<[i32; 3]> = with.sections.iter().flat_map(|sec| sec.blocks.iter().filter(|b| with.palette[b.1 as usize].contains("glow_lichen")).map(|b| sec.block(b.0))).collect();
        assert!(lichen.iter().all(|p| (1..3).any(|k| !lichen.contains(&[p[0], p[1] + k, p[2]]))), "lichen in a strip");
        spots += lichen.len();
    }
    assert!(more > 100 && spots > 50, "{more} blocks more, {spots} of lichen");
}

/// Two caves whose water ran on in the game: beside a fall that lands on a
/// stone, another one's stone had emptied what kept it there; and a stone it
/// lands on was of gravel, over nothing.
#[test]
fn water_stays_on_the_stones_it_lands_on() {
    use super::dress::here::{Spot, dress_here, tallest};
    let world = hills(4);
    for (id, seed, water, x, z) in [("lush", 7, 0.8, -160, 160), ("dripstone", 9, 0.5, 0, 0)] {
        for (a, b) in [(-40, -40), (-40, 40), (40, -40), (40, 40), (0, 0)] {
            let Some(at) = tallest(&world.dims[0], x + a, z + b, 30) else { continue };
            for seed in seed..seed + 3 {
                let how = Dressing { water, ..Dressing::new(seed, Look::named(id).unwrap()) };
                let Ok(part) = dress_here(&world.dims[0], Spot { at, reach: 48 }, |_, _| true, &how, None, &Default::default()) else { continue };
                let bad = faults(&world.dims[0], &part.structure);
                assert!(bad.is_empty(), "{id} {seed} at {at:?}: {} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
            }
        }
    }
}

#[test]
fn faults_are_found() {
    let (world, s, _) = dressed(1, &Dressing::new(1, Look::lush()), false);
    // Its rock taken out from under it all.
    let mut bare = (*s).clone();
    let gone: Vec<u16> = (0..bare.palette.len() as u16).filter(|&k| ["moss_block", "clay", "rooted_dirt"].iter().any(|b| bare.palette[k as usize].ends_with(b))).collect();
    for sec in &mut bare.sections {
        sec.blocks.retain(|b| !gone.contains(&b.1));
    }
    assert!(faults(&world.dims[0], &bare).len() > 100);
}

#[test]
fn a_seed_dresses_a_cave_the_same_and_another_not() {
    let look = Dressing::new(5, Look::lush());
    let (a, b) = (dressed(2, &look, true), dressed(2, &look, true));
    assert_eq!((&a.1, &a.2), (&b.1, &b.2));
    assert_ne!(a.1.sections, dressed(2, &Dressing { seed: 6, ..look }, true).1.sections);
}

#[test]
fn a_dry_cave_and_its_bare_rock_are_kept() {
    let mut world = land();
    let mut history = History::new(4);
    history.begin("Cave", 0);
    cut(&mut history.edit(&mut world, 0), &cave(1), AT);
    history.commit();
    let before = world.dims[0].voxels.encode();
    history.begin("Dress", 0);
    let did = dress(&mut history.edit(&mut world, 0), &cave(1), AT, &Dressing { water: 0.0, ..Dressing::new(1, Look::lush()) }, None);
    history.commit();
    assert!(did.level.is_none() && !count(world.dims[0].structures.last().unwrap()).contains_key("water"));
    assert_eq!(world.dims[0].voxels.encode(), before, "the cave itself is not touched");
    history.undo(&mut world);
    assert!(world.dims[0].structures.is_empty());
}

#[test]
fn a_look_is_data() {
    let look = Look::lush();
    let text = serde_json::to_string(&look).unwrap();
    assert_eq!(serde_json::from_str::<Look>(&text).unwrap(), look);
}

/// A map with the game's caves under it, painted as the app paints them.
fn caved(seed: u32) -> World {
    let mut world = land();
    let (lo, hi) = (world.dims[0].min_y, world.dims[0].max_y);
    let mut history = History::new(4);
    history.begin("Caves", 0);
    let mut edit = history.edit(&mut world, 0);
    edit.set_caves(crate::caves::CaveLayers::new(vec![crate::caves::CaveDef::vanilla("Caves", seed, lo, hi, 30)]));
    crate::ops::fill_caves(&mut edit, 1);
    history.commit();
    world
}

/// Hills over the game's own caves, `tiles` tiles wide.
fn hills(tiles: i32) -> World {
    let mut w = crate::generate::generate(&crate::generate::GenParams { tiles_x: tiles, tiles_z: tiles, landform: crate::generate::Landform::Hills, seed: 7, ..Default::default() });
    let mut h = crate::history::History::default();
    h.begin("caves", 0);
    {
        let (lo, hi) = (w.dims[0].min_y, w.dims[0].max_y);
        let mut e = h.edit(&mut w, 0);
        e.set_caves(crate::caves::CaveLayers::new(vec![crate::caves::CaveDef::vanilla("Caves", 3, lo, hi, 30)]));
        crate::ops::fill_caves(&mut e, 1);
    }
    h.commit();
    w
}

/// The middle of the tallest cave of a tile, for each of the tiles, in the
/// order of the map: a map keeps its tiles in another one each run, and the
/// tests take their seeds and looks from it.
fn halls(world: &World) -> Vec<[i32; 3]> {
    let dim = &world.dims[0];
    let mut out = Vec::new();
    let mut tiles: Vec<_> = dim.ground().positions().collect();
    tiles.sort_unstable();
    for t in tiles {
        let stack = crate::compose::TileStack::new(dim, t, false).unwrap();
        let (x, z) = t.origin();
        let best = stack.caves().and_then(|caves| (0..crate::coords::TILE_AREA).flat_map(|c| caves.column(c).iter().map(move |r| (r.y1 - r.y0, c, *r))).filter(|r| r.2.fill == crate::caves::Fill::Air && r.2.y1 < 90).max_by_key(|r| (r.0, r.1)));
        out.extend(best.map(|(_, c, r)| [x + (c % 128) as i32, (r.y0 + r.y1) as i32 / 2, z + (c / 128) as i32]));
    }
    out
}

#[test]
fn the_caves_of_a_layer_are_dressed_without_a_fault_nor_a_leak() {
    use super::dress::here::{Spot, dress_here, nearest};
    let go = std::sync::atomic::AtomicBool::new(false);
    let (mut lakes, mut pools) = (0, 0);
    for seed in [3, 8] {
        let world = caved(seed);
        let dim = &world.dims[0];
        for (n, at) in halls(&world).into_iter().enumerate() {
            assert_eq!(nearest(dim, at[0], at[1], at[2]), Some((at, None)));
            let (water, lake) = [(0.0, false), (0.5, false), (0.5, true)][n % 3];
            let look = Look::named(super::dress::LOOKS[n / 3 % 3].0).unwrap();
            let started = std::time::Instant::now();
            let part = dress_here(dim, Spot { at, reach: 48 }, |_, _| true, &Dressing { water, lake, ..Dressing::new(n as u64, look.clone()) }, None, &go).unwrap();
            eprintln!("{} at {at:?}, water {water} {lake}: {} blocks of cave, {} set in {:.2?}, lake {:?}, {} falls", look.name, part.size, part.did.blocks, started.elapsed(), part.did.level, part.did.falls.len());
            let bad = faults(dim, &part.structure);
            assert!(bad.is_empty(), "{} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
            let wet = count(&part.structure).contains_key(if look.lava { "lava" } else { "water" });
            assert!(!count(&part.structure).contains_key(if look.lava { "water" } else { "lava" }));
            assert!(water > 0.0 || !wet);
            lakes += usize::from(part.did.level.is_some());
            // (A lake is one: none is said where there are but puddles.)
            assert!(part.did.level.is_none() || part.did.wide >= 80);
            assert!(!lake || part.did.level.is_some() || !wet, "no lake, so no water at all");
            pools += usize::from(!lake && wet);
        }
    }
    assert!(lakes > 0 && pools > 0, "{lakes} lakes, {pools} with pools");
}

/// The same twice, whatever dressed it before; in the columns allowed only;
/// told to stop, it stops. (Its time at the farthest reach, with --nocapture
/// in release.)
#[test]
fn a_cave_is_dressed_the_same_twice_within_the_columns_and_stops() {
    use super::dress::here::{Not, Spot, dress_here, plan, tallest};
    use std::sync::atomic::{AtomicBool, Ordering};
    let go = AtomicBool::new(false);
    let mut world = caved(3);
    let at = tallest(&world.dims[0], 0, 0, 40).unwrap();
    let how = Dressing::new(4, Look::lush());
    let spot = Spot { at, reach: 40 };
    let first = dress_here(&world.dims[0], spot, |_, _| true, &how, None, &go).unwrap();
    assert_eq!(dress_here(&world.dims[0], spot, |_, _| true, &how, None, &go).unwrap(), first);
    // Over itself, taken as not there.
    let mut history = History::new(4);
    history.begin("Dress", 0);
    let mut s = first.structure.clone();
    s.id = 7;
    history.edit(&mut world, 0).structures_mut().push(std::sync::Arc::new(s));
    history.commit();
    assert_eq!(super::dress::here::nearest(&world.dims[0], at[0], at[1], at[2]), Some((at, Some(7))));
    assert_eq!(dress_here(&world.dims[0], spot, |_, _| true, &how, Some(7), &go).unwrap(), first);
    // A selection: rock a block or two past it is of its walls.
    let half = dress_here(&world.dims[0], spot, |x, _| x <= at[0], &how, Some(7), &go).unwrap();
    assert!(half.size < first.size && half.structure.max[0] <= at[0] + 8, "to {}, of {}", half.structure.max[0], at[0]);
    assert!(faults(&world.dims[0], &half.structure).is_empty());
    assert_eq!(dress_here(&world.dims[0], spot, |_, _| true, &how, None, &AtomicBool::new(true)), Err(Not::Stopped));
    // The caves of a tile as seen from over the land are those one can click.
    let t = crate::coords::TilePos::new(0, 0);
    let seen = plan(&world.dims[0], t);
    let c = seen.iter().position(|c| c.0 > 8).expect("a tall cave");
    assert_eq!(tallest(&world.dims[0], (c % 128) as i32, (c / 128) as i32, 0), Some([(c % 128) as i32, seen[c].1 as i32, (c / 128) as i32]));
    // The farthest reach, and how long it takes to stop under way.
    let far = Spot { at, reach: 160 };
    let wet = Dressing { water: 0.5, lake: true, ..how };
    let started = std::time::Instant::now();
    let all = dress_here(&world.dims[0], far, |_, _| true, &wet, Some(7), &go).unwrap();
    let whole = started.elapsed();
    let bad = faults(&world.dims[0], &all.structure);
    assert!(bad.is_empty(), "{} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
    let stop = AtomicBool::new(false);
    let late = std::thread::scope(|s| {
        let run = s.spawn(|| (dress_here(&world.dims[0], far, |_, _| true, &wet, Some(7), &stop).is_err(), std::time::Instant::now()));
        std::thread::sleep(whole / 3);
        let asked = std::time::Instant::now();
        stop.store(true, Ordering::Relaxed);
        let (stopped, end) = run.join().unwrap();
        assert!(stopped);
        end.saturating_duration_since(asked)
    });
    eprintln!("reach 160: {} blocks of cave, {} set in {whole:.2?}, a lake {} wide; stopped {late:.2?} after it was asked", all.size, all.did.blocks, all.did.wide);
}

/// A cave at the map's edge, where some columns have no ground.
#[test]
fn a_cave_at_the_edge_of_the_map_is_dressed() {
    use super::dress::here::{Spot, dress_here, tallest};
    let w = hills(2);
    let at = tallest(&w.dims[0], 118, 0, 9).expect("a cave");
    let look = Look::named("lush").unwrap();
    let part = dress_here(&w.dims[0], Spot { at, reach: 40 }, |_, _| true, &Dressing::new(1, look), None, &Default::default()).unwrap();
    assert!(faults(&w.dims[0], &part.structure).is_empty());
}

/// The caves at the very bottom of a map, at its corner and past its edge, in
/// every look with every water: dressed or not, never a fault nor a panic.
#[test]
fn caves_at_the_bottom_and_the_corner_of_the_map_are_dressed() {
    use super::dress::here::{REACH, Spot, dress_here, nearest, tallest};
    let world = caved(3);
    let dim = &world.dims[0];
    let b = dim.ground().bounds().unwrap();
    let (x0, z0) = b.0.origin();
    let (x1, z1) = (b.1.origin().0 + 127, b.1.origin().1 + 127);
    let columns = (x0..=x1).step_by(19).flat_map(|x| (z0..=z1).step_by(19).map(move |z| (x, z)));
    let low = columns.filter_map(|(x, z)| nearest(dim, x, dim.min_y, z)).map(|n| n.0).min_by_key(|p| (p[1], *p)).expect("a cave");
    assert!(low[1] < dim.min_y + 24, "the lowest at {low:?}");
    let corners = [(x0, z0), (x0, z1), (x1, z0), (x1, z1)].map(|(x, z)| tallest(dim, x, z, 24));
    let at: Vec<[i32; 3]> = [low].into_iter().chain(corners.into_iter().flatten()).collect();
    assert!(at.len() > 1, "no cave by a corner");
    for (n, at) in at.into_iter().enumerate() {
        for (id, _) in super::dress::LOOKS {
            for (water, lake, stepped) in [(0.0, false, false), (0.5, false, false), (0.5, true, false), (0.5, false, true)] {
                let how = Dressing { water, lake, stepped, ..Dressing::new(n as u64, Look::named(id).unwrap()) };
                let reach = if n == 0 { 48 } else { REACH.0 + 24 };
                let Ok(part) = dress_here(dim, Spot { at, reach }, |_, _| true, &how, None, &Default::default()) else { continue };
                let bad = faults(dim, &part.structure);
                assert!(bad.is_empty(), "{id} at {at:?}, lake {lake}, terraces {stepped}: {} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
                assert!(part.structure.min[1] >= dim.min_y && part.structure.max[1] <= dim.max_y, "out of the map");
            }
        }
        // No cave, or none in the map: said, not made up.
        for off in [[at[0], dim.min_y - 9, at[2]], [x1 + 400, at[1], z1 + 400], [at[0], dim.max_y + 9, at[2]]] {
            assert!(dress_here(dim, Spot { at: off, reach: 40 }, |_, _| true, &Dressing::new(1, Look::lush()), None, &Default::default()).is_err());
        }
    }
}

/// A cave comes back the same another day: made in twenty processes, where
/// each hash map has an order of its own, it is the same to the byte, in every
/// look with every water.
#[test]
fn a_cave_is_the_same_in_every_process() {
    use super::dress::here::{Spot, dress_here};
    const ONCE: &str = "MASSIF_TEST_DRESS_ONCE";
    if std::env::var_os(ONCE).is_some() {
        let world = caved(3);
        for (n, at) in halls(&world).into_iter().enumerate().take(4) {
            for (id, _) in super::dress::LOOKS {
                for (water, lake, stepped) in [(0.0, false, false), (0.5, false, false), (0.5, true, false), (0.5, false, true)] {
                    let how = Dressing { water, lake, stepped, ..Dressing::new(n as u64, Look::named(id).unwrap()) };
                    let part = dress_here(&world.dims[0], Spot { at, reach: 48 }, |_, _| true, &how, None, &Default::default()).unwrap();
                    let bytes = serde_json::to_vec(&part.structure).unwrap();
                    let sum = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
                    println!("\nDRESSED {id} {at:?} {lake} {stepped} {} {sum:016x}", bytes.len());
                }
            }
        }
        return;
    }
    let made = || {
        let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "rock::dress_tests::a_cave_is_the_same_in_every_process", "--nocapture"]).env(ONCE, "1").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.starts_with("DRESSED ")).map(str::to_owned).collect::<Vec<_>>()
    };
    let first = made();
    assert_eq!(first.len(), 4 * 3 * 4);
    std::thread::scope(|s| {
        let runs: Vec<_> = (0..4).map(|k| s.spawn(move || (0..if k == 0 { 4 } else { 5 }).map(|_| made()).collect::<Vec<_>>())).collect();
        for again in runs.into_iter().flat_map(|r| r.join().unwrap()) {
            assert_eq!(again, first);
        }
    });
}

/// Terraces of water and of lava: several basins at several heights that run
/// over one to the next, none of which would leak, lava thinning out as in the
/// Overworld, and a lush cave's plants beside them held.
#[test]
fn terraces_step_down_and_hold() {
    use super::dress::here::{Spot, dress_here};
    let go = std::sync::atomic::AtomicBool::new(false);
    let mut most = 0;
    for seed in [3, 8] {
        let world = caved(seed);
        let dim = &world.dims[0];
        for (n, at) in halls(&world).into_iter().enumerate() {
            for (id, fluid) in [("lush", "water"), ("volcanic", "lava")] {
                let how = Dressing { stepped: true, ..Dressing::new(n as u64, Look::named(id).unwrap()) };
                let part = dress_here(dim, Spot { at, reach: 64 }, |_, _| true, &how, None, &go).unwrap();
                let bad = faults(dim, &part.structure);
                assert!(bad.is_empty(), "{id} at {at:?}: {} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
                let s = &part.structure;
                let mut levels = std::collections::BTreeSet::new();
                let mut lips = 0;
                for (b, state) in s.sections.iter().flat_map(|sec| sec.blocks.iter().map(|b| (sec.block(b.0), &s.palette[b.1 as usize]))) {
                    if state == &format!("minecraft:{fluid}[level=0]") {
                        levels.insert(b[1]);
                    }
                    lips += usize::from(state == &format!("minecraft:{fluid}[level={}]", if fluid == "lava" { 2 } else { 1 }));
                }
                eprintln!("{id} at {at:?}: {} basins from {:?} to {:?}, {lips} falls", part.did.basins, levels.first(), levels.last());
                // (A basin with rock all round keeps what it holds: some run
                // over into none.)
                assert!(part.did.basins < 6 || levels.len() > 3 && lips * 3 >= part.did.basins, "{} basins, {lips} falls", part.did.basins);
                most = most.max(part.did.basins);
            }
        }
    }
    assert!(most > 9, "{most} basins at the most");
}

/// What lava would do beside water is found.
#[test]
fn lava_that_leaks_or_meets_water_is_a_fault() {
    let (world, s, _) = dressed(1, &Dressing::new(1, Look::lush()), false);
    let mut hot = (*s).clone();
    let k = hot.palette.iter().position(|p| p == "minecraft:water[level=0]").unwrap() as u16;
    let n = hot.palette.len() as u16;
    hot.palette.push("minecraft:lava[level=0]".into());
    let first = hot.sections.iter_mut().flat_map(|s| &mut s.blocks).find(|b| b.1 == k).unwrap();
    first.1 = n;
    assert!(faults(&world.dims[0], &hot).iter().any(|f| f.1.contains("meet")));
}

/// The caves of the map's last columns, on each side, with every water: what
/// clings there holds to rock the export writes, and no sill that keeps a
/// lake lies past the edge.
#[test]
fn nothing_of_the_last_column_holds_to_what_is_past_the_map() {
    use super::dress::here::{Spot, dress_here, tallest};
    let mut done = 0;
    for seed in [3, 8] {
        let world = caved(seed);
        let dim = &world.dims[0];
        let b = dim.ground().bounds().unwrap();
        let ((x0, z0), (x1, z1)) = (b.0.origin(), (b.1.origin().0 + 127, b.1.origin().1 + 127));
        let sides = (8..x1 - x0).step_by(48).flat_map(|k| [(x0, z0 + k), (x1, z0 + k), (x0 + k, z0), (x0 + k, z1)]);
        for (n, at) in sides.filter_map(|(x, z)| tallest(dim, x, z, 5)).enumerate() {
            for (id, _) in super::dress::LOOKS {
                let (lake, stepped) = [(false, false), (true, false), (false, true)][n % 3];
                let how = Dressing { water: 0.7, lake, stepped, light: 2.0, ..Dressing::new(n as u64, Look::named(id).unwrap()) };
                let Ok(part) = dress_here(dim, Spot { at, reach: 32 }, |_, _| true, &how, None, &Default::default()) else { continue };
                done += 1;
                let bad = faults(dim, &part.structure);
                assert!(bad.is_empty(), "{id} at {at:?}, lake {lake}, terraces {stepped}: {} faults, {:?}", bad.len(), &bad[..bad.len().min(6)]);
                let off = part.structure.sections.iter().flat_map(|s| s.blocks.iter().map(|b| s.block(b.0))).find(|p| !(x0..=x1).contains(&p[0]) || !(z0..=z1).contains(&p[2]));
                assert_eq!(off, None, "{id} at {at:?}: a block past the edge");
                // Nor does anything grow in the last column, where it may
                // hold to what is past it.
                let edge = |p: [i32; 3]| p[0] == x0 || p[0] == x1 || p[2] == z0 || p[2] == z1;
                let grown = part.structure.sections.iter().flat_map(|s| s.blocks.iter().map(|b| (s.block(b.0), &part.structure.palette[b.1 as usize]))).find(|(p, b)| edge(*p) && ["lichen", "vine", "water", "lava", "pointed", "leaf", "azalea", "moss_carpet"].iter().any(|n| b.contains(n)));
                assert_eq!(grown, None, "{id} at {at:?}");
            }
        }
    }
    assert!(done > 20, "{done} caves at the edge");
    // That of the check in the game, whose lichen fell.
    let mut world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Hills, seed: 1234, ..GenParams::default() });
    let (lo, hi) = (world.dims[0].min_y, world.dims[0].max_y);
    let mut history = History::new(4);
    history.begin("Caves", 0);
    {
        let mut edit = history.edit(&mut world, 0);
        edit.set_caves(crate::caves::CaveLayers::new(vec![crate::caves::CaveDef::vanilla("Caves", 58, lo, hi, 30)]));
        crate::ops::fill_caves(&mut edit, 1);
    }
    history.commit();
    let dim = &world.dims[0];
    let mut bad = Vec::new();
    for (x, z) in [(120, 120), (120, 200), (200, 120), (200, 200), (160, 160)] {
        let Some(at) = tallest(dim, x, z, 30) else { continue };
        for (id, lake) in [("dripstone", false), ("lush", false), ("lush", true)] {
            let how = Dressing { water: 1.0, lake, ..Dressing::new(904, Look::named(id).unwrap()) };
            let part = dress_here(dim, Spot { at, reach: 64 }, |_, _| true, &how, None, &Default::default()).expect("dressed");
            bad.extend(faults(dim, &part.structure).into_iter().map(|f| (id, at, f)));
        }
    }
    assert!(bad.is_empty(), "{} faults, {:?}", bad.len(), &bad[..bad.len().min(12)]);
}

/// The land with a sea over half of it, and a lake.
fn wet_land() -> World {
    generate(&GenParams { tiles_x: 3, tiles_z: 3, landform: Landform::Islands, seed: 5, sea_level: 62, ..GenParams::default() })
}

/// A hall under land, under the sea and among the game's caves: rock over it,
/// air in its middle, large enough, and the water where it was.
#[test]
fn a_hall_is_dug_under_a_point_and_opens_no_water() {
    use super::dress::hall::Hall;
    use super::dress::here::{Spot, dress_here, tallest};
    use crate::compose::TileStack;
    use crate::coords::{TilePos, local_index};
    let (mut under_sea, mut seen) = (0, 0);
    let (mut thinnest, mut widest) = (i32::MAX, [0.0f32; 2]);
    for (w, world) in [wet_land(), land(), caved(3)].into_iter().enumerate() {
        for (n, (x, z)) in [(0, 0), (-90, 60), (70, -80), (100, 100), (-60, -100), (40, 90)].into_iter().enumerate() {
            for (size, half) in [[14.0, 8.0, 11.0], [24.0, 12.0, 18.0], [38.0, 17.0, 28.0]].into_iter().enumerate() {
                let Ok(hall) = Hall::under(&world.dims[0], (x, z), half, 12, |_, _| true, n as u64) else { continue };
                let mut dug = world.clone();
                let mut history = History::new(2);
                history.begin("Hall", 0);
                let cut = hall.dig(&mut history.edit(&mut dug, 0));
                history.commit();
                let (was, now) = (&world.dims[0], &dug.dims[0]);
                let named = format!("map {w}, at {x}, {z}, size {size}: {hall:?}, {cut:?}");
                assert!(cut.blocks as f32 > hall.half.iter().product::<f32>() * 2.0, "small: {named}");
                let heart = hall.heart();
                assert!(tallest(now, x, z, 0).is_some() && super::dress::here::beside(now, heart, 1) == Some(heart), "its middle is rock: {named}");
                // Each column over it: its land as it was, its water too, and
                // rock enough over what was dug.
                let mut stacks = std::collections::HashMap::new();
                for (cx, cz) in (-64..=64).step_by(2).flat_map(|i| (-64..=64).step_by(2).map(move |k| (x + i, z + k))) {
                    let t = TilePos::containing(cx, cz);
                    let Some((a, b)) = stacks.entry(t).or_insert_with(|| TileStack::new(was, t, false).zip(TileStack::new(now, t, false))) else { continue };
                    let c = local_index(cx, cz);
                    let read = |s: &TileStack| {
                        let (mut spans, mut fluids) = (Vec::new(), Vec::new());
                        s.spans(c, &mut spans);
                        s.fluids(c, &spans, &mut fluids);
                        (spans, fluids.iter().map(|f| (f.0, f.1)).collect::<Vec<_>>())
                    };
                    let ((before, wet), (after, still)) = (read(a), read(b));
                    assert_eq!(wet, still, "the water at {cx}, {cz}: {named}");
                    let top = |s: &[crate::compose::Span]| s.last().map(|s| s.y1);
                    assert_eq!(top(&before), top(&after), "the land at {cx}, {cz}: {named}");
                    if before.len() == 1 && after.len() > 1 {
                        // (All that is solid from the top down, of whatever terrains.)
                        let bottom = after.windows(2).rev().find(|w| w[1].y0 > w[0].y1).map_or(after[0].y0, |w| w[1].y0);
                        let roof = after.last().unwrap().y1 - bottom;
                        thinnest = thinnest.min(roof);
                        let wide = (hall.half[0] * 1.1).max(hall.half[2] * 1.5) + hall.half[1] * 0.8;
                        // (What is dug, not the rock lined round it.)
                        if after.windows(2).any(|w| w[1].y0 > w[0].y1) {
                            widest = [widest[0].max((cx - x).abs() as f32 - wide), widest[1].max((cz - z).abs() as f32 - wide)];
                        }
                        assert!(roof >= 10, "a roof of {roof} at {cx}, {cz}: {named}");
                        seen += 1;
                        under_sea += usize::from(!wet.is_empty());
                    }
                }
                // Dressed as any other, with nothing that leaks.
                if size == 1 {
                    for (id, _) in super::dress::LOOKS {
                        let how = Dressing { water: 0.5, lake: n % 2 == 0, ..Dressing::new(n as u64, Look::named(id).unwrap()) };
                        let part = dress_here(now, Spot { at: heart, reach: 64 }, |_, _| true, &how, None, &Default::default()).expect("dressed");
                        let bad = faults(now, &part.structure);
                        assert!(bad.is_empty(), "{id}: {} faults, {:?}: {named}", bad.len(), &bad[..bad.len().min(6)]);
                        assert!(part.did.blocks > 500, "{id}: bare: {named}");
                    }
                }
                history.undo(&mut dug);
                assert_eq!(dug.dims[0].voxels.encode(), was.voxels.encode(), "undone: {named}");
            }
        }
    }
    // (Within the columns looked at for room, by which it keeps to the map.)
    eprintln!("the thinnest roof {thinnest}, {widest:?} past the half-widths");
    assert!(widest.iter().all(|w| *w <= 8.0), "{widest:?}");
    assert!(seen > 5000 && under_sea > 300, "{seen} columns, {under_sea} under water");
}

/// A hall seen from over it: its longest straight side, the longest two sides
/// that meet in a square corner (the shorter of them), the thinnest of its
/// roof, and its plan.
fn sides(world: &World, half: [f32; 3], seed: u64) -> (usize, usize, i32, Vec<Vec<bool>>) {
    use crate::compose::TileStack;
    use crate::coords::{TilePos, local_index};
    let hall = super::dress::hall::Hall::under(&world.dims[0], (0, 0), half, 12, |_, _| true, seed).unwrap();
    assert_eq!(hall.half, half, "whole");
    let mut dug = world.clone();
    let mut history = History::new(2);
    history.begin("Hall", 0);
    hall.dig(&mut history.edit(&mut dug, 0));
    history.commit();
    let mut stacks = std::collections::HashMap::new();
    let mut roof = i32::MAX;
    let mut open = |x: i32, z: i32| {
        let t = TilePos::containing(x, z);
        let mut spans = Vec::new();
        let Some(s) = stacks.entry(t).or_insert_with(|| TileStack::new(&dug.dims[0], t, false)) else { return false };
        s.spans(local_index(x, z), &mut spans);
        // (Air between them: rock lined round the cave is a span too.)
        let air = spans.windows(2).any(|w| w[1].y0 > w[0].y1);
        if air {
            roof = roof.min(spans.last().map_or(0, |s| s.y1 - s.y0));
        }
        air
    };
    const N: i32 = 84;
    let plan: Vec<Vec<bool>> = (-N..=N).map(|z| (-N..=N).map(|x| open(x, z)).collect()).collect();
    let mut longest = 0;
    // The sides along x, and along z, by the corners they end at.
    let mut ends = [std::collections::HashMap::new(), std::collections::HashMap::new()];
    for across in [false, true] {
        let at = |a: usize, b: usize| if across { plan[b][a] } else { plan[a][b] };
        for a in 1..plan.len() {
            for inside in [false, true] {
                let mut run = 0;
                for b in 0..plan.len() {
                    if at(a, b) == inside && at(a - 1, b) != inside {
                        run += 1;
                        longest = longest.max(run);
                    } else if run > 0 {
                        for end in [b - run, b] {
                            let most = ends[across as usize].entry(if across { (a, end) } else { (end, a) }).or_insert(0);
                            *most = run.max(*most);
                        }
                        run = 0;
                    }
                }
            }
        }
    }
    let corner = ends[0].iter().filter_map(|(p, a)| Some(*a.min(ends[1].get(p)?))).max().unwrap_or(0);
    (longest, corner, roof, plan)
}

/// Seen from over it, no side of it is straight for long: it is round and
/// uneven all the way, whatever its size.
#[test]
fn a_hall_has_no_straight_side() {
    let world = land();
    for half in [[14.0, 8.0, 11.0], [24.0, 12.0, 18.0], [38.0, 17.0, 28.0]] {
        // (How wide it is, the longer way.)
        let wide = |p: &[Vec<bool>]| p.iter().filter(|r| r.contains(&true)).count().max((0..p.len()).filter(|&i| p.iter().any(|r| r[i])).count());
        let got: Vec<_> = (1..=6).map(|seed| sides(&world, half, seed)).map(|(side, corner, roof, plan)| (wide(&plan), side, corner, roof)).collect();
        eprintln!("{half:?}: how wide, the longest side, the longest square corner, the thinnest roof: {got:?}");
        assert!(got.iter().all(|&(wide, side, corner, roof)| side > 0 && side <= wide / 4 && corner <= wide / 8 && roof >= 10), "{half:?}: {got:?}");
    }
}

/// It keeps to the map, to the columns allowed, off the bottom of the world
/// and off what is built: smaller, or none, and why.
#[test]
fn a_hall_has_room_or_says_why() {
    use super::dress::hall::{Hall, NoHall};
    let half = [24.0, 12.0, 18.0];
    let world = land();
    let dim = &world.dims[0];
    let (_, end) = dim.ground().bounds().unwrap();
    let x1 = end.origin().0 + 127;
    let whole = Hall::under(dim, (0, 0), half, 12, |_, _| true, 1).unwrap();
    assert_eq!(whole.half, half);
    assert_eq!(Hall::under(dim, (x1, 0), half, 12, |_, _| true, 1), Err(NoHall::Edge));
    assert!(Hall::under(dim, (x1 - 24, 0), half, 12, |_, _| true, 1).unwrap().half[0] < 24.0, "smaller by the edge");
    assert_eq!(Hall::under(dim, (0, 0), half, 12, |x, _| x < 5, 1), Err(NoHall::Outside));
    assert_eq!(Hall::under(dim, (0, 0), half, 400, |_, _| true, 1), Err(NoHall::Shallow));
    let mut built = land();
    let (_, s, _) = dressed(1, &Dressing::new(1, Look::lush()), false);
    let mut s = (*s).clone();
    (s.min, s.max) = ([-4, whole.at[1] - 20, -4], [4, 150, 4]);
    built.dims[0].structures.push(Arc::new(s));
    assert_eq!(Hall::under(&built.dims[0], (0, 0), half, 12, |_, _| true, 1), Err(NoHall::Built));
}
