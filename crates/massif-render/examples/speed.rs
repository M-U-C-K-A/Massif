//! (A bench, not kept.) speed <scene> <shots> <folder>: how long the path
//! tracer takes by each of several folders of shaders, and whether their
//! samples are the same, bit for bit.
//!
//! The scene: a .massif (SPEED_REACH blocks around the first shot's aim), or
//! a box of blocks: a line `width height length states`, one block state a
//! line (the first is air), then a u16 a block, little-endian, x, z, y. The
//! shots: a line each, a name then `key=value`s. SPEED_TRY="name=folder;…":
//! the folders, one after the other in each of SPEED_PASSES passes.
use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, MapBuilder, Materials, Renderer, map_source, oidn};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

fn split(state: &str) -> (&str, Vec<(&str, &str)>) {
    match state.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
        None => (state, Vec::new()),
    }
}

fn number(name: &str, or: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or)
}

type Shot = (String, HashMap<String, String>);

fn v3(shot: &Shot, k: &str) -> [f64; 3] {
    let v: Vec<f64> = shot.1[k].split(',').map(|v| v.parse().unwrap()).collect();
    [v[0], v[1], v[2]]
}

/// The box of blocks of a file, built.
fn box_of_blocks(path: &str, mat: &Materials) -> (Extent, Vec<massif_render::scene::GpuChunk>) {
    let b = std::fs::read(path).unwrap();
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
    patch.spread_models(mat);
    (Extent { x0: 0, z0: 0, width: cw as u32, depth: cd as u32, min_y: 0, sections: sections as u32 }, patch.build(&mat.classes(), &mat.lights()))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("a graphics card");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).unwrap();
    let version = std::env::var("VOXELS_GAME").unwrap_or_else(|_| "1.21.11".into());
    let mods: Vec<PathBuf> = std::env::var("VOXELS_MODS").map(|m| m.split(':').map(Into::into).collect()).unwrap_or_default();
    let jar = std::env::var("VOXELS_JAR").ok().map(PathBuf::from).or_else(|| massif_assets::find_jars().into_iter().find(|j| j.version == version).map(|j| j.path));
    let cat = match jar {
        Some(p) => massif_assets::load_with_mods(&p, &version, &mods).unwrap(),
        None => massif_assets::load_newest().expect("Minecraft").unwrap(),
    };
    let target = map_source::target_for(Some(&cat.version));
    let mat = Arc::new(Materials::new(Some(Arc::new(cat)), device.limits().max_texture_array_layers as usize));
    let mut shots: Vec<Shot> = std::fs::read_to_string(&a[1])
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.split_whitespace();
            (parts.next().unwrap().to_owned(), parts.filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect())
        })
        .collect();
    let started = Instant::now();
    let (extent, chunks) = if a[0].ends_with(".massif") {
        let world = massif_format::load(Path::new(&a[0])).expect("a map");
        println!("map read in {:.1} s", started.elapsed().as_secs_f64());
        // (Heights are over the ground under each point.)
        for shot in &mut shots {
            for k in ["eye", "to"] {
                let [x, y, z] = v3(shot, k);
                let ground = massif_core::ops::height_at(&world.dims[0], 0, x as i32, z as i32, massif_core::ops::Surface::Top).unwrap_or(64.0) as f64;
                shot.1.insert(k.into(), format!("{x},{},{z}", ground + y));
            }
        }
        let [x, _, z] = v3(&shots[0], "to");
        let all = Extent::of_map(&world, 0, &target).unwrap();
        let extent = all.around(x, z, number("SPEED_REACH", 400.0)).unwrap();
        let n = map_source::TILE_CHUNKS;
        let (x0, z0) = (extent.x0.div_euclid(n), extent.z0.div_euclid(n));
        let (x1, z1) = (x0 + extent.width as i32 / n, z0 + extent.depth as i32 / n);
        let tiles: Vec<_> = map_source::tiles_by_distance(&world, 0, x, z).into_iter().filter(|p| (x0..x1).contains(&p.x) && (z0..z1).contains(&p.z)).collect();
        println!("{} tiles", tiles.len());
        let built = MapBuilder::start(world, 0, target, mat.clone(), tiles).wait_all();
        (extent, built.into_iter().flat_map(|b| b.chunks).collect::<Vec<_>>())
    } else {
        box_of_blocks(&a[0], &mat)
    };
    let (_, list, quads, layers) = mat.snapshot();
    let ghosts: Vec<u32> = list.iter().map(|m| m[11].count_ones()).filter(|&n| n > 0).collect();
    println!("scene of {}×{} chunks in {:.1} s: {} materials ({} with ghosts, {:.1} each), {} rows of faces, {} layers", extent.width, extent.depth, started.elapsed().as_secs_f64(), list.len(), ghosts.len(), ghosts.iter().sum::<u32>() as f64 / ghosts.len().max(1) as f64, quads.len(), layers.len());
    // Which materials the blocks are of: how many are shaped, by how many ghosts.
    let out = PathBuf::from(&a[2]);
    let live = out.join("live");
    std::fs::create_dir_all(&live).unwrap();
    massif_render::shaders::read_from(live.clone());
    let tries: Vec<(String, PathBuf)> = std::env::var("SPEED_TRY").unwrap_or_default().split(';').filter_map(|t| t.split_once('=')).map(|(n, d)| (n.to_owned(), d.into())).collect();
    let tries = if tries.is_empty() { vec![("built-in".to_owned(), PathBuf::new())] } else { tries };
    let mut renderers: Vec<(String, Renderer)> = tries
        .iter()
        .map(|(name, dir)| {
            for f in std::fs::read_dir(&live).unwrap().flatten() {
                std::fs::remove_file(f.path()).unwrap();
            }
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "wgsl")) {
                std::fs::copy(f.path(), live.join(f.file_name())).unwrap();
            }
            let t = Instant::now();
            let mut r = Renderer::new(&device, &queue, extent);
            r.sync_materials(&mat);
            assert!(r.put(chunks.clone()), "the scene fits the graphics card");
            r.flush();
            println!("{name}: ready in {:.1} s", t.elapsed().as_secs_f64());
            (name.clone(), r)
        })
        .collect();
    drop(chunks);
    let passes = number("SPEED_PASSES", 5.0) as usize;
    for shot in &shots {
        let (name, kv) = shot;
        let f = |k: &str, d: f32| kv.get(k).map_or(d, |v| v.parse().unwrap());
        let (iw, ih, samples, band) = (f("w", 1920.0) as u32, f("h", 1080.0) as u32, f("samples", 4.0) as u32, f("band", 270.0) as u32);
        let (eye, to) = (v3(shot, "eye"), v3(shot, "to"));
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
        light.exposure *= 2f32.powf(f("stops", 0.0));
        light.bounces = f("bounces", light.bounces as f32) as u32;
        light.focus = dx.hypot(dy).hypot(dz) as f32;
        let mut times: Vec<Vec<f64>> = vec![Vec::new(); renderers.len()];
        let mut first: Option<Vec<u32>> = None;
        for pass in 0..passes {
            for (k, (its, r)) in renderers.iter_mut().enumerate() {
                r.sea_level = sea as f64;
                r.resize(iw, ih);
                r.restart();
                let t = Instant::now();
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
                times[k].push(t.elapsed().as_secs_f64());
                if pass > 0 {
                    continue;
                }
                let mut s = r.read_samples().unwrap();
                let n = s.color.len() / s.depth.len();
                let mean: Vec<f64> = (0..3).map(|c| s.color.iter().skip(c).step_by(n).map(|&v| v as f64).sum::<f64>() / s.depth.len() as f64).collect();
                let bits: Vec<u32> = s.color.iter().chain(&s.albedo).chain(&s.normal).chain(&s.depth).map(|v| v.to_bits()).collect();
                let same = match &first {
                    None => "the first".to_owned(),
                    Some(b) => {
                        let colour = s.color.len();
                        let other = bits[..colour].chunks(n).zip(b[..colour].chunks(n)).filter(|(a, b)| a != b).count();
                        let guides = bits[colour..].iter().zip(&b[colour..]).filter(|(a, b)| a != b).count();
                        let (mut worst, mut sum) = (0f64, 0f64);
                        for (a, b) in bits[..colour].iter().zip(&b[..colour]) {
                            let d = (f32::from_bits(*a) as f64 - f32::from_bits(*b) as f64).abs();
                            worst = worst.max(d);
                            sum += d;
                        }
                        format!("{other} pixels of another colour ({:.4} %; at most {worst:.4}, {:.6} on average), {guides} other guides", other as f64 * 100.0 / s.depth.len() as f64, sum / colour as f64)
                    }
                };
                println!("  {name} {its}: mean {:.4} {:.4} {:.4}; {same}", mean[0], mean[1], mean[2]);
                first.get_or_insert(bits);
                if f("save", 0.0) > 0.0 {
                    if oidn::available() && f("denoise", 1.0) > 0.0 {
                        oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
                    }
                    image::save_buffer(out.join(format!("{name}-{its}.png")), &s.tone.map(&s.color), s.width, s.height, image::ColorType::Rgba8).unwrap();
                }
            }
        }
        let best = |t: &[f64]| t.iter().copied().fold(f64::MAX, f64::min);
        let base = best(&times[0]);
        for (k, (its, _)) in renderers.iter().enumerate() {
            let mut t = times[k].clone();
            t.sort_by(f64::total_cmp);
            println!("{name} {its}: best {:.3} s, median {:.3} s for {samples} samples at {iw}×{ih}; {:.2} × the first", t[0], t[t.len() / 2], t[0] / base);
        }
    }
}
