//! The MCP server (`docs/mcp.md`), on craft-mcp-server: the automation interface as tools and
//! resources, for any agent.
//!
//! Two backends answer the same methods: [`Headless`] runs a session in-process on a fixture
//! persona; [`Remote`] drives the running app through its control channel. File access is
//! confined to the automation roots the server was started with (AGENTS.md rule 18).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod roots;
mod tools;

use hallway_automation::Host;
use serde_json::Value;

pub use roots::Roots;
pub use tools::{AppTools, server};

/// Default screen size for `render` in the headless backend.
pub const HEADLESS_SIZE: (u16, u16) = (120, 32);

/// Something that answers automation methods.
pub trait Backend {
    /// Call one method.
    ///
    /// # Errors
    /// The method's error message.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String>;
    /// "headless (busy-org)", "the app on 127.0.0.1:7990".
    fn describe(&self) -> String;
    /// Replace the account with a scenario (headless only).
    ///
    /// # Errors
    /// When this backend cannot, or the scenario does not load.
    fn load(&mut self, scenario: &str) -> Result<Value, String>;
}

/// A session in this process, on a fixture persona.
pub struct Headless {
    host: Host,
}

impl Headless {
    /// # Errors
    /// When the scenario does not load.
    pub fn new(scenario: &str) -> Result<Self, String> {
        Ok(Self { host: Host::fixture(scenario)? })
    }
}

impl Backend for Headless {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        hallway_tui::answer(&mut self.host, method, &params, HEADLESS_SIZE)
    }
    fn describe(&self) -> String {
        format!("headless ({})", self.host.document)
    }
    fn load(&mut self, scenario: &str) -> Result<Value, String> {
        self.host = Host::fixture(scenario)?;
        Ok(serde_json::json!({"loaded": self.host.document}))
    }
}

/// The running app, through its control channel.
pub struct Remote {
    remote: hallway_control::Remote,
}

impl Remote {
    pub fn new(port: u16) -> Self {
        Self { remote: hallway_control::Remote::new(port) }
    }
}

impl Backend for Remote {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.remote.call(method, params)
    }
    fn describe(&self) -> String {
        format!("the running app on {}", self.remote.addr())
    }
    fn load(&mut self, _: &str) -> Result<Value, String> {
        Err("load_scenario works on the headless server only; start the app with --scenario instead".into())
    }
}
