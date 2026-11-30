use base64::Engine as _;
use hallway_engine::{Focus, TimelineRow};
use serde_json::json;

use crate::support::Harness;

#[test]
fn composer_editing_formatting_live_markdown_and_undo_work_headlessly() {
    let mut h = Harness::new("new-user");
    h.run("focus.set", json!({"pane": "composer"}));
    assert!(h.view().composer.unwrap().toolbar, "toolbar expands by default once composer has focus");

    // Live Markdown auto-replacements (`**bold**` -> `*bold*`, `[label](url)` -> `<url|label>`).
    for c in "say **hi**".chars() {
        h.run("composer.insert", json!({"text": c.to_string()}));
    }
    assert_eq!(h.view().composer.unwrap().draft, "say *hi*");
    // Backspace immediately after live replacement restores what was typed.
    h.run("composer.backspace", json!({}));
    assert_eq!(h.view().composer.unwrap().draft, "say **hi**");
    // Undo restores the converted version; redo steps forward again.
    h.run("composer.undo", json!({}));
    assert_eq!(h.view().composer.unwrap().draft, "say *hi*");
    h.run("composer.redo", json!({}));
    assert_eq!(h.view().composer.unwrap().draft, "say **hi**");

    // Select word + smart paste of URL turns selection into a link.
    h.run("composer.setText", json!({"text": "read the guide"}));
    h.run("composer.moveCursor", json!({"offset": 9, "extend": false}));
    h.run("composer.moveCursor", json!({"offset": 14, "extend": true}));
    h.run("composer.paste", json!({"text": "https://example.com/guide"}));
    assert_eq!(h.view().composer.unwrap().draft, "read the <https://example.com/guide|guide>");

    // Formatting toggles & active_formats detection.
    h.run("composer.setText", json!({"text": "hello world"}));
    h.run("composer.selectAll", json!({}));
    h.run("composer.format", json!({"kind": "bold"}));
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, "*hello world*");
    assert!(c.active_formats.bold);
    h.run("composer.format", json!({"kind": "italic"}));
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, "*_hello world_*");
    assert!(c.active_formats.bold && c.active_formats.italic);

    // Emoji picker inserts directly at cursor inside composer.
    h.run("composer.moveCursor", json!({"offset": c.draft.len(), "extend": false}));
    h.run("composer.openEmoji", json!({}));
    assert_eq!(h.view().focus, Focus::Picker);
    h.run("picker.accept", json!({"emoji": "🎉"}));
    assert_eq!(h.view().focus, Focus::Composer);
    assert!(h.view().composer.unwrap().draft.ends_with("🎉 "));

    // Toolbar toggle collapses and expands cleanly.
    h.run("composer.toggleToolbar", json!({}));
    assert!(!h.view().composer.unwrap().toolbar);
    h.run("composer.toggleToolbar", json!({}));
    assert!(h.view().composer.unwrap().toolbar);
}

#[test]
fn staged_image_and_file_attachments_send_with_caption_and_clear_tray() {
    let mut h = Harness::new("new-user");
    h.run("focus.set", json!({"pane": "composer"}));

    // Stage an inline-eligible 1x1 PNG and a non-image document.
    let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let att_img = h.run("composer.attach", json!({"name": "diagram.png", "data": png_b64}));
    assert_eq!(att_img["inlineImage"], true);
    let att_doc = h.run("composer.attach", json!({"name": "notes.txt", "data": base64::engine::general_purpose::STANDARD.encode(b"hello")}));
    assert_eq!(att_doc["inlineImage"], false);

    let c = h.view().composer.unwrap();
    assert_eq!(c.attachments.len(), 2);
    assert!(c.attachments[0].preview_image.is_some(), "staged PNG decodes immediately for thumbnail preview");
    assert!(c.attachments[1].preview_image.is_none());

    h.run("composer.setText", json!({"text": "*See attached*"}));
    h.run("composer.send", json!({}));
    assert!(h.view().composer.unwrap().attachments.is_empty(), "tray clears after send");
    assert!(h.view().composer.unwrap().draft.is_empty());

    let msgs: Vec<_> = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .filter_map(|r| match r {
            TimelineRow::Message(m) => Some(m),
            _ => None,
        })
        .collect();
    assert!(msgs.iter().any(|m| m.body == "*See attached*" && m.images.len() == 1), "inline image sent with formatted caption");
    assert!(msgs.iter().any(|m| m.attachments.len() == 1), "non-image file sent as file attachment");
}
