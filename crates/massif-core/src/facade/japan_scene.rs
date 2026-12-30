//! Where the Japanese houses stand to be looked at: a house in its garden,
//! and a street of town houses.

use super::japan::{CEDAR, CYPRESS, Machiya, Timber, Yashiki, bamboo, garden_wall, gate, pine, rock, shrine, toro, well};
use super::rue::tree;
use super::{Dir, Scene, Site, Wall};

const GROUND: i32 = 6;

/// A garden's ground: moss in pools, raked gravel between them.
fn moss(site: &Site, x: i32, z: i32) -> &'static str {
    let m = site.patch([x, 0, z], 6.0, 340);
    if m > 0.52 { "green_sphagnum_moss_block" } else if m > 0.47 { "cushion_moss_covered_loamy_dirt" } else { "white_gravel" }
}

/// The ground's top at a place: flat inside `flat`, a hill round it.
fn hill(site: &Site, [x0, z0, x1, z1]: [i32; 4], x: i32, z: i32) -> i32 {
    let far = (x0 - x).max(x - x1).max(z0 - z).max(z - z1).max(0);
    GROUND + (far as f64 * 0.7 + (site.patch([x, 0, z], 5.0, 354) - 0.5) * 3.0 * (far as f64 / 4.0).min(1.0)).round().clamp(0.0, 11.0) as i32
}

fn ground(site: &mut Site, [x0, z0, x1, z1]: [i32; 4], flat: [i32; 4], top: &dyn Fn(&Site, i32, i32) -> &'static str) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            let h = hill(site, flat, x, z);
            for y in 0..h {
                let s = if y == h - 1 { top(site, x, z) } else { "minecraft:dirt" };
                site.fill([x, y, z], s);
            }
        }
    }
}

/// Trees and bamboo that close the view.
fn grove(site: &mut Site, flat: [i32; 4], [x0, z0, x1, z1]: [i32; 4]) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            let c = site.chance([x, 1, z], 350);
            if c < 0.2 {
                bamboo(site, [x, hill(site, flat, x, z), z]);
            }
        }
    }
    for x in (x0..x1).step_by(9) {
        for z in (z0..z1).step_by(9) {
            let mut p = [x + (site.chance([x, 2, z], 351) * 6.0) as i32, GROUND, z + (site.chance([x, 3, z], 351) * 6.0) as i32];
            p[1] = hill(site, flat, p[0], p[2]);
            // (Clear of the houses.)
            if (-2..=2).any(|a| (-2..=2).any(|b| (4..7).any(|u| site.blocks.get(&[p[0] + a, GROUND + u, p[2] + b]).is_some_and(|s| ["beam", "plaster", "tile"].iter().any(|k| s.contains(k)))))) {
                continue;
            }
            let high = 9 + (site.chance(p, 352) * 6.0) as i32;
            let leaves = ["dark_deciduous_leaves", "beech_tree_leaves", "pink_cherry_blossoms"][(site.chance(p, 353) * 2.99) as usize];
            tree(site, p, high, leaves);
        }
    }
}

/// A house in its garden, behind a wall.
pub fn yashiki(seed: u64) -> Scene {
    let mut site = Site { seed, ..Site::default() };
    let flat = [18, 17, 77, 82];
    let level = Site { seed, ..Site::default() };
    let house = Yashiki { corner: [36, 28], bays: [7, 5], ground: GROUND, timber: CYPRESS, lit: true, front: Dir::South, more: 0 };
    house.build(&mut site);
    // Stones to step on, from the gate to the steps.
    let path = |z: i32| 46 + ((z - 48) as f64 * 0.45).sin().round() as i32 * 2;
    for z in 48..66 {
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            if z % 3 == 0 {
                site.put([path(z) + dx, GROUND, z + dz], "dirty_gray_flagstone_slab[layers=2,type=bottom,waterlogged=false]");
            }
        }
    }
    for (x, z) in [(39, 51), (55, 59)] {
        toro(&mut site, [x, GROUND, z]);
    }
    pine(&mut site, [28, GROUND, 51], 10);
    pine(&mut site, [65, GROUND, 60], 7);
    tree(&mut site, [72, GROUND, 52], 8, "autumnal_maple_leaves");
    // A pond, stones round it, and rocks set in the moss in threes.
    let pond = |x: i32, z: i32| ((x - 59) as f64 / 8.5).powi(2) + ((z - 54) as f64 / 4.6).powi(2) + (level.patch([x, 0, z], 3.0, 362) - 0.5) * 0.7;
    for x in 44..74 {
        for z in 47..64 {
            if pond(x, z) < 1.0 {
                site.put([x, GROUND - 1, z], "minecraft:water[level=0]");
                site.put([x, GROUND - 2, z], "minecraft:gravel");
                site.put([x, GROUND - 3, z], "minecraft:dirt");
            } else if pond(x, z) < 1.35 && level.chance([x, 0, z], 363) < 0.13 {
                let r = 0.9 + level.chance([x, 1, z], 363) * 0.7;
                rock(&mut site, [x, GROUND, z], [r + 0.4, r], 0.3 + r * 0.35);
            }
        }
    }
    for (x, z, r, high) in [(33, 54, 2.4, 1.5), (30, 56, 1.7, 0.8), (35, 57, 1.4, 0.5), (71, 48, 2.3, 1.6), (68, 48, 1.4, 0.7)] {
        rock(&mut site, [x, GROUND, z], [r + 0.3, r], high);
    }
    for n in 0..14 {
        // (Low clipped mounds; none before whoever comes in by the gate.)
        let p = [26 + (site.chance([n, 0, 0], 360) * 46.0) as i32, GROUND, 49 + (site.chance([n, 1, 0], 360) * 11.0) as i32];
        if (p[0] - path(p[2])).abs() < 3 || p[2] > 56 || pond(p[0], p[2]) < 1.5 {
            continue;
        }
        if n % 3 == 0 {
            site.fill(p, "large_fern");
            continue;
        }
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                let far = (dx * dx + dz * dz) as f64 / 5.0;
                let q = [p[0] + dx, p[1], p[2] + dz];
                if far < 1.0 {
                    site.fill(q, format!("green_sphagnum_moss_block_layer[layers={}]", (7.0 * (1.0 - far).sqrt()).round().max(1.0) as i32));
                }
            }
        }
    }
    let wall = |left: [i32; 2], out: Dir, width: i32| Wall { left, out, width };
    let south = wall([20, 68], Dir::South, 56);
    garden_wall(&mut site, &CEDAR, &south, GROUND, 4);
    gate(&mut site, &CEDAR, &south, 24, GROUND, 3);
    garden_wall(&mut site, &CEDAR, &wall([75, 68], Dir::East, 50), GROUND, 4);
    garden_wall(&mut site, &CEDAR, &wall([20, 19], Dir::West, 50), GROUND, 4);
    grove(&mut site, flat, [2, 2, 94, 17]);
    grove(&mut site, flat, [2, 18, 17, 70]);
    grove(&mut site, flat, [78, 18, 94, 70]);
    ground(&mut site, [0, 0, 96, 90], flat, &moss);
    site.blocks.retain(|p, _| p.iter().all(|&v| v >= 0));
    Scene {
        blocks: site.blocks,
        views: vec![
            ("yashiki".into(), [39.0, 9.0, 66.0], [51.0, 12.0, 42.0], 66.0),
            ("yashiki-above".into(), [46.0, 25.0, 71.0], [49.0, 7.0, 42.0], 62.0),
            ("yashiki-veranda".into(), [36.5, 9.7, 46.5], [58.0, 9.2, 45.0], 65.0),
        ],
    }
}

/// A street of town houses that bends between its two rows, a shrine and a
/// well by the way, the gate of a larger house at its end.
pub fn machi(seed: u64) -> Scene {
    let mut site = Site { seed, ..Site::default() };
    let flat = [12, 14, 118, 66];
    let level = Site { seed, ..Site::default() };
    let timbers = [CYPRESS, Timber { plaster: "yellow_plaster", cloth: "brown_curtain", ..CYPRESS }, CEDAR, Timber { plaster: "light_gray_plaster", ..CEDAR }, Timber { plaster: "brown_plaster", cloth: "brown_curtain", ..CYPRESS }];
    // Where the north side's fronts would stand, and how wide the way is.
    let bend = |x: i32| 31.0 + 6.0 * ((x - 14) as f64 / 74.0 * std::f64::consts::PI).sin();
    let wide = 7;
    let mut shrine_x = 0;
    // Of each column, the fronts to its north and south.
    let mut fronts = [[0; 2]; 130];
    for (side, out) in [Dir::South, Dir::North].into_iter().enumerate() {
        let mut x = 16;
        let mut before = 9;
        let mut n = 0;
        while x < 84 {
            let c = |k: i32| level.chance([x, side as i32, k], 370);
            // (Posts fall on both its corners.)
            let width = [7, 7, 10, 10, 13][(c(0) * 4.99) as usize];
            let back = (c(5) * 1.99) as i32;
            let line = bend(x + width / 2).round() as i32;
            let z = if side == 0 { line - back } else { line + wide + 1 + back };
            let left = if side == 0 { [x, z] } else { [x + width - 1, z] };
            let front = Wall { left, out, width };
            for i in x..x + width {
                fronts[i as usize][side] = z;
            }
            if side == 1 && n == 3 {
                shrine_x = x + width / 2;
                shrine(&mut site, &CYPRESS, &front, GROUND);
                tree(&mut site, [x + 1, GROUND, z + 9], 8, "autumnal_maple_leaves");
            } else {
                // No two neighbours of one height.
                let mut upper = [0, 2, 2, 3, 3, 4][(c(2) * 5.99) as usize];
                if upper == before {
                    upper = [2, 3, 0, 2, 3][upper as usize];
                }
                before = upper;
                Machiya { row: true, front, deep: 11 + (c(1) * 2.99) as i32 * 2, ground: GROUND, upper, back: i32::from(c(6) < 0.4), timber: timbers[(c(3) * 4.99) as usize], right: c(4) < 0.5, lit: true, more: 0, open: false, sides: Vec::new() }.build(&mut site);
            }
            x += width;
            n += 1;
        }
        for f in fronts.iter_mut().skip(x as usize) {
            f[side] = bend(84).round() as i32 + if side == 0 { -4 } else { wide + 5 };
        }
        for f in fronts.iter_mut().take(16) {
            f[side] = bend(16).round() as i32 + if side == 0 { 0 } else { wide + 1 };
        }
    }
    // Across the end, a larger house in its garden.
    let end = bend(84).round() as i32;
    let across = Wall { left: [98, end - 14], out: Dir::West, width: 34 };
    garden_wall(&mut site, &CEDAR, &across, GROUND, 4);
    gate(&mut site, &CEDAR, &across, 16, GROUND, 3);
    Yashiki { corner: [106, end - 7], bays: [4, 6], ground: GROUND, timber: CEDAR, lit: true, front: Dir::South, more: 0 }.build(&mut site);
    well(&mut site, &CYPRESS, [92, GROUND, end]);
    pine(&mut site, [94, GROUND, end + 10], 9);
    tree(&mut site, [101, GROUND, end - 6], 8, "pink_cherry_blossoms");
    tree(&mut site, [101, GROUND, end + 16], 8, "pink_cherry_blossoms");
    for lot in [[2, 2, 124, 13], [2, 62, 124, 74], [2, 14, 12, 60], [86, 14, 96, 20], [86, 50, 96, 60]] {
        grove(&mut site, flat, lot);
    }
    ground(&mut site, [0, 0, 128, 80], flat, &|site, x, z| {
        let [north, south] = fronts[x as usize];
        if x > 97 || z <= north || z >= south {
            return moss(site, x, z);
        }
        // Flags in the middle, worn and ragged at their edges, gravel along
        // the fronts.
        let edge = (z - north).min(south - z) as f64 + (site.patch([x, 1, z], 2.5, 382) - 0.5) * 2.4;
        let (c, m) = (site.chance([x, 0, z], 380), site.patch([x, 0, z], 4.0, 381));
        if edge < 2.0 {
            if c < 0.2 { "small_gray_flagstones" } else { "minecraft:gravel" }
        } else if m > 0.62 {
            "mossy_gray_flagstones"
        } else if c < 0.35 {
            "small_gray_flagstones"
        } else {
            "dirty_gray_flagstones"
        }
    });
    site.blocks.retain(|p, _| p.iter().all(|&v| v >= 0));
    let mid = |x: i32| bend(x) + 0.5 + wide as f64 / 2.0 + 0.5;
    Scene {
        blocks: site.blocks,
        views: vec![
            ("machi".into(), [27.5, 8.6, mid(27) + 1.0], [46.0, 10.4, mid(46) - 1.5], 66.0),
            ("machi-shrine".into(), [shrine_x as f64 - 5.5, 8.3, mid(shrine_x) - 1.5], [shrine_x as f64 + 1.5, 9.0, mid(shrine_x) + 6.0], 72.0),
            ("machi-back".into(), [80.0, 8.0, mid(80) + 1.5], [58.0, 10.0, mid(58) - 1.0], 62.0),
            ("machi-above".into(), [30.0, 27.0, mid(30) + 12.0], [58.0, 8.0, mid(58) - 2.0], 60.0),
        ],
    }
}
