//! The blocks of the 3D view that are not cubes, near the eyes, as their
//! models: a mod's leaves (sprigs crossed at odd angles, wider than their
//! block), branches, roots, slabs and plants, and the game's leaves as a mod
//! or a pack remodels them. The meshes draw whole cubes, whatever a block's
//! model is: a tree of Conquest Reforged was a heap of dark cubes, taken for
//! the game's own. Farther than [`NEAR`] the cubes stay (see
//! `ChunkFaces::cubes`): their silhouette is the same there, for far less.
//!
//! A block is one instance, whose vertices read its model's faces in a table
//! on the graphics card: a crown costs as many bytes as blocks, not faces.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use massif_assets::Catalogue;
use massif_core::objects::Placement;
use massif_render::materials::{FINE, make_fine};
use massif_render::models::{Library, Quad, look_of_place, texture_of};

/// Tiles nearer than this many blocks from the eyes show the models.
pub const NEAR: f32 = 176.0;

/// Texels a face takes in the table: its corner and layer, its two sides,
/// and where it is on its texture.
const TEXELS: usize = 4;
/// Faces a row of the table (1,024 texels).
const ROW: usize = 256;

/// How many faces the blocks drawn together have at most: a block is drawn
/// with as many as its class, those past its own of no size.
pub const CLASSES: [u8; 12] = [2, 4, 6, 8, 12, 16, 24, 32, 48, 72, 120, 254];

/// A state's model in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Model {
    pub first: u32,
    pub count: u8,
    /// How many models the game picks among by the block's place, one after
    /// the other in the table, of `count` faces each.
    pub variants: u8,
    /// The biome's colour on its tinted faces.
    pub tint: [u8; 3],
    /// Leaves, twigs: the mean of what its faces show near the eyes, tinted
    /// and lit, which it is all of from afar, as a whole cube.
    pub far: Option<[u8; 3]>,
}

impl Model {
    /// The first face of its model for a block at `(x, y, z)`.
    pub fn first_at(&self, x: i32, y: i32, z: i32) -> u32 {
        self.first + look_of_place(x, y, z, self.variants as usize) as u32 * self.count as u32
    }

    /// The class of its number of faces (see [`CLASSES`]).
    pub fn class(count: u8) -> usize {
        CLASSES.iter().position(|&c| count <= c).unwrap_or(CLASSES.len() - 1)
    }
}

#[derive(Default)]
struct Table {
    of: HashMap<String, Option<Model>>,
    /// The same of the blocks of objects, by the way these stand and the
    /// state the object has (see [`Models::placed`]).
    placed: [HashMap<String, Option<Model>>; 8],
    quads: Vec<[f32; TEXELS * 4]>,
    /// Each texture and its smaller levels, made as it is met (away from
    /// the frames).
    layers: Vec<Vec<Vec<u8>>>,
    layer_of: HashMap<Arc<str>, Option<u16>>,
}

/// The models of the blocks a catalogue holds, read as the view meets them.
pub struct Models {
    cat: Arc<Catalogue>,
    lib: Library,
    table: RwLock<Table>,
}

/// The most the graphics card holds in one texture (256 on the smallest): the
/// blocks met past it are drawn as those without a model are.
static CARD_LAYERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The most layers of textures: 16 MB with their smaller levels.
const MOST_LAYERS: usize = 768;

impl Models {
    pub fn new(cat: Arc<Catalogue>) -> Self {
        let lib = Library::of(&cat);
        Self { cat, lib, table: RwLock::default() }
    }

    /// The model of block state `state` (`name[property=value,…]`); none for
    /// a whole cube, a plain cross (drawn as the meshes' plants) or a block
    /// without one.
    pub fn of(&self, state: &str) -> Option<Model> {
        if let Some(&m) = self.table.read().unwrap_or_else(|e| e.into_inner()).of.get(state) {
            return m;
        }
        let variants: Vec<Vec<Quad>> = self.variants(state).into_iter().map(shown).collect();
        let mut t = self.table.write().unwrap_or_else(|e| e.into_inner());
        if let Some(&m) = t.of.get(state) {
            return m;
        }
        let m = self.add(&mut t, state, &variants);
        t.of.insert(state.to_owned(), m);
        m
    }

    /// The model of a block of the object that stands as `p`: `state`, the
    /// object's own, turned and mirrored with it as the export writes it.
    pub fn placed(&self, state: &str, p: &Placement) -> Option<Model> {
        let way = (p.turn & 3) as usize + 4 * p.mirror as usize;
        if way == 0 {
            return self.of(state);
        }
        if let Some(&m) = self.table.read().unwrap_or_else(|e| e.into_inner()).placed[way].get(state) {
            return m;
        }
        let m = self.of(&p.state(state));
        self.table.write().unwrap_or_else(|e| e.into_inner()).placed[way].insert(state.to_owned(), m);
        m
    }

    /// Models of nothing but these states, for the tests.
    #[cfg(test)]
    pub fn known(states: &[(&str, Model)]) -> Self {
        let cat = Catalogue { version: "1.21.1".into(), source: Default::default(), blocks: Vec::new(), textures: Default::default(), mods: Vec::new(), skipped: Vec::new(), definitions: Default::default(), registered: Default::default(), biomes: Vec::new(), colors: Default::default(), connected: Default::default(), stonecutting: Vec::new(), state_properties: Default::default(), turns: Default::default() };
        let models = Self::new(Arc::new(cat));
        models.table.write().unwrap().of.extend(states.iter().map(|(s, m)| (s.to_string(), Some(*m))));
        models
    }

    fn variants(&self, state: &str) -> Vec<Vec<Quad>> {
        let (name, rest) = state.split_once('[').unwrap_or((state, ""));
        let props: Vec<(&str, &str)> = rest.trim_end_matches(']').split(',').filter_map(|p| p.trim().split_once('=')).collect();
        self.lib.looks(Some(&self.cat), name, &props)
    }

    fn add(&self, t: &mut Table, state: &str, variants: &[Vec<Quad>]) -> Option<Model> {
        let count = variants.iter().map(Vec::len).max().unwrap_or(0);
        let shown = variants.first()?;
        if count == 0 || count > *CLASSES.last()? as usize || whole(shown) || cross(shown) {
            return None;
        }
        // Every texture read first: a model without one stays a cube.
        let mut layers = Vec::with_capacity(count * variants.len());
        for q in variants.iter().flatten() {
            layers.push(self.layer(t, &q.texture)?);
        }
        let name = state.split('[').next().unwrap_or(state);
        let tint = self.cat.tint_rgb(name, self.cat.model_tint(name), None, 64);
        let far = mean_shown(variants.iter().flatten().zip(layers.iter().map(|&l| t.layers[l as usize][0].as_slice())), tint, variants.len());
        let mut layers = layers.into_iter();
        let first = t.quads.len() as u32;
        for (k, quads) in variants.iter().enumerate() {
            for (q, layer) in quads.iter().zip(&mut layers) {
                let flags = q.tinted as u32 | (q.triangle as u32) << 1 | (q.unshaded as u32) << 2;
                let ([ox, oy, oz], [ux, uy, uz], [vx, vy, vz], [s0, s1, s2]) = (q.origin, q.u, q.v, q.st);
                t.quads.push([ox, oy, oz, (layer as u32 * 8 + flags) as f32, ux, uy, uz, s0[0], vx, vy, vz, s0[1], s1[0] - s0[0], s1[1] - s0[1], s2[0] - s0[0], s2[1] - s0[1]]);
            }
            // (One with fewer faces than another: the rest of no size.)
            t.quads.resize(first as usize + count * (k + 1), [0.0; TEXELS * 4]);
        }
        Some(Model { first, count: count as u8, variants: variants.len() as u8, tint, far })
    }

    fn layer(&self, t: &mut Table, key: &Arc<str>) -> Option<u16> {
        if let Some(&k) = t.layer_of.get(key) {
            return k;
        }
        let k = (t.layers.len() < MOST_LAYERS.min(CARD_LAYERS.load(std::sync::atomic::Ordering::Relaxed)))
            .then(|| match texture_of(&self.cat, key) {
                Some(tex) => Some(make_fine(tex)),
                None => self.lib.texture(key).map(|tex| make_fine(&tex)),
            })
            .flatten()
            .map(|l| {
                t.layers.push(crate::textures::mip_chain(&filled(&l), FINE));
                (t.layers.len() - 1) as u16
            });
        t.layer_of.insert(key.clone(), k);
        k
    }

    /// How many faces and layers it holds: more as it meets new blocks,
    /// those there never change.
    pub fn len(&self) -> (usize, usize) {
        let t = self.table.read().unwrap_or_else(|e| e.into_inner());
        (t.quads.len(), t.layers.len())
    }
}

/// The faces to draw, each seen from both sides: of two back to back, one.
fn shown(quads: Vec<Quad>) -> Vec<Quad> {
    let key = |q: &Quad| {
        let mut c: Vec<[i32; 3]> = q.corners().iter().map(|p| p.map(|v| (v * 512.0).round() as i32)).collect();
        c.sort_unstable();
        c
    };
    let mut seen: Vec<(Vec<[i32; 3]>, Arc<str>)> = Vec::new();
    quads
        .into_iter()
        .filter(|q| {
            let k = (key(q), q.texture.clone());
            let new = !seen.contains(&k);
            if new {
                seen.push(k);
            }
            new
        })
        .collect()
}

/// Whether the faces are a whole block's, and nothing else.
fn whole(quads: &[Quad]) -> bool {
    let side = |q: &Quad| -> Option<u8> {
        let c = q.corners();
        if q.triangle {
            return None;
        }
        (0..3).find_map(|k| {
            let near = |p: f32, at: f32| (p - at).abs() < 0.01;
            let at = [0.0, 1.0].into_iter().position(|at| c.iter().all(|p| near(p[k], at)))?;
            let full = c.iter().all(|p| (0..3).filter(|&j| j != k).all(|j| near(p[j], 0.0) || near(p[j], 1.0)));
            full.then_some((k * 2 + at) as u8)
        })
    };
    let sides: Option<Vec<u8>> = quads.iter().map(side).collect();
    sides.is_some_and(|s| (0..6).all(|k| s.contains(&k)))
}

/// Whether the faces are the game's plain cross: two upright, from corner to
/// corner of the block.
fn cross(quads: &[Quad]) -> bool {
    quads.len() == 2
        && quads.iter().all(|q| {
            let (lo, hi) = q.corners().iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| ([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))));
            !q.triangle && lo.iter().all(|&v| v > -0.02) && hi.iter().all(|&v| v < 1.02) && hi[0] - lo[0] > 0.6 && hi[2] - lo[2] > 0.6 && hi[1] - lo[1] > 0.9
        })
}

/// The models of the blocks read, and those being read.
static CURRENT: Mutex<Option<Reading>> = Mutex::new(None);

type Reading = (Arc<Catalogue>, Option<Arc<Models>>);

/// The models of the blocks last read (`true_color::note_catalogue`), if
/// they are read already.
pub fn current() -> Option<Arc<Models>> {
    let cat = crate::true_color::catalogue()?;
    let cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    cur.as_ref().filter(|(c, _)| Arc::ptr_eq(c, &cat)).and_then(|(_, m)| m.clone())
}

/// Read the models of `cat`, on a thread of their own (`ctx` repainted when
/// they are there), or here and now without one. The same catalogue is read
/// once.
pub fn read(cat: &Arc<Catalogue>, ctx: Option<&egui::Context>) {
    {
        let mut cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        if cur.as_ref().is_some_and(|(c, m)| Arc::ptr_eq(c, cat) && (m.is_some() || ctx.is_some())) {
            return;
        }
        *cur = Some((cat.clone(), None));
    }
    let made = |cat: Arc<Catalogue>| {
        let m = Arc::new(Models::new(cat.clone()));
        let mut cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((c, slot)) = cur.as_mut()
            && Arc::ptr_eq(c, &cat)
        {
            *slot = Some(m);
        }
    };
    match ctx {
        None => made(cat.clone()),
        Some(ctx) => {
            let (cat, ctx) = (cat.clone(), ctx.clone());
            let _ = std::thread::Builder::new().name("massif block models".into()).spawn(move || {
                made(cat);
                ctx.request_repaint();
            });
        }
    }
}

/// The table and the textures on the graphics card, with room for more: what
/// the models gain is added to them, a few blocks at a time as tiles come.
pub struct ModelTable {
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
    table: wgpu::Texture,
    textures: wgpu::Texture,
    /// Whose models it holds, and how many faces and layers of them.
    of: usize,
    held: (usize, usize),
}

impl ModelTable {
    pub fn new(device: &wgpu::Device) -> Self {
        CARD_LAYERS.fetch_min(device.limits().max_texture_array_layers as usize, std::sync::atomic::Ordering::Relaxed);
        let entry = |binding: u32, visibility: wgpu::ShaderStages, filterable: bool, view_dimension: wgpu::TextureViewDimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("massif 3d models"),
            entries: &[entry(0, wgpu::ShaderStages::VERTEX, false, wgpu::TextureViewDimension::D2), entry(1, wgpu::ShaderStages::FRAGMENT, true, wgpu::TextureViewDimension::D2Array)],
        });
        // Two layers at least, for OpenGL (see `Renderer3d::set_grid`).
        let (table, textures) = (Self::table(device, 1), Self::textures(device, 2));
        let group = Self::group(device, &layout, &table, &textures);
        Self { layout, group, table, textures, of: 0, held: (0, 0) }
    }

    fn table(device: &wgpu::Device, rows: usize) -> wgpu::Texture {
        Self::texture(device, "massif 3d models", [ROW * TEXELS, rows, 1], 1, wgpu::TextureFormat::Rgba32Float)
    }

    fn textures(device: &wgpu::Device, layers: usize) -> wgpu::Texture {
        Self::texture(device, "massif 3d models' textures", [FINE, FINE, layers], FINE.trailing_zeros() + 1, wgpu::TextureFormat::Rgba8UnormSrgb)
    }

    fn texture(device: &wgpu::Device, label: &str, [w, h, d]: [usize; 3], mips: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: d as u32 },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, table: &wgpu::Texture, textures: &wgpu::Texture) -> wgpu::BindGroup {
        let array = textures.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("massif 3d models"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&table.create_view(&wgpu::TextureViewDescriptor::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&array) },
            ],
        })
    }

    /// Hold `models`, with what they gained. Whether they are another
    /// catalogue's than before: what was built with those is no longer good.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, models: Option<&Arc<Models>>) -> bool {
        let of = models.map_or(0, |m| Arc::as_ptr(m) as usize);
        let other = of != self.of;
        if other {
            (self.of, self.held) = (of, (0, 0));
        }
        let Some(m) = models else { return other };
        if m.len() == self.held {
            return other;
        }
        let t = m.table.read().unwrap_or_else(|e| e.into_inner());
        // Room for all, twice over when it runs short: what is held is
        // copied on the graphics card.
        let (rows, layers) = (t.quads.len().div_ceil(ROW), t.layers.len());
        let (room, most) = (self.table.height() as usize, device.limits().max_texture_dimension_2d as usize);
        let deep = self.textures.depth_or_array_layers() as usize;
        if rows > room || layers > deep {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("massif 3d models") });
            if rows > room {
                let larger = Self::table(device, rows.next_power_of_two().max(64).min(most.max(rows)));
                encoder.copy_texture_to_texture(self.table.as_image_copy(), larger.as_image_copy(), self.table.size());
                self.table = larger;
            }
            if layers > deep {
                let larger = Self::textures(device, layers.next_power_of_two().clamp(32, MOST_LAYERS.max(layers)).min((device.limits().max_texture_array_layers as usize).max(layers)));
                for mip in 0..self.textures.mip_level_count() {
                    let side = (FINE >> mip) as u32;
                    let at = |texture| wgpu::TexelCopyTextureInfo { texture, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All };
                    encoder.copy_texture_to_texture(at(&self.textures), at(&larger), wgpu::Extent3d { width: side, height: side, depth_or_array_layers: deep as u32 });
                }
                self.textures = larger;
            }
            queue.submit([encoder.finish()]);
            self.group = Self::group(device, &self.layout, &self.table, &self.textures);
        }
        // The rows from the one the faces held end in.
        let from = self.held.0 / ROW;
        if t.quads.len() > self.held.0 {
            let mut data = t.quads[from * ROW..].to_vec();
            data.resize((rows - from) * ROW, [0.0; TEXELS * 4]);
            let to = wgpu::TexelCopyTextureInfo { texture: &self.table, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: from as u32, z: 0 }, aspect: wgpu::TextureAspect::All };
            let size = wgpu::Extent3d { width: (ROW * TEXELS) as u32, height: (rows - from) as u32, depth_or_array_layers: 1 };
            queue.write_texture(to, bytemuck::cast_slice(&data), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((ROW * TEXELS * 16) as u32), rows_per_image: None }, size);
        }
        for (k, levels) in t.layers.iter().enumerate().skip(self.held.1) {
            for (mip, level) in levels.iter().enumerate() {
                let side = (FINE >> mip) as u32;
                let to = wgpu::TexelCopyTextureInfo { texture: &self.textures, mip_level: mip as u32, origin: wgpu::Origin3d { x: 0, y: 0, z: k as u32 }, aspect: wgpu::TextureAspect::All };
                queue.write_texture(to, level, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 4), rows_per_image: None }, wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 });
            }
        }
        self.held = (t.quads.len(), layers);
        other
    }

    pub fn bytes(&self) -> u64 {
        (self.table.height() as usize * ROW * TEXELS * 16 + self.textures.depth_or_array_layers() as usize * FINE * FINE * 4 * 4 / 3) as u64
    }
}

/// The linear light of a texture's value, as the graphics card reads it.
fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encoded(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    ((if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8
}

/// The mean colour, in linear light, of what faces show with their textures
/// (`FINE` pixels across): their pixels that are not clear, as large as they
/// are, with their tint and the views' light on them next to a top's (as
/// `fs_model` has it), as the colour that the shaders' `to_linear`, a plain
/// power, makes that mean of. Those of `models` alike in all; the shade of a
/// thin twig counts for less, as the lit leaves behind it show between its
/// own. None for a block whose faces lie along its sides: from
/// afar those are the cube's.
fn mean_shown<'a>(faces: impl Iterator<Item = (&'a Quad, &'a [u8])>, tint: [u8; 3], models: usize) -> Option<[u8; 3]> {
    let sun = crate::view3d::sun();
    let light = |n: glam::Vec3| 0.62 * (0.72 + 0.28 * n.y) + 0.5 * n.dot(sun).max(0.0);
    let (mut sum, mut unlit, mut seen, mut slanted, mut all) = ([0.0f32; 3], [0.0f32; 3], 0.0f32, 0.0f32, 0.0f32);
    const STEPS: usize = 16;
    for (q, texture) in faces {
        let n = glam::Vec3::from(q.u).cross(glam::Vec3::from(q.v));
        // (A triangle: the half of the points that are on it.)
        let q_area = n.length() / (STEPS * STEPS) as f32;
        let area = n.length() * if q.triangle { 0.5 } else { 1.0 };
        let n = n.normalize_or_zero();
        all += area;
        let mut lit = 1.0;
        if n.abs().max_element() < 0.98 {
            slanted += area;
            if !q.unshaded {
                // Seen from either side.
                let up = |x: f32| light(glam::Vec3::new(n.x * x, n.y.abs() + 0.6, n.z * x).normalize());
                lit = 0.5 * (up(1.0) + up(-1.0)) / light(glam::Vec3::Y);
            }
        } else if !q.unshaded {
            lit = 0.5 * (light(n) + light(-n)) / light(glam::Vec3::Y);
        }
        for k in 0..STEPS * STEPS {
            let (a, b) = (((k % STEPS) as f32 + 0.5) / STEPS as f32, ((k / STEPS) as f32 + 0.5) / STEPS as f32);
            if q.triangle && a + b > 1.0 {
                continue;
            }
            let at = |c: usize| {
                let s = q.st[0][c] + (q.st[1][c] - q.st[0][c]) * a + (q.st[2][c] - q.st[0][c]) * b;
                ((s.rem_euclid(1.0) * FINE as f32) as usize).min(FINE - 1)
            };
            let p = &texture[(at(1) * FINE + at(0)) * 4..][..4];
            if p[3] >= 128 {
                for c in 0..3 {
                    let own = linear(p[c]) * if q.tinted { (tint[c] as f32 / 255.0).powf(2.2) } else { 1.0 } * q_area;
                    unlit[c] += own;
                    sum[c] += own * lit;
                }
                seen += q_area;
            }
        }
    }
    // Three blocks' faces of leaves hide what is behind them.
    let full = (seen / models.max(1) as f32 / 3.0).min(1.0);
    (seen > 0.0 && slanted > 0.5 * all).then(|| std::array::from_fn(|c| (((sum[c] * full + unlit[c] * (1.0 - full)) / seen).powf(1.0 / 2.2) * 255.0).round() as u8))
}

/// `layer` with the colour of its clear pixels the mean of the others: far
/// off, the smaller levels blend them in.
fn filled(layer: &[u8]) -> Vec<u8> {
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for p in layer.as_chunks::<4>().0.iter().filter(|p| p[3] >= 128) {
        for k in 0..3 {
            sum[k] += linear(p[k]);
        }
        n += 1.0;
    }
    let mean = sum.map(|s| encoded(s / n.max(1.0)));
    let mut out = layer.to_vec();
    for p in out.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] < 128) {
        p[..3].copy_from_slice(&mean);
    }
    out
}

/// The models' shader, after `GLOBALS_WGSL` and `LOOK_WGSL`.
pub const MODEL_WGSL: &str = r#"
// The tile of every chunk (x, z), by its slot, as in the meshes' shader.
@group(1) @binding(0) var chunk_tiles: texture_2d<i32>;
// Four texels a face: its corner and its layer (× 8 + tinted + 2 × a
// triangle + 4 × unshaded), its sides u and v, where its corner is on its texture (their
// w), and how its texture runs along them.
@group(3) @binding(0) var quads: texture_2d<f32>;
@group(3) @binding(1) var model_tex: texture_2d_array<f32>;

struct BlockIn {
    // x, z in the chunk, nothing, how many faces.
    @location(0) xz_count: vec4<u32>,
    // Its height, and the high half of its first face.
    @location(1) y_first: vec2<i32>,
    // Its tint, and the light left between the blocks around.
    @location(2) color: vec4<f32>,
    // The low half of its first face, its chunk's slot.
    @location(3) first_slot: vec2<u32>,
};

struct ModelOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) tint: vec4<f32>,
    @location(4) @interpolate(flat) layer: u32,
    // 1: lit alike whichever way it looks.
    @location(5) @interpolate(flat) unshaded: u32,
};

@vertex
fn vs_model(@builtin(vertex_index) vi: u32, b: BlockIn) -> ModelOut {
    var out: ModelOut;
    out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    let face = vi / 6u;
    if (face >= b.xz_count.w) {
        return out;
    }
    let k = (((u32(b.y_first.y) & 0xffffu) << 16u) | b.first_slot.x) + face;
    let at = vec2<i32>(i32(k & 255u) * 4, i32(k >> 8u));
    let q0 = textureLoad(quads, at, 0);
    let q1 = textureLoad(quads, at + vec2<i32>(1, 0), 0);
    let q2 = textureLoad(quads, at + vec2<i32>(2, 0), 0);
    let q3 = textureLoad(quads, at + vec2<i32>(3, 0), 0);
    let code = u32(q0.w);
    // Corners (0,0) (1,0) (0,1), (1,0) (1,1) (0,1); a triangle has the first
    // three.
    let c = vi % 6u;
    if (c >= 3u && (code & 2u) != 0u) {
        return out;
    }
    let u = f32((0x1au >> c) & 1u);
    let v = f32((0x34u >> c) & 1u);
    let slot = i32(b.first_slot.y);
    let tile = textureLoad(chunk_tiles, vec2<i32>(slot % 256, slot / 256), 0).xy;
    let corner = vec3<f32>(f32(tile.x * 128 - i32(g.eye.w)), 0.0, f32(tile.y * 128 - i32(g.cam_k.w)));
    let world = corner + vec3<f32>(f32(b.xz_count.x), f32(b.y_first.x), f32(b.xz_count.y)) + q0.xyz + q1.xyz * u + q2.xyz * v;
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.normal = normalize(cross(q1.xyz, q2.xyz));
    out.uv = vec2<f32>(q1.w, q2.w) + q3.xy * u + q3.zw * v;
    out.tint = vec4<f32>(select(vec3<f32>(1.0), b.color.rgb, (code & 1u) != 0u), b.color.a);
    out.layer = code >> 3u;
    out.unshaded = (code >> 2u) & 1u;
    return out;
}

@fragment
fn fs_model(in: ModelOut) -> @location(0) vec4<f32> {
    let side = f32(textureDimensions(model_tex).x);
    let dx = dpdx(in.uv) * side;
    let dy = dpdy(in.uv) * side;
    let fw = max(length(dpdx(in.world.xz)), length(dpdy(in.world.xz)));
    haze_xz = in.world.xz;
    // Never past 8 pixels across: smaller, the holes and the leaves are one
    // grey.
    let lod = clamp(0.5 * log2(max(max(dot(dx, dx), dot(dy, dy)), 1.0e-6)), 0.0, log2(side) - 3.0);
    let tex = textureSampleLevel(model_tex, atlas_s, in.uv, i32(in.layer), lod);
    // Its leaves thin out as they are averaged with the holes between: what
    // is kept of them keeps their share.
    if (tex.a < mix(0.5, 0.35, clamp(lod / 3.0, 0.0, 1.0))) {
        discard;
    }
    let view = in.world - g.eye.xyz;
    let d = length(view);
    // Seen from both sides, lit as the side seen; a leaf lets light through.
    var n = normalize(in.normal);
    n = select(n, -n, dot(n, view) > 0.0);
    if (max(abs(n.x), max(abs(n.y), abs(n.z))) < 0.98) {
        n = normalize(vec3<f32>(n.x, abs(n.y) + 0.6, n.z));
    }
    n = select(n, vec3<f32>(0.0, 1.0, 0.0), in.unshaded != 0u);
    let base = tex.rgb * to_linear(in.tint.rgb);
    if (GAME_LOOK) {
        let c = game_light(base, n, in.tint.a, d);
        let cl = game_clouds(g.eye.xyz, normalize(view), d);
        return vec4<f32>(mix(c, cl.rgb, cl.a), 1.0);
    }
    return vec4<f32>(shade_lit(base * pow(in.tint.a, 2.2), n, d, 1.0), 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(origin: [f32; 3], u: [f32; 3], v: [f32; 3]) -> Quad {
        Quad { origin, u, v, texture: Arc::from("block/a"), st: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], triangle: false, tinted: false, unshaded: false }
    }

    fn cube() -> Vec<Quad> {
        let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        vec![quad([0.0; 3], x, z), quad([0.0, 1.0, 0.0], x, z), quad([0.0; 3], x, y), quad([0.0, 0.0, 1.0], x, y), quad([0.0; 3], z, y), quad([1.0, 0.0, 0.0], z, y)]
    }

    #[test]
    fn cubes_and_crosses_keep_the_meshes() {
        assert!(whole(&cube()));
        let mut slab = cube();
        slab[1].origin[1] = 0.5;
        assert!(!whole(&slab));
        assert!(!whole(&cube()[..5]));
        let plant = [quad([0.05, 0.0, 0.05], [0.9, 0.0, 0.9], [0.0, 1.0, 0.0]), quad([0.95, 0.0, 0.05], [-0.9, 0.0, 0.9], [0.0, 1.0, 0.0])];
        assert!(cross(&plant));
        // Wider than its block, as a mod's leaves: its own model.
        let sprig = [quad([-0.5, -0.5, -0.5], [2.0, 0.0, 2.0], [0.0, 2.0, 0.0]), quad([1.5, -0.5, -0.5], [-2.0, 0.0, 2.0], [0.0, 2.0, 0.0])];
        assert!(!cross(&sprig) && !whole(&sprig));
        // A face and its back are one.
        let back = quad([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert_eq!(shown(vec![quad([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), back]).len(), 1);
    }

    #[test]
    fn leaves_show_from_afar_the_mean_of_their_sprigs() {
        // A quarter of the texture is leaves, the rest clear.
        let mut texture = vec![0u8; FINE * FINE * 4];
        for (k, p) in texture.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if k % FINE < FINE / 2 && k / FINE < FINE / 2 {
                *p = [30, 40, 20, 255];
            }
        }
        let sprig = |unshaded: bool, tinted: bool| -> Vec<Quad> {
            let turned = |a: f32| Quad { unshaded, tinted, ..quad([-0.5, -0.5, a], [2.0, 0.0, 2.0 - 2.0 * a], [0.0, 2.0, 0.0]) };
            vec![turned(-0.5), turned(2.0), turned(-0.5), turned(2.0)]
        };
        let far = |quads: &[Quad], tint: [u8; 3]| mean_shown(quads.iter().map(|q| (q, texture.as_slice())), tint, 1);
        // Lit alike whichever way they look: the texture's own colour, as
        // `to_linear` makes it.
        let own = [30u8, 40, 20].map(|c| (linear(c).powf(1.0 / 2.2) * 255.0).round() as u8);
        assert_eq!(far(&sprig(true, false), [0; 3]), Some(own));
        // Shaded, darker, though not by half; tinted, of its tint.
        let shaded = far(&sprig(false, false), [0; 3]).unwrap();
        assert!((0..3).all(|k| shaded[k] < own[k] && shaded[k] > own[k] / 2), "{shaded:?} of {own:?}");
        let green = far(&sprig(true, true), [0, 255, 0]).unwrap();
        assert_eq!(green, [0, own[1], 0]);
        // A block whose faces lie along its sides keeps its textures.
        assert_eq!(far(&cube(), [255; 3]), None);
    }

    #[test]
    fn a_block_goes_in_the_smallest_class_that_holds_it() {
        assert_eq!([1, 2, 3, 13, 254].map(|n| CLASSES[Model::class(n)]), [2, 2, 4, 16, 254]);
    }
}
