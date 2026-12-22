//! Work that follows the water over a relief, on every core, the same to
//! the bit as sample after sample in order:
//!
//! - [`flood`]: the hollows filled to where they spill;
//! - [`Way::down`]: each sample worked out after those draining to it (the
//!   area drained, what the water carries);
//! - [`Way::up`]: each sample worked out after the one it drains to (beds
//!   cut towards their receiver's new height).
//!
//! What a sample gives depends on its neighbours along the water's way
//! only, so any order that keeps those in turn gives the same: the samples
//! of one river wait for each other, those of the next valley do not. Sums
//! are taken by the sample that receives, over the samples draining to it
//! in the order one core met them, so that rounding is the same too.

use super::common::{NB, NONE, neighbour, rand01};
use super::flow;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

/// Samples that several cores read and write, each written by one at a
/// time.
#[derive(Clone, Copy)]
pub(super) struct Cells<'a>(&'a [AtomicU32]);

impl<'a> Cells<'a> {
    pub fn of(v: &'a mut [f32]) -> Self {
        // Sound: an AtomicU32 is as large and as aligned as an f32, any bits
        // are both, and the borrow is ours alone for as long as `'a`.
        Self(unsafe { &*(std::ptr::from_mut(v) as *const [AtomicU32]) })
    }

    #[inline(always)]
    pub fn get(&self, k: usize) -> f32 {
        f32::from_bits(self.0[k].load(Ordering::Relaxed))
    }

    #[inline(always)]
    pub fn set(&self, k: usize, v: f32) {
        self.0[k].store(v.to_bits(), Ordering::Relaxed);
    }
}

/// Samples a side of the squares [`flood`] works by.
const TILE: usize = 128;

/// The filled surface of `h` (`n` a side): hollows filled to where they
/// spill, each sample a little above the one it was reached from (`eps`,
/// varied by the seed), so that water crosses flats and lakes (priority
/// flood, Barnes et al. 2014).
///
/// A sample's level is the lowest over all ways out, each step of a way up
/// to the sample's own height or a little over the last: one surface,
/// whatever the order it is found in. So the grid is flooded by squares,
/// each from its outlets and from what its neighbours have found so far,
/// again when they find lower, until none does.
pub(super) fn flood(h: &[f32], n: usize, base: f32, eps: f32, seed: u32) -> Vec<f32> {
    let mut filled = vec![f32::MAX; n * n];
    let w = Cells::of(&mut filled);
    let across = n.div_ceil(TILE);
    // Whether a square has something new around it, and whether it was
    // never flooded.
    let stirred: Vec<AtomicBool> = (0..across * across).map(|_| AtomicBool::new(true)).collect();
    let mut first = true;
    loop {
        let now: Vec<usize> = (0..across * across).filter(|&t| stirred[t].swap(false, Ordering::Relaxed)).collect();
        if now.is_empty() {
            break;
        }
        now.into_par_iter().with_max_len(1).for_each_init(Vec::new, |heap, t| flood_square(h, w, n, (t % across, t / across), across, base, eps, seed, first.then_some(First::Outlets), heap, &stirred));
        first = false;
    }
    filled
}

/// The level each sample of a flood is at.
trait Levels: Copy {
    fn get(self, k: usize) -> f32;
    /// Sample `k` lowered to `v`, reached from sample `from`.
    fn lower(self, k: usize, v: f32, from: usize);
}

impl Levels for Cells<'_> {
    #[inline(always)]
    fn get(self, k: usize) -> f32 {
        Cells::get(&self, k)
    }

    #[inline(always)]
    fn lower(self, k: usize, v: f32, _: usize) {
        self.set(k, v);
    }
}

/// Levels (their bits, the upper half) and how many samples each has come
/// through from the level it was reached from (the lower half).
#[derive(Clone, Copy)]
struct Counted<'a> {
    cells: &'a [AtomicU64],
    most: u32,
    /// Set once a way is longer than `most`.
    over: &'a AtomicBool,
}

impl Levels for Counted<'_> {
    #[inline(always)]
    fn get(self, k: usize) -> f32 {
        f32::from_bits((self.cells[k].load(Ordering::Relaxed) >> 32) as u32)
    }

    #[inline(always)]
    fn lower(self, k: usize, v: f32, from: usize) {
        let steps = self.cells[from].load(Ordering::Relaxed) as u32 + 1;
        if steps > self.most {
            self.over.store(true, Ordering::Relaxed);
        }
        self.cells[k].store((v.to_bits() as u64) << 32 | steps as u64, Ordering::Relaxed);
    }
}

/// Where lowering `from` (at or above the flood everywhere, the relief's
/// height at the outlets) step by step comes to rest, each step lowering
/// every sample at once to a little over its lowest neighbour
/// ([`flow::fill`]): the same surface found as [`flood`] finds it. `None`
/// when that could take more than `most` steps, or when `cancel` says to
/// stop: a sample's level after so many steps is the lowest over the ways
/// that long, so it has come to rest when the way it was found by is no
/// longer.
#[allow(clippy::too_many_arguments)]
pub(super) fn rest(h: &[f32], from: &[f32], n: usize, sea: f32, eps: f32, seed: u32, most: u32, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<f32>> {
    let cells: Vec<AtomicU64> = from.par_iter().map(|v| AtomicU64::new((v.to_bits() as u64) << 32)).collect();
    let over = AtomicBool::new(false);
    let w = Counted { cells: &cells, most, over: &over };
    let across = n.div_ceil(TILE);
    let stirred: Vec<AtomicBool> = (0..across * across).map(|_| AtomicBool::new(true)).collect();
    let mut first = true;
    loop {
        let now: Vec<usize> = (0..across * across).filter(|&t| stirred[t].swap(false, Ordering::Relaxed)).collect();
        if now.is_empty() {
            break;
        }
        now.into_par_iter().with_max_len(1).for_each_init(Vec::new, |heap, t| {
            if !over.load(Ordering::Relaxed) && !cancel() {
                flood_square(h, w, n, (t % across, t / across), across, sea, eps, seed, first.then_some(First::Around), heap, &stirred);
            }
        });
        if over.load(Ordering::Relaxed) || cancel() {
            return None;
        }
        first = false;
    }
    Some(cells.into_par_iter().map(|c| f32::from_bits((c.into_inner() >> 32) as u32)).collect())
}

/// Where a square's first flood starts from.
#[derive(Clone, Copy, PartialEq)]
enum First {
    /// Its outlets.
    Outlets,
    /// Whatever lies around each of its samples: they have levels already.
    Around,
}

/// Floods square `(tx, tz)` from what is known on it and around it.
#[allow(clippy::too_many_arguments)]
fn flood_square<L: Levels>(h: &[f32], w: L, n: usize, (tx, tz): (usize, usize), across: usize, base: f32, eps: f32, seed: u32, first: Option<First>, kept: &mut Vec<std::cmp::Reverse<u64>>, stirred: &[AtomicBool]) {
    use std::cmp::Reverse;
    let (x0, z0) = (tx * TILE, tz * TILE);
    let (x1, z1) = ((x0 + TILE).min(n), (z0 + TILE).min(n));
    let key = |v: f32, k: usize| Reverse(((flow::ord(v) as u64) << 32) | k as u64);
    // The level of sample `j` reached from one at level `from`.
    let reached = |j: usize, from: f32| h[j].max(from + eps * (0.25 + 1.5 * rand01((j % n) as u32, (j / n) as u32, seed)));
    let mut heap = std::collections::BinaryHeap::from(std::mem::take(kept));
    // The sides of the square whose samples were lowered.
    let mut lowered = [false; 8];
    let mut lower = |k: usize, v: f32, from: usize| {
        w.lower(k, v, from);
        let (x, z) = (k % n, k / n);
        let (west, east, north, south) = (x == x0, x + 1 == x1, z == z0, z + 1 == z1);
        if west || east || north || south {
            let on = [west && north, north, north && east, west, east, south && west, south, south && east];
            lowered.iter_mut().zip(on).for_each(|(l, on)| *l |= on);
        }
    };
    if first == Some(First::Outlets) {
        for z in z0..z1 {
            for x in x0..x1 {
                let k = z * n + x;
                if flow::outlet(h, x, z, n, base) {
                    lower(k, h[k], k);
                    heap.push(key(h[k], k));
                }
            }
        }
    }
    // A sample from its neighbours: those in the squares around, or all.
    let mut from_around = |x: usize, z: usize, all: bool| {
        let k = z * n + x;
        let (mut from, mut by) = (f32::MAX, k);
        for d in 0..8 {
            if let Some(j) = neighbour(x, z, n, d)
                && (all || !(x0..x1).contains(&(j % n)) || !(z0..z1).contains(&(j / n)))
                && w.get(j) < from
            {
                (from, by) = (w.get(j), j);
            }
        }
        let was = w.get(k);
        if from < was {
            let v = reached(k, from);
            if v < was {
                lower(k, v, by);
                heap.push(key(v, k));
            }
        }
    };
    if first == Some(First::Around) {
        for z in z0..z1 {
            for x in x0..x1 {
                from_around(x, z, true);
            }
        }
    } else {
        for x in x0..x1 {
            from_around(x, z0, false);
            from_around(x, z1 - 1, false);
        }
        for z in z0..z1 {
            from_around(x0, z, false);
            from_around(x1 - 1, z, false);
        }
    }
    while let Some(Reverse(top)) = heap.pop() {
        let k = (top & u32::MAX as u64) as usize;
        let level = flow::unord((top >> 32) as u32);
        // Lowered again since.
        if level > w.get(k) {
            continue;
        }
        let (x, z) = (k % n, k / n);
        for (dx, dz) in NB {
            let (nx, nz) = ((x as i32 + dx) as usize, (z as i32 + dz) as usize);
            if nx < x0 || nz < z0 || nx >= x1 || nz >= z1 {
                continue;
            }
            let j = nz * n + nx;
            let was = w.get(j);
            // Never under where it is reached from.
            if was <= level {
                continue;
            }
            let v = reached(j, level);
            if v < was {
                lower(j, v, k);
                heap.push(key(v, j));
            }
        }
    }
    *kept = heap.into_vec();
    for (d, (dx, dz)) in NB.into_iter().enumerate() {
        let (sx, sz) = (tx as i32 + dx, tz as i32 + dz);
        if lowered[d] && sx >= 0 && sz >= 0 && sx < across as i32 && sz < across as i32 {
            stirred[sz as usize * across + sx as usize].store(true, Ordering::Relaxed);
        }
    }
}

/// What each sample's `values` and those of all the samples whose water
/// passes through it come to, `add`ed in any order (whole numbers).
pub(super) fn gathered(rcv: &[u32], n: usize, values: Vec<u32>, add: impl Fn(&AtomicU32, u32) + Sync) -> Vec<u32> {
    let cells: Vec<AtomicU32> = values.into_iter().map(AtomicU32::new).collect();
    Way::new(rcv, n).down(|_, _| false, |k| {
        if rcv[k] != NONE {
            add(&cells[rcv[k] as usize], cells[k].load(Ordering::Relaxed));
        }
    });
    cells.into_iter().map(AtomicU32::into_inner).collect()
}

/// The water's way over a grid `n` samples a side: where each sample's
/// goes ([`NONE`]: nowhere).
pub(super) struct Way<'a> {
    pub rcv: &'a [u32],
    pub n: usize,
    /// Which of each sample's neighbours drain to it: a bit each, in the
    /// order of [`NB`].
    above: Vec<u8>,
    /// How far each neighbour is in the grid.
    apart: [isize; 8],
}

impl<'a> Way<'a> {
    pub fn new(rcv: &'a [u32], n: usize) -> Self {
        let apart = NB.map(|(dx, dz)| dz as isize * n as isize + dx as isize);
        let mut above = vec![0u8; n * n];
        above.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            if n > 2 && z > 0 && z + 1 < n {
                for (d, &by) in apart.iter().enumerate() {
                    let first = z * n + 1;
                    let from = &rcv[(first as isize + by) as usize..][..n - 2];
                    for (i, (bits, &r)) in row[1..n - 1].iter_mut().zip(from).enumerate() {
                        *bits |= ((r == (first + i) as u32) as u8) << d;
                    }
                }
            }
            for x in (0..n).step_by(if n > 2 && z > 0 && z + 1 < n { n - 1 } else { 1 }) {
                let k = z * n + x;
                row[x] = (0..8).filter(|&d| neighbour(x, z, n, d).is_some_and(|j| rcv[j] == k as u32)).fold(0, |bits, d| bits | 1 << d);
            }
        });
        Self { rcv, n, above, apart }
    }

    /// The samples draining to `k`, the last of the grid first.
    #[inline(always)]
    pub fn donors(&self, k: usize) -> impl Iterator<Item = usize> {
        let (mut bits, apart) = (self.above[k], self.apart);
        std::iter::from_fn(move || {
            let d = 7u32.checked_sub(bits.leading_zeros())?;
            bits &= !(1 << d);
            Some((k as isize + apart[d as usize]) as usize)
        })
    }

    /// The samples draining to `k` by falling `rank`.
    pub fn donors_by(&self, k: usize, rank: impl Fn(usize) -> u64) -> impl Iterator<Item = usize> {
        let mut found = [(0u64, 0usize); 8];
        let mut len = 0;
        for j in self.donors(k) {
            found[len] = (rank(j), j);
            len += 1;
        }
        found[..len].sort_unstable_by(|a, b| b.cmp(a));
        found.into_iter().take(len).map(|f| f.1)
    }

    /// `each` for every sample, those draining to it before it. A way
    /// `late` says of (from a sample, to the one it drains to) is taken the
    /// other way round: the sample after the one it drains to.
    pub fn down(&self, late: impl Fn(usize, usize) -> bool + Sync, each: impl Fn(usize) + Sync) {
        let n = self.n;
        // How many samples each still waits for.
        let waits: Vec<AtomicU8> = (0..n * n)
            .into_par_iter()
            .map(|k| {
                let above = self.donors(k).filter(|&j| !late(j, k)).count();
                let r = self.rcv[k];
                AtomicU8::new((above + (r != NONE && late(k, r as usize)) as usize) as u8)
            })
            .collect();
        // Told apart before any is counted down: a sample whose count comes
        // to nothing is taken by whoever brought it there.
        let sources: Vec<Vec<u32>> = waits.par_chunks(n).enumerate().map(|(z, row)| row.iter().enumerate().filter(|(_, w)| w.load(Ordering::Relaxed) == 0).map(|(x, _)| (z * n + x) as u32).collect()).collect();
        sources.into_par_iter().for_each(|mut ready| {
            while let Some(k) = ready.pop() {
                let k = k as usize;
                each(k);
                let mut done = |j: usize| {
                    if waits[j].fetch_sub(1, Ordering::AcqRel) == 1 {
                        ready.push(j as u32);
                    }
                };
                self.donors(k).filter(|&j| late(j, k)).for_each(&mut done);
                let r = self.rcv[k];
                if r != NONE && !late(k, r as usize) {
                    done(r as usize);
                }
            }
        });
    }

    /// `each` for every sample, the one it drains to before it, unless
    /// `late` says that way counts for nothing.
    pub fn up(&self, late: impl Fn(usize, usize) -> bool + Sync, each: impl Fn(usize) + Sync) {
        let n = self.n;
        rayon::scope(|s| {
            for z in 0..n {
                let climb = Climb { way: self, late: &late, each: &each };
                s.spawn(move |s| {
                    let mouths = (z * n..(z + 1) * n).filter(|&k| self.rcv[k] == NONE || (climb.late)(k, self.rcv[k] as usize)).map(|k| k as u32).collect();
                    climb.from(s, mouths);
                });
            }
        });
    }
}

/// [`Way::up`]'s walk up the rivers.
struct Climb<'a, L, E> {
    way: &'a Way<'a>,
    late: &'a L,
    each: &'a E,
}

impl<L, E> Clone for Climb<'_, L, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L, E> Copy for Climb<'_, L, E> {}

impl<'a, L: Fn(usize, usize) -> bool + Sync, E: Fn(usize) + Sync> Climb<'a, L, E> {
    fn from<'s>(self, s: &rayon::Scope<'s>, mut next: Vec<u32>)
    where
        'a: 's,
    {
        let mut walked = 0;
        while let Some(k) = next.pop() {
            let k = k as usize;
            (self.each)(k);
            next.extend(self.way.donors(k).filter(|&j| !(self.late)(j, k)).map(|j| j as u32));
            walked += 1;
            // A river's worth done: half of what is left for another core,
            // the half nearest the mouths, with the most above it.
            if walked >= 4096 && next.len() >= 2 {
                walked = 0;
                let rest = next.split_off(next.len() / 2);
                let share = std::mem::replace(&mut next, rest);
                s.spawn(move |s| self.from(s, share));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noise::Fbm;

    /// The flood as one core does it over the whole grid at once.
    fn flood_in_one(h: &[f32], n: usize, base: f32, eps: f32, seed: u32) -> Vec<f32> {
        use std::cmp::Reverse;
        let mut w = vec![f32::MAX; n * n];
        let mut heap = std::collections::BinaryHeap::new();
        for k in 0..n * n {
            if flow::outlet(h, k % n, k / n, n, base) {
                w[k] = h[k];
                heap.push(Reverse((flow::ord(h[k]), k as u32)));
            }
        }
        while let Some(Reverse((_, k))) = heap.pop() {
            let k = k as usize;
            for d in 0..8 {
                if let Some(j) = neighbour(k % n, k / n, n, d)
                    && w[j] == f32::MAX
                {
                    w[j] = h[j].max(w[k] + eps * (0.25 + 1.5 * rand01((j % n) as u32, (j / n) as u32, seed)));
                    heap.push(Reverse((flow::ord(w[j]), j as u32)));
                }
            }
        }
        w
    }

    fn relief(n: usize, seed: u32) -> Vec<f32> {
        let f = Fbm::down_to(n as f64 / 3.0, 3.0, 0.55, seed);
        (0..n * n).map(|k| 60.0 * f.at((k % n) as f64, (k / n) as f64)).collect()
    }

    #[test]
    fn the_flood_by_squares_is_the_flood() {
        for (n, base, seed) in [(97, f32::MIN, 1), (128, -20.0, 2), (400, -30.0, 3), (513, f32::MIN, 4)] {
            let mut h = relief(n, seed);
            // A wide flat hollow, and a plateau.
            for (k, v) in h.iter_mut().enumerate() {
                if (n / 4..3 * n / 4).contains(&(k % n)) && (n / 4..n / 2).contains(&(k / n)) {
                    *v = -10.0;
                }
                *v = v.min(25.0);
            }
            let (a, b) = (flood(&h, n, base, 1e-3, seed), flood_in_one(&h, n, base, 1e-3, seed));
            assert!(a.iter().zip(&b).all(|(a, b)| a.to_bits() == b.to_bits()), "{n} a side");
        }
    }

    /// Down and up a way whose samples were ranked by an older relief, as
    /// one core goes through them by rank.
    #[test]
    fn ways_go_as_one_core_would() {
        let n = 300;
        let h = relief(n, 7);
        let rcv = flow::receivers(&h, &flood(&h, n, f32::MIN, 1e-3, 7), n, f32::MIN, 7);
        let old: Vec<f32> = h.iter().zip(relief(n, 8)).map(|(a, b)| a + 0.1 * b).collect();
        let rank = |k: usize| ((flow::ord(old[k]) as u64) << 32) | k as u64;
        let mut order: Vec<usize> = (0..n * n).collect();
        order.sort_by_key(|&k| rank(k));
        let late = |k: usize, r: usize| rank(k) < rank(r);
        assert!((0..n * n).any(|k| rcv[k] != NONE && late(k, rcv[k] as usize)));
        let way = Way::new(&rcv, n);
        // Down: each takes a third of what the samples before it hold, and
        // reads what the one it drains to holds then.
        let mut one = h.clone();
        for &k in order.iter().rev() {
            let near: f32 = way.donors_by(k, rank).filter(|&j| !late(j, k)).fold(0.0, |s, j| s + one[j] / 3.0);
            let to = if rcv[k] == NONE { 1.0 } else { one[rcv[k] as usize] };
            one[k] = 0.3 * one[k] + near + 0.01 * to;
        }
        let mut many = h.clone();
        let m = Cells::of(&mut many);
        way.down(late, |k| {
            let near: f32 = way.donors_by(k, rank).filter(|&j| !late(j, k)).fold(0.0, |s, j| s + m.get(j) / 3.0);
            let to = if rcv[k] == NONE { 1.0 } else { m.get(rcv[k] as usize) };
            m.set(k, 0.3 * m.get(k) + near + 0.01 * to);
        });
        assert!(one.iter().zip(&many).all(|(a, b)| a.to_bits() == b.to_bits()), "down");
        // Up: each halfway to the one it drains to.
        let mut one = h.clone();
        for &k in &order {
            if rcv[k] != NONE {
                one[k] = 0.5 * (one[k] + one[rcv[k] as usize]);
            }
        }
        let mut many = h.clone();
        let m = Cells::of(&mut many);
        way.up(late, |k| {
            if rcv[k] != NONE {
                let r = rcv[k] as usize;
                m.set(k, 0.5 * (m.get(k) + if late(k, r) { h[r] } else { m.get(r) }));
            }
        });
        assert!(one.iter().zip(&many).all(|(a, b)| a.to_bits() == b.to_bits()), "up");
    }
}
