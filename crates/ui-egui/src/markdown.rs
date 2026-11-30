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
/// When `compact` is true, renders at most 4 top-level blocks with tighter spacing for an inline
/// message card preview, returning whether more content exists in the full document.
pub(crate) fn render(ui: &mut Ui, source: &str, compact: bool, theme: &Theme, actions: &mut Actions) -> bool {
    let (blocks, truncated) = if compact { preview_blocks(source, 4) } else { (parse(source), false) };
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
        if lines.len() > 3 {
            let mut s = lines[..3].join("\n");
            s.push_str("\n…");
            s
        } else {
            code.to_string()
        }
    } else {
        code.to_string()
    };
    let max_w = ui.available_width().min(ui.clip_rect().width()).max(80.0);
    Frame::new().fill(theme.sidebar).stroke(Stroke::new(1.0, theme.control_border)).corner_radius(4).inner_margin(Margin::symmetric(8, 6)).show(
        ui,
        |ui| {
            let inner = (max_w - 16.0).max(60.0);
            ui.set_width(inner);
            ui.set_max_width(inner);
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
    let limit = if style.compact { 3 } else { items.len() };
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
    let cols = headers.len();
    if cols == 0 {
        return;
    }
    let size = if compact { 12.0 } else { 13.5 };
    let pad_x = if compact { 8.0 } else { 10.0 };
    let pad_y = if compact { 4.0 } else { 6.0 };
    let row_limit = if compact { 2 } else { rows.len() };
    let visible_rows = &rows[..rows.len().min(row_limit)];
    let avail_w = (ui.available_width().min(ui.clip_rect().width()) - 2.0).max(120.0);

    // Measure each column's natural single-line width across headers and visible rows.
    let mut nat = vec![64.0f32; cols];
    for (c, cell) in headers.iter().enumerate() {
        nat[c] = nat[c].max(measure_spans_width(ui, cell, size, true, theme) + pad_x * 2.0);
    }
    for row in visible_rows {
        for (c, cell) in row.iter().take(cols).enumerate() {
            nat[c] = nat[c].max(measure_spans_width(ui, cell, size, false, theme) + pad_x * 2.0);
        }
    }
    for w in &mut nat {
        *w = w.clamp(64.0, 440.0);
    }

    // Allocate the full available width proportionally so columns wrap inside the readable area
    // instead of overflowing off-screen; only very wide multi-column tables scroll horizontally.
    let floor = if compact { 72.0 } else { 88.0 };
    let min_col = (avail_w / (cols as f32)).min(floor).max(52.0);
    let sum_nat: f32 = nat.iter().sum();
    let col_w: Vec<f32> = if sum_nat <= avail_w {
        let scale = avail_w / sum_nat.max(1.0);
        nat.into_iter().map(|w| w * scale).collect()
    } else {
        let scale = avail_w / sum_nat.max(1.0);
        nat.into_iter().map(|w| (w * scale).max(min_col)).collect()
    };
    let table_w: f32 = col_w.iter().sum();

    let layout = TableLayout { col_w: &col_w, table_w, size, pad_x, pad_y };
    let draw_inner = |ui: &mut Ui, actions: &mut Actions| {
        Frame::new().stroke(Stroke::new(1.0, theme.control_border)).corner_radius(4).inner_margin(Margin::ZERO).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            render_table_row(ui, headers, &layout, true, Some(theme.sidebar), theme, actions);
            for (r_idx, row) in visible_rows.iter().enumerate() {
                let bg = (r_idx % 2 == 1).then(|| theme.sidebar.gamma_multiply(0.45));
                render_table_row(ui, row, &layout, false, bg, theme, actions);
            }
        });
    };

    if table_w > avail_w + 1.0 && !compact {
        egui::ScrollArea::horizontal().id_salt(ui.next_auto_id()).max_width(avail_w).show(ui, |ui| {
            draw_inner(ui, actions);
        });
    } else {
        draw_inner(ui, actions);
    }
    if rows.len() > row_limit {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(format!("… {} more rows", rows.len() - row_limit)).size(12.0).color(theme.muted));
    }
}

fn measure_spans_width(ui: &mut Ui, spans: &[Span], size: f32, force_bold: bool, theme: &Theme) -> f32 {
    let (mut job, _) = build_spans_job(ui, spans, size, force_bold, false, theme);
    job.wrap.max_width = f32::INFINITY;
    ui.fonts_mut(|f| f.layout_job(job)).size().x
}

struct TableLayout<'a> {
    col_w: &'a [f32],
    table_w: f32,
    size: f32,
    pad_x: f32,
    pad_y: f32,
}

fn render_table_row(
    ui: &mut Ui,
    cells: &[Vec<Span>],
    layout: &TableLayout<'_>,
    is_header: bool,
    bg: Option<Color32>,
    theme: &Theme,
    actions: &mut Actions,
) {
    let mut laid = Vec::with_capacity(layout.col_w.len());
    let mut max_h = layout.size + 2.0;
    for (c, &w) in layout.col_w.iter().enumerate() {
        let cell_spans = cells.get(c).map_or(&[][..], Vec::as_slice);
        let (mut job, links) = build_spans_job(ui, cell_spans, layout.size, is_header, false, theme);
        job.wrap.max_width = (w - layout.pad_x * 2.0).max(24.0);
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        max_h = max_h.max(galley.size().y);
        laid.push((galley, links));
    }
    let row_h = max_h + layout.pad_y * 2.0;
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(layout.table_w, row_h), Sense::hover());
    let p = ui.painter();
    if let Some(fill) = bg {
        p.rect_filled(row_rect, 0.0, fill);
    }
    if !is_header {
        p.hline(row_rect.x_range(), row_rect.top(), Stroke::new(1.0, theme.rule));
    }
    let mut x = row_rect.left();
    for (c, ((galley, links), &w)) in laid.into_iter().zip(layout.col_w.iter()).enumerate() {
        if c > 0 {
            ui.painter().vline(x, row_rect.y_range(), Stroke::new(1.0, theme.rule));
        }
        let cell_pos = pos2(x + layout.pad_x, row_rect.top() + layout.pad_y);
        ui.painter().galley(cell_pos, galley.clone(), theme.text);
        wire_links(ui, row_resp.id.with(("cell", c)), cell_pos, &galley, links, actions);
        x += w;
    }
}

fn render_spans(ui: &mut Ui, spans: &[Span], size: f32, force_bold: bool, muted: bool, theme: &Theme, actions: &mut Actions) {
    let _ = render_spans_response(ui, spans, size, force_bold, muted, theme, actions);
}

fn build_spans_job(
    ui: &Ui,
    spans: &[Span],
    size: f32,
    force_bold: bool,
    muted: bool,
    theme: &Theme,
) -> (LayoutJob, Vec<(std::ops::Range<usize>, String)>) {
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
    (job, links)
}

fn wire_links(
    ui: &mut Ui,
    base_id: egui::Id,
    origin: egui::Pos2,
    galley: &std::sync::Arc<egui::Galley>,
    links: Vec<(std::ops::Range<usize>, String)>,
    actions: &mut Actions,
) {
    for (range, url) in links {
        let label: String = galley.text().chars().skip(range.start).take(range.end.saturating_sub(range.start)).collect();
        let a = galley.pos_from_cursor(egui::text::CCursor::new(range.start)).translate(origin.to_vec2());
        let b = galley.pos_from_cursor(egui::text::CCursor::new(range.end)).translate(origin.to_vec2());
        let link_rect = a.union(b);
        let link_id = base_id.with(("md-link", range.start, &url));
        let lr = ui.interact(link_rect, link_id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&url);
        lr.widget_info(|| WidgetInfo::labeled(Role::Link, true, &label));
        if lr.clicked() {
            actions.push(("link.open".to_string(), json!({"url": url})));
        }
    }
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
    let base_color = if muted { theme.muted } else { theme.text };
    let (mut job, links) = build_spans_job(ui, spans, size, force_bold, muted, theme);
    let width = ui.available_width().min(ui.clip_rect().width()).max(40.0);
    job.wrap.max_width = width;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), base_color);
    wire_links(ui, response.id, rect.min, &galley, links, actions);
    response
}
