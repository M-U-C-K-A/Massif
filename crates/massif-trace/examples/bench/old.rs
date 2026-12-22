//! Today's engine on the benchmark.

use crate::scenes::{Scene, moved};
use crate::{Gpu, out_dir, save};
use massif_render::Renderer;
use std::time::Instant;

pub const SIZE: [u32; 2] = [1280, 720];
/// The samples of the image the engine's own noise is measured against.
const SETTLED: u32 = 2048;

pub fn enough() -> u32 {
    std::env::var("MASSIF_BENCH_SETTLED").ok().and_then(|v| v.parse().ok()).unwrap_or(SETTLED)
}

pub fn renderer(gpu: &Gpu, s: &Scene) -> Renderer {
    let mut r = Renderer::new(&gpu.device, &gpu.queue, s.extent);
    r.sea_level = s.sea;
    r.sync_materials(&s.materials);
    assert!(r.put(s.chunks.clone()));
    r.flush();
    r.resize(SIZE[0], SIZE[1]);
    r
}

/// Root mean square error of the images as shown, 0 to 255.
pub fn rmse(a: &[u8], b: &[u8]) -> f64 {
    let (mut sum, mut n) = (0.0, 0);
    for (p, q) in a.chunks(4).zip(b.chunks(4)) {
        for k in 0..3 {
            let d = p[k] as f64 - q[k] as f64;
            sum += d * d;
            n += 1;
        }
    }
    (sum / n as f64).sqrt()
}

/// Linear light, three floats a pixel, as raw bytes.
pub fn write_linear(name: &str, color: &[f32]) {
    std::fs::write(out_dir().join(name), bytemuck::cast_slice::<f32, u8>(color)).expect("written");
}

pub fn run(gpu: &Gpu, s: &Scene) {
    let t = Instant::now();
    let mut r = renderer(gpu, s);
    if let Ok(frames) = std::env::var("MASSIF_BENCH_FRAMES") {
        let mut spent = 0.0;
        for _ in 0..frames.parse::<u32>().expect("a count") {
            let c = r.render(&s.camera, &s.light, false).unwrap();
            spent += gpu.time(c);
        }
        let c = r.denoise(1.0).unwrap();
        spent += gpu.time(c);
        save(&format!("{}-old-view.png", s.name), SIZE[0], SIZE[1], &r.read_image().unwrap().2);
        return eprintln!("  old: {frames} samples and the filter in {spent:.0} ms");
    }
    gpu.queue.submit([]);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let upload = t.elapsed().as_secs_f64() * 1000.0;
    let (name, [w, h]) = (&s.name, SIZE);
    // The first frame waits for the shader to be made.
    let cmd = r.render(&s.camera, &s.light, false).unwrap();
    let first = gpu.time(cmd);
    let mut still: Vec<f64> = (0..20).map(|_| { let c = r.render(&s.camera, &s.light, false).unwrap(); gpu.time(c) }).collect();
    still.sort_by(f64::total_cmp);
    let mut filter: Vec<f64> = (0..10).map(|_| { let c = r.denoise(1.0).unwrap(); gpu.time(c) }).collect();
    filter.sort_by(f64::total_cmp);
    let m = r.memory();
    eprintln!("  old: upload {upload:.0} ms, first {first:.0} ms, sample best {:.1} middle {:.1} ms, filter {:.1} ms, memory scene {:.1} textures {:.1} image {:.1} MB", still[0], still[10], filter[0], m.scene as f64 / 1048576.0, m.textures as f64 / 1048576.0, m.image as f64 / 1048576.0);
    // The settled image, then how near it so many samples come.
    r.restart();
    while r.samples < enough() {
        let c = r.render(&s.camera, &s.light, false).unwrap();
        gpu.time(c);
    }
    let settled = r.read_image().unwrap().2;
    save(&format!("{name}-old-settled.png"), w, h, &settled);
    let samples = r.read_samples().unwrap();
    write_linear(&format!("{name}-old.f32"), &samples.color);
    let mut line = String::new();
    r.denoise = false;
    r.restart();
    let mut spent = 0.0;
    for n in [1u32, 2, 4, 8, 16, 64, 256] {
        while r.samples < n {
            let c = r.render(&s.camera, &s.light, false).unwrap();
            spent += gpu.time(c);
        }
        let raw = rmse(&r.read_image().unwrap().2, &settled);
        let c = r.denoise(1.0).unwrap();
        let f = gpu.time(c);
        let image = r.read_image().unwrap().2;
        line += &format!(" {n}: {spent:.0} ms raw {raw:.1} filtered {:.1};", rmse(&image, &settled));
        if [1, 4, 16].contains(&n) {
            save(&format!("{name}-old-{n:03}.png"), w, h, &image);
        }
        let _ = f;
    }
    eprintln!("  old error after samples:{line}");
    // The camera moves: what the app draws, one ray for 2 × 2 pixels,
    // denoised, started over each frame.
    let mut times = Vec::new();
    let speed = 20.0;
    for k in 0..30 {
        let c = r.render(&moved(&s.camera, k as f64 / 30.0, speed), &s.light, true).unwrap();
        let mut ms = gpu.time(c);
        let c = r.denoise(1.0).unwrap();
        ms += gpu.time(c);
        times.push(ms);
    }
    let last = moved(&s.camera, 29.0 / 30.0, speed);
    let moving = r.read_image().unwrap().2;
    save(&format!("{name}-old-moving.png"), w, h, &moving);
    r.restart();
    while r.samples < enough().min(512) {
        let c = r.render(&last, &s.light, false).unwrap();
        gpu.time(c);
    }
    let there = r.read_image().unwrap().2;
    save(&format!("{name}-old-moved-settled.png"), w, h, &there);
    times.sort_by(f64::total_cmp);
    eprintln!("  old moving: {:.1} ms a frame (worst {:.1}), error {:.1}", times[15], times[29], rmse(&moving, &there));
}
