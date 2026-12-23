//! The pictures of the Workshop's cards that Massif draws itself, on the
//! covers' thread, for a package whose index has no picture made for it. A
//! map and a graph's palettes are land, seen as a photograph is, under a low
//! warm sun with a sky and haze ([`Scene::draw`]). What a pack holds is cut
//! out, on a clear ground: brushes as tiles of their relief, trees in a row,
//! a structure alone, grounds as cubes, patterns as squares, the blocks seen
//! from a corner without perspective ([`Scene::cut`]). One renderer on the
//! processor for all: rays through a box of blocks.

use image::{Rgba, RgbaImage};
use massif_core::objects::ObjectDef;

/// The size of a picture drawn, 16:9.
pub const SIZE: [u32; 2] = [640, 360];

// ------------------------------------------------------------- brushes

/// A brush image's heights, `n × n`, read at their full 16 bits: a
/// picture with a clear ground reads its opacity, one with a light ground
/// is a dark brush.
pub fn brush_heights(img: &image::DynamicImage, n: u32) -> Vec<f32> {
    let small = img.resize_exact(n, n, image::imageops::FilterType::Triangle);
    if small.color().has_alpha() && small.to_rgba8().pixels().any(|p| p[3] < 250) {
        return small.to_rgba16().pixels().map(|p| p[3] as f32 / 65535.0 * (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 65535.0).collect();
    }
    let g = small.to_luma16();
    let v: Vec<f32> = g.pixels().map(|p| p[0] as f32 / 65535.0).collect();
    let corners = [0, n as usize - 1, (n as usize - 1) * n as usize, n as usize * n as usize - 1].iter().map(|&i| v[i]).sum::<f32>() / 4.0;
    if corners > 0.5 { v.iter().map(|&x| (corners - x).max(0.0)).collect() } else { v.iter().map(|&x| (x - corners).max(0.0)).collect() }
}

// ------------------------------------------------------------- the scene

/// Water, in [`Scene::blocks`].
const WATER: u8 = 1;
const TURF: [u8; 3] = [88, 122, 54];
const EARTH: [u8; 3] = [121, 96, 66];

/// A box of blocks on a plain that goes on to the horizon.
pub struct Scene {
    /// Along x, up, along z.
    size: [usize; 3],
    /// Each block's place in `colours`; 0: air, [`WATER`].
    blocks: Vec<u8>,
    colours: Vec<[u8; 3]>,
    /// A column's highest block and one more: what a ray passes over.
    tops: Vec<u16>,
    /// The plain, around and under what is open: how high its ground is, its
    /// colour.
    plain: (f32, [u8; 3]),
    /// What the camera looks at, from which side (degrees, 0 from +z, turning
    /// to +x) and height (degrees), how far and how wide it sees (degrees).
    look: ([f32; 3], f32, f32, f32, f32),
}

type V = [f32; 3];
fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mul(a: V, k: f32) -> V { a.map(|v| v * k) }
fn dot(a: V, b: V) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn unit(a: V) -> V { mul(a, 1.0 / dot(a, a).sqrt().max(1e-9)) }
fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn lerp(a: V, b: V, t: f32) -> V { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) }
fn linear(c: [u8; 3]) -> V { c.map(|v| (v as f32 / 255.0).powf(2.2)) }

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let h = (x as u32).wrapping_mul(0x9E37_79B9) ^ (y as u32).wrapping_mul(0xC2B2_AE3D) ^ (z as u32).wrapping_mul(0x1656_67B1);
    let h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    let h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Noise that rolls, 0 to 1, over about `scale` blocks.
fn rolling(x: f32, z: f32, scale: f32, seed: i32) -> f32 {
    let (x, z) = (x / scale, z / scale);
    let (i, j) = (x.floor(), z.floor());
    let (u, v) = (x - i, z - j);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let at = |a: i32, b: i32| hash(i as i32 + a, seed, j as i32 + b);
    let (top, low) = (at(0, 0) + (at(1, 0) - at(0, 0)) * u, at(0, 1) + (at(1, 1) - at(0, 1)) * u);
    top + (low - top) * v
}

/// What a ray meets.
struct Hit {
    at: V,
    normal: V,
    colour: V,
    water: bool,
}

impl Scene {
    fn new(size: [usize; 3], plain: (f32, [u8; 3])) -> Self {
        Self { size, blocks: vec![0; size[0] * size[1] * size[2]], colours: vec![[0; 3], [40, 88, 120]], tops: vec![0; size[0] * size[2]], plain, look: ([0.0; 3], 0.0, 20.0, 100.0, 34.0) }
    }

    /// The place of a colour among the scene's (the nearest once it holds
    /// as many as it can).
    fn colour(&mut self, c: [u8; 3]) -> u8 {
        if let Some(k) = self.colours.iter().skip(2).position(|q| *q == c) {
            return k as u8 + 2;
        }
        if self.colours.len() < 256 {
            self.colours.push(c);
            return (self.colours.len() - 1) as u8;
        }
        let far = |q: &[u8; 3]| (0..3).map(|k| (q[k] as i32 - c[k] as i32).pow(2)).sum::<i32>();
        (2..256).min_by_key(|&k| far(&self.colours[k])).unwrap_or(2) as u8
    }

    fn set(&mut self, x: i32, y: i32, z: i32, k: u8) {
        let [w, h, l] = self.size;
        if x < 0 || y < 0 || z < 0 || x as usize >= w || y as usize >= h || z as usize >= l || k == 0 {
            return;
        }
        let (x, y, z) = (x as usize, y as usize, z as usize);
        self.blocks[(z * w + x) * h + y] = k;
        let top = &mut self.tops[z * w + x];
        *top = (*top).max(y as u16 + 1);
    }

    /// A column of ground up to `top`, its last `deep` blocks of `colour`,
    /// earth under them.
    fn ground(&mut self, x: usize, z: usize, top: f32, colour: [u8; 3], deep: i32) {
        let k = self.colour(colour);
        let earth = self.colour(EARTH);
        let top = top.round() as i32;
        for y in 0..=top {
            self.set(x as i32, y, z as i32, if y + deep > top { k } else { earth });
        }
    }

    /// An object standing on `y`, its middle at `x`, `z`, turned `turn`
    /// quarter turns.
    fn place(&mut self, o: &ObjectDef, x: i32, y: i32, z: i32, turn: usize) {
        let [w, h, l] = o.size.map(|s| s as usize);
        for k in 0..o.palette.len().min(u16::MAX as usize) as u16 {
            if k > 0 {
                self.colour(o.color(k));
            }
        }
        let own: Vec<u8> = (0..o.palette.len()).map(|k| if k == 0 { 0 } else { self.colour(o.color(k as u16)) }).collect();
        for oy in 0..h {
            for oz in 0..l {
                for ox in 0..w {
                    let k = o.at(ox, oy, oz) as usize;
                    if k == 0 || k >= own.len() {
                        continue;
                    }
                    let (a, b) = (ox as i32 - w as i32 / 2, oz as i32 - l as i32 / 2);
                    let (a, b) = match turn % 4 { 0 => (a, b), 1 => (b, -a), 2 => (-a, -b), _ => (-b, a) };
                    self.set(x + a, y + oy as i32, z + b, own[k]);
                }
            }
        }
    }

    /// The first block met from `from` along `dir`, before `far`.
    fn cast(&self, from: V, dir: V, far: f32) -> Option<Hit> {
        let [w, h, l] = self.size.map(|s| s as f32);
        // Into the box.
        let (mut near, mut end) = (0.0f32, far);
        for (k, side) in [w, h, l].into_iter().enumerate() {
            if dir[k].abs() < 1e-9 {
                if from[k] < 0.0 || from[k] > side {
                    end = -1.0;
                }
                continue;
            }
            let (a, b) = ((0.0 - from[k]) / dir[k], (side - from[k]) / dir[k]);
            near = near.max(a.min(b));
            end = end.min(a.max(b));
        }
        // The plain, met before the box: nothing of its sides shows under it.
        let plain = if dir[1] < -1e-6 { Some((self.plain.0 - from[1]) / dir[1]).filter(|t| *t > 0.0).unwrap_or(f32::MAX) } else { f32::MAX };
        if near < end && plain > near {
            let start = add(from, mul(dir, near + 1e-3));
            let mut cell = [start[0].floor(), start[1].floor(), start[2].floor()].map(|v| v as i32);
            let step = dir.map(|d| if d > 0.0 { 1i32 } else { -1 });
            let each = dir.map(|d| if d.abs() < 1e-9 { f32::MAX } else { 1.0 / d.abs() });
            let mut next: V = std::array::from_fn(|k| if dir[k].abs() < 1e-9 { f32::MAX } else { near + 1e-3 + ((if dir[k] > 0.0 { cell[k] as f32 + 1.0 } else { cell[k] as f32 }) - start[k]) / dir[k] });
            let mut t = near;
            let mut side = if near > 0.0 { (0..3).max_by(|&a, &b| { let into = |k: usize| if dir[k].abs() < 1e-9 { f32::MIN } else { ((if dir[k] > 0.0 { 0.0 } else { self.size[k] as f32 }) - from[k]) / dir[k] }; into(a).total_cmp(&into(b)) }).unwrap_or(1) } else { 1 };
            while t < end {
                if (0..3).any(|k| cell[k] < 0 || cell[k] >= self.size[k] as i32) {
                    break;
                }
                let column = cell[2] as usize * self.size[0] + cell[0] as usize;
                if (cell[1] as u16) < self.tops[column] {
                    let k = self.blocks[column * self.size[1] + cell[1] as usize];
                    if k != 0 {
                        let mut normal = [0.0; 3];
                        normal[side] = -step[side] as f32;
                        let grain = 0.9 + 0.2 * hash(cell[0], cell[1], cell[2]);
                        return Some(Hit { at: add(from, mul(dir, t)), normal, colour: mul(linear(self.colours[k as usize]), grain), water: k == WATER });
                    }
                } else if dir[1] >= 0.0 && cell[1] as usize >= self.size[1] {
                    break;
                }
                side = if next[0] < next[1] { if next[0] < next[2] { 0 } else { 2 } } else if next[1] < next[2] { 1 } else { 2 };
                t = next[side];
                next[side] += each[side];
                cell[side] += step[side];
            }
        }
        (plain < far).then(|| {
            let at = add(from, mul(dir, plain));
            let n = 0.86 + 0.24 * rolling(at[0], at[2], 9.0, 3) + 0.2 * (hash(at[0].floor() as i32, 0, at[2].floor() as i32) - 0.5);
            let water = self.plain.1 == self.colours[WATER as usize];
            Hit { at, normal: [0.0, 1.0, 0.0], colour: mul(linear(self.plain.1), if water { 1.0 } else { n }), water }
        })
    }

    /// The picture: a sun low at the left behind the camera, a sky, haze.
    pub fn draw(&self, [width, height]: [u32; 2]) -> RgbaImage {
        const SAMPLES: usize = 8;
        let (target, side, up, distance, fov) = self.look;
        let (side, up) = (side.to_radians(), up.to_radians());
        let back = [side.sin() * up.cos(), up.sin(), side.cos() * up.cos()];
        let eye = add(target, mul(back, distance));
        let forward = mul(back, -1.0);
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let above = cross(right, forward);
        // The sun, from the left of the image and a little behind.
        let sun = { let a = side - 65f32.to_radians(); let e = 30f32.to_radians(); [a.sin() * e.cos(), e.sin(), a.cos() * e.cos()] };
        let sunlight = [2.5, 2.05, 1.45];
        let sky = |d: V| -> V {
            let h = d[1].max(0.0).powf(0.55);
            let glow = dot(d, sun).max(0.0).powi(6) * 0.25;
            add(lerp([0.70, 0.74, 0.78], [0.16, 0.34, 0.70], h), [glow, glow * 0.8, glow * 0.5])
        };
        let half = (fov.to_radians() * 0.5).tan();
        let pixel = |x: u32, y: u32| -> V {
            let mut sum = [0.0; 3];
            for s in 0..SAMPLES {
                let r = |k: i32| hash(x as i32 * 7 + k, y as i32 * 13 + s as i32, s as i32 * 31 + k);
                let (u, v) = (((s % 4) as f32 + r(1)) / 4.0, ((s / 4) as f32 + r(2)) / 2.0);
                let sx = ((x as f32 + u) / width as f32 * 2.0 - 1.0) * half * width as f32 / height as f32;
                let sy = (1.0 - (y as f32 + v) / height as f32 * 2.0) * half;
                let dir = unit(add(forward, add(mul(right, sx), mul(above, sy))));
                let far = distance * 14.0;
                let Some(hit) = self.cast(eye, dir, far) else {
                    sum = add(sum, sky(dir));
                    continue;
                };
                let from = add(hit.at, mul(hit.normal, 2e-2));
                let toward = unit(add(sun, mul([r(3) - 0.5, r(4) - 0.5, r(5) - 0.5], 0.03)));
                let lit = dot(hit.normal, sun).max(0.0);
                let direct = if lit > 0.0 && self.cast(from, toward, distance * 3.0).is_none() { lit } else { 0.0 };
                // One ray about for the sky's light and what the ground
                // sends back.
                let (a, z) = (r(6) * std::f32::consts::TAU, r(7) * 2.0 - 1.0);
                let ring = (1.0 - z * z).max(0.0).sqrt();
                let about = unit(add(hit.normal, mul([ring * a.cos(), z, ring * a.sin()], 0.98)));
                let around = match self.cast(from, about, 26.0) {
                    Some(b) => mul(b.colour, 0.55),
                    None => if about[1] > 0.0 { sky(about) } else { mul(linear(self.plain.1), 0.6) },
                };
                let mut c: V = std::array::from_fn(|k| hit.colour[k] * (sunlight[k] * direct + around[k] * 0.95));
                if hit.water {
                    let mirror = [dir[0], -dir[1], dir[2]];
                    let f = 0.04 + 0.96 * (1.0 - (-dir[1]).clamp(0.0, 1.0)).powi(5);
                    let seen = match self.cast(from, mirror, distance * 2.0) { Some(b) => mul(b.colour, 1.2), None => sky(mirror) };
                    c = lerp(c, seen, (f + 0.12).min(1.0));
                }
                let gone = add(hit.at, mul(eye, -1.0));
                let haze = 1.0 - (-(dot(gone, gone).sqrt() - distance * 0.8).max(0.0) / (distance * 5.0)).exp();
                sum = add(sum, lerp(c, sky([dir[0], 0.02, dir[2]]), haze));
            }
            // An S curve that keeps the bright from burning, then the display's.
            mul(sum, 1.0 / SAMPLES as f32).map(|v| { let v = v * 0.92; ((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14)).clamp(0.0, 1.0).powf(1.0 / 2.2) })
        };
        let mut out = RgbaImage::new(width, height);
        let row = width as usize * 4;
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        let rows = (height as usize).div_ceil(threads);
        std::thread::scope(|scope| {
            for (k, part) in out.chunks_mut(rows * row).enumerate() {
                let pixel = &pixel;
                scope.spawn(move || {
                    for (i, px) in part.chunks_mut(4).enumerate() {
                        let c = pixel((i % width as usize) as u32, (k * rows + i / width as usize) as u32);
                        px.copy_from_slice(&Rgba([(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]).0);
                    }
                });
            }
        });
        out
    }
}

/// How a box of blocks is seen when it is cut out: turned `yaw` degrees and
/// from `pitch` above, without perspective. To the right, up and towards the
/// eye.
fn axes(yaw: f32, pitch: f32) -> [V; 3] {
    let (a, b) = (yaw.to_radians(), pitch.to_radians());
    let right = [a.cos(), 0.0, -a.sin()];
    let back = [a.sin() * b.cos(), b.sin(), a.cos() * b.cos()];
    [right, cross(back, right), back]
}

/// How wide and how high a box of `size` is so, in blocks.
fn extent(size: [usize; 3], [right, up, _]: [V; 3]) -> [f32; 2] {
    [right, up].map(|a| (0..3).map(|k| a[k].abs() * size[k] as f32).sum())
}

impl Scene {
    /// The blocks alone, `px` pixels each, on a clear ground, in an even
    /// light from above and the left.
    fn cut(&self, yaw: f32, pitch: f32, px: f32) -> RgbaImage {
        const SAMPLES: usize = 8;
        let all = axes(yaw, pitch);
        let [right, up, back] = all;
        let [wide, high] = extent(self.size, all);
        let (width, height) = ((wide * px).ceil().max(1.0) as u32, (high * px).ceil().max(1.0) as u32);
        let middle = self.size.map(|s| s as f32 * 0.5);
        let away = wide + high + self.size.iter().sum::<usize>() as f32;
        // The ways the light about comes from: the same for every pixel, so
        // that a face is smooth.
        let about: [V; SAMPLES] = std::array::from_fn(|s| {
            let (a, z) = (s as f32 * 2.4, (s as f32 + 0.5) / SAMPLES as f32 * 2.0 - 1.0);
            let ring = (1.0f32 - z * z).sqrt();
            [ring * a.cos(), z, ring * a.sin()]
        });
        RgbaImage::from_fn(width, height, |x, y| {
            let (mut sum, mut met) = ([0.0; 3], 0.0f32);
            for (s, way) in about.iter().enumerate() {
                let (u, v) = (((s % 4) as f32 + 0.5) / 4.0, ((s / 4) as f32 + 0.5) / 2.0);
                let (sx, sy) = ((x as f32 + u - width as f32 * 0.5) / px, (height as f32 * 0.5 - y as f32 - v) / px);
                let from = add(add(middle, mul(back, away)), add(mul(right, sx), mul(up, sy)));
                let Some(hit) = self.cast(from, mul(back, -1.0), away * 2.0) else { continue };
                let face = if hit.normal[1].abs() > 0.5 { 1.0 } else if dot(hit.normal, right) < 0.0 { 0.70 } else { 0.42 };
                let open = self.cast(add(hit.at, mul(hit.normal, 2e-2)), unit(add(mul(hit.normal, 1.02), *way)), 5.0).is_none();
                sum = add(sum, mul(hit.colour, face * if open { 1.0 } else { 0.42 }));
                met += 1.0;
            }
            if met == 0.0 {
                return Rgba([0; 4]);
            }
            let c = mul(sum, 1.0 / met).map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
            Rgba([c[0], c[1], c[2], (met / SAMPLES as f32 * 255.0) as u8])
        })
    }
}

/// `img` without the clear rows and columns around what it shows.
fn trimmed(img: &RgbaImage) -> RgbaImage {
    let (mut lo, mut hi) = ([u32::MAX; 2], [0u32; 2]);
    for (x, y, _) in img.enumerate_pixels().filter(|(_, _, p)| p[3] > 0) {
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x + 1), hi[1].max(y + 1)];
    }
    if hi[0] == 0 { return RgbaImage::new(1, 1) }
    image::imageops::crop_imm(img, lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]).to_image()
}

/// The share of a picture's height and width what is cut out fills.
const FILLS: [f32; 2] = [0.92, 0.84];

/// Pictures side by side on one line, `gap` pixels apart, in the middle of a
/// clear one.
fn row(parts: &[RgbaImage], gap: i64) -> RgbaImage {
    let wide = parts.iter().map(|p| p.width() as i64).sum::<i64>() + gap * (parts.len() as i64 - 1);
    let high = parts.iter().map(|p| p.height() as i64).max().unwrap_or(0);
    let mut out = RgbaImage::new(SIZE[0], SIZE[1]);
    let (mut x, foot) = ((SIZE[0] as i64 - wide) / 2, (SIZE[1] as i64 + high) / 2);
    for p in parts {
        image::imageops::overlay(&mut out, p, x, foot - p.height() as i64);
        x += p.width() as i64 + gap;
    }
    out
}

/// Objects cut out in a row, as large as the picture takes them.
fn standing(all: &[&ObjectDef], yaw: f32, pitch: f32) -> RgbaImage {
    const GAP: f32 = 16.0;
    let scenes: Vec<Scene> = all.iter().map(|o| {
        let [w, h, l] = o.size.map(|v| v as usize);
        let mut s = Scene::new([w, h, l], (-1e9, [0; 3]));
        s.place(o, w as i32 / 2, 0, l as i32 / 2, 0);
        s
    }).collect();
    let (room, high) = (SIZE[0] as f32 * FILLS[0] - GAP * (all.len() as f32 - 1.0), SIZE[1] as f32 * FILLS[1]);
    // A box is larger than what it holds: seen small first, then to size.
    let drawn = |px: f32| -> Vec<RgbaImage> { scenes.iter().map(|s| trimmed(&s.cut(yaw, pitch, px))).collect() };
    let fits = |of: [f32; 2]| (room / of[0].max(1.0)).min(high / of[1].max(1.0));
    let boxes: Vec<[f32; 2]> = scenes.iter().map(|s| extent(s.size, axes(yaw, pitch))).collect();
    let px = fits([boxes.iter().map(|b| b[0]).sum(), boxes.iter().map(|b| b[1]).fold(0.0, f32::max)]);
    let first = drawn(px * 0.4);
    let px = px * 0.4 * fits([first.iter().map(|p| p.width() as f32).sum(), first.iter().map(|p| p.height() as f32).fold(0.0, f32::max)]);
    row(&drawn(px), GAP as i64)
}

/// Brushes as the Brushes panel shows them, six at most, three a row: each a
/// tile of its relief, from above, lit from the top left. `heights`: `n × n`
/// of each.
pub fn brushes(heights: &[Vec<f32>], n: usize) -> Option<RgbaImage> {
    let tiles: Vec<&Vec<f32>> = heights.iter().filter(|h| h.len() == n * n && h.iter().any(|v| *v > 0.0)).take(6).collect();
    grid(tiles.len(), &|k, side| relief(tiles[k], n, side as usize))
}

/// Squares three a row on a clear ground, with even gaps; a last row that is
/// not full in the middle. `one` draws one of so many pixels a side.
fn grid(count: usize, one: &dyn Fn(usize, u32) -> RgbaImage) -> Option<RgbaImage> {
    const GAP: u32 = 8;
    const EDGE: u32 = 20;
    if count == 0 {
        return None;
    }
    let cols = count.min(3) as u32;
    let rows = (count as u32).div_ceil(cols);
    let side = ((SIZE[1] - 2 * EDGE - (rows - 1) * GAP) / rows).min((SIZE[0] - 2 * EDGE - (cols - 1) * GAP) / cols).min(280);
    let mut out = RgbaImage::new(SIZE[0], SIZE[1]);
    for k in 0..count as u32 {
        let (row, col) = (k / cols, k % cols);
        let here = if row == rows - 1 { count as u32 - row * cols } else { cols };
        let wide = here * (side + GAP) - GAP;
        let mut tile = one(k as usize, side);
        rounded(&mut tile, side as f32 / 18.0);
        image::imageops::overlay(&mut out, &tile, ((SIZE[0] - wide) / 2 + col * (side + GAP)) as i64, ((SIZE[1] - rows * (side + GAP) + GAP) / 2 + row * (side + GAP)) as i64);
    }
    Some(out)
}

/// The corners of a square picture made round.
fn rounded(img: &mut RgbaImage, r: f32) {
    let side = img.width() as f32;
    for (x, y, p) in img.enumerate_pixels_mut() {
        let [dx, dy] = [x, y].map(|v| { let v = v as f32 + 0.5; (r - v).max(v - side + r).max(0.0) });
        p[3] = (p[3] as f32 * (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)) as u8;
    }
}

/// A brush's relief from above, `side` pixels: what it draws, with a little
/// room round it, grey by its height, its slopes lit.
fn relief(h: &[f32], n: usize, side: usize) -> RgbaImage {
    let high = h.iter().copied().fold(1e-6, f32::max);
    let (mut lo, mut hi) = ([n; 2], [0usize; 2]);
    for (i, _) in h.iter().enumerate().filter(|(_, v)| **v > high * 0.03) {
        let at = [i % n, i / n];
        lo = [lo[0].min(at[0]), lo[1].min(at[1])];
        hi = [hi[0].max(at[0] + 1), hi[1].max(at[1] + 1)];
    }
    let half = (hi[0] - lo[0]).max(hi[1] - lo[1]) as f32 * 0.54;
    let middle = [0, 1].map(|k| (lo[k] + hi[k]) as f32 * 0.5);
    // Twice as fine, then halved. The mean of the heights under a point.
    let fine = side * 2;
    let step = half * 2.0 / fine as f32;
    let near = (step * 0.5).ceil().max(1.0) as i32;
    let at = |x: f32, z: f32| {
        let (cx, cz) = (middle[0] - half + x * step, middle[1] - half + z * step);
        let (mut sum, mut all) = (0.0, 0.0);
        for j in cz.floor() as i32 - near..=cz.floor() as i32 + near {
            for i in cx.floor() as i32 - near..=cx.floor() as i32 + near {
                let k = (1.0 - (i as f32 + 0.5 - cx).abs() / (near as f32 + 0.5)).max(0.0) * (1.0 - (j as f32 + 0.5 - cz).abs() / (near as f32 + 0.5)).max(0.0);
                all += k;
                if i >= 0 && j >= 0 && (i as usize) < n && (j as usize) < n {
                    sum += k * h[j as usize * n + i as usize];
                }
            }
        }
        sum / f32::max(all, 1e-6) / high
    };
    let map: Vec<f32> = (0..fine * fine).map(|i| at((i % fine) as f32 + 0.5, (i / fine) as f32 + 0.5)).collect();
    let sun = unit([-1.0, 1.1, -1.0]);
    let grey = |x: usize, z: usize| {
        let h = |x: usize, z: usize| map[z.min(fine - 1) * fine + x.min(fine - 1)] * fine as f32 * 0.35;
        let (gx, gz) = ((h(x + 1, z) - h(x.saturating_sub(1), z)) * 0.5, (h(x, z + 1) - h(x, z.saturating_sub(1))) * 0.5);
        let lit = dot(unit([-gx, 1.0, -gz]), sun);
        let v = map[z * fine + x];
        (0.17 + (v / 0.05).min(1.0) * (0.05 + 0.55 * v.powf(0.8) + 0.55 * (lit - 0.6))).clamp(0.07, 1.0)
    };
    RgbaImage::from_fn(side as u32, side as u32, |x, y| {
        let (x, y) = (x as usize * 2, y as usize * 2);
        let g = ((grey(x, y) + grey(x + 1, y) + grey(x, y + 1) + grey(x + 1, y + 1)) * 0.25 * 255.0) as u8;
        Rgba([g, g, g, 255])
    })
}

/// A pack's trees side by side on one line, five at most, the tallest in the
/// middle.
pub fn grove(trees: &[ObjectDef]) -> Option<RgbaImage> {
    let mut order: Vec<&ObjectDef> = trees.iter().take(5).collect();
    order.sort_by_key(|t| std::cmp::Reverse(t.size[1]));
    let mut row = std::collections::VecDeque::new();
    for (k, t) in order.into_iter().enumerate() {
        if k % 2 == 0 { row.push_back(t) } else { row.push_front(t) }
    }
    (!row.is_empty()).then(|| standing(row.make_contiguous(), 45.0, 24.0))
}

/// A structure alone, seen from its corner.
pub fn building(o: &ObjectDef) -> RgbaImage {
    standing(&[o], 225.0, 30.0)
}

/// Grounds as cubes of their blocks, five at most, two before the gaps of
/// three: `(colour, weight)` of each one's surface.
pub fn grounds(mixes: &[Vec<([u8; 3], u16)>]) -> Option<RgbaImage> {
    const SIDE: usize = 4;
    let n = mixes.len().min(5);
    if n == 0 || mixes.iter().take(n).any(Vec::is_empty) {
        return None;
    }
    let of = extent([SIDE; 3], axes(45.0, 30.0));
    let back = if n > 3 { n.div_ceil(2) } else { n };
    let (gap, over) = (12.0, if n > back { 0.84 } else { 0.0 });
    let px = ((SIZE[0] as f32 * FILLS[0] - gap * (back as f32 - 1.0)) / (back as f32 * of[0])).min(SIZE[1] as f32 * FILLS[1] / (of[1] * (1.0 + over))).min(44.0);
    let [w, h] = of.map(|v| v * px);
    let top = (SIZE[1] as f32 - h * (1.0 + over)) * 0.5;
    let mut out = RgbaImage::new(SIZE[0], SIZE[1]);
    for (k, mix) in mixes.iter().take(n).enumerate() {
        let total: f32 = mix.iter().map(|m| m.1.max(1) as f32).sum();
        let mut s = Scene::new([SIDE; 3], (-1e9, [0; 3]));
        for i in 0..SIDE.pow(3) {
            let (x, y, z) = ((i % SIDE) as i32, (i / SIDE % SIDE) as i32, (i / SIDE / SIDE) as i32);
            let mut at = hash(k as i32 * 97 + x, y, z) * total;
            let c = s.colour(mix.iter().find(|m| { at -= m.1.max(1) as f32; at <= 0.0 }).unwrap_or(&mix[0]).0);
            s.set(x, y, z, c);
        }
        let (line, col, count) = if k < back { (0.0, k, back) } else { (1.0, k - back, n - back) };
        let left = (SIZE[0] as f32 - count as f32 * (w + gap) + gap) * 0.5 + col as f32 * (w + gap);
        image::imageops::overlay(&mut out, &s.cut(45.0, 30.0, px), left as i64, (top + line * over * h) as i64);
    }
    Some(out)
}

/// How many patterns a picture shows, and the columns of each one's square.
pub const PATTERNS: usize = 6;
pub const PATTERN_SIDE: usize = 64;

/// Patterns, three a row: the colours of [`PATTERN_SIDE`]² columns of each.
pub fn patterns(all: &[Vec<[u8; 3]>]) -> Option<RgbaImage> {
    grid(all.len().min(PATTERNS), &|k, side| RgbaImage::from_fn(side, side, |x, y| {
        let at = |v: u32| (v as usize * PATTERN_SIDE / side as usize).min(PATTERN_SIDE - 1);
        let c = all[k][at(y) * PATTERN_SIDE + at(x)];
        Rgba([c[0], c[1], c[2], 255])
    }))
}

/// A made-up range of mountains in a pack's palettes, one beside the
/// other, from the lowest colour to the highest.
pub fn palettes(all: &[Vec<[u8; 3]>], seed: u64) -> Option<RgbaImage> {
    if all.iter().any(Vec::is_empty) || all.is_empty() {
        return None;
    }
    let (w, l, up) = (300usize, 170usize, 70.0f32);
    let seed = (seed % 1000) as i32;
    let mut s = Scene::new([w, up as usize + 6, l], (3.0, all[0][0]));
    for z in 0..l {
        for x in 0..w {
            let (fx, fz) = (x as f32, z as f32);
            let ridge = |scale: f32, k: i32| 1.0 - (rolling(fx, fz, scale, seed + k) * 2.0 - 1.0).abs();
            let h = (ridge(70.0, 0).powi(2) * 0.6 + ridge(31.0, 1) * 0.24 + ridge(13.0, 2) * 0.11 + ridge(6.0, 3) * 0.05).clamp(0.0, 1.0);
            let edge = ((fx / w as f32).min(1.0 - fx / w as f32) * 9.0).min(1.0).min((fz / l as f32).min(1.0 - fz / l as f32) * 5.0).clamp(0.0, 1.0);
            let h = h * edge * edge * (3.0 - 2.0 * edge);
            let mine = &all[(x * all.len() / w).min(all.len() - 1)];
            let c = mine[((h * 1.1 + (hash(x as i32, 9, z as i32) - 0.5) * 0.08).clamp(0.0, 0.999) * mine.len() as f32) as usize];
            s.ground(x, z, 2.0 + h * up, c, i32::MAX / 2);
        }
    }
    s.look = ([w as f32 * 0.5, up * 0.5, l as f32 * 0.5], 6.0, 13.0, w as f32 * 0.8, 32.0);
    Some(s.draw(SIZE))
}

// ------------------------------------------------------------- maps

/// What a map's picture is made of: `n × n` columns, their ground's
/// height and colour, and the water's height over it (`None`: dry).
pub struct Columns {
    pub n: usize,
    pub top: Vec<f32>,
    pub colour: Vec<[u8; 3]>,
    pub water: Vec<Option<f32>>,
}

/// The map's ground read as `n × n` columns, over the tiles it has.
pub fn columns(world: &massif_core::World, n: usize) -> Option<Columns> {
    use massif_core::coords::{TILE_SIZE, TilePos, local_index};
    let dim = world.dims.first()?;
    let ground = dim.ground();
    let (lo, hi) = ground.bounds()?;
    let (bx0, bz0) = lo.origin();
    let (bx1, bz1) = (hi.origin().0 + TILE_SIZE, hi.origin().1 + TILE_SIZE);
    let span = (bx1 - bx0).max(bz1 - bz0) as f32;
    let step = span / n as f32;
    let mut out = Columns { n, top: vec![f32::NAN; n * n], colour: vec![[0; 3]; n * n], water: vec![None; n * n] };
    let mut tiles: std::collections::HashMap<TilePos, Option<massif_core::level::TileRef<'_>>> = std::collections::HashMap::new();
    for j in 0..n {
        for i in 0..n {
            let (bx, bz) = (bx0 + ((i as f32 + 0.5) * step) as i32, bz0 + ((j as f32 + 0.5) * step) as i32);
            if bx >= bx1 || bz >= bz1 {
                continue;
            }
            let pos = TilePos::containing(bx, bz);
            let tile = tiles.entry(pos).or_insert_with(|| ground.view(pos));
            let Some(t) = tile else { continue };
            let cell = local_index(bx, bz);
            let top = t.top.get(cell);
            let k = j * n + i;
            out.top[k] = top;
            out.colour[k] = world.registry.terrain(massif_core::TerrainId(t.terrain.get(cell))).color;
            let f = t.fluid.get(cell);
            if f != massif_core::tile::NO_FLUID && f as f32 > top {
                out.water[k] = Some(f as f32);
            }
        }
    }
    out.top.iter().any(|v| !v.is_nan()).then_some(out)
}

/// A map's land seen from above its southern edge.
pub fn land(c: &Columns) -> RgbaImage {
    let n = c.n;
    let present: Vec<f32> = c.top.iter().copied().filter(|v| !v.is_nan()).collect();
    let low = present.iter().copied().fold(f32::MAX, f32::min);
    let high = present.iter().copied().fold(f32::MIN, f32::max).max(low + 1.0);
    // A map is wider than it is high: its relief raised to read at a glance,
    // never more than a fifth of its width.
    // Where its land is: a map may fill a part of its square.
    let (mut from, mut to) = ([n; 2], [0; 2]);
    for (k, _) in c.top.iter().enumerate().filter(|(_, v)| !v.is_nan()) {
        for (axis, v) in [k % n, k / n].into_iter().enumerate() {
            (from[axis], to[axis]) = (from[axis].min(v), to[axis].max(v + 1));
        }
    }
    let middle = [0, 1].map(|k| (from[k] + to[k].max(from[k])) as f32 * 0.5);
    let [across, along] = [0, 1].map(|k| (to[k].max(from[k]) - from[k]) as f32);
    // Seen from its longer side.
    let side = if along > across * 1.5 { 66.0 } else { 24.0 };
    let wide = across.max(along).max(8.0);
    let lift = (wide * 0.2 / (high - low)).min(1.0);
    let y = |h: f32| 1.0 + (h - low) * lift;
    let sea = c.water.iter().flatten().copied().fold(f32::MAX, f32::min);
    let mut s = Scene::new([n, y(high) as usize + 4, n], (0.0, TURF));
    s.plain = if sea < f32::MAX { (y(sea) + 1.0, s.colours[WATER as usize]) } else { (1.0, c.colour[n * n / 2]) };
    for z in 0..n {
        for x in 0..n {
            let k = z * n + x;
            if c.top[k].is_nan() {
                continue;
            }
            s.ground(x, z, y(c.top[k]), c.colour[k], 3);
            if let Some(w) = c.water[k] {
                for up in y(c.top[k]).round() as i32 + 1..=(y(w).round() as i32).max(y(c.top[k]).round() as i32 + 1) {
                    s.set(x as i32, up, z as i32, WATER);
                }
            }
        }
    }
    s.look = ([middle[0], y(high) * 0.35, middle[1]], side, 24.0, wide * 1.2, 34.0);
    s.draw(SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A building is cut out: its colour in the middle, clear all around, as
    /// high as it should be, and the same each time.
    #[test]
    fn a_building_is_cut_out() {
        let mut o = ObjectDef::new("cube", [8, 8, 8], vec!["minecraft:air".into(), "minecraft:redstone_block".into()], vec![1; 512]);
        o.colors = vec![[0; 3], [190, 40, 30]];
        let img = building(&o);
        assert_eq!(img.dimensions(), (SIZE[0], SIZE[1]));
        let middle = img.get_pixel(330, 180);
        assert!(middle[3] == 255 && middle[0] > middle[1].saturating_add(30), "the red cube: {middle:?}");
        for (x, y) in [(0, 0), (639, 0), (0, 359), (639, 359), (320, 4), (320, 355)] {
            assert_eq!(img.get_pixel(x, y)[3], 0, "clear at {x}, {y}");
        }
        let high = trimmed(&img).height() as f32 / SIZE[1] as f32;
        assert!((0.80..0.88).contains(&high), "{high}");
        assert_eq!(building(&o), img);
    }

    /// Brushes are tiles of even gaps on a clear ground, one of nothing left
    /// out.
    #[test]
    fn brushes_are_tiles_of_their_relief() {
        let n = 64;
        let cone: Vec<f32> = (0..n * n).map(|i| (1.0 - ((i % n) as f32 - 32.0).hypot((i / n) as f32 - 32.0) / 20.0).max(0.0)).collect();
        let img = brushes(&[cone.clone(), vec![0.0; n * n], cone], n).unwrap();
        assert_eq!(img.get_pixel(320, 180)[3], 0, "the gap between the two");
        let (left, right) = (img.get_pixel(150, 150), img.get_pixel(200, 230));
        assert!(left[3] == 255 && left[0] > right[0], "lit from the top left: {left:?} {right:?}");
    }

    #[test]
    fn nothing_to_draw_draws_nothing() {
        assert!(brushes(&[], 64).is_none() && grove(&[]).is_none() && grounds(&[]).is_none() && patterns(&[]).is_none() && palettes(&[], 1).is_none() && palettes(&[vec![]], 1).is_none());
    }
}
