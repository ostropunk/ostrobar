//! The window of a bar, along one edge of a screen.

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

    /// If `go` is true, what is open gives up the keyboard and the pointer to a window that needs an answer
    /// now. If it is false, it takes them back.
    pub fn let_go(&self, go: bool) {
        self.rail.set_away(go);
        take_or_leave(&self.window, &self.rail);
    }

    /// Sets whether the bar is above fullscreen windows too.
    pub fn set_over(&self, over: bool) {
        let layer = if over { Layer::Overlay } else { Layer::Top };
        if self.window.layer() != layer {
            self.window.set_layer(layer);
        }
    }

    /// Sets how much of the screen the bar keeps for itself. The window is always as deep as the whole
    /// screen. If it grew with each card, the compositor would stretch or move the whole bar until it was
    /// drawn again. Clicks outside the bar go through the window, as set in `Rail::set_input`.
    pub fn set_thickness(&self, thickness: i32) {
        self.window.set_exclusive_zone(if takes_room() { thickness } else { 0 });
        let screen = self.monitor.geometry();
        if self.edge.is_side() {
            self.window.set_default_size(screen.width(), 1);
        } else {
            self.window.set_default_size(1, screen.height());
        }
    }

    /// Returns how thick the bar is, in pixels: the theme's height, or on a side bar what its characters
    /// need. `wide` gives a side bar room for four characters across instead of two.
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

/// Whether the bar is a guest on a desktop that already has a bar. The environment variable `OSTROBAR_GUEST`
/// says so. A guest keeps no part of the screen for itself and doesn't take the keyboard. With the value
/// `keys` it takes the keyboard, and with `alone`, for when the other bar is closed meanwhile, it does both.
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

/// How long to wait before checking why the keyboard was lost. The news about what the compositor did comes
/// another way than the loss itself, and has arrived after this time.
const TOLD: Duration = Duration::from_millis(50);
/// How late the bar may notice that the keyboard was lost, if it is busy drawing.
const LATE: Duration = Duration::from_secs(1);

/// Finds out why an open card lost the keyboard. If the user went elsewhere, the card closes. But if a window
/// opened where the user isn't, and the compositor then gave the keyboard back to the window that had it
/// before, the card takes it again. `had` is when the card got the keyboard.
fn lost_the_keyboard(window: &gtk::ApplicationWindow, rail: &Rail, had: Instant) {
    // This is counted from now, because the check below may come late.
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

/// Makes a pinned card take the keyboard. It holds the keyboard firmly until the pointer comes onto the bar.
/// If it let go before that, Hyprland would give the keyboard to the window under the pointer. After that, a
/// click elsewhere takes the keyboard, and the card closes when it loses it.
fn take_the_keyboard(window: &gtk::ApplicationWindow, rail: &Rail) {
    rail.connect_pinned(glib::clone!(
        #[weak]
        window,
        #[weak]
        rail,
        move |_| {
            // The user opened a card while another window was waiting for an answer, so the user wants the
            // bar.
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
            // The list of a drop-down is a window of its own, and it has the keyboard while it is open.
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
    // The first handler gives the bar's shortcuts their keys before anything in the card gets them. The
    // second one gives the pill's own shortcuts the keys that nothing in the card wanted.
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

/// Returns the key as it is written in the user's config.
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
