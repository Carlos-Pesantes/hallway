//! Search results: what the provider found, merged with matching messages already loaded.

use hallway_model::Message;
use hallway_model::search::parse;

use crate::State;
use crate::view::{conversation_label, conversation_label_for};

/// Results shown at most.
pub(crate) const MAX_RESULTS: usize = 50;

/// The messages that match the open search, newest first.
pub(crate) fn results(state: &State) -> Vec<Message> {
    let Some(search) = state.ui.search.as_ref() else { return Vec::new() };
    let q = parse(&search.query);
    if q.is_empty() {
        return Vec::new();
    }
    let data = &state.data;
    let zone = crate::view::local(&state.ui).zone;
    let day_of = |t| zone.date(t);
    let mut out: Vec<Message> = Vec::new();
    for c in &data.conversations {
        let (_, label, _) = conversation_label_for(state, c);
        let (_, raw, _) = conversation_label(data, c, false);
        for m in data.messages(&c.id) {
            let author = data.person_name(&m.author);
            if q.matches(m, &label, &author, &day_of) || (raw != label && q.matches(m, &raw, &author, &day_of)) {
                out.push(m.clone());
            }
        }
    }
    // The provider's hits for the query on screen, when it answered that query.
    if search.ran.as_ref().is_some_and(|(ran, id)| *ran == search.query && *id == data.search_hits.0) {
        for m in &data.search_hits.1 {
            // `in:` is ours to apply: the provider searched everywhere.
            let place = data.conversation(&m.conversation).map(|c| conversation_label_for(state, c).1.to_lowercase()).unwrap_or_default();
            let raw = data.conversation(&m.conversation).map(|c| conversation_label(data, c, false).1.to_lowercase()).unwrap_or_default();
            let inside = q.within.is_empty()
                || q.within.iter().any(|w| {
                    place.starts_with(w.as_str())
                        || place.split_whitespace().any(|p| p == w)
                        || raw.starts_with(w.as_str())
                        || raw.split_whitespace().any(|p| p == w)
                });
            if inside && !out.iter().any(|o| o.id == m.id && o.conversation == m.conversation) {
                out.push(m.clone());
            }
        }
    }
    out.sort_by(|a, b| b.sent.cmp(&a.sent).then_with(|| a.id.cmp(&b.id)));
    out.truncate(MAX_RESULTS);
    out
}
