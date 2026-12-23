//! Notifications that the user can answer, by clicking on them or by writing a text in them.

use crate::session::Object;
use gio::glib;
use glib::{Variant, VariantDict, prelude::*};
use std::time::Duration;

const SERVER: Object = Object {
    service: "org.freedesktop.Notifications",
    path: "/org/freedesktop/Notifications",
    interface: "org.freedesktop.Notifications",
};
/// How long to listen for an answer. A notification may stay in a list for a long time.
const LONGEST: Duration = Duration::from_secs(12 * 3600);
/// The notification server's names for a click on the notification, and for an answer that is written in it.
const CLICK: &str = "default";
const REPLY: &str = "inline-reply";

#[derive(Debug, Clone, Default)]
pub struct Notice<'a> {
    /// The name of the app, and its icon.
    pub app: &'a str,
    pub icon: &'a str,
    /// The name that other pills know the app by (`desktop-entry`), and what the notification is about, such
    /// as `email.arrived`.
    pub entry: &'a str,
    pub category: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    /// The text for what a click does. If it is empty, the notification can't be clicked.
    pub open: &'a str,
    /// The text on the button for answering, and the text in the field while it is empty. If `reply` is
    /// empty, the notification can't be answered.
    pub reply: &'a str,
    pub field: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Used {
    Clicked,
    Replied(String),
}

/// Shows a notification, and waits until the user has used it. Returns None if it was closed instead. Don't
/// call this on the pill's main thread.
pub fn show(notice: &Notice) -> Result<Option<Used>, String> {
    let hints = VariantDict::new(None);
    hints.insert("desktop-entry", notice.entry);
    hints.insert("category", notice.category);
    let mut actions = Vec::new();
    if !notice.open.is_empty() {
        actions.extend([CLICK, notice.open]);
    }
    if !notice.reply.is_empty() {
        actions.extend([REPLY, notice.reply]);
        hints.insert("x-kde-reply-placeholder-text", notice.field);
    }
    let about = Variant::tuple_from_iter([
        notice.app.to_variant(),
        0_u32.to_variant(),
        notice.icon.to_variant(),
        notice.title.to_variant(),
        notice.text.to_variant(),
        actions.to_variant(),
        hints.end(),
        (-1_i32).to_variant(),
    ]);
    let (id, mut used) = (std::cell::Cell::new(None), None);
    SERVER.hear_while(
        |bus| {
            let answer = SERVER.call_on(bus, "Notify", Some(&about))?;
            id.set(answer.try_child_value(0).and_then(|id| id.get::<u32>()));
            Ok(answer)
        },
        LONGEST,
        |signal, what| {
            let is_its = what.try_child_value(0).and_then(|one| one.get::<u32>()) == id.get();
            let text = || what.try_child_value(1).and_then(|text| text.get::<String>());
            let now = match signal {
                // This ignores signals about other notifications, and that this one is closed after it has
                // been used.
                _ if !is_its || used.is_some() => return None,
                "NotificationReplied" => text().map(Used::Replied),
                "ActionInvoked" if text().as_deref() == Some(CLICK) => Some(Used::Clicked),
                "NotificationClosed" => None,
                _ => return None,
            };
            used = now;
            Some(Duration::ZERO)
        },
    )?;
    Ok(used)
}
