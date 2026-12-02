use hallway_engine::{ImageState, ImageView, TimelineRow, View};
use hallway_fixtures::Scenario;
use hallway_model::{ConversationId, ImageId};

use crate::support::Harness;

/// The pictures of the open conversation, as the view shows them.
fn pictures(view: &View) -> Vec<ImageView> {
    view.timeline
        .iter()
        .flat_map(|t| &t.rows)
        .filter_map(|r| if let TimelineRow::Message(m) = r { Some(m.images.clone()) } else { None })
        .flatten()
        .collect()
}

/// The first team's channels carry pictures in busy-org.
fn with_picture(h: &Harness) -> String {
    let scenario = h.provider.scenario();
    let m = scenario.messages.iter().find(|m| !m.images.is_empty()).expect("busy-org has pictures");
    m.conversation.to_string()
}

#[test]
fn pictures_load_when_their_conversation_opens_and_not_before() {
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    let id = h.provider.scenario().messages.iter().filter(|m| m.conversation.as_str() == conv).flat_map(|m| &m.images).next().unwrap().id.clone();
    let opened_first = h.view().timeline.map(|t| t.conversation.to_string());
    if opened_first.as_deref() != Some(conv.as_str()) {
        assert!(h.session.image(id.as_str()).is_none(), "nothing is fetched for a conversation no one opened");
    }
    h.open(&conv);
    let shown = pictures(&h.view());
    assert!(!shown.is_empty());
    for p in &shown {
        let ImageState::Ready { pixels } = p.state else { panic!("{p:?} is ready once opened") };
        let pic = h.session.image(p.id.as_str()).expect("its pixels are there");
        assert_eq!([pic.width, pic.height], pixels, "the view says the size it can be drawn at");
        assert_eq!(pic.rgba.len(), (pic.width * pic.height * 4) as usize);
    }
}

#[test]
fn a_provider_that_cant_fetch_pictures_says_why_without_a_notice_for_each() {
    let mut s = Scenario::load("busy-org").unwrap();
    s.capabilities.retain(|c| *c != hallway_provider::Capability::Images);
    let mut h = Harness::with(s);
    let conv = with_picture(&h);
    h.open(&conv);
    let shown = pictures(&h.view());
    assert!(!shown.is_empty() && shown.iter().all(|p| matches!(&p.state, ImageState::Unavailable { reason } if !reason.is_empty())));
    assert!(h.view().notice.is_none_or(|n| !n.contains("picture") && !n.contains("image")), "pictures don't crowd the notice line");
}

#[test]
fn removed_and_unreadable_pictures_fail_with_a_reason_and_the_rest_still_show() {
    let mut s = Scenario::load("busy-org").unwrap();
    let conv: ConversationId = s.messages.iter().find(|m| !m.images.is_empty()).map(|m| m.conversation.clone()).unwrap();
    let base = s.messages.iter().rev().find(|m| m.conversation == conv && m.reply_to.is_none()).map(|m| m.id.clone()).unwrap();
    for (n, kind) in ["missing", "broken"].iter().enumerate() {
        let m = s.messages.iter_mut().rev().filter(|m| m.conversation == conv && m.reply_to.is_none()).nth(n + 1).unwrap();
        m.images.push(hallway_model::ImageRef {
            preview: false,
            id: ImageId::new(format!("fixture-image/{kind}-{n}")),
            alt: None,
            width: None,
            height: None,
            link: None,
        });
    }
    let mut h = Harness::with(s);
    h.open(conv.as_str());
    let shown = pictures(&h.view());
    let failed: Vec<_> = shown.iter().filter(|p| matches!(&p.state, ImageState::Failed { reason } if !reason.is_empty())).collect();
    assert_eq!(failed.len(), 2, "{shown:?}");
    assert!(failed.iter().all(|p| p.label().contains("couldn't load")));
    let fine = h.provider.scenario().messages.iter().find(|m| m.id == base).map(|m| m.images.len()).unwrap_or(0);
    assert!(shown.iter().filter(|p| matches!(p.state, ImageState::Ready { .. })).count() >= fine, "one bad picture doesn't stop the others");
}

#[test]
fn a_files_preview_that_cant_be_had_is_left_out_and_the_file_still_shows() {
    let mut s = Scenario::load("busy-org").unwrap();
    let conv: ConversationId = s.messages.iter().find(|m| !m.images.is_empty()).map(|m| m.conversation.clone()).unwrap();
    let m = s.messages.iter_mut().rev().find(|m| m.conversation == conv && m.reply_to.is_none() && m.images.is_empty()).unwrap();
    let url = "https://files.example/budget.pdf".to_string();
    m.attachments.push(hallway_model::Attachment::File { name: "budget.pdf".into(), url: url.clone(), size: None });
    m.images.push(hallway_model::ImageRef {
        id: ImageId::new("fixture-image/missing-budget"),
        alt: Some("budget.pdf".into()),
        width: None,
        height: None,
        link: Some(url.clone()),
        preview: true,
    });
    let mut h = Harness::with(s);
    h.open(conv.as_str());
    assert!(pictures(&h.view()).iter().all(|p| p.link.as_ref() != Some(&url)), "no broken preview is shown");
    let files = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .filter_map(|r| if let TimelineRow::Message(m) = r { Some(m.attachments) } else { None })
        .flatten();
    assert!(files.into_iter().any(|a| matches!(a, hallway_model::Attachment::File { name, .. } if name == "budget.pdf")), "the file is still there");
    // Pressing `o` on a document message opens the file link, never a failed preview viewer.
    let target = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| match r {
            TimelineRow::Message(m)
                if m.attachments.iter().any(|a| matches!(a, hallway_model::Attachment::File { name, .. } if name == "budget.pdf")) =>
            {
                Some(m.id)
            }
            _ => None,
        })
        .unwrap();
    h.run("focus.set", serde_json::json!({"pane": "timeline"}));
    h.run("timeline.select", serde_json::json!({"message": target}));
    h.run("chat.open", serde_json::json!({}));
    assert!(h.view().viewer.is_none(), "a failed document preview does not pop open the viewer");
    assert_eq!(h.session.take_opened(), vec![url], "o opens the document itself");
}

#[test]
fn a_document_preview_is_not_treated_as_a_sent_picture_for_open_or_notifications() {
    use serde_json::json;
    let s = Scenario::load("busy-org").unwrap();
    let dm = s.conversations.iter().find(|c| c.kind == hallway_model::ConversationKind::Direct).unwrap().id.clone();
    let other = s.conversations.iter().find(|c| c.id == dm).unwrap().members.iter().find(|p| **p != s.me).unwrap().clone();
    let pdf_url = "https://contoso.sharepoint.com/sites/eng/Shared%20Documents/plan.pdf".to_string();
    let msg_id = hallway_model::MessageId::new("m-pdf-only");
    let mut h = Harness::with(s.clone());
    h.run("app.window", json!({"focused": false, "visible": true}));
    let posted = hallway_model::Message {
        id: msg_id.clone(),
        conversation: dm.clone(),
        author: other,
        sent: h.session.view().sidebar.sections.first().map(|_| chrono::Utc::now()).unwrap(),
        body: String::new(),
        reply_to: None,
        quotes: None,
        mentions: Vec::new(),
        channel_mentions: Vec::new(),
        reactions: Vec::new(),
        images: vec![hallway_model::ImageRef {
            id: ImageId::new("fixture-image/plan.pdf"),
            alt: Some("plan.pdf".into()),
            width: Some(306),
            height: Some(396),
            link: Some(pdf_url.clone()),
            preview: true,
        }],
        attachments: vec![hallway_model::Attachment::File { name: "plan.pdf".into(), url: pdf_url.clone(), size: None }],
        edited: false,
        deleted: false,
        web_url: None,
        call_event: None,
    };
    h.session.apply(hallway_provider::ProviderEvent::MessagePosted { message: posted, client_ref: None });
    h.session.settle(&mut h.provider);
    let alerts = h.session.take_notifications();
    assert_eq!(alerts.len(), 1);
    assert!(
        alerts[0].body.contains("plan.pdf") && !alerts[0].body.contains("[image]"),
        "notification names the file, not [image]: {:?}",
        alerts[0].body
    );

    // Opening the message with `o` opens the PDF link, while explicit `image.open` shows the preview big.
    h.open(dm.as_str());
    h.run("focus.set", json!({"pane": "timeline"}));
    h.run("timeline.select", json!({"message": msg_id}));
    h.run("chat.open", json!({}));
    assert!(h.view().viewer.is_none(), "o opens the document rather than the preview");
    assert_eq!(h.session.take_opened(), vec![pdf_url]);
    h.run("image.open", json!({"image": "fixture-image/plan.pdf"}));
    assert!(h.view().viewer.is_some(), "clicking the preview still enlarges it");
}

#[test]
fn external_previews_are_on_by_default_and_toggle_live_without_hiding_microsoft_previews() {
    use serde_json::json;
    let mut h = Harness::new("new-user");
    assert!(h.session.external_previews(), "external previews default to on");
    let ext = "https://www.rust-lang.org/learn".to_string();
    let sp = "https://contoso.sharepoint.com/sites/eng/Shared%20Documents/plan.pdf".to_string();
    h.run("chat.send", json!({"text": format!("See {ext} and {sp}")}));
    h.session.apply(hallway_provider::ProviderEvent::LinkPreview {
        preview: hallway_model::LinkPreview {
            url: ext.clone(),
            title: "Rust Learn".into(),
            subtitle: Some("Guides".into()),
            site: Some("rust-lang.org".into()),
            image: None,
            size: None,
            markdown: None,
            markdown_error: None,
        },
    });
    let previews = |h: &Harness| -> Vec<String> {
        h.view()
            .timeline
            .unwrap()
            .rows
            .into_iter()
            .filter_map(|r| if let TimelineRow::Message(m) = r { Some(m.previews) } else { None })
            .flatten()
            .map(|p| p.url)
            .collect()
    };
    let both = previews(&h);
    assert!(both.contains(&ext) && both.contains(&sp), "both external and SharePoint previews show: {both:?}");

    h.run("previews.external", json!({"on": false}));
    assert!(!h.session.external_previews());
    let ms_only = previews(&h);
    assert!(!ms_only.contains(&ext) && ms_only.contains(&sp), "toggling off hides external previews while keeping SharePoint: {ms_only:?}");

    h.run("previews.external", json!({"on": true}));
    assert!(previews(&h).contains(&ext), "toggling back on restores external previews");
}

#[test]
fn authors_and_direct_chats_show_photos_where_people_have_them_and_initials_where_not() {
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    h.open(&conv);
    let v = h.view();
    let rows: Vec<_> =
        v.timeline.iter().flat_map(|t| &t.rows).filter_map(|r| if let TimelineRow::Message(m) = r { Some(m.clone()) } else { None }).collect();
    assert!(rows.iter().all(|m| !m.avatar.initials.is_empty()), "everyone has initials to fall back on");
    let with_photo = rows.iter().filter(|m| m.avatar.photo.is_some()).count();
    assert!(with_photo > 0 && with_photo < rows.len(), "some authors have photos, some don't");
    for m in rows.iter().filter_map(|m| m.avatar.photo.as_ref()) {
        assert!(h.session.image(m.as_str()).is_some(), "a photo in the view can be drawn");
    }
    let direct = v.sidebar.sections.iter().find(|s| s.id == "direct").unwrap();
    assert!(direct.rows.iter().any(|r| r.avatar.as_ref().is_some_and(|a| a.photo.is_some())), "direct chats show the other person's photo");
}

#[test]
fn a_picture_opens_big_over_everything_and_closing_it_goes_back_where_the_keyboard_was() {
    use hallway_engine::Focus;
    use serde_json::json;
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    h.open(&conv);
    let m = h.provider.scenario().messages.iter().find(|m| m.conversation.as_str() == conv && !m.images.is_empty()).unwrap().clone();
    h.run("focus.set", json!({"pane": "timeline"}));
    h.run("timeline.select", json!({"message": m.id}));
    // O on a message with a picture shows it, rather than opening a file elsewhere.
    h.run("chat.open", json!({}));
    let v = h.view();
    assert_eq!(v.viewer.as_ref().map(|i| i.id.clone()), Some(m.images[0].id.clone()), "the message's picture is shown big");
    assert_eq!(v.focus, Focus::Viewer, "and takes the keyboard (Esc closes it)");
    assert!(h.session.take_opened().is_empty(), "nothing opens outside");
    h.run("image.close", json!({}));
    assert!(h.view().viewer.is_none());
    assert_eq!(h.view().focus, Focus::Timeline, "back where it was");
    // A click names the picture itself.
    h.run("image.open", json!({"image": m.images[0].id}));
    assert!(h.view().viewer.is_some());
    assert!(h.try_run("image.open", json!({"image": "not-a-picture-here"})).is_err());
}

#[test]
fn pictures_off_screen_are_let_go_past_their_share_and_fetched_again_when_shown() {
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    h.open(&conv);
    let id = pictures(&h.view())[0].id.clone();
    assert!(h.session.image(id.as_str()).is_some(), "shown, it is kept");
    // Less than one picture's worth: only what is on screen stays.
    h.session.set_picture_memory(1);
    let other = h.view().sidebar.sections.iter().flat_map(|s| &s.rows).find(|r| r.conversation.as_str() != conv).unwrap().conversation.clone();
    h.open(other.as_str());
    assert!(h.session.image(id.as_str()).is_none(), "off screen, it is let go");
    h.open(&conv);
    assert!(h.session.image(id.as_str()).is_some(), "shown again, it is fetched again");
}

#[test]
fn within_their_share_pictures_off_screen_stay() {
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    h.open(&conv);
    let id = pictures(&h.view())[0].id.clone();
    let other = h.view().sidebar.sections.iter().flat_map(|s| &s.rows).find(|r| r.conversation.as_str() != conv).unwrap().conversation.clone();
    h.open(other.as_str());
    assert!(h.session.image(id.as_str()).is_some(), "kept for when it is shown again");
}

#[test]
fn identical_refetched_picture_bytes_keep_the_same_allocation_and_revision() {
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    h.open(&conv);
    let id = pictures(&h.view())[0].id.clone();
    let before_pic = h.session.image(id.as_str()).expect("loaded");
    let bytes = h.session.picture_bytes(&id).expect("encoded bytes kept").as_ref().clone();
    let rev_before = h.session.revision();
    h.session.apply(hallway_provider::ProviderEvent::Image { id: id.clone(), media_type: Some("image/png".into()), bytes });
    let after_pic = h.session.image(id.as_str()).expect("still loaded");
    assert_eq!(h.session.revision(), rev_before, "identical re-fetched bytes do not bump revision");
    assert!(std::sync::Arc::ptr_eq(&before_pic, &after_pic), "existing decoded Arc<Picture> is preserved so textures do not churn");
}

#[test]
fn evicted_decoded_pixels_redecode_locally_from_encoded_bytes_without_refetching() {
    let mut h = Harness::new("busy-org");
    let conv = with_picture(&h);
    h.open(&conv);
    let id = pictures(&h.view())[0].id.clone();
    let encoded_len = h.session.picture_bytes(&id).expect("encoded bytes").len();
    let decoded_len = h.session.image(id.as_str()).expect("decoded").rgba.len();
    assert!(decoded_len > encoded_len * 2, "decoded RGBA is much larger than compressed PNG");

    // Budget between encoded_len and decoded_len: off-screen RGBA pixels are evicted, but
    // compressed bytes stay cached so revisiting decodes locally without hitting the provider.
    let budget = (encoded_len + decoded_len) / 2;
    h.session.set_picture_memory(budget);
    let other = h.view().sidebar.sections.iter().flat_map(|s| &s.rows).find(|r| r.conversation.as_str() != conv).unwrap().conversation.clone();
    h.open(other.as_str());
    assert!(h.session.image(id.as_str()).is_none(), "off-screen decoded RGBA was freed");
    assert!(h.session.picture_bytes(&id).is_some(), "compressed bytes remain cached");

    // Reopen against a counting provider: local re-decode must satisfy it with zero LoadImage requests.
    struct CountLoads {
        inner: hallway_fixtures::FixtureProvider,
        target: ImageId,
        loads: usize,
    }
    impl hallway_provider::Provider for CountLoads {
        fn info(&self) -> hallway_provider::ProviderInfo {
            self.inner.info()
        }
        fn handle(&mut self, request: &hallway_provider::ProviderRequest) -> Vec<hallway_provider::ProviderEvent> {
            if matches!(request, hallway_provider::ProviderRequest::LoadImage { id } if *id == self.target) {
                self.loads += 1;
            }
            self.inner.handle(request)
        }
        fn poll(&mut self) -> Vec<hallway_provider::ProviderEvent> {
            self.inner.poll()
        }
    }
    let scenario = h.provider.scenario().clone();
    let mut counter = CountLoads { inner: hallway_fixtures::FixtureProvider::new(scenario), target: id.clone(), loads: 0 };
    h.session.execute("nav.select", &serde_json::json!({"conversation": conv})).unwrap();
    h.session.settle(&mut counter);
    assert_eq!(counter.loads, 0, "reopening decodes from cached compressed bytes without re-downloading");
    assert!(h.session.image(id.as_str()).is_some(), "picture is ready again immediately");
}
