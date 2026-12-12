//! The Grow trees window's tree in 3D, turned with a drag and zoomed with
//! the wheel. A model is quads (a triangle is a quad of its last corner
//! twice), shaded once; every frame that the view moves they are turned,
//! the ones facing away left out, and sorted from the back to the front
//! into one mesh that egui paints on the graphics card: no depth buffer,
//! no renderer of its own. The blocks' cutouts (leaves) are see-through.
//!
//! Two kinds of model: a tree's blocks, each a cube of its own textures
//! (an atlas of them), and the tree as it grows before it is laid in
//! blocks (`massif_core::treegen::Plant`): its wood as bands turned to the
//! eye and shaded round, of its species' bark, down to twigs a pixel thin,
//! and its leaves as cards, each a spray of leaves or needles, lit by
//! their share of the sky, over the shadow the tree casts on the ground.

use crate::tree_atlas;
use egui::epaint::Vertex;
use egui::{Color32, Mesh, Pos2, Rect, Shape, pos2};
use massif_core::objects::ObjectDef;
use massif_core::treegen::{Leaf, Plant};
use std::sync::{Arc, Mutex};

type V3 = [f32; 3];

/// How a model is seen: turned about the up axis, from above (radians),
/// and zoomed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { yaw: 0.6, pitch: 0.45, zoom: 1.0 }
    }
}

impl View {
    /// Turned by a drag of `d` points.
    pub fn dragged(self, d: egui::Vec2) -> View {
        View { yaw: self.yaw - d.x * 0.012, pitch: (self.pitch + d.y * 0.008).clamp(0.05, 1.45), ..self }
    }

    /// Zoomed by a wheel's `scroll` points.
    pub fn scrolled(self, scroll: f32) -> View {
        View { zoom: (self.zoom * (scroll * 0.004).exp()).clamp(0.5, 8.0), ..self }
    }
}

/// A model, in blocks: x east, y up, z south, the ground at y = 0.
#[derive(Default)]
pub struct Model {
    pos: Vec<V3>,
    uv: Vec<Pos2>,
    color: Vec<Color32>,
    /// Corners counter-clockwise seen from outside, and whether it is seen
    /// from behind too.
    quads: Vec<([u32; 4], bool)>,
    texture: Option<egui::TextureHandle>,
    /// The middle of what stands over the ground, how far it reaches from
    /// it across and up.
    centre: V3,
    radius: f32,
    half_height: f32,
    /// How far the ground goes around the foot.
    ground: f32,
    /// Branches drawn as bands turned to the eye.
    bands: Vec<Band>,
    /// The cards' corners in the small sprays, for a tree seen small (as
    /// `uv`, or none), and how long a card is.
    uv_small: Vec<Pos2>,
    card: f32,
    /// The shadow it casts on the ground, over the ground's square.
    shadow: Option<egui::TextureHandle>,
    /// The last mesh made and what for.
    last: Mutex<Option<(Rect, View, Arc<Mesh>)>>,
}

/// A branch drawn as a band turned to the eye, shaded as round: its points
/// (where, its radius, how far along its bark in tiles, its colour and its
/// share of the sky), and its bark's tile if it shows one.
struct Band {
    pts: Vec<(V3, f32, f32, [u8; 3], f32)>,
    bark: Option<Rect>,
}

/// The sun, high in the south-west, in the model's axes.
const SUN: V3 = [-0.367, 0.816, 0.449];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-6 { mul(a, 1.0 / l) } else { [0.0, 1.0, 0.0] }
}
fn shade(c: [u8; 3], k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// `base` whitened where snow lies, on what faces the sky (normal `n`).
fn snowy(base: [u8; 3], n: V3, snow: f32) -> [u8; 3] {
    if snow <= 0.0 || n[1] < 0.35 {
        return base;
    }
    let w = (snow * (n[1] - 0.35) / 0.65 * 1.6).min(1.0);
    let white = [240.0, 244.0, 250.0];
    [0, 1, 2].map(|i| (base[i] as f32 + (white[i] - base[i] as f32) * w) as u8)
}

/// Light on a face of normal `n`, the sun high in the south-west.
fn lit(n: V3) -> f32 {
    let sun = norm([-0.45, 1.0, 0.55]);
    let sky = 0.5 + 0.5 * n[1];
    0.42 + 0.18 * sky + 0.5 * dot(n, sun).max(0.0)
}

impl Model {
    fn vertex(&mut self, p: V3, uv: Pos2, c: Color32) -> u32 {
        self.pos.push(p);
        self.uv.push(uv);
        self.color.push(c);
        (self.pos.len() - 1) as u32
    }

    /// A quad of corners counter-clockwise seen from outside.
    fn quad(&mut self, corners: [V3; 4], uv: [Pos2; 4], c: Color32, both: bool) {
        let i = [0, 1, 2, 3].map(|j| self.vertex(corners[j], uv[j], c));
        self.quads.push((i, both));
    }

    /// Frames what stands over the ground (not what lies on it: fallen
    /// leaves, patches of roots).
    fn frame(&mut self, ground: f32) {
        let up: Vec<&V3> = self.pos.iter().chain(self.bands.iter().flat_map(|b| b.pts.iter().map(|p| &p.0))).filter(|p| p[1] > 0.1).collect();
        if up.is_empty() {
            (self.centre, self.radius, self.half_height) = ([0.0, 1.0, 0.0], 2.0, 1.0);
        } else {
            let lo = up.iter().fold([f32::MAX; 3], |m, p| [m[0].min(p[0]), m[1].min(p[1]), m[2].min(p[2])]);
            let hi = up.iter().fold([f32::MIN; 3], |m, p| [m[0].max(p[0]), m[1].max(p[1]), m[2].max(p[2])]);
            let lo = [lo[0], 0.0, lo[2]];
            self.centre = mul(add(lo, hi), 0.5);
            self.radius = up.iter().map(|p| (p[0] - self.centre[0]).hypot(p[2] - self.centre[2])).fold(1.0f32, f32::max);
            self.half_height = ((hi[1] - lo[1]) * 0.5).max(1.0);
        }
        self.ground = ground.max(self.radius * 0.8);
    }

    /// Paints it into `rect` as `view` shows it, its ground under it in
    /// `ground` (none for transparent).
    pub fn paint(&self, painter: &egui::Painter, rect: Rect, view: View, ground: Color32) {
        let (sy, cy) = view.yaw.sin_cos();
        let (sp, cp) = view.pitch.sin_cos();
        // As wide as fits, as tall as 85 % of it, whichever way it is turned.
        let tall = 2.0 * self.half_height * cp + 2.0 * self.radius * sp;
        let scale = (rect.width() * 0.92 / (2.0 * self.radius)).min(rect.height() * 0.85 / tall) * view.zoom;
        let c = self.centre;
        let mid = rect.center();
        // (Screen x, screen up, depth towards the eye.)
        let turn = |p: V3| -> V3 {
            let (x, y, z) = (p[0] - c[0], p[1] - c[1], p[2] - c[2]);
            let (xr, zr) = (x * cy + z * sy, -x * sy + z * cy);
            [xr, y * cp - zr * sp, zr * cp + y * sp]
        };
        let to_screen = |v: V3| pos2(mid.x + v[0] * scale, mid.y - v[1] * scale);
        if ground != Color32::TRANSPARENT {
            let n = 48;
            let ring: Vec<Pos2> = (0..n)
                .map(|k| {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    to_screen(turn([a.cos() * self.ground, 0.0, a.sin() * self.ground]))
                })
                .collect();
            painter.add(Shape::convex_polygon(ring, ground, egui::Stroke::NONE));
            if let Some(shadow) = &self.shadow {
                let g = self.ground;
                let mut m = Mesh::with_texture(shadow.id());
                for (k, (x, z)) in [(-g, -g), (g, -g), (g, g), (-g, g)].into_iter().enumerate() {
                    m.vertices.push(Vertex { pos: to_screen(turn([x, 0.0, z])), uv: pos2((k == 1 || k == 2) as u8 as f32, (k >= 2) as u8 as f32), color: Color32::WHITE });
                }
                m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
                painter.add(Shape::Mesh(m.into()));
            }
        }
        let mesh = {
            let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
            match &*last {
                Some((r, v, m)) if *r == rect && *v == view => m.clone(),
                _ => {
                    let m = Arc::new(self.mesh(&turn, &to_screen, scale));
                    *last = Some((rect, view, m.clone()));
                    m
                }
            }
        };
        painter.add(Shape::Mesh(mesh));
    }

    /// Its mesh as `turn` turns it and `to_screen` lays it out, `scale`
    /// pixels a block.
    fn mesh(&self, turn: &dyn Fn(V3) -> V3, to_screen: &dyn Fn(V3) -> Pos2, scale: f32) -> Mesh {
        let at: Vec<V3> = self.pos.iter().map(|&p| turn(p)).collect();
        // The quads seen, by their depth.
        let mut seen: Vec<(f32, [u32; 4])> = Vec::with_capacity(self.quads.len());
        for (q, both) in &self.quads {
            let [a, b, cc, d] = q.map(|i| at[i as usize]);
            if !both {
                // (By the diagonals: a quad narrowed to a triangle too.)
                let facing = (cc[0] - a[0]) * (d[1] - b[1]) - (cc[1] - a[1]) * (d[0] - b[0]);
                if facing <= 0.0 {
                    continue;
                }
            }
            seen.push(((a[2] + b[2] + cc[2] + d[2]) * 0.25, *q));
        }
        let mut mesh = Mesh::with_texture(self.texture.as_ref().map_or(egui::TextureId::default(), |t| t.id()));
        // (A card a few pixels long shows the small sprays.)
        let uv = if !self.uv_small.is_empty() && self.card * scale < 40.0 { &self.uv_small } else { &self.uv };
        mesh.vertices = at.iter().zip(uv).zip(&self.color).map(|((p, &uv), &color)| Vertex { pos: to_screen(*p), uv, color }).collect();
        self.bands(&mut mesh, &mut seen, turn, to_screen, scale);
        seen.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
        mesh.indices.reserve(seen.len() * 6);
        for (_, [a, b, c, d]) in seen {
            mesh.indices.extend_from_slice(&[a, b, c]);
            if d != c {
                mesh.indices.extend_from_slice(&[a, c, d]);
            }
        }
        mesh
    }

    /// Its branches into `mesh`, as bands turned to the eye: three
    /// vertices across, shaded as a round branch's sides are, those a
    /// pixel thin and less as one line fading out. Their quads into `seen`
    /// at the depth of the branch's near side.
    fn bands(&self, mesh: &mut Mesh, seen: &mut Vec<(f32, [u32; 4])>, turn: &dyn Fn(V3) -> V3, to_screen: &dyn Fn(V3) -> Pos2, scale: f32) {
        if self.bands.is_empty() {
            return;
        }
        let o = turn(self.centre);
        let sun = norm(sub(turn(add(self.centre, SUN)), o));
        let pixel = 1.0 / scale;
        let white = tree_atlas::white();
        /// A band's row across: its corners and their colours.
        #[derive(Clone, Copy)]
        struct Row {
            p: [V3; 3],
            c: [Color32; 3],
            v: f32,
        }
        let lerp = |a: &Row, b: &Row, t: f32| -> Row {
            let mix = |x: Color32, y: Color32| Color32::from_rgba_premultiplied((x.r() as f32 + (y.r() as f32 - x.r() as f32) * t) as u8, (x.g() as f32 + (y.g() as f32 - x.g() as f32) * t) as u8, (x.b() as f32 + (y.b() as f32 - x.b() as f32) * t) as u8, (x.a() as f32 + (y.a() as f32 - x.a() as f32) * t) as u8);
            Row { p: [0, 1, 2].map(|i| add(a.p[i], mul(sub(b.p[i], a.p[i]), t))), c: [0, 1, 2].map(|i| mix(a.c[i], b.c[i])), v: a.v + (b.v - a.v) * t }
        };
        for band in &self.bands {
            let n = band.pts.len();
            if n < 2 {
                continue;
            }
            let at: Vec<V3> = band.pts.iter().map(|p| turn(p.0)).collect();
            let mut side = vec![[0.0f32; 2]; n];
            for i in 0..n - 1 {
                let (dx, dy) = (at[i + 1][0] - at[i][0], at[i + 1][1] - at[i][1]);
                let l = dx.hypot(dy);
                if l > 1e-7 {
                    for j in [i, i + 1] {
                        side[j][0] -= dy / l;
                        side[j][1] += dx / l;
                    }
                }
            }
            let rows: Vec<Row> = (0..n)
                .map(|i| {
                    let (_, r, v, c, light) = band.pts[i];
                    let l = side[i][0].hypot(side[i][1]);
                    let s = if l > 1e-6 { [side[i][0] / l, side[i][1] / l, 0.0] } else { [1.0, 0.0, 0.0] };
                    // (Thinner than a pixel: a pixel, fainter.)
                    let w = r.max(pixel * 0.5);
                    let alpha = (r / (pixel * 0.5)).min(1.0);
                    let lit = |n: V3, edge: f32| {
                        let k = ((0.3 + 0.42 * light) + 0.62 * dot(norm(n), sun).max(0.0) * (0.3 + 0.7 * light)) * edge;
                        let f = |x: u8| (x as f32 * k * alpha).round().clamp(0.0, 255.0) as u8;
                        Color32::from_rgba_premultiplied(f(c[0]), f(c[1]), f(c[2]), (alpha * 255.0) as u8)
                    };
                    let p = at[i];
                    Row { p: [sub(p, mul(s, w)), p, add(p, mul(s, w))], c: [lit([-s[0] * 0.85, -s[1] * 0.85, 0.53], 0.82), lit([0.0, 0.0, 1.0], 1.0), lit([s[0] * 0.85, s[1] * 0.85, 0.53], 0.82)], v }
                })
                .collect();
            let thin = band.bark.is_none() || band.pts.iter().all(|p| p.1 * scale < 2.0);
            let mut piece = |a: &Row, b: &Row, depth: f32, mesh: &mut Mesh| {
                let (v0, v1) = (a.v, b.v);
                let uv = |col: usize, v: f32| match band.bark {
                    Some(r) if !thin => pos2(r.min.x + r.width() * col as f32 * 0.5, r.min.y + r.height() * v),
                    _ => white,
                };
                let first = mesh.vertices.len() as u32;
                let cols: &[usize] = if thin { &[0, 2] } else { &[0, 1, 2] };
                for (row, v) in [(a, v0), (b, v1)] {
                    for &col in cols {
                        mesh.vertices.push(Vertex { pos: to_screen(row.p[col]), uv: uv(col, v), color: if thin { row.c[1] } else { row.c[col] } });
                    }
                }
                let w = cols.len() as u32;
                for k in 0..w - 1 {
                    seen.push((depth, [first + k, first + k + 1, first + w + k + 1, first + w + k]));
                }
            };
            for i in 0..n - 1 {
                let depth = (at[i][2] + at[i + 1][2]) * 0.5 + (band.pts[i].1 + band.pts[i + 1].1) * 0.5;
                let (a, b) = (&rows[i], &rows[i + 1]);
                let fa = a.v.floor();
                let (va, vb) = (a.v - fa, b.v - fa);
                if thin || vb <= 1.0 {
                    piece(&Row { v: va, ..*a }, &Row { v: vb.min(1.0), ..*b }, depth, mesh);
                } else {
                    // Its bark's tile ends on the way: two pieces.
                    let t = ((1.0 - va) / (vb - va)).clamp(0.0, 1.0);
                    let m = lerp(a, b, t);
                    piece(&Row { v: va, ..*a }, &Row { v: 1.0, ..m }, depth, mesh);
                    piece(&Row { v: 0.0, ..m }, &Row { v: (vb - 1.0).min(1.0), ..*b }, depth, mesh);
                }
            }
        }
    }
}

/// How a block is drawn.
#[derive(Clone, Copy)]
enum Look {
    Air,
    /// A box over the cell's `lo` to `hi` (0 to 1 each way), of its tiles
    /// (top, side, bottom) and colour; `cut` with see-through holes;
    /// `whole` whether it hides what is beside it.
    Box { lo: V3, hi: V3, tiles: [usize; 3], tint: [u8; 3], cut: bool, whole: bool, axis: u8 },
    /// Lying flat on the cell's floor (fallen leaves, petals).
    Flat { tile: usize, tint: [u8; 3] },
}

/// The atlas of textures: tiles of `TILE` pixels, the first plain white.
struct Atlas {
    tiles: Vec<Vec<u8>>,
    keys: Vec<(String, massif_assets::Tint)>,
}

const TILE: usize = 16;

impl Atlas {
    fn new() -> Atlas {
        Atlas { tiles: vec![vec![255; TILE * TILE * 4]], keys: vec![(String::new(), massif_assets::Tint::None)] }
    }

    /// The tile of texture `key` tinted, made if new; the white one when
    /// there is no such texture.
    fn tile(&mut self, cat: &massif_assets::Catalogue, key: Option<&str>, tint: massif_assets::Tint) -> usize {
        let Some(key) = key else { return 0 };
        if let Some(i) = self.keys.iter().position(|(k, t)| k == key && *t == tint) {
            return i;
        }
        let Some(t) = cat.texture(key) else { return 0 };
        let t = t.tinted(tint);
        // (An animated texture's first frame.)
        let (w, h) = (t.width as usize, (t.height as usize).min(t.width as usize));
        if w == 0 || h == 0 {
            return 0;
        }
        let mut px = vec![0u8; TILE * TILE * 4];
        for y in 0..TILE {
            for x in 0..TILE {
                let (sx, sy) = (x * w / TILE, y * h / TILE);
                let i = (sy * w + sx) * 4;
                px[(y * TILE + x) * 4..][..4].copy_from_slice(&t.rgba[i..i + 4]);
            }
        }
        self.tiles.push(px);
        self.keys.push((key.to_owned(), tint));
        self.tiles.len() - 1
    }

    /// Its image, and where tile `k`'s corners are in it (inset half a
    /// pixel, so that the next tile never bleeds in).
    fn image(&self) -> (egui::ColorImage, usize) {
        let cols = (self.tiles.len() as f32).sqrt().ceil().max(1.0) as usize;
        let rows = self.tiles.len().div_ceil(cols);
        let (w, h) = (cols * TILE, rows * TILE);
        let mut rgba = vec![0u8; w * h * 4];
        for (k, t) in self.tiles.iter().enumerate() {
            let (ox, oy) = (k % cols * TILE, k / cols * TILE);
            for y in 0..TILE {
                rgba[((oy + y) * w + ox) * 4..][..TILE * 4].copy_from_slice(&t[y * TILE * 4..][..TILE * 4]);
            }
        }
        (egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), cols)
    }
}

fn tile_uv(k: usize, cols: usize, rows: usize, lo: [f32; 2], hi: [f32; 2]) -> [Pos2; 4] {
    let (w, h) = ((cols * TILE) as f32, (rows * TILE) as f32);
    let (x0, y0) = ((k % cols * TILE) as f32, (k / cols * TILE) as f32);
    let inset = 0.02;
    let u = |f: f32| (x0 + inset + f * (TILE as f32 - 2.0 * inset)) / w;
    let v = |f: f32| (y0 + inset + f * (TILE as f32 - 2.0 * inset)) / h;
    [pos2(u(lo[0]), v(lo[1])), pos2(u(lo[0]), v(hi[1])), pos2(u(hi[0]), v(hi[1])), pos2(u(hi[0]), v(lo[1]))]
}

/// A tree's blocks, each a box of its textures (`cat`), or of its colour
/// where there are none. What lies under the foot is in the ground: only
/// the top of its highest layer shows, as patches of the ground.
pub fn blocks(ctx: &egui::Context, def: &ObjectDef, cat: Option<&massif_assets::Catalogue>) -> Model {
    let [w, h, l] = def.size.map(|s| s as usize);
    let foot = def.anchor[1] as usize;
    let mut atlas = Atlas::new();
    let looks: Vec<Look> = def
        .palette
        .iter()
        .enumerate()
        .map(|(k, state)| {
            let id = state.split('[').next().unwrap_or(state);
            if k == 0 || id.ends_with(":air") {
                return Look::Air;
            }
            let leafy = id.ends_with("leaves") || id.ends_with("needles") || id.contains("leaf_branch") || id.contains("needles_");
            let block = cat.and_then(|c| c.block(id));
            let colour = def.color(k as u16);
            let (tiles, tint) = match (cat, block) {
                (Some(c), Some(b)) => {
                    let top = atlas.tile(c, b.top.as_deref(), b.top_tint);
                    let side = atlas.tile(c, b.side.as_deref().or(b.top.as_deref()), b.side_tint);
                    let bottom = atlas.tile(c, b.bottom.as_deref().or(b.top.as_deref()), b.top_tint);
                    let plain = top == 0 && side == 0;
                    ([top, side, bottom], if plain { colour } else { [255, 255, 255] })
                }
                _ => ([0, 0, 0], colour),
            };
            if id.ends_with("leaf_litter") || id.ends_with("pink_petals") {
                return Look::Flat { tile: tiles[0], tint };
            }
            if id == "minecraft:snow" {
                let layers = state.split("layers=").nth(1).and_then(|s| s.split([',', ']']).next()).and_then(|n| n.parse::<f32>().ok()).unwrap_or(1.0);
                return Look::Box { lo: [0.0; 3], hi: [1.0, layers / 8.0, 1.0], tiles, tint, cut: false, whole: false, axis: 1 };
            }
            if id.ends_with(":vine") {
                // A thin sheet against the side it holds to.
                let side = |s: &str| state.contains(&format!("{s}=true"));
                let (lo, hi) = if side("east") {
                    ([0.94, 0.0, 0.0], [1.0, 1.0, 1.0])
                } else if side("west") {
                    ([0.0; 3], [0.06, 1.0, 1.0])
                } else if side("south") {
                    ([0.0, 0.0, 0.94], [1.0, 1.0, 1.0])
                } else {
                    ([0.0; 3], [1.0, 1.0, 0.06])
                };
                return Look::Box { lo, hi, tiles: [tiles[1]; 3], tint, cut: true, whole: false, axis: 1 };
            }
            let full = leafy || block.map_or(id.ends_with("_log") || id.ends_with("_wood"), |b| b.full_cube);
            // (A log lying along x or z shows its rings at its ends.)
            let axis = if state.contains("axis=x") { 0 } else if state.contains("axis=z") { 2 } else { 1 };
            if full {
                Look::Box { lo: [0.0; 3], hi: [1.0; 3], tiles, tint, cut: leafy, whole: !leafy, axis }
            } else {
                Look::Box { lo: [0.25; 3], hi: [0.75; 3], tiles, tint, cut: false, whole: false, axis }
            }
        })
        .collect();
    let (image, cols) = atlas.image();
    let rows = atlas.tiles.len().div_ceil(cols);
    let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
    let mut m = Model { texture: Some(ctx.load_texture("grown tree blocks", image, options)), ..Default::default() };
    let look = |x: i64, y: i64, z: i64| -> Look {
        if x < 0 || y < 0 || z < 0 || x >= w as i64 || y >= h as i64 || z >= l as i64 {
            return Look::Air;
        }
        looks.get(def.at(x as usize, y as usize, z as usize) as usize).copied().unwrap_or(Look::Air)
    };
    let hides = |x: i64, y: i64, z: i64, leafy: bool| match look(x, y, z) {
        Look::Box { whole, cut, .. } => whole || (leafy && cut),
        _ => false,
    };
    let (ax, az) = (def.anchor[0] as f32, def.anchor[2] as f32);
    for y in foot.saturating_sub(1)..h {
        let under = y < foot;
        for z in 0..l {
            for x in 0..w {
                let (xi, yi, zi) = (x as i64, y as i64, z as i64);
                let o = [x as f32 - ax, y as f32 - foot as f32, z as f32 - az];
                match look(xi, yi, zi) {
                    Look::Air => {}
                    Look::Flat { tile, tint } => {
                        let p = |dx: f32, dz: f32| add(o, [dx, 0.03, dz]);
                        m.quad([p(0.0, 0.0), p(0.0, 1.0), p(1.0, 1.0), p(1.0, 0.0)], tile_uv(tile, cols, rows, [0.0, 0.0], [1.0, 1.0]), shade(tint, lit([0.0, 1.0, 0.0])), false);
                    }
                    Look::Box { lo, hi, tiles, tint, cut, whole, axis } => {
                        let full = whole || cut;
                        let (a, b) = (add(o, lo), add(o, hi));
                        // (+y, -y, +x, -x, +z, -z.)
                        let faces: [[i64; 3]; 6] = [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
                        for (f, d) in faces.iter().enumerate() {
                            if under && f != 0 {
                                continue;
                            }
                            if full && hides(xi + d[0], yi + d[1], zi + d[2], cut) {
                                continue;
                            }
                            // The game's light on a block's faces.
                            let k = [1.0, 0.5, 0.6, 0.6, 0.8, 0.8][f] * if under { 0.85 } else { 1.0 };
                            let c = shade(tint, k);
                            let (x0, y0, z0, x1, y1, z1) = (a[0], a[1], a[2], b[0], b[1], b[2]);
                            let corners = match f {
                                0 => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                                1 => [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
                                2 => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
                                3 => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
                                4 => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
                                _ => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
                            };
                            // Its ends (top and bottom standing) of the ends' texture.
                            let end = f / 2 == [1, 0, 2][axis as usize];
                            let tile = match f {
                                _ if end && f % 2 == 0 => tiles[0],
                                _ if end => tiles[2],
                                _ => tiles[1],
                            };
                            // (The bark's grain along the log.)
                            let along = !end && match axis {
                                0 => f != 2 && f != 3,
                                2 => f == 2 || f == 3,
                                _ => false,
                            };
                            // (The part of the texture the box covers.)
                            let (u0, u1, v0, v1) = match f {
                                0 | 1 => (lo[0], hi[0], lo[2], hi[2]),
                                2 | 3 => (lo[2], hi[2], 1.0 - hi[1], 1.0 - lo[1]),
                                _ => (lo[0], hi[0], 1.0 - hi[1], 1.0 - lo[1]),
                            };
                            let uv = tile_uv(tile, cols, rows, [u0, v0], [u1, v1]);
                            let uv = if along { [uv[1], uv[2], uv[3], uv[0]] } else { uv };
                            m.quad(corners, uv, c, cut);
                        }
                    }
                }
            }
        }
    }
    let reach = (w.max(l) as f32) * 0.5;
    m.frame(reach + 1.5);
    m
}

/// The texture of the trees as they grow, loaded once.
fn atlas(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("massif tree atlas");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let t = ctx.load_texture("tree atlas", tree_atlas::image().clone(), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// A species' bark and leaves, the leaves as green as in the sun.
fn hues(leaf: Leaf) -> ([u8; 3], [u8; 3]) {
    match leaf {
        Leaf::Oak => ([122, 110, 96], [92, 122, 48]),
        Leaf::Beech => ([178, 174, 162], [104, 146, 54]),
        Leaf::Birch => ([232, 228, 218], [110, 148, 58]),
        Leaf::Pine => ([118, 102, 90], [74, 104, 60]),
        Leaf::Spruce => ([120, 98, 84], [54, 86, 62]),
    }
}

fn mix(a: [u8; 3], b: [f32; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] - a[i] as f32) * t.clamp(0.0, 1.0)).round() as u8)
}

/// The tree as it grows before it is laid in blocks (see the module's
/// notes), its leaves `foliage` yellower (below 0) or darker (above), and
/// `snow` on them.
pub fn plant(ctx: &egui::Context, pl: &Plant, foliage: f32, snow: f32) -> Model {
    let mut m = Model { texture: Some(atlas(ctx)), ..Model::default() };
    let foot = pl.limbs.first().and_then(|l| l.first()).map_or([0.0; 3], |j| j.at);
    // (The plant's z is up; its foot at the origin.)
    let at = |p: [f32; 3]| -> V3 { [p[0] - foot[0], p[2], p[1] - foot[1]] };
    let way = |d: [f32; 3]| -> V3 { [d[0], d[2], d[1]] };
    let (bark, green) = hues(pl.leaf);
    let f = foliage.clamp(-1.0, 1.0);
    let green = mix(green, if f < 0.0 { [168.0, 150.0, 58.0] } else { [44.0, 84.0, 40.0] }, f.abs() * 0.6);
    for (i, limb) in pl.limbs.iter().enumerate() {
        let textured = limb.first().is_some_and(|j| j.r > 0.1);
        let mut v = hash(i as u32, 11);
        let mut prev: Option<V3> = None;
        let pts = limb
            .iter()
            .map(|j| {
                let p = at(j.at);
                if let Some(q) = prev {
                    let d = sub(p, q);
                    // (A tile of bark as long as half the way round.)
                    v += dot(d, d).sqrt() / (std::f32::consts::PI * j.r.max(0.04));
                }
                prev = Some(p);
                let t = p[1] / pl.height.max(1.0);
                // A pine's bark orange up high; any foot darker by the ground;
                // a twig greyer.
                let mut c = if pl.leaf == Leaf::Pine && t > 0.4 { mix(bark, [192.0, 116.0, 66.0], (t - 0.4) * 4.0) } else { bark };
                if p[1] < 0.8 {
                    c = mix(c, [60.0, 54.0, 46.0], 0.35 * (1.0 - p[1].max(0.0) / 0.8));
                }
                if !textured {
                    c = mix(c, [84.0, 78.0, 72.0], 0.4);
                }
                if snow > 0.0 && j.r > 0.05 {
                    c = mix(c, [235.0, 238.0, 244.0], snow * 0.35);
                }
                (p, j.r, v, c, j.light)
            })
            .collect();
        m.bands.push(Band { pts, bark: textured.then(|| tree_atlas::bark(pl.leaf)) });
    }
    for c in &pl.cards {
        let (a, along, face) = (at(c.at), way(c.along), way(c.face));
        let half = mul(cross(along, face), c.size * 0.5);
        let top = mul(along, c.size);
        let corners = [sub(a, half), add(a, half), add(add(a, half), top), add(sub(a, half), top)];
        // Lit by its share of the sky, and by the sun on whichever side
        // of it the sun is; yellower in the sun, bluer in the shade.
        let sunny = dot(face, SUN).abs() * c.light;
        let k = ((0.2 + 0.62 * c.light) + 0.5 * sunny) * (1.0 + 0.1 * c.tone);
        let warm = (sunny - 0.25).max(0.0) * 0.35;
        let base = [(green[0] as f32 * (1.0 + warm * 0.7)).min(255.0), (green[1] as f32 * (1.0 + warm * 0.25)).min(255.0), green[2] as f32 * (1.0 - warm * 0.6)];
        let base = [base[0] as u8, base[1] as u8, base[2] as u8];
        let col = shade(snowy(base, face, snow), k);
        let i = [0, 1, 2, 3].map(|j| m.vertex(corners[j], Pos2::ZERO, col));
        for (small, list) in [(false, 0), (true, 1)] {
            let r = tree_atlas::spray(pl.leaf, c.variant, small);
            let uv = [pos2(r.min.x, r.max.y), pos2(r.max.x, r.max.y), pos2(r.max.x, r.min.y), pos2(r.min.x, r.min.y)];
            for j in 0..4 {
                if list == 0 {
                    m.uv[i[j] as usize] = uv[j];
                } else {
                    m.uv_small.push(uv[j]);
                }
            }
        }
        m.quads.push((i, true));
    }
    m.card = pl.cards.iter().map(|c| c.size).sum::<f32>() / pl.cards.len().max(1) as f32;
    let reach = m.pos.iter().chain(m.bands.iter().flat_map(|b| b.pts.iter().map(|p| &p.0))).map(|p| p[0].hypot(p[2])).fold(1.0f32, f32::max);
    m.frame(reach * 1.15 + 1.0);
    m.shadow = Some(shadow(ctx, &m, pl));
    m
}

/// The shadow `m` casts on the ground under the sun, over the ground's
/// square: each card's and each branch's, soft the higher up, and the
/// ground darker at the trunk's foot.
fn shadow(ctx: &egui::Context, m: &Model, pl: &Plant) -> egui::TextureHandle {
    const N: usize = 160;
    let g = m.ground;
    let texel = 2.0 * g / N as f32;
    let mut acc = vec![0.0f32; N * N];
    let mut splat = |p: V3, size: f32, weight: f32| {
        let q = sub(p, mul(SUN, p[1].max(0.0) / SUN[1]));
        let sigma = (size * 0.45 + p[1] * 0.025).max(texel * 0.7) / texel;
        let (cx, cy) = ((q[0] + g) / texel, (q[2] + g) / texel);
        let reach = (sigma * 2.5).ceil() as i32;
        let w = weight / (sigma * sigma * std::f32::consts::TAU) / (texel * texel);
        for y in (cy as i32 - reach).max(0)..(cy as i32 + reach + 1).min(N as i32) {
            for x in (cx as i32 - reach).max(0)..(cx as i32 + reach + 1).min(N as i32) {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                acc[y as usize * N + x as usize] += w * (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp();
            }
        }
    };
    for (q, _) in &m.quads {
        let c = mul(q.iter().fold([0.0; 3], |s, &i| add(s, m.pos[i as usize])), 0.25);
        splat(c, m.card, m.card * m.card * 0.5);
    }
    for b in &m.bands {
        for w in b.pts.windows(2) {
            let (p, r) = (w[0].0, w[0].1);
            if r > 0.03 {
                let len = dot(sub(w[1].0, p), sub(w[1].0, p)).sqrt();
                splat(p, r, 2.0 * r * len);
            }
        }
    }
    let r0 = pl.limbs.first().and_then(|l| l.first()).map_or(0.5, |j| j.r);
    let mut img = egui::ColorImage::new([N, N], vec![Color32::TRANSPARENT; N * N]);
    for y in 0..N {
        for x in 0..N {
            let (wx, wz) = ((x as f32 + 0.5) * texel - g, (y as f32 + 0.5) * texel - g);
            let d = wx.hypot(wz);
            let edge = ((g - d) / (g * 0.2)).clamp(0.0, 1.0);
            let foot = 0.35 * (-(d / (r0 * 2.2)).powi(2)).exp();
            let a = (0.62 * (1.0 - (-0.5 * acc[y * N + x]).exp()) + foot).min(0.8) * edge;
            img.pixels[y * N + x] = Color32::from_black_alpha((a * 255.0) as u8);
        }
    }
    ctx.load_texture("tree shadow", img, egui::TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_shows_its_faces_turned_to_the_eye() {
        let def = ObjectDef::new("t", [1, 2, 1], vec!["minecraft:air".into(), "minecraft:oak_log[axis=y]".into()], vec![1, 1]);
        let m = blocks(&egui::Context::default(), &def, None);
        // Two logs on one another: ten faces, not the two between them.
        assert_eq!(m.quads.len(), 10);
        // Seen from the south, level: the two south faces.
        let mesh = m.mesh(&|p| p, &|p| pos2(p[0], -p[1]), 20.0);
        assert_eq!(mesh.indices.len(), 2 * 6, "the faces turned away are left out");
    }

    /// How long a frame of a grand tree takes (MASSIF_PERF=1, release).
    #[test]
    fn a_frame_of_a_grand_tree_is_quick() {
        if std::env::var_os("MASSIF_PERF").is_none() {
            return;
        }
        use massif_core::treegen::{Engine, TreePreset, TreeScale};
        let p = massif_core::treegen::TreeParams { engine: Engine::Growth, ..TreePreset::Oak.params_at(TreeScale::Grand) };
        let rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(900.0, 900.0));
        let ctx = egui::Context::default();
        let t = std::time::Instant::now();
        let models = [blocks(&ctx, &massif_core::treegen::grow(&p, "t"), None), plant(&ctx, &massif_core::treegen::plant(&p), 0.0, 0.0)];
        eprintln!("built in {:?}", t.elapsed());
        for (name, m) in ["blocks", "plant"].iter().zip(&models) {
            let mut best = std::time::Duration::MAX;
            for k in 0..20 {
                let view = View { yaw: k as f32 * 0.3, ..View::default() };
                let t = std::time::Instant::now();
                let (sy, cy) = view.yaw.sin_cos();
                let (sp, cp) = view.pitch.sin_cos();
                let turn = |p: V3| -> V3 {
                    let (xr, zr) = (p[0] * cy + p[2] * sy, -p[0] * sy + p[2] * cy);
                    [xr, p[1] * cp - zr * sp, zr * cp + p[1] * sp]
                };
                let mesh = m.mesh(&turn, &|v| pos2(rect.center().x + v[0] * 20.0, rect.center().y - v[1] * 20.0), 20.0);
                best = best.min(t.elapsed());
                assert!(!mesh.indices.is_empty());
            }
            eprintln!("{name}: {} quads and {} bands, a frame in {best:?} at best", m.quads.len(), m.bands.len());
        }
    }

    /// Pictures of trees as they grow (MASSIF_TREE_RENDERS=<dir>, and
    /// MASSIF_TREE_SPECIES=oak,beech,…): a grand and a game-sized tree of
    /// the Growth engine each, seen as the window first shows it, turned
    /// low against the sun, and close.
    #[test]
    fn renders_of_trees_as_they_grow() {
        let Some(dir) = std::env::var_os("MASSIF_TREE_RENDERS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        use massif_core::treegen::{Engine, TreeParams, TreePreset, TreeScale};
        let species = std::env::var("MASSIF_TREE_SPECIES").unwrap_or_else(|_| "oak".into());
        let seed: u64 = std::env::var("MASSIF_TREE_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        for name in species.split(',') {
            let preset = match name {
                "beech" => TreePreset::Beech,
                "pine" => TreePreset::Pine,
                "spruce" => TreePreset::Spruce,
                "birch" => TreePreset::Birch,
                _ => TreePreset::Oak,
            };
            for scale in [TreeScale::Grand, TreeScale::Game] {
                let p = TreeParams { engine: Engine::Growth, seed, ..preset.params_at(scale) };
                let t = std::time::Instant::now();
                let pl = massif_core::treegen::plant(&p);
                eprintln!("{name} {scale:?}: {} limbs, {} cards in {:?}", pl.limbs.len(), pl.cards.len(), t.elapsed());
                let model = std::cell::OnceCell::new();
                let views = [View::default(), View { yaw: 2.6, pitch: 0.18, zoom: 1.0 }, View { zoom: 2.6, pitch: 0.3, ..View::default() }];
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1500.0, 560.0)).with_pixels_per_point(2.0).wgpu().build_ui(move |ui| {
                    let m = model.get_or_init(|| plant(ui.ctx(), &pl, 0.0, 0.0));
                    let full = ui.max_rect();
                    ui.painter().rect_filled(full, 0.0, Color32::from_rgb(190, 206, 220));
                    for (k, v) in views.iter().enumerate() {
                        let r = Rect::from_min_size(pos2(full.min.x + k as f32 * 500.0, full.min.y), egui::vec2(500.0, full.height()));
                        m.paint(&ui.painter().with_clip_rect(r), r.shrink(8.0), *v, Color32::from_rgb(118, 128, 98));
                    }
                });
                h.run();
                h.render().expect("rendered").save(dir.join(format!("{name}-{scale:?}-{seed}.png").to_lowercase())).unwrap();
            }
        }
    }

    #[test]
    fn a_plant_is_bands_and_cards() {
        let p = massif_core::treegen::TreePreset::Oak.params();
        let m = plant(&egui::Context::default(), &massif_core::treegen::plant(&p), 0.0, 0.0);
        assert!(m.quads.len() > 100 && m.bands.len() > 50 && m.uv_small.len() == m.uv.len() && m.shadow.is_some());
        assert!(m.radius > 2.0 && m.centre[1] > 1.0 && m.half_height > 2.0, "framed on what stands up: {:?} {} {}", m.centre, m.radius, m.half_height);
        // Seen whole, its bands and cards all in one mesh.
        let mesh = m.mesh(&|p| p, &|p| pos2(p[0], -p[1]), 20.0);
        assert!(mesh.indices.len() > m.quads.len() * 6);
    }
}
