//! Emoji typed in a message box: `:names:` and emoticons turning into emoji, suggestions while a
//! name is typed, and names in text sent whole.

use serde_json::json;

use crate::support::{Harness, message_bodies};

fn draft(h: &Harness) -> String {
    h.view().composer.map(|c| c.draft).unwrap_or_default()
}

/// Type `text` a character at a time, as the keyboard does.
fn type_in(h: &mut Harness, text: &str) {
    for c in text.chars() {
        h.run("composer.insert", json!({"text": c.to_string()}));
    }
}

#[test]
fn names_and_emoticons_turn_into_emoji_as_typed_and_backspace_puts_the_text_back() {
    let mut h = Harness::new("new-user");
    h.run("focus.set", json!({"pane": "composer"}));
    type_in(&mut h, "great :thumbsup:");
    assert_eq!(draft(&h), "great 👍", "the closing colon turns a name into its emoji");
    h.run("composer.backspace", json!({}));
    assert_eq!(draft(&h), "great :thumbsup:", "Backspace right after puts back what was typed");
    type_in(&mut h, " ok");
    assert_eq!(draft(&h), "great :thumbsup: ok", "and it stays as typed");

    h.run("composer.setText", json!({"text": ""}));
    type_in(&mut h, "thanks :) <3 ");
    assert_eq!(draft(&h), "thanks 🙂 ❤️ ", "an emoticon turns when the space after it is typed");
    type_in(&mut h, "time 10:30:45 :nosuchname: ");
    assert!(draft(&h).ends_with("time 10:30:45 :nosuchname: "), "times and unknown names stay");

    for literal in ["`code :tada:", "see https://example.test/:tada:", "```\nblock :) "] {
        h.run("composer.setText", json!({"text": ""}));
        type_in(&mut h, literal);
        assert_eq!(draft(&h), literal, "nothing turns inside code or a link");
    }
}

#[test]
fn emoticons_can_be_turned_off_and_that_is_kept_with_the_account() {
    let mut h = Harness::new("new-user");
    h.run("focus.set", json!({"pane": "composer"}));
    h.run("composer.emoticons", json!({"on": false}));
    type_in(&mut h, "hi :) :wave:");
    assert_eq!(draft(&h), "hi :) 👋", "emoticons stay as typed; names still turn");
    h.session.settle(&mut h.provider);
    let kept = h.provider.settings().cloned().unwrap_or_default();
    assert_eq!(kept["emoticons"], false, "kept for the other devices");
}

#[test]
fn a_name_being_typed_suggests_emoji_and_one_takes_its_place() {
    let mut h = Harness::new("new-user");
    h.run("focus.set", json!({"pane": "composer"}));
    type_in(&mut h, "nice :t");
    assert!(h.view().composer.unwrap().suggestions.is_empty(), "not after one letter");
    type_in(&mut h, "ad");
    let shown = h.view().composer.unwrap().suggestions;
    assert!(shown.first().is_some_and(|s| s.emoji == "🎉" && s.code == ":tada:" && s.selected), "the best match first: {shown:?}");
    assert!(shown.len() > 1, "and others whose names match");

    h.run("composer.moveSuggestion", json!({"delta": 1}));
    let second = h.view().composer.unwrap().suggestions[1].clone();
    assert!(second.selected, "the cursor moves along them");
    h.run("composer.complete", json!({}));
    assert_eq!(draft(&h), format!("nice {} ", second.emoji), "the one chosen replaces the name");
    assert!(h.view().composer.unwrap().suggestions.is_empty());

    type_in(&mut h, ":smi");
    h.run("composer.dismissSuggestions", json!({}));
    assert!(h.view().composer.unwrap().suggestions.is_empty(), "Esc hides them");
    type_in(&mut h, "l");
    assert!(!h.view().composer.unwrap().suggestions.is_empty(), "until the name changes");
}

#[test]
fn names_in_text_sent_whole_become_emoji_except_in_code() {
    let mut h = Harness::new("new-user");
    h.run("chat.send", json!({"text": "shipped :tada: :+1: (see `:tada:`)"}));
    assert!(message_bodies(&h.view()).iter().any(|b| b == "shipped 🎉 👍 (see `:tada:`)"), "{:?}", message_bodies(&h.view()));
}

#[test]
fn a_skin_tone_chosen_once_applies_to_names_suggestions_and_the_picker_and_is_kept() {
    let mut h = Harness::new("new-user");
    h.run("focus.set", json!({"pane": "composer"}));
    type_in(&mut h, ":wave::skin-tone-6:");
    assert_eq!(draft(&h), "👋🏿", "a tone named after an emoji puts it in that tone");

    h.run("emoji.skinTone", json!({"tone": 3}));
    h.run("composer.setText", json!({"text": ""}));
    type_in(&mut h, ":thumbsup: :tada: :thu");
    assert!(draft(&h).starts_with("👍🏽 🎉 "), "hands take the tone, others stay as they are: {}", draft(&h));
    assert!(h.view().composer.unwrap().suggestions.iter().any(|s| s.emoji == "👍🏽"), "suggestions show it too");

    h.run("timeline.move", json!({"delta": -1}));
    h.run("react.pick", json!({}));
    let p = h.view().picker.unwrap();
    assert_eq!(p.tone, 3);
    assert!(p.items.iter().any(|i| i.emoji == "👍🏽") && !p.items.iter().any(|i| i.emoji == "👍"), "the picker offers hands in it");
    h.run("picker.close", json!({}));
    h.session.settle(&mut h.provider);
    assert_eq!(h.provider.settings().cloned().unwrap_or_default()["skinTone"], 3, "kept with the account");
    assert!(h.try_run("emoji.skinTone", json!({"tone": 6})).is_err(), "only the five tones and the default");
}

#[test]
fn reactions_with_different_skin_tones_group_into_one_pill_and_toggle_in_my_tone() {
    let mut s = hallway_fixtures::Scenario::load("new-user").unwrap();
    let msg = s.messages.first_mut().unwrap();
    let msg_id = msg.id.clone();
    msg.reactions.push(hallway_model::Reaction::new("👍🏽", vec![hallway_model::PersonId::new("u-a")]));
    msg.reactions.push(hallway_model::Reaction::new("👍", vec![hallway_model::PersonId::new("u-b")]));
    msg.reactions.push(hallway_model::Reaction::new("👍🏻", vec![hallway_model::PersonId::new("u-c")]));
    let mut h = Harness::with(s);

    let thumb = |h: &Harness| {
        h.view()
            .timeline
            .unwrap()
            .rows
            .into_iter()
            .find_map(|r| match r {
                hallway_engine::TimelineRow::Message(m) if m.id == msg_id => Some(m.reactions),
                _ => None,
            })
            .unwrap()
    };

    let list = thumb(&h);
    assert_eq!(list.len(), 1, "all skin tones of thumbs-up group into one pill: {list:?}");
    assert_eq!(list[0].count, 3);
    assert_eq!(list[0].variants, vec!["👍", "👍🏻", "👍🏽"]);
    assert_eq!(list[0].display_emoji(), "👍👍🏻👍🏽");
    assert!(!list[0].mine);

    // Clicking the grouped pill with my skin tone set to 5 adds 👍🏿 into the same pill.
    h.run("emoji.skinTone", json!({"tone": 5}));
    h.run("chat.react", json!({"message": msg_id, "emoji": list[0].emoji, "useTone": true}));
    let list = thumb(&h);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].count, 4);
    assert!(list[0].mine);
    assert_eq!(list[0].emoji, "👍🏿", "mine points at my exact variant so clicking again removes it");
    assert_eq!(list[0].variants, vec!["👍", "👍🏻", "👍🏽", "👍🏿"]);

    // Clicking again removes my 👍🏿 reaction cleanly.
    h.run("chat.react", json!({"message": msg_id, "emoji": list[0].emoji, "useTone": false}));
    let list = thumb(&h);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].count, 3);
    assert!(!list[0].mine);
    assert_eq!(list[0].variants, vec!["👍", "👍🏻", "👍🏽"]);
}
