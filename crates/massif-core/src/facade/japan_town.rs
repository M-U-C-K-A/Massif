//! A Japanese town along the lanes of the village generator: town houses wall
//! to wall by the square and its streets, larger houses in walled gardens
//! where there is room, a shrine, a well, stone lanterns, bamboo and cherry
//! trees behind, rice where the land is flat enough to flood.

use super::desert::side;
use super::cells::Cells;
use super::homes::{Home, RULE, VERANDA, plain_plan, timber as timber_of};
use super::japan::{BAY, CEDAR, CYPRESS, bamboo, garden_wall, gate, pine, rock, shrine, toro, well};
use super::rue::tree;
use super::town::{Ask, Cut, Land, Lot, Town, Use, Want};
use super::{Dir, Site};
use std::collections::BTreeSet;

const DIRT: &str = "minecraft:dirt";

/// The ground under lot `r` made up to its floor: stones round it, down to
/// the lowest ground beside it.
fn footing(site: &mut Site, cut: &Cut, r: [i32; 4], g: i32, of: &str) {
    let ring = |x: i32, z: i32| x == r[0] || x == r[2] || z == r[1] || z == r[3];
    let low = (r[0] - 1..=r[2] + 1).flat_map(|x| (r[1] - 1..=r[3] + 1).map(move |z| (x, z))).filter(|&(x, z)| !cut.built(x, z)).map(|(x, z)| cut.street(x, z).0).min().unwrap_or(g).min(g);
    for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
        for y in low - 2..g {
            site.fill([x, y, z], if ring(x, z) && y < g { of } else { DIRT });
        }
    }
}

/// A garden's ground: moss in pools, raked gravel between them.
fn moss(site: &Site, x: i32, z: i32) -> &'static str {
    let m = site.patch([x, 0, z], 6.0, 340);
    if m > 0.52 { "green_sphagnum_moss_block" } else if m > 0.47 { "cushion_moss_covered_loamy_dirt" } else { "white_gravel" }
}

/// The rooms of the house in garden `r`: bays across and deep, and their
/// corner. Its eaves four out of its rooms, a path behind it, its garden
/// before.
fn rooms_of([x0, z0, x1, z1]: [i32; 4]) -> (i32, i32, [i32; 2]) {
    let across = ((x1 - x0 - 12) / 3).clamp(3, 8);
    (across, ((z1 - z0 - 18) / 3).clamp(3, 5), [x0 + 6 + (x1 - x0 - 12 - across * 3) / 2, z0 + 6])
}

/// The column of its front its gate is at: where the way to the steps is
/// short, clear of the corners.
fn gate_of(r: [i32; 4], front: Dir) -> i32 {
    let (across, deep, corner) = rooms_of(r);
    let (step, w) = ([corner[0] + across * BAY / 2, corner[1] + deep * BAY + 4], side(r, front));
    (0..w.width).min_by_key(|&i| { let p = w.at(i, 0, 0); (p[0] - step[0]).abs() + (p[2] - step[1]).abs() }).unwrap_or(0).clamp(4, w.width - 5)
}

/// A larger house in its garden, a wall round it, its gate on the lane; the
/// house looks south, whatever side the lane is on.
fn garden(site: &mut Site, r: [i32; 4], front: Dir, g: i32, seed: u64) -> Home {
    let timber = timber_of(seed);
    let l = Site { seed: site.seed, ..Site::default() };
    let [x0, z0, x1, z1] = r;
    let (across, deep, corner) = rooms_of(r);
    let cells = Cells { at: plain_plan([across, deep], 1, false), size: [BAY + 1, 5, BAY + 1], style: 2, wealth: 3.0, jetty: true, dormer: false, stone: false, seed, rule: RULE | VERANDA };
    let rooms = [corner[0], corner[1], corner[0] + across * BAY, corner[1] + deep * BAY];
    let house = Home::on(cells, rooms, Dir::South, g, 0);
    for x in x0..=x1 {
        for z in z0..=z1 {
            site.put([x, g - 1, z], moss(&l, x, z));
        }
    }
    site.blocks.extend(house.blocks());
    for d in Dir::ALL {
        garden_wall(site, &timber, &side(r, d), g, 3);
    }
    let w = side(r, front);
    let step = [(rooms[0] + rooms[2]) / 2, rooms[3] + 4];
    let i = gate_of(r, front);
    gate(site, &timber, &w, i - 2, g, 3);
    // Stones to step on, from the gate to the steps.
    let mut p = { let q = w.at(i, 0, -2); [q[0], q[2]] };
    let mut n = 0;
    let mut path = Vec::new();
    while p != step && n < 90 {
        let (dx, dz) = (step[0] - p[0], step[1] - p[1]);
        // (Round the house, never through it.)
        let down = p[1] < rooms[3] + 4;
        if down && dz != 0 { p[1] += dz.signum() } else if dx != 0 { p[0] += dx.signum() } else { p[1] += dz.signum() }
        path.push(p);
        n += 1;
        if n % 3 != 0 && !site.blocks.contains_key(&[p[0], g, p[1]]) {
            site.put([p[0], g, p[1]], "dirty_gray_flagstone_slab[layers=2,type=bottom,waterlogged=false]");
        }
    }
    // The garden: a pine, a lantern, a pond with rocks where it is wide.
    let clear = |p: [i32; 2], by: i32| path.iter().all(|q| (q[0] - p[0]).abs().max((q[1] - p[1]).abs()) >= by);
    let (gz0, gz1) = (rooms[3] + 6, z1 - 2);
    let mut spots: Vec<[i32; 2]> = (x0 + 4..=x1 - 4).flat_map(|x| (gz0..=gz1 - 1).map(move |z| [x, z])).filter(|&p| clear(p, 2)).collect();
    spots.sort_by(|a, b| l.chance([a[0], 0, a[1]], 740).total_cmp(&l.chance([b[0], 0, b[1]], 740)));
    let mut used: Vec<[i32; 2]> = Vec::new();
    for (k, reach) in [(0, 5), (1, 3), (2, 4), (3, 3), (4, 3), (5, 3)] {
        let Some(&p) = spots.iter().find(|&&p| used.iter().all(|u: &[i32; 2]| (u[0] - p[0]).abs().max((u[1] - p[1]).abs()) >= reach) && clear(p, if k == 2 { 4 } else { 2 })) else { continue };
        used.push(p);
        let at = [p[0], g, p[1]];
        match k {
            0 => pine(site, at, 6 + (l.chance(at, 741) * 4.0) as i32),
            1 | 4 => toro(site, at),
            2 => {
                for dx in -3..=3i32 {
                    for dz in -2..=2i32 {
                        let q = [p[0] + dx, g - 1, p[1] + dz];
                        if (dx * dx) as f64 / 11.0 + (dz * dz) as f64 / 5.0 < 1.0 && q[0] > x0 + 1 && q[0] < x1 - 1 && q[2] < z1 - 1 && !site.blocks.contains_key(&[q[0], g, q[2]]) {
                            site.put(q, "minecraft:water[level=0]");
                            site.put([q[0], g - 2, q[2]], "minecraft:gravel");
                        }
                    }
                }
            }
            _ => rock(site, at, [1.8, 1.3], 1.0),
        }
    }
    if x1 - x0 > 26 {
        let t = [if front == Dir::East { x0 + 3 } else { x1 - 3 }, g, gz0 + 2];
        if clear([t[0], t[2]], 2) {
            tree(site, t, 7, ["pink_cherry_blossoms", "autumnal_maple_leaves"][usize::from(l.chance(t, 742) < 0.35)]);
        }
    }
    house
}

/// The town of `ask` on `land`.
pub fn japanese_town_on(land: Land, ask: &Ask) -> Town {
    let seed = ask.seed;
    let mut site = Site { seed, ..Site::default() };
    let l = Site { seed, ..Site::default() };
    let mut cut = Cut::new(land, seed);
    let centre = cut.land.centre;
    let mut lots: Vec<Lot> = Vec::new();
    enum Stands {
        Shop(usize),
        Garden(u64),
        Shrine,
    }
    let mut stands: Vec<Stands> = Vec::new();
    let mut homes: Vec<Home> = Vec::new();
    let (mut missed, mut n, mut before) = (0, 0, 9);
    let gardens = (ask.houses as f64 * (0.1 + 0.14 * ask.wealth + if ask.poor() { -0.08 } else { 0.08 * ask.lean().max(0.0) })).round() as usize;
    let mut with = 0;
    while lots.len() < ask.houses && missed < 24 {
        n += 1;
        let c = |k: u64| l.chance([n, 0, 0], k);
        // The rows by the square first, then a garden every few houses.
        let large = with < gardens && lots.len() > 3 && lots.len() * (gardens + 1) >= (with + 1) * ask.houses && missed % 2 == 0;
        let holy = lots.len() == 6;
        let (wide, deep, front) = if large {
            let (w, d) = (28 + (c(750) * 6.0) as i32, 28 + (c(751) * 7.0) as i32);
            (vec![w, w - 2], vec![d, d - 2], 0.4)
        } else if holy {
            (vec![11], vec![14], 0.5)
        } else {
            // (Posts fall on both its corners.)
            (match (c(752) * 3.0) as i32 { 0 => vec![7, 10], 1 => vec![10, 7], _ => vec![13, 7, 10] }, if missed > 2 { vec![12, 15] } else { vec![15 + (c(753) * 1.6) as i32 * 3, 12] }, if missed > 8 { 0.25 } else if missed > 3 { 0.4 } else { 0.6 })
        };
        // (A garden's lot is as wide as it is told either way: its house
        // looks south.)
        let want = Want { wide: &wide, deep: &deep, front, apart: i32::from(large), slope: ask.slope.min(if large { 3 } else if missed > 5 { 5 } else { 4 }), near: if large { 0.8 } else { 1.7 }, shared: if large { 0.3 } else { 2.2 } };
        let Some((r, front)) = cut.find(&want, n as u64 + 1) else {
            missed += 1;
            continue;
        };
        let [w, d] = [r[2] - r[0] + 1, r[3] - r[1] + 1];
        let f = side(r, front);
        // (Cells of a bay each; the eaves behind it are of its lot.)
        let shop = (!large && !holy).then(|| {
            // No two neighbours of one height nor of one wood.
            let mut house = seed.wrapping_mul(0x9e37_79b9).wrapping_add(n as u64 * 7919);
            while house % 5 == before {
                house = house.wrapping_add(2741);
            }
            let deep = if front.axis() == "x" { w } else { d } - 2;
            let s = front.back().step();
            let storeys = if ask.poor() { [1, 1, 1, 1, 1, 2] } else if ask.rich() { [2, 2, 3, 2, 3, 3] } else { [1, 2, 2, 2, 2, 3] }[(c(756) * 5.99) as usize];
            let wealth = if ask.poor() { 1.0 } else if ask.rich() { 3.0 } else { 2.0 };
            let mut lot = r;
            for a in 0..2 {
                if s[a] < 0 { lot[a] += 2 } else if s[a] > 0 { lot[a + 2] -= 2 }
            }
            let cells = Cells { at: plain_plan([(f.width - 1) / BAY, (deep - 1) / BAY], storeys, false), size: [BAY + 1, 5, BAY + 1], style: 2, wealth, jetty: true, dormer: false, stone: false, seed: house, rule: RULE };
            Home::on(cells, lot, front, 0, 0)
        });
        let p = shop.as_ref().map_or_else(|| f.at(if large { f.width / 2 } else { 2 }, 0, 1), |h| { let p = h.door(); [p[0], 0, p[1]] });
        let g = (cut.eighths(p[0], p[2]) + 5).div_euclid(8);
        if !cut.open([p[0], p[2]], front, 5) {
            missed += 1;
            continue;
        }
        cut.take(r);
        let what = if large {
            with += 1;
            Stands::Garden(if c(755) < 0.5 { 5 * n as u64 } else { 5 * n as u64 + 2 })
        } else if holy {
            Stands::Shrine
        } else {
            let mut home = shop.unwrap();
            before = home.cells.seed % 5;
            home.origin[1] = g - 1;
            homes.push(home);
            Stands::Shop(homes.len() - 1)
        };
        lots.push(Lot { rect: r, front, kind: match what { Stands::Shop(_) => "house", Stands::Garden(_) => "house_in_its_garden", Stands::Shrine => "shrine" }, wealth: if large || ask.rich() { 2 } else { i32::from(!ask.poor()) }, ground: g });
        stands.push(what);
        missed = 0;
    }
    let doors: Vec<([i32; 2], Dir, i32)> = lots.iter().zip(&stands).map(|(l, s)| {
        let f = side(l.rect, l.front);
        let p = match s { Stands::Shop(k) => homes[*k].door(), Stands::Garden(_) => { let p = f.at(gate_of(l.rect, l.front), 0, 1); [p[0], p[2]] } Stands::Shrine => { let p = f.at(f.width / 2, 0, 1); [p[0], p[2]] } };
        (p, l.front, l.ground)
    }).collect();
    cut.join(&doors);
    cut.forget(&lots.iter().map(|l| (l.rect, l.front)).collect::<Vec<_>>());
    cut.grade(&doors);
    let mut own: BTreeSet<[i32; 3]> = BTreeSet::new();
    for (lot, s) in lots.iter().zip(&stands) {
        match s {
            Stands::Shop(k) => {
                let h = &mut homes[*k];
                h.cells.rule |= cut.sides(lot.rect, lot.front);
                h.foundation = (lot.ground - cut.lowest(lot.rect)).clamp(0, 8) + 1;
                let blocks = h.blocks();
                own.extend(blocks.keys());
                site.blocks.extend(blocks);
            }
            Stands::Garden(t) => {
                let h = garden(&mut site, lot.rect, lot.front, lot.ground, *t);
                own.extend(h.blocks().keys());
                homes.push(h);
            }
            Stands::Shrine => {
                let w = side(lot.rect, lot.front);
                shrine(&mut site, &CYPRESS, &w, lot.ground);
                for (x, z) in (lot.rect[0]..=lot.rect[2]).flat_map(|x| (lot.rect[1]..=lot.rect[3]).map(move |z| (x, z))) {
                    let p = [x, lot.ground - 1, z];
                    let s = moss(&l, x, z);
                    site.fill(p, s);
                }
                let t = w.at(1, lot.ground, -11);
                tree(&mut site, t, 8, "autumnal_maple_leaves");
            }
        }
    }
    for (lot, s) in lots.iter().zip(&stands) {
        footing(&mut site, &cut, lot.rect, lot.ground, match s { Stands::Shop(k) => timber_of(homes[*k].cells.seed).stone, _ => CEDAR.stone });
    }
    // The strip under a shop's eaves behind it is no ditch along a lane.
    for (lot, s) in lots.iter().zip(&stands) {
        let Stands::Shop(k) = s else { continue };
        let (r, house) = (lot.rect, homes[*k].rect());
        for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))).filter(|&(x, z)| x < house[0] || x > house[2] || z < house[1] || z > house[3]) {
            let high = (-2..=2).flat_map(|a| (-2..=2).map(move |b| (x + a, z + b))).filter(|&(x, z)| !cut.built(x, z) && cut.within(x, z)).map(|(x, z)| cut.street(x, z).0).max().unwrap_or(lot.ground);
            for y in lot.ground..high.min(lot.ground + 2) {
                site.fill([x, y, z], timber_of(homes[*k].cells.seed).stone);
            }
        }
    }
    // A sill of stone before a shop whose lane falls away from it, under
    // what stands there.
    for (lot, s) in lots.iter().zip(&stands) {
        let Stands::Shop(k) = s else { continue };
        let front = side(lot.rect, lot.front);
        for i in 0..front.width {
            let [x, y, z] = front.at(i, lot.ground, 1);
            if site.blocks.contains_key(&[x, y, z]) && !cut.built(x, z) {
                for u in cut.street(x, z).0 - 1..y {
                    site.fill([x, u, z], timber_of(homes[*k].cells.seed).stone);
                }
            }
        }
    }
    square(&mut site, &cut);
    let street = |x: i32, z: i32| cut.street(x, z);
    // Lanterns of stone along the way, never before a door.
    let mut lamps: Vec<[i32; 2]> = Vec::new();
    let mut order: Vec<[i32; 2]> = cut.cols().filter(|&[x, z]| matches!(cut.usage(x, z), Use::Free) && Dir::ALL.iter().any(|d| cut.usage(x + d.step()[0], z + d.step()[1]) == Use::Main)).collect();
    order.sort_by(|a, b| l.chance([a[0], 0, a[1]], 760).total_cmp(&l.chance([b[0], 0, b[1]], 760)));
    for p in order {
        if lamps.iter().all(|q| (q[0] - p[0]).abs().max((q[1] - p[1]).abs()) > 14) && (-1..=1).all(|a| (-1..=1).all(|b| !cut.built(p[0] + a, p[1] + b) && (0..4).all(|u| !site.blocks.contains_key(&[p[0] + a, cut.street(p[0], p[1]).0 + u, p[1] + b])))) {
            let y = cut.land.floor[cut.index(p[0], p[1]).unwrap()];
            toro(&mut site, [p[0], y, p[1]]);
            lamps.push(p);
        }
    }
    // Its lanes: flags in the middle, worn and ragged at their edges.
    let cols: Vec<[i32; 2]> = cut.cols().filter(|&[x, z]| !cut.built(x, z) && (cut.usage(x, z).road() || cut.usage(x, z) == Use::Free && Dir::ALL.iter().any(|d| cut.built(x + d.step()[0], z + d.step()[1])))).collect();
    for &[x, z] in &cols {
        let (y, part) = street(x, z);
        let road = cut.usage(x, z).road();
        let edge = (1..4).find(|n| Dir::ALL.iter().any(|d| !cut.usage(x + n * d.step()[0], z + n * d.step()[1]).road())).unwrap_or(4) as f64 + (cut.level.patch([x, 1, z], 2.5, 382) - 0.5) * 2.4;
        let (c, m) = (cut.level.chance([x, 0, z], 380), cut.level.patch([x, 0, z], 4.0, 381));
        let steep = Dir::ALL.iter().any(|d| cut.eighths(x + d.step()[0], z + d.step()[1]) < cut.eighths(x, z));
        let s = if !road {
            if m > 0.5 { "white_gravel" } else { "cushion_moss_covered_loamy_dirt" }
        } else if edge < 1.6 && !steep && part == 8 {
            if c < 0.2 { "small_gray_flagstones" } else { "minecraft:gravel" }
        } else if m > 0.62 {
            "mossy_gray_flagstones"
        } else if c < 0.35 {
            "small_gray_flagstones"
        } else {
            "dirty_gray_flagstones"
        };
        if part < 8 {
            let s = if s.contains("flagstones") { s.trim_end_matches('s') } else { "dirty_gray_flagstone" };
            site.fill([x, y - 1, z], format!("{s}_slab[layers={part},type=bottom,waterlogged=false]"));
        } else {
            site.fill([x, y - 1, z], s);
        }
        let low = Dir::ALL.iter().map(|d| cut.eighths(x + d.step()[0], z + d.step()[1])).min().unwrap().div_euclid(8);
        for u in (low - 2).min(y - 2)..y - 1 {
            site.fill([x, u, z], DIRT);
        }
    }
    let mut floors: Vec<([i32; 2], i32)> = cols.iter().map(|&[x, z]| { let (y, part) = street(x, z); ([x, z], y - i32::from(part < 8)) }).collect();
    floors.extend(cut.banks.iter().copied());
    for l in &lots {
        floors.extend((l.rect[0]..=l.rect[2]).flat_map(|x| (l.rect[1]..=l.rect[3]).map(move |z| ([x, z], l.ground))));
    }
    floors.extend(paddies(&mut site, &mut cut, ask, &cols, centre));
    site.settle();
    // What two neighbours both had a place for may have lost what it stood on
    // or hung from.
    let land = |p: [i32; 3]| cut.index(p[0], p[2]).is_some_and(|k| p[1] < cut.land.floor[k]);
    let has = |p: [i32; 3]| site.blocks.contains_key(&p) || land(p);
    let lost: Vec<[i32; 3]> = site.blocks.iter().filter(|(p, s)| {
        let stands = ["clay_pot", "bucket", "barrel", "washing_tub", "small_bench", "minecraft:fern"].iter().any(|n| s.contains(n));
        stands && !has([p[0], p[1] - 1, p[2]]) || s.contains("paper_lantern") && !site.blocks.get(&[p[0], p[1] + 1, p[2]]).is_some_and(|a| a.contains("[axis="))
    }).map(|(p, _)| *p).collect();
    for p in lost {
        site.blocks.remove(&p);
    }
    for p in own {
        site.blocks.remove(&p);
    }
    Town { site, lots, floors, homes: super::town::drawn_in_order(homes) }
}

/// The square: a well under its roof, a cherry tree at a corner or two.
fn square(site: &mut Site, cut: &Cut) {
    let c = cut.land.centre;
    let l = Site { seed: site.seed, ..Site::default() };
    let open = |x: i32, z: i32| cut.usage(x, z) == Use::Square && !cut.built(x, z);
    if !(-3..=3).all(|a| (-3..=3).all(|b| open(c[0] + a, c[1] + b))) {
        return;
    }
    well(site, &CYPRESS, [c[0], cut.street(c[0], c[1]).0, c[1]]);
    let half = (1..24).find(|&d| !open(c[0] + d, c[1]) || !open(c[0], c[1] + d) || !open(c[0] - d, c[1]) || !open(c[0], c[1] - d)).unwrap_or(24) - 1;
    for (n, (a, b)) in [(-1, 1), (1, -1), (1, 1), (-1, -1)].into_iter().enumerate() {
        let p = [c[0] + a * (half - 2), c[1] + b * (half - 2)];
        if half >= 6 && open(p[0], p[1]) && l.chance([p[0], 0, p[1]], 761) < 0.6 {
            let y = cut.street(p[0], p[1]).0;
            for (x, z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
                site.put([p[0] + x, y - 1, p[1] + z], "green_sphagnum_moss_block");
            }
            tree(site, [p[0], y, p[1]], 7 + n as i32 % 2, "pink_cherry_blossoms");
        }
    }
}

/// Rice in flooded terraces where the land about the town is flat, and past
/// it the woods that close it: bamboo in groves, a pine, a cherry tree.
fn paddies(site: &mut Site, cut: &mut Cut, ask: &Ask, cols: &[[i32; 2]], centre: [i32; 2]) -> Vec<([i32; 2], i32)> {
    let l = Site { seed: site.seed, ..Site::default() };
    let mut floors = Vec::new();
    for c in cols {
        if let Some(k) = cut.index(c[0], c[1]) {
            cut.taken[k] = true;
        }
    }
    // Each looked for beside what stands, or beside another: they lie in
    // terraces.
    let mut banks: Vec<[i32; 4]> = Vec::new();
    for n in 0..(ask.houses / 3).min(14) as i32 {
        let size = [11 + (l.chance([n, 0, 0], 770) * 6.0) as i32, 9 + (l.chance([n, 1, 0], 770) * 5.0) as i32];
        let mut best: Option<(f64, [i32; 4])> = None;
        for [x, z] in cut.cols().filter(|c| (c[0] + c[1]).rem_euclid(2) == 0) {
            let r = [x, z, x + size[0] - 1, z + size[1] - 1];
            let far = (((r[0] + r[2]) / 2 - centre[0]) as f64).hypot(((r[1] + r[3]) / 2 - centre[1]) as f64);
            let beside = banks.iter().any(|b| r[0] <= b[2] + 1 && r[2] >= b[0] - 1 && r[1] <= b[3] + 1 && r[3] >= b[1] - 1);
            let score = far / 40.0 - if beside { 0.7 } else { 0.0 } + l.chance([x, 0, z], 771) * 0.2;
            if best.as_ref().is_some_and(|b| score >= b.0) || !cut.vacant([r[0] - 1, r[1] - 1, r[2] + 1, r[3] + 1]) && !(beside && cut.vacant(r)) || cut.fall(r) > 16 {
                continue;
            }
            best = Some((score, r));
        }
        let Some((_, r)) = best else { break };
        cut.take(r);
        banks.push(r);
        let mut all: Vec<i32> = (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))).map(|(x, z)| cut.land.floor[cut.index(x, z).unwrap()]).collect();
        all.sort_unstable();
        let g = all[all.len() / 3];
        let ripe = l.chance([n, 2, 0], 770);
        for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
            let rim = x == r[0] || x == r[2] || z == r[1] || z == r[3];
            floors.push(([x, z], g));
            for y in all[0] - 2..g - 1 {
                site.fill([x, y, z], DIRT);
            }
            if rim {
                site.put([x, g - 1, z], "minecraft:grass_block[snowy=false]");
                if l.chance([x, 0, z], 772) < 0.25 {
                    site.fill([x, g, z], "common_meadow_grass[layers=2]");
                }
            } else if (x - r[0]) % 3 == 0 {
                site.put([x, g - 1, z], "minecraft:water[level=0]");
            } else {
                site.put([x, g - 1, z], "minecraft:mud");
                if l.chance([x, 1, z], 772) < 0.93 {
                    site.fill([x, g, z], format!("rice[age={},layers=8]", if ripe < 0.4 { 7 } else { 4 }));
                }
            }
        }
    }
    let town: Vec<[i32; 4]> = banks;
    for [x, z] in cut.cols() {
        let k = cut.index(x, z).unwrap();
        if cut.taken[k] || cut.land.uses[k] != Use::Free {
            continue;
        }
        let near = |by: i32| (-by..=by).any(|a| (-by..=by).any(|b| cut.built(x + a, z + b) || cut.usage(x + a, z + b).road()));
        let shade = town.iter().any(|r| x >= r[0] - 4 && x <= r[2] + 4 && z >= r[1] - 4 && z <= r[3] + 4);
        let y = cut.land.floor[k];
        let c = l.chance([x, 0, z], 773);
        let grove = l.patch([x, 0, z], 13.0, 774);
        if grove > 0.64 && c < 0.3 && near(14) && !near(3) && !shade {
            bamboo(site, [x, y, z]);
        } else if c < 0.012 && near(16) && !near(4) && !shade && grove < 0.6 && (-6..=6).all(|a| (-6..=6).all(|b| (a, b) == (0, 0) || l.chance([x + a, 0, z + b], 773) > c)) {
            let k = l.chance([x, 1, z], 773);
            if k < 0.35 { pine(site, [x, y, z], 8 + (k * 14.0) as i32) } else { tree(site, [x, y, z], 7 + (k * 5.0) as i32, ["pink_cherry_blossoms", "dark_deciduous_leaves", "autumnal_maple_leaves"][(k * 97.0) as usize % 3]) }
        } else if c > 0.25 && near(12) {
            // Meadow, high in places, trodden low by the lanes.
            let m = l.patch([x, 1, z], 7.0, 775);
            let high = ((m - 0.3) * 12.0) as i32 + i32::from(near(2)) * -2;
            if high > 0 {
                site.fill([x, y, z], format!("{}[layers={}]", if l.patch([x, 2, z], 9.0, 776) > 0.5 { "lush_grass" } else { "common_meadow_grass" }, high.min(6)));
            }
        }
    }
    floors
}

#[cfg(test)]
mod tests {
    use super::super::town::trial as land;
    use super::*;

    #[test]
    fn a_japanese_town_stands_by_its_lanes() {
        for seed in 1..4 {
            let ask = Ask { seed, houses: 40, wealth: 0.5, slope: 5 };
            let t = japanese_town_on(land(), &ask);
            assert!(t.lots.len() > 34, "{} lots", t.lots.len());
            let land = land();
            let road = |x: i32, z: i32| land.uses[((z - land.at[1]) * land.size[0] + x - land.at[0]) as usize].road();
            let mut all = std::collections::BTreeSet::new();
            for l in &t.lots {
                assert!((l.rect[0]..=l.rect[2]).all(|x| (l.rect[1]..=l.rect[3]).all(|z| !road(x, z) && all.insert((x, z)))), "{:?} on a lane or on another", l.rect);
            }
            assert!(t.lots.iter().any(|l| l.kind == "shrine") && t.lots.iter().filter(|l| l.kind == "house_in_its_garden").count() > 1);
        }
    }
}
