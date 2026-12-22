//! The new engine on the benchmark, beside the old one's settled image and
//! Blender's.

use crate::old::{SIZE, rmse};
use crate::scenes::{Scene, moved};
use crate::{Gpu, out_dir, save};
use massif_trace::{Engine, Options};
use std::collections::BTreeMap;
use std::time::Instant;

pub fn engine(gpu: &Gpu, s: &Scene, options: Options) -> Engine {
    let mut e = Engine::new(&gpu.device, &gpu.queue, s.extent);
    e.sea_level = s.sea;
    e.options = options;
    e.sync_materials(&s.materials);
    assert!(e.put(&s.chunks));
    e.resize(SIZE[0], SIZE[1]);
    e
}

/// A frame drawn, job after job: how long it took in all, and each.
fn frame(gpu: &Gpu, e: &mut Engine, s: &Scene, camera: &massif_render::Camera, each: Option<&mut BTreeMap<&'static str, Vec<f64>>>) -> f64 {
    let jobs = e.render(camera, &s.light);
    let t = Instant::now();
    if let Some(each) = each {
        // One job alone at a time: the passes' times, the longest job's, and
        // what the next frame is cut by.
        let mut passes: BTreeMap<&'static str, f64> = BTreeMap::new();
        let (mut longest, count) = (0f64, jobs.len());
        for j in jobs {
            let ms = gpu.time(j.commands);
            e.took(j.part, ms as f32);
            *passes.entry(j.label).or_default() += ms;
            longest = longest.max(ms);
        }
        each.entry("longest job").or_default().push(longest);
        each.entry("jobs").or_default().push(count as f64);
        for (label, ms) in passes {
            each.entry(label).or_default().push(ms);
        }
    } else {
        gpu.queue.submit(jobs.into_iter().map(|j| j.commands));
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    t.elapsed().as_secs_f64() * 1000.0
}

fn image(gpu: &Gpu, e: &Engine) -> Vec<u8> {
    massif_render::gpu::read_texture(&gpu.device, &gpu.queue, e.image().unwrap()).unwrap().2
}

/// The options a name stands for: `half` (half the samples a side)…
fn options() -> Options {
    let mut o = Options::default();
    if let Ok(v) = std::env::var("MASSIF_BENCH_SCALE") {
        o.scale = v.parse().expect("a scale");
    }
    if let Ok(v) = std::env::var("MASSIF_BENCH_BOUNCES") {
        o.bounces = v.parse().expect("bounces");
    }
    if let Ok(v) = std::env::var("MASSIF_BENCH_PASSES") {
        o.passes = v.parse().expect("passes");
    }
    if let Ok(v) = std::env::var("MASSIF_BENCH_EVERY") {
        o.every = v.parse().expect("every");
    }
    o
}

pub fn run(gpu: &Gpu, s: &Scene) {
    let (name, [w, h]) = (&s.name, SIZE);
    let o = options();
    let t = Instant::now();
    let mut e = engine(gpu, s, o);
    if let Ok(frames) = std::env::var("MASSIF_BENCH_FRAMES") {
        let spent: f64 = (0..frames.parse().expect("a count")).map(|_| frame(gpu, &mut e, s, &s.camera, None)).sum();
        save(&format!("{name}-new-view.png"), w, h, &image(gpu, &e));
        return eprintln!("  new: {frames} frames in {spent:.0} ms");
    }
    gpu.queue.submit([]);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let upload = t.elapsed().as_secs_f64() * 1000.0;
    let first = frame(gpu, &mut e, s, &s.camera, None);
    let mut all: Vec<f64> = (0..20).map(|_| frame(gpu, &mut e, s, &s.camera, None)).collect();
    all.sort_by(f64::total_cmp);
    let (mut warm, mut each) = (BTreeMap::new(), BTreeMap::new());
    for k in 0..16 {
        // (The first ones find where to cut.)
        frame(gpu, &mut e, s, &s.camera, Some(if k < 6 { &mut warm } else { &mut each }));
    }
    let m = e.memory().map(|b| b as f64 / 1048576.0);
    eprintln!("  new {o:?}");
    eprintln!("  new: upload {upload:.0} ms, first {first:.0} ms, frame best {:.1} middle {:.1} ms, memory scene {:.1} textures {:.1} image {:.1} MB", all[0], all[10], m[0], m[1], m[2]);
    let mut line = String::new();
    for (k, v) in &mut each {
        v.sort_by(f64::total_cmp);
        line += &if *k == "longest job" { format!(" {k} {:.2}, middle {:.2}, worst {:.2};", v[0], v[v.len() / 2], v[v.len() - 1]) } else { format!(" {k} {:.2}", v[0]) };
    }
    eprintln!("  new jobs, best:{line}");
    // Settled: the plain mean, more bounces, nothing held back.
    let settled_path = out_dir().join(format!("{name}-new-settled.png"));
    let count = crate::old::enough();
    e.options = Options { bounces: 12, clamp: false, passes: 0, every: 1, ..o };
    e.forget();
    for _ in 0..count {
        frame(gpu, &mut e, s, &s.camera, None);
    }
    let settled = image(gpu, &e);
    image::save_buffer(&settled_path, &settled, w, h, image::ColorType::Rgba8).unwrap();
    let sums: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&gpu.read(e.settled().unwrap(), w as u64 * h as u64 * 16));
    let linear: Vec<f32> = sums.iter().flat_map(|s| [s[0] / s[3], s[1] / s[3], s[2] / s[3]]).collect();
    crate::old::write_linear(&format!("{name}-new.f32"), &linear);
    // How near it so many frames come, from nothing.
    e.options = o;
    e.forget();
    let (mut spent, mut n, mut line) = (0.0, 0, String::new());
    for goal in [1u32, 2, 4, 8, 16, 32, 64, 256, 512] {
        while n < goal {
            spent += frame(gpu, &mut e, s, &s.camera, None);
            n += 1;
        }
        let i = image(gpu, &e);
        line += &format!(" {n}: {spent:.0} ms {:.1};", rmse(&i, &settled));
        if [1, 4, 16, 64].contains(&n) {
            save(&format!("{name}-new-{n:03}.png"), w, h, &i);
        }
    }
    eprintln!("  new error after frames:{line}");
    // The camera moves, a second long.
    let (mut times, speed) = (Vec::new(), 20.0);
    for k in 0..30 {
        times.push(frame(gpu, &mut e, s, &moved(&s.camera, k as f64 / 30.0, speed), None));
    }
    let moving = image(gpu, &e);
    save(&format!("{name}-new-moving.png"), w, h, &moving);
    let last = moved(&s.camera, 29.0 / 30.0, speed);
    // Stopped there: how soon it is clean.
    for _ in 0..8 {
        frame(gpu, &mut e, s, &last, None);
    }
    let stopped = image(gpu, &e);
    e.options = Options { bounces: 12, clamp: false, passes: 0, every: 1, ..o };
    e.forget();
    for _ in 0..count.min(512) {
        frame(gpu, &mut e, s, &last, None);
    }
    let there = image(gpu, &e);
    save(&format!("{name}-new-moved-settled.png"), w, h, &there);
    times.sort_by(f64::total_cmp);
    eprintln!("  new moving: {:.1} ms a frame (worst {:.1}), error {:.1}, 8 frames after it stops {:.1}", times[15], times[29], rmse(&moving, &there), rmse(&stopped, &there));
}

/// An edit: a tile of 8 × 8 chunks put again, to the image of it.
pub fn edit(gpu: &Gpu, s: &Scene) {
    let near = |c: &massif_render::scene::GpuChunk| {
        let b = s.camera.basis();
        let d = 60.0;
        let (x, z) = (s.camera.eye[0] + b.forward.x as f64 * d, s.camera.eye[2] + b.forward.z as f64 * d);
        ((c.x * 16) as f64 - x).abs() < 64.0 && ((c.z * 16) as f64 - z).abs() < 64.0
    };
    let some: Vec<_> = s.chunks.iter().filter(|c| near(c)).cloned().collect();
    let mut e = engine(gpu, s, options());
    let mut r = crate::old::renderer(gpu, s);
    for _ in 0..4 {
        frame(gpu, &mut e, s, &s.camera, None);
        let c = r.render(&s.camera, &s.light, false).unwrap();
        gpu.time(c);
    }
    let (mut new, mut old) = (Vec::new(), Vec::new());
    for _ in 0..10 {
        let t = Instant::now();
        e.put(&some);
        let put = t.elapsed().as_secs_f64() * 1000.0;
        frame(gpu, &mut e, s, &s.camera, None);
        new.push((t.elapsed().as_secs_f64() * 1000.0, put));
        let t = Instant::now();
        r.put(some.clone());
        let c = r.render(&s.camera, &s.light, false).unwrap();
        let put = t.elapsed().as_secs_f64() * 1000.0;
        gpu.time(c);
        old.push((t.elapsed().as_secs_f64() * 1000.0, put));
    }
    let best = |v: &[(f64, f64)]| v.iter().copied().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let worst = |v: &[(f64, f64)]| v.iter().map(|a| a.0).fold(0.0, f64::max);
    eprintln!("  edit of {} chunks to its image (of it, on the processor): old {:.1?} worst {:.1} ms, new {:.1?} worst {:.1} ms, {} kB sent by the new", some.len(), best(&old), worst(&old), best(&new), worst(&new), e.scene.sent / 1024);
}
