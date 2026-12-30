//! Massif's Medieval village pack: a village grown round a rallying point,
//! a main road if one wants; its church (one of two) facing the square,
//! its town hall beside it, a chapel in larger villages, stalls round the
//! square. The church, chapel, town hall and stalls are the user's builds
//! (`tools/medieval_pack.py` makes them from their generator scripts into
//! `assets/medieval`); its houses are laid by the house grammar of
//! [`massif_core::house`], of several shapes, both wealths and seeds.

use std::path::{Path, PathBuf};

/// Its name, as its pack says it.
pub const NAME: &str = "Medieval";

/// The pack's schematics: those `tools/medieval_pack.py` writes (the
/// church, chapel, town hall and Massif's stalls), and the user's tavern,
/// forge, bakery, mill, manor, watchtower, barn, fountain, three houses and
/// four stalls, as they made them.
const FILES: &[(&str, &[u8])] = &[
    ("bakery/boulangerie.schem", include_bytes!("../../assets/medieval/bakery/boulangerie.schem")),
    ("forge/forge.schem", include_bytes!("../../assets/medieval/forge/forge.schem")),
    ("fountain/fontaine.schem", include_bytes!("../../assets/medieval/fountain/fontaine.schem")),
    ("house/maison_bois.schem", include_bytes!("../../assets/medieval/house/maison_bois.schem")),
    ("house/maison_chaux.schem", include_bytes!("../../assets/medieval/house/maison_chaux.schem")),
    ("house/maison_colombages.schem", include_bytes!("../../assets/medieval/house/maison_colombages.schem")),
    ("house/maison_poor_1.schem", include_bytes!("../../assets/medieval/house/maison_poor_1.schem")),
    ("house/maison_poor_2.schem", include_bytes!("../../assets/medieval/house/maison_poor_2.schem")),
    ("house/maison_poor_3.schem", include_bytes!("../../assets/medieval/house/maison_poor_3.schem")),
    ("house/maison_poor_4.schem", include_bytes!("../../assets/medieval/house/maison_poor_4.schem")),
    ("house/maison_poor_5.schem", include_bytes!("../../assets/medieval/house/maison_poor_5.schem")),
    ("house/maison_poor_6.schem", include_bytes!("../../assets/medieval/house/maison_poor_6.schem")),
    ("house/maison_poor_7.schem", include_bytes!("../../assets/medieval/house/maison_poor_7.schem")),
    ("house/maison_poor_8.schem", include_bytes!("../../assets/medieval/house/maison_poor_8.schem")),
    ("house/maison_poor_9.schem", include_bytes!("../../assets/medieval/house/maison_poor_9.schem")),
    ("house/maison_middle_1.schem", include_bytes!("../../assets/medieval/house/maison_middle_1.schem")),
    ("house/maison_middle_2.schem", include_bytes!("../../assets/medieval/house/maison_middle_2.schem")),
    ("house/maison_middle_3.schem", include_bytes!("../../assets/medieval/house/maison_middle_3.schem")),
    ("house/maison_middle_4.schem", include_bytes!("../../assets/medieval/house/maison_middle_4.schem")),
    ("house/maison_middle_5.schem", include_bytes!("../../assets/medieval/house/maison_middle_5.schem")),
    ("house/maison_middle_6.schem", include_bytes!("../../assets/medieval/house/maison_middle_6.schem")),
    ("house/maison_middle_7.schem", include_bytes!("../../assets/medieval/house/maison_middle_7.schem")),
    ("house/maison_middle_8.schem", include_bytes!("../../assets/medieval/house/maison_middle_8.schem")),
    ("house/maison_middle_9.schem", include_bytes!("../../assets/medieval/house/maison_middle_9.schem")),
    ("house/maison_rich_1.schem", include_bytes!("../../assets/medieval/house/maison_rich_1.schem")),
    ("house/maison_rich_2.schem", include_bytes!("../../assets/medieval/house/maison_rich_2.schem")),
    ("house/maison_rich_3.schem", include_bytes!("../../assets/medieval/house/maison_rich_3.schem")),
    ("house/maison_rich_4.schem", include_bytes!("../../assets/medieval/house/maison_rich_4.schem")),
    ("house/maison_rich_5.schem", include_bytes!("../../assets/medieval/house/maison_rich_5.schem")),
    ("house/maison_rich_6.schem", include_bytes!("../../assets/medieval/house/maison_rich_6.schem")),
    ("house/maison_rich_7.schem", include_bytes!("../../assets/medieval/house/maison_rich_7.schem")),
    ("house/maison_rich_8.schem", include_bytes!("../../assets/medieval/house/maison_rich_8.schem")),
    ("house/maison_rich_9.schem", include_bytes!("../../assets/medieval/house/maison_rich_9.schem")),
    ("manor/manoir.schem", include_bytes!("../../assets/medieval/manor/manoir.schem")),
    ("mill/moulin.schem", include_bytes!("../../assets/medieval/mill/moulin.schem")),
    ("stable/grange_ecurie.schem", include_bytes!("../../assets/medieval/stable/grange_ecurie.schem")),
    ("tavern/auberge.schem", include_bytes!("../../assets/medieval/tavern/auberge.schem")),
    ("watchtower/tour_de_guet.schem", include_bytes!("../../assets/medieval/watchtower/tour_de_guet.schem")),
    ("market/etal_fleurs.schem", include_bytes!("../../assets/medieval/market/etal_fleurs.schem")),
    ("market/etal_fruits.schem", include_bytes!("../../assets/medieval/market/etal_fruits.schem")),
    ("market/etal_outils.schem", include_bytes!("../../assets/medieval/market/etal_outils.schem")),
    ("market/etal_primeur.schem", include_bytes!("../../assets/medieval/market/etal_primeur.schem")),
    ("chapel/chapelle.schem", include_bytes!("../../assets/medieval/chapel/chapelle.schem")),
    ("church/eglise_2_clochers.schem", include_bytes!("../../assets/medieval/church/eglise_2_clochers.schem")),
    ("church/eglise_base.schem", include_bytes!("../../assets/medieval/church/eglise_base.schem")),
    ("market/stall_a_blue.schem", include_bytes!("../../assets/medieval/market/stall_a_blue.schem")),
    ("market/stall_a_cyan.schem", include_bytes!("../../assets/medieval/market/stall_a_cyan.schem")),
    ("market/stall_a_lime.schem", include_bytes!("../../assets/medieval/market/stall_a_lime.schem")),
    ("market/stall_a_orange.schem", include_bytes!("../../assets/medieval/market/stall_a_orange.schem")),
    ("market/stall_a_purple.schem", include_bytes!("../../assets/medieval/market/stall_a_purple.schem")),
    ("market/stall_a_red.schem", include_bytes!("../../assets/medieval/market/stall_a_red.schem")),
    ("market/stall_a_yellow.schem", include_bytes!("../../assets/medieval/market/stall_a_yellow.schem")),
    ("market/stall_b_blue.schem", include_bytes!("../../assets/medieval/market/stall_b_blue.schem")),
    ("market/stall_b_cyan.schem", include_bytes!("../../assets/medieval/market/stall_b_cyan.schem")),
    ("market/stall_b_lime.schem", include_bytes!("../../assets/medieval/market/stall_b_lime.schem")),
    ("market/stall_b_orange.schem", include_bytes!("../../assets/medieval/market/stall_b_orange.schem")),
    ("market/stall_b_purple.schem", include_bytes!("../../assets/medieval/market/stall_b_purple.schem")),
    ("market/stall_b_red.schem", include_bytes!("../../assets/medieval/market/stall_b_red.schem")),
    ("market/stall_b_yellow.schem", include_bytes!("../../assets/medieval/market/stall_b_yellow.schem")),
    ("market/stall_c_blue.schem", include_bytes!("../../assets/medieval/market/stall_c_blue.schem")),
    ("market/stall_c_cyan.schem", include_bytes!("../../assets/medieval/market/stall_c_cyan.schem")),
    ("market/stall_c_lime.schem", include_bytes!("../../assets/medieval/market/stall_c_lime.schem")),
    ("market/stall_c_orange.schem", include_bytes!("../../assets/medieval/market/stall_c_orange.schem")),
    ("market/stall_c_purple.schem", include_bytes!("../../assets/medieval/market/stall_c_purple.schem")),
    ("market/stall_c_red.schem", include_bytes!("../../assets/medieval/market/stall_c_red.schem")),
    ("market/stall_c_yellow.schem", include_bytes!("../../assets/medieval/market/stall_c_yellow.schem")),
    ("market/stall_d_smithy.schem", include_bytes!("../../assets/medieval/market/stall_d_smithy.schem")),
    ("town_hall/mairie.schem", include_bytes!("../../assets/medieval/town_hall/mairie.schem")),
];

/// The stalls' footprints across (x) and deep (z): their doors are on the
/// front (south) at the ground, the stalls having no foundation.
const STALLS: &[(&str, [i32; 2])] = &[("stall_a", [3, 4]), ("stall_b", [5, 4]), ("stall_c", [5, 7]), ("stall_d", [5, 5])];

/// Cells of a house plan, x and z.
type Cells = &'static [[i32; 2]];

/// The houses: their cells on the ground and on a storey above, each in
/// two wealths and two seeds. Their front, with the door, faces north.
const HOUSES: &[(Cells, Cells)] = &[
    (&[[0, 0], [0, 1]], &[]),
    (&[[0, 0], [1, 0]], &[[0, 0], [1, 0]]),
    (&[[0, 0], [1, 0], [0, 1], [1, 1]], &[[0, 0], [1, 0], [0, 1], [1, 1]]),
    (&[[0, 0], [1, 0], [0, 1], [1, 1]], &[[0, 0], [1, 0]]),
    (&[[0, 0], [1, 0], [0, 1]], &[]),
    (&[[0, 0], [1, 0], [0, 1]], &[[0, 0], [1, 0]]),
    (&[[0, 0], [1, 0], [2, 0]], &[[0, 0], [1, 0], [2, 0]]),
    (&[[0, 0], [1, 0], [2, 0], [1, 1]], &[[0, 0], [1, 0], [2, 0]]),
    (&[[0, 0], [1, 0], [0, 1], [1, 1], [0, 2], [1, 2]], &[[0, 0], [1, 0], [0, 1], [1, 1]]),
];

/// The houses written as schematics into `root/house/`, from the house
/// grammar: each set on two more layers of cobblestone under its plinth
/// (the pack's three of foundation), its eaves and barge boards inside.
fn write_houses(root: &Path) -> std::io::Result<()> {
    for (name, size, placed) in houses() {
        super::testpack::write(root, &format!("house/{name}.nbt"), (size, placed))?;
    }
    Ok(())
}

/// The houses of the pack: each one's file name, size and blocks, its
/// door on the north before it is turned.
/// The houses of the grammar as buildings of cells: each one's file name
/// (without its extension) and building, its door on the north.
pub fn grammar_houses() -> Vec<(String, massif_core::settlements::Building)> {
    use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
    let mut out = Vec::new();
    for (k, (ground, upper)) in HOUSES.iter().enumerate() {
        // Poor, middle and rich, two of each.
        for (wealth, seed) in [(1.5, 1u64), (1.5, 6), (2.0, 2), (2.0, 5), (3.0, 3), (3.0, 4)] {
            let mut b = Building::new(1, [0, 0, 0], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
            // One timber storey at most: over a rich house's stone ground
            // floor; the others are a storey under their roof.
            let upper: &[[i32; 2]] = if wealth >= 2.5 { upper } else { &[] };
            b.cells = ground.iter().map(|c| Cell { at: [c[0], 0, c[1]], kind: CellKind::Room }).chain(upper.iter().map(|c| Cell { at: [c[0], 1, c[1]], kind: CellKind::Room })).collect();
            b.params.insert("wealth".into(), wealth);
            b.seed = seed + k as u64 * 8;
            // Two layers of foundation under the plinth (the pack's three).
            b.params.insert("foundation".into(), 2.0);
            let w = if wealth >= 2.5 { 3 } else if wealth >= 1.75 { 2 } else { 1 };
            out.push((format!("house_{}_w{w}_{seed}", k + 1), b));
        }
    }
    out
}

/// The house of the grammar written as `stem` (a file name without its
/// extension), as a building of cells, if it is one.
pub fn grammar_house(stem: &str) -> Option<massif_core::settlements::Building> {
    if !stem.starts_with("house_") {
        return None;
    }
    grammar_houses().into_iter().find(|(n, _)| n == stem).map(|(_, b)| b)
}

fn houses() -> Vec<(String, [i32; 3], super::testpack::Blocks)> {
    let mut out = Vec::new();
    for (name, b) in grammar_houses() {
        {
            let blocks = b.blocks();
            let lo = [0, 1, 2].map(|a| blocks.iter().map(|(p, _)| p[a]).min().unwrap_or(0));
            let hi = [0, 1, 2].map(|a| blocks.iter().map(|(p, _)| p[a]).max().unwrap_or(0));
            let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
            let placed: super::testpack::Blocks = blocks.into_iter().map(|(p, s)| ([p[0] - lo[0], p[1] - lo[1], p[2] - lo[2]], s, None)).collect();
            out.push((name, size, placed));
        }
    }
    out
}

/// The pack's wells, into `root/well/`: a rim of stone five blocks square
/// a block above the ground (stone bricks or cobblestone, mossy here and
/// there), water in its shaft, a spruce post at each corner under beams,
/// and over it a little roof by the pack's rules, a lantern hanging on a
/// chain from its ridge.
fn write_wells(root: &Path) -> std::io::Result<()> {
    let found = 3;
    for (k, bricks) in [true, false].into_iter().enumerate() {
        let mut b: std::collections::HashMap<[i32; 3], String> = std::collections::HashMap::new();
        let mix = |x: i32, y: i32, z: i32| {
            let h = (x * 7 + y * 13 + z * 5 + k as i32 * 3).rem_euclid(5);
            match (bricks, h) {
                (true, 0) => "minecraft:mossy_stone_bricks",
                (true, 1) => "minecraft:cracked_stone_bricks",
                (true, _) => "minecraft:stone_bricks",
                (false, 0 | 1) => "minecraft:mossy_cobblestone",
                (false, _) => "minecraft:cobblestone",
            }
        };
        for z in 0..5 {
            for x in 0..5 {
                let rim = x == 0 || z == 0 || x == 4 || z == 4;
                b.insert([x, 0, z], "minecraft:cobblestone".into());
                for y in 1..found {
                    b.insert([x, y, z], if rim { mix(x, y, z).into() } else { "minecraft:water[level=0]".into() });
                }
                if rim {
                    b.insert([x, found, z], mix(x, found, z).into());
                }
                let corner = (x == 0 || x == 4) && (z == 0 || z == 4);
                if corner {
                    for y in found + 1..found + 3 {
                        b.insert([x, y, z], "minecraft:spruce_log[axis=y]".into());
                    }
                }
            }
        }
        // Beams round the top of the posts.
        let ytop = found + 3;
        for i in 0..5 {
            for (p, axis) in [([i, ytop, 0], "x"), ([i, ytop, 4], "x"), ([0, ytop, i], "z"), ([4, ytop, i], "z")] {
                b.entry(p).or_insert(format!("minecraft:spruce_log[axis={axis}]"));
            }
        }
        // The roof along x, its gables of spruce planks round a post; a
        // ridge beam under its apex, the chain and the lantern under it.
        for (p, s) in massif_core::house::roof_blocks((0, 4, 0, 4), ytop, false, "minecraft:spruce_log", "minecraft:spruce_planks", k == 0) {
            b.entry(p).or_insert(s);
        }
        for x in 1..4 {
            b.insert([x, ytop + 2, 2], "minecraft:spruce_log[axis=x]".into());
        }
        b.insert([2, ytop + 1, 2], "minecraft:chain[axis=y,waterlogged=false]".into());
        b.insert([2, ytop, 2], "minecraft:lantern[hanging=true,waterlogged=false]".into());
        massif_core::connect::connect(&mut b);
        let lo = [0, 1, 2].map(|a| b.keys().map(|p| p[a]).min().unwrap_or(0));
        let hi = [0, 1, 2].map(|a| b.keys().map(|p| p[a]).max().unwrap_or(0));
        let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
        let mut placed: super::testpack::Blocks = b.into_iter().map(|(p, s)| ([p[0] - lo[0], p[1] - lo[1], p[2] - lo[2]], s, None)).collect();
        placed.sort_by_key(|b| b.0);
        super::testpack::write(root, &format!("well/well_{}.nbt", k + 1), (size, placed))?;
    }
    Ok(())
}

/// Write the Medieval pack into `dir` (`dir/Medieval/…`): its folder.
/// The hand-built houses of every wealth: file, wealth, door (its lower
/// half, as saved, the entrance on the south).
const BUILT: &[(&str, &str, [i32; 3])] = &[
    ("maison_poor_1.schem", "poor", [3, 4, 5]),
    ("maison_poor_2.schem", "poor", [3, 4, 7]),
    ("maison_poor_3.schem", "poor", [4, 4, 5]),
    ("maison_poor_4.schem", "poor", [4, 4, 7]),
    ("maison_poor_5.schem", "poor", [3, 4, 7]),
    ("maison_poor_6.schem", "poor", [4, 4, 5]),
    ("maison_poor_7.schem", "poor", [4, 4, 7]),
    ("maison_poor_8.schem", "poor", [4, 4, 7]),
    ("maison_poor_9.schem", "poor", [4, 4, 7]),
    ("maison_middle_1.schem", "middle", [4, 4, 7]),
    ("maison_middle_2.schem", "middle", [5, 4, 7]),
    ("maison_middle_3.schem", "middle", [4, 4, 9]),
    ("maison_middle_4.schem", "middle", [5, 4, 11]),
    ("maison_middle_5.schem", "middle", [5, 4, 9]),
    ("maison_middle_6.schem", "middle", [5, 4, 9]),
    ("maison_middle_7.schem", "middle", [5, 4, 9]),
    ("maison_middle_8.schem", "middle", [4, 4, 11]),
    ("maison_middle_9.schem", "middle", [5, 4, 9]),
    ("maison_rich_1.schem", "rich", [5, 4, 7]),
    ("maison_rich_2.schem", "rich", [6, 4, 11]),
    ("maison_rich_3.schem", "rich", [6, 4, 8]),
    ("maison_rich_4.schem", "rich", [7, 4, 13]),
    ("maison_rich_5.schem", "rich", [6, 4, 10]),
    ("maison_rich_6.schem", "rich", [5, 4, 9]),
    ("maison_rich_7.schem", "rich", [7, 4, 7]),
    ("maison_rich_8.schem", "rich", [7, 4, 15]),
    ("maison_rich_9.schem", "rich", [7, 4, 12]),
];

pub fn write_medieval_pack(dir: &Path) -> std::io::Result<PathBuf> {
    let root = dir.join("Medieval");
    std::fs::create_dir_all(&root)?;
    for (path, bytes) in FILES {
        let p = root.join(path);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(p, bytes)?;
    }
    write_houses(&root)?;
    super::testpack::write_wells_and_props(&root)?;
    write_wells(&root)?;
    let mut files = serde_json::Map::new();
    for (path, _) in FILES.iter().filter(|(p, _)| p.starts_with("market/")) {
        let name = path.trim_start_matches("market/");
        if let Some((_, [w, d])) = STALLS.iter().find(|(k, _)| name.starts_with(k)) {
            files.insert(name.to_owned(), serde_json::json!({ "door": [w / 2, 0, d - 1] }));
        }
    }
    for (name, door) in [("etal_primeur.schem", [1, 3, 3]), ("etal_fruits.schem", [2, 3, 3]), ("etal_fleurs.schem", [2, 3, 4]), ("etal_outils.schem", [2, 3, 4])] {
        files.insert(name.to_owned(), serde_json::json!({ "door": door }));
    }
    // Houses built by hand, seven in ten (the user's thirty: three of
    // their own and twenty-seven of every wealth), the grammar's for the
    // rest; each of a wealth, the poor ones out on the edges, the rich by
    // the square.
    let grammar = HOUSES.len() as f64 * 6.0;
    let by_hand = grammar * 0.7 / 0.3 / (BUILT.len() + 3) as f64;
    let mut houses = serde_json::json!({
        "maison_bois.schem": { "door": [3, 3, 8], "entrance": "south", "weight": by_hand, "wealth": "middle" },
        "maison_chaux.schem": { "door": [4, 3, 10], "entrance": "south", "weight": by_hand, "wealth": "middle" },
        "maison_colombages.schem": { "door": [5, 3, 12], "entrance": "south", "weight": by_hand, "wealth": "rich" }
    });
    for (file, wealth, door) in BUILT {
        houses[*file] = serde_json::json!({ "door": door, "entrance": "south", "weight": by_hand, "wealth": wealth });
    }
    for (name, _, _) in self::houses() {
        let wealth = if name.contains("_w1_") { "poor" } else if name.contains("_w2_") { "middle" } else { "rich" };
        houses[format!("{name}.nbt")] = serde_json::json!({ "wealth": wealth });
    }
    let one = |file: &str, door: [i32; 3]| serde_json::json!({ file: { "door": door, "entrance": "south" } });
    let manifest = serde_json::json!({
        "name": NAME,
        "author": "Massif",
        "description": "A medieval village grown round its square: a church facing it, the town hall beside it, a tavern, a forge and a bakery, stalls in rows on the square, houses along winding lanes; a manor, a mill, watchtowers and a barn on its outskirts, a fountain in larger villages.",
        "foundation": 3,
        "sizes": { "small": [7, 11], "medium": [11, 16], "large": [16, 24] },
        "types": {
            "house": { "share": 0.9, "entrance": "north", "files": houses },
            "well": { "max": 1, "centre": true, "rules": [{ "count": 1, "max_village_size": 29 }] },
            "fountain": { "share": 0, "max": 1, "place": "middle", "rules": [{ "count": 1, "min_village_size": 30 }], "files": one("fontaine.schem", [3, 3, 6]) },
            "tavern": { "share": 0, "max": 1, "near": "town_hall", "rules": [{ "count": 1, "min_village_size": 20 }], "files": one("auberge.schem", [6, 3, 16]) },
            "forge": { "share": 0, "max": 1, "count": 1, "files": one("forge.schem", [4, 3, 10]) },
            "bakery": { "share": 0, "max": 1, "count": 1, "files": one("boulangerie.schem", [4, 3, 8]) },
            "manor": { "share": 0, "max": 1, "edge": true, "rules": [{ "count": 1, "min_village_size": 30 }], "files": one("manoir.schem", [8, 4, 20]) },
            "mill": { "share": 0, "max": 1, "edge": true, "prefer": "high_ground", "count": 1, "files": one("moulin.schem", [4, 3, 8]) },
            "watchtower": { "share": 0, "max": 2, "edge": true, "rules": [{ "count": [1, 2], "min_village_size": 25 }], "files": one("tour_de_guet.schem", [2, 3, 4]) },
            "stable": { "share": 0, "max": 1, "edge": true, "count": 1, "files": one("grange_ecurie.schem", [5, 3, 14]) },
            "church": { "share": 0, "count": 1, "unique": true },
            "town_hall": { "share": 0, "count": 1 },
            "chapel": { "share": 0, "rules": [{ "count": 1, "chance": 0.5, "min_village_size": 40 }] },
            "market": { "share": 0, "max": 4, "files": files }
        },
        "props": { "along_roads": ["lamppost", "bench"], "near": { "market": ["cart", "crates"] } },
        "roads": {
            "main": { "width": 4, "blocks": { "minecraft:gravel": 14, "minecraft:andesite": 1 }, "edges": { "minecraft:gravel": 6, "minecraft:coarse_dirt": 1 } },
            "side": { "width": 2, "blocks": { "minecraft:dirt_path": 4, "minecraft:coarse_dirt": 3, "minecraft:gravel": 1 } },
            "square": {
                "width": 21,
                "blocks": { "minecraft:cobblestone": 5, "minecraft:stone_bricks": 3, "minecraft:andesite": 3, "minecraft:mossy_cobblestone": 1, "minecraft:gravel": 1 },
                "edges": { "minecraft:stone_bricks": 6, "minecraft:mossy_stone_bricks": 1 },
                "reach": 9,
                "fade": 12
            }
        },
        "gardens": true,
        "land": {
            "fences": { "spruce_fence": 3, "oak_fence": 3, "oak_leaves": 3, "cobblestone_wall": 2, "": 3 },
            "gardens": { "beds": 7, "flowers": 2, "orchard": 3, "pond": 1, "yard": 2 },
            "crops": { "carrots": 3, "potatoes": 3, "beetroots": 2, "wheat": 1, "pumpkins": 2, "berries": 1, "herbs": 2 },
            "flowers": ["poppy", "dandelion", "cornflower", "oxeye_daisy", "azure_bluet", "allium", "red_tulip", "lily_of_the_valley"],
            "tall_flowers": ["rose_bush", "peony", "lilac"],
            "fruit": ["oak", "beech"],
            "trees": ["oak", "birch", "beech", "oak"],
            "fields": { "wheat": 9, "hay": 3, "fallow": 2, "carrots": 2, "potatoes": 2, "beetroots": 1, "ploughed": 1, "stubble": 1 },
            "last_fields": { "wheat": 4, "hay": 4, "fallow": 3, "ploughed": 1, "stubble": 1 },
            "earth": { "dirt_path": 5, "coarse_dirt": 2 },
            "tracks": { "dirt_path": 7, "coarse_dirt": 2 },
            "stones": { "cobblestone": 3, "mossy_cobblestone": 3, "andesite": 2, "stone": 1 }
        },
        "layout": {
            "version": 1,
            "reach": 80,
            "steps": [
                { "id": "square", "kind": "point", "role": "square", "name": "Village square", "need": "required", "help": "Where the village square lies: the village grows round it.", "color": "#e07b39", "ideal": { "count": [1, 1] } },
                { "id": "main_road", "kind": "road", "role": "main", "name": "Main road", "need": "optional", "help": "The road through, which the lanes join.", "color": "#c8a46e" }
            ],
            "centre": [
                { "type": "church", "faces": "square" },
                { "type": "town_hall", "beside": "church" }
            ]
        }
    });
    std::fs::write(root.join("village.json"), serde_json::to_string_pretty(&manifest).map_err(std::io::Error::other)?)?;
    Ok(root)
}

/// A house's blocks: each one's place and state.
pub type HouseBlocks = Vec<([i32; 3], String)>;

/// Every house the pack writes, as the grammar builds it: `(name, blocks)`,
/// its door on the north, before it is turned.
pub fn house_variants() -> Vec<(String, HouseBlocks)> {
    houses().into_iter().map(|(n, _, b)| (n, b.into_iter().map(|(p, s, _)| (p, s)).collect())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blocks of a house turned `turn` quarters, as a placement lays it.
    fn turned(blocks: &[([i32; 3], String)], turn: u8) -> std::collections::HashMap<[i32; 3], String> {
        blocks.iter().map(|(p, s)| (crate::geom::place(*p, [0, 0, 0], turn), massif_core::objects::transform_state(s, turn, false))).collect()
    }

    fn prop<'a>(s: &'a str, k: &str) -> Option<&'a str> {
        s.split_once('[')?.1.trim_end_matches(']').split(',').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| v))
    }

    /// No stair is upside down but the barge boards' alternate pieces:
    /// spruce stairs under a spruce stair or slab of the board.
    #[test]
    fn every_house_s_stairs_are_the_right_way_up_at_every_turn() {
        let mut bad = Vec::new();
        for (name, blocks) in house_variants() {
            for turn in 0..4 {
                let w = turned(&blocks, turn);
                for (p, s) in &w {
                    if !s.contains("_stairs[") || prop(s, "half") != Some("top") {
                        continue;
                    }
                    let above = w.get(&[p[0], p[1] + 1, p[2]]).map(String::as_str).unwrap_or("");
                    let barge = s.starts_with("minecraft:spruce_stairs") && (above.starts_with("minecraft:spruce_stairs") && prop(above, "half") == Some("bottom") || above.starts_with("minecraft:spruce_slab"));
                    if !barge {
                        bad.push(format!("{name} turned {turn} at {p:?}: {s} under {above}"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} upside-down stairs: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
    }

    /// One storey of timber at most: only rich houses (a stone ground
    /// floor) of three cells or more have a storey over the ground.
    #[test]
    fn houses_have_one_timber_storey_at_most() {
        for (name, blocks) in house_variants() {
            // The ground floor's windows are at 4 (over two of foundation),
            // a storey's at 9.
            let upper = blocks.iter().any(|(p, s)| s.contains("glass_pane") && p[1] > 6);
            let rich = name.contains("_w3_");
            let large = !["house_1_", "house_5_"].iter().any(|n| name.starts_with(n));
            assert_eq!(upper, rich && large, "{name}: a storey over the ground {upper}");
        }
    }

    /// Nothing hangs before a window where a roof is: no trapdoor or flower
    /// with a stair or slab over it, or before it.
    #[test]
    fn awnings_and_shutters_keep_out_of_the_roofs() {
        let mut bad = Vec::new();
        for (name, blocks) in house_variants() {
            let w: std::collections::HashMap<[i32; 3], String> = blocks.iter().cloned().collect();
            let roof = |p: [i32; 3]| w.get(&p).is_some_and(|s| s.contains("_stairs") || s.contains("_slab") || s.contains("deepslate_tiles"));
            for (p, s) in &w {
                if !s.contains("trapdoor") {
                    continue;
                }
                let f = match prop(s, "facing") {
                    Some("north") => [0, -1],
                    Some("south") => [0, 1],
                    Some("east") => [1, 0],
                    _ => [-1, 0],
                };
                let near = [[p[0], p[1] + 1, p[2]], [p[0] + f[0], p[1], p[2] + f[1]], [p[0] + f[0], p[1] + 1, p[2] + f[1]]];
                if near.iter().any(|q| roof(*q)) {
                    bad.push(format!("{name} at {p:?}: {s}"));
                }
            }
        }
        assert!(bad.is_empty(), "{} trapdoors in a roof: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
    }

    #[test]
    fn every_house_s_panes_run_along_their_walls_at_every_turn() {
        let mut bad = Vec::new();
        for (name, blocks) in house_variants() {
            for turn in 0..4 {
                let w = turned(&blocks, turn);
                for (p, s) in &w {
                    if !s.contains("glass_pane") {
                        continue;
                    }
                    // A window's wall: the side whose two neighbours are walls
                    // (not air, panes or trapdoors).
                    let wall = |dx: i32, dz: i32| w.get(&[p[0] + dx, p[1], p[2] + dz]).is_some_and(|o| !o.contains("trapdoor") && !o.contains("pane") && !o.contains("door") && !o.contains("tulip") && !o.contains("poppy") && !o.contains("cornflower") && !o.contains("bluet"));
                    // (Or another pane of a window two wide.)
                    let side = |dx: i32, dz: i32| wall(dx, dz) || w.get(&[p[0] + dx, p[1], p[2] + dz]).is_some_and(|o| o.contains("glass_pane"));
                    let along_x = side(1, 0) && side(-1, 0);
                    let along_z = side(0, 1) && side(0, -1);
                    let ok = if along_x {
                        prop(s, "east") == Some("true") && prop(s, "west") == Some("true") && prop(s, "north") == Some("false") && prop(s, "south") == Some("false")
                    } else if along_z {
                        prop(s, "north") == Some("true") && prop(s, "south") == Some("true") && prop(s, "east") == Some("false") && prop(s, "west") == Some("false")
                    } else {
                        false
                    };
                    if !ok {
                        bad.push(format!("{name} turned {turn} at {p:?}: {s} (walls along x {along_x}, along z {along_z})"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} panes: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
    }

    /// A candle stands on the full top of a block: on a bottom slab, as the
    /// altars were, the game breaks it.
    #[test]
    fn no_candle_stands_on_a_bottom_slab() {
        let dir = std::env::temp_dir().join(format!("massif-candles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = write_medieval_pack(&dir).unwrap();
        let mut candles = 0;
        for (path, _) in FILES {
            let blocks: std::collections::HashMap<[i32; 3], String> = crate::village::pack::plan_of(&root.join(path)).unwrap().blocks.into_iter().map(|b| (b.0, b.1)).collect();
            for (p, _) in blocks.iter().filter(|(_, s)| s.starts_with("minecraft:candle")) {
                let under = blocks.get(&[p[0], p[1] - 1, p[2]]).map_or("nothing", String::as_str);
                assert!(under != "nothing" && !under.contains("type=bottom"), "{path}: a candle at {p:?} over {under}");
                candles += 1;
            }
        }
        assert!(candles >= 5, "{candles}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_medieval_pack_reads_with_its_rules_and_the_user_s_builds() {
        let dir = std::env::temp_dir().join(format!("massif-medieval-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = write_medieval_pack(&dir).unwrap();
        let read = crate::village::pack::read_pack_checked(&root).unwrap();
        assert!(!read.problems.iter().any(|p| p.serious), "{:?}", read.problems);
        let th = &read.themes[0];
        assert_eq!(th.pack, "Medieval");
        let church = th.kind("church").unwrap();
        assert_eq!((church.variants.len(), church.rules.len(), church.variants.iter().all(|v| v.unique)), (2, 1, true));
        assert_eq!(th.kind("town_hall").unwrap().variants.len(), 1);
        // The houses of the grammar, their doors found on their fronts.
        let house = th.kind("house").unwrap();
        assert_eq!(house.variants.len(), HOUSES.len() * 6 + 3 + BUILT.len());
        // Every house of a wealth, nine hand-built houses of each.
        for w in [-1, 0, 1] {
            assert_eq!(house.variants.iter().filter(|v| v.wealth == Some(w) && v.file.file_name().is_some_and(|n| n.to_string_lossy().contains(["poor", "middle", "rich"][(w + 1) as usize]))).count(), 9, "{w}");
        }
        assert!(house.variants.iter().all(|v| v.wealth.is_some()));
        // Their doors, set back in some, where the manifest says.
        for (file, _, door) in BUILT {
            let v = house.variants.iter().find(|v| v.file.file_name().is_some_and(|n| n == *file)).unwrap();
            assert_eq!(v.door, *door, "{file}");
        }
        for t in ["tavern", "forge", "bakery", "mill", "manor", "watchtower", "stable", "fountain"] {
            assert_eq!(th.kind(t).map(|k| k.variants.len()), Some(1), "{t}");
        }
        assert_eq!(th.kind("market").unwrap().variants.len(), 26);
        let grammar = |v: &&crate::village::pack::Variant| v.file.file_name().is_some_and(|n| n.to_string_lossy().starts_with("house_"));
        assert!(house.variants.iter().filter(grammar).all(|v| v.door_found && v.entrance == crate::village::Side::North), "{:?}", house.variants.iter().filter(|v| !v.door_found).map(|v| &v.file).collect::<Vec<_>>());
        // The houses built by hand, seven in ten.
        let (theirs, all): (f32, f32) = (house.variants.iter().filter(|v| !grammar(v)).map(|v| v.weight).sum(), house.variants.iter().map(|v| v.weight).sum());
        assert!((theirs / all - 0.7).abs() < 0.01, "{}", theirs / all);
        assert_eq!(th.kind("chapel").unwrap().rules[0].min_village_size, 40);
        let market = th.kind("market").unwrap();
        // Massif's stalls stand on the ground, their doors at its level.
        let ours: Vec<_> = market.variants.iter().filter(|v| v.file.file_name().is_some_and(|n| n.to_string_lossy().starts_with("stall_"))).collect();
        assert_eq!(ours.len(), 22);
        assert!(ours.iter().all(|v| v.door[1] == 0), "{:?}", ours.iter().map(|v| v.door).collect::<Vec<_>>());
        let layout = th.layout.as_ref().unwrap();
        assert_eq!((layout.reach, layout.centre.len()), (80, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
