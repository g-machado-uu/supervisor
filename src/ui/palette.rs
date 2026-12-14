//! Colour palettes: the surfaces of each look, light and dark, and its
//! accent. The colours of kinds and states (visits, advisees, research,
//! deadlines; done, waiting, overdue) are the same in every palette, so a
//! chip means the same whichever is chosen. Text in any of them is darkened
//! or lightened only as far as it must be to be read: see `readable`.

use std::cell::Cell;

use egui::{Color32, Rgba};

/// The surfaces and text of one palette in light or dark mode.
#[derive(Clone, Copy, Debug)]
pub struct Surfaces {
    /// The page behind the cards.
    pub canvas: Color32,
    /// Cards, dialogs and the details panel.
    pub card: Color32,
    /// Buttons and other controls at rest.
    pub raised: Color32,
    /// Borders of cards and controls.
    pub line: Color32,
    /// A control under the pointer, and its border.
    pub hover: Color32,
    pub hover_line: Color32,
    /// Rows set a little apart from their card.
    pub faint: Color32,
    /// Text fields, set a little into their card.
    pub input: Color32,
    /// Selected rows and options.
    pub selection: Color32,
    pub sidebar: Color32,
    pub ink: Color32,
    /// Secondary text, on the canvas, cards and controls.
    pub muted: Color32,
    /// Section headings in the sidebar.
    pub sidebar_muted: Color32,
}

pub struct Palette {
    pub name: &'static str,
    /// What it brings to mind, for the hover text in Settings.
    pub about: &'static str,
    /// Main actions, links and project meetings. A blue in every palette,
    /// as the other kinds of item have the other colours.
    pub accent: Color32,
    pub light: Surfaces,
    pub dark: Surfaces,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const PALETTES: [Palette; 4] = [
    Palette {
        name: "Cream",
        about: "Cream paper with a powder-blue sidebar",
        accent: rgb(0x52789b),
        light: Surfaces {
            canvas: rgb(0xf6f1e9),
            card: rgb(0xfffcf7),
            raised: rgb(0xefe8dd),
            line: rgb(0xe6ddd0),
            hover: rgb(0xe8dfd2),
            hover_line: rgb(0xd3c6b5),
            faint: rgb(0xfaf6f0),
            input: rgb(0xfbf8f3),
            selection: rgb(0xccdbe8),
            sidebar: rgb(0xccdbe8),
            ink: rgb(0x3d3732),
            muted: rgb(0x716458),
            sidebar_muted: rgb(0x59524b),
        },
        dark: Surfaces {
            canvas: rgb(0x1d1b19),
            card: rgb(0x282522),
            raised: rgb(0x34302c),
            line: rgb(0x3d3833),
            hover: rgb(0x403b36),
            hover_line: rgb(0x4a443e),
            faint: rgb(0x2d2a26),
            input: rgb(0x211f1c),
            selection: rgb(0x3a4d5f),
            sidebar: rgb(0x252e37),
            ink: rgb(0xece5db),
            muted: rgb(0xa89c90),
            sidebar_muted: rgb(0xa89c90),
        },
    },
    Palette {
        name: "Paper",
        about: "All paper, the sidebar too, with navy ink",
        accent: rgb(0x3b5a80),
        light: Surfaces {
            canvas: rgb(0xf7f3ec),
            card: rgb(0xfffdf9),
            raised: rgb(0xf0ebe2),
            line: rgb(0xe7e0d4),
            hover: rgb(0xe9e2d6),
            hover_line: rgb(0xd6ccbd),
            faint: rgb(0xfaf7f1),
            input: rgb(0xfcfaf6),
            selection: rgb(0xdde5ee),
            sidebar: rgb(0xf7f3ec),
            ink: rgb(0x34302b),
            muted: rgb(0x6e6457),
            sidebar_muted: rgb(0x6e6457),
        },
        dark: Surfaces {
            canvas: rgb(0x1c1b1a),
            card: rgb(0x262422),
            raised: rgb(0x312e2b),
            line: rgb(0x3b3835),
            hover: rgb(0x3e3a36),
            hover_line: rgb(0x46423d),
            faint: rgb(0x2a2826),
            input: rgb(0x201f1d),
            selection: rgb(0x34465a),
            sidebar: rgb(0x1c1b1a),
            ink: rgb(0xebe6de),
            muted: rgb(0xa59d93),
            sidebar_muted: rgb(0xa59d93),
        },
    },
    Palette {
        name: "Slate",
        about: "Cool grey and white, with cobalt",
        accent: rgb(0x3f62a3),
        light: Surfaces {
            canvas: rgb(0xf3f5f8),
            card: rgb(0xffffff),
            raised: rgb(0xe9edf2),
            line: rgb(0xdfe4ea),
            hover: rgb(0xe2e7ee),
            hover_line: rgb(0xc8d0da),
            faint: rgb(0xf7f9fb),
            input: rgb(0xf8fafc),
            selection: rgb(0xd6e2f0),
            sidebar: rgb(0xe1e7ef),
            ink: rgb(0x262c35),
            muted: rgb(0x5d6878),
            sidebar_muted: rgb(0x56606e),
        },
        dark: Surfaces {
            canvas: rgb(0x16191e),
            card: rgb(0x1f232a),
            raised: rgb(0x292e36),
            line: rgb(0x333943),
            hover: rgb(0x343a44),
            hover_line: rgb(0x3e4551),
            faint: rgb(0x23272e),
            input: rgb(0x1a1d23),
            selection: rgb(0x2f4462),
            sidebar: rgb(0x1b1f26),
            ink: rgb(0xe4e8ee),
            muted: rgb(0x9aa3b0),
            sidebar_muted: rgb(0x9aa3b0),
        },
    },
    Palette {
        name: "Sage",
        about: "Soft green-grey, with petrol blue",
        accent: rgb(0x2f6576),
        light: Surfaces {
            canvas: rgb(0xf1f3ee),
            card: rgb(0xfbfcf8),
            raised: rgb(0xe7ebe2),
            line: rgb(0xdce1d5),
            hover: rgb(0xe1e6da),
            hover_line: rgb(0xc8d0bd),
            faint: rgb(0xf6f8f3),
            input: rgb(0xf9faf6),
            selection: rgb(0xd0e0e2),
            sidebar: rgb(0xd5e0d4),
            ink: rgb(0x2f352d),
            muted: rgb(0x5e6a5b),
            sidebar_muted: rgb(0x4f5a4c),
        },
        dark: Surfaces {
            canvas: rgb(0x191c19),
            card: rgb(0x222622),
            raised: rgb(0x2c312b),
            line: rgb(0x363c35),
            hover: rgb(0x373e36),
            hover_line: rgb(0x414940),
            faint: rgb(0x262a25),
            input: rgb(0x1c1f1b),
            selection: rgb(0x2d4a50),
            sidebar: rgb(0x1f2620),
            ink: rgb(0xe3e8e0),
            muted: rgb(0x9da69a),
            sidebar_muted: rgb(0x9fa89c),
        },
    },
];

thread_local! {
    // The interface is drawn on one thread. Each test has a thread of its
    // own, so one that changes the palette doesn't change another's.
    static CURRENT: Cell<usize> = const { Cell::new(0) };
}

/// Index of the palette in use.
pub fn index() -> usize {
    CURRENT.with(Cell::get)
}

pub fn current() -> &'static Palette {
    &PALETTES[index()]
}

/// Choose the palette; `theme::set_palette` also restyles the widgets.
pub(super) fn set(index: usize) {
    CURRENT.with(|c| c.set(index.min(PALETTES.len() - 1)));
}

/// The palette's index by name, as kept on this computer.
pub fn by_name(name: &str) -> Option<usize> {
    PALETTES.iter().position(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

pub fn surfaces(dark: bool) -> &'static Surfaces {
    let p = current();
    if dark { &p.dark } else { &p.light }
}

/// The least contrast between text and what it is on (WCAG AA for text of
/// ordinary size is 4.5:1), with a little to spare for rounding.
const TEXT_CONTRAST: f32 = 4.6;

/// Relative luminance, as WCAG defines it.
pub fn luminance(c: Color32) -> f32 {
    let l = Rgba::from(c);
    0.2126 * l.r() + 0.7152 * l.g() + 0.0722 * l.b()
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// `c` as text on `bg`: as it is if it can be read there, otherwise darker
/// (light mode) or lighter (dark mode), keeping its hue. In dark mode the
/// colours are always lightened a little, as they are tuned for paper.
pub fn readable(c: Color32, bg: Color32, dark: bool) -> Color32 {
    if dark {
        let mut t = 0.38;
        loop {
            let lighter = c.lerp_to_gamma(Color32::WHITE, t);
            if t >= 1.0 || contrast(lighter, bg) >= TEXT_CONTRAST {
                return lighter;
            }
            t = (t + 0.04).min(1.0);
        }
    }
    if contrast(c, bg) >= TEXT_CONTRAST {
        return c;
    }
    // Scaling the linear channels scales the luminance by the same factor.
    let target = (luminance(bg) + 0.05) / TEXT_CONTRAST - 0.05;
    let f = (target / luminance(c).max(1e-4)).clamp(0.0, 1.0);
    let l = Rgba::from(c);
    Color32::from(Rgba::from_rgb(l.r() * f, l.g() * f, l.b() * f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{AMBER, BRASS, GREEN, GREY, PLUM, RED};

    /// Every palette, light and dark, can be read: text, secondary text,
    /// sidebar headings, white on the accent's buttons, and the coloured
    /// text of chips, on their wash and on a selected row.
    #[test]
    fn every_palette_meets_wcag_aa() {
        let mut failures = Vec::new();
        for (i, p) in PALETTES.iter().enumerate() {
            set(i);
            for dark in [false, true] {
                let s = surfaces(dark);
                let mode = if dark { "dark" } else { "light" };
                let mut check = |what: &str, fg: Color32, bg: Color32| {
                    let c = contrast(fg, bg);
                    if c < 4.5 {
                        failures.push(format!("{} {mode}: {what} {c:.2}", p.name));
                    }
                };
                check("ink on canvas", s.ink, s.canvas);
                check("ink on card", s.ink, s.card);
                check("ink on sidebar", s.ink, s.sidebar);
                check("ink on selection", s.ink, s.selection);
                check("muted on canvas", s.muted, s.canvas);
                check("muted on card", s.muted, s.card);
                check("muted on controls", s.muted, s.raised);
                check("sidebar headings", s.sidebar_muted, s.sidebar);
                if !dark {
                    check("white on accent", Color32::WHITE, p.accent);
                }
                for (name, c) in [("accent", p.accent), ("green", GREEN), ("amber", AMBER), ("red", RED), ("grey", GREY), ("plum", PLUM), ("brass", BRASS)] {
                    let wash = s.card.lerp_to_gamma(c, if dark { 0.28 } else { 0.16 });
                    check(&format!("{name} on its wash"), readable(c, wash, dark), wash);
                    check(&format!("{name} on the card"), readable(c, wash, dark), s.card);
                }
                check("accent on selection", readable(p.accent, s.selection, dark), s.selection);
            }
        }
        set(0);
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn readable_leaves_what_can_be_read() {
        let ink = PALETTES[0].light.ink;
        assert_eq!(readable(ink, Color32::WHITE, false), ink);
        let pale = Color32::from_rgb(0xbb, 0xbb, 0xbb);
        assert!(contrast(readable(pale, Color32::WHITE, false), Color32::WHITE) >= 4.5);
    }

    #[test]
    fn palettes_are_found_by_name() {
        assert_eq!(by_name("slate"), Some(2));
        assert_eq!(by_name(" Cream\n"), Some(0));
        assert_eq!(by_name("neon"), None);
    }
}
