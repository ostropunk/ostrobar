//! Notifications that the user can answer, by clicking on them or by writing a text in them.

use crate::session::RemoteObject;
use gio::glib;
use glib::{Variant, VariantDict, prelude::*};
use std::time::Duration;

const SERVER: RemoteObject = RemoteObject {
    service: "org.freedesktop.Notifications",
    path: "/org/freedesktop/Notifications",
    interface: "org.freedesktop.Notifications",
};
/// How long to listen for an answer. A notification may stay in a list for a long time.
const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(12 * 3600);
/// The notification server's names for a click on the notification, and for an answer that is written in it.
const CLICK_ACTION: &str = "default";
const REPLY_ACTION: &str = "inline-reply";

#[derive(Debug, Clone, Default)]
pub struct Notification<'a> {
    /// The name of the app, and its icon.
    pub app_name: &'a str,
    pub icon: &'a str,
    /// The name that other pills know the app by (`desktop-entry`), and what the notification is about, such
    /// as `email.arrived`.
    pub desktop_entry: &'a str,
    pub category: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    /// The text for what a click does. If it is empty, the notification can't be clicked.
    pub click_text: &'a str,
    /// The text on the button for answering, and the text in the field while it is empty. If `reply_text` is
    /// empty, the notification can't be answered.
    pub reply_text: &'a str,
    pub placeholder: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserResponse {
    Clicked,
    Replied(String),
}

/// Shows a notification, and waits until the user has used it. Returns None if it was closed instead. Don't
/// call this on the pill's main thread.
pub fn show_and_wait(notification: &Notification) -> Result<Option<UserResponse>, String> {
    let hints = VariantDict::new(None);
    hints.insert("desktop-entry", notification.desktop_entry);
    hints.insert("category", notification.category);
    let mut actions = Vec::new();
    if !notification.click_text.is_empty() {
        actions.extend([CLICK_ACTION, notification.click_text]);
    }
    if !notification.reply_text.is_empty() {
        actions.extend([REPLY_ACTION, notification.reply_text]);
        hints.insert("x-kde-reply-placeholder-text", notification.placeholder);
    }
    let parameters = Variant::tuple_from_iter([
        notification.app_name.to_variant(),
        0_u32.to_variant(),
        notification.icon.to_variant(),
        notification.title.to_variant(),
        notification.text.to_variant(),
        actions.to_variant(),
        hints.end(),
        (-1_i32).to_variant(),
    ]);
    let (id, mut response) = (std::cell::Cell::new(None), None);
    SERVER.listen_while(
        |bus| {
            let answer = SERVER.call_on(bus, "Notify", Some(&parameters))?;
            id.set(answer.try_child_value(0).and_then(|id| id.get::<u32>()));
            Ok(answer)
        },
        ANSWER_TIME_LIMIT,
        |signal, signal_parameters| {
            let is_this_notification =
                signal_parameters.try_child_value(0).and_then(|value| value.get::<u32>()) == id.get();
            let text = || signal_parameters.try_child_value(1).and_then(|text| text.get::<String>());
            let new_response = match signal {
                // This ignores signals about other notifications, and that this one is closed after it has
                // been used.
                _ if !is_this_notification || response.is_some() => return None,
                "NotificationReplied" => text().map(UserResponse::Replied),
                "ActionInvoked" if text().as_deref() == Some(CLICK_ACTION) => Some(UserResponse::Clicked),
                "NotificationClosed" => None,
                _ => return None,
            };
            response = new_response;
            Some(Duration::ZERO)
        },
    )?;
    Ok(response)
}
