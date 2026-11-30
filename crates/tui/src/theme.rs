//! Colour tokens. Every colour the terminal UI draws comes from here. By default they are the
//! terminal's own ANSI colours, so the terminal's theme applies; a chosen colour theme
//! (`appearance.set`) draws in 24-bit colour, backgrounds included.

use hallway_engine::appearance::{self, Palette, Rgb};
use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub accent: Color,
    pub dim: Color,
    pub mention: Color,
    pub new_line: Color,
    pub error: Color,
    pub notice: Color,
    pub available: Color,
    pub selection: Style,
    pub hover: Style,
    pub border: Color,
    pub border_focused: Color,
    /// The background and text of the whole screen; `None` keeps the terminal's.
    pub screen: Option<Style>,
    /// The sidebar's background; `None` keeps the screen's.
    pub sidebar: Option<Color>,
}

impl Default for Tokens {
    fn default() -> Self {
        Self {
            accent: Color::Cyan,
            dim: Color::DarkGray,
            mention: Color::Yellow,
            new_line: Color::Red,
            error: Color::Red,
            notice: Color::Yellow,
            available: Color::Green,
            selection: Style::new().add_modifier(Modifier::REVERSED),
            hover: Style::new().add_modifier(Modifier::UNDERLINED),
            border: Color::DarkGray,
            border_focused: Color::Cyan,
            screen: None,
            sidebar: None,
        }
    }
}

fn rgb(c: Rgb) -> Color {
    Color::Rgb(c[0], c[1], c[2])
}

/// A colour as pixels, for what is painted into pictures: a 24-bit colour as it is, the
/// terminal's named colours as their usual values.
pub fn pixels(c: Color) -> [u8; 3] {
    match c {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Green | Color::LightGreen => [46, 160, 67],
        Color::Red | Color::LightRed => [218, 54, 51],
        Color::Yellow | Color::LightYellow => [210, 153, 34],
        Color::Cyan | Color::LightCyan => [57, 197, 207],
        Color::DarkGray | Color::Gray => [128, 128, 128],
        Color::White => [240, 240, 240],
        _ => [24, 24, 24],
    }
}

impl Tokens {
    /// A colour theme in 24-bit colour; colours that would be hard to read are moved toward
    /// black or white, as on the desktop.
    pub fn from_palette(p: &Palette) -> Self {
        let backs = [p.surface, p.sidebar];
        let selection_bg = appearance::mix(p.surface, p.accent, if p.dark { 0.3 } else { 0.2 });
        let hover_bg = appearance::mix(p.surface, p.accent, if p.dark { 0.14 } else { 0.10 });
        let text = appearance::readable(p.text, &[p.surface, p.sidebar, selection_bg, hover_bg], 4.5);
        let fg = |c: Rgb| rgb(appearance::readable(c, &backs, 4.5));
        Self {
            accent: fg(p.accent),
            dim: fg(p.muted),
            mention: fg(p.mention),
            new_line: fg(p.error),
            error: fg(p.error),
            notice: fg(p.mention),
            available: fg(p.success),
            selection: Style::new().bg(rgb(selection_bg)).fg(rgb(text)),
            hover: Style::new().bg(rgb(hover_bg)).fg(rgb(text)),
            border: rgb(appearance::readable(appearance::mix(p.muted, p.surface, 0.4), &backs, 3.0)),
            border_focused: fg(p.accent),
            screen: Some(Style::new().bg(rgb(p.surface)).fg(rgb(text))),
            sidebar: Some(rgb(p.sidebar)),
        }
    }

    /// The tokens for what the person chose: the terminal's colours unless a theme is chosen.
    pub fn for_theme(theme: Option<&str>) -> Self {
        theme.and_then(appearance::palette).map_or_else(Self::default, Self::from_palette)
    }

    pub fn dim(&self) -> Style {
        Style::new().fg(self.dim)
    }
    pub fn bold(&self) -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }
}
