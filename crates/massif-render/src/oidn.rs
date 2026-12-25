//! Intel Open Image Denoise, the denoiser Blender's Cycles uses, loaded
//! when the app runs: the library comes with Massif's builds, beside the
//! executable (in the app's Frameworks on macOS); `MASSIF_OIDN_DIR` names
//! another folder, and on a Mac Blender's own copy serves when it is
//! installed. Without it, the renderer keeps its own filter on the graphics
//! card (see `denoise.wgsl`).
//!
//! Only the few calls of OIDN's public C API (Apache-2.0) the denoising of
//! an image takes are bound here: a device, the "RT" filter with the
//! colour, albedo and normal images, run once.

use libloading::{Library, Symbol};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

type Handle = *mut c_void;

/// OIDN_FORMAT_FLOAT3.
const FLOAT3: i32 = 3;
/// OIDN_DEVICE_TYPE_DEFAULT: the best the computer has (Metal on a Mac,
/// a GPU elsewhere when it has one, else the processor).
const DEVICE_DEFAULT: i32 = 0;
/// OIDN_QUALITY_HIGH, as Blender's final renders.
const QUALITY_HIGH: i32 = 6;

/// The library's file, by platform.
#[cfg(target_os = "macos")]
const FILE: &str = "libOpenImageDenoise.dylib";
#[cfg(target_os = "windows")]
const FILE: &str = "OpenImageDenoise.dll";
#[cfg(all(unix, not(target_os = "macos")))]
const FILE: &str = "libOpenImageDenoise.so.2";

/// A filter ready for images of one size, and the buffers it is set on: made
/// anew for each image, they took a good part of its time.
struct Kept {
    /// Width, height, and whether it has the albedo and the normals.
    shape: (usize, usize, bool, bool),
    filter: Handle,
    /// The colour, the albedo and the normals as far as it has them, and the
    /// image it writes.
    buffers: Vec<Handle>,
}

struct Api {
    _lib: Library,
    device: Handle,
    kept: Option<Kept>,
    new_filter: unsafe extern "C" fn(Handle, *const c_char) -> Handle,
    new_buffer: unsafe extern "C" fn(Handle, usize) -> Handle,
    write_buffer: unsafe extern "C" fn(Handle, usize, usize, *const c_void),
    read_buffer: unsafe extern "C" fn(Handle, usize, usize, *mut c_void),
    release_buffer: unsafe extern "C" fn(Handle),
    set_image: unsafe extern "C" fn(Handle, *const c_char, Handle, i32, usize, usize, usize, usize, usize),
    set_bool: unsafe extern "C" fn(Handle, *const c_char, bool),
    set_int: unsafe extern "C" fn(Handle, *const c_char, i32),
    commit_filter: unsafe extern "C" fn(Handle),
    execute: unsafe extern "C" fn(Handle),
    release_filter: unsafe extern "C" fn(Handle),
    error: unsafe extern "C" fn(Handle, *mut *const c_char) -> i32,
}

// SAFETY: OIDN's devices may be used from any thread; the calls here are
// made one at a time (behind the mutex of `api`).
unsafe impl Send for Api {}

/// Where the library may be, in order.
fn places() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(d) = std::env::var_os("MASSIF_OIDN_DIR") {
        out.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        out.push(dir.to_owned());
        out.push(dir.join("../Frameworks"));
        out.push(dir.join("lib"));
        out.push(dir.join("../lib"));
    }
    if cfg!(target_os = "macos") {
        out.push(PathBuf::from("/Applications/Blender.app/Contents/Resources/lib"));
    }
    out
}

impl Api {
    fn load(dir: &Path) -> Result<Api, String> {
        let path = dir.join(FILE);
        if !path.exists() {
            return Err(format!("no {}", path.display()));
        }
        // SAFETY: loading OIDN runs its initialisers, which do nothing
        // but register its devices; the symbols are those of its C API,
        // with the signatures of OpenImageDenoise/oidn.h (2.x).
        unsafe {
            let lib = Library::new(&path).map_err(|e| e.to_string())?;
            macro_rules! sym {
                ($name:literal) => {{
                    let s: Symbol<_> = lib.get(concat!($name, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $name))?;
                    *s
                }};
            }
            let new_device: unsafe extern "C" fn(i32) -> Handle = sym!("oidnNewDevice");
            let commit_device: unsafe extern "C" fn(Handle) = sym!("oidnCommitDevice");
            let error: unsafe extern "C" fn(Handle, *mut *const c_char) -> i32 = sym!("oidnGetDeviceError");
            let api = Api {
                device: std::ptr::null_mut(),
                kept: None,
                new_filter: sym!("oidnNewFilter"),
                new_buffer: sym!("oidnNewBuffer"),
                write_buffer: sym!("oidnWriteBuffer"),
                read_buffer: sym!("oidnReadBuffer"),
                release_buffer: sym!("oidnReleaseBuffer"),
                set_image: sym!("oidnSetFilterImage"),
                set_bool: sym!("oidnSetFilterBool"),
                set_int: sym!("oidnSetFilterInt"),
                commit_filter: sym!("oidnCommitFilter"),
                execute: sym!("oidnExecuteFilter"),
                release_filter: sym!("oidnReleaseFilter"),
                error,
                _lib: lib,
            };
            let device = new_device(DEVICE_DEFAULT);
            if device.is_null() {
                return Err("no device".into());
            }
            commit_device(device);
            let api = Api { device, ..api };
            api.check()?;
            Ok(api)
        }
    }

    /// The filter for images of `shape`, and its buffers.
    fn filter(&self, shape: (usize, usize, bool, bool)) -> Kept {
        let (width, height, albedo, normal) = shape;
        let name = |s: &str| CString::new(s).expect("a name");
        let keys = [Some("color"), albedo.then_some("albedo"), normal.then_some("normal"), Some("output")];
        // SAFETY: the buffers are as large as the images set on the filter;
        // all are released by `forget`.
        unsafe {
            let filter = (self.new_filter)(self.device, name("RT").as_ptr());
            let buffers = keys.into_iter().flatten().map(|key| {
                let b = (self.new_buffer)(self.device, width * height * 12);
                (self.set_image)(filter, name(key).as_ptr(), b, FLOAT3, width, height, 0, 0, 0);
                b
            }).collect();
            (self.set_bool)(filter, name("hdr").as_ptr(), true);
            (self.set_int)(filter, name("quality").as_ptr(), QUALITY_HIGH);
            (self.commit_filter)(filter);
            Kept { shape, filter, buffers }
        }
    }

    fn forget(&mut self) {
        if let Some(kept) = self.kept.take() {
            // SAFETY: made by `filter`, and used no more.
            unsafe {
                (self.release_filter)(kept.filter);
                for b in kept.buffers {
                    (self.release_buffer)(b);
                }
            }
        }
    }

    /// The device's last error, if any.
    fn check(&self) -> Result<(), String> {
        let mut message: *const c_char = std::ptr::null();
        // SAFETY: the device is alive; the message, when set, is a C string
        // OIDN keeps until the next call.
        let code = unsafe { (self.error)(self.device, &mut message) };
        if code == 0 {
            return Ok(());
        }
        let text = if message.is_null() { String::new() } else { unsafe { CStr::from_ptr(message) }.to_string_lossy().into_owned() };
        Err(format!("OIDN error {code}: {text}"))
    }
}

static API: OnceLock<Option<Mutex<Api>>> = OnceLock::new();

fn api() -> &'static Option<Mutex<Api>> {
    API.get_or_init(|| {
        let mut why = Vec::new();
        for dir in places() {
            match Api::load(&dir) {
                Ok(api) => {
                    log::info!("Open Image Denoise from {}", dir.display());
                    return Some(Mutex::new(api));
                }
                Err(e) => why.push(e),
            }
        }
        log::info!("no Open Image Denoise: {}", why.join("; "));
        None
    })
}

/// Whether OIDN can be used here.
pub fn available() -> bool {
    api().is_some()
}

/// Denoise `color` (linear light, three floats a pixel, `width` ×
/// `height`), helped by the albedo and the normals the rays first met (the
/// same layout, or none), in place. Err: OIDN is missing or failed.
pub fn denoise(color: &mut [f32], albedo: Option<&[f32]>, normal: Option<&[f32]>, width: usize, height: usize) -> Result<(), String> {
    let result = denoise_next(color, albedo, normal, width, height);
    forget();
    result
}

/// [`denoise`] for the images of a film, one after the other: what it takes
/// is kept for the next of the same size, until [`forget`].
pub fn denoise_next(color: &mut [f32], albedo: Option<&[f32]>, normal: Option<&[f32]>, width: usize, height: usize) -> Result<(), String> {
    let api = api().as_ref().ok_or("Open Image Denoise is not installed")?;
    let mut guard = api.lock().map_err(|_| "OIDN poisoned")?;
    let api = &mut *guard;
    let bytes = width * height * 12;
    if color.len() * 4 != bytes || albedo.is_some_and(|a| a.len() * 4 != bytes) || normal.is_some_and(|n| n.len() * 4 != bytes) {
        return Err("images of the wrong size".into());
    }
    // (Images without albedo have no use for their normals.)
    let normal = normal.filter(|_| albedo.is_some());
    let shape = (width, height, albedo.is_some(), normal.is_some());
    if api.kept.as_ref().is_none_or(|k| k.shape != shape) {
        api.forget();
        api.kept = Some(api.filter(shape));
    }
    let kept = api.kept.as_ref().expect("made above");
    // SAFETY: the buffers are as large as the images written to them and read
    // from them.
    let result = unsafe {
        for (&b, data) in kept.buffers.iter().zip([Some(&*color), albedo, normal].into_iter().flatten()) {
            (api.write_buffer)(b, 0, bytes, data.as_ptr().cast());
        }
        (api.execute)(kept.filter);
        api.check().and_then(|()| {
            (api.read_buffer)(*kept.buffers.last().expect("its output"), 0, bytes, color.as_mut_ptr().cast());
            api.check()
        })
    };
    if result.is_err() {
        api.forget();
    }
    result
}

/// Let go of what [`denoise_next`] keeps, some hundreds of megabytes for a
/// large image.
pub fn forget() {
    // (Not asked for the library: without it nothing is kept.)
    if let Some(Some(api)) = API.get()
        && let Ok(mut api) = api.lock()
    {
        api.forget();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A filter that served before gives what one made for the image does,
    /// whatever images came between.
    #[test]
    fn a_kept_filter_gives_the_same_image() {
        if !available() {
            return;
        }
        let image = |seed: usize, n: usize, most: f32| -> Vec<f32> { (0..n * 3).map(|k| ((k * 7919 + seed * 104_729) % 10_007) as f32 / 10_007.0 * most).collect() };
        let (w, h) = (320, 180);
        let shot = |seed: usize| (image(seed, w * h, 4.0), image(seed + 1, w * h, 1.0), image(seed + 2, w * h, 1.0));
        let (color, albedo, normal) = shot(1);
        let mut anew = color.clone();
        denoise(&mut anew, Some(&albedo), Some(&normal), w, h).unwrap();
        let (mut other, a, n) = shot(9);
        denoise_next(&mut other, Some(&a), Some(&n), w, h).unwrap();
        let mut kept = color.clone();
        denoise_next(&mut kept, Some(&albedo), Some(&normal), w, h).unwrap();
        assert!(kept == anew, "after an image of the same size");
        denoise_next(&mut image(3, 64 * 64, 1.0), None, None, 64, 64).unwrap();
        let mut again = color;
        denoise_next(&mut again, Some(&albedo), Some(&normal), w, h).unwrap();
        assert!(again == anew, "after one of another");
        forget();
    }
}
