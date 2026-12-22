//! Massif's second path tracer (docs/design/render-engine.md).
//!
//! A frame is a few short jobs for the graphics card: what each sample
//! sees, the sun and the glowing blocks on it, the light come by the sky
//! and the land, then that light laid over what the frames before found
//! at the same places, smoothed as much as its noise asks for, put back
//! on the textures, and gathered into the image shown. The view may move:
//! what was found stays. Once it stands still, the samples add up to the
//! plain mean of the paths, which nothing has smoothed.

mod arena;
mod bands;
pub mod noise;
pub mod scene;

use arena::storage;
pub use bands::Part;
use bands::{Costs, GROUP};
use bytemuck::{Pod, Zeroable};
use massif_render::scene::GpuChunk;
use massif_render::sky::{ATMOSPHERE, Sky, SkyState};
use massif_render::{Camera, Extent, GROUND_WGSL, Light, Materials};
use scene::Scene;

const PARAMS: &str = concat!(include_str!("../../massif-render/src/params.wgsl"), "\n", include_str!("../../massif-render/src/tone.wgsl"));

/// A folder the shaders are read from in place of those built in, for the
/// benchmark: to try changes to them without building again.
#[doc(hidden)]
pub static SHADERS_FROM: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// The shaders called `names`, one after the other.
fn shaders(names: &[&str]) -> String {
    let one = |name: &&str| {
        let built_in = match *name {
            "cast" => include_str!("shaders/cast.wgsl"),
            "scene" => include_str!("shaders/scene.wgsl"),
            "water" => include_str!("shaders/water.wgsl"),
            "frame" => include_str!("shaders/frame.wgsl"),
            "trace" => include_str!("shaders/trace.wgsl"),
            "temporal" => include_str!("shaders/temporal.wgsl"),
            "filter" => include_str!("shaders/filter.wgsl"),
            _ => include_str!("shaders/resolve.wgsl"),
        };
        SHADERS_FROM.get().and_then(|d| std::fs::read_to_string(d.join(format!("{name}.wgsl"))).ok()).unwrap_or_else(|| built_in.to_owned())
    };
    names.iter().map(one).collect::<Vec<_>>().join("\n")
}

/// The first engine's parameters (params.wgsl), kept while both live.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Params {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    sun: [f32; 4],
    sun_light: [f32; 4],
    air: [f32; 4],
    fog: [f32; 4],
    media: [f32; 4],
    lens: [f32; 4],
    clouds: [f32; 4],
    wind: [f32; 4],
    water: [f32; 4],
    wet: [f32; 4],
    size: [u32; 4],
    grid: [i32; 4],
    info: [u32; 4],
    flags: [u32; 4],
    tone: [f32; 4],
    history: [u32; 4],
    level_off: [u32; 16],
    level_w: [u32; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    jitter: [f32; 4],
    size: [u32; 4],
    counts: [u32; 4],
    options: [u32; 4],
    points: [[f32; 4]; 16],
}

/// How a frame is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Samples a side the light is found for, for each pixel a side of the
    /// image (1: one a pixel). Blocks and textures are seen at each pixel.
    pub scale: f32,
    /// Bounces of light at most.
    pub bounces: u32,
    /// Passes of the filter (0: none).
    pub passes: u32,
    /// One ray of indirect light for this many samples, each in its turn.
    pub every: u32,
    /// The most frames a light's history counts while the view moves.
    pub history: u32,
    /// Hold back rare bright paths.
    pub clamp: bool,
    /// What a job is to take at most, in milliseconds.
    pub budget: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self { scale: 1.0, bounces: 4, passes: 4, every: 1, history: 64, clamp: true, budget: 5.0 }
    }
}

struct Image {
    /// Samples a side, then the image shown.
    size: [u32; 4],
    seen: [wgpu::TextureView; 2],
    /// What the pixels shown see, where light is found for fewer samples.
    seen_shown: Option<wgpu::TextureView>,
    raw: [wgpu::TextureView; 2],
    direct: [wgpu::TextureView; 2],
    indirect: [wgpu::TextureView; 2],
    counts: [wgpu::TextureView; 2],
    smooth: [[wgpu::TextureView; 2]; 2],
    colour: wgpu::TextureView,
    plain: wgpu::TextureView,
    shown: [wgpu::TextureView; 2],
    settled: wgpu::Buffer,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bytes: u64,
}

/// What a pass has in its own group, by binding from 2 on.
#[derive(Clone, Copy)]
enum Slot {
    /// A texture read by its pixels.
    Tex,
    /// The packed first hits.
    Seen,
    Out(wgpu::TextureFormat),
    Uniform,
    Buffer,
}

struct Stage {
    /// Its place among the costs.
    pass: usize,
    label: &'static str,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    /// The bindings its slots have.
    at: Vec<u32>,
}

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub scene: Scene,
    sky: Sky,
    pub sea_level: f64,
    params: wgpu::Buffer,
    frame: wgpu::Buffer,
    /// The first row of each band there may be, and the way to it.
    bands: wgpu::BindGroup,
    costs: Vec<Costs>,
    blue: wgpu::Buffer,
    passes: Vec<wgpu::Buffer>,
    sampler: wgpu::Sampler,
    scene_layout: wgpu::BindGroupLayout,
    scene_group: Option<(u64, wgpu::BindGroup)>,
    primary: Stage,
    primary_shown: Stage,
    direct: Stage,
    indirect: Stage,
    temporal: Stage,
    spread: Stage,
    smooth: Stage,
    compose: Stage,
    resolve: Stage,
    image: Option<Image>,
    /// Frames drawn, and those since the view stands still.
    pub frames: u32,
    pub still: u32,
    before: Option<(Camera, Light, [f32; 2])>,
    changed: bool,
    pub options: Options,
}

/// A piece of a frame: what it is, and its commands, to be sent in order.
pub struct Job {
    pub label: &'static str,
    /// What it is a part of, for [`Engine::took`].
    pub part: Part,
    pub commands: wgpu::CommandBuffer,
}

const F16: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const F32: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const SEEN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;
/// The passes of the filter at most.
const PASSES: u32 = 6;
/// The passes of a frame, the filter's counted once.
const STAGES: usize = 9;
/// Bytes from a band's first row to the next one's: what every graphics
/// card takes.
const APART: u32 = 256;
/// Rows of the largest image: 8K upright.
const MOST_ROWS: u32 = 8192;

impl Engine {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, extent: Extent) -> Self {
        let scene_layout = scene_layout(device);
        let (band_layout, bands) = band_group(device, queue);
        let made = std::cell::Cell::new(0);
        let stage = |label: &'static str, body: &str, entry: &str, slots: &[(u32, Slot)]| make_stage(device, [&scene_layout, &band_layout], made.replace(made.get() + 1), label, body, entry, slots);
        let of = |name| shaders(&["cast", "scene", "water", "frame", name]);
        let (trace, temporal, filter, resolve) = (of("trace"), of("temporal"), of("filter"), of("resolve"));
        use Slot::*;
        let smooth_slots = [(2, Seen), (3, Tex), (4, Tex), (5, Tex), (6, Out(F16)), (7, Out(F16)), (8, Uniform)];
        let uniform = |label: &str, bytes: u64| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: bytes, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let blue = storage(device, "trace blue noise", (noise::SIDE * noise::SIDE * 4) as u64);
        queue.write_buffer(&blue, 0, bytemuck::cast_slice(&noise::blue()));
        let passes = (0..PASSES)
            .map(|k| {
                let b = uniform("trace filter", 16);
                let words = [1u32 << k, 2.5f32.to_bits(), 15.0f32.to_bits(), 0];
                queue.write_buffer(&b, 0, bytemuck::cast_slice(&words));
                b
            })
            .collect();
        Self {
            primary: stage("primary", &trace, "primary", &[(2, Out(SEEN))]),
            primary_shown: stage("primary_shown", &trace, "primary_shown", &[(2, Out(SEEN))]),
            direct: stage("direct", &trace, "direct", &[(3, Seen), (4, Out(F16))]),
            indirect: stage("indirect", &trace, "indirect", &[(3, Seen), (4, Out(F16))]),
            temporal: stage("temporal", &temporal, "main", &[(2, Seen), (3, Seen), (4, Tex), (5, Tex), (6, Tex), (7, Tex), (8, Tex), (9, Out(F32)), (10, Out(F32)), (11, Out(F16))]),
            spread: stage("spread", &filter, "spread", &smooth_slots),
            smooth: stage("smooth", &filter, "smooth_pass", &smooth_slots),
            compose: stage("compose", &resolve, "compose", &[(2, Seen), (3, Tex), (4, Tex), (5, Tex), (6, Tex), (7, Out(F16)), (8, Out(F16)), (15, Tex), (16, Tex), (17, Seen)]),
            resolve: stage("resolve", &resolve, "resolve", &[(9, Tex), (10, Tex), (11, Tex), (12, Out(F16)), (13, Out(wgpu::TextureFormat::Rgba8Unorm)), (14, Buffer)]),
            scene: Scene::new(device, queue, extent),
            sky: Sky::new(device),
            sea_level: 63.0,
            params: uniform("trace params", size_of::<Params>() as u64),
            frame: uniform("trace frame", size_of::<Frame>() as u64),
            bands,
            costs: (0..STAGES).map(|_| Costs::default()).collect(),
            blue,
            passes,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("trace textures"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            scene_layout,
            scene_group: None,
            image: None,
            frames: 0,
            still: 0,
            before: None,
            changed: false,
            options: Options::default(),
            device: device.clone(),
            queue: queue.clone(),
        }
    }

    pub fn sync_materials(&mut self, m: &Materials) {
        self.changed |= self.scene.sync_materials(m);
    }

    /// Put built chunks in the scene. What was found elsewhere stays.
    pub fn put(&mut self, chunks: &[GpuChunk]) -> bool {
        self.changed = true;
        self.scene.put(chunks)
    }

    /// The size of the image shown.
    pub fn resize(&mut self, w: u32, h: u32) {
        let s = self.options.scale.clamp(0.25, 1.0);
        let size = [((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1), w.max(1), h.max(1)];
        if self.image.as_ref().is_some_and(|i| i.size == size) {
            return;
        }
        self.image = Some(Image::new(&self.device, size));
        self.before = None;
    }

    pub fn image(&self) -> Option<&wgpu::Texture> {
        self.image.as_ref().map(|i| &i.texture)
    }

    /// The plain mean of the samples since the view stands still: light,
    /// linear, three floats and a weight a pixel.
    pub fn settled(&self) -> Option<&wgpu::Buffer> {
        self.image.as_ref().map(|i| &i.settled)
    }

    /// Bytes on the card: the blocks, the textures, the image's buffers.
    pub fn memory(&self) -> [u64; 3] {
        let (blocks, textures) = self.scene.memory();
        [blocks, textures + self.sky.bytes(), self.image.as_ref().map_or(0, |i| i.bytes)]
    }

    /// The scene's layout and group, for the benchmark's own passes: after
    /// a frame.
    #[doc(hidden)]
    pub fn scene_parts(&self) -> (&wgpu::BindGroupLayout, &wgpu::BindGroup) {
        (&self.scene_layout, &self.scene_group.as_ref().expect("a frame first").1)
    }

    /// How long a job took, in milliseconds: the next frames' are cut by it.
    pub fn took(&mut self, part: Part, ms: f32) {
        self.costs[part.pass].measured(part.from, part.rows, ms);
    }

    /// Start as if nothing had been drawn.
    pub fn forget(&mut self) {
        self.before = None;
    }

    /// The parameters both engines share.
    fn params(&self, camera: &Camera, light: &Light, size: [u32; 4], altitude: f32) -> Params {
        let e = self.scene.extent;
        let origin = [e.x0 as f64 * 16.0, e.min_y as f64, e.z0 as f64 * 16.0];
        let b = camera.basis();
        let tan = (camera.fov_y * 0.5).tan();
        let (sun, strength, tint) = light.source();
        let mut p = Params::zeroed();
        p.eye = [(camera.eye[0] - origin[0]) as f32, (camera.eye[1] - origin[1]) as f32, (camera.eye[2] - origin[2]) as f32, tan];
        p.right = [b.right.x, b.right.y, b.right.z, size[2] as f32 / size[3] as f32];
        // The angle of a pixel shown: textures keep its detail.
        p.up = [b.up.x, b.up.y, b.up.z, 2.0 * tan / size[3] as f32];
        p.forward = [b.forward.x, b.forward.y, b.forward.z, light.exposure];
        p.sun = [sun.x, sun.y, sun.z, light.sun_radius.cos()];
        p.sun_light = [tint[0] * strength, tint[1] * strength, tint[2] * strength, light.sky_strength];
        p.air = [light.air, light.haze, light.haze_g, altitude];
        p.fog = [light.fog, light.fog_height - origin[1] as f32, light.fog_falloff.max(0.5), light.fog_g];
        p.media = [light.shafts as u8 as f32, (self.sea_level - origin[1]) as f32, light.emission, light.aperture];
        p.lens = [light.focus.max(0.1), light.sea as u8 as f32, self.scene.quad_base as f32, 0.0];
        p.water = [light.waves, 1.0 / light.wave_size.max(0.5), light.time, if light.real_water { light.water_clarity.max(0.01) } else { 0.0 }];
        p.size = [size[0], size[1], self.frames, self.still];
        p.grid = [e.width as i32, e.depth as i32, e.sections as i32 * 16, e.sections as i32];
        p.info = [self.scene.stride(), self.scene.levels.len() as u32, self.options.bounces, 0];
        p.flags = [0, 0, 0, light.view];
        p.tone = light.tone().params();
        p.history = [0, self.scene.fine_base, 0, 0];
        for (l, &(w, _, at)) in self.scene.levels.iter().enumerate() {
            (p.level_off[l], p.level_w[l]) = (at, w);
        }
        p
    }

    /// The next frame, as jobs to send in order. Empty before
    /// [`Self::resize`].
    pub fn render(&mut self, camera: &Camera, light: &Light) -> Vec<Job> {
        let Some(size) = self.image.as_ref().map(|i| i.size) else { return Vec::new() };
        // The view stands still when nothing changed; another light keeps
        // little of the light found, a block changed a little more.
        let relit = self.before.as_ref().is_some_and(|b| b.1 != *light);
        let moved = self.before.as_ref().is_none_or(|b| b.0 != *camera);
        self.still = if moved || relit || self.changed { 0 } else { self.still + 1 };
        let history = match (self.still, relit || self.changed) {
            (_, true) => 6,
            (0, _) => self.options.history,
            _ => 1 << 20,
        };
        self.changed = false;
        let altitude = ((camera.eye[1] - self.sea_level).max(0.0) / 1000.0 * 100.0).round() as f32 / 100.0 + 0.02;
        let (sun, ..) = light.source();
        let mut first = self.device.create_command_encoder(&Default::default());
        self.sky.update(&self.queue, &mut first, SkyState { sun: sun.to_array(), rayleigh: light.air, mie: light.haze, mie_g: light.haze_g, altitude });
        let params = self.params(camera, light, size, altitude);
        let n = self.frames;
        let jitter = noise::point(n, 77);
        let (last, last_light, last_jitter) = self.before.unwrap_or((*camera, *light, jitter));
        let old = self.params(&last, &last_light, size, altitude);
        let mut points = [[0.0; 4]; 16];
        for (k, p) in points.iter_mut().enumerate() {
            let (a, b) = (noise::point(n, k as u32 * 2), noise::point(n, k as u32 * 2 + 1));
            *p = [a[0], a[1], b[0], b[1]];
        }
        let o = self.options;
        let frame = Frame {
            eye: old.eye,
            right: old.right,
            up: old.up,
            forward: old.forward,
            jitter: [jitter[0], jitter[1], last_jitter[0], last_jitter[1]],
            size,
            counts: [n, self.still, history, self.before.is_some() as u32],
            options: [o.bounces, o.passes, o.clamp as u32, o.every.max(1)],
            points,
        };
        self.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        self.queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));
        if self.scene_group.as_ref().is_none_or(|g| g.0 != self.scene.generation) {
            self.scene_group = Some((self.scene.generation, self.scene_group()));
        }
        let scene = &self.scene_group.as_ref().expect("made").1;
        let i = self.image.as_ref().expect("resized");
        let (now, was) = ((n & 1) as usize, (n & 1) as usize ^ 1);
        let mut jobs = Vec::new();
        let costs = &mut self.costs;
        let mut run = |stage: &Stage, label: &'static str, views: &[&wgpu::TextureView], buffer: Option<&wgpu::Buffer>, area: [u32; 2]| {
            let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: self.frame.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: self.blue.as_entire_binding() }];
            entries.extend(stage.at.iter().zip(views).map(|(&binding, v)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }));
            if let Some(b) = buffer {
                entries.push(wgpu::BindGroupEntry { binding: *stage.at.last().expect("slots"), resource: b.as_entire_binding() });
            }
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(stage.label), layout: &stage.layout, entries: &entries });
            let rows = area[1].div_ceil(GROUP).min(MOST_ROWS / GROUP);
            // (Not measured yet: as if a pass took 60 ms for a million pixels.)
            let guess = area[0] as f32 * GROUP as f32 * 6e-5;
            for (from, rows) in costs[stage.pass].cut(rows, o.budget, guess) {
                let mut enc = if jobs.is_empty() { std::mem::replace(&mut first, self.device.create_command_encoder(&Default::default())) } else { self.device.create_command_encoder(&Default::default()) };
                {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(stage.label), timestamp_writes: None });
                    pass.set_pipeline(&stage.pipeline);
                    pass.set_bind_group(0, scene, &[]);
                    pass.set_bind_group(1, &group, &[]);
                    pass.set_bind_group(2, &self.bands, &[from * APART]);
                    pass.dispatch_workgroups(area[0].div_ceil(8), rows, 1);
                }
                jobs.push(Job { label, part: Part { pass: stage.pass, from, rows }, commands: enc.finish() });
            }
        };
        let taken = [size[0], size[1]];
        run(&self.primary, "primary", &[&i.seen[now]], None, taken);
        run(&self.direct, "direct", &[&i.seen[now], &i.raw[0]], None, taken);
        run(&self.indirect, "indirect", &[&i.seen[now], &i.raw[1]], None, taken);
        run(&self.temporal, "temporal", &[&i.seen[now], &i.seen[was], &i.raw[0], &i.raw[1], &i.direct[was], &i.indirect[was], &i.counts[was], &i.direct[now], &i.indirect[now], &i.counts[now]], None, taken);
        let passes = o.passes.min(PASSES);
        run(&self.spread, "spread", &[&i.seen[now], &i.direct[now], &i.indirect[now], &i.counts[now], &i.smooth[0][0], &i.smooth[0][1]], Some(&self.passes[0]), taken);
        for k in 0..passes {
            let (a, b) = ((k & 1) as usize, (k & 1) as usize ^ 1);
            run(&self.smooth, "smooth", &[&i.seen[now], &i.smooth[a][0], &i.smooth[a][1], &i.counts[now], &i.smooth[b][0], &i.smooth[b][1]], Some(&self.passes[k as usize]), taken);
        }
        let end = &i.smooth[(passes & 1) as usize];
        let shown = [size[2], size[3]];
        if let Some(seen) = &i.seen_shown {
            run(&self.primary_shown, "primary", &[seen], None, shown);
        }
        run(&self.compose, "compose", &[i.seen_shown.as_ref().unwrap_or(&i.seen[now]), &end[0], &end[1], &i.raw[0], &i.raw[1], &i.colour, &i.plain, &i.direct[now], &i.indirect[now], &i.seen[now]], None, shown);
        run(&self.resolve, "resolve", &[&i.colour, &i.plain, &i.shown[was], &i.shown[now], &i.view], Some(&i.settled), shown);
        self.before = Some((*camera, *light, jitter));
        self.frames = self.frames.wrapping_add(1);
        jobs
    }

    fn scene_group(&self) -> wgpu::BindGroup {
        let s = &self.scene;
        fn b(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
        }
        fn t(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
        }
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("trace scene"),
            layout: &self.scene_layout,
            entries: &[
                b(0, &self.params),
                b(1, &s.grid),
                b(2, &s.records.buffer),
                b(3, &s.tree.buffer),
                b(4, &s.voxels.buffer),
                b(5, &s.pyramid),
                b(6, &s.materials),
                t(9, &s.atlas),
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                t(11, self.sky.transmittance()),
                t(12, self.sky.multi()),
                t(13, self.sky.sky_view()),
                wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::Sampler(self.sky.sampler()) },
                b(15, &s.lights),
                t(18, &s.fine),
            ],
        })
    }
}

/// The shaders' part about the scene, for the benchmark.
#[doc(hidden)]
pub fn scene_source() -> String {
    format!("{ATMOSPHERE}\n{PARAMS}\n{GROUND_WGSL}\n{}", shaders(&["cast", "scene"]))
}

fn scene_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
    let buffer = |binding| entry(binding, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None });
    let texture = |binding, view_dimension| entry(binding, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false });
    let sampler = |binding| entry(binding, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering));
    let (flat, array) = (wgpu::TextureViewDimension::D2, wgpu::TextureViewDimension::D2Array);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("trace scene"),
        entries: &[
            entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            buffer(1),
            buffer(2),
            buffer(3),
            buffer(4),
            buffer(5),
            buffer(6),
            texture(9, array),
            sampler(10),
            texture(11, flat),
            texture(12, flat),
            texture(13, flat),
            sampler(14),
            buffer(15),
            texture(18, array),
        ],
    })
}

/// The first rows of the bands, one after the other, taken by an offset.
fn band_group(device: &wgpu::Device, queue: &wgpu::Queue) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let count = MOST_ROWS / GROUP;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("trace bands"), size: (count * APART) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut words = vec![0u32; (count * APART / 4) as usize];
    for k in 0..count {
        words[(k * APART / 4) as usize] = k * GROUP;
    }
    queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&words));
    let size = std::num::NonZeroU64::new(16);
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("trace bands"),
        entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: size }, count: None }],
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("trace bands"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &buffer, offset: 0, size }) }],
    });
    (layout, group)
}

fn make_stage(device: &wgpu::Device, [scene, bands]: [&wgpu::BindGroupLayout; 2], pass: usize, label: &'static str, body: &str, entry: &str, slots: &[(u32, Slot)]) -> Stage {
    let source = format!("{ATMOSPHERE}\n{PARAMS}\n{GROUND_WGSL}\n{body}");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(source.into()) });
    let entry_of = |binding: u32, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
    let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    let texture = |sample_type| wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    let mut entries = vec![entry_of(0, buffer(wgpu::BufferBindingType::Uniform)), entry_of(1, buffer(wgpu::BufferBindingType::Storage { read_only: true }))];
    entries.extend(slots.iter().map(|&(at, slot)| {
        let ty = match slot {
            Slot::Tex => texture(wgpu::TextureSampleType::Float { filterable: false }),
            Slot::Seen => texture(wgpu::TextureSampleType::Uint),
            Slot::Out(format) => wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 },
            Slot::Uniform => buffer(wgpu::BufferBindingType::Uniform),
            Slot::Buffer => buffer(wgpu::BufferBindingType::Storage { read_only: false }),
        };
        entry_of(at, ty)
    }));
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &entries });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(scene), Some(&layout), Some(bands)], immediate_size: 0 });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(label), layout: Some(&pipeline_layout), module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
    Stage { pass, label, pipeline, layout, at: slots.iter().map(|s| s.0).collect() }
}

impl Image {
    fn new(device: &wgpu::Device, size: [u32; 4]) -> Self {
        let mut bytes = 0;
        let mut make = |label: &str, [w, h]: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            bytes += w as u64 * h as u64 * format.block_copy_size(None).unwrap_or(4) as u64;
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let none = wgpu::TextureUsages::empty();
        let (taken, shown) = ([size[0], size[1]], [size[2], size[3]]);
        let mut view = |label: &str, at: [u32; 2], format| make(label, at, format, none).create_view(&Default::default());
        let mut pair = |label: &str, at: [u32; 2], format| [view(label, at, format), view(label, at, format)];
        let (seen, raw, direct, indirect, counts) = (pair("seen", taken, SEEN), pair("raw", taken, F16), pair("direct", taken, F32), pair("indirect", taken, F32), pair("counts", taken, F16));
        let smooth = [pair("smooth", taken, F16), pair("smooth", taken, F16)];
        let [colour, plain] = pair("colour", shown, F16);
        let shown_views = pair("shown", shown, F16);
        let seen_shown = (taken != shown).then(|| view("seen shown", shown, SEEN));
        let texture = make("trace image", shown, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::COPY_SRC);
        let settled = storage(device, "trace settled", shown[0] as u64 * shown[1] as u64 * 16);
        bytes += settled.size();
        Self { size, seen, seen_shown, raw, direct, indirect, counts, smooth, colour, plain, shown: shown_views, settled, view: texture.create_view(&Default::default()), texture, bytes }
    }
}

#[cfg(test)]
mod tests;
