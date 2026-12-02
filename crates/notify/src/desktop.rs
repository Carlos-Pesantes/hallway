//! The Linux desktop's notifications: the freedesktop.org notification service on the session
//! bus (`org.freedesktop.Notifications`), which GNOME, KDE, mako, dunst and others provide.
//! Clicks come back as `ActionInvoked` signals.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use crate::{Click, Note, Notifier, printable};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

struct Entry {
    key: String,
    action_url: Option<String>,
}

/// The desktop's notification service.
pub struct Desktop {
    to_show: Sender<Note>,
    clicks: Receiver<Click>,
    /// The last failure the worker met, said at the next `show`.
    failed: Arc<Mutex<Option<String>>>,
    server: String,
}

impl Desktop {
    /// Connect to the session bus and check the service answers.
    ///
    /// # Errors
    /// No session bus (no desktop session, or over SSH), or no notification service on it.
    pub fn connect() -> Result<Self, String> {
        let conn = Connection::session().map_err(|e| format!("no desktop session for notifications ({e})"))?;
        let proxy = Proxy::new(&conn, SERVICE, PATH, SERVICE).map_err(|e| e.to_string())?;
        let (name, ..): (String, String, String, String) =
            proxy.call("GetServerInformation", &()).map_err(|e| format!("the desktop has no notification service ({e})"))?;
        // Which notification (by the service's id) belongs to which key and optional action URL.
        let keys: Arc<Mutex<HashMap<u32, Entry>>> = Arc::default();
        let failed: Arc<Mutex<Option<String>>> = Arc::default();
        let (to_show, shown) = channel::<Note>();
        let (clicked, clicks) = channel::<Click>();
        {
            let (conn, keys, failed) = (conn.clone(), keys.clone(), failed.clone());
            std::thread::Builder::new()
                .name("notify-show".into())
                .spawn(move || show_all(&conn, &shown, &keys, &failed))
                .map_err(|e| e.to_string())?;
        }
        std::thread::Builder::new().name("notify-clicks".into()).spawn(move || listen(&conn, &keys, &clicked)).map_err(|e| e.to_string())?;
        Ok(Self { to_show, clicks, failed, server: name })
    }
}

/// Show what arrives on `shown`, replacing the notification shown before for the same key.
fn show_all(conn: &Connection, shown: &Receiver<Note>, keys: &Mutex<HashMap<u32, Entry>>, failed: &Mutex<Option<String>>) {
    let Ok(proxy) = Proxy::new(conn, SERVICE, PATH, SERVICE) else { return };
    for note in shown {
        let replaces = keys.lock().ok().and_then(|k| k.iter().find(|(_, e)| e.key == note.key).map(|(id, _)| *id)).unwrap_or(0);
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("category", Value::from(if note.action_url.is_some() { "call.incoming" } else { "im.received" }));
        if note.sound {
            hints.insert("sound-name", Value::from("message-new-instant"));
        } else {
            hints.insert("suppress-sound", Value::from(true));
        }
        let body = escape(&printable(&note.body));
        let action_label = note.action_label.as_deref().map(printable);
        let mut actions: Vec<&str> = Vec::new();
        if let Some(ref label) = action_label
            && note.action_url.is_some()
        {
            actions.push("join");
            actions.push(label.as_str());
        }
        actions.push("default");
        actions.push("Open");
        let answer: Result<u32, _> = proxy.call("Notify", &("Hallway", replaces, "", printable(&note.title), body, actions, hints, -1_i32));
        match answer {
            Ok(id) => {
                if let Ok(mut k) = keys.lock() {
                    k.retain(|_, e| e.key != note.key);
                    k.insert(id, Entry { key: note.key, action_url: note.action_url });
                }
            }
            Err(e) => {
                if let Ok(mut f) = failed.lock() {
                    *f = Some(e.to_string());
                }
            }
        }
    }
}

/// Report what the person clicked on a notification.
fn listen(conn: &Connection, keys: &Mutex<HashMap<u32, Entry>>, clicked: &Sender<Click>) {
    let Ok(proxy) = Proxy::new(conn, SERVICE, PATH, SERVICE) else { return };
    let Ok(signals) = proxy.receive_signal("ActionInvoked") else { return };
    for signal in signals {
        let Ok((id, action)) = signal.body().deserialize::<(u32, String)>() else { continue };
        let click = keys.lock().ok().and_then(|k| {
            let entry = k.get(&id)?;
            if action == "join"
                && let Some(url) = &entry.action_url
            {
                return Some(Click::OpenUrl(url.clone()));
            }
            Some(Click::Conversation(entry.key.clone()))
        });
        if let Some(click) = click
            && clicked.send(click).is_err()
        {
            return;
        }
    }
}

/// Notification bodies may be read as simple markup: what a message says stays text.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Notifier for Desktop {
    fn name(&self) -> String {
        format!("desktop notifications ({})", self.server)
    }

    fn show(&mut self, note: &Note) -> Result<(), String> {
        if let Some(e) = self.failed.lock().ok().and_then(|mut f| f.take()) {
            return Err(format!("the desktop's notification service refused: {e}"));
        }
        self.to_show.send(note.clone()).map_err(|_| "the notification service connection closed".to_string())
    }

    fn clicked(&mut self) -> Vec<String> {
        self.clicks
            .try_iter()
            .filter_map(|c| match c {
                Click::Conversation(k) => Some(k),
                Click::OpenUrl(_) => None,
            })
            .collect()
    }

    fn clicked_actions(&mut self) -> Vec<Click> {
        self.clicks.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_message_is_text_even_where_bodies_are_markup() {
        assert_eq!(super::escape("<b>hi</b> & bye"), "&lt;b&gt;hi&lt;/b&gt; &amp; bye");
    }
}
