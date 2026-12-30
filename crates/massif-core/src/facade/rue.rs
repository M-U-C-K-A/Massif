//! A whole street from a seed: lots of many widths on both sides, houses
//! wall to wall, a yard here and there, a house across each end.

use super::street::{chalk, fallen, flights, litter, ochre, pave, ramp, russet, top};
use super::{Dir, House, Look, Scene, Site, Storey, Top, Wall};

const GROUND: i32 = 8;
/// How long the street is, and half its width between the facades.
const LONG: i32 = 78;
const HALF: i32 = 6;
/// Where it goes up by steps, a ramp for the carts down its middle.
const FLIGHTS: [i32; 3] = [13, 36, 58];
/// Where its middle runs, and what lies round it.
const MIDDLE: i32 = 58;
const START: i32 = 34;
const EDGE: i32 = 116;

/// One side's lot: from `x` along the street, `width` wide.
struct Lot {
    x: i32,
    width: i32,
    yard: bool,
}

/// What the street's rules know of its place.
struct Lie {
    level: Site,
}

impl Lie {
    /// The middle of the street at `x`: it bends.
    fn middle(&self, x: i32) -> i32 {
        MIDDLE + ((self.level.patch([x, 0, 0], 26.0, 200) - 0.5) * 13.0).round() as i32
    }

    /// The top of the ground at (x, z), in eighths over `GROUND`: a
    /// paved street that climbs, with a few steps, and sinks to its gutter, and beside it the
    /// yards' earth, as high as the street before them.
    fn height(&self, x: i32, z: i32) -> i32 {
        let s = &self.level;
        let from = z - self.middle(x.clamp(START, START + LONG));
        let run = x.clamp(START - 4, START + LONG + 6) - START;
        let paved = from.abs() <= HALF + 1;
        let wobble = s.patch([x, 0, z], 6.0, 40) * 2.0 + if paved { s.chance([x, 0, z], 42) * 0.8 } else { 0.0 };
        let steps = ((run as f64 + from as f64 * 0.12 + wobble * 0.4) * 0.6).floor() as i32 + if from.abs() <= 1 { ramp(run, &FLIGHTS) } else { flights(run, &FLIGHTS) };
        let sunk = i32::from(s.patch([x, 1, z], 1.6, 43) > 0.64);
        if from == 0 && paved {
            steps - 2
        } else if from.abs() == 1 {
            steps - 1
        } else if paved {
            steps - sunk
        } else {
            // Rougher and higher behind the houses.
            steps + ((from.abs() - HALF - 16).max(0) as f64 * 0.5) as i32
        }
    }

    fn top(&self, x: i32, z: i32) -> (i32, i32) {
        top(&|x, z| self.height(x, z), x, z)
    }

    /// The first storey's floor of a house: the lowest ground before it.
    fn floor(&self, h: &House) -> i32 {
        h.fronts.iter().flat_map(|&d| { let w = h.wall(d, 0); (0..w.width).map(move |i| w.at(i, 0, 1)) }).map(|p| self.top(p[0], p[2]).0).min().unwrap_or(GROUND)
    }
}

/// A look for a house: most of a street is of one stone, and no two
/// neighbours are of one plaster.
fn look(site: &Site, x: i32, side: i32, last: usize) -> (usize, Look) {
    let mut n = (site.chance([x, side, 0], 210) * 4.0) as usize % 4;
    if n == last {
        n = (n + 1) % 4;
    }
    let of = [ochre(), chalk(), russet(), Look { plaster: "worn_peach_plaster", panel: "gray_plaster_with_tudor", roof: "red_clay_beaver_tail_tiles", mended: "orange_clay_beaver_tail_tiles", ..chalk() }][n];
    let stone = [ochre(), chalk(), russet()][(site.chance([side, 7, x / 40], 211) * 3.0) as usize % 3];
    (n, if site.chance([x, side, 1], 212) < 0.6 { Look { stone: stone.stone, worn: stone.worn, foot: stone.foot, ..of } } else { of })
}

fn lots(site: &Site, side: i32) -> Vec<Lot> {
    let (mut x, mut out) = (START, Vec::<Lot>::new());
    while x < START + LONG {
        let left = START + LONG - x;
        let yard = out.len() > 1 && left > 24 && !out[out.len() - 1].yard && !out[out.len() - 2].yard && site.chance([x, side, 2], 220) < 0.42;
        // A lot is 9 to 17 wide, and the last takes what is left.
        let mut width = 9 + (site.chance([x, side, 3], 221) * 8.99) as i32;
        if yard {
            width = 8 + width / 4;
        } else if left - width < 9 {
            width = if left <= 18 { left } else { left / 2 };
        }
        out.push(Lot { x, width, yard });
        x += width;
    }
    out
}

fn storeys(site: &Site, x: i32, side: i32) -> Vec<(Storey, i32)> {
    // The side that would keep the sun off the street is the lower.
    let c = site.chance([x, side, 4], 230);
    let stone = (Storey::Stone, 6 + (site.chance([x, side, 5], 231) * 1.99) as i32);
    if side == 1 {
        return vec![stone, (if c < 0.3 { Storey::Plaster } else { Storey::Timber }, 5)];
    }
    match (c * 6.0) as i32 {
        0 => vec![stone, (Storey::Timber, 6)],
        1 => vec![stone, (Storey::Balcony, 7), (Storey::Timber, 6)],
        2 => vec![stone, (Storey::Plaster, 5), (Storey::Timber, 5)],
        3 => vec![stone, (Storey::Timber, 6), (Storey::Timber, 5)],
        4 => vec![stone, (Storey::Timber, 5)],
        _ => vec![stone, (Storey::Plaster, 6), (Storey::Timber, 6)],
    }
}

/// A tree: a trunk that forks, and leaves in ragged masses with sky
/// between them.
pub fn tree(site: &mut Site, at: [i32; 3], high: i32, leaves: &str) {
    let [x, y, z] = at;
    for u in -2..high {
        site.put([x, y + u, z], "minecraft:oak_log[axis=y]");
    }
    let boughs = 5 + high / 3;
    for n in 0..boughs {
        let turn = n as f64 * 2.4 + site.chance([x, n, z], 90) * 1.2;
        let out = 1.6 + site.chance([x, n, z], 91) * high as f64 * 0.32;
        let from = high * 3 / 5 + n * high / (boughs * 2);
        let tip = [out * turn.cos(), out * 0.55 + from as f64, out * turn.sin()];
        for s in 0..=6 {
            let t = s as f64 / 6.0;
            let p = [x + (tip[0] * t).round() as i32, y + (from as f64 + (tip[1] - from as f64) * t).round() as i32, z + (tip[2] * t).round() as i32];
            site.fill(p, "minecraft:oak_wood[axis=y]");
        }
        let r = 1.7 + site.chance([x, n, z], 92) * 1.1;
        let c = [x + tip[0].round() as i32, y + tip[1].round() as i32 + 1, z + tip[2].round() as i32];
        for a in -3..=3 {
            for b in -2..=2 {
                for d in -3..=3i32 {
                    let far = ((a * a + d * d) as f64 + (b * b) as f64 * 1.9).sqrt() / r;
                    let p = [c[0] + a, c[1] + b, c[2] + d];
                    if far + site.chance(p, 93) * 0.6 < 1.15 {
                        site.fill(p, format!("{leaves}[distance=1,persistent=true]"));
                    }
                }
            }
        }
    }
}

/// A yard behind a low wall: a gate, earth and grass, a tree, what is kept
/// there.
fn yard(site: &mut Site, lie: &Lie, front: Wall, look: &Look, deep: i32) {
    let gate = front.width / 2 + (site.chance(front.at(0, 0, 0), 240) * 3.0) as i32 - 1;
    for i in 0..front.width {
        let p = front.at(i, 0, 0);
        let y = lie.top(p[0], p[2]).0;
        let post = (i - gate).abs() == 1 || i == 0 || i == front.width - 1;
        if i == gate {
            site.put([p[0], y, p[2]], super::house::rail("minecraft:spruce_fence", &front));
            continue;
        }
        let tall = if post { 3 } else { 2 };
        for u in -2..tall {
            // Here and there a stone of the top course has come down.
            if post || u < tall - 1 || site.chance([p[0], u, p[2]], 241) > 0.12 {
                site.put([p[0], y + u, p[2]], if post { look.quoin } else if u < 1 && site.patch([p[0], u, p[2]], 2.4, 242) > 0.5 { look.foot } else { look.stone });
            }
        }
        if site.blocks.contains_key(&[p[0], y + tall - 1, p[2]]) {
            site.put([p[0], y + tall, p[2]], if post { format!("{}_capital[facing=flat,type=bottom]", look.dressed) } else { format!("{}_slab[layers=2,type=bottom]", look.dressed) });
        }
    }
    let t = front.at(front.width / 2 + 2, 0, -5);
    let leaves = ["apple_tree_leaves", "horse_chestnut_leaves", "beech_tree_leaves", "pear_tree_leaves"][(site.chance(t, 243) * 4.0) as usize % 4];
    let high = 7 + (site.chance(t, 244) * 4.0) as i32;
    tree(site, [t[0], lie.top(t[0], t[2]).0, t[2]], high, leaves);
    for (i, d, what) in [(1, -2, "tall_barrel[half=lower,open=false]"), (2, -2, "small_barrels[facing=south,toggle=2]"), (front.width - 3, -2, "small_hand_cart[facing=west,offset_toggle=false,toggle=1]")] {
        let p = front.at(i, 0, d);
        site.fill([p[0], lie.top(p[0], p[2]).0, p[2]], what);
    }
    // The yard's far end: a higher wall.
    for i in 0..front.width {
        let p = front.at(i, 0, 1 - deep);
        let y = lie.top(p[0], p[2]).0;
        for u in -2..4 {
            site.fill([p[0], y + u, p[2]], if site.patch([p[0], u, p[2]], 3.0, 245) > 0.55 { look.worn } else { look.stone });
        }
        site.fill([p[0], y + 4, p[2]], format!("{}_slab[layers=2,type=bottom]", look.dressed));
    }
}

/// The street of a seed.
pub fn rue(seed: u64) -> Scene {
    let mut site = Site { seed, ..Site::default() };
    let lie = Lie { level: Site { seed, ..Site::default() } };
    let street = |p: [i32; 3]| lie.top(p[0], p[2]).0;
    let mut houses: Vec<House> = Vec::new();
    let mut yards = Vec::new();
    for (side, out) in [(0, Dir::South), (1, Dir::North)] {
        let mut last = 9;
        for lot in lots(&lie.level, side) {
            let c = lie.middle(lot.x + lot.width / 2);
            let deep = 12 + (lie.level.chance([lot.x, side, 6], 250) * 5.99) as i32;
            let (n, look) = look(&lie.level, lot.x, side, last);
            last = n;
            let front = if side == 0 { c - HALF - 1 } else { c + HALF + 1 };
            if lot.yard {
                let w = Wall { left: if side == 0 { [lot.x, front] } else { [lot.x + lot.width - 1, front] }, out, width: lot.width };
                yards.push((w, look, deep));
                continue;
            }
            let mut fronts = vec![out];
            let gable = lot.width <= 14 && lie.level.chance([lot.x, side, 7], 251) < 0.6;
            let arcade = lot.width >= 11 && lie.level.chance([lot.x, side, 8], 252) < 0.3;
            // A side that looks on a yard has its windows too.
            let beside = |x: i32| lots(&lie.level, side).iter().any(|l| l.yard && (l.x..l.x + l.width).contains(&x));
            fronts.extend(beside(lot.x - 1).then_some(Dir::West));
            fronts.extend(beside(lot.x + lot.width).then_some(Dir::East));
            houses.push(House {
                corner: [lot.x, if side == 0 { front - deep + 1 } else { front }],
                size: [lot.width, deep],
                ground: 0,
                storeys: storeys(&lie.level, lot.x, side),
                top: if gable { Top::GablesNorthSouth } else { Top::GablesEastWest },
                look,
                arcade: if arcade { vec![out] } else { Vec::new() },
                fronts,
                dormers: if gable { 0 } else { (lot.width - 3) / 6 },
                lit: true,
                lived: None,
            });
        }
        // Behind them, the roofs of the next street.
        let mut x = START - 14;
        while x < START + LONG + 8 {
            let width = 12 + (lie.level.chance([x, side, 9], 253) * 6.0) as i32;
            let deep = 13 + (lie.level.chance([x, side, 10], 254) * 4.0) as i32;
            let z = if side == 0 { lie.middle(x) - HALF - 24 - deep } else { lie.middle(x) + HALF + 24 };
            let (n, look) = look(&lie.level, x, side + 5, last);
            last = n;
            houses.push(House { corner: [x, z], size: [width, deep], ground: 0, storeys: storeys(&lie.level, x, side + 5), top: if width < 15 { Top::GablesNorthSouth } else { Top::GablesEastWest }, look, arcade: vec![], fronts: vec![out], dormers: 1, lit: true, lived: None });
            x += width + 2 + (lie.level.chance([x, side, 11], 255) * 5.0) as i32;
        }
    }
    // A house across each end.
    for (x, out, k) in [(START - 15, Dir::East, 0), (START + LONG + 2, Dir::West, 1)] {
        let (_, look) = look(&lie.level, x, 9 + k, 9);
        let c = lie.middle(if k == 0 { START } else { START + LONG });
        houses.push(House { corner: [x, c - 9], size: [14, 19], ground: 0, storeys: vec![(Storey::Stone, 7), (Storey::Balcony, 7), (Storey::Timber, 6)], top: if k == 0 { Top::GablesEastWest } else { Top::GablesNorthSouth }, look, arcade: vec![out], fronts: vec![out], dormers: 2, lit: true, lived: None });
    }
    for h in &mut houses {
        h.ground = lie.floor(h);
    }
    // The lower first: a taller neighbour's wall stands over its eaves.
    houses.sort_by_key(|h| h.ground + h.storeys.iter().map(|s| s.1).sum::<i32>());
    for h in &houses {
        h.build(&mut site, &street);
    }
    site.trim();
    let height = |x: i32, z: i32| lie.height(x, z);
    // The street, and the earth of all the rest.
    for x in 0..START + LONG + 32 {
        for z in 4..EDGE {
            let from = z - lie.middle(x.clamp(START, START + LONG));
            if from.abs() <= HALF + 1 && (START - 2..START + LONG + 3).contains(&x) {
                pave(&mut site, &height, x..=x, z..=z);
                continue;
            }
            let (y, part) = lie.top(x, z);
            for u in 0..y {
                let p = [x, u, z];
                if u == y - 1 && part < 8 {
                    site.fill(p, format!("loamy_dirt_slab[layers={part},type=bottom]"));
                } else {
                    site.fill(p, if u == y - 1 { "minecraft:grass_block[snowy=false]" } else { "minecraft:dirt" });
                }
            }
            let c = site.chance([x, y, z], 260);
            if c < 0.3 * site.patch([x, 0, z], 5.0, 261) + 0.05 {
                let plants = ["lush_grass", "common_meadow_grass", "thick_fern", "oxeye_daisy", "poppy"];
                site.fill([x, y, z], format!("{}[layers={part}]", plants[(site.chance([x, 1, z], 262) * 5.0) as usize % 5]));
            }
        }
    }
    for (w, look, deep) in &yards {
        yard(&mut site, &lie, *w, look, *deep);
    }
    // Trees among the roofs behind.
    for n in 0..26 {
        let (x, z) = (START - 26 + n * 4 + (site.chance([n, 0, 0], 270) * 3.0) as i32, if n % 2 == 0 { 9 } else { EDGE - 6 });
        let z = z + (site.chance([n, 1, 0], 271) * 6.0) as i32 - 3;
        let y = lie.top(x, z).0;
        if !site.blocks.contains_key(&[x, y + 1, z]) {
            let high = 9 + (site.chance([n, 2, 0], 272) * 5.0) as i32;
            tree(&mut site, [x, y, z], high, "horse_chestnut_leaves");
        }
    }
    // Along the street: signs, benches, barrels, climbers.
    for h in houses.iter().filter(|h| h.fronts.iter().any(|d| matches!(d, Dir::South | Dir::North)) && (h.corner[1] - MIDDLE).abs() < 28) {
        let out = h.fronts[0];
        let w = h.wall(out, 0);
        let c = site.chance([h.corner[0], 0, h.corner[1]], 280);
        if c < 0.35 {
            h.sign(&mut site, &w, 1, h.ground + 4);
        } else if c < 0.7 {
            let i = if c < 0.5 { 1 } else { w.width - 2 };
            w.climb(&mut site, if c < 0.6 { "thick_ivy" } else { "white_clematis_vine" }, i, h.ground, 9, 2);
        }
        for (i, what) in [(w.width - 2, format!("small_bench[facing={},offset_toggle=false,shape=one]", out.name())), (0, "tall_barrel[half=lower,open=false]".into()), (1, format!("small_barrels[facing={},toggle=1]", out.name()))] {
            let p = w.at(i, 0, 1);
            if site.chance([p[0], 3, p[2]], 281) < 0.4 {
                site.fill([p[0], street(p), p[2]], what);
            }
        }
    }
    let x = START + LONG / 3;
    fallen(&mut site, &height, [x, lie.middle(x) + 2], 2);
    site.settle();
    litter(&mut site, &height, START - 2..=START + LONG + 2, MIDDLE - 14..=MIDDLE + 14);
    let eye = |x: i32, dz: f64, up: f64| [x as f64 + 0.5, lie.top(x, lie.middle(x)).0 as f64 + up, lie.middle(x) as f64 + 0.5 + dz];
    Scene {
        blocks: site.blocks,
        views: vec![
            ("rue".into(), eye(START + 6, 3.5, 1.8), eye(START + 32, -4.0, 6.0), 76.0),
            ("rue-down".into(), eye(START + 60, 3.5, 1.9), eye(START + 32, -4.0, 5.5), 76.0),
            ("rue-above".into(), eye(START + 2, 38.0, 46.0), eye(START + 40, -4.0, 4.0), 55.0),
        ],
    }
}
