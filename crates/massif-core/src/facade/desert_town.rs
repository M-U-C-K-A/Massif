//! A desert town along the lanes of the village generator: closed houses wall
//! to wall, a market with its well, a caravanserai by it when the town is
//! large enough, rooms, arches and cloths over the lanes, palms and cactus
//! where it ends. Nothing green but those.

use super::cells::Cells;
use super::desert::{BROWN, CLOTHS, OCHRE, RED, palm, shaft, side, slab};
use super::homes::{Home, RULE, WIND, closed_plan};
use super::desert_scene::{along_the_walls, awning_between, buttress, khan, sabat, stall, well};
use super::town::{Ask, Cut, Land, Lot, Town, Use, Want};
use super::{Dir, Site, Wall};
use std::collections::BTreeSet;

/// The town of `ask` on `land`.
pub fn desert_town_on(land: Land, ask: &Ask) -> Town {
    let seed = ask.seed;
    let mut site = Site { seed, ..Site::default() };
    let l = Site { seed, ..Site::default() };
    let mut cut = Cut::new(land, seed);
    let centre = cut.land.centre;
    let mut lots: Vec<Lot> = Vec::new();
    let mut houses: Vec<(usize, Home)> = Vec::new();
    let mut inn = None;
    // The caravanserai, by the square or the road that leads to it.
    if ask.houses >= 16 && !ask.poor() {
        for (wide, deep) in [(18, 31), (31, 18)] {
            let want = Want { wide: &[wide + 4], deep: &[deep + 4], front: 0.55, apart: 0, slope: 3, near: 1.2, shared: 0.0 };
            if let Some((r, front)) = cut.find(&want, 1) {
                let lot = [r[0] + 2, r[1] + 2, r[2] - 2, r[3] - 2];
                let gate = side(lot, front).at(side(lot, front).width / 2, 0, 3);
                if !cut.open([gate[0], gate[2]], front, 6) {
                    continue;
                }
                cut.take(r);
                let g = cut.street(gate[0], gate[2]).0;
                inn = Some((lot, g, front));
                lots.push(Lot { rect: r, front, kind: "caravanserai", wealth: 2, ground: g });
                break;
            }
        }
    }
    // What is left of a house's lot beside its plan.
    let mut strips: Vec<([i32; 4], usize, Dir)> = Vec::new();
    let mut missed = 0;
    let mut n = 0;
    while houses.len() < ask.houses && missed < 12 {
        n += 1;
        let c = |k: u64| l.chance([n, 0, 0], k);
        // Who lives there: those who can pay, near the square.
        let t = houses.len() as f64 / ask.houses.max(1) as f64;
        let means = ask.wealth * 1.1 - 0.3 * t + (c(710) - 0.5) * 0.7 + 0.35 * ask.lean();
        let wealth = if missed > 4 { i32::from(ask.rich()) } else if means > 0.6 { 2 } else { i32::from(means > 0.22) };
        let at = |k: u64, of: [i32; 2]| of[0] + (c(k) * (of[1] - of[0] + 1) as f64) as i32;
        let (w, d) = if missed > 6 { (9, 9) } else if wealth == 2 { (at(711, [16, 20]), at(712, [16, 20])) } else if ask.poor() { (at(711, [9, 13]), at(712, [9, 13])) } else { (at(711, [9, 16]), at(712, [11, 16])) };
        let small = [w, 9.max(w - 4)];
        let want = Want { wide: if wealth == 2 { &small[..1] } else { &small }, deep: &[d, d - 2], front: if missed > 3 { 0.3 } else { 0.55 }, apart: 0, slope: ask.slope.min(5), near: 1.9, shared: 1.9 };
        let Some((r, front)) = cut.find(&want, n as u64 + 1) else {
            missed += 1;
            continue;
        };
        let whole = cut.close(r, front, 5, 23);
        let Some((r, cells, size)) = cut.fitted(whole, front, 5..=6) else {
            missed += 1;
            continue;
        };
        let house = seed.wrapping_mul(0x9e37_79b9).wrapping_add(n as u64 * 7919);
        let cells = Cells { at: closed_plan(house, cells, if ask.poor() && wealth == 0 { -1 } else { wealth }), size: [size[0], 5, size[1]], style: 3, wealth: wealth as f32 + 1.0, jetty: true, dormer: false, stone: false, seed: house, rule: RULE };
        // (The door's own place decides its floor.)
        let mut home = Home::on(cells, r, front, 0, 0);
        let p = home.door();
        let g = (cut.eighths(p[0], p[1]) + 4).div_euclid(8);
        home.origin[1] = g - 1;
        if !cut.open(p, front, 5) {
            // (No way out of it there.)
            missed += 1;
            continue;
        }
        cut.take(whole);
        lots.push(Lot { rect: r, front, kind: "house", wealth, ground: g });
        strips.push((whole, houses.len(), front));
        houses.push((lots.len() - 1, home));
        missed = 0;
    }
    // A tower that catches the wind on one house in six at most, of the rich:
    // never on two close to each other, nor as high as the next one.
    let mut rich: Vec<usize> = (0..houses.len()).filter(|&k| lots[houses[k].0].wealth == 2).collect();
    rich.sort_by(|a, b| l.chance([*a as i32, 0, 0], 713).total_cmp(&l.chance([*b as i32, 0, 0], 713)));
    let mut towers: Vec<([i32; 4], i32)> = Vec::new();
    for k in rich {
        let (r, high) = (lots[houses[k].0].rect, shaft(houses[k].1.cells.seed));
        let gap = |o: &[i32; 4]| (o[0] - r[2]).max(r[0] - o[2]).max(o[1] - r[3]).max(r[1] - o[3]);
        if (towers.len() + 1) * 6 <= houses.len() && towers.iter().all(|t| gap(&t.0) >= 8) && towers.iter().min_by_key(|t| gap(&t.0)).is_none_or(|t| t.1 != high) {
            houses[k].1.cells.rule |= WIND;
            towers.push((r, high));
        }
    }
    let mut doors: Vec<([i32; 2], Dir, i32)> = houses.iter().map(|(k, h)| (h.door(), lots[*k].front, lots[*k].ground)).collect();
    doors.extend(inn.iter().map(|&(lot, g, front)| { let f = side(lot, front); let p = f.at(f.width / 2, 0, 3); ([p[0], p[2]], front, g) }));
    // (The gate of each garden is in the middle of its end.)
    let plots = plots(&mut cut, ask);
    doors.extend(plots.iter().map(|&(r, g, out)| { let f = side(r, out); let p = f.at(f.width / 2, 0, 1); ([p[0], p[2]], out, g) }));
    cut.join(&doors);
    cut.forget(&lots.iter().map(|l| (l.rect, l.front)).chain(plots.iter().map(|p| (p.0, p.2))).collect::<Vec<_>>());
    cut.grade(&doors);
    let lanes = cut.streets();
    let street = |x: i32, z: i32| lanes.at(x, z);
    let mut own: BTreeSet<[i32; 3]> = BTreeSet::new();
    for (k, h) in &mut houses {
        let lot = &lots[*k];
        h.cells.rule |= cut.sides(lot.rect, lot.front);
        h.foundation = (lot.ground - cut.lowest(lot.rect)).clamp(0, 8) + 1;
        for (p, s) in h.blocks() {
            own.insert(p);
            site.blocks.insert(p, s);
        }
    }
    let mut ends: Vec<([i32; 2], i32)> = Vec::new();
    for (whole, k, front) in &strips {
        ends.extend(close_up(&mut site, &cut, *whole, lots[houses[*k].0].rect, *front, lots[houses[*k].0].ground));
    }
    if let Some((lot, g, front)) = inn {
        khan(&mut site, lot, g, front);
    }
    // Over the lanes, before the walls are dressed: what leans on them.
    let cols: Vec<[i32; 2]> = cut.cols().filter(|&[x, z]| cut.within(x, z)).collect();
    let mut over: Vec<[i32; 2]> = Vec::new();
    let mut order: Vec<[i32; 2]> = cols.iter().copied().filter(|&[x, z]| matches!(cut.usage(x, z), Use::Lane | Use::Main)).collect();
    order.sort_by(|a, b| l.chance([a[0], 1, a[1]], 720).total_cmp(&l.chance([b[0], 1, b[1]], 720)));
    let clear = |over: &[[i32; 2]], p: [i32; 2], by: i32| over.iter().all(|q| (q[0] - p[0]).abs().max((q[1] - p[1]).abs()) >= by);
    for &p in &order {
        if over.len() * 3 >= houses.len() + 2 || !clear(&over, p, 13) {
            continue;
        }
        let c = l.chance([p[0], 0, p[1]], 721);
        let done = [Dir::East, Dir::South].into_iter().any(|along| {
            // (Whole over free ground: never into the square.)
            let long = if c < 0.45 { 5 + (c * 9.0) as i32 } else { 1 + i32::from(c < 0.6) };
            let s = along.step();
            if (-1..=long).any(|t| cut.usage(p[0] + t * s[0], p[1] + t * s[1]) == Use::Square) {
                return false;
            }
            if c < 0.45 { sabat(&mut site, &street, p, along, long) } else { buttress(&mut site, &street, p, along, long, [BROWN, RED, OCHRE][(c * 97.0) as usize % 3].arch) }
        });
        if done {
            over.push(p);
        }
    }
    let mut cloths: Vec<[i32; 2]> = Vec::new();
    for &p in &order {
        let near = 1.0 - ((p[0] - centre[0]) as f64).hypot((p[1] - centre[1]) as f64) / 75.0;
        let c = l.chance([p[0], 3, p[1]], 722);
        if c > 0.25 + near.max(0.0) + 0.2 * ask.lean() || !clear(&cloths, p, if near > 0.5 { 6 } else { 11 }) {
            continue;
        }
        let cloth = CLOTHS[(c * 977.0) as usize % 5];
        if [Dir::East, Dir::South].into_iter().any(|along| awning_between(&mut site, &street, p, along, 3 + (c * 31.0) as i32 % 3, 2.0, cloth, &|p| own.contains(&p))) {
            cloths.push(p);
        }
    }
    market(&mut site, &cut);
    along_the_walls(&mut site, &cols, centre, &street);
    lay(&mut site, &cut, &cols);
    let mut floors: Vec<([i32; 2], i32)> = cols.iter().map(|&[x, z]| { let (y, part) = street(x, z); ([x, z], y - i32::from(part < 8)) }).collect();
    floors.extend(cut.banks.iter().copied());
    for l in &lots {
        floors.extend((l.rect[0]..=l.rect[2]).flat_map(|x| (l.rect[1]..=l.rect[3]).map(move |z| ([x, z], l.ground))));
    }
    floors.extend(ends);
    floors.extend(edge(&mut site, &mut cut, &plots));
    outside(&mut site, &cut);
    // (Nothing is set down on the sloped foot of a wall.)
    let on_foot: Vec<[i32; 3]> = site.blocks.iter().filter(|(p, s)| ["small_bench", "woven_basket", "jar", "pot"].iter().any(|k| s.contains(k)) && site.blocks.get(&[p[0], p[1] - 1, p[2]]).is_some_and(|b| b.contains("_vertical_slab["))).map(|(p, _)| *p).collect();
    for p in on_foot {
        site.blocks.remove(&p);
    }
    for p in own {
        site.blocks.remove(&p);
    }
    Town { site, lots, floors, homes: super::town::drawn_in_order(houses.into_iter().map(|h| h.1).collect()) }
}

/// What is left of lot `whole` beside house `r`: closed on the lane by a
/// wall as high as a man can reach, a yard of trodden earth behind it.
fn close_up(site: &mut Site, cut: &Cut, whole: [i32; 4], r: [i32; 4], front: Dir, g: i32) -> Vec<([i32; 2], i32)> {
    let l = Site { seed: site.seed, ..Site::default() };
    let mud = [BROWN.wall, OCHRE.wall][usize::from(l.chance([r[0], 0, r[1]], 725) < 0.4)];
    let mut out = Vec::new();
    for (x, z) in (whole[0]..=whole[2]).flat_map(|x| (whole[1]..=whole[3]).map(move |z| (x, z))) {
        if x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3] {
            continue;
        }
        let open = Dir::ALL.iter().any(|d| !cut.built(x + d.step()[0], z + d.step()[1]));
        let low = (g - 1).min(cut.street(x, z).0 - 1);
        for y in low - 2..g {
            site.fill([x, y, z], if open { mud } else { "sand_and_gravel" });
        }
        if open {
            let high = 3 + i32::from(l.patch([x, 0, z], 4.0, 726) > 0.55);
            for y in g..g + high {
                site.fill([x, y, z], mud);
            }
            site.fill([x, g + high, z], slab(mud, 2, "bottom"));
        }
        out.push(([x, z], g));
    }
    let _ = front;
    out
}

/// Where the gardens at the town's edge lie, each with the ground its lane
/// comes to, and which way it opens. They are looked for before the lanes
/// are laid, which lead to each.
fn plots(cut: &mut Cut, ask: &Ask) -> Vec<([i32; 4], i32, Dir)> {
    let l = Site { seed: cut.level.seed, ..Site::default() };
    let centre = cut.land.centre;
    let mut laid: Vec<([i32; 4], i32, Dir)> = Vec::new();
    for n in 0..(ask.houses / 5).clamp(2, 9) as i32 {
        let q = |k: i32| l.chance([n, k, 0], 780);
        let size = [15 + (q(0) * 9.0) as i32, 13 + (q(1) * 8.0) as i32];
        let mut best: Option<(f64, [i32; 4])> = None;
        for [x, z] in cut.cols().filter(|c| c[0] % 2 == 0 && c[1] % 2 == 0) {
            let r = [x, z, x + size[0] - 1, z + size[1] - 1];
            let c = [(r[0] + r[2]) / 2, (r[1] + r[3]) / 2];
            let far = ((c[0] - centre[0]) as f64).hypot((c[1] - centre[1]) as f64);
            // Round the town, most of them together, not all on one side.
            let close = laid.iter().map(|(b, ..)| ((b[0] + b[2]) / 2 - c[0]).abs().max(((b[1] + b[3]) / 2 - c[1]).abs())).min().unwrap_or(99);
            let beside = if n % 3 == 0 { if close < 50 { 1.5 } else { 0.0 } } else if close < 26 { -0.6 } else { 0.0 };
            let score = far / 40.0 + beside + l.chance([x, 0, z], 781) * 0.2;
            if best.as_ref().is_some_and(|b| score >= b.0) || cut.fall(r) > 20 || !cut.vacant([r[0] - 2, r[1] - 2, r[2] + 2, r[3] + 2]) {
                continue;
            }
            best = Some((score, r));
        }
        let Some((_, r)) = best else { break };
        for c in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| [x, z])) {
            let k = cut.index(c[0], c[1]).unwrap();
            cut.land.uses[k] = Use::Out;
        }
        let mut all: Vec<i32> = (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))).map(|(x, z)| cut.land.floor[cut.index(x, z).unwrap()]).collect();
        all.sort_unstable();
        laid.push((r, all[all.len() / 2], if size[0] >= size[1] { Dir::West } else { Dir::North }));
    }
    laid
}

/// Where the town ends: gardens watered by a channel, date palms over plots
/// of green, a mud wall round them, a well with its beam at one of them.
fn edge(site: &mut Site, cut: &mut Cut, plots: &[([i32; 4], i32, Dir)]) -> Vec<([i32; 2], i32)> {
    let l = Site { seed: site.seed, ..Site::default() };
    let mut out = Vec::new();
    for (n, &(r, g, _)) in plots.iter().enumerate() {
        let n = n as i32;
        let q = |k: i32| l.chance([n, k, 0], 780);
        let size = [r[2] - r[0] + 1, r[3] - r[1] + 1];
        let mut all: Vec<i32> = (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))).map(|(x, z)| cut.land.floor[cut.index(x, z).unwrap()]).collect();
        all.sort_unstable();
        let mud = [BROWN.wall, OCHRE.wall, RED.wall][(q(2) * 2.99) as usize];
        // The channel down its middle, from the well at its head.
        let along = size[0] >= size[1];
        let mid = if along { (r[1] + r[3]) / 2 } else { (r[0] + r[2]) / 2 };
        for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
            out.push(([x, z], g));
            let rim = x == r[0] || x == r[2] || z == r[1] || z == r[3];
            let (u, v) = if along { (x - r[0], z - mid) } else { (z - r[1], x - mid) };
            for y in all[0] - 2..g - 1 {
                site.fill([x, y, z], if rim { mud } else { "fine_yellow_dirt" });
            }
            let p = [x, g, z];
            if rim {
                // Its wall, worn down in places; a way in at its end.
                site.put([x, g - 1, z], mud);
                if u == 0 && v.abs() == 1 {
                    continue;
                }
                let high = 1 + i32::from(l.patch(p, 4.0, 782) > 0.4);
                for y in g..g + high {
                    site.put([x, y, z], mud);
                }
                site.put([x, g + high, z], slab(mud, 1 + (l.chance(p, 783) * 3.0) as i32, "bottom"));
                continue;
            }
            let end = u == 1 || u == if along { size[0] } else { size[1] } - 2;
            if v == 0 && !end || u.rem_euclid(6) == 3 && !end && l.chance([u, n, 0], 784) < 0.8 {
                site.put([x, g - 1, z], "minecraft:water[level=0]");
                site.put([x, g - 2, z], mud);
            } else if v.abs() == 1 || end {
                site.put([x, g - 1, z], "dusty_yellow_dirt");
            } else {
                // Plots: barley, greens, herbs, one lying fallow.
                let plot = l.chance([u.div_euclid(6), v.signum(), n], 785);
                site.put([x, g - 1, z], if plot < 0.85 { "minecraft:farmland[moisture=7]" } else { "light_cracked_dirt" });
                if plot < 0.85 && l.chance(p, 786) < 0.9 {
                    site.fill(p, if plot < 0.3 { "barley[age=7,layers=8]" } else if plot < 0.55 { "cabbage[age=7,layers=8]" } else if plot < 0.7 { "minecraft:carrots[age=7]" } else { "barley[age=4,layers=8]" });
                }
            }
        }
        // Palms along the water.
        for u in (3..if along { size[0] } else { size[1] } - 2).step_by(3) {
            for v in [-1, 1] {
                let [x, z] = if along { [r[0] + u, mid + v * (1 + (l.chance([u, v, n], 787) * 2.0) as i32)] } else { [mid + v * (1 + (l.chance([u, v, n], 787) * 2.0) as i32), r[1] + u] };
                if l.chance([u, v, n], 788) < 0.62 && !site.blocks.get(&[x, g - 1, z]).is_some_and(|s| s.contains("water")) {
                    site.put([x, g - 1, z], "fine_yellow_dirt");
                    site.put([x, g, z], "");
                    palm(site, [x, g, z], 6 + (l.chance([u, v, n], 789) * 7.0) as i32);
                }
            }
        }
        if n % 3 == 0 {
            // The well that waters them, by its wall.
            let w = [r[2] + 5, (r[1] + r[3]) / 2];
            let ground = [w[0] - 2, w[1] - 2, w[0] + 2, w[1] + 2];
            if cut.vacant(ground) && cut.fall(ground) < 9 {
                let y = cut.land.floor[cut.index(w[0], w[1]).unwrap()];
                well(site, [w[0], y, w[1]]);
                cut.take(ground);
            }
        }
    }
    out
}

/// The square: a well in its middle, palms by it, stalls round it with the
/// way through left open, rugs on the ground.
fn market(site: &mut Site, cut: &Cut) {
    let c = cut.land.centre;
    let l = Site { seed: site.seed, ..Site::default() };
    let square = |x: i32, z: i32| cut.usage(x, z) == Use::Square && !cut.built(x, z);
    let mut used: Vec<[i32; 4]> = vec![[c[0] - 4, c[1] - 4, c[0] + 4, c[1] + 4]];
    if !(-3..=3).all(|a| (-3..=3).all(|b| square(c[0] + a, c[1] + b))) {
        return;
    }
    well(site, [c[0], cut.street(c[0], c[1]).0, c[1]]);
    let half = (1..24).find(|&d| !square(c[0] + d, c[1]) || !square(c[0], c[1] + d) || !square(c[0] - d, c[1]) || !square(c[0], c[1] - d)).unwrap_or(24) - 1;
    let fits = |used: &[[i32; 4]], r: [i32; 4], gap: i32| (r[0]..=r[2]).all(|x| (r[1]..=r[3]).all(|z| square(x, z))) && used.iter().all(|u| r[0] > u[2] + gap || r[2] < u[0] - gap || r[1] > u[3] + gap || r[3] < u[1] - gap);
    // Palms at two corners, by the water that runs off.
    for (n, (a, b)) in [(-1, 1), (1, -1), (1, 1)].into_iter().enumerate() {
        let p = [c[0] + a * (half - 2), c[1] + b * (half - 2)];
        if half >= 7 && l.chance([p[0], 0, p[1]], 730) < 0.8 {
            for (k, high) in [(0, 11), (2, 8)] {
                let q = [p[0] - k * a, p[1] - k / 2 * b];
                palm(site, [q[0], cut.street(q[0], q[1]).0, q[1]], high + n as i32);
            }
            used.push([p[0] - 2, p[1] - 2, p[0] + 2, p[1] + 2]);
        }
    }
    let mut stalls = 0;
    for ring in [half - 3, half - 5] {
        for t in 0..8 * ring.max(0) {
            let turn = Dir::ALL[(t / (2 * ring)) as usize % 4];
            let along = turn.right().step();
            let s = turn.step();
            // Its back to the houses, its counter to the well.
            let i = t % (2 * ring) - ring;
            let left = [c[0] + s[0] * ring + along[0] * i, c[1] + s[1] * ring + along[1] * i];
            let w = Wall { left, out: turn.back(), width: 5 };
            let (a, b) = (w.at(-1, 0, 2), w.at(w.width, 0, -3));
            let r = [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])];
            let ys: Vec<i32> = (0..5).map(|i| { let p = w.at(i, 0, 0); cut.street(p[0], p[2]).0 }).collect();
            let (low, high) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
            if stalls >= 7 || high - low > 1 || !fits(&used, r, 1) || l.chance([left[0], 1, left[1]], 731) < 0.45 {
                continue;
            }
            stall(site, &w, high, CLOTHS[[1, 2, 0, 4, 3, 1, 2][stalls]]);
            used.push(r);
            stalls += 1;
        }
    }
    for n in 0..6 {
        let p = [c[0] + ((l.chance([n, 0, 0], 732) - 0.5) * 2.0 * half as f64) as i32, c[1] + ((l.chance([n, 1, 0], 732) - 0.5) * 2.0 * half as f64) as i32];
        let y = cut.street(p[0], p[1]).0;
        let r = [p[0], p[1], p[0] + 2, p[1] + 1];
        if fits(&used, r, 0) && (r[0]..=r[2]).all(|x| (r[1]..=r[3]).all(|z| cut.street(x, z) == (y, 8))) {
            for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
                site.fill([x, y, z], ["red_oriental_carpet_cover", "kilim_rug_cover", "berber_rug_cover", "kazakh_rug_cover", "shirishabad_rug_cover"][n as usize % 5]);
            }
            used.push(r);
        }
    }
}

/// Trodden earth, sand blown against the walls, stone where it is steep.
fn soil(cut: &Cut, x: i32, z: i32) -> (&'static str, &'static str) {
    let l = &cut.level;
    let (a, b, c) = (l.patch([x, 0, z], 5.0, 610), l.patch([x, 0, z], 2.2, 611), l.chance([x, 0, z], 612));
    let under = "fine_yellow_dirt";
    // (A step of stone where one would stumble, not at every fold.)
    let edge = Dir::ALL.iter().any(|d| cut.eighths(x + d.step()[0], z + d.step()[1]) + 3 < cut.eighths(x, z));
    let open = sand_beside(cut, x, z, 1) || c < 0.5 && sand_beside(cut, x, z, 2);
    let near = Dir::ALL.iter().any(|d| cut.built(x + d.step()[0], z + d.step()[1]));
    let of = if edge && c < 0.86 {
        "tan_sandstone_cobble"
    } else if open {
        // Where the sand begins the lane has no edge.
        if c < 0.34 && !cut.usage(x, z).road() { "sand_and_gravel" } else if c < 0.7 { "dusty_yellow_dirt" } else { under }
    } else if cut.usage(x, z) == Use::Square && b > 0.42 {
        "irregular_sandstone_tiles"
    } else if near {
        // Stones laid before the walls, worn into the ground.
        if c < 0.45 { "irregular_sandstone_tiles" } else if b > 0.5 { "dusty_yellow_dirt" } else { under }
    } else if a + b * 0.3 > 0.52 {
        // Where most feet pass, the earth is dark and hard.
        "light_cracked_dirt"
    } else if a < 0.36 {
        "dusty_yellow_dirt"
    } else {
        under
    };
    (of, under)
}

/// Whether open sand is `n` columns or fewer from a column of the town.
fn sand_beside(cut: &Cut, x: i32, z: i32, n: i32) -> bool {
    (-n..=n).any(|a| (-n..=n).any(|b| cut.usage(x + a, z + b) == Use::Free && !cut.built(x + a, z + b) && !cut.within(x + a, z + b)))
}

fn lay(site: &mut Site, cut: &Cut, cols: &[[i32; 2]]) {
    for &[x, z] in cols {
        let (y, part) = cut.street(x, z);
        let low = Dir::ALL.iter().map(|d| cut.eighths(x + d.step()[0], z + d.step()[1])).min().unwrap().min(cut.eighths(x, z)).div_euclid(8);
        let (s, under) = soil(cut, x, z);
        // (What stands there stands on a whole block.)
        let part = if site.blocks.get(&[x, y, z]).is_some_and(|s| !s.contains("_slab") && !s.contains("_cover")) { 8 } else { part };
        for u in (low - 2).min(y - 2)..y {
            if u == y - 1 && part < 8 {
                // (That mix has no slab laid flat.)
                site.fill([x, u, z], slab(if s == "sand_and_gravel" { under } else { s }, part, "bottom"));
            } else {
                site.fill([x, u, z], if u == y - 1 { s } else { under });
            }
        }
        // Sand blown over it, thin, in tongues.
        let blown = cut.level.patch([x, 0, z], 3.0, 613);
        if part == 8 && blown > 0.42 && sand_beside(cut, x, z, 1 + i32::from(blown > 0.55)) && !cut.built(x, z) {
            site.fill([x, y, z], format!("sand_layer[layers={}]", 1 + i32::from(blown > 0.62)));
        }
    }
}

/// Palms, cactus and thorn where the town ends: thick by its last walls,
/// thinner with every step into the sand.
fn outside(site: &mut Site, cut: &Cut) {
    let l = Site { seed: site.seed, ..Site::default() };
    let [w, h] = cut.land.size;
    // How far each column is from the town.
    let mut far = vec![i32::MAX; (w * h) as usize];
    let mut queue: std::collections::VecDeque<[i32; 2]> = cut.cols().filter(|&[x, z]| cut.within(x, z) || cut.built(x, z)).collect();
    for &[x, z] in &queue {
        far[cut.index(x, z).unwrap()] = 0;
    }
    while let Some([x, z]) = queue.pop_front() {
        let d = far[cut.index(x, z).unwrap()];
        for s in Dir::ALL.map(Dir::step) {
            if d < 26 && let Some(k) = cut.index(x + s[0], z + s[1]).filter(|&k| far[k] == i32::MAX) {
                far[k] = d + 1;
                queue.push_back([x + s[0], z + s[1]]);
            }
        }
    }
    for [x, z] in cut.cols() {
        let k = cut.index(x, z).unwrap();
        if cut.usage(x, z) != Use::Free || !(1..=26).contains(&far[k]) {
            continue;
        }
        let y = cut.land.floor[k];
        // The town's earth trodden out into the sand, less and less; stones
        // and dry growth in it further on.
        let (worn, bare) = (l.patch([x, 0, z], 6.0, 667), l.chance([x, 0, z], 668));
        let near = (1.0 - far[k] as f64 / 9.0).max(0.0);
        let top = if worn * 0.7 + bare * 0.5 < near * 1.15 {
            Some(["dusty_yellow_dirt", "fine_yellow_dirt", "sand_and_gravel"][(l.chance([x, 1, z], 668) * if far[k] < 3 { 2.4 } else { 2.99 }) as usize])
        } else if worn > 0.6 && bare < 0.75 {
            Some(if l.patch([x, 5, z], 9.0, 669) > 0.5 { "sand_and_vegetation" } else { "sand_and_gravel" })
        } else {
            None
        };
        if let Some(of) = top.filter(|_| !cut.built(x, z)) {
            site.put([x, y - 1, z], of);
        }
        let fade = 1.0 - far[k] as f64 / 27.0;
        let grove = ((l.patch([x, 0, z], 17.0, 660) - 0.56) * 5.0).clamp(0.0, 1.0);
        let c = l.chance([x, 0, z], 661);
        let steep = Dir::ALL.iter().any(|d| cut.index(x + d.step()[0], z + d.step()[1]).is_some_and(|m| (cut.land.floor[m] - y).abs() > 1));
        let alone = (-3..=3).all(|a| (-3..=3).all(|b| (a, b) == (0, 0) || a * a + b * b > 12 || l.chance([x + a, 0, z + b], 661) > c));
        // (A palm's crown clear of the walls.)
        if !steep && far[k] > 4 && alone && c < 0.16 * grove * fade + 0.0012 * fade {
            palm(site, [x, y, z], 6 + (l.chance([x, 2, z], 662) * 9.0) as i32);
            continue;
        }
        let clump = l.patch([x, 0, z], 4.0, 674) > 0.64;
        let k = l.chance([x, 3, z], 663);
        if !steep && clump && far[k_of(cut, x, z)] > 1 && k < 0.2 * fade * fade {
            if l.patch([x, 1, z], 3.0, 675) < 0.5 {
                site.fill([x, y, z], format!("prickly_pear_cacti[age={},layers=8]", 4 + (k * 97.0) as i32 % 4));
            } else {
                for u in 0..1 + (l.chance([x, 8, z], 663) * l.chance([x, 9, z], 663) * 5.5) as i32 {
                    site.fill([x, y + u, z], "cactus[age=0,layers=8]");
                }
            }
        } else if k > 1.0 - (0.012 + 0.06 * grove) * fade {
            let of = ["dead_bush", "desert_shrub", "dead_shrubs", "desert_shrub"][(l.chance([x, 4, z], 664) * 4.0) as usize % 4];
            site.fill([x, y, z], format!("{of}[layers=8,waterlogged=false]"));
        }
    }
}

fn k_of(cut: &Cut, x: i32, z: i32) -> usize {
    cut.index(x, z).unwrap()
}

#[cfg(test)]
mod tests {
    use super::super::town::trial as land;
    use super::*;

    fn made(seed: u64) -> Town {
        desert_town_on(land(), &Ask { seed, houses: 40, wealth: 0.5, slope: 5 })
    }

    /// Wind towers on one house in six at most, none near another nor as high
    /// as the next one, whatever the town's means.
    #[test]
    fn wind_towers_are_few_and_apart() {
        for (seed, wealth) in [(1, 1.0), (2, 1.0), (3, 0.8), (4, 0.5), (5, 0.0)] {
            let t = desert_town_on(land(), &Ask { seed, houses: 40, wealth, slope: 5 });
            let towers: Vec<_> = t.homes.iter().filter(|h| h.cells.rule & WIND != 0).map(|h| (h.rect(), shaft(h.cells.seed))).collect();
            assert!(towers.len() * 6 <= t.homes.len() && (wealth < 1.0 || towers.len() > 1), "{} of {}", towers.len(), t.homes.len());
            for (k, (a, _)) in towers.iter().enumerate() {
                for (b, _) in &towers[..k] {
                    assert!((a[0] - b[2]).max(b[0] - a[2]).max(a[1] - b[3]).max(b[1] - a[3]) >= 8, "{a:?} by {b:?}");
                }
            }
            assert!(towers.len() < 2 || towers.iter().any(|t| t.1 != towers[0].1), "all level");
        }
    }

    /// Its lots stand by lanes, against each other, and none on a lane.
    #[test]
    fn a_desert_town_is_built_wall_to_wall() {
        for seed in 1..4 {
            let t = made(seed);
            assert!(t.lots.len() > 34, "{} lots", t.lots.len());
            let land = land();
            let road = |x: i32, z: i32| land.uses[((z - land.at[1]) * land.size[0] + x - land.at[0]) as usize].road();
            let cells = |r: [i32; 4]| (r[0]..=r[2]).flat_map(move |x| (r[1]..=r[3]).map(move |z| (x, z)));
            let mut all = std::collections::BTreeSet::new();
            for l in &t.lots {
                assert!(cells(l.rect).all(|c| !road(c.0, c.1) && all.insert(c)), "{:?} on a lane or on another", l.rect);
            }
            // (Or the wall that closes what a plan leaves of its lot.)
            let touch = t.lots.iter().filter(|l| cells([l.rect[0] - 1, l.rect[1] - 1, l.rect[2] + 1, l.rect[3] + 1]).filter(|&(x, z)| (all.contains(&(x, z)) || t.site.blocks.contains_key(&[x, l.ground + 1, z])) && !(x >= l.rect[0] && x <= l.rect[2] && z >= l.rect[1] && z <= l.rect[3])).count() > 3).count();
            assert!(touch * 5 >= t.lots.len() * 4, "{touch} of {} share a wall", t.lots.len());
            assert!(t.site.blocks == made(seed).site.blocks, "the same seed, another town");
            for s in t.site.blocks.values() {
                assert!(!["grass", "hay", "wheat", "meadow"].iter().any(|k| s.contains(k)), "{s} in the sand");
            }
        }
    }
}
