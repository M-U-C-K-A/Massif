//! Height maps: greyscale images of a relief, to and from other tools
//! (Gaea, World Machine, WorldPainter, image editors).
//!
//! Read: PNG or JPEG, 8 or 16 bits a channel (colour is made grey), raw
//! square grids of little-endian 16-bit (`.r16`, `.raw`) or 32-bit float
//! (`.r32`) samples, or OpenEXR (`.exr`, half or full floats, its `Y`
//! channel or its colours' luminance). Written: 16-bit greyscale PNG, or
//! OpenEXR of one float channel `Y`. Values are fractions, 0 for black and
//! 1 for white; what heights they stand for is the caller's. An EXR of
//! fractions (see [`fractions`]) is read as it is, like a PNG; one of
//! heights, in metres or blocks, is fitted to 0–1, its lowest and highest
//! kept in [`Heightmap::range`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// A height map: `width` × `height` samples, row by row, 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Heightmap {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
    /// The file's own lowest and highest values, which 0 and 1 stand for,
    /// when they were not fractions already (an OpenEXR of heights).
    pub range: Option<[f32; 2]>,
}

impl Heightmap {
    /// The value at fractional pixel `(u, v)`, bilinear, clamped to the
    /// edges.
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        let (w, h) = (self.width, self.height);
        let (u, v) = (u.clamp(0.0, (w - 1) as f32), v.clamp(0.0, (h - 1) as f32));
        let (i, j) = (u.floor() as usize, v.floor() as usize);
        let (i1, j1) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |i: usize, j: usize| self.data[j * w + i];
        let top = at(i, j) + (at(i1, j) - at(i, j)) * fu;
        let bottom = at(i, j1) + (at(i1, j1) - at(i, j1)) * fu;
        top + (bottom - top) * fv
    }
}

impl Heightmap {
    /// The file's own lowest and highest values.
    pub fn lowest_highest(&self) -> [f32; 2] {
        self.range.unwrap_or_else(|| lowest_highest(&self.data))
    }
}

/// How far under 0 and over 1 the values of a map of fractions may go: a
/// tool that rounds, sharpens or erodes leaves some a little outside.
const FRACTION_MARGIN: f32 = 0.5;

/// Whether a file of floats whose lowest and highest values are these holds
/// fractions, 0 for black and 1 for white, rather than heights. Values a
/// little outside 0–1 are left there: they go below black or above white in
/// proportion, nothing cut.
pub fn fractions([lo, hi]: [f32; 2]) -> bool {
    lo >= -FRACTION_MARGIN && hi <= 1.0 + FRACTION_MARGIN
}

/// The lowest and highest of `data`, what is not a number or is infinite
/// left out; 0 and 0 when nothing is left.
pub fn lowest_highest(data: &[f32]) -> [f32; 2] {
    let (lo, hi) = data.iter().filter(|v| v.is_finite()).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    if lo <= hi { [lo, hi] } else { [0.0, 0.0] }
}

/// Read a height map from a file. An OpenEXR of [`fractions`] keeps its
/// values; one of heights is fitted to 0–1 (see [`Heightmap::range`]). In
/// both, what is not a number or is infinite counts as the lowest value.
pub fn read(path: &Path) -> Result<Heightmap, String> {
    if !is_exr(path) {
        return read_stretched(path);
    }
    let mut grey = read_exr(path)?;
    let range = lowest_highest(&grey.data);
    if !fractions(range) {
        return Ok(fitted(grey.width, grey.height, grey.data));
    }
    for v in grey.data.iter_mut().filter(|v| !v.is_finite()) {
        *v = range[0];
    }
    Ok(Heightmap { width: grey.width, height: grey.height, data: grey.data, range: None })
}

fn is_exr(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exr"))
}

/// [`read`] as it was at first: every OpenEXR fitted from its lowest value
/// to its highest, fractions too. Graphs saved then keep their relief
/// by it, and a caller that wants the file's own values has them back from
/// [`Heightmap::range`], always set for an OpenEXR.
pub fn read_stretched(path: &Path) -> Result<Heightmap, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let raw = |bytes: usize| -> Result<Heightmap, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let n = data.len() / bytes;
        let side = (n as f64).sqrt().round() as usize;
        if side < 2 || side * side * bytes != data.len() {
            return Err(format!("a raw height map must be square: {} bytes is not one", data.len()));
        }
        let values = data
            .chunks_exact(bytes)
            .map(|c| if bytes == 2 { u16::from_le_bytes([c[0], c[1]]) as f32 / 65535.0 } else { f32::from_le_bytes([c[0], c[1], c[2], c[3]]) })
            .collect();
        Ok(Heightmap {
            width: side,
            height: side,
            data: values,
            range: None,
        })
    };
    match ext.as_str() {
        "r16" | "raw" => raw(2),
        "r32" => raw(4),
        "exr" => {
            let grey = read_exr(path)?;
            Ok(fitted(grey.width, grey.height, grey.data))
        }
        _ => {
            let img = image::open(path).map_err(|e| e.to_string())?.into_luma16();
            let (w, h) = img.dimensions();
            Ok(Heightmap {
                width: w as usize,
                height: h as usize,
                data: img.into_raw().into_iter().map(|v| v as f32 / 65535.0).collect(),
                range: None,
            })
        }
    }
}

/// What the height maps kept by [`cached`] may hold together, in bytes, the
/// last one read always kept: two of 8,192 × 8,192.
const CACHED_BYTES: usize = 512 << 20;

/// Lets the entries read the longest ago go until those left hold `most`
/// bytes together; the one read last stays.
pub(crate) fn let_go<K: Clone + Eq + std::hash::Hash, V>(kept: &mut HashMap<K, (V, u64)>, bytes: impl Fn(&V) -> usize, most: usize) {
    let mut held: usize = kept.values().map(|(v, _)| bytes(v)).sum();
    while held > most && kept.len() > 1 {
        let Some(oldest) = kept.iter().min_by_key(|(_, (_, at))| *at).map(|(k, _)| k.clone()) else { break };
        if let Some((gone, _)) = kept.remove(&oldest) {
            held -= bytes(&gone);
        }
    }
}

/// [`read_stretched`], kept while the file stays as it is: graphs read their height
/// maps at every preview. The least lately read go past [`CACHED_BYTES`].
pub fn cached(path: &Path) -> Result<Arc<Heightmap>, String> {
    type Cache = Mutex<HashMap<PathBuf, ((Option<SystemTime>, Arc<Heightmap>), u64)>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    static CLOCK: AtomicU64 = AtomicU64::new(0);
    let clock = CLOCK.fetch_add(1, Ordering::Relaxed);
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(((when, map), at)) = cache.lock().expect("not poisoned").get_mut(path)
        && *when == modified
    {
        *at = clock;
        return Ok(map.clone());
    }
    let map = Arc::new(read_stretched(path)?);
    let mut kept = cache.lock().expect("not poisoned");
    kept.insert(path.to_path_buf(), ((modified, map.clone()), clock));
    let_go(&mut kept, |(_, m)| m.data.len() * 4, CACHED_BYTES);
    drop(kept);
    Ok(map)
}

/// Write `samples` (`width` × `height`, 0 to 1) as a 16-bit greyscale PNG.
pub fn write_png16(path: &Path, width: usize, height: usize, samples: &[f32]) -> Result<(), String> {
    let pixels: Vec<u16> = samples.iter().map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16).collect();
    let img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_raw(width as u32, height as u32, pixels).ok_or("the image does not have its size")?;
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    crate::atomic::write(path, &png, true).map_err(|e| crate::atomic::describe(&e, path))
}

/// Values of any range made 0 to 1, their lowest and highest kept; a flat
/// map all 0. What is not a number or is infinite counts as the lowest.
fn fitted(width: usize, height: usize, mut data: Vec<f32>) -> Heightmap {
    let [lo, hi] = lowest_highest(&data);
    let span = hi - lo;
    for v in &mut data {
        *v = if v.is_finite() && span > 0.0 { (*v - lo) / span } else { 0.0 };
    }
    Heightmap { width, height, data, range: Some([lo, hi]) }
}

/// An OpenEXR image as greys: its values as stored, row by row from the
/// top, and its alpha if it has one.
#[derive(Debug, Clone, PartialEq)]
pub struct ExrGrey {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
    pub alpha: Option<Vec<f32>>,
    /// Whether the greys came from colours (their luminance).
    pub colour: bool,
    /// Bits a sample of the channel read: 16 (half) or 32.
    pub bits: u8,
}

/// Read the first layer of an OpenEXR file as greys: its `Y` channel, else
/// the luminance of `R`, `G` and `B` (a grey kept as it is where they are
/// equal), else its first channel that is not alpha. Full precision.
pub fn read_exr(path: &Path) -> Result<ExrGrey, String> {
    use exr::prelude::*;
    let image = read_first_flat_layer_from_file(path).map_err(|e| e.to_string())?;
    let layer = image.layer_data;
    let (width, height) = (layer.size.x(), layer.size.y());
    let channels = &layer.channel_data.list;
    // Channels by name ("Y", "R"…), the image's own first; else in a layer
    // ("height.Y"), when the image has none of its own.
    let own = |name: &str| channels.iter().find(|c| c.name.to_string().eq_ignore_ascii_case(name));
    let layered = |name: &str| channels.iter().find(|c| c.name.to_string().rsplit('.').next().is_some_and(|n| n.eq_ignore_ascii_case(name)));
    let has_own = own("Y").is_some() || own("R").is_some();
    let find = |name: &str| if has_own { own(name) } else { layered(name) };
    let values = |c: &AnyChannel<FlatSamples>| -> Vec<f32> { c.sample_data.values_as_f32().collect() };
    let bits = |c: &AnyChannel<FlatSamples>| if matches!(c.sample_data, FlatSamples::F16(_)) { 16 } else { 32 };
    let alpha = find("A").map(values);
    let (data, colour, bits) = if let Some(y) = find("Y") {
        (values(y), false, bits(y))
    } else if let (Some(r), Some(g), Some(b)) = (find("R"), find("G"), find("B")) {
        let (vr, vg, vb) = (values(r), values(g), values(b));
        let data = vr.iter().zip(&vg).zip(&vb).map(|((&r, &g), &b)| if r == g && g == b { r } else { 0.2126 * r + 0.7152 * g + 0.0722 * b }).collect();
        (data, true, bits(r))
    } else if let Some(c) = channels.iter().find(|c| !c.name.to_string().rsplit('.').next().is_some_and(|n| n.eq_ignore_ascii_case("A"))).or(channels.first()) {
        (values(c), false, bits(c))
    } else {
        return Err("the EXR file has no channels".into());
    };
    if width < 1 || height < 1 || data.len() != width * height {
        return Err("the EXR file has no image".into());
    }
    Ok(ExrGrey { width, height, data, alpha, colour, bits })
}

/// Write `samples` (`width` × `height`, row by row from the top) as an
/// OpenEXR file of one 32-bit float channel `Y`, as they are.
pub fn write_exr(path: &Path, width: usize, height: usize, samples: &[f32]) -> Result<(), String> {
    use exr::prelude::*;
    if samples.len() != width * height {
        return Err("the image does not have its size".into());
    }
    let channels = AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new("Y", FlatSamples::F32(samples.to_vec()))]));
    let layer = Layer::new((width, height), LayerAttributes::named("height"), Encoding::SMALL_LOSSLESS, channels);
    let mut bytes = std::io::Cursor::new(Vec::new());
    Image::from_layer(layer).write().to_buffered(&mut bytes).map_err(|e| e.to_string())?;
    crate::atomic::write(path, bytes.get_ref(), true).map_err(|e| crate::atomic::describe(&e, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many files read one after the other: only the last ones are kept.
    #[test]
    fn what_is_kept_has_a_limit() {
        let mut kept: HashMap<i32, (Vec<u8>, u64)> = (0..10).map(|k| (k, (vec![0; 100], k as u64))).collect();
        kept.get_mut(&0).unwrap().1 = 20;
        let_go(&mut kept, Vec::len, 350);
        let mut left: Vec<i32> = kept.keys().copied().collect();
        left.sort();
        assert_eq!(left, [0, 8, 9], "those read last");
        let_go(&mut kept, Vec::len, 10);
        assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [0], "the last one stays, whatever its size");
    }

    #[test]
    fn height_maps_go_out_and_back() {
        let dir = std::env::temp_dir().join(format!("massif-heightmap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (40, 30);
        let samples: Vec<f32> = (0..w * h).map(|k| (k % w) as f32 / (w - 1) as f32 * 0.5 + (k / w) as f32 / (h - 1) as f32 * 0.5).collect();
        let png = dir.join("relief.png");
        write_png16(&png, w, h, &samples).unwrap();
        let back = read(&png).unwrap();
        assert_eq!((back.width, back.height), (w, h));
        assert!(back.data.iter().zip(&samples).all(|(a, b)| (a - b).abs() < 1.0 / 60000.0), "16 bits kept");
        assert!((back.sample(19.5, 14.5) - 0.5).abs() < 0.02);
        // Raw 16-bit, square.
        let r16 = dir.join("relief.r16");
        let bytes: Vec<u8> = (0..16 * 16).flat_map(|k| ((k * 256) as u16).to_le_bytes()).collect();
        std::fs::write(&r16, bytes).unwrap();
        let raw = read(&r16).unwrap();
        assert_eq!((raw.width, raw.height), (16, 16));
        assert!((raw.data[255] - 255.0 * 256.0 / 65535.0).abs() < 1e-5);
        assert!(cached(&png).is_ok() && Arc::ptr_eq(&cached(&png).unwrap(), &cached(&png).unwrap()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Heights in blocks go out to an EXR and come back bit for bit; read
    /// as a height map, they are fitted to 0–1 and their range kept.
    #[test]
    fn exr_height_maps_go_out_and_back_exactly() {
        let dir = std::env::temp_dir().join(format!("massif-heightmap-exr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (37, 23);
        let heights: Vec<f32> = (0..w * h).map(|k| -64.0 + (k as f32 * 0.734_291).sin() * 180.5 + (k / w) as f32 * 1.0e-3).collect();
        let exr = dir.join("relief.exr");
        write_exr(&exr, w, h, &heights).unwrap();
        let grey = read_exr(&exr).unwrap();
        assert_eq!((grey.width, grey.height, grey.bits, grey.colour), (w, h, 32, false));
        assert!(grey.data.iter().zip(&heights).all(|(a, b)| a.to_bits() == b.to_bits()), "every float kept");
        let map = read(&exr).unwrap();
        let [lo, hi] = map.range.unwrap();
        assert_eq!(lo, heights.iter().cloned().fold(f32::INFINITY, f32::min));
        assert_eq!(hi, heights.iter().cloned().fold(f32::NEG_INFINITY, f32::max));
        assert!(map.data.iter().zip(&heights).all(|(v, b)| (lo + (hi - lo) * v - b).abs() < 1e-4));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An EXR of fractions is read as the same relief in a PNG is: nothing
    /// stretched, values a little outside 0–1 left there, what is not a
    /// number or is infinite at the lowest value.
    #[test]
    fn an_exr_of_fractions_is_read_as_a_png_is() {
        let dir = std::env::temp_dir().join(format!("massif-heightmap-exr-fractions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (40, 30);
        let relief: Vec<f32> = (0..w * h).map(|k| 0.2 + 0.5 * k as f32 / (w * h - 1) as f32).collect();
        let (png, exr) = (dir.join("relief.png"), dir.join("relief.exr"));
        write_png16(&png, w, h, &relief).unwrap();
        write_exr(&exr, w, h, &relief).unwrap();
        let (a, b) = (read(&png).unwrap(), read(&exr).unwrap());
        assert_eq!((a.range, b.range), (None, None));
        assert!(a.data.iter().zip(&b.data).all(|(a, b)| (a - b).abs() < 1.0 / 60000.0));
        assert_eq!(b.lowest_highest(), [0.2, 0.7]);
        // As it was read before, for the graphs saved then.
        let old = read_stretched(&exr).unwrap();
        assert_eq!((old.data[0], old.data[w * h - 1], old.range), (0.0, 1.0, Some([0.2, 0.7])));
        // A little outside, and no numbers.
        write_exr(&exr, 3, 2, &[-0.01, 0.5, 1.02, f32::NAN, f32::INFINITY, f32::NEG_INFINITY]).unwrap();
        let odd = read(&exr).unwrap();
        assert_eq!((odd.data, odd.range), (vec![-0.01, 0.5, 1.02, -0.01, -0.01, -0.01], None));
        // Heights: fitted, no numbers at the lowest too.
        write_exr(&exr, 2, 2, &[-20.0, 180.0, f32::NAN, f32::INFINITY]).unwrap();
        let heights = read(&exr).unwrap();
        assert_eq!((heights.data, heights.range), (vec![0.0, 1.0, 0.0, 0.0], Some([-20.0, 180.0])));
        assert!(fractions([0.0, 0.0]) && fractions([-0.1, 1.3]) && !fractions([0.0, 2.5]) && !fractions([63.0, 64.0]));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An EXR the crate makes of known values, half floats in R, G, B and
    /// A as tools write them: read as greys, colours by their luminance.
    #[test]
    fn exr_of_known_values_is_read() {
        use exr::prelude::*;
        let dir = std::env::temp_dir().join(format!("massif-heightmap-exr-rgb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rgba.exr");
        let (w, h) = (4usize, 3usize);
        // Grey where R = G = B, the last pixel pure red.
        write_rgba_file(&path, w, h, |x, y| {
            let v = (y * w + x) as f32 * 0.25;
            if (x, y) == (3, 2) { (f16::from_f32(1.0), f16::from_f32(0.0), f16::from_f32(0.0), f16::from_f32(0.5)) } else { (f16::from_f32(v), f16::from_f32(v), f16::from_f32(v), f16::from_f32(1.0)) }
        })
        .unwrap();
        let grey = read_exr(&path).unwrap();
        assert_eq!((grey.width, grey.height, grey.bits, grey.colour), (w, h, 16, true));
        for k in 0..w * h - 1 {
            assert_eq!(grey.data[k], k as f32 * 0.25);
        }
        assert!((grey.data[w * h - 1] - 0.2126).abs() < 1e-6);
        assert_eq!(grey.alpha.as_ref().unwrap()[w * h - 1], 0.5);
        let map = super::read(&path).unwrap();
        assert_eq!(map.range, Some([0.0, 2.5]));
        assert_eq!(map.data[10], 1.0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
