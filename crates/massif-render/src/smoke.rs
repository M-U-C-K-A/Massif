//! The smoke of the lit campfires: where the fires are, for `smoke.wgsl`,
//! which draws a plume over each. The path tracer is compiled apart for a
//! scene with smoke: without any, it is what it would be without this file.

use std::collections::HashMap;

/// How a block smokes, as [`crate::Materials`] knows it: a campfire's smoke,
/// one that rises twice as high (a signal fire, hay under it), blue flames;
/// and a slab or stairs, which stop smoke as a whole block does.
pub(crate) const COSY: u8 = 1;
pub(crate) const SIGNAL: u8 = 2;
pub(crate) const SOUL: u8 = 4;
pub(crate) const LID: u8 = 8;

/// Seconds the smoke takes to be what it was: a film this long loops.
pub const LOOP: f32 = 10.0;

/// Where in its ten seconds the smoke is at `time`, 0 to 1: by steps of a
/// sixth of a millisecond, so that it is the very same ten seconds later.
pub(crate) fn clock(time: f32) -> f32 {
    ((time as f64 / LOOP as f64 * 65536.0).round() as i64).rem_euclid(65536) as f32 / 65536.0
}

/// How high the smoke of each kind of fire rises (blocks), from the least to
/// the most, at an Amount of one half.
const TALL: [[f32; 2]; 2] = [[12.0, 30.0], [24.0, 60.0]];
/// The free height above a fire that counts as open sky.
pub(crate) const OPEN: u32 = 63;

/// How the block `short` with `prop`, giving `light`, smokes.
pub(crate) fn of<'a>(short: &str, light: u8, prop: &impl Fn(&str) -> Option<&'a str>) -> u8 {
    match short {
        "campfire" | "soul_campfire" if light > 0 => (if prop("signal_fire") == Some("true") { SIGNAL } else { COSY }) | if short == "soul_campfire" { SOUL } else { 0 },
        _ if short.ends_with("_slab") || short.ends_with("_stairs") => LID,
        _ => 0,
    }
}

/// The lists the shader reads, put after the lights': where they start, and
/// between which heights the smoke is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Hearths {
    pub at: u32,
    pub low: f32,
    pub high: f32,
}

/// The middle of the plume `own` at `h` blocks over its fire, from it, and how
/// far to the sides it may be found there: as smoke.wgsl has it (`plume_at`,
/// `smoke_line`, `smoke_density`).
fn path(own: u32, lean: [f32; 2], tall: f32, h: f32) -> ([f32; 2], f32) {
    let pcg = |v: u32| {
        let state = v.wrapping_mul(747796405).wrapping_add(2891336453);
        let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277803737);
        (word >> 22) ^ word
    };
    let unit = |h: u32| (h & 0xffff) as f32 / 65535.0;
    let seed = pcg(own & 0xffff);
    let more = pcg(seed);
    let own = [unit(seed), unit(seed >> 16), unit(more), unit(more >> 16)];
    let (s, c) = ((own[2] - 0.5) * 0.9).sin_cos();
    let k = (0.6 + 0.6 * own[3]) * h * (0.45 + 1.1 * h / tall);
    let r = 0.26 + 0.08 * own[0] + (0.09 + 0.06 * own[1]) * h;
    ([(lean[0] * c - lean[1] * s) * k, (lean[0] * s + lean[1] * c) * k], 1.4 * r + 0.08 + 0.18 * h)
}

/// Whether a fire's smoke, its shadow included, may show to a camera at `eye`
/// (as `fires`) whose view is `half` wide on either side of `yaw`: whatever its
/// height, for water mirrors what is over the image.
pub(crate) fn shows<'a>(mut fires: impl Iterator<Item = &'a [u32; 4]>, eye: [f32; 3], yaw: f32, half: f32, sun: [f32; 3], lean: [f32; 2]) -> bool {
    let (s, c) = yaw.sin_cos();
    let flat = sun[0].hypot(sun[2]);
    let steps = if sun[1] > 0.0 { (96.0 * flat / 16.0).ceil() as u32 } else { 0 };
    fires.any(|&[x, _, z, how]| {
        let tall = TALL[(how & SIGNAL as u32 != 0) as usize][1] * 1.2;
        let round = tall * (0.4 + 1.2 * 1.55 * lean[0].hypot(lean[1])) + 2.0;
        (0..=steps).any(|k| {
            let back = k as f32 * 16.0 / flat.max(1e-6);
            let (dx, dz) = (x as f32 + 0.5 - sun[0] * back - eye[0], z as f32 + 0.5 - sun[2] * back - eye[2]);
            let (far, round) = (dx.hypot(dz), round + if k > 0 { 8.0 } else { 0.0 });
            // (yaw 0 looks along -z, and turns to +x.)
            far <= round || (dx * c + dz * s).atan2(dx * s - dz * c).abs() - (round / far).asin() < half
        })
    })
}

/// After `words`, for each of the `width` × `depth` chunks where its list of
/// plumes starts, how many they are and between which heights, then the lists: x, y, z in the scene
/// and the plume's own numbers. A plume is in the list of each chunk it
/// comes over as the wind takes it, `lean` ([`crate::Light::smoke_lean`]). `fires`: by chunk, `[x, y, z, kind | free
/// height << 8]`; `corner`: the scene's first block in the map, so that a
/// plume is the same whatever part of the map the scene holds.
pub(crate) fn index(words: &mut Vec<u32>, fires: &HashMap<(i32, i32), Vec<[u32; 4]>>, [width, depth]: [u32; 2], corner: [i32; 3], lean: [f32; 2]) -> Hearths {
    let mut all: Vec<[u32; 4]> = fires.values().flatten().copied().collect();
    if all.is_empty() {
        return Hearths::default();
    }
    all.sort_unstable();
    let mut lists: Vec<(Vec<u32>, f32, f32)> = vec![(Vec::new(), f32::MAX, 0.0); (width * depth) as usize];
    let (mut low, mut high) = (f32::MAX, 0.0f32);
    for [x, y, z, how] in all {
        let place = [x as i32 + corner[0], y as i32 + corner[1], z as i32 + corner[2]];
        let seed = place.iter().fold(0x9e37_79b9u32, |h, &c| (h ^ c as u32).wrapping_mul(0x0100_0193).rotate_left(13));
        let seed = (seed ^ seed >> 15).wrapping_mul(0x2c1b_3c6d);
        let [least, most] = TALL[(how & SIGNAL as u32 != 0) as usize];
        let tall = least + (most - least) * ((seed >> 16) & 255) as f32 / 255.0;
        let tall = (tall * 4.0).round();
        let own = seed >> 24 | (seed & 255) << 8;
        let own = own | (tall as u32) << 16 | ((how >> 8).min(OPEN)) << 24 | ((how & SOUL as u32 != 0) as u32) << 31;
        let (from, open) = ([x as f32 + 0.5, z as f32 + 0.5], (how >> 8).min(OPEN) as f32);
        let mut over: std::collections::BTreeMap<u32, (f32, f32)> = std::collections::BTreeMap::new();
        let foot = y as f32 + 0.55;
        // (As tall as the least and the most Amount make it.)
        for tall in [0.8, 0.9, 1.0, 1.1, 1.2].map(|k| tall / 4.0 * k) {
            high = high.max(y as f32 + 0.55 + tall);
            let mut last = [from, from];
            let top = tall.min(open);
            for k in 1..=(top / 2.0).ceil() as u32 {
                let h = (k as f32 * 2.0).min(top);
                let (middle, wide) = path(own, lean, tall, h);
                let now = [0, 1].map(|a| from[a] + middle[a] - wide);
                let end = [0, 1].map(|a| from[a] + middle[a] + wide);
                let cells = |a: usize, n: u32| {
                    let cell = |v: f32| (v / 16.0).floor().clamp(0.0, (n - 1) as f32) as u32;
                    cell(now[a].min(last[0][a]))..=cell(end[a].max(last[1][a]))
                };
                for cz in cells(1, depth) {
                    for cx in cells(0, width) {
                        let o = over.entry(cz * width + cx).or_insert((f32::MAX, 0.0));
                        *o = (o.0.min(foot + (k - 1) as f32 * 2.0), o.1.max(foot + h));
                    }
                }
                last = [now, end];
            }
        }
        low = low.min(y as f32);
        for (c, (lo, hi)) in over {
            let list = &mut lists[c as usize];
            list.0.extend_from_slice(&[x, y, z, own]);
            (list.1, list.2) = (list.1.min(lo), list.2.max(hi));
        }
    }
    let at = words.len() as u32;
    let mut next = at + 4 * lists.len() as u32;
    for (list, lo, hi) in &lists {
        words.extend_from_slice(&[next, list.len() as u32 / 4, lo.to_bits(), hi.to_bits()]);
        next += list.len() as u32;
    }
    lists.iter().for_each(|l| words.extend_from_slice(&l.0));
    Hearths { at, low, high }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_campfires_smoke() {
        let how = |name: &str, light: u8, signal: &'static str| of(name, light, &|p: &str| (p == "signal_fire").then_some(signal));
        assert_eq!(how("campfire", 15, "false"), COSY);
        assert_eq!(how("campfire", 15, "true"), SIGNAL);
        assert_eq!(how("soul_campfire", 10, "false"), COSY | SOUL);
        assert_eq!(how("campfire", 0, "true"), 0, "put out");
        assert_eq!(how("torch", 14, "true"), 0);
    }

    #[test]
    fn the_smoke_loops() {
        for k in 0..300 {
            let t = k as f32 / 30.0;
            assert_eq!(clock(t), clock(t + LOOP), "{t}");
            assert!((clock(t) - t / LOOP).abs() < 1e-5);
        }
        assert_eq!((clock(0.0), clock(LOOP), clock(-2.5)), (0.0, 0.0, 0.75));
    }

    /// No smoke is looked for where none can show: behind the camera, unless
    /// its shadow comes before it.
    #[test]
    fn smoke_out_of_sight_is_left_out() {
        let fires = [[100, 70, 100, COSY as u32 | OPEN << 8]];
        let shows = |eye: [f32; 3], yaw: f32, sun: [f32; 3]| super::shows(fires.iter(), eye, yaw, 0.6, sun, [0.2, 0.0]);
        let (noon, back) = ([0.0, 1.0, 0.0], std::f32::consts::PI);
        assert!(shows([100.0, 80.0, 300.0], 0.0, noon), "before the camera");
        assert!(!shows([100.0, 80.0, 300.0], back, noon), "behind it");
        assert!(!shows([100.0, 80.0, 300.0], back / 2.0, noon), "to its left");
        assert!(shows([110.0, 80.0, 110.0], back, noon), "about the camera");
        assert!(!shows([100.0, 80.0, 160.0], back, noon));
        assert!(shows([100.0, 80.0, 160.0], back, [0.0, 0.5, -0.86]), "its shadow, the sun in the north");
    }

    /// Each plume is in the lists of the chunks it comes over, and in the
    /// same place has the same numbers, in another scene as well.
    #[test]
    fn plumes_are_listed_where_they_may_come() {
        let fires = |x: u32| HashMap::from([((0, 0), vec![[x, 70, 20, COSY as u32 | OPEN << 8]]), ((3, 1), vec![[56, 70, 20, SIGNAL as u32 | 4 << 8]])]);
        let mut words = vec![7; 5];
        let h = index(&mut words, &fires(8), [8, 4], [160, -64, 0], [0.0; 2]);
        assert_eq!((h.at, &words[..5]), (5, &[7; 5][..]));
        assert!(h.low == 70.0 && h.high > 80.0 && h.high < 150.0, "{h:?}");
        let list = |words: &[u32], cell: usize| {
            let (from, n) = (words[5 + cell * 4] as usize, words[6 + cell * 4] as usize);
            words[from..from + n * 4].chunks(4).map(|c| <[u32; 4]>::try_from(c).unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(list(&words, 0)[0][..3], [8, 70, 20]);
        assert_eq!(list(&words, 11).iter().filter(|p| p[0] == 56).count(), 1);
        assert!(list(&words, 7).iter().all(|p| p[0] != 8), "far from the first");
        // Twice as tall, a signal's in the same place; 4 blocks free above one.
        let cosy = list(&words, 0)[0][3];
        assert_eq!((cosy >> 24, list(&words, 11).iter().find(|p| p[0] == 56).unwrap()[3] >> 24), (OPEN, 4));
        let mut same = vec![7; 5];
        index(&mut same, &HashMap::from([((0, 0), vec![[8, 70, 20, SIGNAL as u32 | OPEN << 8]])]), [8, 4], [160, -64, 0], [0.0; 2]);
        assert!((list(&same, 0)[0][3] >> 16 & 255).abs_diff((cosy >> 16 & 255) * 2) <= 1);
        // The wind takes it over chunks further on.
        let mut blown = vec![7; 5];
        index(&mut blown, &fires(8), [8, 4], [160, -64, 0], [1.0, 0.0]);
        assert!(list(&blown, 2).iter().any(|p| p[0] == 8) && !list(&words, 2).iter().any(|p| p[0] == 8));
        let mut other = vec![7; 5];
        index(&mut other, &fires(24), [8, 4], [144, -64, 0], [0.0; 2]);
        assert_eq!(list(&other, 1).iter().find(|p| p[0] == 24).unwrap()[3], cosy, "the same smoke");
        let mut none = vec![1, 2];
        assert_eq!((index(&mut none, &HashMap::new(), [8, 4], [0; 3], [0.0; 2]), none.len()), (Hearths::default(), 2));
    }
}
