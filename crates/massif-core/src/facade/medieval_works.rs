//! What a medieval town builds together, by the rules of its houses' stone
//! and timber: its church, its hall, its watch tower, and on the market the
//! cross, the well and the stalls.

use super::desert::{beam, post, side, slab, thing};
use super::house::{LANTERN, Lived};
use super::{Dir, House, Look, Site, Storey, Top, Wall};

const TILES: &str = "dark_slate_roof_tiles";
const DRESSED: &str = "light_limestone_brick";
const QUOIN: &str = "large_limestone_block";
const TRACERY: &str = "light_limestone_gothic_window";
const HEAD: &str = "carved_limestone_gothic_arch";
const FLAGS: &str = "small_gray_flagstones";
const WOOD: &str = "spruce_wood_beam";

fn stairs(of: &str, facing: Dir, half: &str) -> String {
    format!("{of}_stairs[facing={},half={half},shape=straight]", facing.name())
}

/// The masonry of a wall at `p`, `up` courses over the ground: worn in
/// patches, dark and damp at its foot.
fn masonry(site: &Site, l: &Look, p: [i32; 3], up: i32) -> &'static str {
    if up < 3 && site.patch(p, 2.4, 11) + site.chance(p, 12) * 0.3 > 0.52 + 0.17 * up as f64 {
        l.foot
    } else if site.patch(p, 3.4, 1) > 0.6 + 0.02 * up as f64 {
        l.worn
    } else {
        l.stone
    }
}

/// An opening `wide` (1 to 3) and `high` to its springing under a pointed
/// head, from the left end `i`, through `deep` blocks: `fill` in it, or
/// nothing.
#[allow(clippy::too_many_arguments)]
fn pointed(site: &mut Site, w: &Wall, i: i32, y: i32, wide: i32, high: i32, deep: i32, fill: Option<&str>) {
    let (right, left) = (w.along().name(), w.along().back().name());
    for k in 0..wide {
        for d in 0..deep {
            for u in 0..high {
                site.put(w.at(i + k, y + u, -d), match fill { Some(f) if d == deep - 1 => f, _ => "" });
            }
            let (shape, facing) = match (wide, k) {
                (1, _) => ("one", right),
                (2, 0) => ("two", right),
                (2, _) => ("two", left),
                (_, 0) => ("three", right),
                (_, 1) => ("three_middle", right),
                _ => ("three", left),
            };
            site.put(w.at(i + k, y + high, -d), match fill { Some(f) if d == deep - 1 => f.to_owned(), _ => format!("{HEAD}[facing={facing},shape={shape}]") });
        }
    }
    // Its jambs and its sill are dressed; a moulding follows its head.
    for u in 0..=high {
        for a in [-1, wide] {
            site.put(w.at(i + a, y + u, 0), if (y + u) % 2 == 0 { QUOIN } else { DRESSED });
        }
    }
    if fill.is_some() {
        for a in -1..=wide {
            site.put(w.at(i + a, y - 1, 0), DRESSED);
            site.fill(w.at(i + a, y - 1, 1), format!("{DRESSED}_quarter_slab[facing={},layer=1,type=top]", w.out.name()));
        }
    }
}

/// A buttress against a wall: three blocks out at its foot, a weathered
/// step at each stage.
fn buttress(site: &mut Site, l: &Look, w: &Wall, i: i32, y: i32, high: i32, reach: i32) {
    for d in 1..=reach {
        let top = y + high - (d - 1) * (high / (reach + 1)) - 1;
        for u in y - 4..top {
            let p = w.at(i, u, d);
            let s = if u == top - 1 { DRESSED } else { masonry(site, l, p, u - y) };
            site.put(p, s);
        }
        site.put(w.at(i, top, d), stairs(DRESSED, w.out.back(), "bottom"));
    }
}

/// A course of moulded stone round the four walls of `r`.
fn string_course(site: &mut Site, r: [i32; 4], y: i32) {
    for out in Dir::ALL {
        let w = side(r, out);
        for i in 0..w.width {
            site.put(w.at(i, y, 0), DRESSED);
            site.fill(w.at(i, y, 1), format!("limestone_cornice_model[facing={}]", out.name()));
        }
        site.fill(w.at(w.width, y, 1), format!("limestone_cornice_model_quarter[facing={}]", out.name()));
    }
}

/// Four walls on `r` from `y` up, their corners of long and short stones.
fn stage(site: &mut Site, l: &Look, r: [i32; 4], g: i32, ys: std::ops::Range<i32>) {
    for out in Dir::ALL {
        let w = side(r, out);
        for (i, y) in (0..w.width).flat_map(|i| ys.clone().map(move |y| (i, y))) {
            let p = w.at(i, y, 0);
            let long = (y - g).rem_euclid(4) < 2;
            let s = if i == 0 || i == w.width - 1 || i == 1 && long || i == w.width - 2 && !long { QUOIN } else { masonry(site, l, p, y - g) };
            site.put(p, s);
        }
    }
}

/// A beam at the foot of its block, for what hangs under it.
fn under(beam: String) -> String {
    beam.replace("type=top", "type=bottom")
}

/// A steep roof on four sides of `r`, two courses up for each one in, up to
/// its point.
fn spire(site: &mut Site, tiles: &str, r: [i32; 4], y: i32, steep: i32) -> [i32; 3] {
    let mut r = r;
    let mut y = y;
    while r[2] - r[0] >= 2 && r[3] - r[1] >= 2 {
        for u in 0..steep {
            for out in Dir::ALL {
                let w = side(r, out);
                for i in 0..w.width {
                    let edge = u == steep - 1;
                    let s = if edge { if i == 0 || i == w.width - 1 { format!("{tiles}_slab[layer=2,type=bottom]") } else { stairs(tiles, out.back(), "bottom") } } else { tiles.to_owned() };
                    site.put(w.at(i, y + u, 0), s);
                }
            }
        }
        // (Boards inside, for the next courses to stand on.)
        for (x, z) in (r[0] + 1..r[2]).flat_map(|x| (r[1] + 1..r[3]).map(move |z| (x, z))) {
            for u in [steep - 2, steep - 1] {
                site.fill([x, y + u, z], "norway_spruce_wood_planks");
            }
        }
        y += steep;
        r = [r[0] + 1, r[1] + 1, r[2] - 1, r[3] - 1];
    }
    let p = [(r[0] + r[2]) / 2, y, (r[1] + r[3]) / 2];
    for u in -1..2 {
        site.put([p[0], y + u, p[2]], tiles);
    }
    site.put([p[0], y + 2, p[2]], post(DRESSED, 1).replace(",waterlogged=false", ""));
    site.put([p[0], y + 3, p[2]], "weather_vane[axis=y]");
    p
}

/// A gabled roof over `r`, its ridge along `ridge`, a tile past its walls
/// at the eaves; its two gables of the wall's stone, coped.
fn gabled(site: &mut Site, l: &Look, r: [i32; 4], y: i32, ridge: Dir, tiles: &str) -> i32 {
    let eaves = [ridge.right(), ridge.left()];
    let span = side(r, ridge).width;
    let rise = (span + 1) / 2;
    for out in [ridge, ridge.back()] {
        let w = side(r, out);
        for k in 0..rise {
            for i in k..span - k {
                let p = w.at(i, y + k, 0);
                site.put(p, masonry(site, l, p, 9));
            }
        }
    }
    for out in eaves {
        let w = side(r, out);
        for k in -1..rise {
            for i in 0..w.width {
                let p = w.at(i, y + k, -k);
                let top = 2 * k + 1 == span;
                let end = i == 0 || i == w.width - 1;
                let of = if end { DRESSED } else { tiles };
                site.put(p, if top { if end { DRESSED.to_owned() } else { format!("{tiles}_slab[layer=2,type=bottom]") } } else { stairs(of, out.back(), "bottom") });
                if k >= 0 && 2 * k + 3 <= span && !end {
                    for d in 1..=2 {
                        site.fill(w.at(i, y + k, -k - d), "norway_spruce_wood_planks");
                    }
                }
            }
        }
    }
    y + rise - 1
}

/// The church: a tower over its porch, a nave between buttresses under a
/// steep roof, windows of tracery, a chancel closed on five sides. Its lot is
/// 17 across and 35 deep.
pub(super) fn church(site: &mut Site, lot: [i32; 4], front: Dir, g: i32, l: &Look) {
    let f = side(lot, front);
    // Rectangles of the lot from what is before and behind its front.
    let of = |i0: i32, i1: i32, d0: i32, d1: i32| {
        let (a, b) = (f.at(i0, 0, d0), f.at(i1, 0, d1));
        [a[0].min(b[0]), a[2].min(b[2]), a[0].max(b[0]), a[2].max(b[2])]
    };
    let (tower, nave) = (of(4, 12, -10, -2), of(2, 14, -28, -10));
    let back = front.back();
    let floor = |site: &mut Site, r: [i32; 4]| {
        for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
            for y in g - 4..g {
                site.put([x, y, z], if y == g - 1 { FLAGS } else { l.foot });
            }
        }
    };
    floor(site, nave);
    floor(site, tower);
    let e = g + 9;
    stage(site, l, nave, g, g - 4..e);
    // Its chancel: narrower with each step past the nave.
    let half = |n: i32| if n < 3 { 5 } else { 5 - 2 * (n - 2) };
    let within = |i: i32, n: i32| (0..5).contains(&n) && (i - 8).abs() <= half(n);
    for (i, n) in (3..14).flat_map(|i| (0..5).map(move |n| (i, n))).filter(|&(i, n)| within(i, n)) {
        let rim = !within(i - 1, n) || !within(i + 1, n) || !within(i, n + 1) || !within(i - 1, n + 1) || !within(i + 1, n + 1);
        for y in g - 4..e - 1 {
            let p = f.at(i, y, -29 - n);
            if y == g - 1 && !rim {
                site.put(p, FLAGS);
            } else if y < g || rim {
                site.put(p, masonry(site, l, p, y - g));
            }
        }
        // A roof that falls to every side of it.
        let far = (1..6).find(|&k| (-k..=k).any(|a| !within(i + a, n + k) || (a.abs() == k && !within(i + a, n)))).unwrap_or(6) - 1;
        let to = if far >= 5 - n { front } else if i < 8 { f.along() } else { f.along().back() };
        site.put(f.at(i, e - 1 + far, -29 - n), if i == 8 && far > 3 { format!("{TILES}_slab[layer=2,type=bottom]") } else { stairs(TILES, to, "bottom") });
        for u in 0..far {
            site.fill(f.at(i, e - 1 + u, -29 - n), "norway_spruce_wood_planks");
        }
    }
    // The way from the nave into it.
    let choir = side(nave, back);
    gabled(site, l, nave, e, front, TILES);
    pointed(site, &choir, 5, g, 3, 5, 1, None);
    for a in [4, 8] {
        pointed(site, &choir, a, g, 1, 4, 1, None);
    }
    // The windows between its buttresses.
    for out in [front.right(), front.left()] {
        let w = side(nave, out);
        for k in 0..=4 {
            buttress(site, l, &w, 1 + 4 * k, g, 8, 2);
            if k < 4 {
                pointed(site, &w, 2 + 4 * k, g + 2, 3, 3, 1, None);
                for u in 0..4 {
                    for a in 0..3 {
                        let head = u == 3;
                        site.put(w.at(2 + 4 * k + a, g + 2 + u, if head { -1 } else { 0 }), if a == 1 || !head { TRACERY } else { "limestone_tracery" });
                    }
                }
            }
        }
        for i in 0..w.width {
            site.fill(w.at(i, e - 1, 1), format!("limestone_cornice_model[facing={}]", out.name()));
        }
    }
    let apse = Wall { left: { let p = f.at(8, 0, -33); [p[0], p[2]] }, out: back, width: 1 };
    pointed(site, &apse, 0, g + 2, 1, 3, 1, Some("stained_glass_gothic_window"));
    // The tower.
    let (a, b, top) = (g + 9, g + 17, g + 26);
    stage(site, l, tower, g, g - 4..top);
    for y in [a, b, top] {
        string_course(site, tower, y);
    }
    for (x, z) in (tower[0] + 1..tower[2]).flat_map(|x| (tower[1] + 1..tower[3]).map(move |z| (x, z))) {
        site.put([x, a, z], "norway_spruce_wood_planks");
        site.put([x, b, z], "norway_spruce_wood_planks");
    }
    for out in Dir::ALL {
        let w = side(tower, out);
        if out != back {
            for i in [0, w.width - 1] {
                buttress(site, l, &w, i, g, 15, 2);
            }
        }
        // Its bells are heard through two lancets on each side.
        for i in [2, 5] {
            pointed(site, &w, i, b + 2, 2, 4, 1, None);
            for (k, u) in (0..2).flat_map(|k| [0, 2].map(move |u| (k, u))) {
                site.put(w.at(i + k, b + 2 + u, 0), stairs("norway_spruce_wood_plank", out.back(), "top"));
            }
            site.put(w.at(i, b + 1, 0), DRESSED);
        }
        if out.axis() != front.axis() {
            pointed(site, &w, 4, a + 2, 1, 3, 1, Some(TRACERY));
        }
        // A parapet pierced between its merlons.
        for i in 0..w.width {
            site.put(w.at(i, top + 1, 0), if i % 2 == 0 { DRESSED.to_owned() } else { format!("{DRESSED}_balustrade[axis=y]") });
        }
        for u in 1..4 {
            site.put(w.at(0, top + u, 0), QUOIN);
        }
        site.put(w.at(0, top + 4, 0), format!("{DRESSED}_capital[facing=flat,type=bottom]"));
        site.put(w.at(0, top + 5, 0), format!("{DRESSED}_pillar[layer=1]"));
    }
    let c = [(tower[0] + tower[2]) / 2, (tower[1] + tower[3]) / 2];
    site.put([c[0], b + 5, c[1]], "golden_bell");
    for x in tower[0]..=tower[2] {
        site.fill([x, b + 6, c[1]], under(beam(WOOD, Dir::East)));
    }
    for (x, z) in (tower[0] + 1..tower[2]).flat_map(|x| (tower[1] + 1..tower[3]).map(move |z| (x, z))) {
        site.put([x, top, z], l.foot);
    }
    spire(site, TILES, [tower[0] + 1, tower[1] + 1, tower[2] - 1, tower[3] - 1], top + 1, 3);
    // The portal: three arches one in another, a gable over them, a round
    // window over that.
    let w = side(tower, front);
    let m = w.width / 2;
    for d in (0..=2).rev() {
        let (wide, high) = (3, 4);
        for (k, u) in (-(wide / 2) - 1..=wide / 2 + 1).flat_map(|k| (0..=high + 1).map(move |u| (k, u))) {
            if d > 0 {
                site.put(w.at(m + k, g + u, d), if u % 2 == 0 { QUOIN } else { DRESSED });
            }
        }
        let front_of = w.moved(0);
        let shifted = Wall { left: { let p = front_of.at(0, 0, d); [p[0], p[2]] }, ..front_of };
        pointed(site, &shifted, m - 1, g, 3, 3, 1, None);
        for k in -1..=1 {
            site.put(w.at(m + k, g - 1, d), l.dressed);
            for u in g - 4..g - 1 {
                site.fill(w.at(m + k, u, d), l.foot);
            }
        }
    }
    for k in 0..3 {
        for a in [-1, 1] {
            for d in 1..=2 {
                site.put(w.at(m + a * (3 - k) - if k == 3 { a } else { 0 }, g + 5 + k, d), stairs(DRESSED, if a < 0 { w.along() } else { w.along().back() }, "bottom"));
                for q in 0..3 - k {
                    site.put(w.at(m + a * q, g + 5 + k, d), if d == 2 { "carved_limestone" } else { l.stone });
                }
            }
        }
    }
    site.put(w.at(m, g + 8, 2), format!("{DRESSED}_capital[facing=flat,type=bottom]"));
    site.put(w.at(m, g + 8, 1), DRESSED);
    // The doors stand open on the nave.
    for (k, u) in [-1, 1].into_iter().flat_map(|k| (0..2).map(move |u| (k, u))) {
        site.put(w.at(m + k, g + u, -1), format!("minecraft:spruce_door[facing={},half={},hinge={},open=true,powered=false]", front.back().name(), if u == 0 { "lower" } else { "upper" }, if k < 0 { "left" } else { "right" }));
    }
    // (Seven across, its stone wheel round coloured glass.)
    for (da, du) in (-3..=3i32).flat_map(|a| (-3..=3i32).map(move |u| (a, u))) {
        let far = da * da + du * du;
        if far <= 13 {
            let s = match far {
                0 => "carved_limestone",
                1..=5 => "circular_glass_2",
                _ => DRESSED,
            };
            site.put(w.at(m + da, a + 4 + du, 0), s);
            if far <= 5 {
                site.put(w.at(m + da, a + 4 + du, -1), if (da + du) % 2 == 0 { "minecraft:light_blue_stained_glass" } else { "minecraft:red_stained_glass" });
            }
        }
    }
    // From the tower into the nave.
    let inner = side(tower, back);
    pointed(site, &inner, 3, g, 3, 5, 1, None);
    for (k, u) in (3..6).flat_map(|k| (0..5).map(move |u| (k, u))) {
        site.put(inner.at(k, g + u, 0), "");
    }
    // Inside: benches on both sides of the way to the altar, lamps over it.
    for d in 13..=25 {
        for i in [4, 5, 11, 12] {
            if d % 2 == 0 {
                site.put(f.at(i, g, -d), format!("small_bench[facing={},offset_toggle=false,shape=one]", back.name()));
            }
        }
        if d % 4 == 2 {
            // (Up to the roof.)
            for u in (6..24).take_while(|&u| !site.blocks.contains_key(&f.at(8, g + u, -d))).collect::<Vec<_>>() {
                site.put(f.at(8, g + u, -d), "minecraft:chain[axis=y]");
            }
            for i in [3, 8, 13] {
                site.put(f.at(i, g + 5, -d), LANTERN);
                if i != 8 {
                    let out = if i < 8 { f.along() } else { f.along().back() };
                    site.put(f.at(i, g + 6, -d), format!("wooden_fancy_corbel[facing={},toggle=1]", out.name()));
                }
            }
        }
    }
    for i in 7..=9 {
        site.put(f.at(i, g, -30), "carved_limestone");
        site.put(f.at(i, g + 1, -30), "white_canvas_cover");
    }
    for i in [7, 9] {
        site.put(f.at(i, g + 1, -30), "minecraft:lantern[hanging=false,waterlogged=false]");
    }
}

/// The town's hall: an open market of arches under a great room and its
/// balcony, a bell in a turret on its ridge. Its lot is 19 across and 13
/// deep.
pub(super) fn hall(site: &mut Site, lot: [i32; 4], front: Dir, g: i32, l: &Look, street: &dyn Fn(i32, i32) -> (i32, i32)) {
    let house = House {
        corner: [lot[0], lot[1]],
        size: [lot[2] - lot[0] + 1, lot[3] - lot[1] + 1],
        ground: g,
        storeys: vec![(Storey::Stone, 7), (Storey::Balcony, 7), (Storey::Timber, 6)],
        top: if front.axis() == "z" { Top::GablesEastWest } else { Top::GablesNorthSouth },
        look: *l,
        arcade: vec![front],
        dormers: 3,
        fronts: vec![front, front.right(), front.left()],
        lit: true,
        lived: Some(Lived { party: Vec::new(), porch: 5, door: true, shut: Vec::new() }),
    };
    house.build(site, &|p| street(p[0], p[2]).0.min(g));
    let deep = if front.axis() == "z" { lot[3] - lot[1] + 1 } else { lot[2] - lot[0] + 1 };
    let ridge = g + 20 + (deep + 3) / 2 - 1;
    let c = [(lot[0] + lot[2]) / 2, (lot[1] + lot[3]) / 2];
    let r = [c[0] - 2, c[1] - 2, c[0] + 2, c[1] + 2];
    for (x, z) in (r[0]..=r[2]).flat_map(|x| (r[1]..=r[3]).map(move |z| (x, z))) {
        let corner = (x == r[0] || x == r[2]) && (z == r[1] || z == r[3]);
        let rim = x == r[0] || x == r[2] || z == r[1] || z == r[3];
        for y in ridge - 3..ridge + 7 {
            let s = if corner { format!("{}[axis=y]", l.log) } else if !rim { if y < ridge + 2 { format!("{}s", l.planks) } else { String::new() } } else if y < ridge + 2 || y == ridge + 6 { format!("{}_box_frame_1", l.panel) } else { String::new() };
            site.put([x, y, z], s);
        }
        if rim && !corner {
            site.put([x, ridge + 2, z], format!("{DRESSED}_balustrade[axis=y]"));
        }
    }
    for x in r[0] + 1..r[2] {
        site.put([x, ridge + 6, c[1]], under(beam(WOOD, Dir::East)));
    }
    site.put([c[0], ridge + 5, c[1]], "golden_bell");
    spire(site, TILES, [r[0] - 1, r[1] - 1, r[2] + 1, r[3] + 1], ridge + 7, 2);
    // Its cloths, hung from the balcony.
    let w = side(lot, front);
    for (n, i) in [2, w.width - 3].into_iter().enumerate() {
        for u in 0..3 {
            site.put(w.at(i, g + 9 - u, 1), format!("{}_vertical_slab[facing={},layer=1,waterlogged=false]", ["red_canvas", "yellow_canvas"][n], front.name()));
        }
    }
}

/// The watch: a tower of rough stone, a gallery of timber on brackets at its
/// head. Its lot is 9 on each side.
pub(super) fn watch(site: &mut Site, lot: [i32; 4], front: Dir, g: i32, l: &Look) {
    let high = 17;
    let r = [lot[0] + 1, lot[1] + 1, lot[2] - 1, lot[3] - 1];
    stage(site, l, r, g, g - 4..g + high);
    for out in Dir::ALL {
        let w = side(r, out);
        // Its foot spreads.
        for i in 0..w.width {
            for u in -4..3 {
                let p = w.at(i, g + u, 1);
                let s = masonry(site, l, p, u);
                site.put(p, if u == 2 { stairs(DRESSED, out.back(), "bottom") } else { s.to_owned() });
            }
        }
        for u in -4..3 {
            site.put(w.at(-1, g + u, 1), if u == 2 { format!("{DRESSED}_slab[layers=4,type=bottom]") } else { QUOIN.into() });
        }
        for (k, u) in [(0, 6), (1, 11)] {
            if out != front || k > 0 {
                site.put(w.at(w.width / 2, g + u, 0), "");
                site.put(w.at(w.width / 2, g + u + 1, 0), "");
                site.put(w.at(w.width / 2, g + u, -1), "");
                site.put(w.at(w.width / 2, g + u + 2, 0), DRESSED);
                site.put(w.at(w.width / 2, g + u - 1, 0), DRESSED);
                for v in 0..2 {
                    site.put(w.at(w.width / 2, g + u + v, 0), super::house::pane(&w));
                }
            }
        }
    }
    for (x, z) in (r[0] + 1..r[2]).flat_map(|x| (r[1] + 1..r[3]).map(move |z| (x, z))) {
        for u in [-1, 5, 10, high] {
            site.put([x, g + u, z], if u < 0 { FLAGS } else { "norway_spruce_wood_planks" });
        }
    }
    string_course(site, r, g + 9);
    // The gallery: a house's timber storey, jettied on all four sides.
    let up = House { corner: [r[0], r[1]], size: [r[2] - r[0] + 1, r[3] - r[1] + 1], ground: g + high, storeys: vec![(Storey::Timber, 6)], top: Top::GablesNorthSouth, look: *l, arcade: Vec::new(), fronts: Dir::ALL.to_vec(), dormers: 0, lit: true, lived: Some(Lived::default()) };
    let mut head = Site { seed: site.seed, ..Site::default() };
    up.build(&mut head, &|_| g + high);
    for (p, s) in head.blocks.into_iter().filter(|(p, _)| p[1] < g + high + 6) {
        site.put(p, s);
    }
    for out in Dir::ALL {
        let w = side(r, out);
        for i in 0..w.width {
            if i % 2 == 0 {
                site.put(w.at(i, g + high - 1, 1), stairs(WOOD, out.back(), "top"));
            }
        }
    }
    let y = g + high + 6;
    spire(site, TILES, [lot[0] - 1, lot[1] - 1, lot[2] + 1, lot[3] + 1], y - 1, 2);
    // Its door, and its cloth.
    let w = side(r, front);
    let m = w.width / 2;
    for d in 0..=1 {
        let shifted = Wall { left: { let p = w.at(0, 0, d); [p[0], p[2]] }, ..w };
        pointed(site, &shifted, m, g, 1, 2, 1, None);
        site.put(w.at(m, g - 1, d), DRESSED);
    }
    for (u, half) in [(0, "lower"), (1, "upper")] {
        site.put(w.at(m, g + u, 0), format!("minecraft:spruce_door[facing={},half={half},hinge=left,open=false,powered=false]", front.back().name()));
    }
    for (u, k) in (0..5).flat_map(|u| (-1..=1).map(move |k| (u, k))) {
        site.put(w.at(m + k, g + 15 - u, 1), format!("{}_vertical_slab[facing={},layer=1,waterlogged=false]", if k == 0 { "yellow_canvas" } else { "red_canvas" }, front.name()));
    }
}

/// A stall: a frame of beams under a ridge of striped cloth, a counter with
/// its goods, more of them in sacks and barrels behind.
pub(super) fn stall(site: &mut Site, w: &Wall, y: i32, cloth: [&'static str; 2]) {
    let of = |i: i32| cloth[i.rem_euclid(2) as usize];
    let last = w.width - 1;
    for i in [0, last] {
        for d in [0, -2] {
            for u in 0..3 {
                site.put(w.at(i, y + u, d), post(WOOD, 1));
            }
        }
        site.put(w.at(i, y + 2, -1), beam(WOOD, w.out));
        site.put(w.at(i, y + 3, -1), post(WOOD, 1));
    }
    for i in -1..=w.width {
        for d in [0, -2] {
            if i > 0 && i < last {
                site.put(w.at(i, y + 2, d), beam(WOOD, w.along()));
            }
            site.put(w.at(i, y + 3, d), slab(of(i), 3, "bottom"));
        }
        site.put(w.at(i, y + 3, -1), slab(of(i), 5, "bottom"));
        for d in [1, -3] {
            site.put(w.at(i, y + 3, d), slab(of(i), 1, "bottom"));
        }
    }
    let goods = ["crate_of_apples", "woven_basket", "crate_of_cabbages", "clay_jug", "crate_of_beetroot", "small_old_wicker_basket_with_apples", "crate_of_grapes"];
    let heaps = ["full_sack_of_flour", "full_barrel_of_apples", "burlap_sack", "full_barrel_of_cabbage", "full_barrel_of_fish"];
    for i in 1..last {
        let c = site.chance(w.at(i, y, 0), 641);
        site.put(w.at(i, y, 0), if i % 2 == 1 { "norway_spruce_wood_planks".to_owned() } else { "minecraft:barrel[facing=up,open=false]".to_owned() });
        site.put(w.at(i, y + 1, 0), thing(goods[(c * 7.0) as usize % 7], w.out));
        if c > 0.35 {
            site.put(w.at(i, y, -2), thing(heaps[(c * 61.0) as usize % 5], w.out));
        }
    }
    site.put(w.at(w.width / 2, y + 2, -1), LANTERN);
}

/// The market's cross, on its steps.
pub(super) fn cross(site: &mut Site, [x, y, z]: [i32; 3]) {
    for (a, b) in (-3..=3i32).flat_map(|a| (-3..=3i32).map(move |b| (a, b))) {
        let far = a.abs().max(b.abs()) + i32::from(a.abs() == b.abs() && a != 0 && a.abs() > 1);
        site.put([x + a, y - 1, z + b], FLAGS);
        match far {
            0 | 1 => site.put([x + a, y, z + b], DRESSED),
            2 => site.put([x + a, y, z + b], format!("{DRESSED}_slab[layers=6,type=bottom]")),
            3 => site.put([x + a, y, z + b], format!("{DRESSED}_slab[layers=3,type=bottom]")),
            _ => (),
        }
        if far == 1 {
            site.put([x + a, y + 1, z + b], format!("{DRESSED}_slab[layers=4,type=bottom]"));
        }
    }
    site.put([x, y + 1, z], QUOIN);
    site.put([x, y + 2, z], "carved_limestone");
    for u in 3..6 {
        site.put([x, y + u, z], format!("{DRESSED}_pillar[layer=2]"));
    }
    site.put([x, y + 6, z], format!("{DRESSED}_capital[facing=flat,type=top]"));
    site.put([x, y + 7, z], "carved_limestone");
    for d in Dir::ALL {
        site.put([x + d.step()[0], y + 7, z + d.step()[1]], format!("{DRESSED}_eighth_slab[facing={},type=bottom]", d.name()));
    }
    site.put([x, y + 8, z], format!("{DRESSED}_pillar[layer=1]"));
    site.put([x, y + 9, z], format!("{DRESSED}_capital[facing=flat,type=bottom]"));
}

/// A well under a small roof.
pub(super) fn well(site: &mut Site, [x, y, z]: [i32; 3]) {
    for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
        let rim = (a, b) != (0, 0);
        site.put([x + a, y, z + b], if !rim { "" } else if a * b == 0 { DRESSED } else { QUOIN });
        site.put([x + a, y - 1, z + b], if rim { DRESSED } else { "minecraft:water[level=0]" });
        site.put([x + a, y - 2, z + b], DRESSED);
    }
    for a in [-1, 1] {
        for u in 1..4 {
            site.put([x + a, y + u, z], post(WOOD, 1));
        }
    }
    for a in -1..=1 {
        site.put([x + a, y + 4, z], under(beam(WOOD, Dir::East)));
        for u in 1..4 {
            if a == 0 {
                site.put([x, y + u, z], "hanging_rope[toggle=1,waterlogged=false]");
            }
        }
    }
    for a in -2..=2 {
        site.put([x + a, y + 5, z], format!("{TILES}_slab[layer=2,type=bottom]"));
        for (b, d) in [(-1, Dir::South), (1, Dir::North)] {
            site.put([x + a, y + 4, z + b], stairs(TILES, d, "bottom"));
        }
    }
}

/// All of them on a paved square, to be judged.
pub fn works(seed: u64) -> super::Scene {
    let mut site = Site { seed, ..Site::default() };
    let g = 8;
    let l = super::street::ochre();
    church(&mut site, [14, 20, 30, 54], Dir::North, g, &l);
    hall(&mut site, [40, 26, 58, 38], Dir::North, g, &super::street::chalk(), &|_, _| (g, 8));
    watch(&mut site, [66, 26, 74, 34], Dir::North, g, &super::street::russet());
    for (n, cloth) in [["red_canvas", "white_canvas"], ["yellow_canvas", "brown_canvas"], ["blue_canvas", "white_canvas"]].into_iter().enumerate() {
        stall(&mut site, &Wall { left: [44 + 9 * n as i32, 14], out: Dir::North, width: 5 }, g, cloth);
    }
    cross(&mut site, [36, g, 14]);
    well(&mut site, [70, g, 14]);
    for (x, z) in (0..88).flat_map(|x| (0..66).map(move |z| (x, z))) {
        for y in 0..g {
            site.fill([x, y, z], if y == g - 1 { "gray_limestone_cobbles" } else { "minecraft:dirt" });
        }
    }
    let v = |name: &str, a: [f64; 3], b: [f64; 3], fov: f32| (name.to_owned(), a, b, fov);
    super::Scene {
        blocks: site.blocks,
        views: vec![
            v("w-all", [2.0, 30.0, -14.0], [38.0, 14.0, 34.0], 60.0),
            v("w-church", [6.0, 16.0, 2.0], [23.0, 22.0, 34.0], 70.0),
            v("w-side", [2.0, 13.0, 26.0], [18.0, 12.0, 40.0], 62.0),
            v("w-apse", [2.0, 24.0, 70.0], [22.0, 16.0, 44.0], 62.0),
            v("w-hall", [42.0, 11.0, 8.0], [50.0, 17.0, 30.0], 72.0),
            v("w-watch", [62.0, 12.0, 10.0], [70.0, 21.0, 30.0], 72.0),
            v("w-stalls", [42.0, 10.2, 7.0], [54.0, 9.5, 15.0], 64.0),
            v("w-nave", [22.5, 10.0, 31.0], [22.5, 11.5, 50.0], 74.0),
        ],
    }
}
