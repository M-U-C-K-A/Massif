//! The engine on a graphics card, a software one on GitHub's machines: its
//! shaders are taken, and a small map gives an image, the same each time.

use super::*;
use massif_core::generate::{GenParams, Landform, generate};
use massif_render::map_source::{self, MapBuilder};
use std::sync::Arc;

const SIZE: [u32; 2] = [96, 54];

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

struct Hills {
    extent: Extent,
    chunks: Vec<GpuChunk>,
    materials: Arc<Materials>,
    camera: Camera,
    light: Light,
}

fn hills() -> Hills {
    let world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    let target = map_source::target_for(None);
    let extent = Extent::of_map(&world, 0, &target).expect("a map");
    let materials = Arc::new(Materials::new(None, 64));
    let tiles = map_source::tiles_by_distance(&world, 0, 0.0, 0.0);
    let chunks: Vec<GpuChunk> = MapBuilder::start(world, 0, target, materials.clone(), tiles).wait_all().into_iter().flat_map(|b| b.chunks).collect();
    let c = extent.center();
    let ground = (extent.min_y + chunks.iter().map(|c| c.top as i32).max().unwrap_or(0)) as f64;
    let camera = Camera::orbit([c[0], ground, c[2]], 0.7, -0.6, 110.0, 50f32.to_radians());
    let mut light = Light { sea: false, shafts: false, real_water: false, ..Light::default() };
    light.set_time(10.0, 172.0, 45.0, 0.0);
    Hills { extent, chunks, materials, camera, light }
}

/// `frames` frames of a still view from nothing, then the image.
fn drawn(device: &wgpu::Device, queue: &wgpu::Queue, h: &Hills, options: Options, frames: u32) -> Vec<u8> {
    let mut e = Engine::new(device, queue, h.extent);
    e.options = options;
    e.sync_materials(&h.materials);
    assert!(e.put(&h.chunks));
    e.resize(SIZE[0], SIZE[1]);
    for _ in 0..frames {
        for job in e.render(&h.camera, &h.light) {
            queue.submit([job.commands]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).expect("the graphics card answers");
    }
    massif_render::gpu::read_texture(device, queue, e.image().expect("resized")).expect("read").2
}

fn mean(image: &[u8]) -> f64 {
    image.chunks(4).map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum::<f64>() / (image.len() / 4 * 3) as f64
}

#[test]
fn a_map_gives_an_image_the_same_each_time() {
    let Some((device, queue)) = device() else { return eprintln!("no graphics card, skipped") };
    let h = hills();
    let one = drawn(&device, &queue, &h, Options::default(), 8);
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR") {
        image::save_buffer(std::path::Path::new(&dir).join("trace-hills.png"), &one, SIZE[0], SIZE[1], image::ColorType::Rgba8).expect("written");
    }
    let m = mean(&one);
    assert!((25.0..230.0).contains(&m), "neither dark nor burnt: {m}");
    let tones: std::collections::HashSet<_> = one.chunks(4).map(|p| [p[0], p[1], p[2]]).collect();
    assert!(tones.len() > 200, "land, shade and sky: {} colours", tones.len());
    assert!(one == drawn(&device, &queue, &h, Options::default(), 8), "another image the second time");
    // Cut in as many bands as there may be, or in none.
    for budget in [1e-3, 1e9] {
        assert!(one == drawn(&device, &queue, &h, Options { budget, ..Options::default() }, 8), "another image in bands of {budget} ms");
    }
}

/// What is smoothed and what is only added up come to the same light.
#[test]
fn the_filter_keeps_the_light() {
    let Some((device, queue)) = device() else { return eprintln!("no graphics card, skipped") };
    let h = hills();
    let quick = mean(&drawn(&device, &queue, &h, Options { clamp: false, ..Options::default() }, 8));
    let plain = mean(&drawn(&device, &queue, &h, Options { clamp: false, passes: 0, ..Options::default() }, 96));
    assert!((quick - plain).abs() < 3.0, "{quick:.1} filtered, {plain:.1} settled");
    // The light found for one pixel in four.
    let fewer = mean(&drawn(&device, &queue, &h, Options { clamp: false, scale: 0.5, ..Options::default() }, 8));
    assert!((fewer - plain).abs() < 3.5, "{fewer:.1} for fewer samples, {plain:.1} settled");
}

/// Around the map lies the sea, as real water or not: a mirror of the sky,
/// deep, never black nor white.
#[test]
fn the_sea_mirrors_the_sky() {
    let Some((device, queue)) = device() else { return eprintln!("no graphics card, skipped") };
    let mut h = hills();
    // From over the map's edge, out to the sea.
    let c = h.extent.center();
    h.camera = Camera::orbit([c[0] + 400.0, 80.0, c[2]], std::f32::consts::FRAC_PI_2, -0.25, 60.0, 50f32.to_radians());
    let without = drawn(&device, &queue, &h, Options::default(), 4);
    h.light.sea = true;
    h.light.real_water = true;
    let with = drawn(&device, &queue, &h, Options::default(), 4);
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR") {
        image::save_buffer(std::path::Path::new(&dir).join("trace-sea.png"), &with, SIZE[0], SIZE[1], image::ColorType::Rgba8).expect("written");
    }
    let last_row = |i: &[u8]| i[i.len() - SIZE[0] as usize * 4..].to_vec();
    assert_ne!(last_row(&without), last_row(&with), "no sea");
    let m = mean(&last_row(&with));
    assert!((3.0..220.0).contains(&m), "the sea at {m}");
}
