//! What the ground round a village has to build with: the rock that shows or
//! lies under the soil, the trees painted on the map, each weighing less the
//! farther it is. Read from what the map is, never drawn: the same map gives
//! the same village.

use super::pack::{RoadStyle, Theme};
use super::realm;
use crate::ground::{Ground, WorldBlock};
use massif_core::coords::BlockRect;
use massif_core::local_materials::{Palette, Stone, WOODS};
use serde::{Deserialize, Serialize};

/// How far from its square a village looks, in blocks.
pub const REACH: i32 = 224;
/// Between two columns read.
const STEP: i32 = 8;
/// How deep it digs for rock.
const DEPTH: i32 = 8;

/// A village that takes its materials from the ground, and the other
/// villages there when it is built, whose fashion may reach it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ask {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub neighbours: Vec<Neighbour>,
}

/// Another village of the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Neighbour {
    pub id: u32,
    pub at: [i32; 2],
    pub houses: u32,
    pub palette: Palette,
}

/// How much something `d` blocks from the square weighs: whole over the
/// village itself, a third 48 blocks past it.
fn weight(d: f32) -> f32 {
    (-(d - 32.0).max(0.0) / 48.0).exp()
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The first stone down column `x`, `z` and how much it counts: whole where
/// rock shows, less for sand, little under the soil. None under water.
fn stone_at(ground: &dyn Ground, x: i32, z: i32) -> Option<(Stone, f32)> {
    let top = ground.floor(x, z);
    if ground.surface(x, z) > top || top <= ground.min_y() {
        return None;
    }
    let mut loose = None;
    for d in 0..DEPTH {
        let WorldBlock::Solid(state) = ground.block(x, top - 1 - d, z) else { break };
        let Some(s) = Stone::of_block(&state) else { continue };
        // Sand, clay and mud are no rock: what lies under them counts too,
        // but they say what the land gives where they show.
        let soft = state.ends_with("sand") || state.starts_with("minecraft:clay") || state.starts_with("minecraft:mud");
        if soft {
            if d == 0 {
                loose = Some((s, 0.5));
            }
            continue;
        }
        return loose.or(Some((s, if d == 0 { 1.0 } else { 0.04 })));
    }
    loose
}

/// What the land round `centre` has, by itself.
pub fn survey(ground: &dyn Ground, centre: [i32; 2]) -> Palette {
    let near = |x: i32, z: i32| ((x - centre[0]) as f32).hypot((z - centre[1]) as f32);
    let rect = BlockRect::new(centre[0] - REACH, centre[1] - REACH, centre[0] + REACH + 1, centre[1] + REACH + 1);
    let mut stones = [0.0f32; Stone::ALL.len()];
    let (mut all, mut shown) = (0.0f32, 0.0f32);
    let first = |v: i32| v.div_euclid(STEP) * STEP + if v.rem_euclid(STEP) == 0 { 0 } else { STEP };
    for z in (first(rect.z0)..rect.z1).step_by(STEP as usize) {
        for x in (first(rect.x0)..rect.x1).step_by(STEP as usize) {
            let d = near(x, z);
            if d > REACH as f32 {
                continue;
            }
            let w = weight(d);
            all += w;
            if let Some((s, k)) = stone_at(ground, x, z) {
                stones[Stone::ALL.iter().position(|o| *o == s).expect("listed")] += w * k;
                if k >= 0.5 {
                    shown += w;
                }
            }
        }
    }
    let mut woods = [0.0f32; WOODS.len()];
    for g in ground.woods(rect, STEP) {
        let d = near(g.at[0], g.at[1]);
        if d <= REACH as f32 && let Some(k) = WOODS.iter().position(|w| *w == g.wood) {
            woods[k] += weight(d) * g.cover;
        }
    }
    // (The first of the largest: no draw between two as large.)
    let most = |v: &[f32]| v.iter().enumerate().fold((0, 0.0f32), |a, (k, w)| if *w > a.1 { (k, *w) } else { a });
    let all = all.max(1e-6);
    let (stone, rock) = most(&stones);
    let (wood, trees) = most(&woods);
    let (shown, wooded) = (shown / all, woods.iter().sum::<f32>() / all);
    // (A green land no tree was painted on yet keeps its pack's roofs.)
    let treeless = wooded < 0.01 && shown > 0.3;
    // Boards where wood is at hand, stone where it shows and wood is not.
    let timber = 0.9 * smooth(0.06, 0.4, wooded) * (1.0 - 0.5 * smooth(0.2, 0.6, shown));
    let masonry = 0.9 * smooth(0.08, 0.4, shown) * (1.0 - smooth(0.03, 0.3, wooded));
    Palette {
        stone: (rock / all > 0.002).then_some(Stone::ALL[stone]),
        wood: (trees / all > 0.004).then(|| WOODS[wood].to_owned()),
        timber: (timber * 100.0).round() / 100.0,
        masonry: (masonry * 100.0).round() / 100.0,
        treeless,
        fashion: None,
    }
}

/// What a village of `houses` houses round `centre` is built of: what its
/// land has, and the fashion of the larger village whose pull is strongest.
pub fn palette(ground: &dyn Ground, centre: [i32; 2], houses: Option<u32>, ask: &Ask) -> Palette {
    Palette { fashion: realm::fashion(ground, centre, houses.unwrap_or(30), &ask.neighbours), ..survey(ground, centre) }
}

/// Pack `theme` made over for a place with `palette`: its roads, its squares,
/// its fences and its trees; its buildings are as they are laid.
pub fn localised(theme: &Theme, palette: Palette) -> Theme {
    let mut t = theme.clone();
    let common = palette.common();
    let road = |r: &mut RoadStyle| {
        r.blocks = palette.road(&r.blocks);
        r.edges = palette.road(&r.edges);
    };
    road(&mut t.main);
    road(&mut t.side);
    if let Some(p) = &mut t.paving {
        road(&mut p.style);
    }
    t.walls.block = common.swap(&t.walls.block).into_owned();
    if let Some(land) = &mut t.land {
        for (b, _) in land.fences.iter_mut().chain(&mut land.stones) {
            *b = common.swap(b).into_owned();
        }
        // The trees left standing between its houses are the land's own; its
        // orchards and its avenue stay its pack's.
        let tree = palette.wood.as_deref().and_then(|w| match w {
            "oak" => Some("oak"),
            "spruce" => Some("spruce"),
            "birch" => Some("birch"),
            "acacia" => Some("acacia"),
            "cherry" => Some("cherry"),
            _ => None,
        });
        if let Some(tree) = tree {
            land.trees = vec![tree.to_owned()];
        }
        if palette.stone.is_some_and(|s| matches!(s, Stone::Sandstone | Stone::RedSandstone)) {
            land.earth = vec![("minecraft:packed_mud".into(), 3), ("minecraft:coarse_dirt".into(), 2)];
            land.tracks = land.earth.clone();
            // No meadow, no hedge and no lawn in the sand: yards, kitchen
            // gardens, watered fields and palms. (Its pack's own trees
            // where it grows none of the usual.)
            let keep = |w: &mut Vec<(String, u32)>, out: &[&str]| {
                if w.iter().any(|(k, n)| *n > 0 && !out.contains(&k.as_str())) {
                    w.retain(|(k, _)| !out.contains(&k.as_str()));
                }
            };
            keep(&mut land.gardens, &["flowers", "orchard", "pond"]);
            keep(&mut land.fields, &["hay", "fallow"]);
            keep(&mut land.last, &["hay", "fallow"]);
            land.fences.retain(|(b, _)| !b.ends_with("_leaves"));
            land.tall_flowers.clear();
            // (A palm here and there by its houses, no copse and no avenue.)
            land.sparse = true;
            land.avenue.clear();
            if palette.wood.is_none() {
                land.trees = vec!["palm".to_owned()];
                land.fruit = land.trees.clone();
            }
        }
    }
    t.local = Some(palette);
    t
}

#[cfg(test)]
mod tests {
    use super::super::plan::Plan;
    use super::super::{Params, Request, build, layout, medieval, pack};
    use super::*;
    use crate::ground::Growth;
    use massif_core::local_materials::Infill;
    use massif_core::settlements::{Mark, Shape};

    /// Flat land at 64 of `soil` over `rock`, with outcrops of the rock, a
    /// column in `bare`, and a wood of `trees` over the ground's share given.
    struct Land {
        soil: &'static str,
        rock: &'static str,
        bare: i32,
        trees: Option<(&'static str, f32)>,
    }

    impl Ground for Land {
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
        fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
            let out = self.bare > 0 && (x.div_euclid(8) + z.div_euclid(8) * 3).rem_euclid(self.bare) == 0;
            match 63 - y {
                ..0 => WorldBlock::Air,
                0..4 if !out => WorldBlock::Solid(self.soil.into()),
                _ => WorldBlock::Solid(self.rock.into()),
            }
        }
        fn woods(&self, r: BlockRect, step: i32) -> Vec<Growth> {
            let Some((wood, cover)) = self.trees else { return Vec::new() };
            (r.z0..r.z1).step_by(step as usize).flat_map(|z| (r.x0..r.x1).step_by(step as usize).map(move |x| Growth { at: [x, z], wood, cover })).collect()
        }
    }

    const SAND: Land = Land { soil: "minecraft:sand", rock: "minecraft:sandstone", bare: 0, trees: None };
    const BIRCHES: Land = Land { soil: "minecraft:grass_block[snowy=false]", rock: "minecraft:stone", bare: 0, trees: Some(("birch", 0.7)) };
    const CHALK: Land = Land { soil: "minecraft:grass_block[snowy=false]", rock: "minecraft:calcite", bare: 3, trees: None };
    const MEADOW: Land = Land { soil: "minecraft:grass_block[snowy=false]", rock: "minecraft:stone", bare: 0, trees: None };

    #[test]
    fn a_village_finds_what_its_land_has() {
        let sand = survey(&SAND, [0, 0]);
        assert_eq!((sand.stone, sand.wood.as_deref(), sand.treeless), (Some(Stone::Sandstone), None, true));
        assert!(sand.masonry > 0.7 && sand.timber == 0.0, "{sand:?}");
        let birches = survey(&BIRCHES, [0, 0]);
        assert_eq!((birches.stone, birches.wood.as_deref()), (Some(Stone::Stone), Some("birch")));
        assert!(birches.timber > 0.7 && birches.masonry == 0.0 && !birches.treeless, "{birches:?}");
        let chalk = survey(&CHALK, [0, 0]);
        assert_eq!(chalk.stone, Some(Stone::Limestone));
        assert!(chalk.masonry > 0.5, "{chalk:?}");
        // A meadow no tree is painted on keeps its pack's look.
        let meadow = survey(&MEADOW, [0, 0]);
        assert!(!meadow.treeless && meadow.timber == 0.0 && meadow.masonry == 0.0, "{meadow:?}");
    }

    /// The sand 150 blocks off weighs less than the granite underfoot.
    #[test]
    fn what_is_near_weighs_more() {
        struct Two;
        impl Ground for Two {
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
            fn block(&self, x: i32, y: i32, z: i32) -> WorldBlock {
                match y {
                    64.. => WorldBlock::Air,
                    _ if x * x + z * z < 90 * 90 => WorldBlock::Solid("minecraft:granite".into()),
                    _ => WorldBlock::Solid("minecraft:sandstone".into()),
                }
            }
        }
        assert_eq!(survey(&Two, [0, 0]).stone, Some(Stone::Granite));
        assert_eq!(survey(&Two, [220, 0]).stone, Some(Stone::Sandstone));
    }

    fn blocks(b: &crate::vanilla::Built) -> std::collections::BTreeMap<String, usize> {
        let mut out = std::collections::BTreeMap::new();
        for s in &b.structure.sections {
            for &(_, k) in &s.blocks {
                *out.entry(b.structure.palette[k as usize].split('[').next().unwrap_or_default().trim_start_matches("minecraft:").to_owned()).or_default() += 1;
            }
        }
        out
    }

    #[test]
    fn a_village_is_built_of_what_it_finds_and_the_same_each_time() {
        let dir = std::env::temp_dir().join(format!("massif-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = medieval::write_medieval_pack(&dir).unwrap();
        let theme = pack::read_pack(&root).unwrap().remove(0);
        let marks = [Mark { step: "square".into(), shape: Shape::Point([0, 0]) }, Mark { step: "main_road".into(), shape: Shape::Line(vec![[-96, -20], [-6, 6], [90, -30]]) }];
        let plan: Plan = layout::plan(theme.layout.as_ref().unwrap(), &marks);
        let rect = BlockRect::new(-120, -100, 120, 100);
        let made = |ground: &Land, materials: Option<Ask>| {
            let params = Params { plan: Some(Box::new(plan.clone())), houses: Some(16), houses_by_hand: true, materials, ..Params::default() };
            build(None, ground, &Request { theme: &theme, rect, inside: &|_, _| true, seed: 5, params, id: 1 }).unwrap()
        };
        let sand = made(&SAND, Some(Ask::default()));
        let has = blocks(&sand);
        let count = |of: &std::collections::BTreeMap<String, usize>, keys: &[&str]| of.iter().filter(|(k, _)| keys.iter().any(|w| k.contains(w))).map(|(_, n)| *n).sum::<usize>();
        assert!(count(&has, &["sandstone"]) > 1000, "{has:?}");
        // (But for a few in what its pack built by hand.)
        assert!(count(&has, &["cobblestone", "stone_brick", "andesite", "gravel", "calcite"]) < 60, "{has:?}");
        assert!(sand.palette.as_ref().is_some_and(|p| p.stone == Some(Stone::Sandstone)));
        assert!(sand.structure == made(&SAND, Some(Ask::default())).structure, "the same land, another village");
        let wood = blocks(&made(&BIRCHES, Some(Ask::default())));
        assert!(count(&wood, &["birch"]) > 1000 && count(&wood, &["stripped_birch_wood"]) > 200, "{wood:?}");
        // Without it: its pack's blocks, whatever the ground.
        let pack_s = made(&SAND, None);
        assert!(pack_s.palette.is_none() && count(&blocks(&pack_s), &["cobblestone"]) > 200);
        // The same houses at the same places, of other blocks.
        assert_eq!(sand.structure.pieces, pack_s.structure.pieces);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_village_near_a_town_takes_its_fashion_and_keeps_its_stone() {
        let town = Neighbour { id: 4, at: [220, 0], houses: 50, palette: Palette { stone: Some(Stone::Granite), wood: Some("spruce".into()), timber: 0.9, ..Palette::default() } };
        let p = palette(&CHALK, [0, 0], Some(12), &Ask { neighbours: vec![town] });
        let f = p.fashion.clone().expect("a fashion");
        assert!(f.from == 4 && f.share > 0.2, "{f:?}");
        let houses: Vec<_> = (0..60).map(|k| p.building(3, [k * 17, k * 5])).collect();
        assert!(houses.iter().all(|m| m.stone == Some(Stone::Limestone)));
        let like = houses.iter().filter(|m| m.wood.as_deref() == Some("spruce")).count();
        assert!((5..55).contains(&like) && houses.iter().any(|m| m.infill == Infill::Timber), "{like}");
    }
}
