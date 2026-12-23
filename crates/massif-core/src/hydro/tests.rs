//! What must hold for every river, over many lands.

use super::lay::{Bed, Column, lay};
use super::network::Search;
use super::shape::Net;
use super::*;
use crate::noise::Noise;

const N: usize = 640;

/// A land that goes down from a range to the sea, seeded.
fn land(seed: u64) -> Vec<f32> {
    let noise = Noise::new(seed);
    let tall = 30.0 + (seed % 5) as f64 * 28.0;
    (0..N * N)
        .map(|c| {
            let (x, z) = ((c % N) as f64, (c / N) as f64);
            let t = x / N as f64;
            let rough = noise.ridged(x / 260.0, z / 260.0, 5, 2.0, 0.5) * tall * (t - 0.15).max(0.0) * 1.4;
            (56.0 + 34.0 * t + rough + 7.0 * noise.fbm(x / 90.0, z / 90.0, 4, 2.0, 0.5)) as f32
        })
        .collect()
}

fn of(h: &[f32]) -> Relief<'_> {
    Relief { w: N, d: N, x0: 0.0, z0: 0.0, step: 1.0, h, water: &[] }
}

const SEA: f32 = 63.0;

fn search() -> Search {
    Search { least: 14_000.0, share: 1.0 / 40.0, lake_depth: 5.0, lake_most: 9_000.0, sea: Some(SEA) }
}

fn style(seed: u64) -> Style {
    Style { width: 14.0, depth: 4.0, bends: 0.7, delta: 0.6, sea: Some(SEA), seed, ..Style::default() }
}

fn top(h: f32) -> i32 {
    (h + 0.5).floor() as i32
}

/// The surface of the water over a column, the sea's too.
fn surface(c: &Column) -> Option<i32> {
    let t = top(c.h);
    if c.water != DRY { (c.water as i32 > t).then_some(c.water as i32) } else { (t < SEA as i32).then_some(SEA as i32) }
}

fn made(seed: u64) -> (Vec<f32>, Net, Vec<Column>) {
    let h = land(seed);
    let net = rivers(&of(&h), &search(), &style(seed), &|| false).unwrap();
    let cols = lay(&Bed::new(&net), &of(&h), (0, 0, N, N));
    (h, net, cols)
}

#[test]
fn water_goes_down_and_never_leaks() {
    let (mut count, mut wet_all, mut falls) = (0, 0, 0);
    for seed in 0..40u64 {
        let (h, net, cols) = made(seed);
        count += net.rivers.len();
        for (id, r) in net.rivers.iter().enumerate() {
            for w in r.knots.windows(2) {
                assert!(w[1].level <= w[0].level, "seed {seed}, river {id}: water rises from {} to {} at {:?}", w[0].level, w[1].level, (w[1].x, w[1].z));
            }
            let line: Vec<_> = r.knots.iter().map(|k| (k.x, k.z)).collect();
            assert!(!course::crosses(&line), "seed {seed}, river {id} crosses itself");
            // Under water all along, bars and boulders aside.
            let inside: Vec<_> = r.knots.iter().filter(|k| k.x >= 0.0 && k.z >= 0.0 && k.x < N as f32 - 0.5 && k.z < N as f32 - 0.5).collect();
            let dry = inside.iter().filter(|k| surface(&cols[k.z.round() as usize * N + k.x.round() as usize]).is_none()).count();
            assert!(dry * 5 <= inside.len(), "seed {seed}, river {id}: {dry} of {} points dry: {:?}", inside.len(), inside.iter().filter(|k| surface(&cols[k.z.round() as usize * N + k.x.round() as usize]).is_none()).step_by(6).map(|k| (k.x, k.z, k.half, k.level, k.under, k.braids, cols[k.z.round() as usize * N + k.x.round() as usize].h, h[k.z.round() as usize * N + k.x.round() as usize])).collect::<Vec<_>>());
        }
        let drops: Vec<_> = net.rivers.iter().flat_map(|r| r.knots.iter().enumerate().filter(|(k, a)| r.knots[*k..].iter().take_while(|b| b.s < a.s + 8.0).any(|b| a.level > b.level + 1)).map(|(_, a)| *a)).collect();
        for c in 0..N * N {
            let (i, j) = (c % N, c / N);
            if i == 0 || j == 0 || i == N - 1 || j == N - 1 {
                continue;
            }
            let Some(s) = surface(&cols[c]) else {
                continue;
            };
            wet_all += 1;
            for o in [c - 1, c + 1, c - N, c + N] {
                match surface(&cols[o]) {
                    None => assert!(top(cols[o].h) >= s, "seed {seed}: water at {s} leaks at {:?} over ground at {} (was {})", (i, j), cols[o].h, h[o]),
                    Some(l) if l < s - 1 => {
                        falls += 1;
                        assert!(drops.iter().any(|d| (d.x - i as f32).hypot(d.z - j as f32) < d.half * 2.5 + 14.0), "seed {seed}: water at {s} beside water at {l} at {:?}, no fall: {:?}", (i, j), net.rivers.iter().enumerate().flat_map(|(r, v)| v.knots.iter().filter(|k| (k.x - i as f32).hypot(k.z - j as f32) < 24.0).step_by(3).map(move |k| (r, k.x, k.z, k.half, k.level, k.under))).collect::<Vec<_>>());
                    }
                    _ => {}
                }
            }
        }
    }
    println!("{count} rivers, {wet_all} columns of water, {falls} sides of falls");
    assert!(count > 60, "{count} rivers over 40 lands");
}

#[test]
fn any_part_is_the_same_as_the_whole() {
    let (h, net, cols) = made(7);
    let bed = Bed::new(&net);
    for (i, j, w, d) in [(0, 0, 128, 128), (128, 256, 128, 128), (77, 301, 200, 90), (512, 512, 128, 128)] {
        let part = lay(&bed, &of(&h), (i, j, w, d));
        for k in 0..w * d {
            assert_eq!(part[k], cols[(j + k / w) * N + i + k % w], "at {:?}", (i + k % w, j + k / w));
        }
    }
}

#[test]
fn land_away_from_rivers_is_left_alone() {
    for seed in 0..6 {
        let (h, net, cols) = made(seed);
        for c in (0..N * N).filter(|&c| cols[c].h != h[c]) {
            let (x, z) = ((c % N) as f32, (c / N) as f32);
            let near = net.rivers.iter().flat_map(|r| &r.knots).any(|k| (k.x - x).hypot(k.z - z) < 4.5 * k.half + 60.0);
            assert!(near || net.lakes.iter().any(|l| l.holds(x + 1.0, z) || l.holds(x - 1.0, z) || l.holds(x, z + 1.0) || l.holds(x, z - 1.0)), "seed {seed}: {:?} changed away from the rivers, {} for {}", (x, z), cols[c].h, h[c]);
        }
    }
}

#[test]
fn the_same_seed_gives_the_same_rivers() {
    assert_eq!(made(3).1, made(3).1);
}
