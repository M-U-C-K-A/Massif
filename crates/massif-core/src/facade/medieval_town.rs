//! A medieval town along the lanes of the village generator: houses wall to
//! wall on the main street and round the square, jettied over it, arches by
//! the market; looser towards the edge, each house in its garden; and round
//! it the strips of its fields. Its church, its hall and its watch tower are
//! of the same stone and timber.

use super::cells::Cells;
use super::desert::side;
use super::homes::{Home, RULE, plain_plan};
use super::medieval_works::{church, cross, hall, stall, watch, well};
use super::rue::tree;
use super::street::{chalk, ochre};
use super::town::{Ask, Cut, Land, Lot, Town, Use, Want};
use super::{Dir, Site, Wall};
use std::collections::BTreeSet;

const DIRT: &str = "minecraft:dirt";
const GRASS: &str = "minecraft:grass_block[snowy=false]";

fn cols(r: [i32; 4]) -> impl Iterator<Item = [i32; 2]> {
    (r[0]..=r[2]).flat_map(move |x| (r[1]..=r[3]).map(move |z| [x, z]))
}

fn grown(r: [i32; 4], n: i32) -> [i32; 4] {
    [r[0] - n, r[1] - n, r[2] + n, r[3] + n]
}

/// The town of `ask` on `land`.
pub fn medieval_town_on(land: Land, ask: &Ask) -> Town {
    let seed = ask.seed;
    let mut site = Site { seed, ..Site::default() };
    let l = Site { seed, ..Site::default() };
    let mut cut = Cut::new(land, seed);
    let mut lots: Vec<Lot> = Vec::new();
    // What all of them built: by the square, but for the watch.
    let works: [(&str, i32, i32, usize, f64); 3] = [("church", 17, 35, 8, 1.6), ("town_hall", 19, 13, 14, 2.4), ("watch_tower", 9, 9, 18, 0.5)];
    let floor = |cut: &Cut, p: [i32; 2]| (cut.eighths(p[0], p[1]) + 4).div_euclid(8);
    for (n, &(kind, wide, deep, least, near)) in works.iter().enumerate() {
        if ask.houses < least || ask.poor() && kind != "church" {
            continue;
        }
        // (Its buttresses and steps keep clear of the lane.)
        let spare = if kind == "town_hall" { 0 } else { 1 };
        for slope in [2, 4] {
            let want = Want { wide: &[wide + 2 * spare], deep: &[deep + 2 * spare], front: 0.4, apart: spare, slope, near, shared: 0.0 };
            let Some((r, front)) = cut.find(&want, 900 + n as u64) else { continue };
            let rect = grown(r, -spare);
            let f = side(rect, front);
            let p = f.at(wide / 2, 0, 1);
            if !cut.open([p[0], p[2]], front, 6) {
                continue;
            }
            let g = floor(&cut, [p[0], p[2]]);
            cut.take(rect);
            lots.push(Lot { rect, front, kind, wealth: 2, ground: g });
            break;
        }
    }
    let mut homes: Vec<(usize, Home)> = Vec::new();
    let (mut missed, mut n) = (0, 0);
    let mut last = 9;
    while homes.len() < ask.houses && missed < 14 {
        n += 1;
        let c = |k: u64| l.chance([n, 0, 0], k);
        let t = homes.len() as f64 / ask.houses.max(1) as f64;
        // In rows by the square and the street, each in its garden past them.
        let row = t < 0.62 && missed < 5 || missed > 9;
        let means = (ask.wealth * 1.1 + 0.25 - 0.55 * t + (c(800) - 0.5) * 0.7 + 0.45 * ask.lean()).clamp(0.0, 1.0);
        let wealth = 1.0 + (means * 2.0) as f32;
        let ch = if row && wealth >= 1.75 { 6 } else { 5 };
        // Cells across, deep, and how wide each is, walls in.
        let across = [[2, 6], [3, 5], [2, 7], [3, 6], [2, 5], [4, 5]][(c(801) * if wealth > 1.9 { 5.99 } else { 2.99 }) as usize];
        let deep = [[2, 7], [2, 6], [3, 5], [3, 6]][(c(802) * 3.99) as usize];
        // (A cottage has a room or two.)
        let (across, deep) = if ask.poor() && wealth < 1.75 { ([[2, 5], [2, 6], [3, 5]][(c(801) * 2.99) as usize], [[2, 5], [2, 6]][(c(802) * 1.99) as usize]) } else { (across, deep) };
        let size = |a: [i32; 2]| a[0] * (a[1] - 1) + 1;
        let (mut across, deep) = (if missed > 7 { [2, 5] } else { across }, if missed > 7 { [2, 6] } else { deep });
        if !row && across[0] == 4 {
            across = [3, 5];
        }
        let (w, d) = (size(across), size(deep));
        let want = Want { wide: &[w], deep: &[d], front: if missed > 3 || !row { 0.3 } else { 0.6 }, apart: if row { 0 } else { 4 }, slope: ask.slope.min(if row { 4 } else { 3 }), near: if row { 1.9 } else { 1.3 }, shared: if row { 2.1 } else { 0.0 } };
        let Some((mut r, front)) = cut.find(&want, n as u64 + 1) else {
            missed += 1;
            continue;
        };
        if !row {
            // (A strip of garden before it, where there is room.)
            let s = front.back().step();
            let to = [r[0] + 2 * s[0], r[1] + 2 * s[1], r[2] + 2 * s[0], r[3] + 2 * s[1]];
            if cut.vacant(to) {
                r = to;
            }
        }
        let f = side(r, front);
        let on_square = (0..w).filter(|&i| (1..5).any(|d| { let p = f.at(i, 0, d); cut.usage(p[0], p[2]) == Use::Square })).count() as i32 * 2 > w;
        let arcade = row && ch == 6 && w >= 9 && (on_square && c(803) < 0.8 || c(803) < if ask.rich() { 0.45 } else { 0.12 });
        let storeys = if ask.poor() { if wealth >= 1.5 || c(804) < 0.12 { 2 } else { 1 } } else if ask.rich() { if row && c(804) < 0.8 || c(804) < 0.25 { 3 } else { 2 } } else if row { if wealth >= 1.9 && c(804) < 0.55 { 3 } else { 2 } } else if wealth < 1.5 && c(804) < 0.6 { 1 } else { 2 };
        let mut at = plain_plan([across[0], deep[0]], storeys, arcade);
        // Out of the rows, a wing at the back of one in three: a cell less of
        // the plan's far corner.
        if !row && c(805) < 0.6 && across[0] > 1 {
            at.retain(|q, _| !(q[2] == deep[0] - 1 && q[0] == if c(806) < 0.5 { 0 } else { across[0] - 1 }));
            for x in 0..across[0] {
                if storeys > 1 {
                    at.remove(&[x, storeys - 1, deep[0] - 1]);
                }
            }
        }
        // No two neighbours of one plaster.
        let mut s = seed.wrapping_mul(0x9e37_79b9).wrapping_add(n as u64 * 7919);
        while s % 4 == last {
            s = s.wrapping_add(2741);
        }
        let cells = Cells { at, size: [across[1], ch, deep[1]], style: 1, wealth, jetty: true, dormer: !ask.poor(), stone: false, seed: s, rule: RULE };
        let mut home = Home::on(cells, r, front, 0, 0);
        let p = home.door();
        let g = floor(&cut, p);
        home.origin[1] = g - 1;
        if !cut.open(p, front, 7) {
            missed += 1;
            continue;
        }
        last = s % 4;
        cut.take(r);
        lots.push(Lot { rect: r, front, kind: "house", wealth: (wealth - 1.0).round() as i32, ground: g });
        homes.push((lots.len() - 1, home));
        missed = 0;
    }
    let mut doors: Vec<([i32; 2], Dir, i32)> = homes.iter().map(|(k, h)| (h.door(), lots[*k].front, lots[*k].ground)).collect();
    doors.extend(lots.iter().filter(|l| l.kind != "house").map(|l| { let f = side(l.rect, l.front); let p = f.at(f.width / 2, 0, 1); ([p[0], p[2]], l.front, l.ground) }));
    cut.join(&doors);
    cut.forget(&lots.iter().map(|l| (l.rect, l.front)).collect::<Vec<_>>());
    cut.grade(&doors);
    // Each knows its neighbours only now.
    for (k, h) in &mut homes {
        let lot = &lots[*k];
        h.cells.rule |= cut.sides(lot.rect, lot.front);
        h.foundation = (lot.ground - cut.lowest(lot.rect)).clamp(0, 8) + 1;
    }
    let street = |x: i32, z: i32| cut.street(x, z);
    for lot in &lots {
        match lot.kind {
            "church" => church(&mut site, lot.rect, lot.front, lot.ground, &ochre()),
            "town_hall" => hall(&mut site, lot.rect, lot.front, lot.ground, &chalk(), &street),
            "watch_tower" => watch(&mut site, lot.rect, lot.front, lot.ground, &ochre()),
            _ => continue,
        }
        let low = cut.lowest(lot.rect);
        for [x, z] in cols(lot.rect) {
            for y in low - 1..lot.ground {
                site.fill([x, y, z], ochre().foot);
            }
        }
    }
    let mut own: BTreeSet<[i32; 3]> = BTreeSet::new();
    for (_, h) in &homes {
        for (p, s) in h.blocks() {
            own.insert(p);
            site.blocks.insert(p, s);
        }
    }
    let paved = pave(&mut site, &cut, ask.lean());
    market(&mut site, &cut, &lots);
    let mut floors: Vec<([i32; 2], i32)> = paved.iter().map(|&[x, z]| { let (y, part) = street(x, z); ([x, z], y - i32::from(part < 8)) }).collect();
    floors.extend(cut.banks.iter().copied());
    for l in &lots {
        floors.extend(cols(l.rect).map(|c| (c, l.ground)));
    }
    for &[x, z] in &paved {
        let k = cut.index(x, z).unwrap();
        cut.taken[k] = true;
    }
    along(&mut site, &cut, &lots, &homes);
    let mut order: Vec<usize> = (0..homes.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(k));
    for k in order {
        let lot = &lots[homes[k].0];
        floors.extend(garden(&mut site, &mut cut, lot, if ask.poor() { 0.0 } else if ask.rich() { 0.95 } else { 0.4 }));
    }
    fields(&mut site, &mut cut, ask);
    outside(&mut site, &cut);
    site.settle();
    for p in own {
        site.blocks.remove(&p);
    }
    Town { site, lots, floors, homes: super::town::drawn_in_order(homes.into_iter().map(|h| h.1).collect()) }
}

/// Its lanes: setts by the square and on the main street, that go to earth
/// and gravel towards its edge; and the strip of ground before its doors.
fn pave(site: &mut Site, cut: &Cut, lean: f64) -> Vec<[i32; 2]> {
    let c = cut.land.centre;
    let l = Site { seed: site.seed, ..Site::default() };
    let near = |x: i32, z: i32| Dir::ALL.iter().any(|d| (1..3).any(|n| cut.built(x + n * d.step()[0], z + n * d.step()[1])));
    let all: Vec<[i32; 2]> = cut.cols().filter(|&[x, z]| !cut.built(x, z) && (cut.usage(x, z).road() || cut.usage(x, z) == Use::Free && near(x, z))).collect();
    for &[x, z] in &all {
        let (y, part) = cut.street(x, z);
        let of = cut.usage(x, z);
        let far = ((x - c[0]) as f64).hypot((z - c[1]) as f64);
        // How much of it is laid with stone.
        let laid = match of { Use::Square => 2.0, Use::Main => 1.7 - far / 80.0, Use::Lane => 1.35 - far / 60.0, _ => 0.6 - far / 70.0 } + (l.patch([x, 0, z], 4.0, 820) - 0.5) * 0.9 + lean * if of == Use::Free { 0.3 } else { 0.9 };
        let edge = Dir::ALL.iter().any(|d| !cut.usage(x + d.step()[0], z + d.step()[1]).road() && !cut.built(x + d.step()[0], z + d.step()[1]));
        let (wear, speck) = (l.patch([x, 0, z], 3.5, 41), l.chance([x, 0, z], 44));
        let steep = Dir::ALL.iter().any(|d| cut.eighths(x + d.step()[0], z + d.step()[1]) < cut.eighths(x, z));
        let kind = if laid - if edge { 0.35 } else { 0.0 } > 0.55 || steep && of.road() && laid > 0.2 {
            if wear + speck * 0.16 < 0.3 { "gray_limestone_cobble" } else if wear + speck * 0.16 < 0.86 { "dark_gray_limestone_cobble" } else { "dirty_dark_gray_limestone_cobble" }
        } else if of.road() {
            if speck + wear * 0.5 < 0.55 { "gravel" } else { "loamy_dirt" }
        } else if laid > 0.35 {
            "loamy_dirt"
        } else {
            "grass"
        };
        let low = Dir::ALL.iter().map(|d| cut.eighths(x + d.step()[0], z + d.step()[1])).min().unwrap().min(cut.eighths(x, z)).div_euclid(8);
        let whole = match kind { "gravel" => "minecraft:gravel".to_owned(), "grass" => GRASS.to_owned(), "loamy_dirt" if !of.road() => "minecraft:coarse_dirt".to_owned(), "loamy_dirt" => "loamy_dirt_slab[layers=8,type=bottom]".to_owned(), k => format!("{k}s") };
        if part < 8 {
            let k = if kind.contains("cobble") { kind } else { "loamy_dirt" };
            site.fill([x, y - 1, z], format!("{k}_slab[layers={part},type=bottom]"));
        } else {
            site.fill([x, y - 1, z], whole);
        }
        for u in (low - 2).min(y - 2)..y - 1 {
            site.fill([x, u, z], DIRT);
        }
        // Tufts at the foot of the walls and at the lanes' edges.
        let foot = Dir::ALL.iter().any(|d| cut.built(x + d.step()[0], z + d.step()[1]));
        let damp = l.patch([x, 0, z], 5.0, 50);
        if l.chance([x, 1, z], 51) < if of == Use::Square { 0.0 } else if kind == "grass" { 0.5 } else if foot && !of.road() { 0.5 * damp } else { 0.05 * damp } {
            let plants = ["lush_grass", "common_meadow_grass", "thick_fern", "wild_daisy", "dead_grass"];
            site.fill([x, y, z], format!("{}[layers={part}]", plants[(l.patch([x, 0, z], 4.0, 52) * 6.9) as usize % 5]));
        }
    }
    all
}

/// The square: the cross in its middle, the well, stalls in rows with the
/// ways through left open.
fn market(site: &mut Site, cut: &Cut, lots: &[Lot]) {
    let c = cut.land.centre;
    let l = Site { seed: site.seed, ..Site::default() };
    let free = |r: [i32; 4], used: &[[i32; 4]], gap: i32| cols(r).all(|[x, z]| cut.usage(x, z) == Use::Square && !cut.built(x, z)) && used.iter().all(|u| r[0] > u[2] + gap || r[2] < u[0] - gap || r[1] > u[3] + gap || r[3] < u[1] - gap);
    let level = |r: [i32; 4]| { let ys: Vec<i32> = cols(r).map(|[x, z]| cut.street(x, z).0).collect(); (*ys.iter().max().unwrap(), ys.iter().max().unwrap() - ys.iter().min().unwrap()) };
    // (The way to the church and the hall is left clear.)
    let mut used: Vec<[i32; 4]> = lots.iter().filter(|l| l.kind != "house").map(|l| {
        let w = side(l.rect, l.front);
        let (a, b) = (w.at(w.width / 2 - 3, 0, 1), w.at(w.width / 2 + 3, 0, 9));
        [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])]
    }).collect();
    let mut spots: Vec<[i32; 2]> = cut.cols().filter(|&[x, z]| cut.usage(x, z) == Use::Square).collect();
    spots.sort_by_key(|p| (p[0] - c[0]).pow(2) + (p[1] - c[1]).pow(2));
    if let Some(&p) = spots.iter().find(|p| free(grown([p[0], p[1], p[0], p[1]], 4), &used, 0) && level(grown([p[0], p[1], p[0], p[1]], 3)).1 == 0) {
        cross(site, [p[0], level([p[0], p[1], p[0], p[1]]).0, p[1]]);
        used.push(grown([p[0], p[1], p[0], p[1]], 3));
    }
    if let Some(&p) = spots.iter().rev().find(|p| free(grown([p[0], p[1], p[0], p[1]], 3), &used, 1)) {
        well(site, [p[0], cut.street(p[0], p[1]).0, p[1]]);
        used.push(grown([p[0], p[1], p[0], p[1]], 2));
    }
    let cloths = [["red_canvas", "white_canvas"], ["yellow_canvas", "white_canvas"], ["blue_canvas", "white_canvas"], ["green_canvas", "yellow_canvas"], ["brown_canvas", "white_canvas"]];
    let mut stalls = 0;
    // Two rows, back to back or face to face across the square.
    for d in [5, -8, 10, -13] {
        for i in -12..=12i32 {
            let w = Wall { left: [c[0] + i, c[1] + d], out: if d > 0 { Dir::North } else { Dir::South }, width: 5 };
            let (a, b) = (w.at(-1, 0, 2), w.at(5, 0, -3));
            let r = [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])];
            let y = level(r).0;
            if stalls >= 7 || !free(r, &used, 0) || level(r).1 > 1 || l.chance([i, d, 0], 830) < 0.4 {
                continue;
            }
            stall(site, &w, y, cloths[stalls % 5]);
            // (On ground made up to a level.)
            for [x, z] in cols(r) {
                if site.blocks.contains_key(&[x, y, z]) {
                    site.fill([x, y - 1, z], "gray_limestone_cobbles");
                    if site.blocks[&[x, y - 1, z]].contains("_slab[") {
                        site.put([x, y - 1, z], "gray_limestone_cobbles");
                    }
                }
            }
            used.push(r);
            stalls += 1;
        }
    }
}

/// Along the houses: signs over the shops, ivy, barrels, benches, a cart.
fn along(site: &mut Site, cut: &Cut, lots: &[Lot], homes: &[(usize, Home)]) {
    let l = Site { seed: site.seed, ..Site::default() };
    for (k, h) in homes {
        let lot = &lots[*k];
        let w = side(lot.rect, lot.front);
        let door = h.door();
        let c = l.chance([lot.rect[0], 0, lot.rect[1]], 840);
        for i in [0, 1, w.width - 2, w.width - 1] {
            let p = w.at(i, 0, 1);
            let far = (p[0] - door[0]).abs() + (p[2] - door[1]).abs();
            let (y, part) = cut.street(p[0], p[2]);
            if far < 2 || part < 8 || cut.built(p[0], p[2]) || site.blocks.contains_key(&[p[0], y, p[2]]) && !site.blocks[&[p[0], y, p[2]]].contains("layers=") {
                continue;
            }
            let q = l.chance([p[0], 0, p[2]], 841);
            let what = if q < 0.16 { "tall_barrel[half=lower,open=false]".to_owned() } else if q < 0.3 { format!("small_bench[facing={},offset_toggle=false,shape=one]", lot.front.name()) } else if q < 0.42 { format!("small_barrels[facing={},toggle=1]", lot.front.name()) } else if q < 0.5 { "minecraft:potted_poppy".to_owned() } else { continue };
            site.put([p[0], y, p[2]], what);
        }
        if c < 0.45 {
            let i = if door[0] == w.at(1, 0, 1)[0] && door[1] == w.at(1, 0, 1)[2] { w.width - 2 } else { 1 };
            w.climb(site, if c < 0.3 { "thick_ivy" } else { "white_clematis_vine" }, i, lot.ground, 8, 2);
        }
    }
}

/// The ground behind and beside a house closed as its garden: a fence or a
/// low wall (`walls`: how often), beds of vegetables, a tree, what is kept outside.
fn garden(site: &mut Site, cut: &mut Cut, lot: &Lot, walls: f64) -> Vec<([i32; 2], i32)> {
    let l = Site { seed: site.seed, ..Site::default() };
    let c = |k: u64| l.chance([lot.rect[0], 0, lot.rect[1]], k);
    let free = |cut: &Cut, x: i32, z: i32| cut.usage(x, z) == Use::Free && cut.index(x, z).is_some_and(|k| !cut.taken[k]);
    // Out from each side but its front, as far as it is free.
    let mut r = lot.rect;
    for (d, most) in [(lot.front.back(), 7 + (c(850) * 5.0) as i32), (lot.front.left(), 5), (lot.front.right(), 5)] {
        for _ in 0..most {
            let mut to = r;
            let s = d.step();
            for a in 0..2 {
                if s[a] < 0 { to[a] -= 1 } else if s[a] > 0 { to[a + 2] += 1 }
            }
            let new: Vec<[i32; 2]> = cols(to).filter(|p| !(p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3])).collect();
            // (What was trodden round a house is its garden's edge.)
            if new.iter().filter(|p| free(cut, p[0], p[1])).count() * 10 < new.len() * 7 || new.iter().any(|p| cut.usage(p[0], p[1]).road()) {
                break;
            }
            r = to;
        }
    }
    let mine: BTreeSet<[i32; 2]> = cols(r).filter(|p| free(cut, p[0], p[1])).collect();
    if mine.len() < 30 {
        return Vec::new();
    }
    for p in &mine {
        let k = cut.index(p[0], p[1]).unwrap();
        cut.taken[k] = true;
    }
    let floor = |p: [i32; 2]| cut.land.floor[cut.index(p[0], p[1]).unwrap()];
    let rim = |p: &[i32; 2]| Dir::ALL.iter().any(|d| { let q = [p[0] + d.step()[0], p[1] + d.step()[1]]; !mine.contains(&q) && !cut.built(q[0], q[1]) });
    let walled = c(851) < walls;
    let edge: BTreeSet<[i32; 2]> = mine.iter().filter(|p| rim(p)).copied().collect();
    for p in &edge {
        let y = floor(*p);
        if l.chance([p[0], 0, p[1]], 852) < 0.04 {
            continue;
        }
        if walled {
            let s = if l.patch([p[0], 0, p[1]], 3.0, 853) > 0.5 { "dirty_dark_gray_limestone_cobbles" } else { "weathered_limestone_brick" };
            site.put([p[0], y, p[1]], s);
            site.put([p[0], y - 1, p[1]], s);
            site.put([p[0], y + 1, p[1]], "light_limestone_brick_slab[layers=2,type=bottom]");
        } else {
            let to = |d: Dir| if edge.contains(&[p[0] + d.step()[0], p[1] + d.step()[1]]) { "true" } else { "false" };
            site.put([p[0], y, p[1]], format!("minecraft:spruce_fence[east={},north={},south={},waterlogged=false,west={}]", to(Dir::East), to(Dir::North), to(Dir::South), to(Dir::West)));
        }
    }
    // Beds in rows along the house's back, a walk between them.
    let kinds = ["cabbage[age=7,layers=8]", "minecraft:carrots[age=7]", "minecraft:potatoes[age=7]", "minecraft:beetroots[age=3]", "heirloom_wheat_crops[age=7,layers=8]", "wild_daisy[layers=8]"];
    let across = lot.front.right().step();
    let mut trees = 0;
    for &p in mine.iter().filter(|p| !edge.contains(*p)) {
        let y = floor(p);
        let (u, v) = (p[0] * across[0] + p[1] * across[1], p[0] * lot.front.step()[0] + p[1] * lot.front.step()[1]);
        let by_wall = Dir::ALL.iter().any(|d| cut.built(p[0] + d.step()[0], p[1] + d.step()[1]) && !mine.contains(&[p[0] + d.step()[0], p[1] + d.step()[1]]));
        let q = l.chance([p[0], 0, p[1]], 854);
        let bed = l.patch([p[0].div_euclid(7), 0, p[1].div_euclid(7)], 1.0, 855);
        if by_wall {
            if q < 0.12 {
                site.fill([p[0], y, p[1]], ["tall_barrel[half=lower,open=false]", "stack_of_firewood[facing=south,toggle=1]", "hay_bundle[facing=south,toggle=1]", "large_wooden_bucket[facing=south,offset_toggle=false,toggle=1]"][(q * 33.0) as usize % 4]);
            }
        } else if bed < 0.62 && v.rem_euclid(3) != 0 && u.rem_euclid(8) != 0 {
            site.put([p[0], y - 1, p[1]], "minecraft:farmland[moisture=7]");
            let kind = kinds[(l.chance([v.div_euclid(3), 0, u.div_euclid(8)], 856) * 6.0) as usize % 6];
            if q > 0.08 {
                site.fill([p[0], y, p[1]], kind);
            }
        } else if bed >= 0.62 && trees < 2 && q > 0.93 && mine.contains(&[p[0] + 2, p[1]]) && mine.contains(&[p[0] - 2, p[1]]) {
            trees += 1;
            tree(site, [p[0], y, p[1]], 6 + (q * 100.0) as i32 % 3, ["apple_tree_leaves", "pear_tree_leaves"][usize::from(c(857) < 0.5)]);
        } else if q < 0.45 {
            site.fill([p[0], y, p[1]], format!("{}[layers={}]", ["lush_grass", "common_meadow_grass", "oxeye_daisy", "poppy"][(q * 60.0) as usize % 4], 3 + (q * 90.0) as i32 % 4));
        }
    }
    Vec::new()
}

/// Its fields: long strips under one crop each, side by side, banks of
/// grass between them, where the land about the town is even enough.
fn fields(site: &mut Site, cut: &mut Cut, ask: &Ask) {
    let l = Site { seed: site.seed, ..Site::default() };
    let centre = cut.land.centre;
    let mut laid: Vec<[i32; 4]> = Vec::new();
    for n in 0..(ask.houses / 4).clamp(2, 14) as i32 {
        let q = |k: i32| l.chance([n, k, 0], 860);
        let (long, wide) = (20 + (q(0) * 12.0) as i32, 13 + (q(1) * 8.0) as i32);
        let size = if q(2) < 0.5 { [long, wide] } else { [wide, long] };
        let mut best: Option<(f64, [i32; 4])> = None;
        for [x, z] in cut.cols().filter(|c| c[0] % 2 == 0 && c[1] % 2 == 0) {
            let r = [x, z, x + size[0] - 1, z + size[1] - 1];
            let far = (((r[0] + r[2]) / 2 - centre[0]) as f64).hypot(((r[1] + r[3]) / 2 - centre[1]) as f64);
            let beside = laid.iter().any(|b| r[0] <= b[2] + 3 && r[2] >= b[0] - 3 && r[1] <= b[3] + 3 && r[3] >= b[1] - 3);
            let score = far / 40.0 - if beside { 0.35 } else { 0.0 } + l.chance([x, 0, z], 861) * 0.25;
            if best.as_ref().is_some_and(|b| score >= b.0) || cut.fall(r) > 32 || !cut.vacant(grown(r, 1)) {
                continue;
            }
            best = Some((score, r));
        }
        let Some((_, r)) = best else { break };
        cut.take(r);
        laid.push(r);
        let along = size[0] > size[1];
        let crops = ["wheat[age=7,layers=8]", "wheat[age=6,layers=8]", "barley[age=7,layers=8]", "wheat[age=4,layers=8]", "cabbage[age=7,layers=8]", ""];
        for [x, z] in cols(r) {
            let y = cut.land.floor[cut.index(x, z).unwrap()];
            let across = if along { z - r[1] } else { x - r[0] };
            let strip = across.div_euclid(6);
            let kind = crops[(l.chance([n, strip, 1], 862) * 6.0) as usize % 6];
            if across.rem_euclid(6) == 5 {
                if l.chance([x, 0, z], 863) < 0.6 {
                    site.fill([x, y, z], "common_meadow_grass[layers=3]");
                }
                continue;
            }
            site.put([x, y - 1, z], "minecraft:farmland[moisture=7]");
            if !kind.is_empty() && l.chance([x, 0, z], 863) < 0.95 {
                site.fill([x, y, z], kind);
            } else if kind.is_empty() && l.chance([x, 0, z], 863) < 0.04 {
                site.put([x, y - 1, z], "minecraft:coarse_dirt");
                site.fill([x, y, z], "hay_bundle[facing=south,toggle=2]");
            }
        }
    }
}

/// Meadow and trees past its last gardens, thinner with each step away.
fn outside(site: &mut Site, cut: &Cut) {
    let l = Site { seed: site.seed, ..Site::default() };
    let built: Vec<[i32; 2]> = cut.cols().filter(|c| cut.built(c[0], c[1]) && c[0] % 3 == 0 && c[1] % 3 == 0).collect();
    for [x, z] in cut.cols() {
        let k = cut.index(x, z).unwrap();
        if cut.taken[k] || cut.land.uses[k] != Use::Free {
            continue;
        }
        let far = built.iter().map(|b| (b[0] - x).abs().max((b[1] - z).abs())).min().unwrap_or(99);
        if far > 20 {
            continue;
        }
        let y = cut.land.floor[k];
        let c = l.chance([x, 0, z], 870);
        let fade = 1.0 - far as f64 / 21.0;
        let road = (-4..=4).any(|a| (-4..=4).any(|b| cut.usage(x + a, z + b).road()));
        if far > 4 && !road && c < 0.010 && (-5..=5).all(|a| (-5..=5).all(|b| (a, b) == (0, 0) || l.chance([x + a, 0, z + b], 870) > c)) {
            tree(site, [x, y, z], 8 + (c * 700.0) as i32, ["horse_chestnut_leaves", "beech_tree_leaves", "apple_tree_leaves"][(c * 9000.0) as usize % 3]);
        } else if l.chance([x, 1, z], 870) < 0.5 * fade {
            let m = l.patch([x, 1, z], 7.0, 871);
            let of = if l.chance([x, 2, z], 870) < 0.06 { ["oxeye_daisy", "poppy"][usize::from(m > 0.5)] } else if l.patch([x, 2, z], 9.0, 872) > 0.5 { "lush_grass" } else { "common_meadow_grass" };
            site.fill([x, y, z], format!("{of}[layers={}]", 2 + (m * 5.0) as i32));
        }
    }
}
