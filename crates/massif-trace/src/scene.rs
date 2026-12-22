//! The scene on the graphics card: the first engine's surface-only trees,
//! each chunk's words in its own piece of an [`Arena`], so that an edit
//! sends the chunks it touched and nothing else.

use crate::arena::{Arena, storage};
use massif_render::materials::{FINE, SIDE};
use massif_render::scene::GpuChunk;
use massif_render::{Extent, Materials};
use std::collections::HashMap;

const LEVELS: usize = 16;

struct Resident {
    slot: u32,
    tree: (u32, u32),
    voxels: (u32, u32),
}

pub struct Scene {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub extent: Extent,
    pub grid: wgpu::Buffer,
    pub records: Arena,
    pub tree: Arena,
    pub voxels: Arena,
    pub pyramid: wgpu::Buffer,
    pub materials: wgpu::Buffer,
    pub lights: wgpu::Buffer,
    pub atlas: wgpu::TextureView,
    pub fine: wgpu::TextureView,
    texture_bytes: u64,
    residents: HashMap<(i32, i32), Resident>,
    /// Width, depth and first word of every level of the heights.
    pub levels: Vec<(u32, u32, u32)>,
    tops: Vec<u32>,
    chunk_lights: HashMap<(i32, i32), Vec<[u32; 4]>>,
    lights_dirty: bool,
    pub quad_base: u32,
    pub fine_base: u32,
    revision: u64,
    /// Bytes sent by the last [`Self::put`].
    pub sent: u64,
    /// Changes when a buffer or a texture is made anew: the groups that
    /// name it must be too.
    pub generation: u64,
}

/// A texture's smaller levels, averaged as light is (not as sRGB bytes,
/// which would darken what is far), by coverage so that holes do not
/// darken what is around them.
fn halved(level: &[u8], side: usize) -> Vec<u8> {
    let table = {
        static T: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
        T.get_or_init(|| std::array::from_fn(|k| { let c = k as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }))
    };
    let half = side / 2;
    let mut out = vec![0u8; half * half * 4];
    for y in 0..half {
        for x in 0..half {
            let (mut sum, mut alpha) = ([0f32; 3], 0f32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = &level[((y * 2 + dy) * side + x * 2 + dx) * 4..][..4];
                for k in 0..3 {
                    sum[k] += table[p[k] as usize] * p[3] as f32;
                }
                alpha += p[3] as f32;
            }
            let o = &mut out[(y * half + x) * 4..][..4];
            for k in 0..3 {
                let c = if alpha > 0.0 { sum[k] / alpha } else { 0.0 };
                o[k] = ((if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8;
            }
            o[3] = (alpha / 4.0).round() as u8;
        }
    }
    out
}

impl Scene {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, extent: Extent) -> Self {
        let cells = extent.width as u64 * extent.depth as u64;
        let mut levels = Vec::new();
        let (mut w, mut d, mut at) = (extent.width.max(1), extent.depth.max(1), 0);
        loop {
            levels.push((w, d, at));
            at += w * d;
            if (w == 1 && d == 1) || levels.len() == LEVELS {
                break;
            }
            (w, d) = (w.div_ceil(2), d.div_ceil(2));
        }
        let blank = Self::textures(device, queue, &[vec![255; SIDE * SIDE * 4]], SIDE);
        Self {
            device: device.clone(),
            queue: queue.clone(),
            extent,
            grid: storage(device, "trace grid", cells * 4),
            records: Arena::new(device, "trace records", (4 + extent.sections) * 256),
            tree: Arena::new(device, "trace tree", 1 << 18),
            voxels: Arena::new(device, "trace voxels", 1 << 18),
            pyramid: storage(device, "trace heights", at as u64 * 4),
            materials: storage(device, "trace materials", 4096),
            lights: storage(device, "trace lights", cells * 8),
            fine: blank.0.clone(),
            atlas: blank.0,
            texture_bytes: 0,
            residents: HashMap::new(),
            levels,
            tops: vec![0; at as usize],
            chunk_lights: HashMap::new(),
            lights_dirty: false,
            quad_base: 0,
            fine_base: 0,
            revision: 0,
            sent: 0,
            generation: 0,
        }
    }

    fn textures(device: &wgpu::Device, queue: &wgpu::Queue, layers: &[Vec<u8>], side: usize) -> (wgpu::TextureView, u64) {
        let mips = side.ilog2() + 1;
        let count = (layers.len() as u32).max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("trace textures"),
            size: wgpu::Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: count },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (z, layer) in layers.iter().enumerate() {
            let (mut level, mut side) = (layer.clone(), side);
            for mip in 0..mips {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: mip, origin: wgpu::Origin3d { x: 0, y: 0, z: z as u32 }, aspect: wgpu::TextureAspect::All },
                    &level,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side as u32 * 4), rows_per_image: Some(side as u32) },
                    wgpu::Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 1 },
                );
                if side > 1 {
                    level = halved(&level, side);
                    side /= 2;
                }
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        (view, count as u64 * (side * side * 4) as u64 * 4 / 3)
    }

    pub fn stride(&self) -> u32 {
        4 + self.extent.sections
    }

    /// The materials and textures to the card, when there are new ones.
    pub fn sync_materials(&mut self, m: &Materials) -> bool {
        if m.revision() == self.revision {
            return false;
        }
        let (revision, list, quads, layers) = m.snapshot();
        let mut words: Vec<u32> = bytemuck::cast_slice(&list).to_vec();
        self.quad_base = (words.len() / 4) as u32;
        words.extend_from_slice(bytemuck::cast_slice(&quads));
        let table = m.fine_table();
        self.fine_base = if table.is_empty() { 0 } else { (words.len() / 4) as u32 };
        words.extend_from_slice(bytemuck::cast_slice(&table));
        self.materials = storage(&self.device, "trace materials", words.len() as u64 * 4);
        self.queue.write_buffer(&self.materials, 0, bytemuck::cast_slice(&words));
        let layers: Vec<Vec<u8>> = layers.iter().map(|l| l.to_vec()).collect();
        let (atlas, a) = Self::textures(&self.device, &self.queue, &layers, SIDE);
        let (fine, b) = Self::textures(&self.device, &self.queue, &m.fine_layers(0).1, FINE);
        (self.atlas, self.fine) = (atlas, fine);
        self.texture_bytes = a + b;
        self.revision = revision;
        self.generation += 1;
        true
    }

    /// Put built chunks in place of what was there. False when some do not
    /// fit the card.
    pub fn put(&mut self, chunks: &[GpuChunk]) -> bool {
        let limits = self.device.limits();
        let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        let e = self.extent;
        let mut fits = true;
        (self.records.sent, self.tree.sent, self.voxels.sent, self.sent) = (0, 0, 0, 0);
        for c in chunks {
            let (cx, cz) = (c.x - e.x0, c.z - e.z0);
            if cx < 0 || cz < 0 || cx >= e.width as i32 || cz >= e.depth as i32 || c.entries.len() != e.sections as usize {
                continue;
            }
            let lights: Vec<[u32; 4]> = c.lights.iter().map(|&[p, m]| [cx as u32 * 16 + (p & 15), p >> 8, cz as u32 * 16 + ((p >> 4) & 15), m]).collect();
            if self.chunk_lights.get(&(c.x, c.z)).map_or(&[][..], Vec::as_slice) != lights {
                self.lights_dirty = true;
                self.chunk_lights.insert((c.x, c.z), lights);
            }
            if let Some(r) = self.residents.remove(&(c.x, c.z)) {
                self.records.give_back(r.slot * (4 + e.sections), 4 + e.sections);
                self.tree.give_back(r.tree.0, r.tree.1);
                self.voxels.give_back(r.voxels.0, r.voxels.1);
            }
            let mut slot = 0;
            if c.top > 0 {
                let voxels: Vec<u32> = c.voxels.chunks(2).map(|p| p[0] as u32 | (p.get(1).copied().unwrap_or(0) as u32) << 16).collect();
                let tree = self.tree.put(&self.device, &self.queue, &c.tree, most);
                let vox = self.voxels.put(&self.device, &self.queue, &voxels, most);
                if let (Some(t), Some(v)) = (tree, vox) {
                    let mut record = vec![c.top, t.0, v.0 * 2, 0];
                    record.extend_from_slice(&c.entries);
                    if let Some(r) = self.records.put(&self.device, &self.queue, &record, most) {
                        slot = r.0 / (4 + e.sections) + 1;
                        self.residents.insert((c.x, c.z), Resident { slot: slot - 1, tree: (t.0, c.tree.len() as u32), voxels: (v.0, voxels.len() as u32) });
                        self.generation += (t.1 || v.1 || r.1) as u64;
                    }
                }
                fits &= slot != 0;
            }
            self.queue.write_buffer(&self.grid, (cz as u64 * e.width as u64 + cx as u64) * 4, bytemuck::bytes_of(&slot));
            self.set_top(cx as u32, cz as u32, if slot == 0 { 0 } else { c.top });
        }
        if self.lights_dirty {
            self.index_lights();
        }
        self.sent += self.records.sent + self.tree.sent + self.voxels.sent;
        fits
    }

    /// The highest block of a chunk, and of the squares it is in: each
    /// word sent alone when it changed.
    fn set_top(&mut self, cx: u32, cz: u32, top: u32) {
        let (mut x, mut z, mut value) = (cx, cz, top);
        for l in 0..self.levels.len() {
            let (w, _, at) = self.levels[l];
            if l > 0 {
                let (pw, pd, pat) = self.levels[l - 1];
                (x, z) = (x / 2, z / 2);
                value = 0;
                for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sz) = (x * 2 + dx, z * 2 + dz);
                    if sx < pw && sz < pd {
                        value = value.max(self.tops[(pat + sz * pw + sx) as usize]);
                    }
                }
            }
            let i = (at + z * w + x) as usize;
            if self.tops[i] == value && l > 0 {
                return;
            }
            self.tops[i] = value;
            self.queue.write_buffer(&self.pyramid, i as u64 * 4, bytemuck::bytes_of(&value));
        }
    }

    /// For each chunk, the lights of it and of the 8 around.
    fn index_lights(&mut self) {
        let e = self.extent;
        let (w, d) = (e.width as i32, e.depth as i32);
        let mut near: Vec<Vec<[u32; 4]>> = vec![Vec::new(); (w * d) as usize];
        let mut keys: Vec<_> = self.chunk_lights.keys().copied().collect();
        keys.sort_unstable();
        for (x, z) in keys {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (cx, cz) = (x - e.x0 + dx, z - e.z0 + dz);
                    if (0..w).contains(&cx) && (0..d).contains(&cz) {
                        near[(cz * w + cx) as usize].extend_from_slice(&self.chunk_lights[&(x, z)]);
                    }
                }
            }
        }
        let mut words = Vec::with_capacity(near.len() * 2);
        let mut at = 0;
        for n in &near {
            words.extend([at, n.len() as u32]);
            at += n.len() as u32;
        }
        for n in &near {
            words.extend(n.iter().flatten());
        }
        let bytes = words.len() as u64 * 4;
        if bytes > self.lights.size() {
            self.lights = storage(&self.device, "trace lights", bytes + bytes / 4);
            self.generation += 1;
        }
        self.queue.write_buffer(&self.lights, 0, bytemuck::cast_slice(&words));
        self.sent += bytes;
        self.lights_dirty = false;
    }

    /// Bytes on the card: the blocks, the textures.
    pub fn memory(&self) -> (u64, u64) {
        ([&self.grid, &self.records.buffer, &self.tree.buffer, &self.voxels.buffer, &self.pyramid, &self.materials, &self.lights].iter().map(|b| b.size()).sum(), self.texture_bytes)
    }
}
