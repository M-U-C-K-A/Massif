//! The houses of the cells: a building's rooms laid as a timber-framed
//! house under a roof by the Medieval pack's rules.
//!
//! - Cells side by side share the wall between them, so that a house of n
//!   cells is 4n + 1 blocks across: always odd, its doors, windows and
//!   ridge on a middle column.
//! - A stone plinth, spruce posts at the corners and wherever two cells
//!   meet, beams round each storey, a white infill with a window in the
//!   middle of each cell's face, a door at the front.
//! - Over each rectangle of the top cells, a roof along its longer side:
//!   one spruce eave row a block out, then deepslate tiles up to a slab at
//!   the apex. The roof runs over the gables, and a block out from each a
//!   spruce barge board of stairs stacked bottom and top up the slope, an
//!   upside-down stair facing the house and a slab at its apex. The gables
//!   under it are timber, a spruce post in the middle and the infill round
//!   it. A wing that meets the rest of the house has its ridge away from
//!   it and no gable on that end.

use crate::settlements::{Building, CellKind};
use std::collections::{HashMap, HashSet};

/// The blocks of a house, by what they are to it.
pub struct Style {
    /// The stone of the plinth and the ground floor, a mix drawn block by
    /// block; and that of their corners and round the door.
    pub stone: [&'static str; 4],
    pub corner_stone: &'static str,
    /// The whole ground floor of stone (wealth 2), else a plinth two
    /// blocks high under the timber (wealth 1).
    pub stone_ground: bool,
    /// The posts and beams: a log, `axis=` added.
    pub frame: &'static str,
    pub infill: &'static str,
    pub floor: &'static str,
    /// The roof's tiles: stairs, the apex's slab and a whole block (the
    /// courses and the ridge's sides); deepslate on a rich house, oak on
    /// the others.
    pub tiles: &'static str,
    pub apex: &'static str,
    pub tile_block: &'static str,
}

/// The roof's blocks, the same for every house: the pack's rule.
const EAVE: &str = "minecraft:spruce_stairs";
const BARGE: &str = "minecraft:spruce_stairs";
const BARGE_APEX: &str = "minecraft:spruce_slab[type=bottom]";
/// The stone foot of a post.
const WALL_FOOT: &str = "minecraft:stone_brick_wall[east=none,north=none,south=none,up=true,waterlogged=false,west=none]";

/// The style of a building of `wealth` (the Designer's 1–5: under 2.5 the
/// pack's wealth 1, from 2.5 its wealth 2) drawn by `seed`. Wealth 1: a
/// plinth of cobblestone (a little mossy cobblestone and andesite) two
/// blocks high under the timber; wealth 2: a ground floor of stone bricks
/// and polished andesite, chiseled stone at its corners and round the door.
/// Dark oak or stripped dark oak posts; plaster between them, calcite or
/// (one house in three) white terracotta.
pub fn style(wealth: f32, seed: u64) -> Style {
    let rich = wealth >= 2.5;
    let middle = !rich && wealth >= 1.75;
    Style {
        stone: if rich {
            ["minecraft:stone_bricks", "minecraft:stone_bricks", "minecraft:polished_andesite", "minecraft:stone_bricks"]
        } else if middle {
            ["minecraft:stone_bricks", "minecraft:cobblestone", "minecraft:mossy_stone_bricks", "minecraft:stone_bricks"]
        } else {
            ["minecraft:cobblestone", "minecraft:cobblestone", "minecraft:mossy_cobblestone", "minecraft:andesite"]
        },
        corner_stone: if rich { "minecraft:chiseled_stone_bricks" } else { "minecraft:cobblestone" },
        stone_ground: rich,
        tiles: if rich { "minecraft:deepslate_tile_stairs" } else { "minecraft:oak_stairs" },
        apex: if rich { "minecraft:deepslate_tile_slab[type=bottom]" } else { "minecraft:oak_slab[type=bottom]" },
        tile_block: if rich { "minecraft:deepslate_tiles" } else { "minecraft:oak_planks" },
        frame: if seed.is_multiple_of(2) { "minecraft:dark_oak_log" } else { "minecraft:stripped_dark_oak_log" },
        infill: if seed % 3 == 2 { "minecraft:white_terracotta" } else { "minecraft:calcite" },
        floor: "minecraft:spruce_planks",
    }
}

/// A block of `mix` for column `x`, `z` at `y`: the same each time.
fn pick(mix: &[&'static str; 4], x: i32, y: i32, z: i32, seed: u64) -> &'static str {
    let h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ (z as u64).wrapping_mul(0x1656_67b1_9e37_79f9) ^ seed;
    mix[((h >> 29) % 4) as usize]
}

/// Set on a house changed in the Designer: its windows have a pair of shutters
/// or none, where the houses made before could have a single one.
pub const PAIRED: &str = "shutter pairs";

/// Overrides live in the existing params map, keyed by the original grid
/// coordinate, so growing to the west never reassigns a neighbour's rule.
pub fn rule_key([x, y, z]: [i32; 3], rule: &str) -> String {
    format!("cell.{x}.{y}.{z}.{rule}")
}

fn rule(b: &Building, at: [i32; 3], key: &str) -> i32 {
    b.params.get(&rule_key(at, key)).or_else(|| b.params.get(key)).copied().unwrap_or_default() as i32
}

fn pane(along_x: bool) -> String {
    let z = !along_x;
    format!("minecraft:glass_pane[east={along_x},north={z},south={z},waterlogged=false,west={along_x}]")
}

const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

/// The blocks of the rooms of `b` (its other cells are laid apart), from
/// its corner before it is turned, and the door at the front of its first
/// room on the ground. `b.cell` is a cell's size, walls included: cells
/// side by side are `cell - 1` apart, sharing a wall.
pub fn rooms(b: &Building) -> Vec<([i32; 3], String)> {
    // The roofs as they always were, unless one leaves an attic open to the
    // sky: closed then, and every other house is the same block for block.
    let from = u8::from(crate::supports::on(b));
    let roofed = |mend: bool| {
        let (first, closed) = laid(b, from, mend);
        if closed { first } else { (from + 1..=2).map(|way| laid(b, way, mend)).find(|(_, closed)| *closed).map_or(first, |(blocks, _)| blocks) }
    };
    // Nor a gap of half a block, as along a valley: its roofs are mended then.
    sealed(b, roofed(false), 0).or_else(|| sealed(b, roofed(true), 64)).unwrap_or_else(|| roofed(true))
}

/// Whether the eighth `h` (0 or 1 each way) of a block of a house is full, as
/// far as its roofs go: a stair's step and a slab's upper half are not.
fn fills(state: &str, h: [i32; 3]) -> bool {
    let has = |s: &str| state.contains(s);
    if has("_slab[") {
        return has("type=double") || (h[1] == 1) == has("type=top");
    }
    if !has("_stairs[") {
        return !["lantern", "ladder", "carpet", "vine", "campfire", "trapdoor", "_fence", "chain", "_bed[", "rod["].iter().any(|w| has(w)) && !crate::structures::is_wild_plant(state);
    }
    if (h[1] == 1) == has("half=top") {
        return true;
    }
    // How far toward the side it rises to, and toward that side's left.
    let (toward, left) = match FACINGS.iter().position(|f| has(&format!("facing={f}"))) {
        Some(0) => (h[2] == 0, h[0] == 0),
        Some(1) => (h[0] == 1, h[2] == 0),
        Some(2) => (h[2] == 1, h[0] == 1),
        _ => (h[0] == 0, h[2] == 1),
    };
    match ["inner_left", "inner_right", "outer_left", "outer_right"].iter().position(|w| has(w)) {
        Some(0) => toward || left,
        Some(1) => toward || !left,
        Some(2) => toward && left,
        Some(_) => toward && !left,
        None => toward,
    }
}

/// `laid`, the blocks of `b`, with no way left by its roofs from the sky into a
/// room, were it half a block wide: the tile such a way goes by is made whole,
/// or the last hole under the roof's edge walled, `most` of them; none if it is
/// open still. A closed house stays as it is.
fn sealed(b: &Building, laid: Vec<([i32; 3], String)>, most: usize) -> Option<Vec<([i32; 3], String)>> {
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    let (px, pz) = ((cw - 1).max(1), (cd - 1).max(1));
    let room: HashSet<[i32; 3]> = b.cells.iter().filter(|c| c.kind == CellKind::Room).map(|c| [0, 1, 2].map(|k| c.at[k] - lo[k])).collect();
    if room.len() < 2 || cw < 3 || cd < 3 {
        return Some(laid);
    }
    let s = style(b.params.get("wealth").copied().unwrap_or(2.0), b.seed);
    let mut out: HashMap<[i32; 3], String> = laid.into_iter().collect();
    let (mut mn, mut mx) = ([i32::MAX; 3], [i32::MIN; 3]);
    for p in out.keys() {
        for k in 0..3 {
            (mn[k], mx[k]) = (mn[k].min(2 * p[k] - 2), mx[k].max(2 * p[k] + 3));
        }
    }
    let size = [0, 1, 2].map(|k| (mx[k] - mn[k] + 1) as usize);
    let index = |q: [i32; 3]| ((q[0] - mn[0]) as usize * size[1] + (q[1] - mn[1]) as usize) * size[2] + (q[2] - mn[2]) as usize;
    let eighth = |k: i32| [k & 1, k >> 1 & 1, k >> 2];
    let mut shut = vec![false; size[0] * size[1] * size[2]];
    for (p, state) in &out {
        let whole = (!state.contains("_stairs[") && !state.contains("_slab[")).then(|| fills(state, [0; 3]));
        for h in (0..8).map(eighth) {
            shut[index([0, 1, 2].map(|a| 2 * p[a] + h[a]))] = whole.unwrap_or_else(|| fills(state, h));
        }
    }
    // The walls are shut, whatever their doors and windows are: the roofs only.
    for &[x, f, z] in &room {
        let sides = (0..cd).flat_map(|i| [([-1, 0], [0, i]), ([1, 0], [px, i])]).chain((0..cw).flat_map(|i| [([0, -1], [i, 0]), ([0, 1], [i, pz])]));
        for (_, [i, k]) in sides.filter(|(d, _)| !room.contains(&[x + d[0], f, z + d[1]])) {
            for (y, h) in (f * ch..(f + 1) * ch).flat_map(|y| (0..8).map(move |k| (y, eighth(k)))) {
                let q = [2 * (x * px + i) + h[0], 2 * y + h[1], 2 * (z * pz + k) + h[2]];
                if (0..3).all(|k| (mn[k]..=mx[k]).contains(&q[k])) {
                    shut[index(q)] = true;
                }
            }
        }
    }
    let block = |q: [i32; 3]| q.map(|v| v.div_euclid(2));
    // The storeys' cells whose walls or inside `p` is in.
    let cell = |p: [i32; 3], edge: i32| {
        room.iter().any(|c| (c[1] * ch + 1 - edge..(c[1] + 1) * ch).contains(&p[1]) && (c[0] * px + 1 - edge..(c[0] + 1) * px + edge).contains(&p[0]) && (c[2] * pz + 1 - edge..(c[2] + 1) * pz + edge).contains(&p[2]))
    };
    let over = |p: [i32; 3]| room.iter().any(|c| (c[0] * px..=(c[0] + 1) * px).contains(&p[0]) && (c[2] * pz..=(c[2] + 1) * pz).contains(&p[2]));
    // Which of it is inside a room: where a way ends.
    let mut inside = vec![false; shut.len()];
    for c in &room {
        for x in 2 * (c[0] * px + 1)..2 * (c[0] + 1) * px {
            for y in 2 * (c[1] * ch + 1)..2 * (c[1] + 1) * ch {
                for z in 2 * (c[2] * pz + 1)..2 * (c[2] + 1) * pz {
                    if (mn[1]..=mx[1]).contains(&y) {
                        inside[index([x, y, z])] = true;
                    }
                }
            }
        }
    }
    for turn in 0.. {
        let start = [mn[0], mx[1], mn[2]];
        let mut from = vec![0u8; shut.len()];
        let mut line = std::collections::VecDeque::from([start]);
        from[index(start)] = 7;
        const STEPS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
        let mut found = None;
        while let Some(q) = line.pop_front() {
            if inside[index(q)] {
                found = Some(q);
                break;
            }
            for (k, d) in STEPS.iter().enumerate() {
                let n = [q[0] + d[0], q[1] + d[1], q[2] + d[2]];
                if (0..3).all(|k| (mn[k]..=mx[k]).contains(&n[k])) && !shut[index(n)] && from[index(n)] == 0 {
                    from[index(n)] = k as u8 + 1;
                    line.push_back(n);
                }
            }
        }
        let Some(mut q) = found else { break };
        if turn == most {
            return None;
        }
        let mut way = Vec::new();
        while q != start {
            way.push(block(q));
            let d = STEPS[from[index(q)] as usize - 1];
            q = [q[0] - d[0], q[1] - d[1], q[2] - d[2]];
        }
        let tile = |p: &&[i32; 3]| out.get(*p).is_some_and(|t| t == s.apex || [s.tiles, EAVE, BARGE].iter().any(|w| t.starts_with(w))) && !cell(**p, 1);
        // The first block of it with the sky over it, or the last before.
        let roofed = |p: &[i32; 3]| (p[1] + 1..=mx[1] / 2).any(|y| out.contains_key(&[p[0], y, p[2]]));
        let free = |p: &&[i32; 3]| !out.contains_key(*p) && !cell(**p, 0);
        let hole = way.iter().find(|p| !roofed(p)).filter(|p| over(**p) && free(p)).or_else(|| way.iter().take_while(|p| roofed(p)).filter(free).last());
        let (p, with) = way.iter().find(tile).map(|p| (*p, s.tile_block)).or(hole.map(|p| (*p, s.infill)))?;
        out.insert(p, with.to_owned());
        for h in (0..8).map(eighth) {
            shut[index([0, 1, 2].map(|a| 2 * p[a] + h[a]))] = true;
        }
    }
    let mut v: Vec<_> = out.into_iter().collect();
    v.sort_by_key(|(p, _)| *p);
    Some(v)
}

/// Whether one gets, from the air round the house `out` whose top cells are
/// `top`, into one of them: through a gap of its roof.
fn open_to_the_sky(out: &HashMap<[i32; 3], String>, top: &HashSet<[i32; 3]>, [cw, ch, cd]: [i32; 3]) -> bool {
    let (mut mn, mut mx) = ([i32::MAX; 3], [i32::MIN; 3]);
    for p in out.keys() {
        for k in 0..3 {
            (mn[k], mx[k]) = (mn[k].min(p[k] - 1), mx[k].max(p[k] + 1));
        }
    }
    let storeys: HashSet<i32> = top.iter().map(|c| c[1]).collect();
    storeys.into_iter().any(|f| {
        let from = [mn[0], mx[1], mn[2]];
        let (mut stack, mut air) = (vec![from], HashSet::from([from]));
        while let Some(p) = stack.pop() {
            for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                if (0..3).all(|k| (mn[k]..=mx[k]).contains(&q[k])) && q[1] > f * ch && !out.contains_key(&q) && air.insert(q) {
                    stack.push(q);
                }
            }
        }
        top.iter().filter(|c| c[1] == f).any(|c| (2..ch).any(|y| air.contains(&[c[0] * (cw - 1).max(1) + cw / 2, f * ch + y, c[2] * (cd - 1).max(1) + cd / 2])))
    })
}

/// Whether a block of a roof is of the boards along a gable's edge, or of its
/// eaves, of the same wood.
fn is_board(state: &str) -> bool {
    state.starts_with(BARGE) || state == BARGE_APEX
}

/// What lies where a course of tiles meets another roof's as high, `a` and `b`:
/// either alone would leave half a block open under the tiles it does not
/// rise to. A whole block between two slopes face to face, an inner corner
/// between two square to each other; none if `a` closes both by itself.
fn valley(a: &str, b: &str, s: &Style) -> Option<String> {
    // The sides a block rises to: a bit each, in the order of `FACINGS`.
    let rises = |state: &str| {
        if state == s.apex {
            return Some(0u8);
        }
        if state == s.tile_block {
            return Some(15);
        }
        let rest = state.strip_prefix(s.tiles)?.strip_prefix("[facing=")?;
        let k = FACINGS.iter().position(|f| rest.starts_with(f))?;
        let next = if rest.contains("inner_right") { 1 << ((k + 1) % 4) } else if rest.contains("inner_left") { 1 << ((k + 3) % 4) } else { 0 };
        Some(1 << k | next)
    };
    let (own, both) = (rises(a)?, rises(a)? | rises(b)?);
    if own == both {
        return None;
    }
    let has = |k: usize| both >> (k % 4) & 1 == 1;
    Some(match (both.count_ones(), (0..4).find(|&k| has(k) && has(k + 1))) {
        (1, _) => b.to_owned(),
        (2, Some(k)) => format!("{}[facing={},half=bottom,shape=inner_right]", s.tiles, FACINGS[k]),
        _ => s.tile_block.to_owned(),
    })
}

/// A window's panes, and the places of its shutters, a pair a row.
type Window = (Vec<[i32; 3]>, Vec<[[i32; 3]; 2]>);

/// [`rooms`], its roofs laid one of three ways: 0, a wing's ridge always runs
/// into the roof it meets; 1, along the wing's longer side; 2, each is closed
/// by a gable at its own ends too. With `mend`, no gap is left where they meet
/// each other or a wall. And whether they leave no attic open.
fn laid(b: &Building, way: u8, mend: bool) -> (Vec<([i32; 3], String)>, bool) {
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    let (px, pz) = ((cw - 1).max(1), (cd - 1).max(1));
    let s = style(b.params.get("wealth").copied().unwrap_or(2.0), b.seed);
    let room: HashSet<[i32; 3]> = b.cells.iter().filter(|c| c.kind == CellKind::Room).map(|c| [c.at[0] - lo[0], c.at[1] - lo[1], c.at[2] - lo[2]]).collect();
    // What carries the cells over the void, laid before all that would stand
    // in its way; and the ways left to walk under them.
    let carried = crate::supports::blocks(b);
    let passages = crate::supports::passages(b);
    let arched = crate::supports::arched(b);
    let passage = |x: i32, y: i32, z: i32| passages.get(&[x, z]).is_some_and(|floor| y < *floor);
    if room.is_empty() {
        return (carried.into_iter().collect(), true);
    }
    let mut out: HashMap<[i32; 3], String> = HashMap::new();
    let covered: HashSet<_> = b.cells.iter().map(|c| [c.at[0] - lo[0], c.at[1] - lo[1], c.at[2] - lo[2]]).collect();
    let floors: std::collections::BTreeSet<i32> = room.iter().map(|c| c[1]).collect();
    // The door's column, in the middle of the front of the first room on
    // the ground; shutters on two houses in three.
    // In the middle of the front of the row of rooms the first one stands
    // in, its windows round it.
    let door_at = room.iter().filter(|c| c[1] == 0).min_by_key(|c| (c[2], c[0])).map(|c| {
        let (mut a, mut e) = (c[0], c[0]);
        while room.contains(&[a - 1, 0, c[2]]) {
            a -= 1;
        }
        while room.contains(&[e + 1, 0, c[2]]) {
            e += 1;
        }
        ((a * px + (e + 1) * px) / 2, c[2] * pz)
    });
    // A chapel or a tower: of stone throughout, with neither chimney, nor
    // shutters, nor flower boxes, nor a house's furniture; the top of a
    // chapel's tower open on its four sides round its bell.
    let kind = match &b.source {
        crate::settlements::BuildingSource::Architecture { style, .. } => style.as_str(),
        _ => "",
    };
    let (chapel, stone_only) = (kind == "Chapel", kind == "Chapel" || kind == "Tower");
    // (In a house changed in the Designer each window has a pair or none.)
    let paired = b.params.get(PAIRED).is_some_and(|v| *v > 0.0);
    let mut windows_of: std::collections::BTreeMap<[i32; 3], Window> = std::collections::BTreeMap::new();
    let shutters = !(b.seed / 2).is_multiple_of(3) && !stone_only;
    // (Its gables of stone too, round a post of basalt.)
    let s = if stone_only {
        Style {
            infill: s.stone[0],
            frame: "minecraft:polished_basalt",
            tiles: "minecraft:deepslate_tile_stairs",
            apex: "minecraft:deepslate_tile_slab[type=bottom]",
            tile_block: "minecraft:deepslate_tiles",
            ..s
        }
    } else {
        s
    };
    let highest = *floors.last().unwrap();
    let mut decor = std::collections::BTreeMap::new();
    let source = |x: i32, f: i32, z: i32| [x + lo[0], f + lo[1], z + lo[2]];
    // One extra block on the front and back of a continuous top storey.
    // Reserve both sides together to keep the gable centred.
    let jet = highest > 0
        && b.params.get("jetty").is_some_and(|v| *v > 0.0)
        && b.cells.iter().all(|c| c.kind == CellKind::Room)
        && room.iter().filter(|c| c[1] == highest).all(|c| room.contains(&[c[0], highest - 1, c[2]]))
        && room.iter().filter(|c| c[1] == highest - 1).all(|c| room.contains(&[c[0], highest, c[2]]))
        && rectangles(&room.iter().filter(|c| c[1] == highest).copied().collect()).len() == 1;
    let mut order: Vec<_> = room.iter().copied().collect();
    order.sort();
    for &f in &floors {
        // The columns of a floor: each cell's, shared walls included.
        let mut cols: std::collections::BTreeSet<[i32; 2]> =
            room.iter().filter(|c| c[1] == f).flat_map(|c| (0..cw).flat_map(move |x| (0..cd).map(move |z| [c[0] * px + x, c[2] * pz + z]))).collect();
        let front = cols.iter().map(|p| p[1]).min().unwrap();
        let back = cols.iter().map(|p| p[1]).max().unwrap();
        if jet && f == highest {
            for [x, z] in cols.clone() {
                if z == front {
                    cols.insert([x, z - 1]);
                }
                if z == back {
                    cols.insert([x, z + 1]);
                }
            }
        }
        let inside = |x: i32, z: i32| cols.contains(&[x, z]);
        let y0 = f * ch;
        for &[x, z] in &cols {
            let out_x = !inside(x - 1, z) || !inside(x + 1, z);
            let out_z = !inside(x, z - 1) || !inside(x, z + 1);
            let diag = [(-1, -1), (1, -1), (-1, 1), (1, 1)].iter().any(|(dx, dz)| !inside(x + dx, z + dz));
            let edge = out_x || out_z;
            // A post at the corners (inner ones too) and where two cells
            // meet along a wall.
            let corner = (out_x && out_z) || (!edge && diag);
            let along = if out_z { x } else { z };
            let pitch = if out_z { px } else { pz };
            // Its wall's run, by offsets along it from this column, and the
            // posts on it: at its ends and where two cells meet, but for the
            // middle of the run, so that no post splits a front in two.
            let (step, side) = if !inside(x, z - 1) {
                ([1, 0], [0, -1])
            } else if !inside(x, z + 1) {
                ([1, 0], [0, 1])
            } else if !inside(x - 1, z) {
                ([0, 1], [-1, 0])
            } else {
                ([0, 1], [1, 0])
            };
            let on = |k: i32| inside(x + step[0] * k, z + step[1] * k) && !inside(x + step[0] * k + side[0], z + step[1] * k + side[1]);
            let (mut ra, mut rb) = (0, 0);
            while edge && !corner && on(ra - 1) {
                ra -= 1;
            }
            while edge && !corner && on(rb + 1) {
                rb += 1;
            }
            let post_at = |k: i32| k <= ra || k >= rb || ((along + k).rem_euclid(pitch) == 0 && ra + rb != 2 * k);
            let post = corner || (edge && post_at(0));
            // Its bay between two posts, and the panes in it: two windows two
            // wide round its middle, or one in the middle of a narrow bay.
            let (mut pa, mut pb) = (0, 0);
            while !post && !post_at(pa) {
                pa -= 1;
            }
            while !post && !post_at(pb) {
                pb += 1;
            }
            let (n, i) = (pb - pa - 1, -pa - 1);
            // The door's bay, on the ground: its windows out by its posts, a
            // pier between them and the door.
            let door_bay = f == 0
                && side == [0, -1]
                && door_at.is_some_and(|(qx, qz)| qz == z && {
                    let k = (qx - x) * step[0];
                    pa < k && k < pb
                });
            let glazed = |i: i32| {
                let d = 2 * i - (n - 1);
                if door_bay {
                    n >= 6 && if n % 2 == 1 { d.abs() == 4 || d.abs() == 6 } else { d.abs() == 5 || d.abs() == 7 }
                } else if n >= 6 {
                    if n % 2 == 1 { d.abs() == 2 || d.abs() == 4 } else { d.abs() == 3 || d.abs() == 5 }
                } else {
                    n >= 3 && d.abs() <= 1
                }
            };
            // A shutter beside a window but between two.
            // (Nor on the door's side of the windows by it, under a porch.)
            let shutter_at = |k: i32| {
                let d = (2 * (i + k) - (n - 1)).abs();
                !glazed(i + k) && !(n >= 6 && !door_bay && d <= 1 && !paired) && !(door_bay && d <= 2)
            };
            let axis = if out_z { "x" } else { "z" };
            let beam = format!("{}[axis={axis}]", s.frame);
            let floor = if f == 0 || (edge && stone_only) {
                pick(&s.stone, x, y0, z, b.seed).to_owned()
            } else if edge {
                beam.clone()
            } else {
                s.floor.to_owned()
            };
            out.insert([x, y0, z], floor);
            if !(edge || corner) {
                continue;
            }
            let ix = (x - i32::from(!inside(x + 1, z))).div_euclid(px);
            let iz = (z.clamp(front, back) - i32::from(!inside(x, z + 1))).div_euclid(pz);
            let at = source(ix, f, iz);
            let windows = rule(b, at, "windows");
            let finish = rule(b, at, "wall");
            // (None in a wall an arch springs from: its way stays plain.)
            let window = windows != 1 && edge && !post && glazed(i) && !(!inside(x + side[0], z + side[1]) && arched.get(&[x + side[0], z + side[1]]).is_some_and(|floor| y0 < *floor));
            let tall = ch >= 5 && (windows == 3 || (windows == 0 && f > 0 && s.stone_ground));
            // Two panes high (three on a tall one), from the second row.
            let head = if tall { (ch - 2).max(3) } else { (ch - 2).clamp(2, 3) };
            // (Oak or calcite asked for a room stands under another
            // storey too.)
            // (Timber over the void, light on what carries it.)
            let hangs = f > 0 && !passages.is_empty() && !covered.contains(&[ix, f - 1, iz]);
            let masonry = stone_only || finish == 3 || (finish == 0 && !hangs && (f < highest || (f == 0 && s.stone_ground)));
            for y in 1..ch {
                // The ground floor's stone: all of it (wealth 2), its corners
                // chiseled; or a plinth row under the timber (wealth 1).
                // (A storey of stone under another rises to its floor's beam:
                // one beam between two storeys, not two.)
                let stone = (y < ch - 1 || (masonry && (f < highest || stone_only))) && (masonry || (f == 0 && y == 1));
                let state = if window && (2..=head).contains(&y) {
                    if chapel && f == highest && f > 0 { "minecraft:air".to_owned() } else { pane(out_z) }
                } else if stone && post && masonry {
                    s.corner_stone.to_owned()
                } else if stone {
                    pick(&s.stone, x, y0 + y, z, b.seed).to_owned()
                } else if post {
                    format!("{}[axis=y]", s.frame)
                } else {
                    match finish {
                        1 => "minecraft:oak_planks",
                        2 => "minecraft:calcite",
                        _ => s.infill,
                    }
                    .to_owned()
                };
                out.insert([x, y0 + y, z], state);
            }
            // Defer all decoration until the roof, neighbouring rooms,
            // chimney and porch have claimed their exact volumes.
            if window
                && !(f == 0 && door_at == Some((x, z)))
                && let Some((dx, dz, facing)) =
                    [(0i32, -1i32, "north"), (1, 0, "east"), (0, 1, "south"), (-1, 0, "west")].into_iter().find(|(dx, dz, _)| !inside(x + dx, z + dz))
            {
                // (Its shutters' places, from the first pane of its window.)
                if paired {
                    let (l, r) = ((0..).find(|k| !glazed(i - k - 1)).unwrap_or(0), (0..).find(|k| !glazed(i + k + 1)).unwrap_or(0));
                    let at = |k: i32, h: i32| [x + dx + step[0] * k, y0 + h, z + dz + step[1] * k];
                    let panes = (-l..=r).map(|k| [x + step[0] * k, y0 + 2, z + step[1] * k]).collect();
                    windows_of.insert(at(-l, 2), (panes, (2..=head).map(|h| [at(-l - 1, h), at(r + 1, h)]).collect()));
                }
                if shutters && windows != 2 {
                    for k in [-1, 1].into_iter().filter(|&k| shutter_at(k)) {
                        for i in 2..=head {
                            let q = [x + dx + dz.abs() * k, y0 + i, z + dz + dx.abs() * k];
                            decor.insert(q, (dx, dz, format!("minecraft:spruce_trapdoor[facing={facing},half=bottom,open=true]")));
                        }
                    }
                }
                // A flower box under the windows of one bay in four: coarse
                // dirt in a box of open trapdoors, flowers on it.
                let roll = pick(&["", "", "box", ""], x + step[0] * pa, f, z + step[1] * pa, b.seed ^ 0x0062_6f78);
                if roll == "box" && !stone_only {
                    let flower = pick(&["minecraft:poppy", "minecraft:cornflower", "minecraft:azure_bluet", "minecraft:allium"], x, f, z, b.seed ^ 0x666c);
                    decor.insert([x + dx, y0 + 1, z + dz], (dx, dz, "minecraft:coarse_dirt".to_owned()));
                    decor.insert([x + dx, y0 + 2, z + dz], (dx, dz, flower.to_owned()));
                    decor.insert([x + 2 * dx, y0 + 1, z + 2 * dz], (dx, dz, format!("minecraft:spruce_trapdoor[facing={facing},half=bottom,open=true]")));
                    for k in [-1, 1].into_iter().filter(|&k| !glazed(i + k)) {
                        let face = if dz != 0 { if k < 0 { "west" } else { "east" } } else if k < 0 { "north" } else { "south" };
                        decor.insert([x + dx + dz.abs() * k, y0 + 1, z + dz + dx.abs() * k], (dx, dz, format!("minecraft:spruce_trapdoor[facing={face},half=bottom,open=true]")));
                    }
                } else if head + 1 < ch - 1 && windows != 2 && f < highest && !stone_only {
                    decor.insert([x + dx, y0 + head + 1, z + dz], (dx, dz, format!("minecraft:spruce_trapdoor[facing={facing},half=top,open=false]")));
                }
            }
        }
    }
    // The door, in the middle of the front of the first room on the
    // ground: before the roofs, which give way to it.
    if let Some((x, z)) = door_at {
        out.insert([x, 1, z], "minecraft:spruce_door[half=lower,facing=north,hinge=left]".to_owned());
        out.insert([x, 2, z], "minecraft:spruce_door[half=upper,facing=north,hinge=left]".to_owned());
        // Chiseled stone round the door of a stone ground floor; no awning
        // over it.
        out.entry([x, 0, z - 1]).or_insert_with(|| "minecraft:cobblestone_stairs[facing=south,half=bottom,shape=straight,waterlogged=false]".into());
        if s.stone_ground {
            for p in [[x - 1, 1, z], [x - 1, 2, z], [x + 1, 1, z], [x + 1, 2, z], [x, 3, z]] {
                out.insert(p, s.corner_stone.to_owned());
            }
            // A porch before the door of a richer house: a slab roof on two
            // spruce posts standing on stone feet, and beside it a lantern
            // on a stone foot.
            // (Under a cell over the void, the door has its shelter.)
            let porch = !(-1..=2).any(|dx| (1..=2).any(|dz| passage(x + dx, 1, z - dz)));
            for dz in (1..=2).filter(|_| porch) {
                for dx in -1..=1 {
                    out.insert([x + dx, 3, z - dz], "minecraft:spruce_slab[type=bottom]".to_owned());
                }
            }
            for dx in [-1, 1, 2].into_iter().filter(|_| porch) {
                out.entry([x + dx, 0, z - 2]).or_insert_with(|| s.corner_stone.into());
            }
            for dx in [-1, 1].into_iter().filter(|_| porch) {
                out.insert([x + dx, 1, z - 2], WALL_FOOT.to_owned());
                out.insert([x + dx, 2, z - 2], "minecraft:spruce_fence".to_owned());
            }
            if porch {
                out.insert([x + 2, 1, z - 2], WALL_FOOT.to_owned());
                out.insert([x + 2, 2, z - 2], "minecraft:spruce_fence".to_owned());
                out.insert([x + 2, 3, z - 2], "minecraft:lantern[hanging=false]".to_owned());
            }
        }
    }
    // A part of the ground floor apart from the first (over the way that a
    // bridge crosses) has a plain door of its own.
    let mut doors: Vec<(i32, i32)> = door_at.into_iter().collect();
    if let Some(first) = room.iter().filter(|c| c[1] == 0).min_by_key(|c| (c[2], c[0])) {
        for part in crate::supports::other_parts(b, source(first[0], 0, first[2])) {
            let part: HashSet<[i32; 2]> = part.iter().map(|c| [c[0] - lo[0], c[2] - lo[2]]).collect();
            let Some(&[a, row]) = part.iter().min_by_key(|c| (c[1], c[0])) else { continue };
            let e = (a..).take_while(|x| part.contains(&[*x, row])).last().unwrap_or(a);
            let (x, z) = ((a + e + 1) * px / 2, row * pz);
            out.insert([x, 1, z], "minecraft:spruce_door[half=lower,facing=north,hinge=left]".to_owned());
            out.insert([x, 2, z], "minecraft:spruce_door[half=upper,facing=north,hinge=left]".to_owned());
            out.insert([x, 3, z], if s.stone_ground || highest > 0 { s.corner_stone.to_owned() } else { s.infill.to_owned() });
            out.entry([x, 0, z - 1]).or_insert_with(|| "minecraft:cobblestone_stairs[facing=south,half=bottom,shape=straight,waterlogged=false]".into());
            doors.push((x, z));
        }
    }
    let other_door = |x: i32, y: i32, z: i32| doors.iter().skip(1).any(|d| y <= 3 && z == d.1 - 1 && (x - d.0).abs() <= 1);
    // (A wall stands before what leans on it, but a ladder goes up through
    // the floor it leads to.)
    for (p, state) in &carried {
        if state == crate::supports::DRESSED {
            // (An arch's jambs, up the walls it stands between.)
            out.insert(*p, state.clone());
        } else if state.contains("ladder") {
            out.insert(*p, state.clone());
            // (It holds to a post, in place of a window that would be there.)
            let post = [p[0] + 1, p[1], p[2]];
            if let Some(state) = carried.get(&post) {
                out.insert(post, state.clone());
            }
        } else {
            out.entry(*p).or_insert_with(|| state.clone());
        }
    }
    // The roofs: over each rectangle of the top cells, the largest first.
    let top: HashSet<[i32; 3]> = room.iter().filter(|c| !covered.contains(&[c[0], c[1] + 1, c[2]])).copied().collect();
    // Those with an end open to the rest of the house after the others:
    // their rows run on into the roofs they meet, the valleys.
    let mut roofs = Vec::new();
    // The largest of several at a level is the main body: its ridge along
    // its longer side, closed at both ends; the others are its wings.
    let mut rects = Vec::new();
    // Adjacent cells with matching roof intent form a single roof.
    for mode in 0..=3 {
        let group = top.iter().copied().filter(|&[x, f, z]| rule(b, source(x, f, z), "roof").clamp(0, 3) == mode).collect();
        rects.extend(rectangles(&group));
    }
    let area = |r: &([i32; 3], [i32; 3])| (r.1[0] - r.0[0] + 1) * (r.1[2] - r.0[2] + 1);
    let main_of = |f: i32| -> Option<([i32; 3], [i32; 3])> {
        let at: Vec<_> = rects.iter().filter(|r| r.0[1] == f).collect();
        if at.len() < 2 { None } else { at.into_iter().max_by_key(|r| (area(r), -r.0[2], -r.0[0])).copied() }
    };
    // A block column under a roof of the top cells at level `f`, eaves
    // included: where a wing's roof may run on to meet it.
    let roofed =
        |x: i32, z: i32, f: i32| top.iter().any(|c| c[1] == f && x >= c[0] * px - 1 && x <= (c[0] + 1) * px + 1 && z >= c[2] * pz - 1 && z <= (c[2] + 1) * pz + 1);
    for &(a, b2) in &rects {
        let f = a[1];
        // (Up to a cell over the void beside it a roof ends as at a wall.)
        let hung = |x: i32, z: i32| !passages.is_empty() && covered.contains(&[x, f + 1, z]) && !covered.contains(&[x, f, z]);
        let beside = (a[0]..=b2[0]).any(|x| hung(x, a[2] - 1) || hung(x, b2[2] + 1)) || (a[2]..=b2[2]).any(|z| hung(a[0] - 1, z) || hung(b2[0] + 1, z));
        let main = main_of(f) == Some((a, b2)) && !beside;
        // The rest of the house round it: cells beside it at its level or
        // above, which a roof's end must not stand in.
        let other =
            |x: i32, z: i32| hung(x, z) || (f..f + 8).any(|y| room.contains(&[x, y, z])) && !(a[0] <= x && x <= b2[0] && a[2] <= z && z <= b2[2] && top.contains(&[x, f, z]));
        let west = (a[2]..=b2[2]).any(|z| other(a[0] - 1, z));
        let east = (a[2]..=b2[2]).any(|z| other(b2[0] + 1, z));
        let north = (a[0]..=b2[0]).any(|x| other(x, a[2] - 1));
        let south = (a[0]..=b2[0]).any(|x| other(x, b2[2] + 1));
        let (across, deep) = (b2[0] - a[0] + 1, b2[2] - a[2] + 1);
        // The ridge along the longer side; a wing's away from what it meets.
        let roof_mode = rule(b, source(a[0], f, a[2]), "roof");
        let along_z = if roof_mode == 1 || roof_mode == 2 {
            roof_mode == 2
        } else if main {
            deep > across
        } else if way > 0 && deep != across {
            // (Across its longer side its ridge would pass over the roof it
            // meets, its end open to the sky.)
            deep > across
        } else if (north || south) && !(west || east) {
            true
        } else if (west || east) && !(north || south) {
            false
        } else {
            deep > across
        };
        let (x0, x1, z0, z1) = (a[0] * px, (b2[0] + 1) * px, a[2] * pz, (b2[2] + 1) * pz);
        let j = i32::from(jet && f == highest);
        let (z0, z1) = (z0 - j, z1 + j);
        let ytop = (f + 1) * ch - 1;
        // (A higher storey beside it closes its end.)
        let higher = |x: i32, z: i32| room.contains(&[x, f + 1, z]);
        let ends = if main {
            [true, true]
        } else if way > 1 && along_z {
            [!(a[0]..=b2[0]).any(|x| higher(x, a[2] - 1)), !(a[0]..=b2[0]).any(|x| higher(x, b2[2] + 1))]
        } else if way > 1 {
            [!(a[2]..=b2[2]).any(|z| higher(a[0] - 1, z)), !(a[2]..=b2[2]).any(|z| higher(b2[0] + 1, z))]
        } else if along_z {
            [!north, !south]
        } else {
            [!west, !east]
        };
        roofs.push(((x0, x1, z0, z1), ytop, along_z, ends, f, across * deep, roof_mode));
    }
    roofs.sort_by_key(|r| (-r.4, r.3.iter().filter(|e| !**e).count(), -r.5));
    // A roof stops at the wall of the rooms beside it: none of its eaves nor
    // of its boards stands in one of them.
    let within = |p: &[i32; 3]| {
        let y = p[1].div_euclid(ch);
        p[1].rem_euclid(ch) != 0
            && [0, 1].iter().any(|i| [0, 1].iter().any(|k| {
                let c = [(p[0] - i).div_euclid(px), y, (p[2] - k).div_euclid(pz)];
                room.contains(&c) && p[0] <= (c[0] + 1) * px && p[2] <= (c[2] + 1) * pz
            }))
    };
    let (mut shell, mut eaves) = (HashSet::new(), HashSet::new());
    for (walls, ytop, along_z, ends, f, _, mode) in roofs {
        let mut layer = HashMap::new();
        roof(&mut layer, walls, ytop, along_z, ends, &s, &|x, z| roofed(x, z, f));
        let (x0, x1, z0, z1) = walls;
        let (u0, u1, v0, v1) = if along_z { (x0, x1, z0, z1) } else { (z0, z1, x0, x1) };
        let local = |u, y, v| if along_z { [u, y, v] } else { [v, y, u] };
        // A clipped hip removes the last two courses at each free end.
        if mode == 3 && u1 - u0 >= 6 {
            for (end, v, step, dir) in [(0, v0 - 1, 1, if along_z { "south" } else { "east" }), (1, v1 + 1, -1, if along_z { "north" } else { "west" })] {
                if !ends[end] {
                    continue;
                }
                for k in 0..2 {
                    let h = ytop + (u1 - u0) / 2 - 1 + k;
                    for u in u0..=u1 {
                        let p = local(u, h, v + k * step);
                        if !layer.contains_key(&p) {
                            continue;
                        }
                        for y in h..=h + 3 {
                            layer.remove(&local(u, y, v + k * step));
                        }
                        layer.insert(p, format!("{}[facing={dir},half=bottom]", s.tiles));
                    }
                }
            }
        }
        // A dormer is allowed only on a wide, unobstructed slope.
        if b.params.get("dormer").map_or(s.stone_ground, |v| *v > 0.0) && u1 - u0 >= 8 && v1 - v0 >= 6 && f == highest && mode != 3 {
            let v = (v0 + v1) / 2;
            for k in -1..=1 {
                let x = v + k;
                layer.insert(local(u0, ytop + 1, x), s.tile_block.into());
                layer.insert(local(u0, ytop + 2, x), if k == 0 { "minecraft:glass".to_owned() } else { format!("{}[axis=y]", s.frame) });
                for u in u0..=u0 + 2 {
                    let dir = match (along_z, k < 0) {
                        (true, true) => "south",
                        (true, false) => "north",
                        (false, true) => "east",
                        _ => "west",
                    };
                    // (Where it meets the slope, the slope's own tiles beside
                    // it: a stair along it would leave a gap under the next.)
                    if mend && k != 0 && u == u0 + 2 {
                        continue;
                    }
                    layer.insert(local(u, ytop + 3, x), if k == 0 { s.tile_block.into() } else { format!("{BARGE}[facing={dir},half=bottom]") });
                    if k == 0 {
                        layer.insert(local(u, ytop + 4, x), s.apex.into());
                    }
                }
            }
        }
        // An end left to the rest of the house is a gable all the same where
        // no roof beside goes on from it: past a taller part half as wide, and
        // over one that is lower than its ridge. (Whole where the tiles of
        // that one run through it.)
        for (end, v, out_of) in [(0, v0, v0 - 1), (1, v1, v1 + 1)].into_iter().filter(|_| mend) {
            for u in u0..=u1 {
                let [x, _, z] = local(u, 0, out_of);
                if !ends[end] && top.iter().any(|c| c[1] == f && x >= c[0] * px && x <= (c[0] + 1) * px && z >= c[2] * pz && z <= (c[2] + 1) * pz) {
                    continue;
                }
                for k in 1..=(u - u0).min(u1 - u) {
                    let p = local(u, ytop + k, v);
                    if shell.contains(&p) && (out[&p] == s.apex || out[&p].starts_with(s.tiles)) {
                        out.insert(p, s.tile_block.to_owned());
                    }
                    layer.entry(p).or_insert_with(|| if u == (u0 + u1) / 2 { format!("{}[axis=y]", s.frame) } else { s.infill.to_owned() });
                }
            }
        }
        for (p, state) in layer {
            if within(&p) {
                continue;
            }
            match out.entry(p) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    shell.insert(p);
                    if p[1] == ytop {
                        eaves.insert(p);
                    }
                    slot.insert(state);
                }
                // A gable's boards end where another roof's tiles lie, which
                // would have a gap there.
                std::collections::hash_map::Entry::Occupied(mut slot) if mend && p[1] > ytop && shell.contains(&p) && !eaves.contains(&p) && is_board(slot.get()) && !is_board(&state) => {
                    slot.insert(state);
                }
                // The bottom of a valley: closed on both its sides.
                std::collections::hash_map::Entry::Occupied(mut slot) if mend && shell.contains(&p) => {
                    if let Some(closed) = valley(slot.get(), &state, &s) {
                        slot.insert(closed);
                    }
                }
                _ => {}
            }
        }
    }
    // A barge return needs its own matching step or ridge directly above.
    out.retain(|p, s| !s.contains("_stairs[") || !s.contains("half=top") || carried.contains_key(p) || shell.contains(&[p[0], p[1] + 1, p[2]]));
    // A brick chimney in the back wall of the house, beside the middle of
    // its last cell on the ground, up through the roof over it (a gable or
    // a slope), a campfire smoking on top.
    if let Some(c) = room.iter().filter(|c| c[1] == 0 && !stone_only).max_by_key(|c| (c[2], -c[0])) {
        let (x, z) = (c[0] * px + px / 2 + 1, (c[2] + 1) * pz);
        let top = out.keys().filter(|p| (p[0] - x).abs() <= 1 && (p[2] - z).abs() <= 1).map(|p| p[1]).max().unwrap_or(ch);
        for y in 0..=top + 1 {
            out.insert([x, y, z], "minecraft:bricks".to_owned());
        }
        out.insert([x, top + 2, z], "minecraft:campfire[lit=true,signal_fire=false]".to_owned());
    }
    // A chapel's or a tower's top under a steeple: a pyramid of slate
    // stairs from a row a block out, its corners whole, a rod at its tip.
    if stone_only && let Some(&[cx, f, cz]) = room.iter().max_by_key(|c| (c[1], c[2], -c[0])) {
        let (x0, z0, y0) = (cx * px, cz * pz, (f + 1) * ch);
        let (x1, z1) = (x0 + px, z0 + pz);
        out.retain(|p, _| !(p[1] >= y0 - 1 && (x0 - 1..=x1 + 1).contains(&p[0]) && (z0 - 1..=z1 + 1).contains(&p[2]) && !((x0..=x1).contains(&p[0]) && (z0..=z1).contains(&p[2]) && p[1] < y0)));
        for k in 0.. {
            let (a0, a1, b0, b1, y) = (x0 - 1 + k, x1 + 1 - k, z0 - 1 + k, z1 + 1 - k, y0 - 1 + k);
            if a0 > a1 || b0 > b1 {
                break;
            }
            if a0 == a1 && b0 == b1 {
                out.insert([a0, y, b0], s.tile_block.to_owned());
                out.insert([a0, y + 1, b0], "minecraft:lightning_rod[facing=up,powered=false,waterlogged=false]".to_owned());
                break;
            }
            for x in a0..=a1 {
                for z in b0..=b1 {
                    let edge = [(z == b0, "south"), (z == b1, "north"), (x == a0, "east"), (x == a1, "west")];
                    let on: Vec<&str> = edge.iter().filter(|(e, _)| *e).map(|(_, d)| *d).collect();
                    match on.len() {
                        0 => {}
                        1 => {
                            out.insert([x, y, z], format!("{}[facing={},half=bottom]", s.tiles, on[0]));
                        }
                        _ => {
                            out.insert([x, y, z], s.tile_block.to_owned());
                        }
                    }
                }
            }
        }
    }
    // A window a roof runs against (a wing's roof up a wall, an eave) is
    // walled up: it would look into the roof.
    let blind: Vec<[i32; 3]> = out.iter().filter(|(p, st)| st.contains("glass_pane") && [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| shell.contains(&[p[0] + d[0], p[1], p[2] + d[1]]))).map(|(p, _)| *p).collect();
    for p in blind {
        out.insert(p, s.infill.to_owned());
    }
    // (The flower boxes' dirt first, the trapdoors round it after.)
    let mut decor: Vec<_> = decor.into_iter().collect();
    decor.sort_by_key(|(_, (_, _, block))| !block.ends_with("coarse_dirt"));
    for (q @ [x, y, z], (dx, dz, block)) in decor {
        let behind = [x - dx, y, z - dz];
        let under = [x, y - 1, z];
        // (Nor under a roof before it: a wing's eave running past.)
        let before = [[x + dx, y, z + dz], [x + dx, y + 1, z + dz]];
        // (Nor in the way under a cell over the void.)
        if passage(x, y, z) || other_door(x, y, z) || shell.contains(&behind) || shell.contains(&[x, y + 1, z]) || shell.contains(&under) || before.iter().any(|p| shell.contains(p)) || out.contains_key(&q) || !out.contains_key(&behind) {
            continue;
        }
        if block.contains("open=true") && out[&behind].contains("pane") {
            continue;
        }
        if block.contains("open=false") && !out.get(&[x - dx, y - 1, z - dz]).is_some_and(|s| s.contains("pane")) {
            continue;
        }
        if !block.contains("trapdoor") && !block.ends_with("coarse_dirt") && !out.get(&under).is_some_and(|s| s.ends_with("coarse_dirt")) {
            continue;
        }
        out.insert(q, block);
    }
    // Connect a terrace to the first adjoining room in cardinal order.
    // The terrace owns the exterior landing. The room owns the door.
    let mut decks: Vec<_> = b.cells.iter().filter(|c| c.kind == CellKind::Terrace).map(|c| c.at).collect();
    decks.sort();
    for [cx, cy, cz] in decks {
        let (ix, f, iz) = (cx - lo[0], cy - lo[1], cz - lo[2]);
        for (dx, dz, face) in [(0, -1, "south"), (1, 0, "west"), (0, 1, "north"), (-1, 0, "east")] {
            if !room.contains(&[ix + dx, f, iz + dz]) {
                continue;
            }
            let x = ix * px + (1 + dx) * px / 2;
            let z = iz * pz + (1 + dz) * pz / 2;
            for (dy, half) in [(1, "lower"), (2, "upper")] {
                out.insert([x, f * ch + dy, z], format!("minecraft:spruce_door[half={half},facing={face},hinge=left]"));
                out.remove(&[x - dx, f * ch + dy, z - dz]);
            }
            break;
        }
    }
    // Never block the threshold, including when a neighbouring bay has shutters.
    for &(x, z) in &doors {
        for y in 1..=2 {
            out.remove(&[x, y, z - 1]);
        }
    }
    // A chapel's bell on a stand in the top of its tower; benches down its
    // nave either side of an aisle, facing its altar at the far end.
    if chapel && px >= 4 && pz >= 4 && ch >= 5 {
        if let Some(&[cx, f, cz]) = room.iter().max_by_key(|c| (c[1], c[2], -c[0]))
            && f > 0
        {
            let (x, z) = (cx * px + px / 2, cz * pz + pz / 2);
            out.insert([x, f * ch + 1, z], "minecraft:dark_oak_planks".into());
            out.insert([x, f * ch + 2, z], "minecraft:bell[attachment=floor,facing=north,powered=false]".into());
        }
        let far = room.iter().filter(|c| c[1] == 0).max_by_key(|c| (c[2], -c[0])).copied();
        for &[cx, f, cz] in order.iter().filter(|c| c[1] == 0) {
            let (x, z) = (cx * px, cz * pz);
            if Some([cx, f, cz]) == far {
                out.entry([x + px / 2, 1, z + pz - 2]).or_insert_with(|| "minecraft:chiseled_stone_bricks".into());
                out.entry([x + px / 2, 2, z + pz - 2]).or_insert_with(|| "minecraft:candle[candles=3,lit=false,waterlogged=false]".into());
            } else {
                for bx in (1..px).filter(|&i| i != px / 2) {
                    out.entry([x + bx, 1, z + pz / 2]).or_insert_with(|| "minecraft:spruce_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]".into());
                }
            }
        }
    }
    if px >= 4 && pz >= 4 && ch >= 5 && !stone_only {
        for (i, &[cx, f, cz]) in order.iter().enumerate() {
            let (x, y, z) = (cx * px, f * ch, cz * pz);
            let at = source(cx, f, cz);
            let use_as = rule(b, at, "use");
            let sleeping = use_as == 2 || (use_as == 0 && (f > 0 || i % 3 == 1));
            if sleeping {
                for (j, part) in [(1, "head"), (2, "foot")] {
                    out.entry([x + 1, y + 1, z + j]).or_insert_with(|| format!("minecraft:red_bed[facing=north,part={part},occupied=false]"));
                }
            } else {
                out.entry([x + 1, y + 1, z + 1]).or_insert_with(|| "minecraft:furnace[facing=south,lit=false]".into());
                out.entry([x + 1, y + 1, z + 2]).or_insert_with(|| "minecraft:crafting_table".into());
            }
            out.entry([x + px - 1, y + 1, z + 1]).or_insert_with(|| "minecraft:barrel[facing=up,open=false]".into());
            out.entry([x + px - 1, y + 2, z + 1]).or_insert_with(|| "minecraft:lantern[hanging=false]".into());
            out.entry([x + px - 1, y + 1, z + 2]).or_insert_with(|| "minecraft:oak_slab[type=top]".into());
            // A chair at the table, a chest at the foot of a bed, a rug.
            out.entry([x + px - 1, y + 1, z + 3]).or_insert_with(|| "minecraft:spruce_stairs[facing=south,half=bottom,shape=straight,waterlogged=false]".into());
            if sleeping {
                out.entry([x + 1, y + 1, z + 3]).or_insert_with(|| "minecraft:chest[facing=east,type=single,waterlogged=false]".into());
            }
            let rug = pick(&["minecraft:red_carpet", "minecraft:brown_carpet", "minecraft:green_carpet", "minecraft:blue_carpet"], 0, 0, 0, b.seed);
            out.entry([x + px / 2, y + 1, z + pz / 2]).or_insert_with(|| rug.into());
            if room.contains(&[cx, f + 1, cz]) {
                // A fixed spine carries the ladder even when there is no wall.
                for dy in 1..=ch {
                    out.insert([x + px, y + dy, z + pz - 1], format!("{}[axis=y]", s.frame));
                    out.insert([x + px - 1, y + dy, z + pz - 1], "minecraft:ladder[facing=west]".into());
                }
            }
        }
    }
    // Before the door, a bench on one side and a lantern on a barrel on the
    // other; vines up a corner of one house in three.
    if let Some((x, z)) = door_at
        && !stone_only
        && !passage(x, 1, z - 1)
    {
        out.entry([x - 1, 1, z - 1]).or_insert_with(|| "minecraft:spruce_stairs[facing=south,half=bottom,shape=straight,waterlogged=false]".into());
        if let std::collections::hash_map::Entry::Vacant(e) = out.entry([x + 1, 1, z - 1]) {
            e.insert("minecraft:barrel[facing=up,open=false]".into());
            out.entry([x + 1, 2, z - 1]).or_insert_with(|| "minecraft:lantern[hanging=false]".into());
        }
        if b.seed.is_multiple_of(3) {
            for y in (1..=3).filter(|y| passages.is_empty() || (out.contains_key(&[0, *y, 0]) && !carried.contains_key(&[0, *y, 0]))).collect::<Vec<_>>() {
                out.entry([-1, y, 0]).or_insert_with(|| "minecraft:vine[east=true,north=false,south=false,up=false,west=false]".into());
            }
        }
    }
    // A window with a shutter that has no fellow across it loses them all,
    // and one half walled up too; then so does the next one, if it shared one.
    let is_shutter = |s: Option<&String>| s.is_some_and(|s| s.contains("trapdoor") && s.contains("open=true"));
    while let Some((_, rows)) = windows_of.iter().find(|(_, (panes, rows))| {
        let whole = panes.iter().all(|p| out.get(p).is_some_and(|s| s.contains("pane")));
        rows.iter().map(|row| row.map(|p| is_shutter(out.get(&p)))).any(|[l, r]| l != r || (l && !whole))
    }).map(|(_, w)| w) {
        for p in rows.iter().flatten().filter(|p| is_shutter(out.get(*p))).copied().collect::<Vec<_>>() {
            out.remove(&p);
        }
    }
    crate::connect::connect(&mut out);
    // (One roof alone over a storey is always closed.)
    let closed = !floors.iter().any(|f| rects.iter().filter(|r| r.0[1] == *f).count() > 1) || !open_to_the_sky(&out, &top, b.cell);
    let mut v: Vec<([i32; 3], String)> = out.into_iter().collect();
    v.sort_by_key(|(p, _)| *p);
    (v, closed)
}

/// A roof by the pack's rules over walls `x0..=x1`, `z0..=z1` (an odd
/// width across its ridge) whose top row is `ytop`, its ridge along z
/// (else x), closed at both ends: for a well or a stall. Its gables are
/// `infill` round a post of `frame`.
pub fn roof_blocks(walls: (i32, i32, i32, i32), ytop: i32, along_z: bool, frame: &'static str, infill: &'static str, rich: bool) -> Vec<([i32; 3], String)> {
    let t = style(if rich { 3.0 } else { 2.0 }, 0);
    let s = Style { stone: [infill; 4], corner_stone: infill, stone_ground: false, frame, infill, floor: infill, ..t };
    let mut out = HashMap::new();
    roof(&mut out, walls, ytop, along_z, [true, true], &s, &|_, _| false);
    let mut v: Vec<([i32; 3], String)> = out.into_iter().collect();
    v.sort_by_key(|(p, _)| *p);
    v
}

/// The top cells as rectangles: from the lowest, along x as far as each
/// goes, then as many rows of that run.
fn rectangles(top: &HashSet<[i32; 3]>) -> Vec<([i32; 3], [i32; 3])> {
    let mut left = top.clone();
    let mut rects = Vec::new();
    while let Some(&start) = left.iter().min_by_key(|c| (c[1], c[2], c[0])) {
        let f = start[1];
        let mut x1 = start[0];
        while left.contains(&[x1 + 1, f, start[2]]) {
            x1 += 1;
        }
        let mut z1 = start[2];
        while (start[0]..=x1).all(|x| left.contains(&[x, f, z1 + 1])) {
            z1 += 1;
        }
        for x in start[0]..=x1 {
            for z in start[2]..=z1 {
                left.remove(&[x, f, z]);
            }
        }
        rects.push((start, [x1, f, z1]));
    }
    rects
}

/// A roof over walls `x0..=x1`, `z0..=z1` whose top row is `ytop`, its
/// ridge along z (else x): an eave row of spruce a block out, then
/// deepslate tiles rising a block for each inward, a slab at the apex (the
/// width odd, the apex one row). It runs to the gable walls, and at each
/// end of the ridge `ends` asks for, a block out, a barge board of spruce
/// stairs (bottom up the slope, an upside-down one under each, an
/// upside-down stair under the apex's slab) over a timber gable: a spruce
/// post in the middle, the infill round it. What stands already (a storey
/// above, the door) is left as it is.
fn roof(
    out: &mut HashMap<[i32; 3], String>,
    (x0, x1, z0, z1): (i32, i32, i32, i32),
    ytop: i32,
    along_z: bool,
    ends: [bool; 2],
    s: &Style,
    roofed: &dyn Fn(i32, i32) -> bool,
) {
    // In the roof's own frame: `u` across the slope, `v` along the ridge.
    let (u0, u1, v0, v1) = if along_z { (x0, x1, z0, z1) } else { (z0, z1, x0, x1) };
    let at = |u: i32, y: i32, v: i32| if along_z { [u, y, v] } else { [v, y, u] };
    // Facings in the roof's frame: up the slope from the low side (u0),
    // from the high side (u1), and out of each end (v0, v1).
    let (up_lo, up_hi, out_v0, out_v1) = if along_z { (1, 3, 0, 2) } else { (2, 0, 3, 1) };
    let mid = (u0 + u1) / 2;
    fn put(out: &mut HashMap<[i32; 3], String>, p: [i32; 3], state: String) {
        out.entry(p).or_insert(state);
    }
    for k in 0..=(u1 - u0 + 2) / 2 {
        let (ul, ur, y) = (u0 - 1 + k, u1 + 1 - k, ytop + k);
        if ul > ur {
            break;
        }
        let m = if k == 0 { EAVE } else { s.tiles };
        // An end open to the rest of the house runs on into the roof it
        // meets, until it reaches it: the valley.
        let whole = k >= 2 && ((k % 3 == 2 && ur - ul >= 4) || ur - ul == 2);
        for (u, dir) in [(ul, up_lo), (ur, up_hi)] {
            let open = |v: i32| {
                let p = at(u, y, v);
                roofed(p[0], p[2])
            };
            let lo = if ends[0] { v0 } else { (1..=k + 1).map(|d| v0 - d).take_while(|&v| open(v)).last().unwrap_or(v0) };
            let hi = if ends[1] { v1 } else { (1..=k + 1).map(|d| v1 + d).take_while(|&v| open(v)).last().unwrap_or(v1) };
            for v in lo..=hi {
                let state = if ul == ur {
                    s.apex.to_owned()
                } else if whole || ur - ul == 1 {
                    s.tile_block.to_owned()
                } else {
                    format!("{m}[facing={},half=bottom]", FACINGS[dir])
                };
                put(out, at(u, y, v), state);
            }
        }
        for (end, (vg, vb, outward)) in [(v0, v0 - 1, out_v0), (v1, v1 + 1, out_v1)].into_iter().enumerate() {
            if !ends[end] {
                continue;
            }
            let inward = FACINGS[(outward + 2) % 4];
            if ul == ur {
                put(out, at(ul, y, vb), BARGE_APEX.to_owned());
                put(out, at(ul, y - 1, vb), format!("{BARGE}[facing={inward},half=top]"));
            } else {
                put(out, at(ul, y, vb), format!("{BARGE}[facing={},half=bottom]", FACINGS[up_lo]));
                put(out, at(ur, y, vb), format!("{BARGE}[facing={},half=bottom]", FACINGS[up_hi]));
                // The board ends over the eave row: nothing under its
                // foot, nor beside the eave.
                if k > 1 && ur - ul > 1 {
                    put(out, at(ul, y - 1, vb), format!("{BARGE}[facing={},half=top]", FACINGS[up_hi]));
                    put(out, at(ur, y - 1, vb), format!("{BARGE}[facing={},half=top]", FACINGS[up_lo]));
                }
            }
            // The timber gable under this row of the roof.
            if y > ytop {
                for u in (ul + 1).max(u0)..=(ur - 1).min(u1) {
                    let block = if u == mid { format!("{}[axis=y]", s.frame) } else { s.infill.to_owned() };
                    put(out, at(u, y, vg), block);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settlements::{BuildingSource, Cell};

    fn house(cells: &[[i32; 3]]) -> Building {
        let mut b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        b.cells = cells.iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
        b
    }

    /// Before a window on each side, as the game lays them against that
    /// wall: an awning shut in its top half (or a flower box), and open
    /// shutters flat on the wall either side, all facing away from it.
    #[test]
    fn trapdoors_face_away_from_each_wall() {
        let mut b = house(&[[0, 0, 0]]);
        b.seed = 2;
        let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
        let at = |x: i32, y: i32, z: i32| blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
        // The door's on the north; east, south and west each have a window.
        for (front, beside, facing) in
            [([5, 2, 2], [[5, 2, 1], [5, 2, 3]], "east"), ([2, 2, 5], [[1, 2, 5], [3, 2, 5]], "south"), ([-1, 2, 2], [[-1, 2, 1], [-1, 2, 3]], "west")]
        {
            assert!(!at(front[0], front[1], front[2]).contains("trapdoor"));
            for s in beside {
                assert_eq!(at(s[0], s[1], s[2]), format!("minecraft:spruce_trapdoor[facing={facing},half=bottom,open=true]"), "{facing} shutter");
            }
            assert!(!at(front[0], 3, front[2]).contains("trapdoor"), "eave clearance");
        }
        assert!(!at(2, 2, -1).contains("trapdoor"), "no awning before the door: {}", at(2, 2, -1));
    }

    /// No eave, tile nor barge board of a roof stands in a room of the wing
    /// beside it, as high or not, whatever the roofs asked for.
    #[test]
    fn roofs_stop_at_the_walls_of_the_wings_they_meet() {
        let plans: [&[[i32; 3]]; 7] = [
            &[[0, 0, 0], [1, 0, 0], [0, 0, 1]],
            &[[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 0, 2]],
            &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [1, 0, 1], [1, 0, 2]],
            &[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1]],
            &[[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 1, 1], [0, 0, 2]],
            &[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1], [0, 1, 0], [0, 2, 0], [2, 0, 1]],
            &[[0, 0, 0], [0, 1, 0], [1, 0, 0], [1, 1, 0], [0, 0, 1], [0, 1, 1], [2, 0, 0]],
        ];
        let mut looked = 0;
        for plan in plans {
            for (cell, seed, roof) in [([5, 5, 5], 0, 0.0), ([5, 5, 5], 1, 1.0), ([5, 5, 5], 2, 2.0), ([7, 5, 7], 3, 0.0), ([8, 5, 6], 4, 0.0), ([5, 4, 5], 5, 3.0)] {
                let mut b = house(plan);
                (b.cell, b.seed) = (cell, seed);
                b.params.insert("roof".into(), roof);
                b.params.insert("wealth".into(), 1.0 + (seed % 3) as f32);
                let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
                let [cw, ch, cd] = cell;
                for c in plan {
                    // (Inside its walls: those it shares are the rooms' both.)
                    for x in c[0] * (cw - 1) + 1..(c[0] + 1) * (cw - 1) {
                        for z in c[2] * (cd - 1) + 1..(c[2] + 1) * (cd - 1) {
                            for y in c[1] * ch + 1..(c[1] + 1) * ch {
                                looked += 1;
                                let s = blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
                                let roof = (s.contains("_stairs[") && !s.contains("shape=")) || s.contains("_tiles") || s.contains("tile_slab");
                                assert!(!roof, "{plan:?} {cell:?} seed {seed}: {s} at {:?} in room {c:?}", [x, y, z]);
                            }
                        }
                    }
                }
            }
        }
        assert!(looked > 5000, "{looked}");
    }

    /// A rich house's roof is of deepslate tiles, the others' of oak.
    #[test]
    fn rich_houses_have_deepslate_roofs() {
        let mut b = house(&[[0, 0, 0]]);
        b.params.insert("wealth".into(), 3.0);
        assert!(rooms(&b).iter().any(|(_, s)| s.starts_with("minecraft:deepslate_tile_stairs[")));
        b.params.insert("wealth".into(), 1.0);
        let poor = rooms(&b);
        assert!(poor.iter().any(|(_, s)| s.starts_with("minecraft:oak_stairs[")) && !poor.iter().any(|(_, s)| s.contains("deepslate")));
    }

    #[test]
    fn cells_share_their_walls_and_the_roof_follows_the_pack_s_rules() {
        // Two cells along x: 9 × 5 blocks, one storey, the ridge along x.
        let b = house(&[[0, 0, 0], [1, 0, 0]]);
        assert_eq!(b.size(), [9, 5, 5]);
        let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
        let at = |x: i32, y: i32, z: i32| blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
        assert!(at(0, 2, 0).ends_with("_log[axis=y]") && at(8, 3, 4).ends_with("_log[axis=y]"), "corner posts");
        assert!(!at(4, 2, 4).contains("_log"), "no post splits a front: {}", at(4, 2, 4));
        assert!(at(4, 1, 0).contains("_door[") && at(3, 2, 0).ends_with("terracotta") || at(3, 2, 0).ends_with("calcite"), "the door in the middle, a pier beside it");
        assert_eq!(
            at(2, 2, 4),
            "minecraft:glass_pane[east=true,north=false,south=false,waterlogged=false,west=true]",
            "two windows two wide round the middle of the back, joined to its wall"
        );
        // The eave row of spruce, a block out at the walls' top; then tiles.
        assert_eq!(at(3, 4, -1), "minecraft:spruce_stairs[facing=south,half=bottom]");
        // A house of the middle: oak tiles, a plinth of stone bricks.
        assert_eq!(at(3, 5, 0), "minecraft:oak_stairs[facing=south,half=bottom]");
        assert_eq!(at(6, 5, 4), "minecraft:oak_stairs[facing=north,half=bottom]");
        assert!(
            blocks.values().all(|s| !s.contains("_stairs") || s.contains("half=bottom") || s.starts_with("minecraft:spruce_stairs")),
            "every tile the right way up"
        );
        // The plinth of stone, the awnings, the chimney through the roof.
        assert!(["minecraft:stone_bricks", "minecraft:cobblestone", "minecraft:mossy_stone_bricks"].contains(&at(1, 1, 0)), "{}", at(1, 1, 0));
        assert!(at(1, 2, 0).contains("glass_pane"), "a window by the corner post: {}", at(1, 2, 0));
        assert!(!at(6, 2, -1).contains("trapdoor"));
        assert!(!at(6, 3, -1).contains("trapdoor"));
        assert_eq!(at(3, 7, 4), "minecraft:bricks");
        assert!(at(3, 8, 4).starts_with("minecraft:campfire"));
        // An odd width: one apex row, a slab; the ridge three wide, whole
        // blocks beside it.
        assert_eq!(at(3, 7, 2), "minecraft:oak_slab[type=bottom]");
        assert_eq!(at(3, 6, 1), "minecraft:oak_planks");
        assert_eq!(at(3, 7, 1), "");
        // The barge boards a block out from the gables: stairs stacked
        // bottom over top, a slab over an upside-down stair at the apex.
        assert_eq!(at(-1, 5, 0), "minecraft:spruce_stairs[facing=south,half=bottom]");
        // The board's lowest step stands alone: no upside-down stair under
        // it at the foot of the roof.
        assert_eq!(at(-1, 4, 0), "");
        // It ends at the eave row: nothing under its foot.
        assert_eq!(at(-1, 4, -1), "minecraft:spruce_stairs[facing=south,half=bottom]");
        assert_eq!(at(-1, 3, -1), "");
        assert_eq!(at(-1, 7, 2), "minecraft:spruce_slab[type=bottom]");
        assert_eq!(at(-1, 6, 2), "minecraft:spruce_stairs[facing=east,half=top]");
        assert_eq!(at(9, 6, 2), "minecraft:spruce_stairs[facing=west,half=top]");
        // The timber gable: a post in the middle, the infill round it, no
        // stone.
        assert!(at(0, 5, 2).ends_with("_log[axis=y]"), "{}", at(0, 5, 2));
        assert!(!at(0, 5, 1).is_empty() && !at(0, 5, 1).contains("stone"));
        assert!(blocks.values().all(|s| !s.contains("stone_brick_stairs")));
    }

    #[test]
    fn a_wing_meets_the_house_with_its_ridge_away_from_it() {
        // An L: two cells along x, a wing south of the first; a storey over
        // the main part.
        let b = house(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 1, 0], [1, 1, 0]]);
        let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
        let at = |x: i32, y: i32, z: i32| blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
        // The wing (x 0..4, z 4..8) has its ridge along z, away from the
        // house: its slopes face east and west, a barge board at its south
        // end, none against the house.
        assert!(at(-1, 4, 6).contains("spruce_stairs[facing=east"), "{}", at(-1, 4, 6));
        assert_eq!(at(2, 7, 9), "minecraft:spruce_slab[type=bottom]");
        assert!(!at(2, 7, 3).contains("spruce_slab"), "no barge board in the house: {}", at(2, 7, 3));
        // The upper storey's floor is a beam round it, its roof over it.
        assert!(at(0, 5, 0).contains("_log[axis="));
        let top = blocks.iter().filter(|(p, s)| p[2] <= 4 && (s.contains("oak_stairs") || s.contains("oak_slab"))).map(|(p, _)| p[1]).max().unwrap();
        assert!(top >= 11, "{top}");
    }

    #[test]
    fn roofs_step_out_and_meet_in_valleys_and_richer_houses_have_porches() {
        // A square of four cells: its roof 9 deep steps out at its fourth
        // row; shutters beside its windows (seed 2).
        let mut b = house(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1]]);
        b.seed = 2;
        let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
        let at = |x: i32, y: i32, z: i32| blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
        assert_eq!(at(4, 6, 1), "minecraft:oak_planks", "a course of whole blocks");
        assert!(at(1, 2, 9).contains("spruce_trapdoor[facing=south,half=bottom,open=true]"), "a shutter: {}", at(1, 2, 9));
        // An L of one storey: the wing's ridge runs on into the house's
        // roof, its apex meeting the other's, no barge board between them.
        let b = house(&[[0, 0, 0], [1, 0, 0], [0, 0, 1]]);
        let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
        let at = |x: i32, y: i32, z: i32| blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
        assert_eq!(at(2, 7, 3), "minecraft:oak_slab[type=bottom]", "the valley's ridge");
        assert!(!at(2, 7, 3).contains("spruce"));
        // A richer house: a porch on posts on stone feet, a lantern beside.
        let mut b = house(&[[0, 0, 0], [1, 0, 0]]);
        b.params.insert("wealth".into(), 3.0);
        let blocks: HashMap<[i32; 3], String> = rooms(&b).into_iter().collect();
        let at = |x: i32, y: i32, z: i32| blocks.get(&[x, y, z]).map(String::as_str).unwrap_or("");
        assert_eq!(at(4, 3, -2), "minecraft:spruce_slab[type=bottom]");
        assert!(at(3, 1, -2).starts_with("minecraft:stone_brick_wall") && at(3, 2, -2).starts_with("minecraft:spruce_fence["));
        assert!(at(6, 3, -2).starts_with("minecraft:lantern"));
    }
}

#[cfg(test)]
mod cell_editor_tests {
    use super::*;
    use crate::settlements::{BuildingSource, Cell};
    fn build(at: &[[i32; 3]]) -> Building {
        let mut b = Building::new(1, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() });
        b.cells = at.iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
        b
    }
    #[test]
    fn four_rotations_and_four_pitches() {
        for n in 5..=8 {
            for seed in 0..6 {
                let mut b = build(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [1, 0, 1], [1, 1, 1]]);
                b.cell = [n, 5, n];
                b.seed = seed;
                b.params.insert("wealth".into(), 1.0 + (seed % 3) as f32);
                for t in 0..4 {
                    b.turns = t;
                    let a = b.world_blocks();
                    b.cells.reverse();
                    assert_eq!(b.world_blocks(), a);
                    let g: HashMap<_, _> = a.iter().cloned().collect();
                    assert_eq!(g.len(), a.len());
                    for ([x, y, z], s) in a {
                        if s.contains("glass_pane") {
                            assert!(s == pane(false) || s == pane(true), "{s}");
                            let (dx, dz) = if s == pane(true) { (1, 0) } else { (0, 1) };
                            for k in [-1, 1] {
                                assert!(g.contains_key(&[x + k * dx, y, z + k * dz]));
                            }
                        }
                        if s.contains("_stairs") && s.contains("half=top") {
                            assert!(y >= 4 && g.get(&[x, y + 1, z]).is_some_and(|v| v.contains("stairs") || v.contains("slab")), "{x} {y} {z} {s}");
                        }
                        if s.contains("_trapdoor") {
                            assert!(y % 5 < 4 && y % 5 > 0);
                            assert!(!g.get(&[x, y + 1, z]).is_some_and(|v| v.contains("stairs")));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_room_under_another_storey_takes_the_wall_it_is_given() {
        let mut b = build(&[[0, 0, 0], [0, 1, 0]]);
        let w: HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
        assert!(!(2..4).any(|y| w.get(&[1, y, 0]).is_some_and(|s| s == "minecraft:calcite")), "stone under the upper storey");
        b.params.insert(rule_key([0, 0, 0], "wall"), 2.0);
        let w: HashMap<[i32; 3], String> = b.blocks().into_iter().collect();
        assert!((2..4).all(|y| w.get(&[1, y, 0]).is_some_and(|s| s == "minecraft:calcite")), "{:?}", (2..4).map(|y| w.get(&[1, y, 0])).collect::<Vec<_>>());
    }
    #[test]
    fn terrace_cancels_the_roof_and_rules_follow_the_grid() {
        let mut b = build(&[[2, 0, 0], [2, 1, 0]]);
        b.cells[1].kind = CellKind::Terrace;
        // No roof's stairs (the door's step and the chairs are not a roof).
        assert!(b.blocks().iter().all(|(_, s)| !s.contains("stairs") || s.contains("shape=")));
        b.params.insert(rule_key([2, 0, 0], "windows"), 1.0);
        b.cells.push(Cell { at: [1, 0, 0], kind: CellKind::Room });
        let g = b.blocks();
        assert!(g.iter().all(|(p, s)| p[0] < 5 || !s.contains("pane")));
        assert!(g.iter().any(|(p, s)| p[0] < 4 && s.contains("pane")));
    }
    #[test]
    fn terrace_has_a_door_over_a_shared_wall() {
        let mut b = build(&[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]]);
        b.cells[2].kind = CellKind::Terrace;
        let g: HashMap<_, _> = b.blocks().into_iter().collect();
        assert!(g[&[4, 6, 2]].contains("door[half=lower,facing=west"));
        assert!(!g.contains_key(&[3, 6, 2]));
        assert!(!g.contains_key(&[3, 7, 2]));
        assert!(!g.contains_key(&[2, 10, 2]));
    }
    #[test]
    fn only_the_last_storey_is_timber() {
        let b = build(&[[0, 0, 0], [0, 1, 0], [0, 2, 0]]);
        let g: HashMap<_, _> = b.blocks().into_iter().collect();
        for y in [2, 7] {
            assert!(!g[&[0, y, 0]].contains("log"));
        }
        assert!(g[&[0, 12, 0]].contains("log"));
    }
}
