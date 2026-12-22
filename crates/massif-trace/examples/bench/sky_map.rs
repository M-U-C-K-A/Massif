//! The engine's sky as an image all around, for Blender's world: the same
//! light on the scene, whatever sky Blender has of its own.

use crate::Gpu;
use crate::scenes::Scene;
use massif_render::sky::{ATMOSPHERE, Sky, SkyState};
use wgpu::util::DeviceExt;

pub const SIZE: [u32; 2] = [1024, 512];

const PASS: &str = "
struct Q { sun: vec4<f32>, light: vec4<f32>, altitude: vec4<f32> }
@group(0) @binding(0) var<uniform> Q0: Q;
@group(0) @binding(1) var view_lut: texture_2d<f32>;
@group(0) @binding(2) var trans_lut: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let r = BOTTOM + max(Q0.altitude.x, 0.001);
    let phi = (f32(id.x) + 0.5) / 1024.0 * 2.0 * PI;
    let theta = (f32(id.y) + 0.5) / 512.0 * PI;
    let d = vec3<f32>(sin(theta) * cos(phi), cos(theta), sin(theta) * sin(phi));
    let az = dot(normalize(Q0.sun.xz + vec2<f32>(1e-6, 0.0)), normalize(d.xz + vec2<f32>(1e-6, 0.0)));
    let l = textureSampleLevel(view_lut, smp, sky_view_uv(r, d.y, az), 0.0).rgb;
    out[id.y * 1024u + id.x] = vec4<f32>(l * Q0.light.rgb * Q0.light.w, 1.0);
    if (id.x == 0u && id.y == 0u) {
        var t = vec3<f32>(0.0);
        if (!hits_ground(r, Q0.sun.y)) {
            t = textureSampleLevel(trans_lut, smp, transmittance_uv(r, Q0.sun.y), 0.0).rgb;
        }
        out[1024u * 512u] = vec4<f32>(t * Q0.light.rgb, 1.0);
    }
}";

/// The sky's radiance by direction (RGBA floats, x toward +x then +z, y
/// from the zenith down) and the sun's illuminance once through the air.
pub fn make(gpu: &Gpu, s: &Scene) -> (Vec<[f32; 4]>, [f32; 3]) {
    let (sun, strength, tint) = s.light.source();
    let altitude = ((s.camera.eye[1] - s.sea).max(0.0) / 1000.0 * 100.0).round() as f32 / 100.0 + 0.02;
    let mut sky = Sky::new(&gpu.device);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    sky.update(&gpu.queue, &mut enc, SkyState { sun: sun.to_array(), rayleigh: s.light.air, mie: s.light.haze, mie_g: s.light.haze_g, altitude });
    let q: [[f32; 4]; 3] = [[sun.x, sun.y, sun.z, 0.0], [tint[0] * strength, tint[1] * strength, tint[2] * strength, s.light.sky_strength], [altitude, 0.0, 0.0, 0.0]];
    let uniform = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&q), usage: wgpu::BufferUsages::UNIFORM });
    let bytes = (SIZE[0] * SIZE[1] + 1) as u64 * 16;
    let out = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(format!("{ATMOSPHERE}\n{PASS}").into()) });
    let pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(sky.sky_view()) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(sky.transmittance()) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sky.sampler()) },
            wgpu::BindGroupEntry { binding: 4, resource: out.as_entire_binding() },
        ],
    });
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(SIZE[0] / 8, SIZE[1] / 8, 1);
    }
    gpu.queue.submit([enc.finish()]);
    let all: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&gpu.read(&out, bytes));
    let t = all[all.len() - 1];
    (all[..all.len() - 1].to_vec(), [t[0], t[1], t[2]])
}
