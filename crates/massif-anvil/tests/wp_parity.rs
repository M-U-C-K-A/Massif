//! A piece of a real WorldPainter map, exported by WorldPainter itself and
//! by Massif after importing it, compared block by block over the ground:
//! the blocks of layers and their heights, the plants on them, the top of
//! the ground. Only when asked:
//!
//! `MASSIF_WP_PARITY=<folder> MASSIF_CONQUEST_INSTANCE=<instance dir>`
//! `cargo test --release -p massif-anvil --test wp_parity -- --nocapture`
//!
//! The folder holds `region.world`, cut out of the map with
//! `tools/wp-layers/CutWorld.java`, and `wp/<name>/`, WorldPainter's export
//! of it (`tools/wp-layers/ExportWorld.java`). A second export of it in
//! `wp-again/` is compared with the first too: WorldPainter draws the blocks
//! of a noise mix anew each time, so that it differs from itself as much.
//! With `MASSIF_WP_OUT=<folder>` Massif's exports go there, not beside the
//! map.

use fastanvil::Region;
use fastnbt::Value;
use massif_anvil::{ExportOptions, Progress, Target, export};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A section of a chunk: its states and, unless it is all one, each block's.
type Section = (Vec<String>, Vec<u16>);

/// The chunks of an export, read as they are asked for (whole states: the
/// crate that reads chunks leaves `waterlogged` out).
struct Blocks {
    dir: PathBuf,
    chunks: HashMap<(i32, i32), HashMap<i32, Section>>,
}

fn sections(dir: &Path, cx: i32, cz: i32) -> Option<HashMap<i32, Section>> {
    let file = std::fs::File::open(dir.join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))).ok()?;
    let data = Region::from_stream(file).ok()?.read_chunk((cx & 31) as usize, (cz & 31) as usize).ok()??;
    let Value::Compound(root) = fastnbt::from_bytes(&data).unwrap() else { return None };
    let Some(Value::List(list)) = root.get("sections") else { return None };
    let mut out = HashMap::new();
    for section in list {
        let Value::Compound(section) = section else { continue };
        let Some(y) = section.get("Y").and_then(|y| y.as_i64()) else { continue };
        let Some(Value::Compound(states)) = section.get("block_states") else { continue };
        let Some(Value::List(palette)) = states.get("palette") else { continue };
        let palette: Vec<String> = palette
            .iter()
            .map(|e| {
                let Value::Compound(e) = e else { panic!() };
                let name = e["Name"].as_str().unwrap();
                let mut props: Vec<String> = match e.get("Properties") {
                    Some(Value::Compound(p)) => p.iter().map(|(k, v)| format!("{k}={}", v.as_str().unwrap())).collect(),
                    _ => Vec::new(),
                };
                props.sort_unstable();
                if props.is_empty() || name == "minecraft:water" && props == ["level=0"] { name.to_owned() } else { format!("{name}[{}]", props.join(",")) }
            })
            .collect();
        let bits = (usize::BITS - (palette.len() - 1).leading_zeros()).max(4) as usize;
        let blocks = match states.get("data") {
            Some(Value::LongArray(data)) if palette.len() > 1 => (0..4096).map(|i| ((data[i / (64 / bits)] as u64 >> (i % (64 / bits) * bits)) & ((1 << bits) - 1)) as u16).collect(),
            _ => Vec::new(),
        };
        out.insert(y as i32, (palette, blocks));
    }
    Some(out)
}

impl Blocks {
    fn new(dir: &Path) -> Self {
        Self { dir: dir.join("region"), chunks: HashMap::new() }
    }

    /// The state at a place, its properties sorted (`name[a=1,b=2]`).
    fn at(&mut self, x: i32, y: i32, z: i32) -> String {
        let dir = &self.dir;
        let chunk = self.chunks.entry((x >> 4, z >> 4)).or_insert_with(|| sections(dir, x >> 4, z >> 4).unwrap_or_default());
        let Some((palette, blocks)) = chunk.get(&(y >> 4)) else { return "minecraft:air".into() };
        let i = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
        palette[blocks.get(i).copied().unwrap_or(0) as usize].clone()
    }
}

fn name(state: &str) -> &str {
    state.split('[').next().unwrap()
}

fn prop<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    state.split_once('[')?.1.trim_end_matches(']').split(',').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Air,
    Water,
    Layers,
    Plant,
    Block,
}

#[derive(Clone)]
struct Mods {
    mods: HashMap<String, Vec<String>>,
    families: massif_core::block_families::BlockFamilies,
    target: Target,
}

fn mods(inst: &Path) -> Mods {
    let inst = massif_assets::instance::Instance::read(inst).expect("an instance");
    let version = inst.minecraft.clone().unwrap_or_else(|| "1.20.1".to_owned());
    let jar = massif_assets::find_jars().into_iter().find(|j| j.version == version).expect("the game's jar");
    let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &inst.files()).expect("the catalogue");
    let names: HashMap<&str, &str> = cat.blocks.iter().map(|b| (b.id.as_str(), b.name.as_str())).collect();
    let name_of = |id: &str| names.get(id).map(|n| (*n).to_owned());
    let families = massif_core::block_families::BlockFamilies::from_recipes(cat.stonecutting.iter().map(|(a, b)| (a.as_str(), b.as_str())), &name_of);
    let props = |id: &str| cat.definitions.get(id).map(|d| d.properties.iter().map(|p| p.name.clone()).collect()).or_else(|| cat.state_properties.get(id).cloned()).unwrap_or_default();
    let mut mods: HashMap<String, Vec<String>> = cat.blocks.iter().filter(|b| !b.id.starts_with("minecraft:")).map(|b| (b.id.clone(), props(&b.id))).collect();
    for id in cat.definitions.keys().filter(|id| !id.starts_with("minecraft:")) {
        mods.entry(id.clone()).or_insert_with(|| props(id));
    }
    Mods { mods, families, target: Target::release(&version).unwrap() }
}

/// A kind of difference: how many, by the covers there, and a few places.
type Differences = (usize, BTreeMap<String, usize>, Vec<String>);

/// By what WorldPainter lays on the ground of a column: how far the second
/// export's surface is from its own, in eighths, and its highest whole
/// block, in blocks, each with its columns; and where the surface is
/// neither level nor a whole block off, what the second export has on top.
type Heights = BTreeMap<&'static str, (BTreeMap<i32, usize>, BTreeMap<i32, usize>, BTreeMap<String, usize>)>;

/// Compares two exports over every column of the map: per kind of
/// difference, a count and a few places. Returns the columns compared and
/// those that differ.
fn compare(world: &massif_core::world::World, wp: &Path, ms: &Path) -> (usize, usize) {
    let reg = &world.registry;
    let dim = &world.dims[0];
    // The blocks of objects stand where a random draw puts them, in
    // WorldPainter as in Massif: the columns that hold one in either export
    // are left out.
    let laid: HashSet<&str> = reg.covers.iter().flat_map(|c| c.plants.iter().map(|p| name(&p.0))).collect();
    let used: HashSet<u32> = reg.object_layers.iter().flat_map(|l| l.objects.iter().map(|o| o.0)).collect();
    let object: HashSet<&str> = reg.objects.iter().enumerate().filter(|(k, _)| used.contains(&(*k as u32))).flat_map(|(_, o)| o.palette.iter().skip(1).map(|s| name(s))).filter(|n| !laid.contains(n) && *n != "minecraft:air").collect();
    // What a cover lays, whatever its height: such a block of an object in
    // another state is the object's.
    let plain = |s: &str| -> String {
        let props: Vec<&str> = s.split_once('[').map_or("", |p| p.1).trim_end_matches(']').split(',').filter(|kv| !["layers", "waterlogged", "persistent", "distance", ""].contains(&kv.split('=').next().unwrap())).collect();
        format!("{}[{}]", name(s), props.join(","))
    };
    let shrubs: HashSet<&str> = reg.objects.iter().enumerate().filter(|(k, _)| used.contains(&(*k as u32))).flat_map(|(_, o)| o.palette.iter().skip(1).map(|s| name(s))).filter(|n| *n != "minecraft:water").collect();
    let lays: HashSet<String> = reg.covers.iter().flat_map(|c| c.plants.iter().map(|p| plain(&p.0))).collect();
    let ground: HashSet<&str> = reg.terrains.iter().flat_map(|t| t.strata.iter().flat_map(|s| s.blocks.iter().map(|b| reg.block(b.0).name()))).collect();
    let plants: HashSet<&str> = reg.covers.iter().flat_map(|c| c.plants.iter().map(|p| p.0.as_str())).filter(|s| massif_legacy::layers::sits_on_layers(s) || massif_core::registry::plant_color(s).is_some()).map(name).collect();
    let kind = |s: &str| match name(s) {
        n if n.ends_with("air") => Kind::Air,
        "minecraft:water" => Kind::Water,
        n if n.ends_with("_layer") || n.ends_with("_layers") || n.ends_with("_slab") || n == "minecraft:snow" => Kind::Layers,
        n if plants.contains(n) || massif_core::registry::plant_color(n).is_some() => Kind::Plant,
        _ => Kind::Block,
    };
    let (mut a, mut b) = (Blocks::new(wp), Blocks::new(ms));
    let (mut columns, mut skipped, mut differ) = (0usize, 0usize, 0usize);
    let mut under = (0usize, 0usize);
    let mut trunks = [0usize; 2];
    let mut heights = Heights::default();
    let mut same: BTreeMap<Kind, usize> = BTreeMap::new();
    let mut kinds: BTreeMap<String, Differences> = BTreeMap::new();
    let mut positions: Vec<_> = dim.ground().positions().collect();
    positions.sort_by_key(|p| (p.z, p.x));
    for pos in positions {
        let Some(tile) = dim.ground().view(pos) else { continue };
        let (ox, oz) = pos.origin();
        for i in 0..massif_core::TILE_AREA {
            let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
            // Trunks, a little over the ground.
            for (n, e) in trunks.iter_mut().zip([&mut a, &mut b]) {
                *n += name(&e.at(x, massif_core::compose::block_top(tile.top.get(i)) + 3, z)).contains("_log") as usize;
            }
            // The top block of the land in WorldPainter.
            let top = massif_core::compose::block_top(tile.top.get(i)) - 1;
            let ys = top..top + 6;
            let (sa, sb): (Vec<String>, Vec<String>) = (ys.clone().map(|y| a.at(x, y, z)).collect(), ys.map(|y| b.at(x, y, z)).collect());
            if sa.iter().chain(&sb).any(|s| !ground.contains(name(s)) && name(s) != "minecraft:air" && (object.contains(name(s)) || shrubs.contains(name(s)) && !lays.contains(&plain(s)))) {
                skipped += 1;
                // The layers of the ground are still there under it.
                for (p, q) in sa.iter().zip(&sb).skip(1) {
                    if kind(p) == Kind::Layers && lays.contains(&plain(p)) && !name(p).contains("leaves") {
                        under.0 += 1;
                        under.1 += (p != q) as usize;
                        if p != q && under.1 % 97 == 1 {
                            eprintln!("      under an object ({x}, {top}, {z}) land {:.3}\n        WP {:?}\n        MS {:?}", tile.top.get(i), &sa[..5], &sb[..5]);
                        }
                    }
                }
                continue;
            }
            columns += 1;
            // Its surface in each, in eighths, by what WorldPainter lays on
            // the ground there.
            let (lower_a, lower_b): (Vec<String>, Vec<String>) = ((top - 3..top).map(|y| a.at(x, y, z)).collect(), (top - 3..top).map(|y| b.at(x, y, z)).collect());
            let read = |low: &[String], up: &[String]| {
                let (mut e, mut whole) = (0, 0);
                for s in low.iter().chain(up) {
                    match kind(s) {
                        _ if name(s).contains("leaves") => break,
                        Kind::Block => (e, whole) = (e + 8, e + 8),
                        Kind::Layers => e += prop(s, "layers").and_then(|n| n.parse::<i32>().ok()).unwrap_or(if prop(s, "type") == Some("double") { 8 } else { 4 }),
                        _ => break,
                    }
                }
                (e, whole)
            };
            let ((ea, wa), (eb, wb)) = (read(&lower_a, &sa), read(&lower_b, &sb));
            let on = match kind(&sa[1]) {
                Kind::Layers => "layers laid",
                Kind::Plant => "bare, a plant on it",
                Kind::Water => "under water",
                Kind::Air => "bare",
                Kind::Block => "a block over it",
            };
            let h = heights.entry(on).or_default();
            *h.0.entry(eb - ea).or_default() += 1;
            *h.1.entry((wb - wa) / 8).or_default() += 1;
            if (eb - ea) % 8 != 0 {
                let k = lower_b.iter().chain(&sb).take_while(|s| matches!(kind(s), Kind::Block | Kind::Layers)).count();
                let at = |k: usize| lower_b.iter().chain(&sb).nth(k).map_or("", |s| name(s)).to_owned();
                *h.2.entry(format!("{} under {}", at(k.saturating_sub(1)), at(k))).or_default() += 1;
            }
            let mut off = false;
            for (k, (p, q)) in sa.iter().zip(&sb).enumerate() {
                let (kp, kq) = (kind(p), kind(q));
                if p == q {
                    *same.entry(kp).or_default() += 1;
                    continue;
                }
                off = true;
                let what = match (kp, kq) {
                    _ if k == 0 => "top of the ground".to_owned(),
                    (Kind::Layers, Kind::Layers) if name(p) == name(q) && prop(p, "layers") != prop(q, "layers") => "layers: another height".into(),
                    (Kind::Layers, Kind::Layers) => "layers: another block".into(),
                    (Kind::Plant, Kind::Plant) if name(p) != name(q) => "plant: another of the mix".into(),
                    (Kind::Plant, Kind::Plant) if prop(p, "layers") != prop(q, "layers") => "plant: its own layers property".into(),
                    (Kind::Plant, Kind::Plant) => "plant: another state".into(),
                    _ => format!("{kp:?} in WorldPainter, {kq:?} in Massif"),
                };
                let what_is_ground = k == 0;
                let e = kinds.entry(what).or_default();
                e.0 += 1;
                let covers: Vec<&str> = tile.stacked.covers_under(i).into_iter().chain([tile.cover.get(i)]).filter(|c| *c != 0).filter_map(|c| reg.cover(c)).map(|c| c.name.as_str()).collect();
                *e.1.entry(format!("{covers:?}")).or_default() += 1;
                if e.2.len() < 6 && (e.0 % 97 == 1 || !what_is_ground && e.0 < 5) {
                    e.2.push(format!("({x}, {}, {z}) land {:.3} {covers:?}\n        WP {:?}\n        MS {:?}", top + k as i32, tile.top.get(i), &sa[..4], &sb[..4]));
                }
            }
            differ += off as usize;
        }
    }
    eprintln!("{columns} columns compared ({skipped} with an object's blocks left out), {differ} differ ({:.3} %)", differ as f64 * 100.0 / columns.max(1) as f64);
    eprintln!("left out: trunks four blocks over the ground {trunks:?}");
    eprintln!("blocks of layers in the columns left out: {}, {} differ", under.0, under.1);
    eprintln!("blocks the same: {same:?}");
    for (on, (surface, whole, tops)) in &heights {
        let n = surface.values().sum::<usize>().max(1) as f64;
        let share = |m: &BTreeMap<i32, usize>| m.iter().map(|(d, k)| format!("{d:+}: {k} ({:.2} %)", *k as f64 * 100.0 / n)).collect::<Vec<_>>().join(", ");
        eprintln!("SURFACE {on}: {n} columns; eighths from WorldPainter's {}", share(surface));
        eprintln!("SURFACE {on}: highest whole block, in blocks {}", share(whole));
        let mut tops: Vec<_> = tops.iter().collect();
        tops.sort_by_key(|t| std::cmp::Reverse(t.1));
        eprintln!("SURFACE {on}: parts of a block off, by the top {:?}", &tops[..tops.len().min(6)]);
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|k| std::cmp::Reverse(k.1.0));
    for (what, (n, by, places)) in kinds {
        eprintln!("{n:>9}  {what}");
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by_key(|b| std::cmp::Reverse(b.1));
        for (c, n) in by.iter().take(6) {
            eprintln!("      {n:>8}  {c}");
        }
        for p in places {
            eprintln!("      {p}");
        }
    }
    (columns, differ)
}

#[test]
fn a_real_map_exports_as_worldpainter_exports_it() {
    let (Some(dir), Some(inst)) = (std::env::var_os("MASSIF_WP_PARITY").map(PathBuf::from), std::env::var_os("MASSIF_CONQUEST_INSTANCE").map(PathBuf::from)) else {
        eprintln!("MASSIF_WP_PARITY and MASSIF_CONQUEST_INSTANCE not set: skipped");
        return;
    };
    let m = mods(&inst);
    let (mut world, report) = massif_legacy::import_world(&dir.join("region.world"), None).expect("imported");
    eprintln!("{}", report.summary());
    world.meta.ores.on = false;
    // With MASSIF_WP_ANY_ROOM, objects stand whatever covers are there.
    if std::env::var_os("MASSIF_WP_ANY_ROOM").is_some() {
        world.registry.object_layers.iter_mut().for_each(|l| l.wp_density = 0);
    }
    for (k, c) in world.registry.covers.iter().enumerate().filter(|(_, c)| c.is_laid() && !c.removed) {
        eprintln!("cover {:>3} {:<44} height {:?} smooth {} {:?}", k + 1, c.name, c.height, c.smooth, c.plants.iter().map(|p| p.0.as_str()).take(3).collect::<Vec<_>>());
    }
    let exported = |folder: &str| std::fs::read_dir(dir.join(folder)).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.join("region").is_dir());
    let wp = exported("wp").expect("WorldPainter's export");
    if let Some(again) = exported("wp-again") {
        eprintln!("--- WorldPainter against itself");
        compare(&world, &wp, &again);
    }
    // Beside the map, or in a folder of its own (MASSIF_WP_OUT).
    let outs = std::env::var_os("MASSIF_WP_OUT").map_or_else(|| dir.clone(), PathBuf::from);
    let out = outs.join("massif");
    let _ = std::fs::remove_dir_all(&out);
    let options = ExportOptions { target: m.target.clone(), mod_blocks: std::sync::Arc::new(m.mods.clone()), families: std::sync::Arc::new(m.families.clone()), surroundings: massif_anvil::Surroundings::Void, ..Default::default() };
    export(&world, &out, &options, &Progress::default()).expect("exported");
    eprintln!("--- WorldPainter against Massif, as imported");
    eprintln!("smooth terrain on: {}", world.meta.smooth.on);
    let (columns, _) = compare(&world, &wp, &out);
    assert!(columns > 0);
    // Whole blocks and layers where WorldPainter has them, the bare ground
    // added to.
    let mut added = world.clone();
    (added.meta.smooth.on, added.meta.smooth.added) = (true, true);
    let out = outs.join("massif-added");
    let _ = std::fs::remove_dir_all(&out);
    export(&added, &out, &options, &Progress::default()).expect("exported");
    // Every block of the map as imported is there, in every column, objects
    // and water with them: only air took a block.
    let (mut before, mut after) = (Blocks::new(&outs.join("massif")), Blocks::new(&out));
    let (mut columns, mut higher, mut moved) = (0usize, BTreeMap::<usize, usize>::new(), 0usize);
    for pos in world.dims[0].ground().positions() {
        let Some(tile) = world.dims[0].ground().view(pos) else { continue };
        let (ox, oz) = pos.origin();
        for i in 0..massif_core::TILE_AREA {
            let (x, z, top) = (ox + (i % 128) as i32, oz + (i / 128) as i32, massif_core::compose::block_top(tile.top.get(i)));
            let mut added = 0;
            for y in top - 8..top + 40 {
                let (p, q) = (before.at(x, y, z), after.at(x, y, z));
                if p != q {
                    moved += (p != "minecraft:air") as usize;
                    added += 1;
                }
            }
            columns += 1;
            *higher.entry(added).or_default() += 1;
        }
    }
    eprintln!("ADDED: {columns} columns, by the blocks added over them {higher:?}; blocks that were there and changed: {moved}");
    assert_eq!(moved, 0, "only added to");
    eprintln!("--- WorldPainter against Massif, only added to");
    compare(&world, &wp, &out);
    lowered(&world, &wp, &outs.join("massif-ground"), &m, &options);
}

/// The same map with its covers of layers made the ground's own, as the
/// import does unless told not to: the land lies a block lower there than
/// WorldPainter's, with the same layers and plants on it.
fn lowered(world: &massif_core::world::World, wp: &Path, out: &Path, m: &Mods, options: &ExportOptions) {
    use massif_core::surface_layers::{surface_covers, to_ground};
    let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|s| m.target.has_block(s));
    let known = massif_core::shapes::Known { vanilla: &vanilla, mods: &m.mods, families: &m.families };
    let found = surface_covers(&world.registry, &known);
    let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
    let mut ground = world.clone();
    (ground.dims[0], ground.meta, ground.registry) = (g.dimension, g.meta, g.registry);
    let _ = std::fs::remove_dir_all(out);
    export(&ground, out, options, &Progress::default()).expect("exported");
    eprintln!("--- WorldPainter against Massif, both switches on");
    compare(world, wp, out);
    let (mut a, mut b) = (Blocks::new(wp), Blocks::new(out));
    let layers = |s: &str| if name(s) == "minecraft:snow" || name(s).ends_with("_layer") || name(s).ends_with("_slab") { prop(s, "layers").and_then(|n| n.parse::<i32>().ok()).unwrap_or(8) } else { 0 };
    let whole: HashSet<u16> = found.iter().filter(|c| c.all_layers()).map(|c| c.cover).collect();
    let perches: HashSet<u16> = (1..=world.registry.covers.len() as u16).filter(|&c| world.registry.cover(c).is_some_and(|d| d.perches())).collect();
    let (mut columns, mut heights, mut standing, mut plants) = (0usize, 0usize, 0usize, 0usize);
    let mut trunks = [0usize; 2];
    let mut places = Vec::new();
    let dim = &world.dims[0];
    for pos in dim.ground().positions() {
        let Some(tile) = dim.ground().view(pos) else { continue };
        let (ox, oz) = pos.origin();
        for i in 0..massif_core::TILE_AREA {
            let (tx, tz, y) = (ox + (i % 128) as i32, oz + (i / 128) as i32, massif_core::compose::block_top(tile.top.get(i)) + 3);
            trunks[0] += name(&a.at(tx, y, tz)).contains("_log") as usize;
            trunks[1] += name(&b.at(tx, y - 1, tz)).contains("_log") as usize;
            let covers: Vec<u16> = tile.stacked.covers_under(i).into_iter().chain([tile.cover.get(i)]).filter(|c| *c != 0).collect();
            if !covers.iter().any(|c| whole.contains(c)) || !covers.iter().all(|c| whole.contains(c) || perches.contains(c)) {
                continue;
            }
            let (x, z, top) = (ox + (i % 128) as i32, oz + (i / 128) as i32, massif_core::compose::block_top(tile.top.get(i)) - 1);
            let (sa, sb): (Vec<String>, Vec<String>) = ((1..5).map(|k| a.at(x, top + k, z)).collect(), (0..4).map(|k| b.at(x, top + k, z)).collect());
            // The eighths of a column's layers over its lowest block (a full
            // block is eight), and what stands on them.
            let split = |c: &[String]| -> (i32, String) {
                let full = |s: &String| layers(s) == 8 || layers(s) == 0 && !s.starts_with("minecraft:air") && prop(s, "layers").is_none();
                let mut e = 0;
                let mut k = 0;
                while k < c.len() && (full(&c[k]) || layers(&c[k]) > 0) && !name(&c[k]).contains("leaves") {
                    e += if full(&c[k]) { 8 } else { layers(&c[k]) };
                    k += 1;
                }
                (e, c.get(k).cloned().unwrap_or_default())
            };
            let ((ea, pa), (eb, pb)) = (split(&sa), split(&sb));
            columns += 1;
            heights += (ea != eb) as usize;
            standing += (pa != "minecraft:air") as usize;
            plants += (pa != pb) as usize;
            if (ea != eb || pa != pb) && places.len() < 16 && (ea != eb && heights % 97 == 1 || places.len() < 4 && ea == eb && plants % 97 == 1) {
                places.push(format!("({x}, {}, {z}) land {:.3}\n        WP {sa:?}\n        MS {sb:?}", top + 1, tile.top.get(i)));
            }
        }
    }
    eprintln!("--- covers of layers made the ground's own, a block lower: {columns} columns, {heights} with other layers, {standing} with a plant, {plants} with another; trunks four blocks over the ground {trunks:?}");
    places.iter().for_each(|p| eprintln!("      {p}"));
}

/// The objects of a WorldPainter map stand where their solid blocks meet no
/// layer nor plant of a smooth cover, as in WorldPainter: raised a block, on
/// ground one block of layers high, not where a plant stands on it. One of
/// Massif's own, or of a map imported before, stands as it did.
#[test]
fn objects_stand_where_the_covers_leave_them_room() {
    use massif_core::objects::{ObjectDef, ObjectLayerDef, ObjectRules};
    use massif_core::registry::CoverDef;
    let (mut world, _) = massif_legacy::import_world(&Path::new(FIXTURE).join("parity.world"), None).expect("imported");
    let pos = massif_core::TilePos::new(0, 0);
    let reg = &mut world.registry;
    let mut post = ObjectDef::new("Post", [1, 4, 1], vec!["minecraft:air".into(), "conquest:oak_log".into()], vec![1; 4]);
    post.rules = Some(Box::new(ObjectRules { offset: 1, ..Default::default() }));
    reg.objects.push(post);
    let object = reg.objects.len() as u32 - 1;
    let mut layer = ObjectLayerDef::new("Posts", &[object], reg);
    (layer.spacing, layer.density, layer.soil_only, layer.wp_density) = (4, 1.0, false, 1);
    let n = reg.add_object_layer(layer);
    let cover = |state: &str| {
        let mut def = CoverDef::new(state, [90; 3], &[(state, 1)], 1.0);
        (def.soil_only, def.smooth, def.height) = (false, true, [1, 1]);
        def
    };
    let (layers, plants) = (reg.add_cover(cover("conquest:grass_block_layer[layers=8]")), reg.add_cover(cover("conquest:grass[layers=8]")));
    // From west to east: bare, layers a block high, layers two blocks high,
    // plants on layers a block high.
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        let band = i % 128 / 32;
        tile.top.set(i, if band == 2 { 80.3 } else { 80.0 });
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.objects.set(i, n);
        tile.cover.set(i, [0, layers, layers, layers][band]);
        let under = [massif_core::layer_stack::Entry::new(massif_core::layer_stack::Kind::Cover, plants, 255)];
        tile.stacked.set(i, &under[..usize::from(band == 3)]);
    }
    let stand = |world: &massif_core::world::World| {
        let mat = massif_core::compose::Materializer::new(&world.registry, world.meta.seed, world.dims[0].min_y);
        let stack = massif_core::compose::TileStack::new(&world.dims[0], pos, true).unwrap();
        let mut bands = [0usize; 4];
        for p in massif_core::objects::tile_placements(&world.registry, &mat, world.meta.seed as u64, false, &stack, pos).iter().filter(|p| p.object == object) {
            bands[p.x as usize / 32] += 1;
        }
        bands
    };
    let with = stand(&world);
    assert!(with[0] >= 200 && with[1] >= 200, "room on bare ground and on one block of layers: {with:?}");
    assert_eq!(with[2..], [0, 0], "none in two blocks of layers, nor where a plant stands");
    world.registry.object_layers[n as usize - 1].wp_density = 0;
    let any = stand(&world);
    assert_eq!((any[0], any[1]), (with[0], with[1]));
    assert!(any[2] >= 200 && any[3] >= 200, "as before without WorldPainter's density: {any:?}");
}

/// Where the fixture is, and how many blocks of each column its file of
/// WorldPainter's export holds, from the top of the land up.
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/parity");
const HIGH: i32 = 6;

/// The first tile of an export, column by column, from the top of the land
/// up: the states on a line each, a blank line, then each block's place
/// among them, a letter a block and a line a column.
fn columns(world: &massif_core::world::World, dir: &Path) -> Vec<Vec<String>> {
    let tile = world.dims[0].ground().view(massif_core::TilePos::new(0, 0)).unwrap();
    let mut blocks = Blocks::new(dir);
    (0..massif_core::TILE_AREA)
        .map(|i| {
            let top = massif_core::compose::block_top(tile.top.get(i)) - 1;
            (0..HIGH).map(|k| blocks.at((i % 128) as i32, top + k, (i / 128) as i32)).collect()
        })
        .collect()
}

/// A small map of WorldPainter's that lays, on slopes and under water, what
/// maps made for Conquest Reforged lay (`tools/wp-layers/MakeParityWorld.java`),
/// against WorldPainter's own export of it: the same blocks but where a
/// plant stands on bare ground (see `docs/coming-from-worldpainter.md`).
/// After changing the map, `MASSIF_WP_PARITY_WRITE=<WorldPainter's export>`
/// writes that export's columns again.
#[test]
fn layers_and_plants_stand_as_worldpainter_exports_them() {
    let dir = Path::new(FIXTURE);
    let (mut world, _) = massif_legacy::import_world(&dir.join("parity.world"), None).expect("imported");
    world.meta.ores.on = false;
    let file = dir.join("columns.txt.gz");
    if let Some(wp) = std::env::var_os("MASSIF_WP_PARITY_WRITE") {
        let columns = columns(&world, Path::new(&wp));
        let mut states: Vec<&String> = columns.iter().flatten().collect::<HashSet<_>>().into_iter().collect();
        states.sort();
        let letter = |s: &String| char::from_u32('0' as u32 + states.binary_search(&s).unwrap() as u32).unwrap();
        let lines: Vec<String> = columns.iter().map(|c| c.iter().map(letter).collect()).collect();
        let states: Vec<&str> = states.iter().map(|s| s.as_str()).collect();
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&file).unwrap(), flate2::Compression::best());
        std::io::Write::write_all(&mut gz, format!("{}\n\n{}\n", states.join("\n"), lines.join("\n")).as_bytes()).unwrap();
        gz.finish().unwrap();
    }
    let text = std::io::read_to_string(flate2::read::GzDecoder::new(std::fs::File::open(&file).unwrap())).unwrap();
    let (states, lines) = text.split_once("\n\n").unwrap();
    let states: Vec<&str> = states.lines().collect();
    let mut wp: Vec<Vec<&str>> = lines.lines().map(|l| l.chars().map(|c| states[c as usize - '0' as usize]).collect()).collect();
    assert_eq!(wp.len(), massif_core::TILE_AREA);

    let out = std::env::temp_dir().join(format!("massif-wp-parity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), surroundings: massif_anvil::Surroundings::Void, ..Default::default() };
    export(&world, &out, &options, &Progress::default()).expect("exported");
    let mut ms = columns(&world, &out);
    let _ = std::fs::remove_dir_all(&out);

    // WorldPainter's grass terrain grows kelp under water: no layer's.
    let kelp = |s: &str| s.starts_with("minecraft:kelp") || s.contains("seagrass");
    wp.iter_mut().flatten().filter(|s| kelp(s)).for_each(|s| *s = "minecraft:water");
    ms.iter_mut().flatten().filter(|s| kelp(s)).for_each(|s| *s = "minecraft:water".into());

    let mut wrong: BTreeMap<(usize, usize), (usize, String)> = BTreeMap::new();
    for (i, (w, m)) in wp.iter().zip(&ms).enumerate() {
        let (x, z) = (i % 128, i / 128);
        let off = if z < 16 || (80..96).contains(&z) {
            // No layers of ground, or the snow WorldPainter leaves out under
            // plants: it piles the plant on itself, Massif stands one.
            let plants = |c: &[String]| c[1..].iter().filter(|s| s.starts_with("conquest:")).count();
            plants(m) != if !(16..96).contains(&x) { 0 } else { plants(m).min(if (64..80).contains(&x) { 2 } else { 1 }) }
        } else {
            w.iter().zip(m).any(|(w, m)| w != m)
        };
        if off {
            let e = wrong.entry((x / 16, z / 16)).or_insert_with(|| (0, format!("({x}, {z})\n    WP {w:?}\n    MS {m:?}")));
            e.0 += 1;
        }
    }
    let wrong: Vec<String> = wrong.into_iter().map(|((px, g), (n, first))| format!("plants {px}, ground {g}: {n} columns, first {first}")).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Custom terrains mixed as blobs, on a slope; rivers that grow shallower
/// towards their banks; a stream laid down a slope as a cover of water
/// blocks; fallen leaves in smooth covers: as WorldPainter lays them
/// (`tools/wp-layers/MakeGapsWorld.java`; its export's blocks, from three
/// under the land's top to two over it, are written by `WriteColumns.java`).
#[test]
fn blobs_rivers_streams_and_leaves_lie_as_worldpainter_exports_them() {
    let dir = Path::new(FIXTURE);
    let (mut world, _) = massif_legacy::import_world(&dir.join("gaps.world"), None).expect("imported");
    world.meta.ores.on = false;
    let text = std::io::read_to_string(flate2::read::GzDecoder::new(std::fs::File::open(dir.join("gaps-columns.txt.gz")).unwrap())).unwrap();
    let (states, lines) = text.split_once("\n\n").unwrap();
    let states: Vec<&str> = states.lines().collect();
    let out = std::env::temp_dir().join(format!("massif-wp-gaps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), surroundings: massif_anvil::Surroundings::Void, ..Default::default() };
    export(&world, &out, &options, &Progress::default()).expect("exported");
    let mut ms = Blocks::new(&out);
    let mut wrong: BTreeMap<&str, (usize, String)> = BTreeMap::new();
    let mut columns = 0;
    for (i, line) in lines.lines().enumerate() {
        let (x, z) = ((i % 128) as i32, (i / 128) as i32);
        let (top, letters) = line.split_once(' ').unwrap();
        let top: i32 = top.parse().unwrap();
        let wp: Vec<&str> = letters.chars().map(|c| states[c as usize - '0' as usize]).collect();
        let here: Vec<String> = (0..wp.len() as i32).map(|k| ms.at(x, top - 3 + k, z)).collect();
        columns += 1;
        // (WorldPainter's chest at the spawn.)
        if wp.iter().any(|s| s.starts_with("minecraft:chest")) {
            continue;
        }
        let band = match (z, x) {
            (0..48, 0..64) => "even blobs",
            (0..48, _) => "uneven blobs",
            (48..84, 0..64) => "river",
            (48..84, _) => "brook",
            (84..104, _) => "stream",
            (_, 0..64) => "fallen leaves",
            _ => "undergrowth",
        };
        // A custom terrain is three blocks deep at least; the fourth is
        // rock in one export or the other.
        let from = usize::from(z < 48);
        if wp[from..].iter().zip(&here[from..]).any(|(w, m)| w != m) {
            let e = wrong.entry(band).or_insert_with(|| (0, format!("({x}, {top}, {z})\n    WP {wp:?}\n    MS {here:?}")));
            e.0 += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    assert_eq!(columns, massif_core::TILE_AREA);
    let wrong: Vec<String> = wrong.into_iter().map(|(band, (n, first))| format!("{band}: {n} columns, first {first}")).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Fallen leaves of a smooth cover get the ground's layers when their mod is
/// known to have the property, or they are Conquest Reforged's: another
/// mod's stay as they are.
#[test]
fn only_blocks_that_take_layers_get_them_in_a_smooth_cover() {
    let (mut world, _) = massif_legacy::import_world(&Path::new(FIXTURE).join("gaps.world"), None).expect("imported");
    let leaves = "conquest:fallen_willow_leaves";
    let layered = |world: &massif_core::world::World, name: &str, known: &[&str]| {
        let out = std::env::temp_dir().join(format!("massif-wp-leaves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let mut mods: HashMap<String, Vec<String>> = HashMap::new();
        if !known.is_empty() {
            mods.insert(name.to_owned(), known.iter().map(|p| (*p).to_owned()).collect());
        }
        let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), surroundings: massif_anvil::Surroundings::Void, ..Default::default() };
        export(world, &out, &options, &Progress::default()).expect("exported");
        let columns = columns(world, &out);
        let _ = std::fs::remove_dir_all(&out);
        let of: Vec<&String> = columns.iter().flatten().filter(|s| s.split('[').next() == Some(name)).collect();
        assert!(!of.is_empty(), "{name} is laid");
        of.iter().any(|s| s.contains("layers="))
    };
    assert!(layered(&world, leaves, &[]), "Conquest's, its mod not read");
    assert!(!layered(&world, leaves, &["distance", "persistent"]), "known to have none");
    for p in world.registry.covers.iter_mut().flat_map(|c| c.plants.iter_mut()) {
        p.0 = p.0.replace(leaves, "other:leaves");
    }
    assert!(!layered(&world, "other:leaves", &[]), "another mod's, not read");
    assert!(layered(&world, "other:leaves", &["distance", "layers", "persistent"]), "another mod's that takes layers");
}
