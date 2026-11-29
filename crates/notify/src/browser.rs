//! The browser's notifications (the web build): the Notification API, once the person allowed
//! them. Asking needs a click or key press (`ask`).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Notification, NotificationOptions, NotificationPermission};

use crate::{Note, Notifier};

/// The browser's notifications for this page.
#[derive(Default)]
pub struct Browser {
    clicks: Rc<RefCell<Vec<String>>>,
    asked: bool,
}

impl Browser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Why notifications don't show, when they don't.
    pub fn refusal() -> Option<String> {
        match Notification::permission() {
            NotificationPermission::Granted => None,
            NotificationPermission::Denied => Some("the browser blocks notifications for this page; allow them in its site settings".into()),
            _ => Some("the browser will ask to allow notifications at your next click or key".into()),
        }
    }
}

impl Notifier for Browser {
    fn name(&self) -> String {
        "browser notifications".into()
    }

    /// Ask the person to allow notifications, once, at their first click or key press (browsers
    /// ask only then).
    fn on_input(&mut self) {
        if !self.asked && Notification::permission() == NotificationPermission::Default {
            self.asked = true;
            let _ = Notification::request_permission();
        }
    }

    fn show(&mut self, note: &Note) -> Result<(), String> {
        if let Some(why) = Self::refusal() {
            return Err(why);
        }
        let options = NotificationOptions::new();
        options.set_body(&note.body);
        // Same tag: the browser replaces the conversation's notification before.
        options.set_tag(&note.key);
        options.set_silent(Some(!note.sound));
        let n = Notification::new_with_options(&note.title, &options).map_err(|e| format!("{e:?}"))?;
        let (clicks, key, shown) = (self.clicks.clone(), note.key.clone(), n.clone());
        let onclick = Closure::<dyn FnMut()>::new(move || {
            clicks.borrow_mut().push(key.clone());
            if let Some(w) = web_sys::window() {
                let _ = w.focus();
            }
            shown.close();
        });
        n.set_onclick(Some(onclick.as_ref().unchecked_ref()));
        // The notification keeps its handler for as long as it lives.
        onclick.forget();
        Ok(())
    }

    fn clicked(&mut self) -> Vec<String> {
        std::mem::take(&mut self.clicks.borrow_mut())
    }
}
