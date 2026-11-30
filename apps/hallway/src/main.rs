//! hallway on the desktop.
//!
//! `hallway --scenario busy-org --control 7990` runs on a fixture persona with the control
//! channel on port 7990 (docs/control-protocol.md): `hallway-cli send 7990 ui.screenshot`
//! returns a PNG of the window, and every other method works as it does in the terminal app.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use clap::Parser;
use hallway_automation::Host;
use hallway_ui_egui::{ChatApp, answer, screenshot_reply};

#[derive(Parser)]
#[command(version, about = "Hallway — Skip the maze. A fast, structured Rust client for Microsoft Teams.")]
struct Args {
    /// Fixture persona (busy-org, new-user, rtl-long-names, flaky-network) or scenario file.
    #[arg(long, default_value = "busy-org", conflicts_with = "graph")]
    scenario: String,
    /// Your real account through Microsoft Graph (sign in first: `hallway-cli login`).
    #[arg(long)]
    graph: bool,
    /// Another app registration's client id; without it, the app's own (docs/graph.md).
    #[arg(long, env = "HALLWAY_CLIENT_ID")]
    client_id: Option<String>,
    #[arg(long, env = "HALLWAY_TENANT")]
    tenant: Option<String>,
    /// Dark colours (our dark theme, unless a theme is chosen).
    #[arg(long)]
    dark: bool,
    /// Colour theme: auto, light, dark, solarized-dark, catppuccin-mocha, nord, … Kept in the
    /// settings file, like `appearance.set`.
    #[arg(long)]
    theme: Option<String>,
    /// Open the control channel, on this port or the default one (7990, or the next free one).
    #[arg(long, num_args = 0..=1, default_missing_value = "0")]
    control: Option<u16>,
    /// Use this control token instead of making one (or set HALLWAY_CONTROL_TOKEN).
    #[arg(long)]
    control_token: Option<String>,
}

struct Desktop {
    app: ChatApp,
    server: Option<hallway_control::Server>,
    settings: hallway_settings::Settings,
}

impl eframe::App for Desktop {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.logic(ctx);
        if let Some(server) = &self.server {
            for req in server.requests.try_iter() {
                req.started.store(true, Ordering::SeqCst);
                if req.method == "ui.screenshot" {
                    // Answered from the next frame, by the renderer.
                    let reply = req.reply.clone();
                    let revision = self.app.host.session.revision();
                    ctx.request_screenshot(move |image| {
                        let _ = reply.send(hallway_control::reply(screenshot_reply(&image, revision)));
                    });
                    ctx.request_repaint();
                    continue;
                }
                let mut outcome = answer(&mut self.app.host, &req.method, &req.params);
                if req.method == "ui.memory"
                    && let Ok(v) = &mut outcome
                {
                    v["textures"] = textures(ctx);
                }
                self.app.quit |= outcome.as_ref().is_ok_and(|v| v.get("quit") == Some(&serde_json::Value::Bool(true)));
                let _ = req.reply.send(hallway_control::reply(outcome));
            }
        }
        self.settings.tick(&mut self.app.host);
        self.settings.save_copy(&mut self.app.host, false);
        if self.app.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // The provider answers between frames: look again soon while it is working, and rest
        // otherwise. Input wakes the window by itself, and so does a control request.
        let soon = self.app.host.working();
        ctx.request_repaint_after(Duration::from_millis(if soon { 100 } else { 1000 }));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
    }

    fn on_exit(&mut self) {
        self.settings.save_copy(&mut self.app.host, true);
        if let Err(e) = self.settings.flush() {
            eprintln!("hallway: settings weren't saved: {e}");
        }
    }
}

/// The window's textures, largest first, with their total: what `ui.memory` adds on the desktop.
fn textures(ctx: &egui::Context) -> serde_json::Value {
    let manager = ctx.tex_manager();
    let manager = manager.read();
    let mut list: Vec<(usize, serde_json::Value)> = manager
        .allocated()
        .map(|(_, meta)| {
            let bytes = meta.bytes_used();
            (bytes, serde_json::json!({"name": meta.name, "size": meta.size, "bytes": bytes}))
        })
        .collect();
    list.sort_by_key(|t| std::cmp::Reverse(t.0));
    let total: usize = list.iter().map(|t| t.0).sum();
    serde_json::json!({"count": list.len(), "bytes": total, "list": list.into_iter().map(|t| t.1).collect::<Vec<_>>()})
}

fn main() {
    if let Err(e) = run(Args::parse()) {
        eprintln!("hallway: {e}");
        std::process::exit(1);
    }
}

/// Ask the operating system's native file chooser for one or more files to stage in the composer.
fn pick_files() -> Vec<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let script = r#"set chosen to choose file with prompt "Attach files" with multiple selections allowed
set out to ""
repeat with f in chosen
    set out to out & POSIX path of f & linefeed
end repeat
return out"#;
        let Ok(out) = std::process::Command::new("osascript").args(["-e", script]).output() else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        return String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(std::path::PathBuf::from).collect();
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) =
            std::process::Command::new("zenity").args(["--file-selection", "--multiple", "--separator=\n", "--title=Attach files"]).output()
            && out.status.success()
        {
            return String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(std::path::PathBuf::from).collect();
        }
        if let Ok(out) = std::process::Command::new("kdialog").args(["--getopenfilename", ".", "--multiple", "--separate-output"]).output()
            && out.status.success()
        {
            return String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(std::path::PathBuf::from).collect();
        }
        Vec::new()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

fn graph_host(client_id: Option<String>, tenant: Option<String>) -> Result<Host, String> {
    let config = hallway_auth::Config::resolve(client_id, tenant)?;
    let provider = hallway_net::with_web_previews(hallway_net::graph_provider(config)?);
    let session = hallway_engine::Session::new(hallway_net::SystemClock);
    let mut host = Host::new(session, Box::new(provider), "graph");
    host.local_files = true;
    host.settle();
    Ok(host)
}

fn run(args: Args) -> Result<(), String> {
    let graph = args.graph;
    let host = if args.graph {
        graph_host(args.client_id, args.tenant)?
    } else {
        {
            let mut h = Host::fixture(&args.scenario)?;
            h.local_files = true;
            h
        }
    };
    // The window, once it exists: a control request wakes it, so it needn't look every frame.
    let window: Arc<OnceLock<egui::Context>> = Arc::default();
    let server = match args.control {
        Some(port) => {
            let w = window.clone();
            let wake = move || {
                if let Some(ctx) = w.get() {
                    ctx.request_repaint();
                }
            };
            let s = hallway_control::start((port != 0).then_some(port), args.control_token, wake).map_err(|e| format!("control channel: {e}"))?;
            match &s.token_path {
                Some(p) => eprintln!("hallway: control channel on 127.0.0.1:{}; token in {}", s.port, p.display()),
                None => eprintln!("hallway: control channel on 127.0.0.1:{} (token you chose)", s.port),
            }
            Some(s)
        }
        None => None,
    };
    let (mut settings, problems) = hallway_settings::Settings::open();
    let mut host = host;
    settings.apply(&mut host);
    if graph {
        // What the account showed last time, until Microsoft Graph answers (or offline).
        settings.restore_saved(&mut host);
    } else {
        settings.keep_saved_in(None);
    }
    if let Some(p) = problems.first() {
        let _ = host.execute("notice.show", &serde_json::json!({"text": p}));
    }
    if let Some(t) = &args.theme {
        host.execute("appearance.set", &serde_json::json!({"theme": t}))?;
    }
    let mut app = ChatApp::new(host);
    app.dark = args.dark;
    app.follow_system = !args.dark;
    app.macos_titlebar = cfg!(target_os = "macos");
    app.set_file_picker(pick_files);
    // The desktop's notifications, or why there are none (macOS and Windows need the installed app).
    app.set_notifier(hallway_notify::native());
    let viewport = egui::ViewportBuilder::default()
        .with_title("Hallway")
        .with_icon(hallway_ui_egui::app_icon())
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([480.0, 360.0]);
    #[cfg(target_os = "macos")]
    let viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false);
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };
    eframe::run_native(
        "Hallway",
        options,
        Box::new(move |cc| {
            // Before the first frame, so the installed fonts start indexing at once.
            hallway_ui_egui::fonts::install(&cc.egui_ctx, hallway_ui_egui::fonts::Installed::Background);
            let _ = window.set(cc.egui_ctx.clone());
            Ok(Box::new(Desktop { app, server, settings }))
        }),
    )
    .map_err(|e| e.to_string())
}
