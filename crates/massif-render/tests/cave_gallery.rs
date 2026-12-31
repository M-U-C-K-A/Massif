//! Caves the app's own cave layers carve, dressed as Dress a cave does it,
//! path-traced from inside with the game's textures. MASSIF_CAVES: the
//! scenes, a JSON file; MASSIF_CAVES_DIR: where the pictures go;
//! MASSIF_CAVES_ONLY: some scenes (commas between); MASSIF_CAVES_SAVE: the
//! maps are saved there, and no picture is made. Nothing runs without the
//! first two.

use massif_core::caves::{CaveDef, CaveLayers};
use massif_core::generate::{GenParams, generate};
use massif_core::history::History;
use massif_core::rock::dress::here::{Spot, dress_here, plan};
use massif_core::rock::dress::{Dressing, Inside, Look, faults};
use massif_core::{World, ops};
use massif_render::{Camera, Extent, Light, MapBuilder, Materials, Renderer, map_source, oidn};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

type P = [i32; 3];
type F = [f32; 3];

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// `base` with what `v` says otherwise.
fn with<T: Serialize + DeserializeOwned>(base: T, v: &Value) -> T {
    fn lay(on: &mut Value, v: &Value) {
        match (on, v) {
            (Value::Object(on), Value::Object(v)) => v.iter().for_each(|(k, v)| lay(on.entry(k.clone()).or_insert(Value::Null), v)),
            (_, Value::Null) => {}
            (on, v) => *on = v.clone(),
        }
    }
    let mut j = serde_json::to_value(base).unwrap();
    lay(&mut j, v);
    serde_json::from_value(j).unwrap()
}

fn block(p: F) -> P {
    p.map(|v| v.floor() as i32)
}

fn add(p: F, d: F, t: f32) -> F {
    [0, 1, 2].map(|k| p[k] + d[k] * t)
}

/// The tallest, widest halls of a map, the best first, 40 blocks apart.
fn halls(w: &World) -> Vec<P> {
    let mut tall: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    for t in w.dims[0].ground().positions() {
        let (x, z) = t.origin();
        for (c, (h, y)) in plan(&w.dims[0], t).into_iter().enumerate().filter(|(c, _)| c % 4 == 0 && c / 128 % 4 == 0) {
            tall.insert((x + (c % 128) as i32, z + (c / 128) as i32), (h as i32, y as i32));
        }
    }
    let edge = tall.keys().map(|k| k.0).max().unwrap() - 56;
    let mut all: Vec<(i32, P)> = tall
        .iter()
        .filter(|(k, v)| v.0 > 4 && k.0.abs() < edge && k.1.abs() < edge)
        .map(|(&(x, z), &(_, y))| ((-5..=5).flat_map(|i| (-5..=5).map(move |j| (x + i * 4, z + j * 4))).filter_map(|q| tall.get(&q)).filter(|v| (v.1 - y).abs() < 24).map(|v| v.0.min(50)).sum(), [x, y, z]))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    let mut out: Vec<P> = Vec::new();
    for (_, p) in all {
        if out.iter().all(|q| (p[0] - q[0]).pow(2) + (p[2] - q[2]).pow(2) > 1600) {
            out.push(p);
        }
    }
    out
}

/// The air over the floor the sun `s` comes down to.
fn sunny(w: &World, inside: &Inside, s: F) -> Vec<P> {
    let ground = w.dims[0].ground();
    let top = |x: i32, z: i32| ground.view(massif_core::TilePos::containing(x, z)).map_or(-999.0, |t| t.top.get(massif_core::coords::local_index(x, z)));
    let lit = |p: P| {
        let from = p.map(|v| v as f32 + 0.5);
        let most = if s[1] > 0.05 { 260.0 / s[1] } else { return false };
        (1..(most * 2.0) as i32).map(|k| block(add(from, s, k as f32 * 0.5))).find_map(|q| if !inside.open(q) { Some(false) } else if q[1] as f32 > top(q[0], q[2]) + 6.0 { Some(true) } else { None }).unwrap_or(false)
    };
    inside.air().into_iter().filter(|&p| !inside.free([p[0], p[1] - 1, p[2]]) && (p[1] as f32) < top(p[0], p[2]) - 8.0 && p[0].abs().max(p[2].abs()) < 200 && lit(p)).collect()
}

/// The middle of the thickest of `points`: that with the most within 7 blocks.
fn thick(points: &[P]) -> Option<P> {
    let mut near: HashMap<P, i32> = HashMap::new();
    points.iter().for_each(|p| *near.entry(p.map(|v| v.div_euclid(7))).or_default() += 1);
    let best = *near.iter().max_by_key(|e| (*e.1, *e.0)).unwrap().0;
    points.iter().copied().filter(|p| p.map(|v| v.div_euclid(7)) == best).min_by_key(|p| (0..3).map(|k| (p[k] - best[k] * 7 - 3).pow(2)).sum::<i32>())
}

/// What a scene is of, in the cave: where one looks.
fn target(what: &str, w: &World, inside: &Inside, at: P, sun: F) -> Option<P> {
    let mut set: HashMap<P, &str> = HashMap::new();
    for s in w.dims[0].structures.iter().filter(|s| s.dresses()) {
        for sec in &s.sections {
            set.extend(sec.blocks.iter().map(|&(i, k)| (sec.block(i), s.palette[k as usize].as_str())));
        }
    }
    let air = inside.air();
    match what {
        "sun" => thick(&sunny(w, inside, sun)),
        "lake" => {
            let water: Vec<P> = air.iter().map(|p| [p[0], p[1] - 1, p[2]]).filter(|p| inside.open(*p) && !inside.free(*p) && set.get(p).is_none_or(|s| s.starts_with("minecraft:water[level=0"))).collect();
            let mut levels: HashMap<i32, usize> = HashMap::new();
            water.iter().for_each(|p| *levels.entry(p[1]).or_default() += 1);
            let (level, wide) = levels.into_iter().max_by_key(|l| (l.1, l.0))?;
            eprintln!("  water at {level}: {wide} blocks of it");
            thick(&water.into_iter().filter(|p| p[1] == level).collect::<Vec<_>>())
        }
        // (The middle of its terraces, or where the most of it falls.)
        "terraces" | "rim" => {
            let still: Vec<P> = set.iter().filter(|e| e.1.ends_with("[level=0]") && inside.cave([e.0[0], e.0[1] + 1, e.0[2]])).map(|e| *e.0).collect();
            let falls: Vec<P> = set.iter().filter(|e| e.1.ends_with("[level=8]")).map(|e| *e.0).collect();
            let of = if what == "rim" { falls } else { still };
            let n = of.len().max(1) as i32;
            let mid = [0, 1, 2].map(|k| of.iter().map(|p| p[k]).sum::<i32>() / n);
            of.into_iter().min_by_key(|p| ((0..3).map(|k| (p[k] - mid[k]).pow(2)).sum::<i32>(), *p))
        }
        // (Lava is neither rock nor the cave's air.)
        "lava" => {
            let there: HashSet<P> = air.iter().copied().collect();
            let top: Vec<P> = air.iter().map(|p| [p[0], p[1] - 1, p[2]]).filter(|p| inside.free(*p) && !there.contains(p)).collect();
            eprintln!("  lava: {} blocks of it", top.len());
            thick(&top)
        }
        "fall" => {
            let falls = |p: &P| set.get(p).is_some_and(|s| s.starts_with("minecraft:water") && !s.contains("level=0"));
            let long = |p: P| (0..64).take_while(|&k| falls(&[p[0], p[1] + k, p[2]])).count() as i32;
            let foot = set.keys().copied().filter(|p| falls(p) && !falls(&[p[0], p[1] - 1, p[2]])).max_by_key(|p| (long(*p), *p))?;
            eprintln!("  a fall {} high", long(foot));
            Some([foot[0], foot[1] + long(foot) / 5, foot[2]])
        }
        _ => Some(at),
    }
}

/// The best places to see `to` from: `n` of them, none like another.
fn eyes(v: &Value, inside: &Inside, at: P, to: Option<P>, n: usize) -> Vec<(F, F)> {
    let pair = |k: &str, or: (f32, f32)| v.get(k).and_then(Value::as_array).map_or(or, |a| (a[0].as_f64().unwrap() as f32, a[1].as_f64().unwrap() as f32));
    let ((near, far), (under, over)) = (pair("near", (14.0, 40.0)), pair("above", (-4.0, 16.0)));
    let stand = v.get("stand").map(|_| pair("stand", (1.0, 5.0)));
    let ray = |e: F, d: F, most: f32| (1..(most * 2.0) as i32).take_while(|&s| inside.free(block(add(e, d, s as f32 * 0.5)))).count() as f32 * 0.5;
    let sees = |e: F, d: F, most: f32| (1..(most * 2.0) as i32).take_while(|&s| inside.open(block(add(e, d, s as f32 * 0.5)))).count() as f32 * 0.5;
    let tight = v["what"] == "gallery";
    let mut all: Vec<(f32, F, F)> = Vec::new();
    // (Where the cave is dressed, and all it shows.)
    let within = v["dress"].get("reach").and_then(Value::as_f64).unwrap_or(90.0) as i32 - if tight { 40 } else { 15 };
    for p in inside.air().into_iter().filter(|p| p.iter().all(|v| v % 2 == 0) && (0..3).map(|k| (p[k] - at[k]).pow(2)).sum::<i32>() < within * within && p[0].abs().max(p[2].abs()) < 220) {
        // (So high over what is underfoot.)
        if let Some((a, b)) = stand && !(a..=b).contains(&((1..40).take_while(|k| inside.free([p[0], p[1] - k, p[2]])).count() as f32)) {
            continue;
        }
        let e = p.map(|v| v as f32 + 0.5);
        let ways: Vec<F> = match to {
            Some(t) if !tight => {
                let d = [0, 1, 2].map(|k| t[k] as f32 + 0.5 - e[k]);
                let long = d.iter().map(|v| v * v).sum::<f32>().sqrt();
                if long < near || long > far || -d[1] < under || -d[1] > over || sees(e, d.map(|v| v / long), long) < long - 3.0 {
                    continue;
                }
                // (Near level.)
                let d = d.map(|v| v / long);
                let y = if stand.is_some() { d[1].clamp(-0.14, 0.06) } else { d[1] };
                let flat = d[0].hypot(d[2]).max(0.01);
                vec![[d[0] / flat, y, d[2] / flat]]
            }
            _ => (0..16).map(|t| { let a = t as f32 * std::f32::consts::TAU / 16.0; [a.sin(), 0.0, -a.cos()] }).collect(),
        };
        for d in ways {
            let flat = d[0].hypot(d[2]).max(0.01);
            let side = [-d[2] / flat, 0.0, d[0] / flat];
            let up = [side[1] * d[2] - side[2] * d[1], side[2] * d[0] - side[0] * d[2], side[0] * d[1] - side[1] * d[0]];
            let up = if up[1] < 0.0 { up.map(|v| -v) } else { up };
            let toward = |a: f32, b: f32| { let q = add(add(d, side, a), up, b); let l = q.iter().map(|v| v * v).sum::<f32>().sqrt(); q.map(|v| v / l) };
            let around: Vec<f32> = [(-0.9, 0.0), (0.9, 0.0), (0.0, 0.5), (0.0, -0.5), (0.6, 0.35), (-0.6, 0.35), (0.6, -0.35), (-0.6, -0.35), (0.3, 0.0), (-0.3, 0.0), (0.3, -0.25), (-0.3, -0.25)].iter().map(|&(a, b)| ray(e, toward(a, b), 24.0)).collect();
            let least = around.iter().copied().fold(24.0, f32::min);
            let cost = if tight {
                let (l, r) = (ray(e, side, 14.0), ray(e, side.map(|v| -v), 14.0));
                let on = sees(e, d, 60.0);
                if least < 1.5 || on < 18.0 { continue }
                on.min(45.0) - 3.0 * (l + r - 7.0).abs() - 2.0 * (l - r).abs()
            } else {
                if least < 2.5 { continue }
                around.iter().sum::<f32>() / 12.0 + 2.5 * least.min(6.0) + if to.is_none() { sees(e, d, 60.0) * 0.6 } else { 0.0 }
            };
            all.push((cost, e, d));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<(F, F)> = Vec::new();
    for (_, e, d) in all {
        let apart = |o: &(F, F)| (0..3).map(|k| (e[k] - o.0[k]).powi(2)).sum::<f32>() > 144.0 || (0..3).map(|k| d[k] * o.1[k]).sum::<f32>() < 0.5;
        if kept.len() < n && kept.iter().all(apart) {
            kept.push((e, d));
        }
    }
    kept
}

#[test]
fn caves_seen_from_inside() {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (Some(file), Some(dir)) = (var("MASSIF_CAVES"), var("MASSIF_CAVES_DIR")) else { return };
    // (A folder of shaders to try, in the place of those built in.)
    if let Some(shaders) = var("MASSIF_SHADERS") {
        massif_render::shaders::read_from(shaders);
    }
    let all: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let only: Option<HashSet<String>> = std::env::var("MASSIF_CAVES_ONLY").ok().map(|s| s.split(',').map(str::to_owned).collect());
    std::fs::create_dir_all(&dir).unwrap();
    let cat = Arc::new(massif_assets::load_newest().unwrap().expect("the game's textures"));
    let release = map_source::target_for(Some(cat.version.as_str()));
    let (device, queue) = device().expect("a graphics card");
    let materials = Arc::new(Materials::new(Some(cat), device.limits().max_texture_array_layers as usize));
    for v in all["scenes"].as_array().unwrap() {
        let name = v["name"].as_str().unwrap();
        if only.as_ref().is_some_and(|o| !o.contains(name)) {
            continue;
        }
        let t = Instant::now();
        let num = |k: &str, or: f32| v.get(k).or_else(|| all.get(k)).and_then(Value::as_f64).map_or(or, |v| v as f32);
        // The map, and a layer of caves all over it.
        let params = with(GenParams { tiles_x: 4, tiles_z: 4, ..GenParams::default() }, &v["land"]);
        let mut w = generate(&params);
        let (lo, hi) = (w.dims[0].min_y, w.dims[0].max_y);
        let def = with(CaveDef::vanilla("Caves", params.seed as u32, lo, hi, params.sea_level), &v["caves"]);
        let biome = v["biome"].as_str().map(|b| w.registry.biome_by_id(b).unwrap().0);
        let mut h = History::default();
        h.begin("Caves", 0);
        {
            let mut e = h.edit(&mut w, 0);
            e.set_caves(CaveLayers::new(vec![def]));
            ops::fill_caves(&mut e, 1);
            if let Some(b) = biome {
                ops::paint_cave_biome_box(&mut e, [-256, lo, -256], [256, hi, 256], b);
            }
        }
        h.commit();
        let sun = v.get("sun").and_then(Value::as_array).map_or([140.0, 60.0], |a| [a[0].as_f64().unwrap() as f32, a[1].as_f64().unwrap() as f32]);
        let mut light = Light { haze: 1.6, exposure: 3.0, emission: num("emission", 1.6), waves: 0.05, clamp: 10.0, cave_air: true, sea: false, bounces: num("bounces", 6.0) as u32, fog: num("fog", 0.0), fog_falloff: num("fog_falloff", 60.0), fog_g: num("fog_g", 0.5), ..Light::default() };
        // As the Render opens: its own light, exposure and contrast.
        let as_opened = v["defaults"].as_bool().unwrap_or(false);
        if as_opened {
            light = Light { sea: false, ..Light::default() };
        }
        (light.sun_azimuth, light.sun_elevation) = (sun[0].to_radians(), sun[1].to_radians());
        light.sun_strength *= num("sun_strength", 1.0);
        let toward = light.sun_direction();
        let toward = [toward.x, toward.y, toward.z];
        let what = v["what"].as_str().unwrap_or("hall");
        // The cave: given, or the `rank`th hall, by its sun when it is of it.
        let reach = num("reach", 90.0) as i32;
        let at = match v.get("at").and_then(Value::as_array) {
            Some(a) => [0, 1, 2].map(|k| a[k].as_i64().unwrap() as i32),
            None => {
                let mut found = halls(&w);
                if what == "sun" {
                    found.truncate(60);
                    let lit = |p: &P| Inside::here(&w.dims[0], Spot { at: *p, reach: 60 }).map_or(0, |i| sunny(&w, &i, toward).len());
                    let mut by: Vec<(usize, P)> = found.iter().map(|p| (lit(p), *p)).collect();
                    by.sort_by(|a, b| b.cmp(a));
                    eprintln!("{name}: in the sun {:?}", &by[..by.len().min(6)]);
                    found = by.into_iter().map(|b| b.1).collect();
                }
                found[num("rank", 0.0) as usize]
            }
        };
        if let Some(d) = v.get("dress") {
            let get = |k: &str, or: f64| d.get(k).and_then(Value::as_f64).unwrap_or(or);
            let look = Look::named(d["look"].as_str().unwrap()).unwrap();
            let water = d["water"].as_str().unwrap_or("pools");
            // (As the panel's settings make it, see cave_dress.rs.)
            let how = Dressing { density: get("plants", 100.0) as f32 / 100.0, water: if water == "none" { 0.0 } else { 0.5 }, lake: water == "lake", stepped: water == "terraces", light: get("glow", 100.0) as f32 / 100.0, ..Dressing::new(get("seed", 1.0) as u64, look) };
            let go = std::sync::atomic::AtomicBool::new(false);
            let made = dress_here(&w.dims[0], Spot { at, reach: get("reach", 90.0) as i32 }, |_, _| true, &how, None, &go).expect("a cave to dress");
            let mut s = made.structure;
            let bad = faults(&w.dims[0], &s);
            eprintln!("{name}: {} blocks of cave, {} set, {} basins, {} faults", made.size, s.block_count(), made.did.basins, bad.len());
            assert!(bad.is_empty(), "{:?}", &bad[..bad.len().min(5)]);
            s.id = w.dims[0].next_structure_id();
            w.dims[0].structures.push(Arc::new(s));
        }
        if let Some(to) = var("MASSIF_CAVES_SAVE") {
            massif_format::save(&w.snapshot(), &to.join(format!("{name}.massif"))).unwrap();
            continue;
        }
        light.fog_height = at[1] as f32 + num("fog_height", 20.0);
        let inside = Inside::here(&w.dims[0], Spot { at, reach }).unwrap();
        let to = target(what, &w, &inside, at, toward);
        eprintln!("{name}: seed {}, cave at {at:?}, {what} at {to:?}, {:.0} s", params.seed, t.elapsed().as_secs_f32());
        let three = |v: &Value| [0, 1, 2].map(|k| v[k].as_f64().unwrap() as f32);
        let views: Vec<(String, F, F)> = match v.get("views").and_then(Value::as_array) {
            Some(a) => a.iter().map(|o| { let (e, t) = (three(&o["eye"]), three(&o["to"])); (o["name"].as_str().unwrap().to_owned(), e, [0, 1, 2].map(|k| t[k] - e[k])) }).collect(),
            None => {
                let look = if what == "hall" { None } else { to };
                if look.is_none() && what != "hall" && what != "gallery" {
                    eprintln!("{name}: none here");
                    continue;
                }
                eyes(v, &inside, at, look, num("views_n", 4.0) as usize).into_iter().enumerate().map(|(n, (e, d))| (format!("{name}-{n}"), e, d)).collect()
            }
        };
        if views.is_empty() {
            continue;
        }
        let mut r = Renderer::new(&device, &queue, Extent::of_map(&w, 0, &release).unwrap());
        r.sea_level = w.meta.sea_level as f64;
        let tiles: Vec<_> = map_source::tiles_by_distance(&w, 0, at[0] as f64, at[2] as f64).into_iter().take(num("tiles", 6.0) as usize).collect();
        let mut builder = MapBuilder::start(w.clone(), 0, release.clone(), materials.clone(), tiles);
        let built = builder.wait_all();
        assert!(builder.error().is_none(), "{:?}", builder.error());
        r.sync_materials(&materials);
        built.into_iter().for_each(|b| assert!(r.put(b.chunks)));
        r.flush();
        let (width, samples) = (num("width", 640.0) as u32, num("samples", 48.0) as u32);
        for (file, eye, d) in views {
            r.resize(width, width * 9 / 16);
            let camera = Camera { eye: eye.map(|v| v as f64), yaw: d[0].atan2(-d[2]), pitch: d[1].atan2(d[0].hypot(d[2])), fov_y: num("fov", 68.0).to_radians() };
            r.restart();
            while r.samples < samples {
                queue.submit([r.render(&camera, &light, false).unwrap()]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            let mut s = r.read_samples().unwrap();
            oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
            s.tone.look = num("contrast", 0.0) as u32;
            // The white balance of the shot: `wb` of the way to its lights'
            // mean colour made white, by what they do to the blocks' own.
            let wb = num("wb", 0.0);
            if wb > 0.0 {
                let mut lit: [Vec<f32>; 3] = Default::default();
                for (c, a) in s.color.chunks(3).zip(s.albedo.chunks(s.albedo.len() / (s.width * s.height) as usize)).step_by(7).filter(|(_, a)| a[0].min(a[1]).min(a[2]) > 0.02 && a[0].max(a[1]).max(a[2]) < 0.98) {
                    (0..3).for_each(|k| lit[k].push(c[k] / a[k]));
                }
                let mean = lit.map(|mut l| { l.sort_by(f32::total_cmp); l[l.len() / 2] });
                let gain = mean.map(|m| (mean[1] / m.max(1e-6)).powf(wb));
                eprintln!("  light {mean:?}, balanced by {gain:?}");
                s.color.chunks_mut(3).for_each(|c| (0..3).for_each(|k| c[k] *= gain[k]));
            }
            // Exposed for its middle greys, as an eye used to the dark.
            let mean = |e: f32| { let mut t = s.tone; t.exposure = e; let m = t.map(&s.color); (m.chunks(4).map(|p| p[0] as u64 + p[1] as u64 * 2 + p[2] as u64).sum::<u64>() / (m.len() as u64 / 4 * 4), m) };
            let (mut a, mut b) = (0.3f32, 60.0f32);
            for _ in 0..12 {
                let m = (a * b).sqrt();
                if (mean(m).0 as f32) < num("bright", 84.0) { a = m } else { b = m }
            }
            if let Some(e) = v.get("exposure").and_then(Value::as_f64).map(|e| e as f32).or(as_opened.then_some(1.0)) {
                a = e;
            }
            let rgb: Vec<u8> = mean(a).1.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            image::save_buffer(dir.join(format!("{file}.png")), &rgb, s.width, s.height, image::ColorType::Rgb8).unwrap();
            let ahead = add(eye, d, 10.0 / d.iter().map(|v| v * v).sum::<f32>().sqrt());
            eprintln!("{file}: {{\"eye\": {eye:?}, \"to\": {ahead:?}}}, exposure {a:.1}, {:.0} s", t.elapsed().as_secs_f32());
        }
    }
}
