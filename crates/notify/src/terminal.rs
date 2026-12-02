//! Notifications through the terminal: escape sequences terminals turn into notifications of
//! their own, which reach the person over SSH too. kitty takes OSC 99; foot, WezTerm, Ghostty and
//! rxvt take OSC 777; iTerm2 and Windows Terminal take OSC 9. Anything else gets the bell.
//! Inside tmux the sequence is passed through to the terminal around it (tmux needs
//! `allow-passthrough on`).

use base64::Engine;

use crate::{Note, Notifier, printable};

/// How this terminal is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// kitty's notifications (OSC 99).
    Kitty,
    /// `OSC 777 ; notify ; title ; body`.
    Osc777,
    /// `OSC 9 ; text`.
    Osc9,
    /// Only the bell.
    Bell,
}

impl Protocol {
    pub fn name(self) -> &'static str {
        match self {
            Protocol::Kitty => "kitty notifications",
            Protocol::Osc777 => "terminal notifications (OSC 777)",
            Protocol::Osc9 => "terminal notifications (OSC 9)",
            Protocol::Bell => "the terminal bell",
        }
    }
}

/// The terminal this runs in, from its environment (`var` reads one variable), and whether it
/// is inside tmux. `None` when it can't be told: then the desktop's notifications, or the bell.
pub fn detect(var: impl Fn(&str) -> Option<String>) -> (Option<Protocol>, bool) {
    let tmux = var("TMUX").is_some_and(|v| !v.is_empty());
    let term = var("TERM").unwrap_or_default();
    let program = var("TERM_PROGRAM").unwrap_or_default();
    let protocol = if var("KITTY_WINDOW_ID").is_some() || term == "xterm-kitty" {
        Some(Protocol::Kitty)
    } else if term.starts_with("foot") || term.starts_with("rxvt") || matches!(program.as_str(), "WezTerm" | "ghostty") {
        Some(Protocol::Osc777)
    } else if program == "iTerm.app" || var("WT_SESSION").is_some() {
        Some(Protocol::Osc9)
    } else {
        None
    };
    (protocol, tmux)
}

/// The bytes that show `note` with `protocol`, wrapped for tmux when `tmux`. `id` tells
/// notifications apart (kitty).
pub fn encode(protocol: Protocol, note: &Note, id: u64, tmux: bool) -> String {
    // Separators inside the fields would start fields of their own.
    let title = printable(&note.title).replace(';', ",");
    let body = printable(&note.body);
    let seq = match protocol {
        Protocol::Kitty => {
            let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
            let sound = if note.sound { "" } else { ":s=silent" };
            format!("\x1b]99;i={id}:d=0:e=1:a=focus{sound};{}\x1b\\\x1b]99;i={id}:d=1:e=1:p=body;{}\x1b\\", b64(&title), b64(&body))
        }
        Protocol::Osc777 => format!("\x1b]777;notify;{title};{body}\x07"),
        // Text starting "4;" would read as a progress report: the title comes first, and starts
        // with a name.
        Protocol::Osc9 => format!("\x1b]9;{title}: {body}\x07"),
        Protocol::Bell => return "\x07".into(),
    };
    if tmux { format!("\x1bPtmux;{}\x1b\\", seq.replace('\x1b', "\x1b\x1b")) } else { seq }
}

/// Writes notifications to the terminal through `out`.
pub struct Terminal<W: std::io::Write> {
    protocol: Protocol,
    tmux: bool,
    out: W,
    next: u64,
}

impl<W: std::io::Write> Terminal<W> {
    pub fn new(protocol: Protocol, tmux: bool, out: W) -> Self {
        Self { protocol, tmux, out, next: 0 }
    }
}

impl<W: std::io::Write> Notifier for Terminal<W> {
    fn name(&self) -> String {
        self.protocol.name().into()
    }

    fn show(&mut self, note: &Note) -> Result<(), String> {
        self.next += 1;
        let bytes = encode(self.protocol, note, self.next, self.tmux);
        self.out.write_all(bytes.as_bytes()).and_then(|()| self.out.flush()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{Protocol, detect, encode};
    use crate::Note;

    fn note(title: &str, body: &str) -> Note {
        Note { key: "c1".into(), title: title.into(), body: body.into(), sound: true, action_label: None, action_url: None }
    }

    #[test]
    fn what_a_message_says_cannot_escape_the_sequence() {
        let hostile = note("Bo;evil", "hi\x1b]52;c;cGF5bG9hZA==\x07\x1b[2J");
        for p in [Protocol::Osc777, Protocol::Osc9] {
            let s = encode(p, &hostile, 1, false);
            let inner = &s[1..s.len() - 1];
            assert!(!inner.contains('\x1b') && !inner.contains('\x07'), "{p:?}: {s:?}");
            assert_eq!(s.matches(';').count(), hostile.body.matches(';').count() + if p == Protocol::Osc777 { 3 } else { 1 }, "{s:?}");
        }
        let k = encode(Protocol::Kitty, &hostile, 1, false);
        assert_eq!(k.matches('\x1b').count(), 4, "two sequences, nothing else: {k:?}");
    }

    #[test]
    fn inside_tmux_the_sequence_passes_through_whole() {
        let s = encode(Protocol::Osc777, &note("Bo", "hi"), 1, true);
        assert!(s.starts_with("\x1bPtmux;\x1b\x1b]777;") && s.ends_with("\x1b\\"), "{s:?}");
    }

    #[test]
    fn terminals_are_told_apart_by_their_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_string());
        assert_eq!(detect(env(&[("TERM", "xterm-kitty")])).0, Some(Protocol::Kitty));
        assert_eq!(detect(env(&[("TERM", "foot")])).0, Some(Protocol::Osc777));
        assert_eq!(detect(env(&[("TERM_PROGRAM", "iTerm.app")])).0, Some(Protocol::Osc9));
        assert_eq!(detect(env(&[("TERM", "xterm-256color")])).0, None);
        assert!(detect(env(&[("TERM", "foot"), ("TMUX", "/tmp/tmux-1/default,1,0")])).1);
    }
}
