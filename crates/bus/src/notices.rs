//! Notifications that can be answered: a click, and a text written in them.

use crate::session::Object;
use gio::glib;
use glib::{Variant, VariantDict, prelude::*};
use std::time::Duration;

const SERVER: Object = Object {
    service: "org.freedesktop.Notifications",
    path: "/org/freedesktop/Notifications",
    interface: "org.freedesktop.Notifications",
};
/// One may stay in a list: so long it's still listened for.
const LONGEST: Duration = Duration::from_secs(12 * 3600);
/// What the server calls a click on it, and an answer written in it.
const CLICK: &str = "default";
const REPLY: &str = "inline-reply";

#[derive(Debug, Clone, Default)]
pub struct Notice<'a> {
    /// The app's name, and its icon.
    pub app: &'a str,
    pub icon: &'a str,
    /// What other pills know it by (`desktop-entry`), and what it's about (`email.arrived`).
    pub entry: &'a str,
    pub category: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    /// What a click does, in words. Nothing: it can't be clicked.
    pub open: &'a str,
    /// What the answering button says, and its field while it's empty. Nothing: it can't be answered.
    pub reply: &'a str,
    pub field: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Used {
    Clicked,
    Replied(String),
}

/// Shows it and waits until it's used; nothing: it was closed. Not on the pill's own thread.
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
                // (one that's used is closed after that)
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
