//! Rivers, version 2: the viewer, at any detail, shows the rivers the
//! applied terrain has.

use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};

#[test]
fn rivers_are_the_same_at_any_detail() {
    for size in [768u32, 4096, 12_000] {
        let g = Graph::from_json(&format!(
            r#"{{ "terrain": {{ "size": {size}, "seed": 5 }}, "nodes": {{
                "land": {{ "type": "noise.fbm", "params": {{ "scale": {}, "height": 110, "base": 30, "seed": 3 }} }},
                "riv": {{ "type": "water.rivers@2", "inputs": {{ "height": "land" }}, "params": {{ "threshold": 0.3 }} }} }} }}"#,
            size / 3
        ))
        .unwrap();
        let (c, diags) = compile(&g, Space::new(size), 2048);
        assert!(diags.is_empty(), "{diags:?}");
        let e = Engine::new(Settings { cache_mb: 1024 });
        let read = |lod: i8, rect: Rect| {
            let h = e.region(&c, c.source("riv", None).unwrap(), lod, rect, &never).unwrap();
            let w = e.region(&c, c.source("riv", Some("water")).unwrap(), lod, rect, &never).unwrap();
            let m = e.region(&c, c.source("riv", Some("rivers")).unwrap(), lod, rect, &never).unwrap();
            (h, w, m)
        };
        // Two blocks a sample over it all, and a block a sample over the
        // square with the most water.
        let whole = c.space.whole(1);
        let t = std::time::Instant::now();
        let (h1, w1, m1) = read(1, whole);
        let ms = t.elapsed().as_millis();
        let n = whole.w as usize;
        let wet: usize = m1.data.iter().filter(|m| **m >= 1.0).count();
        assert!(wet > 200, "{size}: {wet} samples of water");
        let side = 128usize.min(n / 2);
        let (mut best, mut at) = (0, (0, 0));
        for bz in 0..n / side {
            for bx in 0..n / side {
                let k = (0..side * side).filter(|k| m1.data[(bz * side + k / side) * n + bx * side + k % side] >= 1.0).count();
                if k > best {
                    (best, at) = (k, (bx, bz));
                }
            }
        }
        let rect = Rect::new(whole.x * 2 + 2 * (at.0 * side) as i32, whole.z * 2 + 2 * (at.1 * side) as i32, 2 * side as u32, 2 * side as u32);
        let (h0, w0, _) = read(0, rect);
        let (mut both, mut one) = (0, 0);
        for k in 0..side * side {
            let (a, b) = ((at.1 * side + k / side) * n + at.0 * side + k % side, 2 * (k / side) * 2 * side + 2 * (k % side));
            let (coarse, fine) = (w1.data[a] > h1.data[a] + 0.01, w0.data[b] > h0.data[b] + 0.01);
            both += (coarse && fine) as usize;
            one += (coarse != fine) as usize;
            if coarse && fine {
                assert!((w1.data[a] - w0.data[b]).abs() <= 1.01, "{size}: water at {} for {}", w0.data[b], w1.data[a]);
            }
        }
        println!("{size}: {wet} wet samples, {both} the same at both details, {one} not, {ms} ms at two blocks a sample");
        assert!(one * 12 <= both, "{size}: {one} samples wet at one detail only, {both} at both");
        // Read again as another window: the same to the bit.
        let part = Rect::new(rect.x + 37, rect.z + 11, 90, 70);
        let (hp, wp, _) = read(0, part);
        for k in 0..90 * 70 {
            let b = (k / 90 + 11) * 2 * side + k % 90 + 37;
            assert!(hp.data[k] == h0.data[b] && wp.data[k] == w0.data[b]);
        }
    }
}
