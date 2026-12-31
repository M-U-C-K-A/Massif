//! Shapes of rock (massif_core::rock) standing on a map, path-traced with
//! the game's textures from the blocks the export writes, to judge them
//! beside photographs (MASSIF_SNAPSHOT_DIR: the images, 16:9; nothing runs
//! without it). MASSIF_ROCK_SAMPLES sets the samples a pixel (64),
//! MASSIF_ROCK_WIDTH the images' width (1280), MASSIF_ROCK_ONLY some scenes
//! (commas between), MASSIF_ROCK_HOUR the hour in tenths (156).

use massif_core::generate::{GenParams, Landform, generate};
use massif_core::history::History;
use massif_core::rock::stone::Stone;
use massif_core::rock::cave::{self, CaveShape, Drips};
use massif_core::rock::{Cover, Detail, RockShape, Scree, voxels};
use massif_core::{TILE_AREA, TilePos, World};
use massif_render::{Camera, Extent, Light, MapBuilder, Materials, Renderer, map_source, oidn};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// Low hills of red sand, rock where they are steep.
fn desert(seed: i64, tiles: i32, relief: f32) -> World {
    let params = GenParams { tiles_x: tiles, tiles_z: tiles, landform: Landform::Hills, seed, relief, level: Some(78.0), feature_size: 170.0, ..GenParams::default() };
    let mut world = generate(&GenParams { surface: world_terrain("Red Sand"), ..params });
    world.meta.cover_steep = true;
    world
}

fn world_terrain(name: &str) -> Option<massif_core::TerrainId> {
    massif_core::Registry::vanilla().terrain_by_name(name)
}

/// Places `shape` at `(x, z)`, and says what it took.
fn put(world: &mut World, name: &str, shape: &RockShape, x: i32, z: i32) -> [i32; 3] {
    let mut history = History::new(4);
    history.begin("Rock", 0);
    let t = Instant::now();
    let rock = voxels::place(&mut history.edit(world, 0), shape, x, z);
    eprintln!("{name}: {} blocks in {} chunks, {} crumbs dropped, {:.0} ms", rock.solid_count(), rock.chunks.len(), rock.crumbs, t.elapsed().as_secs_f64() * 1000.0);
    rock.at
}

/// Dry bushes and tufts here and there on the sand.
fn bushes(world: &mut World) {
    let Some(cover) = ["Dead bush", "Dead bushes", "Desert"].iter().find_map(|n| world.registry.cover_by_name(n)) else {
        eprintln!("covers: {:?}", world.registry.covers.iter().map(|c| &c.name).collect::<Vec<_>>());
        return;
    };
    let ground = world.dims[0].ground_mut();
    let positions: Vec<TilePos> = ground.positions().collect();
    for p in positions {
        let (x0, z0) = p.origin();
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            let (x, z) = ((x0 + (i % 128) as i32) as f32, (z0 + (i / 128) as i32) as f32);
            if massif_core::caves::noise::gradient2(77, x / 24.0, z / 24.0) > 0.12 {
                tile.cover.set(i, cover);
            }
        }
    }
}

/// A view: its name, what it looks at from the foot, yaw, pitch, distance and
/// lens (degrees).
type View = (&'static str, [f64; 3], f32, f32, f64, f32);
/// A map, where its shape stands, the views of it.
type Scene = (World, [i32; 3], Vec<View>);

fn arch() -> Scene {
    let mut world = desert(21, 10, 130.0);
    bushes(&mut world);
    let stone = Stone::red_sandstone(&mut world.registry);
    let mut shape = RockShape::arch(8, 92.0, 72.0, stone.beds);
    shape.streaks = Some(stone.streaks);
    shape.scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 15.0, boulders: 3.8, fallen: 0.7 });
    let at = put(&mut world, "arch", &shape, 0, 0);
    (world, at, vec![("front", [-10.0, 31.0, 0.0], 0.35, 0.03, 118.0, 50.0), ("under", [6.0, 36.0, 0.0], 2.55, 0.20, 74.0, 62.0)])
}

fn hoodoo() -> Scene {
    let mut world = desert(33, 10, 130.0);
    bushes(&mut world);
    let snow = world.registry.terrain_by_name("Snow").unwrap();
    let stone = Stone::badlands(&mut world.registry, 66.0);
    let mut shape = RockShape::hoodoo(4, 84.0, stone.beds.clone());
    shape.scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 13.0, boulders: 2.4, fallen: 0.45 });
    shape.covers.push(Cover { terrain: snow, from: 60.0, flat: 1.0 });
    let at = put(&mut world, "hoodoo", &shape, 0, 0);
    // Two lower ones beside it, as they come.
    for (seed, high, x, z) in [(11, 65.0, 46, -26), (15, 47.0, -36, -40)] {
        let mut low = RockShape::hoodoo(seed, high, stone.beds.clone());
        (low.scree, low.covers) = (shape.scree, shape.covers.clone());
        put(&mut world, "a lower one", &low, x, z);
    }
    (world, at, vec![("front", [4.0, 37.0, 0.0], 0.45, 0.06, 112.0, 50.0), ("back", [0.0, 42.0, 0.0], 3.05, -0.02, 104.0, 50.0)])
}

/// The other shapes, side by side: a cliff, a crater's ring, a chimney.
fn others() -> Scene {
    let mut world = desert(21, 10, 130.0);
    let stone = Stone::red_sandstone(&mut world.registry);
    let scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 14.0, boulders: 3.0, fallen: 0.5 });
    let line = [[-60.0, 0.0], [-25.0, -14.0], [15.0, 4.0], [55.0, -8.0]];
    let shapes = [("ribbon", RockShape::ribbon(3, &line, 48.0, 20.0, 9.0, stone.beds.clone()), -20, -70), ("ring", RockShape::ring(4, 40.0, 22.0, 15.0, stone.beds.clone()), 75, 20), ("chimney", RockShape::chimney(5, 62.0, 11.0, 110.0, stone.beds.clone()), -55, 0)];
    let mut at = [0; 3];
    for (name, mut shape, x, z) in shapes {
        shape.scree = scree;
        at = put(&mut world, name, &shape, x, z);
    }
    (world, at, vec![("all", [60.0, 14.0, -15.0], 0.3, -0.22, 170.0, 50.0)])
}

/// The same arch three times: its bare body, its beds and ledges, all its wear.
fn wear() -> Scene {
    let mut world = desert(21, 10, 60.0);
    let stone = Stone::red_sandstone(&mut world.registry);
    let mut at = [0; 3];
    for (step, x) in [(0, -92), (1, 0), (2, 92)] {
        let mut shape = RockShape::arch(8, 66.0, 54.0, stone.beds.clone());
        let whole = shape.detail;
        if step == 0 {
            shape.beds.beds.truncate(1);
            shape.detail = Detail { ledges: 0.0, seams: 0.0, broken: 0.0, cracks: 0.0, rough: 0.0, undercut: 0.0, ..whole };
        } else if step == 1 {
            shape.detail = Detail { broken: 0.0, cracks: 0.0, rough: 0.0, undercut: 0.0, ..whole };
        } else {
            shape.streaks = Some(stone.streaks);
            shape.scree = Some(Scree { terrain: stone.scree, height: 4.0, reach: 12.0, boulders: 3.0, fallen: 0.6 });
        }
        let put = put(&mut world, "wear", &shape, x, 0);
        if step == 1 {
            at = put;
        }
    }
    (world, at, vec![("steps", [0.0, 24.0, 0.0], 0.0, 0.10, 178.0, 50.0)])
}

/// One arch as it comes, then with its crown pulled up, then pulled aside.
fn pulled() -> Scene {
    let mut world = desert(21, 10, 60.0);
    let stone = Stone::red_sandstone(&mut world.registry);
    let mut at = [0; 3];
    for (step, x) in [(0, -92), (1, 0), (2, 92)] {
        let mut shape = RockShape::arch(8, 66.0, 48.0, stone.beds.clone());
        let body = &mut shape.parts[0];
        let crown = (0..body.handles.len()).max_by(|&a, &b| body.handles[a].at[1].total_cmp(&body.handles[b].at[1])).unwrap();
        match step {
            1 => body.pull(crown, [0.0, 34.0, 0.0], 46.0),
            2 => {
                body.pull(crown, [16.0, 4.0, 0.0], 44.0);
                body.swell(crown, 1.7, 26.0);
            }
            _ => {}
        }
        shape.streaks = Some(stone.streaks);
        shape.scree = Some(Scree { terrain: stone.scree, height: 4.0, reach: 12.0, boulders: 3.0, fallen: 0.6 });
        let put = put(&mut world, "pulled", &shape, x, 0);
        if step == 1 {
            at = put;
        }
    }
    (world, at, vec![("handles", [0.0, 32.0, 0.0], 0.0, 0.08, 178.0, 50.0)])
}

/// A field of hoodoos, each from a seed of its own.
fn valley() -> Scene {
    let mut world = desert(33, 12, 110.0);
    bushes(&mut world);
    let stone = Stone::badlands(&mut world.registry, 66.0);
    let mut at = [0; 3];
    for (i, (high, x, z)) in [(78.0, 0, 0), (58.0, 40, -22), (66.0, -44, -30), (44.0, -24, 26), (50.0, 74, -62), (72.0, 14, -80), (40.0, 58, 16), (54.0, -84, -72), (62.0, -34, -112), (46.0, 96, -10), (38.0, -78, 4)].into_iter().enumerate() {
        let mut shape = RockShape::hoodoo(4 + i as u64 * 7, high, stone.beds.clone());
        shape.scree = Some(Scree { terrain: stone.scree, height: 4.0, reach: 11.0, boulders: 2.2, fallen: 0.45 });
        let put = put(&mut world, "valley", &shape, x, z);
        if i == 0 {
            at = put;
        }
    }
    (world, at, vec![("wide", [0.0, 28.0, -30.0], 0.5, 0.10, 190.0, 50.0), ("low", [6.0, 36.0, -24.0], -0.95, 0.05, 135.0, 55.0)])
}

/// Three sizes of arch, each its own seed.
fn sizes() -> Scene {
    let mut world = desert(21, 12, 80.0);
    bushes(&mut world);
    let stone = Stone::red_sandstone(&mut world.registry);
    let mut at = [0; 3];
    for (seed, wide, high, x, z) in [(8, 130.0, 104.0, 0, 0), (3, 66.0, 50.0, -122, 18), (12, 36.0, 28.0, 104, 30)] {
        let mut shape = RockShape::arch(seed, wide, high, stone.beds.clone());
        shape.streaks = Some(stone.streaks);
        shape.scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 14.0, boulders: 3.4, fallen: 0.6 });
        let put = put(&mut world, "sizes", &shape, x, z);
        if x == 0 {
            at = put;
        }
    }
    (world, at, vec![("three", [-12.0, 40.0, 0.0], 0.12, 0.07, 235.0, 50.0)])
}

/// A cliff, and a chimney before it.
fn cliff() -> Scene {
    let mut world = desert(21, 10, 90.0);
    bushes(&mut world);
    let stone = Stone::red_sandstone(&mut world.registry);
    let scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 14.0, boulders: 3.0, fallen: 0.5 });
    let line = [[-95.0, 14.0], [-50.0, -12.0], [0.0, 6.0], [45.0, -14.0], [95.0, 4.0]];
    let mut wall = RockShape::ribbon(3, &line, 56.0, 24.0, 9.0, stone.beds.clone());
    let mut stack = RockShape::chimney(5, 62.0, 11.0, 110.0, stone.beds.clone());
    (wall.scree, stack.scree) = (scree, scree);
    let at = put(&mut world, "wall", &wall, 0, -40);
    put(&mut world, "stack", &stack, 52, 20);
    (world, at, vec![("wall", [0.0, 24.0, 14.0], -0.35, 0.08, 150.0, 55.0)])
}

/// How far eyes used to the dark open for a view under the land.
fn within_light(view: &str) -> f32 {
    match view {
        "in-chamber" => 45.0,
        "in-gallery" => 40.0,
        "in-second" => 12.0,
        _ => 7.0,
    }
}

/// A plateau of red sand over a cliff, with a cave: two mouths in the cliff,
/// a gallery, a chamber under a chimney, a branch into the dark. Its frame's
/// origin is the foot of the cliff.
fn plateau(grey: bool) -> (World, [i32; 3]) {
    let mut world = if grey {
        let mut w = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, seed: 21, relief: 60.0, level: Some(78.0), feature_size: 170.0, ..GenParams::default() });
        w.meta.cover_steep = true;
        w
    } else {
        desert(21, 8, 60.0)
    };
    let ground = world.dims[0].ground_mut();
    for p in ground.positions().collect::<Vec<TilePos>>() {
        let (x0, z0) = p.origin();
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            let (x, z) = ((x0 + (i % 128) as i32) as f32, (z0 + (i / 128) as i32) as f32);
            let edge = 7.0 * massif_core::caves::noise::gradient2(5, x / 47.0, 0.5) - 4.0;
            let up = ((edge - z) / 9.0).clamp(0.0, 1.0);
            tile.top.set(i, tile.top.get(i) + 45.0 * up * up * (3.0 - 2.0 * up) + if grey { 26.0 * ((-z - 60.0) / 130.0).clamp(0.0, 1.0) } else { 0.0 });
        }
    }
    if grey { meadow(&mut world) } else { bushes(&mut world) }
    let stone = if grey { Stone::grey_limestone(&mut world.registry) } else { Stone::red_sandstone(&mut world.registry) };
    let laid = stone.beds.laid_from([0, 78, 0], 3);
    let line = [[-210.0, -6.0], [-150.0, -16.0], [-95.0, -4.0], [-50.0, -20.0], [0.0, -11.0], [45.0, -21.0], [95.0, -8.0], [150.0, -18.0], [210.0, -8.0]];
    let mut wall = RockShape::ribbon(3, &line, 50.0, 26.0, 7.0, laid.clone());
    wall.streaks = Some(stone.streaks);
    wall.scree = Some(Scree { terrain: stone.scree, height: 5.0, reach: 14.0, boulders: 3.0, fallen: 0.5 });
    let at = put(&mut world, "wall", &wall, 0, 14);
    let mut c = CaveShape::new(6, 14.0, laid, stone.scree)
        .way_in(&[[0.0, 6.0, 12.0], [2.0, 6.5, -8.0], [-7.0, 7.0, -32.0], [3.0, 8.5, -54.0], [6.0, 9.5, -66.0]], 14.0, 13.0)
        .chamber([10.0, 13.0, -84.0], [33.0, 15.0, 24.0])
        .chimney([15.0, 22.0, -90.0], [17.0, 58.0, -80.0], 8.5)
        .way_in(&[[-62.0, 6.0, 10.0], [-58.0, 6.5, -10.0], [-46.0, 7.0, -36.0], [-30.0, 8.0, -62.0], [-12.0, 9.0, -78.0]], 10.0, 10.0)
        .gallery(&[[34.0, 9.0, -88.0], [54.0, 9.5, -102.0], [62.0, 11.0, -126.0], [48.0, 13.0, -150.0]], 10.0, 9.0);
    c.void.streaks = Some(stone.streaks);
    if grey {
        c.drips = Some(Drips { terrain: Stone::dripstone(&mut world.registry), share: 0.3, long: 9.0 });
    }
    let grey = |w: &World| (-40..30).flat_map(|x| (2..40).map(move |z| (x, z))).filter(|&(x, z)| top_terrain(w, x, z) == massif_core::TerrainId::ROCK).count();
    let bare = grey(&world);
    let mut history = History::new(4);
    history.begin("Cave", 0);
    let t = Instant::now();
    let took = cave::cut(&mut history.edit(&mut world, 0), &c, at);
    eprintln!("cave: {took:?}, {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
    eprintln!("plain rock on the land before the mouth: {bare} columns, {} with the cave", grey(&world));
    (world, at)
}

fn top_terrain(w: &World, x: i32, z: i32) -> massif_core::TerrainId {
    let stack = massif_core::compose::TileStack::new(&w.dims[0], TilePos::containing(x, z), false).unwrap();
    stack.surface(massif_core::coords::local_index(x, z), &mut Vec::new()).unwrap().1
}

fn cavern_views() -> Vec<View> {
    vec![
        ("above", [16.0, 52.0, -84.0], 0.5, -0.55, 62.0, 50.0),
        ("mouth", [-22.0, 18.0, -4.0], 0.45, -0.04, 92.0, 55.0),
        ("near", [0.0, 9.0, -2.0], -0.35, -0.02, 34.0, 60.0),
        ("in-chamber", [16.0, 14.0, -92.0], 1.0, 0.03, 34.0, 82.0),
        ("in-back", [6.0, 11.0, -84.0], -2.45, -0.02, 24.0, 82.0),
        ("in-gallery", [-4.0, 8.0, -28.0], -2.80, 0.02, 20.0, 80.0),
        ("in-way", [-5.0, 7.5, -30.0], -0.175, 0.0, 34.5, 75.0),
        ("in-second", [-60.0, 8.0, 4.0], -2.84, 0.0, 33.5, 75.0),
    ]
}

/// The cave from outside, and from within (views named `in-` go under the
/// land, in the light the cave gets).
fn cavern() -> Scene {
    let (world, at) = plateau(false);
    (world, at, cavern_views())
}

/// The same cave in grey limestone, under green hills.
fn limestone() -> Scene {
    let (world, at) = plateau(true);
    let mut views = cavern_views();
    views.retain(|v| !matches!(v.0, "in-gallery" | "in-back" | "above"));
    (world, at, views)
}

/// Grass and flowers on the land.
fn meadow(world: &mut World) {
    let named = |w: &World, n: &str| w.registry.cover_by_name(n);
    let (Some(grass), Some(flowers), Some(tall)) = (named(world, "Grass"), named(world, "Flowers"), named(world, "Tall grass")) else { return };
    let ground = world.dims[0].ground_mut();
    for p in ground.positions().collect::<Vec<TilePos>>() {
        let (x0, z0) = p.origin();
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            let (x, z) = ((x0 + (i % 128) as i32) as f32, (z0 + (i / 128) as i32) as f32);
            let n = massif_core::caves::noise::gradient2(78, x / 21.0, z / 21.0);
            tile.cover.set(i, if n > 0.3 { flowers } else if n < -0.3 { tall } else { grass });
        }
    }
}

/// The same cut open along its first gallery, from the side.
fn section() -> Scene {
    let (mut world, at) = plateau(false);
    // (What the cut opens shows as it is, not as a steep slope.)
    world.meta.cover_steep = false;
    let (plane, deep) = (at[0] + 3, at[1] - 9);
    let mut history = History::new(4);
    history.begin("Section", 0);
    {
        let mut edit = history.edit(&mut world, 0);
        let chunks: Vec<_> = edit.dim().voxels.iter().map(|c| c.0).filter(|p| p.x * 16 + 15 >= plane).collect();
        edit.par_voxels(&chunks, |p, c| {
            let (x0, y0, _) = p.origin();
            for y in 0..16 {
                for x in 0..16 {
                    for z in 0..16 {
                        if x0 + x >= plane && y0 + y >= deep {
                            c.set(x, y, z, 0);
                        }
                    }
                }
            }
        });
    }
    let ground = world.dims[0].ground_mut();
    for p in ground.positions().collect::<Vec<TilePos>>() {
        let tile = ground.tile_mut(p).unwrap();
        for i in 0..TILE_AREA {
            if p.origin().0 + (i % 128) as i32 >= plane {
                tile.top.set(i, tile.top.get(i).min(deep as f32));
                tile.cover.set(i, 0);
            }
        }
    }
    (world, at, vec![("side", [3.0, 22.0, -46.0], -1.45, -0.10, 98.0, 55.0)])
}

#[test]
fn an_arch_and_a_hoodoo_on_a_map() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let Some(Ok(cat)) = massif_assets::load_newest() else {
        eprintln!("Minecraft is not installed here: skipping");
        return;
    };
    let cat = Arc::new(cat);
    std::fs::create_dir_all(&dir).unwrap();
    let env = |k: &str, or: u32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (samples, width) = (env("MASSIF_ROCK_SAMPLES", 64), env("MASSIF_ROCK_WIDTH", 1280));
    let only = std::env::var("MASSIF_ROCK_ONLY").ok();
    let target = map_source::target_for(Some(cat.version.as_str()));
    let materials = Arc::new(Materials::new(Some(cat), device.limits().max_texture_array_layers as usize));
    for (name, scene) in [("arch", arch as fn() -> _), ("hoodoo", hoodoo), ("others", others), ("wear", wear), ("pulled", pulled), ("valley", valley), ("sizes", sizes), ("cliff", cliff), ("cave", cavern), ("section", section), ("grey", limestone)] {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let (world, at, views) = scene();
        let sea = world.meta.sea_level as f64;
        let extent = Extent::of_map(&world, 0, &target).unwrap();
        let tiles = map_source::tiles_by_distance(&world, 0, at[0] as f64, at[2] as f64);
        let mut builder = MapBuilder::start(world, 0, target.clone(), materials.clone(), tiles);
        let built = builder.wait_all();
        assert!(builder.error().is_none(), "{:?}", builder.error());
        let mut r = Renderer::new(&device, &queue, extent);
        r.sea_level = sea;
        r.sync_materials(&materials);
        for b in built {
            assert!(r.put(b.chunks));
        }
        r.flush();
        r.resize(width, width * 9 / 16);
        let mut light = Light { haze: 1.6, exposure: 1.5, cloud_cover: 0.3, cloud_height: sea as f32 + 1100.0, ..Light::default() };
        light.set_time(env("MASSIF_ROCK_HOUR", 156) as f32 / 10.0, 172.0, 38.0, 0.0);
        for (view, look, yaw, pitch, distance, fov) in views {
            let to = [0, 1, 2].map(|k| at[k] as f64 + look[k]);
            let mut camera = Camera::orbit(to, yaw, pitch, distance, f32::to_radians(fov));
            // Never in the ground.
            let floor = r.surface(camera.eye[0], camera.eye[2]).unwrap_or(sea) + 6.0;
            let within = view.starts_with("in-");
            if !within {
                camera.eye[1] = camera.eye[1].max(floor);
            }
            let light = Light { exposure: light.exposure * if within && name == "grey" { 0.75 * within_light(view) } else if within { env("MASSIF_ROCK_WITHIN", 100) as f32 / 100.0 * within_light(view) } else { 1.0 }, ..light };
            r.restart();
            while r.samples < samples {
                let cmd = r.render(&camera, &light, false).unwrap();
                queue.submit([cmd]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            let (w, h, mut rgba) = r.read_image().unwrap();
            if oidn::available() {
                let mut s = r.read_samples().unwrap();
                oidn::denoise(&mut s.color, Some(&s.albedo), Some(&s.normal), s.width as usize, s.height as usize).unwrap();
                rgba = s.tone.map(&s.color);
            }
            image::save_buffer(dir.join(format!("rock-{name}-{view}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
}
