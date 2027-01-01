//! The renderer end to end: a map built into chunks, and path-traced on
//! the graphics card (MASSIF_SNAPSHOT_DIR: the images; MASSIF_PERF: the
//! timings; MASSIF_RENDER_WORLD: a map of yours, .massif or .world).

use super::*;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::world::World;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The Render takes the tiles built a few milliseconds a frame: when they are
/// all built before it has taken them (a small map, built while the shaders
/// were made), the builder is not finished until the last one is handed over.
#[test]
fn a_builder_is_finished_once_its_last_tile_is_taken() {
    let world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Flat, seed: 3, ..GenParams::default() });
    let tiles = map_source::tiles_by_distance(&world, 0, 0.0, 0.0);
    let mut builder = MapBuilder::start(world, 0, map_source::target_for(None), Arc::new(Materials::new(None, 64)), tiles);
    let started = Instant::now();
    while builder.progress() != (4, 4) {
        assert!(started.elapsed() < Duration::from_secs(120), "four tiles are built");
        std::thread::sleep(Duration::from_millis(5));
    }
    // The thread's own end, just after its last tile.
    std::thread::sleep(Duration::from_millis(200));
    let mut taken = 0;
    while !builder.finished() {
        assert!(started.elapsed() < Duration::from_secs(120), "the builder finishes");
        taken += builder.take().is_some() as usize;
    }
    assert_eq!(taken, 4, "every tile built is taken before the builder is finished");
}

#[test]
fn the_open_map_builds_into_chunks() {
    let world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    let target = map_source::target_for(None);
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    assert_eq!((extent.width, extent.depth), (16, 16));
    let materials = Arc::new(Materials::new(None, 64));
    let tiles = map_source::tiles_by_distance(&world, 0, 0.0, 0.0);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    assert!(builder.error().is_none(), "{:?}", builder.error());
    assert_eq!(built.len(), 4);
    let chunks: Vec<&scene::GpuChunk> = built.iter().flat_map(|b| &b.chunks).collect();
    assert_eq!(chunks.len(), 256);
    assert!(chunks.iter().all(|c| c.top > 0), "land everywhere");
    assert!(materials.len() > 3, "stone, grass, water and more");
    // The surface only: a few words a column (and a little more where the
    // large ore veins of the modern ores reach it).
    let bytes: usize = chunks.iter().map(|c| c.bytes()).sum();
    assert!(bytes < 256 * 256 * 4 * 17 / 16, "{bytes} bytes for 65,536 columns");
}

/// An object layer hidden in the Layers panel stands nowhere in the scene
/// (the Diorama, the Render side), as on the map and in the 3D view: a
/// forest of pillars twenty blocks high, shown, then hidden.
#[test]
fn hidden_object_layers_are_left_out_of_the_scene() {
    use massif_core::brush::{Brush, Profile};
    use massif_core::objects::{ObjectDef, ObjectLayerDef};
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, flat_height: 64.0, sea_level: 20, beaches: false, seed: 3, ..GenParams::default() });
    let pillar = world.registry.objects.len() as u32;
    world.registry.objects.push(ObjectDef::new("Pillar", [1, 20, 1], vec!["minecraft:air".into(), "minecraft:oak_log".into()], vec![1; 20]));
    let mut layer = ObjectLayerDef::new("Pillars", &[pillar], &world.registry);
    (layer.soil_only, layer.density, layer.spacing) = (false, 1.0, 8);
    let n = world.registry.add_object_layer(layer);
    let mut h = massif_core::History::default();
    h.begin("pillars", 0);
    massif_core::ops::paint_objects(&mut h.edit(&mut world, 0), &Brush { radius: 200.0, profile: Profile::Constant, strength: 1.0, ..Brush::default() }, 64.0, 64.0, n, 1);
    h.commit();
    let top = |world: &World| {
        let target = map_source::target_for(None);
        let mut builder = MapBuilder::start(world.clone(), 0, target, Arc::new(Materials::new(None, 64)), map_source::tiles_by_distance(world, 0, 0.0, 0.0));
        let built = builder.wait_all();
        assert!(builder.error().is_none(), "{:?}", builder.error());
        built.iter().flat_map(|b| &b.chunks).map(|c| c.top).max().unwrap_or(0)
    };
    let shown = top(&world);
    world.registry.object_layers[n as usize - 1].hidden = true;
    let hidden = top(&world);
    assert!(shown >= hidden + 15, "the pillars stand shown, and only then: {shown} shown, {hidden} hidden");
}

pub(crate) fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// Where the checks count on a graphics card (`MASSIF_NEEDS_GPU`, set on
/// GitHub's machines), there is one: without it, the tests that draw return
/// at once and would pass for nothing.
#[test]
fn a_graphics_card_is_there_when_counted_on() {
    if std::env::var_os("MASSIF_NEEDS_GPU").is_some() {
        assert!(device().is_some(), "no graphics card: the tests that draw did not run");
    }
}

pub(crate) fn load(path: &Path) -> World {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("world")) {
        massif_legacy::import_world(path, None).unwrap().0
    } else {
        massif_format::load(path).unwrap()
    }
}

/// The processor time of this process so far (none told on Windows).
#[cfg(not(unix))]
fn cpu_time() -> Duration {
    Duration::ZERO
}

/// The processor time of this process so far.
#[cfg(unix)]
fn cpu_time() -> Duration {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: getrusage fills the struct it is given.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
    let u = unsafe { usage.assume_init() };
    let t = |v: libc::timeval| Duration::from_secs(v.tv_sec as u64) + Duration::from_micros(v.tv_usec as u64);
    t(u.ru_utime) + t(u.ru_stime)
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1 << 20) as f64
}

#[test]
fn a_map_path_traced() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let perf = std::env::var_os("MASSIF_PERF").is_some();
    if dir.is_none() && !perf {
        return;
    }
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    if cat.is_none() {
        eprintln!("Minecraft is not installed here: flat colours");
    }
    let (world, name) = match std::env::var_os("MASSIF_RENDER_WORLD") {
        Some(p) => {
            let p = PathBuf::from(p);
            let name = p.file_stem().map(|s| s.to_string_lossy().replace(' ', "-")).unwrap_or_default();
            (load(&p), name)
        }
        None => (generate(&GenParams { tiles_x: 12, tiles_z: 12, landform: Landform::Hills, seed: 11, ..GenParams::default() }), "hills".to_owned()),
    };
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let center = extent.center();
    let mut tiles = map_source::tiles_by_distance(&world, 0, center[0], center[2]);
    // MASSIF_RENDER_TILES: only the nearest tiles of a huge map.
    if let Some(n) = std::env::var("MASSIF_RENDER_TILES").ok().and_then(|v| v.parse().ok()) {
        tiles.truncate(n);
    }
    let tile_count = tiles.len();
    let (wall, cpu) = (Instant::now(), cpu_time());
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    assert!(builder.error().is_none(), "{:?}", builder.error());
    let (build_wall, build_cpu) = (wall.elapsed(), cpu_time() - cpu);
    let chunk_bytes: usize = built.iter().flat_map(|b| &b.chunks).map(|c| c.bytes()).sum();
    let chunk_count: usize = built.iter().map(|b| b.chunks.len()).sum();

    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    let started = Instant::now();
    for b in built {
        assert!(r.put(b.chunks), "the scene fits the graphics card");
    }
    r.flush();
    queue.submit([]);
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let upload = started.elapsed();
    eprintln!(
        "{name}: {} × {} chunks, {tile_count} tiles built in {:.2} s ({:.1} s of processor), {chunk_count} chunks, {:.1} MB of trees, put on the card in {:.0} ms; {} materials",
        extent.width,
        extent.depth,
        build_wall.as_secs_f64(),
        build_cpu.as_secs_f64(),
        mb(chunk_bytes as u64),
        upload.as_secs_f64() * 1000.0,
        materials.len()
    );

    let ground = |x: f64, z: f64| r.surface(x, z).unwrap_or(sea);
    let span = extent.width.max(extent.depth) as f64 * 16.0;
    let fov = 50f32.to_radians();
    // Noon over the whole map; golden hour in haze halfway; a foggy
    // morning close up, the lens focused on the point looked at.
    let noon = Light { cloud_cover: 0.45, cloud_height: sea as f32 + 1200.0, cloud_thickness: 500.0, cloud_size: 1200.0, ..Light::default() };
    let mut golden = Light { haze: 4.0, exposure: 2.5, ..Light::default() };
    golden.set_time(18.8, 172.0, 45.0, 0.0);
    let mut morning = Light { fog: 0.02, fog_height: sea as f32 + 6.0, fog_falloff: 14.0, aperture: 0.6, focus: 48.0, ..Light::default() };
    morning.set_time(7.0, 172.0, 45.0, 0.0);
    let views = [
        ("whole", Camera::orbit([center[0], ground(center[0], center[2]), center[2]], 0.65, -0.55, span * 0.75, fov), noon),
        ("halfway", Camera::orbit([center[0], ground(center[0], center[2]), center[2]], 2.2, -0.35, 260.0, fov), golden),
        ("near", Camera::orbit([center[0] + 40.0, ground(center[0] + 40.0, center[2] - 30.0), center[2] - 30.0], 4.0, -0.22, 48.0, fov), morning),
        ("sky", Camera::orbit([center[0], ground(center[0], center[2]) + 30.0, center[2]], 2.6, 0.12, 60.0, fov), noon),
        // Low over the sea by the west edge, toward the land, late in the day.
        ("water", Camera::orbit([extent.x0 as f64 * 16.0 + span * 0.12, sea + 1.0, center[2]], 1.35, -0.12, 30.0, fov), {
            let mut l = Light { haze: 2.0, exposure: 1.4, ..Light::default() };
            l.set_time(17.5, 172.0, 45.0, 0.0);
            l
        }),
    ];
    let (w, h) = (1280, 720);
    r.resize(w, h);
    for (view, camera, light) in views {
        // The first frame waits for the shader to be made.
        r.restart();
        let frame = |r: &mut Renderer, coarse: bool| {
            let t = Instant::now();
            let cmd = r.render(&camera, &light, coarse).unwrap();
            queue.submit([cmd]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            t.elapsed()
        };
        frame(&mut r, false);
        let mut moving: Vec<Duration> = (0..8).map(|_| frame(&mut r, true)).collect();
        r.restart();
        let mut still: Vec<Duration> = (0..16).map(|_| frame(&mut r, false)).collect();
        moving.sort();
        still.sort();
        let spp = if perf { 256 } else { 64 };
        let t = Instant::now();
        while r.samples < spp {
            frame(&mut r, false);
        }
        let converge = t.elapsed();
        let rays = |d: Duration| (w * h) as f64 / d.as_secs_f64() / 1e6;
        eprintln!(
            "  {view}: a sample a pixel at {w}×{h}: {:.1} ms best, {:.1} ms middle ({:.0} M samples/s); moving (a quarter of the pixels): {:.1} ms; {spp} samples in {:.2} s",
            still[0].as_secs_f64() * 1000.0,
            still[still.len() / 2].as_secs_f64() * 1000.0,
            rays(still[0]),
            moving[0].as_secs_f64() * 1000.0,
            converge.as_secs_f64()
        );
        if let Some(dir) = &dir {
            let (iw, ih, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("render-{name}-{view}.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
            // Something was drawn: not one colour throughout.
            let first = &rgba[..4];
            assert!(rgba.chunks(4).any(|p| p != first), "{view}: a blank image");
        }
    }
    let m = r.memory();
    eprintln!("  on the graphics card: scene {:.1} MB, textures {:.1} MB, image {:.1} MB", mb(m.scene), mb(m.textures), mb(m.image));
}

/// Each of Render ▸ Look's ready-made skies over generated hills, seen
/// across the land toward the horizon (MASSIF_SNAPSHOT_DIR: the images,
/// `sky-<k>.png`; MASSIF_PERF: the time of a sample a pixel of each;
/// MASSIF_SKY_SPP: the samples, 128 by default).
#[test]
fn the_sky_presets() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let perf = std::env::var_os("MASSIF_PERF").is_some();
    if dir.is_none() && !perf {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, seed: 11, ..GenParams::default() });
    let sea = world.meta.sea_level as f32;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let center = extent.center();
    let tiles = map_source::tiles_by_distance(&world, 0, center[0], center[2]);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea as f64;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.flush();
    let ground = r.surface(center[0], center[2]).unwrap_or(sea as f64);
    let camera = Camera::orbit([center[0], ground + 20.0, center[2]], 2.2, -0.16, 320.0, 55f32.to_radians());
    let spp: u32 = std::env::var("MASSIF_SKY_SPP").ok().and_then(|v| v.parse().ok()).unwrap_or(128);
    let (w, h) = (960, 540);
    r.resize(w, h);
    for k in 0..crate::camera::SKY_PRESETS {
        let (hour, mut light) = crate::camera::sky_preset(k, &Light::default(), sea, sea);
        light.set_time(hour, 172.0, 45.0, 0.0);
        r.restart();
        let mut frames = Vec::new();
        while r.samples < spp {
            let t = Instant::now();
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            frames.push(t.elapsed());
        }
        frames.sort();
        eprintln!("  sky {k}: a sample a pixel at {w}×{h}: {:.1} ms best, {:.1} ms middle", frames[0].as_secs_f64() * 1000.0, frames[frames.len() / 2].as_secs_f64() * 1000.0);
        if let Some(dir) = &dir {
            let (iw, ih, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("sky-{k}.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
            // And toward the sun, a little to its side.
            let facing = Camera::orbit([center[0], ground + 20.0, center[2]], light.sun_azimuth + 0.45, -0.1, 320.0, 55f32.to_radians());
            r.restart();
            while r.samples < spp {
                let cmd = r.render(&facing, &light, false).unwrap();
                queue.submit([cmd]);
            }
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let (iw, ih, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("sky-{k}-sun.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
        }
    }
}

/// A lake alone in the open with a fall of water over it: the fall has
/// white threads and froth about its foot, the lake none anywhere else
/// (MASSIF_SNAPSHOT_DIR: the image).
#[test]
fn a_fall_froths_and_still_water_does_not() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let materials = Materials::new(cat, device.limits().max_texture_array_layers as usize);
    let water = |l: &str| materials.id("minecraft:water", &[("level", l)]);
    let (rock, still, fall) = (materials.id("minecraft:deepslate", &[]), water("0"), water("8"));
    assert_ne!(still, fall);
    // Scene y: rock up to 16, water to 32; a fall two blocks wide in the
    // middle of the chunk at 1, 1.
    let mut column = Box::new([0u16; VOLUME]);
    for y in 0..14 {
        (column[(y * 16 + 8) * 16 + 7], column[(y * 16 + 8) * 16 + 8]) = (fall, fall);
    }
    let mut patch = Patch::new(0, 0, 4, 4, 4);
    for (cx, cz) in (0..16).map(|i| (i % 4, i / 4)) {
        let over = if (cx, cz) == (1, 1) { Section::Mixed(column.clone()) } else { Section::EMPTY };
        patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Uniform(rock), Section::Uniform(still), over, Section::EMPTY] });
    }
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 4, depth: 4, min_y: 0, sections: 4 });
    r.sea_level = -10.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let mut noon = Light { exposure: 1.0, haze: 0.0, cloud_cover: 0.0, sea: false, ..Light::default() };
    noon.set_time(12.0, 172.0, 45.0, 0.0);
    // From above, at a slant: the fall in the middle.
    let camera = Camera::orbit([24.0, 34.0, 24.5], 0.4, -0.9, 34.0, 50f32.to_radians());
    r.resize(200, 120);
    while r.samples < 96 {
        let cmd = r.render(&camera, &noon, false).unwrap();
        queue.submit([cmd]);
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let (w, h, rgba) = r.read_image().unwrap();
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        image::save_buffer(dir.join("render-fall.png"), &rgba, w, h, image::ColorType::Rgba8).unwrap();
    }
    let light = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; (rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32) / 3 };
    let of = |xs: std::ops::Range<u32>, ys: std::ops::Range<u32>| -> Vec<u32> { ys.flat_map(|y| xs.clone().map(move |x| (x, y))).map(|(x, y)| light(x, y)).collect() };
    // (Water alone: the lake ends short of the picture's left edge.)
    let (lake, middle) = (of(40..80, 70..115), of(88..112, 25..65));
    let (calm, white) = (*lake.iter().max().unwrap(), *middle.iter().max().unwrap());
    eprintln!("lake at most {calm}, about the fall {white}");
    assert!(calm < 150 && white > calm + 30, "lake at most {calm}, about the fall {white}");
}

/// A lake of lava from right above: dark crust and bright veins, and no two
/// blocks of it alike, where one tile was repeated (MASSIF_SNAPSHOT_DIR: the
/// image).
#[test]
fn lava_has_crust_and_veins_and_no_tile_repeats() {
    use crate::chunk::{Chunk, Section};
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let materials = Materials::new(cat, device.limits().max_texture_array_layers as usize);
    let lava = materials.id("minecraft:lava", &[("level", "0")]);
    let mut patch = Patch::new(0, 0, 4, 4, 4);
    for (cx, cz) in (0..16).map(|i| (i % 4, i / 4)) {
        patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Uniform(lava), Section::EMPTY, Section::EMPTY, Section::EMPTY] });
    }
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 4, depth: 4, min_y: 0, sections: 4 });
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    // (Exposed as the Night look is.)
    let mut night = Light { exposure: 40.0, haze: 0.0, cloud_cover: 0.0, sea: false, ..Light::default() };
    night.set_time(0.0, 172.0, 45.0, 0.0);
    // (Straight down on 24 blocks by 24, ten pixels each.)
    let camera = Camera { eye: [32.0, 46.0, 32.0], yaw: 0.0, pitch: -1.5706, fov_y: 2.0 * (12.0f32 / 30.0).atan() };
    r.resize(240, 240);
    while r.samples < 48 {
        queue.submit([r.render(&camera, &night, false).unwrap()]);
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let (w, h, rgba) = r.read_image().unwrap();
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        image::save_buffer(dir.join("render-lava.png"), &rgba, w, h, image::ColorType::Rgba8).unwrap();
    }
    let light = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32 };
    let mut blocks: Vec<u32> = (0..576).map(|b| (0..100).map(|k| light(b % 24 * 10 + k % 10, b / 24 * 10 + k / 10)).sum::<u32>() / 300).collect();
    blocks.sort_unstable();
    let (cold, hot) = (blocks[57], blocks[518]);
    eprintln!("lava's blocks: a tenth under {cold}, a tenth over {hot}");
    assert!(hot > cold * 4 && hot > 50, "a tenth of the blocks under {cold}, a tenth over {hot}");
}

/// A sea 16 blocks deep over sand, seen at a slant with realistic water:
/// the sand is never seen bare through it (no pixel redder than blue). A ray
/// under the surface stopped at the next block of the surface layer (kept,
/// as it touches the air) as if it were the surface again, came out and
/// saw the sand bare: the Showcase map's sea was a pale veil, with its
/// edge where the sea around the map began (MASSIF_SNAPSHOT_DIR: the image).
#[test]
fn deep_water_is_seen_through_its_whole_depth() {
    use crate::chunk::{Chunk, Section};
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let materials = Materials::new(cat, device.limits().max_texture_array_layers as usize);
    let (sand, water) = (materials.id("minecraft:sand", &[]), materials.id("minecraft:water", &[("level", "0")]));
    // Scene y: sand up to 16, water from 16 to 32, air above.
    let mut patch = Patch::new(0, 0, 4, 4, 4);
    for cz in 0..4 {
        for cx in 0..4 {
            patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Uniform(sand), Section::Uniform(water), Section::EMPTY, Section::EMPTY] });
        }
    }
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 4, depth: 4, min_y: 0, sections: 4 });
    r.sea_level = 31.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let mut noon = Light { exposure: 1.6, haze: 0.0, cloud_cover: 0.0, ..Light::default() };
    noon.set_time(12.0, 172.0, 45.0, 0.0);
    let camera = Camera::orbit([32.0, 32.0, 32.0], 0.6, -0.2, 20.0, 40f32.to_radians());
    r.resize(160, 100);
    while r.samples < 64 {
        let cmd = r.render(&camera, &noon, false).unwrap();
        queue.submit([cmd]);
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let (w, h, rgba) = r.read_image().unwrap();
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        image::save_buffer(dir.join("render-deep-water.png"), &rgba, w, h, image::ColorType::Rgba8).unwrap();
    }
    // Water, and the sky it mirrors, are bluer than red; the sand seen
    // bare is yellow.
    let pixels = rgba.chunks(4).count();
    let sandy = rgba.chunks(4).filter(|p| p[0] as u32 > p[2] as u32 + 8).count();
    let share = sandy as f64 / pixels as f64;
    eprintln!("deep water: {:.1} % of the pixels redder than blue", share * 100.0);
    assert!(share < 0.01, "the sand shows through the water bare in {:.1} % of the image", share * 100.0);
}

/// Water, then lava, running down a block over flat sand, seen from right
/// above: its top goes down from the still one's to nothing without a wall,
/// where every running block was drawn full.
#[test]
fn a_running_fluid_goes_down_by_its_levels() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    for fluid in ["minecraft:water", "minecraft:lava"] {
        let materials = Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize);
        let sand = materials.id("minecraft:sand", &[]);
        let levels: Vec<u16> = (0..8).map(|l| materials.id(fluid, &[("level", &l.to_string())])).collect();
        // Still up to x 12, then a level less at each block; sand under.
        let mut upper = Box::new([crate::materials::AIR; VOLUME]);
        for z in 0..16 {
            for x in 0..16 {
                upper[z * 16 + x] = levels.get((x + 1usize).saturating_sub(5)).copied().unwrap_or(crate::materials::AIR);
            }
        }
        let mut patch = Patch::new(0, 0, 1, 1, 4);
        patch.put(Chunk { x: 0, z: 0, sections: vec![Section::Uniform(sand), Section::Mixed(upper), Section::EMPTY, Section::EMPTY] });
        let built = patch.build(&materials.classes(), &materials.lights());
        let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 1, depth: 1, min_y: 0, sections: 4 });
        r.sea_level = 0.0;
        r.sync_materials(&materials);
        assert!(r.put(built));
        r.flush();
        let mut noon = Light { haze: 0.0, cloud_cover: 0.0, ..Light::default() };
        noon.set_time(12.0, 172.0, 45.0, 0.0);
        let fov = 14f32.to_radians();
        let camera = Camera::orbit([8.0, 16.0, 8.0], 0.0, 0.001 - std::f32::consts::FRAC_PI_2, 60.0, fov);
        r.resize(200, 200);
        while r.samples < 8 {
            queue.submit([r.render(&camera, &noon, false).unwrap()]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let got = r.read_samples().unwrap();
        // How high it is over the sand along the middle of the image, both
        // ways: one goes down the slope.
        let high = |x: usize, y: usize| {
            let off = ((x as f32 - 99.5).hypot(y as f32 - 99.5)) / 100.0 * (fov / 2.0).tan();
            60.0 - got.depth[y * 200 + x] / (1.0 + off * off).sqrt()
        };
        let lines: [Vec<f32>; 2] = [(20..180).map(|k| high(k, 100)).collect(), (20..180).map(|k| high(100, k)).collect()];
        let span = |l: &[f32]| l.iter().copied().fold(f32::MIN, f32::max) - l.iter().copied().fold(f32::MAX, f32::min);
        let down = if span(&lines[0]) > span(&lines[1]) { &lines[0] } else { &lines[1] };
        let wall = down.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        eprintln!("{fluid}: down {:.2} blocks, {wall:.2} at most between two pixels", span(down));
        assert!((0.85..1.1).contains(&span(down)), "{fluid} goes down {:.2} blocks", span(down));
        assert!(wall < 0.2, "{fluid} goes down {wall:.2} of a block at once");
    }
}

/// A night lit by its own blocks: a courtyard of 4 × 4 chunks, glowstone
/// and a sea lantern on the ground, torches on the walls (not drawn yet,
/// their light only), a redstone torch (MASSIF_SNAPSHOT_DIR: the image).
#[test]
fn a_night_lit_by_its_blocks() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::scene::Patch;
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    if dir.is_none() && std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let materials = Materials::new(cat, device.limits().max_texture_array_layers as usize);
    let id = |name: &str, props: &[(&str, &str)]| materials.id(name, props);
    let (grass, bricks, glowstone, lantern, torch, redstone, cobble) = (
        id("minecraft:grass_block", &[]),
        id("minecraft:stone_bricks", &[]),
        id("minecraft:glowstone", &[]),
        id("minecraft:sea_lantern", &[]),
        id("minecraft:wall_torch", &[("facing", "south")]),
        id("minecraft:redstone_torch", &[("lit", "true")]),
        id("minecraft:cobblestone", &[]),
    );
    // Scene y: ground up to 16, walls 4 high around the middle.
    let mut patch = Patch::new(0, 0, 4, 4, 4);
    for cz in 0..4 {
        for cx in 0..4 {
            let mut lower = Box::new([cobble; VOLUME]);
            for z in 0..16 {
                for x in 0..16 {
                    lower[(15 * 16 + z) * 16 + x] = grass;
                }
            }
            let mut upper = Box::new([crate::materials::AIR; VOLUME]);
            let mut put = |x: i32, y: i32, z: i32, m: u16| {
                let (lx, lz) = (x - cx * 16, z - cz * 16);
                if (0..16).contains(&lx) && (0..16).contains(&lz) {
                    upper[((y as usize) * 16 + lz as usize) * 16 + lx as usize] = m;
                }
            };
            for k in 20..44 {
                for y in 0..4 {
                    // Walls around a yard from 20 to 43, a gap in the south.
                    put(k, y, 20, bricks);
                    put(20, y, k, bricks);
                    put(43, y, k, bricks);
                    if !(30..34).contains(&k) {
                        put(k, y, 43, bricks);
                    }
                }
            }
            put(26, 0, 26, glowstone);
            put(37, 0, 30, lantern);
            put(32, 2, 21, torch);
            put(21, 2, 36, torch);
            put(40, 0, 38, redstone);
            patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Mixed(lower), Section::Mixed(upper), Section::EMPTY, Section::EMPTY] });
        }
    }
    let built = patch.build(&materials.classes(), &materials.lights());
    let extent = Extent { x0: 0, z0: 0, width: 4, depth: 4, min_y: 0, sections: 4 };
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = 0.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    assert_eq!(r.light_count(), 5, "the glowstone, the lantern, two torches, the redstone torch");
    let mut night = Light { exposure: 32.0, ..Light::default() };
    night.set_time(23.0, 172.0, 45.0, 0.0);
    let camera = Camera::orbit([32.0, 16.5, 31.0], 3.4, -0.55, 30.0, 55f32.to_radians());
    r.resize(960, 600);
    let t = Instant::now();
    while r.samples < 256 {
        let cmd = r.render(&camera, &night, false).unwrap();
        queue.submit([cmd]);
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    eprintln!("night: 256 samples at 960×600 in {:.2} s", t.elapsed().as_secs_f64());
    if let Some(dir) = &dir {
        let (w, h, rgba) = r.read_image().unwrap();
        image::save_buffer(dir.join("render-night.png"), &rgba, w, h, image::ColorType::Rgba8).unwrap();
    }
}

/// Blocks drawn by their models, up close in the afternoon: stairs, slabs,
/// a fence, a wall, panes, a door, plants, torches, a lantern, snow
/// layers, a carpet, rails, a potted flower, a campfire
/// (MASSIF_SNAPSHOT_DIR: the image).
#[test]
fn models_up_close() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::scene::Patch;
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    if dir.is_none() && std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let Some(Ok(cat)) = massif_assets::load_newest() else {
        eprintln!("Minecraft is not installed here: skipping");
        return;
    };
    let materials = Materials::new(Some(Arc::new(cat)), device.limits().max_texture_array_layers as usize);
    let id = |name: &str, props: &[(&str, &str)]| materials.id(&format!("minecraft:{name}"), props);
    let grass = id("grass_block", &[("snowy", "false")]);
    let bricks = id("stone_bricks", &[]);
    let mut blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
    let mut put = |x: i32, y: i32, z: i32, m: u16| blocks.push((x, y, z, m));
    for x in 4..9 {
        put(x, 0, 4, id("oak_stairs", &[("facing", "north"), ("half", "bottom"), ("shape", "straight"), ("waterlogged", "false")]));
        put(x, 0, 6, id("stone_slab", &[("type", "bottom"), ("waterlogged", "false")]));
        put(x, 1, 7, id("stone_slab", &[("type", "top"), ("waterlogged", "false")]));
    }
    put(9, 0, 4, id("oak_stairs", &[("facing", "west"), ("half", "bottom"), ("shape", "outer_right"), ("waterlogged", "false")]));
    for x in 11..17 {
        let (w, e) = (if x > 11 { "true" } else { "false" }, if x < 16 { "true" } else { "false" });
        put(x, 0, 4, id("oak_fence", &[("east", e), ("west", w), ("north", "false"), ("south", "false"), ("waterlogged", "false")]));
    }
    for z in 8..14 {
        let (n, s) = (if z > 8 { "low" } else { "none" }, if z < 13 { "low" } else { "none" });
        let up = if z == 8 || z == 13 { "true" } else { "false" };
        put(17, 0, z, id("cobblestone_wall", &[("north", n), ("south", s), ("east", "none"), ("west", "none"), ("up", up), ("waterlogged", "false")]));
    }
    for x in 4..10 {
        let (w, e) = (if x > 4 { "true" } else { "false" }, if x < 9 { "true" } else { "false" });
        put(x, 0, 12, id("glass_pane", &[("east", e), ("west", w), ("north", "false"), ("south", "false"), ("waterlogged", "false")]));
        put(x, 1, 12, id("glass_pane", &[("east", e), ("west", w), ("north", "false"), ("south", "false"), ("waterlogged", "false")]));
    }
    for y in 0..3 {
        put(12, y, 14, bricks);
        put(13, y, 14, bricks);
    }
    put(12, 1, 13, id("wall_torch", &[("facing", "north")]));
    put(13, 0, 13, id("ladder", &[("facing", "north"), ("waterlogged", "false")]));
    put(13, 1, 13, id("ladder", &[("facing", "north"), ("waterlogged", "false")]));
    put(10, 0, 8, id("torch", &[]));
    put(14, 0, 10, id("lantern", &[("hanging", "false"), ("waterlogged", "false")]));
    put(15, 0, 6, id("oak_door", &[("facing", "east"), ("half", "lower"), ("hinge", "left"), ("open", "false"), ("powered", "false")]));
    put(15, 1, 6, id("oak_door", &[("facing", "east"), ("half", "upper"), ("hinge", "left"), ("open", "false"), ("powered", "false")]));
    for (x, z) in [(2, 14), (3, 14), (2, 15), (3, 15)] {
        put(x, 0, z, id("snow", &[("layers", "3")]));
    }
    for (x, z) in [(6, 14), (7, 14), (6, 15), (7, 15)] {
        put(x, 0, z, id("red_carpet", &[]));
    }
    for z in 1..7 {
        put(1, 0, z, id("rail", &[("shape", "north_south"), ("waterlogged", "false")]));
    }
    put(10, 0, 11, id("potted_poppy", &[]));
    put(3, 0, 10, id("campfire", &[("facing", "north"), ("lit", "true"), ("signal_fire", "false"), ("waterlogged", "false")]));
    let plants = ["short_grass", "poppy", "dandelion", "cornflower", "fern", "short_grass", "oxeye_daisy", "short_grass"];
    for k in 0..40 {
        let (x, z) = ((k * 7 + 3) % 18 + 1, (k * 11 + 5) % 4 + 17);
        put(x, 0, z, id(plants[k as usize % plants.len()], &[]));
    }
    put(9, 0, 18, id("tall_grass", &[("half", "lower")]));
    put(9, 1, 18, id("tall_grass", &[("half", "upper")]));
    // 2 × 2 chunks: grass up to scene y 15, the blocks from 16.
    let mut patch = Patch::new(0, 0, 2, 2, 2);
    for cz in 0..2 {
        for cx in 0..2 {
            let mut lower = Box::new([grass; VOLUME]);
            for k in 0..VOLUME - 256 {
                lower[k] = id("dirt", &[]);
            }
            let mut upper = Box::new([crate::materials::AIR; VOLUME]);
            for &(x, y, z, m) in &blocks {
                let (lx, lz) = (x - cx * 16, z - cz * 16);
                if (0..16).contains(&lx) && (0..16).contains(&lz) {
                    upper[((y as usize) * 16 + lz as usize) * 16 + lx as usize] = m;
                }
            }
            patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Mixed(lower), Section::Mixed(upper)] });
        }
    }
    let built = patch.build(&materials.classes(), &materials.lights());
    let extent = Extent { x0: 0, z0: 0, width: 2, depth: 2, min_y: 0, sections: 2 };
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = 0.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let mut light = Light { haze: 2.0, ..Light::default() };
    light.set_time(16.5, 172.0, 45.0, 0.0);
    let (w, h) = (1280, 800);
    r.resize(w, h);
    let mut rain = Light { wetness: 0.8, puddles: 0.55, puddle_size: 5.0, haze: 3.0, exposure: 1.6, ..Light::default() };
    rain.set_time(18.6, 172.0, 45.0, 0.0);
    for (name, camera, light) in [
        ("models", Camera::orbit([10.0, 16.5, 10.0], 3.0, -0.5, 17.0, 55f32.to_radians()), light),
        ("models-plants", Camera::orbit([9.0, 16.4, 18.0], 0.4, -0.25, 7.0, 55f32.to_radians()), light),
        ("models-rain", Camera::orbit([9.0, 16.2, 9.0], 3.6, -0.22, 13.0, 55f32.to_radians()), rain),
    ] {
        r.restart();
        let t = Instant::now();
        while r.samples < 256 {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        eprintln!("{name}: 256 samples at {w}×{h} in {:.2} s", t.elapsed().as_secs_f64());
        if let Some(dir) = &dir {
            let (iw, ih, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("render-{name}.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
        }
    }
}

/// A zip of `(name, bytes)` stored as they are (no compression, no CRC:
/// the reader needs neither), for a resource pack made in a test.
pub(crate) fn stored_zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    for (name, data) in files {
        let at = out.len() as u32;
        le32(&mut out, 0x0403_4b50);
        for x in [20u16, 0, 0, 0, 0] {
            le16(&mut out, x);
        }
        for x in [0u32, data.len() as u32, data.len() as u32] {
            le32(&mut out, x);
        }
        le16(&mut out, name.len() as u16);
        le16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        le32(&mut central, 0x0201_4b50);
        for x in [20u16, 20, 0, 0, 0, 0] {
            le16(&mut central, x);
        }
        for x in [0u32, data.len() as u32, data.len() as u32] {
            le32(&mut central, x);
        }
        for x in [name.len() as u16, 0, 0, 0, 0] {
            le16(&mut central, x);
        }
        le32(&mut central, 0);
        le32(&mut central, at);
        central.extend_from_slice(name.as_bytes());
    }
    let (dir_at, dir_len, count) = (out.len() as u32, central.len() as u32, files.len() as u16);
    out.extend_from_slice(&central);
    le32(&mut out, 0x0605_4b50);
    for x in [0u16, 0, count, count] {
        le16(&mut out, x);
    }
    le32(&mut out, dir_len);
    le32(&mut out, dir_at);
    le16(&mut out, 0);
    out
}

fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(f(x, y)));
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Shine and relief from a LabPBR pack, metals and polished stone, wet
/// ground at sunset (MASSIF_SNAPSHOT_DIR: the image).
#[test]
fn pbr_and_metals() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::scene::Patch;
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    if dir.is_none() && std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let Some(Ok(cat)) = massif_assets::load_newest() else { return };
    // Stone bricks with mortar: bricks of 8 × 4 pixels, their edges bent
    // out, smooth bricks and rough mortar.
    let mortar = |x: u32, y: u32| y % 4 == 3 || (x + if (y / 4).is_multiple_of(2) { 0 } else { 4 }) % 8 == 7;
    let normal = png(16, 16, |x, y| {
        if mortar(x, y) {
            [128, 128, 200, 255]
        } else {
            let (dx, dy) = (if x % 8 == 0 { -40i32 } else { 0 }, if y % 4 == 0 { -40i32 } else { 0 });
            [(128 + dx) as u8, (128 + dy) as u8, 255, 255]
        }
    });
    let specular = png(16, 16, |x, y| if mortar(x, y) { [20, 10, 0, 255] } else { [210, 18, 0, 255] });
    let pack = stored_zip(&[("assets/minecraft/textures/block/stone_bricks_n.png", normal), ("assets/minecraft/textures/block/stone_bricks_s.png", specular)]);
    let archives = vec![massif_assets::zip::Archive::open(&cat.source).unwrap(), massif_assets::zip::Archive::from_bytes(pack).unwrap()];
    let library = crate::models::Library::of_archives(archives);
    let materials = Materials::with_library(Some(Arc::new(cat)), Some(library), device.limits().max_texture_array_layers as usize);
    let id = |name: &str| materials.id(&format!("minecraft:{name}"), &[]);
    let (floor, bricks, gold, iron, copper, glass, quartz) = (id("polished_andesite"), id("stone_bricks"), id("gold_block"), id("iron_block"), id("copper_block"), id("glass"), id("quartz_block"));
    assert!(materials.pbr().is_some(), "the pack's maps were read");
    let mut patch = Patch::new(0, 0, 2, 2, 2);
    for cz in 0..2 {
        for cx in 0..2 {
            let lower = Box::new([floor; VOLUME]);
            let mut upper = Box::new([crate::materials::AIR; VOLUME]);
            let mut put = |x: i32, y: i32, z: i32, m: u16| {
                let (lx, lz) = (x - cx * 16, z - cz * 16);
                if (0..16).contains(&lx) && (0..16).contains(&lz) {
                    upper[((y as usize) * 16 + lz as usize) * 16 + lx as usize] = m;
                }
            };
            for k in 4..28 {
                for y in 0..5 {
                    put(k, y, 26, bricks);
                    put(26, y, k, bricks);
                }
            }
            for (k, m) in [gold, iron, copper, quartz, glass].into_iter().enumerate() {
                put(8 + k as i32 * 3, 0, 18, m);
                put(8 + k as i32 * 3, 1, 18, m);
            }
            patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Mixed(lower), Section::Mixed(upper)] });
        }
    }
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 2, depth: 2, min_y: 0, sections: 2 });
    r.sea_level = 0.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let mut light = Light { haze: 3.0, exposure: 1.8, wetness: 0.35, ..Light::default() };
    light.set_time(18.9, 172.0, 45.0, 120.0);
    r.resize(1280, 800);
    let camera = Camera::orbit([18.0, 17.5, 20.0], 3.6, -0.2, 16.0, 55f32.to_radians());
    let t = Instant::now();
    while r.samples < 384 {
        let cmd = r.render(&camera, &light, false).unwrap();
        queue.submit([cmd]);
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    eprintln!("pbr: 384 samples at 1280×800 in {:.2} s", t.elapsed().as_secs_f64());
    if let Some(dir) = &dir {
        let (w, h, rgba) = r.read_image().unwrap();
        image::save_buffer(dir.join("render-pbr.png"), &rgba, w, h, image::ColorType::Rgba8).unwrap();
    }
}

/// A catalogue of a mod's blocks that are not whole ones, for a mod made in a
/// test.
fn a_mod_of(ids: &[&str]) -> massif_assets::Catalogue {
    let block = |id: &&str| massif_assets::Block {
        id: id.to_string(),
        name: id.to_string(),
        top: None,
        side: None,
        bottom: None,
        overlay: None,
        top_tint: massif_assets::Tint::None,
        side_tint: massif_assets::Tint::None,
        full_cube: false,
        translucent: false,
        tall: false,
        color: [128; 3],
        side_color: [128; 3],
        category: massif_assets::Category::Plants,
        cross: false,
        properties: Vec::new(),
    };
    massif_assets::Catalogue { version: "1.21.1".into(), source: PathBuf::new(), blocks: ids.iter().map(block).collect(), textures: Default::default(), mods: Vec::new(), skipped: Vec::new(), definitions: Default::default(), registered: Default::default(), biomes: Vec::new(), colors: Default::default(), connected: Default::default(), stonecutting: Vec::new(), state_properties: Default::default(), turns: Default::default() }
}

/// A pack's texture larger than the game's keeps its pixels when the pack has
/// LabPBR maps too, and the maps are still read: plates of stripes a 64th of a
/// block wide, which 16 pixels would blend into one grey, and the same with a
/// map that makes them glow, seen by night.
#[test]
fn a_fine_texture_with_maps_stays_fine() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::models::Library;
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let shot = |maps: bool, hour: f32| {
        let model = br##"{"textures":{"all":"mod:block/lines"},"elements":[{"from":[0,0,0],"to":[16,8,16],"faces":{"up":{"texture":"#all"},"down":{"texture":"#all"}}}]}"##;
        let mut files = vec![
            ("assets/mod/blockstates/plate.json", br#"{"variants":{"":{"model":"mod:block/plate"}}}"#.to_vec()),
            ("assets/mod/models/block/plate.json", model.to_vec()),
            ("assets/mod/textures/block/lines.png", png(64, 64, |x, _| if x % 2 == 0 { [240, 240, 240, 255] } else { [10, 10, 10, 255] })),
        ];
        if maps {
            files.push(("assets/mod/textures/block/lines_n.png", png(64, 64, |_, _| [128, 128, 255, 255])));
            files.push(("assets/mod/textures/block/lines_s.png", png(64, 64, |_, _| [20, 10, 0, 250])));
        }
        let library = Library::of_archives(vec![massif_assets::zip::Archive::from_bytes(stored_zip(&files)).unwrap()]);
        let materials = Materials::with_library(Some(Arc::new(a_mod_of(&["mod:plate"]))), Some(library), device.limits().max_texture_array_layers as usize);
        let m = materials.id("mod:plate", &[]);
        assert_eq!((materials.pbr().is_some(), materials.fine_layers(0).0), (maps, 1));
        let mut blocks = Box::new([crate::materials::AIR; VOLUME]);
        blocks[..256].fill(m);
        let mut patch = Patch::new(0, 0, 1, 1, 1);
        patch.put(Chunk { x: 0, z: 0, sections: vec![Section::Mixed(blocks)] });
        let built = patch.build(&materials.classes(), &materials.lights());
        let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 1, depth: 1, min_y: 0, sections: 1 });
        r.sea_level = 0.0;
        r.sync_materials(&materials);
        assert!(r.put(built));
        r.flush();
        r.resize(256, 256);
        let mut light = Light::default();
        light.set_time(hour, 172.0, 45.0, 0.0);
        // A third of a block across: 12 pixels a stripe.
        let camera = Camera::orbit([8.5, 0.5, 8.5], 0.0, -1.5, 1.0, 19f32.to_radians());
        while r.samples < 32 {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let (_, _, rgba) = r.read_image().unwrap();
        let row: Vec<f32> = (64..192).map(|x| rgba[(128 * 256 + x) * 4 + 1] as f32).collect();
        let (lo, hi) = row.iter().fold((255.0f32, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        (hi - lo, row.iter().sum::<f32>() / row.len() as f32)
    };
    let (plain, mapped) = (shot(false, 12.0), shot(true, 12.0));
    let (dark, glows) = (shot(false, 0.0), shot(true, 0.0));
    eprintln!("contrast and mean: plain {plain:?}, with maps {mapped:?}; by night {dark:?}, {glows:?}");
    assert!(plain.0 > 60.0 && mapped.0 > 60.0, "the stripes show: {plain:?} {mapped:?}");
    assert!(glows.1 > dark.1 + 20.0, "the map's glow is read: {dark:?} {glows:?}");
}

/// A block whose state has several models (a mod's leaves, turned every way)
/// shows the one of its place in the map, as in the 3D View: here a field of
/// plates, red or blue, each of the colour `look_of_place` says. The scene does not
/// start at the map's origin.
#[test]
fn a_block_shows_the_look_of_its_place() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::models::{Library, look_of_place};
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let plate = |colour: &str| format!(r##"{{"textures":{{"all":"mod:block/{colour}"}},"elements":[{{"from":[0,0,0],"to":[16,8,16],"faces":{{"up":{{"texture":"#all"}},"down":{{"texture":"#all"}}}}}}]}}"##).into_bytes();
    let zip = stored_zip(&[
        ("assets/mod/blockstates/plate.json", br#"{"variants":{"":[{"model":"mod:block/red"},{"model":"mod:block/blue","y":90}]}}"#.to_vec()),
        ("assets/mod/models/block/red.json", plate("red")),
        ("assets/mod/models/block/blue.json", plate("blue")),
        ("assets/mod/textures/block/red.png", png(16, 16, |_, _| [220, 30, 30, 255])),
        ("assets/mod/textures/block/blue.png", png(16, 16, |_, _| [30, 30, 220, 255])),
    ]);
    let library = Library::of_archives(vec![massif_assets::zip::Archive::from_bytes(zip).unwrap()]);
    let cat = a_mod_of(&["mod:plate"]);
    let materials = Materials::with_library(Some(Arc::new(cat)), Some(library), device.limits().max_texture_array_layers as usize);
    let m = materials.id("mod:plate", &[]);
    let (x0, z0, min_y) = (3, -5, -64);
    let mut blocks = Box::new([crate::materials::AIR; VOLUME]);
    blocks[..256].fill(m);
    let mut patch = Patch::new(x0, z0, 1, 1, 1);
    patch.put(Chunk { x: x0, z: z0, sections: vec![Section::Mixed(blocks)] });
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0, z0, width: 1, depth: 1, min_y, sections: 1 });
    r.sea_level = min_y as f64;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let (w, h) = (256u32, 256u32);
    r.resize(w, h);
    let mut light = Light::default();
    light.set_time(12.0, 172.0, 45.0, 0.0);
    let corner = [x0 as f64 * 16.0, min_y as f64, z0 as f64 * 16.0];
    let camera = Camera::orbit([corner[0] + 8.0, corner[1] + 0.5, corner[2] + 8.0], 0.0, -1.5, 60.0, 20f32.to_radians());
    while r.samples < 8 {
        let cmd = r.render(&camera, &light, false).unwrap();
        queue.submit([cmd]);
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let (_, _, rgba) = r.read_image().unwrap();
    let (basis, tan) = (camera.basis(), (camera.fov_y * 0.5).tan());
    let mut seen = [0; 2];
    for z in 0..16 {
        for x in 0..16 {
            let at = [x as f64 + 0.5, 0.5, z as f64 + 0.5];
            let d = glam::Vec3::from_array(std::array::from_fn(|k| (corner[k] + at[k] - camera.eye[k]) as f32));
            let far = d.dot(basis.forward) * tan;
            let px = ((0.5 + 0.5 * d.dot(basis.right) / far) * w as f32) as usize;
            let py = ((0.5 - 0.5 * d.dot(basis.up) / far) * h as f32) as usize;
            let p = &rgba[(py * w as usize + px) * 4..][..4];
            let look = look_of_place(corner[0] as i32 + x, min_y, corner[2] as i32 + z, 2);
            assert_eq!((p[2] > p[0]) as usize, look, "the plate at {x}, {z}: {p:?}");
            seen[look] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n > 80), "both looks, about as often: {seen:?}");
}

/// A model that reaches over the blocks around its own (a mod's tuft of
/// leaves) is drawn whole there: sheets of three blocks by three, square to
/// each axis, through the block before their own, their own and the one after,
/// each looked at from the front, at the corner of eight sections, of eight
/// bricks and inside a brick. What is beside the sheet shows nothing of it.
#[test]
fn a_model_is_whole_in_the_blocks_it_reaches() {
    use crate::chunk::{Chunk, Section, VOLUME};
    use crate::models::Library;
    use crate::scene::Patch;
    let Some((device, queue)) = device() else { return };
    let names: Vec<String> = (0..9).map(|k| format!("mod:sheet_{}_{}", ["x", "y", "z"][k / 3], k % 3)).collect();
    let mut files = vec![("assets/mod/textures/block/red.png".to_owned(), png(16, 16, |_, _| [230, 20, 20, 255]))];
    for (k, name) in names.iter().enumerate() {
        let (axis, name) = (k / 3, &name[4..]);
        let (mut from, mut to) = ([-16; 3], [32; 3]);
        from[axis] = [-8, 8, 24][k % 3];
        to[axis] = from[axis];
        let sides = [["east", "west"], ["up", "down"], ["south", "north"]][axis].map(|f| format!(r##""{f}":{{"texture":"#all","uv":[0,0,16,16]}}"##)).join(",");
        files.push((format!("assets/mod/blockstates/{name}.json"), format!(r#"{{"variants":{{"":{{"model":"mod:block/{name}"}}}}}}"#).into_bytes()));
        files.push((format!("assets/mod/models/block/{name}.json"), format!(r##"{{"textures":{{"all":"mod:block/red"}},"elements":[{{"from":{from:?},"to":{to:?},"faces":{{{sides}}}}}]}}"##).into_bytes()));
    }
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let library = Library::of_archives(vec![massif_assets::zip::Archive::from_bytes(stored_zip(&files)).unwrap()]);
    let cat = a_mod_of(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let materials = Materials::with_library(Some(Arc::new(cat)), Some(library), device.limits().max_texture_array_layers as usize);
    let sheets: Vec<u16> = names.iter().map(|n| materials.id(n, &[])).collect();
    assert!(sheets.iter().all(|&m| m != crate::materials::AIR));
    let min_y = 0;
    for axis in 0..3 {
        // Three rows, each of one place, with the three depths.
        let (across, up) = ([2, 0, 0][axis], [1, 2, 1][axis]);
        let stands: Vec<([i32; 3], usize)> = (0..9)
            .map(|k| {
                let (depth, mut at) = (k / 3, [0; 3]);
                (at[axis], at[across], at[up]) = ([16, 20, 18][k % 3], 16 * (depth as i32 + 1) + [0, 4, 2][k % 3], [16, 28, 38][k % 3]);
                (at, depth)
            })
            .collect();
        let mut patch = Patch::new(0, 0, 4, 4, 3);
        for (cx, cz) in (0..4).flat_map(|cx| (0..4).map(move |cz| (cx, cz))) {
            let mut sections = [(); 3].map(|_| Box::new([crate::materials::AIR; VOLUME]));
            for (at, depth) in stands.iter().filter(|(at, _)| at[0] / 16 == cx && at[2] / 16 == cz) {
                sections[at[1] as usize / 16][((at[1] % 16 * 16 + at[2] % 16) * 16 + at[0] % 16) as usize] = sheets[axis * 3 + depth];
            }
            patch.put(Chunk { x: cx, z: cz, sections: sections.map(Section::Mixed).into() });
        }
        patch.spread_models(&materials);
        let built = patch.build(&materials.classes(), &materials.lights());
        let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 4, depth: 4, min_y, sections: 3 });
        r.sea_level = min_y as f64;
        r.sync_materials(&materials);
        assert!(r.put(built));
        r.flush();
        let (w, h) = (384u32, 384u32);
        r.resize(w, h);
        let mut light = Light::default();
        light.set_time(12.0, 172.0, 45.0, 0.0);
        let (yaw, pitch) = [(std::f32::consts::FRAC_PI_2, 0.0), (0.0, -1.5), (0.0, 0.0)][axis];
        let mut middle = [18.0; 3];
        (middle[across], middle[up]) = (34.0, 27.0);
        let camera = Camera::orbit(middle, yaw, pitch, 100.0, 26f32.to_radians());
        while r.samples < 6 {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let (_, _, rgba) = r.read_image().unwrap();
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            image::save_buffer(dir.join(format!("render-sheets-{axis}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
        }
        let (basis, tan) = (camera.basis(), (camera.fov_y * 0.5).tan());
        for (at, depth) in stands {
            for (a, b) in (-2..=2i32).flat_map(|a| (-2..=2i32).map(move |b| (a, b))) {
                // The middle of the sheet's part in that block, or of where it
                // would go on.
                let mut p = at.map(|c| c as f64 + 0.5);
                p[axis] += depth as f64 - 1.0;
                p[across] += a as f64;
                p[up] += b as f64;
                let d = glam::Vec3::from_array(std::array::from_fn(|k| (p[k] - camera.eye[k]) as f32));
                let far = d.dot(basis.forward) * tan;
                let px = ((0.5 + 0.5 * d.dot(basis.right) / far) * w as f32) as usize;
                let py = ((0.5 - 0.5 * d.dot(basis.up) / far) * h as f32) as usize;
                // (Over a few pixels: so few samples leave noise.)
                let c: [u32; 3] = std::array::from_fn(|k| (0..25).map(|i| rgba[((py + i / 5 - 2) * w as usize + px + i % 5 - 2) * 4 + k] as u32).sum::<u32>() / 25);
                assert_eq!(c[0] > c[2] * 3 / 2, i32::max(a.abs(), b.abs()) < 2, "axis {axis}, the sheet of {at:?} ({depth}), {a}, {b} from its middle: {c:?}");
            }
        }
    }
}

/// The Diorama of the sample village, drawn straight from the floors
/// (MASSIF_SNAPSHOT_DIR: the images at several zooms, the surface and the
/// caves; MASSIF_PERF: the times to build and draw).
#[test]
fn the_diorama_draws_the_village() {
    use crate::diorama::{Builder, DioramaGpu, View, colours, far_layout, sample};
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    if cat.is_none() {
        eprintln!("Minecraft is not installed here: flat colours");
    }
    let world = std::env::var_os("MASSIF_DIORAMA_WORLD").map_or_else(sample::village, |p| load(Path::new(&p)));
    let tiles: Vec<massif_core::TilePos> = world.dims[0].ground().positions().collect();
    let (lo, hi) = tiles.iter().fold((tiles[0], tiles[0]), |(lo, hi), t| (massif_core::TilePos::new(lo.x.min(t.x), lo.z.min(t.z)), massif_core::TilePos::new(hi.x.max(t.x), hi.z.max(t.z))));
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let size = far_layout(tiles.len()).0 as usize;
    let started = Instant::now();
    let cpu = cpu_time();
    let mut builder = Builder::start(world, 0, map_source::target_for(cat.as_ref().map(|c| c.version.as_str())), materials.clone(), size).unwrap();
    builder.want(&tiles, true);
    let mut built = Vec::new();
    while built.len() < tiles.len() {
        built.push(builder.wait().expect("a tile"));
    }
    let (wall, thread) = (started.elapsed(), cpu_time() - cpu);
    let floors: usize = built.iter().map(|b| b.floors.len()).sum();
    eprintln!("diorama: {} tiles in {:.0} ms ({:.0} ms of processor, {:.1} a tile), {:.2} floors a column", tiles.len(), wall.as_secs_f64() * 1000.0, thread.as_secs_f64() * 1000.0, thread.as_secs_f64() * 1000.0 / tiles.len() as f64, floors as f64 / (tiles.len() * 16384) as f64);
    let mut gpu = DioramaGpu::new(&device, &queue, lo, hi, tiles.len(), builder.min_y);
    gpu.sync_materials(&materials);
    let views = materials.top_views();
    let water = materials.top_view(materials.id("minecraft:water", &[("level", "0")])).mean;
    let lava = materials.top_view(materials.id("minecraft:lava", &[("level", "0")])).mean;
    let by_tile: std::collections::HashMap<_, _> = built.iter().map(|b| (b.tile, b.floors.clone())).collect();
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let (vx, vz) = sample::VILLAGE;
    let shots: [(&str, [f64; 2], f32, Option<i32>); 6] = [
        ("village", [vx as f64, vz as f64], 1.0 / 8.0, None),
        ("houses", [vx as f64 - 20.0, vz as f64 - 20.0], 1.0 / 20.0, None),
        ("halfway", [vx as f64, vz as f64], 0.5, None),
        ("whole", [0.0, 0.0], 1.4, None),
        ("caves", [vx as f64, vz as f64], 1.0 / 3.0, Some(40)),
        ("caves-deep", [0.0, 0.0], 1.0, Some(10)),
    ];
    for (name, center, blocks_per_px, slice) in shots {
        for t in &tiles {
            let img = if slice.is_none() { by_tile[t].surface.clone() } else { colours(&by_tile[t], slice, size, &views, water, lava) };
            gpu.put_far(*t, &img);
        }
        let [w, h] = [1600u32, 1000];
        gpu.resize(w, h);
        let view = View { center, blocks_per_px, turn: 0, slice, background: [24, 24, 27], relief: 1.0 };
        let near = blocks_per_px <= 1.0;
        if near {
            let cx = |v: f64| (v / 128.0).floor() as i32;
            let (rx, rz) = ((w as f64 * blocks_per_px as f64 / 256.0).ceil() as i32 + 1, (h as f64 * blocks_per_px as f64 / 256.0).ceil() as i32 + 1);
            let mut wanted = Vec::new();
            for tz in cx(center[1]) - rz..=cx(center[1]) + rz {
                for tx in cx(center[0]) - rx..=cx(center[0]) + rx {
                    if by_tile.contains_key(&massif_core::TilePos::new(tx, tz)) {
                        wanted.push(massif_core::TilePos::new(tx, tz));
                    }
                }
            }
            for _ in 0..8 {
                gpu.put_near(&wanted, &|t| by_tile.get(&t).cloned(), slice);
            }
        }
        let mut best = Duration::MAX;
        for _ in 0..6 {
            let t = Instant::now();
            queue.submit([gpu.render(&view, near).unwrap()]);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            best = best.min(t.elapsed());
        }
        eprintln!("diorama {name}: {:.2} ms to draw {w} × {h} (best of 6)", best.as_secs_f64() * 1000.0);
        let (w, h, rgba) = gpu.read_image().unwrap();
        let mean: f64 = rgba.chunks(4).map(|p| (p[0] as f64 + p[1] as f64 + p[2] as f64) / 3.0).sum::<f64>() / (w * h) as f64;
        eprintln!("diorama {name}: mean brightness {mean:.0}");
        if let Some(dir) = &dir {
            image::save_buffer(dir.join(format!("diorama-gpu-{name}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}

/// The denoiser against the samples alone: the error of each image to a
/// reference of 1024 samples a pixel, after 1, 4, 16, 64 and 256 samples,
/// denoised and not; how many samples each takes to come within the error
/// of 256 raw samples; and what a denoising costs at 1920 × 1080
/// (MASSIF_SNAPSHOT_DIR: the images; MASSIF_PERF: the timings).
#[test]
fn the_denoiser_settles_the_image_sooner() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let perf = std::env::var_os("MASSIF_PERF").is_some();
    if dir.is_none() && !perf {
        return;
    }
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Hills, seed: 11, ..GenParams::default() });
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let center = extent.center();
    let tiles = map_source::tiles_by_distance(&world, 0, center[0], center[2]);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    let ground = r.surface(center[0], center[2]).unwrap_or(sea);
    // Among the hills late in the day, in haze: long shadows lit by the sky
    // and the land around, where the grain shows most.
    let camera = Camera::orbit([center[0], ground, center[2]], 2.2, -0.25, 60.0, 50f32.to_radians());
    let mut light = Light { haze: 3.0, exposure: 2.5, ..Light::default() };
    light.set_time(18.6, 172.0, 45.0, 0.0);
    let (w, h) = (960, 540);
    r.resize(w, h);
    let wait = |cmd: wgpu::CommandBuffer| {
        queue.submit([cmd]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    // Linear light of an image's sRGB bytes.
    let linear = |rgba: &[u8]| -> Vec<f32> { rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).map(|v| (v as f32 / 255.0).powf(2.2)).collect() };
    let error = |a: &[f32], b: &[f32]| (a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / a.len() as f32).sqrt();
    let save = |r: &Renderer, name: &str| {
        if let Some(dir) = &dir {
            let (iw, ih, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("denoise-{name}.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
        }
    };
    r.restart();
    while r.samples < 1024 {
        let cmd = r.render(&camera, &light, false).unwrap();
        wait(cmd);
    }
    let reference = linear(&r.read_image().unwrap().2);
    save(&r, "reference-1024");
    // The view moving: a ray for 2 × 2 pixels, raw and denoised.
    let cmd = r.render(&camera, &light, true).unwrap();
    wait(cmd);
    save(&r, "moving-raw");
    let moving_raw = error(&linear(&r.read_image().unwrap().2), &reference);
    let cmd = r.denoise(1.0).unwrap();
    wait(cmd);
    save(&r, "moving-denoised");
    eprintln!("  moving (a ray for 2 × 2 pixels): error {moving_raw:.4} raw, {:.4} denoised", error(&linear(&r.read_image().unwrap().2), &reference));
    // Every sample's error, raw and denoised.
    r.restart();
    let mut raw = Vec::new();
    let mut clean = Vec::new();
    // Open Image Denoise, where it is here: its error at the milestones.
    let mut intel = Vec::new();
    while r.samples < 256 {
        let cmd = r.render(&camera, &light, false).unwrap();
        wait(cmd);
        let n = r.samples;
        raw.push(error(&linear(&r.read_image().unwrap().2), &reference));
        if [1, 4, 16, 64, 256].contains(&n) {
            save(&r, &format!("{n:04}-raw"));
        }
        let cmd = r.denoise(1.0).unwrap();
        wait(cmd);
        clean.push(error(&linear(&r.read_image().unwrap().2), &reference));
        if [1, 4, 16, 64, 256].contains(&n) {
            save(&r, &format!("{n:04}-denoised"));
            if oidn::available() {
                let mut s = r.read_samples().unwrap();
                oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
                r.show_linear(&s.color, s.tone);
                intel.push((n, error(&linear(&r.read_image().unwrap().2), &reference)));
                save(&r, &format!("{n:04}-oidn"));
            }
        }
    }
    for (n, e) in &intel {
        eprintln!("  {n:>3} samples: error {e:.4} with Open Image Denoise");
    }
    for n in [1usize, 4, 16, 64, 256] {
        eprintln!("  {n:>3} samples: error {:.4} raw, {:.4} denoised", raw[n - 1], clean[n - 1]);
    }
    // How many samples, denoised, come within the error of so many raw.
    let first = |e: &[f32], goal: f32| e.iter().position(|&x| x <= goal).map_or(0, |k| k + 1);
    for n in [4usize, 16, 64] {
        eprintln!("  the error of {n} raw samples ({:.4}) reached after {} samples denoised", raw[n - 1], first(&clean, raw[n - 1]));
    }
    assert!(clean[3] < raw[3], "4 samples denoised are nearer the reference than raw");
    assert!(clean[15] < raw[15], "so are 16");
    // The cost of a denoising at 1920 × 1080, best of 20, at 1 sample a
    // pixel (the most passes); and of an empty submission, to take off.
    r.resize(1920, 1080);
    let cmd = r.render(&camera, &light, false).unwrap();
    wait(cmd);
    let empty = (0..20)
        .map(|_| {
            let t = Instant::now();
            wait(device.create_command_encoder(&Default::default()).finish());
            t.elapsed()
        })
        .min()
        .unwrap();
    let mut times: Vec<Duration> = (0..20)
        .map(|_| {
            let t = Instant::now();
            let cmd = r.denoise(1.0).unwrap();
            wait(cmd);
            t.elapsed().saturating_sub(empty)
        })
        .collect();
    let trace: Vec<Duration> = (0..10)
        .map(|_| {
            let t = Instant::now();
            let cmd = r.render(&camera, &light, false).unwrap();
            wait(cmd);
            t.elapsed()
        })
        .collect();
    times.sort();
    let best_trace = trace.iter().min().unwrap();
    if oidn::available() {
        let mut s = r.read_samples().unwrap();
        let t = Instant::now();
        let _ = r.read_samples().unwrap();
        let read = t.elapsed();
        let mut best = Duration::MAX;
        for _ in 0..5 {
            let mut c = s.color.clone();
            let t = Instant::now();
            oidn::denoise(&mut c, Some(&s.albedo), Some(&s.normal), 1920, 1080).unwrap();
            best = best.min(t.elapsed());
        }
        oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), 1920, 1080).unwrap();
        eprintln!("  at 1920 × 1080: Open Image Denoise {:.0} ms best of 5, reading the samples back {:.0} ms", best.as_secs_f64() * 1000.0, read.as_secs_f64() * 1000.0);
    }
    eprintln!("  at 1920 × 1080: a denoising {:.2} ms best, {:.2} ms middle; a sample {:.1} ms best", times[0].as_secs_f64() * 1000.0, times[10].as_secs_f64() * 1000.0, best_trace.as_secs_f64() * 1000.0);
}

/// The detailed grass: the village map's meadows path-traced with the
/// game's grass, then with blades of grass, at the grass's height and from
/// higher up, with what a sample costs each way at 1280 × 720
/// (MASSIF_SNAPSHOT_DIR: the images; MASSIF_PERF: the timings).
#[test]
fn blades_of_grass() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    let perf = std::env::var_os("MASSIF_PERF").is_some();
    if dir.is_none() && !perf {
        return;
    }
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = diorama::sample::village();
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let (vx, vz) = diorama::sample::VILLAGE;
    let (w, h) = (1280, 720);
    for blades in [false, true] {
        let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
        materials.set_blades(blades);
        let tiles = map_source::tiles_by_distance(&world, 0, vx as f64, vz as f64);
        let mut builder = MapBuilder::start(world.copy_unfrozen(), 0, target.clone(), materials.clone(), tiles);
        let built = builder.wait_all();
        let mut r = Renderer::new(&device, &queue, extent);
        r.sea_level = sea;
        r.sync_materials(&materials);
        for b in built {
            assert!(r.put(b.chunks));
        }
        let mut light = Light { haze: 1.5, ..Light::default() };
        light.set_time(15.5, 172.0, 45.0, 0.0);
        if let Some(n) = std::env::var("MASSIF_BLADES").ok().and_then(|v| v.parse().ok()) {
            light.grass_blades = n;
        }
        if let Some(n) = std::env::var("MASSIF_BOUNCES").ok().and_then(|v| v.parse().ok()) {
            light.bounces = n;
        }
        r.resize(w, h);
        let (mx, mz) = (vx as f64 + 80.0, vz as f64 + 60.0);
        let ground = r.surface(mx, mz).unwrap_or(sea);
        let views = [
            ("low", Camera::orbit([mx, ground + 1.4, mz], 0.8, -0.05, 18.0, 55f32.to_radians())),
            ("high", Camera::orbit([mx, ground, mz], 0.8, -0.45, 45.0, 50f32.to_radians())),
        ];
        for (view, camera) in views {
            r.restart();
            let mut times = Vec::new();
            while r.samples < 64 {
                let t = Instant::now();
                let cmd = r.render(&camera, &light, false).unwrap();
                queue.submit([cmd]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                times.push(t.elapsed());
            }
            times.sort();
            let name = if blades { "blades" } else { "blocks" };
            eprintln!("  grass as {name}, {view}: a sample {:.1} ms best, {:.1} ms middle", times[0].as_secs_f64() * 1000.0, times[times.len() / 2].as_secs_f64() * 1000.0);
            if let Some(dir) = &dir {
                let cmd = r.denoise(1.0).unwrap();
                queue.submit([cmd]);
                let (iw, ih, rgba) = r.read_image().unwrap();
                image::save_buffer(dir.join(format!("grass-{view}-{name}.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
            }
        }
    }
}

/// A wood's edge on the village map, leaves near and far, from among the
/// trees: what the anti-aliasing and the textures' filtering are for. Saved
/// after 16, 64 and 256 samples, raw and (where it is installed) through
/// Open Image Denoise (MASSIF_SNAPSHOT_DIR, with MASSIF_FOREST_TAG naming
/// the images: before and after a change).
#[test]
fn a_wood_s_edge() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let tag = std::env::var("MASSIF_FOREST_TAG").unwrap_or_default();
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = diorama::sample::village();
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let (vx, vz) = diorama::sample::VILLAGE;
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let tiles = map_source::tiles_by_distance(&world, 0, vx as f64, vz as f64);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    let mut light = Light { haze: 1.5, ..Light::default() };
    light.set_time(16.5, 172.0, 45.0, 0.0);
    r.resize(1280, 720);
    let (mx, mz) = (vx as f64 + 80.0, vz as f64 + 60.0);
    let ground = r.surface(mx, mz).unwrap_or(sea);
    let views = [("wood", Camera::orbit([mx, ground + 4.0, mz], 0.8, -0.02, 30.0, 55f32.to_radians())), ("far", Camera::orbit([mx, ground + 10.0, mz], 0.8, -0.12, 120.0, 40f32.to_radians()))];
    for (view, camera) in views {
        r.restart();
        while r.samples < 256 {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let n = r.samples;
            if [16, 64, 256].contains(&n) {
                let (w, h, rgba) = r.read_image().unwrap();
                image::save_buffer(dir.join(format!("forest-{view}-{n:03}-raw{tag}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
                if oidn::available() {
                    let mut s = r.read_samples().unwrap();
                    oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
                    image::save_buffer(dir.join(format!("forest-{view}-{n:03}-oidn{tag}.png")), &s.tone.map(&s.color), w, h, image::ColorType::Rgba8).unwrap();
                }
            }
        }
    }
}

/// The same image in each of Colour Management's views (and AgX's Punchy
/// and High Contrast looks), from one set of samples denoised where Open
/// Image Denoise is (MASSIF_SNAPSHOT_DIR: color-<view>.png).
#[test]
fn the_views_of_color_management() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = diorama::sample::village();
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let (vx, vz) = diorama::sample::VILLAGE;
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let tiles = map_source::tiles_by_distance(&world, 0, vx as f64, vz as f64);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    let mut light = Light { haze: 1.5, ..Light::default() };
    light.set_time(17.8, 172.0, 45.0, 0.0);
    r.resize(960, 540);
    let ground = r.surface(vx as f64, vz as f64).unwrap_or(sea);
    let camera = Camera::orbit([vx as f64 + 10.0, ground, vz as f64], 2.4, -0.3, 90.0, 50f32.to_radians());
    while r.samples < 128 {
        let cmd = r.render(&camera, &light, false).unwrap();
        queue.submit([cmd]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    let mut s = r.read_samples().unwrap();
    if oidn::available() {
        oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
    }
    let mut tones: Vec<(String, color::Tone)> = (0..color::VIEWS.len() as u32).map(|view| (color::VIEWS[view as usize].replace(' ', "-"), color::Tone { view, ..color::Tone::default() })).collect();
    tones.push(("AgX-Punchy".into(), color::Tone { look: 1, ..color::Tone::default() }));
    tones.push(("AgX-High-Contrast".into(), color::Tone { look: 4, ..color::Tone::default() }));
    for (name, tone) in tones {
        image::save_buffer(dir.join(format!("color-{name}.png")), &tone.map(&s.color), s.width, s.height, image::ColorType::Rgba8).unwrap();
    }
}

/// A render saved as an EXR keeps the light as traced: looking toward the
/// sun, the sky around it is far brighter than white, which a PNG clips.
#[test]
fn an_exr_keeps_the_light_brighter_than_white() {
    let Some((device, queue)) = device() else { return };
    let world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, seed: 3, ..GenParams::default() });
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(None);
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(None, device.limits().max_texture_array_layers as usize));
    let center = extent.center();
    let tiles = map_source::tiles_by_distance(&world, 0, center[0], center[2]);
    let built = MapBuilder::start(world, 0, target, materials.clone(), tiles).wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    let mut light = Light::default();
    light.set_time(16.0, 172.0, 45.0, 0.0);
    let ground = r.surface(center[0], center[2]).unwrap_or(sea);
    let camera = Camera { eye: [center[0], ground + 3.0, center[2]], yaw: light.sun_azimuth, pitch: light.sun_elevation * 0.8, fov_y: 60f32.to_radians() };
    r.resize(160, 90);
    while r.samples < 8 {
        let cmd = r.render(&camera, &light, false).unwrap();
        queue.submit([cmd]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    let s = r.read_samples().unwrap();
    let bytes = crate::exr::encode(&s, &s.color, true).unwrap();
    let dir = std::env::temp_dir().join(format!("massif-render-exr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sun.exr");
    std::fs::write(&path, bytes).unwrap();
    let back = massif_core::heightmap::read_exr(&path).unwrap();
    let brightest = back.data.iter().cloned().fold(0.0f32, f32::max);
    let over = back.data.iter().filter(|&&v| v > 1.0).count();
    eprintln!("  toward the sun: brightest {brightest:.1}, {over} of {} pixels above 1", back.data.len());
    assert!(brightest > 1.0 && over > 0, "the light above 1 where the sun is: {brightest}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A day's light judged by numbers (MASSIF_SNAPSHOT_DIR, MASSIF_DAY_TAG):
/// the village at 14:30 (Fair weather) and at 18:15 (Golden hour), a wood
/// at noon (Clear noon), AgX Punchy, each saved and measured: the shade's
/// brightness against the sunlit ground's (by a render without the sun),
/// the clipped pixels, and the glowing blocks' brightness and saturation
/// (by a render with neither sun nor sky).
#[test]
fn a_day_s_light_by_numbers() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let tag = std::env::var("MASSIF_DAY_TAG").unwrap_or_default();
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = diorama::sample::village();
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let (vx, vz) = diorama::sample::VILLAGE;
    let materials = Arc::new(Materials::new(cat.clone(), device.limits().max_texture_array_layers as usize));
    let tiles = map_source::tiles_by_distance(&world, 0, vx as f64, vz as f64);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), tiles);
    let built = builder.wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.resize(1280, 720);
    let lum = |c: &[f32]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let pass = |r: &mut Renderer, camera: &Camera, light: &Light, n: u32| {
        r.restart();
        while r.samples < n {
            let cmd = r.render(camera, light, false).unwrap();
            queue.submit([cmd]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        r.read_samples().unwrap()
    };
    let village = {
        let g = r.surface(vx as f64, vz as f64).unwrap_or(sea);
        Camera::orbit([vx as f64, g + 3.0, vz as f64], 0.8, -0.22, 75.0, 50f32.to_radians())
    };
    let wood = {
        let (mx, mz) = (vx as f64 + 80.0, vz as f64 + 60.0);
        let g = r.surface(mx, mz).unwrap_or(sea);
        Camera::orbit([mx, g + 4.0, mz], 0.8, -0.02, 30.0, 55f32.to_radians())
    };
    for (name, preset, camera) in [("village-1430", 1usize, village), ("village-1815", 2, village), ("village-2006", 3, village), ("wood-noon", 0, wood)] {
        let (hour, mut light) = crate::camera::sky_preset(preset, &Light::default(), sea as f32, sea as f32);
        light.set_time(hour, 172.0, 45.0, 0.0);
        light.look = 1;
        let full = pass(&mut r, &camera, &light, 128);
        let glow = pass(&mut r, &camera, &Light { sun_strength: 0.0, sky_strength: 0.0, moon: 0.0, cloud_cover: 0.0, ..light }, 16);
        let tone = light.tone();
        let shown = tone.map(&full.color);
        image::save_buffer(dir.join(format!("day-{name}{tag}.png")), &shown, full.width, full.height, image::ColorType::Rgba8).unwrap();
        let n = (full.width * full.height) as usize;
        // The light falling on each pixel's surface (its brightness over its
        // albedo's): the shade the lower of its two humps.
        let mut glows = Vec::new();
        let mut lit = Vec::new();
        let mut clipped = 0;
        for i in 0..n {
            let c = &full.color[i * 3..i * 3 + 3];
            let px = &shown[i * 4..i * 4 + 4];
            if px[..3].iter().any(|&v| v >= 254) {
                clipped += 1;
            }
            if full.depth[i] > 5000.0 {
                continue;
            }
            let l = lum(c);
            if lum(&glow.color[i * 3..i * 3 + 3]) > 0.6 * l && lum(&glow.color[i * 3..i * 3 + 3]) > 0.004 {
                let (mx, mn) = (px[..3].iter().copied().max().unwrap() as f32, px[..3].iter().copied().min().unwrap() as f32);
                glows.push((lum(&[px[0] as f32, px[1] as f32, px[2] as f32]) / 255.0, if mx > 0.0 { (mx - mn) / mx } else { 0.0 }));
                continue;
            }
            let a = lum(&full.albedo[i * 3..i * 3 + 3]);
            if a > 0.05 {
                lit.push((l / a, lum(&[px[0] as f32, px[1] as f32, px[2] as f32]) / 255.0, c[2] / c[0].max(1e-6)));
            }
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        let mut es: Vec<f32> = lit.iter().map(|x| x.0).collect();
        es.sort_by(f32::total_cmp);
        let top = es.get(es.len() * 9 / 10).copied().unwrap_or(1.0);
        let sun: Vec<f32> = lit.iter().filter(|x| x.0 > 0.6 * top).map(|x| x.0).collect();
        let shadow: Vec<_> = lit.iter().filter(|x| x.0 < 0.35 * top).collect();
        eprintln!(
            "{name}{tag}: shade gets {:.1} % of the sunlit light ({:.0} % of the pixels), shown at {:.3}, blue/red {:.2}; sunlit shown at {:.3}; clipped {:.2} %; glowing {} px shown at {:.3}, saturation {:.2}",
            100.0 * mean(&shadow.iter().map(|s| s.0).collect::<Vec<_>>()) / mean(&sun).max(1e-6),
            100.0 * shadow.len() as f32 / lit.len().max(1) as f32,
            mean(&shadow.iter().map(|s| s.1).collect::<Vec<_>>()),
            mean(&shadow.iter().map(|s| s.2).collect::<Vec<_>>()),
            mean(&lit.iter().filter(|x| x.0 > 0.6 * top).map(|x| x.1).collect::<Vec<_>>()),
            100.0 * clipped as f32 / n as f32,
            glows.len(),
            mean(&glows.iter().map(|g| g.0).collect::<Vec<_>>()),
            mean(&glows.iter().map(|g| g.1).collect::<Vec<_>>()),
        );
    }
}
