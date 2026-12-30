//! The villages of a map together: what one knows of the others as it is
//! built, and the roads that join them (see
//! [`massif_structures::village::realm`]).

use crate::doc::Document;
use massif_core::coords::{TilePos, local_index};
use massif_core::local_materials::{Materials, Palette, Stone};
use massif_core::path::{CurveKind, PathPoint, PathSpec};
use massif_core::settlements::{Id, Item, Settlements, Shape, Village, street_kind};
use massif_core::structures::Link;
use massif_structures::ground::{Ground, WorldBlock};
use massif_structures::village::realm::{self, Seat, Standing};
use massif_structures::village::survey::Neighbour;

/// Where village `v` has its square: drawn, else the middle of its outline.
fn square(v: &Village) -> [i32; 2] {
    let drawn = v.built_marks.as_ref().unwrap_or(&v.marks).iter().find_map(|m| match m.shape {
        Shape::Point(p) if m.step.contains("square") => Some(p),
        _ => None,
    });
    drawn.unwrap_or_else(|| {
        massif_core::settlements::bounds(&v.outline).map_or([0; 2], |f| [0, 1].map(|a| (f.min[a] + f.max[a] + 1) / 2))
    })
}

/// How many buildings village `id` has.
fn houses(s: &Settlements, id: Id) -> u32 {
    s.buildings.iter().filter(|b| b.village == Some(id)).count() as u32
}

/// The other villages built on the map, as village `of` sees them: those
/// that know what they are built of.
pub fn neighbours(s: &Settlements, of: Id) -> Vec<Neighbour> {
    s.villages.iter().filter(|v| v.id != of && v.built).filter_map(|v| Some(Neighbour { id: v.id, at: square(v), houses: houses(s, v.id), palette: v.palette.clone()? })).collect()
}

/// Pass the fashions of the villages of `s` on again, once one is built: a
/// smaller village built before a larger one near takes its woods and its
/// walls as one built after it does. Only what its houses are made of
/// changes; a village locked, and a house locked, moved or made over by
/// hand, stay as they are.
pub fn pass_on(ground: &dyn Ground, s: &mut Settlements) {
    let ids: Vec<Id> = s.villages.iter().filter(|v| v.built && !v.locked && v.palette.is_some()).map(|v| v.id).collect();
    for id in ids {
        let v = s.village(id).expect("listed");
        let now = realm::fashion(ground, square(v), houses(s, id), &neighbours(s, id));
        let was = v.palette.as_ref().expect("listed");
        if now == was.fashion {
            continue;
        }
        let modded = v.built_with.as_ref().and_then(|b| b.0.modded.clone());
        let (palette, seed) = (Palette { fashion: now, ..was.clone() }, v.seed);
        // (The districts of a pack of their own found their own.)
        let own: Vec<Id> = v.districts.iter().filter(|d| d.pack.is_some()).map(|d| d.id).collect();
        for b in s.buildings.iter_mut().filter(|b| b.village == Some(id) && crate::settlements_ui::rebuilt(b) && b.district.is_none_or(|d| !own.contains(&d))) {
            // Drawn by its lowest corner, as when it was laid.
            let at = match &b.model {
                Some(_) => [b.origin[0], b.origin[2]],
                None => b.world_blocks().iter().fold([i32::MAX; 2], |m, (p, _)| [m[0].min(p[0]), m[1].min(p[2])]),
            };
            b.materials = Some(Materials { modded: modded.clone(), ..palette.building(seed, at) }).filter(|m| !m.is_pack());
        }
        if let Some(v) = s.village_mut(id) {
            v.palette = Some(palette);
        }
    }
}

fn stone_name(s: Stone) -> &'static str {
    match s {
        Stone::Stone => tr!("Stone"),
        Stone::Limestone => tr!("Limestone"),
        Stone::Sandstone => tr!("Sandstone"),
        Stone::RedSandstone => tr!("Red sandstone"),
        Stone::Granite => tr!("Granite"),
        Stone::Andesite => tr!("Andesite"),
        Stone::Tuff => tr!("Tuff"),
        Stone::Deepslate => tr!("Deepslate"),
        Stone::Volcanic => tr!("Basalt"),
        Stone::Mud => tr!("Mud brick"),
    }
}

fn wood_name(w: &str) -> &'static str {
    match w {
        "spruce" => tr!("Spruce"),
        "birch" => tr!("Birch"),
        "jungle" => tr!("Jungle wood"),
        "acacia" => tr!("Acacia"),
        "dark_oak" => tr!("Dark oak"),
        "mangrove" => tr!("Mangrove"),
        "cherry" => tr!("Cherry"),
        "pale_oak" => tr!("Pale oak"),
        _ => tr!("Oak"),
    }
}

/// What a village found round it, in a line.
pub fn told(p: &Palette) -> String {
    let found: Vec<&str> = p.stone.map(stone_name).into_iter().chain(p.wood.as_deref().map(wood_name)).collect();
    if found.is_empty() { tr!("Found nothing to build with near: its pack's blocks").to_owned() } else { tr!("Found near: {found}", found = found.join(", ")) }
}

/// The sand a road crosses at column `x`, `z`, if it does; none over water,
/// whose bed says nothing of the land.
fn sand(ground: &dyn Ground, x: i32, z: i32) -> Option<Option<Stone>> {
    let floor = ground.floor(x, z);
    if ground.surface(x, z) > floor {
        return None;
    }
    Some(match ground.block(x, floor - 1, z) {
        WorldBlock::Solid(s) => Stone::of_block(&s).filter(|s| matches!(s, Stone::Sandstone | Stone::RedSandstone)),
        _ => None,
    })
}

/// Road `line` cut where it goes from one ground to another, each part with
/// the sand it crosses, if any; a part of less than 40 blocks goes with the
/// one before it.
fn by_ground(ground: &dyn Ground, line: &[[i32; 2]]) -> Vec<(Option<Stone>, Vec<[i32; 2]>)> {
    // Along it, a place every four blocks and each of its points.
    let mut walk: Vec<([i32; 2], bool)> = Vec::new();
    for w in line.windows(2) {
        let n = (((w[1][0] - w[0][0]) as f32).hypot((w[1][1] - w[0][1]) as f32) / 4.0).ceil().max(1.0) as i32;
        walk.extend((0..n).map(|i| ([w[0][0] + (w[1][0] - w[0][0]) * i / n, w[0][1] + (w[1][1] - w[0][1]) * i / n], i == 0)));
    }
    walk.extend(line.last().map(|p| (*p, true)));
    // The runs of one ground: from where, and which.
    let mut runs: Vec<(usize, Option<Stone>)> = Vec::new();
    for (k, (p, _)) in walk.iter().enumerate() {
        let Some(s) = sand(ground, p[0], p[1]).or(runs.is_empty().then_some(None)) else { continue };
        if runs.last().is_none_or(|r| r.1 != s) {
            runs.push((k, s));
        }
    }
    loop {
        let end = |k: usize| runs.get(k + 1).map_or(walk.len(), |r| r.0);
        let Some(k) = (0..runs.len()).filter(|&k| runs.len() > 1 && end(k) - runs[k].0 < 10).min_by_key(|&k| end(k) - runs[k].0) else { break };
        if k == 0 {
            runs[1].0 = 0;
        }
        runs.remove(k);
        runs.dedup_by(|b, a| a.1 == b.1);
    }
    runs.iter().enumerate().map(|(k, &(from, s))| {
        let to = runs.get(k + 1).map_or(walk.len() - 1, |r| r.0);
        (s, (from..=to).filter(|&i| i == from || i == to || walk[i].1).map(|i| walk[i].0).collect())
    }).collect()
}

/// The style of a road round a village of `palette`, over `sand` or not:
/// the Path tool's for that ground, its stone and its wood the place's.
fn style(palette: &Palette, sand: Option<Stone>, width: i32) -> massif_core::path::Style {
    let id = match sand {
        Some(Stone::RedSandstone) => "badlands",
        Some(_) => "desert",
        None => "country",
    };
    let mut s = massif_core::path::style(id).cloned().unwrap_or_default();
    if id != "country" {
        return s;
    }
    let m = palette.common();
    let each = |t: &mut String| *t = t.split('|').map(|b| swapped(&m, b)).collect::<Vec<_>>().join("|");
    s.props.iter_mut().flat_map(|p| p.of.iter_mut().chain(&mut p.top)).for_each(each);
    if let Some(l) = &mut s.lamp {
        l.post.iter_mut().for_each(each);
    }
    [&mut s.bridge.deck, &mut s.bridge.beam, &mut s.bridge.rail, &mut s.bridge.pile, &mut s.slab, &mut s.stairs].into_iter().for_each(each);
    // Metalled where many pass, with the broken stone of the place; earth
    // where few do.
    if width >= 3 {
        let road = [("minecraft:dirt_path".to_owned(), 6), ("minecraft:gravel".to_owned(), 1), ("minecraft:coarse_dirt".to_owned(), 2)];
        let mix: Vec<(String, u32)> = palette.road(&road);
        // (A mix's weights are small numbers.)
        let most = mix.iter().map(|b| b.1).max().unwrap_or(1).max(1);
        s.surface = mix.iter().map(|(b, w)| (b.trim_start_matches("minecraft:").to_owned(), (w * 40 / most).max(1) as u16)).collect();
    }
    s
}

fn swapped(m: &Materials, block: &str) -> String {
    if block.is_empty() { String::new() } else { m.swap(&format!("minecraft:{block}")).trim_start_matches("minecraft:").to_owned() }
}

/// What a block of a village is to someone walking.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Of a street or a square where it lies in the ground; a wall, a post
    /// or a fence, gone round, where it stands on it.
    Paved,
    /// Worked: not walked on.
    Field,
    /// Walked over or through.
    Open,
}

fn kind(state: &str) -> Kind {
    let name = state.split('[').next().unwrap_or(state);
    if street_kind(state) == 1 {
        // (A path of earth is soil too.)
        Kind::Paved
    } else if name.ends_with("farmland") || name.ends_with("water") {
        Kind::Field
    } else if name.ends_with("air") || name.ends_with("_carpet") || name.ends_with(":snow") || massif_core::registry::plant_color(state).is_some() || street_kind(state) == 2 || massif_core::registry::is_soil(state) {
        Kind::Open
    } else {
        Kind::Paved
    }
}

/// What stands on the map, for the roads to take or to go round.
fn standing(doc: &Document) -> Standing {
    let dim = doc.dimension();
    let mut out = Standing::default();
    for b in &dim.settlements.buildings {
        let f = b.footprint().grown(1);
        out.taken.extend((f.min[0]..=f.max[0]).flat_map(|x| (f.min[1]..=f.max[1]).map(move |z| (x, z))));
    }
    for s in dim.structures.iter() {
        if s.is_path() {
            out.ways.extend(s.way.iter().flat_map(|&[x, z, n]| (x..x + n).map(move |x| (x, z))));
        } else if matches!(s.owner, Some(Item::Village(_) | Item::District(_))) {
            // Its streets and its squares are walked; its fields, its walls
            // and what else stands on the ground is gone round, not a branch
            // over a street nor the flowers of a verge.
            // (What it sows on the ground it leaves wild makes way for a
            // road, and is not there to go round the next time.)
            let r = s.columns();
            let (wild, sown) = (s.wild_in(r), s.sown());
            let kinds: Vec<Kind> = s.palette.iter().map(|p| kind(p)).collect();
            for sec in &s.sections {
                for &(at, k) in &sec.blocks {
                    let [x, y, z] = sec.block(at);
                    if sown.get(k as usize) == Some(&true) && wild.get((z - r.z0) as usize * r.width() as usize + (x - r.x0) as usize) == Some(&true) {
                        continue;
                    }
                    let Some(top) = dim.ground().view(TilePos::containing(x, z)).map(|v| v.top.get(local_index(x, z)).round() as i32) else { continue };
                    match kinds[k as usize] {
                        Kind::Paved if y == top - 1 => drop(out.ways.insert((x, z))),
                        Kind::Field if y == top - 1 => drop(out.taken.insert((x, z))),
                        Kind::Paved if y >= top && y < top + 2 => drop(out.taken.insert((x, z))),
                        _ => {}
                    }
                }
            }
        } else if s.owner.is_none() && !s.dresses() && s.min[1] < s.max[1] || matches!(s.owner, Some(Item::Wall(_))) {
            out.taken.extend(s.tops().into_keys());
        }
    }
    out
}

/// Join the villages built on the map by the roads their people would walk,
/// in place of those laid before: one step to undo.
pub fn join(doc: &mut Document) -> Option<String> {
    let s = doc.dimension().settlements.clone();
    let built: Vec<&Village> = s.villages.iter().filter(|v| v.built).collect();
    let seats: Vec<Seat> = built.iter().map(|v| Seat { id: v.id, at: square(v), houses: houses(&s, v.id) }).collect();
    let dim = doc.dim;
    doc.history.begin(tr!("Join the villages"), dim);
    {
        let mut edit = doc.history.edit(&mut doc.world, 0);
        // (The last laid first: each gives the land back as it found it.)
        while let Some(k) = edit.dim().structures.iter().rposition(|s| s.link.is_some() && s.is_path()) {
            massif_core::structures::take_away(&mut edit, k);
        }
    }
    let roads = {
        let ground = massif_structures::ground::MapGround::new(&doc.world, dim);
        let realms = realm::realms(&ground, &seats);
        realm::links(&ground, &seats, &realms, &standing(doc))
    };
    let cat = crate::true_color::catalogue();
    let mut told: Vec<String> = Vec::new();
    for (k, road) in roads.iter().enumerate() {
        let (a, b) = road.between;
        // The larger village's ways; out of the sand, not those of one in it.
        let sandy = |k: usize| built[k].palette.as_ref().is_some_and(|p| matches!(p.stone, Some(Stone::Sandstone | Stone::RedSandstone)));
        let of = if (sandy(a), seats[b].houses) <= (sandy(b), seats[a].houses) { a } else { b };
        let width = road.width();
        let name = format!("{} – {}", built[a].name, built[b].name);
        let link = Link { between: [seats[a].id, seats[b].id], trips: road.trips };
        let parts = by_ground(&massif_structures::ground::MapGround::new(&doc.world, dim), &road.line);
        for (n, (sand, line)) in parts.into_iter().enumerate() {
            let style = style(built[of].palette.as_ref().unwrap_or(&Palette::default()), sand, width);
            let spec = PathSpec {
                style: style.resolved(&|b| crate::path_draft::has_block(cat.as_deref(), b)),
                width: width as f32,
                curve: CurveKind::Smooth,
                edges: 0.6,
                decoration: 0.1,
                lamps: 0,
                bridges: true,
                avoid_trees: false,
                banks: 4.0,
                grade: 0.34,
                seed: built[of].seed.wrapping_add((k * 16 + n) as u64),
                works: Default::default(),
            };
            let points: Vec<PathPoint> = line.iter().map(|p| PathPoint { at: (p[0] as f32 + 0.5, p[1] as f32 + 0.5), bend: None, width: None }).collect();
            let plan = massif_core::path::plan_path(&doc.world, dim, &points, &spec);
            let modded = built[of].built_with.as_ref().and_then(|b| b.0.modded.as_deref());
            let report = massif_core::path::build_path(&mut doc.history, &mut doc.world, dim, &plan, &spec, &|b| crate::path_draft::has_block(cat.as_deref(), b), &|s| {
                crate::settlements_ui::pave(s, modded);
                crate::structure_tool::colors_of(s, cat.as_deref());
                s.name = name.clone();
                s.link = Some(link);
            });
            if report.id != 0 && !told.contains(&name) {
                told.push(name.clone());
            }
        }
    }
    doc.commit();
    Some(if told.is_empty() { tr!("No road: the villages are too far apart, or too small, for people to go from one to another").to_owned() } else { tr!("Joined: {roads}", roads = told.join(", ")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grass to x = 100, sand past it but for a patch of grass 12 blocks
    /// wide.
    struct Shore;

    impl Ground for Shore {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, _: i32, _: i32) -> i32 {
            64
        }
        fn floor(&self, _: i32, _: i32) -> i32 {
            64
        }
        fn block(&self, x: i32, _: i32, _: i32) -> WorldBlock {
            WorldBlock::Solid(if x < 100 || (160..172).contains(&x) { "minecraft:grass_block[snowy=false]" } else { "minecraft:sand" }.into())
        }
    }

    #[test]
    fn a_road_changes_with_the_ground_and_stays_whole() {
        let line = [[0, 0], [60, 10], [220, 30], [300, 0]];
        let parts = by_ground(&Shore, &line);
        assert_eq!(parts.iter().map(|p| p.0).collect::<Vec<_>>(), [None, Some(Stone::Sandstone)]);
        assert_eq!(parts[0].1.last(), parts[1].1.first(), "end to end");
        assert_eq!((parts[0].1[0], *parts[1].1.last().unwrap()), ([0, 0], [300, 0]));
        assert!((parts[1].1[0][0] - 100).abs() <= 4);
        assert_eq!(by_ground(&Shore, &line[..2]).len(), 1);
    }
}
