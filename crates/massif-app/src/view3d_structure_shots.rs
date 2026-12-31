//! The blocks of structures in the 3D view, up close: a village of
//! Massif's example pack (Bourg) built on gentle hills, seen in True
//! Colour with the game's textures, its roofs of stairs, its walls of
//! planks and logs, its lanes of path and gravel. Renders with
//! MASSIF_SNAPSHOT_DIR (MASSIF_SNAPSHOT_PPP=2 for a Retina screen), needs
//! the game's jar.

use super::tests::harness_with;
use super::*;
use egui::PointerButton;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};

fn ppp() -> f32 {
    std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0)
}

fn click(h: &mut Harness<'_, MassifApp>, x: f64, z: f64) {
    let p = h.state().maps.values().next().expect("a map").screen_of(x, z);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    super::tests::click_on(h, p, PointerButton::Primary);
    h.run_steps(2);
}

fn settle(h: &mut Harness<'_, MassifApp>, secs: u64) {
    let started = std::time::Instant::now();
    loop {
        h.step();
        let busy = !h.state().jobs.is_empty() || h.state().tools.village.rt.is_busy();
        if !busy || started.elapsed().as_secs() > secs {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
}

/// Every 3D view of the app looking at `(x, z)` from `yaw`, `pitch` and
/// `distance`, its tiles built, rendered as `name`.
fn shot(h: &mut Harness<'_, MassifApp>, dir: &std::path::Path, name: &str, at: (f64, f64), yaw: f32, pitch: f32, distance: f32) {
    shot_over(h, dir, name, at, 0.0, yaw, pitch, distance);
}

/// [`shot`], looking at a point `lift` blocks over the ground.
#[allow(clippy::too_many_arguments)]
pub(super) fn shot_over(h: &mut Harness<'_, MassifApp>, dir: &std::path::Path, name: &str, at: (f64, f64), lift: f64, yaw: f32, pitch: f32, distance: f32) {
    {
        let app = h.state_mut();
        let doc = &app.doc;
        for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
            v.go_to(doc, at.0, at.1, false);
            v.camera.target[1] += lift;
            v.camera.yaw = yaw;
            v.camera.pitch = pitch;
            v.camera.distance = distance;
        }
    }
    let busy = |app: &MassifApp| [&app.view3d].into_iter().chain(&app.extra3d).any(|v| v.pending() > 0 || v.building());
    let mut waited = 0;
    while (waited < 60 || busy(h.state())) && waited < 6000 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
        waited += 1;
    }
    h.run_steps(6);
    let ppp = h.ctx.pixels_per_point();
    h.render().unwrap().save(dir.join(format!("{name}-{ppp}x.png"))).unwrap();
}

/// A house of the shapes a village's houses are made of, west of the
/// village, on the ground at `(x0, z0)`: walls of planks and logs on a
/// cobblestone floor, a gable roof of stairs running east–west with
/// upside-down stairs under its eaves and slabs along its ridge, windows of
/// panes with open trapdoors for shutters, a door, a wall torch, a fence
/// with a gate and a lantern, a low stone wall and a path to the door.
pub(super) fn shapes_house(dim: &massif_core::Dimension, x0: i32, z0: i32) -> massif_core::structures::Structure {
    let ground = |x: i32, z: i32| dim.ground().view(TilePos::containing(x, z)).map_or(64, |v| v.top.get(massif_core::coords::local_index(x, z)).floor() as i32);
    let mut blocks: std::collections::BTreeMap<(i32, i32, i32), &str> = std::collections::BTreeMap::new();
    let (w, d) = (9, 7);
    let base = (x0 - 2..x0 + w + 4).flat_map(|x| (z0 - 2..z0 + d + 6).map(move |z| (x, z))).map(|(x, z)| ground(x, z)).max().unwrap_or(64);
    let mut put = |x: i32, y: i32, z: i32, s: &'static str| {
        blocks.insert((x0 + x, y, z0 + z), s);
    };
    // The ground under it and around, raised to its floor.
    for x in -2..w + 4 {
        for z in -2..d + 6 {
            let g = ground(x0 + x, z0 + z);
            for y in g..base {
                put(x, y, z, if y + 1 == base && !(0..w).contains(&x) || y + 1 == base && !(0..d).contains(&z) { "minecraft:grass_block[snowy=false]" } else { "minecraft:dirt" });
            }
        }
    }
    for x in 0..w {
        for z in 0..d {
            put(x, base, z, "minecraft:cobblestone");
            let edge_x = x == 0 || x == w - 1;
            let edge_z = z == 0 || z == d - 1;
            if !(edge_x || edge_z) {
                continue;
            }
            for y in base + 1..base + 5 {
                put(x, y, z, if edge_x && edge_z { "minecraft:oak_log[axis=y]" } else { "minecraft:oak_planks" });
            }
        }
    }
    // Windows on the long walls, shutters open beside them on the south.
    for x in [2, 6] {
        for z in [0, d - 1] {
            put(x, base + 2, z, "minecraft:glass_pane[east=true,north=false,south=false,west=true,waterlogged=false]");
            put(x, base + 3, z, "minecraft:glass_pane[east=true,north=false,south=false,west=true,waterlogged=false]");
        }
        put(x - 1, base + 2, d, "minecraft:spruce_trapdoor[facing=south,half=bottom,open=true,powered=false,waterlogged=false]");
        put(x + 1, base + 2, d, "minecraft:spruce_trapdoor[facing=south,half=bottom,open=true,powered=false,waterlogged=false]");
    }
    put(4, base + 1, d - 1, "minecraft:oak_door[facing=south,half=lower,hinge=left,open=false,powered=false]");
    put(4, base + 2, d - 1, "minecraft:oak_door[facing=south,half=upper,hinge=left,open=false,powered=false]");
    put(3, base + 3, d, "minecraft:wall_torch[facing=south]");
    // The roof: rows of stairs rising to the ridge from both sides, an
    // eave over the walls, the gables filled with planks.
    for k in 0..4 {
        let y = base + 5 + k;
        for x in -1..w + 1 {
            put(x, y, d - k, "minecraft:spruce_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]");
            put(x, y, k - 1, "minecraft:spruce_stairs[facing=south,half=bottom,shape=straight,waterlogged=false]");
        }
        for z in k..d - k {
            put(0, y, z, "minecraft:oak_planks");
            put(w - 1, y, z, "minecraft:oak_planks");
        }
    }
    for x in -1..w + 1 {
        put(x, base + 8, 3, "minecraft:spruce_slab[type=bottom,waterlogged=false]");
        put(x, base + 4, d, "minecraft:spruce_stairs[facing=north,half=top,shape=straight,waterlogged=false]");
        put(x, base + 4, -1, "minecraft:spruce_stairs[facing=south,half=top,shape=straight,waterlogged=false]");
    }
    // A fence round the front garden, its gate on the path, a lantern.
    for x in -1..w + 1 {
        let gate = x == 4;
        let ends = x == -1 || x == w;
        let s = if gate { "minecraft:oak_fence_gate[facing=south,in_wall=false,open=false,powered=false]" } else if x == -1 { "minecraft:oak_fence[east=true,north=true,south=false,west=false,waterlogged=false]" } else if x == w { "minecraft:oak_fence[east=false,north=true,south=false,west=true,waterlogged=false]" } else { "minecraft:oak_fence[east=true,north=false,south=false,west=true,waterlogged=false]" };
        put(x, base + 1, d + 3, s);
        if ends {
            for z in d..d + 3 {
                put(x, base + 1, z, "minecraft:oak_fence[east=false,north=true,south=true,west=false,waterlogged=false]");
            }
        }
    }
    put(-1, base + 2, d + 3, "minecraft:lantern[hanging=false,waterlogged=false]");
    for z in d..d + 6 {
        put(4, base - 1, z, "minecraft:dirt_path");
    }
    for x in w + 1..w + 4 {
        put(x, base + 1, 2, if x == w + 3 { "minecraft:cobblestone_wall[east=none,north=none,south=none,up=true,waterlogged=false,west=low]" } else { "minecraft:cobblestone_wall[east=low,north=none,south=none,up=false,waterlogged=false,west=low]" });
    }
    put(w + 1, base + 2, 2, "minecraft:cobblestone_slab[type=bottom,waterlogged=false]");
    // A market stall: four fence posts under a roof of white and red wool.
    for (x, z) in [(w + 2, d + 1), (w + 5, d + 1), (w + 2, d + 3), (w + 5, d + 3)] {
        for y in base + 1..base + 3 {
            put(x, y, z, "minecraft:oak_fence[east=false,north=false,south=false,west=false,waterlogged=false]");
        }
    }
    for x in w + 2..w + 6 {
        for z in d + 1..d + 4 {
            put(x, base + 3, z, if (x + z) % 2 == 0 { "minecraft:white_wool" } else { "minecraft:red_wool" });
        }
        put(x, base + 1, d + 1, "minecraft:oak_slab[type=top,waterlogged=false]");
    }
    structure_of(&blocks)
}

/// A structure of `blocks`, each one's state by its place.
fn structure_of(blocks: &std::collections::BTreeMap<(i32, i32, i32), &str>) -> massif_core::structures::Structure {
    use massif_core::structures::{Section, Structure};
    let mut palette: Vec<String> = Vec::new();
    let mut sections: std::collections::BTreeMap<[i32; 3], Vec<(u16, u16)>> = std::collections::BTreeMap::new();
    for (&(x, y, z), &state) in blocks {
        let k = palette.iter().position(|p| p == state).unwrap_or_else(|| {
            palette.push(state.to_owned());
            palette.len() - 1
        });
        sections.entry([x.div_euclid(16), y.div_euclid(16), z.div_euclid(16)]).or_default().push((Section::index(x, y, z), k as u16));
    }
    let mut st = Structure {
        id: 9000,
        name: "Shapes house".into(),
        kind: "test".into(),
        seed: 0,
        palette,
        sections: sections
            .into_iter()
            .map(|(pos, mut blocks)| {
                blocks.sort();
                Section { pos, blocks }
            })
            .collect(),
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
        min: [0; 3],
        max: [0; 3],
        waterlog: false,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: massif_core::structures::StructureSource::User,
        recipe: None,
        ground: Vec::new(),
        owner: None,
        wild: Vec::new(),
        way: Vec::new(), link: None, wet: Vec::new(), laid: None,
    };
    st.finish();
    st
}

#[test]
fn a_village_up_close_in_true_colour() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("view3d-structures")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let packs = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: the tests of this run that set it set it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &packs) };
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let mut world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, ..GenParams::default() });
        // Grass, flowers, ferns and tall grass in patches round the village.
        let cover = |name: &str| world.registry.covers.iter().position(|c| c.name == name).map_or(0, |k| k as u16 + 1);
        let kinds = [cover("Grass"), cover("Flowers"), cover("Ferns"), cover("Tall grass")];
        let grounds = ["Moss", "Podzol", "Coarse Dirt"].map(|n| world.registry.terrain_by_name(n).expect("a terrain").0);
        let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..(128 * 128) as usize {
                let (x, z) = (pos.x * 128 + (i % 128) as i32, pos.z * 128 + (i / 128) as i32);
                if (60..340).contains(&x) && (150..350).contains(&z) {
                    tile.cover.set(i, kinds[((x.div_euclid(12) * 7 + z.div_euclid(12) * 13).rem_euclid(4)) as usize]);
                }
                // Squares of moss, podzol and coarse dirt at the forest's edge.
                if (60..110).contains(&x) && (150..230).contains(&z) && (x.div_euclid(3) * 5 + z.div_euclid(3) * 3).rem_euclid(4) == 0 {
                    tile.terrain.set(i, grounds[((x.div_euclid(3) + z.div_euclid(3)).rem_euclid(3)) as usize]);
                }
            }
        }
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Structure);
    }
    h.run_steps(5);
    for _ in 0..2 {
        let m = h.state_mut().maps.values_mut().next().unwrap();
        m.zoom = 1.6;
        m.center = [230.0, 250.0];
        h.run_steps(2);
    }
    // A new village of the example pack, with the Villages tool.
    // (Built when asked for.)
    h.state_mut().tools.settle.live = false;
    crate::settlements_ui::start_village(&mut h.state_mut().tools, crate::settlements_ui::EXAMPLE_PACK);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, 230.0, 250.0);
    h.run_steps(2);
    h.get_by_label_contains("Build the village").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Build the village").click();
    h.run_steps(2);
    settle(&mut h, 120);
    // The house of every shape, beside the village.
    {
        let app = h.state_mut();
        let house = shapes_house(&app.doc.world.dims[0], 112, 236);
        app.doc.world.dims[0].structures.push(std::sync::Arc::new(house));
        app.view3d.invalidate_all();
        for v in &mut app.extra3d {
            v.invalidate_all();
        }
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).invalidate_all();
        }
    }
    let ctx = h.ctx.clone();
    h.state_mut().blocks.load(&ctx, None, Vec::new());
    let started = std::time::Instant::now();
    while h.state().blocks.catalogue.is_none() {
        assert!(started.elapsed().as_secs() < 90, "the blocks did not load: {:?}", h.state().blocks.error);
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    {
        let app = h.state_mut();
        let id = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
        let mode = crate::map_render::MapMode::TrueColour;
        app.view3d.mode = mode;
        for v in &mut app.extra3d {
            v.mode = mode;
        }
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
    }
    h.run_steps(3);
    if std::env::var_os("MASSIF_PERF").is_some() {
        let world = &h.state().doc.world;
        let tiles: Vec<TilePos> = (0..3).flat_map(|z| (0..3).map(move |x| TilePos::new(x, z + 1))).collect();
        let blocks: usize = world.dims[0].structures.iter().map(|s| s.block_count()).sum();
        let (wall, cpu) = time_builds(world, &tiles);
        eprintln!("village ({blocks} blocks of structures), {} tiles: best {wall:.2} ms a tile, {cpu:.2} ms of CPU a tile", tiles.len());
    }
    shot(&mut h, &dir, "village-true-colour-square", (230.0, 250.0), 0.65, 0.32, 48.0);
    shot(&mut h, &dir, "village-true-colour-roofs", (230.0, 250.0), 2.4, 0.55, 70.0);
    shot(&mut h, &dir, "village-true-colour-low", (215.0, 262.0), 4.0, 0.12, 26.0);
    shot(&mut h, &dir, "market-stall", (126.0, 248.0), 0.9, 0.25, 22.0);
    shot_over(&mut h, &dir, "lantern-close", (111.0, 246.0), 3.0, 0.6, 0.35, 8.0);
    shot(&mut h, &dir, "forest-edge-ground", (90.0, 200.0), 0.4, 0.45, 45.0);
    shot(&mut h, &dir, "shapes-house-front", (116.5, 246.0), 0.15, 0.22, 24.0);
    shot(&mut h, &dir, "shapes-house-gable", (116.5, 240.0), 1.25, 0.3, 26.0);
    shot_over(&mut h, &dir, "plants-close", (128.5, 262.5), 0.5, 0.9, 0.45, 7.0);
    shot(&mut h, &dir, "village-lanes", (205.5, 262.5), 0.9, 0.38, 22.0);
    shot_over(&mut h, &dir, "shapes-house-eaves", (113.0, 244.5), 5.0, 0.6, -0.05, 11.0);
    shot_over(&mut h, &dir, "shapes-house-roof-end", (111.0, 240.0), 7.0, 1.45, 0.05, 9.0);
}

/// The CPU time of this process, in seconds.
fn cpu_time() -> f64 {
    crate::devtools::cpu_time().map_or(0.0, |t| t.as_secs_f64())
}

/// Builds `tiles` of `world` in True Colour five times: the best wall
/// and CPU times, in ms a tile.
pub(crate) fn time_builds(world: &massif_core::World, tiles: &[TilePos]) -> (f64, f64) {
    let style = crate::view3d::Style { mode: crate::map_render::MapMode::TrueColour, water: true, lava: false, notes: None, caves: massif_core::compose::Caves::Openings, xray: false, objects: true, density: false };
    let dim = &world.dims[0];
    let (mut wall, mut cpu) = (f64::MAX, f64::MAX);
    for _ in 0..5 {
        let (t, c) = (std::time::Instant::now(), cpu_time());
        let faces: usize = tiles.iter().map(|&t| crate::view3d::build_tile(dim, &world.registry, world.meta.sea_level as f32, world.meta.seed, t, style).faces.solid.len()).sum();
        std::hint::black_box(faces);
        wall = wall.min(t.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64);
        cpu = cpu.min((cpu_time() - c) * 1000.0 / tiles.len() as f64);
    }
    (wall, cpu)
}

/// The tiles of a 2,048-block map of hills built (MASSIF_PERF), or 512
/// spread over a real map (MASSIF_MOVE_WORLD, a .massif): what structures'
/// blocks cost a map without any, the faces and the memory they take.
#[test]
fn building_a_large_maps_tiles() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let world = match std::env::var_os("MASSIF_MOVE_WORLD") {
        Some(path) => massif_format::load(std::path::Path::new(&path)).unwrap(),
        None => generate(&GenParams { tiles_x: 16, tiles_z: 16, landform: Landform::Hills, seed: 5, ..GenParams::default() }),
    };
    let mut tiles: Vec<TilePos> = world.dims[0].ground().positions().collect();
    tiles.sort_by_key(|t| (t.z, t.x));
    let tiles: Vec<TilePos> = tiles.iter().step_by(tiles.len().div_ceil(512)).copied().collect();
    let (wall, cpu) = time_builds(&world, &tiles);
    let style = crate::view3d::Style { mode: crate::map_render::MapMode::TrueColour, water: true, lava: false, notes: None, caves: massif_core::compose::Caves::Openings, xray: false, objects: true, density: false };
    let (mut faces, mut bytes) = (0, 0);
    for &t in &tiles {
        let b = crate::view3d::build_tile(&world.dims[0], &world.registry, world.meta.sea_level as f32, world.meta.seed, t, style);
        faces += b.faces.solid.len();
        bytes += b.faces.solid.len() * size_of::<crate::view3d::Face>() + b.pairs.len() * size_of::<crate::view3d::Skin>();
    }
    eprintln!("{faces} solid faces, {:.2} MB with the tiles' colours", bytes as f64 / 1e6);
    eprintln!("large map, {} tiles: best {wall:.2} ms a tile, {cpu:.2} ms of CPU a tile", tiles.len());
}



/// A house of every shape on flat land under grass, built as the 3D view
/// builds its tiles: its stairs, slabs, fences and panes are faces of
/// parts of blocks, the grass stands as plants around it, none under it.
#[test]
fn structure_shapes_and_plants_are_meshed() {
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, ..GenParams::default() });
    let grass = world.registry.covers.iter().position(|c| c.name == "Tall grass").unwrap() as u16 + 1;
    let pos = world.dims[0].ground().positions().next().unwrap();
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..128 * 128 {
        tile.cover.set(i, grass);
    }
    let (x0, z0) = (pos.x * 128 + 40, pos.z * 128 + 40);
    let house = shapes_house(&world.dims[0], x0, z0);
    world.dims[0].structures.push(std::sync::Arc::new(house));
    let style = crate::view3d::Style { mode: crate::map_render::MapMode::TrueColour, water: true, lava: false, notes: None, caves: massif_core::compose::Caves::Openings, xray: false, objects: true, density: false };
    let b = crate::view3d::build_tile(&world.dims[0], &world.registry, world.meta.sea_level as f32, world.meta.seed, pos, style);
    let parts = b.faces.solid.iter().filter(|f| f.dir & crate::view3d::GROWN == crate::view3d::FINE).count();
    assert!(parts > 500, "{parts} faces of parts of blocks");
    assert!(b.faces.plants.len() > 3000, "{} plants", b.faces.plants.len());
    assert!(b.faces.plants.iter().all(|f| f.dir == crate::view3d::CROSS));
    let under = b.faces.plants.iter().filter(|f| {
        let (x, z) = (pos.x * 128 + f.x as i32, pos.z * 128 + f.z as i32);
        (x0..x0 + 9).contains(&x) && (z0..z0 + 7).contains(&z)
    });
    assert_eq!(under.count(), 0, "no plant on the house's floor");
}

/// A structure's crop, where the blocks' models are read: its model near the
/// eyes, a crossed plant from afar as the covers' are, never a whole block;
/// a flower, the game's plain cross, needs no model. Both give the ground
/// under them some of their colour.
#[test]
fn a_structures_crop_is_its_model_near_and_a_plant_from_afar() {
    let png = |c: [u8; 3]| {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(16, 16, image::Rgba([c[0], c[1], c[2], 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let (green, gold, red) = ([60, 140, 40], [200, 170, 60], [210, 40, 40]);
    // A game of these two plants, their models made as its own are.
    let crop = br##"{"elements":[
        {"from":[4,-1,0],"to":[4,15,16],"faces":{"west":{"uv":[0,0,16,16],"texture":"#crop"},"east":{"uv":[0,0,16,16],"texture":"#crop"}}},
        {"from":[12,-1,0],"to":[12,15,16],"faces":{"west":{"uv":[0,0,16,16],"texture":"#crop"},"east":{"uv":[0,0,16,16],"texture":"#crop"}}},
        {"from":[0,-1,4],"to":[16,15,4],"faces":{"north":{"uv":[0,0,16,16],"texture":"#crop"},"south":{"uv":[0,0,16,16],"texture":"#crop"}}},
        {"from":[0,-1,12],"to":[16,15,12],"faces":{"north":{"uv":[0,0,16,16],"texture":"#crop"},"south":{"uv":[0,0,16,16],"texture":"#crop"}}}]}"##;
    let cross = br##"{"elements":[
        {"from":[0.8,0,8],"to":[15.2,16,8],"rotation":{"origin":[8,8,8],"axis":"y","angle":45,"rescale":true},"faces":{"north":{"uv":[0,0,16,16],"texture":"#cross"},"south":{"uv":[0,0,16,16],"texture":"#cross"}}},
        {"from":[8,0,0.8],"to":[8,16,15.2],"rotation":{"origin":[8,8,8],"axis":"y","angle":45,"rescale":true},"faces":{"west":{"uv":[0,0,16,16],"texture":"#cross"},"east":{"uv":[0,0,16,16],"texture":"#cross"}}}]}"##;
    let mut jar = massif_core::zip::Writer::default();
    for (name, data) in [
        ("blockstates/wheat.json", br#"{"variants":{"age=0":{"model":"minecraft:block/wheat_stage0"},"age=7":{"model":"minecraft:block/wheat_stage7"}}}"#.to_vec()),
        ("blockstates/poppy.json", br#"{"variants":{"":{"model":"minecraft:block/poppy"}}}"#.to_vec()),
        ("models/block/crop.json", crop.to_vec()),
        ("models/block/cross.json", cross.to_vec()),
        ("models/block/wheat_stage0.json", br#"{"parent":"minecraft:block/crop","textures":{"crop":"minecraft:block/wheat_stage0"}}"#.to_vec()),
        ("models/block/wheat_stage7.json", br#"{"parent":"minecraft:block/crop","textures":{"crop":"minecraft:block/wheat_stage7"}}"#.to_vec()),
        ("models/block/poppy.json", br#"{"parent":"minecraft:block/cross","textures":{"cross":"minecraft:block/poppy"}}"#.to_vec()),
        ("textures/block/wheat_stage0.png", png(green)),
        ("textures/block/wheat_stage7.png", png(gold)),
        ("textures/block/poppy.png", png(red)),
    ] {
        jar.add(&format!("assets/minecraft/{name}"), &data);
    }
    let dir = std::env::temp_dir().join(format!("massif-crop-models-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("game.jar");
    std::fs::write(&path, jar.finish()).unwrap();
    let cat = std::sync::Arc::new(massif_assets::load(&path, "1.21").unwrap());

    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, ..GenParams::default() });
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (x, z) = (pos.x * 128 + 40, pos.z * 128 + 40);
    let top = massif_core::compose::block_top(world.dims[0].ground().view(pos).unwrap().top.get(massif_core::coords::local_index(x, z)));
    let field = structure_of(&[((x, top - 1, z), "minecraft:dirt"), ((x, top, z), "minecraft:wheat[age=7]"), ((x + 2, top - 1, z), "minecraft:dirt"), ((x + 2, top, z), "minecraft:poppy")].into());
    world.dims[0].structures.push(std::sync::Arc::new(field));
    let style = crate::view3d::Style { mode: crate::map_render::MapMode::Terrain, water: true, lava: false, notes: None, caves: massif_core::compose::Caves::Openings, xray: false, objects: true, density: false };
    // (Another test's frames note the blocks that it reads: built again then.)
    let faces = loop {
        crate::true_color::note_catalogue(Some(&cat));
        crate::view3d_models::read(&cat, None);
        let noted = crate::true_color::noted();
        let b = crate::view3d::build_tile(&world.dims[0], &world.registry, world.meta.sea_level as f32, world.meta.seed, pos, style);
        if crate::true_color::noted() == noted && crate::view3d_models::current().is_some() {
            break b.faces;
        }
    };
    crate::true_color::note_catalogue(None);
    std::fs::remove_dir_all(&dir).unwrap();

    let at = |f: &crate::view3d::Face, dx: u8| (f.x, f.y as i32, f.z) == (40 + dx, top, 40);
    assert!(matches!(&faces.models[..], [f] if at(f, 0) && f.len == 4), "the wheat's four planes: {:?}", faces.models);
    assert!(matches!(&faces.modelled_plants[..], [f] if at(f, 0) && f.dir == crate::view3d::CROSS && f.color[..3] == gold), "the wheat from afar, ripe: {:?}", faces.modelled_plants);
    assert!(faces.cubes.is_empty(), "no whole block: {:?}", faces.cubes);
    assert!(faces.plants.iter().any(|f| at(f, 2)) && !faces.plants.iter().any(|f| at(f, 0)), "the poppy crossed, the wheat once only");
    let ground = |dx: u8| faces.solid.iter().find(|f| f.dir == crate::view3d::UP && at(f, dx)).expect("the dirt's top").color;
    assert_ne!(ground(0), ground(2), "each plant's colour on its ground");
}

/// The view shows a cover's plants where the export keeps them: on a
/// village's lawn and the earth it leaves wild, not on its street nor
/// under its roof; and a path under a solid block as dirt.
#[test]
fn wild_plants_and_paths_show_as_exported() {
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, ..GenParams::default() });
    let pos = world.dims[0].ground().positions().next().unwrap();
    let grass = world.registry.add_cover(massif_core::registry::CoverDef::new("Thick grass", [0; 3], &[("minecraft:short_grass", 1)], 1.0));
    let terrain = world.registry.terrain_by_name("Grass").unwrap();
    {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            tile.top.set(i, 70.0);
            tile.fluid.set(i, massif_core::NO_FLUID);
            tile.terrain.set(i, terrain.0);
            tile.cover.set(i, grass);
            tile.objects.set(i, 0);
        }
    }
    let (x, z) = (pos.x * 128 + 40, pos.z * 128 + 40);
    let trapdoor = "minecraft:spruce_trapdoor[facing=north,half=bottom,open=false,powered=false,waterlogged=false]";
    let mut village = structure_of(
        &[
            ((x, 69, z), "minecraft:coarse_dirt"),
            ((x + 1, 69, z), "minecraft:grass_block[snowy=false]"),
            ((x + 2, 69, z), "minecraft:coarse_dirt"),
            ((x + 3, 74, z), "minecraft:oak_planks"),
            ((x + 5, 69, z), "minecraft:dirt_path"),
            ((x + 5, 70, z), trapdoor),
            ((x + 7, 69, z), "minecraft:dirt_path"),
        ]
        .into(),
    );
    village.wild = vec![[x + 2, z, 1]];
    world.dims[0].structures.push(std::sync::Arc::new(village));
    let style = crate::view3d::Style { mode: crate::map_render::MapMode::Terrain, water: true, lava: false, notes: None, caves: massif_core::compose::Caves::Openings, xray: false, objects: true, density: false };
    let faces = crate::view3d::build_tile(&world.dims[0], &world.registry, world.meta.sea_level as f32, world.meta.seed, pos, style).faces;
    let plant = |dx: u8| faces.plants.iter().any(|f| (f.x, f.y, f.z) == (40 + dx, 70, 40));
    assert_eq!([0, 1, 2, 3, 4, 5, 7].map(plant), [false, true, true, false, true, false, false], "{:?}", faces.plants.len());
    // The dirt is a whole block; the path, a little lower, is not.
    let whole = |dx: u8| faces.solid.iter().chain(&faces.cubes).any(|f| f.dir == crate::view3d::UP && f.y == 70 && f.z == 40 && (f.x..f.x + f.len).contains(&(40 + dx)));
    assert!(whole(5) && !whole(7), "{} {}", whole(5), whole(7));
}

/// Waits for the game's blocks to be read (again).
pub(super) fn load_blocks(h: &mut Harness<'_, MassifApp>, pack: Option<PathBuf>) {
    let ctx = h.ctx.clone();
    h.state_mut().blocks.texture_pack = pack;
    h.state_mut().blocks.load(&ctx, None, Vec::new());
    let started = std::time::Instant::now();
    while h.state().blocks.is_loading() || h.state().blocks.catalogue.is_none() {
        assert!(started.elapsed().as_secs() < 180, "the blocks did not load: {:?}", h.state().blocks.error);
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(5);
}

/// The house of every shape among grass and flowers, with the game's own
/// textures then with a resource pack's (MASSIF_TEXTURE_PACK; `synthetic`
/// for the game's at 64 × 64): in True Colour in the 3D view, then in the
/// Render. Renders with MASSIF_SNAPSHOT_DIR, as pack-<16x|pack>-*.
#[test]
fn a_texture_pack_in_the_3d_views_and_the_render() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("texture-pack")) else {
        return;
    };
    let Some(pack) = crate::textures::test_pack() else {
        eprintln!("needs MASSIF_TEXTURE_PACK: skipping");
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let info = massif_assets::pack_info(&pack).expect("a resource pack with block textures");
    eprintln!("pack: {} ({} × {}): {}", info.name, info.side, info.side, info.description);
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let mut world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Hills, ..GenParams::default() });
        let cover = |name: &str| world.registry.covers.iter().position(|c| c.name == name).map_or(0, |k| k as u16 + 1);
        let kinds = [cover("Grass"), cover("Flowers"), cover("Grass"), cover("Tall grass")];
        let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..(128 * 128) as usize {
                let (x, z) = (pos.x * 128 + (i % 128) as i32, pos.z * 128 + (i / 128) as i32);
                tile.cover.set(i, kinds[((x.div_euclid(9) * 7 + z.div_euclid(9) * 13).rem_euclid(4)) as usize]);
            }
        }
        let house = shapes_house(&world.dims[0], 112, 236);
        world.dims[0].structures.push(std::sync::Arc::new(house));
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Selection);
    }
    h.run_steps(5);
    let ground = {
        let dim = &h.state().doc.world.dims[0];
        let (x, z) = (116, 246);
        dim.ground().view(TilePos::containing(x, z)).map_or(64.0, |v| v.top.get(massif_core::coords::local_index(x, z))) as f64
    };
    for (tag, with) in [("16x", None), ("pack", Some(pack.clone()))] {
        load_blocks(&mut h, with);
        if let Some(&id) = h.state().maps.keys().next() {
            h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
        }
        h.run_steps(5);
        {
            let app = h.state_mut();
            app.view3d.mode = crate::map_render::MapMode::TrueColour;
            for v in &mut app.extra3d {
                v.mode = crate::map_render::MapMode::TrueColour;
            }
            app.view3d.invalidate_all();
            let areas: Vec<_> = app.slots3d.keys().copied().collect();
            for id in areas {
                app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
                app.slot3d(id).invalidate_all();
                app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
            }
        }
        h.run_steps(5);
        if let Some((from, to)) = crate::textures::capped() {
            eprintln!("{tag}: the 3D views' textures made smaller, {from} to {to}");
        }
        eprintln!("{tag}: the 3D views' textures take {:.1} MB on the card", h.state().view3d.look_bytes() as f64 / 1048576.0);
        shot(&mut h, &dir, &format!("pack-{tag}-house"), (116.0, 246.0), 0.7, 0.22, 15.0);
        shot_over(&mut h, &dir, &format!("pack-{tag}-close"), (113.0, 244.0), 1.5, 0.5, 0.15, 5.0);
        // The Render, from the same side.
        h.state_mut().layout.show_side(crate::layout::Side::Render);
        h.run_steps(3);
        h.state_mut().render_side.set_view([104.0, ground + 6.0, 262.0], [116.0, ground + 3.0, 243.0]);
        let started = std::time::Instant::now();
        while h.state().render_side.building() && started.elapsed().as_secs() < 300 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let out = dir.join(format!("pack-{tag}-render.png"));
        let _ = std::fs::remove_file(&out);
        h.state_mut().render_side.save_still(out.clone(), [1600, 900], 48);
        let started = std::time::Instant::now();
        while h.state().render_side.saving() && started.elapsed().as_secs() < 600 {
            h.step();
        }
        eprintln!("{}: {:?}", out.display(), h.state().render_side.saved());
        h.state_mut().layout.show_side(crate::layout::Side::World);
        h.run_steps(3);
    }
    // Settings ▸ Graphics: the pack named with its size and description.
    h.state_mut().settings.texture_pack = Some(pack);
    h.state_mut().dialog = Some(Dialog::Preferences(PrefsSection::Graphics));
    h.run_steps(6);
    let ppp = h.ctx.pixels_per_point();
    h.render().unwrap().save(dir.join(format!("pack-settings-{ppp}x.png"))).unwrap();
    h.get_by_label("Reset").click();
    h.run_steps(4);
    assert_eq!(h.state().settings.texture_pack, None, "Reset brings the game's textures back");
    assert_eq!(h.state().blocks.texture_pack, None);
}

/// A flat field of grass, without plants, from a little above it: with the
/// game's turns by position and without them (`before`), with the game's
/// textures and a resource pack's (MASSIF_TEXTURE_PACK), in True Colour in
/// the 3D view and in the Render. Renders with MASSIF_SNAPSHOT_DIR, as
/// field-<before|after>-<16x|pack>-*.
#[test]
fn a_field_of_grass_does_not_show_its_tiles() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("texture-variation")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Selection);
    }
    h.run_steps(5);
    let (lo, hi) = h.state().doc.world.dims[0].bounds().unwrap();
    let (mx, mz) = ((lo.x + hi.x + 1) * 64, (lo.z + hi.z + 1) * 64);
    let ground = {
        let dim = &h.state().doc.world.dims[0];
        dim.ground().view(TilePos::containing(mx, mz)).map_or(64.0, |v| v.top.get(massif_core::coords::local_index(mx, mz))) as f64
    };
    let (mx, mz) = (mx as f64, mz as f64);
    let packs: Vec<(&str, Option<PathBuf>)> = std::iter::once(("16x", None)).chain(crate::textures::test_pack().map(|p| ("pack", Some(p)))).collect();
    for (pack_tag, pack) in packs {
        load_blocks(&mut h, pack);
        let turned = h.state().blocks.catalogue.as_ref().map_or(0, |c| c.turns.len());
        assert!(turned > 10, "the game's blocks turned by position: {turned}");
        assert!(h.state().blocks.catalogue.as_ref().unwrap().turns.contains_key("minecraft:grass_block"));
        let read = h.state().blocks.catalogue.clone().unwrap();
        for when in ["before", "after"] {
            let mut cat = (*read).clone();
            if when == "before" {
                cat.turns.clear();
            }
            h.state_mut().blocks.catalogue = Some(std::sync::Arc::new(cat));
            h.run_steps(3);
            if let Some(&id) = h.state().maps.keys().next() {
                h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
            }
            h.run_steps(5);
            {
                let app = h.state_mut();
                app.view3d.mode = crate::map_render::MapMode::TrueColour;
                app.view3d.invalidate_all();
                let areas: Vec<_> = app.slots3d.keys().copied().collect();
                for id in areas {
                    app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
                    app.slot3d(id).invalidate_all();
                    app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
                }
            }
            h.run_steps(5);
            shot_over(&mut h, &dir, &format!("field-{when}-{pack_tag}-low"), (mx, mz), 2.0, 0.7, 0.3, 14.0);
            shot_over(&mut h, &dir, &format!("field-{when}-{pack_tag}-far"), (mx, mz), 8.0, 0.7, 0.3, 50.0);
            // Close, 6 to 15 blocks over the grass: oblique, and from
            // straight above to measure how alike blocks are.
            shot_over(&mut h, &dir, &format!("field-{when}-{pack_tag}-close{}", std::env::var("MASSIF_SHOT_TAG").unwrap_or_default()), (mx, mz), 0.0, 0.7, 0.6, 14.0);
            shot_over(&mut h, &dir, &format!("field-{when}-{pack_tag}-above{}", std::env::var("MASSIF_SHOT_TAG").unwrap_or_default()), (mx, mz), 0.0, 0.0, 1.55, 10.0);
            shot_over(&mut h, &dir, &format!("field-{when}-{pack_tag}-graze{}", std::env::var("MASSIF_SHOT_TAG").unwrap_or_default()), (mx, mz), 2.0, 0.78, 0.04, 60.0);
            h.state_mut().layout.show_side(crate::layout::Side::Render);
            h.run_steps(3);
            // From a little above, and grazing, low over the grass, as one
            // sets a shot up: the eyes 2 blocks over it, 120 blocks ahead.
            let tag = std::env::var("MASSIF_SHOT_TAG").unwrap_or_default();
            for (view, eye, target) in [("render", [mx - 26.0, ground + 9.0, mz + 34.0], [mx + 6.0, ground, mz - 16.0]), ("graze", [mx - 60.0, ground + 2.0, mz + 60.0], [mx + 25.0, ground - 1.5, mz - 25.0])] {
                for _ in 0..2 {
                    h.state_mut().render_side.set_view(eye, target);
                    h.run_steps(3);
                    let started = std::time::Instant::now();
                    while h.state().render_side.building() && started.elapsed().as_secs() < 300 {
                        h.step();
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                }
                let out = dir.join(format!("field-{when}-{pack_tag}-{view}{tag}.png"));
                let _ = std::fs::remove_file(&out);
                h.state_mut().render_side.save_still(out.clone(), [1600, 900], 32);
                let started = std::time::Instant::now();
                while h.state().render_side.saving() && started.elapsed().as_secs() < 600 {
                    h.step();
                }
                eprintln!("{}: {:?}", out.display(), h.state().render_side.saved());
            }
            h.state_mut().layout.show_side(crate::layout::Side::World);
            h.run_steps(3);
        }
    }
}

/// A village of the Medieval pack, its church's roof of stairs seen in the
/// 3D view and in the Render, from the same side: the stairs as the game
/// turns them, the building turned to face its square. Renders with
/// MASSIF_SNAPSHOT_DIR, as church-*.
#[test]
fn the_medieval_church_s_roof_in_both_views() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("texture-variation")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let packs = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: the tests of this run that set it set it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &packs) };
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Plains, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Structure);
    }
    h.run_steps(5);
    let (lo, hi) = h.state().doc.world.dims[0].bounds().unwrap();
    // Dry land near the middle of the map, 60 blocks from any water.
    let mid = {
        let world = &h.state().doc.world;
        let (dim, sea) = (&world.dims[0], world.meta.sea_level as f32);
        let top = |x: i32, z: i32| dim.ground().view(TilePos::containing(x, z)).map_or(-64.0, |v| v.top.get(massif_core::coords::local_index(x, z)));
        let dry = |x: i32, z: i32| (-60..=60).step_by(10).all(|dx| (-60..=60).step_by(10).all(|dz| top(x + dx, z + dz) > sea + 1.0));
        // Off the middle, where the spawn's pin would take the click.
        let (cx, cz) = ((lo.x + hi.x + 1) * 64 + 160, (lo.z + hi.z + 1) * 64 + 160);
        let at = (0..40).flat_map(|r| (0..8).map(move |k| (r * 16, k))).map(|(r, k)| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            (cx + (r as f32 * a.cos()) as i32, cz + (r as f32 * a.sin()) as i32)
        }).find(|&(x, z)| dry(x, z)).expect("dry land");
        (at.0 as f64, at.1 as f64)
    };
    for _ in 0..2 {
        let m = h.state_mut().maps.values_mut().next().unwrap();
        m.zoom = 1.6;
        m.center = [mid.0, mid.1];
        h.run_steps(2);
    }
    // (Built when asked for.)
    h.state_mut().tools.settle.live = false;
    crate::settlements_ui::start_village(&mut h.state_mut().tools, crate::settlements_ui::MEDIEVAL_PACK);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, mid.0, mid.1);
    h.run_steps(2);
    eprintln!("village at {mid:?}, bounds {lo:?}..{hi:?}: {:?}", h.state().doc.world.dims[0].settlements.villages.iter().map(|v| (v.name.clone(), v.marks.len(), v.outline.len())).collect::<Vec<_>>());
    h.get_by_label_contains("Build the village").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Build the village").click();
    h.run_steps(2);
    settle(&mut h, 180);
    load_blocks(&mut h, None);
    let (church, turned) = {
        let dim = &h.state().doc.world.dims[0];
        for s in &dim.structures {
            eprintln!("structure {:?} {:?}..{:?}", s.name, s.min, s.max);
        }
        let church = dim.structures.iter().find(|s| s.name.to_lowercase().contains("church") || s.name.to_lowercase().contains("eglise")).expect("a church (the structures are listed above)").clone();
        let stairs: Vec<&String> = church.palette.iter().filter(|p| p.contains("_stairs")).collect();
        eprintln!("church stairs: {stairs:?}");
        (church.clone(), stairs.len())
    };
    assert!(turned > 0, "the church has stairs");
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    if let Some(&id) = h.state().maps.keys().next() {
        h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        app.view3d.mode = crate::map_render::MapMode::TrueColour;
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
    }
    h.run_steps(5);
    let c = [(church.min[0] + church.max[0]) as f64 / 2.0, church.max[1] as f64, (church.min[2] + church.max[2]) as f64 / 2.0];
    let reach = (church.max[0] - church.min[0]).max(church.max[2] - church.min[2]) as f64;
    shot_over(&mut h, &dir, "church-3d", (c[0], c[2]), (church.max[1] - church.min[1]) as f64 * 0.6, 0.7, 0.45, reach as f32 * 1.6);
    // The whole village from high and oblique, as one looks over it.
    let tag = std::env::var("MASSIF_SHOT_TAG").unwrap_or_default();
    shot_over(&mut h, &dir, &format!("village-high{tag}"), (c[0], c[2]), 0.0, 0.7, 0.75, 150.0);
    // The ground's shade from far over the whole map, and close on a field.
    let centre = [((lo.x + hi.x + 1) * 64) as f64, ((lo.z + hi.z + 1) * 64) as f64];
    let field = (c[0] + 70.0, c[2] + 40.0);
    shot_over(&mut h, &dir, &format!("ground-far{tag}"), (centre[0], centre[1]), 0.0, 0.7, 0.95, 900.0);
    shot_over(&mut h, &dir, &format!("ground-close{tag}"), field, 0.0, 0.7, 0.32, 24.0);
    h.state_mut().layout.show_side(crate::layout::Side::Render);
    h.run_steps(3);
    let eye = [c[0] + reach * 0.6, c[1] + reach * 0.15, c[2] + reach * 0.75];
    let target = [c[0], c[1] - (church.max[1] - church.min[1]) as f64 * 0.3, c[2]];
    // Set again once the scene is made: a new scene frames the map.
    for _ in 0..2 {
        h.state_mut().render_side.set_view(eye, target);
        h.run_steps(3);
        let started = std::time::Instant::now();
        while h.state().render_side.building() && started.elapsed().as_secs() < 300 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let out = dir.join("church-render.png");
    let _ = std::fs::remove_file(&out);
    h.state_mut().render_side.save_still(out.clone(), [1600, 900], 32);
    let started = std::time::Instant::now();
    while h.state().render_side.saving() && started.elapsed().as_secs() < 600 {
        h.step();
    }
    eprintln!("{}: {:?}", out.display(), h.state().render_side.saved());
    let ground = |x: f64, z: f64| h.state().doc.world.dims[0].ground().view(TilePos::containing(x as i32, z as i32)).map_or(64.0, |v| v.top.get(massif_core::coords::local_index(x as i32, z as i32)) as f64);
    let views = [(format!("village-high{tag}"), [c[0], church.min[1] as f64, c[2]], 0.75f64, 150.0f64), (format!("ground-far{tag}"), [centre[0], ground(centre[0], centre[1]), centre[1]], 0.95, 900.0), (format!("ground-close{tag}"), [field.0, ground(field.0, field.1), field.1], 0.32, 24.0)];
    for (name, at, pitch, d) in views {
        let yaw = 0.7f64;
        let eye = [at[0] + d * pitch.cos() * yaw.sin(), at[1] + d * pitch.sin(), at[2] + d * pitch.cos() * yaw.cos()];
        for _ in 0..2 {
            h.state_mut().render_side.set_view(eye, at);
            h.run_steps(3);
            let started = std::time::Instant::now();
            while h.state().render_side.building() && started.elapsed().as_secs() < 300 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        let out = dir.join(format!("{name}-render.png"));
        let _ = std::fs::remove_file(&out);
        h.state_mut().render_side.save_still(out.clone(), [1600, 900], 32);
        let started = std::time::Instant::now();
        while h.state().render_side.saving() && started.elapsed().as_secs() < 600 {
            h.step();
        }
        eprintln!("{}: {:?}", out.display(), h.state().render_side.saved());
    }
}

/// The Render Viewport in Preview (the 3D view's image, the default) and
/// Rendered (the path tracer's), from the same camera, with the time a
/// frame takes in each (drawn and read back); Save image… traces whatever
/// the switch says. Renders with MASSIF_SNAPSHOT_DIR, as viewport-*.
#[test]
fn the_render_viewport_previews_then_renders() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("render-preview")) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Plains, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    if !massif_assets::find_jars().is_empty() {
        load_blocks(&mut h, crate::textures::test_pack());
    }
    h.state_mut().layout.show_side(crate::layout::Side::Render);
    h.run_steps(5);
    assert!(h.state().render_side.previewing(&h.state().doc), "Preview is the default");
    let (lo, hi) = h.state().doc.world.dims[0].bounds().unwrap();
    let (mx, mz) = (((lo.x + hi.x + 1) * 64) as f64, ((lo.z + hi.z + 1) * 64) as f64);
    let sea = h.state().doc.world.meta.sea_level as f64;
    for _ in 0..2 {
        h.state_mut().render_side.set_view([mx - 90.0, sea + 40.0, mz + 110.0], [mx + 10.0, sea, mz - 10.0]);
        h.run_steps(3);
        let started = std::time::Instant::now();
        while (h.state().render_side.building() || h.state().render_side.preview_building()) && started.elapsed().as_secs() < 300 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    h.run_steps(20);
    // The time a frame takes, drawn and read back, the best of three runs
    // of 20 frames.
    let frame_ms = |h: &mut Harness<'_, MassifApp>| {
        (0..3).map(|_| {
            let t = std::time::Instant::now();
            for _ in 0..20 {
                h.step();
                let _ = h.render();
            }
            t.elapsed().as_secs_f64() * 1000.0 / 20.0
        }).fold(f64::INFINITY, f64::min)
    };
    let preview_ms = frame_ms(&mut h);
    let ppp = h.ctx.pixels_per_point();
    h.render().unwrap().save(dir.join(format!("viewport-preview-{ppp}x.png"))).unwrap();
    h.state_mut().doc.world.meta.render_traced = true;
    h.run_steps(3);
    assert!(!h.state().render_side.previewing(&h.state().doc));
    let traced_ms = frame_ms(&mut h);
    let started = std::time::Instant::now();
    while h.state().render_side.samples() < 128 && started.elapsed().as_secs() < 120 {
        h.step();
    }
    h.run_steps(5);
    h.render().unwrap().save(dir.join(format!("viewport-rendered-{ppp}x.png"))).unwrap();
    eprintln!("frame: Preview {preview_ms:.1} ms, Rendered {traced_ms:.1} ms (a sample a frame)");
    // Back in Preview, a still is traced all the same.
    h.state_mut().doc.world.meta.render_traced = false;
    h.run_steps(3);
    let out = dir.join("still.png");
    let _ = std::fs::remove_file(&out);
    h.state_mut().render_side.save_still(out.clone(), [320, 180], 8);
    let started = std::time::Instant::now();
    while h.state().render_side.saving() && started.elapsed().as_secs() < 120 {
        h.step();
    }
    assert!(matches!(h.state().render_side.saved(), Some(Ok(_))), "{:?}", h.state().render_side.saved());
    assert!(out.exists());
}

/// Whatever the hand does and however fast, the 3D view's eyes never end
/// in a solid block or under the land (Spectator off): diving with the
/// keys at the fastest speed and Shift, flying into a cliff of the land
/// and into a house's wall, the wheel coming closer to the ground, a right
/// drag panning into the cliff, a double click gliding to the ground, a
/// left drag turning round a point at the cliff's foot, and a camera found
/// in the ground (another view's taken over). Every frame is checked; with
/// MASSIF_SNAPSHOT_DIR, frames of the dive and of the push into the cliff
/// are saved.
#[test]
fn the_camera_never_ends_in_the_ground_or_a_cliff() {
    use egui::{Key, Modifiers};
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("camera-collision"));
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let (mx, mz, g, cliff_x, house_x);
    {
        let app = h.state_mut();
        let mut world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, ..GenParams::default() });
        let (lo, hi) = world.dims[0].bounds().unwrap();
        (mx, mz) = ((lo.x + hi.x + 1) * 64, (lo.z + hi.z + 1) * 64);
        g = world.dims[0].ground().view(TilePos::containing(mx, mz)).map_or(64.0, |v| v.top.get(massif_core::coords::local_index(mx, mz))).floor() as i32;
        // A cliff of the land, 30 blocks high, east of the middle.
        cliff_x = mx + 24;
        let tiles: Vec<TilePos> = world.dims[0].ground().positions().collect();
        for t in tiles {
            let tile = world.dims[0].ground_mut().tile_mut(t).unwrap();
            for z in 0..128 {
                for x in 0..128 {
                    let wx = t.x * 128 + x;
                    if (cliff_x..cliff_x + 12).contains(&wx) {
                        tile.top.set(massif_core::coords::local_index(wx, t.z * 128 + z), (g + 30) as f32);
                    }
                }
            }
        }
        // A house of blocks west of it.
        house_x = mx - 40;
        let house = shapes_house(&world.dims[0], house_x, mz - 3);
        world.dims[0].structures.push(std::sync::Arc::new(house));
        app.doc = crate::doc::Document::new(world, None, 52);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Selection);
    }
    h.run_steps(3);
    if let Some(&id) = h.state().maps.keys().next() {
        h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    let areas: Vec<(crate::layout::AreaId, egui::Rect)> = h.ctx.data(|d| d.get_temp(egui::Id::unique("massif areas"))).unwrap();
    // The widest 3D View of the workspace.
    let (vid, view) = areas.iter().filter(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(crate::layout::EditorKind::View3d)).max_by(|a, b| a.1.area().total_cmp(&b.1.area())).copied().unwrap();
    let (mxf, mzf, gf) = (mx as f64, mz as f64, g as f64);
    let put_at = |h: &mut Harness<'_, MassifApp>, eye: [f64; 3], yaw: f32, pitch: f32, distance: f32, speed: f32| {
        let v = &mut h.state_mut().slot3d(vid);
        let back = crate::view3d::Camera { target: [0.0; 3], yaw, pitch, distance }.eye();
        v.place(crate::view3d::Camera { target: std::array::from_fn(|i| eye[i] - back[i]), yaw, pitch, distance });
        v.fly_speed = speed;
        h.run_steps(4);
        // The tiles around built before anything is shown.
        let mut waited = 0;
        while waited < 3000 && { let v = h.state_mut().slot3d(vid); v.pending() > 0 || v.building() } {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
            waited += 1;
        }
    };
    let put = |h: &mut Harness<'_, MassifApp>, eye: [f64; 3], yaw: f32, pitch: f32, distance: f32| put_at(h, eye, yaw, pitch, distance, 400.0);
    // The eyes out of every solid block, over the land, after each frame.
    let check = |h: &mut Harness<'_, MassifApp>, what: &str| {
        let eye = h.state_mut().slot3d(vid).camera.eye();
        let dim = h.state().doc.dimension();
        assert!(!crate::player::eyes_in_blocks(&mut crate::player::MapBlocks::new(dim), eye, 0.19), "{what}: the eyes in blocks at {eye:?}");
        let (x, z) = (eye[0].floor() as i32, eye[2].floor() as i32);
        let top = dim.ground().view(TilePos::containing(x, z)).map_or(f32::MIN, |v| v.top.get(massif_core::coords::local_index(x, z))) as f64;
        assert!(eye[1] > top.floor(), "{what}: the eyes under the land at {eye:?} (its top {top})");
    };
    let frames = |h: &mut Harness<'_, MassifApp>, what: &str, steps: usize, keep: &dyn Fn(usize) -> bool| {
        for k in 0..steps {
            h.step();
            check(h, &format!("{what}, frame {k}"));
            if let Some(dir) = &dir
                && keep(k)
            {
                let ppp = h.ctx.pixels_per_point();
                h.render().unwrap().save(dir.join(format!("{what}-{k:02}-{ppp}x.png"))).unwrap();
                eprintln!("{what} {k} eye {:?}", h.state_mut().slot3d(vid).camera.eye());
            }
        }
    };
    let hold = |h: &mut Harness<'_, MassifApp>, keys: &[Key], shift: bool, what: &str, steps: usize, keep: &dyn Fn(usize) -> bool| {
        h.event(egui::Event::PointerMoved(view.center()));
        if shift {
            h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
        }
        for &key in keys {
            h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: if shift { Modifiers::SHIFT } else { Modifiers::NONE } });
        }
        frames(h, what, steps, keep);
        for &key in keys {
            h.event(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
        }
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(2);
    };
    let moved = |h: &mut Harness<'_, MassifApp>, start: [f64; 3]| {
        let e = h.state_mut().slot3d(vid).camera.eye();
        ((e[0] - start[0]).powi(2) + (e[1] - start[1]).powi(2) + (e[2] - start[2]).powi(2)).sqrt()
    };
    // Filmed: diving with Q toward the cliff, and flying into it, slowly
    // enough to see each frame (4 blocks a second, Shift held).
    put_at(&mut h, [mxf - 10.0, gf + 14.0, mzf], -std::f32::consts::FRAC_PI_2, 0.25, 0.5, 4.0);
    hold(&mut h, &[Key::Q], true, "dive", 36, &|k| k % 3 == 0);
    put_at(&mut h, [cliff_x as f64 - 9.0, gf + 8.0, mzf], -std::f32::consts::FRAC_PI_2, 0.05, 0.5, 4.0);
    hold(&mut h, &[Key::W], true, "cliff", 36, &|k| k % 3 == 0);
    // Diving with Q, Shift held, at the fastest speed, looking ahead.
    put(&mut h, [mxf, gf + 25.0, mzf + 30.0], 0.0, 0.35, 0.5);
    hold(&mut h, &[Key::Q], true, "dive-fast", 40, &|_| false);
    let eye = h.state_mut().slot3d(vid).camera.eye();
    assert!(eye[1] < gf + 2.5, "the dive came down to the ground: {eye:?}");
    // With Page Down, from high up.
    put(&mut h, [mxf + 5.0, gf + 200.0, mzf], 0.4, -0.6, 0.5);
    hold(&mut h, &[Key::PageDown], true, "page-down", 60, &|_| false);
    // Flying into the cliff, east, fast.
    put(&mut h, [mxf, gf + 8.0, mzf], -std::f32::consts::FRAC_PI_2, 0.1, 0.5);
    hold(&mut h, &[Key::W], true, "cliff-fast", 40, &|_| false);
    let eye = h.state_mut().slot3d(vid).camera.eye();
    assert!(eye[0] > cliff_x as f64 - 2.0, "flew up to the cliff: {eye:?}");
    // Down and forward together, along the cliff's foot.
    hold(&mut h, &[Key::W, Key::Q, Key::D], true, "cliff-foot", 30, &|_| false);
    // Into the house's wall, west, fast.
    put(&mut h, [house_x as f64 + 30.0, gf + 2.5, mzf], std::f32::consts::FRAC_PI_2, 0.0, 0.5);
    hold(&mut h, &[Key::W], true, "house", 40, &|_| false);
    assert!(h.state_mut().slot3d(vid).camera.eye()[0] > house_x as f64 + 4.0, "stopped at the house: {:?}", h.state_mut().slot3d(vid).camera.eye());
    // The wheel coming closer to the ground under the pointer, a lot.
    put(&mut h, [mxf - 10.0, gf + 60.0, mzf + 40.0], 0.2, 0.9, 40.0);
    h.event(egui::Event::PointerMoved(view.center()));
    for k in 0..30 {
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 400.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.step();
        check(&mut h, &format!("wheel, frame {k}"));
    }
    frames(&mut h, "wheel-after", 20, &|_| false);
    // A right drag panning toward the cliff, low over the land.
    put(&mut h, [mxf, gf + 3.0, mzf], -std::f32::consts::FRAC_PI_2, 0.3, 6.0);
    let start = h.state_mut().slot3d(vid).camera.eye();
    let drag = |h: &mut Harness<'_, MassifApp>, button: PointerButton, by: egui::Vec2, what: &str| {
        let from = view.center();
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(egui::Event::PointerButton { pos: from, button, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        for k in 1..=24 {
            h.event(egui::Event::PointerMoved(from + by * (k as f32 / 24.0)));
            h.step();
            check(h, &format!("{what}, step {k}"));
        }
        h.event(egui::Event::PointerButton { pos: from + by, button, pressed: false, modifiers: Modifiers::NONE });
        frames(h, what, 10, &|_| false);
    };
    drag(&mut h, PointerButton::Secondary, egui::vec2(0.0, 700.0), "pan");
    assert!(moved(&mut h, start) > 1.0, "the drag panned");
    // A double click on the ground, gliding to it.
    put(&mut h, [mxf - 20.0, gf + 30.0, mzf + 20.0], 0.6, 0.7, 30.0);
    h.event(egui::Event::PointerMoved(view.center()));
    h.step();
    for _ in 0..2 {
        h.event(egui::Event::PointerButton { pos: view.center(), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.event(egui::Event::PointerButton { pos: view.center(), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
    }
    frames(&mut h, "double-click", 60, &|_| false);
    // Turning round a point at the cliff's foot.
    {
        let v = &mut h.state_mut().slot3d(vid);
        v.place(crate::view3d::Camera { target: [cliff_x as f64 - 1.0, gf + 1.0, mzf], yaw: -std::f32::consts::FRAC_PI_2 + 0.01, pitch: 0.2, distance: 9.0 });
    }
    h.run_steps(3);
    drag(&mut h, PointerButton::Primary, egui::vec2(700.0, -150.0), "orbit");
    // A camera found in the ground, as when another view's is taken over.
    put(&mut h, [mxf, gf - 6.0, mzf], 0.0, 0.0, 0.5);
    check(&mut h, "found in the ground");
    put(&mut h, [cliff_x as f64 + 5.0, gf + 10.0, mzf], 0.0, 0.0, 0.5);
    check(&mut h, "found in the cliff");
}

/// The mouse moves the camera as far whatever the speed of flight: a right
/// drag keeps the land under the pointer, a turn of the wheel goes the same
/// share of the way.
#[test]
fn the_mouse_goes_the_same_at_every_speed_of_flight() {
    use egui::Modifiers;
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let (mx, mz, g);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, ..GenParams::default() });
        let (lo, hi) = world.dims[0].bounds().unwrap();
        (mx, mz) = (((lo.x + hi.x + 1) * 64) as f64, ((lo.z + hi.z + 1) * 64) as f64);
        g = world.dims[0].ground().view(TilePos::containing(mx as i32, mz as i32)).map_or(64.0, |v| v.top.get(massif_core::coords::local_index(mx as i32, mz as i32))) as f64;
        app.doc = crate::doc::Document::new(world, None, 53);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Selection);
    }
    h.run_steps(3);
    if let Some(&id) = h.state().maps.keys().next() {
        h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    let areas: Vec<(crate::layout::AreaId, egui::Rect)> = h.ctx.data(|d| d.get_temp(egui::Id::unique("massif areas"))).unwrap();
    let (vid, view) = areas.iter().filter(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(crate::layout::EditorKind::View3d)).max_by(|a, b| a.1.area().total_cmp(&b.1.area())).copied().unwrap();
    let start = crate::view3d::Camera { target: [mx, g + 1.0, mz], yaw: 0.4, pitch: 0.7, distance: 60.0 };
    let put = |h: &mut Harness<'_, MassifApp>, speed: f32| {
        let v = h.state_mut().slot3d(vid);
        v.place(start);
        v.fly_speed = speed;
        h.event(egui::Event::PointerMoved(view.center()));
        h.run_steps(4);
    };
    let at = |h: &mut Harness<'_, MassifApp>| h.state_mut().slot3d(vid).camera;
    let gone = |a: crate::view3d::Camera, b: crate::view3d::Camera| (a.target[0] - b.target[0]).hypot(a.target[2] - b.target[2]);
    let mut pan = [0.0; 2];
    let mut wheel = [0.0; 2];
    for (k, speed) in [20.0, 320.0].into_iter().enumerate() {
        // A right drag of 40 points.
        put(&mut h, speed);
        let from = view.center();
        h.event(egui::Event::PointerButton { pos: from, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        for s in 1..=4 {
            h.event(egui::Event::PointerMoved(from + egui::vec2(0.0, 10.0 * s as f32)));
            h.step();
        }
        let moved = at(&mut h);
        h.event(egui::Event::PointerButton { pos: from + egui::vec2(0.0, 40.0), button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
        h.event(egui::Event::PointerButton { pos: from + egui::vec2(0.0, 40.0), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.event(egui::Event::PointerButton { pos: from + egui::vec2(0.0, 40.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.step();
        pan[k] = gone(start, moved);
        // A little turn of the wheel.
        put(&mut h, speed);
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 12.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.run_steps(20);
        wheel[k] = start.eye()[1] - at(&mut h).eye()[1];
    }
    eprintln!("pan {pan:?}, wheel {wheel:?}");
    assert!(pan[0] > 0.5 && (pan[1] - pan[0]).abs() < 1e-3, "a drag as far: {pan:?}");
    assert!(wheel[0] > 1.0 && (wheel[1] - wheel[0]).abs() < 1e-3, "the wheel as close: {wheel:?}");
}

/// Bands of moss, of a mossy stone (stone with moss in it) and of grass on a
/// flat map, populated: their ground plants seen close in True Colour.
/// Renders with MASSIF_SNAPSHOT_DIR, as moss-plants-*.
#[test]
fn moss_grows_its_plants_as_grass() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("moss-plants")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Flat, ..GenParams::default() });
    let moss = world.registry.terrain_by_name("Moss").unwrap().0;
    let stone = world.registry.terrain_by_name("Stone").unwrap().0;
    let moss_block = world.registry.intern_block("minecraft:moss_block", [89, 109, 45]);
    {
        let t = &mut world.registry.terrains[stone as usize];
        t.strata[0].blocks = vec![(t.strata[0].blocks[0].0, 60), (moss_block, 40)];
    }
    let (lo, hi) = world.dims[0].bounds().unwrap();
    let (mx, mz) = ((lo.x + hi.x + 1) * 64, (lo.z + hi.z + 1) * 64);
    let tiles: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for &t in &tiles {
        let tile = world.dims[0].ground_mut().tile_mut(t).unwrap();
        for z in 0..128 {
            for x in 0..128 {
                let wx = t.x * 128 + x;
                if wx < mx - 12 {
                    tile.terrain.set(massif_core::coords::local_index(x, z), moss);
                } else if wx < mx + 12 {
                    tile.terrain.set(massif_core::coords::local_index(x, z), stone);
                }
            }
        }
    }
    {
        use massif_core::populate::{Settings, Steps, lay};
        let reg = world.registry.clone();
        let sea = world.meta.sea_level;
        let mut history = massif_core::history::History::new(4);
        history.begin("Populate", 0);
        let laid = lay(&mut history.edit(&mut world, 0), &reg, &massif_core::auto::AutoRules::default(), sea, &Settings::default(), None, &Steps::default());
        history.commit();
        if let Some(r) = &laid.registry {
            world.registry = r.clone();
        }
    }
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Selection);
    }
    h.run_steps(5);
    load_blocks(&mut h, None);
    if let Some(&id) = h.state().maps.keys().next() {
        h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    {
        let app = h.state_mut();
        app.view3d.mode = crate::map_render::MapMode::TrueColour;
        app.view3d.invalidate_all();
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.slot3d(id).invalidate_all();
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
    }
    h.run_steps(5);
    // Looking along the bands (moss on the left, grass on the right).
    shot_over(&mut h, &dir, "moss-plants-close", (mx as f64, mz as f64), 1.0, 0.0, 0.35, 22.0);
    shot_over(&mut h, &dir, "moss-plants-wide", (mx as f64, mz as f64), 2.0, 0.0, 0.6, 50.0);
}

/// Whether block `(x, y, z)` stops the camera: the land's, or a
/// structure's block that is not air nor a plant and has a shape (a wall,
/// a roof's stairs and slabs, a fence).
fn stops_camera(dim: &massif_core::Dimension, ground: &mut crate::player::MapBlocks<'_>, x: i32, y: i32, z: i32) -> bool {
    use crate::player::Blocks;
    if ground.solid(x, y, z) {
        return true;
    }
    let mut blocks = Vec::new();
    dim.structures.iter().filter(|s| s.columns().contains(x, z)).any(|s| {
        s.column(x, z, &mut blocks);
        blocks.iter().any(|&(by, k)| {
            let state = s.palette.get(k as usize).map_or("", String::as_str);
            by == y && !s.is_air(k) && crate::player::stops_eyes(state)
        })
    })
}

/// The structure block at `(x, y, z)`, if any.
fn block_at(dim: &massif_core::Dimension, x: i32, y: i32, z: i32) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut out = Vec::new();
    for s in dim.structures.iter().filter(|s| s.columns().contains(x, z)) {
        s.column(x, z, &mut blocks);
        out.extend(blocks.iter().filter(|b| b.0 == y).map(|&(_, k)| s.palette.get(k as usize).cloned().unwrap_or_default()));
    }
    out
}

/// The camera flown into a built Medieval village's houses, Spectator off:
/// straight into a wall, along it, and down onto a roof's edge, slowly and
/// fast. Every frame the eyes stay out of the walls and the roofs (their
/// stairs and slabs too), never go back and forth once against them, never
/// jump, and slide along a wall met at an angle.
#[test]
fn the_camera_slides_along_a_village_s_walls_and_roofs() {
    use egui::{Key, Modifiers};
    let packs = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: the tests of this run that set it set it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &packs) };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Structure);
    }
    h.run_steps(5);
    let (lo, hi) = h.state().doc.world.dims[0].bounds().unwrap();
    let mid = (((lo.x + hi.x + 1) * 64 + 60) as f64, ((lo.z + hi.z + 1) * 64 + 60) as f64);
    for _ in 0..2 {
        let m = h.state_mut().maps.values_mut().next().unwrap();
        m.zoom = 1.6;
        m.center = [mid.0, mid.1];
        h.run_steps(2);
    }
    // (Built when asked for.)
    h.state_mut().tools.settle.live = false;
    crate::settlements_ui::start_village(&mut h.state_mut().tools, crate::settlements_ui::MEDIEVAL_PACK);
    h.run_steps(3);
    h.state_mut().tools.settle.step = Some("square".into());
    click(&mut h, mid.0, mid.1);
    h.run_steps(2);
    // Its houses the pack's hand-built ones, whose walls it slides along.
    {
        let app = h.state_mut();
        let mut st = (*app.doc.dimension().settlements).clone();
        st.villages[0].settings.houses = Some("hand-built".into());
        crate::settlements_ui::commit(&mut app.doc, "Settings", st);
    }
    h.get_by_label_contains("Build the village").scroll_to_me();
    h.run_steps(3);
    h.get_by_label_contains("Build the village").click();
    h.run_steps(2);
    settle(&mut h, 180);
    // A house: a structure of the village no wider than 16 blocks, the
    // largest with a stretch of its south wall closed at the eyes' height
    // (no door nor window) to fly into and slide along.
    let run_of = |h: &Harness<'_, MassifApp>, house: &massif_core::structures::Structure| -> Option<(i32, i32)> {
        let dim = h.state().doc.dimension();
        let mut ground = crate::player::MapBlocks::new(dim);
        let wall_z = (house.min[2]..=house.max[2]).rev().find(|&z| (house.min[0]..=house.max[0]).filter(|&x| stops_camera(dim, &mut ground, x, (house.min[1] as f64 + 3.25).floor() as i32, z)).count() > 3).expect("a south wall");
        let closed: Vec<bool> = (house.min[0]..=house.max[0]).map(|x| stops_camera(dim, &mut ground, x, (house.min[1] as f64 + 3.25).floor() as i32, wall_z) && !(1..16).any(|d| stops_camera(dim, &mut ground, x, (house.min[1] as f64 + 3.25).floor() as i32, wall_z + d))).collect();
        let mut best = (0, 0);
        let mut start = 0;
        for (i, &c) in closed.iter().chain([false].iter()).enumerate() {
            if !c {
                if i - start > best.1 - best.0 {
                    best = (start, i);
                }
                start = i + 1;
            }
        }
        eprintln!("south wall at z {wall_z}, closed from x {} to {}", house.min[0] + best.0 as i32, house.min[0] + best.1 as i32);
        if best.1 - best.0 < 3 {
            return None;
        }
        Some((house.min[0] + best.0 as i32, house.min[0] + best.1 as i32))
        };
    let mut small: Vec<massif_core::structures::Structure> = h.state().doc.world.dims[0].structures.iter().filter(|s| (s.max[0] - s.min[0]) < 16 && (s.max[2] - s.min[2]) < 16 && (s.max[0] - s.min[0]) > 5 && (s.max[2] - s.min[2]) > 5).map(|s| (**s).clone()).collect();
    small.sort_by_key(|s| std::cmp::Reverse(s.block_count()));
    let (house, (run0, run1)) = small.into_iter().find_map(|s| run_of(&h, &s).map(|r| (s, r))).expect("a house with a closed stretch of wall");
    eprintln!("house {:?} {:?}..{:?}", house.name, house.min, house.max);
    h.state_mut().tools.select(Tool::Selection);
    if let Some(&id) = h.state().maps.keys().next() {
        h.state_mut().layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
    }
    h.run_steps(5);
    let areas: Vec<(crate::layout::AreaId, egui::Rect)> = h.ctx.data(|d| d.get_temp(egui::Id::unique("massif areas"))).unwrap();
    let (vid, view) = areas.iter().filter(|(id, _)| h.state().layout.current().root.editor_of(*id) == Some(crate::layout::EditorKind::View3d)).max_by(|a, b| a.1.area().total_cmp(&b.1.area())).copied().unwrap();
    // The yaw looking along `dir` (x, z).
    let yaw_to = |dir: [f64; 2]| -> f32 {
        (0..64).map(|k| k as f32 * std::f32::consts::TAU / 64.0 - std::f32::consts::PI).max_by(|a, b| {
            let f = |y: f32| { let back = crate::view3d::Camera { target: [0.0; 3], yaw: y, pitch: 0.0, distance: 1.0 }.eye(); -(back[0] * dir[0] + back[2] * dir[1]) };
            f(*a).total_cmp(&f(*b))
        }).unwrap()
    };
    let put = |h: &mut Harness<'_, MassifApp>, eye: [f64; 3], yaw: f32, pitch: f32, speed: f32| {
        // What the keys left of the last flight dies away first.
        h.run_steps(30);
        let v = &mut h.state_mut().slot3d(vid);
        let back = crate::view3d::Camera { target: [0.0; 3], yaw, pitch, distance: 0.5 }.eye();
        v.place(crate::view3d::Camera { target: std::array::from_fn(|i| eye[i] - back[i]), yaw, pitch, distance: 0.5 });
        v.through_blocks = false;
        v.fly_speed = speed;
        h.run_steps(4);
        let mut waited = 0;
        while waited < 3000 && { let v = h.state_mut().slot3d(vid); v.pending() > 0 || v.building() } {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
            waited += 1;
        }
    };
    // Holds `keys` for `steps` frames: the eyes of each frame.
    let hold = |h: &mut Harness<'_, MassifApp>, keys: &[Key], steps: usize, what: &str| -> Vec<[f64; 3]> {
        h.event(egui::Event::PointerMoved(view.center()));
        for &key in keys {
            h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
        }
        let mut eyes = Vec::new();
        let mut slowest = 0.0f64;
        for k in 0..steps {
            let t = std::time::Instant::now();
            h.step();
            slowest = slowest.max(t.elapsed().as_secs_f64());
            let eye = h.state_mut().slot3d(vid).camera.eye();
            let dim = h.state().doc.dimension();
            let mut ground = crate::player::MapBlocks::new(dim);
            let r = 0.19;
            for x in (eye[0] - r).floor() as i32..=(eye[0] + r).floor() as i32 {
                for y in (eye[1] - r).floor() as i32..=(eye[1] + r).floor() as i32 {
                    for z in (eye[2] - r).floor() as i32..=(eye[2] + r).floor() as i32 {
                        assert!(!stops_camera(dim, &mut ground, x, y, z), "{what}, frame {k}: the eyes at {eye:?} in the block {:?} of {:?}", (x, y, z), block_at(dim, x, y, z));
                    }
                }
            }
            eyes.push(eye);
        }
        for &key in keys {
            h.event(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
        }
        h.run_steps(2);
        eprintln!("{what}: from {:?} to {:?}, slowest frame {:.0} ms", eyes[0], eyes[eyes.len() - 1], slowest * 1000.0);
        eyes
    };
    let ground_y = house.min[1] as f64;
    let cz = (house.min[2] + house.max[2]) as f64 / 2.0 + 0.5;
    let north = yaw_to([0.0, -1.0]);
    // The longest stretch of the south wall closed at the eyes' height
    // (no door nor window), to fly into and slide along.
    let eye_y = ground_y + 3.25;
    let front = {
        let dim = h.state().doc.dimension();
        let mut ground = crate::player::MapBlocks::new(dim);
        (house.min[2]..=house.max[2]).rev().find(|&z| stops_camera(dim, &mut ground, run0, eye_y.floor() as i32, z)).unwrap() + 1
    } as f64;
    let cx = (run0 + run1) as f64 / 2.0;
    for speed in [6.0f32, 60.0, 400.0] {
        // Straight into the south wall, north.
        put(&mut h, [cx + 0.3, eye_y, front + 14.0], north, 0.0, speed);
        let eyes = hold(&mut h, &[Key::W], 150, &format!("wall at {speed} b/s"));
        let last = eyes[eyes.len() - 1];
        assert!(last[2] < front + 0.5, "{speed} b/s: came up to the wall at z {front}: {last:?}");
        // Never back and forth, never up, once moving.
        for w in eyes.windows(2) {
            assert!(w[1][2] <= w[0][2] + 1e-6, "{speed} b/s: went back from the wall: {:?} then {:?}", w[0], w[1]);
            assert!((w[1][1] - w[0][1]).abs() < 0.05 && (w[1][0] - w[0][0]).abs() < 0.05, "{speed} b/s: jumped: {:?} then {:?}", w[0], w[1]);
        }
        // At an angle: north and east, sliding east along the wall.
        put(&mut h, [run0 as f64 + 0.5, eye_y, front + 1.0], north, 0.0, 6.0);
        let eyes = hold(&mut h, &[Key::W, Key::D], ((run1 - run0 - 1) as f64 / 4.2 * 60.0) as usize, "slide at 6 b/s");
        let last = eyes[eyes.len() - 1];
        assert!(last[0] > run0 as f64 + 2.0, "slid along the wall: {:?} to {last:?}", eyes[0]);
        // (Along its closed stretch: past its end, the eyes round its corner.)
        assert!(eyes.iter().filter(|e| e[0] <= run1 as f64 - 0.5).all(|e| e[2] >= front + 0.19), "kept out of the wall while sliding");
        for w in eyes.windows(2) {
            assert!((w[1][1] - w[0][1]).abs() < 0.05, "{speed} b/s: jumped while sliding: {:?} then {:?}", w[0], w[1]);
        }
        // Down onto the roof's edge, from above its eave.
        put(&mut h, [house.max[0] as f64 + 0.3, house.max[1] as f64 + 10.0, cz + 0.3], north, -1.2, speed);
        let eyes = hold(&mut h, &[Key::Q], 120, &format!("roof at {speed} b/s"));
        for w in eyes.windows(2) {
            assert!(w[1][1] <= w[0][1] + 1e-6, "{speed} b/s: went up from the roof: {:?} then {:?}", w[0], w[1]);
            assert!((w[1][0] - w[0][0]).abs() < 0.05 && (w[1][2] - w[0][2]).abs() < 0.05, "{speed} b/s: jumped on the roof: {:?} then {:?}", w[0], w[1]);
        }
    }
}

/// A house is seen, and met by the wheel, before the land behind it, and
/// its shutters left open stop nothing.
#[test]
fn a_house_hides_the_land_behind_it() {
    use crate::nav::Land;
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Flat, ..GenParams::default() });
    let (lo, _) = world.dims[0].bounds().unwrap();
    let (x, z) = (lo.x * 128 + 64, lo.z * 128 + 50);
    let house = shapes_house(&world.dims[0], x, z);
    let base = (house.min[1]..house.max[1]).find(|&y| block_of(&house, x, y, z).starts_with("minecraft:cobblestone")).expect("its floor");
    let o = [x as f64 + 1.5, base as f64 + 1.5, z as f64 + 9.5];
    let d = [0.0, 0.0, -1.0];
    let bare = crate::nav_land::MapLand::new(&world.dims[0], None, false, false).cast(o, d, 200.0);
    world.dims[0].structures.push(std::sync::Arc::new(house));
    let hit = crate::nav_land::MapLand::new(&world.dims[0], None, false, false).cast(o, d, 200.0).expect("the house");
    assert!((hit - 2.5).abs() < 1e-6 && bare.is_none_or(|b| b > hit), "its south wall two blocks and a half off: {hit}, {bare:?} without it");
    let s = &world.dims[0].structures[0];
    assert!(block_of(s, x + 1, base + 2, z + 7).contains("open=true"));
    let hit = crate::nav_land::MapLand::new(&world.dims[0], None, false, false).cast([o[0], base as f64 + 2.5, o[2]], d, 200.0).unwrap();
    assert!((hit - 2.5).abs() < 1e-6, "through the shutter, up to the wall: {hit}");
}

/// The block of `s` at a place, empty where it has none.
fn block_of(s: &massif_core::structures::Structure, x: i32, y: i32, z: i32) -> String {
    let mut blocks = Vec::new();
    s.column(x, z, &mut blocks);
    blocks.iter().find(|b| b.0 == y).and_then(|&(_, k)| s.palette.get(k as usize).cloned()).unwrap_or_default()
}
