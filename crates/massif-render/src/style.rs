//! Render styles: Natural, the light as the path tracer finds it, and the
//! looks the renderer draws from the scene itself in its place (see
//! `look.rs`), in the view, the stills and the animations alike.

/// The light as traced.
pub const NATURAL: u32 = 0;
// (1 and 2 were Dramatic and Hand-painted, passes over the image. They are
// gone, and their numbers are not given again: see [`known`].)
pub const COMIC: u32 = 3;
pub const NEON: u32 = 4;
pub const OLD_MAP: u32 = 5;
pub const PAPER_CUT: u32 = 6;
pub const UKIYO_E: u32 = 7;

/// The styles and their names, in the order the setting lists them.
pub const STYLES: [(u32, &str); 6] = [(NATURAL, "Natural"), (COMIC, "Comic"), (NEON, "Neon"), (OLD_MAP, "Old Map"), (PAPER_CUT, "Paper Cut"), (UKIYO_E, "Ukiyo-e")];

/// The inks Ukiyo-e is printed in when it is monochrome, and their names
/// (`ink_of` in ukiyo_e.wgsl has their colours).
pub const INKS: [(u32, &str); 5] = [(1, "Prussian Blue"), (2, "Sumi Black"), (3, "Dark Indigo"), (4, "Vermilion"), (5, "Moss Green")];

/// `style` in one ink of [`INKS`]: where a style goes, such a number goes
/// too (the ink above the style's eight bits).
pub fn in_ink(style: u32, ink: u32) -> u32 {
    known(style | (ink << 8))
}

/// The ink of `style` (0: its own colours).
pub fn ink(style: u32) -> u32 {
    known(style) >> 8
}

/// The style itself, whatever its ink.
pub fn base(style: u32) -> u32 {
    known(style) & 0xff
}

/// `style`, or Natural for a number that names none: one that is gone, or
/// of a later version. An ink that is none, or of a style that has none, is
/// left out.
pub fn known(style: u32) -> u32 {
    let base = style & 0xff;
    if !STYLES.iter().any(|s| s.0 == base) {
        NATURAL
    } else if base == UKIYO_E && INKS.iter().any(|i| i.0 == style >> 8) {
        style
    } else {
        base
    }
}

/// The name of `style` (see [`known`]).
pub fn name(style: u32) -> &'static str {
    STYLES.iter().find(|s| s.0 == base(style)).map_or("", |s| s.1)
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
        for style in [1, 2, 8, u32::MAX] {
            assert_eq!((known(style), name(style), drawn(style)), (NATURAL, "Natural", false), "{style}");
        }
        for (style, _) in STYLES {
            assert_eq!(known(style), style);
        }
        assert!(!drawn(NATURAL) && drawn(COMIC) && drawn(NEON));
    }

    #[test]
    fn only_ukiyo_e_has_inks() {
        for (k, _) in INKS {
            let look = in_ink(UKIYO_E, k);
            assert_eq!((base(look), ink(look), name(look), drawn(look), known(look)), (UKIYO_E, k, "Ukiyo-e", true, look));
        }
        assert_eq!(in_ink(UKIYO_E, 0), UKIYO_E);
        assert_eq!(in_ink(UKIYO_E, 99), UKIYO_E, "an ink of a later version");
        assert_eq!((in_ink(COMIC, 2), in_ink(NATURAL, 2), in_ink(2, 2)), (COMIC, NATURAL, NATURAL));
    }
}
