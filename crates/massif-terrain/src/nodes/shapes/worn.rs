//! The nodes made with [`super::forms`]: landforms with their drainage
//! already in them. Each form is made on a square of its own, as fine as
//! the level asks (1,024 samples a side at most), then read where the
//! terrain's samples lie, rock and scree laid over it down to the block.
//! Levels finer than the simulations' read the same form again.

use super::forms::{self, Along, Dress, MountainStyle, Peak, Trough};
use super::land::{self, Land};
use super::{Warp, mountains, smoothstep, valleys};
use crate::geom::Curve;
use crate::kernel::{Ctx, Grid};
use crate::params::Point;
use crate::registry::{Choice, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Section, Unit};
use crate::space::Rect;
use rayon::prelude::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);
type Outs = Option<Vec<Vec<f32>>>;

/// The most samples a side a form is made on; what is finer is laid over.
const FINEST: f64 = 1024.0;
/// How far past the terrain's edges a form that covers it is made, a share
/// of its side: what lies about the edges drains off them.
const MARGIN: f64 = 0.075;

const ROUGHNESS: ParamSpec = ParamSpec::float("roughness", "Roughness", Unit::Ratio, 0.5, 0.0, 1.0, "How much rock and scree the slopes carry: ribs and chutes on the steep ones, small relief elsewhere.").section(Section::Detail);

/// The forms made last, by what they were made from: the levels and windows
/// of one terrain, and a height changed, take the same one.
fn kept(key: String, make: impl FnOnce() -> Option<Land>) -> Option<Arc<Land>> {
    static KEPT: Mutex<VecDeque<(String, Arc<Land>)>> = Mutex::new(VecDeque::new());
    // 64 forms of the finest: more than a graph holds, or each window of a
    // terrain would make them all again.
    const MOST: usize = 256 << 20;
    let size = |l: &Land| (l.h.len() + l.area.len()) * size_of::<f32>();
    let find = |list: &mut VecDeque<(String, Arc<Land>)>| {
        let i = list.iter().position(|(k, _)| *k == key)?;
        let e = list.remove(i)?;
        let land = e.1.clone();
        list.push_back(e);
        Some(land)
    };
    if let Some(l) = find(&mut KEPT.lock().expect("lock")) {
        return Some(l);
    }
    // Made without the lock: making it runs on every core, and one of them
    // may come here for another form meanwhile.
    let land = Arc::new(make()?);
    let mut list = KEPT.lock().expect("lock");
    if let Some(l) = find(&mut list) {
        return Some(l);
    }
    list.push_back((key, land.clone()));
    let mut held: usize = list.iter().map(|(_, l)| size(l)).sum();
    while held > MOST && list.len() > 1 {
        held -= list.pop_front().map_or(0, |(_, l)| size(&l));
    }
    Some(land)
}

/// `land` without what each sample drains, for a node that gives none.
fn bare(land: Land) -> Land {
    Land { area: Vec::new(), ..land }
}

/// The samples a side for a form `side` blocks wide at `ctx`'s level.
fn fine(ctx: &Ctx, side: f64) -> usize {
    // A quarter over a power of two is not worth four times the work: a
    // viewer's coarse pass, while a slider is dragged, stays quick.
    land::side_for((side / ctx.spacing() * 0.8).clamp(64.0, FINEST).ceil() as usize)
}

/// A form lying on the terrain: the square's corner and side in blocks, and
/// how many blocks one of its heights is.
struct Laid {
    land: Arc<Land>,
    x: f64,
    z: f64,
    side: f64,
    k: f32,
}

impl Laid {
    fn cell(&self) -> f64 {
        self.side / self.land.n as f64
    }

    /// The height at a place, 0 outside the square.
    fn at(&self, x: f64, z: f64) -> f32 {
        let (u, v) = ((x - self.x) / self.side, (z - self.z) / self.side);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return 0.0;
        }
        let n = self.land.n as f64;
        land::bicubic(&self.land.h, self.land.n, u * n - 0.5, v * n - 0.5) * self.k
    }

    /// The slope at a place, over `e` blocks either way.
    fn slope(&self, x: f64, z: f64, e: f64) -> (f32, f32) {
        let d = 1.0 / (2.0 * e) as f32;
        ((self.at(x + e, z) - self.at(x - e, z)) * d, (self.at(x, z + e) - self.at(x, z - e)) * d)
    }
}

/// Each sample of `ctx.rect`, row by row on every core: `f` gives its
/// values, `N` of them, from its index and its place in blocks.
fn fill<const N: usize>(ctx: &Ctx, f: impl Fn(usize, f64, f64) -> [f32; N] + Sync) -> Vec<Vec<f32>> {
    let w = ctx.rect.w as usize;
    let all: Vec<[f32; N]> = (0..ctx.rect.area())
        .into_par_iter()
        .with_min_len(w.max(1))
        .map(|k| {
            let (x, z) = ctx.world(ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32);
            f(k, x, z)
        })
        .collect();
    (0..N).map(|i| all.iter().map(|v| v[i]).collect()).collect()
}

/// How much of its rock and scree a form `high` blocks tall carries: a low
/// one less, one of no height none.
fn stands(high: f32) -> f32 {
    (high / 24.0).clamp(0.0, 1.0)
}

fn dress(ctx: &Ctx, cell: f64, rough: f32) -> Dress {
    Dress::new(cell, (2.0 * ctx.spacing()).max(2.0), rough * 2.0, ctx.seed ^ 0x2f)
}

// ------------------------------------------------------------- mountain --

/// Version 3: the drainage comes first and the mountain follows from it.
/// Its ridges branch, its valleys join on their way down, ice hollows the
/// Alpine one. The Strata one is version 2's still.
pub static MOUNTAIN_3: NodeSpec = NodeSpec {
    version: 3,
    summary: "One mountain in the middle of the terrain, as water wore it: ridges that branch down from the summit, valleys that join between them.",
    help: "Scale is how wide the mountain is at its foot, Height how high its summit rises; Style gives it its character and Bulk how massive it is. Its valleys are made with it: every slope drains to its foot, so that it needs no erosion after. It stands in the middle of the terrain and rises from 0: move, turn and copy it with Transform, set several side by side with Combine (Max). Roughness lays rock and scree over its slopes; Reduce details leaves them out and makes it coarser, for a faster preview or for erosion to work on.",
    params: &[
        ParamSpec::float("scale", "Scale", Unit::Blocks, 2600.0, 32.0, 65536.0, "How wide the mountain is at its foot, in blocks.").soft(128.0, 8000.0),
        ParamSpec::float("height", "Height", Unit::Blocks, 320.0, 0.0, 4096.0, "How high its summit rises, in blocks.").soft(0.0, 600.0).drivable(),
        ParamSpec::choice("style", "Style", STYLES, "basic", "The mountain's character."),
        ParamSpec::choice("bulk", "Bulk", mountains::BULK, "medium", "How massive it is, from a slender peak to a broad massif."),
        ROUGHNESS,
        ParamSpec::flag("reduce_details", "Reduce details", false, "Leaves out the finest relief: faster, and smoother for erosion to work on."),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Global { cpu: mountain_cpu, gpu: None, carry: &[None, None] },
    refine: Some(|ctx, inputs, _, _, cancel| mountain_cpu(ctx, inputs, cancel)),
    redrawn: true,
    ..mountains::MOUNTAIN_2
};

const STYLES: &[Choice] = &[
    Choice { value: "basic", label: "Basic", help: "A summit with ridges branching down from it, valleys joining between them." },
    Choice { value: "eroded", label: "Eroded", help: "Cut by many ravines, as soft rock is." },
    Choice { value: "old", label: "Old", help: "Worn down: a rounded top, broad shoulders and wide valleys." },
    Choice { value: "alpine", label: "Alpine", help: "Hollowed by ice: cirques at the heads of its valleys, knife-edge crests between them." },
    Choice { value: "strata", label: "Strata", help: "Laid in beds of rock: ledges along its flanks. Not worn by water; Roughness changes nothing there." },
];

fn mountain_cpu(ctx: &Ctx, _: &[Option<&Grid>], cancel: Cancel) -> Outs {
    let p = ctx.params;
    if p.choice("style") == "strata" {
        return strata(ctx, cancel);
    }
    let side = p.num("scale").max(32.0) * forms::MOUNTAIN_SQUARE;
    let reduce = p.flag("reduce_details");
    let (style, name) = match p.choice("style") {
        "eroded" => (MountainStyle::Eroded, "eroded"),
        "old" => (MountainStyle::Old, "old"),
        "alpine" => (MountainStyle::Alpine, "alpine"),
        _ => (MountainStyle::Basic, "basic"),
    };
    let bulk = match p.choice("bulk") {
        "low" => 0,
        "high" => 2,
        _ => 1,
    };
    let n = if reduce { fine(ctx, side).min(256) } else { fine(ctx, side) };
    let land = kept(format!("mountain {name} {bulk} {} {n}", ctx.seed), || forms::mountain(n, style, bulk, ctx.seed, cancel).map(bare))?;
    let corner = (ctx.space.size as f64 - side) * 0.5;
    let k = 1.0 / forms::top(&land.h).max(1e-6);
    let laid = Laid { land, x: corner, z: corner, side, k };
    // The debris thins out to the plain before the square ends.
    let (middle, half) = (ctx.space.size as f64 * 0.5, side * 0.5);
    let thin = |x: f64, z: f64| smoothstep(1.0, 0.78, (libm::sqrt((x - middle) * (x - middle) + (z - middle) * (z - middle)) / half) as f32);
    // Worn slopes carry less of it.
    let rough = p.f("roughness") * if reduce { 0.0 } else if name == "old" { 0.4 } else { 0.85 };
    let d = dress(ctx, (side / 62.0).min(72.0), rough);
    let e = laid.cell().max(ctx.spacing());
    Some(fill(ctx, |k, x, z| {
        let h = laid.at(x, z) * thin(x, z);
        if h <= 0.0 {
            return [0.0, 0.0];
        }
        let high = ctx.num_at("height", k);
        let (gx, gz) = laid.slope(x, z, e);
        let on = smoothstep(0.0, 0.05, h) * stands(high);
        [(high * h + on * d.at(x, z, gx * high, gz * high)).max(0.0), smoothstep(0.0, 0.10, h)]
    }))
}

/// The Strata style is the land version 2 makes with the same settings, to
/// the last bit: benches cut into a mountain worn by water read less well
/// than its terraces do. Made in strips of rows, on every core.
fn strata(ctx: &Ctx, cancel: Cancel) -> Outs {
    const ROWS: i32 = 64;
    let w = ctx.rect.w as usize;
    let strips: Vec<Vec<Vec<f32>>> = (0..(ctx.rect.h as i32 + ROWS - 1) / ROWS)
        .into_par_iter()
        .map(|i| {
            if cancel() {
                return None;
            }
            let (from, to) = (i * ROWS, ((i + 1) * ROWS).min(ctx.rect.h as i32));
            let rect = Rect::new(ctx.rect.x, ctx.rect.z + from, ctx.rect.w, (to - from) as u32);
            let driven: Vec<Option<&[f32]>> = ctx.driven.iter().map(|d| d.map(|d| &d[from as usize * w..to as usize * w])).collect();
            let mut out = vec![vec![0.0; rect.area()]; 2];
            mountains::mountain_cpu(&Ctx { rect, driven: &driven, ..*ctx }, &[], &mut out);
            Some(out)
        })
        .collect::<Option<_>>()?;
    Some((0..2).map(|k| strips.iter().flat_map(|s| s[k].iter().copied()).collect()).collect())
}

// ---------------------------------------------------------------- peaks --

/// Version 3: the summits placed are where the drainage starts from: each
/// one's ridges run down it, branch, and meet the next one's at a saddle.
pub static PEAKS_3: NodeSpec = NodeSpec {
    version: 3,
    summary: "Summits placed by hand, each with its height and reach: horns with ridges (arêtes) running down from the top, valleys joining between them.",
    help: "Place the peaks on the viewer; each has its own height and radius. Arêtes is how many main ridges run down from each summit (3 or 4 for a horn like the Matterhorn), Arête strength how sharp they stand over the faces between them. Peaks that meet are one mountain: their ridges join at a saddle and the water between them drains out by one valley. Add them to a range or a massif for the mountain everyone must recognise.",
    params: &[
        ParamSpec::points("peaks", "Peaks", mountains::PEAK_FIELDS_2, 64, "The summits, placed on the viewer, each with its height and radius."),
        mountains::BASE,
        ParamSpec::int("aretes", "Arêtes", 4, 2, 8, "How many main ridges run down from each summit.").section(Section::Shape),
        ParamSpec::float("arete_strength", "Arête strength", Unit::Ratio, 0.7, 0.0, 1.0, "How sharp the ridges stand over the faces between them: 0 a worn mountain, 1 knife edges over deep hollows.").section(Section::Shape),
        ROUGHNESS,
        ParamSpec::seed(),
    ],
    kernel: Kernel::Global { cpu: peaks_cpu, gpu: None, carry: &[None, None] },
    refine: Some(|ctx, inputs, _, _, cancel| peaks_cpu(ctx, inputs, cancel)),
    redrawn: true,
    ..mountains::PEAKS_2
};

/// A summit placed: where, how high and how far it reaches, in blocks.
type Stood = (f64, f64, f32, f64);

/// How far from a summit its debris has all thinned out, in its reach.
const PLAIN: f64 = 1.4;

fn peaks_cpu(ctx: &Ctx, _: &[Option<&Grid>], cancel: Cancel) -> Outs {
    let p = ctx.params;
    let size = ctx.space.size as f64;
    let base = p.f("base");
    let given = p.points("peaks");
    let list: Vec<Point> = if given.is_empty() { mountains::default_peaks_2() } else { given.to_vec() };
    let list: Vec<Stood> = list.iter().map(|t| (t.x * size, t.z * size, t.value(0) as f32, t.value(1).max(32.0))).filter(|t| t.2 > 0.0).collect();
    // The square that holds them all, no further than a little past the
    // terrain.
    let (lo, hi) = (-MARGIN * size, (1.0 + MARGIN) * size);
    let span = |f: &dyn Fn(&Stood) -> f64| {
        let a = list.iter().map(|t| f(t) - t.3 * PLAIN).fold(f64::MAX, f64::min).max(lo);
        let b = list.iter().map(|t| f(t) + t.3 * PLAIN).fold(f64::MIN, f64::max).min(hi);
        (a, b)
    };
    let ((x0, x1), (z0, z1)) = (span(&|t| t.0), span(&|t| t.1));
    if list.is_empty() || x1 <= x0 || z1 <= z0 {
        return Some(vec![vec![base; ctx.rect.area()], vec![0.0; ctx.rect.area()]]);
    }
    let side = (x1 - x0).max(z1 - z0);
    let (x, z) = ((x0 + x1 - side) * 0.5, (z0 + z1 - side) * 0.5);
    let n = fine(ctx, side);
    let peaks: Vec<Peak> = list.iter().map(|t| Peak { u: (t.0 - x) / side, v: (t.1 - z) / side, high: (t.2 as f64 / side) as f32, reach: t.3 / side }).collect();
    let (arms, hollow) = (p.int("aretes").max(2) as u32, p.f("arete_strength"));
    let land = kept(format!("peaks {peaks:?} {arms} {hollow} {} {n}", ctx.seed), || forms::peaks(n, &peaks, arms, hollow, ctx.seed, cancel).map(bare))?;
    let laid = Laid { land, x, z, side, k: side as f32 };
    let thin = |x: f64, z: f64| {
        let far = list.iter().map(|t| ((x - t.0) * (x - t.0) + (z - t.1) * (z - t.1)) / (t.3 * t.3)).fold(f64::MAX, f64::min);
        smoothstep(PLAIN as f32, 1.05, libm::sqrt(far) as f32)
    };
    let tallest = list.iter().map(|t| t.2).fold(0.0, f32::max);
    let widest = list.iter().map(|t| t.3).fold(0.0, f64::max);
    let d = dress(ctx, (widest / 30.0).min(64.0), p.f("roughness"));
    let e = laid.cell().max(ctx.spacing());
    Some(fill(ctx, |_, x, z| {
        let h = laid.at(x, z) * thin(x, z);
        if h <= 0.0 {
            return [base, 0.0];
        }
        let (gx, gz) = laid.slope(x, z, e);
        let on = smoothstep(0.0, 0.05, h / tallest) * stands(tallest);
        [base + (h + on * d.at(x, z, gx, gz)).max(0.0), smoothstep(0.0, 0.10, h / tallest)]
    }))
}

// -------------------------------------------------------------- glacial --

/// `coarse`, made at level `run`, with what `d` lays over that `run` could
/// not hold, as much as `on` says at each sample.
fn finer(ctx: &Ctx, coarse: &Grid, run: i8, d: &Dress, on: impl Fn(usize) -> f32 + Sync) -> Vec<f32> {
    let from = (2.0 * crate::space::Space::spacing(run)).max(2.0);
    let step = (crate::space::Space::spacing(run) / ctx.spacing()).round().max(1.0) as i32;
    let scale = 1.0 / (2.0 * step as f64 * ctx.spacing()) as f32;
    let w = ctx.rect.w as usize;
    fill(ctx, |k, x, z| {
        let h = coarse.data[k];
        let on = on(k);
        if on <= 0.0 {
            return [h];
        }
        let (i, j) = (ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32);
        let (gx, gz) = ((coarse.at(i + step, j) - coarse.at(i - step, j)) * scale, (coarse.at(i, j + step) - coarse.at(i, j - step)) * scale);
        [h + on * d.between(from, x, z, gx, gz)]
    })
    .remove(0)
}

/// Version 2: the valley with what a glacier leaves: shoulders over the
/// trough, side valleys hanging above it, moraines and fans on an uneven
/// floor, gullied walls, and mountains to run through when none are given.
pub static GLACIAL_2: NodeSpec = NodeSpec {
    version: 2,
    summary: "A valley a glacier carved, along a line drawn on the terrain: a trough between gullied walls, shoulders above them, side valleys left hanging, moraines and fans on its floor.",
    help: "Draw the Path on the viewer (each point can make it wider there). Floor height is the height of its floor where the path starts, Drop how much lower it lies at the end; Width is the valley's width from rim to rim, Floor the share of it that is flat, Steepness how sheer its walls are. With Height unconnected it runs through mountains of its own: Shoulders is how high the benches over its walls stand and Mountains how high the summits rise, both over the floor. Through Height it cuts that relief instead, its side streams running down the walls in gorges. Moraines lays the ridges of gravel the ice left across the floor and along its sides, Uneven floor its basins and terraces. A floor under the sea level makes a fjord.",
    inputs: &[PortSpec::new("height", "Height", PortKind::Height, "The relief to cut into (mountains of its own when unconnected).").optional()],
    params: &[
        ParamSpec::curve("path", "Path", valleys::WIDTH_FIELDS, false, "The valley's course, drawn on the viewer."),
        ParamSpec::float("floor_height", "Floor height", Unit::Blocks, 90.0, -2048.0, 4096.0, "The height of the valley's floor where the path starts, in blocks.").soft(-64.0, 320.0).drivable(),
        ParamSpec::float("drop", "Drop", Unit::Blocks, 25.0, -2048.0, 2048.0, "How much lower the floor lies at the path's end than at its start, in blocks.").soft(-50.0, 150.0),
        ParamSpec::float("width", "Width", Unit::Blocks, 780.0, 16.0, 16000.0, "How wide the valley is from rim to rim, in blocks.").soft(50.0, 4000.0),
        ParamSpec::float("shoulders", "Shoulders", Unit::Blocks, 120.0, 1.0, 2048.0, "How high the benches over the valley's walls stand above its floor, in blocks.").soft(10.0, 400.0),
        ParamSpec::float("mountains", "Mountains", Unit::Blocks, 330.0, 0.0, 4096.0, "How high the summits rise above the valley's floor when Height is unconnected, in blocks.").soft(50.0, 800.0),
        ParamSpec::float("floor", "Floor", Unit::Ratio, 0.28, 0.0, 0.8, "The share of the width that is floor.").section(Section::Shape),
        ParamSpec::float("steepness", "Steepness", Unit::Ratio, 0.45, 0.0, 1.0, "How sheer the walls are.").section(Section::Shape),
        ParamSpec::float("meander", "Meander", Unit::Ratio, 0.2, 0.0, 1.0, "How much the valley winds.").section(Section::Shape),
        ParamSpec::float("uneven", "Uneven floor", Unit::Ratio, 0.6, 0.0, 1.0, "How uneven the floor is: basins, bars and terraces.").section(Section::Shape),
        ParamSpec::float("moraines", "Moraines", Unit::Ratio, 0.6, 0.0, 1.0, "How high the ridges of gravel the ice left stand, across the floor and along its sides.").section(Section::Shape),
        ROUGHNESS,
        ParamSpec::seed(),
    ],
    kernel: Kernel::Global { cpu: glacial_cpu, gpu: None, carry: &[Some(0), None] },
    refine: Some(glacial_refine),
    redrawn: true,
    ..valleys::GLACIAL
};

/// The path drawn, or one that crosses the whole terrain.
fn glacial_path(given: &[Point]) -> Vec<Point> {
    if given.len() >= 2 {
        return given.to_vec();
    }
    [(-0.05, 0.30), (0.1, 0.35), (0.4, 0.5), (0.65, 0.45), (0.92, 0.7), (1.06, 0.78)].iter().map(|&(x, z)| Point { x, z, values: vec![1.0] }).collect()
}

fn glacial_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: Cancel) -> Outs {
    let p = ctx.params;
    let size = ctx.space.size as f64;
    let (x0, side) = (-MARGIN * size, size * (1.0 + 2.0 * MARGIN));
    let width = p.num("width").max(16.0);
    let n = fine(ctx, side);
    let share = |name: &str| (p.num(name) / side) as f32;
    let t = Trough { half: width * 0.5 / side, floor: p.f("floor"), steep: p.f("steepness"), shoulder: share("shoulders").max(1e-6), high: share("mountains"), drop: share("drop"), uneven: p.f("uneven"), moraines: p.f("moraines"), seed: ctx.seed };
    let points = glacial_path(p.points("path"));
    let Some(curve) = Curve::new(&points, size, false, (width / 16.0).clamp(1.0, 64.0)) else {
        let h = inputs[0].map_or_else(|| vec![p.f("floor_height"); ctx.rect.area()], |g| g.data.clone());
        return Some(vec![h, vec![0.0; ctx.rect.area()]]);
    };
    let ground = inputs[0];
    let warp = Warp::new(width * 5.0, p.num("meander") * width, ctx.seed ^ 0x61);
    let along = || forms::along(&curve, n, [x0, x0, side], if ground.is_some() { width * 5.0 } else { side * 2.0 }, width * 0.18, p.num("meander") * width, &|x, z| warp.at(x, z));
    let level = p.f("floor_height");
    let (floor, half) = (t.floor, t.half as f32);
    // The mask, from the path itself, in the place of what drains.
    let masked = |mut land: Land, path: &[Option<Along>]| {
        land.area = path.par_iter().map(|a| a.map_or(0.0, |a| 1.0 - smoothstep(floor, 1.0, a.d / (half * a.wide)))).collect();
        land
    };
    let land = match ground {
        None => kept(format!("glacial {t:?} {points:?} {size} {} {n}", p.num("meander")), || {
            let path = along();
            Some(masked(forms::glacial(n, &path, &t, None, cancel)?, &path))
        })?,
        Some(g) => {
            let path = along();
            let s = ctx.spacing();
            // The relief given, over the floor where the path starts.
            let at = |k: usize| {
                let (x, z) = (x0 + ((k % n) as f64 + 0.5) * side / n as f64, x0 + ((k / n) as f64 + 0.5) * side / n as f64);
                ((g.bilinear(x / s, z / s) - level) as f64 / side) as f32
            };
            let old: Vec<f32> = (0..n * n).into_par_iter().map(at).collect();
            let mut land = forms::glacial(n, &path, &t, Some(&old), cancel)?;
            // What the ice took away, never more than nothing.
            land.h.par_iter_mut().zip(&old).for_each(|(h, o)| *h = (*h - o).min(0.0));
            Arc::new(masked(land, &path))
        }
    };
    let laid = Laid { land, x: x0, z: x0, side, k: side as f32 };
    let d = dress(ctx, (width / 22.0).min(40.0), p.f("roughness") * 0.8);
    let e = laid.cell().max(ctx.spacing());
    let m = laid.land.n as f64;
    let mask = |x: f64, z: f64| land::bilinear(&laid.land.area, laid.land.n, ((x - x0) / side * m - 0.5) as f32, ((z - x0) / side * m - 0.5) as f32);
    Some(fill(ctx, |k, x, z| {
        let h = laid.at(x, z);
        let m = mask(x, z);
        let Some(g) = ground else {
            let (gx, gz) = laid.slope(x, z, e);
            return [ctx.num_at("floor_height", k) + h + d.at(x, z, gx, gz), m];
        };
        // A floor driven by a field moves with it.
        let cut = (h + (ctx.num_at("floor_height", k) - level) * m).min(0.0);
        let (gx, gz) = laid.slope(x, z, e);
        let on = smoothstep(0.0, 4.0, -cut);
        [g.data[k] + (cut + on * d.at(x, z, gx, gz)).min(0.0), m]
    }))
}

fn glacial_refine(ctx: &Ctx, inputs: &[Option<&Grid>], coarse: &[Grid], run: i8, cancel: Cancel) -> Outs {
    let Some(g) = inputs[0] else {
        return glacial_cpu(ctx, inputs, cancel);
    };
    let p = ctx.params;
    let d = dress(ctx, (p.num("width") / 22.0).min(40.0), p.f("roughness") * 0.8);
    let h = finer(ctx, &coarse[0], run, &d, |k| smoothstep(0.0, 4.0, g.data[k] - coarse[0].data[k]));
    Some(vec![h.iter().zip(&g.data).map(|(h, g)| h.min(*g)).collect(), coarse[1].data.clone()])
}
