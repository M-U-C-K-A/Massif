use super::boulder::*;
use crate::objects::ObjectDef;

fn kinds() -> Vec<RockRecipe> {
    Kind::ALL
        .iter()
        .map(|&k| {
            let of = match k {
                Kind::Ice => Material::Ice,
                Kind::Crystals => Material::Amethyst,
                Kind::Stack | Kind::Arch => Material::Sandstone,
                Kind::Slabs => Material::Limestone,
                _ => Material::Granite,
            };
            RockRecipe { moss: 0.4, ..RockRecipe::new(k, of, 14.0, 5) }
        })
        // (Granite's spikes are blunt: the other two shapes.)
        .chain([Material::Basalt, Material::Sandstone].map(|of| RockRecipe::new(Kind::Needle, of, 14.0, 5)))
        .collect()
}

/// The blocks of rock (not what grows on it), by half blocks.
fn halves(def: &ObjectDef) -> std::collections::HashSet<[i32; 3]> {
    let mut out = std::collections::HashSet::new();
    let [w, h, l] = def.size.map(|v| v as usize);
    for y in 0..h {
        for z in 0..l {
            for x in 0..w {
                let state = &def.palette[def.at(x, y, z) as usize];
                if def.at(x, y, z) == 0 || crate::registry::plant_color(state).is_some() {
                    continue;
                }
                let is = |s: &str| state.contains(s);
                for k in 0..8 {
                    let (i, j, m) = (k & 1, k >> 2, k >> 1 & 1);
                    let (low, dx, dz) = (j == 0, i as f32 * 2.0 - 1.0, m as f32 * 2.0 - 1.0);
                    let full = if is("_slab") {
                        is("type=bottom") == low
                    } else if is("_stairs") {
                        let (fx, fz) = if is("facing=north") { (0.0, -1.0) } else if is("facing=south") { (0.0, 1.0) } else if is("facing=east") { (1.0, 0.0) } else { (-1.0, 0.0) };
                        let (ahead, left) = (dx * fx + dz * fz > 0.0, dx * fz - dz * fx > 0.0);
                        low == is("half=bottom") || if is("inner_left") { ahead || left } else if is("inner_right") { ahead || !left } else if is("outer_left") { ahead && left } else if is("outer_right") { ahead && !left } else { ahead }
                    } else {
                        true
                    };
                    if full {
                        out.insert([(x * 2 + i) as i32, (y * 2 + j) as i32, (z * 2 + m) as i32]);
                    }
                }
            }
        }
    }
    out
}

/// The sizes of the pieces of a set of cells, and the lowest of each.
fn pieces(all: &std::collections::HashSet<[i32; 3]>) -> Vec<(usize, i32)> {
    let mut left = all.clone();
    let mut out = Vec::new();
    while let Some(&p) = left.iter().next() {
        left.remove(&p);
        let (mut todo, mut n, mut low) = (vec![p], 0, p[1]);
        while let Some(p) = todo.pop() {
            n += 1;
            low = low.min(p[1]);
            for k in 0..3 {
                for s in [-1, 1] {
                    let mut q = p;
                    q[k] += s;
                    if left.remove(&q) {
                        todo.push(q);
                    }
                }
            }
        }
        out.push((n, low));
    }
    out
}

#[test]
fn a_recipe_gives_the_same_rock_and_another_seed_another() {
    for r in kinds() {
        let (a, b) = (r.make("a"), r.make("a"));
        assert_eq!(a, b, "{:?}", r.kind);
        assert_eq!(RockRecipe::of(&a), Some(r.clone()));
        let c = RockRecipe { seed: 6, ..r.clone() }.make("a");
        assert_ne!(a.blocks, c.blocks, "{:?}", r.kind);
        // One written before a setting existed is still read.
        let old: RockRecipe = serde_json::from_str(r#"{"version":1,"kind":"Tor","material":"Granite","seed":3}"#).unwrap();
        assert_eq!(old, RockRecipe::new(Kind::Tor, Material::Granite, 12.0, 3));
    }
}

/// Every piece of a rock goes into the ground, and none hangs in the air.
#[test]
fn no_block_floats() {
    for r in kinds() {
        for seed in 1..9 {
            let def = RockRecipe { seed, ..r.clone() }.make("a");
            let ground = def.anchor[1] as i32 * 2;
            let all = pieces(&halves(&def));
            assert!(!all.is_empty(), "{:?} {seed}", r.kind);
            for (n, low) in all {
                assert!(low <= ground - 4, "{:?} {seed}: a piece of {n} from {low}, the ground at {ground}", r.kind);
            }
        }
    }
}

/// A boulder has no hollow in its side, whatever its form, and is wider than
/// tall.
#[test]
fn a_boulder_has_no_hollow() {
    for seed in 1..25 {
        for width in [6.0, 15.0, 24.0] {
            let def = RockRecipe { moss: 0.3, fallen: 0.6, ..RockRecipe::new(Kind::Boulder, Material::Granite, width, seed) }.make("a");
            let [w, h, l] = def.size.map(|v| v as usize);
            let ground = def.anchor[1] as usize;
            for (x, z) in (0..w).flat_map(|x| (0..l).map(move |z| (x, z))) {
                let top = (ground..h).rev().find(|&y| def.at(x, y, z) != 0).unwrap_or(ground);
                assert!((ground..top).all(|y| def.at(x, y, z) != 0), "{width} wide, seed {seed}: a hollow under {x} {top} {z}");
            }
            assert!(h - ground <= w.max(l), "{width} wide, seed {seed}: {:?}", def.size);
        }
    }
}

/// On a slope of 30 degrees, whichever way it falls, the rock still meets
/// the ground, and nothing of it is left in the air.
#[test]
fn it_sits_in_a_slope() {
    for r in kinds() {
        for seed in 1..4 {
            let def = RockRecipe { seed, ..r.clone() }.make("a");
            let all = halves(&def);
            let [ax, ay, az] = def.anchor.map(|v| v as i32 * 2 + 1);
            for way in 0..8 {
                let (s, c) = (way as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                let under = |p: &[i32; 3]| (p[1] - ay + 1) as f32 <= 0.577 * ((p[0] - ax) as f32 * c + (p[2] - az) as f32 * s) - 0.5;
                let over: std::collections::HashSet<[i32; 3]> = all.iter().copied().filter(|p| !under(p)).collect();
                // Against what shows on the flat: its root is made to be under
                // the ground, and is most of a low outcrop.
                let flat = all.iter().filter(|p| p[1] >= ay - 1).count();
                assert!(over.len() * 2 > flat, "{:?} {seed}: buried, {} of {flat} show on slope {way}", r.kind, over.len());
                for (n, _) in pieces(&over) {
                    // (What shows of a piece touches what is in the ground.)
                    assert!(n < all.len(), "{:?} {seed}: a rock of {n} over the slope {way}", r.kind);
                }
                let bare = pieces(&over).len();
                let held = over.iter().filter(|p| all.contains(&[p[0], p[1] - 1, p[2]]) && under(&[p[0], p[1] - 1, p[2]])).count();
                assert!(held > 12, "{:?} {seed}: {held} cells hold {bare} pieces on slope {way}", r.kind);
            }
        }
    }
}

#[test]
fn it_is_as_large_as_asked() {
    for r in kinds() {
        for width in [4.0, 9.0, 24.0, 40.0] {
            let def = RockRecipe { width, ..r.clone() }.make("a");
            let most = (width * 1.3 + 5.0) as u16;
            assert!(def.size[0] <= most && def.size[2] <= most, "{:?} {width}: {:?}", r.kind, def.size);
            assert!(def.count() > 5, "{:?} {width}: {} blocks", r.kind, def.count());
            let wide = def.size[0].max(def.size[2]) as f32;
            assert!(wide > width * 0.6, "{:?} {width}: {:?}", r.kind, def.size);
        }
        // Whatever the numbers, something that can be stood.
        for bad in [f32::NAN, -4.0, 1e9] {
            // (A great number, a rock as large as they go: what is kept of it.)
            let size = if bad > 0.0 { RockRecipe { width: bad, height: bad, ..r.clone() }.small().width } else { bad };
            assert!(size.is_nan() || size <= 128.0, "{:?} {bad}: {size}", r.kind);
            let def = RockRecipe { width: size, height: size, wear: bad, sink: bad, ..r.clone() }.make("a");
            // (As deep in the ground as it is tall, and more by its width.)
            assert!(def.size.iter().all(|&s| s < 400) && def.count() > 0, "{:?} {bad}: {:?}", r.kind, def.size);
        }
    }
}

#[test]
#[ignore = "timings, in release"]
fn a_rock_by_kind() {
    for r in kinds() {
        for width in [12.0, 24.0, 48.0] {
            let r = RockRecipe { width, ..r.clone() };
            let best = (0..7).map(|_| { let t = std::time::Instant::now(); std::hint::black_box(r.make("a")); t.elapsed().as_secs_f64() * 1000.0 }).fold(f64::INFINITY, f64::min);
            let def = r.make("a");
            eprintln!("{:?} {width}: {best:.1} ms, {:?}, {} blocks", r.kind, def.size, def.count());
        }
    }
}

/// Spikes are of any block, in any shape: their shape does not depend on what
/// they are made of, and only the blocks chosen are laid. Those a mod cuts in
/// smaller parts are laid in them.
#[test]
fn spikes_are_of_any_block_in_any_shape() {
    use super::masonry::{Family, Palette};
    let of = |parts: bool| {
        let f = Family { block: "mod:slate".into(), slab: Some("mod:slate_slab".into()), stairs: Some("mod:slate_stairs".into()), parts: parts.then(|| "mod:slate".into()) };
        Palette { face: vec![(f.clone(), 1)], soft: vec![(f.clone(), 1)], top: vec![(f.clone(), 1)], crack: vec![(f.clone(), 1)], foot: vec![(f, 1)], mossy: None }
    };
    let mut seen = Vec::new();
    for shape in [Shape::Columns, Shape::Needles, Shape::Blunt] {
        let r = RockRecipe { shape: Some(shape), height: 20.0, ..RockRecipe::new(Kind::Needle, Material::Granite, 16.0, 7) };
        let whole = r.make("a").count();
        for parts in [false, true] {
            let def = RockRecipe { blocks: Some(of(parts)), ..r.clone() }.make("a");
            assert!(def.palette.iter().skip(1).all(|s| s.starts_with("mod:slate")), "{shape:?}: {:?}", def.palette);
            let small = def.palette.iter().filter(|s| s.contains("slate_vertical_") || s.contains("slate_eighth_")).count();
            assert_eq!(small > 0, parts, "{shape:?}: {:?}", def.palette);
            assert!(def.count().abs_diff(whole) < whole / 3, "{shape:?}: {} blocks, {whole} of granite", def.count());
        }
        seen.push(r.make("a").blocks);
    }
    assert!(seen[0] != seen[1] && seen[1] != seen[2], "each shape is its own");
    // What was made of a block is read again with it.
    let r = RockRecipe { blocks: Some(of(true)), shape: Some(Shape::Needles), ..RockRecipe::new(Kind::Needle, Material::Basalt, 12.0, 2) };
    assert_eq!(RockRecipe::of(&r.make("a")), Some(r));
}

/// A rock already in a map, or in a recipe shared, is made again block for
/// block: these are those of 1.6.3's previews, of each kind and shape.
#[test]
fn rocks_of_before_are_the_same() {
    let hash = |def: &ObjectDef| {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |b: u8| h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        def.size.iter().chain(&def.anchor).flat_map(|v| v.to_le_bytes()).for_each(&mut eat);
        def.palette.iter().flat_map(|s| s.bytes()).for_each(&mut eat);
        def.blocks.iter().flat_map(|v| v.to_le_bytes()).for_each(&mut eat);
        h
    };
    let of = |kind, m, width: f32, height: f32, shape, seed| RockRecipe { height, shape, moss: 0.3, snow: 0.2, fallen: 0.8, ..RockRecipe::new(kind, m, width, seed) };
    let all = [
        of(Kind::Ice, Material::Ice, 76.0, 74.0, None, 3),
        of(Kind::Ice, Material::Ice, 96.0, 96.0, None, 8),
        of(Kind::Ice, Material::Basalt, 10.0, 16.0, None, 20),
        of(Kind::Needle, Material::Basalt, 34.0, 38.0, Some(Shape::Columns), 3),
        of(Kind::Needle, Material::Sandstone, 56.0, 64.0, Some(Shape::Needles), 4),
        of(Kind::Needle, Material::PinkGranite, 32.0, 32.0, Some(Shape::Blunt), 5),
        of(Kind::Boulder, Material::Granite, 15.0, 8.0, None, 14),
        of(Kind::Boulder, Material::Slate, 24.0, 12.0, None, 15),
    ];
    let made: Vec<u64> = all.iter().map(|r| hash(&r.make("t"))).collect();
    assert_eq!(made, BEFORE, "{made:#x?}");
}

const BEFORE: [u64; 8] = [9603311492642744165, 8192990040983041760, 5629857651190713130, 11415335511468834518, 2814882085877806698, 3740521416329020511, 14230940315095863012, 2460077266616232024];

/// A great rock is as large as asked, stands on its foot in one piece, and is
/// the small one of its recipe, laid larger.
#[test]
fn a_great_rock_is_the_small_one_laid_larger() {
    for (kind, m) in [(Kind::Ice, Material::Ice), (Kind::Needle, Material::Basalt), (Kind::Boulder, Material::Granite)] {
        let r = RockRecipe { height: 100.0, fallen: 0.0, ..RockRecipe::new(kind, m, 140.0, 3) };
        let (small, great) = (r.small(), r.make("great"));
        let by = r.width / small.width;
        assert!(by > 1.4 && small.width <= MOST_SPIKES, "{kind:?}: {small:?}");
        let small = small.make("small");
        for k in 0..3 {
            let (a, b) = (small.size[k] as f32 * by, great.size[k] as f32);
            assert!((a - b).abs() < 8.0 + a * 0.12, "{kind:?}: {:?} is not {by} times {:?}", great.size, small.size);
        }
        let share = great.count() as f32 / (small.count() as f32 * by.powi(3));
        assert!((0.75..1.25).contains(&share), "{kind:?}: {share} of its blocks");
        // One piece: every block is reached from the others.
        let [w, h, l] = great.size.map(|v| v as usize);
        let mut left: Vec<bool> = great.blocks.iter().map(|&b| b != 0).collect();
        let mut most = 0;
        for i in 0..left.len() {
            let (mut front, mut n) = (vec![i], 0);
            while let Some(i) = front.pop() {
                if !std::mem::take(&mut left[i]) {
                    continue;
                }
                n += 1;
                let (x, z, y) = (i % w, i / w % l, i / (w * l));
                front.extend([(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (z > 0).then(|| i - w), (z + 1 < l).then(|| i + w), (y > 0).then(|| i - w * l), (y + 1 < h).then(|| i + w * l)].into_iter().flatten());
            }
            most = most.max(n);
        }
        assert!(most as f32 > 0.97 * great.count() as f32, "{kind:?}: {most} of {} blocks in one piece", great.count());
    }
}

#[test]
#[ignore = "timings and memory, in release: one size by its name in ROCK, as Ice:256"]
fn a_great_rock_timed() {
    let Ok(which) = std::env::var("ROCK") else { return };
    let (kind, width) = which.split_once(':').expect("Kind:width");
    let (kind, m) = match kind {
        "Ice" => (Kind::Ice, Material::Ice),
        "Needle" => (Kind::Needle, Material::Sandstone),
        "Columns" => (Kind::Needle, Material::Basalt),
        _ => (Kind::Boulder, Material::Granite),
    };
    let width: f32 = width.parse().expect("a width");
    let r = RockRecipe { height: if kind == Kind::Boulder { width * 0.5 } else { width }, fallen: 0.8, snow: 0.3, ..RockRecipe::new(kind, m, width, 3) };
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let def = std::hint::black_box(r.make("a"));
        best = best.min(t.elapsed().as_secs_f64());
        eprintln!("{which}: {:.2} s, {:?}, {} blocks, {} MB in the map ({} said)", t.elapsed().as_secs_f64(), def.size, def.count(), def.blocks.len() >> 19, r.bytes() >> 20);
    }
    eprintln!("{which}: best {best:.2} s");
}
