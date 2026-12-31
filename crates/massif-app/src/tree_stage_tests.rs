//! The stage: every species framed whole, whatever its size and the shape of
//! the view; the eyes over the ground, out of the tree and with the tree in
//! view whatever the hand does; the same place from tab to tab.

use super::*;
use egui::vec2;
use massif_core::treegen::{TreePreset, TreeScale};

fn order(params: TreeParams, shown: Shown) -> Order {
    Order { what: What::Tree(params), shown, catalogue: None, conquest: false, seeds: 0 }
}

/// The points of a tree, all of them, and its shape framed by its hull.
fn shape_of(p: &TreeParams, blocks: bool) -> (Vec<Vec3>, Shape) {
    let mut all = Vec::new();
    let fill: Box<dyn Fn(&mut Grid)>;
    let hull = if blocks {
        let def = massif_core::treegen::grow(&TreeParams { block_set: None, ..p.clone() }, "t");
        filled(&def, |_, c| all.extend((0..8).map(|k| c + Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32))));
        let hull = Hull::of_blocks(&def, false);
        fill = Box::new(move |g| fill_blocks(g, &def));
        hull
    } else {
        let pl = massif_core::treegen::plant(p);
        let foot = pl.limbs[0][0].at;
        all.extend(pl.limbs.iter().flatten().map(|j| j.at).map(|p| Vec3::new(p[0] - foot[0], p[2].max(0.0), p[1] - foot[1])));
        // The leaves as far as they are drawn, not only where they hold on:
        // a willow's hang well past it.
        for c in &pl.cards {
            let turned = |v: [f32; 3]| Vec3::new(v[0], v[2], v[1]);
            let (a, along) = (turned(c.at) - Vec3::new(foot[0], 0.0, foot[1]), turned(c.along));
            let across = along.cross(turned(c.face));
            for r in crate::tree_atlas::spray_reach(pl.spray(), c.variant) {
                all.extend([(r[2], r[0]), (r[3], r[0]), (r[2], r[1]), (r[3], r[1])].map(|(u, v)| a + (across * u + along * v) * c.size).map(|p| p.with_y(p.y.max(0.0))));
            }
        }
        let hull = Hull::of_plant(&pl);
        fill = Box::new(move |g| fill_plant(g, &pl));
        hull
    };
    let at = stands(&hull);
    all.extend([at, at + Vec3::Y * PERSON]);
    let shape = Shape::new(&hull, &hull, Some(at), |g| fill(g), !blocks);
    (all, shape)
}

/// Where `p` shows, from -1 to 1 across the view and up it.
fn shown_at(c: &Camera, p: Vec3, aspect: f32) -> [f32; 2] {
    let [right, up, back] = axes(c.yaw, c.pitch);
    let v = p - eye_of(c);
    let d = -v.dot(back) * (FOV * 0.5).tan();
    assert!(d > 0.0, "{p} behind the eyes");
    [v.dot(right) / d / aspect, v.dot(up) / d]
}

/// Whatever the rock, the person is in the view beside it: none of it before
/// them nor behind them, no nearer the eyes than its front, and close by.
#[test]
fn the_person_beside_a_rock_is_always_seen() {
    use massif_core::rock::boulder::Kind;
    let ice = |width: f32, height: f32, spikes: u16, seed: u64| RockRecipe { height, spikes, fallen: 0.8, seed, ..RockRecipe::new(Kind::Ice, Material::Ice, width, seed) };
    let mut all = vec![ice(76.0, 74.0, 11, 3), ice(10.0, 16.0, 1, 20), ice(96.0, 96.0, 16, 2)];
    all.extend((0..6).map(|k| ice(72.0, 62.0, 11, 6 + k)));
    all.extend((0..12).map(|k| RockRecipe { fallen: 0.6, ..RockRecipe::new(Kind::Boulder, Material::Granite, 4.0 + 4.0 * (k % 6) as f32, 14 + k) }));
    for r in all {
        let def = r.make("t");
        let hull = Hull::of_blocks(&def, false);
        let mut shape = Shape::new(&hull, &hull, None, |g| fill_blocks(g, &def), false);
        let at = shape.beside();
        let [right, _, front] = axes(YAW, 0.0);
        let far = |way: Vec3| hull.points().map(|p| p.dot(way)).fold(f32::MIN, f32::max);
        assert!(at.dot(front) < far(front) && at.dot(front) > -far(-front), "{at} not at the depth of {r:?}");
        shape.frame(at);
        for aspect in [1.0, 1.6, 2.2, 3.3] {
            let c = shape.fit(YAW, PITCH, aspect);
            for y in [0.0, PERSON] {
                let [x, v] = shown_at(&c, at + Vec3::Y * y, aspect);
                assert!(x.abs() < 0.95 && v.abs() < 0.95, "{x} {v} at {aspect}: {r:?}");
            }
            let sight = |p: Vec3| {
                let way = (eye_of(&c) - p).normalize();
                shape.grid.cast(p, way, 1e4).is_some() || shape.grid.cast(p, -way, 1e4).is_some()
            };
            for y in [0.2, 1.0, PERSON] {
                for d in [-0.45, 0.0, 0.45] {
                    assert!(!sight(at + right * d + Vec3::Y * y), "on the rock at {aspect}: {r:?}");
                }
            }
            // (Some of it is a few steps away on the screen, at their height or
            // just over it.)
            let inward = if at.dot(right) > 0.0 { -right } else { right };
            assert!((1..40).any(|k| sight(at + inward * (k as f32 * 0.25) + Vec3::Y * 0.4)) || r.kind == Kind::Ice, "far from it at {aspect}: {r:?}");
        }
    }
}

#[test]
fn every_species_is_framed_whole_with_a_margin() {
    let mut seen = 0;
    for s in massif_core::species::all(&[]) {
        let massif_core::species::Recipe::Grown(p) = s.recipe else { continue };
        let sizes = [massif_core::species::rescale(&p, TreeScale::Game), massif_core::species::rescale(&p, TreeScale::Grand), TreeParams { height: 5.0, ..p.clone() }];
        for (k, p) in sizes.iter().enumerate() {
            for blocks in [false, true] {
                let (all, shape) = shape_of(p, blocks);
                for aspect in [0.6, 1.0, 1.9] {
                    for (yaw, pitch) in [(YAW, PITCH), (2.4, -0.3), (0.9, 1.1)] {
                        let c = shape.fit(yaw, pitch, aspect);
                        assert!(eye_of(&c).y > LOW, "{} {k}: under the ground", s.id);
                        let most = all.iter().map(|&p| shown_at(&c, p, aspect)).fold([0.0f32; 2], |m, v| [m[0].max(v[0].abs()), m[1].max(v[1].abs())]);
                        assert!(most[0] < 0.91 && most[1] < 0.91, "{} {k} {blocks} {aspect} {pitch}: {most:?}", s.id);
                        // No smaller than it must be, but for the smallest.
                        let near = (eye_of(&c) - shape.middle()).length() < NEAR + 2.0;
                        assert!(near || most[0] > 0.7 || most[1] > 0.7, "{} {k} {blocks} {aspect} {pitch}: small, {most:?}", s.id);
                        seen += 1;
                    }
                }
            }
        }
    }
    assert!(seen > 300, "{seen} views");
}

fn hand(size: Vec2) -> Hand {
    Hand { rect: Rect::from_min_size(Pos2::ZERO, size), fov: FOV, dt: 1.0 / 60.0, still: false, ghost: false, pointer: None, pressed: false, turn: None, slide: None, zoom: 0.0, to_middle: false, forward: 0.0, keys: [0.0; 3], speed: 10.0, map: [-32.0, -32.0, 32.0, 32.0] }
}

#[test]
fn whatever_the_hand_does_the_tree_is_seen_from_over_the_ground() {
    let size = vec2(900.0, 620.0);
    let aspect = size.x / size.y;
    for (preset, scale) in [(TreePreset::Oak, TreeScale::Game), (TreePreset::GiantSequoia, TreeScale::Grand), (TreePreset::Willow, TreeScale::Grand)] {
        for blocks in [false, true] {
            let shape = std::sync::Arc::new(shape_of(&preset.params_at(scale), blocks).1);
            let far = shape.far(aspect);
            let mut seat = Seat::default();
            seat.follow(&shape, 1, size);
            for k in 0..3000u32 {
                let r = |n: u32| hash(k / 23 * 7 + n, 5);
                let p = pos2(r(1) * size.x, r(2) * size.y);
                let d = vec2(r(3) * 60.0 - 30.0, r(4) * 60.0 - 30.0);
                let h = Hand { pointer: Some(p + d * (k % 23) as f32), ..hand(size) };
                let h = match (r(5) * 6.0) as u32 {
                    0 | 1 => Hand { turn: Some(d), pressed: k % 23 == 0, ..h },
                    2 => Hand { slide: Some(d), pressed: k % 23 == 0, ..h },
                    3 => Hand { zoom: 0.25, ..h },
                    4 => Hand { zoom: -0.25, ..h },
                    _ => Hand { keys: [r(6), r(7), r(8)].map(|v| v as f64 * 2.0 - 1.0), ..h },
                };
                seat.step(&h, false);
                let c = seat.camera().unwrap();
                let eye = eye_of(&c);
                assert!(eye.is_finite() && eye.y > LOW - 0.03, "{preset:?} {k}: eyes at {eye}");
                assert!(c.pitch.abs() < 1.56, "{preset:?} {k}: upside down");
                assert!(shape.seen(&c, aspect, far * 1.01), "{preset:?} {blocks} {k}: the tree is lost from {eye}, {} {}", c.yaw, c.pitch);
                assert!(!shape.met(eye), "{preset:?} {k}: in the tree at {eye}");
            }
            // And all of it again.
            seat.step(&hand(size), true);
            for _ in 0..200 {
                seat.step(&hand(size), false);
            }
            let (c, fit) = (seat.camera().unwrap(), shape.fit(YAW, PITCH, aspect));
            assert!((eye_of(&c) - eye_of(&fit)).length() < 0.05 && (c.pitch - fit.pitch).abs() < 0.01, "back to all of it: {c:?} {fit:?}");
            assert!(!seat.moved());
        }
    }
}

/// The box a rock stands in: a line a block round a small one, fewer round a
/// large one, never so many that they are a haze; on the blocks' own edges,
/// with room on every side.
#[test]
fn a_rocks_grid_goes_by_its_size() {
    use massif_core::rock::boulder::Kind;
    for (width, step) in [(12.0, 1.0), (60.0, 4.0), (256.0, 16.0)] {
        let def = RockRecipe::new(Kind::Boulder, Material::Granite, width, 3).make("t");
        let hull = Hull::of_blocks(&def, false);
        let shape = Shape::new(&hull, &hull, None, |g| fill_blocks(g, &def), false);
        let st = shape.studio(&crate::theme::Palette::dark());
        assert_eq!(st.step, step, "{width}");
        for (way, k) in [(0, 0), (1, 2)] {
            let lines = st.lines(way);
            assert!((4..=40).contains(&lines.len()), "{width}: {} lines", lines.len());
            assert!(lines.iter().all(|l| ((l + 0.5) / step).fract() == 0.0), "{width}: {lines:?}");
            assert_eq!(lines.last(), Some(&st.walls[2 * way + 1]));
            assert!(shape.hull.iter().all(|p| p[k] - lines[0] >= 0.99 && lines[lines.len() - 1] - p[k] >= 0.99), "{width}: room round it");
        }
    }
}

/// Turned under a rock, the view stops at the ground with the rock's foot
/// still in it, and there it still goes round. From near, it goes up to the
/// rock's top, and has its foot again further off.
#[test]
fn from_the_ground_a_rock_does_not_leave_the_view() {
    use massif_core::rock::boulder::Kind;
    let size = vec2(1116.0, 532.0);
    let aspect = size.x / size.y;
    for (kind, material, width, height) in [(Kind::Ice, Material::Ice, 76.0, 74.0), (Kind::Needle, Material::Granite, 32.0, 32.0), (Kind::Boulder, Material::Granite, 15.0, 8.0)] {
        let def = RockRecipe { height, ..RockRecipe::new(kind, material, width, 3) }.make("t");
        let hull = Hull::of_blocks(&def, false);
        let shape = std::sync::Arc::new(Shape::new(&hull, &hull, None, |g| fill_blocks(g, &def), false));
        let mut seat = Seat::default();
        seat.follow(&shape, 1, size);
        let drag = |seat: &mut Seat, by: Vec2, steps: usize| {
            let mut p = pos2(558.0, 266.0);
            for k in 0..steps {
                p += by;
                seat.step(&Hand { pointer: Some(p), pressed: k == 0, still: true, turn: Some(by), ..hand(size) }, false);
                let [_, y] = shown_at(&seat.camera().unwrap(), shape.middle().with_y(0.0), aspect);
                assert!(y.abs() < 1.0, "{kind:?} {k}: its foot at {y}");
            }
            seat.step(&hand(size), false);
        };
        drag(&mut seat, vec2(0.0, -6.0), 150);
        let low = seat.camera().unwrap();
        assert!(eye_of(&low).y < LOW + 0.1 && low.pitch < -0.1, "{kind:?}: from low down, {low:?}");
        drag(&mut seat, vec2(5.0, -1.0), 40);
        assert!((seat.camera().unwrap().yaw - low.yaw).abs() > 0.8, "{kind:?}: it goes round, {low:?} {:?}", seat.camera());
        // In to where its height does not fit, looking up as far as it goes.
        let m = shape.middle();
        let c = camera_at(m.with_y(REST) + axes(YAW, 0.0)[2] * (shape.hi.y * 0.6), YAW, -1.5, shape.hi.y * 0.6);
        let [foot, top] = [0.0, shape.hi.y].map(|y| shown_at(&shape.tilted(c), m.with_y(y), aspect)[1]);
        assert!(foot < -1.0 && (0.5..1.0).contains(&top), "{kind:?}: from near, its foot at {foot}, its top at {top}");
        let c = camera_at(m.with_y(REST) + axes(YAW, 0.0)[2] * (shape.hi.y * 5.0), YAW, shape.tilted(c).pitch, shape.hi.y * 5.0);
        let foot = shown_at(&shape.tilted(c), m.with_y(0.0), aspect)[1];
        assert!((-1.0..-0.5).contains(&foot), "{kind:?}: from further, its foot at {foot}");
    }
}

#[test]
fn a_drag_turns_about_the_point_held_and_moves_with_it() {
    let size = vec2(900.0, 620.0);
    let shape = std::sync::Arc::new(shape_of(&TreePreset::Oak.params_at(TreeScale::Grand), true).1);
    let mut seat = Seat::default();
    seat.follow(&shape, 1, size);
    let c = seat.camera().unwrap();
    let p = pos2(450.0, 200.0);
    // The point of the crown under the pointer.
    let [right, up, back] = axes(c.yaw, c.pitch);
    let half = (FOV * 0.5).tan();
    let d = (-back + right * ((p.x - 450.0) / 310.0 * half) - up * ((p.y - 310.0) / 310.0 * half)).normalize();
    let held = eye_of(&c) + d * shape.grid.cast(eye_of(&c), d, 1e3).expect("the crown");
    let on_screen = |c: &Camera| {
        let v = shown_at(c, held, size.x / size.y);
        pos2((v[0] + 1.0) * 450.0, (1.0 - v[1]) * 310.0)
    };
    assert!((on_screen(&c) - p).length() < 1.0, "held under the pointer");
    let mut turning = Seat::default();
    turning.follow(&shape, 1, size);
    turning.step(&Hand { pointer: Some(p), pressed: true, turn: Some(Vec2::ZERO), ..hand(size) }, false);
    for k in 1..=10 {
        turning.step(&Hand { pointer: Some(p + vec2(8.0, 2.0) * k as f32), turn: Some(vec2(8.0, 2.0)), ..hand(size) }, false);
    }
    let t = turning.camera().unwrap();
    assert!((t.yaw - c.yaw).abs() > 0.3, "it turned");
    assert!((on_screen(&t) - p).length() < 2.0, "about the point held: {:?}", on_screen(&t));
    seat.step(&Hand { pointer: Some(p), pressed: true, slide: Some(Vec2::ZERO), ..hand(size) }, false);
    for k in 1..=10 {
        seat.step(&Hand { pointer: Some(p + vec2(5.0, 9.0) * k as f32), slide: Some(vec2(5.0, 9.0)), ..hand(size) }, false);
    }
    let m = seat.camera().unwrap();
    assert_eq!((m.yaw, m.pitch), (c.yaw, c.pitch));
    assert!((on_screen(&m) - (p + vec2(50.0, 90.0))).length() < 3.0, "the tree moves with the hand, up and down too: {:?}", on_screen(&m));
}

#[test]
fn the_view_is_the_same_from_tab_to_tab_and_follows_the_size() {
    let ctx = egui::Context::default();
    let size = vec2(800.0, 600.0);
    let p = TreePreset::Oak.params_at(TreeScale::Game);
    let tree = |p: &TreeParams, s| raise(&ctx, p, &order(p.clone(), s), true).shape;
    let (a, b) = (tree(&p, Shown::Procedural), tree(&p, Shown::Minecraft));
    let mut seat = Seat::default();
    seat.follow(&a, 1, size);
    let first = seat.camera().unwrap();
    seat.follow(&b, 2, size);
    assert_eq!(seat.camera().unwrap(), first, "untouched, the same view");
    seat.step(&Hand { pointer: Some(pos2(400.0, 300.0)), turn: Some(vec2(90.0, 20.0)), pressed: true, ..hand(size) }, false);
    seat.step(&Hand { pointer: Some(pos2(400.0, 300.0)), zoom: 0.2, ..hand(size) }, false);
    let mine = seat.camera().unwrap();
    assert!(seat.moved() && mine.yaw != first.yaw);
    seat.follow(&a, 3, size);
    let c = seat.camera().unwrap();
    assert!((c.yaw, c.pitch) == (mine.yaw, mine.pitch) && (eye_of(&c) - eye_of(&mine)).length() < 1e-2, "the user's view, kept: {c:?} {mine:?}");
    // A tree three times as tall: the same angle, further off.
    seat.follow(&tree(&TreeParams { height: p.height * 3.0, ..p.clone() }, Shown::Minecraft), 4, size);
    let far = seat.camera().unwrap();
    assert_eq!((far.yaw, far.pitch), (mine.yaw, mine.pitch));
    assert!(far.distance > mine.distance * 1.3, "{} after {}", far.distance, mine.distance);
}

#[test]
fn the_leaves_faces_and_the_sky_they_see() {
    // A log under a cube of leaves, three a side.
    let mut blocks = vec![2u16; 27];
    blocks.splice(0..0, [0, 0, 0, 0, 1, 0, 0, 0, 0]);
    let def = ObjectDef { anchor: [1, 0, 1], ..ObjectDef::new("t", [3, 4, 3], vec!["minecraft:air".into(), "minecraft:oak_log[axis=y]".into(), "minecraft:oak_leaves".into()], blocks) };
    let mut sky = Sky::of(&def);
    let (top, heart) = (sky.cell([1, 4, 1]), sky.cell([1, 2, 1]));
    assert!(top > 0.95 && heart < 0.7 && heart > 0.05, "{top} {heart}");
    let (m, image) = build(&def, None, true);
    let f = faces(&m, &image, &def);
    // The leaves' outside faces, those between them once, the log's sides.
    assert_eq!(f.indices.len() / 6, 9 * 6 - 1 + 54 + 4 + 1);
    assert!(f.vertices.iter().all(|v| v.uv.iter().all(|u| (-0.01..=1.01).contains(u)) && v.color.iter().all(|c| (0.0..=1.0).contains(c))));
}

/// The smooth tree wears the colours of the blocks it is laid in: a cherry's
/// leaves are pink, lighter than its bark; its kind's where the textures are
/// not read.
#[test]
fn the_smooth_tree_has_the_colours_of_its_blocks() {
    let block = |id: &str, color: [u8; 3]| massif_assets::Block {
        id: id.into(),
        name: id.into(),
        top: None,
        side: None,
        bottom: None,
        overlay: None,
        top_tint: massif_assets::Tint::None,
        side_tint: massif_assets::Tint::None,
        full_cube: true,
        translucent: false,
        tall: false,
        color,
        side_color: color,
        category: massif_assets::Category::Plants,
        cross: false,
        properties: Vec::new(),
    };
    let blocks = vec![block("minecraft:cherry_leaves", [229, 172, 194]), block("minecraft:cherry_log", [120, 90, 90]), block("minecraft:cherry_wood", [54, 33, 44])];
    let cat = massif_assets::Catalogue { version: "1.21.1".into(), source: std::path::PathBuf::new(), blocks, textures: Default::default(), mods: Vec::new(), skipped: Vec::new(), definitions: Default::default(), registered: Default::default(), biomes: Vec::new(), colors: Default::default(), connected: Default::default(), stonecutting: Vec::new(), state_properties: Default::default(), turns: Default::default() };
    let p = TreePreset::Cherry.params_at(TreeScale::Game);
    let (bark, leaves) = own_hues(Some(&cat), &p).expect("both are read");
    assert!(leaves[0] > leaves[1] && leaves[2] > leaves[1], "pink: {leaves:?}");
    assert!(bark.iter().zip(leaves).all(|(b, l)| *b < l) && bark[0] > 54, "darker than the leaves, lighter than its texture: {bark:?}");
    assert_eq!(own_hues(None, &p), None);
    assert_eq!(own_hues(Some(&cat), &TreePreset::Oak.params_at(TreeScale::Game)), None, "an oak's are not read");
}

/// How long a new tree takes, and what of it (MASSIF_PERF=1, release).
#[test]
fn a_new_tree_is_quick() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let ctx = egui::Context::default();
    for (name, p) in [("oak, game", TreePreset::Oak.params_at(TreeScale::Game)), ("oak, grand", TreePreset::Oak.params_at(TreeScale::Grand)), ("giant sequoia, grand", TreePreset::GiantSequoia.params_at(TreeScale::Grand))] {
        for shown in [Shown::Procedural, Shown::Minecraft] {
            let o = order(p.clone(), shown);
            let best = (0..5).map(|_| { let t = std::time::Instant::now(); raise(&ctx, &p, &o, true); t.elapsed() }).min().unwrap();
            eprintln!("{name}, {shown:?}: {best:?} without a graphics card");
        }
    }
}
