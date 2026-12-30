//! The rain's drops over the image: a layer of them made by the graphics
//! card from the scene (`rain.wgsl`), then put over what the samples gave,
//! denoised or not (`rain_over.wgsl`). The light the rain leaves, the wet
//! ground and the rings on the water are the path tracer's (`trace.wgsl`),
//! compiled apart for them.
//!
//! Without rain, none of this is made, and the path tracer is what it would
//! be without these files: not a bit of its images changes.

use std::sync::Arc;

const LAYER: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;

/// The path tracer for an image it rains in, and the two passes.
pub(crate) struct Passes {
    trace: wgpu::ComputePipeline,
    layer: wgpu::ComputePipeline,
    layer_layout: wgpu::BindGroupLayout,
    over: wgpu::ComputePipeline,
    over_layout: wgpu::BindGroupLayout,
}

impl Passes {
    /// `scene`: the layout of the path tracer's bindings; `source`: its
    /// shaders with rain.wgsl after them.
    pub fn new(device: &wgpu::Device, scene: &wgpu::BindGroupLayout, source: String) -> Self {
        let entry = |binding: u32, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let write = |binding: u32, format: wgpu::TextureFormat| entry(binding, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format, view_dimension: wgpu::TextureViewDimension::D2 });
        let read = |binding: u32, sample_type: wgpu::TextureSampleType| entry(binding, wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false });
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("massif render rain"), entries });
        let layer_layout = layout(&[write(0, LAYER)]);
        let over_layout = layout(&[read(0, wgpu::TextureSampleType::Float { filterable: false }), read(1, wgpu::TextureSampleType::Uint), write(2, crate::gpu::IMAGE_FORMAT)]);
        let pipeline = |module: &wgpu::ShaderModule, entry: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("massif render rain"), bind_group_layouts: groups, immediate_size: 0 });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("massif render rain"), layout: Some(&layout), module, entry_point: Some(entry), compilation_options: Default::default(), cache: None })
        };
        let drops = crate::shaders::module(device, "massif render rain", source);
        let over = crate::shaders::module(device, "massif render rain over", crate::shaders::source(&[("rain_over.wgsl", include_str!("rain_over.wgsl"))]));
        Self { trace: pipeline(&drops, "main", &[Some(scene)]), layer: pipeline(&drops, "rain_main", &[Some(scene), Some(&layer_layout)]), over: pipeline(&over, "over_main", &[Some(&over_layout)]), layer_layout, over_layout }
    }
}

/// The rain over an image of one size. A clone shares its textures.
#[derive(Clone)]
pub(crate) struct Rain {
    passes: Arc<Passes>,
    pub size: [u32; 2],
    image: wgpu::Texture,
    layer: wgpu::Texture,
    out: wgpu::Texture,
    drops: wgpu::BindGroup,
    over: wgpu::BindGroup,
}

impl Rain {
    pub fn new(device: &wgpu::Device, passes: Arc<Passes>, image: &wgpu::Texture) -> Self {
        let size = [image.width(), image.height()];
        let texture = |format, usage| {
            let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
            device.create_texture(&wgpu::TextureDescriptor { label: Some("massif render rain"), size: extent, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
        };
        let layer = texture(LAYER, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let out = texture(crate::gpu::IMAGE_FORMAT, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let view = |t: &wgpu::Texture, usage| t.create_view(&wgpu::TextureViewDescriptor { usage: Some(usage), ..Default::default() });
        let (sampled, stored) = (wgpu::TextureUsages::TEXTURE_BINDING, wgpu::TextureUsages::STORAGE_BINDING);
        let group = |layout, views: &[&wgpu::TextureView]| {
            let entries: Vec<_> = views.iter().enumerate().map(|(k, v)| wgpu::BindGroupEntry { binding: k as u32, resource: wgpu::BindingResource::TextureView(v) }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("massif render rain"), layout, entries: &entries })
        };
        let drops = group(&passes.layer_layout, &[&view(&layer, stored)]);
        let over = group(&passes.over_layout, &[&view(image, sampled), &view(&layer, sampled), &view(&out, stored)]);
        Self { passes, size, image: image.clone(), layer, out, drops, over }
    }

    /// What traces the samples of an image it rains in.
    pub fn trace(&self) -> &wgpu::ComputePipeline {
        &self.passes.trace
    }

    /// Whether the layer is to be made again for the image of `samples`
    /// samples: what it is made from, how far things are, soon settles.
    pub fn due(samples: u32) -> bool {
        samples.is_power_of_two() || samples.is_multiple_of(64)
    }

    /// The layer made, from the parameters and the samples there are.
    pub fn encode_drops(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::BindGroup) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("massif render rain"), timestamp_writes: None });
        pass.set_pipeline(&self.passes.layer);
        pass.set_bind_group(0, scene, &[]);
        pass.set_bind_group(1, &self.drops, &[]);
        pass.dispatch_workgroups(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
    }

    /// The layer over the image just drawn.
    pub fn encode_over(&self, encoder: &mut wgpu::CommandEncoder) {
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("massif render rain over"), timestamp_writes: None });
            pass.set_pipeline(&self.passes.over);
            pass.set_bind_group(0, &self.over, &[]);
            pass.dispatch_workgroups(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
        }
        encoder.copy_texture_to_texture(self.out.as_image_copy(), self.image.as_image_copy(), self.image.size());
    }

    /// The bytes of a row of the layer as [`Self::encode_read`] lays them.
    pub fn row(&self) -> u32 {
        (self.size[0] * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
    }

    /// The layer copied into `buffer`, from `offset` on.
    pub fn encode_read(&self, encoder: &mut wgpu::CommandEncoder, buffer: &wgpu::Buffer, offset: u64) {
        let layout = wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(self.row()), rows_per_image: Some(self.size[1]) };
        encoder.copy_texture_to_buffer(self.layer.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer, layout }, self.layer.size());
    }

    /// What its textures take on the graphics card.
    pub fn bytes(&self) -> u64 {
        self.size[0] as u64 * self.size[1] as u64 * 12
    }
}

/// The rain's drops read back with the samples of an image, for one made
/// from them on the processor.
#[derive(Clone)]
pub struct RainLayer {
    /// Two words a pixel, as rain.wgsl has them.
    words: Vec<[u32; 2]>,
    width: usize,
}

impl RainLayer {
    /// From the bytes [`Rain::encode_read`] gave, `row` a row.
    pub(crate) fn read(bytes: &[u8], row: usize, width: usize, height: usize) -> Self {
        let words = (0..height).flat_map(|y| bytemuck::cast_slice::<u8, [u32; 2]>(&bytes[y * row..][..width * 8]).iter().copied()).collect();
        Self { words, width }
    }

    /// The drops over `rgba`, four bytes a pixel (as rain_over.wgsl).
    pub fn over(&self, rgba: &mut [u8]) {
        use rayon::prelude::*;
        let (w, h) = (self.width, self.words.len() / self.width.max(1));
        if rgba.len() != self.words.len() * 4 {
            return;
        }
        // (Only a drop on the lens looks elsewhere than at its own pixel.)
        let before = self.words.iter().any(|l| l[1] != 0).then(|| rgba.to_vec());
        rgba.as_chunks_mut::<4>().0.par_iter_mut().zip(&self.words).enumerate().with_min_len(4096).for_each(|(i, (px, l))| {
            if *l == [0; 2] {
                return;
            }
            let mut c = [px[0] as f32, px[1] as f32, px[2] as f32];
            if let Some(from) = before.as_ref().filter(|_| l[1] != 0) {
                let part = |v: u32| (v as u16 as i16) as f32 / 32767.0 * h as f32;
                let at = [((i % w) as f32 + part(l[1])).clamp(0.0, (w - 1) as f32), ((i / w) as f32 + part(l[1] >> 16)).clamp(0.0, (h - 1) as f32)];
                let (x, y) = (at[0] as usize, at[1] as usize);
                let (fx, fy) = (at[0].fract(), at[1].fract());
                let (x1, y1) = ((x + 1).min(w - 1), (y + 1).min(h - 1));
                let get = |x: usize, y: usize, k: usize| from[(y * w + x) * 4 + k] as f32;
                for (k, c) in c.iter_mut().enumerate() {
                    let a = get(x, y, k) + (get(x1, y, k) - get(x, y, k)) * fx;
                    let b = get(x, y1, k) + (get(x1, y1, k) - get(x, y1, k)) * fx;
                    *c = a + (b - a) * fy;
                }
            }
            let d = l[0].to_le_bytes();
            let left = 1.0 - d[3] as f32 / 255.0;
            for k in 0..3 {
                px[k] = (d[k] as f32 + c[k] * left).round().clamp(0.0, 255.0) as u8;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Light;

    /// Drops over an image: as much of them as they hide, the rest untouched;
    /// through a drop on the lens, what is seen elsewhere.
    #[test]
    fn a_layer_goes_over_an_image() {
        let mut rgba: Vec<u8> = [[10, 20, 30, 255], [200, 100, 50, 255], [0, 0, 0, 255], [80, 80, 80, 255]].concat();
        let whole = u32::from_le_bytes([255, 254, 253, 255]);
        // (One pixel aside in an image of 1: the whole of its height.)
        let layer = RainLayer { words: vec![[0, 0], [whole, 0], [0, (-32767i16) as u16 as u32], [0, 0]], width: 4 };
        layer.over(&mut rgba);
        assert_eq!(rgba, [[10, 20, 30, 255], [255, 254, 253, 255], [200, 100, 50, 255].map(|v: u8| v), [80, 80, 80, 255]].concat());
    }

    /// Without rain, the light is untouched; with it, a mist, but for a fog
    /// set thicker.
    #[test]
    fn rain_lays_a_mist() {
        let dry = Light::default();
        assert_eq!(dry.rained(80.0), dry);
        let wet = Light { rain: 1.0, ..dry };
        assert!(wet.rained(80.0).fog > 0.0);
        let thick = Light { fog: 0.1, ..wet };
        assert_eq!(thick.rained(80.0), thick);
        for k in 0..crate::camera::RAINS {
            assert!(crate::camera::rain_preset(k, &dry).rain > 0.0);
        }
    }
}
