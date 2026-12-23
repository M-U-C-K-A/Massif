//! The text of every shader made while the tests run, kept for the check that
//! Windows' own compiler takes them all (`tools/shaders.py`).
//!
//! DirectX 12 compiles a shader when its pipeline is made, on the user's
//! computer, and its compiler can end the app on one that every other API
//! takes. No test on Linux or the Mac sees that. So whoever makes a shader
//! module says so here first, and what the tests made is compiled as Windows
//! would.

/// `text` (WGSL), about to be made a shader module: written in the folder
/// `MASSIF_SHADERS_DIR` names, in a build for tests, and given back.
pub fn made<T: AsRef<str>>(label: &str, text: T) -> T {
    if !cfg!(debug_assertions) {
        return text;
    }
    let Some(folder) = std::env::var_os("MASSIF_SHADERS_DIR") else { return text };
    let label: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let path = std::path::Path::new(&folder).join(format!("{label}.{}.wgsl", &blake3::hash(text.as_ref().as_bytes()).to_hex()[..12]));
    if !path.exists() {
        crate::atomic::write(&path, text.as_ref().as_bytes(), false).expect("the shader's text kept");
    }
    text
}
