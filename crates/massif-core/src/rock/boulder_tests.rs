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
            let def = RockRecipe { width: bad, height: bad, wear: bad, sink: bad, ..r.clone() }.make("a");
            assert!(def.size.iter().all(|&s| s < 256) && def.count() > 0, "{:?} {bad}: {:?}", r.kind, def.size);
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
