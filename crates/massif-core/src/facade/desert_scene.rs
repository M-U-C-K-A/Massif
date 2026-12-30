//! A desert town to look at the houses in: lanes that wind between closed
//! blocks up the foot of a hill, arches and rooms thrown over them, cloths
//! from wall to wall, a market with its well, a caravanserai, a palm grove
//! below, rock behind.

use super::desert::{BEAM, BOARD, BROWN, CLOTHS, DARK, Dar, OCHRE, RED, arch, beam, dome, palm, post, shade, sheet, side, slab, strip, thing, walled};
use super::street::top;
use super::{Dir, Scene, Site, Wall};

/// The scene's size, and where the town stands in it.
const SIZE: i32 = 256;
const WEST: i32 = 66;
const EAST: i32 = 190;
/// The lanes that run along the hill, from the highest.
const LANES: [i32; 5] = [72, 98, 124, 152, 176];
/// How high each runs, in blocks: the market lies between two of one height.
const LEVELS: [f64; 5] = [17.0, 10.5, 4.0, 4.0, 0.0];
const GROUND: i32 = 12;
/// The walled gardens below the town, and the channel that runs past them.
const GARDENS: [[i32; 4]; 3] = [[84, 188, 112, 206], [118, 189, 140, 203], [150, 187, 181, 205]];
const WATER: i32 = 185;
const CHANNEL: [i32; 2] = [76, 190];

/// The market, both ends in, and the caravanserai's lot beside it.
const MARKET: [i32; 2] = [112, 137];
const KHAN: [i32; 2] = [138, 168];

pub struct Town {
    level: Site,
    /// The houses' lots.
    lots: Vec<[i32; 4]>,
    /// The alleys that climb between them: a column in their middle, the
    /// row of houses they cut.
    alleys: Vec<(i32, usize)>,
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the middle of lane `k` runs at `x`.
fn lane(level: &Site, k: usize, x: i32) -> f64 {
    let t = level.chance([k as i32, 0, 0], 600) * 6.3;
    LANES[k] as f64 + 3.4 * (x as f64 / 8.5 + t).sin() + 2.2 * (x as f64 / 5.1 + 2.0 * t).sin()
}

/// The height of the ground in eighths over [`GROUND`], houses or not: the
/// town's foot, the hill, the rock behind it, dunes round it.
fn lie(level: &Site, x: i32, z: i32) -> i32 {
    // Each lane keeps its height; the hill climbs between them.
    let at = |k: usize| lane(level, k, x);
    let zf = z as f64;
    let mut h = if zf <= at(0) { LEVELS[0] + (at(0) - zf - 4.0).max(0.0) * 0.12 } else if zf >= at(4) { LEVELS[4] } else {
        let k = (0..4).find(|&k| zf < at(k + 1)).unwrap();
        LEVELS[k] + (LEVELS[k + 1] - LEVELS[k]) * ((zf - at(k) - 3.5) / (at(k + 1) - at(k) - 7.0)).clamp(0.0, 1.0)
    };
    // And falls a little along its way, half a block at a time.
    h += (level.patch([x, 0, 0], 30.0, 601) * 6.0).round() / 2.0 - 1.5;
    let far = ((WEST - 6 - x).max(x - EAST - 6).max(0) as f64).hypot((LANES[0] - 8 - z).max(z - 184).max(0) as f64);
    // Out of town: dunes, then rock.
    let dune = level.patch([x, 0, z], 26.0, 601) * 5.0 + level.patch([x, 0, z], 9.0, 602) * 1.6 - 3.0;
    h += dune * smooth(far / 14.0);
    let behind = smooth((56 - z) as f64 / 44.0).max(smooth((34 - x) as f64 / 40.0) * 0.42).max(smooth((x - 214) as f64 / 42.0) * 0.8).max(smooth((z - 224) as f64 / 32.0) * 0.3);
    let crag = level.patch([x, 0, z], 27.0, 603) * 0.66 + level.patch([x, 0, z], 11.0, 604) * 0.34;
    let rock = behind * (10.0 + 46.0 * crag);
    // Its beds stand out: a cliff, then a slope of what fell from it.
    let bed = 7.0;
    let t = (rock / bed).fract();
    h += ((rock / bed).floor() + if t < 0.62 { t * 0.45 } else { 0.28 + (t - 0.62) * 1.9 }) * bed;
    let h8 = (h * 8.0).round() as i32;
    // (Rock breaks in whole blocks and halves.)
    if behind > 0.08 { h8.div_euclid(4) * 4 } else { h8 }
}

fn market(x: i32, z: i32) -> bool {
    (MARKET[0]..=MARKET[1]).contains(&x) && (LANES[2]..=LANES[3]).contains(&z)
}

impl Town {
    fn new(seed: u64) -> Town {
        Town { level: Site { seed, ..Site::default() }, lots: Vec::new(), alleys: Vec::new() }
    }

    /// Whether a column is of the town's lanes (or its houses).
    fn within(&self, x: i32, z: i32) -> bool {
        (WEST - 3..=EAST + 3).contains(&x) && z as f64 > lane(&self.level, 0, x) - 4.0 && (z as f64) < lane(&self.level, 4, x) + 4.0
    }

    fn built(&self, x: i32, z: i32) -> bool {
        self.lots.iter().any(|r| (r[0]..=r[2]).contains(&x) && (r[1]..=r[3]).contains(&z))
    }

    /// Whether a column of a lane lies at the foot of a wall.
    fn near(&self, x: i32, z: i32) -> bool {
        Dir::ALL.iter().any(|d| self.built(x + d.step()[0], z + d.step()[1]))
    }

    /// The ground in eighths: where a lane climbs, in broad worn steps.
    fn ground(&self, x: i32, z: i32) -> i32 {
        let h = lie(&self.level, x, z);
        if self.within(x, z) { (h + 2).div_euclid(4) * 4 } else { h }
    }

    /// The middle of the way along lane `k` at `x`, between what stands.
    fn way(&self, k: usize, x: i32) -> i32 {
        let z = lane(&self.level, k, x).round() as i32;
        let Some(z) = (0..9).flat_map(|d| [z + d, z - d]).find(|&z| !self.built(x, z)) else { return z };
        let end = |s: i32| (0..9).find(|d| self.built(x, z + s * d)).map_or(3, |d| d - 1);
        z + (end(1) - end(-1)).div_euclid(2)
    }
}

/// What the ground is made of.
fn soil(town: &Town, x: i32, z: i32) -> (&'static str, &'static str) {
    let l = &town.level;
    let (a, b, c) = (l.patch([x, 0, z], 5.0, 610), l.patch([x, 0, z], 2.2, 611), l.chance([x, 0, z], 612));
    if town.within(x, z) {
        // Trodden earth, sand blown against the walls, stone where it is
        // steep.
        let edge = Dir::ALL.iter().any(|d| town.ground(x + d.step()[0], z + d.step()[1]) < town.ground(x, z));
        return if edge && c < 0.86 {
            ("tan_sandstone_cobble", "fine_yellow_dirt")
        } else if town.near(x, z) {
            // Stones laid before the walls, worn into the ground.
            if c < 0.45 { ("irregular_sandstone_tiles", "fine_yellow_dirt") } else if b > 0.5 { ("dusty_yellow_dirt", "fine_yellow_dirt") } else { ("fine_yellow_dirt", "fine_yellow_dirt") }
        } else if a + b * 0.3 > 0.52 {
            // Where most feet pass, the earth is dark and hard.
            ("light_cracked_dirt", "fine_yellow_dirt")
        } else if a < 0.36 {
            ("dusty_yellow_dirt", "fine_yellow_dirt")
        } else {
            ("fine_yellow_dirt", "fine_yellow_dirt")
        };
    }
    let slope = Dir::ALL.iter().map(|d| (lie(l, x, z) - lie(l, x + d.step()[0], z + d.step()[1])).abs()).max().unwrap();
    if slope > 7 {
        let bed = (lie(l, x, z) / 16 + (l.patch([x, 0, z], 40.0, 613) * 6.0) as i32).rem_euclid(7);
        let s = ["faded_red_sandstone", "brown_sandstone", "faded_red_sandstone", "faded_tan_sandstone", "brown_sandstone", "faded_dark_red_sandstone", "faded_red_sandstone"][bed as usize];
        (s, s)
    } else if z > 170 && z < 226 && slope < 6 && l.patch([x, 0, z], 9.0, 614) > 0.55 {
        // The dry bed: silt that cracked, gravel at its edges.
        if b > 0.6 { ("dusty_yellow_dirt", "tan_sand") } else { ("light_cracked_dirt", "tan_sand") }
    } else if slope > 5 && b > 0.5 {
        ("fine_yellow_dirt", "fine_yellow_dirt")
    } else {
        ("tan_sand", "tan_sand")
    }
}

fn lay_ground(site: &mut Site, town: &Town) {
    for x in 0..SIZE {
        for z in 0..SIZE {
            if town.built(x, z) {
                continue;
            }
            let h = town.ground(x, z);
            let (y, part) = (GROUND + h.div_euclid(8) + i32::from(h.rem_euclid(8) > 0), h.rem_euclid(8));
            let low = Dir::ALL.iter().map(|d| town.ground(x + d.step()[0], z + d.step()[1])).min().unwrap().min(h);
            let (s, under) = soil(town, x, z);
            for u in (GROUND + low.div_euclid(8) - 2).max(0)..y {
                let p = [x, u, z];
                if u == y - 1 && part > 0 {
                    // (Rock ends in whole blocks and halves.)
                    site.fill(p, if s.contains("stone") && !s.contains("brick") { format!("{s}_slab[layers={part},type=bottom,waterlogged=false]") } else { slab(s, part, "bottom") });
                } else {
                    site.fill(p, if u == y - 1 { s } else { under });
                }
            }
        }
    }
}

/// The lots of the town, their fronts, and what their owners have.
fn lots(town: &mut Town, seed: u64) -> Vec<Dar> {
    let l = Site { seed, ..Site::default() };
    let mut out: Vec<Dar> = Vec::new();
    let level = &Site { seed, ..Site::default() };
    let mut below: Vec<i32> = (0..SIZE).map(|x| lane(level, 0, x).round() as i32 - 2).collect();
    for row in 0..4usize {
        let above = std::mem::replace(&mut below, (0..SIZE).map(|x| lane(level, row + 1, x).round() as i32 - 3).collect());
        // Alleys down the hill, never in line with those of the next row.
        let mut x = WEST + (l.chance([row as i32, 0, 0], 620) * 7.0) as i32;
        let end = EAST - (l.chance([row as i32, 1, 0], 620) * 9.0) as i32;
        let mut alley = x + 24 + (l.chance([row as i32, 2, 0], 620) * 16.0) as i32;
        while x < end - 8 {
            if row == 2 && x + 9 > MARKET[0] && x <= KHAN[1] {
                x = KHAN[1] + 4;
                alley = x + 30;
                continue;
            }
            let at = x;
            let c = |k: u64| l.chance([at, row as i32, 7], k);
            let rich = c(621) < 0.24;
            let mut w = if rich { 17 + (c(622) * 5.0) as i32 } else { 10 + (c(622) * 6.0) as i32 };
            let stop = if row == 2 && x < MARKET[0] { MARKET[0] - 1 } else { end };
            if stop - (x + w) < 9 {
                w = (stop - x).min(23);
            }
            let (a, b) = (x, x + w - 1);
            // Fronts keep three clear blocks from those across the lane, no
            // more: the lane is what the houses leave.
            let north = (a - 1..=b + 1).map(|x| above[x as usize]).max().unwrap() + 4 + i32::from(c(632) < 0.25);
            let south = ((a..=b).map(|x| lane(level, row + 1, x)).sum::<f64>() / w as f64).round() as i32 - 2;
            for x in a..=b {
                below[x as usize] = south;
            }
            let wealth = |k: u64| if c(k) < 0.42 { 0 } else { 1 };
            let mut put = |lot: [i32; 4], front: Dir, wealth: i32, k: u64| {
                if lot[3] - lot[1] < 7 || lot[2] - lot[0] < 7 {
                    return;
                }
                town.lots.push(lot);
                let w = side(lot, front);
                let p = w.at(w.width / 2, 0, 1);
                let h = town.ground(p[0], p[2]);
                let ground = GROUND + (h + 4).div_euclid(8);
                let mut d = Dar::plan(seed, lot, ground, front, wealth, wealth == 2 && c(k) < 0.7, true);
                // (The door's own place decides its floor.)
                let p = w.at(d.door, 0, 1);
                let h = town.ground(p[0], p[2]);
                let g = GROUND + (h + 4).div_euclid(8);
                if g != ground {
                    d.ground = g;
                }
                out.push(d);
            };
            if rich && south - north < 27 {
                put([a, north, b, south], if c(623) < 0.6 { Dir::South } else { Dir::North }, 2, 624);
            } else {
                let mid = (north + south) / 2 + (c(625) * 5.0) as i32 - 2;
                put([a, north, b, mid], Dir::North, wealth(626), 627);
                put([a, mid + 1, b, south], Dir::South, wealth(628), 629);
            }
            x += w;
            if x > alley {
                let wide = 3 + i32::from(c(630) < 0.25);
                town.alleys.push((x + wide / 2, row));
                x += wide;
                alley = x + 26 + (c(631) * 18.0) as i32;
            }
        }
    }
    out
}

/// The first air over a column out of the houses, and how much of the block
/// under it the ground fills, in eighths.
pub(super) type Street<'a> = &'a dyn Fn(i32, i32) -> (i32, i32);

/// What is thrown over a lane from wall to wall: from a column of it, the
/// width between its walls and where they are.
pub(super) fn between(site: &Site, x: i32, z: i32, across: Dir, y: i32, high: i32) -> Option<(i32, i32)> {
    let s = across.step();
    let hit = |sign: i32| (0..7).find(|k| (0..high).all(|u| site.blocks.get(&[x + sign * k * s[0], y + u, z + sign * k * s[1]]).is_some_and(|b| !b.contains('[')))).map(|k| k * sign);
    match (hit(-1), hit(1)) {
        (Some(a), Some(b)) if a < 0 && b > 0 && (3..=7).contains(&(b - a)) => Some((a + 1, b - 1)),
        _ => None,
    }
}

/// Whether nothing of a house stands out over a lane between its walls `a`
/// and `b`, from `y` up.
fn bare(site: &Site, x: i32, z: i32, across: Dir, (a, b): (i32, i32), y: i32, high: i32) -> bool {
    let s = across.step();
    (a..=b).all(|k| (0..high).all(|u| !site.blocks.contains_key(&[x + k * s[0], y + u, z + k * s[1]])))
}

/// An arch over a lane that holds its two walls apart, `thick` along it.
pub(super) fn buttress(site: &mut Site, street: Street, [x, z]: [i32; 2], along: Dir, thick: i32, of: &str) -> bool {
    let across = along.right();
    let y = street(x, z).0;
    let mut ways = Vec::new();
    for t in 0..thick {
        let (cx, cz) = (x + t * along.step()[0], z + t * along.step()[1]);
        let Some((a, b)) = between(site, cx, cz, across, y + 3, 2).filter(|&w| bare(site, cx, cz, across, w, y, 8)) else { return false };
        ways.push((cx, cz, a, b));
    }
    for (cx, cz, a, b) in ways {
        let s = across.step();
        let n = b - a + 1;
        // (Seen from along the lane.)
        let open = n.min(3);
        let from = a + (n - open) / 2;
        let w = Wall { left: [cx + from * across.step()[0], cz + from * across.step()[1]], out: across.right(), width: open };
        for k in a..=b {
            let p = |u: i32| [cx + k * s[0], y + u, cz + k * s[1]];
            for u in 0..7 {
                let gap = (from..from + open).contains(&k);
                if !gap || u >= 4 {
                    site.fill(p(u), of);
                }
            }
            site.fill(p(7), slab(of, 2, "bottom"));
        }
        arch(site, of, &w, 0, y + 3, open, 0);
    }
    true
}

/// A room over the lane, on beams, an arch at each end of the way under it.
pub(super) fn sabat(site: &mut Site, street: Street, [x, z]: [i32; 2], along: Dir, long: i32) -> bool {
    let of = BROWN;
    let across = along.right();
    let y = street(x, z).0;
    let at = |t: i32| [x + t * along.step()[0], z + t * along.step()[1]];
    let mut ways = Vec::new();
    for t in 0..long {
        let [cx, cz] = at(t);
        let Some(w) = between(site, cx, cz, across, y + 2, 5).filter(|&w| bare(site, cx, cz, across, w, y + 1, 11)) else { return false };
        ways.push(w);
    }
    if !buttress(site, street, at(0), along, 1, of.arch) {
        return false;
    }
    buttress(site, street, at(long - 1), along, 1, of.arch);
    for t in 0..long {
        let ([cx, cz], (a, b)) = (at(t), ways[t as usize]);
        let end = t == 0 || t == long - 1;
        for k in a..=b {
            let p = |u: i32| [cx + k * across.step()[0], y + u, cz + k * across.step()[1]];
            if !end {
                site.put(p(5), "minecraft:jungle_planks");
                site.put(p(4), if t % 2 == 1 { beam(DARK, across) } else { String::new() });
            }
            for u in 6..10 {
                site.put(p(u), if end { of.wall } else { "" });
            }
            site.put(p(10), of.roof);
            if end {
                site.put(p(11), slab(of.wall, 4, "bottom"));
            }
        }
        if end {
            let m = (a + b) / 2;
            let out = if t == 0 { along.back() } else { along };
            for u in 7..9 {
                site.put([cx + m * across.step()[0], y + u, cz + m * across.step()[1]], format!("oak_wood_trellis[facing={}]", out.name()));
            }
        }
        if t == long / 2 {
            site.put([cx, y + 4, cz], "hanging_oil_lamp[facing=down,light=3,offset_toggle=false,waterlogged=false]");
        }
    }
    true
}

/// A cloth from wall to wall, hung on a beam at each end, `long` along the
/// lane: strips sewn together, that sag between the beams.
pub(super) fn awning(site: &mut Site, street: Street, at: [i32; 2], along: Dir, long: i32, rise: f64, cloth: &'static str) -> bool {
    awning_between(site, street, at, along, long, rise, cloth, &|_| false)
}

/// [`awning`], where nothing is `kept`: the face of a wall that does not give
/// way would leave its beams short of the mud.
#[allow(clippy::too_many_arguments)]
pub(super) fn awning_between(site: &mut Site, street: Street, [x, z]: [i32; 2], along: Dir, long: i32, rise: f64, cloth: &'static str, kept: &dyn Fn([i32; 3]) -> bool) -> bool {
    let across = along.right();
    let high = (0..long).map(|t| street(x + t * along.step()[0], z + t * along.step()[1]).0).max().unwrap();
    let y = high + 3 + (site.chance([x, 0, z], 640) * rise) as i32;
    // As long as it goes from mud to mud, through the thick of the walls'
    // feet and past nothing else.
    let mut ways = Vec::new();
    for t in 0..long {
        let (cx, cz) = (x + t * along.step()[0], z + t * along.step()[1]);
        let Some((a, b)) = between(site, cx, cz, across, y - 1, 2) else { break };
        let free = |k: i32, u: i32| !kept([cx + k * across.step()[0], y + u, cz + k * across.step()[1]]) && site.blocks.get(&[cx + k * across.step()[0], y + u, cz + k * across.step()[1]]).is_none_or(|s| s.contains("_vertical_slab") && !["rug", "carpet", "canvas"].iter().any(|k| s.contains(k)));
        if !(a..=b).all(|k| free(k, 0) && free(k, -1)) {
            break;
        }
        ways.push((cx, cz, a, b));
    }
    if ways.len() < 2 {
        return false;
    }
    for (t, &(cx, cz, a, b)) in ways.iter().enumerate() {
        let end = t == 0 || t == ways.len() - 1;
        for k in a..=b {
            let p = [cx + k * across.step()[0], y, cz + k * across.step()[1]];
            let of = strip(cloth, k - a);
            if end {
                site.put([p[0], p[1] - 1, p[2]], beam(DARK, across));
                site.put(p, slab(of, 1, "bottom"));
            } else {
                site.put([p[0], p[1] - 1, p[2]], slab(of, 1, "top"));
            }
        }
    }
    true
}

/// A stall: four poles, a cloth that falls to the front, a counter of what
/// is sold.
pub(super) fn stall(site: &mut Site, w: &Wall, y: i32, cloth: &'static str) {
    let wood = if cloth == "white_canvas" { BEAM } else { DARK };
    for i in [0, w.width - 1] {
        for d in [0, -2] {
            for u in 0..3 {
                site.put(w.at(i, y + u, d), post(wood, 2));
            }
        }
        site.put(w.at(i, y + 2, -1), beam(wood, w.out));
    }
    // The cloth is drawn over a beam at the front and one behind and
    // hangs over the front.
    for i in 0..w.width {
        for d in -3..=1 {
            let p = w.at(i, y - 1, d);
            site.put(p, "irregular_sandstone_tiles");
            site.fill([p[0], p[1] - 1, p[2]], "small_brown_sandstone_brick");
        }
        let of = strip(cloth, i);
        for d in [0, -2] {
            if i > 0 && i < w.width - 1 {
                site.put(w.at(i, y + 2, d), beam(wood, w.along()));
            }
            site.put(w.at(i, y + 3, d), slab(of, 1, "bottom"));
        }
        site.put(w.at(i, y + 3, -1), slab(of, 1, "bottom"));
        site.put(w.at(i, y + 3, 1), slab(of, 1, "bottom"));
        site.put(w.at(i, y + 2, 1), format!("{of}_quarter_slab[facing={},layer=1,type=top,waterlogged=false]", w.out.name()));
    }
    let goods = ["crate_of_apples", "crate_of_grapes", "woven_basket", "crate_of_cabbages", "clay_jug", "crate_of_beetroot", "small_old_wicker_basket_with_apples", "terracotta_urn"];
    let heaps = ["full_sack_of_cocoa", "full_sack_of_flour", "terracotta_urn", "large_amphora", "full_barrel_of_apples", "large_clay_pot"];
    for i in 1..w.width - 1 {
        let c = site.chance(w.at(i, y, 0), 641);
        site.put(w.at(i, y, 0), format!("{BOARD}s"));
        site.put(w.at(i, y + 1, 0), if i == w.width / 2 { "minecraft:lantern[hanging=false]".to_owned() } else { thing(goods[(c * 8.0) as usize % 8], w.out) });
        if c > 0.3 {
            site.put(w.at(i, y, -2), thing(heaps[(c * 61.0) as usize % 6], w.out));
        }
        if c < 0.5 {
            site.fill(w.at(i, y, 1), thing(heaps[(c * 37.0) as usize % 6], w.out));
        }
    }
}

pub(super) fn well(site: &mut Site, [x, y, z]: [i32; 3]) {
    let brick = "tan_sandstone_cobble";
    for dx in -2..=2i32 {
        for dz in -2..=2i32 {
            let a = dx.abs().max(dz.abs());
            let q = [x + dx, y, z + dz];
            if a == 2 {
                site.put(q, slab(brick, if dx.abs() == dz.abs() { 2 } else { 3 }, "bottom"));
                site.put([q[0], y - 1, q[2]], brick);
            } else {
                site.put(q, if a == 1 { brick } else { "" });
                site.put([q[0], y - 1, q[2]], if a == 0 { "minecraft:water[level=0]" } else { brick });
                site.put([q[0], y - 2, q[2]], brick);
            }
        }
    }
    for dx in [-1, 1] {
        for u in 1..4 {
            site.put([x + dx, y + u, z], post(DARK, 1));
        }
    }
    for dx in -1..=1 {
        site.put([x + dx, y + 4, z], format!("{DARK}_horizontal[activated=1,facing=east,type=bottom]"));
    }
    for u in 1..4 {
        site.put([x, y + u, z], "hanging_rope[toggle=1,waterlogged=false]");
    }
    site.put([x + 1, y + 1, z + 1], thing("clay_jug", Dir::South));
}

/// The caravanserai: a thick wall round a court of arches, a tall gate that
/// stands out of it, a turret at each corner, a hall under a dome at its
/// back.
pub(super) fn khan(site: &mut Site, lot: [i32; 4], g: i32, front: Dir) {
    let (wall, brick, tile) = ("off_white_stucco", "small_brown_sandstone_brick", "gold_blue_arabian_mosaic");
    let [x0, z0, x1, z1] = lot;
    let high = 8;
    let level = Site { seed: site.seed, ..Site::default() };
    let mud = |p: [i32; 3]| if p[1] < g + 3 && level.patch(p, 3.0, 650) > 0.68 + 0.05 * (p[1] - g) as f64 { brick } else if level.patch(p, 4.5, 651) > 0.66 { "stained_white_stucco" } else { wall };
    for x in x0..=x1 {
        for z in z0..=z1 {
            let e = (x - x0).min(x1 - x).min(z - z0).min(z1 - z);
            for y in g - 9..g + high {
                let p = [x, y, z];
                let s = if y < g - 1 {
                    "fine_yellow_dirt"
                } else if y == g - 1 {
                    "irregular_sandstone_tiles"
                } else if e < 2 {
                    mud(p)
                } else if e <= 5 && y == g + high - 1 {
                    "dusty_yellow_dirt"
                } else {
                    ""
                };
                site.put(p, s);
            }
            if e == 0 {
                site.put([x, g + high, z], mud([x, g + high, z]));
                site.put([x, g + high + 1, z], if (x + z) % 3 == 0 { wall.to_owned() } else { slab(wall, 2, "bottom") });
            }
        }
    }
    // The court's arches, three wide, all round it.
    let inner = [x0 + 6, z0 + 6, x1 - 6, z1 - 6];
    for d in Dir::ALL {
        // (Seen from the court: the far side of each wing.)
        let w = side(inner, d);
        let w = Wall { left: { let p = w.at(w.width - 1, 0, 1); [p[0], p[2]] }, out: d.back(), width: w.width };
        let n = (w.width + 1) / 4;
        let used = 4 * n - 1;
        let from = (w.width - used) / 2;
        for i in -1..=w.width {
            for y in g..=g + high {
                let bay = i - from;
                let gap = bay >= 0 && bay < used && bay % 4 != 3 && y < g + 4;
                site.put(w.at(i, y, 0), if gap { String::new() } else if y == g + high { slab(wall, 4, "bottom") } else { wall.into() });
            }
        }
        for k in 0..n {
            arch(site, wall, &w, from + 4 * k, g + 4, 3, 0);
            if site.blocks.contains_key(&w.at(from + 4 * k + 1, g + 7, -2)) {
                site.put(w.at(from + 4 * k + 1, g + 6, -2), "hanging_oil_lamp[facing=down,light=3,offset_toggle=false,waterlogged=false]");
            }
        }
        for i in 0..w.width {
            site.put(w.at(i, g + 6, 0), tile);
        }
    }
    // Its outer walls: a frieze under the parapet, slits in threes, a string
    // of beam ends.
    for d in Dir::ALL {
        let w = side(lot, d);
        for i in 0..w.width {
            site.put(w.at(i, g + high - 1, 0), tile);
            if i % 7 == 4 && (4..w.width - 4).contains(&i) {
                for a in -1..=1 {
                    for u in 3..5 + i32::from(a == 0) {
                        site.put(w.at(i + a, g + u, 0), format!("{wall}_arrowslit[facing={},waterlogged=false]", d.name()));
                    }
                }
            }
        }
    }
    // Turrets, thicker at their foot, a small dome on each.
    for (cx, cz) in [(x0 + 1, z0 + 1), (x1 - 1, z0 + 1), (x0 + 1, z1 - 1), (x1 - 1, z1 - 1)] {
        for dx in -3..=3i32 {
            for dz in -3..=3i32 {
                let r = ((dx * dx + dz * dz) as f64).sqrt();
                for y in g - 5..g + high + 4 {
                    if r < if y < g + 3 { 3.3 } else { 2.9 } {
                        site.put([cx + dx, y, cz + dz], if y == g + high + 3 { tile } else { mud([cx + dx, y, cz + dz]) });
                    }
                }
            }
        }
        for d in Dir::ALL {
            let s = d.step();
            for u in [high + 1, high + 2] {
                site.put([cx + 2 * s[0], g + u, cz + 2 * s[1]], format!("{wall}_arrowslit[facing={},waterlogged=false]", d.name()));
            }
        }
        dome(site, [cx, g + high + 4, cz], 2.6, wall);
    }
    // The gate: a frame nine wide that stands two out of the wall, a deep
    // pointed vault in it, tiles over its door.
    let w = side(lot, front);
    let m = w.width / 2;
    for a in -5..=5i32 {
        for d in -5..=2 {
            for y in g - 5..g + 13 {
                let p = w.at(m + a, y, d);
                let open = a.abs() <= if d == 2 { 2 } else { 1 } && y >= g && y - g < if d == 2 { 9 } else { 7 };
                let s = if open {
                    if d > -3 { "" } else if d == -3 && (a.abs() > 1 || y > g + 3) { if y > g + 3 { tile } else { brick } } else { "" }
                } else if d == 2 && a.abs() == 3 && y >= g && y < g + 11 || d == 2 && y == g + 10 && a.abs() < 4 {
                    tile
                } else if y == g + 11 && (a.abs() == 5 || d == 2) {
                    // (A dark string course round the top.)
                    "carved_palm_wood"
                } else {
                    mud(p)
                };
                if d >= -3 || y < g + 6 {
                    site.put(p, s);
                }
            }
        }
        let cap = w.at(m + a, g + 13, 2);
        site.put(cap, if a % 2 == 0 { wall.to_owned() } else { slab(wall, 4, "bottom") });
    }
    // The vault under a round arch, set back in its frame.
    for d in -2..=1 {
        arch(site, wall, &w, m - 1, g + 6, 3, d);
    }
    let door = w.moved(-3);
    for a in -1..=1 {
        for y in g..g + 4 {
            for d in -4..=0 {
                site.put(door.at(m - 3 + a + 3 - 3, y, d), "");
            }
        }
    }
    for a in [-4, 4] {
        site.put(w.at(m + a, g + 3, 3), format!("copper_candle_lantern[facing={},light=3,toggle=2,waterlogged=false]", w.out.name()));
    }
    // A hall behind, its dome on a drum.
    let back = side(lot, front.back());
    let c = back.at(back.width / 2, 0, -5);
    let r = 5.4;
    for dx in -6..=6i32 {
        for dz in -6..=6i32 {
            let far = ((dx * dx + dz * dz) as f64).sqrt();
            let p = [c[0] + dx, 0, c[2] + dz];
            if far < 6.2 {
                for y in g + high - 1..g + high + 4 {
                    let ring = far >= 4.9;
                    let s = if ring { if y == g + high + 2 && (dx + dz) % 2 == 0 { "tan_stucco_small_window[down=false,up=false,waterlogged=false]" } else if y == g + high + 3 { tile } else { wall } } else { "" };
                    site.put([p[0], y, p[2]], s);
                }
            }
        }
    }
    dome(site, [c[0], g + high + 4, c[2]], r, "tan_stucco");
    // (The hall is higher than the wings: no lamp hangs where it took their
    // ceiling.)
    let bare: Vec<[i32; 3]> = site.blocks.iter().filter(|(p, s)| s.contains("hanging_oil_lamp") && !site.blocks.contains_key(&[p[0], p[1] + 1, p[2]])).map(|(p, _)| *p).collect();
    for p in bare {
        site.put(p, "");
    }
    // A fountain in the middle of its court.
    let (mx, mz) = ((x0 + x1) / 2, (z0 + z1) / 2);
    for dx in -2..=2i32 {
        for dz in -2..=2i32 {
            let a = dx.abs().max(dz.abs());
            site.put([mx + dx, g - 1, mz + dz], if a == 2 { tile } else { "minecraft:water[level=0]" });
            site.put([mx + dx, g - 2, mz + dz], tile);
            if a == 2 {
                site.put([mx + dx, g, mz + dz], slab(brick, 4, "bottom"));
            }
        }
    }
}

/// Palms and dry growth outside the walls, low walls round their gardens.
fn grove(site: &mut Site, town: &Town) {
    let l = Site { seed: site.seed, ..Site::default() };
    let first = |x: i32, z: i32| top(&|x, z| town.ground(x, z) + 8 * GROUND - 64, x, z);
    for x in 6..SIZE - 6 {
        for z in 60..SIZE - 6 {
            if town.within(x, z) {
                continue;
            }
            let (y, part) = first(x, z);
            // The grove follows the dry bed below the town.
            let bed = ((z - 199) as f64 - 6.0 * (x as f64 / 23.0).sin()).abs();
            let green = (1.0 - bed / 13.0).max(0.0) * smooth((l.patch([x, 0, z], 17.0, 660) - 0.25) * 2.4);
            let c = l.chance([x, 0, z], 661);
            let alone = (-3..=3).all(|a| (-3..=3).all(|b| (a, b) == (0, 0) || l.chance([x + a, 0, z + b], 661) > c || (a * a + b * b) as f64 > 7.0 + 14.0 * l.chance([x, 1, z], 661)));
            // Beds of barley and of greens between the walls, a dry path
            // round each, and bare ground where the gardener sits.
            let bed = GARDENS.iter().any(|r| x > r[0] + 1 && x < r[2] - 1 && z > r[1] + 2 && z < r[3] - 1 && (x - r[0]) % 7 > 1 && (z - r[1]) % 6 > 0 && !((if r[0] == GARDENS[0][0] { r[0] + 17..r[0] + 25 } else { r[0] + 9..r[0] + 17 }).contains(&x) && z < r[1] + 9));
            // (No palm where its stem or crown would stand in a shade.)
            let shaded = GARDENS.iter().any(|r| (r[0] + 6..r[0] + 28).contains(&x) && (r[1] - 2..r[1] + 12).contains(&z));
            let kind = l.chance([x / 7, 0, z / 6], 668);
            // Along the water, a strip that is always green.
            let wet = (WATER - 2..=WATER + 2).contains(&z) && (CHANNEL[0]..=CHANNEL[1]).contains(&x);
            if (WATER - 1..=WATER + 1).contains(&z) && (CHANNEL[0]..=CHANNEL[1]).contains(&x) {
                continue;
            } else if bed && !(c < 0.03 && alone && !shaded) {
                site.put([x, y - 1, z], "minecraft:farmland[moisture=7]");
                site.fill([x, y, z], if kind > 0.55 { "minecraft:wheat[age=7]".to_owned() } else if kind > 0.3 { "minecraft:wheat[age=3]".to_owned() } else { "minecraft:carrots[age=7]".to_owned() });
            } else if c < (0.16 * green).max(if bed { 0.05 } else { 0.0 }) && alone && !shaded {
                palm(site, [x, y - i32::from(part < 8), z], 5 + (l.chance([x, 2, z], 662) * 11.0) as i32);
            } else if wet && l.chance([x, 5, z], 669) < 0.7 {
                site.fill([x, y, z], if l.chance([x, 6, z], 669) < 0.45 { format!("fern[layers={part},waterlogged=false]") } else if l.chance([x, 6, z], 669) < 0.7 { format!("dry_reeds[layers={part},random={},waterlogged=false]", x.rem_euclid(3)) } else { format!("desert_shrub[layers={part},waterlogged=false]") });
            } else {
                // Cactus in clumps, by the walls of the gardens and where the
                // town ends; thorn and dead grass everywhere a little.
                let hedge = GARDENS.iter().any(|r| (x == r[0] - 1 || x == r[2] + 1 || z == r[1] - 1 || z == r[3] + 1) && x >= r[0] - 1 && x <= r[2] + 1 && z >= r[1] - 1 && z <= r[3] + 1);
                let edge = (-5..=5).any(|a| town.within(x + a, z) || town.within(x, z + a));
                let clump = l.patch([x, 0, z], 4.0, 674) > 0.62 && lie(&town.level, x, z) < 200;
                let k = l.chance([x, 3, z], 663);
                if clump && k < if hedge { 0.6 } else if edge { 0.55 } else { 0.16 } {
                    if l.patch([x, 1, z], 3.0, 675) < 0.5 {
                        site.fill([x, y, z], format!("prickly_pear_cacti[age={},layers={part}]", 4 + (k * 97.0) as i32 % 4));
                    } else {
                        for u in 0..1 + (l.chance([x, 8, z], 663) * l.chance([x, 9, z], 663) * 5.5) as i32 {
                            site.fill([x, y + u, z], format!("cactus[age=0,layers={part}]"));
                        }
                    }
                } else if k < 0.004 + 0.07 * green + if edge { 0.05 } else { 0.0 } && lie(&town.level, x, z) < 90 {
                    let of = ["dead_bush", "dead_grass", "desert_shrub", "dead_shrubs", "dead_grass", "desert_shrub"][(l.chance([x, 4, z], 664) * 6.0) as usize % 6];
                    site.fill([x, y, z], format!("{of}[layers={part},waterlogged=false]"));
                }
            }
        }
    }
    // The channel that waters them, between two kerbs of stone, a gate of
    // boards where it steps down.
    let mut before = None;
    for x in CHANNEL[0]..=CHANNEL[1] {
        let y = first(x, WATER).0;
        for z in WATER - 1..=WATER + 1 {
            for u in -1..3 {
                site.put([x, y + u, z], "");
            }
            site.put([x, y - 2, z], "tan_sandstone_cobble");
            site.put([x, y - 1, z], if z == WATER { "minecraft:water[level=0]" } else { "tan_sandstone_cobble" });
        }
        if before.is_some_and(|b| b != y) {
            site.put([x, y - 1, WATER], format!("{BOARD}s"));
        }
        before = Some(y);
    }
    // Where the gardener sits: a shade of dark slats, his jars and baskets.
    for (n, r) in GARDENS.iter().enumerate() {
        let from = if n == 0 { r[0] + 18 } else { r[0] + 10 };
        let at = [from, r[1] + 3, from + 5, r[1] + 7];
        let y = (at[0]..=at[2]).flat_map(|x| (at[1]..=at[3]).map(move |z| (x, z))).map(|(x, z)| first(x, z).0).max().unwrap();
        for x in at[0] - 1..=at[2] + 1 {
            for z in at[1] - 1..=at[3] + 1 {
                for u in 0..5 {
                    site.put([x, y + u, z], "");
                }
                for u in -3..0 {
                    site.put([x, y + u, z], if u == -1 { "irregular_sandstone_tiles" } else { "medium_yellow_dirt" });
                }
            }
        }
        shade(site, at, y, DARK, if n == 1 { Some("orange_canvas") } else { None });
        for (k, what) in ["large_clay_pot", "tall_woven_basket", "large_amphora", "crate_of_apples", "clay_jug"].into_iter().enumerate() {
            site.put([at[0] - 1 + 2 * k as i32 - i32::from(k > 2), y, at[3] + 1], thing(what, Dir::South));
        }
    }
    // Garden walls of mud, broken in places.
    for (r, d) in GARDENS.into_iter().zip(0..) {
        for x in r[0]..=r[2] {
            for z in r[1]..=r[3] {
                let rim = x == r[0] || x == r[2] || z == r[1] || z == r[3];
                let gap = i32::abs(x - r[0] - 8 - 3 * d) < 2 && z == r[1];
                let y = first(x, z).0;
                if !rim || gap {
                    continue;
                }
                // Worn down here and there, never by more than the rain takes.
                let h8 = 9 + (l.patch([x, 0, z], 9.0, 665) * 9.0) as i32;
                for u in -2..h8 / 8 {
                    site.put([x, y + u, z], "medium_yellow_dirt");
                }
                if h8 % 8 > 0 {
                    site.fill([x, y + h8 / 8, z], slab("medium_yellow_dirt", h8 % 8, "bottom"));
                }
            }
        }
    }
}

/// What lies along the lanes: jars and sacks at the foot of the walls, rugs
/// hung out to be sold near the market.
pub(super) fn along_the_walls(site: &mut Site, cols: &[[i32; 2]], centre: [i32; 2], street: Street) {
    let l = Site { seed: site.seed, ..Site::default() };
    for &[x, z] in cols {
        let (y, part) = street(x, z);
        let p = [x, y, z];
        if site.blocks.contains_key(&p) && !site.blocks[&p].contains("_vertical_slab") {
            continue;
        }
        let Some(d) = Dir::ALL.into_iter().find(|d| site.blocks.get(&[x + d.step()[0], y + 1, z + d.step()[1]]).is_some_and(|s| walled(s))) else { continue };
        let busy = 1.0 - (((x - centre[0]) as f64).hypot((z - centre[1]) as f64) / 60.0).min(1.0);
        let c = l.chance(p, 670);
        let door = (-2..=2).any(|a| (-2..=2).any(|b| (0..3).any(|u| site.blocks.get(&[x + a, y + u, z + b]).is_some_and(|s| ["door", "lantern", "arch", "window", "off_white", "stained"].iter().any(|k| s.contains(k))))));
        if c < 0.06 + 0.1 * busy && part == 8 && !door {
            let kinds = ["large_amphora", "egyptian_flower_pot", "large_clay_pot", "tall_woven_basket", "clay_pot", "small_bench", "burlap_sack", "terracotta_urn", "woven_basket", "full_sack_of_flour"];
            site.put(p, thing(kinds[(l.chance(p, 671) * 10.0) as usize % 10], d.back()));
        } else if c > 0.985 - 0.06 * busy && !door {
            // A rug against the wall.
            let rug = ["red_oriental_carpet", "kilim_rug", "berber_rug", "yellow_red_persian_rug", "kazakh_rug", "shirishabad_rug"][(l.chance(p, 672) * 6.0) as usize % 6];
            for u in 1..3 {
                let (q, b) = ([x, y + u, z], [x + d.step()[0], y + u, z + d.step()[1]]);
                if site.blocks.get(&b).is_some_and(|s| walled(s)) && site.blocks.get(&q).is_none_or(|s| s.contains("_vertical_slab")) {
                    site.put(q, sheet(rug, d.back(), 1));
                }
            }
        }
    }
}

/// What hangs on the walls of the steps between two lanes, which stand too
/// close for windows: a rug put out to air, a lantern, a jar at the foot.
fn up_the_steps(site: &mut Site, town: &Town) {
    let l = Site { seed: site.seed, ..Site::default() };
    let first = |x: i32, z: i32| top(&|x, z| town.ground(x, z) + 8 * GROUND - 64, x, z);
    for &(x, row) in &town.alleys {
        let mut turn = usize::from(l.chance([x, row as i32, 0], 690) < 0.5);
        let mut z = LANES[row] + 3;
        while z < LANES[row + 1] - 2 {
            let c = l.chance([x, row as i32, z], 691);
            z += 1;
            let y = first(x, z).0;
            let Some((a, b)) = between(site, x, z, Dir::East, y + 1, 2) else { continue };
            // The side in turn, the wall's face behind it.
            let (at, out) = if turn == 0 { (x + a, Dir::East) } else { (x + b, Dir::West) };
            let (foot, part) = first(at, z);
            let back = |site: &Site, u: i32, dz: i32| site.blocks.get(&[at - out.step()[0], foot + u, z + dz]).is_some_and(|s| walled(s));
            // (The thick of a wall's foot gives way to what hangs there.)
            let open = |site: &Site, u: i32, dz: i32| site.blocks.get(&[at, foot + u, z + dz]).is_none_or(|s| s.contains("_vertical_slab") && ["stucco", "plaster", "clay_mud", "brick"].iter().any(|k| s.contains(k))) && back(site, u, dz);
            let bare = |site: &Site, u: i32, dz: i32| !site.blocks.contains_key(&[at, foot + u, z + dz]) && back(site, u, dz);
            if c < 0.55 && (1..=3).all(|u| (0..2).all(|dz| open(site, u, dz))) {
                let rug = ["red_oriental_carpet", "kilim_rug", "berber_rug", "yellow_red_persian_rug", "kazakh_rug", "shirishabad_rug"][(l.chance([x, 1, z], 692) * 6.0) as usize % 6];
                for (u, dz) in (1..=3).flat_map(|u| (0..2).map(move |dz| (u, dz))) {
                    site.put([at, foot + u, z + dz], sheet(rug, out, 1));
                }
            } else if c < 0.9 && (2..=3).all(|u| open(site, u, 0)) {
                site.put([at, foot + 3, z], format!("copper_candle_lantern[facing={},light=3,toggle=2,waterlogged=false]", out.name()));
            } else if part == 8 && bare(site, 0, 0) && bare(site, 1, 0) {
                site.put([at, foot, z], thing(["large_amphora", "terracotta_urn", "large_clay_pot"][(l.chance([x, 2, z], 693) * 3.0) as usize % 3], out));
            } else {
                turn = 1 - turn;
                continue;
            }
            turn = 1 - turn;
            z += 1 + (l.chance([x, 3, z], 694) * 2.0) as i32;
        }
    }
}

/// The town by its seed.
pub fn desert_town(seed: u64) -> Scene {
    let mut site = Site { seed, ..Site::default() };
    let mut town = Town::new(seed);
    let houses = lots(&mut town, seed);
    let khan_lot = [KHAN[0], LANES[2] + 5, KHAN[1], LANES[3] - 5];
    town.lots.push(khan_lot);
    let town = town;
    let ground = |x: i32, z: i32| town.ground(x, z) + 8 * GROUND - 64;
    let street = |x: i32, z: i32| top(&ground, x, z);
    for h in &houses {
        h.mass(&mut site, &street);
    }
    let square = [(MARKET[0] + MARKET[1]) / 2, (LANES[2] + LANES[3]) / 2];
    let g = street(MARKET[1] - 1, square[1]).0;
    khan(&mut site, khan_lot, g, Dir::West);
    // Over the lanes, before the walls are dressed: what leans on them.
    let l = Site { seed, ..Site::default() };
    let mut n = 0;
    for k in 0..5usize {
        let mut x = WEST + 6 + (l.chance([k as i32, 0, 0], 680) * 10.0) as i32;
        while x < EAST - 6 {
            let z = town.way(k, x);
            let c = l.chance([x, k as i32, 0], 681);
            let done = k > 0 && k < 4 && !market(x, z) && if c < 0.3 { sabat(&mut site, &street, [x, z], Dir::East, 5 + (c * 9.0) as i32) } else if c < 0.7 { buttress(&mut site, &street, [x, z], Dir::East, 1 + i32::from(c < 0.45), [BROWN, RED, OCHRE][n % 3].arch) } else { false };
            n += 1;
            x += if done { 15 } else { 4 } + (l.chance([x, 1, 0], 682) * 8.0) as i32;
        }
    }
    for &(x, row) in &town.alleys {
        for n in 1..5 {
            let z = LANES[row] + 5 * n + (l.chance([x, n, 1], 686) * 3.0) as i32;
            let c = l.chance([x, n, 0], 686);
            if c >= 0.35 {
                let cloth = CLOTHS[(l.chance([x, n, 2], 686) * 5.0) as usize % 5];
                let _ = (0..3).any(|k| awning(&mut site, &street, [x, z + k], Dir::South, 4, 0.0, cloth) || awning(&mut site, &street, [x, z + k], Dir::South, 2, 0.0, cloth));
            }
            if c < 0.35 && !buttress(&mut site, &street, [x, z], Dir::South, 1, BROWN.arch) {
                buttress(&mut site, &street, [x, z + 1], Dir::South, 1, BROWN.arch);
            }
        }
    }
    for h in &houses {
        h.dress(&mut site, &street);
    }
    // Cloths where people linger: nearly closed near the market, a few
    // further off; reed mats among them.
    for k in 1..4usize {
        let mut x = WEST + 4;
        while x < EAST - 4 {
            let z = town.way(k, x);
            let c = l.chance([x, k as i32, 3], 683);
            let near = 1.0 - ((x - MARKET[0]).min(0).abs().max((x - KHAN[1]).max(0)) as f64 / 34.0).min(1.0);
            let mut long = 1;
            if c < 0.3 + 0.65 * near && !market(x, z) {
                long = 3 + (l.chance([x, k as i32, 4], 683) * 3.0) as i32;
                awning(&mut site, &street, [x, z], Dir::East, long, 2.6, CLOTHS[(l.chance([x, k as i32, 5], 683) * 5.0) as usize % 5]);
            }
            x += long + 1 + (l.chance([x, 2, 0], 684) * (2.0 + 5.0 * (1.0 - near))) as i32;
        }
    }
    // The market.
    let level = |x: i32, z: i32| street(x, z).0;
    let at = [square[0] + 5, square[1] - 3];
    let mut round: Vec<i32> = (-2..=2).flat_map(|a| (-2..=2).map(move |b| (a, b))).map(|(a, b)| level(at[0] + a, at[1] + b)).collect();
    round.sort();
    well(&mut site, [at[0], round[12], at[1]]);
    palm(&mut site, [square[0] - 3, level(square[0] - 3, square[1] + 5), square[1] + 5], 12);
    palm(&mut site, [square[0] - 5, level(square[0] - 5, square[1] + 4), square[1] + 4], 9);
    palm(&mut site, [square[0] + 10, level(square[0] + 10, square[1] + 4), square[1] + 4], 11);
    for (n, (x, z, out)) in [(114, 131, Dir::South), (121, 131, Dir::South), (129, 131, Dir::South), (120, 146, Dir::North), (128, 145, Dir::North), (136, 146, Dir::North), (113, 138, Dir::East)].into_iter().enumerate() {
        let w = Wall { left: [x, z], out, width: 5 };
        let y = (0..5).map(|i| { let p = w.at(i, 0, 0); level(p[0], p[2]) }).max().unwrap();
        if (-1..=w.width).all(|i| (-2..=1).all(|d| { let p = w.at(i, 0, d); !town.built(p[0], p[2]) })) {
            stall(&mut site, &w, y, CLOTHS[[1, 2, 0, 4, 3, 1, 2][n % 7]]);
        }
    }
    for n in 0..5 {
        let p = [114 + (l.chance([n, 0, 0], 685) * 20.0) as i32, 130 + (l.chance([n, 1, 0], 685) * 14.0) as i32];
        let y = level(p[0], p[1]);
        for x in 0..3 {
            for z in 0..2 {
                if !town.built(p[0] + x, p[1] + z) && street(p[0] + x, p[1] + z) == (y, 8) {
                    site.fill([p[0] + x, y, p[1] + z], ["red_oriental_carpet_cover", "kilim_rug_cover", "berber_rug_cover", "kazakh_rug_cover", "shirishabad_rug_cover"][n as usize]);
                }
            }
        }
    }
    let cols: Vec<[i32; 2]> = (WEST..=EAST).flat_map(|x| (LANES[0] - 4..=LANES[4] + 4).map(move |z| [x, z])).filter(|&[x, z]| town.within(x, z) && !town.built(x, z)).collect();
    along_the_walls(&mut site, &cols, [124, 138], &street);
    up_the_steps(&mut site, &town);
    lay_ground(&mut site, &town);
    grove(&mut site, &town);
    site.blocks.retain(|p, _| p.iter().all(|&v| v >= 0) && p[0] < SIZE && p[2] < SIZE);
    let y = |x: f64, z: f64| level(x as i32, z as i32) as f64;
    let on = |k: usize, x: i32| town.way(k, x) as f64 + 0.5;
    let mut views = vec![
        ("above".to_owned(), [104.0, y(120.0, 190.0) + 34.0, 206.0], [128.0, 20.0, 116.0], 50.0),
        ("far".to_owned(), [96.0, y(96.0, 226.0) + 7.0, 226.0], [130.0, 26.0, 110.0], 42.0),
        ("market".to_owned(), [115.0, y(115.0, 144.0) + 2.0, 143.5], [134.0, y(115.0, 144.0) + 5.0, 135.0], 66.0),
        ("roofs".to_owned(), [100.0, 40.0, 126.0], [140.0, 24.0, 104.0], 55.0),
    ];
    for k in 1..4usize {
        for x in (WEST + 8..EAST - 20).step_by(12) {
            views.push((format!("lane{k}-{x}"), [x as f64 + 0.5, y(x as f64, on(k, x)) + 1.8, on(k, x)], [x as f64 + 12.0, y(x as f64, on(k, x)) + 4.0, on(k, x + 12)], 70.0));
        }
    }
    for (n, &(x, row)) in town.alleys.iter().enumerate() {
        let (a, b) = (town.way(row + 1, x) as f64, town.way(row, x) as f64);
        views.push((format!("up{n}"), [x as f64 + 0.5, y(x as f64, a) + 1.8, a + 0.5], [x as f64 + 0.5, y(x as f64, b) + 2.0, b], 70.0));
    }
    for (n, h) in houses.iter().filter(|h| h.wealth == 2).enumerate() {
        let ([x0, z0, x1, z1], g) = (h.court.map(|v| v as f64), h.ground as f64);
        views.push((format!("patio{n}"), [x0 + 0.8, g + 6.8, z1 + 0.2], [x1 - 1.0, g + 1.6, z0 + 2.0], 75.0));
    }
    Scene { blocks: site.blocks, views }
}
