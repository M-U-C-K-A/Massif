//! Rocks and spikes made as objects (massif_core::rock::boulder), standing on
//! a map among trees and plants, path-traced with the game's textures, to
//! judge them beside photographs. MASSIF_ROCKS: the scenes, a JSON file
//! (tests/data/rock_objects.json); MASSIF_ROCKS_DIR: where the pictures go;
//! MASSIF_ROCKS_ONLY: some scenes (commas between); MASSIF_ROCKS_WIDTH and
//! MASSIF_ROCKS_SAMPLES in place of the file's. Nothing runs without the
//! first two. MASSIF_CONQUEST_INSTANCE: an instance whose mods' blocks are
//! read with the game's.
//!
//! MASSIF_ROCK_SCENE instead of the first: one scene laid block by block, a
//! JSON file: `blocks`, a file of one block a line, `x y z state`; `rocks`,
//! each at `x`, `y` (its foot), `z`; `views`, each with `eye` and `to`; the
//! light as in the scenes.

use massif_core::compose::TileStack;
use massif_core::forest::{Forest, Tree};
use massif_core::generate::{GenParams, generate};
use massif_core::objects::ObjectLayerDef;
use massif_core::rock::boulder::RockRecipe;
use massif_core::rock::strew;
use massif_core::{TILE_AREA, TilePos, World, species};
use massif_render::chunk::{Chunk, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, MapBuilder, Materials, Renderer, map_source, oidn};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// `base` with what `v` says otherwise.
fn with<T: Serialize + DeserializeOwned>(base: T, v: &Value) -> T {
    let mut j = serde_json::to_value(base).unwrap();
    if let (Value::Object(j), Value::Object(v)) = (&mut j, v) {
        j.extend(v.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    serde_json::from_value(j).unwrap()
}

fn num(v: &Value, k: &str, or: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(or)
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn top(w: &World, x: i32, z: i32) -> f64 {
    w.dims[0].ground().view(TilePos::containing(x, z)).map_or(0.0, |t| t.top.get(massif_core::coords::local_index(x, z)) as f64)
}

/// The map of a scene, its rocks and its trees.
fn land(v: &Value) -> World {
    let seed = num(v, "seed", 21.0) as i64;
    let params = with(GenParams { tiles_x: 4, tiles_z: 4, seed, level: Some(78.0), relief: 40.0, feature_size: 170.0, ..GenParams::default() }, &v["land"]);
    let mut w = generate(&params);
    w.meta.cover_steep = true;
    let named = |k: &str| -> Vec<(String, f32, f32)> { list(v, k).iter().map(|c| (c[0].as_str().unwrap().to_owned(), c[1].as_f64().unwrap() as f32, c[2].as_f64().unwrap() as f32)).collect() };
    let terrains: Vec<_> = named("ground").into_iter().map(|(n, over, size)| (w.registry.terrain_by_name(&n).unwrap_or_else(|| panic!("no terrain {n}")), over, size)).collect();
    let covers: Vec<_> = named("covers").into_iter().map(|(n, over, size)| (w.registry.cover_by_name(&n).unwrap_or_else(|| panic!("no cover {n}")), over, size)).collect();
    let (tx, tz, bumps) = (num(v, "tilt_x", 0.0) as f32, num(v, "tilt_z", 0.0) as f32, num(v, "bumps", 0.0) as f32);
    let ground = w.dims[0].ground_mut();
    for p in ground.positions().collect::<Vec<TilePos>>() {
        let (x0, z0) = p.origin();
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            let (x, z) = ((x0 + (i % 128) as i32) as f32, (z0 + (i / 128) as i32) as f32);
            let n = |seed: u64, size: f32| massif_core::caves::noise::gradient2(seed, x / size, z / size);
            tile.top.set(i, tile.top.get(i) + x * tx + z * tz + bumps * n(5, 19.0));
            // Mountains behind the scene: which way, from how far, how high.
            if let [way, from, high] = *list(v, "behind").iter().map(|n| n.as_f64().unwrap() as f32).collect::<Vec<_>>() {
                let on = ((x * way.sin() - z * way.cos() - from + 14.0 * n(11, 40.0)) / 90.0).clamp(0.0, 1.0);
                let ridge = 1.0 - (1.6 * n(12, 62.0) + 0.5 * n(13, 21.0)).abs();
                tile.top.set(i, tile.top.get(i) + high * on * on.sqrt() * (0.45 + 0.75 * ridge) + on * 5.0 * n(14, 8.0));
            }
            for (k, &(t, over, size)) in terrains.iter().enumerate() {
                if n(40 + k as u64, size) + 0.4 * n(60 + k as u64, 4.0) > over {
                    tile.terrain.set(i, t.0);
                }
            }
            if list(v, "behind").len() == 3 && tile.top.get(i) > 92.0 && n(15, 9.0) + 0.5 * n(16, 3.5) < 0.18 {
                tile.terrain.set(i, w.registry.terrain_by_name("Rock").unwrap().0);
            }
            for (k, &(c, over, size)) in covers.iter().enumerate() {
                if n(70 + k as u64, size) > over {
                    tile.cover.set(i, c);
                }
            }
        }
    }
    let mut standing: Vec<Tree> = Vec::new();
    let mut taken: Vec<(f32, f32, f32)> = Vec::new();
    let recipe = |r: &Value| -> RockRecipe { with(RockRecipe::default(), &r["recipe"]) };
    let mut layer = ObjectLayerDef::new("Rocks", &[], &w.registry);
    layer.soil_only = false;
    w.registry.object_layers.push(layer);
    let rocks = w.registry.object_layers.len() as u16;
    for r in list(v, "rocks") {
        let made = recipe(r);
        let t = Instant::now();
        let def = made.make("rock");
        eprintln!("  {:?} {:?} {}: {:?}, {} blocks, {:.1} ms", made.kind, made.material, made.seed, def.size, def.count(), t.elapsed().as_secs_f64() * 1000.0);
        let (x, z) = (num(r, "x", 0.0) as i32, num(r, "z", 0.0) as i32);
        taken.push((x as f32, z as f32, def.size[0].max(def.size[2]) as f32 * 0.5 + 2.0));
        w.registry.objects.push(def);
        standing.push(Tree { x, z, object: w.registry.objects.len() as u32 - 1, layer: rocks, turn: 0, mirror: false });
    }
    let mut state = 77u64;
    let mut luck = || { state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (state >> 40) as f32 / 16777216.0 };
    // (Not between an eye and what it looks at.)
    let eyes: Vec<[f32; 5]> = list(v, "views").iter().map(|e| { let (a, d) = (num(e, "yaw", 0.0) as f32, num(e, "distance", 40.0) as f32); let (x, z) = (num(e, "x", 0.0) as f32, num(e, "z", 0.0) as f32); [x, z, x - a.sin() * d, z + a.cos() * d, d] }).collect();
    let clear = |x: f32, z: f32, r: f32| eyes.iter().all(|e| {
        let (dx, dz) = ((e[0] - e[2]) / e[4], (e[1] - e[3]) / e[4]);
        let (px, pz) = (x - e[2], z - e[3]);
        let on = px * dx + pz * dz;
        on < -r - 3.0 || on > e[4] || (px * dz - pz * dx).abs() > r + 2.0 + on * 0.4
    });
    for s in list(v, "scatter") {
        let made = recipe(s);
        let n = num(s, "variants", 6.0) as usize;
        let first = w.registry.objects.len() as u32;
        w.registry.objects.extend(made.variants("small", n));
        for _ in 0..num(s, "count", 30.0) as usize {
            let (x, z) = ((luck() - 0.5) * num(s, "over", 90.0) as f32, (luck() - 0.5) * num(s, "over", 90.0) as f32);
            let r = made.width * 0.5 + 0.5;
            let object = first + (luck() * n as f32) as u32;
            if taken.iter().all(|t| (t.0 - x).hypot(t.1 - z) > t.2 - 2.0 + r) {
                taken.push((x, z, r));
                standing.push(Tree { x: x as i32, z: z as i32, object, layer: rocks, turn: 0, mirror: luck() < 0.5 });
            }
        }
    }
    for t in list(v, "trees") {
        let s = species::find(&[], t["species"].as_str().unwrap()).expect("a species");
        let n = species::install(&s, &mut w.registry);
        let trees = w.registry.object_layers[n as usize - 1].objects.clone();
        for _ in 0..num(t, "count", 100.0) as usize {
            let (x, z) = ((luck() - 0.5) * num(t, "over", 220.0) as f32, (luck() - 0.5) * num(t, "over", 220.0) as f32);
            let r = num(t, "room", 4.0) as f32;
            let (object, turn) = (trees[(luck() * trees.len() as f32) as usize].0, (luck() * 4.0) as u8);
            if clear(x, z, r) && taken.iter().all(|t| (t.0 - x).hypot(t.1 - z) > t.2 + r) {
                taken.push((x, z, r));
                standing.push(Tree { x: x as i32, z: z as i32, object, layer: n, turn, mirror: false });
            }
        }
    }
    // A layer of rocks as the panel makes it, painted over all the land.
    if let Some(f) = v.get("field") {
        let r = recipe(f);
        let mixed = f["mixed"].as_bool().unwrap_or(true);
        let made = strew::recipes(&r, num(f, "count", strew::PIECES as f64) as usize, mixed).into_iter().map(|(r, often)| (r.make("rock"), often)).collect();
        let n = strew::put(&mut w.registry, made, &r, mixed, "Field", None);
        let ground = w.dims[0].ground_mut();
        for p in ground.positions().collect::<Vec<TilePos>>() {
            let (x0, z0) = p.origin();
            let tile = ground.tile_mut(p).unwrap();
            for i in 0..TILE_AREA {
                if ((x0 + (i % 128) as i32) as f32).hypot((z0 + (i / 128) as i32) as f32) < num(f, "over", 1e4) as f32 {
                    tile.objects.set(i, n);
                }
            }
        }
        let mat = massif_core::compose::Materializer::new(&w.registry, w.meta.seed, w.dims[0].min_y);
        let (mut stand, mut covered) = (BTreeMap::new(), 0usize);
        for p in w.dims[0].ground().positions().collect::<Vec<TilePos>>() {
            let stack = TileStack::new(&w.dims[0], p, true).unwrap();
            for at in massif_core::objects::tile_placements(&w.registry, &mat, w.meta.seed as u64, false, &stack, p).iter().filter(|at| at.layer == n) {
                let d = &w.registry.objects[at.object as usize];
                *stand.entry(d.size[0]).or_insert(0) += 1;
                // (What it covers of the ground, a block over it.)
                covered += (0..d.size[2] as usize).flat_map(|z| (0..d.size[0] as usize).map(move |x| (x, z))).filter(|&(x, z)| d.at(x, d.anchor[1] as usize + 1, z) != 0).count();
            }
        }
        eprintln!("  a field of {} rocks by width {stand:?}, {:.0} % of the ground", stand.values().sum::<i32>(), covered as f64 * 100.0 / (512.0 * 512.0));
    }
    // (What is written is what its layer lists.)
    let first = w.registry.objects.iter().enumerate().filter(|(_, d)| RockRecipe::of(d).is_some()).map(|(k, _)| (k as u32, 1)).collect();
    w.registry.object_layers[rocks as usize - 1].objects = first;
    w.dims[0].forest = Arc::new(Forest::new(standing));
    w
}

#[test]
fn rocks_on_the_land() {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (Some(file), Some(dir)) = (var("MASSIF_ROCKS"), var("MASSIF_ROCKS_DIR")) else { return };
    let all: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let env = |k: &str| std::env::var(k).ok();
    let only = env("MASSIF_ROCKS_ONLY");
    std::fs::create_dir_all(&dir).unwrap();
    let cat = catalogue();
    let release = map_source::target_for(Some(cat.version.as_str()));
    let (device, queue) = device().expect("a graphics card");
    let materials = Arc::new(Materials::new(Some(cat), device.limits().max_texture_array_layers as usize));
    for v in all["scenes"].as_array().unwrap() {
        let name = v["name"].as_str().unwrap();
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let t = Instant::now();
        eprintln!("{name}");
        let w = land(v);
        let sea = w.meta.sea_level as f64;
        let mut r = Renderer::new(&device, &queue, Extent::of_map(&w, 0, &release).unwrap());
        r.sea_level = sea;
        let tiles = map_source::tiles_by_distance(&w, 0, 0.0, 0.0);
        let mut builder = MapBuilder::start(w.clone(), 0, release.clone(), materials.clone(), tiles);
        let built = builder.wait_all();
        assert!(builder.error().is_none(), "{:?}", builder.error());
        r.sync_materials(&materials);
        built.into_iter().for_each(|b| assert!(r.put(b.chunks)));
        r.flush();
        let get = |k: &str, e: &str, or: f64| env(e).and_then(|v| v.parse().ok()).unwrap_or_else(|| num(v, k, num(&all, k, or))) as u32;
        let (width, samples) = (get("width", "MASSIF_ROCKS_WIDTH", 800.0), get("samples", "MASSIF_ROCKS_SAMPLES", 48.0));
        r.resize(width, width * 9 / 16);
        let mut light = Light { haze: num(v, "haze", 1.4) as f32, exposure: num(v, "exposure", 1.5) as f32, cloud_cover: num(v, "clouds", 0.25) as f32, cloud_height: sea as f32 + 1100.0, ..Light::default() };
        light.set_time(num(v, "hour", 15.0) as f32, 172.0, 38.0, 0.0);
        if let Some(s) = v.get("sun").and_then(Value::as_array) {
            (light.sun_azimuth, light.sun_elevation) = ((s[0].as_f64().unwrap() as f32).to_radians(), (s[1].as_f64().unwrap() as f32).to_radians());
        }
        if let [r, g, b] = *list(v, "tint").iter().map(|n| n.as_f64().unwrap() as f32).collect::<Vec<_>>() {
            light.sun_tint = [r, g, b];
        }
        weather(v, &mut light);
        for e in list(v, "views") {
            let (x, z) = (num(e, "x", 0.0), num(e, "z", 0.0));
            let foot = top(&w, x as i32, z as i32);
            let to = [x, foot + num(e, "up", 4.0), z];
            let mut camera = Camera::orbit(to, num(e, "yaw", 0.0) as f32, num(e, "pitch", -0.1) as f32, num(e, "distance", 40.0), (num(e, "fov", 45.0) as f32).to_radians());
            camera.eye[1] = camera.eye[1].max(top(&w, camera.eye[0] as i32, camera.eye[2] as i32) + 1.7);
            r.restart();
            while r.samples < samples {
                queue.submit([r.render(&camera, &light, false).unwrap()]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            let mut s = r.read_samples().unwrap();
            oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
            // (With the rain that falls before it.)
            let rgb: Vec<u8> = s.image().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            let file = format!("{name}{}.png", e["name"].as_str().map_or(String::new(), |n| format!("-{n}")));
            image::save_buffer(dir.join(file), &rgb, s.width, s.height, image::ColorType::Rgb8).unwrap();
        }
        eprintln!("  {:.0} s", t.elapsed().as_secs_f32());
    }
}

/// The game's textures, with an instance's mods, blocks and textures when one
/// is named.
fn catalogue() -> Arc<massif_assets::Catalogue> {
    Arc::new(match std::env::var_os("MASSIF_CONQUEST_INSTANCE").map(PathBuf::from) {
        Some(at) => {
            let instance = massif_assets::instance::Instance::read(&at).expect("an instance");
            let jar = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()).expect("its game's jar");
            massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap()
        }
        None => massif_assets::load_newest().unwrap().expect("the game's textures"),
    })
}

/// The rain, the mist and the lens a scene asks for.
fn weather(v: &Value, light: &mut Light) {
    for (k, field) in [
        ("rain", &mut light.rain),
        ("wind", &mut light.rain_wind),
        ("from", &mut light.rain_from),
        ("wet", &mut light.wetness),
        ("puddles", &mut light.puddles),
        ("t", &mut light.time),
        ("fog", &mut light.fog),
        ("fog_height", &mut light.fog_height),
        ("fog_falloff", &mut light.fog_falloff),
        ("sky", &mut light.sky_strength),
        ("sun_strength", &mut light.sun_strength),
        ("waves", &mut light.waves),
        ("aperture", &mut light.aperture),
        ("focus", &mut light.focus),
    ] {
        *field = num(v, k, *field as f64) as f32;
    }
}

#[test]
fn rocks_in_a_laid_scene() {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (Some(file), Some(dir)) = (var("MASSIF_ROCK_SCENE"), var("MASSIF_ROCKS_DIR")) else { return };
    let v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let (device, queue) = device().expect("a graphics card");
    let cat = catalogue();
    let materials = Materials::new(Some(cat.clone()), device.limits().max_texture_array_layers as usize);
    let mut ids: BTreeMap<String, u16> = BTreeMap::new();
    let mut id = |state: &str| {
        *ids.entry(state.to_owned()).or_insert_with(|| {
            let (name, rest) = state.split_once('[').unwrap_or((state, ""));
            assert!(cat.block(name).is_some(), "{state}: not a block");
            materials.id(name, &rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect::<Vec<_>>())
        })
    };
    let mut blocks: BTreeMap<[i32; 3], u16> = BTreeMap::new();
    let laid = std::fs::read_to_string(file.with_file_name(v["blocks"].as_str().unwrap())).unwrap();
    for line in laid.lines() {
        let w: Vec<&str> = line.splitn(4, ' ').collect();
        blocks.insert([0, 1, 2].map(|k| w[k].parse().unwrap()), id(w[3]));
    }
    for r in list(&v, "rocks") {
        let def = with(RockRecipe::default(), &r["recipe"]).make("rock");
        let at = ["x", "y", "z"].map(|k| num(r, k, 0.0) as i32);
        let states: Vec<u16> = def.palette.iter().enumerate().map(|(k, s)| if k == 0 { 0 } else { id(s) }).collect();
        eprintln!("  {:?} {at:?}, {} blocks", def.size, def.count());
        for (y, z, x) in (0..def.size[1] as usize).flat_map(|y| (0..def.size[2] as usize).flat_map(move |z| (0..def.size[0] as usize).map(move |x| (y, z, x)))) {
            let k = def.at(x, y, z);
            if k != 0 {
                blocks.insert([at[0] + x as i32 - def.anchor[0] as i32, at[1] + y as i32 - def.anchor[1] as i32, at[2] + z as i32 - def.anchor[2] as i32], states[k as usize]);
            }
        }
    }
    let hi = blocks.keys().fold([0; 3], |h, b| [0, 1, 2].map(|k| h[k].max(b[k])));
    let [cw, sections, cd] = hi.map(|v| v as usize / 16 + 1);
    let mut chunks: Vec<Vec<Box<[u16; VOLUME]>>> = (0..cw * cd).map(|_| (0..sections).map(|_| Box::new([massif_render::materials::AIR; VOLUME])).collect()).collect();
    for (p, id) in blocks.iter().filter(|(p, _)| p.iter().all(|&v| v >= 0)) {
        let [x, y, z] = p.map(|v| v as usize);
        chunks[z / 16 * cw + x / 16][y / 16][((y % 16) * 16 + z % 16) * 16 + x % 16] = *id;
    }
    let mut patch = Patch::new(0, 0, cw, cd, sections);
    for (k, secs) in chunks.into_iter().enumerate() {
        patch.put(Chunk { x: (k % cw) as i32, z: (k / cw) as i32, sections: secs.into_iter().map(massif_render::chunk::Section::Mixed).collect() });
    }
    patch.spread_models(&materials);
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: cw as u32, depth: cd as u32, min_y: 0, sections: sections as u32 });
    r.sea_level = -20.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let get = |k: &str, e: &str, or: f64| std::env::var(e).ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| num(&v, k, or)) as u32;
    let (width, samples) = (get("width", "MASSIF_ROCKS_WIDTH", 800.0), get("samples", "MASSIF_ROCKS_SAMPLES", 48.0));
    r.resize(width, width * 9 / 16);
    let mut light = Light { sea: false, haze: num(&v, "haze", 1.0) as f32, exposure: num(&v, "exposure", 1.5) as f32, cloud_cover: num(&v, "clouds", 0.25) as f32, cloud_height: 1100.0, ..Light::default() };
    weather(&v, &mut light);
    let three = |v: &Value| [0, 1, 2].map(|k| v[k].as_f64().unwrap());
    (light.sun_azimuth, light.sun_elevation) = ((num(&v, "azimuth", 200.0) as f32).to_radians(), (num(&v, "elevation", 20.0) as f32).to_radians());
    if v.get("tint").is_some() {
        light.sun_tint = three(&v["tint"]).map(|v| v as f32);
    }
    std::fs::create_dir_all(&dir).unwrap();
    let only = std::env::var("MASSIF_ROCKS_ONLY").ok();
    for e in list(&v, "views") {
        let name = e["name"].as_str().unwrap();
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let (eye, to) = (three(&e["eye"]), three(&e["to"]));
        let d = [0, 1, 2].map(|k| to[k] - eye[k]);
        let camera = Camera { eye, yaw: d[0].atan2(-d[2]) as f32, pitch: d[1].atan2(d[0].hypot(d[2])) as f32, fov_y: (num(e, "fov", 50.0) as f32).to_radians() };
        r.restart();
        while r.samples < samples {
            queue.submit([r.render(&camera, &light, false).unwrap()]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        let mut s = r.read_samples().unwrap();
        oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
        let rgb: Vec<u8> = s.image().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        image::save_buffer(dir.join(format!("{name}.png")), &rgb, s.width, s.height, image::ColorType::Rgb8).unwrap();
        eprintln!("{name}");
    }
}
