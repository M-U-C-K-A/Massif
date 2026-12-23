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

/// Which of `n` models the game draws for the block at (x, y, z), its own way of choosing.
fn picked(x: i64, y: i64, z: i64, n: usize) -> usize {
    let l = x.wrapping_mul(3129871) ^ z.wrapping_mul(116129781) ^ y;
    let l = l.wrapping_mul(l).wrapping_mul(42317861).wrapping_add(l.wrapping_mul(11)) >> 16;
    let mask = (1i64 << 48) - 1;
    let mut seed = (l ^ 0x5DEECE66D) & mask;
    let mut next = || {
        seed = seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & mask;
        (seed >> 16) as i32
    };
    let _ = next();
    next().unsigned_abs() as usize % n.max(1)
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
    let lib = massif_render::models::Library::of(&cat);
    let cat = Arc::new(cat);
    // (How many tiles a texture is picked among by place.)
    let tiles = |key: &str| match cat.connected.get(key).map(|c| &c.kind) {
        Some(massif_assets::connected::Kind::Random(t)) => t.len().max(1),
        Some(massif_assets::connected::Kind::Vertical(_)) => 4,
        _ => 1,
    };
    let stands = |key: &str| matches!(cat.connected.get(key).map(|c| &c.kind), Some(massif_assets::connected::Kind::Vertical(_)));
    let mat = Materials::new(Some(cat.clone()), device.limits().max_texture_array_layers as usize);
    // (A state the game draws by one of several models, by its place, has one material for each.)
    let one = std::env::var("VOXELS_ONE").is_ok();
    let ids: Vec<Vec<u16>> = states
        .iter()
        .enumerate()
        .map(|(k, s)| {
            if k == 0 {
                return vec![massif_render::materials::AIR];
            }
            let (n, p) = split(s);
            let models = lib.variants(n, &p, 64);
            let many = if one { 1 } else { models.len() * models.iter().flatten().map(|q| tiles(&q.texture)).max().unwrap_or(1).min(12) };
            if many < 2 {
                return vec![mat.id(n, &p)];
            }
            (0..many)
                .map(|v| {
                    let v = v.to_string();
                    let mut q = p.clone();
                    q.push(("~", &v));
                    mat.id(n, &q)
                })
                .collect()
        })
        .collect();
    // (A state whose texture goes on up and down: how many models it has, each with a tile for one alone, the lowest, one between and the highest.)
    let columns: Vec<usize> = states
        .iter()
        .map(|s| {
            let (n, p) = split(s);
            let models = lib.variants(n, &p, 64);
            if !one && models.iter().flatten().any(|q| stands(&q.texture)) { models.len() } else { 0 }
        })
        .collect();
    let cell = |x: usize, y: usize, z: usize| {
        let o = ((y * l + z) * w + x) * 2;
        u16::from_le_bytes([cells[o], cells[o + 1]]) as usize
    };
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
                                let of = &ids[u16::from_le_bytes([cells[o + 2 * x], cells[o + 2 * x + 1]]) as usize];
                                let state = u16::from_le_bytes([cells[o + 2 * x], cells[o + 2 * x + 1]]) as usize;
                                let (gx, gy, gz) = (cx * 16 + x, s * 16 + y, cz * 16 + z);
                                if columns[state] > 0 {
                                    let own = columns[state];
                                    let (under, over) = (gy > 0 && cell(gx, gy - 1, gz) == state, gy + 1 < h && cell(gx, gy + 1, gz) == state);
                                    let end = match (under, over) {
                                        (false, false) => 0,
                                        (false, true) => 1,
                                        (true, true) => 2,
                                        (true, false) => 3,
                                    };
                                    sec[(y * 16 + z) * 16 + x] = of[picked(gx as i64, gy as i64, gz as i64, own) + own * end];
                                    continue;
                                }
                                sec[(y * 16 + z) * 16 + x] = if of.len() < 2 { of[0] } else { of[picked((cx * 16 + x) as i64, (s * 16 + y) as i64, (cz * 16 + z) as i64, of.len())] };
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
        // (`plain=r,g,b`: that colour in place of the sky, for a sheet. How
        // much of a pixel the sky fills is read from how far its rays went.)
        let plain: Option<Vec<f32>> = kv.get("plain").map(|v| v.split(',').map(|c| c.parse().unwrap()).collect());
        let mut cover = Vec::new();
        if plain.is_some() {
            let far = s.depth.iter().copied().fold(0.0f32, f32::max);
            let near = dx.hypot(dy).hypot(dz) as f32;
            let n = s.color.len() / s.depth.len();
            cover = s.depth.iter().map(|d| ((far - d) / (far - near).max(1.0)).clamp(0.0, 1.0)).collect();
            // (The sky's colour row by row, as a line along the row: over and
            // under the horizon it is not the same, nor near the sun.)
            let wide = s.width as usize;
            let mut sky: Vec<Option<[(f64, f64); 3]>> = cover
                .chunks(wide)
                .enumerate()
                .map(|(y, row)| {
                    let (mut many, mut sx, mut sxx) = (0.0f64, 0.0f64, 0.0f64);
                    let (mut sum, mut by) = ([0.0f64; 3], [0.0f64; 3]);
                    for (x, _) in row.iter().enumerate().filter(|(_, c)| **c < 0.002) {
                        let at = x as f64 / wide as f64;
                        many += 1.0;
                        sx += at;
                        sxx += at * at;
                        for k in 0..3 {
                            let v = s.color[(y * wide + x) * n + k] as f64;
                            sum[k] += v;
                            by[k] += v * at;
                        }
                    }
                    let spread = many * sxx - sx * sx;
                    (many * 40.0 > wide as f64).then(|| {
                        [0, 1, 2].map(|k| {
                            let slope = if spread > 1e-3 * many * many { (many * by[k] - sx * sum[k]) / spread } else { 0.0 };
                            ((sum[k] - slope * sx) / many, slope)
                        })
                    })
                })
                .collect();
            for y in 1..sky.len() {
                sky[y] = sky[y].or(sky[y - 1]);
            }
            for y in (1..sky.len()).rev() {
                sky[y - 1] = sky[y - 1].or(sky[y]);
            }
            println!("{far} far, sky {:?}", sky[0]);
            for (i, &c) in cover.iter().enumerate() {
                let at = (i % wide) as f64 / wide as f64;
                let sky = sky[i / wide].unwrap_or_default().map(|(v, slope)| (v + slope * at).max(0.0) as f32);
                for k in 0..3 {
                    let v = s.color[i * n + k];
                    s.color[i * n + k] = if c > 0.03 { ((v - (1.0 - c) * sky[k]) / c).max(0.0) } else { 0.0 };
                }
            }
        }
        let mut out = s.tone.map(&s.color);
        if let Some(p) = plain {
            for (px, &c) in out.chunks_mut(4).zip(&cover) {
                let c = if c > 0.03 { c } else { 0.0 };
                (0..3).for_each(|k| px[k] = (px[k] as f32 * c + p[k] * (1.0 - c)).round() as u8);
                px[3] = 255;
            }
        }
        image::save_buffer(std::path::Path::new(&a[2]).join(format!("{name}.png")), &out, s.width, s.height, image::ColorType::Rgba8).unwrap();
        println!("{name}: {samples} samples at {iw}×{ih} in {:.1} s{}", t.elapsed().as_secs_f64(), if clean { "" } else { ", not denoised" });
    }
}
