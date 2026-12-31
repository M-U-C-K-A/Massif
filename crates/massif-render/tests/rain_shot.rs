//! A scene written as text, path-traced in the rain with the game's textures
//! (nothing runs without the first three):
//! MASSIF_RAIN_SCENE=<file>, one block a line, `x y z state`;
//! MASSIF_RAIN_SHOTS=<file>, one picture a line, `name key=value…`: `eye`, `to`
//! (three numbers, commas between), `fov`, `hour`, `north`, `samples`, `size`
//! (its height; 16:9), any setting of the light by its name (below), and for a
//! film `frames`, with `eye2` and `to2` where the camera ends; `time=20`: how
//! long a sample takes, over as many;
//! MASSIF_RAIN_DIR=<where the pictures go>;
//! MASSIF_RAIN_SHADERS=<a folder>: its shaders in place of those built in.

use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, Materials, Renderer};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// A camera at `eye` looking at `to`.
fn look(eye: [f64; 3], to: [f64; 3], fov: f32) -> Camera {
    let d = [0, 1, 2].map(|k| to[k] - eye[k]);
    Camera { eye, yaw: d[0].atan2(-d[2]) as f32, pitch: d[1].atan2(d[0].hypot(d[2])) as f32, fov_y: fov.to_radians() }
}

fn scene(file: PathBuf, device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
    let cat = Arc::new(massif_assets::load_newest().and_then(Result::ok).expect("the game's textures"));
    let materials = Materials::new(Some(cat.clone()), device.limits().max_texture_array_layers as usize);
    let mut ids: BTreeMap<String, u16> = BTreeMap::new();
    let mut blocks: Vec<([usize; 3], u16)> = Vec::new();
    for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.starts_with(['@', '#'])) {
        let w: Vec<&str> = line.splitn(4, ' ').collect();
        let [x, y, z, state] = w[..] else { continue };
        let id = *ids.entry(state.to_owned()).or_insert_with(|| {
            let (name, rest) = state.split_once('[').unwrap_or((state, ""));
            assert!(cat.block(name).is_some(), "{state}: not a block");
            let props: Vec<(&str, &str)> = rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect();
            materials.id(name, &props)
        });
        blocks.push(([x, y, z].map(|v| v.parse().unwrap()), id));
    }
    let hi = blocks.iter().fold([0; 3], |h, b| [0, 1, 2].map(|k| h[k].max(b.0[k])));
    let [cw, sections, cd] = hi.map(|v| v / 16 + 1);
    let mut chunks: Vec<Vec<Box<[u16; VOLUME]>>> = (0..cw * cd).map(|_| (0..sections).map(|_| Box::new([massif_render::materials::AIR; VOLUME])).collect()).collect();
    for ([x, y, z], id) in blocks {
        chunks[z / 16 * cw + x / 16][y / 16][((y % 16) * 16 + z % 16) * 16 + x % 16] = id;
    }
    let mut patch = Patch::new(0, 0, cw, cd, sections);
    for (k, secs) in chunks.into_iter().enumerate() {
        patch.put(Chunk { x: (k % cw) as i32, z: (k / cw) as i32, sections: secs.into_iter().map(Section::Mixed).collect() });
    }
    patch.spread_models(&materials);
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(device, queue, Extent { x0: 0, z0: 0, width: cw as u32, depth: cd as u32, min_y: 0, sections: sections as u32 });
    r.sea_level = -20.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    r
}

#[test]
fn a_scene_in_the_rain() {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(file), Some(shots), Some(dir)) = (var("MASSIF_RAIN_SCENE"), var("MASSIF_RAIN_SHOTS"), var("MASSIF_RAIN_DIR")) else { return };
    if let Some(shaders) = var("MASSIF_RAIN_SHADERS") {
        massif_render::shaders::read_from(shaders);
    }
    let (device, queue) = device().expect("a graphics card");
    let start = Instant::now();
    let mut r = scene(file, &device, &queue);
    eprintln!("scene in {:.1} s", start.elapsed().as_secs_f64());
    let wait = || { device.poll(wgpu::PollType::wait_indefinitely()).unwrap(); };
    for line in std::fs::read_to_string(shots).unwrap().lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let mut words = line.split_whitespace();
        let name = words.next().unwrap();
        let of: BTreeMap<&str, &str> = words.map(|w| w.split_once('=').expect("key=value")).collect();
        let num = |k: &str, or: f32| of.get(k).map_or(or, |v| v.parse().unwrap());
        let three = |k: &str| of.get(k).map(|v| <[f64; 3]>::try_from(v.split(',').map(|n| n.parse().unwrap()).collect::<Vec<f64>>()).unwrap());
        let mut light = Light { sea: false, haze: 1.4, exposure: 1.9, cloud_height: 400.0, ..Light::default() };
        light.set_time(num("hour", 14.5), num("day", 172.0), 45.0, num("north", 0.0));
        let l = &mut light;
        for (k, field) in [
            ("rain", &mut l.rain),
            ("wind", &mut l.rain_wind),
            ("from", &mut l.rain_from),
            ("lens", &mut l.rain_lens),
            ("wet", &mut l.wetness),
            ("puddles", &mut l.puddles),
            ("t", &mut l.time),
            ("haze", &mut l.haze),
            ("exposure", &mut l.exposure),
            ("clouds", &mut l.cloud_cover),
            ("fog", &mut l.fog),
            ("fog_height", &mut l.fog_height),
            ("fog_falloff", &mut l.fog_falloff),
            ("emission", &mut l.emission),
            ("aperture", &mut l.aperture),
            ("focus", &mut l.focus),
            ("waves", &mut l.waves),
            ("wave_size", &mut l.wave_size),
            ("clarity", &mut l.water_clarity),
            ("sky", &mut l.sky_strength),
            ("sun", &mut l.sun_strength),
            ("moon", &mut l.moon),
        ] {
            *field = num(k, *field);
        }
        light.bounces = num("bounces", 3.0) as u32;
        let height = num("size", 900.0) as u32;
        r.resize(height * 16 / 9, height);
        let (eye, to) = (three("eye").unwrap(), three("to").unwrap());
        let (eye2, to2) = (three("eye2").unwrap_or(eye), three("to2").unwrap_or(to));
        let (frames, samples) = (num("frames", 1.0) as u32, num("samples", 96.0) as u32);
        if of.contains_key("time") {
            let camera = look(eye, to, num("fov", 70.0));
            r.restart();
            let mut took = Vec::new();
            for _ in 0..num("time", 20.0) as u32 {
                let cmd = r.render(&camera, &light, false).unwrap();
                wait();
                let t = Instant::now();
                queue.submit([cmd]);
                wait();
                took.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            took.sort_by(f64::total_cmp);
            let (_, _, rgba) = r.read_image().unwrap();
            let mut sum = 0xcbf29ce484222325u64;
            let light: Vec<u8> = r.read_samples().unwrap().color.iter().flat_map(|c| c.to_bits().to_le_bytes()).collect();
            rgba.iter().chain(&light).for_each(|b| sum = (sum ^ *b as u64).wrapping_mul(0x100000001b3));
            eprintln!("{name}: {:.2} ms a sample at best, {:.2} in the middle; {sum:016x}", took[0], took[took.len() / 2]);
            continue;
        }
        let start = Instant::now();
        for f in 0..frames {
            let k = f as f64 / (frames - 1).max(1) as f64;
            let between = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
            let camera = look(between(eye, eye2), between(to, to2), num("fov", 70.0));
            let light = Light { time: light.time + f as f32 / num("fps", 30.0), ..light };
            let path = dir.join(if frames > 1 { format!("{name}-{f:04}.png") } else { format!("{name}.png") });
            if frames > 1 && path.exists() {
                continue;
            }
            r.restart();
            while r.samples < samples {
                queue.submit([r.render(&camera, &light, false).unwrap()]);
                wait();
            }
            let mut s = r.read_samples().unwrap();
            massif_render::oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
            let rgb: Vec<u8> = s.image().as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            image::save_buffer(path, &rgb, s.width, s.height, image::ColorType::Rgb8).unwrap();
        }
        eprintln!("{name}: {:.1} s", start.elapsed().as_secs_f64());
    }
}
