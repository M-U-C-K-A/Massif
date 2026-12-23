//! The drawn looks, Comic, Neon, Old Map, Paper Cut and Ukiyo-e: images of their own from the scene the
//! path tracer has, drawn by the graphics card (see `look.wgsl`,
//! and beside it the pictures of the last three, each a file): what each
//! pixel sees and a hard shadow, lines of ink or of light where that
//! changes, contours that follow the hills, a sky of its own.
//!
//! A sample of one stands for a sample of the path tracer: it goes into the
//! same image, in the same bands of rows beside the interface's frames
//! ([`crate::live`]), and the stills and animations saved come out of the
//! same passes. It has no grain: the first is the image already, the next
//! ones smooth its edges ([`SAMPLES`] are enough).
//!
//! The land's contours and slopes are read in a map of its height seen from
//! above, trees and roofs left out, made by the graphics card when the scene
//! changed (a few short jobs before the next sample).

use bytemuck::{Pod, Zeroable};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Samples a pixel after which an image in a drawn look no longer changes to
/// the eye.
pub const SAMPLES: u32 = 32;

/// The ground's map is at most this many pixels a side: past as many blocks,
/// a pixel is of several.
const GROUND: u32 = 2048;
/// Pixels of it one job for the graphics card makes: looked for down through
/// the scene, or smoothed.
const LOOKED: u32 = 1 << 17;
const SMOOTHED: u32 = 1 << 19;
/// The rows of the glow's image, whatever the size of the one shown.
const GLOW_ROWS: u32 = 270;

/// `K` of look.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    style: u32,
    texel: f32,
    ground: [u32; 2],
    ink: u32,
    _pad: u32,
}

/// The passes, one set for each picture (see [`family`]).
pub(crate) struct Looks {
    layout: wgpu::BindGroupLayout,
    ground: [wgpu::ComputePipeline; 3],
    look: wgpu::ComputePipeline,
    ink: wgpu::ComputePipeline,
    bright: wgpu::ComputePipeline,
    half: wgpu::ComputePipeline,
    blur: [wgpu::ComputePipeline; 2],
    show: wgpu::ComputePipeline,
}

/// The sets of passes there are.
pub(crate) const FAMILIES: usize = 4;

/// Which set of passes draws `style`: Comic and Neon share one; each of the
/// others has its own, made when it is first chosen, so that none waits for
/// the others' to compile.
pub(crate) fn family(style: u32) -> usize {
    match crate::style::base(style) {
        crate::style::OLD_MAP => 1,
        crate::style::PAPER_CUT => 2,
        crate::style::UKIYO_E => 3,
        _ => 0,
    }
}

/// The shaders of a set of passes, after the path tracer's.
pub(crate) fn sources(family: usize) -> Vec<(&'static str, &'static str)> {
    let mut parts = vec![("look.wgsl", include_str!("look.wgsl"))];
    parts.push(if family == 0 { ("plain.wgsl", include_str!("plain.wgsl")) } else { ("drawn.wgsl", include_str!("drawn.wgsl")) });
    match family {
        1 => parts.push(("old_map.wgsl", include_str!("old_map.wgsl"))),
        2 => parts.push(("paper_cut.wgsl", include_str!("paper_cut.wgsl"))),
        3 => parts.push(("ukiyo_e.wgsl", include_str!("ukiyo_e.wgsl"))),
        _ => {}
    }
    parts
}

impl Looks {
    /// `scene`: the layout of the path tracer's bindings; `source`: its
    /// shaders with look.wgsl and a picture's after them.
    pub fn new(device: &wgpu::Device, scene: &wgpu::BindGroupLayout, source: String) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("massif render look"), source: wgpu::ShaderSource::Wgsl(massif_core::shader_texts::made("massif render look", source).into()) });
        let read = |binding: u32, filterable: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let write = |binding: u32, format: wgpu::TextureFormat| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("massif render look"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                read(1, false),
                write(2, wgpu::TextureFormat::Rg32Float),
                read(3, true),
                read(4, true),
                write(5, wgpu::TextureFormat::Rgba16Float),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("massif render look"), bind_group_layouts: &[Some(scene), Some(&layout)], immediate_size: 0 });
        let pipeline = |entry: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("massif render look"), layout: Some(&pipeline_layout), module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
        Self {
            ground: [pipeline("ground_main"), pipeline("smooth_x"), pipeline("smooth_z")],
            look: pipeline("look_main"),
            ink: pipeline("ink_main"),
            bright: pipeline("bright_main"),
            half: pipeline("half_main"),
            blur: [pipeline("blur_x"), pipeline("blur_y")],
            show: pipeline("show_main"),
            layout,
        }
    }
}

/// Of which states of the scene the ground's map is (0: none): the last
/// whole one; the one being made, and its next job.
#[derive(Default)]
struct Mapped {
    whole: u64,
    going: u64,
    next: u32,
}

/// A look over one scene, at one size: its passes and their textures. A
/// clone shares them.
#[derive(Clone)]
pub(crate) struct Drawing {
    looks: Arc<Looks>,
    /// With its ink (see [`crate::style::in_ink`]).
    pub style: u32,
    /// The image's size.
    pub size: [u32; 2],
    ground: [u32; 2],
    /// The ground's map, and what it is smoothed through.
    land: [wgpu::TextureView; 2],
    glow: [[u32; 2]; 2],
    /// Look for the ground, smooth it along x, along z.
    bake: [wgpu::BindGroup; 3],
    draw: wgpu::BindGroup,
    /// The glow: bright, blurred along x and y, a quarter of it, blurred
    /// likewise; the image shown.
    bloom: [wgpu::BindGroup; 6],
    show: wgpu::BindGroup,
    mapped: Arc<Mutex<Mapped>>,
    bytes: u64,
}

fn texture(device: &wgpu::Device, [width, height]: [u32; 2], format: wgpu::TextureFormat) -> wgpu::TextureView {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("massif render look"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    t.create_view(&Default::default())
}

impl Drawing {
    /// `blocks`: the scene's sides; `before`: what the scene was drawn with
    /// at another size or in another look, whose map of the ground stays.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, looks: Arc<Looks>, style: u32, size: [u32; 2], blocks: [u32; 2], before: Option<&Self>) -> Self {
        let texel = blocks[0].max(blocks[1]).div_ceil(GROUND).max(1);
        let ground = blocks.map(|b| b.div_ceil(texel).max(1));
        let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("massif render look"), size: size_of::<Uniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        queue.write_buffer(&uniform, 0, bytemuck::bytes_of(&Uniform { style: crate::style::base(style), texel: texel as f32, ground, ink: crate::style::ink(style), _pad: 0 }));
        // The ground's map and the glow are made between two textures each;
        // what a pass does not use is one of 1 × 1.
        const HEIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;
        const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
        let (land, mapped) = match before.filter(|b| b.ground == ground) {
            Some(b) => (b.land.clone(), b.mapped.clone()),
            None => ([texture(device, ground, HEIGHT), texture(device, ground, HEIGHT)], Arc::default()),
        };
        let rows = GLOW_ROWS.min(size[1]);
        let wide = [(size[0] as u64 * rows as u64).div_ceil(size[1] as u64).max(1) as u32, rows];
        let glow = [wide, wide.map(|s| s.div_ceil(4))];
        let (near, near2) = (texture(device, glow[0], LIGHT), texture(device, glow[0], LIGHT));
        let (far, far2) = (texture(device, glow[1], LIGHT), texture(device, glow[1], LIGHT));
        let (no_land, no_land2) = (texture(device, [1; 2], HEIGHT), texture(device, [1; 2], HEIGHT));
        let (no_glow, no_glow2) = (texture(device, [1; 2], LIGHT), texture(device, [1; 2], LIGHT));
        let group = |ground_in: &wgpu::TextureView, ground_out: &wgpu::TextureView, a: &wgpu::TextureView, b: &wgpu::TextureView, out: &wgpu::TextureView| {
            let view = |binding: u32, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("massif render look"),
                layout: &looks.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }, view(1, ground_in), view(2, ground_out), view(3, a), view(4, b), view(5, out)],
            })
        };
        let bake = |from, to| group(from, to, &no_glow, &no_glow, &no_glow2);
        let light = |from, to| group(&no_land, &no_land2, from, &no_glow, to);
        let texels = |s: [u32; 2]| s[0] as u64 * s[1] as u64;
        Self {
            bake: [bake(&no_land, &land[0]), bake(&land[0], &land[1]), bake(&land[1], &land[0])],
            draw: group(&land[0], &no_land2, &no_glow, &no_glow, &no_glow2),
            bloom: [light(&no_glow, &near), light(&near, &near2), light(&near2, &near), light(&near, &far), light(&far, &far2), light(&far2, &far)],
            show: group(&no_land, &no_land2, &near, &far, &no_glow2),
            looks,
            style,
            size,
            ground,
            land,
            glow,
            mapped,
            bytes: texels(ground) * 16 + (texels(glow[0]) + texels(glow[1])) * 16,
        }
    }

    /// What its textures take on the graphics card.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Whether the ground's map is of the scene's state `scene`.
    pub fn knows(&self, scene: u64) -> bool {
        self.mapped().whole == scene
    }

    fn mapped(&self) -> MutexGuard<'_, Mapped> {
        self.mapped.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The job the map of the scene's state `scene` goes on from: a view
    /// that starts its image over and over still ends it.
    pub fn next_job(&self, scene: u64) -> u32 {
        let m = self.mapped();
        if m.going == scene { m.next } else { 0 }
    }

    /// The jobs that make the ground's map, each one's first row the
    /// parameters are to have (`lens.w`): none past the last.
    pub fn ground_job(&self, k: u32) -> Option<u32> {
        self.job(k).map(|(_, y, _)| y)
    }

    fn job(&self, k: u32) -> Option<(usize, u32, u32)> {
        let [w, h] = self.ground;
        let mut k = k;
        for pass in 0..3 {
            let rows = (if pass == 0 { LOOKED } else { SMOOTHED } / w).max(8) / 8 * 8;
            let jobs = h.div_ceil(rows);
            if k < jobs {
                return Some((pass, k * rows, rows.min(h - k * rows)));
            }
            k -= jobs;
        }
        None
    }

    fn pass(encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::ComputePipeline, scene: &wgpu::BindGroup, own: &wgpu::BindGroup, [w, h]: [u32; 2]) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("massif render look"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, scene, &[]);
        pass.set_bind_group(1, own, &[]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
    }

    /// The `k`th job of the ground's map, of the scene's state `state`;
    /// whether it is the last.
    pub fn encode_ground(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::BindGroup, k: u32, state: u64) -> bool {
        let Some((pass, _, rows)) = self.job(k) else { return true };
        Self::pass(encoder, &self.looks.ground[pass], scene, &self.bake[pass], [self.ground[0], rows]);
        let last = self.job(k + 1).is_none();
        let mut m = self.mapped();
        (m.going, m.next) = (state, k + 1);
        if last {
            m.whole = state;
        }
        last
    }

    /// What the eyes see in `rows` rows from the parameters' first.
    pub fn encode_look(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::BindGroup, rows: u32) {
        Self::pass(encoder, &self.looks.look, scene, &self.draw, [self.size[0], rows]);
    }

    /// The lines over it, and the sample added to those before.
    pub fn encode_ink(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::BindGroup, rows: u32) {
        Self::pass(encoder, &self.looks.ink, scene, &self.draw, [self.size[0], rows]);
    }

    /// The image shown, from the samples as they are.
    pub fn encode_show(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::BindGroup) {
        if self.style == crate::style::NEON {
            let l = &self.looks;
            let passes = [(&l.bright, 0), (&l.blur[0], 0), (&l.blur[1], 0), (&l.half, 1), (&l.blur[0], 1), (&l.blur[1], 1)];
            for (group, (pipeline, level)) in self.bloom.iter().zip(passes) {
                Self::pass(encoder, pipeline, scene, group, self.glow[level]);
            }
        }
        Self::pass(encoder, &self.looks.show, scene, &self.show, self.size);
    }
}
