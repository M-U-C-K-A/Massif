//! The random numbers of a frame: a scrambled Sobol sequence over the
//! frames, the same for every pixel, turned at each by a tile of blue
//! noise, so that the error left looks like fine grain and filters well.

/// The side of the blue noise's tile.
pub const SIDE: usize = 64;

/// A tile of blue noise by void-and-cluster (Ulichney 1993), 0 to 1.
pub fn blue() -> Vec<f32> {
    const N: usize = SIDE * SIDE;
    // How much a point weighs on those around it, the tile repeating.
    let mut weigh = vec![0f32; N];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = (x.min(SIDE - x) as f32, y.min(SIDE - y) as f32);
            weigh[y * SIDE + x] = (-(dx * dx + dy * dy) / (2.0 * 1.9 * 1.9)).exp();
        }
    }
    let add = |energy: &mut [f32], p: usize, sign: f32| {
        let (px, py) = (p % SIDE, p / SIDE);
        for y in 0..SIDE {
            let row = ((y + SIDE - py) % SIDE) * SIDE;
            for x in 0..SIDE {
                energy[y * SIDE + x] += sign * weigh[row + (x + SIDE - px) % SIDE];
            }
        }
    };
    let pick = |energy: &[f32], on: &[bool], tightest: bool| -> usize {
        let mut best = (usize::MAX, if tightest { f32::MIN } else { f32::MAX });
        for k in 0..N {
            if on[k] == tightest && ((tightest && energy[k] > best.1) || (!tightest && energy[k] < best.1)) {
                best = (k, energy[k]);
            }
        }
        best.0
    };
    let mut on = vec![false; N];
    let mut energy = vec![0f32; N];
    let mut seed = 0x1234_5678u32;
    let first = N / 10;
    let mut count = 0;
    while count < first {
        seed = seed.wrapping_mul(747796405).wrapping_add(2891336453);
        let k = (seed >> 12) as usize % N;
        if !on[k] {
            on[k] = true;
            add(&mut energy, k, 1.0);
            count += 1;
        }
    }
    // The tightest point into the widest gap until they are the same.
    for _ in 0..N {
        let a = pick(&energy, &on, true);
        on[a] = false;
        add(&mut energy, a, -1.0);
        let b = pick(&energy, &on, false);
        on[b] = true;
        add(&mut energy, b, 1.0);
        if a == b {
            break;
        }
    }
    let mut rank = vec![0usize; N];
    let (mut on1, mut energy1) = (on.clone(), energy.clone());
    for r in (0..first).rev() {
        let k = pick(&energy1, &on1, true);
        on1[k] = false;
        add(&mut energy1, k, -1.0);
        rank[k] = r;
    }
    for r in first..N {
        let k = pick(&energy, &on, false);
        on[k] = true;
        add(&mut energy, k, 1.0);
        rank[k] = r;
    }
    rank.iter().map(|&r| (r as f32 + 0.5) / N as f32).collect()
}

fn mix(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

/// Owen's scrambling of x's bits, by a hash (Burley 2020).
fn scramble(x: u32, seed: u32) -> u32 {
    let mut x = x.reverse_bits();
    x ^= x.wrapping_mul(0x3d20adea);
    x = x.wrapping_add(seed);
    x = x.wrapping_mul((seed >> 16) | 1);
    x ^= x.wrapping_mul(0x05526c56);
    x ^= x.wrapping_mul(0x53a22864);
    x.reverse_bits()
}

/// The `k`th pair's point at step `n`: of a Sobol sequence of its own.
pub fn point(n: u32, k: u32) -> [f32; 2] {
    let i = scramble(n, mix(k.wrapping_mul(0x9e3779b9) ^ 0x51633e2d));
    let x = i.reverse_bits();
    let (mut y, mut v, mut b) = (0u32, 1u32 << 31, i);
    while b != 0 {
        if b & 1 == 1 {
            y ^= v;
        }
        v ^= v >> 1;
        b >>= 1;
    }
    let out = |v: u32, d: u32| (scramble(v, mix(k * 2 + d + 1)) >> 8) as f32 / 16777216.0;
    [out(x, 0), out(y, 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_points_fill_the_square_evenly() {
        for k in [0, 3, 17] {
            // 256 points: one in each of 16 × 16 squares.
            let mut seen = [0; 256];
            for n in 0..256 {
                let [x, y] = point(n, k);
                seen[(y * 16.0) as usize * 16 + (x * 16.0) as usize] += 1;
            }
            assert!(seen.iter().all(|&c| c == 1), "pair {k}: {seen:?}");
        }
    }

    #[test]
    fn neighbours_in_the_blue_noise_differ() {
        let b = blue();
        let mut near = 0.0;
        for y in 0..SIDE {
            for x in 0..SIDE {
                near += (b[y * SIDE + x] - b[y * SIDE + (x + 1) % SIDE]).abs();
            }
        }
        near /= (SIDE * SIDE) as f32;
        // White noise: a third.
        assert!(near > 0.38, "{near}");
        let mean: f32 = b.iter().sum::<f32>() / b.len() as f32;
        assert!((mean - 0.5).abs() < 1e-3);
    }
}
