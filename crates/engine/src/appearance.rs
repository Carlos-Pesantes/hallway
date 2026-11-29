//! Colour themes, as data every front-end turns into its own colours (`ui-egui` and `tui`). The
//! engine only knows which one the person chose (`appearance.set`, `View::appearance`).
//!
//! Besides our own light and dark themes, the list carries palettes from open-source editor and
//! terminal themes, each used under its own licence (ATTRIBUTION.md): the colours are theirs, how
//! they map onto this app's surfaces is ours. Front-ends may nudge a colour to keep text readable
//! (4.5:1) on the surfaces it sits on; the contrast tests check every theme.

use serde::Serialize;

/// An sRGB colour.
pub type Rgb = [u8; 3];

/// One theme's colours, by what they are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    /// The id `appearance.set` takes and the settings file stores.
    pub id: &'static str,
    /// What the person sees in the list.
    pub label: &'static str,
    pub dark: bool,
    /// The conversation and thread.
    pub surface: Rgb,
    /// The sidebar.
    pub sidebar: Rgb,
    /// Raised things: chips, code, the switcher.
    pub raised: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    /// Links, focus, the selected row, unread badges.
    pub accent: Rgb,
    pub mention: Rgb,
    pub error: Rgb,
    pub success: Rgb,
    /// Where the palette comes from, and its licence; empty for ours.
    pub source: &'static str,
}

const fn c(hex: u32) -> Rgb {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

/// Every theme, ours first.
pub const PALETTES: &[Palette] = &[
    Palette {
        id: "light",
        label: "Light",
        dark: false,
        surface: c(0xFFFFFF),
        sidebar: c(0xF2F3F5),
        raised: c(0xEEF0F3),
        text: c(0x1E2227),
        muted: c(0x555D67),
        accent: c(0x0A666B),
        mention: c(0x7A4B00),
        error: c(0xB42318),
        success: c(0x1B7A3D),
        source: "",
    },
    Palette {
        id: "dark",
        label: "Dark",
        dark: true,
        surface: c(0x17191C),
        sidebar: c(0x1F2226),
        raised: c(0x262A2F),
        text: c(0xE6E8EB),
        muted: c(0xA2AAB4),
        accent: c(0x5CC8C8),
        mention: c(0xF2C26B),
        error: c(0xFF8F85),
        success: c(0x5FD08A),
        source: "",
    },
    Palette {
        id: "solarized-light",
        label: "Solarized Light",
        dark: false,
        surface: c(0xFDF6E3),
        sidebar: c(0xEEE8D5),
        raised: c(0xEEE8D5),
        text: c(0x073642),
        muted: c(0x586E75),
        accent: c(0x268BD2),
        mention: c(0xB58900),
        error: c(0xDC322F),
        success: c(0x859900),
        source: "Solarized, Ethan Schoonover (ethanschoonover.com/solarized), MIT",
    },
    Palette {
        id: "solarized-dark",
        label: "Solarized Dark",
        dark: true,
        surface: c(0x002B36),
        sidebar: c(0x073642),
        raised: c(0x073642),
        text: c(0x93A1A1),
        muted: c(0x839496),
        accent: c(0x268BD2),
        mention: c(0xB58900),
        error: c(0xDC322F),
        success: c(0x859900),
        source: "Solarized, Ethan Schoonover (ethanschoonover.com/solarized), MIT",
    },
    Palette {
        id: "catppuccin-latte",
        label: "Catppuccin Latte",
        dark: false,
        surface: c(0xEFF1F5),
        sidebar: c(0xE6E9EF),
        raised: c(0xCCD0DA),
        text: c(0x4C4F69),
        muted: c(0x6C6F85),
        accent: c(0x8839EF),
        mention: c(0xDF8E1D),
        error: c(0xD20F39),
        success: c(0x40A02B),
        source: "Catppuccin (github.com/catppuccin/catppuccin), MIT",
    },
    Palette {
        id: "catppuccin-frappe",
        label: "Catppuccin Frappé",
        dark: true,
        surface: c(0x303446),
        sidebar: c(0x292C3C),
        raised: c(0x414559),
        text: c(0xC6D0F5),
        muted: c(0xA5ADCE),
        accent: c(0xCA9EE6),
        mention: c(0xE5C890),
        error: c(0xE78284),
        success: c(0xA6D189),
        source: "Catppuccin (github.com/catppuccin/catppuccin), MIT",
    },
    Palette {
        id: "catppuccin-macchiato",
        label: "Catppuccin Macchiato",
        dark: true,
        surface: c(0x24273A),
        sidebar: c(0x1E2030),
        raised: c(0x363A4F),
        text: c(0xCAD3F5),
        muted: c(0xA5ADCB),
        accent: c(0xC6A0F6),
        mention: c(0xEED49F),
        error: c(0xED8796),
        success: c(0xA6DA95),
        source: "Catppuccin (github.com/catppuccin/catppuccin), MIT",
    },
    Palette {
        id: "catppuccin-mocha",
        label: "Catppuccin Mocha",
        dark: true,
        surface: c(0x1E1E2E),
        sidebar: c(0x181825),
        raised: c(0x313244),
        text: c(0xCDD6F4),
        muted: c(0xA6ADC8),
        accent: c(0xCBA6F7),
        mention: c(0xF9E2AF),
        error: c(0xF38BA8),
        success: c(0xA6E3A1),
        source: "Catppuccin (github.com/catppuccin/catppuccin), MIT",
    },
    Palette {
        id: "gruvbox-light",
        label: "Gruvbox Light",
        dark: false,
        surface: c(0xFBF1C7),
        sidebar: c(0xEBDBB2),
        raised: c(0xEBDBB2),
        text: c(0x3C3836),
        muted: c(0x665C54),
        accent: c(0x076678),
        mention: c(0xB57614),
        error: c(0x9D0006),
        success: c(0x79740E),
        source: "Gruvbox, Pavel Pertsev (github.com/morhetz/gruvbox), MIT",
    },
    Palette {
        id: "gruvbox-dark",
        label: "Gruvbox Dark",
        dark: true,
        surface: c(0x282828),
        sidebar: c(0x1D2021),
        raised: c(0x3C3836),
        text: c(0xEBDBB2),
        muted: c(0xA89984),
        accent: c(0x83A598),
        mention: c(0xFABD2F),
        error: c(0xFB4934),
        success: c(0xB8BB26),
        source: "Gruvbox, Pavel Pertsev (github.com/morhetz/gruvbox), MIT",
    },
    Palette {
        id: "nord",
        label: "Nord",
        dark: true,
        surface: c(0x2E3440),
        sidebar: c(0x3B4252),
        raised: c(0x434C5E),
        text: c(0xECEFF4),
        muted: c(0xD8DEE9),
        accent: c(0x88C0D0),
        mention: c(0xEBCB8B),
        error: c(0xBF616A),
        success: c(0xA3BE8C),
        source: "Nord, Arctic Ice Studio (github.com/nordtheme/nord), MIT",
    },
    Palette {
        id: "dracula",
        label: "Dracula",
        dark: true,
        surface: c(0x282A36),
        sidebar: c(0x21222C),
        raised: c(0x44475A),
        text: c(0xF8F8F2),
        muted: c(0x6272A4),
        accent: c(0xBD93F9),
        mention: c(0xF1FA8C),
        error: c(0xFF5555),
        success: c(0x50FA7B),
        source: "Dracula (github.com/dracula/dracula-theme), MIT",
    },
    Palette {
        id: "tokyo-night",
        label: "Tokyo Night",
        dark: true,
        surface: c(0x1A1B26),
        sidebar: c(0x16161E),
        raised: c(0x292E42),
        text: c(0xC0CAF5),
        muted: c(0xA9B1D6),
        accent: c(0x7AA2F7),
        mention: c(0xE0AF68),
        error: c(0xF7768E),
        success: c(0x9ECE6A),
        source: "Tokyo Night, enkia (github.com/enkia/tokyo-night-vscode-theme), MIT",
    },
    Palette {
        id: "rose-pine",
        label: "Rosé Pine",
        dark: true,
        surface: c(0x191724),
        sidebar: c(0x1F1D2E),
        raised: c(0x26233A),
        text: c(0xE0DEF4),
        muted: c(0x908CAA),
        accent: c(0xC4A7E7),
        mention: c(0xF6C177),
        error: c(0xEB6F92),
        success: c(0x9CCFD8),
        source: "Rosé Pine (github.com/rose-pine/rose-pine-theme), MIT",
    },
    Palette {
        id: "rose-pine-dawn",
        label: "Rosé Pine Dawn",
        dark: false,
        surface: c(0xFAF4ED),
        sidebar: c(0xF2E9E1),
        raised: c(0xFFFAF3),
        text: c(0x575279),
        muted: c(0x797593),
        accent: c(0x286983),
        mention: c(0xEA9D34),
        error: c(0xB4637A),
        success: c(0x56949F),
        source: "Rosé Pine (github.com/rose-pine/rose-pine-theme), MIT",
    },
];

/// `a` moved toward `b` by `t` (0 to 1).
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| {
        let v = f32::from(x) + (f32::from(y) - f32::from(x)) * t;
        // Between x and y, so inside 0..=255.
        v.round().clamp(0.0, 255.0) as u8
    };
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// WCAG 2 relative luminance.
pub fn luminance(c: Rgb) -> f32 {
    let ch = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
}

/// WCAG 2 contrast ratio of two opaque colours.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// `fg`, moved toward black or white (away from the backgrounds) until it has `ratio` against
/// every one of `backs`: how a theme's colour is kept readable where it falls short.
pub fn readable(fg: Rgb, backs: &[Rgb], ratio: f32) -> Rgb {
    let worst = |c: Rgb| backs.iter().map(|b| contrast(c, *b)).fold(f32::MAX, f32::min);
    let dark = backs.iter().map(|b| luminance(*b)).sum::<f32>() < 0.18 * backs.len().max(1) as f32;
    let target = if dark { [255, 255, 255] } else { [0, 0, 0] };
    (0..=20u8).map(|step| mix(fg, target, f32::from(step) / 20.0)).find(|c| worst(*c) >= ratio).unwrap_or(target)
}

/// The theme with this id.
pub fn palette(id: &str) -> Option<&'static Palette> {
    PALETTES.iter().find(|p| p.id == id)
}

/// What the person chose: a theme id, or "auto" (`None`): our light or dark, as the system is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub theme: Option<String>,
}

impl Appearance {
    /// The palette to draw with, given whether the system prefers dark.
    pub fn palette(&self, system_dark: bool) -> &'static Palette {
        let fallback = if system_dark { &PALETTES[1] } else { &PALETTES[0] };
        self.theme.as_deref().and_then(palette).unwrap_or(fallback)
    }
}
