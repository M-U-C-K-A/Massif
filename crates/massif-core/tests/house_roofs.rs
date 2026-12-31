//! No room of a house of cells is open to the sky, whatever its shape and its
//! style; and its gardens and terraces side by side are one, fenced round.

use massif_core::facade_house;
use massif_core::house::rule_key;
use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
use massif_core::supports;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Blocks = HashMap<[i32; 3], String>;

fn house(cells: &[([i32; 3], CellKind)], style: Option<u8>) -> Building {
    let mut b = Building::new(1, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
    b.cells = cells.iter().map(|&(at, kind)| Cell { at, kind }).collect();
    b.params.insert("wealth".into(), 1.0);
    if style.is_some() {
        facade_house::set_style(&mut b, style);
    }
    supports::mark(&mut b);
    b
}

fn rooms(cells: &[[i32; 3]]) -> Vec<([i32; 3], CellKind)> {
    cells.iter().map(|&at| (at, CellKind::Room)).collect()
}

/// The styles a house is drawn in: the game's blocks, and Conquest's three.
const STYLES: [Option<u8>; 4] = [None, Some(1), Some(2), Some(3)];

/// Whether the eighth `h` (0 or 1 each way) of a block of `state` is full: a
/// stair's step and a slab's upper half are not.
fn full(state: &str, h: [i32; 3]) -> bool {
    let has = |s: &str| state.contains(s);
    if ["minecraft:air", "lantern", "torch", "ladder", "carpet", "vine", "poppy", "flower", "bluet", "allium", "campfire", "trapdoor", "_fence", "candle", "chain", "_bed[", "baluster", "bell", "layers=8"].iter().any(|w| has(w)) {
        return false;
    }
    let up = h[1] == 1;
    if has("_stairs[") {
        if up == has("half=top") {
            return true;
        }
        // The step, on the side it faces; and round a corner.
        let (toward, left) = [("north", [h[2] == 0, h[0] == 0]), ("south", [h[2] == 1, h[0] == 1]), ("west", [h[0] == 0, h[2] == 1]), ("east", [h[0] == 1, h[2] == 0])]
            .into_iter()
            .find(|(d, _)| has(&format!("facing={d}")))
            .map(|(_, [a, b])| (a, b))
            .expect("a stair faces a side");
        return match state.split("shape=").nth(1).map_or("straight", |s| s.split([',', ']']).next().unwrap()) {
            "inner_left" => toward || left,
            "inner_right" => toward || !left,
            "outer_left" => toward && left,
            "outer_right" => toward && !left,
            _ => toward,
        };
    }
    // (Of a mod's slabs, those of a roof: its walls have half beams too.)
    if !has("minecraft:") && !has("tile") && !has("thatch") {
        return true;
    }
    if has("type=bottom") {
        return !up;
    }
    if has("type=top") {
        return up;
    }
    true
}

/// The blocks of the rooms of `b` one gets to from the air round it, by gaps
/// of half a block too.
fn open(b: &Building, blocks: &Blocks) -> BTreeSet<[i32; 3]> {
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    let (mut mn, mut mx) = ([i32::MAX; 3], [i32::MIN; 3]);
    for p in blocks.keys() {
        for k in 0..3 {
            (mn[k], mx[k]) = (mn[k].min(2 * p[k] - 1), mx[k].max(2 * p[k] + 2));
        }
    }
    let size = [0, 1, 2].map(|k| (mx[k] - mn[k] + 1) as usize);
    let index = |q: [i32; 3]| ((q[0] - mn[0]) as usize * size[1] + (q[1] - mn[1]) as usize) * size[2] + (q[2] - mn[2]) as usize;
    let mut shut = vec![false; size[0] * size[1] * size[2]];
    for (p, state) in blocks {
        for k in 0..8 {
            let h = [k & 1, k >> 1 & 1, k >> 2];
            shut[index([0, 1, 2].map(|a| 2 * p[a] + h[a]))] = full(state, h);
        }
    }
    // (Only the roofs are asked: a wall is shut whatever its doors and its
    // windows are, and a Japanese house's front stands open.)
    let cells: HashSet<[i32; 3]> = b.cells.iter().filter(|c| c.kind == CellKind::Room).map(|c| [0, 1, 2].map(|k| c.at[k] - lo[k])).collect();
    for &[x, f, z] in &cells {
        let (x0, z0) = (x * (cw - 1), z * (cd - 1));
        for i in 0..cw.max(cd) {
            let sides = [([-1, 0], [0, i]), ([1, 0], [cw - 1, i]), ([0, -1], [i, 0]), ([0, 1], [i, cd - 1])];
            for (_, [a, c]) in sides.into_iter().filter(|(d, [a, c])| *a < cw && *c < cd && !cells.contains(&[x + d[0], f, z + d[1]])) {
                for q in (0..2 * ch).flat_map(|h| (0..4).map(move |k| [2 * (x0 + a) + (k & 1), 2 * f * ch + h, 2 * (z0 + c) + (k >> 1)])) {
                    shut[index(q)] = true;
                }
            }
        }
    }
    let mut stack = vec![[mn[0], mx[1], mn[2]]];
    shut[index(stack[0])] = true;
    let mut air = HashSet::new();
    let inside: HashSet<[i32; 3]> = b
        .cells
        .iter()
        .filter(|c| c.kind == CellKind::Room)
        .flat_map(|c| {
            let from = [(c.at[0] - lo[0]) * (cw - 1), (c.at[1] - lo[1]) * ch, (c.at[2] - lo[2]) * (cd - 1)];
            (1..cw - 1).flat_map(move |x| (1..ch).flat_map(move |y| (1..cd - 1).map(move |z| [from[0] + x, from[1] + y, from[2] + z])))
        })
        .collect();
    while let Some(q) = stack.pop() {
        air.insert(q.map(|v| v.div_euclid(2)));
        for (k, d) in [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
            let mut n = q;
            n[k] += d;
            if (mn[k]..=mx[k]).contains(&n[k]) && !std::mem::replace(&mut shut[index(n)], true) {
                stack.push(n);
            }
        }
    }
    air.into_iter().filter(|p| inside.contains(p)).collect()
}

fn draws(mut x: u64) -> impl FnMut(u64) -> u64 {
    move |n| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) % n
    }
}

/// Houses grown cell by cell as in the Designer, of every size, wealth and
/// roof, in every style: from the sky one gets into none of their rooms.
#[test]
fn no_room_is_open_to_the_sky() {
    let mut draw = draws(11);
    let mut count: BTreeMap<Option<u8>, [usize; 3]> = BTreeMap::new();
    let mut worst: Vec<(usize, String)> = Vec::new();
    for n in 0..4000 {
        let style = STYLES[n % 4];
        let mut cells = BTreeSet::from([[0, 0, 0]]);
        let most = 2 + draw(8) as usize;
        while cells.len() < most {
            let mut at = *cells.iter().nth(draw(cells.len() as u64) as usize).unwrap();
            match draw(5) {
                0 => at[0] += 1,
                1 => at[0] -= 1,
                2 => at[2] += 1,
                3 => at[2] -= 1,
                _ => at[1] = (at[1] + 1).min(2),
            }
            cells.insert(at);
        }
        let mut b = house(&rooms(&cells.iter().copied().collect::<Vec<_>>()), style);
        let size = 5 + draw(4) as i32;
        b.cell = [size, 5, size];
        b.seed = draw(60);
        b.params.insert("wealth".into(), 1.0 + draw(3) as f32);
        for key in ["jetty", "dormer"] {
            if draw(3) == 0 {
                b.params.insert(key.into(), 1.0);
            }
        }
        // As most houses are; a roof asked for them all; or one by one.
        match draw(6) {
            0 => _ = b.params.insert("roof".into(), draw(4) as f32),
            1 => cells.iter().for_each(|c| _ = b.params.insert(rule_key(*c, "roof"), draw(4) as f32)),
            _ => {}
        }
        let open = open(&b, &b.blocks().into_iter().collect());
        let c = count.entry(style).or_default();
        c[0] += 1;
        if !open.is_empty() {
            c[1] += 1;
            c[2] += open.len();
            worst.push((cells.len(), format!("{} blocks: style {style:?}, {:?}, seed {}, {:?}, {cells:?}: {:?}", open.len(), b.cell, b.seed, b.params, open.iter().next_back())));
        }
    }
    println!("by style: houses, those with an open room, blocks of room open: {count:?}");
    worst.sort();
    assert!(worst.is_empty(), "{} houses are open, such as {:#?}", worst.len(), &worst[..worst.len().min(8)]);
}

/// The owner's house: a row of cells beside a longer one, their roofs side by
/// side. The course at the bottom of their valley is whole from end to end.
#[test]
fn two_roofs_side_by_side_have_a_closed_valley() {
    for size in 5..=8 {
        for wealth in [1.0, 3.0] {
            let mut b = house(&rooms(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0], [1, 0, 1], [2, 0, 1], [3, 0, 1]]), None);
            b.cell = [size, 5, size];
            b.params.insert("wealth".into(), wealth);
            let blocks: Blocks = b.blocks().into_iter().collect();
            for x in size - 1..=4 * (size - 1) {
                let s = &blocks[&[x, 5, size - 1]];
                assert!((0..8).all(|k| full(s, [k & 1, k >> 1 & 1, k >> 2])), "{size}: {s} at {x}");
            }
            assert_eq!(open(&b, &blocks), BTreeSet::new());
        }
    }
}

/// Gardens side by side, and terraces, are one: random ones have a fence at
/// each of their outer columns that no wall takes, and at no other.
#[test]
fn a_fence_runs_only_round_gardens_side_by_side() {
    let mut draw = draws(5);
    let mut within = 0;
    for n in 0..400 {
        let (kind, f) = if n % 2 == 0 { (CellKind::Garden, 0) } else { (CellKind::Terrace, 1) };
        let mut yard = BTreeSet::from([[1, 0]]);
        while yard.len() < 1 + n % 6 {
            let [x, z] = *yard.iter().nth(draw(yard.len() as u64) as usize).unwrap();
            let to = [[x + 1, z], [x, z + 1], [x, z - 1]][draw(3) as usize];
            yard.insert(to);
        }
        let mut cells = rooms(&[[0, 0, 0], [0, 1, 0]]);
        if f == 1 {
            cells.extend(yard.iter().map(|&[x, z]| ([x, 0, z], CellKind::Room)));
        }
        cells.extend(yard.iter().map(|&[x, z]| ([x, f, z], kind)));
        let mut b = house(&cells, None);
        let size = 5 + draw(4) as i32;
        b.cell = [size, 5, size];
        b.seed = n as u64;
        let (lo, _) = b.cell_bounds();
        let p = size - 1;
        let of = |c: [i32; 2]| (0..size).flat_map(move |x| (0..size).map(move |z| [(c[0] - lo[0]) * p + x, (c[1] - lo[2]) * p + z]));
        let columns: BTreeSet<[i32; 2]> = yard.iter().flat_map(|&c| of(c)).collect();
        let house: BTreeSet<[i32; 2]> = of([0, 0]).collect();
        let blocks: Blocks = b.blocks().into_iter().collect();
        for &[x, z] in columns.iter().filter(|c| !house.contains(*c)) {
            let outer = (-1..=1).any(|i| (-1..=1).any(|k| !columns.contains(&[x + i, z + k])));
            // (The chimney of the rooms under a terrace takes the place of one,
            // and so do a shutter and a door's way out along the house.)
            let on = blocks.get(&[x, 5 * f + 1, z]).map_or("", String::as_str);
            let taken = on.ends_with("bricks") || on.contains("campfire") || (-1..=1).any(|i| (-1..=1).any(|k| house.contains(&[x + i, z + k])));
            assert!(on.contains("_fence") == outer || (outer && taken), "{yard:?} of {size}, {kind:?} at {x} {z}: {on:?}");
            within += usize::from(!outer && (x % p == 0 || z % p == 0));
        }
    }
    assert!(within > 1000, "{within} columns between two gardens");
}
