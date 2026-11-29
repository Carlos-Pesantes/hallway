//! Emoji: every Unicode emoji with the `:names:` people type for them (the widely shared names,
//! from github/gemoji, in [`table`]), finding them, and turning what is typed into them: a
//! `:name:` when its closing colon is typed, and a few emoticons (`:)`, `<3`) when the space or
//! line after them is. Nothing turns inside code or a link. What is sent is the emoji itself, so
//! people on the official clients see an ordinary emoji.

mod table;

/// One emoji: what it is, the names typed for it (`thumbsup`, `+1`), more words that find it,
/// and what it is called.
pub(crate) struct Emoji {
    pub(crate) emoji: &'static str,
    pub(crate) names: &'static [&'static str],
    pub(crate) tags: &'static [&'static str],
    pub(crate) description: &'static str,
    /// Index into [`table::CATEGORIES`].
    pub(crate) category: usize,
    /// It comes in skin tones.
    pub(crate) tones: bool,
}

/// The skin tone modifiers, lightest first (tone 1 to 5; 0 is the emoji's own yellow).
const TONES: [char; 5] = ['\u{1F3FB}', '\u{1F3FC}', '\u{1F3FD}', '\u{1F3FE}', '\u{1F3FF}'];

/// How many skin tones there are besides the default.
pub(crate) const TONE_COUNT: u8 = 5;

/// `emoji` in skin tone `tone` (1 to 5): the modifier follows the person (each person, for two
/// holding hands), in place of a variation selector. Tone 0 is the emoji as it is.
fn apply_tone(emoji: &str, tone: u8) -> String {
    let Some(m) = usize::from(tone).checked_sub(1).and_then(|i| TONES.get(i)) else { return emoji.to_string() };
    let chars: Vec<char> = emoji.chars().filter(|c| !TONES.contains(c)).collect();
    let mut out = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        out.push(c);
        let person = i == 0 || (i >= 2 && chars[i - 1] == '\u{200d}' && chars[i - 2] == '\u{1F91D}');
        if person {
            out.push(*m);
            if chars.get(i + 1) == Some(&'\u{fe0f}') {
                i += 1;
            }
        }
        i += 1;
    }
    out
}

impl Emoji {
    /// The emoji in skin tone `tone`, when it comes in tones.
    pub(crate) fn toned(&self, tone: u8) -> String {
        if self.tones { apply_tone(self.emoji, tone) } else { self.emoji.to_string() }
    }
}

/// The hand that shows each skin tone in the picker, default first.
pub(crate) fn tone_samples() -> Vec<String> {
    (0..=TONE_COUNT).map(|t| apply_tone("✋", t)).collect()
}

/// `:skin-tone-2:` to `:skin-tone-6:` (the shared names) as tones 1 to 5.
fn tone_name(name: &str) -> Option<u8> {
    let n: u8 = name.strip_prefix("skin-tone-")?.parse().ok()?;
    (2..=6).contains(&n).then(|| n - 1)
}

/// `text` with the emoji at its end in skin tone `tone`, when it ends with one that comes in tones.
fn retone(text: &str, tone: u8) -> Option<String> {
    let plain = text.trim_end_matches(|c| TONES.contains(&c));
    let (start, e) = table::TABLE
        .iter()
        .filter(|e| e.tones)
        .filter_map(|e| {
            let bare_e = bare(e.emoji);
            let at = if plain.ends_with(e.emoji) { plain.len() - e.emoji.len() } else { plain.strip_suffix(bare_e.as_str())?.len() };
            Some((at, e))
        })
        .min_by_key(|(at, _)| *at)?;
    Some(format!("{}{}", &plain[..start], e.toned(tone)))
}

/// Picked most for reactions: first in the picker after the person's recent ones.
const POPULAR: &[&str] = &["👍", "❤️", "😂", "🎉", "🙏", "👀", "✅", "🔥"];

/// Emoticons and the emoji they become (ours: the common text faces).
pub(crate) const EMOTICONS: &[(&str, &str)] = &[
    (":)", "🙂"),
    (":-)", "🙂"),
    ("(:", "🙂"),
    (":D", "😄"),
    (":-D", "😄"),
    (";)", "😉"),
    (";-)", "😉"),
    (":(", "🙁"),
    (":-(", "🙁"),
    (":'(", "😢"),
    (":P", "😛"),
    (":-P", "😛"),
    (":p", "😛"),
    (":-p", "😛"),
    (":O", "😮"),
    (":-O", "😮"),
    (":o", "😮"),
    (":|", "😐"),
    (":-|", "😐"),
    (":/", "😕"),
    (":-/", "😕"),
    (":*", "😘"),
    (":-*", "😘"),
    (">:(", "😠"),
    ("B)", "😎"),
    ("<3", "❤️"),
    ("</3", "💔"),
];

/// How many suggestions show while a `:name` is typed.
pub(crate) const SUGGESTIONS: usize = 8;

/// The emoji without variation selectors or skin tones, for comparing (a reaction may come
/// without a selector, or in a tone).
pub(crate) fn bare(emoji: &str) -> String {
    emoji.chars().filter(|c| *c != '\u{fe0f}' && !TONES.contains(c)).collect()
}

/// Skin tone rank of `emoji`: `0` for default (no modifier), `1`..=`5` lightest to darkest.
pub(crate) fn tone_rank(emoji: &str) -> u8 {
    emoji.chars().find_map(|c| TONES.iter().position(|t| *t == c).map(|i| u8::try_from(i + 1).unwrap_or(0))).unwrap_or(0)
}

/// `emoji` in skin tone `tone`, when it is a known emoji that supports skin tones.
pub(crate) fn with_tone(emoji: &str, tone: u8) -> String {
    match lookup(emoji) {
        Some(e) if e.tones => e.toned(tone),
        _ => emoji.to_string(),
    }
}

/// The entry for `emoji`, with or without its variation selector.
pub(crate) fn lookup(emoji: &str) -> Option<&'static Emoji> {
    let b = bare(emoji);
    table::TABLE.iter().find(|e| e.emoji == emoji).or_else(|| table::TABLE.iter().find(|e| bare(e.emoji) == b))
}

/// The emoji called `name` (`thumbsup`, `+1`), any case, in skin tone `tone`.
pub(crate) fn by_name(name: &str, tone: u8) -> Option<String> {
    let n = name.to_ascii_lowercase();
    table::TABLE.iter().find(|e| e.names.contains(&n.as_str())).map(|e| e.toned(tone))
}

/// The name typed for an emoji, as `:thumbsup:`.
pub(crate) fn code(e: &Emoji) -> Option<String> {
    e.names.first().map(|n| format!(":{n}:"))
}

impl Emoji {
    /// The group it is shown in: "Smileys & Emotion", "Flags"…
    pub(crate) fn category(&self) -> &'static str {
        table::CATEGORIES.get(self.category).copied().unwrap_or_default()
    }
}

/// The emoji picked most, shown first.
pub(crate) const POPULAR_HEADING: &str = "Frequently used";

/// Every emoji in picker order: the popular ones, then the table's order.
pub(crate) fn all() -> impl Iterator<Item = &'static Emoji> {
    let popular = POPULAR.iter().filter_map(|p| table::TABLE.iter().find(|e| e.emoji == *p));
    popular.chain(table::TABLE.iter().filter(|e| !POPULAR.contains(&e.emoji)))
}

/// Whether `e` is one of the popular ones.
pub(crate) fn popular(e: &Emoji) -> bool {
    POPULAR.contains(&e.emoji)
}

/// The emoji for `query` (with or without colons), best first: a name that is the query, then
/// one that starts with it, then a word that starts with it, then a name or what it is called
/// that contains it.
pub(crate) fn find(query: &str) -> Vec<&'static Emoji> {
    let q = query.trim().trim_matches(':').to_lowercase();
    let mut ranked: Vec<(u8, usize, &'static Emoji)> = table::TABLE.iter().enumerate().filter_map(|(i, e)| rank(e, &q).map(|r| (r, i, e))).collect();
    // Equally good matches: the popular ones first, then the table's order.
    ranked.sort_by_key(|(r, i, e)| (*r, !popular(e), *i));
    ranked.into_iter().map(|(_, _, e)| e).collect()
}

fn rank(e: &Emoji, q: &str) -> Option<u8> {
    let words = || e.tags.iter().copied().chain(e.description.split_whitespace());
    if e.emoji == q || e.names.contains(&q) {
        Some(0)
    } else if e.names.iter().any(|n| n.starts_with(q)) {
        Some(1)
    } else if words().any(|w| w.starts_with(q)) || e.names.iter().any(|n| n.split('_').any(|w| w.starts_with(q))) {
        Some(2)
    } else if e.names.iter().any(|n| n.contains(q)) || e.description.contains(q) {
        Some(3)
    } else {
        None
    }
}

/// Emoji for a `:name` being typed, in skin tone `tone`: the emoji and the name of it that
/// matches best.
pub(crate) fn suggest(query: &str, tone: u8) -> Vec<(String, String)> {
    let q = query.to_lowercase();
    find(&q)
        .into_iter()
        .take(SUGGESTIONS)
        .filter_map(|e| {
            let n = e.names.iter().find(|n| n.starts_with(&q)).or_else(|| e.names.iter().find(|n| n.contains(&q))).or(e.names.first())?;
            Some((e.toned(tone), (*n).to_string()))
        })
        .collect()
}

/// Whether `c` can be in a `:name:`.
fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-')
}

/// Whether the end of `text` is inside code: a ``` block or a `span` still open.
pub(crate) fn in_code(text: &str) -> bool {
    if text.matches("```").count() % 2 == 1 {
        return true;
    }
    text.rsplit("```").next().is_some_and(|tail| tail.matches('`').count() % 2 == 1)
}

/// Whether the end of `text` is inside a link: an address being typed, or a `<link|text>` not
/// yet closed.
pub(crate) fn in_link(text: &str) -> bool {
    let word = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    let open = text.rfind('<').is_some_and(|i| text.rfind('>').is_none_or(|j| j < i) && (text[i..].contains("://") || text[i..].contains('|')));
    open || word.contains("://") || word.starts_with("www.")
}

/// Whether a `:name:` may start after `before`: at the start, after a space, or after
/// punctuation (not inside a word or a time like 10:30:15).
fn may_start(before: &str) -> bool {
    before.chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == ':'))
}

/// What `draft` becomes now that its last character was typed: a `:name:` just closed turns
/// into its emoji (in skin tone `tone`; `:skin-tone-2:` after an emoji puts it in that tone), and
/// (with `emoticons`) an emoticon followed by the space or line just typed turns into one. `None`
/// when nothing turns.
pub(crate) fn typed(draft: &str, emoticons: bool, tone: u8) -> Option<String> {
    let last = draft.chars().next_back()?;
    let before = &draft[..draft.len() - last.len_utf8()];
    if in_code(before) || in_link(before) {
        return None;
    }
    if last == ':' {
        let open = before.rfind(':')?;
        let name = &before[open + 1..];
        if let Some(t) = tone_name(name) {
            return retone(&before[..open], t);
        }
        if name.is_empty() || !name.chars().all(name_char) || !may_start(&before[..open]) {
            return None;
        }
        return by_name(name, tone).map(|e| format!("{}{e}", &before[..open]));
    }
    if emoticons && (last == ' ' || last == '\n') {
        let start = before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
        let word = &before[start..];
        let (_, emoji) = EMOTICONS.iter().find(|(t, _)| *t == word)?;
        return Some(format!("{}{emoji}{last}", &before[..start]));
    }
    None
}

/// A `:name` being typed at the end of `draft` (two characters or more after the colon): where
/// its colon is and what follows it.
pub(crate) fn completing(draft: &str) -> Option<(usize, &str)> {
    let open = draft.rfind(':')?;
    let query = &draft[open + 1..];
    let before = &draft[..open];
    let ok = query.chars().count() >= 2 && query.chars().all(name_char) && may_start(before) && !in_code(before) && !in_link(before);
    ok.then_some((open, query))
}

/// `text` with every `:name:` the table knows turned into its emoji, except in code and links
/// (for text sent whole: pasted, or from an agent), in skin tone `tone`.
pub(crate) fn shortcodes(text: &str, tone: u8) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(':') {
        let (head, tail) = rest.split_at(open);
        out.push_str(head);
        let name_len = tail[1..].find(|c: char| !name_char(c)).unwrap_or(tail.len() - 1);
        let closed = tail[1 + name_len..].starts_with(':');
        let name = &tail[1..=name_len.min(tail.len() - 1)];
        let usable = closed && name_len > 0 && !in_code(&out) && !in_link(&out);
        if usable && let Some(toned) = tone_name(name).and_then(|t| retone(&out, t)) {
            out = toned;
            rest = &tail[name_len + 2..];
            continue;
        }
        let emoji = (usable && may_start(&out)).then(|| by_name(name, tone)).flatten();
        match emoji {
            Some(e) => {
                out.push_str(&e);
                rest = &tail[name_len + 2..];
            }
            None => {
                out.push(':');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// If `text` begins with a Unicode emoji (including skin tones, variation selectors, ZWJ sequences,
/// flags or keycaps), split it into `(emoji, remainder_trimmed)`. Plain letters, digits and
/// non-Latin scripts return `None`.
pub(crate) fn leading_emoji(text: &str) -> Option<(String, &str)> {
    let trimmed = text.trim_start();
    let mut iter = trimmed.char_indices();
    let (_, first) = iter.next()?;
    let mut end = first.len_utf8();
    if first.is_ascii() {
        // Only ASCII keycap sequences like `1️⃣` or `#️⃣` are emoji.
        if !matches!(first, '0'..='9' | '#' | '*') {
            return None;
        }
        let rest = &trimmed[end..];
        if let Some(after_vs) = rest.strip_prefix('\u{fe0f}')
            && after_vs.starts_with('\u{20e3}')
        {
            end += '\u{fe0f}'.len_utf8() + '\u{20e3}'.len_utf8();
            return Some((trimmed[..end].to_string(), trimmed[end..].trim_start()));
        }
        if rest.starts_with('\u{20e3}') {
            end += '\u{20e3}'.len_utf8();
            return Some((trimmed[..end].to_string(), trimmed[end..].trim_start()));
        }
        return None;
    }
    let is_ri = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    let mut ri_paired = false;
    loop {
        let rest = &trimmed[end..];
        let mut chars = rest.chars();
        let Some(next) = chars.next() else { break };
        if TONES.contains(&next) || matches!(next, '\u{fe0f}' | '\u{fe0e}' | '\u{20e3}' | '\u{E0020}'..='\u{E007F}') {
            end += next.len_utf8();
        } else if next == '\u{200d}'
            && let Some(joined) = chars.next()
        {
            end += next.len_utf8() + joined.len_utf8();
        } else if is_ri(first) && !ri_paired && is_ri(next) {
            ri_paired = true;
            end += next.len_utf8();
        } else {
            break;
        }
    }
    let cluster = &trimmed[..end];
    if lookup(cluster).is_some() || matches!(first as u32, 0x1F300..=0x1FAFF) {
        Some((cluster.to_string(), trimmed[end..].trim_start()))
    } else {
        None
    }
}
