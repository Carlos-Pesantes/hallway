//! The sign-in flows: synchronous for the CLI, and cancellable background handles for the
//! desktop and terminal apps so the UI stays responsive while waiting on Microsoft.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use chrono::Utc;
use hallway_auth::{
    AuthError, Config, DeviceCode, Pkce, Tokens, authorize_url_with_prompt, code_request, device_code_request, device_token_request,
    parse_device_code, parse_redirect, parse_tokens, state_from_random,
};

use hallway_http::parse_form;

use crate::{fetch, random32};

/// How long the browser flow waits for the person.
const BROWSER_WAIT: chrono::Duration = chrono::Duration::minutes(5);

/// Open an `https://` URL in the operating system's default browser without invoking a shell.
pub fn open_browser(url: &str) {
    let mut cmd = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    let _ = cmd.arg(url).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

/// Progress updates emitted by a background [`SignInHandle`].
#[derive(Clone, Debug)]
pub enum SignInUpdate {
    /// Browser flow started; this URL was handed to the OS browser (and can be copied manually).
    BrowserUrl(String),
    /// Device code flow started; show this code and verification URL to the person.
    DeviceCode(DeviceCode),
    /// Sign-in completed and produced fresh tokens.
    Succeeded(Tokens),
    /// Sign-in failed with a user-facing explanation.
    Failed(String),
    /// Sign-in was cancelled by the user before completing.
    Cancelled,
}

/// A cancellable background sign-in task for the desktop and terminal apps.
pub struct SignInHandle {
    cancel: Arc<AtomicBool>,
    updates: Receiver<SignInUpdate>,
}

impl SignInHandle {
    /// Start browser PKCE sign-in on a background thread and open the system browser.
    pub fn start_browser(config: Config, select_account: bool) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let outcome = run_browser(&config, select_account, Some(&flag), |url| {
                open_browser(url);
                let _ = tx.send(SignInUpdate::BrowserUrl(url.to_string()));
            });
            let msg = match outcome {
                Ok(tokens) => SignInUpdate::Succeeded(tokens),
                Err(_) if flag.load(Ordering::Relaxed) => SignInUpdate::Cancelled,
                Err(e) => SignInUpdate::Failed(e),
            };
            let _ = tx.send(msg);
        });
        Self { cancel, updates: rx }
    }

    /// Start RFC 8628 device-code sign-in on a background thread.
    pub fn start_device_code(config: Config) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let outcome = run_device_code(&config, Some(&flag), |code| {
                let _ = tx.send(SignInUpdate::DeviceCode(code.clone()));
            });
            let msg = match outcome {
                Ok(tokens) => SignInUpdate::Succeeded(tokens),
                Err(_) if flag.load(Ordering::Relaxed) => SignInUpdate::Cancelled,
                Err(e) => SignInUpdate::Failed(e),
            };
            let _ = tx.send(msg);
        });
        Self { cancel, updates: rx }
    }

    /// Ask the background sign-in thread to stop waiting.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Drain any updates that arrived since the last tick.
    pub fn poll(&self) -> Vec<SignInUpdate> {
        self.updates.try_iter().collect()
    }
}

impl Drop for SignInHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// What a sign-in flow tells the person along the way.
pub trait SignIn {
    /// Show the device code and where to enter it.
    fn show_code(&mut self, code: &DeviceCode);
    /// Open (or show) the sign-in page.
    fn open(&mut self, url: &str);
}

/// Sign in with a code entered on another device or browser (RFC 8628).
///
/// # Errors
/// Why it did not work: declined, expired, or the network.
pub fn sign_in_device_code(config: &Config, ui: &mut dyn SignIn) -> Result<Tokens, String> {
    run_device_code(config, None, |code| ui.show_code(code))
}

fn run_device_code(config: &Config, cancel: Option<&AtomicBool>, mut on_code: impl FnMut(&DeviceCode)) -> Result<Tokens, String> {
    let cancelled = || cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    let answer = fetch(&device_code_request(config))?;
    let code = parse_device_code(&answer).map_err(|e| e.to_string())?;
    on_code(&code);
    let deadline = Utc::now() + chrono::Duration::seconds(i64::try_from(code.expires_in).unwrap_or(900));
    let mut interval = Duration::from_secs(code.interval.max(1));
    while Utc::now() < deadline {
        // Sleep in small slices so cancellation responds promptly.
        let mut waited = Duration::ZERO;
        while waited < interval {
            if cancelled() {
                return Err("sign-in cancelled".into());
            }
            let step = Duration::from_millis(150).min(interval - waited);
            std::thread::sleep(step);
            waited += step;
        }
        if cancelled() {
            return Err("sign-in cancelled".into());
        }
        let answer = fetch(&device_token_request(config, &code.device_code))?;
        match parse_tokens(&answer, Utc::now(), None) {
            Ok(t) => return Ok(t),
            Err(AuthError::Pending) => {}
            Err(AuthError::SlowDown) => interval += Duration::from_secs(5),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(AuthError::Expired.to_string())
}

/// Sign in in the browser, with the answer coming back to a loopback address on this machine
/// (authorization code with PKCE). The app registration needs the redirect URI
/// `http://localhost` (any port matches it).
///
/// # Errors
/// Why it did not work.
pub fn sign_in_browser(config: &Config, ui: &mut dyn SignIn) -> Result<Tokens, String> {
    run_browser(config, false, None, |url| ui.open(url))
}

fn run_browser(config: &Config, select_account: bool, cancel: Option<&AtomicBool>, mut on_url: impl FnMut(&str)) -> Result<Tokens, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("can't listen for the sign-in answer: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://localhost:{port}");
    let pkce = Pkce::from_random(&random32()?);
    let mut s = [0u8; 16];
    s.copy_from_slice(&random32()?[..16]);
    let state = state_from_random(&s);
    let prompt = select_account.then_some("select_account");
    on_url(&authorize_url_with_prompt(config, &redirect, &state, &pkce, prompt));
    let (stream, query) = wait_for_redirect(&listener, &state, cancel)?;
    // The browser hears how it ended only once it has: a refusal or a failed exchange is not
    // "signed in".
    let outcome = parse_redirect(&query, &state)
        .map_err(|e| e.to_string())
        .and_then(|code| fetch(&code_request(config, &code, &redirect, &pkce)))
        .and_then(|answer| parse_tokens(&answer, Utc::now(), None).map_err(|e| e.to_string()));
    let _ = match &outcome {
        Ok(_) => respond(&stream, "200 OK", "Signed in. You can close this tab and go back to Hallway."),
        Err(e) => respond(&stream, "400 Bad Request", &format!("Sign-in failed: {}. You can close this tab.", html_escape(e))),
    };
    outcome
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The first request to the loopback address that is the sign-in answer (it carries this
/// request's `state`, or an error), with its query string. Anything else is turned away and the
/// wait goes on, so a stray local request cannot end the sign-in.
fn wait_for_redirect(listener: &TcpListener, state: &str, cancel: Option<&AtomicBool>) -> Result<(std::net::TcpStream, String), String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Utc::now() + BROWSER_WAIT;
    while Utc::now() < deadline {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err("sign-in cancelled".into());
        }
        let (stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(|e| e.to_string())?;
        let mut line = String::new();
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        // Only the request line matters; it is short.
        let _ = reader.by_ref().take(8192).read_line(&mut line);
        let target = line.split_whitespace().nth(1).unwrap_or_default();
        let Some((_, query)) = target.split_once('?') else {
            let _ = respond(&stream, "404 Not Found", "Nothing here.");
            continue;
        };
        let pairs = parse_form(query);
        let ours = pairs.iter().any(|(k, v)| k == "state" && v == state) || pairs.iter().any(|(k, _)| k == "error");
        if !ours {
            let _ = respond(&stream, "400 Bad Request", "Not a sign-in answer for Hallway.");
            continue;
        }
        return Ok((stream, query.to_string()));
    }
    Err("the sign-in page did not answer in time; try again or use device code".into())
}

fn respond(mut stream: &std::net::TcpStream, status: &str, text: &str) -> std::io::Result<()> {
    let body = format!("<!doctype html><meta charset=utf-8><title>Hallway</title><p>{text}</p>");
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}
