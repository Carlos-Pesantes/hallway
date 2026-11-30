//! egui key events as the shared keymap's keys.

use hallway_automation::keys::{KeyCode, KeyEvent, KeyModifiers};

/// The keymap's key for an egui key press; `None` for keys that arrive as text instead
/// (letters, digits and symbols without Ctrl or Alt).
pub fn key_of(key: egui::Key, m: egui::Modifiers) -> Option<KeyEvent> {
    use egui::Key as K;
    let ctrl = m.ctrl || m.command;
    let code = match key {
        K::Enter => KeyCode::Enter,
        K::Escape => KeyCode::Esc,
        K::Tab if m.shift => KeyCode::BackTab,
        K::Tab => KeyCode::Tab,
        K::Backspace => KeyCode::Backspace,
        K::ArrowUp => KeyCode::Up,
        K::ArrowDown => KeyCode::Down,
        K::ArrowLeft => KeyCode::Left,
        K::ArrowRight => KeyCode::Right,
        K::Home => KeyCode::Home,
        K::End => KeyCode::End,
        K::PageUp => KeyCode::PageUp,
        K::PageDown => KeyCode::PageDown,
        K::Delete => KeyCode::Delete,
        K::F1 => KeyCode::F(1),
        K::F2 => KeyCode::F(2),
        K::F3 => KeyCode::F(3),
        K::F4 => KeyCode::F(4),
        K::F5 => KeyCode::F(5),
        K::F6 => KeyCode::F(6),
        K::F7 => KeyCode::F(7),
        K::F8 => KeyCode::F(8),
        K::F9 => KeyCode::F(9),
        K::F10 => KeyCode::F(10),
        K::F11 => KeyCode::F(11),
        K::F12 => KeyCode::F(12),
        other if ctrl || m.alt => {
            let name = other.symbol_or_name();
            let mut chars = name.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            KeyCode::Char(c.to_ascii_lowercase())
        }
        _ => return None,
    };
    Some(KeyEvent::new(code, KeyModifiers { ctrl, alt: m.alt, shift: m.shift }))
}

#[cfg(test)]
mod tests {
    use hallway_automation::keys::parse_key;

    use super::key_of;

    #[test]
    fn desktop_keys_match_the_names_agents_use() {
        let ctrl = egui::Modifiers { ctrl: true, ..egui::Modifiers::NONE };
        assert_eq!(key_of(egui::Key::K, ctrl), parse_key("Ctrl+K"));
        let alt_shift = egui::Modifiers { alt: true, shift: true, ..egui::Modifiers::NONE };
        assert_eq!(key_of(egui::Key::ArrowDown, alt_shift), parse_key("Alt+Shift+Down"));
        assert_eq!(key_of(egui::Key::A, egui::Modifiers::NONE), None, "typing arrives as text");
        assert_eq!(key_of(egui::Key::Tab, egui::Modifiers::SHIFT).map(|k| k.code), parse_key("BackTab").map(|k| k.code));
    }
}
