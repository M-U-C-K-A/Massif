//! Points and ways of the smooth trees ([`habit`](super::habit)), in double
//! precision: x to the east, y to the south, z up.

use super::hash3;
use std::cmp::Ordering;

pub(super) type P3 = [f64; 3];
/// A block's place.
pub(super) type Key = (i32, i32, i32);

/// The six blocks that share a face with one, the four at its level first.
pub(super) const FACES: [Key; 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

pub(super) fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(super) fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(super) fn mul(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub(super) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
pub(super) fn dist(a: P3, b: P3) -> f64 {
    len(sub(a, b))
}
/// The way `a` points, one block long; straight up when it points nowhere.
pub(super) fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-6 { mul(a, 1.0 / l) } else { [0.0, 0.0, 1.0] }
}
/// How far (x, y) is from 0, 0.
pub(super) fn flat(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}
pub(super) fn sq(v: f64) -> f64 {
    v * v
}
pub(super) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
/// The point `t` of the way from `a` to `b`.
pub(super) fn lerp3(a: P3, b: P3, t: f64) -> P3 {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}
/// `v` kept between `a` and `b`; `a` when they are the wrong way round.
pub(super) fn cl(v: f64, a: f64, b: f64) -> f64 {
    v.min(b).max(a)
}
/// The way of `round` radians, `rise` radians over the level.
pub(super) fn way(round: f64, rise: f64) -> P3 {
    [round.cos() * rise.cos(), round.sin() * rise.cos(), rise.sin()]
}
/// The order of two measures, to a millionth: whichever of two that are the
/// same comes first is taken, not the one that a machine's last digit makes
/// smaller. A tree is the same on all of them.
pub(super) fn by(a: f64, b: f64) -> Ordering {
    let to = |v: f64| (v * 1e6).round();
    to(a).partial_cmp(&to(b)).unwrap_or(Ordering::Equal)
}

/// Sort places by how much they are wanted, the least number first.
pub(super) fn in_order(spots: &mut [(f64, Key)]) {
    spots.sort_by(|a, b| by(a.0, b.0).then(a.1.cmp(&b.1)));
}

/// The block a point is in.
pub(super) fn cell(v: P3) -> Key {
    (v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32)
}
/// The middle of a block.
pub(super) fn middle(k: Key) -> P3 {
    [k.0 as f64 + 0.5, k.1 as f64 + 0.5, k.2 as f64 + 0.5]
}
/// The point `v` of the block `k`.
pub(super) fn of(k: Key, v: P3) -> P3 {
    add([k.0 as f64, k.1 as f64, k.2 as f64], v)
}
pub(super) fn step(k: Key, d: Key) -> Key {
    (k.0 + d.0, k.1 + d.1, k.2 + d.2)
}
/// The blocks round `k`, up to `by` away along each axis, itself among them.
pub(super) fn around(k: Key, by: i32) -> impl Iterator<Item = Key> {
    (-by..=by).flat_map(move |a| (-by..=by).flat_map(move |b| (-by..=by).map(move |c| step(k, (a, b, c)))))
}

/// A share in [0, 1) for a block, the same whatever order blocks come in.
pub(super) fn chance(k: Key, seed: u64) -> f64 {
    hash3(k.0, k.1, k.2, seed) as f64
}

/// Smooth noise in [0, 1): [`chance`] on the whole lattice, blended between
/// its points.
pub(super) fn noise(x: f64, y: f64, z: f64, seed: u64) -> f64 {
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (sx, sy, sz) = (s(x - x.floor()), s(y - y.floor()), s(z - z.floor()));
    let k = cell([x, y, z]);
    let mut sum = 0.0;
    for (dx, wx) in [(0, 1.0 - sx), (1, sx)] {
        for (dy, wy) in [(0, 1.0 - sy), (1, sy)] {
            for (dz, wz) in [(0, 1.0 - sz), (1, sz)] {
                sum += wx * wy * wz * chance(step(k, (dx, dy, dz)), seed);
            }
        }
    }
    sum
}

/// A bent line of points and half widths (x, y, z, r): from `a`, which it
/// leaves along `da`, to `b`, which it reaches along `db`, its half width
/// going from `ra` to `rb`.
pub(super) fn curve(a: P3, da: P3, b: P3, db: P3, ra: f64, rb: f64) -> Vec<[f64; 4]> {
    const N: usize = 14;
    let l = dist(a, b) * 0.42;
    let (p, q) = (add(a, mul(norm(da), l)), sub(b, mul(norm(db), l)));
    (0..=N)
        .map(|i| {
            let t = i as f64 / N as f64;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let at = |k: usize| w[0] * a[k] + w[1] * p[k] + w[2] * q[k] + w[3] * b[k];
            [at(0), at(1), at(2), lerp(ra, rb, t)]
        })
        .collect()
}

/// The point of a line's `[x, y, z, r]`.
pub(super) fn point(q: &[f64; 4]) -> P3 {
    [q[0], q[1], q[2]]
}
