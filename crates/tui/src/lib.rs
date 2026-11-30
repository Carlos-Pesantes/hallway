//! The terminal front-end. It draws [`View`] and turns keys into commands; every decision
//! (order, wording, what is unread) is the engine's. [`render_text`] draws into a text buffer, so
//! agents, snapshot tests and the gallery see exactly what a person sees.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod draw;
pub mod graphics;
mod host;
mod keys;
pub mod mouse;
mod theme;
mod wrap;

pub use draw::{draw, draw_with};
pub use graphics::{ImageMode, Pictures, Placement, write_hyperlinks};
pub use hallway_automation::keys::{Input, input, parse_key, press};
pub use host::answer;
pub use keys::key_of;
pub use theme::{Tokens, pixels};

use hallway_engine::View;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use unicode_width::UnicodeWidthStr;

/// The screen as text, `width` × `height` cells, as the terminal would show it.
pub fn render_text(view: &View, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width.max(20), height.max(8));
    let Ok(mut terminal) = Terminal::new(backend) else { return String::new() };
    if terminal.draw(|f| draw(f, view, &Tokens::default())).is_err() {
        return String::new();
    }
    let buf = terminal.backend().buffer();
    let area = buf.area;
    let mut out = String::new();
    for y in 0..area.height {
        let mut line = String::new();
        let mut skip = 0usize;
        for x in 0..area.width {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let sym = buf.cell((x, y)).map_or(" ", |c| c.symbol());
            skip = sym.width().saturating_sub(1);
            line.push_str(sym);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}
