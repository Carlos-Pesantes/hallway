//! Terminal key events as the shared keymap's keys (`hallway_automation::keys`).

use crossterm::event::{KeyCode as Ct, KeyEvent as CtEvent, KeyModifiers as CtMods};
use hallway_automation::keys::{KeyCode, KeyEvent, KeyModifiers};

/// The keymap's key for a terminal key event; `None` for keys the keymap has no use for.
pub fn key_of(e: CtEvent) -> Option<KeyEvent> {
    let code = match e.code {
        Ct::Char(c) => KeyCode::Char(c),
        Ct::Enter => KeyCode::Enter,
        Ct::Esc => KeyCode::Esc,
        Ct::Tab => KeyCode::Tab,
        Ct::BackTab => KeyCode::BackTab,
        Ct::Backspace => KeyCode::Backspace,
        Ct::Up => KeyCode::Up,
        Ct::Down => KeyCode::Down,
        Ct::Left => KeyCode::Left,
        Ct::Right => KeyCode::Right,
        Ct::Home => KeyCode::Home,
        Ct::End => KeyCode::End,
        Ct::PageUp => KeyCode::PageUp,
        Ct::PageDown => KeyCode::PageDown,
        Ct::Delete => KeyCode::Delete,
        Ct::F(n) => KeyCode::F(n),
        _ => return None,
    };
    let m = e.modifiers;
    Some(KeyEvent::new(code, KeyModifiers { ctrl: m.contains(CtMods::CONTROL), alt: m.contains(CtMods::ALT), shift: m.contains(CtMods::SHIFT) }))
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode as Ct, KeyEvent as CtEvent, KeyModifiers as CtMods};
    use hallway_automation::keys::{KeyCode, parse_key};

    use super::key_of;

    #[test]
    fn terminal_keys_match_the_names_agents_use() {
        let k = key_of(CtEvent::new(Ct::Char('k'), CtMods::CONTROL)).unwrap();
        assert_eq!(Some(k), parse_key("Ctrl+K"));
        let k = key_of(CtEvent::new(Ct::Down, CtMods::ALT | CtMods::SHIFT)).unwrap();
        assert_eq!(Some(k), parse_key("Alt+Shift+Down"));
        assert_eq!(key_of(CtEvent::new(Ct::F(6), CtMods::NONE)).map(|k| k.code), Some(KeyCode::F(6)));
    }
}
