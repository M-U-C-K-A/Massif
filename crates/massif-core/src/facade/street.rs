//! A street corner built by the rules, for them to be judged in.

use super::{Dir, House, Look, Scene, Site, Storey, Top};

/// Warm stone and ochre plaster, brick between dark beams, orange tiles.
pub fn ochre() -> Look {
    Look {
        stone: "weathered_limestone_brick",
        worn: "light_limestone_spolia",
        foot: "dirty_dark_gray_limestone_cobbles",
        dressed: "light_limestone_brick",
        quoin: "large_limestone_block",
        cornice: "limestone_cornice_model",
        arch: "red_clay_brick",
        plaster: "yellow_plaster",
        bare: "lightly_plastered_brick",
        panel: "yellow_plaster_with_tudor",
        log: "minecraft:stripped_spruce_log",
        beam: "spruce_wood_beam",
        planks: "norway_spruce_wood_plank",
        baluster: "horizontal_spruce_wood_railing",
        shutters: "split_oak_wood_shutters",
        glass: "arched_brown_wooden_frame_window",
        roof: "orange_clay_beaver_tail_tiles",
        mended: "brown_clay_beaver_tail_tiles",
    }
}

/// Pale stone and white panels under slate.
pub fn chalk() -> Look {
    Look { stone: "lime_mortar_masonry", worn: "dark_lime_mortar_masonry", foot: "worn_dark_lime_mortar_masonry", plaster: "white_plaster", bare: "worn_plastered_lime_mortar_masonry", panel: "tudor", roof: "dark_slate_roof_tiles", mended: "dark_slate_roof_tiles", ..ochre() }
}

/// Sandstone, red brick panels, brown tiles.
pub fn russet() -> Look {
    Look { stone: "light_limestone_spolia", worn: "dark_lime_mortar_masonry", foot: "worn_dark_lime_mortar_masonry", plaster: "worn_peach_plaster", bare: "lightly_plastered_brick", panel: "sandstone_with_tudor", roof: "brown_clay_beaver_tail_tiles", mended: "red_clay_beaver_tail_tiles", ..ochre() }
}

const GROUND: i32 = 8;

/// How far flights of four low steps, a block deep, have
/// climbed at `x`, in eighths of a block, the first step of each at `from`.
pub fn flights(x: i32, from: &[i32]) -> i32 {
    from.iter().map(|f| (x - f + 1).clamp(0, 4) * 3).sum()
}

/// The same climbs as a slope, an eighth a block, before and past the steps.
pub fn ramp(x: i32, from: &[i32]) -> i32 {
    from.iter().map(|f| (x - f + 5).clamp(0, 12)).sum()
}

/// The top of the street at (x, z), in eighths of a block over `GROUND`:
/// setts laid to a slope up the hill to the east, with a few steps in it, a
/// gentle fall to the north.
fn paving(site: &Site, x: i32, z: i32) -> i32 {
    let wobble = site.patch([x, 0, z], 6.0, 40) * 2.0 + site.chance([x, 0, z], 42) * 0.9;
    let run = (x - 27) as f64 + (z - 41) as f64 * 0.18 + wobble * 0.4;
    let north = if x < 26 { ((41 - z).max(0) as f64 / 3.5).floor() as i32 } else { 0 };
    // A stone sunk here and there, by an eighth.
    ((run * 0.7).floor() as i32).clamp(0, 25) + flights(x - 27, &[4, 18]) - north - i32::from(site.patch([x, 1, z], 1.6, 43) > 0.62)
}

/// The first block over the street at (x, z), and how much of the block
/// under it the paving fills, in eighths (8: all).
pub fn top(ground: &dyn Fn(i32, i32) -> i32, x: i32, z: i32) -> (i32, i32) {
    let h = ground(x, z);
    match h.rem_euclid(8) {
        0 => (GROUND + h.div_euclid(8), 8),
        part => (GROUND + h.div_euclid(8) + 1, part),
    }
}

pub fn pave(site: &mut Site, ground: &dyn Fn(i32, i32) -> i32, xs: std::ops::RangeInclusive<i32>, zs: std::ops::RangeInclusive<i32>) {
    for x in xs {
        for z in zs.clone() {
            let (y, part) = top(ground, x, z);
            let wear = site.patch([x, 0, z], 3.5, 41);
            let speck = site.chance([x, 0, z], 44) * 0.16;
            let kind = if wear + speck < 0.24 { "gray_limestone_cobble" } else if wear + speck < 0.86 { "dark_gray_limestone_cobble" } else { "dirty_dark_gray_limestone_cobble" };
            for u in 0..y {
                if u == y - 1 && part < 8 {
                    site.fill([x, u, z], format!("{kind}_slab[layers={part},type=bottom]"));
                } else {
                    site.fill([x, u, z], format!("{kind}s"));
                }
            }
        }
    }
}

/// What gathers along a street: tufts at the foot of the walls and between
/// the steps, fallen stones.
pub fn litter(site: &mut Site, ground: &dyn Fn(i32, i32) -> i32, xs: std::ops::RangeInclusive<i32>, zs: std::ops::RangeInclusive<i32>) {
    for x in xs {
        for z in zs.clone() {
            let (y, part) = top(ground, x, z);
            let p = [x, y, z];
            if site.blocks.contains_key(&p) || !site.blocks.get(&[x, y - 1, z]).is_some_and(|s| s.contains("cobble")) {
                continue;
            }
            let wall = Dir::ALL.iter().any(|d| site.blocks.get(&[x + d.step()[0], y, z + d.step()[1]]).is_some_and(|s| !s.contains("cobble") && !s.contains('[')));
            let damp = site.patch(p, 5.0, 50);
            let c = site.chance(p, 51);
            if c < if wall { 1.1 * damp } else { 0.05 * damp } {
                let plants = ["lush_grass", "common_meadow_grass", "thick_fern", "lobelia_flowers", "wild_daisy", "dead_grass"];
                let k = (site.patch(p, 4.0, 52) * 1.4 * plants.len() as f64) as usize % plants.len();
                site.put(p, format!("{}[layers={part}]", plants[k]));
            } else if part == 8 && c > if wall { 0.90 } else { 0.982 } {
                let d = Dir::ALL[(site.chance(p, 53) * 4.0) as usize % 4].name();
                site.put(p, if site.chance(p, 54) < 0.5 { format!("light_limestone_brick_corner_slab[facing={d},type=bottom]") } else { format!("light_limestone_brick_eighth_slab[facing={d},type=bottom]") });
            }
        }
    }
}

/// A shrub trained on a wall: leaves in a ragged ball, in flower here and
/// there.
fn bush(site: &mut Site, at: [i32; 3], reach: i32) {
    for x in -reach..=reach {
        for y in -reach..=reach {
            for z in -reach..=reach {
                let p = [at[0] + x, at[1] + y, at[2] + z];
                let far = ((x * x + y * y + z * z) as f64).sqrt() / (reach as f64 + 0.3);
                if far + site.chance(p, 80) * 0.55 < 1.0 {
                    let kind = if site.patch(p, 2.0, 81) > 0.55 { "wisteria_blossoms" } else { "wisteria_leaves" };
                    site.fill(p, format!("{kind}[distance=1,persistent=true]"));
                }
            }
        }
    }
}

/// Stones come down from a wall: a few dressed blocks, whole and broken,
/// lying about a place, on the steps wide enough to hold them.
pub fn fallen(site: &mut Site, ground: &dyn Fn(i32, i32) -> i32, at: [i32; 2], reach: i32) {
    for x in at[0] - reach..=at[0] + reach {
        for z in at[1] - reach..=at[1] + reach {
            let (y, part) = top(ground, x, z);
            // (A stone sinks into a step that does not fill its block.)
            let y = if part <= 4 { y - 1 } else { y };
            let near = 1.0 - ((x - at[0]) as f64).hypot((z - at[1]) as f64) / (reach + 1) as f64;
            let c = site.chance([x, 0, z], 70);
            if c < near * 0.34 && (part <= 4 || part == 8) {
                let d = Dir::ALL[(site.chance([x, 1, z], 71) * 4.0) as usize % 4].name();
                let kinds = [format!("weathered_limestone_brick_eighth_slab[facing={d},type=bottom]"), format!("light_limestone_brick_corner_slab[facing={d},type=bottom]"), format!("weathered_limestone_brick_quarter_slab[facing={d},layer=2,type=bottom]"), format!("light_limestone_brick_eighth_slab[facing={d},type=bottom]")];
                site.put([x, y, z], &kinds[(site.chance([x, 2, z], 72) * 4.0) as usize % 4]);
            }
        }
    }
}

/// Three houses joined in a row up a street, of three widths and heights,
/// and a small one across from them: the same rules, other sizes.
pub fn terrace(seed: u64) -> Scene {
    let mut site = Site { seed, ..Site::default() };
    let level = Site { seed, ..Site::default() };
    let ground = |x: i32, z: i32| paving(&level, x, z);
    let street = |p: [i32; 3]| top(&ground, p[0], p[2]).0;
    let house = |corner: [i32; 2], size: [i32; 2], storeys: &[(Storey, i32)], top_: Top, look: Look, fronts: &[Dir], arcade: &[Dir], dormers: i32| {
        // It stands on the lowest street in front of it.
        let mut h = House { corner, size, ground: GROUND, storeys: storeys.to_vec(), top: top_, look, arcade: arcade.to_vec(), fronts: fronts.to_vec(), dormers, lit: true, lived: None };
        h.ground = fronts.iter().flat_map(|&d| { let w = h.wall(d, 0); (0..w.width).map(move |i| w.at(i, 0, 1)) }).map(|p| top(&ground, p[0], p[2]).0).min().unwrap_or(GROUND);
        h
    };
    let (stone, balcony, plaster, timber) = (Storey::Stone, Storey::Balcony, Storey::Plaster, Storey::Timber);
    let all = [
        house([22, 26], [13, 15], &[(stone, 6), (timber, 6), (timber, 5)], Top::GablesNorthSouth, chalk(), &[Dir::South, Dir::West], &[Dir::South], 1),
        house([36, 25], [17, 16], &[(stone, 7), (balcony, 7), (timber, 5)], Top::GablesEastWest, ochre(), &[Dir::South], &[], 2),
        house([54, 27], [11, 14], &[(stone, 7), (timber, 6)], Top::GablesNorthSouth, russet(), &[Dir::South, Dir::East], &[], 1),
        house([36, 53], [11, 10], &[(stone, 6), (timber, 5)], Top::GablesEastWest, russet(), &[Dir::North, Dir::West], &[], 1),
        house([50, 54], [15, 13], &[(stone, 6), (plaster, 5), (timber, 5)], Top::GablesNorthSouth, chalk(), &[Dir::North, Dir::West], &[], 1),
        house([70, 34], [13, 19], &[(stone, 6), (timber, 6)], Top::GablesEastWest, ochre(), &[Dir::West, Dir::South], &[], 1),
    ];
    for h in all.iter().rev() {
        h.build(&mut site, &street);
    }
    site.trim();
    pave(&mut site, &ground, 0..=90, 10..=74);
    all[1].wall(Dir::South, 0).climb(&mut site, "white_clematis_vine", 15, GROUND + 4, 7, 2);
    all[3].wall(Dir::North, 0).climb(&mut site, "thick_ivy", 2, GROUND + 3, 8, 2);
    fallen(&mut site, &ground, [33, 47], 2);
    for (p, what) in [([37, 42], "tall_barrel[half=lower,open=false]"), ([38, 42], "small_barrels[facing=south,toggle=2]"), ([52, 42], "small_bench[facing=south,offset_toggle=false,shape=one]")] {
        let y = top(&ground, p[0], p[1]).0;
        site.put([p[0], y, p[1]], what);
    }
    site.settle();
    litter(&mut site, &ground, 0..=90, 10..=74);
    let g = GROUND as f64;
    Scene {
        blocks: site.blocks,
        views: vec![
            ("terrace".into(), [21.0, g + 2.3, 50.5], [40.5, g + 7.6, 41.0], 74.0),
            ("terrace-above".into(), [14.0, g + 20.0, 66.0], [42.0, g + 7.0, 38.0], 55.0),
        ],
    }
}

/// A town house of three storeys on the corner of two streets, the one to
/// its south climbing, its neighbours round it.
pub fn corner_house(seed: u64) -> Scene {
    let mut site = Site { seed, ..Site::default() };
    let level = Site { seed, ..Site::default() };
    let ground = |x: i32, z: i32| paving(&level, x, z);
    let street = |p: [i32; 3]| top(&ground, p[0], p[2]).0;
    let house = House {
        corner: [26, 24],
        size: [19, 17],
        ground: GROUND,
        storeys: vec![(Storey::Stone, 7), (Storey::Balcony, 7), (Storey::Timber, 6)],
        top: Top::GablesNorthSouth,
        look: ochre(),
        arcade: vec![Dir::West],
        fronts: vec![Dir::West, Dir::South],
        dormers: 2,
        lit: true,
        lived: None,
    };
    let neighbour = |corner: [i32; 2], size: [i32; 2], up: i32, storeys: &[(Storey, i32)], top: Top, look: Look, fronts: &[Dir]| House { corner, size, ground: GROUND + up, storeys: storeys.to_vec(), top, look, arcade: Vec::new(), fronts: fronts.to_vec(), dormers: 1, lit: true, lived: None };
    let (stone, plaster, timber) = (Storey::Stone, Storey::Plaster, Storey::Timber);
    let around = [
        neighbour([-8, 34], [16, 14], -1, &[(stone, 6), (timber, 6)], Top::GablesEastWest, russet(), &[Dir::East, Dir::South]),
        neighbour([-6, 12], [17, 19], 0, &[(stone, 6), (plaster, 5), (timber, 6)], Top::GablesNorthSouth, chalk(), &[Dir::East, Dir::South]),
        neighbour([12, -8], [15, 14], -1, &[(stone, 6), (timber, 6)], Top::GablesNorthSouth, chalk(), &[Dir::South]),
        neighbour([47, 27], [15, 13], 3, &[(stone, 5), (timber, 5)], Top::GablesEastWest, chalk(), &[Dir::South]),
        neighbour([64, 30], [14, 19], 5, &[(stone, 6), (timber, 6)], Top::GablesEastWest, russet(), &[Dir::West, Dir::South]),
        neighbour([33, 56], [17, 14], 1, &[(stone, 6), (timber, 6), (timber, 5)], Top::GablesEastWest, russet(), &[Dir::North, Dir::West]),
    ];
    for h in &around {
        h.build(&mut site, &street);
    }
    house.build(&mut site, &street);
    site.trim();
    pave(&mut site, &ground, -10..=80, -10..=74);
    around[3].wall(Dir::South, 0).climb(&mut site, "white_clematis_vine", 1, GROUND + 3, 9, 3);
    around[0].wall(Dir::East, 0).climb(&mut site, "thick_ivy", 12, GROUND - 1, 9, 3);
    around[5].wall(Dir::North, 0).climb(&mut site, "thick_ivy", 13, GROUND + 1, 9, 3);
    house.wall(Dir::South, 0).climb(&mut site, "white_clematis_vine", 17, GROUND + 3, 6, 2);
    house.sign(&mut site, &house.wall(Dir::West, 0), 15, GROUND + 5);
    for (p, what) in [([18, 39], "small_hand_cart[facing=south,offset_toggle=false,toggle=1]"), ([9, 43], "tall_barrel[half=lower,open=false]"), ([9, 44], "small_barrels[facing=east,toggle=2]"), ([32, 53], "tall_barrel[half=lower,open=false]"), ([31, 54], "small_barrels[facing=west,toggle=1]")] {
        site.put([p[0], top(&ground, p[0], p[1]).0, p[1]], what);
    }
    for (p, reach) in [([9, GROUND + 5, 45], 2), ([9, GROUND + 3, 43], 2), ([48, GROUND + 8, 41], 2), ([47, GROUND + 6, 42], 2), ([10, GROUND + 4, 27], 2)] {
        bush(&mut site, p, reach);
    }
    fallen(&mut site, &ground, [33, 46], 2);
    fallen(&mut site, &ground, [22, 43], 1);
    fallen(&mut site, &ground, [41, 50], 3);
    // Benches and barrels against the arcade's piers.
    let w = house.wall(Dir::West, 0);
    for (i, what) in [(12, "small_bench[facing=west,offset_toggle=false,shape=one]"), (7, "tall_barrel[half=lower,open=false]"), (6, "small_barrels[facing=west,toggle=1]"), (2, "small_bench[facing=west,offset_toggle=false,shape=one]")] {
        let p = w.at(i, 0, 1);
        site.put([p[0], street(p), p[2]], what);
    }
    site.settle();
    litter(&mut site, &ground, -10..=80, -10..=74);
    // Everything over 0.
    let g = GROUND as f64;
    let (dx, dz) = (12, 12);
    let blocks = site.blocks.into_iter().filter(|(p, _)| p[0] >= -dx && p[2] >= -dz).map(|(p, s)| ([p[0] + dx, p[1], p[2] + dz], s)).collect();
    let at = |x: f64, y: f64, z: f64| [x + dx as f64, g + y, z + dz as f64];
    Scene {
        blocks,
        views: vec![
            ("street".into(), at(18.2, 1.8, 50.5), at(29.6, 8.6, 38.5), 78.0),
            ("above".into(), at(4.0, 22.0, 64.0), at(32.0, 9.0, 34.0), 55.0),
        ],
    }
}
