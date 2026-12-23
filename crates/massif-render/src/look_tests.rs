//! The drawn looks, Comic to Ukiyo-e: that they keep still, look alike at any
//! size and leave the light traced as it was; what they cost
//! (MASSIF_PERF); and the four scenes they are judged by
//! (MASSIF_SNAPSHOT_DIR: look-<scene>-<style>.png).

use super::*;
use crate::smooth_tests::{finish, mountains, settle, sunset};
use crate::style::{COMIC, NATURAL, NEON, OLD_MAP, PAPER_CUT, UKIYO_E, in_ink, ink, name};
use crate::tests::device;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The Diorama's sample map (hills by the sea, woods, a village) in the
/// game's textures where it is installed.
fn village(device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = diorama::sample::village();
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let (vx, vz) = diorama::sample::VILLAGE;
    let materials = Arc::new(Materials::new(cat, device.limits().max_texture_array_layers as usize));
    let tiles = map_source::tiles_by_distance(&world, 0, vx as f64, vz as f64);
    let built = MapBuilder::start(world, 0, target, materials.clone(), tiles).wait_all();
    let mut r = Renderer::new(device, queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.flush();
    r
}

/// The looks, and one of them in an ink.
fn looks() -> [u32; 6] {
    [COMIC, NEON, OLD_MAP, PAPER_CUT, UKIYO_E, in_ink(UKIYO_E, 1)]
}

/// The name of a look in a file's.
fn tag(style: u32) -> String {
    let name = name(style).to_lowercase().replace(' ', "-");
    if ink(style) == 0 { name } else { format!("{name}-ink-{}", ink(style)) }
}

/// [`Renderer::set_look`], once its passes are made.
fn put_on(r: &mut Renderer, style: u32) {
    let started = Instant::now();
    while !r.set_look(style) {
        assert!(started.elapsed().as_secs() < 300, "the look's passes were not made");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn draw(r: &mut Renderer, queue: &wgpu::Queue, camera: &Camera, light: &Light, samples: u32) -> Vec<u8> {
    r.restart();
    while r.samples < samples {
        let cmd = r.render(camera, light, false).unwrap();
        queue.submit([cmd]);
        r.gpu().0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    r.read_image().unwrap().2
}

fn at(hour: f32) -> Light {
    let mut light = Light { cloud_cover: 0.3, ..Light::default() };
    light.set_time(hour, 172.0, 45.0, 0.0);
    light
}

/// The scenes the looks are judged by: mountains and a lake, a village, a
/// wood, a house up close (MASSIF_LOOK_SCENES, some of their names;
/// MASSIF_LOOK_SAMPLES).
#[test]
fn the_looks_on_four_scenes() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let Some((device, queue)) = device() else { return };
    let only = std::env::var("MASSIF_LOOK_SCENES").unwrap_or_default();
    let wanted = |name: &str| only.is_empty() || only.split(',').any(|n| n == name);
    let samples = std::env::var("MASSIF_LOOK_SAMPLES").ok().and_then(|s| s.parse().ok()).unwrap_or(16);
    let shoot = |r: &mut Renderer, scene: &str, camera: Camera, light: Light| {
        if !wanted(scene) {
            return;
        }
        r.resize(1600, 900);
        // (MASSIF_LOOK_NATURAL: the light traced beside them.)
        for style in looks().into_iter().chain(std::env::var_os("MASSIF_LOOK_NATURAL").map(|_| NATURAL)) {
            let t = Instant::now();
            put_on(r, style);
            let made = t.elapsed();
            let rgba = draw(r, &queue, &camera, &light, if style == NATURAL { 64 } else { samples });
            eprintln!("{scene} {}: passes made in {:.0} ms, drawn in {:.0} ms", tag(style), made.as_secs_f64() * 1000.0, (t.elapsed() - made).as_secs_f64() * 1000.0);
            image::save_buffer(dir.join(format!("look-{scene}-{}.png", tag(style))), &rgba, 1600, 900, image::ColorType::Rgba8).unwrap();
        }
    };
    if ["mountains", "valley"].iter().any(|n| wanted(n)) {
        let mut r = mountains(&device, &queue, 8, true, false);
        let (c, sea) = (r.extent().center(), r.sea_level);
        let light = at(18.5);
        let sun = light.sun_azimuth;
        shoot(&mut r, "mountains", Camera::orbit([c[0], sea + 40.0, c[2]], sun - 0.35, -0.16, 520.0, 50f32.to_radians()), light);
        shoot(&mut r, "valley", Camera::orbit([c[0], sea + 30.0, c[2]], sun + 2.2, -0.30, 330.0, 50f32.to_radians()), at(15.0));
    }
    if ["village", "forest", "close", "night"].iter().any(|n| wanted(n)) {
        let mut r = village(&device, &queue);
        let (vx, vz) = (diorama::sample::VILLAGE.0 as f64, diorama::sample::VILLAGE.1 as f64);
        let ground = r.surface(vx, vz).unwrap_or(r.sea_level);
        let light = at(18.3);
        shoot(&mut r, "village", Camera::orbit([vx + 10.0, ground, vz], light.sun_azimuth - 0.3, -0.22, 75.0, 50f32.to_radians()), light);
        shoot(&mut r, "close", Camera::orbit([vx + 6.0, ground - 6.0, vz], 2.4, -0.16, 22.0, 55f32.to_radians()), at(15.5));
        let (mx, mz) = (vx + 80.0, vz + 60.0);
        let wood = r.surface(mx, mz).unwrap_or(r.sea_level);
        shoot(&mut r, "forest", Camera::orbit([mx, wood + 6.0, mz], 0.8, -0.14, 95.0, 45f32.to_radians()), at(16.5));
        shoot(&mut r, "night", Camera::orbit([vx + 10.0, ground, vz], 0.6, -0.3, 70.0, 50f32.to_radians()), at(23.0));
    }
}

/// Share of the pixels of which a channel differs by more than `by`.
fn changed(a: &[u8], b: &[u8], by: u8) -> f64 {
    let n = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > by)).count();
    n as f64 * 4.0 / a.len() as f64
}

/// The live view draws a look in bands as it is drawn whole, bit for bit,
/// and the same again with other seeds; the light traced is the same after
/// one was shown as before.
#[test]
fn a_look_is_the_same_every_time_and_leaves_the_light_as_it_was() {
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 3, true, false);
    let (camera, light) = sunset(&r, true, true);
    r.resize(640, 363);
    let traced = |r: &mut Renderer| {
        r.reseed(1000);
        while r.samples < 4 {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
        }
        (r.read_image().unwrap().2, r.read_samples().unwrap().color)
    };
    let before = traced(&mut r);
    let mut images = Vec::new();
    for style in looks() {
        put_on(&mut r, style);
        r.reseed(1);
        let whole = draw(&mut r, &queue, &camera, &light, 5);
        r.reseed(77);
        settle(&mut r, &camera, &light, 5);
        assert!(r.read_image().unwrap().2 == whole, "{}: in bands, another image", tag(style));
        // A view on the move has the whole image at once: its first sample.
        let first = draw(&mut r, &queue, &camera, &light, 1);
        r.restart();
        r.live(&camera, &light, true, 1, 1);
        finish(&r);
        assert!(r.read_image().unwrap().2 == first, "{}: moving, another image", tag(style));
        images.push(whole);
    }
    for (k, a) in images.iter().enumerate() {
        for (l, b) in images.iter().enumerate().skip(k + 1) {
            assert!(changed(a, b, 8) > 0.5, "{} and {}: one look", tag(looks()[k]), tag(looks()[l]));
        }
    }
    put_on(&mut r, NATURAL);
    let after = traced(&mut r);
    assert!(before == after, "the light traced is as it was");
}

/// A look keeps still under a view that hardly moves (nothing in it is
/// drawn at random or fixed to the screen), and is the same drawing at half
/// the size.
#[test]
fn a_look_keeps_still_and_looks_alike_at_any_size() {
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 4, true, false);
    let c = r.extent().center();
    let light = at(17.0);
    let camera = Camera::orbit([c[0], r.sea_level + 30.0, c[2]], light.sun_azimuth - 0.35, -0.2, 260.0, 50f32.to_radians());
    for style in looks() {
        let name = tag(style);
        put_on(&mut r, style);
        r.resize(1280, 720);
        let large = draw(&mut r, &queue, &camera, &light, 16);
        let pixel = 2.0 * (camera.fov_y * 0.5).tan() / 720.0;
        let nudged = draw(&mut r, &queue, &Camera { yaw: camera.yaw + pixel * 0.05, ..camera }, &light, 16);
        let moved = changed(&large, &nudged, 48);
        r.resize(640, 360);
        let small = draw(&mut r, &queue, &camera, &light, 16);
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            for (rgba, w, h) in [(&large, 1280, 720), (&small, 640, 360)] {
                image::save_buffer(dir.join(format!("size-{name}-{h}.png")), rgba, w, h, image::ColorType::Rgba8).unwrap();
            }
        }
        let mut off = 0u64;
        for (k, p) in small.chunks(4).enumerate() {
            let (x, y) = (k % 640, k / 640);
            for c in 0..3 {
                let mean: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| large[((y * 2 + dy) * 1280 + x * 2 + dx) * 4 + c] as u32).sum::<u32>() / 4;
                off += mean.abs_diff(p[c] as u32) as u64;
            }
        }
        let off = off as f64 / (640.0 * 360.0 * 3.0);
        eprintln!("{name}: a twentieth of a pixel on, {:.2} % of the pixels change; at half the size, {off:.1} of 255 apart", moved * 100.0);
        assert!(moved < 0.01, "{name} flickers: {moved}");
        assert!(off < 12.0, "{name} at half the size is another drawing: {off}");
    }
}

/// What a sample of a look costs the graphics card against one of the light
/// traced, for a view of 1600 × 900 and one of 3200 × 1800 (MASSIF_PERF).
#[test]
fn what_a_look_costs() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 10, true, false);
    let (camera, light) = sunset(&r, true, false);
    for size in [[1600, 900], [3200, 1800]] {
        r.resize(size[0], size[1]);
        for style in std::iter::once(NATURAL).chain(looks()) {
            let t = Instant::now();
            put_on(&mut r, style);
            let made = t.elapsed();
            r.restart();
            let mut all: Vec<f64> = (0..12)
                .map(|_| {
                    let t = Instant::now();
                    let cmd = r.render(&camera, &light, false).unwrap();
                    queue.submit([cmd]);
                    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            let first = all[0];
            all.sort_by(f64::total_cmp);
            eprintln!("{} × {}, {}: passes made in {:.0} ms, the first sample {first:.1} ms, then {:.1} ms best, {:.1} middle", size[0], size[1], tag(style), made.as_secs_f64() * 1000.0, all[0], all[6]);
        }
    }
}

/// Images of a map (MASSIF_RENDER_WORLD) as a list of shots asks for them
/// (MASSIF_LOOK_SHOTS, a file; into MASSIF_SNAPSHOT_DIR): a line for each,
/// `name style hour samples x y z yaw pitch distance fov clouds size exposure north`, the
/// style by its number, y above the ground at x z (`@` before it: the world's own), the sun's north turned, the yaw from the sun's,
/// angles in degrees and the size of the image as 1600x900, then as many
/// `name=value` as wanted of the light's own (haze, fog, sea…). Read again for
/// every run, as the shaders are, so that no change asks for a build.
#[test]
fn a_map_as_the_shots_ask() {
    let (Some(dir), Some(shots), Some(path)) = (std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from), std::env::var_os("MASSIF_LOOK_SHOTS"), std::env::var_os("MASSIF_RENDER_WORLD")) else { return };
    let Some((device, queue)) = device() else { return };
    let started = Instant::now();
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let world = crate::tests::load(std::path::Path::new(&path));
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat, device.limits().max_texture_array_layers as usize));
    let c = extent.center();
    let tiles = map_source::tiles_by_distance(&world, 0, c[0], c[2]);
    let built = MapBuilder::start(world, 0, target, materials.clone(), tiles).wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.flush();
    eprintln!("the map built in {:.1} s", started.elapsed().as_secs_f64());
    for line in std::fs::read_to_string(shots).unwrap().lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| w[i].parse::<f64>().unwrap();
        let (style, samples) = (n(1) as u32, n(3) as u32);
        let mut light = at(n(2) as f32);
        light.cloud_cover = n(11) as f32;
        light.exposure = n(13) as f32;
        light.set_time(n(2) as f32, 172.0, 45.0, n(14) as f32);
        for (name, v) in w[15..].iter().filter_map(|a| a.split_once('=')) {
            let v: f32 = v.parse().unwrap();
            match name {
                "elevation" => light.sun_elevation = v.to_radians(),
                "sun" => light.sun_strength = v,
                "sky" => light.sky_strength = v,
                "haze" => light.haze = v,
                "fog" => light.fog = v,
                "fog_height" => light.fog_height = v,
                "fog_falloff" => light.fog_falloff = v,
                "sea" => light.sea = v > 0.0,
                "clarity" => light.water_clarity = v,
                "waves" => light.waves = v,
                "cloud_height" => light.cloud_height = v,
                "cloud_size" => light.cloud_size = v,
                "aperture" => light.aperture = v,
                "focus" => light.focus = v,
                "look" => light.look = v as u32,
                _ => panic!("{name}: no such thing of the light"),
            }
        }
        let y = w[5].strip_prefix('@').map_or_else(|| r.surface(n(4), n(6)).unwrap_or(sea) + n(5), |y| y.parse().unwrap());
        let camera = Camera::orbit([n(4), y, n(6)], light.sun_azimuth + (n(7) as f32).to_radians(), (n(8) as f32).to_radians(), n(9), (n(10) as f32).to_radians());
        let (width, height) = w[12].split_once('x').map(|(a, b)| (a.parse::<u32>().unwrap(), b.parse::<u32>().unwrap())).unwrap();
        r.resize(width, height);
        let t = Instant::now();
        put_on(&mut r, style);
        let made = t.elapsed();
        let mut rgba = draw(&mut r, &queue, &camera, &light, samples);
        let drawn = t.elapsed() - made;
        if style < COMIC && oidn::available() {
            let mut s = r.read_samples().unwrap();
            oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
            rgba = s.tone.map(&s.color);
        }
        eprintln!("{} {}: passes made in {:.0} ms, {samples} samples of {width} x {height} drawn in {:.0} ms, {:.1} ms each; sun at {:.0}°, eye at {:.0?}", w[0], tag(style), made.as_secs_f64() * 1000.0, drawn.as_secs_f64() * 1000.0, drawn.as_secs_f64() * 1000.0 / samples as f64, light.sun_azimuth.to_degrees(), camera.eye);
        image::save_buffer(dir.join(format!("{}.png", w[0])), &rgba, width, height, image::ColorType::Rgba8).unwrap();
    }
}
