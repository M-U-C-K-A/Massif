//! Pictures of the bridges and of what stands at a crossing: each really
//! laid, in the style in hand, on a piece of land of its own, and drawn in
//! the game's textures, all from the same side and in the same sun. Made away
//! from the frames and kept while the style is the same.

use crate::theme;
use egui::{Color32, Rect, Ui, pos2, vec2};
use glam::{Vec2, Vec3};
use massif_assets::{Catalogue, Texture, Tint};
use massif_core::path::{BridgeKind, Centre, CurveKind, PathPoint, PathSpec, Style, Works};
use rayon::prelude::*;
use std::sync::{Arc, OnceLock};

/// What a picture shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shows {
    /// The bridge the style asks for.
    Automatic,
    Bridge(BridgeKind),
    Centre(Centre),
}

/// Width over height of a picture.
const SHAPE: f32 = 104.0 / 60.0;

type Made = Arc<OnceLock<Option<egui::ColorImage>>>;

/// Paint the picture in `rect`, its corners rounded; until it is made, the
/// ground of a tile.
pub fn paint(ui: &Ui, rect: Rect, round: u8, style: &Style, shows: Shows) {
    use std::hash::{Hash, Hasher};
    let cat = crate::true_color::catalogue();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{style:?}{shows:?}").hash(&mut h);
    cat.as_ref().map(|c| Arc::as_ptr(c) as usize).hash(&mut h);
    let id = egui::Id::unique(("path picture", h.finish()));
    let texture = ui.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)).unwrap_or_else(|| {
        let slot = id.with("made");
        let made: Option<Made> = ui.data(|d| d.get_temp(slot));
        match made {
            None => {
                let made = Made::default();
                ui.data_mut(|d| d.insert_temp(slot, made.clone()));
                let (style, ctx) = (style.clone(), ui.ctx().clone());
                rayon::spawn(move || {
                    let _ = made.set(picture(&style, shows, cat.as_deref()));
                    ctx.request_repaint();
                });
                None
            }
            Some(made) => {
                let img = made.get()?.clone();
                let t = img.map(|i| ui.ctx().load_texture("path picture", i, egui::TextureOptions::LINEAR));
                ui.data_mut(|d| {
                    d.remove::<Made>(slot);
                    d.insert_temp(id, t.clone());
                });
                t
            }
        }
    });
    ui.painter().rect_filled(rect, round, Color32::from_rgb(96, 128, 74));
    if let Some(t) = texture {
        // As much of it as the frame is wide.
        let (w, h) = (t.size()[0] as f32, t.size()[1] as f32);
        let part = (h * rect.width() / rect.height() / w).min(1.0);
        let uv = Rect::from_min_max(pos2(0.5 - part / 2.0, 0.0), pos2(0.5 + part / 2.0, 1.0));
        ui.painter().add(egui::epaint::RectShape::filled(rect, round, Color32::WHITE).with_texture(t.id(), uv));
    } else {
        let _ = theme::accent();
        ui.painter().rect_filled(Rect::from_center_size(rect.center(), vec2(18.0, 2.0)), 1, Color32::from_white_alpha(120));
    }
}

/// The land of the pictures: grass at 70, and for a bridge a bed.
const LAND: i32 = 70;

/// One of them, `None` when there is nothing to see.
pub fn picture(style: &Style, shows: Shows, cat: Option<&Catalogue>) -> Option<egui::ColorImage> {
    use massif_core::tile::{NO_FLUID, Tile};
    use massif_core::world::{Dimension, DimensionKind, World, WorldMeta};
    let style = style.resolved(&|b| crate::path_draft::has_block(cat, b));
    // How long the gap is, its bed, and its water.
    let gap = match shows {
        Shows::Centre(_) => None,
        Shows::Automatic => Some((17, 63, 67)),
        Shows::Bridge(k) => Some(match k {
            BridgeKind::Arches => (20, 62, 67),
            BridgeKind::Towers => (22, 62, 67),
            BridgeKind::Monumental => (30, 61, 67),
            BridgeKind::Humpback => (12, 64, 68),
            BridgeKind::Flat => (17, 64, 67),
            BridgeKind::Covered => (14, 64, 67),
            BridgeKind::Rope => (20, 60, 63),
        }),
    };
    let mut world = World::new(WorldMeta::default());
    let grass = world.registry.terrain_by_name("Grass").map_or(0, |t| t.0);
    let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
    let mut tile = Tile::ground(LAND as f32, grass, NO_FLUID);
    let gravel = world.registry.terrain_by_name("Gravel").map_or(0, |t| t.0);
    // (Its shores not quite straight.)
    let shore = |z: i32| ((z as f32 * 0.55).sin() * 1.3 + (z as f32 * 0.21 + 1.0).sin() * 1.2) * ((z as f32 - 64.0).abs() / 9.0 - 0.6).clamp(0.0, 1.0);
    for i in 0..128 * 128usize {
        let (x, z) = ((i % 128) as i32, (i / 128) as i32);
        if let Some((wide, bed, water)) = gap {
            let into = wide as f32 / 2.0 - (x as f32 + 0.5 - 64.0 - shore(z)).abs();
            if into > 0.0 {
                tile.top.set(i, (LAND as f32 - (into + 0.4) * 3.0).max(bed as f32).floor());
                tile.terrain.set(i, gravel);
                tile.fluid.set(i, water as i16);
            }
        }
    }
    dim.ground_mut().insert(massif_core::TilePos::new(0, 0), tile);
    world.dims = vec![dim];
    let mut works = Works::default();
    if let Shows::Bridge(k) = shows {
        works.bridge = Some(k);
    }
    let width = if gap.is_some() { style.width.clamp(3.0, 5.0) } else { 3.0 };
    let mut spec = PathSpec { style, width, curve: CurveKind::Straight, edges: 0.0, decoration: 0.0, lamps: 0, bridges: true, avoid_trees: false, banks: 2.0, grade: 0.5, seed: 5, works };
    let mut history = massif_core::history::History::new(1);
    history.begin("Path", 0);
    let ways: &[[(f32, f32); 2]] = if gap.is_some() { &[[(24.0, 64.5), (104.0, 64.5)]] } else { &[[(24.0, 64.5), (104.0, 64.5)], [(64.5, 24.0), (64.5, 104.0)]] };
    for (k, way) in ways.iter().enumerate() {
        if let Shows::Centre(c) = shows
            && k == 1
        {
            spec.works.centre = c;
        }
        crate::path_draft::with(cat, |w| massif_core::path::object::lay_as(&mut history, &mut world, 0, &way.map(PathPoint::new), &spec, None, w));
    }
    history.commit();
    let ground = world.dims[0].ground();
    let mut scene = Scene::new(cat);
    for z in Scene::FROM[2]..Scene::FROM[2] + Scene::SIZE[2] {
        for x in Scene::FROM[0]..Scene::FROM[0] + Scene::SIZE[0] {
            let v = ground.view(massif_core::TilePos::containing(x, z))?;
            let i = massif_core::coords::local_index(x, z);
            let (h, f) = (v.top.get(i).floor() as i32, v.fluid.get(i));
            let bed = f != NO_FLUID;
            for y in Scene::FROM[1]..h {
                scene.put([x, y, z], if bed { "minecraft:gravel" } else if y + 1 == h { "minecraft:grass_block" } else if h - y > 3 { "minecraft:stone" } else { "minecraft:dirt" });
            }
            if bed {
                for y in h..f as i32 {
                    scene.put([x, y, z], "minecraft:water");
                }
            }
        }
    }
    // What is in the frame: all that stands of it, and the gap.
    let half = width / 2.0 + 1.0;
    let mut frame = match gap {
        Some((wide, _, water)) => ([64.0 - wide as f32 / 2.0 - 2.0, water as f32, 64.5 - half], [64.0 + wide as f32 / 2.0 + 2.0, LAND as f32 + 2.0, 64.5 + half]),
        None => ([59.0, LAND as f32, 59.0], [70.0, LAND as f32 + 2.0, 70.0]),
    };
    for s in &world.dims[0].structures {
        for sec in &s.sections {
            for &(i, k) in &sec.blocks {
                let at = sec.block(i);
                let state = if s.is_air(k) { "" } else { s.palette[k as usize].as_str() };
                scene.put(at, state);
                if !state.is_empty() && at[1] > LAND && (at[0] - 64).abs() < 40 {
                    let at = at.map(|v| v as f32);
                    frame.0 = std::array::from_fn(|a| frame.0[a].min(at[a]));
                    frame.1 = std::array::from_fn(|a| frame.1[a].max(at[a] + 1.0));
                }
            }
        }
    }
    Some(scene.draw(frame))
}

/// Pixels of a picture across.
const ACROSS: usize = 416;

/// The blocks of a picture, and what each is drawn as.
struct Scene<'a> {
    cat: Option<&'a Catalogue>,
    /// The kind of each block (0: air).
    blocks: Vec<u16>,
    kinds: Vec<Kind>,
    known: std::collections::HashMap<String, u16>,
}

/// How a kind of block is drawn.
struct Kind {
    parts: Vec<Part>,
    /// Leaves of a plant, corner to corner.
    cross: bool,
    water: bool,
    side: Option<Texture>,
    top: Option<Texture>,
    plain: [u8; 3],
    /// The way a log lies (0: across, 2: in depth).
    lies: Option<usize>,
}

/// Where a ray meets something: how far, the way it faces, and its colour.
struct Hit {
    far: f32,
    out: Vec3,
    color: Vec3,
    water: bool,
}

impl<'a> Scene<'a> {
    const FROM: [i32; 3] = [4, 56, 0];
    const SIZE: [i32; 3] = [120, 48, 116];

    fn new(cat: Option<&'a Catalogue>) -> Self {
        let n = Self::SIZE.iter().map(|s| *s as usize).product();
        Self { cat, blocks: vec![0; n], kinds: vec![Kind { parts: Vec::new(), cross: false, water: false, side: None, top: None, plain: [0; 3], lies: None }], known: Default::default() }
    }

    fn index(c: [i32; 3]) -> Option<usize> {
        let q = [c[0] - Self::FROM[0], c[1] - Self::FROM[1], c[2] - Self::FROM[2]];
        (0..3).all(|a| (0..Self::SIZE[a]).contains(&q[a])).then(|| (q[1] * Self::SIZE[2] * Self::SIZE[0] + q[2] * Self::SIZE[0] + q[0]) as usize)
    }

    fn put(&mut self, c: [i32; 3], state: &str) {
        let Some(i) = Self::index(c) else { return };
        if state.is_empty() {
            self.blocks[i] = 0;
            return;
        }
        let k = match self.known.get(state) {
            Some(k) => *k,
            None => {
                let id = state.split('[').next().unwrap_or(state);
                let block = self.cat.and_then(|c| c.block(id));
                let of = |key: &Option<String>, tint: Tint| -> Option<Texture> { key.as_ref().and_then(|k| self.cat?.texture(k)).map(|t| t.tinted(tint)) };
                let (side, top) = match block {
                    Some(b) => (of(&b.side, b.side_tint).or_else(|| of(&b.top, b.top_tint)), of(&b.top, b.top_tint).or_else(|| of(&b.side, b.side_tint))),
                    None => (None, None),
                };
                let lies = if state.contains("axis=x") { Some(0) } else if state.contains("axis=z") { Some(2) } else { None };
                self.kinds.push(Kind { parts: parts(state), cross: block.is_some_and(|b| b.cross), water: id == "minecraft:water", side, top, plain: massif_core::objects::guess_color(state), lies });
                let k = self.kinds.len() as u16 - 1;
                self.known.insert(state.to_owned(), k);
                k
            }
        };
        self.blocks[i] = k;
    }

    /// The first thing met from `o` along `d`, the water too when asked.
    fn cast(&self, o: Vec3, d: Vec3, water: bool) -> Option<Hit> {
        let mut c = [o.x.floor() as i32, o.y.floor() as i32, o.z.floor() as i32];
        let (oa, da) = (o.to_array(), d.to_array());
        let mut next = [0.0f32; 3];
        let mut step = [0i32; 3];
        for a in 0..3 {
            step[a] = if da[a] > 0.0 { 1 } else { -1 };
            let edge = c[a] as f32 + (da[a] > 0.0) as i32 as f32;
            next[a] = if da[a].abs() < 1e-6 { f32::MAX } else { (edge - oa[a]) / da[a] };
        }
        for _ in 0..400 {
            if let Some(i) = Self::index(c) {
                let k = self.blocks[i];
                if k != 0
                    && let Some(h) = self.meet(&self.kinds[k as usize], c, o, d, water)
                {
                    return Some(h);
                }
            } else if (0..3).any(|a| (c[a] - Self::FROM[a]) * step[a] > Self::SIZE[a].max(0) * (step[a] > 0) as i32) {
                return None;
            }
            let a = if next[0] < next[1] && next[0] < next[2] { 0 } else if next[1] < next[2] { 1 } else { 2 };
            c[a] += step[a];
            next[a] += 1.0 / da[a].abs();
        }
        None
    }

    fn meet(&self, k: &Kind, c: [i32; 3], o: Vec3, d: Vec3, water: bool) -> Option<Hit> {
        if k.water && !water {
            return None;
        }
        let from = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32);
        let l = o - from;
        let mut best: Option<Hit> = None;
        let mut take = |far: f32, out: Vec3, t: &Option<Texture>, u: f32, v: f32| {
            if far <= 1e-4 || best.as_ref().is_some_and(|b| b.far <= far) {
                return;
            }
            let rgba = match t {
                Some(t) => {
                    let (w, h) = (t.width as usize, t.width.min(t.height) as usize);
                    let at = (((v.clamp(0.0, 0.999) * h as f32) as usize) * w + (u.clamp(0.0, 0.999) * w as f32) as usize) * 4;
                    [t.rgba[at], t.rgba[at + 1], t.rgba[at + 2], t.rgba[at + 3]]
                }
                None => [k.plain[0], k.plain[1], k.plain[2], 255],
            };
            if rgba[3] >= 110 {
                best = Some(Hit { far, out, color: Vec3::new(rgba[0] as f32, rgba[1] as f32, rgba[2] as f32) / 255.0, water: k.water });
            }
        };
        if k.cross {
            for s in [1.0f32, -1.0] {
                // The planes x = z, and x = 1 - z.
                let (a, b) = (l.x - s * l.z - if s > 0.0 { 0.0 } else { 1.0 }, d.x - s * d.z);
                if b.abs() > 1e-6 {
                    let q = l + d * (-a / b);
                    if (0.0..1.0).contains(&q.x) && (0.0..1.0).contains(&q.y) && (0.0..1.0).contains(&q.z) {
                        take(-a / b, Vec3::Y, &k.side, q.x, 1.0 - q.y);
                    }
                }
            }
            return best;
        }
        for (a, b) in &k.parts {
            let (la, da) = (l.to_array(), d.to_array());
            let (mut enter, mut leave, mut axis) = (f32::MIN, f32::MAX, 0);
            for i in 0..3 {
                let (mut p, mut q) = ((a[i] - la[i]) / da[i], (b[i] - la[i]) / da[i]);
                if p > q {
                    std::mem::swap(&mut p, &mut q);
                }
                if p > enter {
                    (enter, axis) = (p, i);
                }
                leave = leave.min(q);
            }
            if enter > leave || leave < 0.0 {
                continue;
            }
            let q = l + d * enter;
            let mut out = [0.0; 3];
            out[axis] = -da[axis].signum();
            let (mut u, mut v) = match axis {
                0 => (q.z, 1.0 - q.y),
                1 => (q.x, q.z),
                _ => (q.x, 1.0 - q.y),
            };
            let end = k.lies.map_or(axis == 1, |l| l == axis);
            // (The bark of a log runs along it.)
            if k.lies == Some(0) && axis != 0 || k.lies == Some(2) && axis == 0 {
                (u, v) = (v, u);
            }
            take(enter, Vec3::from_array(out), if end { &k.top } else { &k.side }, u, v);
        }
        best
    }

    /// The colour seen from `o` along `d`.
    fn see(&self, o: Vec3, d: Vec3) -> Vec3 {
        // The sun from behind the eyes, over their left shoulder.
        let sun = Vec3::new(-0.5, 0.78, 0.42).normalize();
        let lit = |o: Vec3, h: &Hit| -> Vec3 {
            let at = o + d * h.far + h.out * 0.002;
            let facing = h.out.dot(sun).max(0.0);
            let bright = if facing > 0.0 && self.cast(at, sun, false).is_none() { facing } else { 0.0 };
            let sky = 0.44 + 0.12 * h.out.y + 0.05 * h.out.z;
            h.color * (Vec3::new(sky * 0.94, sky, sky * 1.1) + Vec3::new(1.0, 0.95, 0.84) * bright * 0.8)
        };
        // (Past the end of the land, that before its bridge again.)
        let Some((o, h)) = self.cast(o, d, true).map(|h| (o, h)).or_else(|| {
            let o = o + d * (-o.z / d.z) + Vec3::Z * 36.0;
            Some((o, self.cast(o, d, true)?))
        }) else {
            return Vec3::new(0.36, 0.5, 0.26);
        };
        if !h.water {
            return lit(o, &h);
        }
        // Water: its bed through it, darker the deeper, and the sky on it.
        let top = o + d * h.far;
        let (bed, deep) = self.cast(top, d, false).map_or((Vec3::ZERO, 6.0), |b| {
            let q = Hit { far: h.far + b.far, ..b };
            (lit(o, &q), b.far)
        });
        let clear = (-deep * 0.3).exp() * 0.75;
        let shade = if self.cast(top + Vec3::Y * 0.01, sun, false).is_none() { 1.0 } else { 0.72 };
        let ripple = 1.0 + 0.05 * ((top.x * 1.9 + (top.z * 1.3).sin()).sin() * (top.z * 2.3).cos());
        bed * Vec3::new(0.62, 0.86, 0.96) * clear + Vec3::new(0.16, 0.38, 0.62) * (1.0 - clear) * shade * ripple
    }

    /// The box `frame` whole in a picture.
    fn draw(&self, (lo, hi): ([f32; 3], [f32; 3])) -> egui::ColorImage {
        let (turn, dip) = (0.5f32, 0.42f32);
        let d = Vec3::new(-turn.sin() * dip.cos(), -dip.sin(), -turn.cos() * dip.cos());
        let right = d.cross(Vec3::Y).normalize();
        let up = right.cross(d);
        let (mut a, mut b) = (Vec2::MAX, Vec2::MIN);
        for k in 0..8 {
            let p = Vec3::new([lo[0], hi[0]][k & 1], [lo[1], hi[1]][k >> 1 & 1], [lo[2], hi[2]][k >> 2]);
            let q = Vec2::new(p.dot(right), p.dot(up));
            (a, b) = (a.min(q), b.max(q));
        }
        let size = [ACROSS, (ACROSS as f32 / SHAPE).round() as usize];
        // Blocks across it, with some room round what it shows.
        let wide = ((b.x - a.x) * 1.06).max((b.y - a.y) * 1.1 * SHAPE);
        let px = wide / size[0] as f32;
        let m = (a + b) / 2.0;
        // (The plane the eyes are in, before all of it.)
        let back = Vec3::new(64.0, 70.0, 64.0).dot(d) - 62.0;
        let rows: Vec<Vec<Color32>> = (0..size[1])
            .into_par_iter()
            .map(|j| {
                (0..size[0])
                    .map(|i| {
                        let mut sum = Vec3::ZERO;
                        for (du, dv) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                            let u = m.x + (i as f32 + du - size[0] as f32 / 2.0) * px;
                            let v = m.y - (j as f32 + dv - size[1] as f32 / 2.0) * px;
                            sum += self.see(right * u + up * v + d * back, d).min(Vec3::ONE);
                        }
                        let c = sum * (255.0 / 4.0);
                        Color32::from_rgb(c.x as u8, c.y as u8, c.z as u8)
                    })
                    .collect()
            })
            .collect();
        egui::ColorImage::new(size, rows.concat())
    }
}

/// A box within a block: from and to, across, up, and in depth (0: its
/// back).
type Part = ([f32; 3], [f32; 3]);

/// The boxes a block is drawn as, and whether they are of its own shape
/// rather than a whole cube.
fn parts(state: &str) -> Vec<Part> {
    let id = state.split('[').next().unwrap_or(state).trim_start_matches("minecraft:");
    let is = |p: &str| state.split(['[', ',', ']']).any(|s| s == p);
    let linked = |side: &str| ["true", "low", "tall"].iter().any(|v| is(&format!("{side}={v}")));
    let all = ([0.0; 3], [1.0; 3]);
    if id.ends_with("_slab") {
        return vec![if is("type=double") { all } else if is("type=top") { ([0.0, 0.5, 0.0], [1.0; 3]) } else { ([0.0; 3], [1.0, 0.5, 1.0]) }];
    }
    if id.ends_with("_stairs") {
        let top = is("half=top");
        let (low, high) = if top { ((0.5, 1.0), (0.0, 0.5)) } else { ((0.0, 0.5), (0.5, 1.0)) };
        let (a, b) = if is("facing=east") {
            ([0.5, 0.0], [1.0, 1.0])
        } else if is("facing=west") {
            ([0.0, 0.0], [0.5, 1.0])
        } else if is("facing=south") {
            ([0.0, 0.5], [1.0, 1.0])
        } else {
            ([0.0, 0.0], [1.0, 0.5])
        };
        return vec![([0.0, low.0, 0.0], [1.0, low.1, 1.0]), ([a[0], high.0, a[1]], [b[0], high.1, b[1]])];
    }
    let bars = |r: f32, up: f32, rails: &[(f32, f32)]| -> Vec<Part> {
        let (a, b) = (0.5 - r, 0.5 + r);
        let mut out = Vec::new();
        for &(lo, hi) in rails {
            let t = r * 0.75;
            let (c, d) = (0.5 - t, 0.5 + t);
            for (side, from, to) in [("north", [c, lo, 0.0], [d, hi, a]), ("west", [0.0, lo, c], [a, hi, d]), ("east", [b, lo, c], [1.0, hi, d]), ("south", [c, lo, b], [d, hi, 1.0])] {
                if linked(side) {
                    out.push((from, to));
                }
            }
        }
        if up > 0.0 {
            out.insert(out.iter().position(|p| p.0[2] >= b).unwrap_or(out.len()), ([a, 0.0, a], [b, up, b]));
        }
        out
    };
    if id.ends_with("_fence") {
        return bars(0.125, 1.0, &[(0.38, 0.56), (0.75, 0.94)]);
    }
    if id.ends_with("_wall") && !id.contains("sign") {
        return bars(0.25, if is("up=false") { 0.0 } else { 1.0 }, &[(0.0, 0.875)]);
    }
    if id.ends_with("bars") || id.ends_with("glass_pane") {
        return bars(0.07, 1.0, &[(0.0, 1.0)]);
    }
    if id.ends_with("lantern") && !id.contains("sea") && !id.contains("jack") {
        return vec![if is("hanging=true") { ([0.31, 0.06, 0.31], [0.69, 0.75, 0.69]) } else { ([0.31, 0.0, 0.31], [0.69, 0.56, 0.69]) }];
    }
    if id.ends_with("chain") {
        return vec![if is("axis=x") { ([0.0, 0.44, 0.44], [1.0, 0.56, 0.56]) } else { ([0.44, 0.0, 0.44], [0.56, 1.0, 0.56]) }];
    }
    if id.ends_with("torch") || id.ends_with("rod") {
        return vec![([0.43, 0.0, 0.43], [0.57, 0.62, 0.57])];
    }
    if id.ends_with("_trapdoor") {
        let open = is("open=true");
        return vec![match (open, is("half=top")) {
            (false, true) => ([0.0, 0.81, 0.0], [1.0; 3]),
            (false, false) => ([0.0; 3], [1.0, 0.19, 1.0]),
            _ if is("facing=south") => ([0.0; 3], [1.0, 1.0, 0.19]),
            _ if is("facing=north") => ([0.0, 0.0, 0.81], [1.0; 3]),
            _ if is("facing=east") => ([0.0; 3], [0.19, 1.0, 1.0]),
            _ => ([0.81, 0.0, 0.0], [1.0; 3]),
        }];
    }
    if id.ends_with("_carpet") || id.ends_with("_plate") || id == "snow" {
        return vec![([0.0; 3], [1.0, 0.07, 1.0])];
    }
    if id.ends_with("sign") {
        return vec![([0.45, 0.0, 0.45], [0.55, 0.55, 0.55]), ([0.0, 0.55, 0.45], [1.0, 1.0, 0.55])];
    }
    if id == "water" {
        return vec![([0.0; 3], [1.0, 0.88, 1.0])];
    }
    vec![all]
}
