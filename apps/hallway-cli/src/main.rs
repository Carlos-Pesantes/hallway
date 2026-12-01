//! hallway-cli: everything without a window (docs/cli.md).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod check;
mod gallery;
mod journeys;
mod shots;

use std::io::{BufReader, stdin, stdout};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use hallway_automation::{Host, run_script};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(version, about = "Headless Hallway CLI")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Every command with its shortcut and parameters.
    Commands {
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Run commands on a scenario and print the result.
    Run {
        /// Persona or scenario file.
        #[arg(long, default_value = "busy-org")]
        scenario: String,
        /// A step: `id`, `id={json}` or `id {json}`. Repeatable; runs before --script.
        #[arg(long = "cmd")]
        cmds: Vec<String>,
        /// A file of steps, one per line (journal JSON lines work too).
        #[arg(long)]
        script: Option<PathBuf>,
        /// What to print at the end.
        #[arg(long, value_enum, default_value = "screen")]
        print: Print,
        #[arg(long, default_value_t = 120)]
        width: u16,
        #[arg(long, default_value_t = 32)]
        height: u16,
    },
    /// One control-channel request to the running app (hallway-tui --control PORT).
    Send {
        port: u16,
        method: String,
        /// Parameters as JSON.
        params: Option<String>,
    },
    /// MCP server on stdio; headless by default, or bridged to the running app.
    Mcp {
        /// Drive the app listening on this control port instead of a headless session.
        #[arg(long)]
        connect: Option<u16>,
        #[arg(long, default_value = "busy-org")]
        scenario: String,
        /// The only folder tools may read files from.
        #[arg(long)]
        automation_read_root: Option<PathBuf>,
        /// The only folder tools may write files to.
        #[arg(long)]
        automation_write_root: Option<PathBuf>,
    },
    /// Render every persona in its main states to text (and the view JSON) for review.
    Shots {
        #[arg(long, default_value = "out/shots")]
        out: PathBuf,
    },
    /// Build an HTML contact sheet from a shots folder.
    Gallery {
        #[arg(long = "in", default_value = "out/shots")]
        input: PathBuf,
        #[arg(long, default_value = "out/gallery.html")]
        out: PathBuf,
    },
    /// Run the journeys and report actions per task against their budgets.
    Metrics {
        #[arg(long, default_value = "journeys")]
        journeys: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Sign in to your Microsoft work or school account; tokens go to the OS keychain.
    Login {
        /// Sign in with a code on another device or browser instead of opening this one.
        #[arg(long)]
        device_code: bool,
        /// Also allow editing and deleting your own messages in channels. Only once an
        /// administrator has consented to ChannelMessage.ReadWrite: asking for it before that
        /// makes Microsoft refuse the whole sign-in.
        #[arg(long)]
        channel_edits: bool,
        #[command(flatten)]
        account: Account,
    },
    /// Forget the saved sign-in.
    Logout {
        #[command(flatten)]
        account: Account,
    },
    /// Whether a sign-in is saved, and until when its access lasts (no secrets shown).
    Status {
        #[command(flatten)]
        account: Account,
    },
    /// What Microsoft Graph answers to the requests the apps make: statuses and counts, no content.
    Check {
        #[command(flatten)]
        account: Account,
    },
    /// The shape of what Microsoft Graph answers to one GET (field names, types, attachment kinds,
    /// HTML tag names), without what anyone wrote: to see where something is kept.
    Shape {
        /// A Graph path under /v1.0, like '/chats/{id}/messages?$top=3'.
        path: String,
        /// Ask Graph's preview API (/beta) instead, to compare.
        #[arg(long)]
        beta: bool,
        #[command(flatten)]
        account: Account,
    },
    /// Check a provider plug-in against the provider protocol.
    Provider {
        #[command(subcommand)]
        action: ProviderCmd,
    },
}

/// Which app registration, tenant, and profile to sign in with.
#[derive(clap::Args)]
struct Account {
    /// Account profile id from config.toml (defaults to the active profile).
    #[arg(long, env = "HALLWAY_PROFILE")]
    profile: Option<String>,
    /// Another app registration's client id; without it, the profile's or Hallway's built-in one (docs/graph.md).
    #[arg(long, env = "HALLWAY_CLIENT_ID")]
    client_id: Option<String>,
    /// Tenant id or domain; `organizations` by default.
    #[arg(long, env = "HALLWAY_TENANT")]
    tenant: Option<String>,
}

impl Account {
    fn resolve(self) -> Result<(String, hallway_auth::Config, bool), String> {
        let (settings, _) = hallway_settings::Settings::open();
        let accounts = settings.accounts();
        let chosen = self.profile.as_deref().and_then(|id| accounts.profiles.iter().find(|p| p.id == id)).or_else(|| accounts.active_profile());
        let profile_id = self.profile.or_else(|| chosen.map(|p| p.id.clone())).unwrap_or_else(|| "default".into());
        let client_id = self.client_id.or_else(|| chosen.and_then(|p| p.client_id.clone()));
        let tenant = self.tenant.or_else(|| chosen.and_then(|p| p.tenant.clone()));
        let channel_edits = chosen.is_some_and(|p| p.channel_edits);
        let config = hallway_auth::Config::resolve(client_id, tenant)?;
        Ok((profile_id, config, channel_edits))
    }
}

/// Tells the person what to do during sign-in, on stderr.
struct Terminal;

impl hallway_net::SignIn for Terminal {
    fn show_code(&mut self, code: &hallway_auth::DeviceCode) {
        if code.message.is_empty() {
            eprintln!("Go to {} and enter the code {}", code.verification_uri, code.user_code);
        } else {
            eprintln!("{}", code.message);
        }
    }

    fn open(&mut self, url: &str) {
        eprintln!("Opening your browser to sign in. If it does not open, visit:\n{url}");
        hallway_net::open_browser(url);
    }
}

#[derive(Subcommand)]
enum ProviderCmd {
    /// Run the conformance checks against a plug-in executable.
    Check { exe: PathBuf },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Print {
    Screen,
    Inspect,
    Journal,
    None,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hallway-cli: {e}");
            ExitCode::FAILURE
        }
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Cmd::Commands { search, json } => {
            let mut host = Host::fixture("new-user")?;
            // The default keys: the headless host reads no settings file.
            let list = hallway_automation::dispatch(&mut host, "engine.commands", &serde_json::json!({"search": search}))?;
            if json {
                println!("{}", pretty(&list));
            } else {
                for c in list.as_array().into_iter().flatten() {
                    let keys: Vec<&str> = c["keys"].as_array().into_iter().flatten().filter_map(serde_json::Value::as_str).collect();
                    println!("{:<24} {:<24} {}", c["id"].as_str().unwrap_or(""), keys.join(", "), c["label"].as_str().unwrap_or(""));
                }
            }
            Ok(())
        }
        Cmd::Run { scenario, cmds, script, print, width, height } => {
            let mut host = Host::fixture(&scenario)?;
            let mut steps = cmds.join("\n");
            if let Some(path) = script {
                steps.push('\n');
                steps.push_str(&std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?);
            }
            for r in run_script(&mut host, &steps)? {
                if !r.is_null() && !matches!(print, Print::None) {
                    eprintln!("{r}");
                }
            }
            match print {
                Print::Screen => print!("{}", hallway_tui::render_text(&host.session.view(), width, height)),
                Print::Inspect => println!("{}", pretty(&host.session.inspect())),
                Print::Journal => {
                    for e in host.session.journal(false) {
                        println!("{}", json!({"command": e.command, "params": e.params}));
                    }
                }
                Print::None => {}
            }
            Ok(())
        }
        Cmd::Send { port, method, params } => {
            let params: Value = match params {
                Some(p) => serde_json::from_str(&p).map_err(|e| format!("params are not JSON: {e}"))?,
                None => json!({}),
            };
            let mut remote = hallway_control::Remote::new(port);
            let result = remote.call(&method, params)?;
            match result.get("text").and_then(Value::as_str) {
                Some(text) if method == "ui.render" => print!("{text}"),
                _ => println!("{}", pretty(&result)),
            }
            Ok(())
        }
        Cmd::Mcp { connect, scenario, automation_read_root, automation_write_root } => {
            let (Some(read), Some(write)) = (automation_read_root, automation_write_root) else {
                return Err(
                    "mcp needs --automation-read-root DIR and --automation-write-root DIR: tools read and write files only inside them".into()
                );
            };
            // The write root may not exist yet on a fresh checkout (out/ is gitignored).
            std::fs::create_dir_all(&write).map_err(|e| format!("{}: {e}", write.display()))?;
            let roots = hallway_mcp::Roots::new(&read, &write)?;
            let io = |e: std::io::Error| e.to_string();
            match connect {
                Some(port) => hallway_mcp::server(hallway_mcp::Remote::new(port), roots).serve(BufReader::new(stdin()), stdout()).map_err(io),
                None => {
                    let backend = hallway_mcp::Headless::new(&scenario)?;
                    hallway_mcp::server(backend, roots).serve(BufReader::new(stdin()), stdout()).map_err(io)
                }
            }
        }
        Cmd::Shots { out } => {
            let written = shots::write_all(&out)?;
            eprintln!("wrote {written} shots to {}", out.display());
            Ok(())
        }
        Cmd::Gallery { input, out } => {
            let n = gallery::build(&input, &out)?;
            eprintln!("gallery of {n} shots: {}", out.display());
            Ok(())
        }
        Cmd::Metrics { journeys, json } => {
            let results = journeys::run_dir(&journeys)?;
            if json {
                println!("{}", pretty(&serde_json::to_value(&results).map_err(|e| e.to_string())?));
            } else {
                println!("{:<40} {:>7} {:>7}  result", "journey", "actions", "budget");
                for r in &results {
                    println!(
                        "{:<40} {:>7} {:>7}  {}",
                        r.name,
                        r.actions,
                        r.budget,
                        if r.passed() { "ok".to_string() } else { r.failure.clone().unwrap_or_else(|| "over budget".into()) }
                    );
                }
            }
            if results.iter().all(journeys::Outcome::passed) { Ok(()) } else { Err("some journeys failed or went over budget".into()) }
        }
        Cmd::Login { device_code, channel_edits, account } => {
            let (profile_id, base_config, profile_edits) = account.resolve()?;
            let config = if channel_edits || profile_edits { base_config.with_channel_edits() } else { base_config };
            let keychain = hallway_net::Keychain::for_profile(&profile_id, &config);
            let tokens = if device_code {
                hallway_net::sign_in_device_code(&config, &mut Terminal)?
            } else {
                hallway_net::sign_in_browser(&config, &mut Terminal)?
            };
            keychain.save(&tokens).map_err(|e| format!("signed in, but the sign-in could not be kept: {e}"))?;
            eprintln!("Signed in (profile `{profile_id}`). Run `hallway` or `hallway-tui` to open your account.");
            Ok(())
        }
        Cmd::Logout { account } => {
            let (profile_id, config, _) = account.resolve()?;
            hallway_net::Keychain::for_profile(&profile_id, &config).forget()?;
            // The saved copies hold messages: they go with the sign-in.
            if let Some(dir) = hallway_settings::saved::folder() {
                hallway_settings::saved::forget(&dir)?;
            }
            eprintln!("Signed out on this computer (profile `{profile_id}`); saved copies deleted.");
            Ok(())
        }
        Cmd::Status { account } => {
            let (profile_id, config, _) = account.resolve()?;
            match hallway_net::Keychain::for_profile(&profile_id, &config).load()? {
                Some(t) => println!(
                    "signed in (profile {profile_id}, client {}, tenant {}); access until {}, {}",
                    config.client_id,
                    config.tenant,
                    t.expires_at.to_rfc3339(),
                    if t.refresh_token.is_some() { "renews by itself" } else { "sign in again after that" }
                ),
                None => println!("not signed in (profile {profile_id}, client {}, tenant {})", config.client_id, config.tenant),
            }
            Ok(())
        }
        Cmd::Check { account } => {
            let (_, config, _) = account.resolve()?;
            check::run(&config)
        }
        Cmd::Shape { path, beta, account } => {
            let (_, config, _) = account.resolve()?;
            check::shape(&config, &path, beta)
        }
        Cmd::Provider { action: ProviderCmd::Check { exe } } => Err(format!(
            "provider plug-ins are not supported yet: the provider protocol over IPC arrives with provider contract v1 (ROADMAP.md, phase 5); {} was not run",
            exe.display()
        )),
    }
}
