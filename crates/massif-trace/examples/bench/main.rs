//! The benchmark of the path tracers: fixed scenes, seen by a still
//! camera and by one that moves.
//!
//! ```text
//! bench old [scene…]      today's engine (massif-render)
//! bench new [scene…]      the engine that comes after it (massif-trace)
//! bench rays [scene…]     the same rays by each way to follow them
//! bench edit [scene…]     a tile put again in both, to its image
//! bench check             the new engine's shaders, taken or not
//! bench export [scene…]   the scene for Blender (reference.py)
//! ```
//!
//! `MASSIF_BENCH_DIR`: where the images and numbers go;
//! `MASSIF_BENCH_SHADERS`: a folder to read the new engine's shaders from;
//! `MASSIF_BENCH_VIEW`: another view of a map's scene;
//! `MASSIF_BENCH_FRAMES`: that many frames and an image, nothing timed.

mod export;
mod mesh;
mod new;
mod old;
mod rays;
mod scenes;
mod sky_map;

use std::path::PathBuf;

pub fn out_dir() -> PathBuf {
    let dir = std::env::var_os("MASSIF_BENCH_DIR").map_or_else(|| std::env::temp_dir().join("massif-bench"), PathBuf::from);
    std::fs::create_dir_all(&dir).expect("the folder of the results");
    dir
}

/// What Metal says the device holds.
#[cfg(target_os = "macos")]
pub fn allocated(d: &wgpu::hal::metal::Device) -> u64 {
    use objc2_metal::MTLDevice;
    d.raw_device().currentAllocatedSize() as u64
}

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    pub fn open() -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("a graphics card");
        let ray = adapter.features() & wgpu::Features::EXPERIMENTAL_RAY_QUERY;
        eprintln!("{:?}, ray queries: {}", adapter.get_info().name, !ray.is_empty());
        // SAFETY: the ray queries are only used by the benchmark.
        let experimental_features = if ray.is_empty() { Default::default() } else { unsafe { wgpu::ExperimentalFeatures::enabled() } };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), required_features: ray, experimental_features, ..Default::default() })).expect("a device");
        Self { device, queue }
    }

    /// The first `bytes` of a buffer, read back.
    pub fn read(&self, from: &wgpu::Buffer, bytes: u64) -> Vec<u8> {
        let to = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(from, 0, &to, 0, bytes);
        self.queue.submit([enc.finish()]);
        to.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the graphics card answers");
        to.get_mapped_range(..).expect("mapped").to_vec()
    }

    /// Submit, wait, and how long it took, in milliseconds.
    pub fn time(&self, cmd: wgpu::CommandBuffer) -> f64 {
        let t = std::time::Instant::now();
        self.queue.submit([cmd]);
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the graphics card answers");
        t.elapsed().as_secs_f64() * 1000.0
    }
}

pub fn save(name: &str, w: u32, h: u32, rgba: &[u8]) {
    image::save_buffer(out_dir().join(name), rgba, w, h, image::ColorType::Rgba8).expect("the image written");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kind = args.first().map_or("", String::as_str);
    let names: Vec<&str> = if args.len() > 1 { args[1..].iter().map(String::as_str).collect() } else { scenes::NAMES.to_vec() };
    if let Some(dir) = std::env::var_os("MASSIF_BENCH_SHADERS") {
        let _ = massif_trace::SHADERS_FROM.set(dir.into());
    }
    let gpu = Gpu::open();
    if kind == "check" {
        // Every shader taken by the graphics card, and nothing drawn.
        let extent = massif_render::Extent { x0: 0, z0: 0, width: 1, depth: 1, min_y: 0, sections: 1 };
        massif_trace::Engine::new(&gpu.device, &gpu.queue, extent);
        return eprintln!("the shaders are taken");
    }
    for name in names {
        let Some(scene) = scenes::make(name, gpu.device.limits().max_texture_array_layers as usize) else {
            eprintln!("{name}: not here, skipped");
            continue;
        };
        eprintln!("{name}: {} chunks, {:.1} MB, built in {:.2} s", scene.chunks.len(), scene.chunks.iter().map(|c| c.bytes()).sum::<usize>() as f64 / 1048576.0, scene.build_s);
        match kind {
            "old" => old::run(&gpu, &scene),
            "new" => new::run(&gpu, &scene),
            "rays" => rays::run(&gpu, &scene),
            "edit" => new::edit(&gpu, &scene),
            "export" => export::run(&gpu, &scene),
            _ => eprintln!("bench old|new|rays|edit|export [scene…]"),
        }
    }
}
