//! The live view's samples: what they cost the graphics card, and what is
//! left of it to the interface (MASSIF_PERF: the timings;
//! MASSIF_SNAPSHOT_DIR: the images).

use super::*;
use crate::tests::device;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::treepack::TreeKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Mountains with forests of spruces and oaks (or bare), `tiles` a side,
/// in the game's textures where it is installed, on the graphics card.
pub(crate) fn mountains(device: &wgpu::Device, queue: &wgpu::Queue, tiles: i32, trees: bool, blades: bool) -> Renderer {
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let mut world = generate(&GenParams { tiles_x: tiles, tiles_z: tiles, landform: Landform::Mountains, seed: 11, ..GenParams::default() });
    let sea = world.meta.sea_level as f32;
    if trees {
        let kinds = [TreeKind::TallSpruce.install(&mut world.registry), TreeKind::BigOak.install(&mut world.registry)];
        let positions: Vec<massif_core::TilePos> = world.dims[0].ground().positions().collect();
        for pos in positions {
            let (ox, oz) = pos.origin();
            let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..massif_core::TILE_AREA {
                let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
                let wood = ((x as f32 * 0.021).sin() + (z as f32 * 0.017).cos() + ((x + z) as f32 * 0.009).sin()) / 3.0;
                if tile.top.get(i) > sea + 1.0 && wood > -0.2 {
                    tile.objects.set(i, kinds[(wood > 0.4) as usize]);
                }
            }
        }
    }
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).unwrap();
    let materials = Arc::new(Materials::new(cat, device.limits().max_texture_array_layers as usize));
    materials.set_blades(blades);
    let center = extent.center();
    let order = map_source::tiles_by_distance(&world, 0, center[0], center[2]);
    let mut builder = MapBuilder::start(world, 0, target, materials.clone(), order);
    let built = builder.wait_all();
    let mut r = Renderer::new(device, queue, extent);
    r.sea_level = sea as f64;
    r.sync_materials(&materials);
    for b in built {
        assert!(r.put(b.chunks));
    }
    r.flush();
    r
}

/// The golden hour over the land, its clouds and the lens's opening on or
/// off, seen across it as the Render side frames a map.
pub(crate) fn sunset(r: &Renderer, clouds: bool, lens: bool) -> (Camera, Light) {
    let center = r.extent().center();
    let sea = r.sea_level as f32;
    let ground = r.surface(center[0], center[2]).unwrap_or(r.sea_level);
    let span = r.extent().width as f64 * 16.0;
    let camera = Camera::orbit([center[0], ground, center[2]], 2.2, -0.3, span * 0.6, 50f32.to_radians());
    let (hour, mut light) = crate::camera::sky_preset(2, &Light::default(), sea, sea);
    light.set_time(hour, 172.0, 45.0, 0.0);
    if !clouds {
        light.cloud_cover = 0.0;
    }
    light.aperture = if lens { 1.31 } else { 0.0 };
    light.focus = (span * 0.6) as f32;
    (camera, light)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// What a sample of the view costs the graphics card at the size of the
/// view on a large screen, whole: the clouds, the trees and the lens's
/// opening on and off; while it moves; and denoising it.
#[test]
fn what_a_sample_costs() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let run = |cmd: wgpu::CommandBuffer| {
        let t = Instant::now();
        queue.submit([cmd]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        t.elapsed()
    };
    let best = |mut f: Box<dyn FnMut() -> Duration + '_>| {
        let mut all: Vec<Duration> = (0..12).map(|_| f()).collect();
        all.sort();
        (ms(all[0]), ms(all[6]))
    };
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from);
    for (trees, blades) in [(false, false), (true, false), (true, true)] {
        let mut r = mountains(&device, &queue, 10, trees, blades);
        r.resize(1520, 1045);
        // From nearer and nearer the ground, into the wood.
        for (k, (away, pitch)) in [(200.0, -0.3), (60.0, -0.15), (24.0, 0.0)].into_iter().enumerate() {
            let (_, light) = sunset(&r, true, true);
            let (x, z) = (100.0, 330.0);
            let camera = Camera::orbit([x, r.surface(x, z).unwrap_or(r.sea_level) - 8.0, z], 2.2, pitch, away, 50f32.to_radians());
            let light = Light { focus: away as f32, ..light };
            r.restart();
            run(r.render(&camera, &light, false).unwrap());
            let still = best(Box::new(|| run(r.render(&camera, &light, false).unwrap())));
            let moving = best(Box::new(|| run(r.render(&camera, &light, true).unwrap())));
            eprintln!("trees {trees}, blades {blades}, from {away} blocks: a sample {:.1} ms best, {:.1} middle; moving {:.1} best, {:.1} middle", still.0, still.1, moving.0, moving.1);
            if let Some(dir) = &dir {
                r.restart();
                while r.samples < 32 {
                    run(r.render(&camera, &light, false).unwrap());
                }
                let (w, h, rgba) = r.read_image().unwrap();
                image::save_buffer(dir.join(format!("smooth-near-{trees}-{blades}-{k}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
            }
        }
        if blades {
            continue;
        }
        for (clouds, lens) in [(false, false), (true, false), (false, true), (true, true)] {
            let (camera, light) = sunset(&r, clouds, lens);
            r.restart();
            run(r.render(&camera, &light, false).unwrap());
            let still = best(Box::new(|| run(r.render(&camera, &light, false).unwrap())));
            let moving = best(Box::new(|| run(r.render(&camera, &light, true).unwrap())));
            eprintln!("trees {trees}, clouds {clouds}, lens {lens}: a sample {:.1} ms best, {:.1} middle; moving {:.1} best, {:.1} middle", still.0, still.1, moving.0, moving.1);
            if trees && clouds && lens {
                r.restart();
                run(r.render(&camera, &light, false).unwrap());
                let d = best(Box::new(|| run(r.denoise(1.0).unwrap())));
                let t = Instant::now();
                let s = r.read_samples().unwrap();
                let read = t.elapsed();
                let t = Instant::now();
                r.show_linear(&s.color, s.tone);
                eprintln!("  denoising {:.1} ms best, {:.1} middle; reading the samples back {:.1} ms, showing an image made elsewhere {:.1} ms", d.0, d.1, ms(read), ms(t.elapsed()));
            }
        }
        if let Some(dir) = &dir {
            let (camera, light) = sunset(&r, true, true);
            r.restart();
            while r.samples < 64 {
                run(r.render(&camera, &light, false).unwrap());
            }
            let (w, h, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("smooth-scene-{trees}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}

/// Ask for samples as the view does, frame after frame, until `until`.
pub(crate) fn settle(r: &mut Renderer, camera: &Camera, light: &Light, until: u32) {
    let started = Instant::now();
    loop {
        r.follow();
        if r.samples >= until && !r.working() {
            return;
        }
        assert!(started.elapsed().as_secs() < 120, "{} of {until} samples", r.samples);
        r.live(camera, light, false, until, until);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Wait for what was asked once to be drawn, the view still shown: the
/// thread stops half a second after it no longer is, and on a graphics card
/// kept by others that would be in the middle of the image, for ever.
pub(crate) fn finish(r: &Renderer) {
    let started = Instant::now();
    while r.working() {
        assert!(started.elapsed().as_secs() < 120, "the image is drawn to its end");
        r.still_shown();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The live view's image, drawn in bands by its thread, is the one drawn
/// whole, bit for bit: the samples as they add up, plain and denoised, at a
/// height no band's divides.
#[test]
fn an_image_in_bands_is_the_one_drawn_whole() {
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 3, true, false);
    let (camera, light) = sunset(&r, true, true);
    for (size, steps) in [([1280, 725], vec![1u32, 2, 5, 17, 24]), ([97, 61], vec![1, 16, 64, 130])] {
        r.resize(size[0], size[1]);
        for denoise in [false, true] {
            r.denoise = denoise;
            r.reseed(1000);
            let mut whole = Vec::new();
            for &n in &steps {
                while r.samples < n {
                    let cmd = r.render(&camera, &light, false).unwrap();
                    queue.submit([cmd]);
                    if denoise && (r.denoise_due() || r.samples == n) {
                        let cmd = r.denoise(1.0).unwrap();
                        queue.submit([cmd]);
                    }
                    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                }
                whole.push((r.read_image().unwrap().2, r.read_samples().unwrap()));
            }
            r.reseed(1000);
            for (&n, (image, samples)) in steps.iter().zip(&whole) {
                settle(&mut r, &camera, &light, n);
                assert_eq!(r.samples, n);
                let s = r.read_samples().unwrap();
                assert!(s.color == samples.color && s.albedo == samples.albedo && s.normal == samples.normal && s.depth == samples.depth, "{n} samples at {size:?}: other light");
                assert!(r.read_image().unwrap().2 == *image, "{n} samples at {size:?}, denoised {denoise}: another image");
            }
        }
    }
    // While the view moves too: a sample for 2 × 2 pixels.
    r.resize(1280, 725);
    r.denoise = true;
    r.reseed(50);
    let cmd = r.render(&camera, &light, true).unwrap();
    queue.submit([cmd]);
    let cmd = r.denoise(1.0).unwrap();
    queue.submit([cmd]);
    let whole = r.read_image().unwrap().2;
    r.reseed(50);
    r.live(&camera, &light, true, 1, 1);
    finish(&r);
    assert!(r.read_image().unwrap().2 == whole, "moving: another image");
}

/// The camera, the light or the scene changed in the middle of a sample: the
/// image shown is at every moment a whole one, of before or of after, and
/// the samples then add up to the image of after alone.
#[test]
fn a_change_midway_leaves_no_mixed_image() {
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 3, true, false);
    r.resize(1280, 720);
    let (before, light) = sunset(&r, true, true);
    let center = r.extent().center();
    let after = Camera::orbit([center[0], r.sea_level + 40.0, center[2]], 0.4, -0.5, 200.0, 50f32.to_radians());
    let evening = Light { exposure: 1.1, sun_tint: [1.0, 0.5, 0.3], ..light };
    let image = |r: &mut Renderer, camera: &Camera, light: &Light, frame: u32| {
        r.reseed(frame);
        let cmd = r.render(camera, light, false).unwrap();
        queue.submit([cmd]);
        r.read_image().unwrap().2
    };
    for (camera, other) in [(&after, &light), (&before, &evening), (&after, &evening)] {
        let old = image(&mut r, &before, &light, 7);
        let new = image(&mut r, camera, other, 9);
        r.reseed(7);
        settle(&mut r, &before, &light, 1);
        assert!(r.read_image().unwrap().2 == old);
        // Into the second sample, the frame the 8th.
        let started = Instant::now();
        r.live(&before, &light, false, 2, 2);
        while !r.midway() {
            assert!(r.samples < 2 && started.elapsed().as_secs() < 20, "caught in the middle of a sample");
            std::thread::yield_now();
        }
        r.follow();
        assert_eq!(r.samples, 1);
        r.live(camera, other, false, 1, 1);
        assert_eq!(r.samples, 0, "begun again");
        let mut shown = 0;
        while r.working() || shown == 0 {
            let now = r.read_image().unwrap().2;
            assert!(now == old || now == new, "neither the image of before nor of after");
            shown += 1;
            assert!(started.elapsed().as_secs() < 120, "the sample is drawn to its end");
            // (Asked again, as the view does each frame.)
            r.live(camera, other, false, 1, 1);
        }
        r.follow();
        assert_eq!(r.samples, 1);
        assert!(r.read_image().unwrap().2 == new, "the image of after, nothing of before in it");
    }
}

/// A view that stops asking in the middle of a sample (its window hidden),
/// for longer than the thread draws on by itself: the sample stays there,
/// and paused it is still drawn to its end, or the view would wait for it
/// for ever.
#[test]
fn a_sample_left_halfway_is_finished_once_paused() {
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 3, true, false);
    r.resize(1280, 720);
    let (camera, light) = sunset(&r, true, true);
    r.live(&camera, &light, false, u32::MAX, u32::MAX);
    std::thread::sleep(Duration::from_millis(1500));
    r.follow();
    let left = r.samples;
    std::thread::sleep(Duration::from_millis(300));
    r.follow();
    assert_eq!(r.samples, left, "no longer asked for");
    assert!(r.working());
    let started = Instant::now();
    while !r.pause() {
        assert!(started.elapsed().as_secs() < 60, "the sample is drawn to its end");
        std::thread::sleep(Duration::from_millis(1));
    }
    r.follow();
    assert!(r.samples - left <= 1 && !r.midway(), "no other begun");
}

/// The interface beside the samples (MASSIF_PERF): sixty frames a second, as
/// large as the view on a Retina screen, and how long each waits for the
/// graphics card, the samples sent whole as they were, then in bands; and
/// how long 48 samples take, alone and beside the interface.
#[test]
fn the_interface_s_frames_beside_the_samples() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some((device, queue)) = device() else { return };
    let mut r = mountains(&device, &queue, 10, true, false);
    r.resize(1520, 1045);
    r.denoise = true;
    let (wide, light) = sunset(&r, true, true);
    let near = Camera::orbit([100.0, r.surface(100.0, 330.0).unwrap_or(r.sea_level) - 8.0, 330.0], 2.2, 0.0, 24.0, 50f32.to_radians());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl("@group(0) @binding(0) var t: texture_2d<f32>; @group(0) @binding(1) var s: sampler;
            @vertex fn v(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> { return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0); }
            @fragment fn f(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return textureSampleLevel(t, s, p.xy / vec2<f32>(3040.0, 2090.0), 0.0); }".into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState { module: &module, entry_point: Some("v"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("f"), compilation_options: Default::default(), targets: &[Some(wgpu::TextureFormat::Bgra8Unorm.into())] }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let window = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 3040, height: 2090, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = window.create_view(&Default::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(r.view().unwrap()) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&device.create_sampler(&Default::default())) },
        ],
    });
    // A frame of the interface: sent, and the wait until it is drawn.
    let frame = || {
        let mut e = device.create_command_encoder(&Default::default());
        {
            let mut pass = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target, depth_slice: None, resolve_target: None, ops: Default::default() })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..2);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let t = Instant::now();
        queue.submit([e.finish()]);
        queue.on_submitted_work_done(move || {
            let _ = tx.send(());
        });
        while rx.try_recv().is_err() {
            device.poll(wgpu::PollType::Poll).unwrap();
            std::thread::sleep(Duration::from_micros(100));
        }
        t.elapsed()
    };
    let alone = (0..20).map(|_| frame()).min().unwrap();
    eprintln!("a frame of the interface alone: {:.1} ms", ms(alone));
    const SAMPLES: u32 = 48;
    for (name, camera) in [("wide", &wide), ("near", &near)] {
        for moving in [false, true] {
            for beside in [false, true] {
                if moving && !beside {
                    continue;
                }
                // One after the other, over and over: what else keeps the
                // graphics card meanwhile slows both.
                let mut runs = [None, None];
                let mut all = [Vec::new(), Vec::new()];
                for _ in 0..4 {
                    for bands in [false, true] {
                        let best: &mut Option<(Duration, usize, Vec<Duration>, f32, u64)> = &mut runs[bands as usize];
                        r.restart();
                        r.longest_job();
                        let mut waits = Vec::new();
                        let (started, drawn) = (Instant::now(), r.drawn);
                        while if moving { started.elapsed() < Duration::from_secs(2) } else { r.samples < SAMPLES } {
                            let began = Instant::now();
                            r.follow();
                            let turned = Camera { eye: [camera.eye[0] + waits.len() as f64 * 0.05 * moving as u8 as f64, camera.eye[1], camera.eye[2]], ..*camera };
                            if bands {
                                r.live(&turned, &light, moving, SAMPLES, SAMPLES);
                            } else if !r.busy() {
                                let cmd = r.render(&turned, &light, moving).unwrap();
                                r.submit(cmd);
                                if r.denoise_due() {
                                    let cmd = r.denoise(1.0).unwrap();
                                    r.submit(cmd);
                                }
                            }
                            if beside {
                                waits.push(frame());
                                std::thread::sleep(Duration::from_micros(16_667).saturating_sub(began.elapsed()));
                            } else {
                                std::thread::sleep(Duration::from_micros(300));
                            }
                        }
                        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                        let took = started.elapsed();
                        waits.sort();
                        all[bands as usize].push(if moving { ((r.drawn - drawn) as f64 / took.as_secs_f64()).round() } else { ms(took).round() });
                        if best.as_ref().is_none_or(|b| took < b.0 || (moving && waits.len() > b.1)) {
                            *best = Some((took, waits.len(), waits, r.longest_job(), r.drawn - drawn));
                        }
                    }
                }
                for (bands, best) in runs.into_iter().enumerate() {
                    let (took, frames, waits, longest, drawn) = best.unwrap();
                    let how = if bands == 1 { "in bands" } else { "whole" };
                    let what = if moving { format!("moving, {:.0} images a second", drawn as f64 / took.as_secs_f64()) } else { format!("{SAMPLES} samples in {:.0} ms, {:.1} each", ms(took), ms(took) / SAMPLES as f64) };
                    if beside {
                        let at = |k: f64| ms(waits[((waits.len() - 1) as f64 * k) as usize]);
                        eprintln!("{name}, {how}, beside the interface: {what}; {:.0} frames a second, waiting {:.1} ms (middle), {:.1} (95 %), {:.1} (worst); longest band {longest:.1}", frames as f64 / took.as_secs_f64(), at(0.5), at(0.95), at(1.0));
                    } else {
                        eprintln!("{name}, {how}, alone: {what}; longest band {longest:.1} ms");
                    }
                    eprintln!("  each time: {:?}", all[bands]);
                }
            }
        }
    }
}
