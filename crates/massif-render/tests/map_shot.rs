//! A map path-traced from a point of view, with the game's textures, to
//! judge a tool's work on a real case (nothing runs without these):
//! MASSIF_SHOT_MAP=<.massif> MASSIF_SHOT_VIEW="x y z tx ty tz" (the eye, and
//! what it looks at) MASSIF_SHOT=<.png>; MASSIF_SHOT_HOUR (15) and
//! MASSIF_SHOT_SAMPLES (256).

use massif_render::{Camera, Extent, Light, MapBuilder, Materials, Renderer, map_source};
use std::path::PathBuf;
use std::sync::Arc;

#[test]
fn a_map_from_a_point_of_view() {
    let var = |name: &str| std::env::var(name).ok();
    let (Some(map), Some(view), Some(out)) = (var("MASSIF_SHOT_MAP"), var("MASSIF_SHOT_VIEW"), var("MASSIF_SHOT")) else { return };
    let number = |name: &str, or: f32| var(name).and_then(|v| v.parse().ok()).unwrap_or(or);
    let v: Vec<f64> = view.split_whitespace().map(|n| n.parse().expect("six numbers")).collect();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("a graphics card");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).unwrap();
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    eprintln!("textures: {}", cat.as_ref().map_or("none, plain colours", |c| c.version.as_str()));
    let world = massif_format::load(&PathBuf::from(map)).expect("a map");
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat, device.limits().max_texture_array_layers as usize));
    let tiles = map_source::tiles_by_distance(&world, 0, v[3], v[5]);
    let built = MapBuilder::start(world, 0, target, materials.clone(), tiles).wait_all();
    let mut r = Renderer::new(&device, &queue, extent);
    r.sea_level = sea;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.flush();
    r.resize(1600, 900);
    let (dx, dy, dz) = (v[3] - v[0], v[4] - v[1], v[5] - v[2]);
    let flat = dx.hypot(dz);
    let camera = Camera { eye: [v[0], v[1], v[2]], yaw: (dx / flat).atan2(-dz / flat) as f32, pitch: (dy / flat).atan() as f32, fov_y: 50f32.to_radians() };
    let mut light = Light { cloud_cover: 0.2, ..Light::default() };
    light.set_time(number("MASSIF_SHOT_HOUR", 15.0), 172.0, 45.0, 0.0);
    while r.samples < number("MASSIF_SHOT_SAMPLES", 256.0) as u32 {
        let cmd = r.render(&camera, &light, false).unwrap();
        queue.submit([cmd]);
        r.gpu().0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    let (w, h, rgba) = r.read_image().unwrap();
    image::save_buffer(out, &rgba, w, h, image::ColorType::Rgba8).unwrap();
}
