//! The renderer's shaders. Massif Preview (docs/development.md) reads them from
//! a folder, this crate's `src` in the worktree it was built from, and again
//! each time one is saved there: a look is worked on without building. Every
//! other build has them inside, and reads no file.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Read the shaders from `dir` from now on, when it is there.
pub fn read_from(dir: PathBuf) {
    if dir.is_dir() {
        let _ = FOLDER.set(dir);
    }
}

fn folder() -> Option<&'static PathBuf> {
    FOLDER.get()
}

/// Whether shaders are read from a folder: the views look at it now and then.
pub fn live() -> bool {
    folder().is_some()
}

/// Whether a shader of the folder was saved since the last call that said so.
pub fn changed() -> bool {
    static LAST: Mutex<Option<SystemTime>> = Mutex::new(None);
    let Some(dir) = folder() else { return false };
    let newest = std::fs::read_dir(dir).ok().and_then(|files| files.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "wgsl")).filter_map(|f| f.metadata().ok()?.modified().ok()).max());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    // The first look only learns what is there.
    let changed = last.is_some() && newest > *last;
    *last = newest.max(*last);
    changed
}

/// A shader made of files, each with the text built in: those of the folder
/// in Massif Preview, as long as they are valid (else what is wrong is
/// printed, and those built in draw).
pub fn source(parts: &[(&str, &'static str)]) -> String {
    let join = |texts: Vec<Cow<'static, str>>| texts.join("\n");
    let built_in = || join(parts.iter().map(|p| Cow::Borrowed(p.1)).collect());
    let Some(dir) = folder() else { return built_in() };
    let text = join(parts.iter().map(|&(file, built)| std::fs::read_to_string(dir.join(file)).map_or(Cow::Borrowed(built), Cow::Owned)).collect());
    match wgpu::naga::front::wgsl::parse_str(&text) {
        Ok(_) => text,
        Err(e) => {
            eprintln!("{}: {}", parts.last().map_or("shader", |p| p.0), e.emit_to_string(&text));
            built_in()
        }
    }
}

/// A shader of ours whose loops all end by themselves. wgpu counts the turns
/// of each loop of a shader it is given, for one that never ends would hang
/// the graphics card; that count takes a path tracer some tenth of its time.
/// Only for the texts built in, each of whose loops has a bound of its own;
/// those a folder gives (Massif Preview) are counted still, and so is every
/// other shader. The checks of reads outside of a buffer stay. On Metal alone,
/// where it was measured: tools/shaders.py puts through the compilers of
/// Windows the counted text, and one they do not take closes the app.
pub(crate) fn module(device: &wgpu::Device, label: &'static str, text: String) -> wgpu::ShaderModule {
    let text = massif_core::shader_texts::made(label, text);
    // (MASSIF_COUNTED: counted all the same, to compare in a test.)
    if device.adapter_info().backend != wgpu::Backend::Metal || folder().is_some() || cfg!(test) && std::env::var_os("MASSIF_COUNTED").is_some() {
        return device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(text.into()) });
    }
    let checks = wgpu::ShaderRuntimeChecks { force_loop_bounding: false, ..wgpu::ShaderRuntimeChecks::checked() };
    // SAFETY: only the bounding of loops is off, and every loop of the texts
    // this is called with ends: see above.
    unsafe { device.create_shader_module_trusted(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(text.into()) }, checks) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_saved_shader_is_read_again_and_a_broken_one_is_not() {
        const BUILT: &str = "const A: f32 = 1.0;";
        let source = || super::source(&[("try-out.wgsl", BUILT)]);
        let dir = std::env::temp_dir().join(format!("massif-shaders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(source() == BUILT && !super::changed());
        super::read_from(dir.clone());
        assert_eq!(source(), BUILT, "a file that is not there");
        let save = |text: &str, at: u64| {
            std::fs::write(dir.join("try-out.wgsl"), text).unwrap();
            std::fs::File::options().write(true).open(dir.join("try-out.wgsl")).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(at)).unwrap();
        };
        save("const A: f32 = 2.0;", 1_000);
        super::changed();
        assert!(!super::changed() && source().contains("2.0"));
        save("const A: f32 = ;", 2_000);
        assert!(super::changed() && !super::changed());
        assert_eq!(source(), BUILT, "a shader with a mistake");
        let _ = std::fs::remove_dir_all(dir);
    }
}
