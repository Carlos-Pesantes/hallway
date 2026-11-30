//! The engine's markup (`*bold*`, `_italic_`, backticked code, `> quote` lines, `@mentions`)
//! as an egui layout.

use egui::text::{LayoutJob, TextFormat};
use egui::{FontFamily, FontId};

use hallway_engine::markup::{self, LineKind};

use crate::Theme;

/// Body text at `size` points.
pub fn layout(body: &str, theme: &Theme, size: f32) -> LayoutJob {
    layout_with(body, theme, size, &[], None)
}

/// Body text, with `@Name` marked for each of `names` (the people the message mentions); any
/// other `@word` is marked as one word. Parsing is the engine's (`markup`), so the terminal and
/// the desktop agree. `bold` is the family that draws strong text bold (`fonts::has_bold`); without
/// one, an underline marks it.
pub fn layout_with(body: &str, theme: &Theme, size: f32, names: &[String], bold: Option<&FontFamily>) -> LayoutJob {
    layout_links(body, theme, size, names, bold).0
}

/// Where a link is in a laid-out body: which characters of its text, and the address.
pub type LinkAt = (std::ops::Range<usize>, String);

/// [`layout_with`], and where its links are, so a click on one can open it.
pub fn layout_links(body: &str, theme: &Theme, size: f32, names: &[String], bold: Option<&FontFamily>) -> (LayoutJob, Vec<LinkAt>) {
    let mut laid = Laid { job: LayoutJob::default(), links: Vec::new() };
    let lines: Vec<(LineKind, &str)> = markup::lines(body).into_iter().filter(|(k, _)| *k != LineKind::Fence).collect();
    for (i, (kind, text)) in lines.iter().enumerate() {
        match kind {
            LineKind::Code => {
                let mut f = fmt(theme.text, size, false, true);
                f.background = theme.chip;
                laid.job.append(if text.is_empty() { " " } else { text }, 0.0, f);
            }
            LineKind::Quote => {
                // Indented and in the muted colour; no bar glyph, which not every font has.
                laid.job.append("    ", 0.0, fmt(theme.muted, size, false, false));
                inline(&mut laid, text, theme, LineFmt { size, quote: true, force_bold: false }, names, bold);
            }
            LineKind::Heading(lvl) => {
                let h_size = match lvl {
                    1 => size + 3.0,
                    2 => size + 2.0,
                    _ => size + 1.0,
                };
                inline(&mut laid, text, theme, LineFmt { size: h_size, quote: false, force_bold: true }, names, bold);
            }
            LineKind::Rule => {
                laid.job.append("---", 0.0, fmt(theme.muted, size, false, false));
            }
            _ => {
                let trimmed = text.trim_start();
                if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
                    laid.job.append("  • ", 0.0, fmt(theme.muted, size, false, false));
                    inline(&mut laid, rest, theme, LineFmt { size, quote: false, force_bold: false }, names, bold);
                } else {
                    inline(&mut laid, text, theme, LineFmt { size, quote: false, force_bold: false }, names, bold);
                }
            }
        }
        if i + 1 < lines.len() {
            laid.job.append("\n", 0.0, fmt(theme.text, size, false, false));
        }
    }
    (laid.job, laid.links)
}

fn fmt(color: egui::Color32, size: f32, italics: bool, code: bool) -> TextFormat {
    TextFormat {
        font_id: FontId::new(if code { size - 1.0 } else { size }, if code { FontFamily::Monospace } else { FontFamily::Proportional }),
        color,
        italics,
        ..TextFormat::default()
    }
}

/// What a body is laid out into: the text, and where its links are.
struct Laid {
    job: LayoutJob,
    links: Vec<LinkAt>,
}

struct LineFmt {
    size: f32,
    quote: bool,
    force_bold: bool,
}

fn inline(out: &mut Laid, text: &str, theme: &Theme, style: LineFmt, names: &[String], bold: Option<&FontFamily>) {
    let base = if style.quote { theme.muted } else { theme.text };
    for run in markup::inline(text, names) {
        let is_bold = style.force_bold || run.bold;
        let mut f = fmt(if is_bold { theme.text } else { base }, style.size, style.quote || run.italic, run.code);
        if run.code {
            f.background = theme.chip;
        }
        if run.strike {
            f.strikethrough = egui::Stroke::new(1.0, base);
        }
        if is_bold {
            match bold {
                Some(family) if !run.code => f.font_id.family = family.clone(),
                // No face draws it bold: a hairline under the text stands in, so bold isn't
                // shown by colour alone.
                _ => f.underline = egui::Stroke::new(0.5, theme.text),
            }
        }
        if run.mention {
            f.color = theme.mention;
            f.background = theme.mention_bg;
            if let Some(family) = bold
                && !run.code
            {
                f.font_id.family = family.clone();
            }
        }
        let shown = run.shown();
        if let Some(url) = run.link.as_deref().filter(|u| u.starts_with("https://")) {
            // Underlined as well as coloured, so a link isn't told by colour alone.
            // Clickable `#channel` pills keep their mention contrast on `mention_bg`.
            if !run.mention {
                f.color = theme.accent;
            }
            f.underline = egui::Stroke::new(1.0, f.color);
            let start = out.job.text.chars().count();
            out.links.push((start..start + shown.chars().count(), url.to_string()));
        }
        out.job.append(&shown, 0.0, f);
    }
}
#[cfg(test)]
mod tests {
    use super::{layout, layout_with};
    use crate::Theme;

    fn first(j: &egui::text::LayoutJob) -> Option<String> {
        j.sections.first().map(|s| j.text[s.byte_range.start.0..s.byte_range.end.0].to_string())
    }

    #[test]
    fn markup_keeps_every_visible_character_and_drops_only_markers() {
        let job = layout("hi *there* @Ada\n> quoted `code`", &Theme::light(), 14.0);
        assert_eq!(job.text, "hi there @Ada\n    quoted code");
        for odd in ["*", "**", "_a", "@", "> ", "```", "a*b*c"] {
            let _ = layout(odd, &Theme::light(), 14.0);
        }
        assert_eq!(layout("a*b*c", &Theme::light(), 14.0).text, "a*b*c", "markers inside words stay");
    }

    #[test]
    fn strong_text_is_drawn_bold_where_a_face_can_and_underlined_where_none_can() {
        let bold = egui::FontFamily::Name("bold".into());
        let strong = |j: &egui::text::LayoutJob| j.sections.iter().find(|s| &j.text[s.byte_range.start.0..s.byte_range.end.0] == "there").cloned();
        let with = strong(&layout_with("hi *there*", &Theme::light(), 14.0, &[], Some(&bold))).unwrap();
        assert_eq!(with.format.font_id.family, bold);
        assert_eq!(with.format.underline, egui::Stroke::NONE);
        let without = strong(&layout_with("hi *there*", &Theme::light(), 14.0, &[], None)).unwrap();
        assert_ne!(without.format.underline, egui::Stroke::NONE, "not shown by colour alone");
    }

    #[test]
    fn a_link_shows_its_text_underlined_and_says_where_it_is_to_open() {
        let (job, links) = super::layout_links("see <https://example.com/plan|the plan> now", &Theme::light(), 14.0, &[], None);
        assert_eq!(job.text, "see the plan now");
        let (range, url) = links.first().expect("a link");
        assert_eq!(url, "https://example.com/plan");
        let text: String = job.text.chars().skip(range.start).take(range.len()).collect();
        assert_eq!(text, "the plan");
        let section = job.sections.iter().find(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0] == "the plan").unwrap();
        assert_ne!(section.format.underline, egui::Stroke::NONE, "not shown by colour alone");
    }

    #[test]
    fn a_mention_covers_the_whole_name_and_no_more() {
        let names = vec!["Sam Rivera".to_string()];
        assert_eq!(first(&layout_with("@Sam Rivera Can you look", &Theme::light(), 14.0, &names, None)).as_deref(), Some("@Sam Rivera"));
        assert_eq!(first(&layout("@Sam Rivera Can you look", &Theme::light(), 14.0)).as_deref(), Some("@Sam"), "an unknown name: one word");
    }
}
