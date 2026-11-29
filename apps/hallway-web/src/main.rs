//! hallway in the browser (docs/web.md). The page is one canvas drawn by the same egui
//! front-end as the desktop app.
//!
//! - `index.html` runs the fixture persona `busy-org`; `?scenario=new-user` picks another.
//! - `?graph` signs in to your account: the page goes to Microsoft and comes back with a code
//!   (PKCE), and Microsoft Graph answers through `fetch`. `?client=<id>&tenant=<t>` name the
//!   app registration, or the build's `HALLWAY_CLIENT_ID`.
//! - `?dark` for dark colours (the browser's preference otherwise).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(target_arch = "wasm32")]
mod page;

#[cfg(target_arch = "wasm32")]
fn main() {
    wasm_bindgen_futures::spawn_local(async {
        if let Err(e) = page::start().await {
            page::show_error(&e);
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("hallway-web runs in a browser: `cargo xtask web` builds it (docs/web.md).");
    std::process::exit(2);
}
