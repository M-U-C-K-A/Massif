//! What a sample of fixed views costs, and how soon their image settles, for
//! several versions of the shaders side by side in one run (MASSIF_SPEED: the
//! views, by name, or `all`).

use super::*;
use crate::chunk::{Chunk, Section, VOLUME};
use crate::scene::{GpuChunk, Patch};
use crate::tests::device;
use massif_core::generate::{GenParams, Landform, generate};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

const VIEWS: [&str; 9] = ["land", "dusk", "wood", "water", "town", "night", "hall", "cave", "conquest"];

struct Scene {
    extent: Extent,
    chunks: Vec<GpuChunk>,
    materials: Arc<Materials>,
    sea: f64,
    camera: Camera,
    light: Light,
    build: f64,
}

type Look<'a> = &'a dyn Fn(&dyn Fn(f64, f64) -> f64, [f64; 3], f64) -> (Camera, Light);

/// A map's nearest `tiles` to `at` (its centre), and the view of it.
fn map(world: massif_core::World, layers: usize, at: Option<(f64, f64)>, tiles: usize, look: Look) -> Scene {
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat, layers));
    let c = extent.center();
    let (x, z) = at.unwrap_or((c[0], c[2]));
    let mut list = map_source::tiles_by_distance(&world, 0, x, z);
    list.truncate(tiles);
    let started = Instant::now();
    let mut chunks: Vec<GpuChunk> = MapBuilder::start(world, 0, target, materials.clone(), list).wait_all().into_iter().flat_map(|b| b.chunks).collect();
    let build = started.elapsed().as_secs_f64();
    chunks.sort_by_key(|c| (c.z, c.x));
    let ground = |x: f64, z: f64| chunks.iter().find(|c| (c.x, c.z) == ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32)).map_or(sea, |c| (extent.min_y + c.top as i32) as f64);
    let (camera, light) = look(&ground, [x, 0.0, z], sea);
    Scene { extent, chunks, materials, sea, camera, light, build }
}

/// Blocks set one by one in `size` × `size` chunks.
fn blocks(materials: Arc<Materials>, size: usize, sections: usize, list: &[(i32, i32, i32, u16)], camera: Camera, light: Light) -> Scene {
    let started = Instant::now();
    let mut patch = Patch::new(0, 0, size, size, sections);
    let mut chunks = vec![vec![None::<Box<[u16; VOLUME]>>; sections]; size * size];
    let n = size as i32 * 16;
    for &(x, y, z, m) in list {
        if (0..n).contains(&x) && (0..n).contains(&z) && (0..sections as i32 * 16).contains(&y) {
            let s = &mut chunks[(z >> 4) as usize * size + (x >> 4) as usize][(y >> 4) as usize];
            s.get_or_insert_with(|| Box::new([0; VOLUME]))[(((y & 15) * 16 + (z & 15)) * 16 + (x & 15)) as usize] = m;
        }
    }
    for (k, c) in chunks.into_iter().enumerate() {
        patch.put(Chunk { x: (k % size) as i32, z: (k / size) as i32, sections: c.into_iter().map(|s| s.map_or(Section::EMPTY, Section::Mixed)).collect() });
    }
    patch.spread_models(&materials);
    let chunks = patch.build(&materials.classes(), &materials.lights());
    let extent = Extent { x0: 0, z0: 0, width: size as u32, depth: size as u32, min_y: 0, sections: sections as u32 };
    Scene { extent, chunks, materials, sea: 0.0, camera, light, build: started.elapsed().as_secs_f64() }
}

fn id(materials: &Materials, s: &str) -> u16 {
    match s.split_once('[') {
        Some((n, rest)) => materials.id(n, &rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect::<Vec<_>>()),
        None => materials.id(s, &[]),
    }
}

fn at_hour(hour: f32, light: Light) -> Light {
    let mut l = light;
    l.set_time(hour, 172.0, 45.0, 0.0);
    l
}

fn scene(name: &str, layers: usize) -> Option<Scene> {
    let fov = 50f32.to_radians();
    let own = Light::default();
    let (vx, vz) = crate::diorama::sample::VILLAGE;
    let (vx, vz) = (vx as f64, vz as f64);
    let village = crate::diorama::sample::village;
    let vanilla = || Arc::new(Materials::new(massif_assets::load_newest().and_then(Result::ok).map(Arc::new), layers));
    Some(match name {
        "land" | "dusk" => {
            let world = generate(&GenParams { tiles_x: 12, tiles_z: 12, landform: Landform::Hills, seed: 11, ..GenParams::default() });
            let k = if name == "land" { 1 } else { 2 };
            map(world, layers, None, 400, &|g, c, sea| {
                let (hour, l) = crate::camera::sky_preset(k, &own, sea as f32, sea as f32);
                (Camera::orbit([c[0], g(c[0], c[2]), c[2]], 0.65, -0.32, 420.0, fov), at_hour(hour, l))
            })
        }
        "wood" => map(village(), layers, Some((vx + 80.0, vz + 60.0)), 64, &|g, c, _| (Camera::orbit([c[0], g(c[0], c[2]) + 4.0, c[2]], 0.8, -0.1, 34.0, fov), at_hour(16.5, Light { exposure: 1.6, ..own }))),
        "water" => map(village(), layers, None, 64, &|_, c, sea| (Camera::orbit([c[0] - 330.0, sea + 1.0, c[2]], 1.35, -0.12, 40.0, fov), at_hour(17.5, Light { exposure: 1.4, ..own }))),
        "town" => map(village(), layers, Some((vx, vz)), 64, &|g, c, _| (Camera::orbit([c[0], g(c[0], c[2]), c[2]], 0.7, -0.4, 60.0, fov), at_hour(15.0, own))),
        "night" => map(village(), layers, Some((vx, vz)), 64, &|g, c, _| (Camera::orbit([c[0], g(c[0], c[2]), c[2]], 0.7, -0.4, 60.0, fov), at_hour(23.0, Light { exposure: 40.0, ..own }))),
        "hall" => {
            let m = vanilla();
            let i = |s: &str| id(&m, s);
            let (grass, dirt, brick, plank, log, book, stair, white) = (i("minecraft:grass_block[snowy=false]"), i("minecraft:dirt"), i("minecraft:stone_bricks"), i("minecraft:oak_planks"), i("minecraft:oak_log[axis=y]"), i("minecraft:bookshelf"), i("minecraft:oak_stairs[facing=north,half=bottom,shape=straight]"), i("minecraft:white_terracotta"));
            let mut b = Vec::new();
            for x in 0..64 {
                for z in 0..64 {
                    b.extend([(x, 14, z, dirt), (x, 15, z, grass)]);
                }
            }
            // A hall of 22 by 14, 7 high, three windows on its south side.
            for x in 20..44 {
                for z in 24..40 {
                    b.extend([(x, 15, z, plank), (x, 23, z, brick)]);
                    if x == 20 || x == 43 || z == 24 || z == 39 {
                        for y in 16..23 {
                            let window = z == 39 && (17..21).contains(&y) && [24, 25, 26, 31, 32, 33, 38, 39, 40].contains(&x);
                            if !window {
                                b.push((x, y, z, if x == 20 || x == 43 { white } else { brick }));
                            }
                        }
                    }
                }
            }
            for y in 16..23 {
                b.extend([23, 28, 35, 40].map(|x| (x, y, 28, log)));
            }
            for y in 16..19 {
                b.extend((29..35).map(|x| (x, y, 25, book)));
            }
            b.extend((30..34).map(|x| (x, 16, 31, stair)));
            blocks(m.clone(), 4, 4, &b, Camera { eye: [40.5, 19.2, 37.5], yaw: -0.95, pitch: -0.12, fov_y: 65f32.to_radians() }, at_hour(12.0, Light { exposure: 6.0, sea: false, ..own }))
        }
        "cave" => {
            // Chambers and galleries in the stone, lit by lanterns and lamps.
            let m = vanilla();
            let i = |s: &str| id(&m, s);
            let (stone, slate, ore, lamp, lantern, drip) = (i("minecraft:stone"), i("minecraft:deepslate[axis=y]"), i("minecraft:iron_ore"), i("minecraft:glowstone"), i("minecraft:lantern[hanging=false]"), i("minecraft:pointed_dripstone[thickness=tip,vertical_direction=down]"));
            let hollow = |x: i32, y: i32, z: i32| {
                let (x, y, z) = (x as f32, y as f32, z as f32);
                let ball = |a: f32, b: f32, c: f32, r: f32| ((x - a).powi(2) + ((y - b) * 1.7).powi(2) + (z - c).powi(2)).sqrt() - r;
                let rough = (x * 0.9).sin() * (z * 0.7).cos() * 1.3 + (y * 1.1 + x * 0.4).sin() * 0.9;
                let gallery = ((z - 40.0 - 6.0 * (x * 0.09).sin()).powi(2) + ((y - 13.0) * 1.3).powi(2)).sqrt() - 4.5;
                ball(30.0, 18.0, 40.0, 17.0).min(ball(62.0, 16.0, 44.0, 14.0)).min(ball(74.0, 20.0, 70.0, 16.0)).min(gallery) + rough < 0.0
            };
            let mut b = Vec::new();
            for y in 0..48 {
                for z in 0..96 {
                    for x in 0..96 {
                        let k = (x * 7 + y * 13 + z * 5) % 97;
                        if !hollow(x, y, z) {
                            b.push((x, y, z, if k == 0 { ore } else if k == 1 && hollow(x, y - 1, z) { lamp } else if y < 14 { slate } else { stone }));
                        } else if k < 3 && !hollow(x, y - 1, z) {
                            b.push((x, y, z, lantern));
                        } else if k < 6 && !hollow(x, y + 1, z) {
                            b.push((x, y, z, drip));
                        }
                    }
                }
            }
            blocks(m.clone(), 6, 3, &b, Camera { eye: [20.5, 17.5, 40.5], yaw: 1.65, pitch: -0.05, fov_y: 65f32.to_radians() }, at_hour(12.0, Light { exposure: 30.0, sea: false, ..own }))
        }
        "conquest" => {
            let instance = massif_assets::instance::find_with_mod("conquest")?;
            let jar = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref())?;
            let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).ok()?;
            let m = Arc::new(Materials::new(Some(Arc::new(cat)), layers));
            let i = |s: &str| id(&m, s);
            let grass = i("minecraft:grass_block[snowy=false]");
            let mut b: Vec<_> = (0..64 * 64).map(|k| (k % 64, 0, k / 64, grass)).collect();
            for tx in 0..7 {
                for tz in 0..7 {
                    let (block, log, tip) = if (tx + tz) % 2 == 1 { ("conquest:pine_needles_edge", "conquest:orange_pine_log[axis=y]", "conquest:pine_needles_top[layers=8,toggle=1]") } else { ("conquest:spruce_leaf_branch", "minecraft:spruce_log[axis=y]", "conquest:spruce_leaf_top") };
                    let (x, z, h) = (5 + tx * 9 + (tz * 5) % 3, 5 + tz * 9 + (tx * 7) % 4, 7 + (tx * 3 + tz * 5) % 5);
                    b.extend((1..h).map(|y| (x, y, z, i(log))));
                    b.push((x, h, z, i(tip)));
                    for y in 2..h {
                        for (facing, dx, dz) in [("north", 0, -1), ("east", 1, 0), ("south", 0, 1), ("west", -1, 0)] {
                            b.push((x + dx, y, z + dz, i(&format!("{block}[facing={facing},toggle={}]", 1 + y % 2))));
                        }
                    }
                }
            }
            blocks(m.clone(), 4, 2, &b, Camera::orbit([32.0, 4.0, 32.0], -0.6, -0.22, 24.0, fov), at_hour(15.0, Light { exposure: 1.35, sea: false, ..own }))
        }
        _ => return None,
    })
}

/// The versions compared: `name:KEY=value,KEY=value;name:…`, each made with
/// these set (the shaders read what [`crate::shaders`] and `trace_source` look
/// for in tests), all others unset.
fn versions() -> Vec<(String, Vec<(String, String)>)> {
    let text = std::env::var("MASSIF_SPEED_AB").unwrap_or_else(|_| "main:".into());
    text.split(';').filter(|v| !v.is_empty()).map(|v| {
        let (name, set) = v.split_once(':').unwrap_or((v, ""));
        (name.to_owned(), set.split(',').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect())
    }).collect()
}

/// How far two images of `n` pixels are apart: the pixels of other bits, and
/// of light more than a thousandth apart.
fn apart(a: &[f32], b: &[f32], n: usize) -> String {
    if a.iter().zip(b).all(|(p, q)| p.to_bits() == q.to_bits()) {
        return "same bits".into();
    }
    let far = |by: f32| (0..n).filter(|i| (0..3).any(|k| (a[i * 3 + k] - b[i * 3 + k]).abs() > by * b[i * 3 + k].abs())).count() as f64 * 100.0 / n as f64;
    let most = a[..n * 3].iter().zip(&b[..n * 3]).map(|(p, q)| ((p - q).abs(), (p - q).abs() / q.abs().max(1e-6))).fold((0f32, 0f32), |m, d| (m.0.max(d.0), m.1.max(d.1)));
    format!("OTHER bits: {:.3} % of the pixels, {:.3} % by over a thousandth; the most {:.1e} of light, {:.1e} of a pixel's own", far(0.0), far(1e-3), most.0, most.1)
}

/// The error of an image's bytes, root mean square, out of 255.
fn error(a: &[u8], b: &[u8]) -> f64 {
    let sum: f64 = a.chunks(4).zip(b.chunks(4)).flat_map(|(p, q)| (0..3).map(move |k| (p[k] as f64 - q[k] as f64).powi(2))).sum();
    (sum / (a.len() / 4 * 3) as f64).sqrt()
}

/// For each view and each version, one after the other again and again: the
/// best and the middle time of a sample, whole and while the view moves, and
/// whether the samples are the same bit for bit as the first version's
/// (MASSIF_SPEED_ROUNDS: how many times, 12; MASSIF_SPEED_SIZE: `1280x720`).
/// With MASSIF_SPEED_TRUTH=<samples>, how far each is from an image of that
/// many, by the first version, after 1, 2, 4… samples, as they are and
/// denoised. MASSIF_SNAPSHOT_DIR: the images.
#[test]
fn versions_side_by_side() {
    let Ok(views) = std::env::var("MASSIF_SPEED") else { return };
    let Some((device, queue)) = device() else { return };
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let number = |k: &str, or: u32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (rounds, truth) = (number("MASSIF_SPEED_ROUNDS", 12), number("MASSIF_SPEED_TRUTH", 0));
    let [w, h] = std::env::var("MASSIF_SPEED_SIZE").ok().and_then(|v| v.split_once('x').map(|(w, h)| [w.parse().unwrap(), h.parse().unwrap()])).unwrap_or([1280, 720]);
    let run = |cmd: wgpu::CommandBuffer| {
        let t = Instant::now();
        queue.submit([cmd]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let versions = versions();
    for name in VIEWS.into_iter().filter(|v| views == "all" || views.split(',').any(|n| n == *v)) {
        let Some(s) = scene(name, device.limits().max_texture_array_layers as usize) else { continue };
        eprintln!("{name}: {} chunks in {:.2} s", s.chunks.len(), s.build);
        let mut made = Vec::new();
        for (label, set) in &versions {
            // SAFETY: this test is run alone, and no thread reads the
            // environment meanwhile.
            unsafe { set.iter().for_each(|(k, v)| std::env::set_var(k, v)) };
            let t = Instant::now();
            let mut r = Renderer::new(&device, &queue, s.extent);
            let compiled = t.elapsed().as_secs_f64() * 1000.0;
            // SAFETY: as above.
            unsafe { set.iter().for_each(|(k, _)| std::env::remove_var(k)) };
            r.sea_level = s.sea;
            let t = Instant::now();
            r.sync_materials(&s.materials);
            let textures = t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            assert!(r.put(s.chunks.clone()));
            r.flush();
            r.resize(w, h);
            let put = t.elapsed().as_secs_f64() * 1000.0;
            let first = run(r.render(&s.camera, &s.light, false).unwrap());
            eprintln!("  {label}: pipelines {compiled:.0} ms, textures {textures:.0} ms, chunks {put:.0} ms, first sample {first:.0} ms");
            // Four samples of the same seeds.
            r.reseed(1);
            for _ in 0..4 {
                run(r.render(&s.camera, &s.light, false).unwrap());
            }
            let got = r.read_samples().unwrap();
            let same: Vec<f32> = [got.color, got.albedo, got.normal, got.depth].concat();
            made.push((label, r, same, Vec::new(), Vec::new()));
        }
        for _ in 0..rounds {
            for (_, r, _, still, moving) in &mut made {
                r.reseed(1);
                still.push(run(r.render(&s.camera, &s.light, false).unwrap()));
                moving.push(run(r.render(&s.camera, &s.light, true).unwrap()));
            }
        }
        let first = made[0].2.clone();
        for (label, _, same, still, moving) in &mut made {
            still.sort_by(f64::total_cmp);
            moving.sort_by(f64::total_cmp);
            let m = rounds as usize / 2;
            eprintln!("  {label}: a sample {:.1} ms best, {:.1} middle; moving {:.1} best, {:.1} middle; {}", still[0], still[m], moving[0], moving[m], apart(same, &first, (w * h) as usize));
        }
        if truth > 0 {
            let r = &mut made[0].1;
            r.reseed(1_000_000);
            while r.samples < truth {
                run(r.render(&s.camera, &s.light, false).unwrap());
            }
            let right = r.read_image().unwrap().2;
            let save = |file: String, rgba: &[u8]| {
                if let Some(dir) = &dir {
                    image::save_buffer(dir.join(file), rgba, w, h, image::ColorType::Rgba8).unwrap();
                }
            };
            save(format!("{name}-truth.png"), &right);
            for (label, r, ..) in &mut made {
                r.reseed(1);
                let mut line = String::new();
                for n in [1u32, 2, 4, 8, 16, 32, 64] {
                    while r.samples < n {
                        run(r.render(&s.camera, &s.light, false).unwrap());
                    }
                    let raw = r.read_image().unwrap().2;
                    let (tone, mut got) = (s.light.tone(), r.read_samples().unwrap());
                    let mut ai = f64::NAN;
                    if oidn::available() {
                        oidn::denoise(&mut got.color, Some(&got.albedo), Some(&got.normal), w as usize, h as usize).unwrap();
                        let clean = tone.map(&got.color);
                        ai = error(&clean, &right);
                        save(format!("{name}-{label}-{n:02}-oidn.png"), &clean);
                    }
                    line += &format!(" {n}: {:.2} ({ai:.2})", error(&raw, &right));
                    save(format!("{name}-{label}-{n:02}.png"), &raw);
                }
                eprintln!("  {label}: error after samples (and Open Image Denoise):{line}");
            }
        }
    }
}

/// The way of a frame of a film from the graphics card to its file, step by
/// step, at 1920 × 1080 (MASSIF_SPEED_OUT): the best of ten of each.
#[test]
fn what_a_frame_takes_on_its_way_out() {
    if std::env::var_os("MASSIF_SPEED_OUT").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let s = scene("hall", device.limits().max_texture_array_layers as usize).unwrap();
    let mut r = Renderer::new(&device, &queue, s.extent);
    r.sync_materials(&s.materials);
    assert!(r.put(s.chunks));
    r.resize(1920, 1080);
    for _ in 0..4 {
        queue.submit([r.render(&s.camera, &s.light, false).unwrap()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    let mut best = [f64::MAX; 6];
    let mut anew = f64::MAX;
    for _ in 0..10 {
        let mut t = Instant::now();
        let mut lap = |k: usize| {
            best[k] = best[k].min(t.elapsed().as_secs_f64() * 1000.0);
            t = Instant::now();
        };
        let asked = r.ask_samples().unwrap();
        lap(0);
        let mut got = asked.take().unwrap();
        lap(1);
        if oidn::available() {
            // Its filter made anew, then kept: the same image.
            let mut first = got.color.clone();
            let began = Instant::now();
            oidn::denoise(&mut first, Some(&got.albedo), Some(&got.normal), 1920, 1080).unwrap();
            anew = anew.min(began.elapsed().as_secs_f64() * 1000.0);
            oidn::denoise_next(&mut got.color.clone(), Some(&got.albedo), Some(&got.normal), 1920, 1080).unwrap();
            lap(5);
            oidn::denoise_next(&mut got.color, Some(&got.albedo), Some(&got.normal), 1920, 1080).unwrap();
            assert!(first == got.color, "denoised by a filter that served before, the image is the same");
        }
        lap(2);
        let rgba = got.tone.map(&got.color);
        lap(3);
        let mut png = Vec::new();
        image::write_buffer_with_format(&mut std::io::Cursor::new(&mut png), &rgba, 1920, 1080, image::ColorType::Rgba8, image::ImageFormat::Png).unwrap();
        lap(4);
    }
    let [asked, taken, clean, toned, written, _] = best;
    eprintln!("a frame of 1920 × 1080: asked {asked:.1} ms, read {taken:.1}, denoised {clean:.1} (its filter made anew: {anew:.1}), toned {toned:.1}, a PNG {written:.1}");
}

/// The first version of MASSIF_SPEED_AB at 64 samples beside the others at as
/// many as take as long (MASSIF_SPEED_PAIRS: the views), both denoised by Open
/// Image Denoise, against an image of MASSIF_SPEED_TRUTH samples: the error,
/// the squares of 12 pixels lost to the dark or lit where nothing is, the
/// fireflies, and what flickers over four frames of a short move. Their
/// images in MASSIF_SNAPSHOT_DIR.
#[test]
fn versions_in_the_same_time() {
    let Ok(views) = std::env::var("MASSIF_SPEED_PAIRS") else { return };
    let Some((device, queue)) = device() else { return };
    let dir = PathBuf::from(std::env::var_os("MASSIF_SNAPSHOT_DIR").expect("a folder"));
    let truth: u32 = std::env::var("MASSIF_SPEED_TRUTH").ok().and_then(|v| v.parse().ok()).unwrap_or(1500);
    let draw = |r: &mut Renderer, camera: &Camera, light: &Light, from: u32, n: u32| {
        r.reseed(from);
        let t = Instant::now();
        while r.samples < n {
            queue.submit([r.render(camera, light, false).unwrap()]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        t.elapsed().as_secs_f64() * 1000.0
    };
    let clean = |r: &mut Renderer, filter: bool| {
        let mut got = r.read_samples().unwrap();
        if filter {
            oidn::denoise(&mut got.color, Some(&got.albedo), Some(&got.normal), got.width as usize, got.height as usize).unwrap();
        }
        got.tone.map(&got.color)
    };
    let light_of = |p: &[u8]| p[0] as f64 * 0.21 + p[1] as f64 * 0.72 + p[2] as f64 * 0.07;
    for name in views.split(',') {
        let Some(s) = scene(name, device.limits().max_texture_array_layers as usize) else { continue };
        let mut made: Vec<(String, Renderer, f64, u32)> = versions().into_iter().map(|(label, set)| {
            // SAFETY: this test is run alone, and no thread reads the
            // environment meanwhile.
            unsafe { set.iter().for_each(|(k, v)| std::env::set_var(k, v)) };
            let mut r = Renderer::new(&device, &queue, s.extent);
            // SAFETY: as above.
            unsafe { set.iter().for_each(|(k, _)| std::env::remove_var(k)) };
            r.sea_level = s.sea;
            r.sync_materials(&s.materials);
            assert!(r.put(s.chunks.clone()));
            r.flush();
            (label, r, f64::MAX, 64)
        }).collect();
        for [w, h] in [[1920u32, 1080u32], [960, 540]] {
            made.iter_mut().for_each(|(_, r, best, _)| {
                r.resize(w, h);
                *best = f64::MAX;
            });
            for _ in 0..6 {
                for (_, r, best, _) in &mut made {
                    *best = best.min(draw(r, &s.camera, &s.light, 1, 8) / 8.0);
                }
            }
            let each = made[0].2;
            made.iter_mut().for_each(|m| m.3 = (64.0 * each / m.2).round().max(1.0) as u32);
            if w == 1920 {
                // The last version's, whose lamps settle sooner; the first's
                // says whether their light is the same in the end.
                let last = made.len() - 1;
                let long: Vec<Vec<f32>> = [0, last].map(|k| {
                    draw(&mut made[k].1, &s.camera, &s.light, 1_000_000, truth);
                    made[k].1.read_samples().unwrap().color
                }).into();
                let right = clean(&mut made[last].1, false);
                let light = |c: &[f32], x: u32, y: u32| (0..120 * 120).flat_map(|k| (0..3).map(move |i| (((y + k / 120) * w + x + k % 120) * 3 + i) as usize)).map(|i| c[i].min(4.0) as f64).sum::<f64>();
                let mut off: Vec<f64> = (0..h / 120).flat_map(|y| (0..w / 120).map(move |x| (x * 120, y * 120))).map(|(x, y)| light(&long[1], x, y) / light(&long[0], x, y).max(1e-9) - 1.0).collect();
                off.sort_by(f64::total_cmp);
                eprintln!("{name}: {truth} samples of each: light of the last to the first's by squares of 120 pixels, {:+.2} % to {:+.2} %, {:+.2} % the middle one", off[0] * 100.0, off[off.len() - 1] * 100.0, off[off.len() / 2] * 100.0);
                image::save_buffer(dir.join(format!("{name}-truth.png")), &right, w, h, image::ColorType::Rgba8).unwrap();
                for (label, r, each, n) in &mut made {
                    let took = draw(r, &s.camera, &s.light, 1, *n);
                    let got = clean(r, true);
                    image::save_buffer(dir.join(format!("{name}-{label}.png")), &got, w, h, image::ColorType::Rgba8).unwrap();
                    let (mut lost, mut false_lit) = (0, 0);
                    for y in (0..h - 11).step_by(12) {
                        for x in (0..w - 11).step_by(12) {
                            let mean = |a: &[u8]| (0..144).map(|k| light_of(&a[(((y + k / 12) * w + x + k % 12) * 4) as usize..])).sum::<f64>() / 144.0;
                            let by = mean(&got) - mean(&right);
                            lost += (by < -10.0) as u32;
                            false_lit += (by > 10.0) as u32;
                        }
                    }
                    let flies = got.chunks(4).zip(right.chunks(4)).filter(|(p, q)| light_of(p) - light_of(q) > 60.0).count();
                    eprintln!("{name}: {label}, {n} samples of {each:.1} ms, drawn in {:.2} s: error {:.2}, squares darker {lost}, lighter {false_lit}, fireflies {flies} pixels", took / 1000.0, error(&got, &right));
                }
            } else {
                // A step of a twentieth of a block a frame.
                let at = |k: usize| {
                    let mut c = s.camera;
                    c.eye[0] += k as f64 * 0.05;
                    c.eye[2] += k as f64 * 0.03;
                    c
                };
                let mut off: Vec<Vec<Vec<f64>>> = vec![Vec::new(); made.len()];
                for k in 0..4 {
                    draw(&mut made.last_mut().unwrap().1, &at(k), &s.light, 1_000_000, truth / 2);
                    let right = clean(&mut made.last_mut().unwrap().1, false);
                    for ((label, r, _, n), off) in made.iter_mut().zip(&mut off) {
                        draw(r, &at(k), &s.light, 1000 * (k as u32 + 1), *n);
                        let got = clean(r, true);
                        image::save_buffer(dir.join(format!("{name}-{label}-move-{k}.png")), &got, w, h, image::ColorType::Rgba8).unwrap();
                        off.push(got.chunks(4).zip(right.chunks(4)).map(|(p, q)| light_of(p) - light_of(q)).collect());
                    }
                }
                for ((label, ..), off) in made.iter().zip(&off) {
                    let sum: f64 = off.windows(2).flat_map(|f| f[0].iter().zip(&f[1]).map(|(a, b)| (a - b).powi(2))).sum();
                    eprintln!("{name}: {label}, over a short move at {w} × {h}: flicker {:.2}", (sum / (3 * w * h) as f64).sqrt());
                }
            }
        }
    }
}
