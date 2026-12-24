//! Lets a button take the next key that is pressed, whatever that key would do otherwise.

use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::keys::Key;
use std::cell::RefCell;

struct ListeningButton {
    button: glib::WeakRef<gtk::Button>,
    /// What the button shows when it isn't listening.
    original_child: Option<gtk::Widget>,
    on_key: Box<dyn Fn(String)>,
}

thread_local! {
    static LISTENING_BUTTON: RefCell<Option<ListeningButton>> = const { RefCell::new(None) };
}

/// Starts to listen for a key. The button shows `prompt` until a key comes, and `on_key` gets the key.
pub fn start(button: &gtk::Button, prompt: &gtk::Widget, on_key: impl Fn(String) + 'static) {
    stop_current();
    button.grab_focus();
    let original_child = button.child();
    button.set_child(Some(prompt));
    button.add_css_class("accent");
    let listening_button =
        ListeningButton { button: button.downgrade(), original_child, on_key: Box::new(on_key) };
    LISTENING_BUTTON.replace(Some(listening_button));
}

/// Stops listening, if this is the button that listens.
pub fn stop(button: &gtk::Button) {
    if LISTENING_BUTTON.with_borrow(|listening_button| {
        listening_button
            .as_ref()
            .is_some_and(|listening_button| listening_button.button.upgrade().as_ref() == Some(button))
    }) {
        stop_current();
    }
}

fn stop_current() -> Option<ListeningButton> {
    let listening_button = LISTENING_BUTTON.take()?;
    if let Some(button) = listening_button.button.upgrade() {
        button.set_child(listening_button.original_child.as_ref());
        button.remove_css_class("accent");
    }
    Some(listening_button)
}

/// Takes a key before anything else gets it. Returns true if a button was listening, and the key was for
/// that.
pub fn take_key(
    window: &impl IsA<gtk::Root>,
    key: gdk::Key,
    is_modifier: bool,
    pressed: &Key,
    config_name: Option<String>,
) -> bool {
    let current_button = LISTENING_BUTTON.with_borrow(|listening_button| {
        listening_button.as_ref().and_then(|listening_button| listening_button.button.upgrade())
    });
    let Some(button) = current_button.filter(|button| button.root().as_ref() == Some(window.upcast_ref()))
    else {
        return false;
    };
    if !button.has_focus() {
        stop(&button);
        return false;
    }
    // A modifier alone isn't enough: the key that goes with it is still to come.
    if is_modifier {
        return true;
    }
    if key == gdk::Key::Escape && pressed.name() == "escape" {
        stop_current();
        return true;
    }
    if let (Some(config_name), Some(listening_button)) =
        (config_name.clone(), config_name.and_then(|_| stop_current()))
    {
        (listening_button.on_key)(config_name);
    }
    true
}
