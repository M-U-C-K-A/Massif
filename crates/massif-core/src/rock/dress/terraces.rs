//! Terraces in a cave: many small basins down a hall, each a little higher
//! than the next, held by rims a block thick and full to their brim, that
//! run over from one to the next in narrow falls. Of water or of lava, the
//! look's own; block by block, for the rims of the Terraced pools node, made
//! for a map's heights, would leak in the blocks of a cave.

use super::*;

/// How far apart the basins are, in blocks.
const APART: i32 = 11;
/// How far from the block picked they may start, and how far down from there
/// they go.
const NEAR: i32 = 44;
const LONG: f32 = 58.0;
/// The air over a basin, at the least.
const AIR: i32 = 4;

/// The floor of a hall, column by column of the room; none out of it.
fn hall(r: &Room, at: P) -> Vec<Option<i32>> {
    let mut floor: Vec<Option<i32>> = vec![None; (r.size[0] * r.size[2]) as usize];
    let stands = |x: i32, y: i32, z: i32| r.of([x, y - 1, z]) == ROCK && r.clear([x, y, z], AIR + 2);
    // The nearest floor to the block picked, down from it first.
    let start = (0..NEAR).flat_map(|far| (-far..=far).flat_map(move |i| [[i, -far], [i, far], [-far, i], [far, i]])).find_map(|[i, j]| {
        let (x, z) = (at[0] + i, at[2] + j);
        (0..60).flat_map(|k| [at[1] - k, at[1] + k]).find(|&y| stands(x, y, z)).map(|y| [x, y, z])
    });
    let Some(start) = start else { return floor };
    let mut way = VecDeque::from([start]);
    floor[r.column(start[0], start[2])] = Some(start[1]);
    while let Some([x, y, z]) = way.pop_front() {
        for d in SIDES {
            let (nx, nz) = (x + d[0], z + d[2]);
            if r.at([nx, y, nz]).is_none() || (nx - at[0]).pow(2) + (nz - at[2]).pow(2) > (NEAR + 20).pow(2) || floor[r.column(nx, nz)].is_some() {
                continue;
            }
            if let Some(ny) = [0, -1, 1, -2, 2, -3, 3].map(|k| y + k).into_iter().find(|&k| stands(nx, k, nz)) {
                floor[r.column(nx, nz)] = Some(ny);
                way.push_back([nx, ny, nz]);
            }
        }
    }
    floor
}

/// Lays the terraces in the hall about `at`; how many basins there are.
pub(super) fn terraces(r: &mut Room, at: P, fill: &str, crust: &Blocks, stop: &AtomicBool) -> usize {
    let mut floor = hall(r, at);
    // (Nothing of them by the water that was there: lava would turn to stone,
    // water would join it.)
    for z in r.lo[2]..r.lo[2] + r.size[2] {
        for x in r.lo[0]..r.lo[0] + r.size[0] {
            let c = r.column(x, z);
            if let Some(y) = floor[c]
                && (-2..=2).any(|dx| (-2..=2).any(|dz| (-3..=2).any(|dy| matches!(r.of([x + dx, y + dy, z + dz]), WET | WATER | FALL))))
            {
                floor[c] = None;
            }
        }
    }
    let columns: Vec<(i32, i32)> = (r.lo[2]..r.lo[2] + r.size[2]).flat_map(|z| (r.lo[0]..r.lo[0] + r.size[0]).map(move |x| (x, z))).collect();
    let high = |r: &Room, x: i32, y: i32, z: i32| (0..48).take_while(|&k| r.of([x, y + k, z]) == CAVE).count() as i32;
    let mut here: Vec<(i32, i32, i32)> = columns.iter().filter_map(|&(x, z)| floor[r.column(x, z)].map(|y| (x, y, z))).collect();
    if here.len() < 200 {
        return 0;
    }
    here.sort_by_key(|p| p.1);
    let low = here[here.len() / 5].1;
    // They come down from the side of the hall that has the most room over it
    // and the longest way before it.
    let middle = [here.iter().map(|p| p.0 as i64).sum::<i64>() as f32 / here.len() as f32, here.iter().map(|p| p.2 as i64).sum::<i64>() as f32 / here.len() as f32];
    let worth = |p: &(i32, i32, i32)| {
        let off = ((p.0 as f32 - middle[0]).powi(2) + (p.2 as f32 - middle[1]).powi(2)).sqrt();
        (p.1 - low).min(14) as f32 * 1.6 + off.min(40.0) + (high(r, p.0, p.1, p.2) + p.1 - low).min(34) as f32
    };
    let Some(&top) = here.iter().filter(|p| (p.0 + p.2) % 2 == 0 && (p.0 - at[0]).pow(2) + (p.2 - at[2]).pow(2) < NEAR * NEAR).max_by(|a, b| worth(a).total_cmp(&worth(b)).then(b.cmp(a))) else { return 0 };
    // How far each column is from there, along the hall.
    let mut far: Vec<f32> = vec![f32::MAX; floor.len()];
    let mut way = BTreeSet::from([(0u32, top.0, top.2)]);
    far[r.column(top.0, top.2)] = 0.0;
    while let Some((d, x, z)) = way.pop_first() {
        let d = d as f32 / 16.0;
        if d > far[r.column(x, z)] + 0.1 {
            continue;
        }
        for (dx, dz) in (-1..=1i32).flat_map(|i| (-1..=1i32).map(move |j| (i, j))).filter(|&o| o != (0, 0)) {
            let (nx, nz) = (x + dx, z + dz);
            let n = d + ((dx * dx + dz * dz) as f32).sqrt();
            if r.at([nx, r.lo[1], nz]).is_some() && n < LONG && floor[r.column(nx, nz)].is_some() && n + 0.1 < far[r.column(nx, nz)] {
                far[r.column(nx, nz)] = n;
                way.insert(((n * 16.0) as u32, nx, nz));
            }
        }
    }
    let long = far.iter().copied().filter(|&d| d < f32::MAX).fold(0.0, f32::max);
    let rise = (long * 0.27).min((high(r, top.0, top.1, top.2) + top.1 - low - AIR - 2) as f32).clamp(4.0, 16.0);
    // The basins: each column is of the nearest of points strewn on a grid,
    // the edges bent so that no rim is a straight line.
    let seed = r.seed;
    let site = move |i: i32, j: i32| {
        let h = hash3(seed ^ 0x7E44, i, 0, j);
        [(i * APART) as f32 + part_of(h, 0) * APART as f32 * 0.8, (j * APART) as f32 + part_of(h, 24) * APART as f32 * 0.8]
    };
    let mut of: Vec<Option<(i32, i32)>> = vec![None; floor.len()];
    let mut parts: BTreeMap<(i32, i32), Vec<(i32, i32)>> = BTreeMap::new();
    for &(x, z) in &columns {
        let c = r.column(x, z);
        // (Ragged where they end.)
        if floor[c].is_none() || far[c] > long * (0.86 + 0.24 * gradient(seed ^ 0x7E45, x as f32 / 9.0, 0.0, z as f32 / 9.0)) {
            continue;
        }
        let (px, pz) = (x as f32 + 0.5, z as f32 + 0.5);
        let q = [px + 2.6 * gradient(seed ^ 0x7E46, px / 5.0, 0.0, pz / 5.0), pz + 2.6 * gradient(seed ^ 0x7E47, px / 5.0, 0.0, pz / 5.0)];
        let (i, j) = ((q[0] / APART as f32).floor() as i32, (q[1] / APART as f32).floor() as i32);
        // Round: a basin comes out over the lower ones, as travertine does.
        let near = (i - 2..=i + 2).flat_map(|i| (j - 2..=j + 2).map(move |j| (i, j))).min_by(|&a, &b| {
            let d = |s: (i32, i32)| {
                let (p, wide) = (site(s.0, s.1), 6.0 + 5.5 * part_of(hash3(seed ^ 0x7E43, s.0, 0, s.1), 0));
                let off = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt() - wide;
                let from = r.at([p[0] as i32, r.lo[1], p[1] as i32]).map_or(f32::MAX, |_| far[r.column(p[0] as i32, p[1] as i32)]);
                if off < 0.0 && from < f32::MAX { from } else { 1000.0 + off }
            };
            d(a).total_cmp(&d(b))
        });
        of[c] = near;
        parts.entry(near.expect("nine of them")).or_default().push((x, z));
    }
    // How high each stands: over the floor it covers, and by how near it is
    // to where they start.
    let mut level: BTreeMap<(i32, i32), i32> = BTreeMap::new();
    for (k, all) in &parts {
        let mean = |f: &dyn Fn(usize) -> f32| all.iter().map(|&(x, z)| f(r.column(x, z))).sum::<f32>() / all.len() as f32;
        let (ground, d) = (mean(&|c| floor[c].expect("there") as f32), mean(&|c| far[c]));
        let l = (ground + 0.3).max(low as f32 + rise * (1.0 - d / long)).round() as i32;
        level.insert(*k, l);
    }
    // What has no room over it, or a floor of its own over its level, is not
    // of them: rock beside a basin holds it.
    for &(x, z) in &columns {
        let c = r.column(x, z);
        let Some(l) = of[c].map(|k| level[&k]) else { continue };
        let y = floor[c].expect("there");
        if y > l + 3 || y < l - 22 || !(y.max(l)..=l + AIR).all(|k| r.of([x, k, z]) == CAVE) {
            of[c] = None;
        }
    }
    if stop.load(Ordering::Relaxed) {
        return 0;
    }
    // The rims: where the column beside is lower, or not of them and open.
    let ring = |x: i32, z: i32| (-1..=1i32).flat_map(move |i| (-1..=1i32).map(move |j| (x + i, z + j))).filter(move |&p| p != (x, z));
    let inside: BTreeMap<(i32, i32), i32> = columns
        .iter()
        .filter_map(|&(x, z)| of[r.column(x, z)].map(|k| ((x, z), level[&k])))
        .filter(|&((x, z), l)| ring(x, z).all(|(a, b)| r.at([a, l, b]).is_some() && match of[r.column(a, b)] {
            Some(k) => level[&k] >= l,
            None => (l - 1..=l).all(|y| r.of([a, y, b]) == ROCK),
        }))
        .collect();
    let mut wet: Vec<P> = Vec::new();
    for &(x, z) in &columns {
        let c = r.column(x, z);
        let Some(l) = of[c].map(|k| level[&k]) else { continue };
        let y = floor[c].expect("there");
        for k in y..=l {
            r.put([x, k, z], fill, ROCK);
        }
        for k in l + 1..y {
            r.put([x, k, z], "minecraft:air", CAVE);
        }
        r.tier[c] = (y.min(l) - 1, l + 1);
        if inside.contains_key(&(x, z)) {
            wet.push([x, l, z]);
            if ring(x, z).all(|p| inside.get(&p) == Some(&l)) {
                wet.push([x, l - 1, z]);
            }
        }
    }
    let wet = holds(r, wet.into_iter().filter(|&p| r.of(p) == ROCK).collect(), &[]);
    let still = r.flow(0);
    for &p in &wet {
        r.put(p, &still, WATER);
    }
    // Over the rims, one or two falls a basin, a block or two wide.
    let mut kept: BTreeSet<P> = BTreeSet::new();
    let mut basins = 0;
    for (k, all) in &parts {
        let l = level[k];
        let pool: Vec<P> = all.iter().map(|&(x, z)| [x, l, z]).filter(|p| wet.contains(p)).collect();
        if pool.len() < 6 {
            continue;
        }
        basins += 1;
        let mut ways: Vec<(u64, P, P)> = pool.iter().flat_map(|&p| SIDES.map(|d| (p, d))).map(|(p, d)| (r.chance(0x7E50 + (d[0] * 3 + d[2] + 3) as u64, p), p, d)).collect();
        ways.sort_unstable();
        let (mut made, most): (Vec<P>, usize) = (Vec::new(), 1 + (pool.len() / 45).min(2));
        // Through one block of rim first; a basin with none so runs over a
        // wider rim, or down by a ledge.
        for wider in [false, true] {
            if wider && !made.is_empty() {
                break;
            }
            let (still, lips) = if wider { (3, 2) } else { (1, 1) };
            for &(h, p, d) in &ways {
                if made.len() >= if wider { 1 } else { most } {
                    break;
                }
                if made.iter().any(|m| (m[0] - p[0]).abs() + (m[2] - p[2]).abs() < 7) {
                    continue;
                }
                let fit = |r: &Room, p: P| rill(r, p, d).filter(|w| (1..=still).contains(&w.still.len()) && (1..=lips).contains(&w.lips.len()) && (1..=14).contains(&w.fall.len()));
                let Some(w) = fit(r, p) else { continue };
                let run = |r: &mut Room, kept: &mut BTreeSet<P>, p: P, w: Rill| {
                    kept.insert(p);
                    kept.extend(&w.still);
                    kept.extend(w.fall.last().map(|&f| up(f, -1)));
                    w.run(r);
                };
                run(r, &mut kept, p, w);
                let beside = add(p, [d[2].abs(), 0, d[0].abs()]);
                if h >> 60 < 9 && r.of(beside) == WATER && let Some(w) = fit(r, beside) {
                    run(r, &mut kept, beside, w);
                }
                made.push(p);
            }
        }
    }
    // A crust at the edges, away from what runs.
    let edge = |r: &Room, p: P| r.of(up(p, 1)) == CAVE && !kept.contains(&p) && SIDES.iter().any(|&d| r.of(add(p, d)) == ROCK) && !SIDES.iter().any(|&d| kept.contains(&add(p, d))) && r.patch(0x7E49, p, 3.5, 0.34);
    let edges: Vec<P> = wet.iter().copied().filter(|&p| edge(r, p)).collect();
    for p in edges {
        let Some(b) = pick(crust, r.chance(0x7E4A, p)) else { break };
        r.put(p, b, ROCK);
        if let Some(i) = r.at(p) {
            r.held[i] = true;
        }
    }
    basins
}
