//! A bar's window: along one edge of a screen.

use crate::{
    listening,
    rail::{Rail, Shared},
};
use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::{
    keys::{Held, Key},
    layout::Edge,
    theme::Theme,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct BarWindow {
    pub window: gtk::ApplicationWindow,
    pub rail: Rail,
    pub monitor: gdk::Monitor,
    edge: Edge,
}

impl BarWindow {
    pub fn new(app: &gtk::Application, monitor: &gdk::Monitor, edge: Edge, shared: Rc<Shared>) -> Self {
        let window = gtk::ApplicationWindow::new(app);
        window.add_css_class("ostrobar");
        if edge.is_side() {
            window.add_css_class("side");
        }
        window.init_layer_shell();
        window.set_namespace(Some(crate::captures::BAR));
        window.set_layer(Layer::Top);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        for (here, other, its) in [
            (LayerEdge::Top, Edge::Bottom, edge),
            (LayerEdge::Bottom, Edge::Top, edge),
            (LayerEdge::Left, Edge::Right, edge),
            (LayerEdge::Right, Edge::Left, edge),
        ] {
            window.set_anchor(here, its != other);
        }
        let rail = Rail::new(edge, shared);
        window.set_child(Some(&rail));
        take_the_keyboard(&window, &rail);
        Self { window, rail, monitor: monitor.clone(), edge }
    }

    /// What's open gives the keyboard and the pointer to a window that asks for something now, or has them again.
    pub fn let_go(&self, go: bool) {
        self.rail.set_away(go);
        take_or_leave(&self.window, &self.rail);
    }

    /// Over fullscreen windows too.
    pub fn set_over(&self, over: bool) {
        let layer = if over { Layer::Overlay } else { Layer::Top };
        if self.window.layer() != layer {
            self.window.set_layer(layer);
        }
    }

    /// How much of the screen it keeps for itself. The window is as deep as the screen, all the time: growing
    /// with each card, the compositor would stretch or move the whole bar until it's drawn anew. (What's not
    /// the bar's clicks through: `Rail::set_input`.)
    pub fn set_thickness(&self, thickness: i32) {
        self.window.set_exclusive_zone(if takes_room() { thickness } else { 0 });
        let screen = self.monitor.geometry();
        if self.edge.is_side() {
            self.window.set_default_size(screen.width(), 1);
        } else {
            self.window.set_default_size(1, screen.height());
        }
    }

    /// The theme's, or on a side bar what its characters need.
    pub fn thickness(&self, theme: &Theme, wide: bool) -> i32 {
        let least = theme.sizes.bar_height;
        if !self.edge.is_side() {
            return least;
        }
        let width = |text: &str| {
            let layout = self.window.create_pango_layout(Some(text));
            let attributes = gtk::pango::AttrList::new();
            attributes.insert(gtk::pango::AttrSize::new_size_absolute(theme.tab_text() * gtk::pango::SCALE));
            attributes.insert(gtk::pango::AttrString::new_family(&theme.font));
            layout.set_attributes(Some(&attributes));
            layout.pixel_size().0
        };
        let icon = theme.tab_icon();
        let across = if wide {
            width("0000").max(icon + theme.space(1.0) + width("00"))
        } else {
            width("00").max(icon)
        };
        least.max(across + 2 * theme.tab_inset() + theme.sizes.bar_height - theme.sizes.pill_height)
    }
}

/// Shown on a desktop that has a bar already (`OSTROBAR_GUEST`): it takes no room of its own, and not the keyboard.
/// `keys`: the keyboard; `alone`, with the other bar closed meanwhile: the keyboard and its room.
pub fn guest() -> bool {
    !no_guest_or(&[])
}

fn takes_room() -> bool {
    no_guest_or(&["alone"])
}

fn takes_the_keyboard() -> bool {
    no_guest_or(&["keys", "alone"])
}

fn no_guest_or(guests: &[&str]) -> bool {
    std::env::var_os("OSTROBAR_GUEST").is_none_or(|guest| guests.iter().any(|one| guest == *one))
}

fn take_or_leave(window: &gtk::ApplicationWindow, rail: &Rail) {
    let takes = rail.takes_keys() && !rail.away() && takes_the_keyboard();
    window.set_keyboard_mode(if takes { KeyboardMode::Exclusive } else { KeyboardMode::None });
}

/// What the compositor did is told by another way than that the keyboard is gone: it's here by then.
const TOLD: Duration = Duration::from_millis(50);
/// How long after it happened the bar may notice, busy drawing.
const LATE: Duration = Duration::from_secs(1);

/// The user went elsewhere, and the card closes; or a window opened where they aren't, and the compositor gave the
/// keyboard back to the one before: then it's taken again. `had`: since when the card had it.
fn lost_the_keyboard(window: &gtk::ApplicationWindow, rail: &Rail, had: Instant) {
    // (counted from now: the check itself may come late)
    let since = Instant::now().checked_sub(LATE).map_or(had, |late| late.max(had));
    glib::timeout_add_local_once(
        TOLD,
        glib::clone!(
            #[weak]
            window,
            #[weak]
            rail,
            move || {
                if window.is_active() || !rail.takes_keys() || rail.away() {
                    return;
                }
                if rail.given_back(since) { take_or_leave(&window, &rail) } else { rail.leave() }
            }
        ),
    );
}

/// A pinned card has the keyboard, and holds it until the pointer comes onto the bar: let go of before
/// that, Hyprland gives it to the window under the pointer. After that a click elsewhere takes it, and
/// losing it closes the card.
fn take_the_keyboard(window: &gtk::ApplicationWindow, rail: &Rail) {
    rail.connect_pinned(glib::clone!(
        #[weak]
        window,
        #[weak]
        rail,
        move |_| {
            // (opened by the user while another window asks: they want the bar)
            rail.set_away(false);
            take_or_leave(&window, &rail);
        }
    ));
    let over = gtk::EventControllerMotion::new();
    over.connect_motion(glib::clone!(
        #[weak]
        window,
        #[weak]
        rail,
        move |_, _, _| {
            if window.is_active() && rail.takes_keys() && window.keyboard_mode() == KeyboardMode::Exclusive {
                window.set_keyboard_mode(KeyboardMode::OnDemand);
            }
        }
    ));
    window.add_controller(over);
    let had = Cell::new(None);
    window.connect_is_active_notify(glib::clone!(
        #[weak]
        rail,
        move |window| {
            // a drop-down's list is a window of its own, and has the keyboard meanwhile
            let list = GtkWindowExt::focus(window).and_then(|w| w.native());
            if list.is_some_and(|n| n.is::<gtk::Popover>()) {
                return;
            }
            let before = had.replace(window.is_active().then(Instant::now));
            if let Some(before) = before.filter(|_| !window.is_active() && rail.takes_keys() && !rail.away())
            {
                lost_the_keyboard(window, &rail, before);
            }
        }
    ));
    // the bar's keys before anything in the card gets them, and the pill's own when nothing there wants them
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        rail,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |keys, key, _, held| {
            let is_modifier = keys
                .current_event()
                .and_then(|e| e.downcast::<gdk::KeyEvent>().ok())
                .is_some_and(|e| e.is_modifier());
            let spelt = spelling(key, held);
            let pressed = pressed(key, held);
            let taken = rail
                .root()
                .is_some_and(|window| listening::heard(&window, key, is_modifier, &pressed, spelt));
            (taken || rail.key(&pressed)).into()
        }
    ));
    window.add_controller(keys);
    let others = gtk::EventControllerKey::new();
    others.connect_key_pressed(glib::clone!(
        #[weak]
        rail,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, held| {
            rail.own_key(pressed(key, held));
            glib::Propagation::Proceed
        }
    ));
    window.add_controller(others);
}

fn pressed(key: gdk::Key, held: gdk::ModifierType) -> Key {
    Key::pressed(&key.name().unwrap_or_default(), key.to_unicode(), held_keys(held))
}

/// As the user's file has it.
fn spelling(key: gdk::Key, held: gdk::ModifierType) -> Option<String> {
    Key::spelling(&key.name()?, key.to_unicode(), held_keys(held))
}

fn held_keys(held: gdk::ModifierType) -> Held {
    Held {
        logo: held.contains(gdk::ModifierType::SUPER_MASK),
        control: held.contains(gdk::ModifierType::CONTROL_MASK),
        alt: held.contains(gdk::ModifierType::ALT_MASK),
        shift: held.contains(gdk::ModifierType::SHIFT_MASK),
    }
}
