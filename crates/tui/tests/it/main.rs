//! The terminal UI through the same paths a person uses: keys in, screen text out.

use hallway_automation::Host;
use hallway_engine::Focus;
use hallway_tui::{Input, input, parse_key, render_text};
use serde_json::json;

fn press(host: &mut Host, key: &str) {
    let Input::Commands(cmds) = input(host, parse_key(key).unwrap()) else { return };
    for (id, params) in cmds {
        let _ = host.execute(&id, &params);
    }
}

fn typed(host: &mut Host, text: &str) {
    for c in text.chars() {
        press(host, &c.to_string());
    }
}

/// Screens for review: the main states of every persona. Snapshots are review artifacts for the
/// design gate (docs/design/rubric.md); a change shows as a diff to look at.
#[test]
fn screens() {
    for persona in ["busy-org", "new-user", "rtl-long-names"] {
        let host = Host::fixture(persona).unwrap();
        insta::assert_snapshot!(format!("{persona}-home"), render_text(&host.session.view(), 120, 32));
    }
    let mut host = Host::fixture("busy-org").unwrap();
    press(&mut host, "Ctrl+K");
    typed(&mut host, "des");
    insta::assert_snapshot!("busy-org-switcher", render_text(&host.session.view(), 120, 32));
    let mut host = Host::fixture("busy-org").unwrap();
    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let reply = scenario.messages.iter().filter(|m| m.reply_to.is_some()).nth(10).unwrap();
    host.execute("nav.select", &json!({"conversation": reply.conversation})).unwrap();
    host.execute("thread.open", &json!({"message": reply.reply_to})).unwrap();
    insta::assert_snapshot!("busy-org-thread", render_text(&host.session.view(), 120, 32));
    insta::assert_snapshot!("busy-org-narrow", render_text(&host.session.view(), 60, 24));
    let mut host = Host::fixture("busy-org").unwrap();
    host.execute("reader.open", &json!({"kind": "unreads"})).unwrap();
    insta::assert_snapshot!("busy-org-unreads", render_text(&host.session.view(), 120, 32));
}

#[test]
fn ctrl_k_type_enter_opens_the_match() {
    let mut host = Host::fixture("busy-org").unwrap();
    press(&mut host, "Ctrl+K");
    assert_eq!(host.session.focus(), Focus::QuickSwitcher);
    typed(&mut host, "incid");
    let first = host.session.view().quick_switcher.unwrap().results[0].conversation.clone();
    press(&mut host, "Enter");
    let v = host.session.view();
    assert_eq!(v.timeline.unwrap().conversation, first);
    assert!(render_text(&host.session.view(), 100, 30).contains("#incidents"));
}

#[test]
fn typing_and_enter_send_from_the_composer() {
    let mut host = Host::fixture("new-user").unwrap();
    typed(&mut host, "hello there");
    assert!(render_text(&host.session.view(), 100, 30).contains("hello there▏"));
    press(&mut host, "Enter");
    let screen = render_text(&host.session.view(), 100, 30);
    assert!(screen.contains("hello there"));
    assert!(!screen.contains("hello there▏"), "the draft cleared");
}

#[test]
fn every_screen_fits_small_terminals_without_losing_the_composer() {
    for persona in ["busy-org", "rtl-long-names"] {
        let host = Host::fixture(persona).unwrap();
        for (w, h) in [(40, 12), (60, 20), (200, 60)] {
            let text = render_text(&host.session.view(), w, h);
            assert_eq!(text.lines().count(), usize::from(h));
            assert!(text.contains("Message"), "{persona} {w}x{h}: composer placeholder visible\n{text}");
        }
    }
}

#[test]
fn pictures_take_their_rows_and_say_where_they_are_for_the_terminal_to_overlay() {
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let mut host = Host::fixture("busy-org").unwrap();
    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let with_picture = scenario.messages.iter().find(|m| !m.images.is_empty()).unwrap();
    host.execute("nav.select", &json!({"conversation": with_picture.conversation})).unwrap();
    host.settle();
    let view = host.session.view();
    let get = |id: &str| host.session.image(id);
    let pics = Pictures {
        mode: ImageMode::Kitty,
        get: &get,
        cell: (8, 16),
        placements: std::cell::RefCell::new(Vec::new()),
        mouse: hallway_tui::mouse::Hits::default(),
    };
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    terminal.draw(|f| draw_with(f, &view, &Tokens::default(), &pics)).unwrap();
    let placements = pics.placements.borrow().clone();
    assert!(!placements.is_empty(), "the picture is placed");
    let buf = terminal.backend().buffer();
    for p in &placements {
        assert!(p.x + p.cols <= 120 && p.y + p.rows <= 40 && p.rows > 0);
        assert!(p.skip + p.rows <= p.total);
        let corner = buf.cell((p.x, p.y)).map(|c| c.symbol().to_string()).unwrap_or_default();
        if p.id.contains("/photos/") || p.id.starts_with("fixture-avatar/") || p.id == hallway_tui::graphics::NO_PHOTO {
            // A face: its initials under the photo (somewhere along its first row), for terminals
            // that drop it.
            let under: String = (p.x..p.x + p.cols).filter_map(|x| buf.cell((x, p.y)).map(|c| c.symbol().to_string())).collect();
            assert!(under.chars().any(char::is_alphanumeric), "initials under a photo, not {under:?}");
        } else {
            assert_eq!(corner, "▀", "half blocks under the overlay, for terminals that drop it");
        }
    }
    assert!(placements.iter().any(|p| p.id.starts_with("fixture-avatar/")), "photos go over the avatars too");
    let text = render_text(&view, 120, 40);
    assert!(text.contains("[Image"), "agents and snapshots still get the description");
}

/// Draw `host`'s view at `scroll` and give back what the mouse can reach, with the scroll as drawn.
fn drawn(host: &Host, scroll: &mut hallway_tui::mouse::Scroll) -> hallway_tui::mouse::Hits {
    drawn_at(host, scroll, 32)
}

fn drawn_at(host: &Host, scroll: &mut hallway_tui::mouse::Scroll, rows: u16) -> hallway_tui::mouse::Hits {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let view = host.session.view();
    let mut pics = hallway_tui::Pictures::text();
    pics.mouse = hallway_tui::mouse::Hits::new(scroll.clone());
    let mut terminal = Terminal::new(TestBackend::new(120, rows)).unwrap();
    terminal.draw(|f| hallway_tui::draw_with(f, &view, &hallway_tui::Tokens::default(), &pics)).unwrap();
    scroll.drawn(&view, &pics.mouse.room.borrow());
    pics.mouse
}

/// Where a click runs `command` with params matching `pick`.
fn spot(hits: &hallway_tui::mouse::Hits, command: &str, pick: impl Fn(&serde_json::Value) -> bool) -> Option<(u16, u16)> {
    use hallway_tui::mouse::Target;
    hits.hits.borrow().iter().find_map(|h| match &h.target {
        Target::Run { command: c, params } if c == command && pick(params) => Some((h.area.x, h.area.y)),
        _ => None,
    })
}

#[test]
fn the_wheel_scrolls_the_sidebar_without_opening_anything_and_a_click_opens_a_conversation() {
    use hallway_tui::mouse::{Gesture, Scroll, mouse};
    let mut host = Host::fixture("busy-org").unwrap();
    let mut scroll = Scroll::default();
    let hits = drawn(&host, &mut scroll);
    let open = host.session.view().timeline.map(|t| t.conversation);
    let (x, y) = spot(&hits, "nav.select", |_| true).expect("sidebar rows take clicks");
    for _ in 0..5 {
        let hits = drawn(&host, &mut scroll);
        mouse(&mut host, &hits, &mut scroll, Gesture::WheelDown, x, y).unwrap();
    }
    assert!(scroll.sidebar.is_some_and(|top| top > 0), "the sidebar scrolled: {scroll:?}");
    let hits = drawn(&host, &mut scroll);
    assert_eq!(host.session.view().timeline.map(|t| t.conversation), open, "scrolling opens nothing (opening marks read)");
    assert!(scroll.sidebar.is_some_and(|top| top > 0), "and stays where the wheel left it");

    let target = hits.hits.borrow().iter().rev().find_map(|h| match &h.target {
        hallway_tui::mouse::Target::Run { command, params } if command == "nav.select" => Some((h.area.x, h.area.y, params["conversation"].clone())),
        _ => None,
    });
    let (x, y, conversation) = target.expect("a row to click");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x + 4, y).unwrap();
    assert_eq!(host.session.view().timeline.map(|t| t.conversation.to_string()), conversation.as_str().map(str::to_string), "a click opens it");
}

#[test]
fn the_wheel_scrolls_messages_without_moving_the_selection_and_a_click_opens_a_thread() {
    use hallway_tui::mouse::{Gesture, Scroll, Target, mouse};
    let mut host = Host::fixture("busy-org").unwrap();
    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let root = scenario.messages.iter().find(|m| m.reply_to.is_some()).unwrap().reply_to.clone().unwrap();
    let conversation = scenario.messages.iter().find(|m| m.id == root).unwrap().conversation.clone();
    host.execute("nav.select", &json!({"conversation": conversation})).unwrap();
    let mut scroll = Scroll::default();
    let hits = drawn_at(&host, &mut scroll, 16);
    let area = hits.hits.borrow().iter().find(|h| h.target == Target::Scrolls(hallway_tui::mouse::Pane::Timeline)).map(|h| h.area).unwrap();
    let before = host.session.view();
    mouse(&mut host, &hits, &mut scroll, Gesture::WheelUp, area.x + 5, area.y + 2).unwrap();
    let hits = drawn_at(&host, &mut scroll, 16);
    assert!(scroll.timeline > 0, "the messages scrolled up");
    let selected = |v: &hallway_engine::View| {
        v.timeline.as_ref().and_then(|t| {
            t.rows.iter().find_map(|r| match r {
                hallway_engine::TimelineRow::Message(m) if m.selected => Some(m.id.clone()),
                _ => None,
            })
        })
    };
    assert_eq!(selected(&host.session.view()), selected(&before), "the selection stays");

    // Back down to the newest, where the thread's reply line is.
    let mut hits = hits;
    for _ in 0..20 {
        mouse(&mut host, &hits, &mut scroll, Gesture::WheelDown, area.x + 5, area.y + 2).unwrap();
        hits = drawn_at(&host, &mut scroll, 16);
    }
    let (x, y) = spot(&hits, "thread.open", |_| true).expect("a thread's reply line takes clicks");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x + 2, y).unwrap();
    assert!(host.session.view().thread.is_some(), "a click on it opens the thread");
}

#[test]
fn a_list_over_the_screen_takes_clicks_and_what_is_under_it_does_not() {
    use hallway_tui::mouse::{Gesture, Scroll, mouse};
    let mut host = Host::fixture("busy-org").unwrap();
    let mut scroll = Scroll::default();
    host.execute("browse.open", &json!({"kind": "channels"})).unwrap();
    let hits = drawn(&host, &mut scroll);
    // A spot on a message, under the list but on none of its rows.
    let spot_under = {
        use hallway_tui::mouse::Target;
        let all = hits.hits.borrow();
        let list = all.iter().find(|h| h.target == Target::Nothing).map(|h| h.area).unwrap();
        let on = |x: u16, y: u16, r: &ratatui::layout::Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        let rows: Vec<_> =
            all.iter().filter(|h| matches!(&h.target, Target::Run { command, .. } if command.starts_with("browse."))).map(|h| h.area).collect();
        let messages: Vec<_> =
            all.iter().filter(|h| matches!(&h.target, Target::Run { command, .. } if command == "timeline.select")).map(|h| h.area).collect();
        (list.x..list.x + list.width)
            .flat_map(|x| (list.y..list.y + list.height).map(move |y| (x, y)))
            .find(|&(x, y)| messages.iter().any(|m| on(x, y, m)) && !rows.iter().any(|r| on(x, y, r)))
            .expect("a message under the list")
    };
    let open = host.session.view().timeline.map(|t| t.conversation);
    let before = serde_json::to_string(&host.session.view().timeline).unwrap();
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, spot_under.0, spot_under.1).unwrap();
    assert!(host.session.view().browser.is_some(), "the list stays open");
    assert_eq!(serde_json::to_string(&host.session.view().timeline).unwrap(), before, "covered: nothing under it happens");
    let (x, y) = spot(&hits, "browse.accept", |p| p["index"] == 1).expect("rows take clicks");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x + 6, y).unwrap();
    assert!(host.session.view().browser.is_none(), "a click opens the row, as on the desktop");
    assert_ne!(host.session.view().timeline.map(|t| t.conversation), open);
}

#[test]
fn a_selected_message_shows_its_buttons_and_a_click_picks_a_reaction() {
    use hallway_tui::mouse::{Gesture, Scroll, mouse};
    let mut host = Host::fixture("new-user").unwrap();
    host.execute("timeline.move", &json!({"delta": -1})).unwrap();
    let mut scroll = Scroll::default();
    let hits = drawn(&host, &mut scroll);
    let (x, y) = spot(&hits, "react.pick", |_| true).expect("the selected message's Add reaction button takes clicks");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x, y).unwrap();
    assert!(host.session.view().picker.is_some(), "the picker opens");
    let hits = drawn(&host, &mut scroll);
    let (x, y) = spot(&hits, "picker.accept", |p| p["index"] == 0).expect("emoji take clicks");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x, y).unwrap();
    host.settle();
    let view = host.session.view();
    assert!(view.picker.is_none(), "and it closes");
    let reacted = view
        .timeline
        .unwrap()
        .rows
        .iter()
        .any(|r| matches!(r, hallway_engine::TimelineRow::Message(m) if m.selected && m.reactions.iter().any(|x| x.mine)));
    assert!(reacted, "with my reaction on the message");
}

#[test]
fn a_dialog_hides_only_the_pictures_it_covers() {
    let mut host = Host::fixture("busy-org").unwrap();
    host.settle();
    let (before, _) = placed(&host);
    host.execute("nav.quickSwitch", &json!({})).unwrap();
    let (during, covers) = placed(&host);
    let dialog = *covers.first().expect("the switcher covers part of the screen");
    let inside = |p: &hallway_tui::Placement| {
        p.x < dialog.x + dialog.width && dialog.x < p.x + p.cols && p.y < dialog.y + dialog.height && dialog.y < p.y + p.rows
    };
    assert!(during.iter().all(|p| !inside(p)), "nothing is drawn over the dialog");
    let beside: Vec<_> = before.iter().filter(|p| !inside(p)).collect();
    assert!(!beside.is_empty(), "some pictures are beside the dialog");
    assert!(beside.iter().all(|p| during.contains(p)), "and they stay while it is open");
}

/// Where the screen's pictures go, drawn with kitty pictures, and what covers the screen.
fn placed(host: &Host) -> (Vec<hallway_tui::Placement>, Vec<ratatui::layout::Rect>) {
    use hallway_tui::mouse::Target;
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let get = |id: &str| host.session.image(id);
    let pics = Pictures {
        mode: ImageMode::Kitty,
        get: &get,
        cell: (8, 16),
        placements: std::cell::RefCell::new(Vec::new()),
        mouse: hallway_tui::mouse::Hits::default(),
    };
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    terminal.draw(|f| draw_with(f, &host.session.view(), &Tokens::default(), &pics)).unwrap();
    let covers = pics.mouse.hits.borrow().iter().filter(|h| h.target == Target::Nothing).map(|h| h.area).collect();
    (pics.placements.into_inner(), covers)
}

#[test]
fn a_click_on_a_link_in_a_message_opens_its_whole_address() {
    use hallway_tui::mouse::{Gesture, Scroll, mouse};
    let mut host = Host::fixture("rtl-long-names").unwrap();
    let scenario = hallway_fixtures::Scenario::load("rtl-long-names").unwrap();
    let with = scenario.messages.iter().rev().find(|m| m.body.contains("https://") && m.reply_to.is_none()).unwrap().clone();
    let url = hallway_engine::markup::links(&with.body).remove(0);
    host.execute("nav.select", &json!({"conversation": with.conversation})).unwrap();
    host.settle();
    let mut scroll = Scroll::default();
    let mut hits = drawn(&host, &mut scroll);
    let area = hits
        .hits
        .borrow()
        .iter()
        .find(|h| h.target == hallway_tui::mouse::Target::Scrolls(hallway_tui::mouse::Pane::Timeline))
        .map(|h| h.area)
        .unwrap();
    let mut at = spot(&hits, "link.open", |p| p["url"] == url.as_str());
    for _ in 0..30 {
        if at.is_some() {
            break;
        }
        mouse(&mut host, &hits, &mut scroll, Gesture::WheelUp, area.x + 5, area.y + 2).unwrap();
        hits = drawn(&host, &mut scroll);
        at = spot(&hits, "link.open", |p| p["url"] == url.as_str());
    }
    let (x, y) = at.expect("the link takes clicks");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x, y).unwrap();
    assert_eq!(host.session.take_opened(), vec![url], "the whole address, though it shows shortened");
}

#[test]
fn a_click_on_a_picture_shows_it_big_and_a_click_on_that_closes_it() {
    use hallway_tui::mouse::{Gesture, Scroll, mouse};
    let mut host = Host::fixture("busy-org").unwrap();
    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let with = scenario.messages.iter().find(|m| !m.images.is_empty()).unwrap().clone();
    host.execute("nav.select", &json!({"conversation": with.conversation})).unwrap();
    host.settle();
    let mut scroll = Scroll::default();
    let mut hits = drawn(&host, &mut scroll);
    let mut at = spot(&hits, "image.open", |_| true);
    let area = hits
        .hits
        .borrow()
        .iter()
        .find(|h| h.target == hallway_tui::mouse::Target::Scrolls(hallway_tui::mouse::Pane::Timeline))
        .map(|h| h.area)
        .unwrap();
    for _ in 0..20 {
        if at.is_some() {
            break;
        }
        mouse(&mut host, &hits, &mut scroll, Gesture::WheelUp, area.x + 5, area.y + 2).unwrap();
        hits = drawn(&host, &mut scroll);
        at = spot(&hits, "image.open", |_| true);
    }
    let (x, y) = at.expect("a picture takes clicks");
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, x + 3, y).unwrap();
    assert!(host.session.view().viewer.is_some(), "shown big");
    assert!(host.session.take_opened().is_empty(), "nothing opens outside");
    let hits = drawn(&host, &mut scroll);
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, 60, 10).unwrap();
    assert!(host.session.view().viewer.is_none(), "a click closes it");
}

#[test]
fn under_a_photo_in_the_sidebar_only_the_initial_stays_not_the_availability_mark() {
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let host = Host::fixture("busy-org").unwrap();
    let get = |id: &str| host.session.image(id);
    let pics = Pictures {
        mode: ImageMode::Kitty,
        get: &get,
        cell: (8, 16),
        placements: std::cell::RefCell::new(Vec::new()),
        mouse: hallway_tui::mouse::Hits::default(),
    };
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    terminal.draw(|f| draw_with(f, &host.session.view(), &Tokens::default(), &pics)).unwrap();
    let buf = terminal.backend().buffer();
    let marks = ['●', '◐', '○', '⊘'];
    let photos: Vec<_> = pics.placements.borrow().iter().filter(|p| p.x < 30 && p.rows == 1).cloned().collect();
    assert!(!photos.is_empty(), "people in the sidebar get photos");
    for p in photos {
        let under: String = (p.x..p.x + p.cols).filter_map(|x| buf.cell((x, p.y)).map(|c| c.symbol().to_string())).collect();
        assert!(!under.chars().any(|c| marks.contains(&c)), "no availability mark to show past the photo's edge: {under:?}");
    }
    // Without pictures, the mark is how availability shows.
    let text = render_text(&host.session.view(), 120, 40);
    assert!(text.chars().any(|c| marks.contains(&c)), "availability marks in text");
}

#[test]
fn a_document_preview_draws_above_its_file_in_kitty_mode_and_omits_in_text_mode() {
    use hallway_tui::mouse::{Gesture, Scroll, mouse};
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let mut host = Host::fixture("busy-org").unwrap();
    let scenario = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let with_pdf = scenario.messages.iter().find(|m| m.images.iter().any(|i| i.preview)).unwrap().clone();
    host.execute("nav.select", &json!({"conversation": with_pdf.conversation})).unwrap();
    host.settle();
    let view = host.session.view();

    // Text mode omits the document preview line and keeps the file line.
    let text = render_text(&view, 120, 40);
    assert!(text.contains("release-plan.pdf"), "file line shows in text mode");
    assert!(!text.contains("[Preview of release-plan.pdf]"), "no redundant preview placeholder in text mode");

    // Kitty mode places the preview right above its file line, and clicks only hit the preview's columns.
    let mut scroll = Scroll::default();
    let (preview, hits) = {
        let get = |id: &str| host.session.image(id);
        let pics = Pictures {
            mode: ImageMode::Kitty,
            get: &get,
            cell: (8, 16),
            placements: std::cell::RefCell::new(Vec::new()),
            mouse: hallway_tui::mouse::Hits::new(scroll.clone()),
        };
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        terminal.draw(|f| draw_with(f, &view, &Tokens::default(), &pics)).unwrap();
        let preview =
            pics.placements.borrow().iter().find(|p| p.id.contains("release-plan.pdf")).cloned().expect("document preview placed in kitty mode");
        (preview, pics.mouse)
    };
    let file_row = spot(&hits, "link.open", |p| p["url"].as_str().is_some_and(|u| u.ends_with("release-plan.pdf"))).expect("file line opens the PDF");
    assert_eq!(preview.y + preview.rows, file_row.1, "preview sits directly above its file line");

    // Clicking empty space to the right of the narrow preview does not pop open the viewer.
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, preview.x + preview.cols + 5, preview.y).unwrap();
    assert!(host.session.view().viewer.is_none(), "whitespace right of a preview does not open the viewer");

    // Clicking the preview itself shows it big.
    mouse(&mut host, &hits, &mut scroll, Gesture::Click, preview.x + 1, preview.y).unwrap();
    assert!(host.session.view().viewer.is_some(), "clicking the preview opens it big");
}

#[test]
fn loading_pictures_reserve_their_rows_in_graphical_modes_without_shifting_when_pixels_arrive() {
    use hallway_engine::{ImageState, TimelineRow, View};
    use hallway_model::{ImageId, ImageRef, Message, MessageId};
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let mut scenario = hallway_fixtures::Scenario::load("new-user").unwrap();
    let conv = scenario.conversations[0].id.clone();
    let me = scenario.me.clone();
    let sent = scenario.messages.last().map_or(scenario.now, |m| m.sent);
    scenario.messages.push(Message {
        id: MessageId::new("m-before"),
        conversation: conv.clone(),
        author: me.clone(),
        sent,
        body: "Anchor line above image".into(),
        reply_to: None,
        quotes: None,
        mentions: Vec::new(),
        channel_mentions: Vec::new(),
        reactions: Vec::new(),
        images: Vec::new(),
        attachments: Vec::new(),
        edited: false,
        deleted: false,
        web_url: None,
        call_event: None,
    });
    scenario.messages.push(Message {
        id: MessageId::new("m-pic"),
        conversation: conv,
        author: me,
        sent,
        body: "Image below".into(),
        reply_to: None,
        quotes: None,
        mentions: Vec::new(),
        channel_mentions: Vec::new(),
        reactions: Vec::new(),
        images: vec![ImageRef {
            id: ImageId::new("hold-tui-img"),
            alt: Some("chart".into()),
            width: Some(320),
            height: Some(180),
            link: None,
            preview: false,
        }],
        attachments: Vec::new(),
        edited: false,
        deleted: false,
        web_url: None,
        call_event: None,
    });
    let host = Host::from_scenario(scenario);
    let ready_view = host.session.view();
    let mut loading_view = ready_view.clone();
    if let Some(tl) = loading_view.timeline.as_mut() {
        for row in &mut tl.rows {
            if let TimelineRow::Message(m) = row {
                for img in &mut m.images {
                    if img.id.as_str() == "hold-tui-img" {
                        img.state = ImageState::Loading;
                    }
                }
            }
        }
    }

    let anchor_row = |view: &View, mode: ImageMode, with_pixels: bool| -> (usize, Option<u16>) {
        let get = |id: &str| if with_pixels { host.session.image(id) } else { None };
        let pics =
            Pictures { mode, get: &get, cell: (8, 16), placements: std::cell::RefCell::new(Vec::new()), mouse: hallway_tui::mouse::Hits::default() };
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        terminal.draw(|f| draw_with(f, view, &Tokens::default(), &pics)).unwrap();
        let buf = terminal.backend().buffer();
        let row = (0..40).find(|&y| {
            let line: String = (0..120).filter_map(|x| buf.cell((x, y)).map(|c| c.symbol())).collect();
            line.contains("Anchor line above image")
        });
        let total = pics.mouse.room.borrow().timeline.1;
        (total, row)
    };

    let (loading_most, loading_y) = anchor_row(&loading_view, ImageMode::Kitty, false);
    let (ready_most, ready_y) = anchor_row(&ready_view, ImageMode::Kitty, true);
    assert!(loading_y.is_some(), "anchor message is visible");
    assert_eq!(loading_y, ready_y, "message above the image stays on the exact same terminal row");
    assert_eq!(loading_most, ready_most, "total timeline height does not shift when pixels arrive");
}

#[test]
fn typing_at_suggests_people_and_backspace_keeps_shortened_mention() {
    let mut host = Host::fixture("busy-org").unwrap();
    host.execute("focus.set", &json!({"pane": "composer"})).unwrap();
    typed(&mut host, "hi @");
    let first = host.session.view().composer.unwrap().mention_suggestions.first().expect("a person suggested").clone();
    let screen = render_text(&host.session.view(), 120, 32);
    assert!(screen.contains(&format!("@{}", first.name)), "mention suggestion appears in the TUI:\n{screen}");

    press(&mut host, "Tab");
    let after_tab = host.session.view().composer.unwrap();
    assert_eq!(after_tab.draft, format!("hi @{} ", first.name));

    press(&mut host, "Backspace");
    let after_bs = host.session.view().composer.unwrap();
    let first_word = first.name.split_whitespace().next().unwrap().to_string();
    assert_eq!(after_bs.draft, format!("hi @{first_word} "));
    assert_eq!(after_bs.mentions, vec![first_word]);
}

#[test]
fn scrolled_up_timeline_stays_anchored_when_new_messages_arrive() {
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let mut host = Host::fixture("busy-org").unwrap();
    let mut scroll = hallway_tui::mouse::Scroll::default();
    let draw_once = |host: &Host, scroll: &mut hallway_tui::mouse::Scroll| -> String {
        let view = host.session.view();
        let get = |_: &str| None;
        let pics = Pictures {
            mode: ImageMode::Text,
            get: &get,
            cell: (8, 16),
            placements: std::cell::RefCell::new(Vec::new()),
            mouse: hallway_tui::mouse::Hits::new(scroll.clone()),
        };
        let mut terminal = Terminal::new(TestBackend::new(100, 18)).unwrap();
        terminal.draw(|f| draw_with(f, &view, &Tokens::default(), &pics)).unwrap();
        let room = *pics.mouse.room.borrow();
        scroll.drawn(&view, &room);
        let buf = terminal.backend().buffer();
        (0..18).map(|y| (0..100).filter_map(|x| buf.cell((x, y)).map(|c| c.symbol())).collect::<String>()).collect::<Vec<_>>().join("\n")
    };

    // Draw once, then scroll up 4 lines.
    let _ = draw_once(&host, &mut scroll);
    scroll.timeline = 4;
    scroll.follow.timeline = false;
    let _ = draw_once(&host, &mut scroll);
    let offset_before = scroll.timeline;
    assert!(offset_before > 0, "scrolled up");

    // A new message lands at the bottom: viewport stays anchored and announces it below.
    host.execute("chat.send", &json!({"text": "Brand new message arriving at bottom"})).unwrap();
    let _ = draw_once(&host, &mut scroll);
    assert!(scroll.timeline > offset_before, "scroll offset grew to keep prior lines anchored");
    assert!(scroll.unseen_below >= 1, "unseen_below tracks new arrival");
    let screen = draw_once(&host, &mut scroll);
    assert!(screen.contains("new message below"), "shows jump bar:\n{screen}");
}

#[test]
fn tui_status_modal_renders_presets_and_updates_top_bar() {
    let mut host = Host::fixture("busy-org").unwrap();
    host.execute("status.open", &json!({})).unwrap();
    let screen = render_text(&host.session.view(), 120, 32);
    assert!(screen.contains("Set a status"), "renders status modal:\n{screen}");
    assert!(screen.contains("Deep focus"), "lists built-in presets:\n{screen}");

    host.execute("status.usePreset", &json!({"id": "builtin-focus"})).unwrap();
    host.execute("status.apply", &json!({})).unwrap();
    let after = render_text(&host.session.view(), 120, 32);
    assert!(after.contains("Deep focus"), "top bar shows active status:\n{after}");
}

#[test]
fn tui_hover_actions_jump_to_and_osc8_hyperlinks() {
    use hallway_tui::{ImageMode, Pictures, Tokens, draw_with};
    use ratatui::{Terminal, backend::TestBackend};
    let mut host = Host::fixture("new-user").unwrap();
    host.execute("chat.send", &json!({"text": "See <https://example.com/guide|the guide>"})).unwrap();
    let mut scroll = hallway_tui::mouse::Scroll::default();
    let render = |host: &Host, scroll: &hallway_tui::mouse::Scroll| {
        let view = host.session.view();
        let get = |_: &str| None;
        let pics = Pictures {
            mode: ImageMode::Text,
            get: &get,
            cell: (8, 16),
            placements: std::cell::RefCell::new(Vec::new()),
            mouse: hallway_tui::mouse::Hits::new(scroll.clone()),
        };
        let mut terminal = Terminal::new(TestBackend::new(120, 32)).unwrap();
        terminal.draw(|f| draw_with(f, &view, &Tokens::default(), &pics)).unwrap();
        let text: String = (0..32)
            .map(|y| (0..120).filter_map(|x| terminal.backend().buffer().cell((x, y)).map(|c| c.symbol())).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        (text, pics.mouse)
    };

    let (before, hits) = render(&host, &scroll);
    assert!(before.contains("Jump to…"), "sidebar has Jump to button:\n{before}");
    assert!(
        hits.hyperlinks.borrow().iter().any(|h| h.url == "https://example.com/guide"),
        "records OSC 8 hyperlink for inline message link: {:?}",
        hits.hyperlinks.borrow()
    );

    // Hovering an unselected message reveals its action buttons without selecting it.
    let (msg_rect, _) = hits.message_rows.borrow().last().cloned().expect("visible message row");
    assert!(scroll.set_hover(&hits, Some((msg_rect.x + 2, msg_rect.y))), "hover updates state");
    let (hovered_screen, hovered_hits) = render(&host, &scroll);
    assert!(hovered_screen.contains("Add reaction"), "hover shows message actions:\n{hovered_screen}");
    assert!(
        hovered_hits.hits.borrow().iter().any(|h| matches!(&h.target, hallway_tui::mouse::Target::Run { command, .. } if command == "react.pick")),
        "hovered action button is clickable"
    );

    // Clicking "Jump to…" opens the quick switcher.
    let jump_hit = hovered_hits
        .hits
        .borrow()
        .iter()
        .find(|h| matches!(&h.target, hallway_tui::mouse::Target::Run { command, .. } if command == "nav.quickSwitch"))
        .expect("Jump to hit")
        .area;
    hallway_tui::mouse::mouse(&mut host, &hovered_hits, &mut scroll, hallway_tui::mouse::Gesture::Click, jump_hit.x, jump_hit.y).unwrap();
    assert!(host.session.view().quick_switcher.is_some(), "clicking Jump to opens quick switcher");
}
