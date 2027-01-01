use super::*;
use massif_core::{coords::TilePos, level::Level};
use massif_script::region::Surface;

#[derive(Default)]
pub(super) struct Picker {
    active: Option<usize>,
    samples: Vec<f32>,
    texture: Option<egui::TextureHandle>,
    threshold: f64,
}

fn rule(p: &massif_script::Param, script: &str) -> Option<(&'static str, &'static str)> {
    if !matches!(p.kind, ParamKind::Float | ParamKind::Integer) {
        return None;
    }
    let spec = p
        .pick
        .as_deref()
        .unwrap_or_else(|| match (script, p.name.as_str()) {
            ("snow-caps.lua", "height") => "height>=",
            ("terraces.lua", "base") => "height>",
            ("plant-forest.lua", "low") => "relative_height>=",
            ("plant-forest.lua", "high") => "relative_height<=",
            (_, "height" | "y") => "height",
            (_, "slope") => "slope>",
            _ => "",
        });
    let field = ["height", "relative_height", "slope"]
        .into_iter()
        .find(|f| spec.starts_with(f))?;
    let op = match spec[field.len()..].trim() {
        "" | "=" | "==" => "=",
        ">" => ">",
        "<" => "<",
        ">=" => ">=",
        "<=" => "<=",
        _ => return None,
    };
    Some((field, op))
}

fn matches(value: f32, op: &str, threshold: f64) -> bool {
    if !value.is_finite() {
        return false;
    }
    let v = value as f64;
    match op {
        ">" => v > threshold,
        ">=" => v >= threshold,
        "<" => v < threshold,
        "<=" => v <= threshold,
        _ => v.floor() == threshold.floor(),
    }
}

impl Picker {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        form: &mut ScriptForm,
        level: &Level,
        sea: i32,
        lo: TilePos,
        hi: TilePos,
        rect: egui::Rect,
        color: &mut [u8; 3],
    ) {
        let script = form
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let mut options = form
            .descriptor
            .params
            .iter()
            .enumerate()
            .filter_map(|(i, p)| rule(p, script).map(|r| (i, p, r)))
            .peekable();
        if options.peek().is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Map input");
            for (i, p, _) in options {
                let active = self.active == Some(i);
                if ui.selectable_label(active, format!("Pick {}", p.label())).clicked() {
                    *self = Self {
                        active: (!active).then_some(i),
                        ..Default::default()
                    };
                }
            }
        });
        let Some(i) = self.active else { return };
        let p = &form.descriptor.params[i];
        let Some((field, op)) = rule(p, script) else {
            return;
        };
        let Value::Number(n) = &mut form.values[i] else {
            return;
        };
        let slope = field == "slope";
        let unit = match field {
            "slope" => "Slope (°)",
            "relative_height" => "Y above sea",
            _ => "Y",
        };
        let sample = |tile: &Surface<'_>, x, z| {
            if slope {
                tile.slope(x, z)
            } else {
                tile.height(x, z)
                    - if field == "relative_height" {
                        sea as f32
                    } else {
                        0.
                    }
            }
        };
        let (x0, z0) = lo.origin();
        let width = (hi.x - lo.x + 1) * 128;
        let height = (hi.z - lo.z + 1) * 128;
        let response = ui
            .interact(rect, ui.scope_id().with("terrain sample"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        if let Some(pos) = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
        {
            let uv = (pos - rect.min) / rect.size();
            let x = x0 + ((uv.x * width as f32) as i32).clamp(0, width - 1);
            let z = z0 + ((uv.y * height as f32) as i32).clamp(0, height - 1);
            if let Some(tile) = Surface::new(level, TilePos::containing(x, z), slope) {
                let value = sample(&tile, x, z) as f64;
                let mut picked = if p.kind == ParamKind::Integer {
                    value.floor()
                } else {
                    value
                };
                if let Some((min, max)) = p.bounds() {
                    picked = picked.clamp(min, max);
                }
                if response.clicked() {
                    *n = picked;
                }
                response.on_hover_text(format!("{unit} {value:.2} · Click to set {picked:.2}"));
            }
        }
        let step = 1 << massif_script::overlay::lod(lo, hi);
        let w = ((width + step - 1) / step) as usize;
        let h = ((height + step - 1) / step) as usize;
        if self.samples.is_empty() {
            self.samples = vec![f32::NAN; w * h];
            // Sample each tile together, including on maps with cold tiles.
            let stride = (128 / step).max(1) as usize;
            let x_at = |u: usize| x0 + (u as i32 * step + step / 2).min(width - 1);
            let z_at = |v: usize| z0 + (v as i32 * step + step / 2).min(height - 1);
            for row in (0..h).step_by(stride) {
                for col in (0..w).step_by(stride) {
                    let pos = TilePos::containing(x_at(col), z_at(row));
                    let Some(tile) = Surface::new(level, pos, slope) else { continue };
                    for v in row..(row + stride).min(h) {
                        for u in col..(col + stride).min(w) {
                            self.samples[v * w + u] = sample(&tile, x_at(u), z_at(v));
                        }
                    }
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.color_edit_button_srgb(color).changed() {
                self.texture = None;
            }
            ui.label(format!("{unit} {op} {n:.2}"));
            ui.weak("Click terrain to set value");
        });
        if self.threshold != *n {
            self.threshold = *n;
            self.texture = None;
        }
        let tex = self.texture.get_or_insert_with(|| {
            let mut image = egui::ColorImage::filled([w, h], egui::Color32::TRANSPARENT);
            let [r, g, b] = *color;
            let fill = egui::Color32::from_rgba_unmultiplied(r, g, b, 165);
            for (pixel, &v) in image.pixels.iter_mut().zip(&self.samples) {
                if matches(v, op, *n) {
                    *pixel = fill;
                }
            }
            ui.ctx()
                .load_texture("script threshold", image, egui::TextureOptions::NEAREST)
        });
        ui.painter().image(
            tex.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
    }
}
