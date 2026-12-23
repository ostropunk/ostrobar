//! Lets a button take the next key that is pressed, whatever that key would do otherwise.

use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::keys::Key;
use std::cell::RefCell;

struct Listening {
    button: glib::WeakRef<gtk::Button>,
    /// What the button shows when it isn't listening.
    child: Option<gtk::Widget>,
    then: Box<dyn Fn(String)>,
}

thread_local! {
    static NOW: RefCell<Option<Listening>> = const { RefCell::new(None) };
}

/// Starts to listen for a key. The button shows `says` until a key comes, and `then` gets the key.
pub fn start(button: &gtk::Button, says: &gtk::Widget, then: impl Fn(String) + 'static) {
    end();
    button.grab_focus();
    let child = button.child();
    button.set_child(Some(says));
    button.add_css_class("accent");
    let new = Listening { button: button.downgrade(), child, then: Box::new(then) };
    NOW.replace(Some(new));
}

/// Stops listening, if this is the button that listens.
pub fn stop(button: &gtk::Button) {
    if NOW.with_borrow(|now| now.as_ref().is_some_and(|now| now.button.upgrade().as_ref() == Some(button))) {
        end();
    }
}

fn end() -> Option<Listening> {
    let was = NOW.take()?;
    if let Some(button) = was.button.upgrade() {
        button.set_child(was.child.as_ref());
        button.remove_css_class("accent");
    }
    Some(was)
}

/// Takes a key before anything else gets it. Returns true if a button was listening, and the key was for
/// that.
pub fn heard(
    window: &impl IsA<gtk::Root>,
    key: gdk::Key,
    is_modifier: bool,
    pressed: &Key,
    spelt: Option<String>,
) -> bool {
    let its = NOW.with_borrow(|now| now.as_ref().and_then(|now| now.button.upgrade()));
    let Some(button) = its.filter(|button| button.root().as_ref() == Some(window.upcast_ref())) else {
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
        end();
        return true;
    }
    if let (Some(key), Some(was)) = (spelt.clone(), spelt.and_then(|_| end())) {
        (was.then)(key);
    }
    true
}
