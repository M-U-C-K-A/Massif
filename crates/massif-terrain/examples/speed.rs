//! What the terrain graph costs: every node type and every graph Massif
//! ships, one a process so that its memory can be told, with a sum of all
//! its values to compare two builds bit for bit. `tools/terrain_speed.sh`
//! runs it over the list.
//!
//! ```text
//! speed list                              the cases, one a line
//! speed run <case> <samples> [seconds]    one of them, at that many samples a side
//! speed apply <case> <side> [windows]     written over a map `side` blocks wide, as Apply does
//! ```
//!
//! A node is timed alone: what feeds it is made first and kept. `run` takes
//! the best of three runs, fewer once `seconds` (60) have gone. A line of
//! results: the case, samples a side, wall seconds, processor seconds, the
//! most memory over what was held before (MB), billions of instructions (on a
//! Mac), the sum, the slowest nodes.

use massif_terrain::compile::{Compiled, Severity, compile, compile_in};
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::kernel::{Geo, NoEnv};
use massif_terrain::model::Graph;
use massif_terrain::registry::PortKind;
use massif_terrain::space::Space;
use massif_terrain::{components, format, registry};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// The terrain's side, in blocks: a new graph's.
const SIZE: u32 = 4096;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    match arg(0) {
        "list" => cases().iter().for_each(|c| println!("{c}")),
        "run" => run(arg(1), arg(2).parse().expect("samples a side"), arg(3).parse().unwrap_or(60.0)),
        "apply" => apply(arg(1), arg(2).parse().expect("the map's side"), arg(3).parse().unwrap_or(usize::MAX)),
        _ => eprintln!("usage: speed list | run <case> <samples> [seconds] | apply <case> <side> [windows]"),
    }
}

fn graphs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/graphs")
}

fn cases() -> Vec<String> {
    let mut v: Vec<String> = format::public().filter(|s| !s.is_output()).map(|s| format!("node:{}", s.type_name())).collect();
    v.extend(components::all().iter().map(|(k, n, _)| format!("composite:{k}@{n}")));
    let mut files: Vec<String> = std::fs::read_dir(graphs()).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|f| f.ends_with(".json")).map(|f| format!("graph:{}", f.trim_end_matches(".json").trim_end_matches(".terrain"))).collect();
    files.sort();
    v.extend(files);
    v
}

/// A village pack of test boxes, for the nodes that need one.
fn pack() -> String {
    let dir = std::env::temp_dir().join("massif-speed-pack");
    let root = dir.join("made");
    if !root.exists() {
        let made = massif_structures::village::testpack::write_pack(&dir).unwrap();
        std::fs::write(&root, made.to_string_lossy().as_bytes()).unwrap();
    }
    serde_json::to_string(&std::fs::read_to_string(&root).unwrap()).unwrap()
}

/// What feeds an input of `kind`: a node of [`feeds`].
fn feeder(kind: PortKind, village: bool) -> &'static str {
    match kind {
        PortKind::Color => "paint",
        PortKind::Terrain => "lay",
        PortKind::Points if village => "sq",
        PortKind::Points => "pts",
        PortKind::Splines => "rd",
        PortKind::Footprints => "lt",
        PortKind::Instances => "bd",
        PortKind::Density => "vol",
        PortKind::Mesh => "msh",
        PortKind::Layer => "cav",
        _ => "feed",
    }
}

/// The graph of one node (`n`) and all that may feed it.
fn alone(kind: &str, inputs: &[(String, &str)], pack: &str) -> Graph {
    let inputs: Vec<String> = inputs.iter().map(|(p, s)| format!(r#""{p}": "{s}""#)).collect();
    let json = format!(
        r#"{{ "version": 3, "terrain": {{ "size": {SIZE}, "seed": 5 }}, "nodes": {{
        "feed": {{ "type": "noise.fbm", "params": {{ "style": "ridged", "scale": 1400, "height": 180, "base": 40, "seed": 1 }} }},
        "feed2": {{ "type": "noise.fbm", "params": {{ "scale": 900, "height": 200, "base": 20, "seed": 9 }} }},
        "mask2": {{ "type": "pattern.gradient" }},
        "paint": {{ "type": "color.gradient", "inputs": {{ "in": "feed" }} }}, "lay": {{ "type": "terrain.layers" }},
        "pts": {{ "type": "points.scatter", "inputs": {{ "height": "feed" }}, "params": {{ "spacing": 128, "seed": 2 }} }},
        "sq": {{ "type": "village.site", "inputs": {{ "height": "feed" }}, "params": {{ "houses": 30, "seed": 4 }} }},
        "rd": {{ "type": "village.roads", "inputs": {{ "height": "feed", "squares": "sq" }}, "params": {{ "pack": {pack}, "seed": 5 }} }},
        "lt": {{ "type": "village.plots", "inputs": {{ "squares": "sq", "roads": "rd" }}, "params": {{ "pack": {pack}, "seed": 6 }} }},
        "bd": {{ "type": "village.buildings", "inputs": {{ "height": "feed", "squares": "sq", "roads": "rd", "plots": "lt" }}, "params": {{ "pack": {pack}, "seed": 7 }} }},
        "vol": {{ "type": "volume.from_height", "inputs": {{ "height": "feed" }} }}, "msh": {{ "type": "mesh.from_height", "inputs": {{ "height": "feed" }} }},
        "cav": {{ "type": "caves.layer", "params": {{ "seed": 4 }} }},
        "n": {{ "type": "{kind}", "inputs": {{ {} }} }} }} }}"#,
        inputs.join(", ")
    );
    Graph::from_json(&json).unwrap_or_else(|e| panic!("{kind}: {e}"))
}

/// The case's graph, and the node timed alone, if one is.
fn load(case: &str) -> (Graph, Option<String>) {
    let (what, name) = case.split_once(':').expect("node:, composite: or graph:");
    match what {
        "node" => {
            let spec = registry::spec(name).unwrap_or_else(|| panic!("no node {name}"));
            let village = spec.id.starts_with("village.");
            let mut inputs: Vec<(String, &str)> = spec.inputs.iter().filter(|p| !p.optional).map(|p| (p.name.to_owned(), feeder(p.kind, village))).collect();
            if spec.grows() {
                inputs.extend([("in.1".to_owned(), "feed"), ("in.2".to_owned(), "feed2"), ("mask.2".to_owned(), "mask2")]);
            }
            let pack = pack();
            let mut g = alone(name, &inputs, &pack);
            let n = g.nodes.get_mut("n").unwrap();
            if spec.param("pack").is_some() {
                n.params.insert("pack".into(), serde_json::from_str(&pack).unwrap());
            }
            if spec.has_seed() {
                n.params.insert("seed".into(), 3.into());
            }
            (g, Some("n".to_owned()))
        }
        "composite" => {
            let (kind, version) = name.rsplit_once('@').unwrap();
            let c = components::builtin(kind, version.parse().unwrap()).unwrap();
            let kind = if version == "1" { kind.to_owned() } else { name.to_owned() };
            let inputs: Vec<(String, &str)> = c.inputs.iter().filter(|i| !i.optional).map(|i| (i.name.clone(), "feed")).collect();
            let mut g = alone("noise.fbm", &[], &pack());
            let n = g.nodes.get_mut("n").unwrap();
            n.kind = kind;
            n.inputs = inputs.iter().map(|(p, s)| (p.clone(), (*s).to_owned())).collect();
            if g.nodes["n"].kind.contains("village") {
                g.nodes.get_mut("n").unwrap().params.insert("pack".into(), serde_json::from_str(&pack()).unwrap());
            }
            // Each of its outputs is asked through the Map Output's masks,
            // as a composite is inlined when compiled.
            let mut out = massif_terrain::model::Node::new("output.map");
            for (k, o) in c.outputs.iter().enumerate() {
                let from = o.from.split_once('.');
                let kind = from.and_then(|(n, p)| registry::spec(&c.nodes.get(n)?.kind)?.outputs.iter().find(|o| o.name == p).map(|o| o.kind));
                let into = match kind {
                    Some(PortKind::Color) => "albedo".to_owned(),
                    Some(PortKind::Layer) => "caves".to_owned(),
                    Some(PortKind::Instances) => "structures".to_owned(),
                    Some(PortKind::Splines) => "roads".to_owned(),
                    Some(PortKind::Biome) => "biome".to_owned(),
                    Some(k) if !k.is_raster() => continue,
                    _ if k == 0 => "height".to_owned(),
                    _ => format!("mask.m{k}"),
                };
                out.inputs.entry(into).or_insert(format!("n.{}", o.name));
            }
            g.nodes.insert("out".into(), out);
            (g, None)
        }
        _ => {
            let file = [format!("{name}.json"), format!("{name}.terrain.json")].into_iter().map(|f| graphs().join(f)).find(|f| f.exists()).unwrap_or_else(|| PathBuf::from(name));
            let g = Graph::from_json(&std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))).unwrap();
            (g, None)
        }
    }
}

/// The outputs to ask: the node's own, or all the Map Output takes.
fn asked(c: &Compiled, node: Option<&str>) -> Vec<(usize, u8)> {
    match node {
        Some(n) => {
            let n = c.node(n).unwrap();
            (0..c.nodes[n].spec.outputs.len()).map(|p| (n, p as u8)).collect()
        }
        None => c.map_output().map(|o| o.inputs.iter().map(|i| i.2).collect()).unwrap_or_default(),
    }
}

/// A sum of values that any changed bit, or two exchanged, changes.
struct Sum(u64);

impl Sum {
    fn add(&mut self, v: u64) {
        self.0 = (self.0 ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
    }

    fn floats(&mut self, v: &[f32]) {
        v.iter().for_each(|v| self.add(v.to_bits() as u64));
    }

    fn geo(&mut self, g: &Geo) {
        match g {
            Geo::Mesh(m) => m.sheets.iter().flat_map(|s| s.pos.iter()).for_each(|p| self.floats(p)),
            g => format!("{g:?}").bytes().for_each(|b| self.add(b as u64)),
        }
    }
}

/// Makes `outs` at `lod` over the whole terrain.
fn make(e: &Engine, c: &Compiled, outs: &[(usize, u8)], lod: i8, sum: &mut Sum) {
    let raster: Vec<(usize, u8)> = outs.iter().copied().filter(|&o| c.kind(o).is_raster()).collect();
    if !raster.is_empty() {
        let made = e.regions(c, &raster, lod, c.space.whole(lod), &never).unwrap_or_else(|e| panic!("{e}"));
        made.iter().for_each(|g| sum.floats(&g.data));
    }
    for &o in outs {
        let kind = c.kind(o);
        if kind.is_geometry() {
            sum.geo(&e.geometry(c, o, &never).unwrap_or_else(|e| panic!("{e}")));
        } else if kind.is_volume() {
            // A square of the terrain an eighth of its side wide, from 0 to 128.
            let n = SIZE as i32 / 8 / 16;
            let at: Vec<[i32; 3]> = (0..8).flat_map(|y| (0..n * n).map(move |k| [1024 + (k % n) * 16, y * 16, 1024 + (k / n) * 16])).collect();
            for b in e.bricks(c, o, &at, &never).unwrap_or_else(|e| panic!("{e}")) {
                sum.floats(&b.data);
            }
        }
    }
}

/// What the process has used: processor seconds, billions of instructions
/// (0 where the system does not tell), memory (MB: now, and the most since
/// the last call, or since the start on a Mac).
struct Usage {
    cpu: f64,
    instructions: f64,
    held: f64,
    most: f64,
}

#[cfg(not(target_os = "macos"))]
fn usage() -> Usage {
    let read = |f: &str| std::fs::read_to_string(format!("/proc/self/{f}")).unwrap_or_default();
    let stat = read("stat");
    let ticks: f64 = stat.rsplit(')').next().unwrap_or("").split_whitespace().skip(11).take(2).filter_map(|v| v.parse::<f64>().ok()).sum();
    let status = read("status");
    let mb = |k: &str| status.lines().find_map(|l| l.strip_prefix(k)?.trim().strip_suffix("kB")?.trim().parse::<f64>().ok()).unwrap_or(0.0) / 1024.0;
    let out = Usage { cpu: ticks / 100.0, instructions: 0.0, held: mb("VmRSS:"), most: mb("VmHWM:") };
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    out
}

/// The instructions tell two builds apart where other programs share the
/// machine: they change by a few thousandths from run to run, the seconds by
/// a tenth or more.
#[cfg(target_os = "macos")]
fn usage() -> Usage {
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }
    // A rusage_info_v4 of sys/resource.h, 37 words: the user's and the
    // system's time (2, 3), the memory held (9), the most held (30), the
    // instructions (31).
    let (mut v, mut base) = ([0u64; 64], Timebase { numer: 1, denom: 1 });
    // SAFETY: the buffer is larger than what the system writes for this flavor.
    unsafe {
        proc_pid_rusage(std::process::id() as i32, 4, v.as_mut_ptr());
        mach_timebase_info(&mut base);
    }
    let mb = |v: u64| v as f64 / (1 << 20) as f64;
    Usage { cpu: (v[2] + v[3]) as f64 * base.numer as f64 / base.denom as f64 / 1e9, instructions: v[31] as f64 / 1e9, held: mb(v[9]), most: mb(v[30]) }
}

/// The nodes that took most, in seconds.
fn slowest(e: &Engine) -> String {
    let mut v: Vec<(String, f64)> = e.counters.by_node.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.1)).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v.iter().take(6).map(|(k, ms)| format!("{k} {:.2}", ms / 1000.0)).collect::<Vec<_>>().join(", ")
}

fn run(case: &str, samples: u32, seconds: f64) {
    let (g, node) = load(case);
    let size = if node.is_some() || g.terrain.size == 0 { SIZE } else { g.terrain.size };
    let (c, diags) = compile(&g, Space::new(size), samples);
    let bad: Vec<String> = diags.iter().filter(|d| d.severity == Severity::Error).map(|d| d.to_string()).collect();
    let outs = asked(&c, node.as_deref());
    if outs.is_empty() || (node.is_none() && !bad.is_empty()) {
        println!("{case}\t{samples}\t-\t-\t-\t-\t-\tcannot be made: {}", bad.join("; "));
        return;
    }
    let lod = c.space.lod_for(samples);
    let (mut best, mut sums, mut slow) = ((f64::MAX, f64::MAX, 0.0f64, f64::MAX), Vec::new(), String::new());
    let begun = Instant::now();
    for k in 0..3 {
        if k > 0 && begun.elapsed().as_secs_f64() * (k + 1) as f64 / k as f64 > seconds {
            break;
        }
        let e = Engine::new(Settings { cache_mb: 8192 });
        let mut sum = Sum(0);
        if let Some(n) = &node {
            // What feeds it first, whatever a kernel asks of it.
            let n = &c.nodes[c.node(n).unwrap()];
            let fed: Vec<(usize, u8)> = n.inputs.iter().chain(&n.driven).flatten().copied().collect();
            make(&e, &c, &fed, lod, &mut Sum(0));
        }
        e.counters.by_node.lock().unwrap().clear();
        let before = usage();
        let t = Instant::now();
        make(&e, &c, &outs, lod, &mut sum);
        let wall = t.elapsed().as_secs_f64();
        let after = usage();
        best = (best.0.min(wall), best.1.min(after.cpu - before.cpu), best.2.max(after.most - before.held), best.3.min(after.instructions - before.instructions));
        sums.push(sum.0);
        slow = slowest(&e);
    }
    let same = sums.iter().all(|s| *s == sums[0]);
    println!("{case}\t{samples}\t{:.3}\t{:.2}\t{:.0}\t{:.2}\t{:016x}{}\t{slow}", best.0, best.1, best.2.max(0.0), best.3, sums[0], if same { "" } else { " differs from run to run" });
}

/// The terrain made window after window over a map `side` blocks wide, as
/// the app's Apply asks for it (terrain/apply.rs): the simulations at 4,096
/// samples at most, windows of 1,024 samples at the level nearest a sample
/// a block, the cache half the computer's memory, or of MASSIF_TILES_MB of
/// tiles at most.
fn apply(case: &str, side: u32, most: usize) {
    let (g, _) = load(case);
    let mut space = Space { seed: 1, ..Space::new(g.terrain.size.max(512)) };
    massif_terrain::world::place(&mut space, 0, 0, side as i32, side as i32, false);
    let (c, diags) = compile_in(&g, space, space.size.min(4096), Arc::new(NoEnv));
    if let Some(d) = diags.iter().find(|d| d.severity == Severity::Error) {
        println!("{case}\tapply {side}\t{d}");
        return;
    }
    let ram: usize = std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| s.lines().next()?.split_whitespace().nth(1)?.parse().ok()).unwrap_or(16 << 20);
    let mut e = Engine::new(Settings { cache_mb: (ram / 2) >> 10 });
    if let Some(mb) = std::env::var("MASSIF_TILES_MB").ok().and_then(|v| v.parse::<usize>().ok()) {
        e = e.for_one_run(mb << 20);
    }
    let lod = c.space.apply_lod();
    let n = c.space.samples(lod);
    let windows: Vec<(u32, u32)> = (0..n.div_ceil(1024)).flat_map(|z| (0..n.div_ceil(1024)).map(move |x| (x, z))).collect();
    let count = windows.len();
    let before = usage();
    let t = Instant::now();
    let mut sum = Sum(0);
    let mut first = 0.0;
    for (k, (x, z)) in windows.into_iter().take(most).enumerate() {
        let rect = massif_terrain::space::Rect::new((x * 1024) as i32, (z * 1024) as i32, 1024, 1024);
        let (_, out) = massif_terrain::world::outputs_in(&e, &c, lod, rect, &never).unwrap_or_else(|e| panic!("{e}"));
        for f in [&out.heights, &out.water].into_iter().flatten() {
            sum.floats(&f.data);
        }
        for (id, f) in &out.terrains {
            sum.add(id.0 as u64);
            (0..f.n().pow(2)).for_each(|c| sum.add(f.get(c).to_bits() as u64));
        }
        if k == 0 {
            first = t.elapsed().as_secs_f64();
        }
    }
    let wall = t.elapsed().as_secs_f64();
    let after = usage();
    println!("{case}\tapply {side}\t{wall:.1}\t{:.1}\t{:.0}\t{:.2}\t{:016x}\t{} of {count} windows at level {lod}, the first {first:.1} s; {}", after.cpu - before.cpu, after.most - before.held, after.instructions - before.instructions, sum.0, most.min(count), slowest(&e));
}
