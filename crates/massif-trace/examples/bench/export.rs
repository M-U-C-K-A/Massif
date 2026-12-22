//! A scene for Blender: its faces in view with their textures, tints and
//! materials, the sun as it reaches them, and the sky of the engine's own
//! tables all around (`reference.py` reads them).

use crate::mesh::{Blocks, CUTOUT, SHAPED};
use crate::old::SIZE;
use crate::scenes::Scene;
use crate::{Gpu, out_dir};
use glam::{Vec2, Vec3};
use massif_render::materials::{FINE, SIDE};

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / 16777216.0
}

fn noise(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (x, y) = (i.x as i32, i.y as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(mix(hash(x, y), hash(x + 1, y), u.x), mix(hash(x, y + 1), hash(x + 1, y + 1), u.x), u.y)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `ground_patch` × `ground_jitter` of ground.wgsl.
fn ground(p: Vec2, cell: [i32; 2], dist: f32) -> Vec3 {
    let a = Vec2::new(0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y);
    let b = Vec2::new(0.28 * p.x + 0.96 * p.y, -0.96 * p.x + 0.28 * p.y);
    let light = 0.65 * noise(a / 90.0) + 0.35 * noise(b / 40.0 + Vec2::new(17.3, 5.1)) - 0.5;
    let hue = noise(b / 110.0 + Vec2::new(-41.7, 23.9)) - 0.5;
    let k = 1.0 - smooth(96.0, 320.0, dist);
    let j = 1.0 + 0.04 * (1.0 - smooth(48.0, 160.0, dist)) * (hash(cell[0] - 1201, cell[1] + 4409) - 0.5);
    (1.0 + 0.09 * k * light) * j * Vec3::new(1.0 + 0.04 * k * hue, 1.0, 1.0 - 0.04 * k * hue)
}

fn rgb(u: u32) -> Vec3 {
    Vec3::new((u & 255) as f32, ((u >> 8) & 255) as f32, ((u >> 16) & 255) as f32).map(|c| (c / 255.0).powf(2.2))
}

fn turn_hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663) ^ (z as u32).wrapping_mul(83492791);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1e995);
    h ^ (h >> 15)
}

pub fn run(gpu: &Gpu, s: &Scene) {
    let (_, list, quads, layers) = s.materials.snapshot();
    let classes: Vec<u8> = s.materials.classes().iter().map(|&c| c as u8).collect();
    let b = Blocks::new(&s.chunks, classes, s.extent.sections);
    // Scene coordinates, as the engine's.
    let origin = [s.extent.x0 * 16, s.extent.min_y, s.extent.z0 * 16];
    let eye = Vec3::new((s.camera.eye[0] - origin[0] as f64) as f32, (s.camera.eye[1] - origin[1] as f64) as f32, (s.camera.eye[2] - origin[2] as f64) as f32);
    let basis = s.camera.basis();
    let tan = (s.camera.fov_y * 0.5).tan();
    let aspect = SIZE[0] as f32 / SIZE[1] as f32;
    // In view, with a margin, or near what is: what lights and shades it.
    let wanted = |p: Vec3| {
        let v = p - eye;
        let z = v.dot(basis.forward);
        let near = 160.0;
        v.length() < 200.0 || (z > 0.0 && v.dot(basis.right).abs() < z * tan * aspect + near && v.dot(basis.up).abs() < z * tan + near)
    };
    let fine_all = s.materials.fine_layers(0).1;
    let fine_table: Vec<u32> = s.materials.fine_table().iter().flatten().copied().collect();
    let base = layers.len() as u32;
    let mut pos: Vec<f32> = Vec::new();
    let mut uvs: Vec<f32> = Vec::new();
    // For each face: its tile in the atlas, its tint, roughness, metal,
    // glow, whether it lets light through, one-sided (a block of leaves).
    let mut attrs: Vec<f32> = Vec::new();
    let mut face = |p: [Vec3; 4], uv: [Vec2; 4], tile: u32, tint: Vec3, m: &[u32; 12], leaf: bool, sided: bool| {
        for k in 0..4 {
            pos.extend(p[k].to_array());
            uvs.extend(uv[k].to_array());
        }
        let glow = if (m[1] >> 21) & 1 == 1 { (m[4] >> 24) as f32 / 15.0 } else { 0.0 };
        attrs.extend([tile as f32, tint.x, tint.y, tint.z, f32::from_bits(m[8]), f32::from_bits(m[9]), glow, leaf as u32 as f32, sided as u32 as f32]);
    };
    for c in &s.chunks {
        let o = [c.x * 16, 0, c.z * 16];
        let mid = Vec3::new((o[0] - origin[0]) as f32 + 8.0, c.top as f32, (o[2] - origin[2]) as f32 + 8.0);
        if !wanted(mid) {
            continue;
        }
        crate::mesh::kept(c, |x, y, z, id| {
            let m = &list[id as usize];
            let class = b.class(id);
            let (wx, wz) = (o[0] + x, o[2] + z);
            let corner = Vec3::new((wx - origin[0]) as f32, y as f32, (wz - origin[2]) as f32);
            let leaf = (m[10] >> 17) & 1 == 1;
            if class == SHAPED {
                for q in &quads[m[5] as usize..(m[5] + m[6]) as usize] {
                    let f = |k: usize| f32::from_bits(q[k]);
                    let (a, u, v) = (Vec3::new(f(0), f(1), f(2)), Vec3::new(f(4), f(5), f(6)), Vec3::new(f(8), f(9), f(10)));
                    let (st, du, dv) = (Vec2::new(f(7), f(11)), Vec2::new(f(12), f(13)), Vec2::new(f(14), f(15)));
                    let triangle = (q[3] >> 20) & 1 == 1;
                    let end = if triangle { (a + v, st + dv) } else { (a + u + v, st + du + dv) };
                    let tile = (q[3] & 0xffff) + if (q[3] >> 21) & 1 == 1 { base } else { 0 };
                    let tint = if (q[3] >> 18) & 1 == 1 { rgb(m[2]) } else { Vec3::ONE };
                    face([a + corner, a + u + corner, end.0 + corner, a + v + corner], [st, st + du, end.1, st + dv], tile, tint, m, leaf, false);
                }
                return;
            }
            if class != crate::mesh::OPAQUE && class != CUTOUT && class != crate::mesh::LAVA && class != 3 {
                return;
            }
            let axis = (m[1] >> 19) & 3;
            let ends = match axis { 0 => 1, 1 => 0, _ => 2 };
            for (a, sign) in [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)] {
                let mut n = [wx, y, wz];
                n[a] += sign;
                let near = b.class(b.material(n[0], n[1], n[2]));
                if near == crate::mesh::OPAQUE || near == crate::mesh::LAVA || (class != CUTOUT && near == 0 && !b.lit(n[0], n[1], n[2])) || (class == 3 && near == 3) {
                    continue;
                }
                // The corners of the face, counted so that its normal is out.
                let (u, v) = ((a + 1) % 3, (a + 2) % 3);
                let mut p = [corner; 4];
                for (k, (pu, pv)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().enumerate() {
                    p[k][u] += pu;
                    p[k][v] += pv;
                    p[k][a] += (sign > 0) as i32 as f32;
                }
                if sign < 0 {
                    p.swap(1, 3);
                }
                let up = a == 1 && sign > 0;
                let turns = m[10] >> 16;
                let key = turn_hash(wx - origin[0], y, wz - origin[2]);
                let variant = if turns & 4 != 0 { (turns >> (4 + 3 * (key >> 30))) & 7 } else { 0 };
                let shift = if up && turns & 4 != 0 && m[10] & 2 != 0 {
                    let h = (hash(wx - origin[0] + 7919, wz - origin[2] - 3331) * 256.0) as u32;
                    Vec2::new((h & 15) as f32, (h >> 4) as f32) / 16.0
                } else {
                    Vec2::ZERO
                };
                let uv = p.map(|q| {
                    let f = q - corner;
                    let mut t = match a {
                        1 => Vec2::new(f.x, f.z),
                        0 => Vec2::new(if sign > 0 { 1.0 - f.z } else { f.z }, 1.0 - f.y),
                        _ => Vec2::new(if sign > 0 { f.x } else { 1.0 - f.x }, 1.0 - f.y),
                    };
                    if a != ends && a != 1 && axis != 0 {
                        t = Vec2::new(t.y, t.x);
                    }
                    if variant & 4 != 0 {
                        t.x = 1.0 - t.x;
                    }
                    if a == 1 {
                        t = match variant & 3 { 1 => Vec2::new(1.0 - t.y, t.x), 2 => 1.0 - t, 3 => Vec2::new(t.y, 1.0 - t.x), _ => t };
                    }
                    t + shift
                });
                let layer = if a == ends { if a == 1 && !up { m[1] & 0xffff } else { m[0] & 0xffff } } else { m[0] >> 16 };
                let mut tint = rgb(if up { m[2] } else { m[3] });
                if up && m[10] & 2 != 0 {
                    let q = corner + Vec3::new(0.5, 1.0, 0.5);
                    tint *= ground(Vec2::new(q.x, q.z), [corner.x as i32, corner.z as i32], q.distance(eye));
                }
                let fine = fine_table.get(layer as usize).copied().filter(|&w| w != 0);
                face(p, uv, fine.map_or(layer, |w| base + w - 1), tint, m, leaf, class == CUTOUT);
            }
        });
    }
    let faces = attrs.len() / 9;
    // The atlas: every tile 64 pixels a side, across as many as fit.
    let tiles = layers.len() + fine_all.len();
    let across = (tiles as f64).sqrt().ceil() as usize;
    let side = across * FINE;
    let mut atlas = vec![0u8; side * side * 4];
    for k in 0..tiles {
        let (ox, oy) = ((k % across) * FINE, (k / across) * FINE);
        for y in 0..FINE {
            for x in 0..FINE {
                let px: &[u8] = if k < layers.len() { &layers[k][(y * SIDE / FINE * SIDE + x * SIDE / FINE) * 4..][..4] } else { &fine_all[k - layers.len()][(y * FINE + x) * 4..][..4] };
                atlas[((oy + y) * side + ox + x) * 4..][..4].copy_from_slice(px);
            }
        }
    }
    let dir = out_dir().join("scene").join(&s.name);
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(dir.join("atlas.png"), &atlas, side as u32, side as u32, image::ColorType::Rgba8).unwrap();
    std::fs::write(dir.join("pos.f32"), bytemuck::cast_slice::<f32, u8>(&pos)).unwrap();
    std::fs::write(dir.join("uv.f32"), bytemuck::cast_slice::<f32, u8>(&uvs)).unwrap();
    std::fs::write(dir.join("attr.f32"), bytemuck::cast_slice::<f32, u8>(&attrs)).unwrap();
    // The blocks that give light, with the engine's intensity.
    let mut lights: Vec<f32> = Vec::new();
    for c in &s.chunks {
        for &[p, m] in &c.lights {
            let q = Vec3::new((c.x * 16 - origin[0]) as f32 + (p & 15) as f32 + 0.5, (p >> 8) as f32 + 0.5, (c.z * 16 - origin[2]) as f32 + ((p >> 4) & 15) as f32 + 0.5);
            let glow = list[m as usize][4];
            let level = (glow >> 24) as f32 / 15.0;
            let e = rgb(glow) * level * level * 24.0 * 0.05 * s.light.emission;
            lights.extend([q.x, q.y, q.z, e.x, e.y, e.z]);
        }
    }
    std::fs::write(dir.join("lights.f32"), bytemuck::cast_slice::<f32, u8>(&lights)).unwrap();
    let (sun, _, _) = s.light.source();
    let (sky, through) = crate::sky_map::make(gpu, s);
    std::fs::write(dir.join("sky.f32"), bytemuck::cast_slice::<[f32; 4], u8>(&sky)).unwrap();
    let v = |v: Vec3| format!("[{}, {}, {}]", v.x, v.y, v.z);
    let json = format!(
        "{{\"faces\": {faces}, \"across\": {across}, \"eye\": {}, \"right\": {}, \"up\": {}, \"forward\": {}, \"fov_y\": {}, \"width\": {}, \"height\": {}, \"sun\": {}, \"sun_radius\": {}, \"sun_light\": [{}, {}, {}], \"sky\": [{}, {}]}}",
        v(eye), v(basis.right), v(basis.up), v(basis.forward), s.camera.fov_y, SIZE[0], SIZE[1], v(sun), s.light.sun_radius, through[0], through[1], through[2], crate::sky_map::SIZE[0], crate::sky_map::SIZE[1]
    );
    std::fs::write(dir.join("scene.json"), json).unwrap();
    eprintln!("  {faces} faces, {tiles} textures, {} lights, to {}", lights.len() / 6, dir.display());
}
