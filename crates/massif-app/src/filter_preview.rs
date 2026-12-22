//! What the brush filter lets through, shaded over the map: a dark veil on
//! the land it holds back, the accent, faint, on the land it lets through.
//!
//! One picture covers the view and some room around it, a pixel for a
//! column, or for a square of columns from far away. It is worked out away
//! from the interface, the last one staying in place until the next is
//! ready, and never while a stroke is under way.

use crate::doc::Document;
use egui::{Color32, Rect, pos2};
use massif_core::filter::Filter;
use massif_core::{BlockRect, TILE_SIZE};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

/// The pixels a side of the picture, at most.
const MAX_SIDE: i32 = 2048;
/// The columns weighed at a time, a side.
const PART: i32 = 4 * TILE_SIZE;

/// What a picture was made of: the filter as written out, the map (which one,
/// its dimension, its revision) and the colour of the land let through.
type Source = (String, u64, usize, u64, Color32);

struct Ready {
    source: Source,
    rect: BlockRect,
    step: i32,
    texture: egui::TextureHandle,
}

struct Running {
    result: Receiver<(Source, BlockRect, i32, egui::ColorImage)>,
    stop: Arc<AtomicBool>,
}

/// The shading over one map view.
#[derive(Default)]
pub struct FilterPreview {
    ready: Option<Ready>,
    running: Option<Running>,
}

impl Drop for FilterPreview {
    fn drop(&mut self) {
        self.clear();
    }
}

impl FilterPreview {
    /// Nothing to show: what was there goes, what was being worked out stops.
    pub fn clear(&mut self) {
        if let Some(r) = self.running.take() {
            r.stop.store(true, Ordering::Relaxed);
        }
        self.ready = None;
    }

    /// Whether a picture is there and none is being worked out.
    #[cfg(test)]
    pub fn settled(&self) -> bool {
        self.ready.is_some() && self.running.is_none()
    }

    /// Shade `view` (blocks), `zoom` points a block, through `painters` (the
    /// land); `screen` gives the place of a corner of the map.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, ctx: &egui::Context, painters: &[egui::Painter], view: BlockRect, zoom: f32, doc: &Document, filter: &Filter, accent: Color32, screen: &dyn Fn(i32, i32) -> egui::Pos2) {
        if let Some(r) = &self.running {
            match r.result.try_recv() {
                Ok((source, rect, step, image)) => {
                    let options = if step > 1 { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
                    let texture = ctx.load_texture("brush filter", image, options);
                    self.ready = Some(Ready { source, rect, step, texture });
                    self.running = None;
                }
                Err(TryRecvError::Disconnected) => self.running = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let dim = doc.dimension();
        let Some((lo, hi)) = dim.bounds() else { return self.clear() };
        let land = BlockRect::new(lo.x * TILE_SIZE, lo.z * TILE_SIZE, (hi.x + 1) * TILE_SIZE, (hi.z + 1) * TILE_SIZE);
        let seen = view.intersect(&land);
        if seen.width() <= 0 || seen.depth() <= 0 {
            return;
        }
        // Of another map or dimension: not over this one.
        if self.ready.as_ref().is_some_and(|r| (r.source.1, r.source.2) != (doc.generation, doc.dim)) {
            self.ready = None;
        }
        let source: Source = (format!("{filter:?}"), doc.generation, doc.dim, doc.revision, accent);
        // A pixel for a point of the screen or so, whatever the zoom.
        let mut step = ((1.0 / zoom.max(1e-6)).ceil() as i32).max(1) as u32;
        step = step.next_power_of_two() / if step.is_power_of_two() { 1 } else { 2 };
        while seen.width().max(seen.depth()) / step as i32 * 3 / 2 > MAX_SIDE {
            step *= 2;
        }
        let step = step as i32;
        let current = self.ready.as_ref().is_some_and(|r| r.source == source && r.step == step && r.rect.intersect(&seen) == seen);
        if !current && self.running.is_none() && !doc.history.is_recording() {
            // Room around, so that moving the view a little works nothing out.
            let margin = seen.width().max(seen.depth()) / 5;
            let wide = seen.expand(margin).intersect(&land);
            let grid = |v: i32, up: bool| (if up { v + step - 1 } else { v }).div_euclid(step) * step;
            let rect = BlockRect::new(grid(wide.x0, false), grid(wide.z0, false), grid(wide.x1, true), grid(wide.z1, true));
            let map = dim.copy_unfrozen();
            let filter = filter.clone();
            let stop = Arc::new(AtomicBool::new(false));
            let halt = stop.clone();
            let (tx, result) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            let spawned = std::thread::Builder::new().name("massif filter preview".into()).spawn(move || {
                let made = massif_render::builder_pool().install(|| shade(&map, &filter, rect, step, accent, &halt));
                if let Some(image) = made {
                    let _ = tx.send((source, rect, step, image));
                }
                ctx.request_repaint();
            });
            if spawned.is_ok() {
                self.running = Some(Running { result, stop });
            }
        }
        if let Some(r) = &self.ready {
            let at = Rect::from_min_max(screen(r.rect.x0, r.rect.z0), screen(r.rect.x1, r.rect.z1));
            for p in painters {
                p.image(r.texture.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
    }
}

/// The colour over a column the filter lets through by `w` (0..1).
fn tint(w: f32, accent: Color32) -> Color32 {
    let veil = Color32::from_black_alpha((168.0 * (1.0 - w)) as u8);
    let [r, g, b, _] = accent.to_array();
    let lit = Color32::from_rgba_unmultiplied(r, g, b, (76.0 * w) as u8);
    // Premultiplied: what one holds back, the other lights.
    Color32::from_rgba_premultiplied(veil.r() + lit.r(), veil.g() + lit.g(), veil.b() + lit.b(), veil.a() + lit.a())
}

/// The shading of `rect`, a pixel for `step` × `step` columns (their mean);
/// `None` once told to stop.
fn shade(dim: &massif_core::Dimension, filter: &Filter, rect: BlockRect, step: i32, accent: Color32, stop: &AtomicBool) -> Option<egui::ColorImage> {
    use rayon::prelude::*;
    let size = [(rect.width() / step) as usize, (rect.depth() / step) as usize];
    // In squares no wider than the filter reads at once, each a whole number
    // of pixels: a map of any size takes little memory at a time.
    let side = (PART / step).max(1);
    let (across, down) = ((size[0] as i32 + side - 1) / side, (size[1] as i32 + side - 1) / side);
    let table: Vec<Color32> = (0..=255).map(|w| tint(w as f32 / 255.0, accent)).collect();
    let parts: Vec<(i32, i32, usize, Vec<Color32>)> = (0..across * down)
        .into_par_iter()
        .filter_map(|k| {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let (px, pz) = (k % across * side, k / across * side);
            let (w, d) = (side.min(size[0] as i32 - px), side.min(size[1] as i32 - pz));
            let part = BlockRect::new(rect.x0 + px * step, rect.z0 + pz * step, rect.x0 + (px + w) * step, rect.z0 + (pz + d) * step);
            // Nothing over the squares without land.
            if !part.tiles().any(|t| dim.ground().contains(t)) {
                return None;
            }
            let mask = filter.mask(dim, part);
            let row = part.width() as usize;
            let pixels = (0..(w * d) as usize)
                .map(|i| {
                    let (x, z) = (i % w as usize * step as usize, i / w as usize * step as usize);
                    let total: u32 = (0..step as usize).map(|j| mask.weights()[(z + j) * row + x..][..step as usize].iter().map(|&v| v as u32).sum::<u32>()).sum();
                    table[(total / (step * step) as u32) as usize]
                })
                .collect();
            Some((px, pz, w as usize, pixels))
        })
        .collect();
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let mut image = egui::ColorImage::filled(size, Color32::TRANSPARENT);
    for (px, pz, w, pixels) in parts {
        for (j, line) in pixels.chunks(w).enumerate() {
            let at = (pz as usize + j) * size[0] + px as usize;
            image.pixels[at..at + w].copy_from_slice(line);
        }
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaded a pixel a column or by squares of columns, the picture says
    /// what the brush's own mask does, over tiles' borders and the map's
    /// edge.
    #[test]
    fn the_shading_is_what_the_filter_lets_through() {
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 3, tiles_z: 2, landform: massif_core::generate::Landform::Mountains, seed: 5, ..Default::default() });
        let dim = &world.dims[0];
        let filter = Filter { slope_above: true, slope: 25.0, ..Default::default() };
        let (lo, hi) = dim.bounds().unwrap();
        let rect = BlockRect::new(lo.x * TILE_SIZE - 8, lo.z * TILE_SIZE, (hi.x + 1) * TILE_SIZE, (hi.z + 1) * TILE_SIZE);
        let mask = filter.mask(dim, rect);
        let accent = Color32::from_rgb(80, 140, 255);
        let fine = shade(dim, &filter, rect, 1, accent, &AtomicBool::new(false)).unwrap();
        let wrong = mask.weights().iter().zip(&fine.pixels).filter(|(w, p)| tint(**w as f32 / 255.0, accent) != **p).count();
        assert_eq!(wrong, 0);
        let through = mask.weights().iter().filter(|&&w| w > 0).count() as f32 / mask.weights().len() as f32;
        assert!(through > 0.02 && through < 0.98, "{through}");
        let coarse = shade(dim, &filter, rect, 8, accent, &AtomicBool::new(false)).unwrap();
        assert_eq!(coarse.size, [rect.width() as usize / 8, rect.depth() as usize / 8]);
        let w = rect.width() as usize;
        for (k, p) in coarse.pixels.iter().enumerate() {
            let (x, z) = (k % coarse.size[0] * 8, k / coarse.size[0] * 8);
            let mean = (0..64).map(|i| mask.weights()[(z + i / 8) * w + x + i % 8] as u32).sum::<u32>() / 64;
            assert_eq!(tint(mean as f32 / 255.0, accent), *p, "{x}, {z}");
        }
        assert!(shade(dim, &filter, rect, 8, accent, &AtomicBool::new(true)).is_none());
    }
}
