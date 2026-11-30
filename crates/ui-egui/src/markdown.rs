//! Formatted Markdown rendering for `.md` file previews (both compact inline cards and the full
//! scrollable document viewer), using Hallway's theme tokens and bundled fonts.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Frame, Margin, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use hallway_engine::markdown::{Block, ListItem, Span, parse, preview_blocks};
use serde_json::json;

use crate::{Actions, Theme};

#[derive(Clone, Copy)]
struct MdStyle {
    compact: bool,
    muted: bool,
}

/// Render a formatted Markdown document into `ui`.
///
/// When `compact` is true, renders at most 6 top-level blocks with tighter spacing for an inline
/// message card preview, returning whether more content exists in the full document.
pub(crate) fn render(ui: &mut Ui, source: &str, compact: bool, theme: &Theme, actions: &mut Actions) -> bool {
    let (blocks, truncated) = if compact { preview_blocks(source, 6) } else { (parse(source), false) };
    let gap = if compact { 4.0 } else { 7.0 };
    let style = MdStyle { compact, muted: false };
    for (i, block) in blocks.iter().enumerate() {
        render_block(ui, block, style, theme, actions);
        if i + 1 < blocks.len() {
            ui.add_space(gap);
        }
    }
    truncated
}

fn render_block(ui: &mut Ui, block: &Block, style: MdStyle, theme: &Theme, actions: &mut Actions) {
    let base = if style.compact { 13.0 } else { 14.5 };
    match block {
        Block::Heading { level, spans } => render_heading(ui, *level, spans, style.compact, theme, actions),
        Block::Paragraph(spans) => render_spans(ui, spans, base, false, style.muted, theme, actions),
        Block::CodeBlock { language, code } => render_code_block(ui, language.as_deref(), code, style.compact, theme),
        Block::BlockQuote(children) => render_blockquote(ui, children, style.compact, theme, actions),
        Block::List { ordered, start, items } => render_list(ui, ordered.then_some(*start), items, style, theme, actions),
        Block::Table { headers, rows } => render_table(ui, headers, rows, style.compact, theme, actions),
        Block::Rule => {
            ui.add_space(2.0);
            let rect = ui.available_rect_before_wrap();
            ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme.rule));
            ui.add_space(2.0);
        }
    }
}

fn render_heading(ui: &mut Ui, level: u8, spans: &[Span], compact: bool, theme: &Theme, actions: &mut Actions) {
    let size = match (compact, level) {
        (true, 1) => 15.5,
        (true, 2) => 14.5,
        (true, _) => 13.5,
        (false, 1) => 20.0,
        (false, 2) => 17.5,
        (false, 3) => 15.5,
        (false, _) => 14.5,
    };
    let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
    let r = render_spans_response(ui, spans, size, true, false, theme, actions);
    if !plain.is_empty() {
        r.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &plain));
    }
    if !compact && level <= 2 {
        ui.add_space(2.0);
        let rect = ui.available_rect_before_wrap();
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme.rule));
    }
}

fn render_code_block(ui: &mut Ui, language: Option<&str>, code: &str, compact: bool, theme: &Theme) {
    let size = if compact { 12.0 } else { 13.0 };
    let shown = if compact {
        let lines: Vec<&str> = code.lines().collect();
        if lines.len() > 6 {
            let mut s = lines[..6].join("\n");
            s.push_str("\n…");
            s
        } else {
            code.to_string()
        }
    } else {
        code.to_string()
    };
    Frame::new().fill(theme.sidebar).stroke(Stroke::new(1.0, theme.control_border)).corner_radius(4).inner_margin(Margin::symmetric(8, 6)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            if let Some(lang) = language {
                ui.label(egui::RichText::new(lang).size(11.0).color(theme.muted));
                ui.add_space(2.0);
            }
            ui.add(egui::Label::new(egui::RichText::new(shown).font(FontId::monospace(size)).color(theme.text)).wrap());
        },
    );
}

fn render_blockquote(ui: &mut Ui, children: &[Block], compact: bool, theme: &Theme, actions: &mut Actions) {
    let style = MdStyle { compact, muted: true };
    let resp = ui.horizontal_top(|ui| {
        ui.add_space(10.0);
        ui.vertical(|ui| {
            for (i, child) in children.iter().enumerate() {
                render_block(ui, child, style, theme, actions);
                if i + 1 < children.len() {
                    ui.add_space(3.0);
                }
            }
        });
    });
    let rect = resp.response.rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_max(pos2(rect.left() + 2.0, rect.top()), pos2(rect.left() + 5.0, rect.bottom())),
        1.5,
        theme.control_border,
    );
}

fn render_list(ui: &mut Ui, ordered_start: Option<u32>, items: &[ListItem], style: MdStyle, theme: &Theme, actions: &mut Actions) {
    let base = if style.compact { 13.0 } else { 14.5 };
    let limit = if style.compact { 5 } else { items.len() };
    for (idx, item) in items.iter().take(limit).enumerate() {
        ui.horizontal_top(|ui| {
            ui.add_space(4.0);
            if let Some(checked) = item.checked {
                paint_checkbox(ui, checked, theme);
            } else if let Some(start) = ordered_start {
                let n = start.saturating_add(u32::try_from(idx).unwrap_or(0));
                ui.label(egui::RichText::new(format!("{n}.")).size(base).color(theme.muted));
            } else {
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, base + 2.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 2.2, theme.muted);
            }
            ui.vertical(|ui| {
                render_spans(ui, &item.spans, base, false, style.muted, theme, actions);
                for child in &item.children {
                    ui.add_space(2.0);
                    render_block(ui, child, style, theme, actions);
                }
            });
        });
        if idx + 1 < limit {
            ui.add_space(2.0);
        }
    }
    if items.len() > limit {
        ui.label(egui::RichText::new(format!("… {} more items", items.len() - limit)).size(12.0).color(theme.muted));
    }
}

/// Crisp vector checkbox so task lists never depend on Unicode checkbox glyphs.
fn paint_checkbox(ui: &mut Ui, checked: bool, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
    let box_rect = egui::Rect::from_center_size(rect.center(), vec2(11.0, 11.0));
    let p = ui.painter();
    if checked {
        p.rect_filled(box_rect, 2.0, theme.accent);
        let c = box_rect.center();
        let stroke = Stroke::new(1.5, theme.on_accent);
        p.line_segment([c + vec2(-3.0, 0.2), c + vec2(-0.8, 2.4)], stroke);
        p.line_segment([c + vec2(-0.8, 2.4), c + vec2(3.2, -2.4)], stroke);
    } else {
        p.rect_stroke(box_rect, 2.0, Stroke::new(1.2, theme.muted), egui::StrokeKind::Inside);
    }
}

fn render_table(ui: &mut Ui, headers: &[Vec<Span>], rows: &[Vec<Vec<Span>>], compact: bool, theme: &Theme, actions: &mut Actions) {
    let size = if compact { 12.5 } else { 13.5 };
    let row_limit = if compact { 4 } else { rows.len() };
    Frame::new().stroke(Stroke::new(1.0, theme.control_border)).corner_radius(4).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
        egui::Grid::new(ui.next_auto_id()).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
            for cell in headers {
                render_spans(ui, cell, size, true, false, theme, actions);
            }
            ui.end_row();
            for row in rows.iter().take(row_limit) {
                for cell in row {
                    render_spans(ui, cell, size, false, false, theme, actions);
                }
                ui.end_row();
            }
        });
        if rows.len() > row_limit {
            ui.add_space(2.0);
            ui.label(egui::RichText::new(format!("… {} more rows", rows.len() - row_limit)).size(12.0).color(theme.muted));
        }
    });
}

fn render_spans(ui: &mut Ui, spans: &[Span], size: f32, force_bold: bool, muted: bool, theme: &Theme, actions: &mut Actions) {
    let _ = render_spans_response(ui, spans, size, force_bold, muted, theme, actions);
}

fn render_spans_response(
    ui: &mut Ui,
    spans: &[Span],
    size: f32,
    force_bold: bool,
    muted: bool,
    theme: &Theme,
    actions: &mut Actions,
) -> egui::Response {
    let bold_family = crate::fonts::has_bold(ui.ctx()).then(|| crate::fonts::bold_family(ui.ctx()));
    let mut job = LayoutJob::default();
    let mut links: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let base_color = if muted { theme.muted } else { theme.text };

    for span in spans {
        let is_bold = force_bold || span.bold;
        let mut f = TextFormat {
            font_id: FontId::new(if span.code { size - 1.0 } else { size }, if span.code { FontFamily::Monospace } else { FontFamily::Proportional }),
            color: if is_bold { theme.text } else { base_color },
            italics: muted || span.italic,
            ..TextFormat::default()
        };
        if span.code {
            f.background = theme.chip;
        }
        if span.strike {
            f.strikethrough = Stroke::new(1.0, base_color);
        }
        if is_bold && !span.code {
            if let Some(fam) = &bold_family {
                f.font_id.family = fam.clone();
            } else {
                f.underline = Stroke::new(0.5, theme.text);
            }
        }
        if let Some(url) = &span.link {
            f.color = theme.accent;
            f.underline = Stroke::new(1.0, theme.accent);
            let start = job.text.chars().count();
            let len = span.text.chars().count();
            links.push((start..start + len, url.clone()));
        }
        job.append(&span.text, 0.0, f);
    }

    if job.text.is_empty() {
        job.append(" ", 0.0, TextFormat { font_id: FontId::proportional(size), color: Color32::TRANSPARENT, ..TextFormat::default() });
    }
    let width = ui.available_width().max(40.0);
    job.wrap.max_width = width;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), base_color);

    for (range, url) in links {
        let label: String = galley.text().chars().skip(range.start).take(range.end.saturating_sub(range.start)).collect();
        let a = galley.pos_from_cursor(egui::text::CCursor::new(range.start)).translate(rect.min.to_vec2());
        let b = galley.pos_from_cursor(egui::text::CCursor::new(range.end)).translate(rect.min.to_vec2());
        let link_rect = a.union(b);
        let link_id = response.id.with(("md-link", range.start, &url));
        let lr = ui.interact(link_rect, link_id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&url);
        lr.widget_info(|| WidgetInfo::labeled(Role::Link, true, &label));
        if lr.clicked() {
            actions.push(("link.open".to_string(), json!({"url": url})));
        }
    }
    response
}
