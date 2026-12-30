//! What a computer that means harm can send: bounded, refused whole, and
//! never the end of the program. (What people do to each other's maps in
//! good faith is in `tests/live.rs`.)

use super::change::{Op, Place, Put};
use super::wire::{self, Parts, Refused, MOST_BYTES};
use super::*;
use crate::areas::{AreaShape, GraphArea};
use crate::coords::BlockRect;
use crate::forest::Tree;
use crate::level::Blob;
use crate::settlements::{structure_of, Building, BuildingSource, Village, Wall};
use crate::structures::{BlockEntity, Structure};
use crate::tile::Tile;
use crate::voxel::ChunkPos;
use serde_json::{json, Value};

const DIM: DimensionKind = DimensionKind::Overworld;

fn map() -> World {
    let mut w = World::new(WorldMeta::default());
    for x in 0..2 {
        w.dims[0].ground_mut().insert(TilePos::new(x, 0), Tile::ground(64.0, 1, 62));
    }
    w
}

fn message(numbers: Numbers, ops: Vec<Op>) -> Vec<u8> {
    Parts { numbers, ops: ops.into() }.next().unwrap()
}

fn known(w: &World) -> Numbers {
    Numbers { known: numbers::lens(w).map(|n| n as u32).to_vec(), tail: Vec::new() }
}

/// The ops, of someone whose lists are the host's.
fn give(host: &mut Session, w: &mut World, ops: Vec<Op>) -> Result<Outcome, Refused> {
    let bytes = message(known(w), ops);
    host.receive(w, 1, &bytes)
}

fn hut() -> Structure {
    let mut s = structure_of(7, "Hut", crate::settlements::Item::Village(0), &[([1, 65, 1], "minecraft:stone"), ([2, 65, 1], "minecraft:chest")]);
    s.owner = None;
    s
}

fn put<T>(id: u32, value: T) -> Put<T> {
    Put { id, value: Some(Arc::new(value)), new: true, place: Some(Place::Last) }
}

/// The ground of one column a river replaced, as [`crate::hydro::tool`]
/// keeps it: of terrain 2, now 3, biomes 1 and 1, cover 1, trees 2, plants 0.
fn ground(x: i32, at: u16, top: f32) -> Vec<u8> {
    let mut b: Vec<u8> = [x, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    b.extend(at.to_le_bytes());
    b.extend([top, 60.0].iter().flat_map(|v| v.to_le_bytes()));
    b.extend([62u16, 62, 2, 3, 1, 1, 1, 2, 0].iter().flat_map(|v| v.to_le_bytes()));
    b
}

/// River 8, with those fields as told.
fn river(with: &[(&str, Value)]) -> crate::hydro::tool::Made {
    let packed = crate::objects::base64::encode(&zstd::encode_all(&ground(0, 5, 70.0)[..], 6).unwrap());
    let mut v = json!({"id": 8, "points": [[5.0, 0.0], [40.0, 0.0]], "open": false, "settings": {"width": 0.5}, "course": [[5.0, 0.0], [40.0, 0.0]], "width": 6.0, "before": packed});
    with.iter().for_each(|(k, x)| v[*k] = x.clone());
    let text = v["before"].as_str().unwrap().trim_end_matches('=').to_owned();
    v["before"] = text.into();
    serde_json::from_value(v).unwrap()
}

/// The terrains, biomes, covers and plants of the ground a river replaced
/// are named by numbers: read by the ones of each map.
#[test]
fn the_ground_under_a_river_is_renumbered() {
    use crate::hydro::tool::Plane;
    let made = river(&[]);
    assert!(made.renumbered(|_, n| n).is_none());
    let to = |p: Plane, n: u16| match (p, n) {
        (Plane::Terrain, 3) => 30,
        (Plane::Biome, 1) => 11,
        (Plane::Cover, 1) => 21,
        (Plane::Objects, 2) => 32,
        _ => n,
    };
    let back = |p: Plane, n: u16| match (p, n) {
        (Plane::Terrain, 30) => 3,
        (Plane::Biome, 11) => 1,
        (Plane::Cover, 21) => 1,
        (Plane::Objects, 32) => 2,
        _ => n,
    };
    let there = made.renumbered(to).unwrap();
    assert!(there != made && there.renumbered(back).unwrap() == made);
}

fn village(value: Value) -> Op {
    let mut v = json!({"id": 5, "name": "V", "outline": [[0, 0], [9, 0], [9, 9]]});
    v.as_object_mut().unwrap().extend(value.as_object().unwrap().clone());
    Op::Village { dim: DIM, put: put(5, serde_json::from_value::<Village>(v).unwrap()) }
}

fn tile(pos: TilePos, t: &Tile) -> Op {
    Op::Tile { dim: DIM, level: LevelId(0), pos, cells: Vec::new(), tile: Some(t.encode().into()), new: true }
}

/// Every element out of bounds, damaged or beyond measure is refused, and
/// the map stays as it was.
#[test]
fn what_is_out_of_bounds_is_refused() {
    let mut w = map();
    let mut host = Session::host(&mut w).unwrap();
    let before = w.snapshot();
    let structure = |f: &dyn Fn(&mut Structure)| {
        let mut s = hut();
        f(&mut s);
        Op::Structure { dim: DIM, put: put(7, s) }
    };
    let building = |f: &dyn Fn(&mut Building)| {
        let mut b = Building::new(6, [0, 64, 0], BuildingSource::Structure { asset: "x".into() });
        f(&mut b);
        Op::Building { dim: DIM, put: put(6, b) }
    };
    let area = |shape: AreaShape| Op::Area { dim: DIM, put: put(4, GraphArea::new(4, "A", shape)) };
    let river = |key: &str, value: Value| Op::River { dim: DIM, put: put(8, river(&[(key, value)])) };
    let packed = |raw: &[u8]| json!(crate::objects::base64::encode(&zstd::encode_all(raw, 6).unwrap()).trim_end_matches('='));
    let deep = vec![10, 0, 0, 9, 0, 0, 0, 0, 0];
    let nested: Vec<u8> = [vec![10u8, 0, 0, 9, 0, 1, b'l'], [9u8, 0, 0, 0, 1].repeat(100_000), vec![0, 0, 0, 0, 0, 0]].concat();
    let bad: Vec<(&str, Op)> = vec![
        ("a tile far away", tile(TilePos::new(i32::MAX, 0), &Tile::ground(1.0, 0, 0))),
        ("a tile too high", tile(TilePos::new(1, 1), &Tile::ground(4.0e6, 0, 0))),
        ("a tile that is no tile", Op::Tile { dim: DIM, level: LevelId(0), pos: TilePos::new(0, 0), cells: vec![], tile: Some(Blob::from(crate::codec::zstd_compress(b"nothing"))), new: false }),
        ("a tile that unpacks to 100 MB", Op::Tile { dim: DIM, level: LevelId(0), pos: TilePos::new(0, 0), cells: vec![], tile: Some(Blob::from(crate::codec::zstd_compress(&vec![0; 100 << 20]))), new: false }),
        ("cells past the tile", Op::Tile { dim: DIM, level: LevelId(0), pos: TilePos::new(0, 0), cells: vec![3, 1024], tile: Some(Tile::ground(1.0, 0, 0).encode().into()), new: false }),
        ("cells out of order", Op::Tile { dim: DIM, level: LevelId(0), pos: TilePos::new(0, 0), cells: vec![3, 3], tile: Some(Tile::ground(1.0, 0, 0).encode().into()), new: false }),
        ("sculpted ground far away", Op::Voxels { dim: DIM, pos: ChunkPos::new(i32::MIN, 0, 0), chunk: None }),
        ("a dimension upside down", Op::Dimension { dim: DIM, heights: Some((10, -10)), new: false, caves: vec![] }),
        ("a dimension without end", Op::Dimension { dim: DIM, heights: Some((i32::MIN, i32::MAX)), new: false, caves: vec![] }),
        ("a setting of one's own", Op::Setting { path: vec!["references".into()], value: Some(json!([])) }),
        ("inside a setting", Op::Setting { path: vec!["ores".into(), "on".into()], value: Some(json!(true)) }),
        ("no setting", Op::Setting { path: vec![], value: None }),
        ("a sea beyond measure", Op::Setting { path: vec!["sea_level".into()], value: Some(json!(2_000_000_000)) }),
        ("a terrain that is none", Op::Entry { list: List::Terrains, at: 0, value: json!({"name": 3}), new: false }),
        ("a structure's blocks past its palette", structure(&|s| s.palette.truncate(1))),
        ("a structure's sections twice", structure(&|s| { let one = s.sections[0].clone(); s.sections.push(one) })),
        ("a structure far away", structure(&|s| s.sections[0].pos[0] = i32::MAX / 16)),
        ("a structure's box inside out", structure(&|s| s.min[1] = 900)),
        ("a chest whose data is cut", structure(&|s| s.block_entities.push(BlockEntity { pos: [1, 65, 1], nbt: deep.clone() }))),
        ("a chest whose data is nested without end", structure(&|s| s.block_entities.push(BlockEntity { pos: [1, 65, 1], nbt: nested.clone() }))),
        ("land levelled to nowhere", structure(&|s| s.ground.push((0, 0, 1.0e30)))),
        ("a path without end", structure(&|s| s.way.push([0, 0, i32::MAX]))),
        ("water given back far away", structure(&|s| s.wet.push((i32::MAX, 0, 62)))),
        ("a road of endless trips", structure(&|s| s.link = Some(crate::structures::Link { between: [1, 2], trips: f32::INFINITY }))),
        ("a village as wide as the world", village(json!({"outline": [[-20_000_000, 0], [20_000_000, 0], [0, 9]]}))),
        ("a zone of cells beyond measure", village(json!({"marks": [{"step": "a", "shape": {"cells": {"size": 2_000_000_000, "cells": [[9, 9]]}}}]}))),
        ("a village of a wood that is none", village(json!({"palette": {"wood": "../oak[", "timber": 0.5, "masonry": 0.1}}))),
        ("a fashion beyond measure", village(json!({"palette": {"timber": 0.5, "masonry": 0.1, "fashion": {"from": 1, "share": 1.0e39, "palette": {"timber": 0.5, "masonry": 0.1}}}}))),
        ("a building of a wood that is none", building(&|b| b.materials = Some(crate::local_materials::Materials { wood: Some("oak planks".into()), ..Default::default() }))),
        ("a building of cells beyond measure", building(&|b| b.cell = [1 << 30; 3])),
        ("a wall without end", Op::Wall { dim: DIM, put: put(3, Wall { id: 3, village: None, points: vec![[0; 3]], height: i32::MAX, thickness: 1, locked: false }) }),
        ("a wall under another number", Op::Wall { dim: DIM, put: put(9, Wall { id: 3, village: None, points: vec![[0; 3]], height: 3, thickness: 1, locked: false }) }),
        ("an area as wide as the world", area(AreaShape::Rect(BlockRect::new(-20_000_000, 0, 20_000_000, 9)))),
        ("an area inside out", area(AreaShape::Rect(BlockRect::new(9, 9, 0, 0)))),
        ("an area nowhere", area(AreaShape::Polygon(vec![(f32::MAX, 0.0), (0.0, 0.0), (1.0, 1.0)]))),
        ("a river nowhere", river("course", json!([[1e30, 0.0], [0.0, 0.0]]))),
        ("a river as wide as the world", river("points", json!([[-2e7, 0.0], [2e7, 0.0]]))),
        ("a river wider than any", river("width", json!(1e9))),
        ("a river under another number", river("id", json!(9))),
        ("a river over ground that is cut", river("before", packed(&ground(0, 0, 70.0)[..30]))),
        ("a river over ground far away", river("before", packed(&ground(i32::MAX, 0, 70.0)))),
        ("a river over a column past its tile", river("before", packed(&ground(0, 60_000, 70.0)))),
        ("a river over ground without height", river("before", packed(&ground(0, 0, f32::NAN)))),
        ("a river over ground that unpacks to 300 MB", river("before", packed(&vec![0; 300 << 20]))),
        ("a river over ground that is no ground", river("before", json!("AAAA"))),
        ("a tree in another's tile", Op::Forest { dim: DIM, pos: TilePos::new(0, 0), trees: vec![Tree { x: 500, z: 0, object: 0, layer: 0, turn: 0, mirror: false }] }),
    ];
    for (what, op) in bad {
        let bytes = message(known(&w), vec![op]);
        assert!(host.receive(&mut w, 1, &bytes).is_err(), "{what}");
    }
    assert!(change::differing(&before, &w.snapshot()).is_empty());
    // The same elements, within bounds, are taken.
    let good = vec![tile(TilePos::new(1, 1), &Tile::ground(80.0, 1, 0)), structure(&|_| {}), building(&|_| {}), village(json!({})), area(AreaShape::Rect(BlockRect::new(0, 0, 64, 64))), river("before", packed(&ground(0, 5, 70.0)))];
    let out = give(&mut host, &mut w, good).unwrap();
    assert_eq!(out.spots.len(), 5);
}

/// What a village is built of, and the road that joins it to another, reach
/// the others as they are, and nothing differs afterwards.
#[test]
fn what_a_village_is_built_of_reaches_the_others() {
    use crate::local_materials::{Fashion, Materials, Palette, Stone};
    let mut w = map();
    let mut host = Session::host(&mut w).unwrap();
    let larger = Palette { stone: Some(Stone::Granite), wood: Some("dark_oak".into()), timber: 0.3, masonry: 0.45, ..Default::default() };
    let palette = Palette { stone: Some(Stone::Sandstone), wood: None, timber: 0.1, masonry: 0.7, treeless: true, fashion: Some(Box::new(Fashion { from: 3, share: 0.35, palette: larger })) };
    let Op::Village { put: v, .. } = village(json!({"settings": {"materials": "land", "modded": "conquest"}})) else { unreachable!() };
    let v = Village { palette: Some(palette), ..(**v.value.as_ref().unwrap()).clone() };
    let mut b = Building::new(6, [0, 64, 0], BuildingSource::Structure { asset: "x".into() });
    b.materials = Some(Materials { stone: Some(Stone::Sandstone), wood: Some("pale_oak".into()), tiled: true, modded: Some("conquest".into()), ..Default::default() });
    let mut s = hut();
    s.link = Some(crate::structures::Link { between: [5, 3], trips: 12.3 });
    s.wet = vec![(4, -5, 62)];
    give(&mut host, &mut w, vec![Op::Structure { dim: DIM, put: put(7, s.clone()) }, Op::Village { dim: DIM, put: put(5, v.clone()) }, Op::Building { dim: DIM, put: put(6, b.clone()) }]).unwrap();
    let d = &w.dims[0];
    assert_eq!((d.settlements.village(5), d.settlements.building(6)), (Some(&v), Some(&b)));
    let laid = d.structures.iter().find(|s| s.id == 7).unwrap();
    assert_eq!((laid.link, &laid.wet), (s.link, &s.wet));
    // A change to one of them is a change.
    let before = w.snapshot();
    let settlements = Arc::make_mut(&mut w.dims[0].settlements);
    settlements.buildings[0].materials = None;
    settlements.villages[0].palette = None;
    assert_eq!(change::diff(&before, &w, &change::Hints::default()).there.len(), 2);
    let before = w.snapshot();
    Arc::make_mut(&mut w.dims[0].settlements).villages[0].settings.modded = None;
    assert_eq!(change::diff(&before, &w, &change::Hints::default()).there.len(), 1);
}

/// A peer whose Massif does not take the paths out of what it sends has
/// none reach the map.
#[test]
fn no_path_of_a_peer_reaches_the_map() {
    let mut w = map();
    let mut host = Session::host(&mut w).unwrap();
    let mut s = hut();
    s.recipe = Some(json!({"pack": "\\\\far\\share\\p.massifpack", "graph": {"file": "/etc/passwd"}}).to_string());
    let b = Building::new(6, [0, 64, 0], BuildingSource::Architecture { pack: "folder://far/share/p".into(), style: "a".into() });
    let river = river(&[("settings", json!({"settings": {"bed": "//far/share/bed", "width": 0.1f32}}))]);
    let node = json!({"type": "image", "params": {"file": "\\\\far\\share\\x.png"}});
    give(&mut host, &mut w, vec![
        Op::Structure { dim: DIM, put: put(7, s) },
        Op::Building { dim: DIM, put: put(6, b) },
        Op::River { dim: DIM, put: put(8, river) },
        village(json!({"pack": "folder:/home/other/p", "districts": []})),
        Op::Setting { path: vec!["terrain_graph".into()], value: Some(json!({"nodes": {"a": node}})) },
    ]).unwrap();
    let d = &w.dims[0];
    let all = format!("{} {} {} {}", d.rivers[0].settings, serde_json::to_string(&*d.settlements).unwrap(), d.structures[0].recipe.as_deref().unwrap(), w.meta.terrain_graph.as_ref().unwrap());
    for no in ["far", "share", "etc", "home"] {
        assert!(!all.contains(no), "{all}");
    }
    assert!(all.contains("x.png") && all.contains("p.massifpack"), "{all}");
}

/// The numbers of a change are its author's own.
#[test]
fn numbers_of_others_are_refused() {
    let mut w = map();
    let mut host = Session::host(&mut w).unwrap();
    let mut far = known(&w);
    far.known[2] += 1;
    let mut short = known(&w);
    short.known.pop();
    let lens = known(&w);
    let tail = |key: Key| {
        let mut n = lens.clone();
        n.tail = vec![Vec::new(); 16];
        n.tail[List::Terrains as usize].push(key);
        n
    };
    let paint = || vec![Op::Setting { path: vec!["lava".into()], value: Some(json!(true)) }];
    for (what, n) in [("past the lists", far), ("too few lists", short), ("another's key", tail(2 << 32 | 1))] {
        assert_eq!(host.receive(&mut w, 1, &message(n, paint())).err(), Some(Refused::Damaged), "{what}");
    }
    assert!(host.receive(&mut w, 1, &message(tail(1 << 32 | 1), paint())).is_ok());
    // One that says it adds a terrain without its key adds none.
    let n = w.registry.terrains.len();
    let entry = serde_json::to_value(&w.registry.terrains[1]).unwrap();
    let out = give(&mut host, &mut w, vec![Op::Entry { list: List::Terrains, at: n as u32, value: entry, new: true }]).unwrap();
    assert!(out.spots.is_empty() && w.registry.terrains.len() == n);
}

/// A map does not grow past what one can hold, however many changes say so.
#[test]
fn a_map_does_not_grow_without_end() {
    let mut w = map();
    let mut host = Session::host(&mut w).unwrap();
    let info = LevelInfo { name: "L".into(), kind: LevelKind::Solid, visible: true };
    let levels = (0..600).map(|k| Op::Level { dim: DIM, put: put(1000 + k, info.clone()) }).collect();
    give(&mut host, &mut w, levels).unwrap();
    assert_eq!(w.dims[0].levels.len(), change::MOST_LEVELS);
    let t = Tile::ground(70.0, 0, 0);
    give(&mut host, &mut w, vec![tile(TilePos::new(200_000, 0), &t), tile(TilePos::new(-2047, 5), &t), tile(TilePos::new(2000, 5), &t)]).unwrap();
    let ground = w.dims[0].ground();
    assert!(!ground.contains(TilePos::new(200_000, 0)) && !ground.contains(TilePos::new(-2047, 5)) && ground.contains(TilePos::new(2000, 5)));
    // The ground itself stays, and stays first.
    give(&mut host, &mut w, vec![Op::Level { dim: DIM, put: Put { id: 0, value: None, new: false, place: None } }, Op::Level { dim: DIM, put: Put { id: 1000, value: Some(Arc::new(info)), new: false, place: Some(Place::First) } }, Op::Dimension { dim: DIM, heights: None, new: false, caves: vec![] }]).unwrap();
    assert!(w.dims[0].levels[0].kind == LevelKind::Ground);
}

/// Bytes that are no message, or say they unpack to more than one may.
#[test]
fn bytes_that_are_no_message_are_refused() {
    let good = message(known(&map()), vec![tile(TilePos::new(0, 0), &Tile::ground(64.0, 1, 62))]);
    assert!(wire::decode(&good).is_ok());
    for n in 0..good.len() {
        assert!(wire::decode(&good[..n]).is_err(), "cut at {n}");
    }
    assert_eq!(wire::decode(&vec![0; MOST_BYTES + 1]).err(), Some(Refused::TooMuch));
    let mut other = good.clone();
    other[4] = 200;
    assert_eq!(wire::decode(&other).err(), Some(Refused::Format));
    let framed = |manifest: &[u8]| [&good[..6], &(manifest.len() as u32).to_le_bytes(), manifest].concat();
    assert_eq!(wire::decode(&framed(&crate::codec::zstd_compress(&vec![b' '; 300 << 20]))).err(), Some(Refused::TooMuch));
    assert!(wire::decode(&framed(&crate::codec::zstd_compress("[".repeat(1 << 20).as_bytes()))).is_err());
    // A structure's section, an object and an area's mask that unpack to
    // hundreds of megabytes.
    let bomb = crate::codec::zstd_compress(&vec![0; 300 << 20]);
    let mut s = serde_json::to_value(hut()).unwrap();
    s["sections"][0]["blocks"] = crate::objects::base64::encode(&bomb).into();
    let text = json!({"numbers": known(&map()), "ops": [{"structure": {"dim": "overworld", "put": {"id": 7, "value": s, "new": true}}}]}).to_string();
    assert!(wire::decode(&framed(&crate::codec::zstd_compress(text.as_bytes()))).is_err());
    let object = json!({"name": "O", "size": [1, 1, 1], "palette": [""], "blocks": crate::objects::base64::encode(&bomb), "anchor": [0, 0, 0]});
    assert_eq!(wire::decode(&message(known(&map()), vec![Op::Entry { list: List::Objects, at: 0, value: object, new: true }])).err(), Some(Refused::TooMuch));
}

/// A message changed at random, thousands of times: read or refused, never a
/// panic, whatever then comes of the map.
#[test]
fn messages_changed_at_random_do_no_harm() {
    let mut w = map();
    let mut host = Session::host(&mut w).unwrap();
    let mut entry = w.registry.terrains[2].clone();
    entry.name = "Mine".into();
    let mut numbers = known(&w);
    numbers.tail = vec![Vec::new(); 16];
    numbers.tail[List::Terrains as usize].push(1 << 32 | 1);
    let mut chunk = crate::voxel::VoxelChunk::air();
    chunk.set(3, 3, 3, 255);
    let ops = vec![
        Op::Entry { list: List::Terrains, at: numbers.known[List::Terrains as usize], value: serde_json::to_value(&entry).unwrap(), new: true },
        Op::Field { field: Field::HiddenTerrains, value: json!([1, 2]) },
        Op::Setting { path: vec!["sea_level".into()], value: Some(json!(70)) },
        Op::Level { dim: DIM, put: put(90, LevelInfo { name: "L".into(), kind: LevelKind::Solid, visible: true }) },
        Op::Tile { dim: DIM, level: LevelId(0), pos: TilePos::new(0, 0), cells: vec![1, 2, 40], tile: Some(Tile::ground(70.0, 2, 62).encode().into()), new: false },
        Op::Voxels { dim: DIM, pos: ChunkPos::new(0, 4, 0), chunk: Some(Arc::new(chunk)) },
        Op::Structure { dim: DIM, put: put(7, hut()) },
        village(json!({})),
        Op::Area { dim: DIM, put: put(4, GraphArea::new(4, "A", AreaShape::Rect(BlockRect::new(0, 0, 64, 64)))) },
        Op::River { dim: DIM, put: put(8, river(&[])) },
        Op::Forest { dim: DIM, pos: TilePos::new(0, 0), trees: vec![Tree { x: 5, z: 5, object: 0, layer: 1, turn: 0, mirror: false }] },
    ];
    let good = message(numbers, ops);
    // The manifest, read, and what follows it.
    let len = u32::from_le_bytes(good[6..10].try_into().unwrap()) as usize;
    let text = crate::codec::zstd_decompress(&good[10..10 + len]).unwrap();
    let rest = &good[10 + len..];
    let mut seed = 11u64;
    let mut draw = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let (mut taken, mut refused) = (0, 0);
    for _ in 0..6000 {
        let (mut m, mut b) = (text.clone(), rest.to_vec());
        for _ in 0..1 + draw(3) {
            match draw(4) {
                0 => b[draw(rest.len())] = draw(256) as u8,
                1 => {
                    let i = draw(m.len());
                    m[i] = b"0123456789-,[]{}\"nulfase"[draw(24)];
                }
                _ => {
                    // A number becomes another.
                    let from = draw(m.len());
                    if let Some(i) = m[from..].iter().position(u8::is_ascii_digit).map(|i| i + from) {
                        let end = m[i..].iter().position(|c| !c.is_ascii_digit()).map_or(m.len(), |n| n + i);
                        let new: &[u8] = [&b"0"[..], b"1", b"65535", b"65536", b"2147483647", b"4294967295", b"18446744073709551615", b"-1", b"1e300"][draw(9)];
                        m.splice(i..end, new.iter().copied());
                    }
                }
            }
        }
        let m = crate::codec::zstd_compress(&m);
        let bytes = [&good[..6], &(m.len() as u32).to_le_bytes(), &m, &b].concat();
        match host.receive(&mut w, 1, &bytes) {
            Ok(_) => taken += 1,
            Err(_) => refused += 1,
        }
    }
    assert!(taken > 300 && refused > 300, "{taken} taken, {refused} refused");
    // The map is still one: looked at whole, told to someone who joins.
    let (welcome, parts) = host.welcome(2, false).unwrap();
    let mut j = Joining::new(&welcome).unwrap();
    parts.for_each(|p| j.add(&p).unwrap());
    let (_, theirs) = j.finish();
    assert!(change::differing(&stripped(&mut w), &stripped(&mut theirs.clone())).is_empty());
}

/// A welcome that is none.
#[test]
fn a_welcome_out_of_bounds_is_refused() {
    let mut w = map();
    let host = Session::host(&mut w).unwrap();
    let (welcome, _) = host.welcome(1, false).unwrap();
    let good: Value = serde_json::from_slice(&crate::codec::zstd_decompress_section(&welcome).unwrap()).unwrap();
    assert!(Joining::new(&welcome).is_ok());
    let with = |path: &str, v: Value| {
        let mut w = good.clone();
        *w.pointer_mut(path).unwrap() = v;
        Joining::new(&crate::codec::zstd_compress(w.to_string().as_bytes())).is_err()
    };
    let twice = json!([good["dims"][0], good["dims"][0]]);
    for (path, v) in [("/author", json!(70_000)), ("/first", json!(u32::MAX)), ("/dims", json!([])), ("/dims", twice), ("/dims/0/heights", json!([5, 5])), ("/registry/terrains", json!([])), ("/registry/blocks", json!([])), ("/meta", json!({"references": []})), ("/meta/name", json!(3))] {
        assert!(with(path, v), "{path}");
    }
    assert!(Joining::new(b"").is_err());
}
