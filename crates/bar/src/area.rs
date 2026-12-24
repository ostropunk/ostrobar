//! A text field with several lines.

use crate::{elements::mark_composing, timer::Timer};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use std::{rc::Rc, time::Duration};

/// How long the typing must pause before the pill is told. It isn't told at each letter, since the whole text
/// is sent every time.
const TYPING_PAUSE: Duration = Duration::from_millis(400);

/// Returns the scrolling frame, `height` pixels high, and the text field inside it.
pub fn new(text: &str, height: i32) -> (gtk::ScrolledWindow, gtk::TextView) {
    let area = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).build();
    set_text(&area, text);
    let scrolled_window = gtk::ScrolledWindow::builder()
        .child(&area)
        .focusable(false)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .height_request(height)
        .build();
    scrolled_window.add_css_class("area");
    (scrolled_window, area)
}

pub fn text_of(area: &gtk::TextView) -> String {
    let buffer = area.buffer();
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).into()
}

/// Replaces the text and puts the cursor at its start, since an answer is written above the text it answers.
pub fn set_text(area: &gtk::TextView, text: &str) {
    let buffer = area.buffer();
    buffer.set_text(text);
    buffer.place_cursor(&buffer.start_iter());
}

const ACTION_GROUP: &str = "area";

/// Sends what has just been typed in the field right away. Does nothing in any other widget.
pub fn send_text_now(focus: &gtk::Widget) {
    if focus.is::<gtk::TextView>() {
        // This only fails if the field isn't one of ours.
        let _ = focus.activate_action(&format!("{ACTION_GROUP}.tell"), None);
    }
}

/// Calls `on_edit` with the text when the typing has paused, and also when the field loses the keyboard focus
/// or is hidden, so that nothing typed is lost. Calls `on_submit` on Ctrl+Enter.
pub fn connect_edits(
    area: &gtk::TextView,
    on_edit: impl Fn(String) + 'static,
    on_submit: impl Fn(String) + 'static,
) {
    let pause_timer = Timer::default();
    let on_edit = Rc::new(on_edit);
    area.buffer().connect_changed(glib::clone!(
        #[weak]
        area,
        #[strong]
        pause_timer,
        #[strong]
        on_edit,
        move |_| {
            pause_timer.start(
                TYPING_PAUSE,
                glib::clone!(
                    #[weak]
                    area,
                    #[strong]
                    on_edit,
                    move || on_edit(text_of(&area))
                ),
            );
        }
    ));
    // Sends an edit that is still waiting for the typing to pause.
    let send_pending = move |area: &gtk::TextView| {
        if pause_timer.is_running() {
            pause_timer.stop();
            on_edit(text_of(area));
        }
    };
    let send_pending = Rc::new(send_pending);
    let send_action = gio::SimpleAction::new("tell", None);
    send_action.connect_activate(glib::clone!(
        #[weak]
        area,
        #[strong]
        send_pending,
        move |_, _| send_pending(&area)
    ));
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&send_action);
    area.insert_action_group(ACTION_GROUP, Some(&actions));
    let focus_controller = gtk::EventControllerFocus::new();
    focus_controller.connect_leave(glib::clone!(
        #[weak]
        area,
        #[strong]
        send_pending,
        move |_| send_pending(&area)
    ));
    area.add_controller(focus_controller);
    area.connect_unmap(glib::clone!(
        #[strong]
        send_pending,
        move |area| send_pending(area)
    ));
    let key_controller = gtk::EventControllerKey::new();
    key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    key_controller.connect_key_pressed(glib::clone!(
        #[weak]
        area,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            let is_enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter);
            if !is_enter || !modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            send_pending(&area);
            on_submit(text_of(&area));
            glib::Propagation::Stop
        }
    ));
    area.add_controller(key_controller);
    // While an input method is composing a character, it gets the keys.
    area.connect_preedit_changed(mark_composing);
}
