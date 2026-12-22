//! The same rays through the same blocks three ways: today's walk, the
//! new walk, and the graphics card's own ray tracing (triangles).

use crate::mesh::{Blocks, CUTOUT, LAVA, OPAQUE, SHAPED};
use crate::new::engine;
use crate::old::SIZE;
use crate::scenes::Scene;
use crate::Gpu;
use massif_trace::Options;
use std::collections::HashMap;
use wgpu::util::DeviceExt;

const OLD: &str = concat!(include_str!("../../../massif-render/src/params.wgsl"), "\n", include_str!("../../../massif-render/src/tone.wgsl"), "\n", include_str!("../../../massif-render/src/trace.wgsl"));

const RAYS: &str = "
@group(1) @binding(0) var<storage, read_write> rays: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read_write> hits: array<vec2<f32>>;
@group(1) @binding(2) var<uniform> K: vec4<u32>;
";

/// The rays, made by the new walk: 0 the eyes', 1 from what they meet to
/// the sun, 2 from there in every direction.
const MAKE: &str = "
@compute @workgroup_size(8, 8)
fn make(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.y * K.y + id.x;
    LOD_U = 0.5;
    let ndc = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(K.yz) * 2.0 - 1.0;
    var ro = P.eye.xyz;
    var rd = normalize(P.forward.xyz + P.right.xyz * (ndc.x * P.eye.w * P.right.w) - P.up.xyz * (ndc.y * P.eye.w));
    var on = 1.0;
    if (K.x > 0u) {
        let h = walk(ro, rd, 1e30);
        if (!h.found) {
            on = 0.0;
        } else {
            let s = surface(h, ro, rd);
            let x = ro + rd * h.t;
            ro = x + s.n * off(x);
            rd = P.sun.xyz;
            if (K.x == 2u) {
                let a = f32(pcg(i) >> 8u) / 16777216.0;
                let b = f32(pcg(i ^ 0x5bd1e995u) >> 8u) / 16777216.0;
                rd = normalize(basis(s.n) * vec3<f32>(sqrt(a) * cos(6.2831853 * b), sqrt(a) * sin(6.2831853 * b), sqrt(1.0 - a)));
            } else if (dot(s.n, rd) <= 0.0) {
                on = 0.0;
            }
        }
    }
    rays[i * 2u] = vec4<f32>(ro, on);
    rays[i * 2u + 1u] = vec4<f32>(rd, 0.0);
}
";

fn follow(call: &str) -> String {
    format!(
        "@compute @workgroup_size(8, 8)
fn follow(@builtin(global_invocation_id) id: vec3<u32>) {{
    let i = id.y * K.y + id.x;
    let a = rays[i * 2u];
    let rd = rays[i * 2u + 1u].xyz;
    LOD_U = 0.5;
    hits[i] = vec2<f32>(-1.0, 0.0);
    if (a.w > 0.0) {{
        {call}
    }}
}}"
    )
}

const CARD: &str = "
@group(1) @binding(3) var blocks: acceleration_structure;
@group(1) @binding(4) var<storage, read> owners: array<vec2<u32>>;

fn stops(k: u32, ro: vec3<f32>, rd: vec3<f32>, t: f32) -> bool {
    let o = owners[k];
    let cell = vec3<i32>(i32(o.x & 0xffffu), i32(o.y & 0xffffu), i32(o.x >> 16u));
    let mat = material_at(cell);
    let which = o.y >> 16u;
    if (which >= 0xfffdu) {
        let axis = i32(which - 0xfffdu);
        let uvl = face_uv(materials[mat * 3u], ro + rd * t, axis, rd);
        return covers(textureSampleLevel(atlas, atlas_sampler, uvl.xy, i32(uvl.z), texture_lod(t, abs(rd[axis]))).a, cell);
    }
    let q = quad_at(materials[mat * 3u + 1u].y + which);
    if (!q.holes) {
        return true;
    }
    let ab = quad_coords(q, ro - vec3<f32>(cell) + rd * t);
    return covers(quad_texel(q, quad_uv(q, ab), t).a, cell);
}

fn card(ro: vec3<f32>, rd: vec3<f32>, any_hit: bool) -> f32 {
    var q: ray_query;
    rayQueryInitialize(&q, blocks, RayDesc(select(0u, 4u, any_hit), 0xffu, 0.0, 1e6, ro, rd));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_TRIANGLE && stops((c.instance_custom_data + c.primitive_index) >> 1u, ro, rd, c.t)) {
            rayQueryConfirmIntersection(&q);
        }
    }
    let h = rayQueryGetCommittedIntersection(&q);
    if (h.kind == RAY_QUERY_INTERSECTION_NONE) {
        return -1.0;
    }
    return h.t;
}
";

/// The triangles of a tile of chunks: whole blocks' faces merged as wide as
/// they go, then those a ray may go through, each with whose it is.
#[derive(Default)]
struct Tile {
    solid: Vec<[f32; 3]>,
    holed: Vec<[f32; 3]>,
    owners: Vec<[u32; 2]>,
}

fn quad(out: &mut Vec<[f32; 3]>, p: [[f32; 3]; 4]) {
    out.extend([p[0], p[1], p[2], p[0], p[2], p[3]]);
}

fn tiles(s: &Scene, wide: i32) -> Vec<Tile> {
    let (_, list, quads, _) = s.materials.snapshot();
    let classes: Vec<u8> = s.materials.classes().iter().map(|&c| c as u8).collect();
    let b = Blocks::new(&s.chunks, classes, s.extent.sections);
    let (x0, z0) = (s.extent.x0 * 16, s.extent.z0 * 16);
    let mut out: HashMap<(i32, i32), Tile> = HashMap::new();
    // The faces of whole blocks by plane, to merge: (tile, axis, side,
    // plane) to the cells in it.
    type Plane = (i32, i32, usize, bool, i32);
    let mut planes: HashMap<Plane, Vec<(i32, i32)>> = HashMap::new();
    for c in &s.chunks {
        let key = (c.x.div_euclid(wide), c.z.div_euclid(wide));
        let tile = out.entry(key).or_default();
        crate::mesh::kept(c, |x, y, z, m| {
            let class = b.class(m);
            let (wx, wz) = (c.x * 16 + x, c.z * 16 + z);
            let cell = [wx - x0, y, wz - z0];
            let owner = cell[0] as u32 | (cell[2] as u32) << 16;
            if class == SHAPED {
                let w = &list[m as usize];
                for (k, q) in quads[w[5] as usize..(w[5] + w[6]) as usize].iter().enumerate() {
                    let f = |i: usize| f32::from_bits(q[i]);
                    let a = [f(0) + cell[0] as f32, f(1) + cell[1] as f32, f(2) + cell[2] as f32];
                    let (u, v) = ([f(4), f(5), f(6)], [f(8), f(9), f(10)]);
                    let at = |s: f32, t: f32| std::array::from_fn(|i| a[i] + u[i] * s + v[i] * t);
                    let end = if (q[3] >> 20) & 1 == 1 { at(0.0, 1.0) } else { at(1.0, 1.0) };
                    quad(&mut tile.holed, [a, at(1.0, 0.0), end, at(0.0, 1.0)]);
                    tile.owners.push([owner, cell[1] as u32 | (k as u32) << 16]);
                }
                return;
            }
            if ![OPAQUE, LAVA, CUTOUT, 3].contains(&class) {
                return;
            }
            for axis in 0..3 {
                for side in [false, true] {
                    let mut n = [wx, y, wz];
                    n[axis] += if side { 1 } else { -1 };
                    let near = b.class(b.material(n[0], n[1], n[2]));
                    if near == OPAQUE || near == LAVA || (class != CUTOUT && near == 0 && !b.lit(n[0], n[1], n[2])) || (class == 3 && near == 3) {
                        continue;
                    }
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    let plane = cell[axis] + side as i32;
                    if class == CUTOUT {
                        let at = |s: i32, t: i32| {
                            let mut p = [0.0; 3];
                            p[axis] = plane as f32;
                            p[u] = (cell[u] + s) as f32;
                            p[v] = (cell[v] + t) as f32;
                            p
                        };
                        quad(&mut tile.holed, [at(0, 0), at(1, 0), at(1, 1), at(0, 1)]);
                        tile.owners.push([owner, cell[1] as u32 | (0xfffd + axis as u32) << 16]);
                    } else {
                        planes.entry((key.0, key.1, axis, side, plane)).or_default().push((cell[u], cell[v]));
                    }
                }
            }
        });
    }
    for ((kx, kz, axis, _, plane), mut cells) in planes {
        let tile = out.get_mut(&(kx, kz)).unwrap();
        cells.sort_unstable_by_key(|&(u, v)| (v, u));
        let mut free: std::collections::HashSet<(i32, i32)> = cells.iter().copied().collect();
        for (u, v) in cells {
            if !free.contains(&(u, v)) {
                continue;
            }
            let mut w = 1;
            while free.contains(&(u + w, v)) {
                w += 1;
            }
            let mut h = 1;
            while (0..w).all(|k| free.contains(&(u + k, v + h))) {
                h += 1;
            }
            for t in 0..h {
                for k in 0..w {
                    free.remove(&(u + k, v + t));
                }
            }
            let at = |s: i32, t: i32| {
                let mut p = [0.0; 3];
                p[axis] = plane as f32;
                p[(axis + 1) % 3] = (u + s) as f32;
                p[(axis + 2) % 3] = (v + t) as f32;
                p
            };
            quad(&mut tile.solid, [at(0, 0), at(w, 0), at(w, h), at(0, h)]);
        }
    }
    out.into_values().collect()
}

struct Card {
    tlas: wgpu::Tlas,
    owners: wgpu::Buffer,
    _blas: Vec<wgpu::Blas>,
}

fn build(gpu: &Gpu, s: &Scene) -> Card {
    let t = std::time::Instant::now();
    let tiles = tiles(s, 8);
    let meshed = t.elapsed().as_secs_f64();
    let d = &gpu.device;
    let count = tiles.iter().flat_map(|t| [&t.solid, &t.holed]).filter(|v| !v.is_empty()).count();
    let mut tlas = d.create_tlas(&wgpu::CreateTlasDescriptor { label: None, max_instances: count as u32, flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build });
    let mut owners: Vec<[u32; 2]> = Vec::new();
    let mut all = Vec::new();
    let before = metal_bytes(gpu);
    let (mut triangles, mut holed, mut k, mut spent) = (0, 0, 0, 0.0);
    for tile in &tiles {
        for (v, opaque) in [(&tile.solid, true), (&tile.holed, false)] {
            if v.is_empty() {
                continue;
            }
            let size = wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: v.len() as u32,
                index_format: None,
                index_count: None,
                flags: if opaque { wgpu::AccelerationStructureGeometryFlags::OPAQUE } else { wgpu::AccelerationStructureGeometryFlags::empty() },
            };
            let blas = d.create_blas(
                &wgpu::CreateBlasDescriptor { label: None, flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE, update_mode: wgpu::AccelerationStructureUpdateMode::Build },
                wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size.clone()] },
            );
            let vertices = d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(v), usage: wgpu::BufferUsages::BLAS_INPUT });
            let mut enc = d.create_command_encoder(&Default::default());
            enc.build_acceleration_structures(
                [&wgpu::BlasBuildEntry {
                    blas: &blas,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry { size: &size, vertex_buffer: &vertices, first_vertex: 0, vertex_stride: 12, index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None }]),
                }],
                [],
            );
            spent += gpu.time(enc.finish());
            triangles += v.len() / 3;
            holed += if opaque { 0 } else { v.len() / 3 };
            tlas[k] = Some(wgpu::TlasInstance::new(&blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], if opaque { 0 } else { owners.len() as u32 * 2 }, 0xff));
            if !opaque {
                owners.extend(&tile.owners);
            }
            all.push(blas);
            k += 1;
        }
    }
    let mut enc = d.create_command_encoder(&Default::default());
    enc.build_acceleration_structures([], [&tlas]);
    let top = gpu.time(enc.finish());
    let used = metal_bytes(gpu).saturating_sub(before);
    eprintln!("  card: {triangles} triangles ({holed} with holes) in {k} pieces, faces merged in {meshed:.2} s, built in {spent:.0} ms + {top:.1} ms, {:.0} MB ({:.0} bytes a triangle)", used as f64 / 1048576.0, used as f64 / triangles as f64);
    if owners.is_empty() {
        owners.push([0; 2]);
    }
    Card { tlas, owners: d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&owners), usage: wgpu::BufferUsages::STORAGE }), _blas: all }
}

/// What the device has on the card, vertices let go.
fn metal_bytes(gpu: &Gpu) -> u64 {
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    gpu.queue.submit([]);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    #[cfg(target_os = "macos")]
    {
        // SAFETY: only asked how much it holds.
        unsafe { gpu.device.as_hal::<wgpu::hal::api::Metal>().map_or(0, |d| crate::allocated(&d)) }
    }
    #[cfg(not(target_os = "macos"))]
    0
}

pub fn run(gpu: &Gpu, s: &Scene) {
    let mut e = engine(gpu, s, Options::default());
    // A frame first: the sky's tables, the parameters.
    gpu.queue.submit(e.render(&s.camera, &s.light).into_iter().map(|j| j.commands));
    let (scene_layout, scene_group) = e.scene_parts();
    let d = &gpu.device;
    // (A large map has more triangles than an instance can number.)
    let with_card = d.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY) && s.chunks.len() <= 10_000;
    let card = with_card.then(|| build(gpu, s));
    let pixels = SIZE[0] as u64 * SIZE[1] as u64;
    let storage = |bytes| d.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let (rays, hits) = (storage(pixels * 32), storage(pixels * 8));
    let kind = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
    let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    let mut layout = vec![entry(0, buffer(wgpu::BufferBindingType::Storage { read_only: false })), entry(1, buffer(wgpu::BufferBindingType::Storage { read_only: false })), entry(2, buffer(wgpu::BufferBindingType::Uniform))];
    let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: rays.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: hits.as_entire_binding() }, wgpu::BindGroupEntry { binding: 2, resource: kind.as_entire_binding() }];
    if let Some(c) = &card {
        layout.push(entry(3, wgpu::BindingType::AccelerationStructure { vertex_return: false }));
        layout.push(entry(4, buffer(wgpu::BufferBindingType::Storage { read_only: true })));
        entries.push(wgpu::BindGroupEntry { binding: 3, resource: c.tlas.as_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 4, resource: c.owners.as_entire_binding() });
    }
    let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &layout });
    let group = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &entries });
    let both = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(scene_layout), Some(&layout)], immediate_size: 0 });
    let pipe = |source: String, name: &str| {
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(source.into()) });
        d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(name), layout: Some(&both), module: &module, entry_point: Some(name), compilation_options: Default::default(), cache: None })
    };
    let new = massif_trace::scene_source();
    let old = format!("{}\n{}\n{OLD}", massif_render::sky::ATMOSPHERE, massif_render::GROUND_WGSL);
    let make = pipe(format!("{new}\n{RAYS}\n{MAKE}"), "make");
    let mut ways = vec![
        ("old walk", pipe(format!("{old}\n{RAYS}\n{}", follow("SHARP = false; let h = trace(a.xyz, rd, 1e30, select(SEE, SHADOW, K.x == 1u)); if (h.found) { hits[i] = vec2<f32>(h.t, 1.0); }")), "follow")),
        ("new walk", pipe(format!("{new}\n{RAYS}\n{}", follow("let h = walk(a.xyz, rd, 1e30); if (h.found) { hits[i] = vec2<f32>(h.t, 1.0); }")), "follow")),
    ];
    if with_card {
        ways.push(("card", pipe(format!("enable wgpu_ray_query;\n{new}\n{RAYS}\n{CARD}\n{}", follow("hits[i] = vec2<f32>(card(a.xyz, rd, K.x == 1u), 1.0);")), "follow")));
    }
    let run = |p: &wgpu::ComputePipeline| {
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(p);
            pass.set_bind_group(0, scene_group, &[]);
            pass.set_bind_group(1, &group, &[]);
            pass.dispatch_workgroups(SIZE[0] / 8, SIZE[1] / 8, 1);
        }
        gpu.time(enc.finish())
    };
    for (k, what) in ["eyes", "to the sun", "bounce"].into_iter().enumerate() {
        gpu.queue.write_buffer(&kind, 0, bytemuck::cast_slice(&[k as u32, SIZE[0], SIZE[1], 0]));
        run(&make);
        let first: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&gpu.read(&rays, pixels * 32));
        let live = first.iter().step_by(2).filter(|r| r[3] > 0.0).count();
        let mut line = String::new();
        let mut truth: Vec<[f32; 2]> = Vec::new();
        for (name, p) in &ways {
            let best = (0..12).map(|_| run(p)).fold(f64::MAX, f64::min);
            let found: Vec<[f32; 2]> = bytemuck::pod_collect_to_vec(&gpu.read(&hits, pixels * 8));
            if truth.is_empty() {
                truth = found.clone();
            }
            // Apart by more than a hundredth of a block, or found by one only
            // (a shadow ray need only find something).
            let off = found.iter().zip(&truth).filter(|(a, b)| if k == 1 { (a[0] < 0.0) != (b[0] < 0.0) } else { (a[0] - b[0]).abs() > 0.01 }).count();
            line += &format!(" {name} {best:.2} ms ({:.0} M rays/s, {off} apart);", live as f64 / best / 1000.0);
        }
        eprintln!("  {what}: {live} rays;{line}");
    }
}
