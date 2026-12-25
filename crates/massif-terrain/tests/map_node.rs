//! The Map node: the map read in one pass over its tiles gives what it gave
//! column by column, at every level; past the map its edge goes on; what a
//! graph made without a map is never served once there is one.

use massif_core::compose::TileStack;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::graph as v1;
use massif_core::layer_stack::{Entry, Kind};
use massif_core::level::LevelKind;
use massif_core::{TILE_SIZE, Tile, TilePos, World};
use massif_terrain::compile::{Compiled, compile_in};
use massif_terrain::engine::{Engine, never};
use massif_terrain::kernel::{Beyond, Env, MapLayer, MapPlanes};
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};
use massif_terrain::world::MapEnv;
use std::sync::Arc;

/// A map of 6 × 3 tiles with a hole, water, biomes, covers and objects
/// painted, a bridge of rock over part of it and a cave cut in it.
fn made_up() -> World {
    let mut world = generate(&GenParams { tiles_x: 6, tiles_z: 3, landform: Landform::Islands, ..Default::default() });
    let dim = &mut world.dims[0];
    let (lo, _) = dim.bounds().unwrap();
    for (k, p) in dim.ground().positions().collect::<Vec<_>>().into_iter().enumerate() {
        let t = dim.ground_mut().tile_mut(p).unwrap();
        for i in (0..128 * 128).step_by(7) {
            t.biome.set(i, (i / 128 % 5) as u16 + k as u16);
            t.cover.set(i, (i % 3) as u16);
            t.objects.set(i, (i % 2) as u16);
            t.stacked.add(i + 1, Entry::new(Kind::Cover, 1, 90));
        }
    }
    dim.ground_mut().remove(TilePos::new(lo.x + 2, lo.z + 1));
    let over = dim.add_level("Bridge", LevelKind::Solid);
    let cut = dim.add_level("Cave", LevelKind::Carve);
    for (level, x, (bottom, top)) in [(over, lo.x, (120.0, 131.0)), (cut, lo.x + 1, (20.0, 500.0)), (over, lo.x + 2, (90.0, 95.0))] {
        let mut t = Tile::empty_slab();
        for i in (0..128 * 128).step_by(3) {
            t.top.set(i, top);
            t.bottom.as_mut().unwrap().set(i, bottom);
        }
        dim.levels[level].insert(TilePos::new(x, lo.z + 1), t);
    }
    world
}

/// The map read as it was before: every column on its own.
fn column_by_column(world: &World, layer: MapLayer, painted: (Kind, u16), space: &Space, lod: i8, rect: Rect) -> Vec<f32> {
    let dim = &world.dims[0];
    let step = Space::spacing(lod) * space.scale;
    let at = |o: i32, i: i32| (o as i64 + (i as f64 * step).floor() as i64) as i32;
    let mut stacks = std::collections::HashMap::new();
    let mut out = Vec::new();
    for j in 0..rect.h as i32 {
        for i in 0..rect.w as i32 {
            let (x, z) = (at(space.x0, rect.x + i), at(space.z0, rect.z + j));
            let pos = TilePos::new(x.div_euclid(TILE_SIZE), z.div_euclid(TILE_SIZE));
            let cell = massif_core::coords::cell_index(x.rem_euclid(TILE_SIZE) as usize, z.rem_euclid(TILE_SIZE) as usize);
            let (stack, ground) = stacks.entry(pos).or_insert_with(|| (TileStack::new_with(dim, pos, |_, l| v1::reads_level(l, &[])), dim.ground().view(pos)));
            let surface = stack.as_ref().and_then(|s| v1::surface_of(s, cell, &mut Vec::new(), &mut Vec::new()));
            let ground = ground.as_ref();
            out.push(match (layer, surface) {
                (MapLayer::Painted(_), _) => ground.map_or(0.0, |t| {
                    let there = match painted.0 {
                        Kind::Cover => t.cover.get(cell) == painted.1,
                        _ => t.objects.get(cell) == painted.1 || t.understory.get(cell) == painted.1,
                    };
                    if there { 1.0 } else { t.stacked.strength(cell, painted.0, painted.1).map_or(0.0, |s| s as f32 / 255.0) }
                }),
                (MapLayer::Biome, _) => ground.map_or(0.0, |t| t.biome.get(cell) as f32),
                (MapLayer::Height, Some((h, _, _))) => h,
                (MapLayer::Water, Some((h, level, _))) => if level > h { level } else { h },
                (MapLayer::Terrain, Some((_, _, t))) => t as f32,
                (MapLayer::Terrain, None) => 0.0,
                _ => space.sea_level,
            });
        }
    }
    out
}

/// Every level from many tiles a sample to several samples a block, on and
/// off the map's tiles, stretched or not: the same to the bit.
#[test]
fn the_map_reads_as_it_did_column_by_column() {
    let world = made_up();
    let env = MapEnv::new(&world, 0, 1, ".");
    let cover = env.painted_id(&world.registry.covers[0].name).unwrap();
    let mut wet = 0;
    for (x0, z0, scale) in [(-384, -384, 1.0), (-391, -250, 1.0), (-384, -384, 0.37), (-400, -410, 2.6)] {
        let space = Space { x0, z0, sea_level: 63.0, scale, ..Space::new(1024) };
        for lod in [-3, 0, 2, 5, 7] {
            let n = 60;
            let at = if lod < 0 { 700 } else { -5 };
            let rect = Rect::new(at, at, n, n);
            let mut p = [0, 1, 2, 3, 4].map(|_| vec![-1.0f32; rect.area()]);
            let [height, water, terrain, biome, layer] = &mut p;
            assert!(env.read_map_planes(&space, lod, rect, Beyond::Flat, MapPlanes { height, water, terrain, biome, painted: Some((cover, &mut layer[..])) }));
            for (made, layer) in p.iter().zip([MapLayer::Height, MapLayer::Water, MapLayer::Terrain, MapLayer::Biome, MapLayer::Painted(cover)]) {
                let was = column_by_column(&world, layer, (Kind::Cover, 1), &space, lod, rect);
                assert!(made.iter().zip(&was).all(|(a, b)| a.to_bits() == b.to_bits()), "{layer:?} at {lod}, scale {scale}");
                let mut alone = vec![-1.0; rect.area()];
                assert!(env.read_map(layer, &space, lod, rect, &mut alone) && alone == was, "{layer:?} alone at {lod}, scale {scale}");
            }
            wet += p[1].iter().zip(&p[0]).filter(|(w, h)| w > h).count();
        }
    }
    assert!(wet > 100, "water was read: {wet}");
    // The object layers too, whose names a new world may not have.
    if let Some(o) = world.registry.object_layers.first() {
        let id = env.painted_id(&o.name).unwrap();
        let (space, rect) = (Space { x0: -384, z0: -384, ..Space::new(1024) }, Rect::new(0, 0, 128, 128));
        let mut out = vec![0.0; rect.area()];
        assert!(env.read_map(MapLayer::Painted(id), &space, 1, rect, &mut out));
        assert_eq!(out, column_by_column(&world, MapLayer::Painted(id), (Kind::Objects, 1), &space, 1, rect));
    }
}

/// The square of the made-up map, 768 × 384 blocks: 192 blocks past it to
/// the north and to the south.
fn square() -> Space {
    Space { x0: -384, z0: -384, sea_level: 63.0, ..Space::new(768) }
}

fn compiled(kind: &str, params: &str, space: Space, env: Arc<dyn Env>) -> Compiled {
    let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "size": {} }}, "nodes": {{ "m": {{ "type": "{kind}", "params": {params} }} }} }}"#, space.size)).unwrap();
    let (c, diags) = compile_in(&g, space, 256, env);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    c
}

/// The second Map node: on the map the first one's, past it and in its
/// holes the nearest land; the first, or Beyond set to Flat, a plain at the
/// sea level. At every level, whole.
#[test]
fn past_the_map_its_edge_goes_on() {
    let world = made_up();
    let r = massif_terrain::world::map_rect(&world.dims[0]);
    assert_eq!((r.width(), r.depth()), (768, 384));
    let space = Space { z0: r.z0 - 192, x0: r.x0, ..square() };
    let env: Arc<dyn Env> = Arc::new(MapEnv::new(&world, 0, 1, "."));
    let e = Engine::new(Default::default());
    let (first, flat, edge) = (compiled("input.map", "{}", space, env.clone()), compiled("input.map@2", r#"{ "beyond": "flat" }"#, space, env.clone()), compiled("input.map@2", "{}", space, env));
    let on_map = |x: i32, z: i32| {
        let (bx, bz) = (space.x0 + x, space.z0 + z);
        world.dims[0].ground().contains(TilePos::new(bx.div_euclid(TILE_SIZE), bz.div_euclid(TILE_SIZE)))
    };
    for lod in [-1, 0, 3, 5] {
        for port in ["height", "water", "level", "terrain", "biome"] {
            let grid = |c: &Compiled| e.whole(c, c.source("m", Some(port)).unwrap(), lod, &never).unwrap();
            let (a, b, c) = (grid(&first), grid(&flat), grid(&edge));
            assert_eq!(a.data, b.data, "{port} at {lod}: Flat is the first node's");
            let n = a.rect.w as usize;
            let block = |k: usize| ((k % n) as f64 * Space::spacing(lod)) as i32;
            for k in 0..n * n {
                let (x, z) = (block(k), ((k / n) as f64 * Space::spacing(lod)) as i32);
                if on_map(x, z) {
                    assert_eq!(a.data[k].to_bits(), c.data[k].to_bits(), "{port} at {lod}: the map is the map");
                }
            }
        }
    }
    let grid = |c: &Compiled, port: &str| e.whole(c, c.source("m", Some(port)).unwrap(), 0, &never).unwrap();
    let (h, flat_h) = (grid(&edge, "height"), grid(&first, "height"));
    for x in 0..768 {
        assert_eq!((flat_h.at(x, 10), flat_h.at(x, 760)), (63.0, 63.0));
        assert_eq!(h.at(x, 10), h.at(x, 192), "the northern edge goes on at {x}");
        assert_eq!(h.at(x, 760), h.at(x, 575), "the southern edge too");
    }
    // The hole, 256 to 384 east of the edge, in the middle row of tiles:
    // no plain at the sea level in it.
    let level = grid(&edge, "level");
    assert!((330..370).any(|z| (260..380).any(|x| level.at(x, z) != 63.0 || h.at(x, z) != 63.0)));
    assert!((330..370).all(|z| (260..380).all(|x| flat_h.at(x, z) == 63.0)));
    // Nothing is painted past the map.
    let named = compiled("input.map@2", &format!(r#"{{ "layer": {} }}"#, serde_json::json!(world.registry.covers[0].name)), space, Arc::new(MapEnv::new(&world, 0, 1, ".")));
    let layer = grid(&named, "layer");
    assert!((0..768).all(|x| layer.at(x, 100) == 0.0) && (0..768).any(|x| layer.at(x, 300) > 0.0));
}

/// What a graph made before it had the map is not what it makes of it: the
/// tiles made without one stay out of the way.
#[test]
fn a_graph_made_without_a_map_is_made_again_with_it() {
    let world = made_up();
    let e = Engine::new(Default::default());
    let at = |env: MapEnv| {
        let c = compiled("input.map@2", "{}", square(), Arc::new(env));
        e.whole(&c, c.source("m", None).unwrap(), 2, &never).unwrap()
    };
    let without = at(MapEnv::named(&world.registry, "."));
    assert!(without.data.iter().all(|h| *h == 63.0));
    let with = at(MapEnv::new(&world, 0, 1, "."));
    assert!(with.data.iter().any(|h| *h > 70.0), "the land shows");
}

/// A graph opened with the first Map node takes the second, set to give
/// what the first gave.
#[test]
fn an_updated_map_node_gives_what_it_gave() {
    let mut g = Graph::from_json(r#"{ "nodes": { "m": { "type": "input.map", "params": { "layer": "Flowers" } } } }"#).unwrap();
    assert!(massif_terrain::update::node(g.nodes.get_mut("m").unwrap()));
    let m = &g.nodes["m"];
    assert_eq!((m.kind.as_str(), m.params["beyond"].as_str(), m.params["layer"].as_str()), ("input.map@2", Some("flat"), Some("Flowers")));
}

/// Tiles of one value are held once: the outputs of a Map node that say
/// nothing (no area, no layer, no biome painted) take no memory.
#[test]
fn even_tiles_are_held_once() {
    let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, ..Default::default() });
    let e = Engine::new(Default::default());
    let c = compiled("input.map@2", "{}", Space { x0: -512, z0: -512, ..Space::new(1024) }, Arc::new(MapEnv::new(&world, 0, 1, ".")));
    let area = c.source("m", Some("area")).unwrap();
    let tiles = e.tiles(&c, area, 0, &[(0, 0), (1, 0), (3, 3)], &never).unwrap();
    assert!(tiles.windows(2).all(|t| t[0].values().unwrap().as_ptr() == t[1].values().unwrap().as_ptr()));
    assert!(tiles.iter().all(|t| t.values().unwrap().iter().all(|v| *v == 1.0)));
}

/// Asked for the same tile's blocks all at once, on threads that take up
/// each other's work while they wait for its caves, the map answers them
/// all, and the same.
#[test]
fn blocks_over_caves_asked_for_at_once_are_all_told() {
    use rayon::prelude::*;
    let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..Default::default() });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap();
        for seed in 0..12 {
            // Caves of its own each time: none is known yet.
            let dim = &mut world.dims[0];
            dim.caves = massif_core::caves::CaveLayers::new(vec![massif_core::caves::CaveDef::vanilla("Caves", 7000 + seed, dim.min_y, dim.max_y, 62)]);
            if seed == 0 {
                let mut history = massif_core::history::History::new(1);
                history.begin("caves", 0);
                massif_core::ops::fill_caves(&mut history.edit(&mut world, 0), 1);
                history.commit();
            }
            let env = MapEnv::new(&world, 0, 1, ".");
            // Every other job short and its own, so that some threads are free
            // to help with the caves.
            let ask = |i: usize| {
                if !i.is_multiple_of(2) {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
                i.is_multiple_of(2).then(|| env.ground_block(5, 9))
            };
            let told: Vec<Option<String>> = pool.install(|| (0..32).into_par_iter().with_max_len(1).filter_map(ask).collect());
            assert!(told[0].is_some() && told.iter().all(|t| *t == told[0]), "{told:?}");
        }
        let _ = tx.send(());
    });
    rx.recv_timeout(std::time::Duration::from_secs(120)).expect("the threads wait for each other");
}
