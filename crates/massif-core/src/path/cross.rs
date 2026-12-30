//! Where paths cross: one surface where they join, and, when asked, a small
//! round place with something in its middle.

use super::bridge::stone_built;
use super::course::STEP;
use super::lay::{AROUND, Cell, Layer, PathPlan, PathReport, PathSpec, SIDES, choose, facing, name_of, slab_state};
use super::object::Took;
use super::plan::{Crossing, How};
use super::style::{LampKind, Style};
use crate::compose::hash2;
use crate::structures::{Section, Structure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// What stands in the middle of a crossing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Centre {
    /// Nothing: the two ways join.
    #[default]
    Nothing,
    Fountain,
    Tree,
    Lamp,
    Monument,
    Garden,
    Well,
    Signpost,
}

impl Centre {
    pub const ALL: [Centre; 8] = [Centre::Nothing, Centre::Fountain, Centre::Tree, Centre::Lamp, Centre::Monument, Centre::Garden, Centre::Well, Centre::Signpost];

    /// How far it reaches from its middle, in blocks.
    fn size(self) -> f32 {
        match self {
            Centre::Nothing => 0.0,
            Centre::Fountain => 3.2,
            Centre::Garden => 2.9,
            Centre::Tree | Centre::Monument | Centre::Well => 2.3,
            Centre::Lamp => 1.5,
            Centre::Signpost => 1.5,
        }
    }
}

/// How far the place round `centre` reaches on a way `width` wide: there is
/// room to walk round it.
pub(super) fn reach(centre: Centre, width: f32) -> f32 {
    centre.size() + (width * 0.75).clamp(2.6, 4.5)
}

/// What the crossings do to the paths already there: their blocks taken and
/// their columns laid again.
#[derive(Default)]
pub(super) struct Taken {
    /// For each structure, the columns whose blocks from a height up go.
    pub cut: BTreeMap<usize, HashMap<Cell, i32>>,
}

impl Taken {
    /// Take them out of `list`, noting them in `took`.
    pub fn apply(&self, list: &mut [Arc<Structure>], took: &mut Took) {
        for (&n, cut) in &self.cut {
            let mut old = (*list[n]).clone();
            for sec in &mut old.sections {
                let at = Section { pos: sec.pos, blocks: Vec::new() };
                sec.blocks.retain(|b| {
                    let [x, y, z] = at.block(b.0);
                    cut.get(&(x, z)).is_none_or(|&from| y < from)
                });
            }
            old.finish();
            took.lend(&list[n], &old);
            list[n] = Arc::new(old);
        }
    }
}

fn whole(state: &str) -> bool {
    !["_slab", "_stairs", "_wall", "_fence", "_carpet", "lantern"].iter().any(|e| name_of(state).ends_with(e))
}

/// Join the paths `plan` meets: the kerbs and railings of the others open
/// where it comes in, and each place asked for is laid, the ways that lead
/// to it brought to its level. Notes in `walk` how high one stands on what
/// it lays. Returns what it takes of the others.
pub(super) fn build(l: &mut Layer, spec: &PathSpec, plan: &PathPlan, way: &HashMap<Cell, (usize, f32)>, walk: &mut HashMap<Cell, i16>, report: &mut PathReport) -> Taken {
    let mut out = Taken::default();
    if plan.crossings.iter().all(|c| c.how != How::Join) {
        return out;
    }
    let mut places: HashSet<Cell> = HashSet::new();
    for (i, c) in plan.crossings.iter().enumerate().filter(|(_, c)| c.radius > 0.0) {
        place(l, spec, c, i, walk, &mut out, &mut places, report);
    }
    // Beside the new way, nothing stands on an old one: its raised kerb, its
    // posts, its railing.
    let joined = |k: usize| plan.crossings.iter().any(|c| c.how == How::Join && (c.from.saturating_sub(16)..=c.to + 16).contains(&k));
    let mut beside: BTreeSet<Cell> = BTreeSet::new();
    for (&c, &(k, _)) in way {
        if joined(k) {
            beside.extend(AROUND.iter().map(|a| (c.0 + a.0, c.1 + a.1)).chain([c]).filter(|o| l.there.ways.contains(o) && !places.contains(o)));
        }
    }
    // And where the new way comes on it: up to its middle.
    for c in plan.crossings.iter().filter(|c| c.how == How::Join) {
        for k in c.from..=c.to {
            let (x, z) = plan.road.course[k];
            let r = plan.road.half(k, spec.width);
            for dz in -(r.ceil() as i32)..=r.ceil() as i32 {
                for dx in -(r.ceil() as i32)..=r.ceil() as i32 {
                    let o = (x.floor() as i32 + dx, z.floor() as i32 + dz);
                    if (o.0 as f32 + 0.5 - x).hypot(o.1 as f32 + 0.5 - z) <= r && l.there.ways.contains(&o) && !places.contains(&o) {
                        beside.insert(o);
                    }
                }
            }
        }
    }
    for c in beside.into_iter().filter(|&c| l.lets(c)).collect::<Vec<_>>() {
        let Some(&(owner, h)) = l.there.stood.get(&c) else { continue };
        // (One walks on slabs and stairs: those stay.)
        let from = (h + 0.45).ceil() as i32;
        if l.there.solid.get(&c).is_some_and(|ys| ys.iter().any(|&y| y >= from && y < from + 4)) {
            let cut = out.cut.entry(owner).or_default().entry(c).or_insert(from);
            *cut = (*cut).min(from);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn place(l: &mut Layer, spec: &PathSpec, c: &Crossing, i: usize, walk: &mut HashMap<Cell, i16>, out: &mut Taken, places: &mut HashSet<Cell>, report: &mut PathReport) {
    let y = c.level.round() as i32;
    let (r, mid) = (c.radius, (c.at.0.floor() as i32, c.at.1.floor() as i32));
    let dist = |q: Cell| ((q.0 - mid.0) as f32).hypot((q.1 - mid.1) as f32);
    let far = r.ceil() as i32 + 12;
    let around: Vec<Cell> = (-far..=far).flat_map(|dz| (-far..=far).map(move |dx| (mid.0 + dx, mid.1 + dz))).collect();
    let inside = |q: Cell| dist(q) <= r;
    let style = &spec.style;
    let kerb = kerb(style, l.exists);
    let seed = spec.seed ^ 0x91ace;
    // (Whole or not at all: none where the selection keeps part of its land.)
    if around.iter().any(|&q| inside(q) && !l.lets(q)) {
        return;
    }
    // What it lay on before, gone.
    let mut clear = |l: &mut Layer, q: Cell, from: i32| {
        if let Some(&(owner, _)) = l.there.stood.get(&q) {
            out.cut.entry(owner).or_default().insert(q, from);
        }
    };
    for &q in around.iter().filter(|q| inside(**q)) {
        for by in y - 6..y + 12 {
            l.blocks.remove(&[q.0, by, q.1]);
        }
        clear(l, q, i32::MIN);
        places.insert(q);
        l.taken.insert(q);
        l.bare.insert(q);
        l.tops.insert(q, y as f32);
        l.clear.extend(AROUND.iter().map(|a| (q.0 + a.0, q.1 + a.1)));
        let rim = SIDES.iter().any(|s| !inside((q.0 + s.0, q.1 + s.1)));
        let middle = dist(q) <= c.centre.size();
        let open = l.way.contains(&q) || l.there.walk.contains_key(&q);
        let state = if middle || rim && !open || (dist(q) - c.centre.size() - 0.2).abs() < 0.8 { kerb.clone() } else { floor(style, q, seed) };
        l.put(q.0, y - 1, q.1, state);
        walk.insert(q, (y * 2) as i16);
    }
    // The other ways, brought to its level over a few blocks.
    for &q in around.iter().filter(|q| !inside(**q)) {
        let Some(&(h, _, deck)) = l.there.walk.get(&q) else { continue };
        if deck || l.way.contains(&q) || !l.lets(q) {
            continue;
        }
        let room = (dist(q) - r).max(0.0) * 0.5 + 0.25;
        let to = (h.clamp(y as f32 - room, y as f32 + room) * 2.0).round() / 2.0;
        if (to - h).abs() < 0.4 {
            continue;
        }
        let Some(ys) = l.there.solid.get(&q) else { continue };
        let top = ys.iter().copied().filter(|&by| by as f32 <= h).max();
        let state = top.and_then(|by| l.there.states.get(&[q.0, by, q.1]).cloned()).filter(|s| whole(s)).unwrap_or_else(|| kerb.clone());
        clear(l, q, i32::MIN);
        let low = to.floor() as i32;
        l.tops.insert(q, low as f32);
        l.bare.insert(q);
        let half = to > low as f32 + 0.1;
        l.put(q.0, low - 1, q.1, if half && name_of(&state).ends_with("dirt_path") { "minecraft:coarse_dirt".into() } else { state.clone() });
        if half {
            let slab = l.form(&state, "slab").or_else(|| Some(style.slab.clone()).filter(|s| !s.is_empty()));
            if let Some(slab) = slab {
                l.put(q.0, low, q.1, slab_state(&slab, false));
            }
        }
        l.taken.insert(q);
        places.insert(q);
        walk.insert(q, (to * 2.0) as i16);
    }
    // Its banks, over the land around.
    let banks = spec.banks.clamp(2.0, 6.0);
    for &q in &around {
        let over = dist(q) - r;
        if over <= 0.0 || over > banks || l.taken.contains(&q) || l.there.ways.contains(&q) || l.there.built.contains(&q) || !l.lets(q) {
            continue;
        }
        let Some((h, None)) = l.ground.at(q.0, q.1) else { continue };
        let u = over / banks;
        let to = y as f32 + (h - y as f32) * u * u * (3.0 - 2.0 * u);
        let to = l.tops.get(&q).map_or(to, |t| (t + to) / 2.0);
        l.tops.insert(q, crate::codec::snap_height(to));
    }
    centre(l, spec, c.centre, mid, y, seed ^ i as u64, report);
}

fn first(exists: &dyn Fn(&str) -> bool, of: &[&str]) -> String {
    of.iter().map(|s| if s.contains(':') { (*s).to_owned() } else { format!("minecraft:{s}") }).find(|s| !s.is_empty() && exists(s)).unwrap_or_else(|| "minecraft:stone_bricks".into())
}

/// The stones that edge a place.
pub(super) fn kerb(style: &Style, exists: &dyn Fn(&str) -> bool) -> String {
    let own = style.border.as_ref().and_then(|b| b.blocks.iter().max_by_key(|b| b.1)).map(|b| name_of(&b.0).to_owned()).filter(|b| exists(b) && whole(b));
    own.unwrap_or_else(|| if stone_built(style) { name_of(&style.bridge.beam).to_owned() } else { first(exists, &["cobblestone"]) })
}

fn floor(style: &Style, q: Cell, seed: u64) -> String {
    let s = choose(&style.surface, q.0, q.1, seed ^ 0xb10c, false);
    if s.is_empty() { "minecraft:coarse_dirt".into() } else { s.to_owned() }
}

/// The wood a style is built of, by its name in the game.
fn wood(style: &Style) -> String {
    let b = &style.bridge;
    [&b.deck, &b.beam, &b.pile, &b.rail].into_iter().chain(style.lamp.iter().flat_map(|l| l.post.iter())).map(|s| name_of(s).trim_start_matches("minecraft:").trim_start_matches("stripped_")).find_map(|n| ["dark_oak", "oak", "spruce", "birch", "jungle", "acacia", "mangrove", "cherry"].into_iter().find(|w| n.starts_with(w))).unwrap_or("oak").to_owned()
}

fn centre(l: &mut Layer, spec: &PathSpec, what: Centre, mid: Cell, y: i32, seed: u64, report: &mut PathReport) {
    let style = &spec.style;
    let stone = kerb(style, l.exists);
    let stone = if whole(&stone) && !stone.contains("dirt") && !stone.ends_with("_log") { stone } else { first(l.exists, &["cobblestone"]) };
    let body = if stone_built(style) { name_of(&style.bridge.beam).to_owned() } else { stone.clone() };
    let slab = l.form(&stone, "slab").or_else(|| l.form(&body, "slab")).unwrap_or_else(|| "minecraft:cobblestone_slab".into());
    let steps = l.form(&stone, "stairs").or_else(|| l.form(&body, "stairs")).unwrap_or_else(|| "minecraft:cobblestone_stairs".into());
    let wall = l.form(&stone, "wall").or_else(|| l.form(&body, "wall")).unwrap_or_else(|| "minecraft:cobblestone_wall".into());
    let wood = wood(style);
    let timber = |end: &str| format!("minecraft:{wood}{end}");
    let light = style.lamp.as_ref().map(|l| l.light.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "minecraft:lantern".into());
    let at = |dx: i32, dz: i32| (mid.0 + dx, mid.1 + dz);
    // Round, seen from above.
    let disc = |r: f32| -> Vec<(i32, i32)> {
        let n = r.ceil() as i32;
        (-n..=n).flat_map(|dz| (-n..=n).map(move |dx| (dx, dz))).filter(|d| (d.0 as f32).hypot(d.1 as f32) <= r).collect()
    };
    let edge = |r: f32| -> Vec<(i32, i32)> { disc(r).into_iter().filter(|d| SIDES.iter().any(|s| ((d.0 + s.0) as f32).hypot((d.1 + s.1) as f32) > r)).collect() };
    let hung = |s: &str| if s.ends_with("lantern") && !s.ends_with("sea_lantern") { format!("{s}[hanging=true,waterlogged=false]") } else { s.to_owned() };
    match what {
        Centre::Nothing => {}
        Centre::Fountain => {
            let rim: HashSet<(i32, i32)> = edge(3.2).into_iter().collect();
            for d in disc(3.2) {
                let c = at(d.0, d.1);
                l.put(c.0, y - 2, c.1, body.clone());
                if rim.contains(&d) {
                    l.put(c.0, y, c.1, body.clone());
                    l.put(c.0, y + 1, c.1, slab_state(&slab, false));
                } else {
                    l.put(c.0, y, c.1, "minecraft:water[level=0]");
                }
            }
            // A pillar, a spring in its head: closed by a stone on two sides,
            // it falls into the basin on the two others.
            let m = mid;
            for by in y..=y + 2 {
                l.put(m.0, by, m.1, body.clone());
            }
            l.put(m.0, y + 3, m.1, "minecraft:water[level=0]");
            l.put(m.0, y + 4, m.1, stone.clone());
            l.put(m.0, y + 5, m.1, slab_state(&slab, false));
            for s in SIDES {
                let c = at(s.0, s.1);
                if s.0 != 0 {
                    l.put(c.0, y + 2, c.1, format!("{steps}[facing={},half=top,shape=straight,waterlogged=false]", facing((-s.0, 0))));
                    l.put(c.0, y + 3, c.1, stone.clone());
                    l.put(c.0, y + 4, c.1, format!("{steps}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-s.0, 0))));
                } else {
                    l.put(c.0, y + 3, c.1, "minecraft:water[level=1]");
                    l.put(c.0, y + 2, c.1, "minecraft:water[level=8]");
                    l.put(c.0, y + 1, c.1, "minecraft:water[level=8]");
                }
            }
        }
        Centre::Tree => {
            planter(l, mid, y, &disc(2.3), &edge(2.3), &body, seed);
            let species = ["cherry", "birch", "spruce", "oak", "dark_oak", "jungle", "acacia", "mangrove"].into_iter().find(|s| *s == wood && (l.exists)(&timber("_leaves"))).unwrap_or("oak");
            grown(l, species, mid, y + 1, seed);
        }
        Centre::Lamp => {
            for d in disc(1.5) {
                let c = at(d.0, d.1);
                if d == (0, 0) {
                    l.put(c.0, y, c.1, body.clone());
                } else if d.0 == 0 || d.1 == 0 {
                    l.put(c.0, y, c.1, format!("{steps}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-d.0, -d.1))));
                } else {
                    l.put(c.0, y, c.1, slab_state(&slab, false));
                }
            }
            let m = mid;
            l.put(m.0, y + 1, m.1, wall.clone());
            let post = if stone_built(style) { wall.clone() } else { timber("_fence") };
            for by in y + 2..y + 5 {
                l.put(m.0, by, m.1, post.clone());
            }
            let arm = style.lamp.as_ref().filter(|p| p.kind == LampKind::Arm && !p.arm.is_empty()).map_or(timber("_fence"), |p| p.arm.clone());
            l.put(m.0, y + 5, m.1, arm.clone());
            for s in SIDES {
                let c = at(s.0, s.1);
                l.put(c.0, y + 5, c.1, arm.clone());
                l.put(c.0, y + 4, c.1, hung(&light));
            }
            l.put(m.0, y + 6, m.1, slab_state(&slab, false));
            report.lamps += 4;
        }
        Centre::Monument => {
            for d in disc(2.3) {
                let c = at(d.0, d.1);
                let (ax, az) = (d.0.abs(), d.1.abs());
                if ax <= 1 && az <= 1 {
                    l.put(c.0, y, c.1, body.clone());
                    if ax + az == 1 {
                        l.put(c.0, y + 1, c.1, format!("{steps}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-d.0, -d.1))));
                    }
                } else {
                    let to = if ax >= az { (-d.0.signum(), 0) } else { (0, -d.1.signum()) };
                    l.put(c.0, y, c.1, if ax == 2 && az == 2 { slab_state(&slab, false) } else { format!("{steps}[facing={},half=bottom,shape=straight,waterlogged=false]", facing(to)) });
                }
            }
            let m = mid;
            for (i, s) in [&body, &stone, &body, &body, &body, &stone].into_iter().enumerate() {
                l.put(m.0, y + 1 + i as i32, m.1, s.clone());
            }
            for s in SIDES {
                let c = at(s.0, s.1);
                l.put(c.0, y + 6, c.1, format!("{steps}[facing={},half=top,shape=straight,waterlogged=false]", facing((-s.0, -s.1))));
            }
            l.put(m.0, y + 7, m.1, wall.clone());
            l.put(m.0, y + 8, m.1, light.clone());
            report.lamps += 1;
        }
        Centre::Garden => {
            planter(l, mid, y, &disc(2.9), &edge(2.9), &body, seed);
            let leaves = timber("_leaves");
            let bush = format!("{}[distance=7,persistent=true,waterlogged=false]", if (l.exists)(&leaves) { leaves } else { "minecraft:oak_leaves".into() });
            for d in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)] {
                let c = at(d.0, d.1);
                l.put(c.0, y + 1, c.1, bush.clone());
            }
            l.put(mid.0, y + 2, mid.1, bush);
            for d in [(1, 1), (-1, -1), (1, -1), (-1, 1)] {
                let c = at(d.0, d.1);
                if hash2(c.0, c.1, seed).is_multiple_of(2) {
                    l.put(c.0, y + 1, c.1, "minecraft:rose_bush[half=lower]");
                    l.put(c.0, y + 2, c.1, "minecraft:rose_bush[half=upper]");
                }
            }
        }
        Centre::Well => {
            for d in disc(1.5) {
                let c = at(d.0, d.1);
                if d == (0, 0) {
                    for by in y - 4..y {
                        l.put(c.0, by, c.1, "minecraft:water[level=0]");
                    }
                    l.put(c.0, y - 5, c.1, body.clone());
                } else {
                    for by in y - 4..=y {
                        l.put(c.0, by, c.1, body.clone());
                    }
                    if d.0 != 0 && d.1 != 0 {
                        for by in y + 1..y + 3 {
                            l.put(c.0, by, c.1, timber("_fence"));
                        }
                    } else {
                        l.put(c.0, y + 1, c.1, slab_state(&slab, false));
                    }
                }
            }
            // Its roof: two slopes and a ridge, a lantern under it.
            let (stairs, board, plank) = (timber("_stairs"), timber("_slab"), timber("_planks"));
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    let c = at(dx, dz);
                    let state = match dx.abs() {
                        2 => format!("{stairs}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-dx.signum(), 0))),
                        1 => format!("{stairs}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-dx.signum(), 0))),
                        _ => slab_state(&board, false),
                    };
                    l.put(c.0, y + 5 - dx.abs(), c.1, state);
                    if dx.abs() == 1 && dz.abs() == 1 {
                        l.put(c.0, y + 3, c.1, plank.clone());
                    } else if dx == 0 {
                        l.put(c.0, y + 4, c.1, plank.clone());
                    } else if dx.abs() == 1 {
                        l.put(c.0, y + 3, c.1, slab_state(&board, true));
                    }
                }
            }
            l.put(mid.0, y + 3, mid.1, hung(&light));
            report.lamps += 1;
        }
        Centre::Signpost => {
            // A stone step, a tall post, a board as long as an arm for each
            // way that leaves, one over the other, a cap on it.
            for d in disc(1.5) {
                let c = at(d.0, d.1);
                if d == (0, 0) {
                    l.put(c.0, y, c.1, body.clone());
                } else if d.0 == 0 || d.1 == 0 {
                    l.put(c.0, y, c.1, format!("{steps}[facing={},half=bottom,shape=straight,waterlogged=false]", facing((-d.0, -d.1))));
                } else {
                    l.put(c.0, y, c.1, slab_state(&slab, false));
                }
            }
            let m = mid;
            // (Those without holes.)
            let boards = first(l.exists, &["spruce_trapdoor", "dark_oak_trapdoor", "oak_trapdoor"]);
            let mut high = y + 5;
            for s in SIDES {
                let way = |c: Cell, l: &Layer| l.way.contains(&c) || l.there.walk.contains_key(&c);
                if (2..9).filter(|k| (-2..=2).any(|o| way(at(s.0 * k + s.1 * o, s.1 * k + s.0 * o), l))).count() < 6 {
                    continue;
                }
                // Upright, along the way it shows.
                let face = facing((s.1.abs(), s.0.abs()));
                for k in 1..=2 {
                    let c = at(s.0 * k, s.1 * k);
                    l.put(c.0, high, c.1, format!("{boards}[facing={face},half=bottom,open=true,powered=false,waterlogged=false]"));
                }
                high -= 1;
                if high < y + 3 {
                    high = y + 5;
                }
            }
            for by in y + 1..=y + 5 {
                l.put(m.0, by, m.1, format!("{}[axis=y]", timber("_log")));
            }
            l.put(m.0, y + 6, m.1, slab_state(&timber("_slab"), false));
        }
    }
}

/// Low walls beside the flights of steps of a way (`up`: where each point of
/// its course climbs), as high as one's knees, a pillar at both
/// ends of each.
pub(super) fn flights(l: &mut Layer, spec: &PathSpec, course: &[(f32, f32)], laid: &BTreeMap<Cell, (usize, f32)>, level: &[i32], up: &[Option<bool>]) {
    // (A path of earth keeps its bare steps.)
    if !stone_built(&spec.style) {
        return;
    }
    let stone = kerb(&spec.style, l.exists);
    let Some(slab) = l.form(&stone, "slab") else { return };
    let mut k = 0;
    while k < up.len() {
        if up[k].is_none() {
            k += 1;
            continue;
        }
        let from = k;
        // (A tread of a block between two steps does not end it.)
        while (k..(k + 4).min(up.len())).any(|j| up[j].is_some()) {
            k += 1;
        }
        // Four steps make a flight, where it is steep.
        let rise = (level[from] - level[k - 1]).abs();
        if rise < 4 || (rise as f32) < 0.33 * (k - from) as f32 * STEP {
            continue;
        }
        let mut beside: BTreeMap<Cell, (i32, usize)> = BTreeMap::new();
        for (&c, &(j, _)) in laid.iter().filter(|q| (from..k).contains(&q.1.0)) {
            for a in AROUND {
                let o = (c.0 + a.0, c.1 + a.1);
                if l.taken.contains(&o) || l.there.ways.contains(&o) || l.there.built.contains(&o) || !l.lets(o) {
                    continue;
                }
                let e = beside.entry(o).or_insert((level[j], j));
                if level[j] > e.0 {
                    *e = (level[j], j);
                }
            }
        }
        // The pillars: on each side, the wall's first and last column.
        let side = |c: Cell, j: usize| {
            let h = super::lay::heading(course, j);
            h.0 * (c.1 as f32 + 0.5 - course[j].1) - h.1 * (c.0 as f32 + 0.5 - course[j].0) > 0.0
        };
        let mut posts: Vec<Cell> = Vec::new();
        for right in [false, true] {
            let of = |last: bool| {
                let some = beside.iter().filter(|(c, q)| side(**c, q.1) == right);
                if last { some.max_by_key(|(c, q)| (q.1, **c)) } else { some.min_by_key(|(c, q)| (q.1, **c)) }.map(|q| *q.0)
            };
            posts.extend(of(false).into_iter().chain(of(true)));
        }
        for (&c, &(y, _)) in &beside {
            let Some((g, water)) = l.ground.at(c.0, c.1) else { continue };
            if water.is_some() {
                continue;
            }
            let g = crate::compose::block_top(l.tops.get(&c).map_or(g, |t| t.min(g)));
            for by in g.min(y) - 1..=y {
                l.put(c.0, by, c.1, stone.clone());
            }
            if posts.contains(&c) {
                l.put(c.0, y + 1, c.1, stone.clone());
                l.put(c.0, y + 2, c.1, slab_state(&slab, false));
            } else {
                l.put(c.0, y + 1, c.1, slab_state(&slab, false));
            }
            if l.tops.get(&c).is_some_and(|t| *t > (y + 1) as f32) {
                l.tops.insert(c, (y + 1) as f32);
            }
            l.bare.insert(c);
            l.taken.insert(c);
        }
    }
}

/// A bed of earth in a kerb a block high, flowers in it.
fn planter(l: &mut Layer, mid: Cell, y: i32, disc: &[(i32, i32)], edge: &[(i32, i32)], body: &str, seed: u64) {
    const FLOWERS: [&str; 6] = ["poppy", "oxeye_daisy", "cornflower", "allium", "azure_bluet", "short_grass|grass"];
    let kind = hash2(mid.0, mid.1, seed) as usize;
    for &(dx, dz) in disc {
        let c = (mid.0 + dx, mid.1 + dz);
        l.put(c.0, y - 1, c.1, "minecraft:dirt");
        if edge.contains(&(dx, dz)) {
            l.put(c.0, y, c.1, body.to_owned());
        } else {
            l.put(c.0, y, c.1, "minecraft:grass_block[snowy=false]");
            let n = hash2(c.0, c.1, seed ^ 7) as usize;
            if n % 5 < 4 {
                // Two kinds of flowers, and grass.
                let f = FLOWERS[if n.is_multiple_of(3) { 5 } else { (kind + n / 7 % 2) % 5 }];
                l.put(c.0, y + 1, c.1, super::style::resolve(f, l.exists));
            }
        }
    }
}

/// A tree of the game's size, its roots on `y`.
fn grown(l: &mut Layer, species: &str, mid: Cell, y: i32, seed: u64) {
    let Some(s) = crate::species::find(&[], &format!("{species}@game")).or_else(|| crate::species::find(&[], species)) else { return };
    let def = s.grow(&crate::species::Origin { species: s.id.clone(), variant: (seed % 5) as u16, scale: 1.0, shrink: 1.0, seed });
    let at = crate::objects::Placement { layer: 0, object: 0, x: mid.0, y, z: mid.1, turn: (seed % 4) as u8, mirror: false, under: false };
    let [w, h, d] = def.size.map(|s| s as i32);
    for ly in 0..h {
        for lz in 0..d {
            for lx in 0..w {
                let k = def.at(lx as usize, ly as usize, lz as usize);
                if k == 0 {
                    continue;
                }
                let (x, by, z) = at.world(&def, lx, ly, lz);
                let state = at.state(&def.palette[k as usize]);
                if name_of(&state).ends_with("leaf_litter") {
                    continue;
                }
                // No leaf in the way of who walks round it.
                if by >= y - 1 && (by > y + 2 || !name_of(&state).ends_with("_leaves")) {
                    l.put(x, by, z, state);
                }
            }
        }
    }
}
