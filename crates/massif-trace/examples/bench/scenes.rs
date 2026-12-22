//! The fixed scenes of the benchmark: the same blocks, cameras and light
//! for every engine.

use massif_core::generate::{GenParams, Landform, generate};
use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::map_source::{self, MapBuilder};
use massif_render::scene::{GpuChunk, Patch};
use massif_render::{Camera, Extent, Light, Materials};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

pub const NAMES: [&str; 7] = ["alpine-noon", "alpine-dusk", "forest", "water", "village-night", "interior", "conquest"];

pub struct Scene {
    pub name: String,
    pub extent: Extent,
    pub chunks: Vec<GpuChunk>,
    pub materials: Arc<Materials>,
    pub sea: f64,
    pub camera: Camera,
    pub light: Light,
    pub build_s: f64,
}

/// The camera `t` seconds into the benchmark's movement: a walk forward
/// and sideways with a slow turn, as one looks around a map.
pub fn moved(c: &Camera, t: f64, speed: f64) -> Camera {
    let b = c.basis();
    let step = |k: usize| b.forward[k] as f64 * speed * t + b.right[k] as f64 * speed * 0.5 * t;
    Camera { eye: [c.eye[0] + step(0), c.eye[1] + step(1).max(0.0), c.eye[2] + step(2)], yaw: c.yaw + 0.15 * t as f32, ..*c }
}

fn top(chunks: &[GpuChunk], extent: &Extent, x: f64, z: f64) -> Option<f64> {
    let (cx, cz) = ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32);
    chunks.iter().find(|c| (c.x, c.z) == (cx, cz)).map(|c| (extent.min_y + c.top as i32) as f64)
}

fn map(name: &str, world: massif_core::World, most_layers: usize, at: Option<(f64, f64)>, tiles: usize, look: impl Fn(&dyn Fn(f64, f64) -> f64, [f64; 3], f64) -> (Camera, Light)) -> Scene {
    let started = Instant::now();
    let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
    let sea = world.meta.sea_level as f64;
    let target = map_source::target_for(cat.as_ref().map(|c| c.version.as_str()));
    let extent = Extent::of_map(&world, 0, &target).expect("a map with tiles");
    let materials = Arc::new(Materials::new(cat, most_layers));
    let c = extent.center();
    let (x, z) = at.unwrap_or((c[0], c[2]));
    let mut list = map_source::tiles_by_distance(&world, 0, x, z);
    list.truncate(tiles);
    let chunks: Vec<GpuChunk> = MapBuilder::start(world, 0, target, materials.clone(), list).wait_all().into_iter().flat_map(|b| b.chunks).collect();
    let build_s = started.elapsed().as_secs_f64();
    let ground = |x: f64, z: f64| top(&chunks, &extent, x, z).unwrap_or(sea);
    let (mut camera, mut light) = look(&ground, [x, 0.0, z], sea);
    // Another view, to look for one: "x z yaw pitch distance hour exposure".
    if let Ok(v) = std::env::var("MASSIF_BENCH_VIEW") {
        let n: Vec<f64> = v.split_whitespace().map(|n| n.parse().expect("a number")).collect();
        let (x, z) = (x + n[0], z + n[1]);
        camera = Camera::orbit([x, ground(x, z), z], n[2] as f32, n[3] as f32, n[4], camera.fov_y);
        light = Light { real_water: light.real_water, sea: light.sea, ..plain(n[5] as f32, n[6] as f32) };
    }
    Scene { name: name.to_owned(), extent, chunks, materials, sea, camera, light, build_s }
}

/// Blocks set one by one in a few chunks.
fn blocks(name: &str, materials: Arc<Materials>, size: usize, sections: usize, list: &[(i32, i32, i32, u16)], camera: Camera, light: Light) -> Scene {
    let started = Instant::now();
    let mut patch = Patch::new(0, 0, size, size, sections);
    let mut chunks = vec![vec![None::<Box<[u16; VOLUME]>>; sections]; size * size];
    let n = size as i32 * 16;
    for &(x, y, z, m) in list {
        if (0..n).contains(&x) && (0..n).contains(&z) && (0..sections as i32 * 16).contains(&y) {
            let s = &mut chunks[(z >> 4) as usize * size + (x >> 4) as usize][(y >> 4) as usize];
            s.get_or_insert_with(|| Box::new([0; VOLUME]))[(((y & 15) * 16 + (z & 15)) * 16 + (x & 15)) as usize] = m;
        }
    }
    for (k, c) in chunks.into_iter().enumerate() {
        patch.put(Chunk { x: (k % size) as i32, z: (k / size) as i32, sections: c.into_iter().map(|s| s.map_or(Section::EMPTY, Section::Mixed)).collect() });
    }
    patch.spread_models(&materials);
    let chunks = patch.build(&materials.classes(), &materials.lights());
    let extent = Extent { x0: 0, z0: 0, width: size as u32, depth: size as u32, min_y: 0, sections: sections as u32 };
    Scene { name: name.to_owned(), extent, chunks, materials, sea: 0.0, camera, light, build_s: started.elapsed().as_secs_f64() }
}

fn state(materials: &Materials, s: &str) -> u16 {
    let (name, props) = match s.split_once('[') {
        Some((n, rest)) => (n, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
        None => (s, Vec::new()),
    };
    materials.id(name, &props)
}

/// Every scene is seen without the sea around the map, clouds and fog:
/// what the engines are compared on is the light on the blocks.
fn plain(hour: f32, exposure: f32) -> Light {
    let mut l = Light { sea: false, shafts: false, real_water: false, exposure, ..Light::default() };
    l.set_time(hour, 172.0, 45.0, 0.0);
    l
}

pub fn make(name: &str, most_layers: usize) -> Option<Scene> {
    let fov = 50f32.to_radians();
    let alpine = || {
        let path = std::env::var_os("MASSIF_BENCH_ALPINE").map(PathBuf::from);
        path.filter(|p| p.exists()).and_then(|p| massif_format::load(&p).ok()).unwrap_or_else(|| {
            eprintln!("no alpine map (MASSIF_BENCH_ALPINE): generated hills");
            generate(&GenParams { tiles_x: 12, tiles_z: 12, landform: Landform::Hills, seed: 11, ..GenParams::default() })
        })
    };
    let village = massif_render::diorama::sample::village;
    let (vx, vz) = massif_render::diorama::sample::VILLAGE;
    let wood = (vx as f64 + 80.0, vz as f64 + 60.0);
    Some(match name {
        "alpine-noon" | "alpine-dusk" => {
            let light = if name == "alpine-noon" { plain(12.5, 1.0) } else { plain(19.0, 3.0) };
            map(name, alpine(), most_layers, None, 400, |g, c, _| (Camera::orbit([c[0], g(c[0], c[2]), c[2]], 0.65, -0.32, 420.0, fov), light))
        }
        "forest" => map(name, village(), most_layers, Some(wood), 64, |g, c, _| (Camera::orbit([c[0], g(c[0], c[2]) + 4.0, c[2]], 0.8, -0.1, 34.0, fov), plain(16.5, 1.6))),
        "water" => map(name, village(), most_layers, None, 64, |_, c, sea| (Camera::orbit([c[0] - 330.0, sea + 1.0, c[2]], 1.35, -0.12, 40.0, fov), Light { real_water: true, sea: true, ..plain(17.5, 1.4) })),
        "village-night" => map(name, village(), most_layers, Some((vx as f64, vz as f64)), 64, |g, c, _| (Camera::orbit([c[0], g(c[0], c[2]), c[2]], 0.7, -0.4, 60.0, fov), plain(23.0, 40.0))),
        "interior" => {
            let cat = massif_assets::load_newest().and_then(Result::ok).map(Arc::new);
            let m = Arc::new(Materials::new(cat, most_layers));
            let id = |s: &str| state(&m, s);
            let (grass, dirt, brick, plank, log, book, stair, white) = (id("minecraft:grass_block[snowy=false]"), id("minecraft:dirt"), id("minecraft:stone_bricks"), id("minecraft:oak_planks"), id("minecraft:oak_log[axis=y]"), id("minecraft:bookshelf"), id("minecraft:oak_stairs[facing=north,half=bottom,shape=straight]"), id("minecraft:white_terracotta"));
            let mut b = Vec::new();
            for x in 0..64 {
                for z in 0..64 {
                    b.extend([(x, 14, z, dirt), (x, 15, z, grass)]);
                }
            }
            // A hall of 22 by 14, 7 high, three windows on its south side.
            for x in 20..44 {
                for z in 24..40 {
                    b.push((x, 15, z, plank));
                    b.push((x, 23, z, brick));
                    if x == 20 || x == 43 || z == 24 || z == 39 {
                        for y in 16..23 {
                            let window = z == 39 && (17..21).contains(&y) && [24, 25, 26, 31, 32, 33, 38, 39, 40].contains(&x);
                            if !window {
                                b.push((x, y, z, if x == 20 || x == 43 { white } else { brick }));
                            }
                        }
                    }
                }
            }
            for x in [23, 28, 35, 40] {
                for y in 16..23 {
                    b.push((x, y, 28, log));
                }
            }
            for x in 29..35 {
                for y in 16..19 {
                    b.push((x, y, 25, book));
                }
            }
            for x in 30..34 {
                b.push((x, 16, 31, stair));
            }
            let camera = Camera { eye: [40.5, 19.2, 37.5], yaw: -0.95, pitch: -0.12, fov_y: 65f32.to_radians() };
            blocks(name, m, 4, 4, &b, camera, plain(12.0, 6.0))
        }
        "conquest" => {
            let instance = massif_assets::instance::find_with_mod("conquest")?;
            let jar = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref())?;
            let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).ok()?;
            let m = Arc::new(Materials::new(Some(Arc::new(cat)), most_layers));
            let id = |s: &str| state(&m, s);
            let mut b = Vec::new();
            let grass = id("minecraft:grass_block[snowy=false]");
            for x in 0..64 {
                for z in 0..64 {
                    b.push((x, 0, z, grass));
                }
            }
            let sides = [("north", 0, -1), ("east", 1, 0), ("south", 0, 1), ("west", -1, 0)];
            for tx in 0..7 {
                for tz in 0..7 {
                    let pine = (tx + tz) % 2 == 1;
                    let (block, log, tip) = if pine { ("conquest:pine_needles_edge", "conquest:orange_pine_log[axis=y]", "conquest:pine_needles_top[layers=8,toggle=1]") } else { ("conquest:spruce_leaf_branch", "minecraft:spruce_log[axis=y]", "conquest:spruce_leaf_top") };
                    let (x, z, h) = (5 + tx * 9 + (tz * 5) % 3, 5 + tz * 9 + (tx * 7) % 4, 7 + (tx * 3 + tz * 5) % 5);
                    for y in 1..h {
                        b.push((x, y, z, id(log)));
                    }
                    b.push((x, h, z, id(tip)));
                    for y in 2..h {
                        for (facing, dx, dz) in sides {
                            b.push((x + dx, y, z + dz, id(&format!("{block}[facing={facing},toggle={}]", 1 + y % 2))));
                        }
                    }
                }
            }
            blocks(name, m, 4, 2, &b, Camera::orbit([32.0, 4.0, 32.0], -0.6, -0.22, 24.0, fov), plain(15.0, 1.35))
        }
        _ => return None,
    })
}
