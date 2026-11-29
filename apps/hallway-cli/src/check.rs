//! `hallway-cli check`: what Microsoft Graph answers to the requests the apps make when
//! they open, as statuses, error codes and counts. No message text, names or tokens are printed,
//! so the output can be shared when something doesn't work.

use chrono::Utc;
use hallway_auth::{Config, SCOPES, Tokens, parse_tokens, refresh_request};
use hallway_http::{Request, Response};
use hallway_net::{Keychain, fetch};
use serde_json::Value;

const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// Graph's preview API: `shape --beta` only, to compare what it answers.
const GRAPH_BETA: &str = "https://graph.microsoft.com/beta";

/// The requests the apps make on opening (crates/graph/src/provider.rs), and a few after.
const PROBES: &[(&str, &str)] = &[
    ("you", "/me?$select=id"),
    ("your presence", "/me/presence"),
    ("your files folder", "/me/drive?$select=id"),
    ("your task lists", "/me/todo/lists?$select=id"),
];

/// Signs in with the saved tokens (renewing them if needed) and prints one line per request.
///
/// # Errors
/// When there is no saved sign-in or it cannot be renewed.
pub fn run(config: &Config) -> Result<(), String> {
    let keychain = Keychain::for_config(config);
    let mut tokens = keychain.load()?.ok_or("not signed in for this client id and tenant: run `hallway-cli login` first")?;
    println!("client {}, tenant {}", config.client_id, config.tenant);
    if !tokens.fresh(Utc::now()) {
        tokens = renew(config, &tokens)?;
        keychain.save(&tokens).map_err(|e| format!("renewed the sign-in but could not keep it: {e}"))?;
        println!("sign-in renewed");
    }
    scopes(&tokens);
    let token = tokens.access_token.clone();
    claims(&token);
    for (what, path) in PROBES {
        line(what, get(&token, path));
    }
    // What the apps wait for before showing anything: every page of both chat lists, the teams
    // and each team's channels.
    let (teams, _) = pages(&token, "teams you're in", "/me/joinedTeams?$select=id");
    // The apps ask for one list with both where Graph allows it, newest first.
    line(
        "chats, members and last message",
        get(&token, "/me/chats?$expand=members,lastMessagePreview&$orderby=lastMessagePreview/createdDateTime%20desc&$top=50"),
    );
    let (chats, _) = pages(&token, "chats with members", "/me/chats?$expand=members&$top=50");
    pages(&token, "chats with last message", "/me/chats?$expand=lastMessagePreview&$top=50");
    let started = Utc::now();
    let mut failed = 0;
    let mut first_channel = None;
    for team in &teams {
        let (status, answer, _) = get(&token, &format!("/teams/{}/channels?$select=id", seg(team)));
        match answer {
            Ok(v) => {
                if first_channel.is_none() {
                    first_channel = first_id(&v).map(|c| (team.clone(), c));
                }
            }
            Err(e) => {
                failed += 1;
                if failed == 1 {
                    println!("  FAIL {:<28} HTTP {status}  {e}", "a team's channels");
                }
            }
        }
    }
    println!(
        "  {:<4} {:<28} {} teams, {failed} failed, {}",
        if failed == 0 { "ok" } else { "FAIL" },
        "channels of every team",
        teams.len(),
        since(started)
    );
    if let Some(chat) = chats.first() {
        line("messages in your first chat", get(&token, &format!("/chats/{}/messages?$top=50", seg(chat))));
    }
    if let Some((team, channel)) = first_channel {
        line("posts in a channel", get(&token, &format!("/teams/{}/channels/{}/messages?$top=50&$expand=replies", seg(&team), seg(&channel))));
    }
    Ok(())
}

/// Every page of a list, as the apps read it: the ids, and how long it took.
fn pages(token: &str, what: &str, path: &str) -> (Vec<String>, u32) {
    let started = Utc::now();
    let mut url = format!("{GRAPH}{path}");
    let mut ids = Vec::new();
    let mut count = 0;
    let mut slowest = 0;
    loop {
        let page_started = Utc::now();
        let (status, answer) = get_url(token, &url);
        slowest = slowest.max((Utc::now() - page_started).num_milliseconds());
        count += 1;
        match answer {
            Ok(v) => {
                if let Some(items) = v.get("value").and_then(Value::as_array) {
                    ids.extend(items.iter().filter_map(|i| i.get("id").and_then(Value::as_str).map(str::to_string)));
                }
                match v.get("@odata.nextLink").and_then(Value::as_str) {
                    Some(next) => url = next.to_string(),
                    None => break,
                }
            }
            Err(e) => {
                println!("  FAIL {what:<28} HTTP {status} on page {count}  {e}");
                return (ids, count);
            }
        }
    }
    println!("  ok   {what:<28} {} items in {count} pages, {} (slowest page {slowest} ms)", ids.len(), since(started));
    (ids, count)
}

fn since(started: chrono::DateTime<Utc>) -> String {
    format!("{} ms", (Utc::now() - started).num_milliseconds())
}

fn renew(config: &Config, tokens: &Tokens) -> Result<Tokens, String> {
    let refresh = tokens.refresh_token.as_deref().ok_or("the saved sign-in has expired: run `hallway-cli login` again")?;
    let response = fetch(&refresh_request(config, refresh, &tokens.scope))?;
    parse_tokens(&response, Utc::now(), Some(refresh)).map_err(|e| format!("renewing the sign-in failed: {e}. Run `hallway-cli login` again"))
}

/// The permissions the token carries, against the ones the apps ask for.
fn scopes(tokens: &Tokens) {
    let granted: Vec<String> = tokens.scope.split_whitespace().map(|s| s.rsplit('/').next().unwrap_or(s).to_lowercase()).collect();
    let missing: Vec<&str> = SCOPES.iter().copied().filter(|s| *s != "offline_access" && !granted.contains(&s.to_lowercase())).collect();
    if missing.is_empty() {
        println!("permissions: all {} granted", SCOPES.len() - 1);
    } else {
        println!("permissions missing from the sign-in: {}", missing.join(", "));
    }
}

/// The tenant the token was issued by, and whether it is a guest sign-in; read from the token's
/// claims (not verified: this is a diagnosis, not a security decision).
fn claims(token: &str) {
    let Some(payload) = token.split('.').nth(1) else { return };
    let Ok(bytes) = base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, payload.trim_end_matches('=')) else { return };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else { return };
    let tid = v.get("tid").and_then(Value::as_str).unwrap_or("?");
    let guest = v.get("idp").and_then(Value::as_str).is_some_and(|idp| !idp.contains(tid));
    println!("signed in to tenant {tid}{}", if guest { " as a guest" } else { "" });
}

type Answer = (u16, Result<Value, String>, i64);

/// The shape of what Graph answers to one `GET` of `path` (under `/v1.0`): field names, value
/// types and string lengths, the kinds of attachments and the tags and attribute names in HTML,
/// so where something lives can be seen without printing what anyone wrote. Ids and a few fields
/// that name a kind (`contentType`, `messageType`, `@odata.type`) show their values.
///
/// # Errors
/// When there is no saved sign-in, the path isn't a Graph path, or Graph refuses.
pub fn shape(config: &Config, path: &str, beta: bool) -> Result<(), String> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains(['\\', ' ']) || path.contains("..") {
        return Err("give a Graph path under /v1.0, starting with /, like /chats/{id}/messages?$top=3".into());
    }
    let keychain = Keychain::for_config(config);
    let mut tokens = keychain.load()?.ok_or("not signed in for this client id and tenant: run `hallway-cli login` first")?;
    if !tokens.fresh(Utc::now()) {
        tokens = renew(config, &tokens)?;
        keychain.save(&tokens).map_err(|e| format!("renewed the sign-in but could not keep it: {e}"))?;
    }
    let base = if beta { GRAPH_BETA } else { GRAPH };
    let (status, answer) = get_url(&tokens.access_token, &format!("{base}{path}"));
    let v = answer.map_err(|e| format!("HTTP {status}: {e}"))?;
    println!("{}", serde_json::to_string_pretty(&outline(&v, "")).unwrap_or_default());
    Ok(())
}

/// Fields whose values say what kind of thing it is, not what anyone wrote: shown as they are.
const KINDS: &[&str] = &["id", "contentType", "messageType", "@odata.type", "importance", "chatType", "membershipType"];
/// Items of a list shown (the rest are counted).
const SHAPE_ITEMS: usize = 5;

/// `v` with its words taken out (see [`shape`]); `key` is the field it is in.
fn outline(v: &Value, key: &str) -> Value {
    use serde_json::json;
    match v {
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), outline(v, k))).collect()),
        Value::Array(a) => {
            let mut items: Vec<Value> = a.iter().take(SHAPE_ITEMS).map(|x| outline(x, key)).collect();
            if a.len() > SHAPE_ITEMS {
                items.push(json!(format!("… {} more", a.len() - SHAPE_ITEMS)));
            }
            Value::Array(items)
        }
        Value::String(s) if KINDS.contains(&key) => Value::String(s.clone()),
        Value::String(s) => {
            // A card is JSON inside a string; HTML shows its tags.
            if let Ok(inner @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str::<Value>(s) {
                return json!({ "json": outline(&inner, "") });
            }
            if s.contains('<') && s.contains('>') {
                return json!({ "html": tags(s), "length": s.chars().count() });
            }
            let kind = if s.starts_with("https://") { "address" } else { "text" };
            Value::String(format!("{kind} ({} characters)", s.chars().count()))
        }
        other => other.clone(),
    }
}

/// Attributes whose values say what kind of link or element it is, not what anyone wrote.
const KIND_ATTRS: &[&str] = &["itemtype", "itemid", "itemscope", "rel", "target", "type", "contenteditable", "class"];

/// The distinct tags in `html`, each with its attributes: names only, with the values of
/// [`KIND_ATTRS`].
fn tags(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in html.split('<').skip(1) {
        let inside = piece.split('>').next().unwrap_or_default();
        let name: String = inside.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        if name.is_empty() {
            continue;
        }
        let attrs: Vec<String> = attributes(&inside[name.len()..])
            .into_iter()
            .map(|(k, v)| if KIND_ATTRS.contains(&k.as_str()) { format!("{k}={v:?}") } else { k })
            .collect();
        let tag = if attrs.is_empty() { name } else { format!("{name} [{}]", attrs.join(", ")) };
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

/// The attributes in a tag's text after its name: (name, value), quotes taken off.
fn attributes(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '-' | ':' | '_')) {
            i += 1;
        }
        if start == i {
            i += 1;
            continue;
        }
        let name: String = chars[start..i].iter().collect();
        let mut value = String::new();
        if chars.get(i) == Some(&'=') {
            i += 1;
            match chars.get(i) {
                Some(&q @ ('"' | '\'')) => {
                    i += 1;
                    while i < chars.len() && chars[i] != q {
                        value.push(chars[i]);
                        i += 1;
                    }
                    i += 1;
                }
                _ => {
                    while i < chars.len() && !chars[i].is_whitespace() {
                        value.push(chars[i]);
                        i += 1;
                    }
                }
            }
        }
        out.push((name, value));
    }
    out
}

fn get(token: &str, path: &str) -> Answer {
    let started = Utc::now();
    let (status, answer) = get_url(token, &format!("{GRAPH}{path}"));
    (status, answer, (Utc::now() - started).num_milliseconds())
}

fn get_url(token: &str, url: &str) -> (u16, Result<Value, String>) {
    let request = Request::get(url).header("Authorization", format!("Bearer {token}"));
    match fetch(&request) {
        Ok(r) => (r.status, read(&r)),
        Err(e) => (0, Err(format!("unreachable: {e}"))),
    }
}

fn read(r: &Response) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    if r.ok() {
        return Ok(v);
    }
    let code = v.pointer("/error/code").and_then(Value::as_str).unwrap_or("");
    let message = v.pointer("/error/message").and_then(Value::as_str).unwrap_or("");
    Err(format!("{code}: {message}"))
}

fn first_id(v: &Value) -> Option<String> {
    v.get("value")?.as_array()?.first()?.get("id")?.as_str().map(str::to_string)
}

fn line(what: &str, (status, answer, ms): Answer) {
    match answer {
        Ok(v) => {
            let count = v.get("value").and_then(Value::as_array).map(|a| format!("{} items, ", a.len())).unwrap_or_default();
            println!("  ok   {what:<28} {count}{ms} ms");
        }
        Err(e) => println!("  FAIL {what:<28} HTTP {status}  {e}"),
    }
}

/// A path segment, as the provider encodes it.
fn seg(id: &str) -> String {
    hallway_http::percent(id)
}

#[cfg(test)]
mod shape_tests {
    use serde_json::json;

    #[test]
    fn a_shape_keeps_names_kinds_and_tags_and_drops_what_was_written() {
        let card = json!({"title": "Quarterly secret plan", "images": [{"url": "https://example.com/p.png"}]}).to_string();
        let message = json!({"value": [{
            "id": "m1",
            "messageType": "message",
            "body": {"contentType": "html", "content": "<p>meet at <a href=\"https://example.com/x\" title=\"the secret\" itemtype=\"http://schema.example/Link\">the secret place</a></p>"},
            "attachments": [{"contentType": "application/vnd.microsoft.card.thumbnail", "content": card}],
            "from": {"user": {"displayName": "Ada Example"}}
        }]});
        let shown = super::outline(&message, "").to_string();
        for kept in
            ["m1", "messageType", "application/vnd.microsoft.card.thumbnail", "a [href, title, itemtype=", "schema.example/Link", "title", "url"]
        {
            assert!(shown.contains(kept), "{kept} in {shown}");
        }
        for gone in ["secret", "Ada Example", "example.com"] {
            assert!(!shown.contains(gone), "{gone} not in {shown}");
        }
    }
}
