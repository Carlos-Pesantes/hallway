//! Rich desktop composer: live-styled clean-hidden-markers Markdown editing, pixel-accurate caret
//! and selection, mouse click/drag/double-click selection, toggleable formatting toolbar, and
//! staged image/file attachment preview tray.

use std::ops::Range;

use egui::accesskit::Role;
use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2, WidgetInfo,
};
use hallway_engine::{ComposerView, StagedAttachmentView, markup};
use serde_json::json;

use crate::Theme;
use crate::draw::{Actions, BODY, PICTURES, Pictures, SMALL, act, keep_keys, pointed};

/// Maximum height of the composer's scrollable text area before scrolling vertically.
const MAX_COMPOSER_HEIGHT: f32 = 180.0;

/// Draw the full composer (editing/quoting banner, staged attachment tray, live-preview text area,
/// formatting toolbar, utility actions, and autocomplete suggestions).
pub(crate) fn draw(ui: &mut Ui, c: &ComposerView, pane: &str, focused: bool, theme: &Theme, actions: &mut Actions) {
    if c.editing {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Editing your message: Enter saves, Esc cancels").size(SMALL).color(theme.muted));
            if ui.small_button("Cancel").clicked() {
                act(actions, "composer.cancelEdit", json!({}));
            }
        });
    }
    if let Some(q) = &c.quoting {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Quoting: {q}")).size(SMALL).color(theme.muted));
            if ui.small_button("Cancel").clicked() {
                act(actions, "composer.cancelQuote", json!({}));
            }
        });
    }

    let stroke = Stroke::new(if focused { 1.5 } else { 1.0 }, if focused { theme.accent } else { theme.control_border });
    let frame = Frame::new().fill(theme.surface).stroke(stroke).corner_radius(8).inner_margin(Margin::ZERO);
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !c.attachments.is_empty() {
            attachment_tray(ui, &c.attachments, theme, actions);
        }
        if c.toolbar {
            expanded_body(ui, c, pane, focused, theme, actions);
        } else {
            compact_body(ui, c, pane, focused, theme, actions);
        }
    });
    let _ = inner;

    if let Some(h) = &c.hint {
        ui.label(RichText::new(h).size(SMALL).color(theme.muted));
    }
    if !c.suggestions.is_empty() {
        emoji_suggestions(ui, &c.suggestions, theme, actions);
    }
    if !c.mention_suggestions.is_empty() {
        mention_suggestions(ui, &c.mention_suggestions, theme, actions);
    }
    if !c.channel_suggestions.is_empty() {
        channel_suggestions(ui, &c.channel_suggestions, theme, actions);
    }
}

/// Compact single-row composer (when unfocused and empty, or when the formatting bar is collapsed).
fn compact_body(ui: &mut Ui, c: &ComposerView, pane: &str, focused: bool, theme: &Theme, actions: &mut Actions) {
    Frame::new().inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // Reserve space on the right for the compact icon cluster (`Aa`, `@`, emoji, attach, send).
            let controls_w = 152.0;
            let text_w = (ui.available_width() - controls_w).max(80.0);
            ui.allocate_ui_with_layout(Vec2::new(text_w, 24.0), Layout::top_down(Align::Min), |ui| {
                text_area(ui, c, pane, focused, theme, actions);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                send_button(ui, c, theme, actions);
                attach_button(ui, theme, actions);
                emoji_button(ui, theme, actions);
                mention_button(ui, pane, theme, actions);
                toolbar_toggle_button(ui, c.toolbar, theme, actions);
            });
        });
    });
}

/// Expanded composer (default once focused): scrollable multi-line live-preview surface above a
/// dedicated formatting & action toolbar.
fn expanded_body(ui: &mut Ui, c: &ComposerView, pane: &str, focused: bool, theme: &Theme, actions: &mut Actions) {
    let wrap_w = (ui.available_width().min(ui.clip_rect().width()) - 24.0).max(60.0);
    let bold = crate::fonts::has_bold(ui.ctx()).then(|| crate::fonts::bold_family(ui.ctx()));
    let pre = if c.draft.is_empty() {
        None
    } else {
        let doc = build_live_doc(c, theme, bold.as_ref(), wrap_w);
        let galley = ui.fonts_mut(|f| f.layout_job(doc.job.clone()));
        Some((doc, galley))
    };
    let scroll_h = pre.as_ref().map_or(22.0, |(_, g)| (g.size().y + 2.0).clamp(22.0, MAX_COMPOSER_HEIGHT));

    Frame::new().inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(wrap_w);
        ui.set_max_width(wrap_w);
        ScrollArea::vertical().id_salt(("composer-scroll", pane)).min_scrolled_height(scroll_h).max_height(scroll_h).auto_shrink([false, true]).show(
            ui,
            |ui| {
                ui.set_width(wrap_w);
                ui.set_max_width(wrap_w);
                text_area_with(ui, c, TextCtx { pane, focused, wrap_w }, theme, pre, actions);
            },
        );
    });
    // Subtle divider between text surface and bottom formatting bar.
    let rule_rect = ui.available_rect_before_wrap();
    ui.painter().hline(rule_rect.left() + 1.0..=rule_rect.right() - 1.0, rule_rect.top(), Stroke::new(1.0, theme.rule));
    Frame::new()
        .fill(theme.chip.gamma_multiply(0.45))
        .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 7, se: 7 })
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            let narrow = ui.available_width() < 430.0;
            if narrow {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                    format_buttons_strip(ui, c, theme, actions);
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    attach_button(ui, theme, actions);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        send_button(ui, c, theme, actions);
                        emoji_button(ui, theme, actions);
                        mention_button(ui, pane, theme, actions);
                        toolbar_toggle_button(ui, c.toolbar, theme, actions);
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    attach_button(ui, theme, actions);
                    toolbar_divider(ui, theme);
                    format_buttons_strip(ui, c, theme, actions);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        send_button(ui, c, theme, actions);
                        emoji_button(ui, theme, actions);
                        mention_button(ui, pane, theme, actions);
                        toolbar_toggle_button(ui, c.toolbar, theme, actions);
                    });
                });
            }
        });
}

fn format_buttons_strip(ui: &mut Ui, c: &ComposerView, theme: &Theme, actions: &mut Actions) {
    let af = c.active_formats;
    format_button(ui, FormatBtn::Bold, af.bold, "Bold (Ctrl+B)", theme, actions);
    format_button(ui, FormatBtn::Italic, af.italic, "Italic (Ctrl+I)", theme, actions);
    format_button(ui, FormatBtn::Strike, af.strike, "Strikethrough (Ctrl+Shift+X)", theme, actions);
    format_button(ui, FormatBtn::Code, af.code, "Inline code (Ctrl+E)", theme, actions);
    toolbar_divider(ui, theme);
    format_button(ui, FormatBtn::OrderedList, af.ordered_list, "Numbered list (Ctrl+Shift+7)", theme, actions);
    format_button(ui, FormatBtn::BulletList, af.bullet_list, "Bulleted list (Ctrl+Shift+8)", theme, actions);
    format_button(ui, FormatBtn::Quote, af.quote, "Blockquote (Ctrl+Shift+9)", theme, actions);
    format_button(ui, FormatBtn::CodeBlock, af.code_block, "Code block (Ctrl+Shift+C)", theme, actions);
    format_button(ui, FormatBtn::Link, false, "Link (Ctrl+Shift+U)", theme, actions);
}

fn toolbar_divider(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, 18.0), Sense::hover());
    ui.painter().vline(rect.center().x, rect.top() + 2.0..=rect.bottom() - 2.0, Stroke::new(1.0, theme.rule));
}

#[derive(Clone, Copy)]
enum FormatBtn {
    Bold,
    Italic,
    Strike,
    Code,
    OrderedList,
    BulletList,
    Quote,
    CodeBlock,
    Link,
}

impl FormatBtn {
    fn kind(self) -> &'static str {
        match self {
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Strike => "strike",
            Self::Code => "code",
            Self::OrderedList => "orderedList",
            Self::BulletList => "bulletList",
            Self::Quote => "quote",
            Self::CodeBlock => "codeBlock",
            Self::Link => "link",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Bold => "Bold",
            Self::Italic => "Italic",
            Self::Strike => "Strikethrough",
            Self::Code => "Inline code",
            Self::OrderedList => "Numbered list",
            Self::BulletList => "Bulleted list",
            Self::Quote => "Blockquote",
            Self::CodeBlock => "Code block",
            Self::Link => "Link",
        }
    }
}

fn icon_slot(ui: &mut Ui, size: Vec2, active: bool, label: &str, tooltip: &str, theme: &Theme) -> (Rect, egui::Response) {
    let (rect, mut r) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        theme.accent.gamma_multiply(0.18)
    } else if r.hovered() {
        theme.chip
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 4.0, bg);
    }
    if active {
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, theme.accent.gamma_multiply(0.45)), egui::StrokeKind::Inside);
    }
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
    r = r.on_hover_text(tooltip);
    (rect, r)
}

fn format_button(ui: &mut Ui, btn: FormatBtn, active: bool, tooltip: &str, theme: &Theme, actions: &mut Actions) {
    let (rect, r) = icon_slot(ui, Vec2::new(26.0, 24.0), active, btn.label(), tooltip, theme);
    let fg = if active { theme.accent } else { theme.text };
    let p = ui.painter();
    let c = rect.center();
    let bold_family = crate::fonts::has_bold(ui.ctx()).then(|| crate::fonts::bold_family(ui.ctx()));
    match btn {
        FormatBtn::Bold => {
            let fam = bold_family.unwrap_or(FontFamily::Proportional);
            p.text(c, egui::Align2::CENTER_CENTER, "B", FontId::new(13.5, fam), fg);
        }
        FormatBtn::Italic => {
            let mut job = LayoutJob::default();
            job.append("I", 0.0, TextFormat { font_id: FontId::new(13.5, FontFamily::Proportional), color: fg, italics: true, ..Default::default() });
            let g = ui.fonts_mut(|f| f.layout_job(job));
            p.galley(c - g.size() * 0.5, g, fg);
        }
        FormatBtn::Strike => {
            p.text(c, egui::Align2::CENTER_CENTER, "S", FontId::new(13.0, FontFamily::Proportional), fg);
            p.hline(c.x - 5.5..=c.x + 5.5, c.y, Stroke::new(1.3, fg));
        }
        FormatBtn::Code => {
            p.text(c, egui::Align2::CENTER_CENTER, "</>", FontId::new(10.5, FontFamily::Monospace), fg);
        }
        FormatBtn::OrderedList => {
            p.text(Pos2::new(c.x - 5.0, c.y - 3.5), egui::Align2::CENTER_CENTER, "1", FontId::new(7.5, FontFamily::Proportional), fg);
            p.text(Pos2::new(c.x - 5.0, c.y + 3.5), egui::Align2::CENTER_CENTER, "2", FontId::new(7.5, FontFamily::Proportional), fg);
            p.hline(c.x - 1.0..=c.x + 6.5, c.y - 3.5, Stroke::new(1.4, fg));
            p.hline(c.x - 1.0..=c.x + 6.5, c.y + 3.5, Stroke::new(1.4, fg));
        }
        FormatBtn::BulletList => {
            for dy in [-4.0, 0.0, 4.0] {
                p.circle_filled(Pos2::new(c.x - 5.5, c.y + dy), 1.4, fg);
                p.hline(c.x - 2.0..=c.x + 6.5, c.y + dy, Stroke::new(1.4, fg));
            }
        }
        FormatBtn::Quote => {
            p.vline(c.x - 5.5, c.y - 5.5..=c.y + 5.5, Stroke::new(2.0, fg));
            p.hline(c.x - 1.5..=c.x + 6.5, c.y - 3.0, Stroke::new(1.4, fg));
            p.hline(c.x - 1.5..=c.x + 4.5, c.y + 2.5, Stroke::new(1.4, fg));
        }
        FormatBtn::CodeBlock => {
            let box_r = Rect::from_center_size(c, Vec2::new(14.0, 12.0));
            p.rect_stroke(box_r, 2.0, Stroke::new(1.2, fg), egui::StrokeKind::Inside);
            p.text(c, egui::Align2::CENTER_CENTER, "<>", FontId::new(8.5, FontFamily::Monospace), fg);
        }
        FormatBtn::Link => {
            let s = Stroke::new(1.3, fg);
            p.rect_stroke(Rect::from_center_size(Pos2::new(c.x - 3.0, c.y), Vec2::new(8.0, 5.5)), 2.5, s, egui::StrokeKind::Inside);
            p.rect_stroke(Rect::from_center_size(Pos2::new(c.x + 3.0, c.y), Vec2::new(8.0, 5.5)), 2.5, s, egui::StrokeKind::Inside);
        }
    }
    if pointed(ui, &r) {
        act(actions, "composer.format", json!({"kind": btn.kind()}));
    }
}

fn attach_button(ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
    let (rect, r) = icon_slot(ui, Vec2::new(26.0, 24.0), false, "Attach file", "Attach file or image (or drag & drop)", theme);
    let fg = theme.muted;
    let c = rect.center();
    let s = Stroke::new(1.4, fg);
    // Clean plus-in-circle attachment icon.
    ui.painter().circle_stroke(c, 6.5, s);
    ui.painter().hline(c.x - 3.2..=c.x + 3.2, c.y, s);
    ui.painter().vline(c.x, c.y - 3.2..=c.y + 3.2, s);
    if pointed(ui, &r) {
        act(actions, "__ui.pickFile", json!({}));
    }
}

fn toolbar_toggle_button(ui: &mut Ui, open: bool, theme: &Theme, actions: &mut Actions) {
    let (rect, r) = icon_slot(ui, Vec2::new(28.0, 24.0), open, "Formatting toolbar", "Toggle formatting toolbar (Ctrl+Shift+F)", theme);
    let fg = if open { theme.accent } else { theme.muted };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Aa", FontId::new(12.0, FontFamily::Proportional), fg);
    if pointed(ui, &r) {
        act(actions, "composer.toggleToolbar", json!({}));
    }
}

fn mention_button(ui: &mut Ui, pane: &str, theme: &Theme, actions: &mut Actions) {
    let (rect, r) = icon_slot(ui, Vec2::new(26.0, 24.0), false, "Mention someone", "Mention someone (@)", theme);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "@", FontId::new(13.0, FontFamily::Proportional), theme.muted);
    if pointed(ui, &r) {
        act(actions, "focus.set", json!({"pane": pane}));
        act(actions, "composer.insert", json!({"text": "@"}));
    }
}

fn emoji_button(ui: &mut Ui, theme: &Theme, actions: &mut Actions) {
    let (rect, r) = icon_slot(ui, Vec2::new(26.0, 24.0), false, "Insert emoji", "Insert emoji", theme);
    let fg = theme.muted;
    let c = rect.center();
    let p = ui.painter();
    p.circle_stroke(c, 6.5, Stroke::new(1.3, fg));
    p.circle_filled(Pos2::new(c.x - 2.3, c.y - 1.5), 1.0, fg);
    p.circle_filled(Pos2::new(c.x + 2.3, c.y - 1.5), 1.0, fg);
    let smile = [Pos2::new(c.x - 2.8, c.y + 1.4), Pos2::new(c.x - 1.2, c.y + 2.8), Pos2::new(c.x + 1.2, c.y + 2.8), Pos2::new(c.x + 2.8, c.y + 1.4)];
    p.add(egui::Shape::line(smile.to_vec(), Stroke::new(1.2, fg)));
    if pointed(ui, &r) {
        act(actions, "composer.openEmoji", json!({}));
    }
}

fn send_button(ui: &mut Ui, c: &ComposerView, theme: &Theme, actions: &mut Actions) {
    let ready = c.can_send && (!c.draft.trim().is_empty() || !c.attachments.is_empty());
    let (rect, mut r) = ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
    let bg = if ready { if r.hovered() { theme.accent.gamma_multiply(0.9) } else { theme.accent } } else { Color32::TRANSPARENT };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 5.0, bg);
    }
    let fg = if ready { theme.on_accent } else { theme.muted.gamma_multiply(0.6) };
    let ctr = rect.center();
    // Crisp right-pointing send arrow triangle.
    let arrow =
        vec![Pos2::new(ctr.x - 5.0, ctr.y - 4.5), Pos2::new(ctr.x + 5.5, ctr.y), Pos2::new(ctr.x - 5.0, ctr.y + 4.5), Pos2::new(ctr.x - 2.5, ctr.y)];
    ui.painter().add(egui::Shape::convex_polygon(arrow, fg, Stroke::NONE));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ready, "Send message"));
    r = r.on_hover_text(if ready { "Send (Enter)" } else { "Type a message or attach a file to send" });
    if ready && pointed(ui, &r) {
        act(actions, "composer.send", json!({}));
    }
}

fn attachment_tray(ui: &mut Ui, attachments: &[StagedAttachmentView], theme: &Theme, actions: &mut Actions) {
    let pics: Option<Pictures> = ui.ctx().data(|d| d.get_temp(egui::Id::unique(PICTURES)));
    Frame::new().inner_margin(Margin { left: 10, right: 10, top: 8, bottom: 2 }).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            for a in attachments {
                staged_attachment_card(ui, a, pics.as_ref(), theme, actions);
            }
        });
    });
}

fn staged_attachment_card(ui: &mut Ui, a: &StagedAttachmentView, pics: Option<&Pictures>, theme: &Theme, actions: &mut Actions) {
    let tex = a.preview_image.as_ref().and_then(|id| pics.and_then(|p| p.get(id.as_str()).copied()));
    let mode = if a.inline_image { "inline image" } else { "file attachment" };
    let tip = format!("{} ({}, {mode})", a.name, a.size);
    if let Some((tid, _)) = tex {
        let frame = Frame::new().fill(theme.chip).stroke(Stroke::new(1.0, theme.rule)).corner_radius(6).inner_margin(Margin::same(3));
        frame.show(ui, |ui| {
            let (rect, r) = ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::hover());
            ui.painter().image(tid, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            r.widget_info(|| WidgetInfo::labeled(Role::Image, true, format!("Attached image {}", a.name)));
            r.on_hover_text(&tip);
            let rm_rect = Rect::from_min_size(Pos2::new(rect.right() - 16.0, rect.top() + 2.0), Vec2::new(14.0, 14.0));
            let rm = ui.interact(rm_rect, ui.scope_id().with(("rm-att", a.id.as_str())), Sense::click());
            ui.painter().circle_filled(rm_rect.center(), 7.0, theme.surface.gamma_multiply(0.92));
            ui.painter().circle_stroke(rm_rect.center(), 7.0, Stroke::new(1.0, theme.rule));
            ui.painter().text(rm_rect.center(), egui::Align2::CENTER_CENTER, "x", FontId::new(10.0, FontFamily::Proportional), theme.text);
            rm.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Remove {}", a.name)));
            if pointed(ui, &rm) {
                act(actions, "composer.removeAttachment", json!({"id": a.id}));
            }
        });
    } else {
        Frame::new().fill(theme.chip).stroke(Stroke::new(1.0, theme.rule)).corner_radius(6).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new(&a.name).size(SMALL).color(theme.text)).on_hover_text(&tip);
                ui.label(RichText::new(&a.size).size(SMALL).color(theme.muted));
                let rm = ui.add(egui::Button::new(RichText::new("x").size(SMALL).color(theme.muted)).frame(false));
                rm.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Remove {}", a.name)));
                if pointed(ui, &rm) {
                    act(actions, "composer.removeAttachment", json!({"id": a.id}));
                }
            });
        });
    }
}

// ---- Live-preview text surface ----

struct InlineCodeSpan {
    chars: Range<usize>,
}

struct QuoteLineSpan {
    line_char: usize,
}

struct LiveDoc {
    job: LayoutJob,
    /// Rendered char index -> UTF-8 byte offset in `draft` (length = rendered_chars + 1).
    char_to_byte: Vec<usize>,
    cursor_char: usize,
    sel_chars: Option<Range<usize>>,
    inline_codes: Vec<InlineCodeSpan>,
    quote_lines: Vec<QuoteLineSpan>,
}

struct TextCtx<'a> {
    pane: &'a str,
    focused: bool,
    wrap_w: f32,
}

fn text_area(ui: &mut Ui, c: &ComposerView, pane: &str, focused: bool, theme: &Theme, actions: &mut Actions) {
    let wrap_w = ui.available_width().min(ui.clip_rect().width()).max(60.0);
    text_area_with(ui, c, TextCtx { pane, focused, wrap_w }, theme, None, actions);
}

fn text_area_with(
    ui: &mut Ui,
    c: &ComposerView,
    ctx: TextCtx<'_>,
    theme: &Theme,
    pre: Option<(LiveDoc, std::sync::Arc<egui::Galley>)>,
    actions: &mut Actions,
) {
    let TextCtx { pane, focused, wrap_w } = ctx;
    let bold = crate::fonts::has_bold(ui.ctx()).then(|| crate::fonts::bold_family(ui.ctx()));

    if c.draft.is_empty() {
        let hint = c.reason.clone().unwrap_or_else(|| c.target.clone());
        let (rect, r) = ui.allocate_exact_size(Vec2::new(wrap_w, 22.0), Sense::click());
        let galley = ui.fonts_mut(|f| {
            let mut job = LayoutJob::single_section(
                hint,
                TextFormat { font_id: FontId::new(BODY, FontFamily::Proportional), color: theme.muted, ..Default::default() },
            );
            job.wrap.max_width = wrap_w;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            f.layout_job(job)
        });
        let origin = Pos2::new(rect.left() + 2.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(origin, galley, theme.muted);
        if focused {
            ui.painter().vline(rect.left() + 1.0, (rect.top() + 2.0)..=(rect.bottom() - 2.0), Stroke::new(1.5, theme.accent));
        }
        wire_text_accessibility(&r, c, pane, focused, ui, actions);
        return;
    }

    let (doc, galley) = pre.unwrap_or_else(|| {
        let doc = build_live_doc(c, theme, bold.as_ref(), wrap_w);
        let galley = ui.fonts_mut(|f| f.layout_job(doc.job.clone()));
        (doc, galley)
    });
    let min_h = 22.0f32.max(galley.size().y + 2.0);
    let (rect, r) = ui.allocate_exact_size(Vec2::new(wrap_w, min_h), Sense::click_and_drag());
    let origin = Pos2::new(rect.left(), rect.top() + 1.0);
    let painter = ui.painter();

    // 1. Paint selection highlight behind text.
    if let Some(sel) = &doc.sel_chars {
        paint_selection(painter, origin, &galley, sel.clone(), theme.accent.gamma_multiply(0.24));
    }

    // 2. Paint vertical bars for blockquotes and rounded borders for inline code pills.
    for q in &doc.quote_lines {
        let pos = galley.pos_from_cursor(CCursor::new(q.line_char));
        let bar_x = origin.x + 4.0;
        let top = origin.y + pos.top() + 1.0;
        let bottom = origin.y + pos.bottom() - 1.0;
        painter.vline(bar_x, top..=bottom, Stroke::new(2.5, theme.control_border));
    }
    for code in &doc.inline_codes {
        paint_code_pill(painter, origin, &galley, code.chars.clone(), theme);
    }

    // 3. Paint formatted text.
    painter.galley(origin, galley.clone(), theme.text);

    // 4. Paint caret at the exact cursor position when focused.
    if focused {
        let caret = galley.pos_from_cursor(CCursor::new(doc.cursor_char));
        let x = origin.x + caret.left();
        painter.vline(x, (origin.y + caret.top())..=(origin.y + caret.bottom()), Stroke::new(1.5, theme.accent));
    }

    // 5. Mouse click / double-click / drag selection mapped back to exact draft byte offsets.
    let shift = ui.input(|i| i.modifiers.shift);
    let byte_for_pos = |pos: Pos2| -> usize {
        let rel = pos - origin;
        let cidx = galley.cursor_from_pos(rel).index.0;
        doc.char_to_byte.get(cidx).copied().unwrap_or(c.draft.len())
    };
    if r.double_clicked()
        && let Some(pos) = r.interact_pointer_pos()
    {
        act(actions, "focus.set", json!({"pane": pane}));
        act(actions, "composer.selectWord", json!({"offset": byte_for_pos(pos)}));
    } else if r.drag_started_by(egui::PointerButton::Primary)
        && let Some(pos) = ui.input(|i| i.pointer.press_origin().or_else(|| i.pointer.interact_pos()))
    {
        act(actions, "focus.set", json!({"pane": pane}));
        act(actions, "composer.moveCursor", json!({"offset": byte_for_pos(pos), "extend": shift}));
    } else if r.dragged_by(egui::PointerButton::Primary)
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        act(actions, "composer.moveCursor", json!({"offset": byte_for_pos(pos), "extend": true}));
    } else if pointed(ui, &r) {
        act(actions, "focus.set", json!({"pane": pane}));
        if let Some(pos) = r.interact_pointer_pos() {
            act(actions, "composer.moveCursor", json!({"offset": byte_for_pos(pos), "extend": shift}));
        }
    }

    // Accessibility + focus lock for keyboard events.
    r.widget_info(|| {
        let mut info = WidgetInfo::text_edit(c.can_send, &c.draft, &c.draft, &c.target);
        info.label = Some(c.target.clone());
        info
    });
    if focused {
        r.request_focus();
        keep_keys(ui, r.id);
    }
}

fn wire_text_accessibility(r: &egui::Response, c: &ComposerView, pane: &str, focused: bool, ui: &Ui, actions: &mut Actions) {
    r.widget_info(|| {
        let mut info = WidgetInfo::text_edit(c.can_send, &c.draft, &c.draft, &c.target);
        info.label = Some(c.target.clone());
        info
    });
    if focused {
        r.request_focus();
        keep_keys(ui, r.id);
    }
    if pointed(ui, r) {
        act(actions, "focus.set", json!({"pane": pane}));
    }
}

fn paint_selection(painter: &egui::Painter, origin: Pos2, galley: &egui::Galley, range: Range<usize>, color: Color32) {
    if range.start >= range.end {
        return;
    }
    let start_pos = galley.pos_from_cursor(CCursor::new(range.start));
    let end_pos = galley.pos_from_cursor(CCursor::new(range.end));
    if (start_pos.top() - end_pos.top()).abs() < 1.0 {
        let r = Rect::from_min_max(origin + start_pos.min.to_vec2(), origin + end_pos.max.to_vec2());
        painter.rect_filled(r, 2.0, color);
        return;
    }
    // Multi-row selection: walk character positions row by row.
    let mut row_top = start_pos.top();
    let mut row_min_x = start_pos.left();
    let mut row_max_x = start_pos.right();
    let mut row_bottom = start_pos.bottom();
    for ci in (range.start + 1)..=range.end {
        let p = galley.pos_from_cursor(CCursor::new(ci));
        if (p.top() - row_top).abs() > 1.0 {
            let r = Rect::from_min_max(origin + Vec2::new(row_min_x, row_top), origin + Vec2::new(row_max_x.max(row_min_x + 4.0), row_bottom));
            painter.rect_filled(r, 2.0, color);
            row_top = p.top();
            row_min_x = p.left();
            row_max_x = p.right();
            row_bottom = p.bottom();
        } else {
            row_max_x = row_max_x.max(p.right());
            row_bottom = row_bottom.max(p.bottom());
        }
    }
    let r = Rect::from_min_max(origin + Vec2::new(row_min_x, row_top), origin + Vec2::new(row_max_x, row_bottom));
    painter.rect_filled(r, 2.0, color);
}

fn paint_code_pill(painter: &egui::Painter, origin: Pos2, galley: &egui::Galley, range: Range<usize>, theme: &Theme) {
    if range.start >= range.end {
        return;
    }
    let start_pos = galley.pos_from_cursor(CCursor::new(range.start));
    let end_pos = galley.pos_from_cursor(CCursor::new(range.end));
    if (start_pos.top() - end_pos.top()).abs() < 1.0 {
        let r = Rect::from_min_max(origin + start_pos.min.to_vec2() - Vec2::new(2.0, 0.0), origin + end_pos.max.to_vec2() + Vec2::new(2.0, 0.0));
        painter.rect_stroke(r, 3.5, Stroke::new(1.0, theme.rule), egui::StrokeKind::Outside);
    }
}

struct LiveBuilder<'a> {
    theme: &'a Theme,
    bold: Option<&'a FontFamily>,
    mentions: &'a [String],
    cursor: usize,
    sel_min: usize,
    sel_max: usize,
    has_sel: bool,
    job: LayoutJob,
    char_to_byte: Vec<usize>,
    cursor_char: Option<usize>,
    sel_start_char: Option<usize>,
    sel_end_char: Option<usize>,
    inline_codes: Vec<InlineCodeSpan>,
    quote_lines: Vec<QuoteLineSpan>,
}

impl<'a> LiveBuilder<'a> {
    fn intersects(&self, range: Range<usize>) -> bool {
        if self.has_sel { self.sel_min <= range.end && self.sel_max >= range.start } else { self.cursor >= range.start && self.cursor <= range.end }
    }

    fn note_byte(&mut self, byte_pos: usize) {
        let ci = self.char_to_byte.len();
        if self.cursor_char.is_none() && byte_pos >= self.cursor {
            self.cursor_char = Some(ci);
        }
        if self.has_sel {
            if self.sel_start_char.is_none() && byte_pos >= self.sel_min {
                self.sel_start_char = Some(ci);
            }
            if self.sel_end_char.is_none() && byte_pos >= self.sel_max {
                self.sel_end_char = Some(ci);
            }
        }
    }

    /// Append a slice that corresponds 1:1 to `draft[byte_start..byte_start + slice.len()]`.
    fn push_mapped(&mut self, slice: &str, byte_start: usize, fmt: TextFormat) {
        for (rel, _) in slice.char_indices() {
            let b = byte_start + rel;
            self.note_byte(b);
            self.char_to_byte.push(b);
        }
        self.job.append(slice, 0.0, fmt);
    }

    /// Append synthetic visual text (such as quote indent or bullet `• `) whose clicks map to `map_byte`.
    fn push_virtual(&mut self, text: &str, map_byte: usize, fmt: TextFormat) {
        for _ in text.chars() {
            self.char_to_byte.push(map_byte);
        }
        self.job.append(text, 0.0, fmt);
    }

    fn base_fmt(&self, color: Color32, italics: bool, code: bool) -> TextFormat {
        TextFormat {
            font_id: FontId::new(if code { BODY - 1.0 } else { BODY }, if code { FontFamily::Monospace } else { FontFamily::Proportional }),
            color,
            italics,
            ..Default::default()
        }
    }

    fn run_fmt(&self, run: &markup::Run, quote: bool, size: f32, force_bold: bool) -> TextFormat {
        let base = if quote { self.theme.muted } else { self.theme.text };
        let is_bold = force_bold || run.bold;
        let mut f = TextFormat {
            font_id: FontId::new(if run.code { size - 1.0 } else { size }, if run.code { FontFamily::Monospace } else { FontFamily::Proportional }),
            color: if is_bold { self.theme.text } else { base },
            italics: quote || run.italic,
            ..Default::default()
        };
        if run.code {
            f.background = self.theme.chip;
            f.color = self.theme.accent;
        }
        if run.strike {
            f.strikethrough = Stroke::new(1.0, base);
        }
        if is_bold {
            match self.bold {
                Some(fam) if !run.code => f.font_id.family = fam.clone(),
                _ => f.underline = Stroke::new(0.5, self.theme.text),
            }
        }
        if run.mention {
            f.color = self.theme.mention;
            f.background = self.theme.mention_bg;
            if let Some(fam) = self.bold
                && !run.code
            {
                f.font_id.family = fam.clone();
            }
        }
        if run.link.as_deref().is_some_and(|u| u.starts_with("https://") || u.starts_with("http://")) {
            if !run.mention {
                f.color = self.theme.accent;
            }
            f.underline = Stroke::new(1.0, f.color);
        }
        f
    }

    fn emit_inline_line(&mut self, content: &str, base_byte: usize, quote: bool, size: f32, force_bold: bool) {
        let spans = markup::inline_spans(content, self.mentions);
        let mut idx = 0;
        while idx < spans.len() {
            let group = spans[idx].group.clone();
            let mut end_idx = idx + 1;
            while end_idx < spans.len() && spans[end_idx].group == group {
                end_idx += 1;
            }
            let group_spans = &spans[idx..end_idx];
            let has_markers = group_spans.len() > 1 || group_spans[0].inner != group;
            let abs_group = (base_byte + group.start)..(base_byte + group.end);
            let reveal = has_markers && self.intersects(abs_group);
            if reveal {
                // Cursor/selection is inside this formatted span: show delimiters muted so they can be edited.
                let mut pos = group.start;
                for sp in group_spans {
                    if sp.inner.start > pos {
                        self.push_mapped(&content[pos..sp.inner.start], base_byte + pos, self.base_fmt(self.theme.muted, false, false));
                    }
                    let start_c = self.char_to_byte.len();
                    self.push_mapped(&content[sp.inner.clone()], base_byte + sp.inner.start, self.run_fmt(&sp.run, quote, size, force_bold));
                    if sp.run.code {
                        self.inline_codes.push(InlineCodeSpan { chars: start_c..self.char_to_byte.len() });
                    }
                    pos = sp.inner.end;
                }
                if pos < group.end {
                    self.push_mapped(&content[pos..group.end], base_byte + pos, self.base_fmt(self.theme.muted, false, false));
                }
            } else {
                // Cursor is outside this span: hide markers cleanly (Live Preview).
                for sp in group_spans {
                    let start_c = self.char_to_byte.len();
                    self.push_mapped(&content[sp.inner.clone()], base_byte + sp.inner.start, self.run_fmt(&sp.run, quote, size, force_bold));
                    if sp.run.code {
                        self.inline_codes.push(InlineCodeSpan { chars: start_c..self.char_to_byte.len() });
                    }
                }
            }
            idx = end_idx;
        }
    }
}

fn build_live_doc(c: &ComposerView, theme: &Theme, bold: Option<&FontFamily>, wrap_w: f32) -> LiveDoc {
    let draft = c.draft.as_str();
    let cursor = c.cursor.min(draft.len());
    let (sel_min, sel_max, has_sel) = match c.anchor {
        Some(a) if a != cursor => (a.min(cursor), a.max(cursor), true),
        _ => (cursor, cursor, false),
    };
    let mut b = LiveBuilder {
        theme,
        bold,
        mentions: &c.mentions,
        cursor,
        sel_min,
        sel_max,
        has_sel,
        job: LayoutJob::default(),
        char_to_byte: Vec::with_capacity(draft.len() + 8),
        cursor_char: None,
        sel_start_char: None,
        sel_end_char: None,
        inline_codes: Vec::new(),
        quote_lines: Vec::new(),
    };
    b.job.wrap.max_width = wrap_w;

    let mut in_fence = false;
    let mut byte_pos = 0usize;
    let lines: Vec<&str> = draft.split('\n').collect();
    for (li, line) in lines.iter().enumerate() {
        let line_start = byte_pos;
        let line_end = line_start + line.len();
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            b.push_mapped(line, line_start, b.base_fmt(theme.muted, false, true));
        } else if in_fence {
            let mut f = b.base_fmt(theme.text, false, true);
            f.background = theme.chip;
            if line.is_empty() {
                b.note_byte(line_start);
                b.push_virtual(" ", line_start, f);
            } else {
                b.push_mapped(line, line_start, f);
            }
        } else if let Some(rest) = line.strip_prefix("> ").or_else(|| (line == &">").then_some("")) {
            let prefix_len = line.len() - rest.len();
            b.quote_lines.push(QuoteLineSpan { line_char: b.char_to_byte.len() });
            if b.intersects(line_start..(line_start + prefix_len)) {
                b.push_mapped(&line[..prefix_len], line_start, b.base_fmt(theme.muted, false, false));
            } else {
                b.push_virtual("   ", line_start + prefix_len, b.base_fmt(theme.muted, false, false));
            }
            b.emit_inline_line(rest, line_start + prefix_len, true, BODY, false);
        } else if let Some((lvl, rest)) = markup::parse_heading(line) {
            let prefix_len = line.len() - rest.len();
            let h_size = match lvl {
                1 => BODY + 3.0,
                2 => BODY + 2.0,
                _ => BODY + 1.0,
            };
            if b.intersects(line_start..(line_start + prefix_len)) {
                b.push_mapped(&line[..prefix_len], line_start, b.base_fmt(theme.muted, false, false));
            }
            b.emit_inline_line(rest, line_start + prefix_len, false, h_size, true);
        } else if markup::is_rule(line) {
            b.push_mapped(line, line_start, b.base_fmt(theme.muted, false, false));
        } else if let Some(rest) =
            line.trim_start().strip_prefix("- ").or_else(|| line.trim_start().strip_prefix("* ")).or_else(|| line.trim_start().strip_prefix("• "))
        {
            let prefix_len = line.len() - rest.len();
            if b.intersects(line_start..(line_start + prefix_len)) {
                b.push_mapped(&line[..prefix_len], line_start, b.base_fmt(theme.muted, false, false));
            } else {
                b.push_virtual("  • ", line_start + prefix_len, b.base_fmt(theme.muted, false, false));
            }
            b.emit_inline_line(rest, line_start + prefix_len, false, BODY, false);
        } else {
            b.emit_inline_line(line, line_start, false, BODY, false);
        }
        if li + 1 < lines.len() {
            b.note_byte(line_end);
            b.char_to_byte.push(line_end);
            b.job.append("\n", 0.0, b.base_fmt(theme.text, false, false));
            byte_pos = line_end + 1;
        } else {
            byte_pos = line_end;
        }
    }
    b.note_byte(draft.len());
    let end_c = b.char_to_byte.len();
    b.char_to_byte.push(draft.len());
    let cursor_char = b.cursor_char.unwrap_or(end_c);
    let sel_chars = if has_sel {
        let s = b.sel_start_char.unwrap_or(end_c);
        let e = b.sel_end_char.unwrap_or(end_c);
        (s < e).then_some(s..e)
    } else {
        None
    };
    LiveDoc { job: b.job, char_to_byte: b.char_to_byte, cursor_char, sel_chars, inline_codes: b.inline_codes, quote_lines: b.quote_lines }
}

/// The emoji suggested for the `:name` being typed: Tab or Enter takes the one marked, a click
/// any of them.
fn emoji_suggestions(ui: &mut Ui, list: &[hallway_engine::EmojiSuggestion], theme: &Theme, actions: &mut Actions) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Tab").size(SMALL).color(theme.muted));
        for (i, s) in list.iter().enumerate() {
            let b = egui::Button::new(RichText::new(format!("{} {}", s.emoji, s.code)).size(SMALL).color(theme.text)).selected(s.selected);
            let r = ui.add(b);
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, s.selected, format!("{} {}", s.emoji, s.code)));
            if pointed(ui, &r) {
                act(actions, "composer.complete", json!({"index": i}));
            }
        }
    });
}

/// People suggested for the `@name` being typed: Tab or Enter takes the one marked, a click any
/// of them.
fn mention_suggestions(ui: &mut Ui, list: &[hallway_engine::MentionSuggestion], theme: &Theme, actions: &mut Actions) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Tab").size(SMALL).color(theme.muted));
        for (i, s) in list.iter().enumerate() {
            let label = format!("@{}", s.name);
            let b = egui::Button::new(RichText::new(&label).size(SMALL).color(theme.text)).selected(s.selected);
            let mut r = ui.add(b);
            if let Some(detail) = &s.detail {
                r = r.on_hover_text(detail);
            }
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, s.selected, label.clone()));
            if pointed(ui, &r) {
                act(actions, "composer.complete", json!({"index": i}));
            }
        }
    });
}

/// Channels suggested for the `#name` being typed: Tab or Enter takes the one marked, a click any
/// of them. Picking the current channel notifies it; picking another inserts a link to open it.
fn channel_suggestions(ui: &mut Ui, list: &[hallway_engine::ChannelSuggestion], theme: &Theme, actions: &mut Actions) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Tab").size(SMALL).color(theme.muted));
        for (i, s) in list.iter().enumerate() {
            let label = if s.notify { format!("#{} (notify)", s.name) } else { format!("#{}", s.name) };
            let b = egui::Button::new(RichText::new(&label).size(SMALL).color(theme.text)).selected(s.selected);
            let mut r = ui.add(b);
            if let Some(detail) = &s.detail {
                r = r.on_hover_text(detail);
            }
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, s.selected, label.clone()));
            if pointed(ui, &r) {
                act(actions, "composer.complete", json!({"index": i}));
            }
        }
    });
}

/// Drop-zone overlay painted when files are dragged over the window.
pub(crate) fn draw_drop_overlay(ctx: &egui::Context, target: &str, theme: &Theme) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-overlay")));
    painter.rect_filled(rect, 0.0, theme.surface.gamma_multiply(0.82));
    let card = Rect::from_center_size(rect.center(), Vec2::new(340.0, 92.0));
    painter.rect_filled(card, 12.0, theme.surface);
    painter.rect_stroke(card, 12.0, Stroke::new(2.0, theme.accent), egui::StrokeKind::Inside);
    painter.text(
        Pos2::new(card.center().x, card.center().y - 10.0),
        egui::Align2::CENTER_CENTER,
        "Drop to attach",
        FontId::new(16.0, FontFamily::Proportional),
        theme.accent,
    );
    painter.text(
        Pos2::new(card.center().x, card.center().y + 14.0),
        egui::Align2::CENTER_CENTER,
        target,
        FontId::new(SMALL, FontFamily::Proportional),
        theme.muted,
    );
}
