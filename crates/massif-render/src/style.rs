//! Render styles: Natural, the light as the path tracer finds it, and the
//! looks the renderer draws from the scene itself in its place (see
//! `look.rs`), in the view, the stills and the animations alike.

/// The light as traced.
pub const NATURAL: u32 = 0;
// (1 and 2 were Dramatic and Hand-painted, passes over the image. They are
// gone, and their numbers are not given again: see [`known`].)
pub const COMIC: u32 = 3;
pub const NEON: u32 = 4;

/// The styles and their names, in the order the setting lists them.
pub const STYLES: [(u32, &str); 3] = [(NATURAL, "Natural"), (COMIC, "Comic"), (NEON, "Neon")];

/// `style`, or Natural for a number that names none: one that is gone, or
/// of a later version.
pub fn known(style: u32) -> u32 {
    if STYLES.iter().any(|s| s.0 == style) { style } else { NATURAL }
}

/// The name of `style` (see [`known`]).
pub fn name(style: u32) -> &'static str {
    STYLES.iter().find(|s| s.0 == known(style)).map_or("", |s| s.1)
}

/// Whether `style` is drawn by the renderer in the place of the light: there
/// is no grain to denoise.
pub fn drawn(style: u32) -> bool {
    known(style) != NATURAL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_that_is_gone_is_natural() {
        for style in [1, 2, 5, u32::MAX] {
            assert_eq!((known(style), name(style), drawn(style)), (NATURAL, "Natural", false), "{style}");
        }
        for (style, _) in STYLES {
            assert_eq!(known(style), style);
        }
        assert!(!drawn(NATURAL) && drawn(COMIC) && drawn(NEON));
    }
}
