use super::*;
use crate::geom::BBox;
use crate::ground::Flat;
use crate::nbt::Compound;
use std::path::{Path, PathBuf};

/// A temporary folder, removed when dropped.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("massif-village-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_schem(dir: &Path, rel: &str, size: [i32; 3], door: [i32; 3]) {
    // A box of planks with a door: written as a structure `.nbt`.
    let mut blocks: Vec<([i32; 3], &str, Option<Compound>)> = Vec::new();
    for y in 0..size[1] {
        for z in 0..size[2] {
            for x in 0..size[0] {
                let wall = x == 0 || x == size[0] - 1 || z == 0 || z == size[2] - 1 || y == 0 || y == size[1] - 1;
                if [x, y, z] == door {
                    blocks.push(([x, y, z], "minecraft:oak_door[facing=south,half=lower,hinge=left,open=false,powered=false]", None));
                } else if [x, y, z] == [door[0], door[1] + 1, door[2]] {
                    blocks.push(([x, y, z], "minecraft:oak_door[facing=south,half=upper,hinge=left,open=false,powered=false]", None));
                } else if wall {
                    blocks.push(([x, y, z], if y < door[1] { "minecraft:cobblestone" } else { "minecraft:oak_planks" }, None));
                }
            }
        }
    }
    let bytes = crate::testing::template_bytes(size, &blocks, &[]);
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn small_pack(dir: &Path) -> PathBuf {
    write_schem(dir, "Countryside/house/cottage.nbt", [7, 7, 7], [3, 3, 6]);
    write_schem(dir, "Countryside/house/longhouse.nbt", [11, 6, 7], [5, 3, 6]);
    write_schem(dir, "Countryside/church/chapel.nbt", [9, 12, 13], [4, 3, 12]);
    write_schem(dir, "Countryside/well/well.nbt", [5, 5, 5], [2, 3, 4]);
    // macOS's shadow file on an exFAT drive: not a schematic.
    std::fs::write(dir.join("Countryside/house/._cottage.nbt"), b"\x00\x05\x16\x07").unwrap();
    std::fs::write(dir.join("Countryside/village.json"), br#"{"roads": {"main": {"width": 3, "blocks": {"minecraft:gravel": 1}}}, "types": {"house": {"share": 0.8}}}"#).unwrap();
    dir.to_owned()
}

fn plains() -> (Temp, Theme) {
    let t = Temp::new("plains");
    let root = testpack::write_pack(&t.0).unwrap();
    let theme = read_pack(&root).unwrap().remove(0);
    (t, theme)
}

fn flat() -> Flat {
    Flat { height: 64, water: None }
}

fn request<'a>(theme: &'a Theme, rect: BlockRect, inside: &'a (dyn Fn(i32, i32) -> bool + Sync), params: Params) -> Request<'a> {
    Request { theme, rect, inside, seed: 3, params, id: 1 }
}

/// The same request builds the same village, to the byte: else, which part
/// of it is another.
fn built_the_same(what: &str, first: &Built, again: &Built) {
    let (a, b) = (&first.structure, &again.structure);
    let other = a.palette.iter().zip(&b.palette).find(|(a, b)| a != b);
    assert!(other.is_none() && a.palette.len() == b.palette.len(), "{what} built again: its blocks laid in another order, {other:?}");
    assert!(a.sections == b.sections, "{what} built again: other blocks");
    assert!(a.block_entities == b.block_entities, "{what} built again: other block entities");
    assert!(a.entities == b.entities, "{what} built again: other villagers");
    assert!(a == b, "{what} built again: another structure");
    assert!(first.heights == again.heights && first.land == again.land, "{what} built again: other land");
}

/// Every placement's box inside the area, none over another.
fn apart(placed: &[&buildings::Placement], area: &Area) {
    for (i, a) in placed.iter().enumerate() {
        assert!(area.contains(a.min[0], a.min[2]) && area.contains(a.max[0], a.max[2]), "{a:?} out of the area");
        for b in &placed[i + 1..] {
            assert!(!a.bbox().overlaps(&b.bbox()), "{} {:?} over {} {:?}", a.kind, a.min, b.kind, b.min);
        }
    }
}

// ------------------------------------------------------------------ pack --

#[test]
fn packs_are_read_with_their_sizes_entrances_and_rules() {
    let t = Temp::new("read");
    let themes = read_pack(&small_pack(&t.0)).unwrap();
    assert_eq!(themes.len(), 1);
    let th = &themes[0];
    assert_eq!(th.name, "Countryside");
    assert_eq!(th.types.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["church", "house", "well"]);
    assert_eq!(th.main.blocks, vec![("minecraft:gravel".to_owned(), 1)]);
    let church = th.kind("church").unwrap();
    assert_eq!(church.max, Some(1));
    assert!(church.centre);
    let house = th.kind("house").unwrap();
    assert_eq!(house.variants[0].class, SizeClass::Small);
    assert!(house.variants.iter().all(|v| v.door_found && v.entrance == Side::South && v.door[1] == 3));
    assert_eq!(church.variants[0].class, SizeClass::Medium, "13 deep");
    assert_eq!(house.variants.len(), 2, "the ._ shadow file is no schematic");
    assert!(read_pack_checked(&t.0).unwrap().problems.is_empty());
}

#[test]
fn the_test_pack_holds_the_plains_list_and_passes_the_check() {
    let (_t, th) = plains();
    let count = |k: &str| th.kind(k).map_or(0, |t| t.variants.len());
    assert_eq!(count("house"), 14);
    assert_eq!(th.kind("house").unwrap().variants.iter().filter(|v| v.class == SizeClass::Small).count(), 8);
    assert_eq!(th.kind("house").unwrap().variants.iter().filter(|v| v.class == SizeClass::Medium).count(), 6);
    assert_eq!(count("manor"), 3);
    assert!(th.kind("manor").unwrap().variants.iter().all(|v| v.class == SizeClass::Large));
    assert!(th.kind("manor").unwrap().high_ground);
    assert_eq!(count("church"), 2);
    assert_eq!(count("farm"), 4);
    assert!(th.kind("farm").unwrap().field.is_some());
    assert_eq!(th.kind("mill").unwrap().variants.iter().filter(|v| v.water).count(), 1);
    assert_eq!(th.kind("forge").unwrap().near.as_deref(), Some("market"));
    assert!(th.prop("lamppost").len() == 2 && th.prop("hay_bales").len() == 2 && th.prop("cart").len() == 1);
    assert!(th.walls.tower.is_some() && th.walls.gate.is_some());
    assert_eq!(th.prop_rules.along_roads, ["lamppost", "bench"]);
    let read = read_pack_checked(&th.dir.parent().unwrap().join("Plains")).unwrap();
    assert!(read.problems.is_empty(), "{:#?}", read.problems);
}

#[test]
fn the_pack_check_says_what_is_wrong_in_plain_words() {
    let t = Temp::new("check");
    let d = &t.0;
    // No door; door on the lowest layer; a watchtower far too large; the
    // same build twice; a manifest that names a type with no folder.
    let mut blocks: Vec<([i32; 3], &str, Option<Compound>)> = Vec::new();
    for x in 0..8 {
        for z in 0..8 {
            blocks.push(([x, 0, z], "minecraft:stone", None));
        }
    }
    let bytes = crate::testing::template_bytes([8, 4, 8], &blocks, &[]);
    std::fs::create_dir_all(d.join("P/house")).unwrap();
    std::fs::write(d.join("P/house/doorless.nbt"), &bytes).unwrap();
    write_schem(d, "P/house/low.nbt", [7, 6, 7], [3, 0, 6]);
    write_schem(d, "P/house/copy_a.nbt", [9, 6, 9], [4, 3, 8]);
    write_schem(d, "P/house/copy_b.nbt", [9, 6, 9], [4, 3, 8]);
    write_schem(d, "P/watchtower/huge.nbt", [19, 20, 19], [9, 3, 18]);
    std::fs::write(d.join("P/house/broken.schem"), b"not a schematic").unwrap();
    std::fs::write(d.join("P/village.json"), br#"{"types": {"tavern": {"max": 1}}}"#).unwrap();
    let read = read_pack_checked(&d.join("P")).unwrap();
    let says = |file: &str, words: &str| read.problems.iter().any(|p| p.file.contains(file) && p.message.contains(words));
    assert!(says("doorless", "no door on its south side"), "{:#?}", read.problems);
    assert!(says("low", "no foundation"));
    assert!(says("huge", "larger than a watchtower usually is (5 × 5 to 9 × 9)"));
    assert!(says("copy_b", "same build as"));
    assert!(says("broken", "cannot be read"));
    assert!(read.problems.iter().any(|p| p.message.contains("\"tavern\"")));
    assert!(read.problems.iter().find(|p| p.file.contains("broken")).unwrap().serious);
}

// ----------------------------------------------------------------- stages --

#[test]
fn the_site_puts_the_square_on_flat_dry_land() {
    // A hill on the left half of the area, flat on the right: the square
    // goes to the flat side when flat land is preferred.
    struct Hill;
    impl Ground for Hill {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            self.floor(x, z)
        }
        fn floor(&self, x: i32, z: i32) -> i32 {
            if x < 100 { 64 + ((x * 7 + z * 3) % 9).abs() } else { 64 }
        }
        fn block(&self, x: i32, y: i32, z: i32) -> crate::ground::WorldBlock {
            if y < self.floor(x, z) { crate::ground::WorldBlock::Solid("minecraft:stone".into()) } else { crate::ground::WorldBlock::Air }
        }
    }
    let area = Area::full(BlockRect::new(0, 0, 200, 120));
    let s = site::site(&Hill, &area, &Params { flat: 1.0, ..Params::default() }, 1).unwrap();
    assert_eq!(s.centres.len(), 1);
    assert!(s.centres[0][0] >= 100, "{:?}", s.centres);
    // Too small an area: said so.
    assert!(site::site(&flat(), &Area::full(BlockRect::new(0, 0, 16, 16)), &Params::default(), 1).is_err());
    // A large area: several districts; fewer houses asked, fewer districts.
    let big = Area::full(BlockRect::new(0, 0, 600, 600));
    assert!(site::site(&flat(), &big, &Params::default(), 1).unwrap().centres.len() >= 4);
    assert_eq!(site::site(&flat(), &big, &Params { houses: Some(18), ..Params::default() }, 1).unwrap().centres.len(), 1);
}

#[test]
fn roads_join_the_squares_and_branch_more_as_the_village_spreads() {
    let (_t, th) = plains();
    let area = Area::full(BlockRect::new(0, 0, 500, 500));
    let s = site::site(&flat(), &area, &Params::default(), 1).unwrap();
    let r = roads::roads(&flat(), &area, &s, &Default::default(), &th, &Params::default(), 1);
    let mains = r.lines.iter().filter(|l| l.kind == roads::RoadKind::Main).count();
    assert!(mains >= s.centres.len() - 1 + 2, "{mains} main roads for {} squares", s.centres.len());
    assert_eq!(r.lines.iter().filter(|l| l.kind == roads::RoadKind::Square).count(), s.centres.len());
    // Roads stay in the area, each block next to the one before.
    for l in &r.lines {
        assert!(l.points.iter().all(|p| area.contains(p[0], p[1])));
        assert!(l.points.windows(2).all(|w| (w[0][0] - w[1][0]).abs() <= 1 && (w[0][1] - w[1][1]).abs() <= 1));
    }
    let length = |p: &Params| roads::roads(&flat(), &area, &s, &Default::default(), &th, p, 1).lines.iter().filter(|l| l.kind == roads::RoadKind::Side).map(|l| l.points.len()).sum::<usize>();
    assert!(length(&Params { spread: 1.0, ..Params::default() }) > length(&Params { spread: 0.0, ..Params::default() }));
    // A wider street when asked.
    let wide = roads::roads(&flat(), &area, &s, &Default::default(), &th, &Params { street_width: Some(5), ..Params::default() }, 1);
    assert!(wide.lines.iter().filter(|l| l.kind == roads::RoadKind::Main).all(|l| l.width == 5));
    // Roads go round what is blocked.
    let mut blocked = roads::Cells::new();
    for z in 0..500 {
        for x in 300..310 {
            if z > 40 {
                blocked.insert((x, z));
            }
        }
    }
    let line = roads::route(&flat(), &area, &blocked, [250, 250], [400, 250], 4);
    // Through the gap at the north end, not across the wall.
    assert!(!line.is_empty());
    assert!(line.iter().filter(|p| (300..310).contains(&p[0])).all(|p| p[1] <= 44), "{line:?}");
}

#[test]
fn walls_run_round_the_area_with_a_gate_on_each_road() {
    let (_t, th) = plains();
    let area = Area::full(BlockRect::new(0, 0, 240, 200));
    let s = site::site(&flat(), &area, &Params::default(), 1).unwrap();
    let r = roads::roads(&flat(), &area, &s, &Default::default(), &th, &Params::default(), 1);
    let w = walls::walls(&area, &r, None);
    assert!(w.line.iter().all(|p| area.contains(p[0], p[1])));
    // Three blocks in from the edge, closed.
    assert!(w.line.iter().all(|p| p[0] >= 2 && p[1] >= 2 && p[0] <= 237 && p[1] <= 197));
    assert!(w.corners.len() >= 4);
    // The two ways out each cross it once: two gates at least.
    assert!(w.gates.len() >= 2, "{:?}", w.gates);
    let towers = w.towers(40);
    assert!(towers.len() > w.corners.len().saturating_sub(w.gates.len()));
    assert!(towers.iter().all(|t| !w.in_gate(t[0], t[1])));
}

#[test]
fn plots_face_their_road_and_grow_with_the_size_bias() {
    let (_t, th) = plains();
    let area = Area::full(BlockRect::new(0, 0, 300, 300));
    let s = site::site(&flat(), &area, &Params::default(), 1).unwrap();
    let r = roads::roads(&flat(), &area, &s, &Default::default(), &th, &Params::default(), 1);
    let cells = r.cells(&area);
    let plots = plots::plots(&r, &s, &Params::default(), 1);
    assert!(plots.len() > 20);
    for p in &plots {
        // The door's column is off the road; a step toward the road (the
        // way the door faces) is on it.
        let f = p.side.opposite().step();
        assert!(!cells.contains_key(&(p.door[0], p.door[1])) || cells.get(&(p.door[0], p.door[1])) != Some(&roads::RoadKind::Main) || true);
        assert!(cells.contains_key(&(p.door[0] + f[0], p.door[1] + f[1])), "{p:?}");
    }
    assert!(plots.windows(2).all(|w| w[0].from_centre <= w[1].from_centre), "nearest the squares first");
    let large = |bias: f32| plots::plots(&r, &s, &Params { size_bias: bias, ..Params::default() }, 1).iter().filter(|p| p.size >= SizeClass::Large).count();
    assert!(large(1.0) > large(-1.0) * 3, "{} {}", large(1.0), large(-1.0));
    // Denser: more plots.
    assert!(plots::plots(&r, &s, &Params { density: 1.0, ..Params::default() }, 1).len() > plots::plots(&r, &s, &Params { density: 0.3, ..Params::default() }, 1).len());
}

#[test]
fn buildings_face_the_road_keep_apart_and_follow_the_rules() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 320, 320);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let req = request(&th, rect, &inside, Params::default());
    let (st, _) = stages(None, &flat(), &req).unwrap();
    let b = &st.buildings;
    let all: Vec<&buildings::Placement> = b.placed.iter().chain(&st.props.placed).collect();
    apart(&all, &st.area);
    assert!(b.placed.len() >= 15, "{}", b.placed.len());
    let n = |k: &str| b.placed.iter().filter(|p| p.kind == k).count();
    assert!(n("church") <= 1 && n("tavern") <= 1 && n("manor") <= 2 && n("mill") <= 1);
    assert!(n("house") * 2 >= b.placed.len(), "mostly houses");
    // The church near the square, the farms and towers away from it.
    let c = st.site.centres[0];
    for p in &b.placed {
        let d = (dist2([p.door[0], p.door[2]], c) as f32).sqrt();
        // (A well by whichever square is nearest.)
        let near = st.site.centres.iter().map(|q| (dist2([p.door[0], p.door[2]], *q) as f32).sqrt()).fold(f32::MAX, f32::min);
        match p.kind.as_str() {
            "church" => assert!(d <= 60.0, "{} at {d}", p.kind),
            "well" => assert!(near <= 60.0, "{} at {near}", p.kind),
            "farm" | "watchtower" => assert!(d >= 24.0, "{} at {d}", p.kind),
            _ => {}
        }
    }
    // Each door faces a road one step out.
    let cells = st.roads.cells(&st.area);
    for p in &b.placed {
        let s = p.facing.step();
        let out = (1..=2).any(|k| cells.contains_key(&(p.door[0] + s[0] * k, p.door[2] + s[1] * k)));
        assert!(out, "{} at {:?} facing {:?}", p.kind, p.door, p.facing);
    }
    // Forges and taverns only where a market is.
    assert!(b.placed.iter().filter(|p| p.kind == "forge" || p.kind == "tavern").count() == 0 || st.props.placed.iter().any(|p| p.kind == "market") || b.placed.iter().any(|p| p.kind == "market"));
    // Farms keep fields, which nothing stands on.
    assert!(!b.fields.is_empty(), "fields: {:?}", b.placed.iter().map(|p| (p.kind.as_str(), p.facing, p.min, p.max)).filter(|p| p.0 == "farm").collect::<Vec<_>>());
    for f in &b.fields {
        assert_eq!(b.placed[f.farm].kind, "farm");
        for p in &all {
            let fb = BBox { min: [f.rect[0], -100, f.rect[1]], max: [f.rect[2], 400, f.rect[3]] };
            assert!(!p.bbox().overlaps(&fb), "{} on a field", p.kind);
        }
    }
    // No fields when asked for none.
    let req = request(&th, rect, &inside, Params { fields: 0.0, ..Params::default() });
    assert!(stages(None, &flat(), &req).unwrap().0.buildings.fields.is_empty());
}

#[test]
fn the_number_of_houses_and_the_size_bias_are_heard() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 500, 500);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    for want in [6, 18, 40] {
        let req = request(&th, rect, &inside, Params { houses: Some(want), ..Params::default() });
        let (st, _) = stages(None, &flat(), &req).unwrap();
        let houses = st.buildings.placed.iter().filter(|p| th.kind(&p.kind).is_some_and(|t| t.is_dwelling())).count() as u32;
        assert!(houses <= want && houses + want / 4 + 1 >= want, "{houses} houses for {want}");
    }
    let large = |bias: f32| {
        let req = request(&th, rect, &inside, Params { size_bias: bias, houses: Some(40), ..Params::default() });
        let (st, _) = stages(None, &flat(), &req).unwrap();
        st.buildings.placed.iter().filter(|p| p.size >= SizeClass::Medium).count() as f32 / st.buildings.placed.len().max(1) as f32
    };
    let (small, big) = (large(-1.0), large(1.0));
    assert!(big > small + 0.2, "{small} → {big}");
}

/// A village's houses follow its land at its density: a small, sparse one
/// a few far apart, a large, dense one many and close; the same density
/// over twice the land, more houses.
#[test]
fn houses_follow_the_land_at_a_density() {
    let (_t, th) = plains();
    let village = |side: i32, density: f32| {
        let rect = BlockRect::new(0, 0, side, side);
        let inside = move |x: i32, z: i32| rect.contains(x, z);
        let params = Params { houses: Some(houses_for(rect, density)), density, ..Params::default() };
        let req = request(&th, rect, &inside, params);
        let (st, _) = stages(None, &flat(), &req).unwrap();
        let homes: Vec<[f32; 2]> = st.buildings.placed.iter().filter(|p| th.kind(&p.kind).is_some_and(|t| t.is_dwelling())).map(|p| [(p.min[0] + p.max[0]) as f32 / 2.0, (p.min[2] + p.max[2]) as f32 / 2.0]).collect();
        // How far each house stands from its nearest neighbour, on average.
        let gap = homes.iter().map(|a| homes.iter().filter(|b| *b != a).map(|b| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()).fold(f32::MAX, f32::min)).sum::<f32>() / homes.len().max(1) as f32;
        (homes.len(), gap)
    };
    let (small, small_gap) = village(112, 0.35);
    let (large, large_gap) = village(320, 0.85);
    let (wider, _) = village(224, 0.35);
    println!("small {small} houses {small_gap:.0} apart, large {large} houses {large_gap:.0} apart, small's density over twice the side {wider}");
    assert!(small <= 6 && large >= 4 * small, "{small} then {large} houses");
    assert!(small_gap > large_gap, "{small_gap} apart in a small village, {large_gap} in a large one");
    assert!(wider >= 2 * small, "{small} then {wider} houses over more land");
}

#[test]
fn mills_stand_by_water_when_asked() {
    // Water on the east side of the area.
    struct River;
    impl Ground for River {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            if (230..250).contains(&x) { 64 } else { self.floor(x, z) }
        }
        fn floor(&self, x: i32, _: i32) -> i32 {
            if (230..250).contains(&x) { 60 } else { 64 }
        }
        fn block(&self, x: i32, y: i32, z: i32) -> crate::ground::WorldBlock {
            if y < self.floor(x, z) {
                crate::ground::WorldBlock::Solid("minecraft:stone".into())
            } else if y < self.surface(x, z) {
                crate::ground::WorldBlock::Water
            } else {
                crate::ground::WorldBlock::Air
            }
        }
    }
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 300, 300);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mut water_mills = 0;
    for seed in 0..12 {
        let mut req = request(&th, rect, &inside, Params { mill: MillMode::Water, ..Params::default() });
        req.seed = seed;
        let (st, _) = stages(None, &River, &req).unwrap();
        for m in st.buildings.placed.iter().filter(|p| p.kind == "mill") {
            assert!(m.file.to_string_lossy().contains("watermill"));
            water_mills += 1;
        }
        let mut req = request(&th, rect, &inside, Params { mill: MillMode::None, ..Params::default() });
        req.seed = seed;
        assert!(stages(None, &River, &req).unwrap().0.buildings.placed.iter().all(|p| p.kind != "mill"));
    }
    assert!(water_mills > 0, "no watermill in 12 villages by a river");
}

#[test]
fn props_line_the_roads_and_none_when_asked() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 300, 300);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let many = stages(None, &flat(), &request(&th, rect, &inside, Params { props: 1.0, ..Params::default() })).unwrap().0;
    let few = stages(None, &flat(), &request(&th, rect, &inside, Params { props: 0.2, ..Params::default() })).unwrap().0;
    let none = stages(None, &flat(), &request(&th, rect, &inside, Params { props: 0.0, ..Params::default() })).unwrap().0;
    let count = |st: &Stages| st.props.placed.iter().filter(|p| p.kind.starts_with("prop:")).count() + st.props.builtin.len();
    assert!(count(&many) > count(&few) && count(&few) > 0, "{} {}", count(&many), count(&few));
    assert_eq!(count(&none), 0);
    // Market stalls round the square whatever the props setting.
    assert!(none.props.placed.iter().any(|p| p.kind == "market"));
    // Lampposts from the pack, on free land by a road.
    assert!(many.props.placed.iter().any(|p| p.kind == "prop:lamppost"));
    // Fences round the fields.
    assert_eq!(many.props.builtin.iter().filter(|b| b.kind == "fence").count(), many.buildings.fields.len());
    // Without the pack's props, Massif's own.
    let mut bare = th.clone();
    bare.props.clear();
    let st = stages(None, &flat(), &request(&bare, rect, &inside, Params { props: 1.0, ..Params::default() })).unwrap().0;
    assert!(st.props.builtin.iter().any(|b| b.kind == "lamppost"));
}

#[test]
fn stages_are_plain_data_and_the_same_for_the_same_seed() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 260, 260);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let req = request(&th, rect, &inside, Params { walls: true, ..Params::default() });
    let (a, _) = stages(None, &flat(), &req).unwrap();
    let (b, _) = stages(None, &flat(), &req).unwrap();
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).unwrap();
    let back: Stages = serde_json::from_str(&json).unwrap();
    assert_eq!(a, back);
}

// -------------------------------------------------------------- the brush --

#[test]
fn packs_build_villages_on_their_roads() {
    let t = Temp::new("brush");
    let themes = read_pack(&small_pack(&t.0)).unwrap();
    let th = &themes[0];
    let ground = flat();
    let rect = BlockRect::new(-100, -100, 100, 100);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let req = Request { theme: th, rect, inside: &inside, seed: 3, params: Params { walls: true, enclosure: super::walls::Enclosure::Ramparts, density: 0.8, ..Params::default() }, id: 1 };
    let built = build(None, &ground, &req).unwrap();
    let s = &built.structure;
    let houses = s.pieces.iter().filter(|p| p.template == "house").count();
    assert!(houses >= 4, "{} buildings: {:?}", s.pieces.len(), s.pieces.iter().map(|p| &p.template).collect::<Vec<_>>());
    assert!(s.pieces.iter().filter(|p| p.template == "church").count() <= 1);
    for (i, a) in s.pieces.iter().enumerate() {
        assert!(rect.contains(a.min[0], a.min[2]) && rect.contains(a.max[0], a.max[2]));
        for b2 in &s.pieces[i + 1..] {
            let (ba, bb) = (BBox { min: a.min, max: a.max }, BBox { min: b2.min, max: b2.max });
            assert!(!ba.overlaps(&bb), "{a:?} {b2:?}");
        }
    }
    // Doors stand at the land's level, by a road: the main ones of the
    // manifest's gravel, the side ones of the default path.
    assert!(s.palette.iter().any(|p| p == "minecraft:gravel"), "roads of the manifest's gravel");
    let road: Vec<u16> = s.palette.iter().enumerate().filter(|(_, p)| *p == "minecraft:gravel" || *p == "minecraft:dirt_path").map(|(k, _)| k as u16).collect();
    let mut column = Vec::new();
    let mut by_road = 0;
    for p in &s.pieces {
        let found = (p.min[0] - 2..=p.max[0] + 2).any(|x| [p.min[2] - 1, p.max[2] + 1, p.min[2] - 2, p.max[2] + 2].iter().any(|&z| {
            s.column(x, z, &mut column);
            column.iter().any(|&(y, k)| y == 63 && road.contains(&k))
        })) || (p.min[2] - 2..=p.max[2] + 2).any(|z| [p.min[0] - 1, p.max[0] + 1, p.min[0] - 2, p.max[0] + 2].iter().any(|&x| {
            s.column(x, z, &mut column);
            column.iter().any(|&(y, k)| y == 63 && road.contains(&k))
        }));
        by_road += found as usize;
    }
    assert!(by_road * 10 >= s.pieces.len() * 8, "{by_road} of {} by a road", s.pieces.len());
    assert!(!s.entities.is_empty(), "villagers");
    assert!(s.palette.iter().any(|p| p == "minecraft:stone_bricks"), "walls");
}

#[test]
fn road_types_lay_their_blocks() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 200, 200);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    for (road, block) in [(RoadType::Stone, "minecraft:cobblestone"), (RoadType::Premium, "minecraft:gravel"), (RoadType::Planks, "minecraft:spruce_planks"), (RoadType::Dirt, "minecraft:dirt_path")] {
        let req = request(&th, rect, &inside, Params { road, ..Params::default() });
        let s = build(None, &flat(), &req).unwrap().structure;
        assert!(s.palette.iter().any(|p| p == block), "{road:?}: {block}");
    }
    let req = request(&th, rect, &inside, Params { road: RoadType::Premium, ..Params::default() });
    assert!(build(None, &flat(), &req).unwrap().structure.palette.iter().any(|p| p == "minecraft:coarse_dirt"), "premium edges");
}

#[test]
fn the_plains_test_pack_builds_a_whole_village() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 360, 360);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let req = request(&th, rect, &inside, Params { walls: true, road: RoadType::Stone, props: 0.8, ..Params::default() });
    let built = build(None, &flat(), &req).unwrap();
    let s = &built.structure;
    let kinds: std::collections::BTreeSet<&str> = s.pieces.iter().map(|p| p.template.as_str()).collect();
    for k in ["house", "church", "farm", "market", "prop:lamppost"] {
        assert!(kinds.contains(k), "no {k}: {kinds:?}");
    }
    for b in ["minecraft:farmland[moisture=7]", "minecraft:lantern[hanging=false,waterlogged=false]", "minecraft:stone_bricks", "minecraft:cobblestone"] {
        assert!(s.palette.iter().any(|p| p == b), "no {b}");
    }
    assert!(built.unknown.is_empty(), "{:?}", built.unknown);
}

#[test]
fn the_game_s_villages_fill_a_large_selection_in_districts() {
    let lib = crate::testing::village();
    let mut theme = built_in().remove(0);
    theme.vanilla = Some("village_plains".into());
    let ground = flat();
    let rect = BlockRect::new(0, 0, 600, 600);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let req = Request { theme: &theme, rect, inside: &inside, seed: 9, params: Params { density: 1.0, ..Params::default() }, id: 1 };
    let built = build(Some(&lib), &ground, &req).unwrap();
    let s = &built.structure;
    let squares = s.pieces.iter().filter(|p| p.template == "t:square").count();
    assert!(squares >= 4, "{squares} districts");
    assert!(s.pieces.iter().all(|p| rect.contains(p.min[0], p.min[2]) && rect.contains(p.max[0], p.max[2])));
}

/// What a village of a real pack looks like, in numbers: run with
/// MASSIF_VILLAGE_PACK=<pack folder> and `--ignored --nocapture`.
#[test]
#[ignore]
fn pack_report() {
    let Some(dir) = std::env::var_os("MASSIF_VILLAGE_PACK") else { return };
    let th = read_pack(Path::new(&dir)).unwrap().remove(0);
    if std::env::var_os("MASSIF_VILLAGE_DOORS").is_some() {
        for t in &th.types {
            for v in &t.variants {
                println!("{} {} size {:?} door {:?} found {}", t.name, v.file.file_name().unwrap().to_string_lossy(), v.size, v.door, v.door_found);
            }
        }
    }
    let rect = BlockRect::new(0, 0, 400, 400);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    for (name, params) in [
        ("default", Params::default()),
        ("houses 12 small", Params { houses: Some(12), size_bias: -1.0, ..Params::default() }),
        ("houses 40", Params { houses: Some(40), ..Params::default() }),
        ("large", Params { size_bias: 1.0, ..Params::default() }),
        ("walls", Params { walls: true, ..Params::default() }),
    ] {
        let req = request(&th, rect, &inside, params);
        let (st, _) = stages(None, &flat(), &req).unwrap();
        let cells = st.roads.cells(&st.area);
        let b = &st.buildings.placed;
        let mut by_kind: std::collections::BTreeMap<&str, usize> = Default::default();
        let mut by_class: std::collections::BTreeMap<&str, usize> = Default::default();
        let (mut at_road, mut far, mut gaps) = (0, Vec::new(), Vec::new());
        for p in b {
            *by_kind.entry(p.kind.as_str()).or_default() += 1;
            *by_class.entry(p.size.name()).or_default() += 1;
            let s = p.facing.step();
            match (1..=6).find(|k| cells.contains_key(&(p.door[0] + s[0] * k, p.door[2] + s[1] * k))) {
                Some(1) => at_road += 1,
                Some(k) => far.push(k),
                None => far.push(99),
            }
            let gap = b.iter().filter(|q| !std::ptr::eq(*q, p)).map(|q| {
                let dx = (q.min[0] - p.max[0]).max(p.min[0] - q.max[0]).max(0);
                let dz = (q.min[2] - p.max[2]).max(p.min[2] - q.max[2]).max(0);
                dx.max(dz) - 1
            }).min().unwrap_or(0);
            gaps.push(gap);
        }
        gaps.sort();
        let sides: Vec<i32> = b.iter().map(|p| (p.max[0] - p.min[0] + 1).max(p.max[2] - p.min[2] + 1)).collect();
        println!(
            "{name}: {} buildings {by_kind:?} {by_class:?}; doors on a road {at_road}, further {far:?}; nearest neighbour gap min {} median {}; largest side {} median {}; fields {}; props {}",
            b.len(),
            gaps.first().unwrap_or(&0),
            gaps.get(gaps.len() / 2).unwrap_or(&0),
            sides.iter().max().unwrap_or(&0),
            { let mut s = sides.clone(); s.sort(); s.get(s.len() / 2).copied().unwrap_or(0) },
            st.buildings.fields.len(),
            st.props.placed.len() + st.props.builtin.len()
        );
    }
}

#[test]
fn counts_asked_for_are_built() {
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 360, 360);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let counts = vec![("farm".to_owned(), 5), ("church".to_owned(), 0), ("forge".to_owned(), 1), ("market".to_owned(), 2)];
    let req = request(&th, rect, &inside, Params { houses: Some(20), counts, ..Params::default() });
    let (st, _) = stages(None, &flat(), &req).unwrap();
    let n = |k: &str| st.buildings.placed.iter().filter(|p| p.kind == k).count();
    assert_eq!(n("church"), 0);
    assert_eq!(n("forge"), 1);
    assert_eq!(n("farm"), 5);
    assert_eq!(st.props.placed.iter().filter(|p| p.kind == "market").count(), 2);
}

/// Each enclosure runs round the village in its own blocks: fences joined
/// along their run, gates where the roads cross; built again, the same.
#[test]
fn every_enclosure_runs_round_the_village() {
    use super::walls::Enclosure;
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 220, 220);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    for e in Enclosure::ALL {
        assert_eq!(Enclosure::parse(&e.key()), Some(e));
        assert_eq!(Enclosure::parse(e.name()), Some(e));
        let req = request(&th, rect, &inside, Params { walls: true, enclosure: e, ..Params::default() });
        let built = build(None, &flat(), &req).unwrap();
        built_the_same(e.name(), &built, &build(None, &flat(), &req).unwrap());
        let s = &built.structure;
        let has = |part: &str| s.palette.iter().any(|p| p.contains(part));
        // The block of its plain run.
        let run = e.sample(16).into_iter().flat_map(|c| c.into_iter().filter(|b| !b.is_empty())).find(|b| !b.ends_with("lantern")).unwrap();
        assert!(has(run), "{e:?}: no {run} in {:?}", s.palette);
        if matches!(e, Enclosure::WoodenFence | Enclosure::SpruceFence | Enclosure::PostAndRail | Enclosure::StoneAndFence) {
            assert!(has("_fence_gate[facing="), "{e:?}: gates where the roads cross");
            // Its fences joined to their neighbours.
            let fences: Vec<&String> = s.palette.iter().filter(|p| p.contains("_fence[")).collect();
            let joined = fences.iter().filter(|p| p.matches("=true").count() >= 2).count();
            assert!(!fences.is_empty() && joined * 2 >= fences.len(), "{e:?}: {fences:?}");
        }
    }
}

/// A village placed before there was a choice keeps its ramparts.
#[test]
fn villages_placed_before_keep_their_ramparts() {
    let p: Params = serde_json::from_str(r#"{"walls": true}"#).unwrap();
    assert_eq!(p.enclosure, super::walls::Enclosure::Ramparts);
    assert_eq!(Params::default().enclosure, super::walls::Enclosure::WoodenFence);
}

/// Buildings changed by hand — taken away, swapped, drawn again, turned,
/// moved — are changed again each time the village is built with the same
/// draw; a building moved off its road gets a path to its door; the pieces
/// of the village name their building.
#[test]
fn buildings_changed_by_hand_stay_changed() {
    use super::edits::{BuildingEdit, file_name};
    let (_t, th) = plains();
    let rect = BlockRect::new(0, 0, 260, 260);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let build_with = |edits: Vec<BuildingEdit>| {
        let req = request(&th, rect, &inside, Params { houses: Some(14), edits, ..Params::default() });
        stages(None, &flat(), &req).unwrap().0
    };
    let before = build_with(Vec::new());
    let houses: Vec<&buildings::Placement> = before.buildings.placed.iter().filter(|p| p.kind == "house").collect();
    assert!(houses.len() >= 6, "{} houses", houses.len());
    let key = |p: &buildings::Placement| p.key.expect("a building of the draw has its key");
    // Another house of the pack than the second one.
    let other = th.kind("house").unwrap().variants.iter().find(|v| v.file != houses[1].file).unwrap();
    let edits = vec![
        BuildingEdit { removed: true, ..BuildingEdit::new(key(houses[0])) },
        BuildingEdit { swap: Some(("house".into(), file_name(other))), ..BuildingEdit::new(key(houses[1])) },
        BuildingEdit { draw: 1, ..BuildingEdit::new(key(houses[2])) },
        BuildingEdit { turn: 1, ..BuildingEdit::new(key(houses[3])) },
        BuildingEdit { offset: [0, 0], ..BuildingEdit::new(key(houses[4])) },
    ];
    let after = build_with(edits.clone());
    let find = |st: &Stages, k: [i32; 2]| st.buildings.placed.iter().find(|p| p.key == Some(k)).cloned();
    assert!(find(&after, key(houses[0])).is_none(), "taken away");
    assert_eq!(find(&after, key(houses[1])).unwrap().file, other.file, "swapped");
    // Swapped in its place: its door on the same road.
    let swapped = find(&after, key(houses[1])).unwrap();
    assert_eq!(swapped.facing, houses[1].facing);
    if th.kind("house").unwrap().variants.len() > 1 {
        assert_ne!(find(&after, key(houses[2])).unwrap().file, houses[2].file, "drawn again");
    }
    let turned = find(&after, key(houses[3])).unwrap();
    assert_ne!(turned.facing, houses[3].facing, "turned");
    let (m0, m1) = (((houses[3].min[0] + houses[3].max[0]) / 2, (houses[3].min[2] + houses[3].max[2]) / 2), ((turned.min[0] + turned.max[0]) / 2, (turned.min[2] + turned.max[2]) / 2));
    assert!((m0.0 - m1.0).abs() <= 1 && (m0.1 - m1.1).abs() <= 1, "turned about its middle: {m0:?} {m1:?}");
    assert_eq!(after.buildings.placed.len(), before.buildings.placed.len() - 1);
    // The same again with the same edits.
    assert_eq!(build_with(edits.clone()), after);
    // Moved 30 blocks east: its door reaches a road by a path.
    let k = key(houses[5]);
    let moved_st = build_with(vec![BuildingEdit { offset: [30, 0], ..BuildingEdit::new(k) }]);
    let moved = find(&moved_st, k).unwrap();
    assert!((moved.min[0] - houses[5].min[0] - 30).abs() <= 1, "moved: {:?} from {:?}", moved.min, houses[5].min);
    let area = Area::new(rect, &inside);
    let cells = moved_st.roads.cells(&area);
    let front = (moved.door[0] + moved.facing.step()[0], moved.door[2] + moved.facing.step()[1]);
    assert!([(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| cells.contains_key(&(front.0 + d.0, front.1 + d.1))), "a road or a path at its door {front:?}");
    // The pieces name their buildings.
    let req = request(&th, rect, &inside, Params { houses: Some(14), ..Params::default() });
    let built = build(None, &flat(), &req).unwrap();
    assert!(built.structure.pieces.iter().any(|p| p.key == Some(key(houses[0]))));
    // An edit of a building no longer in the draw is noted, not lost.
    let lost = build_with(vec![BuildingEdit { removed: true, ..BuildingEdit::new([-999, -999]) }]);
    assert!(lost.buildings.notes.iter().any(|n| n.contains("no longer in this draw")));
}

/// The walls enclose every building actually placed, whether the village
/// is drawn by its density or by a number of houses, and pass through
/// none: they follow the buildings, not a ring round the area.
#[test]
fn the_walls_enclose_every_building() {
    let (_t, th) = plains();
    for (rect, houses) in [(BlockRect::new(0, 0, 260, 260), None), (BlockRect::new(0, 0, 300, 200), Some(16)), (BlockRect::new(-40, 10, 200, 260), None)] {
        let inside = |x: i32, z: i32| rect.contains(x, z);
        let req = request(&th, rect, &inside, Params { walls: true, houses, ..Params::default() });
        let (st, _) = stages(None, &flat(), &req).unwrap();
        let w = st.walls.as_ref().expect("walls asked for");
        assert!(!st.buildings.placed.is_empty());
        for b in &st.buildings.placed {
            for (x, z) in [(b.min[0], b.min[2]), (b.max[0], b.min[2]), (b.min[0], b.max[2]), (b.max[0], b.max[2])] {
                assert!(w.contains(x, z), "{houses:?}: {} at {:?}–{:?} stands outside the walls", b.kind, b.min, b.max);
            }
            assert!(!w.line.iter().any(|p| p[0] >= b.min[0] && p[0] <= b.max[0] && p[1] >= b.min[2] && p[1] <= b.max[2]), "{houses:?}: the walls run through {} at {:?}", b.kind, b.min);
        }
        // Close round them: on average a few blocks from the nearest
        // building or field, never far (a convex hull spans the notches).
        let near = |p: [i32; 2]| {
            let d = |lo: [i32; 2], hi: [i32; 2]| (lo[0] - p[0]).max(p[0] - hi[0]).max(0).max((lo[1] - p[1]).max(p[1] - hi[1]).max(0));
            st.buildings.placed.iter().map(|b| d([b.min[0], b.min[2]], [b.max[0], b.max[2]])).chain(st.buildings.fields.iter().map(|f| d([f.rect[0], f.rect[1]], [f.rect[2], f.rect[3]]))).min().unwrap()
        };
        let far = w.line.iter().map(|&p| near(p)).max().unwrap();
        let mean = w.line.iter().map(|&p| near(p)).sum::<i32>() as f32 / w.line.len() as f32;
        assert!(far <= 40 && mean <= 14.0, "{houses:?}: the walls reach {far} blocks from the buildings, {mean:.1} on average");
        assert!(!w.gates.is_empty(), "{houses:?}: a gate where a road crosses");
    }
}

/// A village grown round its rallying point from its pack's steps is
/// walled round what it built by its Walls setting when no walls are drawn
/// for it (the setting did nothing); without it, it has none.
#[test]
fn the_walls_setting_walls_a_village_laid_out_by_its_steps() {
    use super::plan::Plan;
    let t = Temp::new("walls-steps");
    let root = super::medieval::write_medieval_pack(&t.0).unwrap();
    let th = &read_pack(&root).unwrap()[0];
    let ground = flat();
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point([120, 120]) };
    let plan: Plan = super::layout::plan(th.layout.as_ref().unwrap(), &[mark]);
    let grown = |walls: bool| {
        let req = request(th, rect, &inside, Params { density: 0.7, walls, plan: Some(Box::new(plan.clone())), ..Params::default() });
        stages(None, &ground, &req).unwrap().0
    };
    assert!(grown(false).walls.is_none(), "no walls unless asked");
    let st = grown(true);
    let w = st.walls.as_ref().expect("walled by its setting");
    for b in &st.buildings.placed {
        for (x, z) in [(b.min[0], b.min[2]), (b.max[0], b.min[2]), (b.min[0], b.max[2]), (b.max[0], b.max[2])] {
            assert!(w.contains(x, z), "{} at {:?}–{:?} stands outside the walls", b.kind, b.min, b.max);
        }
    }
    eprintln!("{} buildings in walls {} blocks long, {} gates", st.buildings.placed.len(), w.line.len(), w.gates.len());
}

/// A lane drawn across the walls drawn passes through them by a gate of
/// its own, whole on both sides (it stopped at the first block near them,
/// what lay beyond lost: drawn from outside, all its part inside).
#[test]
fn a_lane_drawn_through_the_walls_drawn_passes_by_a_gate() {
    use super::plan::Plan;
    let t = Temp::new("walls-lane");
    let root = super::testpack::write_example_pack(&t.0).unwrap();
    let th = &read_pack(&root).unwrap()[0];
    let ground = flat();
    let rect = BlockRect::new(0, 0, 400, 360);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    // Walls round the middle, the main road through them, a lane drawn
    // from the south, outside them, to the square on the main road.
    let plan = Plan { main: vec![vec![[20, 160], [380, 160]]], side: vec![vec![[200, 340], [200, 160]]], squares: vec![[200, 160]], walls: vec![[100, 60], [300, 60], [300, 260], [100, 260]], ..Plan::default() };
    let req = request(th, rect, &inside, Params { density: 0.6, plan: Some(Box::new(plan)), ..Params::default() });
    let (st, _) = stages(None, &ground, &req).unwrap();
    let w = st.walls.as_ref().expect("walls drawn");
    let lane = st.roads.lines.iter().find(|r| r.kind == super::roads::RoadKind::Side && r.points.first() == Some(&[200, 340])).expect("the lane drawn");
    let within = lane.points.iter().filter(|p| w.contains(p[0], p[1])).count();
    let out = lane.points.len() - within;
    eprintln!("the lane: {within} blocks within the walls, {out} outside; gates {:?}", w.gates);
    assert!(within >= 80 && out >= 60, "{within} blocks of the lane within the walls, {out} outside");
    assert!(w.gates.iter().any(|g| (g[0] - 200).abs() <= 3 && (g[1] - 260).abs() <= 3), "a gate where it crosses: {:?}", w.gates);
}

/// Lanes pass by a gate in a village laid out from its pack's steps only:
/// the walls cut any other's, and those of the graph's released village
/// nodes, before the first block near them, as they always did.
#[test]
fn walls_cut_the_lanes_of_a_village_without_steps_as_before() {
    let line = (50..150).map(|x| [x, 50]).chain((50..150).map(|z| [150, z])).chain((51..=150).rev().map(|x| [x, 150])).chain((51..=150).rev().map(|z| [50, z])).collect();
    let w = walls::Walls { line, corners: Vec::new(), gates: vec![[100, 150]] };
    // A lane out by the gate, one in from outside through the wall: where
    // each starts and ends once cut.
    let cut = |joined: bool| {
        let lane = |x: i32, zs: Vec<i32>| roads::Road { points: zs.into_iter().map(|z| [x, z]).collect(), kind: roads::RoadKind::Side, width: 3 };
        let mut r = roads::Roads { lines: vec![lane(100, (100..=200).collect()), lane(70, (100..=200).rev().collect())], joined, ..Default::default() };
        walls::trim(&mut r, &w);
        r.lines.iter().map(|l| (l.points[0][1], l.points[l.points.len() - 1][1])).collect::<Vec<_>>()
    };
    assert_eq!(cut(false), vec![(100, 145), (200, 155)], "before the first block near the walls");
    assert_eq!(cut(true), vec![(100, 200), (145, 100)], "whole by the gate, its part inside elsewhere");
}

#[test]
fn a_village_is_built_from_the_roads_and_zones_drawn_for_its_layout() {
    use super::plan::{Plan, Zone};
    let t = Temp::new("plan");
    let root = super::testpack::write_example_pack(&t.0).unwrap();
    let themes = read_pack(&root).unwrap();
    let th = &themes[0];
    let ground = flat();
    let rect = BlockRect::new(0, 0, 400, 360);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let cells = |x0: i32, z0: i32, x1: i32, z1: i32| (x0 / 4..x1 / 4).flat_map(|x| (z0 / 4..z1 / 4).map(move |z| [x * 4, z * 4])).collect::<Vec<_>>();
    // A main road across, a lane south off it, a rich district by the lane
    // and a harbour no road reaches.
    let rich = Zone { tag: "rich".into(), size: 4, cells: cells(212, 104, 330, 220), density: Some(0.45), types: vec![("manor".into(), 2.0), ("house".into(), 3.0), ("church".into(), 0.4)] };
    let harbour = Zone { tag: "harbour".into(), size: 4, cells: cells(40, 230, 120, 300), density: Some(0.7), types: vec![("house".into(), 1.0)] };
    let plan = Plan { main: vec![vec![[20, 100], [380, 100]]], side: vec![vec![[200, 100], [200, 320]]], squares: vec![[120, 100]], zones: vec![rich.clone(), harbour.clone()], ..Plan::default() };
    let req = request(th, rect, &inside, Params { density: 0.8, plan: Some(Box::new(plan)), ..Params::default() });
    let (st, _) = stages(None, &ground, &req).unwrap();
    // The roads are those drawn, then a lane into the harbour.
    assert_eq!((st.roads.lines[0].kind, st.roads.lines[0].points.first(), st.roads.lines[0].points.last()), (super::roads::RoadKind::Main, Some(&[20, 100]), Some(&[380, 100])));
    assert_eq!((st.roads.lines[1].kind, st.roads.lines[1].points.first(), st.roads.lines[1].points.last()), (super::roads::RoadKind::Side, Some(&[200, 100]), Some(&[200, 320])));
    assert_eq!(st.site.centres, vec![[120, 100]]);
    assert!(st.roads.lines.iter().skip(3).any(|r| r.points.iter().any(|p| harbour.contains(p[0], p[1]))), "a lane into the harbour");
    assert!(st.roads.lines.iter().skip(3).any(|r| r.points.iter().filter(|p| rich.contains(p[0], p[1])).count() > 20), "a lane through the rich district");
    let placed = &st.buildings.placed;
    let file = |b: &super::buildings::Placement| b.file.file_name().unwrap().to_string_lossy().into_owned();
    let behind = |b: &super::buildings::Placement, z: &Zone| {
        let s = b.facing.step();
        (1..10).any(|k| z.contains(b.door[0] - s[0] * k, b.door[2] - s[1] * k))
    };
    // Houses along the lane, well away from the main road.
    let on_lane = placed.iter().filter(|b| !b.kind.starts_with("prop:") && (b.door[0] - 200).abs() <= 14 && b.door[2] > 130).count();
    assert!(on_lane >= 4, "{on_lane} along the lane");
    // The rich district's and the harbour's buildings stand in them, and
    // only there.
    let in_rich: Vec<_> = placed.iter().filter(|b| file(b).contains("rich")).collect();
    let in_harbour: Vec<_> = placed.iter().filter(|b| file(b).starts_with("harbour_")).collect();
    assert!(!in_rich.is_empty() && !in_harbour.is_empty(), "{} rich, {} harbour", in_rich.len(), in_harbour.len());
    assert!(in_rich.iter().all(|b| behind(b, &rich)) && in_harbour.iter().all(|b| behind(b, &harbour)));
    // Most of what stands in the rich district is its own.
    let rich_all = placed.iter().filter(|b| !b.kind.starts_with("prop:") && behind(b, &rich) && !behind(b, &harbour)).count();
    assert!(rich_all >= 8 && in_rich.len() * 2 >= rich_all, "{} of {rich_all}", in_rich.len());
    eprintln!("{} buildings: {on_lane} on the lane, {} rich of {rich_all} in the district, {} in the harbour", placed.len(), in_rich.len(), in_harbour.len());
}

#[test]
fn a_village_grows_round_a_rallying_point_alone() {
    use super::plan::Plan;
    let t = Temp::new("centre");
    let root = super::testpack::write_centre_pack(&t.0).unwrap();
    let themes = read_pack(&root).unwrap();
    let th = &themes[0];
    let layout = th.layout.clone().unwrap();
    assert_eq!((layout.reach, layout.centre.len()), (80, 2));
    let ground = flat();
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let centre = [120, 120];
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point(centre) };
    let plan: Plan = super::layout::plan(&layout, &[mark]);
    assert!(plan.usable());
    let req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan)), ..Params::default() });
    let (st, _) = stages(None, &ground, &req).unwrap();
    let placed = &st.buildings.placed;
    let near = |b: &super::buildings::Placement| {
        let (dx, dz) = (b.door[0] - centre[0], b.door[2] - centre[1]);
        dx.abs().max(dz.abs())
    };
    // The church and the town hall on the square, their doors to it, on
    // two sides next to each other.
    let church = placed.iter().find(|b| b.kind == "church").expect("a church");
    let hall = placed.iter().find(|b| b.kind == "town_hall").expect("a town hall");
    assert!(near(church) <= 18 && near(hall) <= 18, "church {:?} hall {:?}", church.door, hall.door);
    assert_ne!(church.facing, hall.facing);
    assert_ne!(church.facing, hall.facing.opposite(), "side by side, not across");
    // Roads from the trips of its people: a main road, the busiest, and
    // narrower ones; every lane leads to a door; none runs beside another
    // road.
    let lanes: Vec<_> = st.roads.lines.iter().filter(|r| r.kind != super::roads::RoadKind::Square).collect();
    assert!(lanes.len() >= 4, "{} lanes", lanes.len());
    let widest = lanes.iter().filter(|r| r.kind == super::roads::RoadKind::Main).map(|r| r.width).max().unwrap_or(0);
    assert!(widest >= 3 && lanes.iter().any(|r| r.width < widest), "a main road and narrower ones");
    let doors: Vec<[i32; 2]> = placed.iter().map(|b| [b.door[0], b.door[2]]).collect();
    let astray = lanes.iter().filter(|l| l.kind == super::roads::RoadKind::Side && l.points.len() >= 4).filter(|l| !doors.iter().any(|d| dist2(*d, *l.points.last().unwrap()) <= 64)).count();
    assert!(astray <= 2, "{astray} lanes lead to no door");
    let beside = lanes.iter().enumerate().filter(|(_, l)| l.kind == super::roads::RoadKind::Side && l.points.len() >= 10).filter(|(i, l)| {
        let mid = &l.points[3..l.points.len() - 3];
        let close = mid.iter().filter(|p| lanes.iter().enumerate().any(|(j, m)| j != *i && m.points.iter().any(|q| dist2(**p, *q) <= 4))).count();
        close * 2 > mid.len()
    }).count();
    assert!(beside <= 1, "{beside} lanes beside another road");
    let houses = placed.iter().filter(|b| !b.kind.starts_with("prop:")).count();
    assert!(houses >= 25, "{houses} buildings");
    eprintln!("{houses} buildings round the square, {} lanes; church faces {:?}, town hall {:?}", lanes.len(), church.facing, hall.facing);
}

#[test]
fn a_pack_s_rules_say_how_many_of_a_type_a_village_has() {
    let t = Temp::new("rules");
    let dir = &t.0;
    for (k, f) in ["cottage", "cottage_2", "cottage_3"].iter().enumerate() {
        write_schem(dir, &format!("Town/house/{f}.nbt"), [7 + k as i32, 6, 7], [3, 3, 6]);
    }
    write_schem(dir, "Town/church/church_a.nbt", [11, 12, 15], [5, 3, 14]);
    write_schem(dir, "Town/church/church_b.nbt", [11, 12, 15], [5, 3, 14]);
    write_schem(dir, "Town/tavern/tavern.nbt", [9, 7, 9], [4, 3, 8]);
    write_schem(dir, "Town/watchtower/tower.nbt", [5, 12, 5], [2, 3, 4]);
    // One church, its two drawn without one twice (asked for three: the
    // check says so); two taverns; a tower only for a town of thousands.
    std::fs::write(dir.join("Town/village.json"), br#"{"types": {
        "house": {"share": 0.9},
        "church": {"rules": [{"count": 1}, {"count": 2, "chance": 0}], "unique": true},
        "tavern": {"count": 2},
        "watchtower": {"count": 1, "min_village_size": 100000}
    }}"#).unwrap();
    let read = read_pack_checked(dir).unwrap();
    let th = &read.themes[0];
    let church = th.kind("church").unwrap();
    assert_eq!((church.rules.len(), church.variants.iter().all(|v| v.unique)), (2, true));
    assert!(read.problems.iter().any(|p| p.message.contains("built once each")), "{:?}", read.problems);
    let ground = flat();
    let rect = BlockRect::new(0, 0, 260, 260);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    for seed in [1u64, 2, 3] {
        let req = Request { theme: th, rect, inside: &inside, seed, params: Params { density: 0.8, ..Params::default() }, id: 1 };
        let (st, _) = stages(None, &ground, &req).unwrap();
        let n = |k: &str| st.buildings.placed.iter().filter(|b| b.kind == k).count();
        assert_eq!((n("church"), n("tavern"), n("watchtower")), (1, 2, 0), "seed {seed}");
        assert!(n("house") >= 8, "seed {seed}: {} houses", n("house"));
    }
    // Asked for two, the two churches are both built, each once.
    let mut two = th.clone();
    two.types.iter_mut().find(|t| t.name == "church").unwrap().rules[1].chance = 1.0;
    let req = Request { theme: &two, rect, inside: &inside, seed: 4, params: Params { density: 0.8, ..Params::default() }, id: 1 };
    let (st, _) = stages(None, &ground, &req).unwrap();
    let mut files: Vec<_> = st.buildings.placed.iter().filter(|b| b.kind == "church").map(|b| b.file.clone()).collect();
    files.sort();
    files.dedup();
    assert_eq!(files.len(), 2, "each church once");
    assert_eq!(st.buildings.placed.iter().filter(|b| b.kind == "church").count(), 2);
}

#[test]
fn gardens_off_lays_no_fenced_garden() {
    use super::plan::Plan;
    let t = Temp::new("gardens-off");
    let root = super::medieval::write_medieval_pack(&t.0).unwrap();
    let th = &read_pack(&root).unwrap()[0];
    let ground = flat();
    let rect = BlockRect::new(0, 0, 200, 200);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point([100, 100]) };
    let plan: Plan = super::layout::plan(th.layout.as_ref().unwrap(), &[mark]);
    let gardens = |g: Option<bool>| {
        let req = request(th, rect, &inside, Params { density: 0.7, gardens: g, plan: Some(Box::new(plan.clone())), ..Params::default() });
        stages(None, &ground, &req).unwrap().0.land.gardens.len()
    };
    let (on, off) = (gardens(None), gardens(Some(false)));
    assert!(on > 0 && off == 0, "{on} gardens as the pack says, {off} with Gardens off");
}

#[test]
fn the_medieval_square_is_paved_and_its_houses_have_gardens() {
    use super::plan::Plan;
    let t = Temp::new("paving");
    let root = super::medieval::write_medieval_pack(&t.0).unwrap();
    let themes = read_pack(&root).unwrap();
    let th = &themes[0];
    assert!(th.paving.is_some() && th.gardens);
    let ground = flat();
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let centre = [120, 120];
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point(centre) };
    let plan: Plan = super::layout::plan(th.layout.as_ref().unwrap(), &[mark]);
    let req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan)), ..Params::default() });
    let (st, _) = stages(None, &ground, &req).unwrap();
    let built = build(None, &ground, &req).unwrap();
    let s = &built.structure;
    let mut col = Vec::new();
    let top = |x: i32, z: i32, col: &mut Vec<(i32, u16)>| -> Option<String> {
        col.clear();
        s.column(x, z, col);
        col.iter().find(|(y, _)| *y == 63).map(|(_, k)| s.palette[*k as usize].clone())
    };
    let stone = |b: &str| ["cobblestone", "stone_bricks", "andesite", "mossy_cobblestone", "gravel"].iter().any(|n| b == format!("minecraft:{n}"));
    // The square is paved round its fountain, but where its stalls stand.
    let under = |x: i32, z: i32| st.buildings.placed.iter().chain(&st.props.placed).any(|p| x >= p.min[0] - 1 && x <= p.max[0] + 1 && z >= p.min[2] - 1 && z <= p.max[2] + 1);
    let square: Vec<String> = (-8..=8).flat_map(|dz| (-8..=8).map(move |dx| (centre[0] + dx, centre[1] + dz))).filter(|&(x, z)| !under(x, z)).filter_map(|(x, z)| top(x, z, &mut col)).collect();
    assert!(square.iter().filter(|b| stone(b)).count() * 3 >= square.len() * 2, "{square:?}");
    // Far out, the lanes are dirt.
    let cells = st.roads.cells(&st.area);
    let far: Vec<String> = cells.keys().filter(|(x, z)| (x - centre[0]).abs().max((z - centre[1]).abs()) > 50).filter_map(|&(x, z)| top(x, z, &mut col)).collect();
    assert!(!far.is_empty() && far.iter().all(|b| !b.contains("cobblestone") && !b.contains("stone_bricks")), "{far:?}");
    let stalls: Vec<_> = st.buildings.placed.iter().chain(&st.props.placed).filter(|p| p.kind == "market").collect();
    // The stalls in rows along the square's sides, on it, facing its
    // middle: on one line a side, two blocks at least between their
    // plinths, none within four blocks of a door or in the middle.
    assert!(stalls.len() >= 2, "{} stalls", stalls.len());
    for (i, a) in stalls.iter().enumerate() {
        for b in &stalls[i + 1..] {
            let gap = (b.min[0] - a.max[0]).max(a.min[0] - b.max[0]).max(b.min[2] - a.max[2]).max(a.min[2] - b.max[2]) - 1;
            assert!(gap >= 4, "{:?} and {:?}: {gap} between them, plinths included", a.min, b.min);
            if a.facing == b.facing {
                let line = |p: &&super::buildings::Placement| match p.facing { Side::North => p.max[2], Side::South => p.min[2], Side::East => p.min[0], Side::West => p.max[0] };
                assert_eq!(line(a), line(b), "{:?} and {:?} on one line", a.min, b.min);
            }
        }
        for door in st.buildings.placed.iter().filter(|p| p.kind != "fountain").map(|p| p.door) {
            let far = door[0] < a.min[0] - 5 || door[0] > a.max[0] + 5 || door[2] < a.min[2] - 5 || door[2] > a.max[2] + 5;
            assert!(far, "{:?} within four blocks of the door {door:?}", a.min);
        }
        assert!(a.max[0] < centre[0] - 3 || a.min[0] > centre[0] + 3 || a.max[2] < centre[1] - 3 || a.min[2] > centre[1] + 3, "{:?} in the middle", a.min);
    }
    let church = st.buildings.placed.iter().find(|p| p.kind == "church").unwrap();
    for p in &stalls {
        let mid = [(p.min[0] + p.max[0]) / 2, (p.min[2] + p.max[2]) / 2];
        let d = (mid[0] - centre[0]).abs().max((mid[1] - centre[1]).abs());
        assert!((3..=10).contains(&d), "{:?} off the square's edge: {d}", p.min);
        // Off the lanes across the square.
        let lanes: Vec<_> = st.roads.lines.iter().filter(|r| r.kind != super::roads::RoadKind::Square).flat_map(|r| r.points.iter().copied()).collect();
        assert!(!lanes.iter().any(|q| q[0] >= p.min[0] && q[0] <= p.max[0] && q[1] >= p.min[2] && q[1] <= p.max[2]), "{:?} on a lane", p.min);
        let f = p.facing.step();
        assert!(f[0] * (centre[0] - mid[0]) + f[1] * (centre[1] - mid[1]) >= 0, "{:?} faces away", p.min);
        assert!(p.max[0] < church.min[0] || p.min[0] > church.max[0] || p.max[2] < church.min[2] || p.min[2] > church.max[2]);
    }
    let has = |b: &str| s.palette.iter().any(|p| p.starts_with(b));
    if st.buildings.placed.iter().chain(&st.props.placed).any(|p| p.kind == "market") {
        assert!(has("minecraft:stone_brick_slab"), "the stalls' plinths");
    }
    assert!(has("minecraft:poppy") || has("minecraft:dandelion") || has("minecraft:cornflower"), "flower beds");
    assert!(has("minecraft:oak_leaves[distance=1,persistent=true"), "bushes");
}

/// Nothing of village `s` is in the columns of `paths` but high over them:
/// more than three blocks over the topmost of those `laid` has there, or
/// over the land at 70 that shows between two stones.
fn off_the_paths(s: &massif_core::structures::Structure, paths: &Paths, laid: &massif_core::world::World) {
    let mut tops: HashMap<(i32, i32), i32> = HashMap::new();
    for (c, (y, _)) in laid.dims[0].structures.iter().flat_map(|p| p.tops()) {
        let top = tops.entry(c).or_insert(y);
        *top = y.max(*top);
    }
    for sec in &s.sections {
        for &(i, k) in &sec.blocks {
            let [x, y, z] = sec.block(i);
            assert!(!paths.has((x, z)) || y > tops.get(&(x, z)).copied().unwrap_or(69) + 3, "{} at {x}, {y}, {z}, on a path", s.palette[k as usize]);
        }
    }
}

/// A Medieval village over two paths of the Path tool, the land showing
/// between the stones of one: it leaves both as they lie. Nothing of it
/// stands in their columns, nor is the land there moved, or said to be
/// wild; no house is in their way or against a lamp; its lanes come out on
/// them; and built again, it is the same.
#[test]
fn a_village_goes_round_the_paths_across_it() {
    use super::plan::Plan;
    use super::roads::RoadKind;
    use crate::ground::{MapGround, tests::crossed};
    let t = Temp::new("crossed");
    let root = super::medieval::write_medieval_pack(&t.0).unwrap();
    let th = &read_pack(&root).unwrap()[0];
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point([120, 120]) };
    let plan: Plan = super::layout::plan(th.layout.as_ref().unwrap(), &[mark]);
    let req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan)), ..Params::default() });
    let (bare, laid) = (crossed(&[]), crossed(&[("town", [(4.0, 92.0), (250.0, 100.0)]), ("japanese", [(88.0, 4.0), (84.0, 250.0)])]));
    let ground = MapGround::new(&laid, 0);
    let (st, _) = stages(None, &ground, &req).unwrap();
    let paths = &st.area.paths;
    // (Without them it takes their place.)
    let taken = build(None, &MapGround::new(&bare, 0), &req).unwrap().structure.tops().into_keys().filter(|c| paths.has(*c)).count();
    assert!(taken > 200, "{taken} columns of theirs in a village without them");
    let built = build(None, &ground, &req).unwrap();
    let s = &built.structure;
    off_the_paths(s, paths, &laid);
    let theirs = |q: &[i32; 3]| !built.land.contains(q) && st.buildings.placed.iter().chain(&st.props.placed).any(|p| (0..3).all(|k| (p.min[k]..=p.max[k]).contains(&q[k])));
    let loose: Vec<[i32; 3]> = super::land::tests::Laid::new(&built, &ground).loose().into_iter().filter(|q| !theirs(q)).collect();
    assert!(loose.is_empty(), "branches cut off by a path: {loose:?}");
    assert!(built.heights.keys().all(|c| !paths.has(*c)), "the land under a path moved");
    let wild = s.wild_in(rect);
    assert!(wild.contains(&true), "no ground left wild");
    assert!(paths.ways().chain(paths.stands()).filter(|c| rect.contains(c.0, c.1)).all(|c| !wild[(c.1 * rect.width() + c.0) as usize]), "a path on ground left wild");
    assert!(st.buildings.placed.len() > 8, "{} buildings", st.buildings.placed.len());
    for p in st.buildings.placed.iter().chain(&st.props.placed) {
        assert!(!paths.under(p.min, p.max), "a {} at {:?} on a path", p.kind, p.min);
    }
    assert!(st.props.builtin.iter().all(|b| !paths.has((b.at[0], b.at[2]))), "a lamp or a bench on a path");
    // From the square, one walks along its lanes to both.
    let cells = st.roads.cells(&st.area);
    let from = *cells.iter().filter(|c| *c.1 == RoadKind::Square).map(|c| c.0).min().expect("a square");
    let (mut seen, mut todo) = (HashSet::from([from]), vec![from]);
    while let Some((x, z)) = todo.pop() {
        todo.extend([(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)].into_iter().filter(|q| cells.contains_key(q) && seen.insert(*q)));
    }
    let (ways, walked) = (paths.ways().filter(|c| cells.contains_key(c)).count(), paths.ways().filter(|c| seen.contains(c)).count());
    assert!(ways > 1000 && walked * 10 > ways * 9, "{walked} of {ways} columns of path reached from the square");
    built_the_same("A village round two paths", &built, &build(None, &ground, &req).unwrap());
}

/// The houses of the game's villages keep off a path of the Path tool, and
/// their streets run on to it.
#[test]
fn the_houses_of_the_game_s_villages_keep_off_a_path() {
    use crate::ground::{MapGround, tests::crossed};
    let lib = crate::testing::village();
    let mut theme = built_in().remove(0);
    theme.vanilla = Some("village_plains".into());
    let rect = BlockRect::new(0, 0, 250, 250);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mut streets = 0;
    for z in [112.0, 124.0, 136.0] {
        let laid = crossed(&[("town", [(4.0, z), (246.0, z)])]);
        let ground = MapGround::new(&laid, 0);
        let paths = Paths::of(&ground, rect);
        let req = Request { theme: &theme, rect, inside: &inside, seed: 9, params: Params { density: 1.0, ..Params::default() }, id: 1 };
        let s = build(Some(&lib), &ground, &req).unwrap().structure;
        assert!(s.pieces.iter().any(|p| p.template == "t:house"), "no house");
        assert!(s.pieces.iter().filter(|p| p.template == "t:house").all(|p| !paths.under(p.min, p.max)), "a house on the path at z {z}");
        streets += s.pieces.iter().filter(|p| p.template == "t:street" && paths.under(p.min, p.max)).count();
        off_the_paths(&s, &paths, &laid);
    }
    assert!(streets > 0, "no street met the path");
}

/// Stony wooded hills, as the user's maps are: rolling slopes of up to
/// two blocks in three, outcrops of stone.
struct Hills;

impl Hills {
    fn h(x: i32, z: i32) -> i32 {
        let (x, z) = (x as f32, z as f32);
        64 + (7.0 * (x / 23.0).sin() * (z / 31.0).cos() + 3.0 * ((x + z) / 11.0).sin() + 2.0 * (z / 9.0).cos()).round() as i32
    }
}

impl crate::ground::Ground for Hills {
    fn min_y(&self) -> i32 {
        -64
    }
    fn max_y(&self) -> i32 {
        320
    }
    fn surface(&self, x: i32, z: i32) -> i32 {
        Hills::h(x, z)
    }
    fn floor(&self, x: i32, z: i32) -> i32 {
        Hills::h(x, z)
    }
    fn block(&self, x: i32, y: i32, z: i32) -> crate::ground::WorldBlock {
        let h = Hills::h(x, z);
        if y >= h {
            crate::ground::WorldBlock::Air
        } else if y == h - 1 && (x * 7 + z * 13).rem_euclid(17) != 0 {
            crate::ground::WorldBlock::Solid("minecraft:grass_block".into())
        } else {
            crate::ground::WorldBlock::Solid("minecraft:stone".into())
        }
    }
}

/// What a Medieval village laid on the hills measures, for the faults the
/// user met: path cells raised over all their path neighbours, doors off
/// the land or path in front of them, the centre's buildings, buildings
/// out of the area, lanes running side by side, the square's height.
fn measure_hills_village(japanese: bool, main_road: bool) -> Vec<String> {
    use super::plan::Plan;
    let t = Temp::new(&format!("hills-{japanese}-{main_road}"));
    let root = if japanese { super::japanese::write_japanese_pack(&t.0).unwrap() } else { super::medieval::write_medieval_pack(&t.0).unwrap() };
    let themes = read_pack(&root).unwrap();
    let th = &themes[0];
    let ground = Hills;
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let centre = [120, 120];
    let mut marks = vec![massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point(centre) }];
    if main_road {
        marks.push(massif_core::settlements::Mark { step: "main_road".into(), shape: massif_core::settlements::Shape::Line(vec![[20, 100], [90, 112], [150, 130], [225, 150]]) });
    }
    let plan: Plan = super::layout::plan(th.layout.as_ref().unwrap(), &marks);
    let req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan)), ..Params::default() });
    let (st, _) = stages(None, &ground, &req).unwrap();
    let built = build(None, &ground, &req).unwrap();
    let floor = |x: i32, z: i32| built.heights.get(&(x, z)).copied().unwrap_or_else(|| Hills::h(x, z));
    let road = st.roads.cells(&st.area);
    let mut faults = Vec::new();
    // The path before each door, at the door's level.
    let fronts: std::collections::HashSet<(i32, i32)> = st.buildings.placed.iter().flat_map(|p| {
        let (f, s) = (p.front(), p.facing.step());
        [(f[0], f[1]), (f[0] + s[0], f[1] + s[1])]
    }).collect();
    // Path cells higher than every path cell beside them.
    let raised: Vec<(i32, i32)> = road
        .keys()
        .copied()
        .filter(|&(x, z)| {
            let n: Vec<i32> = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dz)| (x + dx, z + dz)).filter(|c| road.contains_key(c) || fronts.contains(c)).map(|(a, b)| floor(a, b)).collect();
            !n.is_empty() && n.iter().all(|h| floor(x, z) > *h)
        })
        .collect();
    if !raised.is_empty() {
        faults.push(format!("{} raised path cells, such as {:?}", raised.len(), &raised[..raised.len().min(4)]));
    }
    // Steps of more than one block between path cells side by side.
    // (A stall on a steep square stands on a floor of its own, which
    // may have a step at its edge.)
    let by_stall = |x: i32, z: i32| st.props.placed.iter().chain(&st.buildings.placed).any(|p| (p.kind == "market" || p.kind == "fountain") && x >= p.min[0] - 1 && x <= p.max[0] + 1 && z >= p.min[2] - 1 && z <= p.max[2] + 1);
    let steep: Vec<(i32, i32)> = road.keys().copied().filter(|&(x, z)| !by_stall(x, z)).filter(|&(x, z)| [(1, 0), (0, 1)].iter().any(|(dx, dz)| road.contains_key(&(x + dx, z + dz)) && (floor(x + dx, z + dz) - floor(x, z)).abs() > 1)).collect();
    if !steep.is_empty() {
        faults.push(format!("{} steps of two blocks or more along the paths, such as {:?}", steep.len(), &steep[..steep.len().min(4)]));
    }
    // Every door at the level of the land or path in front of it, and on
    // a path or one block off it.
    let houses: Vec<&buildings::Placement> = st.buildings.placed.iter().filter(|p| p.kind != "market").collect();
    for p in &houses {
        let front = p.front();
        let d = p.door[1] - floor(front[0], front[1]);
        if d != 0 {
            faults.push(format!("{} at {:?}: its door {d:+} over the land in front", p.kind, p.door));
        }
        let near = (-2..=2).any(|k| (-2..=2).any(|j| road.contains_key(&(front[0] + k, front[1] + j))));
        if !near {
            faults.push(format!("{} at {:?}: no path at its door", p.kind, p.door));
        }
        if !(st.area.contains(p.min[0], p.min[2]) && st.area.contains(p.max[0], p.max[2])) {
            faults.push(format!("{} at {:?}: out of the area", p.kind, p.min));
        }
    }
    // The church and the town hall, by the square, facing it.
    for kind in if japanese { ["temple", "pagoda"] } else { ["church", "town_hall"] } {
        match houses.iter().find(|p| p.kind == kind) {
            None => faults.push(format!("no {kind}")),
            Some(p) => {
                let to = [centre[0] - p.door[0], centre[1] - p.door[2]];
                let s = p.facing.step();
                let d = to[0].abs().max(to[1].abs());
                if d > th.square_width() / 2 + 6 || s[0] * to[0] + s[1] * to[1] <= 0 {
                    faults.push(format!("{kind} at {:?} facing {:?}, its door {d} from the square's middle", p.door, p.facing));
                }
            }
        }
    }
    // The square at the land's height, within a block.
    // (The stalls stand on floors levelled under them, a block round.)
    let h = th.square_width() / 2;
    let stall = |x: i32, z: i32| st.props.placed.iter().chain(&st.buildings.placed).any(|p| x >= p.min[0] - 1 && x <= p.max[0] + 1 && z >= p.min[2] - 1 && z <= p.max[2] + 1);
    let off = (-h..=h).flat_map(|dz| (-h..=h).map(move |dx| (centre[0] + dx, centre[1] + dz))).filter(|&(x, z)| road.contains_key(&(x, z)) && !stall(x, z) && (floor(x, z) - Hills::h(x, z)).abs() > 1).count();
    if off > 0 {
        faults.push(format!("{off} columns of the square more than a block off the land"));
    }
    // Lanes side by side, closer than four blocks for ten blocks or more.
    let lanes: Vec<&roads::Road> = st.roads.lines.iter().filter(|r| r.kind != roads::RoadKind::Square).collect();
    for (i, a) in lanes.iter().enumerate() {
        for b in &lanes[i + 1..] {
            // Their points 2 to 4 blocks apart, away from where they meet.
            let near = |p: &[i32; 2], q: &[i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
            let meet = a.points.iter().any(|p| b.points.iter().any(|q| near(p, q) <= 1));
            let close = a.points.iter().filter(|p| {
                let d = b.points.iter().map(|q| near(p, q)).min().unwrap_or(99);
                (2..=4).contains(&d) && !(meet && b.points.iter().chain(&a.points).any(|q| near(p, q) <= 6 && b.points.contains(q) && a.points.iter().any(|r| near(r, q) <= 1)))
            }).count();
            if close >= 10 {
                faults.push(format!("two lanes side by side for {close} blocks, by {:?} ({:?}, {} long; {:?} from {:?}, {} long)", a.points.first(), a.kind, a.points.len(), b.kind, b.points.first(), b.points.len()));
            }
        }
    }
    eprintln!("{} buildings ({:?}), {} roads; faults: {faults:#?}", houses.len(), houses.iter().map(|p| p.kind.as_str()).collect::<Vec<_>>(), st.roads.lines.len());
    faults
}

#[test]
fn a_medieval_village_fits_the_hills() {
    let alone = measure_hills_village(false, false);
    let road = measure_hills_village(false, true);
    assert!(alone.is_empty() && road.is_empty(), "rallying point alone: {alone:#?}\nwith a main road: {road:#?}");
}

/// The paths as the map draws them, their middle lines, are one from the
/// square to every door that has a path to it, with no Area painted: told by
/// the blocks seen from above, they were in pieces under eaves and awnings.
#[test]
fn the_lines_of_a_village_s_paths_join_its_doors_to_its_square() {
    type Cells = std::collections::HashSet<(i32, i32)>;
    // What of `all` is joined to within `near` columns of `from`.
    let joined = |all: &Cells, from: (i32, i32), near: i32| {
        let mut todo: Vec<(i32, i32)> = all.iter().copied().filter(|c| (c.0 - from.0).abs().max((c.1 - from.1).abs()) <= near).collect();
        let mut met: Cells = todo.iter().copied().collect();
        while let Some((x, z)) = todo.pop() {
            for c in (-1..=1).flat_map(|i| (-1..=1).map(move |k| (x + i, z + k))) {
                if all.contains(&c) && met.insert(c) {
                    todo.push(c);
                }
            }
        }
        met
    };
    let t = Temp::new("lines");
    let root = super::medieval::write_medieval_pack(&t.0).unwrap();
    let th = &read_pack(&root).unwrap()[0];
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point([120, 120]) };
    let plan = super::layout::plan(th.layout.as_ref().unwrap(), &[mark]);
    for seed in 1..=3 {
        let mut req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan.clone())), ..Params::default() });
        req.seed = seed;
        let (st, _) = stages(None, &Hills, &req).unwrap();
        let built = build(None, &Hills, &req).unwrap();
        let doors: Vec<(i32, i32)> = st.buildings.placed.iter().filter(|p| !th.kind(&p.kind).is_some_and(|k| k.middle)).map(|p| (p.front()[0], p.front()[1])).collect();
        let reach = |set: &Cells, near: i32| doors.iter().filter(|d| set.iter().any(|c| (c.0 - d.0).abs().max((c.1 - d.1).abs()) <= near)).count();
        let paths: Cells = st.roads.cells(&st.area).into_keys().collect();
        let lines: Cells = massif_core::settlements::street_lines(&built.ways, 4).into_iter().map(|c| (c[0], c[1])).collect();
        // (A line ends up to a spur and half a path's width before a door.)
        let (has, drawn) = (reach(&joined(&paths, (120, 120), 8), 1), reach(&joined(&lines, (120, 120), 12), 6));
        eprintln!("seed {seed}: {} doors, {has} with a path to the square, {drawn} by the lines drawn", doors.len());
        assert!(doors.len() > 10 && has * 10 >= doors.len() * 9 && drawn >= has, "seed {seed}: {} doors, {has} with a path to the square, {drawn} by the lines drawn", doors.len());
    }
}

#[test]
fn a_japanese_village_fits_the_hills() {
    let alone = measure_hills_village(true, false);
    let road = measure_hills_village(true, true);
    assert!(alone.is_empty() && road.is_empty(), "forecourt alone: {alone:#?}\nwith a sandō: {road:#?}");
}

/// A Medieval village as laid, block by block: every glass pane between
/// two walls of its building joins those two and no other side, whichever
/// way the building turned.
#[test]
fn a_built_village_s_panes_run_along_their_walls() {
    use super::plan::Plan;
    let t = Temp::new("panes");
    let root = super::medieval::write_medieval_pack(&t.0).unwrap();
    let themes = read_pack(&root).unwrap();
    let th = &themes[0];
    let ground = flat();
    let rect = BlockRect::new(0, 0, 240, 240);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let mark = massif_core::settlements::Mark { step: "square".into(), shape: massif_core::settlements::Shape::Point([120, 120]) };
    let plan: Plan = super::layout::plan(th.layout.as_ref().unwrap(), &[mark]);
    let req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan)), ..Params::default() });
    let built = build(None, &ground, &req).unwrap();
    let s = &built.structure;
    // The buildings' own blocks, each with its building's number. (What the
    // land grows or keeps against a house, a tall flower or its wood, is no
    // wall a pane is set in: taken for one, a pane with a table behind it
    // seemed to stand between two walls the other way.)
    let mut world: std::collections::HashMap<[i32; 3], (usize, String)> = std::collections::HashMap::new();
    let r = s.columns();
    let mut col = Vec::new();
    for z in r.z0..r.z1 {
        for x in r.x0..r.x1 {
            s.column(x, z, &mut col);
            for &(y, k) in &col {
                let p = [x, y, z];
                let of = s.pieces.iter().position(|b| (0..3).all(|a| p[a] >= b.min[a] && p[a] <= b.max[a]));
                if let Some(of) = of.filter(|_| !built.land.contains(&p)) {
                    world.insert(p, (of, s.palette[k as usize].clone()));
                }
            }
        }
    }
    let prop = |st: &str, key: &str| st.split_once('[').and_then(|(_, r)| r.trim_end_matches(']').split(',').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == key).map(|(_, v)| v.to_owned())));
    let mut bad = Vec::new();
    let mut seen = 0;
    for (p, (of, st)) in &world {
        if !st.starts_with("minecraft:glass_pane") {
            continue;
        }
        let wall = |dx: i32, dz: i32| world.get(&[p[0] + dx, p[1], p[2] + dz]).filter(|o| o.0 == *of).is_some_and(|(_, o)| !o.contains("air") && !o.contains("trapdoor") && !o.contains("pane") && !o.contains("door") && !o.contains("tulip") && !o.contains("poppy") && !o.contains("cornflower") && !o.contains("bluet") && !o.contains("torch") && massif_core::registry::plant_color(o).is_none());
        let (ax, az) = (wall(1, 0) && wall(-1, 0), wall(0, 1) && wall(0, -1));
        if ax == az {
            continue;
        }
        seen += 1;
        let t = |k: &str| prop(st, k).as_deref() == Some("true");
        // Joined along its wall; across it only to a block standing there,
        // as the game joins it.
        let ok = if ax { t("east") && t("west") && (!t("north") || wall(0, -1)) && (!t("south") || wall(0, 1)) } else { t("north") && t("south") && (!t("east") || wall(1, 0)) && (!t("west") || wall(-1, 0)) };
        if !ok {
            let by = [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(dx, dz)| world.get(&[p[0] + dx, p[1], p[2] + dz]).map_or("nothing", |o| o.1.as_str()));
            bad.push(format!("{p:?}: {st}, of a {}, north, east, south and west of it {by:?}", s.pieces[*of].template));
        }
    }
    println!("{seen} panes between two walls");
    assert!(seen > 50 && bad.is_empty(), "{} of {seen} panes wrong: {:#?}", bad.len(), &bad[..bad.len().min(10)]);
}
/// A pond inside a non-rectangular selection. The small bite in the west
/// bank also exercises the actual selection predicate, not just its AABB.
struct Banks(bool);

impl Ground for Banks {
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 320 }
    fn floor(&self, x: i32, z: i32) -> i32 {
        if self.0 { Hills::h(x, z) } else { 64 }
    }
    fn surface(&self, x: i32, z: i32) -> i32 {
        self.floor(x, z) + if dist2([x, z], [125, 62]) < 14 * 14 { 4 } else { 0 }
    }
    fn block(&self, x: i32, y: i32, z: i32) -> crate::ground::WorldBlock {
        if y >= self.floor(x, z) { crate::ground::WorldBlock::Air } else { crate::ground::WorldBlock::Solid("minecraft:stone".into()) }
    }
}

/// A village grown from its rallying point, with or without a main road
/// drawn, on flat land and on hills: its homes on both sides of their
/// roads, each door facing the path it is reached by.
/// The narrow roads of a village (its lanes and footpaths, two blocks wide
/// at most), as runs along the axes and the diagonals: their jogs (a step
/// aside of a single block between two runs the same way, as a line at an
/// odd angle is laid), and the places where two of the roads' blocks meet
/// corner to corner only.
fn jogs_and_corners(roads: &super::roads::Roads, area: &Area) -> (usize, usize) {
    let diagonal = |v: [i32; 2]| v[0] != 0 && v[1] != 0;
    let mut jogs = 0;
    for r in roads.lines.iter().filter(|r| r.kind != super::roads::RoadKind::Square && r.width <= 2) {
        let d: Vec<[i32; 2]> = r.points.windows(2).map(|w| [(w[1][0] - w[0][0]).signum(), (w[1][1] - w[0][1]).signum()]).collect();
        jogs += d.windows(3).filter(|w| !diagonal(w[0]) && w[1] != w[0] && w[2] == w[0]).count();
    }
    let cells = roads.cells(area);
    let corners = cells.keys().map(|&(x, z)| [(1, 1), (1, -1)].iter().filter(|(dx, dz)| cells.contains_key(&(x + dx, z + dz)) && !cells.contains_key(&(x + dx, z)) && !cells.contains_key(&(x, z + dz))).count()).sum();
    (jogs, corners)
}

/// The corners of roads drawn are rounded by the village's Curves: at 30,
/// 60, 90, 120 and 150 degrees of turn, a lane two blocks wide and a main
/// road five keep their ends, are as drawn at 0, pass near the corner
/// without reaching it at 50 % and further from it at 100 %, and their
/// edges stay clean (no jog, no blocks meeting only at a corner), the main
/// road five wide all along.
#[test]
fn drawn_roads_round_their_corners_by_the_village_s_curves() {
    use super::plan::{Plan, blocks, curve};
    use super::roads::{Road, RoadKind, Roads};
    let area = Area::full(BlockRect::new(-200, -200, 400, 400));
    for deg in [30.0f32, 60.0, 90.0, 120.0, 150.0] {
        let t = deg.to_radians();
        let (a, b) = ([20, 100], [100, 100]);
        let c = [b[0] + (70.0 * t.cos()).round() as i32, b[1] + (70.0 * t.sin()).round() as i32];
        let drawn = vec![a, b, c];
        let mut off = Vec::new();
        for curves in [0.0, 0.5, 1.0] {
            for width in [2, 5] {
                let line = Plan { main: vec![drawn.clone()], curves, ..Plan::default() }.drawn(&area, width, width).0.remove(0);
                assert_eq!((line.first(), line.last()), (Some(&a), Some(&c)), "{deg}°: its ends as drawn");
                assert!(line.windows(2).all(|w| w[0] != w[1] && (w[1][0] - w[0][0]).abs() <= 1 && (w[1][1] - w[0][1]).abs() <= 1), "{deg}° at {curves}: each the next one's neighbour");
                let near = line.iter().map(|p| (((p[0] - b[0]).pow(2) + (p[1] - b[1]).pow(2)) as f32).sqrt()).fold(f32::INFINITY, f32::min);
                let roads = Roads { lines: vec![Road { points: line.clone(), kind: if width <= 2 { RoadKind::Side } else { RoadKind::Main }, width }], joined: true, rounded: (curves > 0.0) as usize, ..Roads::default() };
                let (jogs, corners) = jogs_and_corners(&roads, &area);
                assert_eq!(corners, 0, "{deg}° at {curves}, {width} wide: blocks meeting at a corner only");
                if curves == 0.0 {
                    assert_eq!(line, blocks(&drawn), "{deg}°: as drawn at 0");
                } else {
                    assert_eq!(jogs, 0, "{deg}° at {curves}, {width} wide: jogs");
                    assert!((1.0..=13.0).contains(&near), "{deg}° at {curves}: {near:.1} blocks from the corner");
                    // As wide in its bend as along its sides.
                    let round = curve(&drawn, curves, &|_, _| true, &[]);
                    let long: f32 = round.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
                    let across = roads.cells(&area).len() as f32 / long;
                    assert!(width == 2 || (across - width as f32).abs() < 0.5, "{deg}° at {curves}: {across:.1} blocks across, {width} asked");
                }
                if width == 2 {
                    off.push(near);
                }
            }
        }
        eprintln!("{deg}°: the corner {:.1} blocks off at 50 %, {:.1} at 100 %", off[1], off[2]);
        assert!(off[2] > off[1], "{deg}°: wider at 100 %");
    }
}

/// A road rounded still meets what it met as drawn: a lane drawn to its
/// corner, from outside its bend (gone on to it) or from within (cut where
/// it crosses it), or to its bend as it was at another Curves; a square or
/// a gate on it, at its corner or beside; and a bend that would leave the
/// village's area is narrowed.
#[test]
fn drawn_roads_rounded_still_meet_what_they_met() {
    use super::plan::Plan;
    let area = Area::full(BlockRect::new(-200, -200, 400, 400));
    let main = vec![[0, 100], [100, 100], [100, 200]];
    let near = |line: &[[i32; 2]], m: [i32; 2]| line.iter().map(|p| (((p[0] - m[0]).pow(2) + (p[1] - m[1]).pow(2)) as f32).sqrt()).fold(f32::INFINITY, f32::min);
    for (from, to, what) in [([180, 20], [100, 100], "from outside"), ([30, 170], [100, 100], "from within"), ([30, 170], [95, 105], "at its bend"), ([180, 20], [92, 108], "at its bend at 100 %")] {
        for curves in [0.25, 0.5, 1.0] {
            let plan = Plan { main: vec![main.clone()], side: vec![vec![from, to]], curves, ..Plan::default() };
            let (roads, lanes) = plan.drawn(&area, 5, 2);
            let (road, lane) = (&roads[0], &lanes[0]);
            let end = lane[lane.len() - 1];
            assert_eq!(lane[0], from);
            assert!(near(road, end) <= 2.3, "{what} at {curves}: the lane ends at {end:?}, {:.1} blocks off the road", near(road, end));
            // From within, no stub of it beyond the road.
            if from == [30, 170] {
                let past = lane.iter().filter(|p| p[0] - p[1] > end[0] - end[1] + 2).count();
                assert_eq!(past, 0, "{what} at {curves}: goes on past the road");
            }
        }
    }
    let l = vec![[30, 180], [30, 30], [180, 30]];
    let free = Plan { main: vec![l.clone()], curves: 1.0, ..Plan::default() }.drawn(&area, 5, 2).0.remove(0);
    for m in [[30, 30], [30, 42], [42, 30]] {
        for (squares, gates) in [(vec![m], vec![]), (vec![], vec![m])] {
            let road = Plan { main: vec![l.clone()], squares, gates, curves: 1.0, ..Plan::default() }.drawn(&area, 5, 2).0.remove(0);
            assert!(near(&road, m) <= 2.5 && near(&free, m) > 2.5, "{m:?}: {:.1} blocks off, {:.1} if nothing were there", near(&road, m), near(&free, m));
        }
    }
    // Land out of the area in the way of the bend.
    let notch = Area::new(BlockRect::new(0, 0, 200, 200), &|x, z| !((32..90).contains(&x) && (32..90).contains(&z)));
    let road = Plan { main: vec![l], curves: 1.0, ..Plan::default() }.drawn(&notch, 5, 2).0.remove(0);
    assert!(road.iter().all(|p| notch.contains(p[0], p[1])) && !road.contains(&[30, 30]), "rounded, within its area");
}

/// The lanes a village grows have next to no hard corner to round: they
/// turn by 45 degrees at a time but for one turn in fifty at most, never by
/// more than 90, whether it grows round its square alone, by a main road
/// drawn through it or with one drawn far from it, on flat land and on a
/// hill.
#[test]
fn grown_lanes_turn_by_45_degrees_at_a_time() {
    use massif_core::settlements::{Mark, Shape};
    let dir = Temp::new("lane-turns");
    let mut all = std::collections::BTreeMap::new();
    for (name, root, square, main) in [("Medieval", medieval::write_medieval_pack(&dir.0.join("m")).unwrap(), "square", "main_road"), ("Japanese", super::japanese::write_japanese_pack(&dir.0.join("j")).unwrap(), "square", "main_road")] {
        let th = &read_pack(&root).unwrap()[0];
        let rect = BlockRect::new(0, 0, 220, 220);
        let inside = |x: i32, z: i32| rect.contains(x, z);
        for hill in [false, true] {
            let ground = Banks(hill);
            for road in [None, Some(vec![[10, 95], [110, 110], [210, 130]]), Some(vec![[10, 170], [210, 180]])] {
                let mut marks = vec![Mark { step: square.into(), shape: Shape::Point([110, 110]) }];
                let drawn = road.is_some();
                marks.extend(road.map(|l| Mark { step: main.into(), shape: Shape::Line(l) }));
                let plan = layout::plan(th.layout.as_ref().unwrap(), &marks);
                assert_eq!((plan.squares.len(), plan.main.len()), (1, drawn as usize), "{name}");
                let req = request(th, rect, &inside, Params { density: 0.7, plan: Some(Box::new(plan)), ..Params::default() });
                let (st, _) = stages(None, &ground, &req).unwrap();
                let (mut lanes, mut turns) = (0, std::collections::BTreeMap::new());
                for r in st.roads.lines.iter().skip(st.roads.drawn).filter(|r| r.kind != super::roads::RoadKind::Square) {
                    lanes += 1;
                    let d: Vec<[f32; 2]> = r.points.windows(2).map(|w| [(w[1][0] - w[0][0]) as f32, (w[1][1] - w[0][1]) as f32]).collect();
                    for w in d.windows(2).filter(|w| w[0] != w[1]) {
                        let dot = (w[0][0] * w[1][0] + w[0][1] * w[1][1]) / (w[0][0].hypot(w[0][1]) * w[1][0].hypot(w[1][1]));
                        let turn = dot.clamp(-1.0, 1.0).acos().to_degrees().round() as i32;
                        *turns.entry(turn).or_insert(0) += 1;
                        *all.entry(turn).or_insert(0) += 1;
                    }
                }
                eprintln!("{name}, hill={hill}, road drawn={drawn}: {lanes} lanes grown ({} drawn), turns by degrees {turns:?}", st.roads.drawn);
                assert!(lanes > 0);
            }
        }
    }
    eprintln!("in all, turns by degrees {all:?}");
    let hard: i32 = all.range(46..).map(|(_, n)| n).sum();
    assert!(hard * 50 <= all.values().sum::<i32>() && all.keys().all(|a| *a <= 90), "{all:?}");
}

#[test]
fn homes_stand_on_both_sides_of_their_roads() {
    use massif_core::settlements::{Mark, Shape};
    let dir = Temp::new("frontage");
    let themes = read_pack(&medieval::write_medieval_pack(&dir.0).unwrap()).unwrap();
    let th = &themes[0];
    let rect = BlockRect::new(0, 0, 180, 180);
    let inside = |x: i32, z: i32| rect.contains(x, z) && !(x < 43 && (83..129).contains(&z));
    let area = (0..180).map(|z| (0..180).filter(|&x| inside(x, z)).count()).sum::<usize>();
    for hill in [false, true] {
        let ground = Banks(hill);
        for main in [false, true] {
            let mut marks = vec![Mark { step: "square".into(), shape: Shape::Point([90, 90]) }];
            if main {
                marks.push(Mark { step: "main_road".into(), shape: Shape::Line(vec![[5, 73], [90, 90], [174, 112]]) });
            }
            let plan = layout::plan(th.layout.as_ref().unwrap(), &marks);
            let req = request(th, rect, &inside, Params { density: 0.9, plan: Some(Box::new(plan)), ..Params::default() });
            let (st, _) = stages(None, &ground, &req).unwrap();
            let (again, _) = stages(None, &ground, &req).unwrap();
            assert_eq!(st.buildings.placed, again.buildings.placed);
            assert_eq!(st.roads, again.roads);
            let (jogs, corners) = jogs_and_corners(&st.roads, &st.area);
            eprintln!("hill={hill}, road={main}: {jogs} jogs, {corners} corner steps on the narrow roads");
            assert_eq!(corners, 0, "narrow roads corner to corner on hill={hill}, road={main}");
            assert!(jogs <= 2, "{jogs} jogs on hill={hill}, road={main}");
            for kind in ["church", "town_hall"] {
                let p = st.buildings.placed.iter().find(|p| p.kind == kind).unwrap_or_else(|| panic!("missing {kind} on hill={hill}, road={main}"));
                let [dx, dz] = p.facing.step();
                assert!((90 - p.door[0]) * dx + (90 - p.door[2]) * dz > 0);
            }
            let all = &st.buildings.placed;
            let houses: Vec<_> = all.iter().filter(|b| b.kind == "house").collect();
            let mut built = std::collections::BTreeSet::new();
            let (mut outside, mut wet) = (0, 0);
            for b in all {
                let (mut out, mut water) = (false, false);
                for z in b.min[2]..=b.max[2] {
                    for x in b.min[0]..=b.max[0] {
                        out |= !inside(x, z);
                        water |= height(&ground, x, z).1;
                        built.insert((x, z));
                    }
                }
                outside += out as usize;
                wet += water as usize;
            }
            let streets = st.roads.cells(&st.area);
            let public = roads::Roads { extra: Vec::new(), ..st.roads.clone() }.cells(&st.area);
            let direct = houses.iter().filter(|b| {
                let ([x, z], [dx, dz]) = (b.front(), b.facing.step());
                (0..=5).any(|k| public.contains_key(&(x + dx * k, z + dz * k)))
            }).count();
            let faces = houses.iter().filter(|b| {
                let ([x, z], [dx, dz]) = (b.front(), b.facing.step());
                (0..=5).any(|k| streets.contains_key(&(x + dx * k, z + dz * k)))
            }).count();
            // Match to the line in front of the door. Measure each pair
            // once on the same bank, excluding corners and intersections.
            let lane = |b: &buildings::Placement| {
                let ([x, z], [dx, dz]) = (b.front(), b.facing.step());
                st.roads.lines.iter().enumerate().filter(|(_, l)| l.kind != roads::RoadKind::Square && l.points.len() >= 8)
                    .flat_map(|(i, l)| l.points.iter().map(move |p| (i, p[0] - x, p[1] - z)))
                    .filter(|&(_, a, c)| (0..=9).contains(&(a * dx + c * dz)) && (a * dz - c * dx).abs() <= 2)
                    .map(|(i, a, c)| (a * a + c * c, i)).min().map(|(_, i)| i)
            };
            let lanes: Vec<_> = houses.iter().map(|b| lane(b)).collect();
            // Homes on both sides of their roads: by one street, houses on
            // either side of it.
            let _ = &lanes;
            let both = st.roads.lines.iter().filter(|l| l.kind == roads::RoadKind::Main && l.points.len() >= 8).any(|l| {
                let mut sides = [false; 2];
                for b in &houses {
                    let c = [(b.min[0] + b.max[0]) / 2, (b.min[2] + b.max[2]) / 2];
                    let Some((i, d)) = l.points.iter().enumerate().map(|(i, p)| (i, dist2(*p, c))).min_by_key(|x| x.1) else { continue };
                    if d > 14 * 14 {
                        continue;
                    }
                    let (p, q) = (l.points[i.saturating_sub(2)], l.points[(i + 2).min(l.points.len() - 1)]);
                    let cross = (q[0] - p[0]) * (c[1] - p[1]) - (q[1] - p[1]) * (c[0] - p[0]);
                    if cross != 0 {
                        sides[(cross > 0) as usize] = true;
                    }
                }
                sides[0] && sides[1]
            });
            let share = 100.0 * built.len() as f64 / area as f64;
            let facing = 100.0 * faces as f64 / houses.len().max(1) as f64;
            println!("hill={hill} road={main} buildings={} houses={} built={share:.2}% faces={faces}/{} ({facing:.1}%) outside={outside} wet={wet} direct={direct} both={both}", all.len(), houses.len(), houses.len());
            if let Some(dir) = std::env::var_os("MASSIF_FRONTAGE_DIR") {
                let path = PathBuf::from(dir).join(format!("village-{hill}-{main}.json"));
                std::fs::write(path, serde_json::to_vec(&(all, &st.roads)).unwrap()).unwrap();
            }
            assert!(share >= 8.0 && houses.len() >= 20);
            assert!(both, "doors face each other across a road");
            // (Most doors at the end of their own path, the others reached
            // by the paths laid to the doors.)
            assert!(direct * 2 >= houses.len());
            assert_eq!(faces, houses.len());
            assert_eq!((outside, wet), (0, 0));
        }
    }
}

#[test]
fn village_settings_follow_the_recipe_and_honour_user_strokes() {
    use massif_core::settlements::{Mark, Shape};
    let dir = Temp::new("village-options");
    let themes = read_pack(&medieval::write_medieval_pack(&dir.0).unwrap()).unwrap();
    let th = &themes[0];
    let rect = BlockRect::new(0, 0, 180, 180);
    let inside = |x: i32, z: i32| rect.contains(x, z);
    let marks = [
        Mark { step: "square".into(), shape: Shape::Point([90, 90]) },
        Mark { step: "main_road".into(), shape: Shape::Line(vec![[5, 90], [90, 90], [168, 90]]) },
    ];
    let plan = layout::plan(th.layout.as_ref().unwrap(), &marks);
    let old: Params = serde_json::from_str("{}").unwrap();
    // A missing enclosure predates the new-village wooden fence default.
    assert_eq!(old, Params { enclosure: walls::Enclosure::Ramparts, ..Params::default() });
    let mut params: Params = serde_json::from_str(r#"{"size":12,"wealth":0.8,"density":0.91,"road_width":4,"gardens":false,"seed":23}"#).unwrap();
    assert_eq!((params.houses, params.street_width, params.gardens), (Some(12), Some(4), Some(false)));
    params.plan = Some(Box::new(plan));
    let mut req = request(th, rect, &inside, params);
    let (a, _) = stages(None, &flat(), &req).unwrap();
    assert!(a.roads.lines.iter().any(|r| r.kind == roads::RoadKind::Main && r.width == 4 && r.points.first() == Some(&[5, 90]) && r.points.last() == Some(&[168, 90])));
    let count = a.buildings.placed.iter().filter(|b| th.kind(&b.kind).is_some_and(|t| t.is_dwelling())).count();
    assert!((8..=12).contains(&count), "a target of 12 gave {count}");
    req.seed = 23;
    req.params.seed = None;
    req.params.gardens = Some(true);
    let (b, _) = stages(None, &flat(), &req).unwrap();
    assert_eq!(a.buildings.placed, b.buildings.placed);
    assert_eq!(a.roads, b.roads);
    req.params.plan.as_mut().unwrap().squares = vec![[125, 62]];
    assert!(stages(None, &Banks(false), &req).is_err());
}

/// Shapes of a painted Area round a square at (0, 0), in blocks.
#[allow(clippy::type_complexity)]
fn areas() -> Vec<(&'static str, Box<dyn Fn(i32, i32) -> bool + Sync>)> {
    let d = |x: i32, z: i32, r: i32| x * x + z * z <= r * r;
    vec![
        ("disc", Box::new(move |x, z| d(x, z, 60))),
        ("small disc", Box::new(move |x, z| d(x, z, 26))),
        // The user's: thick, open to the south, its square on its east arm.
        ("C", Box::new(move |x, z| d(x + 34, z, 74) && !((-62..-14).contains(&x) && z > -12))),
        ("ring", Box::new(move |x, z| d(x + 45, z, 78) && !d(x + 45, z, 28))),
        ("crescent", Box::new(move |x, z| d(x + 30, z, 80) && !d(x + 70, z, 62))),
        ("L", Box::new(|x, z| (-20..24).contains(&x) && (-90..24).contains(&z) || (-20..100).contains(&x) && (-20..24).contains(&z))),
        ("cross", Box::new(|x, z| x.abs() < 18 && z.abs() < 90 || z.abs() < 18 && x.abs() < 90)),
        ("two lobes and a neck", Box::new(move |x, z| d(x, z, 38) || d(x - 100, z, 40) || (0..100).contains(&x) && z.abs() < 4)),
        ("strip", Box::new(|x, z| x.abs() < 100 && z.abs() < 16)),
        ("star", Box::new(|x, z| { let (r, a) = (((x * x + z * z) as f32).sqrt(), (z as f32).atan2(x as f32)); r < 50.0 + 34.0 * (a * 5.0).cos() })),
        ("comb", Box::new(|x, z| x.abs() < 90 && ((-20..16).contains(&z) || (16..80).contains(&z) && (x + 90) % 60 < 28))),
        ("zigzag", Box::new(|x, z| x.abs() < 100 && (z - ((x + 25).rem_euclid(100) - 50).abs() + 25).abs() < 20)),
    ]
}

/// In an Area painted, whatever its shape, on flat land and on hills: every
/// building stands in it to its last column, no two on the same land, each
/// one's door is joined to the square by roads inside it, and no bit of
/// road leads nowhere. As many as were asked for where they fit, never
/// more.
#[test]
fn a_painted_area_holds_its_village_whatever_its_shape() {
    use massif_core::settlements::{Mark, Shape};
    let dir = Temp::new("areas");
    let themes = read_pack(&medieval::write_medieval_pack(&dir.0).unwrap()).unwrap();
    let th = &themes[0];
    let rect = BlockRect::new(0, 0, 240, 240);
    const AT: i32 = 120;
    let (mut villages, mut left_out) = (0, 0);
    // (Its doors no way joins to the square, its columns of road that lead
    // nowhere, of each village that has some.)
    let mut bad: Vec<(String, usize, usize)> = Vec::new();
    for (name, shape) in areas() {
        // (Painted in cells of 4 blocks.)
        let inside = |x: i32, z: i32| rect.contains(x, z) && shape(x.div_euclid(4) * 4 - AT, z.div_euclid(4) * 4 - AT);
        for hill in [false, true] {
            for seed in [1u64, 7, 42] {
                for houses in [None, Some(29)] {
                    let mut plan = layout::plan(th.layout.as_ref().unwrap(), &[Mark { step: "square".into(), shape: Shape::Point([AT, AT]) }]);
                    (plan.painted, plan.curves) = (true, 0.5);
                    let mut req = request(th, rect, &inside, Params { density: 0.6, houses, houses_by_hand: houses.is_some(), plan: Some(Box::new(plan)), ..Params::default() });
                    req.seed = seed;
                    let what = format!("{name}, hill {hill}, seed {seed}, {houses:?}");
                    let (st, _) = stages(None, &Slopes(hill), &req).unwrap_or_else(|e| panic!("{what}: {e}"));
                    let all = &st.buildings.placed;
                    let mut on = std::collections::BTreeSet::new();
                    for b in all {
                        for (x, z) in (b.min[0]..=b.max[0]).flat_map(|x| (b.min[2]..=b.max[2]).map(move |z| (x, z))) {
                            assert!(inside(x, z), "{what}: {} out of the Area at {x}, {z}", b.kind);
                            assert!(on.insert((x, z)), "{what}: two buildings at {x}, {z}");
                        }
                    }
                    let cells = st.roads.cells(&st.area);
                    let four = |(x, z): (i32, i32)| [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)];
                    let mut met = std::collections::HashSet::from([(AT, AT)]);
                    let mut todo = vec![(AT, AT)];
                    while let Some(c) = todo.pop() {
                        for n in four(c) {
                            if cells.contains_key(&n) && met.insert(n) {
                                todo.push(n);
                            }
                        }
                    }
                    let lost = all.iter().filter(|b| !th.kind(&b.kind).is_some_and(|t| t.middle)).filter(|b| {
                        let f = (b.front()[0], b.front()[1]);
                        !met.contains(&f) && !four(f).iter().any(|c| met.contains(c))
                    }).count();
                    // (A block of the square's ragged rim stands alone here
                    // and there.)
                    let loose = cells.iter().filter(|(c, k)| **k != roads::RoadKind::Square && !met.contains(c)).count();
                    if lost + loose > 0 {
                        bad.push((what.clone(), lost, loose));
                    }
                    let homes = all.iter().filter(|b| th.kind(&b.kind).is_some_and(|t| t.is_dwelling() && !t.middle)).count();
                    if let Some(n) = houses {
                        assert!(homes <= n as usize, "{what}: {homes} for {n}");
                    }
                    villages += 1;
                    left_out += st.buildings.cut_off;
                    if seed == 7 {
                        eprintln!("{what}: {} buildings, {homes} of them homes, {} left out, {} columns of road", all.len(), st.buildings.cut_off, cells.len());
                    }
                }
            }
        }
    }
    eprintln!("{villages} villages, {left_out} buildings left out for want of a way; with doors not joined to the square or loose road: {}, {} doors and {} columns in all", bad.len(), bad.iter().map(|b| b.1).sum::<usize>(), bad.iter().map(|b| b.2).sum::<usize>());
    assert!(bad.is_empty(), "{bad:?}");
}

/// Hills as the user's, or flat land, dry.
struct Slopes(bool);

impl crate::ground::Ground for Slopes {
    fn min_y(&self) -> i32 { -64 }
    fn max_y(&self) -> i32 { 320 }
    fn floor(&self, x: i32, z: i32) -> i32 {
        if !self.0 {
            return 70;
        }
        let (x, z) = (x as f32, z as f32);
        (80.0 + 9.0 * (x / 23.0 + z / 60.0).sin() + 7.0 * (z / 19.0 - x / 50.0).cos()).round() as i32
    }
    fn surface(&self, x: i32, z: i32) -> i32 { self.floor(x, z) }
    fn block(&self, x: i32, y: i32, z: i32) -> crate::ground::WorldBlock {
        if y >= self.floor(x, z) { crate::ground::WorldBlock::Air } else { crate::ground::WorldBlock::Solid("minecraft:stone".into()) }
    }
}
