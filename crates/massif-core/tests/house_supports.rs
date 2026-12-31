//! What carries the cells of a house laid over the void, on every small
//! shape; and that the houses saved before are laid as they were.

use massif_core::house::rule_key;
use massif_core::settlements::{Building, BuildingSource, Cell, CellKind};
use massif_core::supports::{self, Support, held, over_void};
use std::collections::{BTreeMap, HashMap, HashSet};

fn house(cells: &[([i32; 3], CellKind)]) -> Building {
    let mut b = Building::new(1, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
    b.cells = cells.iter().map(|&(at, kind)| Cell { at, kind }).collect();
    b
}

fn rooms(cells: &[[i32; 3]]) -> Building {
    let mut b = house(&cells.iter().map(|&at| (at, CellKind::Room)).collect::<Vec<_>>());
    supports::mark(&mut b);
    b
}

/// What a block can rest on or hang from.
fn firm(state: &str) -> bool {
    !["air", "lantern", "ladder", "door", "pane", "carpet", "vine", "flower", "poppy", "cornflower", "bluet", "allium", "campfire", "_bed"].iter().any(|w| state.contains(w))
}

/// The blocks of `blocks` one gets to from the ground through firm blocks
/// under `most`.
fn standing(blocks: &HashMap<[i32; 3], String>, most: i32) -> HashSet<[i32; 3]> {
    let mut stack: Vec<[i32; 3]> = blocks.iter().filter(|(p, s)| p[1] == 0 && firm(s)).map(|(p, _)| *p).collect();
    let mut seen = HashSet::new();
    while let Some(p @ [x, y, z]) = stack.pop() {
        if y < most && blocks.get(&p).is_some_and(|s| firm(s)) && seen.insert(p) {
            stack.extend([[x + 1, y, z], [x - 1, y, z], [x, y + 1, z], [x, y - 1, z], [x, y, z + 1], [x, y, z - 1]]);
        }
    }
    seen
}

/// What `b` lacks for every cell of it over the void to be carried from the
/// ground up, walked under and lived in.
fn faults(b: &Building) -> Vec<String> {
    let mut out = Vec::new();
    macro_rules! want {
        ($ok:expr, $($what:tt)*) => {
            if !$ok {
                out.push(format!($($what)*));
            }
        };
    }
    let blocks: HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    let whole = standing(&blocks, i32::MAX);
    for (p, s) in supports::blocks(b) {
        // (Where a wall stands already, the wall is what carries.)
        want!(!firm(&s) || blocks.get(&p) != Some(&s) || whole.contains(&p), "{s} floats at {p:?}");
        if s.contains("ladder") {
            want!(blocks[&p].contains("ladder") && blocks.get(&[p[0] + 1, p[1], p[2]]).is_some_and(|w| firm(w)), "a ladder at {p:?} ({:?}) holds to {:?}", blocks.get(&p), blocks.get(&[p[0] + 1, p[1], p[2]]));
        }
        if s.contains("hanging=true") {
            want!(blocks.get(&[p[0], p[1] + 1, p[2]]).is_some_and(|w| firm(w)), "a lantern hangs from nothing");
        }
    }
    for ([x, y, z], _) in blocks.iter().filter(|(_, s)| s.contains("vine")) {
        want!(blocks.contains_key(&[x + 1, *y, *z]), "vines on nothing at {:?}", [x, y, z]);
    }
    for c in &b.cells {
        if !over_void(b, c.at) {
            continue;
        }
        let h = held(b, c.at).unwrap();
        let (x0, y, z0) = ((c.at[0] - lo[0]) * (cw - 1), (c.at[1] - lo[1]) * ch, (c.at[2] - lo[2]) * (cd - 1));
        if h.support != Support::None {
            let low = standing(&blocks, y);
            let under = (x0..x0 + cw).flat_map(|x| (z0..z0 + cd).map(move |z| [x, y - 1, z])).filter(|p| low.contains(p)).count();
            want!(under >= 2, "nothing under {:?} ({:?})", c.at, h);
        }
        want!(blocks.get(&[x0 + cw / 2, y, z0 + cd / 2]).is_some_and(|s| firm(s)), "no floor at {:?}", c.at);
        // The way over the ground under it, three high, out to each side that is open.
        let (mx, mz) = (x0 + cw / 2, z0 + cd / 2);
        let mut ways = vec![[mx, mz]];
        for (d, out) in [([1, 0], cw / 2), ([-1, 0], cw / 2), ([0, 1], cd / 2), ([0, -1], cd / 2)] {
            // (A long arch is 3 high in its middle, lower by its piers.)
            if !b.cells.iter().any(|o| [o.at[0], o.at[2]] == [c.at[0] + d[0], c.at[2] + d[1]]) && !(h.support == Support::Arch && h.run.len() == 2) {
                ways.extend((1..=out).map(|k| [mx + d[0] * k, mz + d[1] * k]));
            }
        }
        for [x, z] in ways {
            for h in 1..=3 {
                let s = blocks.get(&[x, h, z]);
                want!(s.is_none(), "{s:?} in the way at {:?}", [x, h, z]);
            }
        }
        // And in it, no roof of a lower part.
        for h in y + 1..y + 4 {
            let s = blocks.get(&[mx, h, mz]).map_or("", String::as_str);
            want!(!s.contains("stairs") && !s.contains("slab") && !s.contains("planks") && !s.contains("tiles"), "{s} in the room {:?}", c.at);
        }
    }
    out
}

/// Every house of up to six cells on the ground, three by two, with any of
/// the six over them.
#[test]
fn every_small_shape_is_carried_and_walked_under() {
    let place = |k: i32, y: i32| [k % 3, y, k / 3];
    let (mut n, mut bad) = (0, Vec::new());
    for ground in 1..64u32 {
        for up in 1..64u32 {
            let cells: Vec<[i32; 3]> = (0..6).filter(|k| ground >> k & 1 == 1).map(|k| place(k, 0)).chain((0..6).filter(|k| up >> k & 1 == 1).map(|k| place(k, 1))).collect();
            let mut b = rooms(&cells);
            b.seed = u64::from(ground * 64 + up);
            b.params.insert("wealth".into(), 1.0 + (up % 3) as f32);
            if supports::on(&b) {
                n += 1;
                bad.extend(faults(&b).into_iter().map(|f| (f, format!("{:?}", b.cells.iter().map(|c| c.at).collect::<Vec<_>>()))));
            }
        }
    }
    assert!(bad.is_empty(), "{} faults, such as {:#?}", bad.len(), bad.iter().step_by(bad.len() / 12 + 1).collect::<Vec<_>>());
    assert!(n > 2000, "{n} shapes over the void");
}

/// Higher up, with covered areas and terraces, larger cells, and each
/// support the user can ask for.
#[test]
fn storeys_kinds_sizes_and_choices_are_carried() {
    let mut x = 7u64;
    let mut draw = |n: u64| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) % n
    };
    let (mut seen, mut bad) = (HashSet::new(), Vec::new());
    for _ in 0..400 {
        let mut cells: BTreeMap<[i32; 3], CellKind> = BTreeMap::from([([0, 0, 0], CellKind::Room)]);
        for _ in 0..2 + draw(7) {
            let at = [draw(4) as i32, 0, draw(3) as i32];
            let (from, tall) = (draw(3) as i32, 1 + draw(2) as i32);
            // (A column has no gap: one cell over another or over the void.)
            if cells.keys().any(|c| c[0] == at[0] && c[2] == at[2]) {
                continue;
            }
            for y in from..from + tall {
                let kind = match draw(6) {
                    0 => CellKind::Canopy,
                    1 if y == from + tall - 1 && y > 0 => CellKind::Terrace,
                    _ => CellKind::Room,
                };
                cells.insert([at[0], y, at[2]], kind);
            }
        }
        let mut b = house(&cells.into_iter().collect::<Vec<_>>());
        let n = 5 + draw(4) as i32;
        b.cell = [n, 5, n];
        b.seed = draw(1000);
        supports::mark(&mut b);
        bad.extend(faults(&b).into_iter().map(|f| (f, format!("{:?} {:?}", b.cells, b.params))));
        for c in b.cells.clone() {
            for o in held(&b, c.at).map(|h| h.options).unwrap_or_default() {
                let mut b = b.clone();
                b.params.insert(rule_key(c.at, supports::RULE), o as i32 as f32);
                assert_eq!(held(&b, c.at).unwrap().support, o);
                seen.insert(o);
                bad.extend(faults(&b).into_iter().map(|f| (f, format!("{:?} {:?}", b.cells, b.params))));
            }
        }
    }
    assert!(bad.is_empty(), "{} faults, such as {:#?}", bad.len(), bad.iter().step_by(bad.len() / 12 + 1).collect::<Vec<_>>());
    assert_eq!(seen.len(), 4);
}

/// The support follows from the place: over a way between two parts, out of
/// a wall, alone; and changes with what is added or taken away.
#[test]
fn the_support_is_chosen_from_the_place() {
    let of = |cells: &[[i32; 3]], at: [i32; 3]| held(&rooms(cells), at).map(|h| h.support);
    let bridge = [[0, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0], [2, 0, 0]];
    assert_eq!(of(&bridge, [1, 1, 0]), Some(Support::Arch));
    assert_eq!(of(&bridge, [0, 1, 0]), None, "over a room");
    assert_eq!(of(&bridge[..3], [1, 1, 0]), Some(Support::Brackets));
    assert_eq!(of(&[[0, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0]], [1, 1, 0]), Some(Support::Posts), "two cells out");
    assert_eq!(of(&[[0, 0, 0], [3, 1, 0]], [3, 1, 0]), Some(Support::Posts), "alone");
    assert_eq!(of(&[[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 2, 0]], [1, 1, 0]), Some(Support::Posts), "a storey over it");
    // A bridge of two cells over a street: one arch, a lantern in its middle.
    let b = rooms(&[[0, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0], [3, 1, 0], [3, 0, 0]]);
    let blocks: HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
    assert!((5..12).all(|x| blocks.get(&[x, 4, 0]).is_some_and(|s| firm(s))), "from wall to wall");
    assert!((5..12).all(|x| !blocks.contains_key(&[x, 1, 0]) && !blocks.contains_key(&[x, 0, 2])), "the street goes on under it");
    assert!(blocks.get(&[8, 4, 2]).is_some_and(|s| s.contains("lantern[hanging=true")));
    // The part over the way has a door.
    assert!(blocks.get(&[14, 1, 0]).is_some_and(|s| s.contains("_door[")), "{:?}", blocks.get(&[14, 1, 0]));
    // The ground and its plants are cleared out of the way.
    assert!(b.inside(&b.world_blocks()).contains(&[8, 1, 2]));
}

/// The blocks of a house as a number (FNV-1a).
fn print(h: &mut u64, b: &Building) {
    for (p, s) in b.blocks() {
        for byte in format!("{p:?}{s}").bytes() {
            *h = (*h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Houses as they were saved before, with no mark of supports: the very same
/// blocks, those with a cell over the void too, but for the few whose attic
/// was open to the sky, which is closed now ([`CLOSED`]), and but for the
/// eaves that stood in the rooms of a wing beside them and the fences between
/// terraces side by side, which are gone, and the slits half a block high in
/// their valleys, closed too (`house_roofs.rs`).
#[test]
fn houses_saved_before_are_laid_as_they_were() {
    let (mut sum, mut n) = (0u64, 0);
    for up in 0..64u32 {
        for (k, kind) in CellKind::ALL.into_iter().enumerate() {
            let mut cells = vec![([0, 0, 0], CellKind::Room), ([1, 0, 0], CellKind::Room), ([0, 0, 1], if k == 4 { CellKind::Garden } else { kind })];
            cells.extend((0..6).filter(|i| up >> i & 1 == 1).map(|i| ([i % 3, 1, i / 3], if i == 1 && k > 2 { CellKind::Terrace } else if i == 2 && k == 1 { kind } else { CellKind::Room })));
            let mut b = house(&cells);
            b.seed = u64::from(up) * 5 + k as u64;
            b.cell = [5 + (up % 4) as i32, 5, 5 + (up % 4) as i32];
            b.params.insert("wealth".into(), 1.0 + (up % 3) as f32);
            b.params.insert("jetty".into(), (up % 2) as f32);
            if CLOSED.contains(&(up, k)) {
                continue;
            }
            let mut h = 0;
            print(&mut h, &b);
            (sum, n) = (sum.wrapping_add(h), n + 1);
        }
    }
    assert_eq!((n, sum), (296, 0x3764_78c8_7bc4_4a19), "{sum:#x}");
}

/// Those of these 320 houses a roof of which left an attic open.
const CLOSED: [(u32, usize); 24] = [(30, 0), (30, 2), (31, 0), (31, 2), (34, 0), (38, 0), (40, 0), (40, 1), (40, 2), (40, 3), (40, 4), (44, 1), (51, 0), (51, 1), (51, 2), (55, 0), (55, 1), (55, 2), (61, 0), (61, 2), (61, 3), (61, 4), (63, 3), (63, 4)];

/// The top storey of a house, with a part over the void or not, is closed: from the air
/// round it one gets neither into its rooms nor under its roofs.
#[test]
fn every_top_storey_is_closed_under_its_roofs() {
    let places: Vec<[i32; 2]> = (0..3).flat_map(|x| (0..2).map(move |z| [x, z])).collect();
    let mut open = Vec::new();
    for up in 1u32..64 {
        for down in [1u32, 9, 18, 63] {
            let of = |bits: u32, y: i32| places.iter().enumerate().filter(move |(k, _)| bits >> k & 1 == 1).map(move |(_, p)| [p[0], y, p[1]]);
            let cells: Vec<[i32; 3]> = of(down, 0).chain(of(up, 1)).collect();
            let b = rooms(&cells);
            let blocks: HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
            let (lo, _) = b.cell_bounds();
            let [cw, ch, cd] = b.cell;
            let (from, to) = ([-3, ch + 1, -3], [3 * cw + 3, ch + 24, 2 * cd + 3]);
            let mut stack = vec![from];
            let mut air = HashSet::from([from]);
            while let Some(p) = stack.pop() {
                for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                    let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                    if (0..3).all(|k| (from[k]..=to[k]).contains(&q[k])) && !blocks.contains_key(&q) && air.insert(q) {
                        stack.push(q);
                    }
                }
            }
            for c in cells.iter().filter(|c| c[1] == 1) {
                let at = [(c[0] - lo[0]) * (cw - 1) + cw / 2, ch + 3, (c[2] - lo[2]) * (cd - 1) + cd / 2];
                if air.contains(&at) {
                    open.push((cells.clone(), *c));
                }
            }
        }
    }
    assert!(open.is_empty(), "{} rooms open to the sky, such as {:?}", open.len(), &open[..open.len().min(6)]);
}

/// Each window of a house changed in the Designer has a pair of shutters, or
/// none.
#[test]
fn shutters_go_in_pairs() {
    let mut pairs = 0;
    for up in 0..64u32 {
        for seed in 2..8u64 {
            let mut cells = vec![[0, 0, 0], [1, 0, 0]];
            cells.extend((0..6).filter(|i| up >> i & 1 == 1).map(|i| [i % 3, 1, i / 3]));
            let mut b = rooms(&cells);
            b.seed = seed;
            b.cell = [5 + (up % 4) as i32, 5, 5 + (up % 4) as i32];
            b.params.insert("wealth".into(), 1.0 + (up % 3) as f32);
            b.params.insert(massif_core::house::PAIRED.into(), 1.0);
            let blocks: HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
            let glass = |p: [i32; 3]| blocks.get(&p).is_some_and(|s| s.contains("pane"));
            let shutter = |p: [i32; 3]| blocks.get(&p).is_some_and(|s| s.contains("trapdoor") && s.contains("open=true"));
            for p in blocks.keys().filter(|p| glass(**p)) {
                for (along, out) in [([1, 0], [0, -1]), ([1, 0], [0, 1]), ([0, 1], [-1, 0]), ([0, 1], [1, 0])] {
                    let at = |k: i32, d: i32| [p[0] + along[0] * k + out[0] * d, p[1], p[2] + along[1] * k + out[1] * d];
                    // From the first pane of a window in a wall along `along`.
                    if glass(at(-1, 0)) || !blocks[p].contains(if along[0] == 1 { "east=true" } else { "north=true" }) {
                        continue;
                    }
                    let n = (1..).find(|k| !glass(at(*k, 0))).unwrap();
                    let (l, r) = (shutter(at(-1, 1)), shutter(at(n, 1)));
                    assert_eq!(l, r, "one shutter at {p:?} of {cells:?}, seed {seed}, cells of {:?}", b.cell);
                    pairs += usize::from(l);
                }
            }
        }
    }
    assert!(pairs > 1000, "{pairs} pairs");
    println!("{pairs} pairs of shutters");
}
