//! The facades of `massif_core::facade`, path-traced with Conquest
//! Reforged's own textures, to judge them beside a builder's street
//! (MASSIF_FACADES=<dir>: the images; the mod's instance found here, or at
//! MASSIF_CONQUEST_INSTANCE; nothing runs without both). Every state laid is
//! checked against the mod's own list.
//!
//! MASSIF_FACADE_PIECES=<file>: rather the states written in that file, a
//! line each, in rows of twelve, to see how the mod's pieces are turned.
//! MASSIF_FACADE_SCENE=<file>: rather the scene written there by
//! `facade::Scene::write`, to draw a change of the rules without building
//! the renderer again.

#[path = "../../massif-core/src/facade/mod.rs"]
#[allow(dead_code, unused_imports)]
mod facade;

use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, Materials, Renderer};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// A camera at `eye` looking at `to`.
fn look(eye: [f64; 3], to: [f64; 3], fov: f32) -> Camera {
    let (dx, dy, dz) = (to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]);
    let flat = dx.hypot(dz);
    Camera { eye, yaw: (dx / flat).atan2(-dz / flat) as f32, pitch: (dy / flat).atan() as f32, fov_y: fov.to_radians() }
}

#[test]
fn facades_in_the_mods_blocks() {
    let Some(dir) = std::env::var_os("MASSIF_FACADES").map(PathBuf::from) else { return };
    let instance = match std::env::var_os("MASSIF_CONQUEST_INSTANCE") {
        Some(dir) => massif_assets::instance::Instance::read(std::path::Path::new(&dir)),
        None => massif_assets::instance::find_with_mod("conquest"),
    };
    let Some(instance) = instance else {
        eprintln!("no Conquest Reforged instance here: skipping");
        return;
    };
    let Some(jar) = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()) else { return };
    let Some((device, queue)) = device() else { return };
    let started = std::time::Instant::now();
    let cat = Arc::new(massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap());
    eprintln!("read in {:.1} s", started.elapsed().as_secs_f64());
    let materials = Materials::new(Some(cat.clone()), device.limits().max_texture_array_layers as usize);
    materials.set_blades(std::env::var("MASSIF_FACADE_BLADES").map_or(true, |v| v != "0"));

    if let Some(map) = std::env::var_os("MASSIF_FACADE_MAP") {
        let (r, shots) = of_map(&device, &queue, &cat, materials, std::path::Path::new(&map));
        return draw(&device, &queue, r, shots, &dir);
    }
    let mut blocks: BTreeMap<[i32; 3], String> = BTreeMap::new();
    let mut shots: Vec<(String, Camera)> = Vec::new();
    if let Some(file) = std::env::var_os("MASSIF_FACADE_PIECES") {
        let text = std::fs::read_to_string(file).unwrap();
        for (k, s) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let (c, r) = (k as i32 % 12, k as i32 / 12);
            blocks.insert([4 + c * 2, 2 + r * 2, 20], s.trim().to_owned());
        }
        for x in 0..32 {
            for z in 0..48 {
                blocks.insert([x, 0, z], "minecraft:smooth_stone".into());
            }
        }
        shots.push(("pieces".into(), look([17.0, 9.0, 36.0], [15.0, 7.0, 20.0], 50.0)));
    } else {
        let scene = match std::env::var_os("MASSIF_FACADE_SCENE") {
            Some(file) => facade::Scene::read(&std::fs::read_to_string(file).unwrap()),
            None => facade::corner_house(std::env::var("MASSIF_FACADE_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1)),
        };
        blocks = scene.blocks;
        for (name, eye, to, fov) in scene.views {
            shots.push((name, look(eye, to, fov)));
        }
    }

    let mut wrong: BTreeMap<String, String> = BTreeMap::new();
    let mut ids: BTreeMap<String, u16> = BTreeMap::new();
    for s in blocks.values() {
        if ids.contains_key(s) {
            continue;
        }
        let (name, props) = match s.split_once('[') {
            Some((n, rest)) => (n, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
            None => (s.as_str(), Vec::new()),
        };
        if cat.block(name).is_none() {
            wrong.insert(s.clone(), "not a block".into());
        } else if let Err(e) = cat.check_state(s) {
            wrong.insert(s.clone(), format!("{e:?}"));
        }
        ids.insert(s.clone(), materials.id(name, &props));
    }
    for (s, e) in &wrong {
        eprintln!("WRONG {s}: {e}");
    }

    let hi = blocks.keys().fold([0; 3], |h, p| [h[0].max(p[0]), h[1].max(p[1]), h[2].max(p[2])]);
    assert!(blocks.keys().all(|p| p.iter().all(|&v| v >= 0)), "inside the scene");
    let (cw, cd, sections) = (hi[0] as usize / 16 + 1, hi[2] as usize / 16 + 1, hi[1] as usize / 16 + 1);
    let mut chunks: Vec<Vec<Box<[u16; VOLUME]>>> = (0..cw * cd).map(|_| (0..sections).map(|_| Box::new([massif_render::materials::AIR; VOLUME])).collect()).collect();
    for (&[x, y, z], s) in &blocks {
        let (x, y, z) = (x as usize, y as usize, z as usize);
        chunks[z / 16 * cw + x / 16][y / 16][((y % 16) * 16 + z % 16) * 16 + x % 16] = ids[s];
    }
    let mut patch = Patch::new(0, 0, cw, cd, sections);
    for (k, secs) in chunks.into_iter().enumerate() {
        let mut c = Chunk { x: (k % cw) as i32, z: (k / cw) as i32, sections: secs.into_iter().map(Section::Mixed).collect() };
        materials.grow_blades(&mut c);
        patch.put(c);
    }
    patch.spread_models(&materials);
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: cw as u32, depth: cd as u32, min_y: 0, sections: sections as u32 });
    r.sea_level = -20.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    draw(&device, &queue, r, shots, &dir);
    assert!(wrong.is_empty(), "{} states the mod does not have", wrong.len());
}

/// A saved map (`MASSIF_FACADE_MAP`) as the export has it, and the views
/// asked of it (`MASSIF_FACADE_SHOTS`, `name=x,h,z,x,h,z,fov;…`, from one
/// place to another, each so high over its ground).
fn of_map(device: &wgpu::Device, queue: &wgpu::Queue, cat: &massif_assets::Catalogue, materials: Materials, map: &std::path::Path) -> (Renderer, Vec<(String, Camera)>) {
    use massif_render::map_source::{self, Extent, MapBuilder};
    let world = massif_format::load(map).unwrap();
    let asked: Vec<(String, Vec<f64>)> = std::env::var("MASSIF_FACADE_SHOTS").unwrap_or_default().split(';').filter_map(|s| s.split_once('=')).map(|(n, v)| (n.trim().to_owned(), v.split(',').map(|v| v.trim().parse().unwrap()).collect())).collect();
    let ground = |x: f64, z: f64| massif_core::ops::height_at(&world.dims[0], 0, x.floor() as i32, z.floor() as i32, massif_core::ops::Surface::Top).unwrap_or(64.0) as f64;
    let shots: Vec<(String, Camera)> = asked.iter().map(|(n, v)| (n.clone(), look([v[0], ground(v[0], v[2]) + v[1], v[2]], [v[3], ground(v[3], v[5]) + v[4], v[5]], v[6] as f32))).collect();
    let target = map_source::target_for(Some(&cat.version));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let at = asked.first().map_or([0.0, 0.0], |a| [a.1[3], a.1[5]]);
    let extent = extent.around(at[0], at[1], 420.0).unwrap();
    let mut r = Renderer::new(device, queue, extent);
    r.sea_level = world.meta.sea_level as f64;
    let within = |p: &massif_core::TilePos| (extent.x0..extent.x0 + extent.width as i32).contains(&(p.x * 8)) && (extent.z0..extent.z0 + extent.depth as i32).contains(&(p.z * 8));
    let order = map_source::tiles_by_distance(&world, 0, at[0], at[1]).into_iter().filter(within).collect();
    let materials = Arc::new(materials);
    let built = MapBuilder::start(world, 0, target, materials.clone(), order).wait_all();
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.flush();
    (r, shots)
}

/// Each view, at the settings the environment gives, into `dir`.
fn draw(device: &wgpu::Device, queue: &wgpu::Queue, mut r: Renderer, shots: Vec<(String, Camera)>, dir: &std::path::Path) {
    let number = |name: &str, or: f32| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let mut light = Light { haze: number("MASSIF_FACADE_HAZE", 1.4), exposure: number("MASSIF_FACADE_EXPOSURE", 1.9), cloud_cover: number("MASSIF_FACADE_CLOUDS", 0.42), cloud_height: 240.0, sea: number("MASSIF_FACADE_SEA", 1.0) > 0.0, ..Light::default() };
    for (field, name) in [(&mut light.fog, "FOG"), (&mut light.fog_height, "FOG_HEIGHT"), (&mut light.fog_falloff, "FOG_FALLOFF"), (&mut light.wetness, "WET"), (&mut light.puddles, "PUDDLES"), (&mut light.emission, "EMISSION"), (&mut light.aperture, "APERTURE"), (&mut light.focus, "FOCUS")] {
        *field = number(&format!("MASSIF_FACADE_{name}"), *field);
    }
    // One of Render's ready-made looks, at its own hour.
    let look = std::env::var("MASSIF_FACADE_LOOK").ok().and_then(|v| v.parse().ok());
    let hour = look.map_or(14.5, |k| {
        let (hour, l) = massif_render::camera::sky_preset(k, &light, 0.0, number("MASSIF_FACADE_VALLEY", 8.0));
        light = Light { exposure: l.exposure * number("MASSIF_FACADE_BRIGHTER", 1.0), fog: number("MASSIF_FACADE_FOG", l.fog), fog_falloff: number("MASSIF_FACADE_FOG_FALLOFF", l.fog_falloff), cloud_cover: number("MASSIF_FACADE_CLOUDS", l.cloud_cover), ..l };
        hour
    });
    light.set_time(number("MASSIF_FACADE_HOUR", hour), 172.0, 45.0, number("MASSIF_FACADE_NORTH", 0.0));
    let samples = std::env::var("MASSIF_FACADE_SAMPLES").ok().and_then(|v| v.parse().ok()).unwrap_or(96);
    r.resize(1920, 1080);
    for (name, camera) in shots {
        if std::env::var("MASSIF_FACADE_VIEWS").is_ok_and(|v| !v.split(',').any(|v| v == name)) {
            continue;
        }
        r.restart();
        let t = std::time::Instant::now();
        while r.samples < samples {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        // As a finished image of Massif's: through the denoiser.
        let clean = r.read_samples().and_then(|mut s| massif_render::oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).ok().map(|()| (s.width, s.height, s.tone.map(&s.color))));
        let (w, h, rgba) = clean.unwrap_or_else(|| {
            queue.submit(r.denoise(1.0));
            r.read_image().unwrap()
        });
        image::save_buffer(dir.join(format!("{name}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
        eprintln!("{name}: {:.1} s", t.elapsed().as_secs_f64());
    }
}
