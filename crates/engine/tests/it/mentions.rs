//! `@mention` suggestions while typing, and Backspace shortening full names to first names while
//! keeping the mention bound to the chosen person.

use hallway_model::{Person, PersonId, Presence};
use serde_json::json;

use crate::support::Harness;

fn type_in(h: &mut Harness, text: &str) {
    for c in text.chars() {
        h.run("composer.insert", json!({"text": c.to_string()}));
    }
}

#[test]
fn typing_at_suggests_people_and_completes_a_mention() {
    let mut h = Harness::new("busy-org");
    h.run("focus.set", json!({"pane": "composer"}));
    type_in(&mut h, "hi @");
    let c = h.view().composer.unwrap();
    assert!(!c.mention_suggestions.is_empty(), "@ alone suggests people in the conversation");
    assert!(c.mention_suggestions[0].selected);
    let me = h.provider.scenario().me.clone();
    assert!(c.mention_suggestions.iter().all(|s| s.person != me), "never suggests yourself");

    // Moving and completing inserts `@Full Name ` and records the mention.
    if c.mention_suggestions.len() > 1 {
        h.run("composer.moveSuggestion", json!({"delta": 1}));
    }
    let chosen = h.view().composer.unwrap().mention_suggestions.into_iter().find(|s| s.selected).unwrap();
    h.run("composer.complete", json!({}));
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, format!("hi @{} ", chosen.name));
    assert_eq!(c.mentions, vec![chosen.name.clone()]);
    assert!(c.mention_suggestions.is_empty(), "an accepted mention does not reopen suggestions");

    // Esc hides suggestions until the query changes; code, links and emails never suggest.
    type_in(&mut h, "@");
    assert!(!h.view().composer.unwrap().mention_suggestions.is_empty());
    h.run("composer.dismissSuggestions", json!({}));
    assert!(h.view().composer.unwrap().mention_suggestions.is_empty(), "Esc hides them");
    type_in(&mut h, "a");
    assert!(!h.view().composer.unwrap().mention_suggestions.is_empty(), "typing brings them back");

    for literal in ["email@example", "`code @a", "https://example.test/@a"] {
        h.run("composer.setText", json!({"text": literal}));
        assert!(h.view().composer.unwrap().mention_suggestions.is_empty(), "no suggestions for {literal:?}");
    }
}

#[test]
fn backspace_after_a_full_name_mention_shortens_to_first_name_and_keeps_the_mention_when_sent() {
    let mut s = hallway_fixtures::Scenario::load("new-user").unwrap();
    let three_word = Person {
        id: PersonId::new("u-three"),
        display_name: "Ada Augusta Lovelace".into(),
        presence: Presence::Available,
        activity: None,
        status_text: None,
        status_expires_at: None,
        photo: None,
        email: None,
    };
    s.people.push(three_word.clone());
    s.conversations[0].members.push(three_word.id.clone());
    let mut h = Harness::with(s);
    h.run("focus.set", json!({"pane": "composer"}));

    // Complete `@Ada Augusta Lovelace `.
    type_in(&mut h, "hey @ada");
    let first = h.view().composer.unwrap().mention_suggestions.first().unwrap().clone();
    assert_eq!(first.person, three_word.id);
    h.run("composer.complete", json!({}));
    assert_eq!(h.view().composer.unwrap().draft, "hey @Ada Augusta Lovelace ");
    assert_eq!(h.view().composer.unwrap().mentions, vec!["Ada Augusta Lovelace"]);

    // Backspace #1 drops "Lovelace" -> `@Ada Augusta `, keeping the mention.
    h.run("composer.backspace", json!({}));
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, "hey @Ada Augusta ");
    assert_eq!(c.mentions, vec!["Ada Augusta"]);

    // Backspace #2 drops "Augusta" -> `@Ada `, keeping the mention.
    h.run("composer.backspace", json!({}));
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, "hey @Ada ");
    assert_eq!(c.mentions, vec!["Ada"]);

    // Backspace #3 drops the trailing space so punctuation can follow directly, keeping `@Ada`.
    h.run("composer.backspace", json!({}));
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, "hey @Ada");
    assert_eq!(c.mentions, vec!["Ada"]);

    // Continue typing and send: the posted message still carries `three_word.id` in `mentions`.
    type_in(&mut h, ", can you check?");
    assert_eq!(h.view().composer.unwrap().draft, "hey @Ada, can you check?");
    h.run("composer.send", json!({}));
    let sent = h.provider.scenario().messages.last().unwrap().clone();
    assert_eq!(sent.body, "hey @Ada, can you check?");
    assert_eq!(sent.mentions, vec![three_word.id.clone()]);

    // And pressing Backspace one more time on `@Ada` (no trailing space) removes the whole mention.
    type_in(&mut h, "hi @ada");
    h.run("composer.complete", json!({}));
    h.run("composer.backspace", json!({})); // `@Ada Augusta `
    h.run("composer.backspace", json!({})); // `@Ada `
    h.run("composer.backspace", json!({})); // `@Ada`
    h.run("composer.backspace", json!({})); // removed
    let c = h.view().composer.unwrap();
    assert_eq!(c.draft, "hi ");
    assert!(c.mentions.is_empty());
}

#[test]
fn channel_mentions_render_with_slug_names_and_hash_autocomplete_notifies_current_or_links_other() {
    let mut s = hallway_fixtures::Scenario::load("busy-org").unwrap();
    let team_id = hallway_model::TeamId::new("t-tech");
    s.teams.push(hallway_model::Team { id: team_id.clone(), name: "Technology - Leadership".into() });
    let tech_id = hallway_model::ConversationId::new("c-tech-lead");
    s.conversations.push(hallway_model::Conversation {
        id: tech_id.clone(),
        kind: hallway_model::ConversationKind::Channel { team: team_id },
        name: Some("Technology - Leadership".into()),
        members: vec![s.me.clone()],
        last_read: None,
        muted: false,
        last_activity: None,
        last_read_at: None,
        meeting_url: None,
        meeting_at: None,
        primary: false,
        meeting: false,
        last_message: None,
    });
    let incoming_id = hallway_model::MessageId::new("m-ch-mention");
    s.messages.push(hallway_model::Message {
        id: incoming_id.clone(),
        conversation: tech_id.clone(),
        author: s.me.clone(),
        sent: s.now,
        body: "#Technology - Leadership heads up!".into(),
        reply_to: None,
        quotes: None,
        mentions: Vec::new(),
        channel_mentions: vec![hallway_model::ChannelMention {
            id: Some(tech_id.to_string()),
            text: "Technology - Leadership".into(),
            kind: Some("channel".into()),
        }],
        reactions: Vec::new(),
        images: Vec::new(),
        attachments: Vec::new(),
        edited: false,
        deleted: false,
        web_url: None,
        call_event: None,
    });
    let mut h = Harness::with(s);
    h.open("c-tech-lead");

    // Incoming channel mention shows as `#technology-leadership` and highlights in full.
    let row = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| match r {
            hallway_engine::TimelineRow::Message(m) if m.id == incoming_id => Some(*m),
            _ => None,
        })
        .unwrap();
    assert_eq!(row.body, "#technology-leadership heads up!");
    assert!(row.mentions.contains(&"#technology-leadership".to_string()), "{:?}", row.mentions);
    let runs = hallway_engine::markup::inline(&row.body, &row.mentions);
    assert!(runs.first().is_some_and(|r| r.mention && r.text == "#technology-leadership"), "{runs:?}");

    // Opting out of channel slugs shows `#Technology - Leadership` still highlighted in full.
    h.run("channels.slugNames", json!({"on": false}));
    let row_off = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| match r {
            hallway_engine::TimelineRow::Message(m) if m.id == incoming_id => Some(*m),
            _ => None,
        })
        .unwrap();
    assert_eq!(row_off.body, "#Technology - Leadership heads up!");
    assert!(row_off.mentions.contains(&"#Technology - Leadership".to_string()));
    h.run("channels.slugNames", json!({"on": true}));

    // Typing `#` suggests the current channel first (`notify: true`), and other channels as links (`notify: false`).
    h.run("focus.set", json!({"pane": "composer"}));
    type_in(&mut h, "ping #");
    let c = h.view().composer.unwrap();
    assert_eq!(c.channel_suggestions[0].name, "technology-leadership");
    assert!(c.channel_suggestions[0].notify, "current channel notifies");
    h.run("composer.complete", json!({}));
    assert_eq!(h.view().composer.unwrap().draft, "ping #technology-leadership ");
    assert!(h.view().composer.unwrap().mentions.contains(&"#technology-leadership".to_string()));

    // Mention a different channel `#design` in the same message.
    type_in(&mut h, "and see #des");
    let other = h.view().composer.unwrap().channel_suggestions.into_iter().find(|c| c.name == "design").expect("design channel suggested");
    assert!(!other.notify, "other channel links rather than notifying");
    let other_conv = other.conversation.clone();
    let idx = h.view().composer.unwrap().channel_suggestions.iter().position(|c| c.conversation == other_conv).unwrap();
    h.run("composer.complete", json!({"index": idx}));
    h.run("composer.send", json!({}));

    let sent = h.provider.scenario().messages.last().unwrap().clone();
    assert!(sent.channel_mentions.iter().any(|cm| cm.id.as_deref() == Some("c-tech-lead")), "current channel notified: {sent:?}");
    let links = hallway_engine::markup::links(&sent.body);
    assert!(links.iter().any(|u| u.contains("/l/channel/")), "other channel becomes a channel link: {}", sent.body);
    assert!(!sent.body.contains("|#"), "stored/Teams channel link keeps native label without #: {}", sent.body);

    // Channel links render as `#slug` pills inside hallway and never show link preview cards.
    let sent_row = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| match r {
            hallway_engine::TimelineRow::Message(m) if m.id == sent.id => Some(*m),
            _ => None,
        })
        .unwrap();
    let sent_runs = hallway_engine::markup::inline(&sent_row.body, &sent_row.mentions);
    assert!(
        sent_runs.iter().any(|r| r.mention && r.link.is_some() && r.text == "#design"),
        "channel link renders as highlighted clickable #design inside hallway: {sent_runs:?}"
    );
    assert!(sent_row.previews.is_empty(), "channel link should have no preview: {:?}", sent_row.previews);
    // Even if a preview existed in cache for a channel link, the view suppresses it.
    h.session.apply(hallway_provider::ProviderEvent::LinkPreview {
        preview: hallway_model::LinkPreview {
            url: links[0].clone(),
            title: "Microsoft Teams".into(),
            subtitle: None,
            site: Some("teams.microsoft.com".into()),
            image: None,
            size: None,
            markdown: None,
            markdown_error: None,
        },
    });
    let sent_row_after = h
        .view()
        .timeline
        .unwrap()
        .rows
        .into_iter()
        .find_map(|r| match r {
            hallway_engine::TimelineRow::Message(m) if m.id == sent.id => Some(*m),
            _ => None,
        })
        .unwrap();
    assert!(sent_row_after.previews.is_empty(), "cached channel link preview stays hidden");

    // Editing the sent message restores `#technology-leadership` and `#design` cleanly in the box.
    h.run("chat.edit", json!({"message": sent.id}));
    let edit_c = h.view().composer.unwrap();
    assert!(edit_c.draft.contains("#technology-leadership") && edit_c.draft.contains("#design"), "edit box restores #slugs: {}", edit_c.draft);
    assert!(!edit_c.draft.contains("https://"), "edit box hides raw Teams URL: {}", edit_c.draft);
    h.run("composer.cancelEdit", json!({}));

    // Opening that channel link navigates directly to `#design` inside the app (no browser URL queued).
    h.run("link.open", json!({"url": links[0]}));
    assert_eq!(h.view().timeline.unwrap().conversation, other_conv);
    assert!(h.session.take_opened().is_empty(), "opened in-app instead of browser");
}
