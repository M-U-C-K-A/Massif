//! Several copies of one map edited at once at random, with a host that
//! gives the order and messages that take their time: for the tests of
//! working together, here and in `massif-anvil`.

#![allow(dead_code)]

use massif_core::areas::{AreaShape, GraphArea};
use massif_core::caves::{CaveDef, CaveLayers};
use massif_core::forest::{Forest, Tree};
use massif_core::hydro::tool;
use massif_core::live::{Dropped, Joining, List, Message, Session};
use massif_core::registry::{BlockId, TerrainId};
use massif_core::settlements::{structure_of, Building, BuildingSource, Cell, CellKind, District, Item, Village, Wall};
use massif_core::tile::Tile;
use massif_core::voxel::ChunkPos;
use massif_core::world::DimensionKind;
use massif_core::{BlockRect, Dimension, History, LevelKind, TilePos, World, WorldMeta};
use std::collections::VecDeque;
use std::sync::Arc;

/// Numbers at random, the same from the same seed.
pub struct Draw(pub u64);

impl Draw {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }

    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

pub struct Person {
    pub session: Session,
    pub world: World,
    pub history: History,
    /// What the host has not read of theirs, and they have not read of it.
    up: VecDeque<Message>,
    down: VecDeque<Down>,
    pub notes: Vec<Dropped>,
}

enum Down {
    Change(u32, Arc<[u8]>),
    Yours(u64),
}

/// The host first, then the guests.
pub struct Room(pub Vec<Person>);

pub fn small_map() -> World {
    let mut w = World::new(WorldMeta { name: "Shared".into(), seed: 42, ..WorldMeta::default() });
    for z in 0..3 {
        for x in 0..3 {
            let mut t = Tile::ground(64.0, (x + z) as u16 % 3, 62);
            for i in 0..massif_core::coords::TILE_AREA {
                t.top.set(i, 60.0 + ((i * 7 + x as usize * 13) % 19) as f32 * 0.5);
            }
            t.compact();
            w.dims[0].ground_mut().insert(TilePos::new(x, z), t);
        }
    }
    for k in 0..4u16 {
        w.registry.objects.push(massif_core::objects::ObjectDef { name: format!("Tree {k}"), size: [1, 2 + k, 1], palette: vec![String::new(), "minecraft:oak_log[axis=y]".into()], blocks: vec![1; 2 + k as usize].into(), anchor: [0; 3], source: String::new(), colors: Vec::new(), tree_size: 0, rules: None, canopy: 0.0, origin: None, measured: Default::default() });
    }
    w.meta.terrain_graph = serde_json::from_str(r#"{"format":"massif.terrain-graph","version":7,"nodes":{"a":{"type":"noise.fbm","params":{"scale":1200.5}},"b":{"type":"output.map","inputs":{"height":"a"}}}}"#).ok();
    w
}

fn join(host: &Session, author: u32) -> (Session, World) {
    let (welcome, parts) = host.welcome(author, false).expect("a welcome");
    let mut j = Joining::new(&welcome).expect("the welcome reads");
    for p in parts {
        j.add(&p).expect("a part reads");
    }
    j.finish()
}

impl Person {
    pub fn new(session: Session, world: World) -> Person {
        Person { session, world, history: History::new(50), up: VecDeque::new(), down: VecDeque::new(), notes: Vec::new() }
    }
}

impl Room {
    pub fn new(mut map: World, people: usize) -> Room {
        let host = Session::host(&mut map).expect("the map can be shared");
        let mut all = vec![(host, map)];
        for a in 1..people as u32 {
            let new = join(&all[0].0, a);
            all.push(new);
        }
        Room(all.into_iter().map(|(session, world)| Person::new(session, world)).collect())
    }

    /// Someone more comes in, now.
    pub fn joins(&mut self, author: u32) {
        self.look(0);
        let (session, world) = join(&self.0[0].session, author);
        self.0.push(Person::new(session, world));
    }

    /// Person `i`'s map is looked at, and what they did sent.
    pub fn look(&mut self, i: usize) {
        let p = &mut self.0[i];
        let out = p.session.collect(&mut p.world);
        p.notes.extend(out.notes);
        self.send(i, out.send);
    }

    pub fn send(&mut self, i: usize, send: Vec<Message>) {
        if i > 0 {
            self.0[i].up.extend(send);
            return;
        }
        let p = &mut self.0[0];
        let out = p.session.order_own(&mut p.world);
        p.notes.extend(out.notes);
        for m in send {
            self.0[1..].iter_mut().for_each(|g| g.down.push_back(Down::Change(0, m.bytes.clone())));
        }
    }

    pub fn undo(&mut self, i: usize, redo: bool) {
        let p = &mut self.0[i];
        let out = if redo { p.session.redo(&mut p.world) } else { p.session.undo(&mut p.world) };
        p.notes.extend(out.notes);
        self.send(i, out.send);
    }

    /// The host reads one message of guest `i`.
    pub fn up(&mut self, i: usize) -> bool {
        let Some(m) = self.0[i].up.pop_front() else { return false };
        let author = self.0[i].session.author();
        let h = &mut self.0[0];
        let out = h.session.receive(&mut h.world, author, &m.bytes).expect("a guest's change reads");
        h.notes.extend(out.notes);
        for g in &mut self.0[1..] {
            g.down.push_back(if g.session.author() == author { Down::Yours(m.seq) } else { Down::Change(author, m.bytes.clone()) });
        }
        // The host's own, found meanwhile, go after it.
        self.send(0, out.send);
        true
    }

    /// Guest `i` reads one message of the host.
    pub fn down(&mut self, i: usize) -> bool {
        let p = &mut self.0[i];
        let Some(m) = p.down.pop_front() else { return false };
        let out = match m {
            Down::Change(author, bytes) => p.session.receive(&mut p.world, author, &bytes),
            Down::Yours(seq) => p.session.confirmed(&mut p.world, seq),
        }.expect("the host's message reads");
        p.notes.extend(out.notes);
        self.send(i, out.send);
        true
    }

    /// Everything is read by all.
    pub fn quiet(&mut self) {
        loop {
            (0..self.0.len()).for_each(|i| self.look(i));
            let mut any = false;
            for i in 1..self.0.len() {
                while self.up(i) {
                    any = true;
                }
            }
            for i in 1..self.0.len() {
                while self.down(i) {
                    any = true;
                }
            }
            if !any && self.0.iter().all(|p| !p.session.waits()) {
                return;
            }
        }
    }

    /// All copies are the same, everything they hold compared.
    pub fn same(&self) -> Result<(), String> {
        for (i, p) in self.0.iter().enumerate().skip(1) {
            differ(&self.0[0].world, &p.world).map_or(Ok(()), |d| Err(format!("person {i}: {d}")))?;
        }
        Ok(())
    }
}

/// A map without the folders of whoever made it, each copy having its own.
fn without_folders(w: &World) -> World {
    let mut w = w.clone();
    let file = |s: &str| s.split("/home/me/").map(|p| p.rsplit_once('/').map_or(p, |p| p.1)).collect::<String>();
    for d in &mut w.dims {
        for s in &mut d.structures {
            if let Some(r) = s.recipe.clone().filter(|r| r.contains("/home/me/")) {
                Arc::make_mut(s).recipe = Some(file(&r));
            }
        }
        for v in &mut Arc::make_mut(&mut d.settlements).villages {
            v.pack = v.pack.as_deref().map(file);
        }
    }
    w
}

/// Where two maps differ, first.
pub fn differ(a: &World, b: &World) -> Option<String> {
    let (a, b) = (&without_folders(a), &without_folders(b));
    // (A graph's numbers are told with 15 digits; whoever wrote one keeps
    // all of it.)
    fn told(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Number(n) if n.is_f64() => *v = format!("{:.14e}", n.as_f64().unwrap()).into(),
            serde_json::Value::Array(a) => a.iter_mut().for_each(told),
            serde_json::Value::Object(o) => o.values_mut().for_each(told),
            _ => {}
        }
    }
    let whole = |m: &WorldMeta| {
        let mut v = serde_json::to_value(WorldMeta { cameras: Default::default(), map_id: None, ..m.clone() }).unwrap();
        told(&mut v);
        v
    };
    if whole(&a.meta) != whole(&b.meta) {
        return Some(format!("settings:\n{}\n{}", whole(&a.meta), whole(&b.meta)));
    }
    let (ra, rb) = (serde_json::to_value(&a.registry).unwrap(), serde_json::to_value(&b.registry).unwrap());
    for (k, v) in ra.as_object().unwrap() {
        if rb.get(k) != Some(v) {
            return Some(format!("registry {k}"));
        }
    }
    if a.dims.iter().map(|d| d.kind).ne(b.dims.iter().map(|d| d.kind)) {
        return Some("dimensions".into());
    }
    for (a, b) in a.dims.iter().zip(&b.dims) {
        if (a.min_y, a.max_y) != (b.min_y, b.max_y) {
            return Some("heights".into());
        }
        if a.caves != b.caves {
            return Some("caves".into());
        }
        let stack = |d: &Dimension| d.levels.iter().map(|l| (l.id, l.name.clone(), l.kind, l.visible)).collect::<Vec<_>>();
        if stack(a) != stack(b) {
            return Some(format!("levels {:?} {:?}", stack(a), stack(b)));
        }
        for (l, m) in a.levels.iter().zip(&b.levels) {
            let at = |l: &massif_core::Level| { let mut p: Vec<_> = l.positions().collect(); p.sort(); p };
            if at(l) != at(m) {
                return Some(format!("tiles of {}: {:?} {:?}", l.name, at(l), at(m)));
            }
            for p in at(l) {
                let (x, y) = (l.view(p).unwrap(), m.view(p).unwrap());
                if let Some(c) = (0..1024).find(|c| !x.cell_eq(&y, c % 32, c / 32)) {
                    return Some(format!("tile {p:?} of {}, cell {c}", l.name));
                }
            }
        }
        let vox = |d: &Dimension| { let mut v: Vec<_> = d.voxels.iter().map(|(p, c)| (p, c.clone())).collect(); v.sort_by_key(|v| v.0); v };
        if vox(a) != vox(b) {
            return Some("sculpted ground".into());
        }
        if a.structures != b.structures {
            let ids = |d: &Dimension| d.structures.iter().map(|s| (s.id, s.name.clone(), s.owner)).collect::<Vec<_>>();
            return Some(format!("structures {:?} {:?}", ids(a), ids(b)));
        }
        if a.settlements.villages != b.settlements.villages || a.settlements.buildings != b.settlements.buildings || a.settlements.walls != b.settlements.walls {
            return Some("settlements".into());
        }
        if a.areas != b.areas {
            return Some("areas".into());
        }
        let rivers = |d: &Dimension| {
            let mut rivers: Vec<tool::Made> = d.rivers.iter().map(|r| (**r).clone()).collect();
            rivers.iter_mut().for_each(|r| told(&mut r.settings));
            rivers
        };
        if rivers(a) != rivers(b) {
            let ids = |d: &Dimension| d.rivers.iter().map(|r| (r.id, r.points.clone())).collect::<Vec<_>>();
            return Some(format!("rivers {:?} {:?}", ids(a), ids(b)));
        }
        if a.forest != b.forest {
            return Some("forest".into());
        }
    }
    None
}

/// The kinds of step [`step`] draws from.
pub const KINDS: usize = 24;

/// A river dug from `from`, `long` blocks to the east, on the ground, as
/// the River tool does; its number.
pub fn dig(e: &mut massif_core::history::Edit, from: (f32, f32), long: usize, width: f32, soils: [Option<u16>; 6], biome: u16) -> Option<u32> {
    let found: Vec<(f32, f32)> = (0..long).map(|k| (from.0 + k as f32, from.1 + (k as f32 / 9.0).sin() * 4.0)).collect();
    let set = tool::Settings { source: width / 2.0, width, ..tool::Settings::default() };
    let course = tool::Course { found: found.clone(), ..tool::Course::default() };
    let net = tool::plan(e.level(), &course, 62.0, &set, &|| false)?;
    let paint = tool::Paint { soils, biome: Some(biome), water: true, ..tool::Paint::default() };
    let settings = serde_json::json!({ "wide": [width], "settings": { "width": width / 3.0, "bed": "Gravel" } });
    Some(tool::build(e, &net, vec![found[0], found[long - 1]], false, settings, &paint)?.id)
}

/// One step of a user at random, of kind `kind`, through the undo history as
/// the app does it.
pub fn step(p: &mut Person, d: &mut Draw, kind: usize, tag: usize) {
    let (w, h) = (&mut p.world, &mut p.history);
    let dim = d.below(w.dims.len());
    let levels = w.dims[dim].levels.len();
    let here = TilePos::new(d.below(4) as i32, d.below(4) as i32);
    h.begin("step", dim);
    match kind {
        // Ground, terrain, biomes, covers, on any level.
        0..=2 => {
            let level = d.below(levels);
            let (x0, z0, n) = (d.below(120), d.below(120), 2 + d.below(30));
            let (terrain, biome, cover) = (d.below(w.registry.terrains.len()) as u16, d.below(w.registry.biomes.len()) as u16, d.below(w.registry.covers.len() + 1) as u16);
            let caves = d.below(w.dims[dim].caves.defs().len() + 1) as u16;
            let height = 50.0 + d.below(400) as f32 / 8.0;
            let mut e = h.edit(w, level);
            let slab = e.kind().has_bottom();
            let t = e.tile_mut_or_insert(here);
            for z in z0..(z0 + n).min(128) {
                for x in x0..(x0 + n).min(128) {
                    let i = z * 128 + x;
                    t.top.set(i, height);
                    if slab {
                        t.bottom.as_mut().unwrap().set(i, height - 4.0);
                    }
                    t.terrain.set(i, terrain);
                    t.biome.set(i, biome);
                    if !slab {
                        t.cover.set(i, cover);
                        t.caves.set(i, caves);
                    }
                }
            }
        }
        3 => {
            let level = d.below(levels);
            h.edit(w, level).remove_tile(here);
        }
        4 => {
            let kind = if d.one_in(2) { LevelKind::Solid } else { LevelKind::Carve };
            h.edit(w, 0).structure().add_level(format!("Level {tag}"), kind);
        }
        5 if levels > 1 => {
            let i = 1 + d.below(levels - 1);
            let mut e = h.edit(w, 0);
            let s = e.structure();
            match d.below(3) {
                0 => drop(s.remove_level(i)),
                1 => s.levels[i].name = format!("Renamed {tag}"),
                _ => s.levels.swap(i, levels - 1),
            }
        }
        6 | 7 => {
            let pos = ChunkPos::new(d.below(24) as i32, 3 + d.below(3) as i32, d.below(24) as i32);
            let terrain = d.below(w.registry.terrains.len()) as u16;
            let c = h.edit(w, 0).voxel_chunk_mut(pos).clone();
            let mut c = c;
            for _ in 0..60 {
                let at = (d.below(16) as i32, d.below(16) as i32, d.below(16) as i32);
                c.set(at.0, at.1, at.2, 255);
                c.set_terrain(at.0, at.1, at.2, Some(TerrainId(terrain)));
            }
            h.edit(w, 0).set_voxels(vec![(pos, Arc::new(c))]);
        }
        8 => {
            // A structure placed by hand, or a path.
            let id = w.dims[dim].next_structure_id();
            let at = [d.below(300) as i32, 66, d.below(300) as i32];
            let mut s = structure_of(id, &format!("Hut {tag}"), Item::Village(0), &[(at, "minecraft:oak_planks"), ([at[0] + 1, 66, at[2]], "minecraft:stone")]);
            s.owner = None;
            s.recipe = Some(format!(r#"{{"Schematic":{{"file":"/home/me/{tag}/hut.schem"}}}}"#));
            if d.one_in(2) {
                s.way = vec![[at[0], at[2], 2]];
            }
            h.edit(w, 0).structures_mut().push(Arc::new(s));
        }
        9 => {
            let n = w.dims[dim].structures.len();
            if n > 0 {
                let i = d.below(n);
                let mut e = h.edit(w, 0);
                let list = e.structures_mut();
                match d.below(3) {
                    0 => drop(list.remove(i)),
                    1 => Arc::make_mut(&mut list[i]).name = format!("Named {tag}"),
                    _ => { let s = list.remove(i); list.push(s) }
                }
            }
        }
        10..=12 => {
            let mut s = (*w.dims[dim].settlements).clone();
            let id = s.take_id();
            let (x, z) = (d.below(300) as i32, d.below(300) as i32);
            match d.below(6) {
                0 => {
                    let v = Village { name: format!("Village {tag}"), outline: vec![[x, z], [x + 40, z], [x + 40, z + 40], [x, z + 40]], pack: Some("folder:/home/me/packs/mine".into()), ..serde_json::from_value(serde_json::json!({"id": id, "name": "", "outline": []})).unwrap() };
                    s.villages.push(v);
                    if d.one_in(2) {
                        let id = s.take_id();
                        s.villages.last_mut().unwrap().districts.push(District::new(id, "Docks".into(), vec![[x, z], [x + 9, z], [x, z + 9]]));
                    }
                }
                1 | 2 => {
                    let mut b = Building::new(id, [x, 65, z], BuildingSource::Architecture { pack: "preview".into(), style: "House".into() });
                    b.cells = vec![Cell { at: [0; 3], kind: CellKind::Room }];
                    b.village = s.villages.first().map(|v| v.id);
                    s.buildings.push(b);
                }
                3 => s.walls.push(Wall { id, village: None, points: vec![[x, 64, z], [x + 12, 64, z]], height: 4, thickness: 1, locked: false }),
                4 if !s.buildings.is_empty() => {
                    let k = d.below(s.buildings.len());
                    s.buildings[k].origin[0] += 5;
                    s.buildings[k].moved = true;
                }
                _ => {
                    let mut all: Vec<Item> = s.villages.iter().map(|v| Item::Village(v.id)).collect();
                    all.extend(s.buildings.iter().map(|b| Item::Building(b.id)));
                    if !all.is_empty() {
                        let k = d.below(all.len());
                        s.remove(&all[k..=k]);
                    }
                }
            }
            h.edit(w, 0).set_settlements(s);
        }
        13 => {
            let id = w.dims[dim].next_area_id();
            let (x, z) = (d.below(300) as i32, d.below(300) as i32);
            let mut a = GraphArea::new(id, format!("Area {tag}"), AreaShape::Rect(BlockRect::new(x, z, x + 64, z + 64)));
            let ground = &w.dims[dim].levels[0];
            a = a.with_base(&[TilePos::new(0, 0)], |p| ground.cached_blob(p));
            let mut e = h.edit(w, 0);
            let areas = e.areas_mut();
            if areas.len() > 3 {
                areas.remove(0);
            }
            areas.push(Arc::new(a));
        }
        14 => {
            let objects = w.registry.objects.len().max(1);
            let trees = (0..5).map(|_| Tree { x: d.below(300) as i32, z: d.below(300) as i32, object: d.below(objects) as u32, layer: 0, turn: d.below(4) as u8, mirror: false });
            let old: Vec<Tree> = w.dims[dim].forest.trees().copied().filter(|t| t.x % 7 != 0).collect();
            let forest = Forest::new(old.into_iter().chain(trees));
            h.edit(w, 0).set_forest(forest);
        }
        15 => {
            let mut defs = w.dims[dim].caves.to_vec();
            if defs.len() < 3 || d.one_in(2) {
                defs.push(CaveDef { name: format!("Caves {tag}"), ..CaveDef::vanilla("", 1, -64, 320, 63) });
            } else {
                let k = d.below(defs.len());
                defs[k].seed = tag as u32;
            }
            h.edit(w, 0).set_caves(CaveLayers::new(defs));
        }
        16 | 17 => {
            // A terrain more, of a block more, and painted with.
            let mut r = w.registry.clone();
            let b = r.intern_block(&format!("mod:block_{}", d.below(12)), [1, 2, 3]);
            let mut t = r.terrains[1].clone();
            t.name = format!("Terrain {tag}");
            t.strata[0].blocks = vec![(b, 1), (BlockId(1), 2)];
            r.terrains.push(t);
            let n = r.terrains.len() as u16 - 1;
            if d.one_in(3) {
                let k = d.below(r.terrains.len());
                r.terrains[k].color = [tag as u8; 3];
                r.hidden_terrains = vec![n];
            }
            h.set_settings(w, None, Some(r));
            let i = d.below(100) * 128;
            h.edit(w, 0).tile_mut_or_insert(here).terrain.set(i, n);
        }
        18 => {
            let mut m = w.meta.clone();
            match d.below(4) {
                0 => m.name = format!("Map {tag}"),
                1 => m.sea_level = 50 + d.below(20) as i32,
                2 => m.spawn = [d.below(100) as i32, 70, 5],
                _ => m.lava = !m.lava,
            }
            h.set_settings(w, Some(m), None);
        }
        19 | 20 => {
            let mut m = w.meta.clone();
            let g = m.terrain_graph.as_mut().unwrap();
            let nodes = g["nodes"].as_object_mut().unwrap();
            match d.below(4) {
                0 => drop(nodes.insert(format!("n{tag}"), serde_json::json!({"type": "noise.fbm", "params": {"height": tag as f64 / 7.0}}))),
                1 => {
                    let k = nodes.keys().nth(d.below(nodes.len())).cloned().unwrap();
                    if nodes.len() > 2 {
                        nodes.remove(&k);
                    }
                }
                _ => {
                    let k = nodes.keys().nth(d.below(nodes.len())).cloned().unwrap();
                    nodes[&k]["params"] = serde_json::json!({"scale": d.below(1000) as f64 / 3.0});
                }
            }
            h.set_settings(w, Some(m), None);
        }
        22 | 23 => {
            // A river dug, taken away, or dug anew in the place of another.
            let (terrains, biomes) = (w.registry.terrains.len(), w.registry.biomes.len());
            let old = w.dims[dim].rivers.len();
            let mut e = h.edit(w, 0);
            let from = match old {
                0 => None,
                n if d.one_in(2) => Some(e.dim().rivers[d.below(n)].clone()),
                _ => None,
            };
            if let Some(r) = &from {
                assert!(tool::remove(&mut e, r.id));
            }
            if from.is_none() || d.one_in(2) {
                let at = from.map_or_else(|| (d.below(300) as f32, d.below(300) as f32), |r| r.points[0]);
                let mut soil = || Some(d.below(terrains) as u16);
                let soils = [None, soil(), soil(), soil(), soil(), soil()];
                dig(&mut e, at, 40 + d.below(60), 4.0 + d.below(5) as f32 / 3.0, soils, d.below(biomes) as u16);
            }
        }
        _ => {
            // A dimension more, or a map put back whole.
            if w.dims.len() < 2 {
                let mut dims = w.snapshot().dims;
                dims.push(Dimension::new(DimensionKind::Nether, 0, 128));
                h.replace_world(w, w.meta.clone(), w.registry.clone(), dims, "nether");
            } else if d.one_in(3) {
                let mut dims = w.snapshot().dims;
                dims.pop();
                h.replace_world(w, w.meta.clone(), w.registry.clone(), dims, "no nether");
            }
        }
    }
    h.commit();
}

/// `turns` moments at random in a room: people work, take back, and
/// messages arrive, each at its own pace.
pub fn at_random(room: &mut Room, seed: u64, turns: usize) {
    let mut d = Draw(seed);
    for tag in 0..turns {
        let i = d.below(room.0.len());
        match d.below(10) {
            0..=4 => {
                let kind = d.below(KINDS);
                step(&mut room.0[i], &mut d, kind, tag);
                if !d.one_in(4) {
                    room.look(i);
                }
            }
            5 => {
                let redo = d.one_in(3);
                room.undo(i, redo);
            }
            6 | 7 if i > 0 => drop(room.up(i)),
            _ if i > 0 => {
                for _ in 0..d.below(4) {
                    room.down(i);
                }
            }
            _ => room.look(0),
        }
    }
    room.quiet();
}

/// Every list of a map has as many entries in all copies: nobody's were
/// taken out.
pub fn lists() -> [List; 16] {
    List::ALL
}
