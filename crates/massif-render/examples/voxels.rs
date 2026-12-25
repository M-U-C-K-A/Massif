//! (A bench, not kept: a box of blocks path-traced with the game's
//! textures.) voxels <scene> <shots> <folder>
//!
//! The scene: a line `width height length states`, one block state a line
//! (the first is air), then a u16 a block, little-endian, x first, then z,
//! then y; the three sizes are multiples of 16. The shots: a line each, its
//! name then `key=value`s.
use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, Materials, Renderer, oidn};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

fn split(state: &str) -> (&str, Vec<(&str, &str)>) {
    match state.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
        None => (state, Vec::new()),
    }
}

/// (`plain=r,g,b` on the first shot: that colour where the eyes' own rays meet
/// nothing, for a sheet; what they meet is lit by the sky all the same. The
/// shader itself is told so: a colour taken off the image afterwards left dark
/// dots where little of a leaf covers a pixel.)
fn plain_sky(shots: &str) {
    let Some(shot) = shots.lines().find(|l| !l.trim().is_empty() && !l.starts_with('#')) else { return };
    let kv: HashMap<&str, &str> = shot.split_whitespace().filter_map(|p| p.split_once('=')).collect();
    let Some(plain) = kv.get("plain") else { return };
    let plain: Vec<u8> = plain.split(',').map(|c| c.parse().unwrap()).collect();
    let f = |k: &str, d: f32| kv.get(k).map_or(d, |v| v.parse().unwrap());
    let d = Light::default();
    let tone = massif_render::color::Tone { exposure: f("exposure", d.exposure), view: f("view", d.view as f32) as u32, look: f("look", d.look as f32) as u32, gamma: f("gamma", d.gamma) };
    // The light that the display's curve turns into that colour.
    let mut light = [0.01f32; 3];
    for _ in 0..12 {
        for k in 0..3 {
            let mut reaches = |byte: u16| {
                let (mut low, mut high) = (0.0f32, 1.0f32);
                for _ in 0..40 {
                    let mid = (low + high) * 0.5;
                    light[k] = mid;
                    if (tone.map(&light)[k] as u16) < byte { low = mid } else { high = mid }
                }
                high
            };
            let (from, to) = (reaches(plain[k] as u16), reaches(plain[k] as u16 + 1));
            light[k] = (from + to) * 0.5;
        }
    }
    println!("plain {plain:?}: light {light:?}, drawn {:?}", &tone.map(&light)[..3]);
    let built = include_str!("../src/trace.wgsl");
    let told = built.replacen("var s = sky(rd);", &format!("var s = select(sky(rd), vec3<f32>({:?}, {:?}, {:?}), bounce == 0u);", light[0], light[1], light[2]), 1);
    assert_ne!(built, told, "the shader has no such line any more");
    let dir = std::env::temp_dir().join(format!("voxels-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("trace.wgsl"), told).unwrap();
    massif_render::shaders::read_from(dir);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).unwrap();
    let mut at = 0;
    let mut line = || {
        let e = at + b[at..].iter().position(|&c| c == b'\n').unwrap();
        let s = std::str::from_utf8(&b[at..e]).unwrap().to_owned();
        at = e + 1;
        s
    };
    let n: Vec<usize> = line().split(' ').map(|v| v.parse().unwrap()).collect();
    let (w, h, l) = (n[0], n[1], n[2]);
    let states: Vec<String> = (0..n[3]).map(|_| line()).collect();
    let cells = &b[at..];
    assert_eq!(cells.len(), w * h * l * 2, "a u16 a block");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("a graphics card");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).unwrap();
    // (The game's jar of the version asked for, or the newest.)
    let version = std::env::var("VOXELS_GAME").unwrap_or_else(|_| "1.21.11".into());
    // (VOXELS_JAR, that jar whole path; VOXELS_MODS, mods over it, `:` between.)
    let mods: Vec<std::path::PathBuf> = std::env::var("VOXELS_MODS").map(|m| m.split(':').map(Into::into).collect()).unwrap_or_default();
    let jar = std::env::var("VOXELS_JAR").ok().map(std::path::PathBuf::from).or_else(|| massif_assets::find_jars().into_iter().find(|j| j.version == version).map(|j| j.path));
    let cat = match jar {
        Some(p) => massif_assets::load_with_mods(&p, &version, &mods).unwrap(),
        None => massif_assets::load_newest().expect("Minecraft").unwrap(),
    };
    let mat = Materials::new(Some(Arc::new(cat)), device.limits().max_texture_array_layers as usize);
    let ids: Vec<u16> = states.iter().enumerate().map(|(k, s)| if k == 0 { massif_render::materials::AIR } else { let (n, p) = split(s); mat.id(n, &p) }).collect();
    let (cw, cd, sections) = (w / 16, l / 16, h / 16);
    let mut patch = Patch::new(0, 0, cw, cd, sections);
    for cz in 0..cd {
        for cx in 0..cw {
            let secs = (0..sections)
                .map(|s| {
                    let mut sec = Box::new([massif_render::materials::AIR; VOLUME]);
                    for y in 0..16 {
                        for z in 0..16 {
                            let o = (((s * 16 + y) * l + cz * 16 + z) * w + cx * 16) * 2;
                            for x in 0..16 {
                                sec[(y * 16 + z) * 16 + x] = ids[u16::from_le_bytes([cells[o + 2 * x], cells[o + 2 * x + 1]]) as usize];
                            }
                        }
                    }
                    if sec.iter().all(|&m| m == sec[0]) { Section::Uniform(sec[0]) } else { Section::Mixed(sec) }
                })
                .collect();
            patch.put(Chunk { x: cx as i32, z: cz as i32, sections: secs });
        }
    }
    patch.spread_models(&mat);
    let built = patch.build(&mat.classes(), &mat.lights());
    plain_sky(&std::fs::read_to_string(&a[1]).unwrap());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: cw as u32, depth: cd as u32, min_y: 0, sections: sections as u32 });
    r.sync_materials(&mat);
    assert!(r.put(built), "the scene fits the graphics card");
    r.flush();
    std::fs::create_dir_all(&a[2]).unwrap();
    for shot in std::fs::read_to_string(&a[1]).unwrap().lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let mut parts = shot.split_whitespace();
        let name = parts.next().unwrap();
        let kv: HashMap<&str, &str> = parts.filter_map(|p| p.split_once('=')).collect();
        let f = |k: &str, d: f32| kv.get(k).map_or(d, |v| v.parse().unwrap());
        let v3 = |k: &str| -> [f64; 3] {
            let v: Vec<f64> = kv[k].split(',').map(|v| v.parse().unwrap()).collect();
            [v[0], v[1], v[2]]
        };
        let (iw, ih, samples, band) = (f("w", 1920.0) as u32, f("h", 1080.0) as u32, f("samples", 128.0) as u32, f("band", 60.0) as u32);
        let (eye, to) = (v3("eye"), v3("to"));
        let (dx, dy, dz) = (to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]);
        let camera = Camera { eye, yaw: dx.atan2(-dz) as f32, pitch: (dy / dx.hypot(dz)).atan() as f32, fov_y: f("fov", 45.0).to_radians() };
        let sea = f("sea", 0.0);
        let mut light = Light { sea: sea > 0.0, ..Light::default() };
        let mut hour = f("hour", 15.0);
        if let Some(k) = kv.get("sky") {
            let (its, l) = massif_render::camera::sky_preset(k.parse().unwrap(), &light, sea, f("valley", sea));
            light = l;
            hour = f("hour", its);
        }
        light.set_time(hour, f("day", 172.0), f("lat", 50.0), f("north", 0.0));
        light.sun_strength *= f("sun", 1.0);
        light.sky_strength *= f("skylight", 1.0);
        light.haze = f("haze", light.haze);
        light.air = f("air", light.air);
        light.exposure = f("exposure", light.exposure);
        light.look = f("look", light.look as f32) as u32;
        light.view = f("view", light.view as f32) as u32;
        light.gamma = f("gamma", light.gamma);
        light.bounces = f("bounces", light.bounces as f32) as u32;
        light.cloud_cover = f("clouds", light.cloud_cover);
        light.cloud_size = f("cloudsize", light.cloud_size);
        light.fog = f("fog", light.fog);
        light.fog_height = f("fogheight", light.fog_height);
        light.fog_falloff = f("fogfalloff", light.fog_falloff);
        light.aperture = f("aperture", light.aperture);
        light.focus = f("focus", dx.hypot(dy).hypot(dz) as f32);
        light.waves = f("waves", light.waves);
        r.sea_level = sea as f64;
        r.resize(iw, ih);
        r.restart();
        let t = Instant::now();
        // (Bands of rows, each waited for: the graphics card is shared.)
        while r.samples < samples {
            let mut y = 0;
            while y < ih {
                let y1 = (y + band).min(ih);
                if let Some(cmd) = r.render_rows(&camera, &light, y, y1) {
                    queue.submit([cmd]);
                }
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                y = y1;
            }
            r.sample_done();
        }
        let mut s = r.read_samples().unwrap();
        let clean = oidn::available() && f("denoise", 1.0) > 0.0;
        if clean {
            oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
        }
        let out = s.tone.map(&s.color);
        image::save_buffer(std::path::Path::new(&a[2]).join(format!("{name}.png")), &out, s.width, s.height, image::ColorType::Rgba8).unwrap();
        println!("{name}: {samples} samples at {iw}×{ih} in {:.1} s{}", t.elapsed().as_secs_f64(), if clean { "" } else { ", not denoised" });
    }
}
