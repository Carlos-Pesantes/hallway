//! The Microsoft Graph provider.
//!
//! [`GraphProvider`] answers the provider contract through Graph v1.0's documented API: who is
//! signed in, their teams and channels, their chats, messages and replies, sending, reactions,
//! read state for chats, and presence. It never opens a socket: requests go through a
//! [`hallway_http::Transport`], so the same code runs on the desktop, in the browser and
//! in tests (`Scripted`). Every host it contacts is checked with the provider's
//! [`hallway_provider::Network`] first.
//!
//! What Graph does not document is not here: typing, read receipts, the activity feed and
//! calls belong to plug-ins (docs/provider-protocol.md). docs/graph.md lists the endpoints,
//! the permissions and what each is for.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod body;
pub mod cards;
pub mod map;
pub mod previews;
mod provider;
pub mod search;
pub mod wire;

pub use provider::{GRAPH, GraphProvider, RelayFeed, RelayInput, RelayStatus, TokenSink, capabilities};

use hallway_provider::{Network, NetworkDenied};

/// Lets requests reach Microsoft's sign-in and Graph hosts, and the file hosts Graph sends
/// downloads to; nothing else.
#[derive(Clone, Copy, Debug, Default)]
pub struct MicrosoftOnly;

/// The hosts that get the signed-in person's token: Graph and sign-in. [`MicrosoftOnly`] allows
/// these and [`file_host`]s.
pub const ALLOWED_HOSTS: &[&str] = &["graph.microsoft.com", "login.microsoftonline.com"];

/// Domains whose hosts serve the downloads Graph redirects to (OneDrive and SharePoint files,
/// their previews): reached only by following Graph's redirect, with no token, since the address
/// carries its own short-lived permission.
const FILE_DOMAINS: &[&str] = &[".sharepoint.com", ".sharepoint.us", ".svc.ms", ".1drv.com", ".livefilestore.com"];

/// Whether `host` is one of Microsoft's file hosts ([`FILE_DOMAINS`]): a name of letters, digits,
/// dots and dashes under one of them.
pub fn file_host(host: &str) -> bool {
    let plain = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    plain && FILE_DOMAINS.iter().any(|d| host.strip_suffix(d).is_some_and(|label| !label.is_empty() && !label.ends_with('.')))
}

impl Network for MicrosoftOnly {
    fn allow(&self, host: &str) -> Result<(), NetworkDenied> {
        if ALLOWED_HOSTS.contains(&host) || file_host(host) {
            Ok(())
        } else {
            Err(NetworkDenied(format!("{host} is not a Microsoft sign-in, Graph or file host")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MicrosoftOnly, Network, file_host};

    #[test]
    fn only_microsoft_hosts_are_reachable() {
        assert!(MicrosoftOnly.allow("graph.microsoft.com").is_ok());
        assert!(MicrosoftOnly.allow("login.microsoftonline.com").is_ok());
        assert!(MicrosoftOnly.allow("contoso-my.sharepoint.com").is_ok() && MicrosoftOnly.allow("eastus1-mediap.svc.ms").is_ok());
        for h in ["graph.microsoft.com.evil.example", "localhost", "", "example.com", "sharepoint.com.evil.example", "evil.example/.svc.ms"] {
            assert!(MicrosoftOnly.allow(h).is_err(), "{h}");
        }
        for h in [".sharepoint.com", "sharepoint.com", "a..sharepoint.com", "x@contoso.sharepoint.com"] {
            assert!(!file_host(h), "{h}");
        }
    }
}
