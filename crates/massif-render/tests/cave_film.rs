//! The film of a cave of red rock: how it is made, views of it, its export.
//! Frames path-traced from the blocks the export writes, told by a list of
//! shots (MASSIF_FILM_SHOTS: a JSON file; MASSIF_FILM_DIR: where the frames
//! go, those there already are kept; nothing runs without them).
//!
//! The states of the cave are true ones: `cave::cut` with its parts taken
//! away. Between two, each block changes when the front of the shot gets to
//! it.

use massif_core::generate::{GenParams, Landform, generate};
use massif_core::history::History;
use massif_core::rock::cave::{self, CaveShape};
use massif_core::rock::stone::Stone;
use massif_core::rock::{RockShape, Scree, voxels};
use massif_core::voxel::{ChunkPos, VoxelChunk, densities_of};
use massif_core::{TILE_AREA, TerrainId, TilePos, World};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, MapBuilder, Materials, Renderer, map_source, oidn};
use rayon::prelude::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// The plateau of red sand over a cliff of `rock_shapes.rs`, without its cave.
fn plateau() -> (World, [i32; 3], Stone) {
    let params = GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, seed: 21, relief: 60.0, level: Some(78.0), feature_size: 170.0, ..GenParams::default() };
    let mut world = generate(&GenParams { surface: massif_core::Registry::vanilla().terrain_by_name("Red Sand"), ..params });
    world.meta.cover_steep = true;
    world.meta.name = "Red cave".into();
    let bush = ["Dead bush", "Dead bushes", "Desert"].iter().find_map(|n| world.registry.cover_by_name(n));
    let ground = world.dims[0].ground_mut();
    for p in ground.positions().collect::<Vec<TilePos>>() {
        let (x0, z0) = p.origin();
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            let (x, z) = ((x0 + (i % 128) as i32) as f32, (z0 + (i / 128) as i32) as f32);
            let edge = 7.0 * massif_core::caves::noise::gradient2(5, x / 47.0, 0.5) - 4.0;
            let up = ((edge - z) / 9.0).clamp(0.0, 1.0);
            tile.top.set(i, tile.top.get(i) + 45.0 * up * up * (3.0 - 2.0 * up));
            if let Some(b) = bush.filter(|_| massif_core::caves::noise::gradient2(77, x / 24.0, z / 24.0) > 0.12) {
                tile.cover.set(i, b);
            }
        }
    }
    let stone = Stone::red_sandstone(&mut world.registry);
    let line = [[-210.0, -6.0], [-150.0, -16.0], [-95.0, -4.0], [-50.0, -20.0], [0.0, -11.0], [45.0, -21.0], [95.0, -8.0], [150.0, -18.0], [210.0, -8.0]];
    let mut wall = RockShape::ribbon(3, &line, 50.0, 26.0, 7.0, stone.beds.laid_from([0, 78, 0], 3));
    wall.streaks = Some(stone.streaks);
    wall.scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 14.0, boulders: 3.0, fallen: 0.5 });
    let mut history = History::new(4);
    history.begin("Rock", 0);
    let at = voxels::place(&mut history.edit(&mut world, 0), &wall, 0, 14).at;
    (world, at, stone)
}

/// The cave: its hollow alone, smooth (0); worn (1); its shaft open (2); what
/// fell from it (3).
fn shape(stone: &Stone, step: usize) -> CaveShape {
    let mut c = CaveShape::new(6, 14.0, stone.beds.laid_from([0, 78, 0], 3), stone.scree)
        .way_in(&[[0.0, 6.0, 12.0], [2.0, 6.5, -8.0], [-7.0, 7.0, -32.0], [3.0, 8.5, -54.0], [6.0, 9.5, -66.0]], 14.0, 13.0)
        .chamber([10.0, 13.0, -84.0], [33.0, 15.0, 24.0])
        .chimney([15.0, 22.0, -90.0], [17.0, 58.0, -80.0], 8.5)
        .way_in(&[[-62.0, 6.0, 10.0], [-58.0, 6.5, -10.0], [-46.0, 7.0, -36.0], [-30.0, 8.0, -62.0], [-12.0, 9.0, -78.0]], 10.0, 10.0)
        .gallery(&[[34.0, 9.0, -88.0], [54.0, 9.5, -102.0], [62.0, 11.0, -126.0], [48.0, 13.0, -150.0]], 10.0, 9.0);
    c.void.streaks = Some(stone.streaks);
    if step < 2 {
        // (In its place, so that the other parts keep their numbers.)
        let shaft = c.void.parts.iter_mut().find(|p| p.handles.len() == 6 && p.handles[5].at[1] > 50.0).expect("the shaft");
        for (k, h) in shaft.handles.iter_mut().enumerate() {
            *h = massif_core::rock::Handle::new([15.0, 14.0 + k as f32 * 0.2, -90.0], [0.1, 0.1]);
        }
    }
    if step < 3 {
        (c.floor.boulders, c.floor.slabs, c.floor.heaps, c.floor.bank) = (0.0, 0, 0.0, 0.3);
    }
    if step < 1 {
        c.worn = 0.0;
        let d = &mut c.void.detail;
        (d.ledges, d.seams, d.broken, d.cracks, d.rough) = (0.0, 0.0, 0.0, 0.0, 0.0);
    }
    c
}

/// When the front gets to a block, by what the shot follows.
struct Fronts {
    path: Vec<([f32; 3], f32)>,
}

impl Fronts {
    fn new() -> Self {
        let mut path = Vec::new();
        let legs: [(&[[f32; 3]], f32); 3] = [
            (&[[0.0, 6.0, 12.0], [2.0, 6.5, -8.0], [-7.0, 7.0, -32.0], [3.0, 8.5, -54.0], [6.0, 9.5, -66.0], [10.0, 13.0, -84.0], [10.0, 13.0, -108.0]], 0.0),
            (&[[-62.0, 6.0, 10.0], [-58.0, 6.5, -10.0], [-46.0, 7.0, -36.0], [-30.0, 8.0, -62.0], [-12.0, 9.0, -78.0]], 0.0),
            (&[[34.0, 9.0, -88.0], [54.0, 9.5, -102.0], [62.0, 11.0, -126.0], [48.0, 13.0, -150.0]], 100.0),
        ];
        for (leg, from) in legs {
            let mut far = from;
            for w in leg.windows(2) {
                let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
                let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                for k in 0..long as i32 {
                    let t = k as f32 / long;
                    path.push(([w[0][0] + d[0] * t, w[0][1] + d[1] * t, w[0][2] + d[2] * t], far + k as f32));
                }
                far += long;
            }
        }
        Fronts { path }
    }

    fn at(&self, kind: &str, p: [f32; 3]) -> f32 {
        let grain = 2.5 * massif_core::caves::noise::gradient(91, p[0] / 3.0, p[1] / 3.0, p[2] / 3.0);
        match kind {
            // Along the paths, in blocks from the mouths.
            "path" => {
                let near = self.path.iter().map(|(q, s)| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2), *s)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                near.1 + near.0.sqrt() * 0.35 + grain
            }
            // Out from the middle of the shaft.
            "shaft" => {
                let t = ((p[1] - 22.0) / 36.0).clamp(0.0, 1.0);
                (p[0] - 15.0 - 2.0 * t).hypot(p[2] + 90.0 - 10.0 * t) + grain * 0.6
            }
            // From the floor up.
            _ => p[1] + 2.0 * grain,
        }
    }
}

/// A chunk whose blocks go from one state to the next.
struct Turning {
    pos: ChunkPos,
    from: VoxelChunk,
    to: VoxelChunk,
    when: Vec<f32>,
}

/// Each solid voxel of `chunk` its own terrain: blocks of two states side by
/// side would lend each other theirs.
fn own(world: &World, pos: ChunkPos, chunk: &mut VoxelChunk) {
    let stack = massif_core::compose::TileStack::new(&world.dims[0], pos.tile(), true).unwrap();
    let (x0, y0, z0) = pos.origin();
    let mut spans = Vec::new();
    for z in 0..16 {
        for x in 0..16 {
            stack.spans(massif_core::coords::local_index(x0 + x, z0 + z), &mut spans);
            for y in 0..16 {
                if chunk.solid(x, y, z) && chunk.terrain(x, y, z).is_none() {
                    let t = spans.iter().find(|s| s.y0 <= y0 + y && y0 + y < s.y1).map_or(TerrainId::ROCK, |s| s.terrain);
                    chunk.set_terrain(x, y, z, Some(t));
                }
            }
        }
    }
}

fn turning(a: &World, b: &World, at: [i32; 3], fronts: &Fronts, kind: &str) -> Vec<Turning> {
    let mut positions: Vec<ChunkPos> = a.dims[0].voxels.iter().chain(b.dims[0].voxels.iter()).map(|c| c.0).filter(|&p| a.dims[0].voxels.get(p) != b.dims[0].voxels.get(p)).collect();
    positions.sort_by_key(|p| (p.x, p.y, p.z));
    positions.dedup();
    let from: HashMap<_, _> = densities_of(&a.dims[0], &positions).into_iter().collect();
    let to: HashMap<_, _> = densities_of(&b.dims[0], &positions).into_iter().collect();
    positions
        .par_iter()
        .map(|&pos| {
            let (mut from, mut to) = (from[&pos].clone(), to[&pos].clone());
            own(a, pos, &mut from);
            own(b, pos, &mut to);
            let o = pos.origin();
            let when = (0..4096).map(|i| fronts.at(kind, [o.0 + (i & 15) - at[0], o.1 + (i >> 8) - at[1], o.2 + (i >> 4 & 15) - at[2]].map(|v| v as f32 + 0.5))).collect();
            Turning { pos, from, to, when }
        })
        .collect()
}

/// `b` with the blocks the front has not reached yet as in the state before.
fn between(b: &World, turning: &[Turning], front: f32) -> World {
    let mut world = b.clone();
    let made: Vec<(ChunkPos, VoxelChunk)> = turning
        .par_iter()
        .map(|t| {
            let mut c = t.to.clone();
            for i in 0..4096 {
                let (x, y, z) = (i & 15, i >> 8, i >> 4 & 15);
                if t.when[i as usize] > front {
                    c.set(x, y, z, t.from.get(x, y, z));
                    c.set_terrain(x, y, z, t.from.terrain(x, y, z));
                }
            }
            (t.pos, c)
        })
        .collect();
    for (p, c) in made {
        world.dims[0].voxels.insert(p, Arc::new(c));
    }
    world
}

/// The land open along its first gallery, all that is east of it taken away.
fn open(world: &mut World, at: [i32; 3]) {
    world.meta.cover_steep = false;
    let sand = world.registry.terrain_by_name("Red Sand").unwrap();
    let (plane, deep) = (at[0] + 3, at[1] - 9);
    let chunks: Vec<ChunkPos> = world.dims[0].voxels.iter().map(|c| c.0).filter(|p| p.x * 16 + 15 >= plane).collect();
    for p in chunks {
        let (x0, y0, _) = p.origin();
        let mut c = (*world.dims[0].voxels.get_shared(p).unwrap()).clone();
        for i in 0..4096 {
            let (x, y, z) = (i & 15, i >> 8, i >> 4 & 15);
            if x0 + x >= plane && y0 + y >= deep {
                c.set(x, y, z, 0);
            } else if x0 + x >= plane && c.solid(x, y, z) {
                // (Its floor is the land's sand, whatever the cave lined.)
                c.set_terrain(x, y, z, Some(sand));
            }
        }
        world.dims[0].voxels.insert(p, Arc::new(c));
    }
    let ground = world.dims[0].ground_mut();
    for p in ground.positions().filter(|p| p.origin().0 + 127 >= plane).collect::<Vec<TilePos>>() {
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            if p.origin().0 + (i % 128) as i32 >= plane {
                tile.top.set(i, tile.top.get(i).min(deep as f32));
                tile.cover.set(i, 0);
            }
        }
    }
}

/// The scene of a Minecraft world, read from its region files. And how many
/// blocks that are not air it holds.
fn exported(dir: &Path, materials: &Materials, extent: Extent) -> (Vec<massif_render::Built>, u64) {
    let mut chunks: BTreeMap<(i32, i32), Vec<massif_render::chunk::Chunk>> = BTreeMap::new();
    let mut lookup = massif_render::materials::Lookup::default();
    let sections = extent.sections as usize;
    let region = [dir.join("region"), dir.join("dimensions/minecraft/overworld/region")].into_iter().find(|d| d.is_dir()).expect("region files");
    let mut files: Vec<PathBuf> = std::fs::read_dir(region).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "mca") && !p.file_name().unwrap().to_string_lossy().starts_with("._")).collect();
    files.sort();
    let mut blocks = 0;
    for f in files {
        let mut region = fastanvil::Region::from_stream(std::fs::File::open(&f).unwrap()).unwrap();
        for data in region.iter() {
            let nbt = data.unwrap().data;
            if let Some(mut c) = massif_render::chunk::decode(&nbt, materials, &mut lookup, extent.min_y, sections) {
                let air = [materials.id("minecraft:air", &[]), materials.id("minecraft:cave_air", &[])];
                for s in &c.sections {
                    blocks += (0..4096).filter(|i| !air.contains(&s.get(i & 15, i >> 8, i >> 4 & 15))).count() as u64;
                }
                materials.grow_blades(&mut c);
                chunks.entry((c.x.div_euclid(8), c.z.div_euclid(8))).or_default().push(c);
            }
        }
    }
    let built = chunks
        .into_iter()
        .map(|((x, z), list)| {
            let mut patch = Patch::new(x * 8, z * 8, 8, 8, sections);
            for c in list {
                patch.put(c);
            }
            patch.spread_models(materials);
            massif_render::Built { tile: TilePos::new(x, z), chunks: patch.build(&materials.classes(), &materials.lights()) }
        })
        .collect();
    (built, blocks)
}

fn num(v: &Value, k: &str, or: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(or)
}

#[test]
fn a_cave_is_filmed() {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (Some(shots), Some(dir)) = (var("MASSIF_FILM_SHOTS"), var("MASSIF_FILM_DIR")) else { return };
    let shots: Value = serde_json::from_slice(&std::fs::read(shots).unwrap()).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let (mut world, at, stone) = plateau();
    let mut states = vec![world.clone()];
    for step in 0..4 {
        world = states[0].clone();
        let mut history = History::new(4);
        history.begin("Cave", 0);
        let t = Instant::now();
        let took = cave::cut(&mut history.edit(&mut world, 0), &shape(&stone, step), at);
        eprintln!("state {}: {took:?}, {:.0} ms", step + 1, t.elapsed().as_secs_f64() * 1000.0);
        states.push(world);
    }
    if let Some(path) = shots.get("save").and_then(Value::as_str) {
        eprintln!("saved: {:?}", massif_format::save(&states[4].snapshot(), Path::new(path)).unwrap());
    }
    // What is solid round the cave, for the camera's way: y, then z, then x.
    if let Some(path) = shots.get("solids").and_then(Value::as_str) {
        let mut out = vec![0u8; 90 * 200 * 160];
        let mut spans = Vec::new();
        for z in 0..200usize {
            for x in 0..160usize {
                let (bx, bz) = (at[0] + x as i32 - 80, at[2] + z as i32 - 160);
                let stack = massif_core::compose::TileStack::new(&states[4].dims[0], TilePos::containing(bx, bz), true).unwrap();
                stack.spans(massif_core::coords::local_index(bx, bz), &mut spans);
                for y in 0..90usize {
                    let by = at[1] + y as i32 - 10;
                    out[(y * 200 + z) * 160 + x] = spans.iter().any(|s| s.y0 <= by && by < s.y1) as u8;
                }
            }
        }
        std::fs::write(path, out).unwrap();
        eprintln!("origin {at:?}");
    }
    if shots["shots"].as_array().unwrap().is_empty() {
        return;
    }
    let (device, queue) = device().expect("a graphics card");
    let cat = Arc::new(massif_assets::load_newest().unwrap().expect("the game's textures"));
    let target = map_source::target_for(Some(cat.version.as_str()));
    eprintln!("textures of {}", cat.version);
    let materials = Arc::new(Materials::new(Some(cat), device.limits().max_texture_array_layers as usize));
    let sea = states[0].meta.sea_level as f64;
    let extent = Extent::of_map(&states[4], 0, &target).unwrap();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    let fronts = Fronts::new();
    let mut turnings: HashMap<(usize, usize, String), Vec<Turning>> = HashMap::new();
    // What the scene holds, so as to build what changes alone.
    let mut held: Option<(String, World, bool)> = None;
    let mut size = 0;
    for shot in shots["shots"].as_array().unwrap() {
        let name = shot["name"].as_str().unwrap();
        let (width, samples) = (num(shot, "width", 1920.0) as u32, num(shot, "samples", 128.0) as u32);
        if size != width {
            r.resize(width, width * 9 / 16);
            size = width;
        }
        let (a, b, kind) = (num(shot, "from", 4.0) as usize, num(shot, "to", 4.0) as usize, shot.get("front").and_then(Value::as_str).unwrap_or("path").to_owned());
        let cut = shot.get("open").and_then(Value::as_bool).unwrap_or(false);
        let read = shot.get("read").and_then(Value::as_str);
        for f in shot["frames"].as_array().unwrap() {
            let file = dir.join(format!("{name}-{:05}.png", num(f, "n", 0.0) as u32));
            if file.exists() {
                continue;
            }
            let t0 = Instant::now();
            let front = num(f, "at", 1.0e6) as f32;
            let key = read.map_or_else(|| format!("{a} {b} {kind} {cut} {front}"), |d| format!("read {d}"));
            if held.as_ref().is_none_or(|h| h.0 != key) {
                if let Some(d) = read {
                    r = Renderer::new(&device, &queue, extent);
                    r.sea_level = sea;
                    let (built, blocks) = exported(Path::new(d), &materials, extent);
                    eprintln!("read back: {blocks} blocks in {} tiles", built.len());
                    r.sync_materials(&materials);
                    for b in built {
                        assert!(r.put(b.chunks));
                    }
                    r.resize(width, width * 9 / 16);
                    held = None;
                    r.flush();
                    held.replace((key, states[0].clone(), false));
                } else {
                    let mut w = if a == b {
                        states[b].clone()
                    } else {
                        let list = turnings.entry((a, b, kind.clone())).or_insert_with(|| turning(&states[a], &states[b], at, &fronts, &kind));
                        between(&states[b], list, front)
                    };
                    if cut {
                        open(&mut w, at);
                    }
                    let whole = held.as_ref().is_none_or(|h| h.0.starts_with("read") || h.2 != cut);
                    let list = |w: &World, t: TilePos| w.dims[0].voxels.in_tile(t).map(|(p, _)| ((p.x, p.y, p.z), w.dims[0].voxels.get_shared(p).unwrap())).collect::<BTreeMap<_, _>>();
                    let mut tiles = map_source::tiles_by_distance(&w, 0, at[0] as f64, at[2] as f64);
                    tiles.retain(|&t| whole || list(&held.as_ref().unwrap().1, t) != list(&w, t));
                    let mut builder = MapBuilder::start(w.clone(), 0, target.clone(), materials.clone(), tiles);
                    let built = builder.wait_all();
                    assert!(builder.error().is_none(), "{:?}", builder.error());
                    r.sync_materials(&materials);
                    for b in built {
                        assert!(r.put(b.chunks));
                    }
                    r.flush();
                    held = Some((key, w, cut));
                }
            }
            let built = t0.elapsed().as_secs_f64();
            let eye: Vec<f64> = f["eye"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let camera = Camera { eye: [0, 1, 2].map(|k| at[k] as f64 + eye[k]), yaw: num(f, "yaw", 0.0) as f32, pitch: num(f, "pitch", 0.0) as f32, fov_y: (num(f, "fov", 60.0) as f32).to_radians() };
            let g = |k: &str, or: f64| num(f, k, num(shot, k, or)) as f32;
            let mut light = Light { haze: g("haze", 1.6), air: g("air", 1.0), exposure: 1.5 * g("exposure", 1.0), cloud_cover: 0.3, cloud_height: sea as f32 + 1100.0, wind: [g("wind", 0.0), 0.0], fog: g("fog", 0.0), fog_height: at[1] as f32 + g("fog_height", 10.0), fog_falloff: g("fog_falloff", 30.0), fog_g: g("fog_g", 0.6), clamp: g("clamp", 10.0), cave_air: g("cave_air", 1.0) > 0.5, bounces: g("bounces", 2.0) as u32, ..Light::default() };
            light.set_time(g("hour", 12.2), g("day", 172.0), 38.0, 0.0);
            r.restart();
            while r.samples < samples {
                let cmd = r.render(&camera, &light, false).unwrap();
                queue.submit([cmd]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            let traced = t0.elapsed().as_secs_f64() - built;
            assert!(oidn::available());
            let mut s = r.read_samples().unwrap();
            oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
            let rgb: Vec<u8> = s.tone.map(&s.color).chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            // (Whole or not there: a run may be stopped.)
            let part = dir.join(format!("{name}.part.png"));
            image::save_buffer(&part, &rgb, s.width, s.height, image::ColorType::Rgb8).unwrap();
            std::fs::rename(&part, &file).unwrap();
            eprintln!("{}: built {built:.1} s, traced {traced:.1} s, all {:.1} s", file.file_name().unwrap().to_string_lossy(), t0.elapsed().as_secs_f64());
        }
    }
}
