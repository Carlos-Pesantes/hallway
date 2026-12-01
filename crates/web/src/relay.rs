//! Browser SSE client for `hallway-relay` over `fetch()` + `ReadableStream`.
//!
//! Using `fetch()` instead of `EventSource` allows standard `Authorization: Bearer` and
//! `Last-Event-ID` headers across CORS origins without putting secrets in query strings.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hallway_graph::{RelayFeed, RelayInput};
use hallway_relay_protocol::{CreateChannelResponse, ResyncPayload, SseParser};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use crate::web::js_error;

/// Browser background SSE client implementing [`RelayFeed`].
pub struct WebRelayFeed {
    inbox: Arc<Mutex<Vec<RelayInput>>>,
    stop: Arc<AtomicBool>,
}

impl WebRelayFeed {
    pub fn connect(url: String, token: Option<String>) -> Self {
        let inbox = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let tx = Arc::clone(&inbox);
        let flag = Arc::clone(&stop);
        wasm_bindgen_futures::spawn_local(async move {
            run_web_relay(url, token, tx, flag).await;
        });
        Self { inbox, stop }
    }
}

impl Drop for WebRelayFeed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl RelayFeed for WebRelayFeed {
    fn poll(&mut self) -> Vec<RelayInput> {
        std::mem::take(&mut *self.inbox.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn push(inbox: &Arc<Mutex<Vec<RelayInput>>>, input: RelayInput) {
    inbox.lock().unwrap_or_else(PoisonError::into_inner).push(input);
}

async fn run_web_relay(raw_url: String, token: Option<String>, inbox: Arc<Mutex<Vec<RelayInput>>>, stop: Arc<AtomicBool>) {
    let base_url = raw_url.trim().trim_end_matches('/').to_string();
    if !base_url.starts_with("https://") && !base_url.starts_with("http://localhost") && !base_url.starts_with("http://127.0.0.1") {
        push(&inbox, RelayInput::Reconnecting { reason: "relay URL must start with https://".into() });
        push(&inbox, RelayInput::Disconnected);
        return;
    }

    let mut backoff_ms: i32 = 1000;
    let mut channel: Option<CreateChannelResponse> = None;
    let mut last_event_id: Option<String> = None;

    while !stop.load(Ordering::Relaxed) {
        let active = match channel.as_ref() {
            Some(c) => c.clone(),
            None => match register_channel(&base_url, token.as_deref()).await {
                Ok(created) => {
                    last_event_id = None;
                    push(&inbox, RelayInput::Ready { hook_url: created.hook_url.clone() });
                    channel = Some(created.clone());
                    created
                }
                Err(reason) => {
                    push(&inbox, RelayInput::Reconnecting { reason });
                    sleep_ms(backoff_ms).await;
                    backoff_ms = (backoff_ms * 2).min(30_000);
                    continue;
                }
            },
        };

        let stream_url = if active.stream_url.starts_with("http://") || active.stream_url.starts_with("https://") {
            active.stream_url.clone()
        } else {
            format!("{base_url}{}", active.stream_url)
        };

        match stream_once(&stream_url, &active.stream_token, last_event_id.as_deref(), &inbox, &stop).await {
            WebStreamOutcome::Stopped => break,
            WebStreamOutcome::Reconnect => {
                backoff_ms = 1000;
            }
            WebStreamOutcome::ChannelGone(reason) => {
                channel = None;
                last_event_id = None;
                push(&inbox, RelayInput::Reconnecting { reason });
                sleep_ms(backoff_ms).await;
                backoff_ms = (backoff_ms * 2).min(30_000);
            }
            WebStreamOutcome::Error { reason, seen_id } => {
                if let Some(id) = seen_id {
                    last_event_id = Some(id);
                }
                push(&inbox, RelayInput::Reconnecting { reason });
                sleep_ms(backoff_ms).await;
                backoff_ms = (backoff_ms * 2).min(30_000);
            }
        }
    }

    push(&inbox, RelayInput::Disconnected);
}

async fn register_channel(base_url: &str, token: Option<&str>) -> Result<CreateChannelResponse, String> {
    let window = web_sys::window().ok_or("no window")?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_mode(web_sys::RequestMode::Cors);
    let headers = web_sys::Headers::new().map_err(|e| js_error(&e))?;
    headers.set("Content-Type", "application/json").map_err(|e| js_error(&e))?;
    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        headers.set("Authorization", &format!("Bearer {tok}")).map_err(|e| js_error(&e))?;
    }
    init.set_headers(&headers);
    init.set_body(&js_sys::Uint8Array::from(b"{}".as_slice()));
    let req = web_sys::Request::new_with_str_and_init(&format!("{base_url}/v1/channels"), &init).map_err(|e| js_error(&e))?;
    let resp: web_sys::Response =
        JsFuture::from(window.fetch_with_request(&req)).await.map_err(|e| js_error(&e))?.dyn_into().map_err(|e| js_error(&e))?;
    let status = resp.status();
    if status == 401 || status == 403 {
        return Err("relay rejected bearer token".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!("relay returned HTTP {status}"));
    }
    let buf = JsFuture::from(resp.array_buffer().map_err(|e| js_error(&e))?).await.map_err(|e| js_error(&e))?;
    let bytes = js_sys::Uint8Array::new(&buf).to_vec();
    serde_json::from_slice(&bytes).map_err(|e| format!("unexpected relay answer: {e}"))
}

enum WebStreamOutcome {
    Stopped,
    Reconnect,
    ChannelGone(String),
    Error { reason: String, seen_id: Option<String> },
}

async fn stream_once(
    stream_url: &str,
    stream_token: &str,
    last_event_id: Option<&str>,
    inbox: &Arc<Mutex<Vec<RelayInput>>>,
    stop: &Arc<AtomicBool>,
) -> WebStreamOutcome {
    let Some(window) = web_sys::window() else {
        return WebStreamOutcome::Stopped;
    };
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_mode(web_sys::RequestMode::Cors);
    let Ok(headers) = web_sys::Headers::new() else {
        return WebStreamOutcome::Error { reason: "failed to construct headers".into(), seen_id: last_event_id.map(str::to_string) };
    };
    let _ = headers.set("Authorization", &format!("Bearer {stream_token}"));
    let _ = headers.set("Accept", "text/event-stream");
    if let Some(id) = last_event_id {
        let _ = headers.set("Last-Event-ID", id);
    }
    init.set_headers(&headers);
    let Ok(req) = web_sys::Request::new_with_str_and_init(stream_url, &init) else {
        return WebStreamOutcome::Error { reason: "invalid relay stream URL".into(), seen_id: last_event_id.map(str::to_string) };
    };
    let resp_val = match JsFuture::from(window.fetch_with_request(&req)).await {
        Ok(v) => v,
        Err(e) => return WebStreamOutcome::Error { reason: js_error(&e), seen_id: last_event_id.map(str::to_string) },
    };
    let Ok(resp) = resp_val.dyn_into::<web_sys::Response>() else {
        return WebStreamOutcome::Error { reason: "unexpected fetch response".into(), seen_id: last_event_id.map(str::to_string) };
    };
    let status = resp.status();
    if status == 404 || status == 401 {
        return WebStreamOutcome::ChannelGone(format!("relay channel expired (HTTP {status})"));
    }
    if !(200..300).contains(&status) {
        return WebStreamOutcome::Error { reason: format!("relay stream HTTP {status}"), seen_id: last_event_id.map(str::to_string) };
    }
    let Some(body) = resp.body() else {
        return WebStreamOutcome::Error { reason: "relay stream had no body".into(), seen_id: last_event_id.map(str::to_string) };
    };
    let Ok(reader) = body.get_reader().dyn_into::<web_sys::ReadableStreamDefaultReader>() else {
        return WebStreamOutcome::Error { reason: "readable stream reader unavailable".into(), seen_id: last_event_id.map(str::to_string) };
    };

    let mut parser = SseParser::default();
    let mut seen_id = last_event_id.map(str::to_string);
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = reader.cancel();
            return WebStreamOutcome::Stopped;
        }
        let chunk_val = match JsFuture::from(reader.read()).await {
            Ok(v) => v,
            Err(e) => return WebStreamOutcome::Error { reason: js_error(&e), seen_id },
        };
        let done = js_sys::Reflect::get(&chunk_val, &wasm_bindgen::JsValue::from_str("done")).ok().and_then(|v| v.as_bool()).unwrap_or(true);
        if done {
            return WebStreamOutcome::Error { reason: "relay closed SSE stream".into(), seen_id };
        }
        let Ok(value) = js_sys::Reflect::get(&chunk_val, &wasm_bindgen::JsValue::from_str("value")) else {
            continue;
        };
        let bytes = js_sys::Uint8Array::new(&value).to_vec();
        let frames = match parser.feed(&bytes) {
            Ok(f) => f,
            Err(e) => return WebStreamOutcome::Error { reason: e.to_string(), seen_id },
        };
        for frame in frames {
            if let Some(id) = frame.id {
                seen_id = Some(id);
            }
            match frame.event.as_deref().unwrap_or("notification") {
                "notification" => push(inbox, RelayInput::Notification { payload: frame.data }),
                "resync" => {
                    let reason = serde_json::from_str::<ResyncPayload>(&frame.data).map(|r| r.reason).unwrap_or_else(|_| "resync".into());
                    push(inbox, RelayInput::Resync { reason });
                }
                "reconnect" => return WebStreamOutcome::Reconnect,
                _ => {}
            }
        }
    }
}

async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = JsFuture::from(promise).await;
}
