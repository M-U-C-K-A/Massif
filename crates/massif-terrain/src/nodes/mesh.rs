//! Meshes shaped by hand (see [`crate::mesh`]): the relief made a sheet,
//! sculpted in the Graph Viewport, and turned back into heights and a
//! level of rock over the ground.

use crate::kernel::{Ctx, Geo, Grid};
use crate::mesh::{Mesh, Sheet, Stroke, Tool};
use crate::registry::{Family, Field, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Unit};
use std::sync::Arc;

pub const NODES: &[&NodeSpec] = &[&FROM_HEIGHT, &SCULPT, &TO_HEIGHT];

/// The most vertices a side a sheet is made with: 20 MB a sheet.
pub const MAX_SIDE: usize = 1024;

pub static FROM_HEIGHT: NodeSpec = NodeSpec {
    id: "mesh.from_height",
    label: "Mesh from Height",
    family: Family::Geometry,
    summary: "The relief as a mesh: a sheet of vertices over it, to sculpt by hand.",
    help: "Turns a height into a mesh a Mesh Sculpt can shape: grab a cliff's top and pull it out into an overhang, smooth a ridge. The sheet has a vertex every few blocks (at most 1024 a side), whatever the map's size; Mesh to Height brings the change back onto the full relief.",
    keywords: &["mesh", "sheet", "geometry", "sculpt", "polygons", "vertices"],
    inputs: &[PortSpec::new("height", "Height", PortKind::Height, "The relief the sheet rests on.")],
    outputs: &[PortSpec::new("mesh", "Mesh", PortKind::Mesh, "The sheet, resting on the relief.")],
    params: &[],
    kernel: Kernel::Geometry { cpu: from_height },
    experimental: true,
    ..NodeSpec::BASE
};

fn from_height(ctx: &Ctx, rasters: &[Option<&Grid>], _: &(dyn Fn() -> bool + Sync)) -> Result<Vec<Geo>, String> {
    let g = rasters.first().copied().flatten().ok_or("no relief to rest on")?;
    let w = g.rect.w as usize;
    let stride = w.div_ceil(MAX_SIDE).max(1);
    let m = w.div_ceil(stride);
    let heights: Vec<f32> = (0..m * m).map(|k| g.at(g.rect.x + ((k % m) * stride) as i32, g.rect.z + ((k / m) * stride) as i32)).collect();
    let spacing = ctx.spacing() * stride as f64;
    Ok(vec![Geo::Mesh(Arc::new(Mesh::new(vec![Sheet::from_heights(&heights, m, spacing)])))])
}

/// What each stroke of a Mesh Sculpt holds, in order.
pub const STROKE_FIELDS: &[Field] = &[
    Field { name: "tool", label: "Tool", unit: Unit::None, default: 0.0, min: 0.0, max: 2.0, help: "0 grab, 1 smooth, 2 inflate." },
    Field { name: "radius", label: "Radius", unit: Unit::Blocks, default: 64.0, min: 1.0, max: 16384.0, help: "How far round its anchor the stroke reaches, in blocks." },
    Field { name: "dx", label: "Move east", unit: Unit::Blocks, default: 0.0, min: -16384.0, max: 16384.0, help: "Grab: how far the anchor moved east, in blocks." },
    Field { name: "dy", label: "Move up", unit: Unit::Blocks, default: 0.0, min: -16384.0, max: 16384.0, help: "Grab: how far the anchor moved up." },
    Field { name: "dz", label: "Move south", unit: Unit::Blocks, default: 0.0, min: -16384.0, max: 16384.0, help: "Grab: how far the anchor moved south, in blocks." },
    Field { name: "strength", label: "Strength", unit: Unit::Ratio, default: 0.5, min: -64.0, max: 64.0, help: "Smooth: how much, 0 to 1; inflate: how far, in blocks." },
];

/// The setting holding a Mesh Sculpt's strokes.
pub const STROKES: &str = "strokes";

pub static SCULPT: NodeSpec = NodeSpec {
    id: "mesh.sculpt",
    label: "Mesh Sculpt",
    family: Family::Geometry,
    summary: "A mesh shaped by hand in the Graph Viewport: grab, smooth, inflate.",
    help: "Select it and sculpt on the Graph Viewport: Grab pulls the surface under the pointer where you drag it (sideways off a cliff, an overhang), Smooth evens it out. Each stroke is kept in the node and played again over the mesh coming in, so changing the nodes before it keeps your strokes where you made them.",
    keywords: &["mesh", "sculpt", "grab", "smooth", "inflate", "overhang", "arch", "hand", "edit"],
    inputs: &[PortSpec::new("mesh", "Mesh", PortKind::Mesh, "The mesh to shape.")],
    outputs: &[PortSpec::new("mesh", "Mesh", PortKind::Mesh, "The mesh, shaped.")],
    params: &[ParamSpec::points(STROKES, "Strokes", STROKE_FIELDS, 20_000, "The strokes made on the viewer, played in order.")],
    kernel: Kernel::Geometry { cpu: sculpt },
    experimental: true,
    ..NodeSpec::BASE
};

/// The strokes a Mesh Sculpt's settings hold, in blocks of a terrain of
/// side `size`.
pub fn strokes(params: &crate::params::Params, size: f64) -> Vec<Stroke> {
    params
        .points(STROKES)
        .iter()
        .map(|p| Stroke { tool: Tool::of(p.value(0)), at: [p.x * size, p.z * size], radius: p.value(1), offset: [p.value(2), p.value(3), p.value(4)], strength: p.value(5) })
        .collect()
}

/// The sheets after all but the last stroke of a Mesh Sculpt, by the node:
/// while a stroke is being dragged only it changes, so it alone is played
/// again. Kept with the mesh coming in (so that it is the same one) and a
/// hash of the strokes before. The result is the same with or without it.
struct Checkpoint {
    input: Arc<Geo>,
    before: u64,
    sheets: Arc<Vec<Sheet>>,
}

static CHECKPOINTS: std::sync::Mutex<Vec<(u32, Checkpoint)>> = std::sync::Mutex::new(Vec::new());

fn hash_strokes(s: &[Stroke]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for k in s {
        (k.tool as u8, k.at.map(f64::to_bits), k.radius.to_bits(), k.offset.map(f64::to_bits), k.strength.to_bits()).hash(&mut h);
    }
    h.finish()
}

fn sculpt(ctx: &Ctx, _: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<Geo>, String> {
    let input = ctx.geos.first().cloned().flatten().ok_or("no mesh to sculpt")?;
    let mesh = input.mesh().ok_or("no mesh to sculpt")?;
    let all = strokes(ctx.params, ctx.space.size as f64);
    let Some((last, before)) = all.split_last() else {
        return Ok(vec![Geo::Mesh(Arc::new(Mesh::new(mesh.sheets.clone())))]);
    };
    let key = hash_strokes(before);
    let found = CHECKPOINTS.lock().expect("lock").iter().find(|(n, c)| *n == ctx.seed && Arc::ptr_eq(&c.input, &input) && c.before == key).map(|(_, c)| c.sheets.clone());
    let base = match found {
        Some(s) => s,
        None => {
            let mut sheets = mesh.sheets.clone();
            for (k, s) in before.iter().enumerate() {
                if k % 64 == 0 && cancel() {
                    return Err("cancelled".into());
                }
                for sheet in &mut sheets {
                    sheet.apply(s);
                }
            }
            let sheets = Arc::new(sheets);
            let mut kept = CHECKPOINTS.lock().expect("lock");
            kept.retain(|(n, _)| *n != ctx.seed);
            kept.push((ctx.seed, Checkpoint { input: input.clone(), before: key, sheets: sheets.clone() }));
            if kept.len() > 4 {
                kept.remove(0);
            }
            sheets
        }
    };
    let mut sheets = (*base).clone();
    for sheet in &mut sheets {
        sheet.apply(last);
    }
    Ok(vec![Geo::Mesh(Arc::new(Mesh::new(sheets)))])
}

pub static TO_HEIGHT: NodeSpec = NodeSpec {
    id: "mesh.to_height",
    label: "Mesh to Height",
    family: Family::Geometry,
    summary: "A mesh back as heights: the ground, and the rock it holds over the ground.",
    help: "The ground is the mesh's lowest surface; where the mesh folds over itself (an overhang, an arch) the rock above the void comes out as Level top and Level bottom, for the Map Output's levels. Give it Detail, the full relief the mesh came from, to keep every block of its detail: the mesh's change is added to it.",
    keywords: &["mesh", "height", "overhang", "level", "layer", "convert"],
    inputs: &[
        PortSpec::new("mesh", "Mesh", PortKind::Mesh, "The mesh."),
        PortSpec::new("detail", "Detail", PortKind::Height, "The full relief the mesh came from: the mesh's change is added to it.").or("the mesh's own heights"),
    ],
    outputs: &[
        PortSpec::new("height", "Height", PortKind::Height, "The ground: the mesh's lowest surface."),
        PortSpec::new("top", "Level top", PortKind::Height, "The top of the rock the mesh holds over the ground (the ground where there is none)."),
        PortSpec::new("bottom", "Level bottom", PortKind::Height, "Its underside: the void lies between it and the ground."),
    ],
    params: &[],
    kernel: Kernel::Point { cpu: to_height, gpu: None },
    experimental: true,
    ..NodeSpec::BASE
};

fn to_height(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let Some(mesh) = ctx.geo(0).and_then(Geo::mesh) else { return };
    let cols = mesh.columns();
    let (r, s) = (ctx.rect, ctx.spacing());
    let detail = inputs.get(1).copied().flatten();
    for j in 0..r.h as usize {
        for i in 0..r.w as usize {
            let k = j * r.w as usize + i;
            let (x, z) = ((r.x as f64 + i as f64) * s, (r.z as f64 + j as f64) * s);
            let ground = cols.sample(&cols.ground, x, z);
            // The sculpt's change, laid on the full relief.
            let lift = detail.map_or(0.0, |d| d[k] - cols.sample(&cols.rest, x, z));
            let (top, bottom) = (cols.sample(&cols.top, x, z), cols.sample(&cols.bottom, x, z));
            out[0][k] = ground + lift;
            // Equal where there is no rock: at the ground, or next to rock at
            // its middle, where its top and underside close.
            let (top, bottom) = if top - bottom > 0.5 || top != cols.sample(&cols.ground, x, z) { (top, bottom) } else { (ground + lift, ground + lift) };
            out[1][k] = top;
            out[2][k] = bottom.min(top);
        }
    }
}
