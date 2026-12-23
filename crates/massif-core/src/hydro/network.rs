//! Where water runs over a relief: the land flooded up from its edges and
//! from the sea, lowest first, every cell draining to the one the flood
//! came from. Rivers run where enough land drains; hollows on their way
//! that are deep enough hold lakes.

use super::course::{self, P};
use super::{Lake, Relief};
use crate::noise::Noise;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

const NONE: u32 = u32::MAX;
const AROUND: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];

/// Where a way found over the land ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Sea,
    /// A pond it ends in, dug for it.
    Pond,
    /// The edge of the land known, or a hollow without a way out.
    Edge,
    /// Another way (its place in the list, always before).
    Joins(u32),
}

/// The way of a river as found: from its source, with the land that drains
/// through each of its points, in square blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub line: Vec<P>,
    pub flow: Vec<f32>,
    pub end: End,
    /// Points it must pass (places in `line`).
    pub pins: Vec<usize>,
}

/// What rivers and lakes are looked for.
#[derive(Debug, Clone, Copy)]
pub struct Search {
    /// The least land that makes a river, in square blocks.
    pub least: f32,
    /// A river that joins another brings at least this share of the
    /// largest's water.
    pub share: f32,
    /// How deep a hollow must be to hold a lake (`INFINITY`: none do).
    pub lake_depth: f32,
    /// The most a lake covers, in square blocks.
    pub lake_most: f32,
    pub sea: Option<f32>,
}

#[derive(PartialEq)]
struct Next {
    h: f32,
    ground: f32,
    seq: u32,
    c: u32,
}

impl Eq for Next {}

impl Ord for Next {
    fn cmp(&self, o: &Self) -> Ordering {
        o.h.total_cmp(&self.h).then(o.ground.total_cmp(&self.ground)).then(o.seq.cmp(&self.seq))
    }
}

impl PartialOrd for Next {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// The rivers and lakes of a relief, a river always after the one it
/// joins. `None` if `stop` said so.
pub fn trace(land: &Relief, what: &Search, stop: &dyn Fn() -> bool) -> Option<(Vec<Way>, Vec<Lake>)> {
    let (w, d) = (land.w, land.d);
    let n = w * d;
    if w < 8 || d < 8 {
        return Some((Vec::new(), Vec::new()));
    }
    let sea = what.sea.unwrap_or(f32::MIN);
    // A breath of noise, so that water crosses flats as it would and not in
    // straight lines; and water already there draws rivers into its bed.
    let noise = Noise::new(0x51ee_7a11);
    let route: Vec<f32> = (0..n)
        .map(|c| {
            let (x, z) = (land.x0 + (c % w) as f32 * land.step, land.z0 + (c / w) as f32 * land.step);
            let held = if land.water.get(c).is_some_and(|l| *l > land.h[c] + 0.3) { 2.5 } else { 0.0 };
            land.h[c] + 0.35 * noise.fbm(x as f64 / 40.0, z as f64 / 40.0, 3, 2.0, 0.5) as f32 - held
        })
        .collect();
    // Off the map, or in the sea.
    let out = |c: usize| route[c].is_nan() || route[c] <= sea;
    let near = |c: usize| {
        let (i, j) = ((c % w) as i32, (c / w) as i32);
        AROUND.iter().map(move |&(a, b)| (i + a, j + b)).filter(move |&(i, j)| i >= 0 && j >= 0 && i < w as i32 && j < d as i32).map(move |(i, j)| j as usize * w + i as usize)
    };
    let mut filled = route.clone();
    let mut to = vec![NONE; n];
    let mut done = vec![false; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    let mut heap = BinaryHeap::new();
    let mut seq = 0;
    for c in 0..n {
        let (i, j) = (c % w, c / w);
        if i == 0 || j == 0 || i == w - 1 || j == d - 1 || out(c) {
            done[c] = true;
            filled[c] = if route[c].is_nan() { sea } else { route[c].max(sea) };
            heap.push(Next { h: filled[c], ground: filled[c], seq, c: c as u32 });
            seq += 1;
        }
    }
    while let Some(Next { h, c, .. }) = heap.pop() {
        order.push(c);
        if order.len().is_multiple_of(65_536) && stop() {
            return None;
        }
        for k in near(c as usize) {
            if !done[k] {
                done[k] = true;
                to[k] = c;
                filled[k] = filled[k].max(h);
                heap.push(Next { h: filled[k], ground: route[k], seq, c: k as u32 });
                seq += 1;
            }
        }
    }
    let cell = land.step * land.step;
    let mut flow = vec![cell; n];
    for &c in order.iter().rev() {
        let r = to[c as usize];
        if r != NONE {
            flow[r as usize] += flow[c as usize];
        }
    }
    let runs = |c: usize| !out(c) && flow[c] >= what.least;

    // Main rivers from their mouths up, each up the way that brings the
    // most; what else comes in is a river of its own that joins it.
    let mut mouths: Vec<usize> = (0..n).filter(|&c| runs(c) && (to[c] == NONE || out(to[c] as usize))).collect();
    mouths.sort_by(|a, b| flow[*b].total_cmp(&flow[*a]).then(a.cmp(b)));
    let most = mouths.first().map_or(1.0, |&c| flow[c]);
    let mut wait: std::collections::VecDeque<(usize, Option<u32>)> = mouths.into_iter().map(|c| (c, None)).collect();
    let mut ways: Vec<Way> = Vec::new();
    let mut on = vec![false; n];
    let place = |c: usize| (land.x0 + (c % w) as f32 * land.step, land.z0 + (c / w) as f32 * land.step);
    while let Some((start, parent)) = wait.pop_front() {
        let id = ways.len() as u32;
        let mut cells = vec![start];
        let mut side: Vec<usize> = Vec::new();
        let mut c = start;
        loop {
            let mut best: Option<usize> = None;
            for k in near(c) {
                if to[k] as usize == c && runs(k) {
                    match best {
                        Some(b) if flow[b] >= flow[k] => side.push(k),
                        Some(b) => {
                            side.push(b);
                            best = Some(k);
                        }
                        None => best = Some(k),
                    }
                }
            }
            let Some(b) = best else { break };
            cells.push(b);
            c = b;
        }
        // A stub that brings little is no river.
        if cells.len() < 5 || cells.len() as f32 * land.step < 40.0 {
            continue;
        }
        for &c in &cells {
            on[c] = true;
        }
        side.retain(|&k| flow[k] >= what.share * most);
        // The larger first, so that the smaller give way to them.
        side.sort_by(|a, b| flow[*b].total_cmp(&flow[*a]).then(a.cmp(b)));
        wait.extend(side.into_iter().map(|k| (k, Some(id))));
        let mut line: Vec<P> = cells.iter().rev().map(|&c| place(c)).collect();
        let mut flows: Vec<f32> = cells.iter().rev().map(|&c| flow[c]).collect();
        let last = to[start];
        if last != NONE {
            line.push(place(last as usize));
            flows.push(flow[start]);
        }
        let end = match parent {
            Some(p) => End::Joins(p),
            None if last != NONE && !route[last as usize].is_nan() && route[last as usize] <= sea => End::Sea,
            None => End::Edge,
        };
        ways.push(Way { line, flow: flows, end, pins: Vec::new() });
    }

    // The hollows rivers run through.
    let mut lakes = Vec::new();
    let mut seen = vec![false; n];
    let hollow = |c: usize| !out(c) && filled[c] > route[c] + 0.05;
    for first in 0..n {
        if what.lake_depth.is_infinite() {
            break;
        }
        if seen[first] || !on[first] || !hollow(first) {
            continue;
        }
        seen[first] = true;
        let mut cells = vec![first];
        let mut k = 0;
        let (mut deep, mut spill) = (0.0f32, f32::MAX);
        while k < cells.len() {
            let c = cells[k];
            k += 1;
            deep = deep.max(filled[c] - route[c]);
            spill = spill.min(filled[c]);
            for m in near(c) {
                if !seen[m] && hollow(m) {
                    seen[m] = true;
                    cells.push(m);
                }
            }
        }
        if deep < what.lake_depth || cells.len() < 6 || spill < sea + 1.0 {
            continue;
        }
        let mut level = spill;
        let keep = ((what.lake_most / cell) as usize).max(1);
        if cells.len() > keep {
            let mut h: Vec<f32> = cells.iter().map(|&c| route[c]).collect();
            level = level.min(*h.select_nth_unstable_by(keep, |a, b| a.total_cmp(b)).1);
        }
        let level = level.floor() as i16;
        cells.retain(|&c| land.h[c] < level as f32);
        if cells.is_empty() {
            continue;
        }
        let (mut a, mut b, mut e, mut f) = (w, d, 0, 0);
        for &c in &cells {
            (a, b, e, f) = (a.min(c % w), b.min(c / w), e.max(c % w), f.max(c / w));
        }
        // A cell more all round: its shore is found on the ground itself.
        let (a, b) = (a.saturating_sub(1), b.saturating_sub(1));
        let (e, f) = ((e + 1).min(w - 1), (f + 1).min(d - 1));
        let (lw, ld) = (e - a + 1, f - b + 1);
        let mut held = vec![false; lw * ld];
        for &c in &cells {
            for m in near(c).chain(std::iter::once(c)) {
                held[(m / w - b) * lw + (m % w - a)] = true;
            }
        }
        let half = 0.5 * land.step;
        lakes.push(Lake { x0: land.x0 + a as f32 * land.step - half, z0: land.z0 + b as f32 * land.step - half, step: land.step, w: lw, d: ld, cells: held, level });
    }
    for way in &mut ways {
        let (line, _) = course::without_loops(&way.line, &[], 0.5 * land.step);
        if line.len() == way.line.len() {
            way.line = line;
        }
    }
    Some((ways, lakes))
}
