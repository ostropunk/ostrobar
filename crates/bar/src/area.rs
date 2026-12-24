//! A text field with several lines.

use crate::elements::compose;
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use std::{cell::RefCell, rc::Rc, time::Duration};

/// How long the typing must pause before the pill is told. It isn't told at each letter, since the whole text
/// is sent every time.
const RESTS: Duration = Duration::from_millis(400);

/// Returns the scrolling frame, `height` pixels high, and the text field inside it.
pub fn new(text: &str, height: i32) -> (gtk::ScrolledWindow, gtk::TextView) {
    let area = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).build();
    set_text(&area, text);
    let around = gtk::ScrolledWindow::builder()
        .child(&area)
        .focusable(false)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .height_request(height)
        .build();
    around.add_css_class("area");
    (around, area)
}

pub fn text(area: &gtk::TextView) -> String {
    let all = area.buffer();
    all.text(&all.start_iter(), &all.end_iter(), false).into()
}

/// Replaces the text and puts the cursor at its start, since an answer is written above the text it answers.
pub fn set_text(area: &gtk::TextView, text: &str) {
    let all = area.buffer();
    all.set_text(text);
    all.place_cursor(&all.start_iter());
}

const ACTIONS: &str = "area";

/// Sends what has just been typed in the field right away. Does nothing in any other widget.
pub fn tell_now(focus: &gtk::Widget) {
    if focus.is::<gtk::TextView>() {
        // This only fails if the field isn't one of ours.
        let _ = focus.activate_action(&format!("{ACTIONS}.tell"), None);
    }
}

/// Calls `edited` with the text when the typing has paused, and also when the field loses the keyboard focus
/// or is hidden, so that nothing typed is lost. Calls `done` on Ctrl+Enter.
pub fn listen(area: &gtk::TextView, edited: impl Fn(String) + 'static, done: impl Fn(String) + 'static) {
    let resting = Rc::new(RefCell::new(None::<glib::SourceId>));
    let edited = Rc::new(edited);
    area.buffer().connect_changed(glib::clone!(
        #[weak]
        area,
        #[strong]
        resting,
        #[strong]
        edited,
        move |_| {
            let rested = glib::timeout_add_local_once(
                RESTS,
                glib::clone!(
                    #[weak]
                    area,
                    #[strong]
                    resting,
                    #[strong]
                    edited,
                    move || {
                        resting.take();
                        edited(text(&area));
                    }
                ),
            );
            resting.replace(Some(rested)).into_iter().for_each(glib::SourceId::remove);
        }
    ));
    // Sends an edit that is still waiting for the typing to pause.
    let tell = move |area: &gtk::TextView| {
        if let Some(rested) = resting.take() {
            rested.remove();
            edited(text(area));
        }
    };
    let tell = Rc::new(tell);
    let flush = gio::SimpleAction::new("tell", None);
    flush.connect_activate(glib::clone!(
        #[weak]
        area,
        #[strong]
        tell,
        move |_, _| tell(&area)
    ));
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&flush);
    area.insert_action_group(ACTIONS, Some(&actions));
    let left = gtk::EventControllerFocus::new();
    left.connect_leave(glib::clone!(
        #[weak]
        area,
        #[strong]
        tell,
        move |_| tell(&area)
    ));
    area.add_controller(left);
    area.connect_unmap(glib::clone!(
        #[strong]
        tell,
        move |area| tell(area)
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        area,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, held| {
            let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter);
            if !enter || !held.contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            tell(&area);
            done(text(&area));
            glib::Propagation::Stop
        }
    ));
    area.add_controller(keys);
    // While an input method is composing a character, it gets the keys.
    area.connect_preedit_changed(compose);
}
