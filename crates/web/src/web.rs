use std::sync::{Arc, Mutex, PoisonError};

use chrono::{DateTime, TimeZone, Utc};
use hallway_auth::{Config, Pkce, Tokens};
use hallway_graph::{GraphProvider, MicrosoftOnly};
use hallway_http::{Request, Response, Ticket, Transport};
use hallway_model::Clock;
use hallway_provider::Network;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// Where the PKCE verifier and state wait during the redirect (session storage, this tab only).
const PENDING_KEY: &str = "hallway:sign-in";

/// The browser's clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebClock;

impl Clock for WebClock {
    fn now(&self) -> DateTime<Utc> {
        // Milliseconds since the epoch; a float only because JavaScript has no other number.
        let ms = js_sys::Date::now() as i64;
        Utc.timestamp_millis_opt(ms).single().unwrap_or_default()
    }
}

type Answers = Arc<Mutex<Vec<(Ticket, Result<Response, String>)>>>;

/// HTTPS through the browser's `fetch`. Each request runs on the page's event loop; answers
/// wait for [`Transport::poll`].
#[derive(Default)]
pub struct Fetch {
    answers: Answers,
}

impl Fetch {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Transport for Fetch {
    fn send(&mut self, ticket: Ticket, request: Request) {
        let answers = self.answers.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let answer = match MicrosoftOnly.allow(request.host()) {
                Ok(()) => fetch(&request).await,
                Err(e) => Err(e.to_string()),
            };
            answers.lock().unwrap_or_else(PoisonError::into_inner).push((ticket, answer));
        });
    }

    fn poll(&mut self) -> Vec<(Ticket, Result<Response, String>)> {
        std::mem::take(&mut *self.answers.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub(crate) fn js_error(e: &wasm_bindgen::JsValue) -> String {
    e.as_string().or_else(|| js_sys::JSON::stringify(e).ok().and_then(|s| s.as_string())).unwrap_or_else(|| "the browser refused the request".into())
}

/// One request through `fetch`.
async fn fetch(request: &Request) -> Result<Response, String> {
    let window = web_sys::window().ok_or("no window")?;
    let init = web_sys::RequestInit::new();
    init.set_method(request.method.as_str());
    init.set_mode(web_sys::RequestMode::Cors);
    let headers = web_sys::Headers::new().map_err(|e| js_error(&e))?;
    for (k, v) in &request.headers {
        headers.set(k, v).map_err(|e| js_error(&e))?;
    }
    init.set_headers(&headers);
    if let Some(body) = &request.body {
        init.set_body(&js_sys::Uint8Array::from(body.as_slice()));
    }
    let req = web_sys::Request::new_with_str_and_init(&request.url, &init).map_err(|e| js_error(&e))?;
    let resp: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&req)).await.map_err(|e| js_error(&e))?.dyn_into().map_err(|e| js_error(&e))?;
    let mut out_headers = Vec::new();
    for name in ["retry-after", "content-type", "location"] {
        if let Ok(Some(v)) = resp.headers().get(name) {
            out_headers.push((name.to_string(), v));
        }
    }
    let buffer = JsFuture::from(resp.array_buffer().map_err(|e| js_error(&e))?).await.map_err(|e| js_error(&e))?;
    let body = js_sys::Uint8Array::new(&buffer).to_vec();
    Ok(Response { status: resp.status(), headers: out_headers, body })
}

/// `N` random bytes from the browser's `crypto.getRandomValues`.
fn random<const N: usize>() -> Result<[u8; N], String> {
    let crypto = web_sys::window().ok_or("no window")?.crypto().map_err(|e| js_error(&e))?;
    let mut bytes = [0u8; N];
    crypto.get_random_values_with_u8_array(&mut bytes).map_err(|e| js_error(&e))?;
    Ok(bytes)
}

/// The page's address without its query or fragment: where Microsoft sends the person back.
pub fn page_address() -> Result<String, String> {
    let location = web_sys::window().ok_or("no window")?.location();
    let origin = location.origin().map_err(|e| js_error(&e))?;
    let path = location.pathname().map_err(|e| js_error(&e))?;
    Ok(format!("{origin}{path}"))
}

/// The page's query string, without the `?`.
pub fn query() -> String {
    web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default().trim_start_matches('?').to_string()
}

/// One query parameter, decoded.
pub fn query_param(name: &str) -> Option<String> {
    let q = query();
    q.split('&')
        .filter_map(|kv| kv.split_once('=').or(Some((kv, ""))))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| js_sys::decode_uri_component(&v.replace('+', " ")).ok().and_then(|s| s.as_string()).unwrap_or_else(|| v.to_string()))
}

fn session_storage() -> Result<web_sys::Storage, String> {
    web_sys::window()
        .ok_or("no window")?
        .session_storage()
        .map_err(|e| js_error(&e))?
        .ok_or_else(|| "this browser keeps no session storage".to_string())
}

/// Send the person to Microsoft to sign in; they come back to this page with a code.
///
/// # Errors
/// When the browser can't draw random numbers, keep the verifier, or navigate.
pub fn begin_sign_in(config: &Config) -> Result<(), String> {
    let pkce = Pkce::from_random(&random::<32>()?);
    let state = hallway_auth::state_from_random(&random::<16>()?);
    let redirect = page_address()?;
    session_storage()?.set_item(PENDING_KEY, &format!("{state} {}", pkce.verifier)).map_err(|e| js_error(&e))?;
    let url = hallway_auth::authorize_url(config, &redirect, &state, &pkce);
    web_sys::window().ok_or("no window")?.location().assign(&url).map_err(|e| js_error(&e))
}

/// Whether the page was opened by Microsoft's redirect after signing in.
pub fn returning_from_sign_in() -> bool {
    let q = query();
    q.split('&').any(|kv| kv.starts_with("code=") || kv.starts_with("error="))
}

/// Finish signing in after Microsoft's redirect: check the state, trade the code for tokens and
/// take the code out of the address bar.
///
/// # Errors
/// When the sign-in was refused, the state doesn't match, or the token request fails.
pub async fn finish_sign_in(config: &Config) -> Result<Tokens, String> {
    let storage = session_storage()?;
    let pending = storage.get_item(PENDING_KEY).ok().flatten().ok_or("no sign-in was started from this tab")?;
    let _ = storage.remove_item(PENDING_KEY);
    let (state, verifier) = pending.split_once(' ').ok_or("the sign-in that was started is unreadable")?;
    let code = hallway_auth::parse_redirect(&query(), state).map_err(|e| e.to_string())?;
    // The code works once; take it out of the address so a reload doesn't try it again.
    if let Some(w) = web_sys::window()
        && let Ok(h) = w.history()
    {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&page_address()?));
    }
    let pkce = Pkce { verifier: verifier.to_string(), challenge: String::new() };
    let request = hallway_auth::code_request(config, &code, &page_address()?, &pkce);
    let response = fetch(&request).await?;
    hallway_auth::parse_tokens(&response, WebClock.now(), None).map_err(|e| e.to_string())
}

/// Microsoft Graph through `fetch`, with `tokens` kept in memory only.
pub fn graph_provider(config: Config, tokens: Tokens) -> GraphProvider {
    graph_provider_with_relay(config, tokens, None, None)
}

/// Microsoft Graph through `fetch`, optionally attached to a `hallway-relay` SSE stream.
pub fn graph_provider_with_relay(config: Config, tokens: Tokens, relay_url: Option<String>, relay_token: Option<String>) -> GraphProvider {
    let provider = GraphProvider::new(config, Some(tokens), Box::new(|_| {}), Box::new(Fetch::new()), Box::new(MicrosoftOnly), Box::new(WebClock));
    match relay_url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) {
        Some(url) => match random::<32>() {
            Ok(seed) => provider.with_relay(Box::new(crate::relay::WebRelayFeed::connect(url, relay_token)), seed),
            Err(_) => provider,
        },
        None => provider,
    }
}
