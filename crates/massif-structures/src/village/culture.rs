//! Villages whose houses a mod's own rules draw (`massif_core::facade`)
//! rather than a pack: medieval, of the sand, or Japanese, for the blocks of
//! Conquest Reforged. The site, the roads and their traffic are the generator's, as for any village;
//! the land beside them is then cut into lots, wall to wall, and built on.

use super::roads::RoadKind;
use super::buildings::Placement;
use super::walls::Enclosure;
use super::{Params, Request, Side, Theme, height, plan};
use crate::build::Builder;
use crate::ground::Ground;
use crate::vanilla::{Adapted, Built};
use massif_core::facade::town::{Ask, Land, Town, Use};
use massif_core::local_materials::Stone;
use massif_core::structures::Piece;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The mod whose blocks they are of.
pub const MOD: &str = "conquest";
/// The piece that says a village's blocks are the mod's already, each chosen
/// for its place: none is to be swapped again.
pub const DRAWN: &str = "prop:drawn";

/// The people a village is of, where their houses have rules of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Culture {
    Medieval,
    Desert,
    Japanese,
}

/// Whose village `theme` makes with `params`, if one of them.
pub fn of(theme: &Theme, params: &Params) -> Option<Culture> {
    if params.modded.as_deref() != Some(MOD) || theme.vanilla.is_some() {
        return None;
    }
    // Told whose it is, whatever its land.
    match params.people.as_deref() {
        Some("medieval") => return Some(Culture::Medieval),
        Some("desert") => return Some(Culture::Desert),
        Some("pack") => return None,
        _ => {}
    }
    if theme.name == super::japanese::NAME && theme.kind("temple").is_some() {
        return Some(Culture::Japanese);
    }
    if theme.local.as_ref().is_some_and(of_sand) {
        return Some(Culture::Desert);
    }
    (theme.name == super::medieval::NAME && theme.kind("town_hall").is_some()).then_some(Culture::Medieval)
}

/// Whether the land's own stone is of the sand, and no tree grows on it.
fn of_sand(land: &massif_core::local_materials::Palette) -> bool {
    land.stone.is_some_and(|s| matches!(s, Stone::Sandstone | Stone::RedSandstone)) && land.wood.is_none()
}

/// The buildings of the Japanese pack its village keeps, in the mod's blocks:
/// what stands round its forecourt.
const TEMPLE: [&str; 6] = ["temple", "pagoda", "torii", "sanmon", "bell_tower", "chozuya"];

/// How wide a square its market needs.
fn square(houses: u32) -> i32 {
    match houses {
        ..12 => 17,
        12..30 => 23,
        _ => 27,
    }
}

pub fn build(ground: &dyn Ground, req: &Request, culture: Culture) -> Result<Built, String> {
    let seed = req.params.seed.unwrap_or(req.seed);
    // Its roads: the generator's own, with none of the pack's buildings by
    // them, its homes close together.
    let mut theme = req.theme.clone();
    let mut params = req.params.clone();
    // (How far to each side of its middle a lane and a main road reach: the
    // eaves of Japanese houses stand out over theirs.)
    let wide = match culture {
        Culture::Desert => [1, 1],
        Culture::Medieval => [1, 2],
        Culture::Japanese => [2, 3],
    };
    params.density = params.density.max(0.8);
    params.house_kind = None;
    params.edits.clear();
    params.gardens = Some(false);
    (params.fields, params.props) = (0.0, 0.0);
    let asked = params.houses.unwrap_or((30.0 * req.params.density.clamp(0.2, 1.0) / 0.6).round() as u32).clamp(3, 120);
    params.houses = Some(asked);
    theme.gardens = false;
    theme.land = None;
    theme.side.width = 3;
    params.street_width = Some(params.street_width.unwrap_or(4).clamp(3, 6));
    if culture != Culture::Japanese
        && let Some(p) = &mut theme.paving
    {
        p.style.width = square(asked);
    }
    let mut pl = params.plan.as_deref().cloned().unwrap_or_else(|| plan::Plan { squares: vec![[(req.rect.x0 + req.rect.x1) / 2, (req.rect.z0 + req.rect.z1) / 2]], reach: 64, ..plan::Plan::default() });
    if culture != Culture::Japanese {
        pl.centre.clear();
    }
    if pl.squares.is_empty() {
        pl.squares = pl.centres();
    }
    let centre = pl.squares.first().copied().ok_or("the village needs a square or a road")?;
    params.plan = Some(Box::new(pl));
    let (stages, _) = super::stages(None, ground, &Request { theme: &theme, rect: req.rect, inside: req.inside, seed: req.seed, params: params.clone(), id: req.id })?;
    let area = &stages.area;
    let road = stages.roads.cells(area);
    // The land it may take: round its roads, dry, its walls kept clear.
    let (mut lo, mut hi) = (centre, centre);
    for &(x, z) in road.keys() {
        (lo, hi) = ([lo[0].min(x), lo[1].min(z)], [hi[0].max(x), hi[1].max(z)]);
    }
    const ROUND: i32 = 44;
    let r = area.rect;
    let at = [(lo[0] - ROUND).max(r[0]), (lo[1] - ROUND).max(r[1])];
    let end = [(hi[0] + ROUND).min(r[2] - 1), (hi[1] + ROUND).min(r[3] - 1)];
    let size = [end[0] - at[0] + 1, end[1] - at[1] + 1];
    if size[0] < 32 || size[1] < 32 {
        return Err("nothing could be built there: too steep, too wet, or too small".into());
    }
    let temple: Vec<Placement> = if culture == Culture::Japanese { stages.buildings.placed.iter().filter(|p| TEMPLE.contains(&p.kind.as_str())).cloned().collect() } else { Vec::new() };
    let holy = |x: i32, z: i32| temple.iter().any(|p| x >= p.min[0] && x <= p.max[0] && z >= p.min[2] && z <= p.max[2]);
    let kept = stages.walls.as_ref().map(|w| w.reserved()).unwrap_or_default();
    let (mut floor, mut uses, mut bridges) = (Vec::new(), Vec::new(), Vec::new());
    // (Three wide at the least, whoever takes them.)
    let mut lanes: HashMap<(i32, i32), Use> = HashMap::new();
    for line in &stages.roads.lines {
        let of = if line.kind == RoadKind::Main { Use::Main } else { Use::Lane };
        for p in line.points.iter().filter(|_| line.kind != RoadKind::Square) {
            let n = wide[usize::from(of == Use::Main && line.width > 2)];
            for (a, b) in (-n..=n).flat_map(|a| (-n..=n).map(move |b| (a, b))) {
                let u = lanes.entry((p[0] + a, p[1] + b)).or_insert(of);
                if of == Use::Main {
                    *u = of;
                }
            }
        }
    }
    for (&c, &kind) in &road {
        match kind {
            RoadKind::Square => {
                lanes.insert(c, Use::Square);
            }
            RoadKind::Main => {
                lanes.insert(c, Use::Main);
            }
            RoadKind::Side => {
                lanes.entry(c).or_insert(Use::Lane);
            }
        }
    }
    // An Area painted holds its houses' eaves too, a block out of their
    // walls.
    let painted = params.plan.as_ref().is_some_and(|p| p.painted);
    let edge = |x: i32, z: i32| painted && (-1..=1).any(|a| (-1..=1).any(|b| !area.contains(x + a, z + b)));
    for z in at[1]..=end[1] {
        for x in at[0]..=end[0] {
            let (f, wet) = height(ground, x, z);
            floor.push(f);
            let way = lanes.get(&(x, z)).copied();
            if wet && way.is_some() {
                bridges.push([x, z]);
            }
            uses.push(if wet || !area.contains(x, z) || area.paths.has((x, z)) || holy(x, z) { Use::Out } else if let Some(u) = way { u } else if kept.contains(&(x, z)) || edge(x, z) { Use::Out } else { Use::Free });
        }
    }
    let (land, ask) = (Land { at, size, floor, uses, centre }, Ask { seed, houses: asked as usize, wealth: (0.5 + (req.params.wealth as f64 - 0.5) * 1.6).clamp(0.0, 1.0), slope: params.max_slope });
    let town = match culture {
        Culture::Medieval => massif_core::facade::medieval_town_on(land, &ask),
        Culture::Desert => massif_core::facade::desert_town_on(land, &ask),
        Culture::Japanese => massif_core::facade::japanese_town_on(land, &ask),
    };
    lay(ground, req, &theme, &params, &stages, town, &temple, &bridges, centre)
}

#[allow(clippy::too_many_arguments)]
fn lay(ground: &dyn Ground, req: &Request, theme: &Theme, params: &Params, stages: &super::Stages, town: Town, temple: &[Placement], bridges: &[[i32; 2]], centre: [i32; 2]) -> Result<Built, String> {
    let seed = params.seed.unwrap_or(req.seed);
    if town.lots.is_empty() {
        return Err("nothing could be built there: too steep, too wet, or too small".into());
    }
    let paths = &stages.area.paths;
    let mut heights: HashMap<(i32, i32), i32> = town.floors.iter().map(|(c, h)| ((c[0], c[1]), *h)).filter(|(c, _)| !paths.has(*c)).collect();
    let within = |p: &Placement, x: i32, z: i32| x >= p.min[0] && x <= p.max[0] && z >= p.min[2] && z <= p.max[2];
    for &([x, z], h) in stages.buildings.heights.iter().filter(|(c, _)| temple.iter().any(|p| within(p, c[0], c[1])) && !paths.has((c[0], c[1]))) {
        heights.entry((x, z)).or_insert(h);
    }
    let adapted = Adapted { inner: ground, heights };
    let mut b = Builder::new(&adapted, seed);
    let mut unknown = Vec::new();
    // Its walls first, of the land's stone in the mod's blocks: what stands
    // against them stays.
    if let Some(w) = stages.walls.as_ref().filter(|w| !w.line.is_empty()) {
        if params.enclosure == Enclosure::Ramparts {
            super::lay::lay_walls(&mut b, &adapted, theme, w, &mut super::lay::Plans::none(&super::lay::DiskPlans::default(), seed), &mut unknown);
        } else {
            b.materials = theme.local.as_ref().map(|l| l.common());
            super::lay::lay_enclosure(&mut b, &adapted, params.enclosure, w, paths, seed);
            b.materials = None;
        }
    }
    b.pack.clear();
    for [x, z] in bridges.iter().filter(|c| !paths.has((c[0], c[1]))) {
        b.set([*x, ground.surface(*x, *z) - 1, *z], "conquest:rustic_spruce_wood_planks", None);
    }
    // Clear what grew over its lanes and its rooms.
    for (c, h) in &town.floors {
        for u in 0..2 {
            let p = [c[0], h + u, c[1]];
            if !paths.has((c[0], c[1])) && !town.site.blocks.contains_key(&p) {
                b.set(p, "minecraft:air", None);
            }
        }
    }
    for (p, s) in &town.site.blocks {
        b.set(*p, s, None);
    }
    // Its houses, each from its plan.
    let homes: Vec<_> = town.homes.iter().map(|h| massif_core::facade_house::of_home(h, 0)).collect();
    let mut stands: BTreeMap<[i32; 3], String> = town.site.blocks.clone();
    let mut housed: HashSet<[i32; 3]> = HashSet::new();
    for (p, s) in homes.iter().flat_map(|h| h.world_blocks()) {
        b.set(p, &s, None);
        housed.insert(p);
        stands.insert(p, s);
    }
    // Its temple, as its pack has it, in the mod's blocks; where its eaves
    // meet a house's, the house's stay, as the Designer draws them again.
    let plans = super::lay::DiskPlans::default();
    let mut pieces = Vec::new();
    for p in temple {
        match super::lay::PlanSource::plan(&plans, &p.file) {
            Ok(plan) => {
                for (q, state, data) in &plan.blocks {
                    let at = crate::geom::place(*q, p.origin, p.turn);
                    if housed.contains(&at) {
                        continue;
                    }
                    let state = massif_core::objects::transform_state(state, p.turn, false);
                    let of = massif_core::mod_profiles::in_village(MOD, &state, false).unwrap_or(state);
                    b.set(at, &of, data.clone());
                }
                pieces.push(Piece { min: p.min, max: p.max, template: p.kind.clone(), origin: p.origin, turn: p.turn, depth: 0, ground_delta: p.door[1] - p.origin[1], rigid: true, processors: String::new(), key: p.key });
            }
            Err(e) => unknown.push(format!("schematic {} (could not be read: {e})", p.file.display())),
        }
    }
    b.pieces.extend(pieces);
    // Its buildings: each lot, and what stands out of its walls where no
    // neighbour does.
    let on = |r: [i32; 4], x: i32, z: i32| x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3];
    let mut land = HashSet::new();
    let mut rows: HashMap<[i32; 2], (i32, i32)> = HashMap::new();
    for p in stands.keys() {
        let e = rows.entry([p[0], p[2]]).or_insert((p[1], p[1]));
        *e = (e.0.min(p[1]), e.1.max(p[1]));
    }
    let ground_of: HashMap<[i32; 2], i32> = town.floors.iter().copied().collect();
    let mut boxes: Vec<[i32; 4]> = town.lots.iter().map(|l| l.rect).chain(temple.iter().map(|p| [p.min[0], p.min[2], p.max[0], p.max[2]])).collect();
    for (k, l) in town.lots.iter().enumerate() {
        let mut r = l.rect;
        for d in Side::ALL {
            let s = d.step();
            let mut to = r;
            for a in 0..2 {
                if s[a] < 0 { to[a] -= 1 } else if s[a] > 0 { to[a + 2] += 1 }
            }
            if !boxes.iter().enumerate().any(|(j, o)| j != k && o[0] <= to[2] && o[2] >= to[0] && o[1] <= to[3] && o[3] >= to[1]) {
                r = to;
            }
        }
        boxes[k] = r;
        let (mut low, mut high) = (l.ground - 1, l.ground);
        for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
            if let Some(&(a, c)) = rows.get(&[x, z]) {
                if on(l.rect, x, z) {
                    low = low.min(a);
                }
                high = high.max(c);
            }
            // (The lane before it stays the village's.)
            if !on(l.rect, x, z)
                && let Some(&h) = ground_of.get(&[x, z])
            {
                land.extend((h - 24..=h).filter(|&y| y < h || stands.get(&[x, y, z]).is_some_and(|s| s.contains("_slab[layers="))).map(|y| [x, y, z]));
            }
        }
        let turn = match l.front {
            massif_core::facade::Dir::North => 0,
            massif_core::facade::Dir::East => 1,
            massif_core::facade::Dir::South => 2,
            massif_core::facade::Dir::West => 3,
        };
        b.pieces.push(Piece { min: [r[0], low, r[1]], max: [r[2], high, r[3]], // (The garden of a house that is a plan is the village's.)
            template: if l.kind == "house_in_its_garden" { "prop:garden".into() } else { l.kind.into() }, origin: [l.rect[0], l.ground, l.rect[1]], turn, depth: 0, ground_delta: 0, rigid: true, processors: String::new(), key: Some([l.rect[0], l.rect[1]]) });
    }
    let c = [centre[0], ground.floor(centre[0], centre[1]), centre[1]];
    b.pieces.push(Piece { min: c, max: c, template: DRAWN.into(), origin: c, turn: 0, depth: 0, ground_delta: 0, rigid: true, processors: String::new(), key: None });
    let name = if req.theme.pack.is_empty() { format!("{} village", req.theme.name) } else { req.theme.name.clone() };
    let mut s = b.finish(req.id, &name, "", true, 0);
    paths.clear(&mut s);
    s.kind = String::new();
    Ok(Built { structure: s, heights: adapted.heights.clone(), unknown, land, palette: theme.local.clone(), pack: HashMap::new(), homes, cut_off: stages.buildings.cut_off, ways: Default::default() })
}

#[cfg(test)]
mod tests {
    use super::super::survey;
    use super::super::{japanese, layout, medieval, pack};
    use super::*;
    use crate::ground::{Growth, WorldBlock};
    use massif_core::coords::BlockRect;
    use massif_core::settlements::{Mark, Shape};

    /// Dunes over sandstone that shows on their steep sides, a dry valley
    /// across.
    struct Dunes;

    impl Dunes {
        fn at(x: i32, z: i32) -> i32 {
            let (x, z) = (x as f32, z as f32);
            let ridge = 26.0 * (-((z + 96.0 + 14.0 * (x / 41.0).sin()) / 30.0).powi(2)).exp();
            (74.0 + 4.0 * (x / 60.0 + z / 130.0).sin() + 3.5 * (z / 47.0 - x / 190.0).cos() + 0.8 * (x / 13.0).sin() * (z / 17.0).cos() + ridge).round() as i32
        }
    }

    impl Ground for Dunes {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            Dunes::at(x, z)
        }
        fn floor(&self, x: i32, z: i32) -> i32 {
            Dunes::at(x, z)
        }
        fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
            let h = Dunes::at(x, z);
            let steep = (Dunes::at(x + 2, z) - h).abs().max((Dunes::at(x, z + 2) - h).abs()) > 2;
            match h - 1 - y {
                ..0 => WorldBlock::Air,
                0..3 if !steep => WorldBlock::Solid("minecraft:sand".into()),
                _ => WorldBlock::Solid("minecraft:sandstone".into()),
            }
        }
        fn woods(&self, _: BlockRect, _: i32) -> Vec<Growth> {
            Vec::new()
        }
    }

    fn made(ground: &dyn Ground, pack_: fn(&std::path::Path) -> std::io::Result<std::path::PathBuf>, modded: Option<&str>, houses: u32, seed: u64) -> Built {
        let dir = std::env::temp_dir().join(format!("massif-culture-{}-{seed}-{houses}-{:?}-{}", std::process::id(), std::thread::current().id(), modded.unwrap_or("none")));
        let root = pack_(&dir).unwrap();
        let theme = pack::read_pack(&root).unwrap().remove(0);
        let marks = [Mark { step: "square".into(), shape: Shape::Point([0, 0]) }, Mark { step: "main_road".into(), shape: Shape::Line(vec![[-96, 30], [-6, 6], [90, -20]]) }];
        let plan = layout::plan(theme.layout.as_ref().unwrap(), &marks);
        let params = Params { plan: Some(Box::new(plan)), houses: Some(houses), houses_by_hand: true, materials: Some(survey::Ask::default()), modded: modded.map(str::to_owned), ..Params::default() };
        let out = super::super::build(None, ground, &Request { theme: &theme, rect: BlockRect::new(-130, -130, 130, 130), inside: &|_, _| true, seed, params, id: 1 }).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    fn blocks(b: &Built) -> std::collections::BTreeMap<[i32; 3], String> {
        b.structure.sections.iter().flat_map(|s| s.blocks.iter().map(move |q| (s.block(q.0), b.structure.palette[q.1 as usize].clone()))).collect()
    }

    /// In an Area painted, a C or a disc, all of it stands inside: its
    /// houses, its landmarks, its gardens.
    #[test]
    #[allow(clippy::type_complexity)]
    fn a_people_s_village_stays_in_its_area() {
        let c = |x: i32, z: i32| (x + 34).pow(2) + z * z <= 74 * 74 && !((-62..-14).contains(&x) && z > -12);
        let disc = |x: i32, z: i32| x * x + z * z <= 60 * 60;
        let areas: [(&str, &(dyn Fn(i32, i32) -> bool + Sync)); 2] = [("C", &c), ("disc", &disc)];
        type Pack = fn(&std::path::Path) -> std::io::Result<std::path::PathBuf>;
        let peoples: [(&str, &dyn Ground, Pack); 3] = [("desert", &Dunes, medieval::write_medieval_pack), ("medieval", &Hills, medieval::write_medieval_pack), ("japanese", &Hills, japanese::write_japanese_pack)];
        let mut bad = Vec::new();
        for (name, inside) in areas {
            for (people, ground, pack_) in peoples {
                for seed in [3, 5, 14] {
                    let dir = std::env::temp_dir().join(format!("massif-culture-area-{}-{seed}-{name}-{people}", std::process::id()));
                    let theme = pack::read_pack(&pack_(&dir).unwrap()).unwrap().remove(0);
                    let mut plan = layout::plan(theme.layout.as_ref().unwrap(), &[Mark { step: "square".into(), shape: Shape::Point([0, 0]) }]);
                    plan.painted = true;
                    let params = Params { plan: Some(Box::new(plan)), houses: Some(29), houses_by_hand: true, materials: Some(survey::Ask::default()), modded: Some(MOD.into()), ..Params::default() };
                    let v = super::super::build(None, ground, &Request { theme: &theme, rect: BlockRect::new(-130, -130, 130, 130), inside, seed, params, id: 1 }).unwrap();
                    let _ = std::fs::remove_dir_all(&dir);
                    let out: Vec<_> = v.homes.iter().map(|b| ("home".to_owned(), b.footprint().min, b.footprint().max)).chain(v.structure.pieces.iter().map(|p| (p.template.clone(), [p.min[0], p.min[2]], [p.max[0], p.max[2]]))).filter(|(_, lo, hi)| (lo[0]..=hi[0]).any(|x| (lo[1]..=hi[1]).any(|z| !inside(x, z)))).collect();
                    eprintln!("{people}, {name}, seed {seed}: {} homes, {} pieces, {} out of the Area", v.homes.len(), v.structure.pieces.len(), out.len());
                    if !out.is_empty() {
                        bad.push((people, name, seed, out));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    /// In the sand with the mod's blocks: its people's houses, wall to wall,
    /// nothing of the pack's nor of a meadow; the same each time. Without
    /// them, the village there was.
    #[test]
    fn a_village_of_the_sand_is_its_peoples() {
        let v = made(&Dunes, medieval::write_medieval_pack, Some(MOD), 34, 5);
        let has = blocks(&v);
        let houses = v.structure.pieces.iter().filter(|p| p.template == "house").count();
        assert!((30..=34).contains(&houses), "{houses} houses");
        assert!(v.structure.pieces.iter().any(|p| p.template == "caravanserai") && v.structure.pieces.iter().any(|p| p.template == DRAWN));
        for s in v.structure.palette.iter() {
            assert!(!["grass", "hay", "wheat", "cobblestone", "oak_log"].iter().any(|k| s.contains(k)), "{s} in the sand");
        }
        assert!(has.values().filter(|s| s.contains("cact")).count() > 20);
        assert_eq!(v.structure, made(&Dunes, medieval::write_medieval_pack, Some(MOD), 34, 5).structure);
        let vanilla = made(&Dunes, medieval::write_medieval_pack, None, 34, 5);
        assert!(vanilla.structure.palette.iter().all(|s| s.starts_with("minecraft:")));
        // Written to look at (MASSIF_CULTURE=<folder>), its land with it.
        if let Some(dir) = std::env::var_os("MASSIF_CULTURE") {
            for (houses, seed) in [(34, 5), (22, 14), (60, 3)] {
                let v = made(&Dunes, medieval::write_medieval_pack, Some(MOD), houses, seed);
                write(&v, &Dunes, &Dunes::at, &std::path::Path::new(&dir).join(format!("sand-{houses}.txt")));
            }
        }
    }

    /// Green hills with a river along them.
    struct Hills;

    impl Hills {
        fn at(x: i32, z: i32) -> i32 {
            let (x, z) = (x as f32, z as f32);
            let up = 24.0 * (-((z + 118.0 + 12.0 * (x / 37.0).sin()) / 34.0).powi(2)).exp();
            let bed = (-((z - 92.0 - 13.0 * (x / 43.0).sin()) / 9.0).powi(2)).exp();
            (72.0 + 3.0 * (x / 66.0 + z / 120.0).sin() + 2.5 * (z / 51.0 - x / 170.0).cos() + up - 13.0 * bed).round() as i32
        }
    }

    impl Ground for Hills {
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            320
        }
        fn surface(&self, x: i32, z: i32) -> i32 {
            Hills::at(x, z).max(66)
        }
        fn floor(&self, x: i32, z: i32) -> i32 {
            Hills::at(x, z)
        }
        fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
            match Hills::at(x, z) - 1 - y {
                ..0 => WorldBlock::Air,
                0 if y >= 65 => WorldBlock::Solid("minecraft:grass_block[snowy=false]".into()),
                0..3 => WorldBlock::Solid("minecraft:dirt".into()),
                _ => WorldBlock::Solid("minecraft:stone".into()),
            }
        }
        fn woods(&self, _: BlockRect, _: i32) -> Vec<Growth> {
            Vec::new()
        }
    }

    /// The Japanese pack's, with the mod's blocks: town houses and gardens
    /// by the mod's rules round the pack's own temple.
    #[test]
    fn a_japanese_village_keeps_its_temple() {
        let v = made(&Hills, japanese::write_japanese_pack, Some(MOD), 34, 5);
        let count = |t: &str| v.structure.pieces.iter().filter(|p| p.template == t).count();
        assert!(count("house") > 20 && count("prop:garden") > 0 && v.homes.len() == count("house") + count("prop:garden") && count("temple") == 1, "{:?}", v.structure.pieces.iter().map(|p| &p.template).collect::<Vec<_>>());
        assert_eq!(v.structure, made(&Hills, japanese::write_japanese_pack, Some(MOD), 34, 5).structure);
        if let Some(dir) = std::env::var_os("MASSIF_CULTURE") {
            for (houses, seed) in [(34, 5), (22, 14), (60, 3)] {
                write(&made(&Hills, japanese::write_japanese_pack, Some(MOD), houses, seed), &Hills, &Hills::at, &std::path::Path::new(&dir).join(format!("japan-{houses}.txt")));
            }
        }
    }

    /// The Medieval pack's on green land, with the mod's blocks: its people's
    /// houses in rows, its church, its hall and its watch by the same rules.
    #[test]
    fn a_medieval_village_has_its_works() {
        let v = made(&Hills, medieval::write_medieval_pack, Some(MOD), 34, 5);
        let count = |t: &str| v.structure.pieces.iter().filter(|p| p.template == t).count();
        assert!(count("house") > 24 && count("church") == 1 && count("town_hall") == 1 && count("watch_tower") == 1, "{:?}", v.structure.pieces.iter().map(|p| &p.template).collect::<Vec<_>>());
        assert_eq!(v.structure, made(&Hills, medieval::write_medieval_pack, Some(MOD), 34, 5).structure);
    }

    /// Every house of the three is a plan of cells, which is what stands: the
    /// Building Designer draws from it the blocks the village has there.
    #[test]
    fn every_house_is_a_plan() {
        for (ground, pack) in [(&Hills as &dyn Ground, medieval::write_medieval_pack as fn(&std::path::Path) -> _), (&Hills, japanese::write_japanese_pack), (&Dunes, medieval::write_medieval_pack)] {
            let v = made(ground, pack, Some(MOD), 34, 5);
            let has = blocks(&v);
            let count = |t: &str| v.structure.pieces.iter().filter(|p| p.template == t).count();
            assert!(v.homes.len() > 24 && v.homes.len() == count("house") + count("prop:garden"));
            // (Eaves over a neighbour's: the last one's.)
            let all: BTreeMap<[i32; 3], String> = v.homes.iter().flat_map(|h| h.world_blocks()).collect();
            for h in &v.homes {
                assert!(!h.cells.is_empty() && h.model.is_none() && h.of_pack() && massif_core::facade_house::style(h).is_some());
            }
            for (p, s) in &all {
                assert_eq!(has.get(p), Some(s), "{p:?}");
            }
        }
    }

    /// The village on its land, from its corner, as the facades' scenes are.
    fn write(v: &Built, ground: &dyn Ground, at: &dyn Fn(i32, i32) -> i32, to: &std::path::Path) {
        const R: i32 = 150;
        let h = |x: i32, z: i32| v.heights.get(&(x, z)).copied().unwrap_or(at(x, z));
        let mut all = blocks(v);
        for x in -R..R {
            for z in -R..R {
                let low = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(a, b)| h(x + a, z + b)).min().unwrap();
                for y in h(x, z)..ground.surface(x, z) {
                    all.entry([x, y, z]).or_insert("minecraft:water[level=0]".into());
                }
                for y in low - 2..h(x, z) {
                    if let WorldBlock::Solid(s) = ground.block(x, y.min(at(x, z) - 1), z) {
                        all.entry([x, y, z]).or_insert(s.to_string());
                    }
                }
            }
        }
        let low = all.keys().map(|p| p[1]).min().unwrap();
        let mut out = String::new();
        for (p, s) in all.iter().filter(|(_, s)| !s.ends_with(":air")) {
            out += &format!("{} {} {} {s}\n", p[0] + R, p[1] - low, p[2] + R);
        }
        std::fs::write(to, format!("# low {low}\n{out}")).unwrap();
        eprintln!("{}: low {low}, {:?}", to.display(), v.structure.pieces.iter().fold(std::collections::BTreeMap::new(), |mut m, p| { *m.entry(p.template.clone()).or_insert(0) += 1; m }));
    }
}
