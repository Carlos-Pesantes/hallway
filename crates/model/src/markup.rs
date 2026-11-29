//! The message markup every layer shares, for front-ends to draw and providers to convert: `*bold*`, `_italic_`,
//! `~strike~`, `\`code\``, fenced code blocks, `> quote` lines, `• ` and `1. ` list lines,
//! `@mentions`, and links: an `https://` address as it is, or `<https://…|its text>`. Providers turn their formats into it (Graph: `crates/graph/src/body.rs`), and
//! what a person types in it goes back out the same way. One parser, so the terminal and the
//! desktop agree on what is bold.

/// A stretch of a line drawn one way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub mention: bool,
    /// The address a link goes to; `text` is what it says (the address itself for a bare one).
    pub link: Option<String>,
}

impl Run {
    /// What to draw: the text, with a long bare address shortened ([`short`]).
    pub fn shown(&self) -> String {
        match &self.link {
            Some(url) if *url == self.text => short(url),
            _ => self.text.clone(),
        }
    }
}

/// Most characters of an address drawn as it is; a longer one is shortened.
const SHORT_ADDRESS: usize = 60;

/// An address as a reader needs it: without `https://` and `www.`, and when long, without its
/// query and cut after the start of its path.
pub fn short(url: &str) -> String {
    let bare = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    let bare = bare.strip_prefix("www.").unwrap_or(bare);
    let bare = bare.strip_suffix('/').unwrap_or(bare);
    if bare.chars().count() <= SHORT_ADDRESS {
        return bare.to_string();
    }
    let path = bare.split(['?', '#']).next().unwrap_or(bare);
    let cut: String = path.chars().take(SHORT_ADDRESS - 1).collect();
    format!("{cut}…")
}

/// Whether `chars` starts with a web address's scheme.
fn starts_address(chars: &[char]) -> bool {
    let s: String = chars.iter().take(8).collect();
    s.starts_with("https://") || s.starts_with("http://")
}

/// `<https://…>` or `<https://…|text>`, as (address, text); `None` for anything else, so a `<`
/// in prose stays as typed.
fn angle_link(inner: &str) -> Option<(String, String)> {
    let inner = inner.strip_prefix('<')?.strip_suffix('>')?;
    let (url, text) = match inner.split_once('|') {
        Some((u, t)) if !t.trim().is_empty() => (u, t),
        Some((u, _)) => (u, u),
        None => (inner, inner),
    };
    let ok =
        (url.starts_with("https://") || url.starts_with("http://")) && url.len() > 8 && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then(|| (url.to_string(), text.to_string()))
}

/// How far a bare address starting at `chars[0]` runs: to the first space or bracket, less the
/// punctuation that ends a sentence (and a closing `)` it didn't open).
fn address_len(chars: &[char]) -> usize {
    let mut end = chars.iter().position(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"')).unwrap_or(chars.len());
    loop {
        match chars[..end].last() {
            Some('.' | ',' | ';' | ':' | '!' | '?' | '*' | '_' | '~') => end -= 1,
            Some(')') if !chars[..end].contains(&'(') => end -= 1,
            _ => break end,
        }
    }
}

/// The text of a body as read: markers gone, links as their text, lines kept.
pub fn plain(body: &str) -> String {
    lines(body)
        .into_iter()
        .filter(|(k, _)| *k != LineKind::Fence)
        .map(|(k, line)| if k == LineKind::Code { line.to_string() } else { inline(line, &[]).iter().map(Run::shown).collect() })
        .collect::<Vec<String>>()
        .join("\n")
}

/// The links in a body, in order (code is not looked in).
pub fn links(body: &str) -> Vec<String> {
    lines(body)
        .into_iter()
        .filter(|(k, _)| matches!(k, LineKind::Plain | LineKind::Quote))
        .flat_map(|(_, line)| inline(line, &[]))
        .filter_map(|r| r.link)
        .collect()
}

/// What a line of a body is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Plain,
    /// After `> `; the marker is gone from the text.
    Quote,
    /// Inside a fenced code block; drawn as it is, no inline markup.
    Code,
    /// The fence itself (`\`\`\``), drawn as nothing or a rule.
    Fence,
}

/// The lines of `body`, each with its kind and its text without the line's own marker.
pub fn lines(body: &str) -> Vec<(LineKind, &str)> {
    let mut out = Vec::new();
    let mut code = false;
    for line in body.split('\n') {
        if line.trim_start().starts_with("```") {
            code = !code;
            out.push((LineKind::Fence, ""));
        } else if code {
            out.push((LineKind::Code, line));
        } else if let Some(rest) = line.strip_prefix("> ").or_else(|| (line == ">").then_some("")) {
            out.push((LineKind::Quote, rest));
        } else {
            out.push((LineKind::Plain, line));
        }
    }
    out
}

/// Inline markup of one line as runs. Markers count only at word edges (`a*b*c` stays as it is)
/// and only when closed on the same line. `names` are the people the message mentions: `@` and
/// the longest of them is one mention; otherwise `@` and one word.
pub fn inline(text: &str, names: &[String]) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Run> = Vec::new();
    let mut plain = String::new();
    let flush = |out: &mut Vec<Run>, plain: &mut String| {
        if !plain.is_empty() {
            out.push(Run { text: std::mem::take(plain), ..Run::default() });
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let boundary = i == 0 || !chars[i - 1].is_alphanumeric();
        // A link with its own text: `<https://…|text>`.
        if c == '<'
            && starts_address(&chars[i + 1..])
            && let Some(close) = chars[i..].iter().position(|&x| x == '>').map(|p| p + i)
            && let Some((url, text)) = angle_link(&chars[i..=close].iter().collect::<String>())
        {
            flush(&mut out, &mut plain);
            let channel_link = text.starts_with('#')
                && (url.starts_with("https://teams.microsoft.com/l/channel/") || url.starts_with("https://teams.cloud.microsoft/l/channel/"));
            out.push(Run { text, link: Some(url), mention: channel_link, ..Run::default() });
            i = close + 1;
            continue;
        }
        // A bare address: all of it is the link, whatever markers are inside it.
        if boundary && starts_address(&chars[i..]) {
            let len = address_len(&chars[i..]);
            if len > 8 {
                flush(&mut out, &mut plain);
                let url: String = chars[i..i + len].iter().collect();
                out.push(Run { text: url.clone(), link: Some(url), ..Run::default() });
                i += len;
                continue;
            }
        }
        if matches!(c, '*' | '_' | '~' | '`')
            && boundary
            && let Some(end) = chars[i + 1..].iter().position(|&x| x == c).map(|p| p + i + 1)
            && end > i + 1
            && chars.get(end + 1).is_none_or(|n| !n.is_alphanumeric())
            && !chars[i + 1].is_whitespace()
        {
            flush(&mut out, &mut plain);
            let inner: String = chars[i + 1..end].iter().collect();
            // `*<https://…|text>*`: a link drawn bold.
            let mut run = match angle_link(&inner).filter(|_| c != '`') {
                Some((url, text)) => Run { text, link: Some(url), ..Run::default() },
                None => Run { text: inner, ..Run::default() },
            };
            match c {
                '*' => run.bold = true,
                '_' => run.italic = true,
                '~' => run.strike = true,
                _ => run.code = true,
            }
            out.push(run);
            i = end + 1;
            continue;
        }
        if c == '@' && boundary && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()) {
            flush(&mut out, &mut plain);
            let word_end = chars[i + 1..].iter().position(|x| !(x.is_alphanumeric() || *x == '.' || *x == '-')).map_or(chars.len(), |p| p + i + 1);
            let named = names
                .iter()
                .filter(|n| !n.is_empty() && !n.starts_with('#'))
                .map(|n| n.chars().collect::<Vec<char>>())
                .filter(|n| chars[i + 1..].starts_with(n))
                .map(|n| i + 1 + n.len())
                .max();
            let end = named.unwrap_or(word_end);
            out.push(Run { text: chars[i..end].iter().collect(), mention: true, ..Run::default() });
            i = end;
            continue;
        }
        // `#channel` mentions: highlighted only when matched against a `#…` entry in `names`
        // (so issue numbers like `#123` stay ordinary text).
        if c == '#' && boundary {
            let named = names
                .iter()
                .filter_map(|n| n.strip_prefix('#').filter(|rest| !rest.is_empty()))
                .map(|n| n.chars().collect::<Vec<char>>())
                .filter(|n| chars[i + 1..].starts_with(n) && chars.get(i + 1 + n.len()).is_none_or(|next| !next.is_alphanumeric() && *next != '-'))
                .map(|n| i + 1 + n.len())
                .max();
            if let Some(end) = named {
                flush(&mut out, &mut plain);
                out.push(Run { text: chars[i..end].iter().collect(), mention: true, ..Run::default() });
                i = end;
                continue;
            }
        }
        plain.push(c);
        i += 1;
    }
    flush(&mut out, &mut plain);
    out
}

#[cfg(test)]
mod tests {
    use super::{LineKind, inline, lines};

    #[test]
    fn markers_become_styles_and_only_markers_go() {
        let runs = inline("a *b* _c_ ~d~ `e` @Ada f", &[]);
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, "a b c d e @Ada f");
        assert!(runs.iter().any(|r| r.bold && r.text == "b"));
        assert!(runs.iter().any(|r| r.italic && r.text == "c"));
        assert!(runs.iter().any(|r| r.strike && r.text == "d"));
        assert!(runs.iter().any(|r| r.code && r.text == "e"));
        assert!(runs.iter().any(|r| r.mention && r.text == "@Ada"));
        for literal in ["a*b*c", "snake_case_name", "2 * 3 * 4", "*", "`"] {
            let t: String = inline(literal, &[]).iter().map(|r| r.text.as_str()).collect();
            assert_eq!(t, literal, "{literal} stays as typed");
        }
    }

    #[test]
    fn links_bare_or_with_their_text_carry_the_address_and_prose_angles_stay() {
        let runs = inline("see <https://example.com/a|the plan>, https://example.com/b_c_d. and (https://example.com/e)", &[]);
        let links: Vec<(&str, &str)> = runs.iter().filter_map(|r| Some((r.text.as_str(), r.link.as_deref()?))).collect();
        assert_eq!(
            links,
            [
                ("the plan", "https://example.com/a"),
                ("https://example.com/b_c_d", "https://example.com/b_c_d"),
                ("https://example.com/e", "https://example.com/e")
            ]
        );
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        assert!(text.ends_with(". and (https://example.com/e)"), "the punctuation after an address stays text: {text}");
        assert!(inline("*<https://example.com|bold link>*", &[]).iter().any(|r| r.bold && r.link.is_some() && r.text == "bold link"));
        for literal in ["a < b > c", "<not a link>", "<https://has space|x>", "`<https://example.com|code>`"] {
            assert!(inline(literal, &[]).iter().all(|r| r.link.is_none() || literal.contains("has space")), "{literal}");
        }
        assert!(super::plain("hi <https://example.com|there>").ends_with("there"));
    }

    #[test]
    fn a_long_bare_address_is_shortened_where_drawn_and_kept_whole_as_the_link() {
        let url = format!("https://dashboards.example.com/d/adoption/overview?orgId=1&from=now&to=now&{}", "x".repeat(80));
        let run = inline(&url, &[]).remove(0);
        assert_eq!(run.link.as_deref(), Some(url.as_str()));
        assert!(run.shown().chars().count() < url.chars().count() && run.shown().starts_with("dashboards.example.com/d/adoption"));
        assert_eq!(super::short("https://www.example.com/"), "example.com");
    }

    #[test]
    fn fences_hold_code_lines_as_they_are() {
        let l = lines("before\n```\nlet *x* = 1;\n```\n> said");
        let kinds: Vec<LineKind> = l.iter().map(|(k, _)| *k).collect();
        assert_eq!(kinds, [LineKind::Plain, LineKind::Fence, LineKind::Code, LineKind::Fence, LineKind::Quote]);
        assert_eq!(l[2].1, "let *x* = 1;");
    }
}
