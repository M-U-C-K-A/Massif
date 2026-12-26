//! The landforms made by their drainage (Mountain 3, Peaks 3, Glacial
//! valley 2): the heights asked, water that finds its way out, the
//! same land at every level of detail.

use massif_terrain::compile::{Compiled, compile};
use massif_terrain::engine::{Engine, never};
use massif_terrain::kernel::Grid;
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};

fn node(kind: &str, params: &str) -> String {
    format!(r#"{{ "nodes": {{ "n": {{ "type": "{kind}", "params": {{ "seed": 5{params} }} }} }} }}"#)
}

fn compiled(json: &str, size: u32, sim: u32) -> Compiled {
    let (c, d) = compile(&Graph::from_json(json).unwrap(), Space::new(size), sim);
    assert!(d.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{d:?}");
    c
}

fn whole(json: &str, port: &str, size: u32, lod: i8) -> Grid {
    let c = compiled(json, size, size >> lod);
    Engine::new(Default::default()).whole(&c, c.source("n", Some(port)).unwrap(), lod, &never).unwrap()
}

fn top(g: &Grid) -> f32 {
    g.data.iter().copied().fold(f32::MIN, f32::max)
}

const ALL: [(&str, &str); 6] = [
    ("mountain.single@3", ""),
    ("mountain.single@3", r#", "style": "eroded""#),
    ("mountain.single@3", r#", "style": "old""#),
    ("mountain.single@3", r#", "style": "alpine""#),
    ("mountain.peaks@3", ""),
    ("valley.glacial@2", r#", "moraines": 0, "uneven": 0"#),
];

/// The water of nearly every place reaches the edge or the plain: raising
/// the ground until it does lifts it by little.
#[test]
fn water_finds_its_way_out() {
    for (kind, params) in ALL {
        let g = whole(&node(kind, &format!(r#"{params}, "roughness": 0"#)), "height", 4096, 3);
        let n = g.rect.w as usize;
        let filled = flood(&g.data, n);
        let high = top(&g) - g.data.iter().copied().fold(f32::MAX, f32::min);
        let held: f64 = g.data.iter().zip(&filled).map(|(a, b)| (b - a) as f64).sum::<f64>() / (n * n) as f64;
        println!("{kind}{params}: {:.4} of its height held on average", held / high as f64);
        assert!(held / (high as f64) < 0.004, "{kind}{params}: {held} blocks held of {high}");
    }
}

/// The least surface over `h` from which all drains to the edge.
fn flood(h: &[f32], n: usize) -> Vec<f32> {
    let mut out = vec![f32::MAX; n * n];
    let mut open = std::collections::BinaryHeap::new();
    let key = |v: f32| std::cmp::Reverse((v as f64 * 1e6) as i64);
    for k in 0..n * n {
        if k % n == 0 || k / n == 0 || k % n == n - 1 || k / n == n - 1 {
            out[k] = h[k];
            open.push((key(h[k]), k));
        }
    }
    while let Some((_, k)) = open.pop() {
        let (x, z) = ((k % n) as i32, (k / n) as i32);
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let (i, j) = (x + dx, z + dz);
            if i < 0 || j < 0 || i >= n as i32 || j >= n as i32 {
                continue;
            }
            let q = j as usize * n + i as usize;
            if out[q] == f32::MAX {
                out[q] = h[q].max(out[k]);
                open.push((key(out[q]), q));
            }
        }
    }
    out
}

#[test]
fn summits_stand_as_high_as_asked_and_where_placed() {
    for style in ["basic", "eroded", "old", "alpine", "strata"] {
        let h = top(&whole(&node("mountain.single@3", &format!(r#", "height": 400, "style": "{style}""#)), "height", 4096, 2));
        assert!((h - 400.0).abs() < 16.0, "{style}: {h}");
    }
    let placed = r#", "base": 20, "roughness": 0, "peaks": [{ "x": 0.3, "z": 0.35, "height": 300, "radius": 900 }, { "x": 0.7, "z": 0.6, "height": 180, "radius": 700 }]"#;
    let g = whole(&node("mountain.peaks@3", placed), "height", 4096, 2);
    for (x, z, high) in [(0.3, 0.35, 300.0f32), (0.7, 0.6, 180.0)] {
        let n = g.rect.w as i32;
        let (cx, cz) = ((x * n as f64) as i32, (z * n as f64) as i32);
        // The highest within 60 blocks of where it was placed, and it is
        // the highest within 400, or nearly.
        let within = |r: i32| (-r..=r).flat_map(|j| (-r..=r).map(move |i| (i, j))).map(|(i, j)| g.at(cx + i, cz + j)).fold(f32::MIN, f32::max);
        assert!((within(15) - 20.0 - high).abs() < high * 0.1, "{high}: {}", within(15));
        assert!(within(100) < within(15) + 0.04 * high, "{high}: {} then {}", within(15), within(100));
    }
    // Nothing placed that rises: the ground.
    let flat = whole(&node("mountain.peaks@3", r#", "base": 33, "peaks": [{ "x": 0.5, "z": 0.5, "height": 0, "radius": 900 }]"#), "height", 1024, 2);
    assert!(flat.data.iter().all(|v| *v == 33.0));
}

/// The debris round a form thins out to the plain: no straight step where
/// the square it is worked out on ends.
#[test]
fn no_step_is_left_round_a_form() {
    let far = |x: f64, z: f64, at: &[(f64, f64, f64)]| at.iter().map(|p| ((x - p.0).powi(2) + (z - p.1).powi(2)).sqrt() / p.2).fold(f64::MAX, f64::min);
    let mut worst = Vec::new();
    for seed in [5, 11, 42, 77] {
        for (kind, params) in &ALL[..5] {
            // Two peaks of the same reach, and the mountain's foot.
            let (params, at) = if kind.contains("peaks") {
                (r#", "peaks": [{ "x": 0.35, "z": 0.4, "height": 260, "radius": 900 }, { "x": 0.62, "z": 0.6, "height": 320, "radius": 1000 }]"#, vec![(1433.6, 1638.4, 900.0), (2539.5, 2457.6, 1000.0)])
            } else {
                (*params, vec![(2048.0, 2048.0, 1300.0)])
            };
            let g = whole(&node(kind, &format!(r#"{params}, "roughness": 0"#)).replace(r#""seed": 5"#, &format!(r#""seed": {seed}"#)), "height", 4096, 2);
            let n = g.rect.w as usize;
            let mut step = (0.0f32, 0, 0);
            for z in 1..n {
                for x in 1..n {
                    let k = z * n + x;
                    let d = (g.data[k] - g.data[k - 1]).abs().max((g.data[k] - g.data[k - n]).abs());
                    if d > step.0 && far(x as f64 * 4.0, z as f64 * 4.0, &at) > 1.2 {
                        step = (d, x * 4, z * 4);
                    }
                }
            }
            println!("{kind}{params} seed {seed}: {step:?}");
            worst.push(step.0);
        }
    }
    let worst = worst.into_iter().fold(0.0, f32::max);
    // Samples stand 4 blocks apart.
    assert!(worst < 2.5, "a step of {worst} blocks far from the form");
}

/// Mountain 3's Strata is the land Mountain 2 makes with the same settings,
/// to the last bit: in both outputs, at every level, its height driven too.
#[test]
fn strata_is_the_mountain_of_version_2() {
    for params in [r#", "height": 320"#, r#", "height": 200, "scale": 900, "bulk": "high", "reduce_details": true"#, r#", "bulk": "low" }, "inputs": { "@height": "d""#] {
        let of = |version: u32| {
            let n = node(&format!("mountain.single@{version}"), &format!(r#", "style": "strata"{params}"#));
            let json = n.replacen(r#""nodes": {"#, r#""nodes": { "d": { "type": "noise.fbm", "params": { "scale": 700, "height": 200, "base": 200 } },"#, 1);
            compiled(&json, 2048, 1024)
        };
        let (old, new) = (of(2), of(3));
        for port in ["height", "mask"] {
            for (lod, rect) in [(0, Rect::new(700, 610, 500, 333)), (1, Rect::new(0, 0, 1024, 1024)), (3, Rect::new(0, 0, 256, 256))] {
                let made = |c: &Compiled| Engine::new(Default::default()).region(c, c.source("n", Some(port)).unwrap(), lod, rect, &never).unwrap();
                let (a, b) = (made(&old), made(&new));
                assert!(top(&a) > 0.5, "nothing there");
                assert!(a.data.iter().zip(&b.data).all(|(a, b)| a.to_bits() == b.to_bits()), "{params}: {port} at level {lod}");
            }
        }
    }
}

/// Half as fine, the same mountains stand at the same places.
#[test]
fn a_coarser_level_shows_the_same_land() {
    for (kind, params) in ALL {
        let json = node(kind, params);
        let (fine, coarse) = (whole(&json, "height", 4096, 2), whole(&json, "height", 4096, 3));
        let high = top(&fine) - fine.data.iter().copied().fold(f32::MAX, f32::min);
        let n = coarse.rect.w as i32;
        let off: f64 = (0..n * n).map(|k| (coarse.at(k % n, k / n) - fine.at(k % n * 2, k / n * 2)).abs() as f64).sum::<f64>() / (n * n) as f64;
        println!("{kind}{params}: {:.4} of its height apart", off / high as f64);
        assert!(off / (high as f64) < 0.05, "{kind}{params}: {off} of {high}");
    }
}

/// At a block a sample, finer than the simulations, the land is theirs with
/// finer rock laid over it, and no window's edge shows.
#[test]
fn finer_levels_add_to_the_land_and_do_not_move_it() {
    let relief = r#"{ "nodes": { "r": { "type": "noise.fbm", "params": { "scale": 1500, "height": 300, "base": 200 } },
        "g": { "type": "valley.glacial@2", "inputs": { "height": "r" } },
        "m": { "type": "mountain.single@3" } } }"#;
    let c = compiled(relief, 4096, 1024);
    let e = Engine::new(Default::default());
    for n in ["g", "m"] {
        let src = c.source(n, Some("height")).unwrap();
        let coarse = e.whole(&c, src, 2, &never).unwrap();
        let near = e.region(&c, src, 0, Rect::new(1600, 1500, 700, 500), &never).unwrap();
        let mut off = 0.0f64;
        let mut step = 0.0f32;
        for j in 0..500 {
            for i in 0..700 {
                let (x, z) = (1600 + i, 1500 + j);
                if x % 4 == 0 && z % 4 == 0 {
                    off += (near.at(x, z) - coarse.at(x / 4, z / 4)).abs() as f64;
                }
                if i > 0 {
                    step = step.max((near.at(x, z) - near.at(x - 1, z)).abs());
                }
            }
        }
        off /= (175 * 125) as f64;
        println!("{n}: {off:.2} blocks from the simulations' level, {step:.1} the highest step");
        assert!(off < 2.5, "{n}: {off}");
        assert!(step < 24.0, "{n}: a step of {step}");
    }
}

/// Through a relief given, the valley only takes away, and leaves what is
/// far from it as it was.
#[test]
fn a_glacial_valley_only_carves_the_relief_given() {
    let json = r#"{ "nodes": { "r": { "type": "noise.fbm", "params": { "scale": 1500, "height": 300, "base": 200 } },
        "n": { "type": "valley.glacial@2", "inputs": { "height": "r" }, "params": { "path": [{ "x": 0.1, "z": 0.2, "width": 1 }, { "x": 0.9, "z": 0.25, "width": 1 }] } } } }"#;
    let c = compiled(json, 4096, 1024);
    let e = Engine::new(Default::default());
    let was = e.whole(&c, c.source("r", Some("height")).unwrap(), 2, &never).unwrap();
    let now = e.whole(&c, c.source("n", Some("height")).unwrap(), 2, &never).unwrap();
    let mut carved = 0;
    for (k, (a, b)) in was.data.iter().zip(&now.data).enumerate() {
        assert!(*b <= a + 1e-3, "raised from {a} to {b}");
        carved += (a - b > 5.0) as usize;
        if k / 1024 > 700 {
            assert!((a - b).abs() < 1e-3, "{a} then {b} far from the valley");
        }
    }
    assert!(carved > 1024 * 1024 / 20, "{carved} samples carved");
}

/// Whatever window is asked, a place has the same height to the last bit:
/// no edge shows between two tiles, nor where an export cuts the map.
#[test]
fn a_window_reads_the_same_land_as_any_other() {
    let peaks = (0..12).map(|i| format!(r#"{{ "x": {}, "z": {}, "height": {}, "radius": 500 }}"#, 0.15 + 0.23 * (i % 4) as f64, 0.2 + 0.3 * (i / 4) as f64, 80 + 20 * i)).collect::<Vec<_>>().join(", ");
    let json = format!(
        r#"{{ "nodes": {{ "r": {{ "type": "noise.fbm", "params": {{ "scale": 900, "height": 300, "base": 100 }} }},
        "m": {{ "type": "mountain.single@3" }}, "p": {{ "type": "mountain.peaks@3", "params": {{ "peaks": [{peaks}] }} }},
        "g": {{ "type": "valley.glacial@2" }}, "c": {{ "type": "valley.glacial@2", "inputs": {{ "height": "r" }} }} }} }}"#
    );
    let c = compiled(&json, 2048, 1024);
    for n in ["m", "p", "g", "c"] {
        let src = c.source(n, Some("height")).unwrap();
        // Finer than the simulations, at their level, and coarser.
        for (lod, x, z, w) in [(0, 900, 860, 320), (1, 450, 430, 160), (2, 200, 190, 100)] {
            let all = Engine::new(Default::default()).region(&c, src, lod, Rect::new(x, z, w, w), &never).unwrap();
            // Another engine, which has not made the rest.
            let e = Engine::new(Default::default());
            for (dx, dz, ww, h) in [(37, 41, 20, 50), (0, 0, 60, 60), (60, 0, 40, 60)] {
                let part = e.region(&c, src, lod, Rect::new(x + dx, z + dz, ww, h), &never).unwrap();
                for (k, v) in part.data.iter().enumerate() {
                    let (i, j) = (x + dx + k as i32 % ww as i32, z + dz + k as i32 / ww as i32);
                    assert_eq!(v.to_bits(), all.at(i, j).to_bits(), "{n}, level {lod}, at {i}, {j}");
                }
            }
        }
    }
}

/// The ends of the settings' ranges: heights that are numbers, no higher
/// than asked, and nothing at all of a form of no height.
#[test]
fn the_ends_of_the_ranges_make_sound_land() {
    let many = |high: u32, radius: u32| (0..64).map(|i| format!(r#"{{ "x": {}, "z": {}, "height": {high}, "radius": {radius} }}"#, (i % 8) as f64 / 7.0, (i / 8) as f64 / 7.0)).collect::<Vec<_>>().join(", ");
    let (peaks, flat, tiny, wide) = (many(200, 400), many(0, 400), many(100, 32), many(4096, 32000));
    // The node, its settings, and the least and the most its heights may be.
    let cases: Vec<(&str, String, f32, f32)> = vec![
        ("mountain.single@3", r#", "scale": 32"#.into(), 0.0, 340.0),
        ("mountain.single@3", r#", "scale": 65536"#.into(), 0.0, 340.0),
        ("mountain.single@3", r#", "height": 0, "roughness": 1"#.into(), 0.0, 0.0),
        ("mountain.single@3", r#", "height": 4096, "scale": 32, "style": "alpine""#.into(), 0.0, 4200.0),
        ("mountain.single@3", r#", "height": 1, "style": "strata""#.into(), 0.0, 1.5),
        ("mountain.peaks@3", format!(r#", "peaks": [{peaks}]"#), 70.0, 300.0),
        ("mountain.peaks@3", format!(r#", "peaks": [{flat}]"#), 70.0, 70.0),
        ("mountain.peaks@3", format!(r#", "peaks": [{tiny}]"#), 70.0, 185.0),
        ("mountain.peaks@3", format!(r#", "peaks": [{wide}], "arete_strength": 1, "aretes": 8"#), 70.0, 4500.0),
        ("mountain.peaks@3", r#", "arete_strength": 0, "peaks": [{ "x": -0.5, "z": 3, "height": 300, "radius": 100 }]"#.into(), 70.0, 380.0),
        ("valley.glacial@2", r#", "width": 16, "shoulders": 1, "mountains": 0, "floor": 0"#.into(), 0.0, 200.0),
        ("valley.glacial@2", r#", "width": 16000, "shoulders": 2048, "mountains": 4096, "floor": 0.8, "steepness": 1, "meander": 1"#.into(), -1500.0, 5000.0),
        ("valley.glacial@2", r#", "moraines": 1, "uneven": 1, "drop": -500, "shoulders": 60, "path": [{ "x": 0.5, "z": 0.5, "width": 1 }, { "x": 0.5, "z": 0.5, "width": 1 }]"#.into(), -200.0, 1500.0),
    ];
    let mut bad = Vec::new();
    for (kind, params, least, most) in &cases {
        for lod in [1, 3] {
            let g = whole(&node(kind, params), "height", 2048, lod);
            let (lo, hi) = g.data.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let name: String = params.chars().take(110).collect();
            println!("{kind}{name}, level {lod}: {lo:.1} to {hi:.1}");
            if g.data.iter().any(|v| !v.is_finite()) || lo < *least || hi > *most {
                bad.push(format!("{kind}{name}, level {lod}: {lo} to {hi}, not within {least} to {most}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
