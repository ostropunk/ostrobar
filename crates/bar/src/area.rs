//! A field of many lines.

use crate::elements::COMPOSING;
use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use std::{cell::RefCell, rc::Rc, time::Duration};

/// The typing has rested: the pill is told. (Not at each letter: the whole text is sent.)
const RESTS: Duration = Duration::from_millis(400);

/// What it's in, `height` pixels high, and the field.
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

/// The keyboard is at its start: an answer is written over what it answers.
pub fn set_text(area: &gtk::TextView, text: &str) {
    let all = area.buffer();
    all.set_text(text);
    all.place_cursor(&all.start_iter());
}

/// `edited` gets the text when the typing has rested, and before anything else is done with the card; `done` on Ctrl+Enter.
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
    // (what isn't told yet is told first)
    let tell = move |area: &gtk::TextView| {
        if let Some(rested) = resting.take() {
            rested.remove();
            edited(text(area));
        }
    };
    let tell = Rc::new(tell);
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
    // (an input method has the keys while it makes a word)
    area.connect_preedit_changed(|area, word| {
        if word.is_empty() { area.remove_css_class(COMPOSING) } else { area.add_css_class(COMPOSING) }
    });
}
