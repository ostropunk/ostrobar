//! The window of a bar, along one edge of a screen.

use crate::{
    bar_copy::{self, BarCopy},
    listening,
    screen_bar::{ScreenBar, SharedBars},
};
use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use ostrobar_compositor::Area;
use ostrobar_core::{
    keys::{Key, Modifiers},
    layout::Edge,
    theme::Theme,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct BarWindow {
    pub window: gtk::ApplicationWindow,
    pub bar: ScreenBar,
    pub monitor: gdk::Monitor,
    edge: Edge,
    /// What captures show when only some of the pills are hidden.
    copy: RefCell<Option<BarCopy>>,
    pub created_at: Instant,
}

impl BarWindow {
    pub fn new(app: &gtk::Application, monitor: &gdk::Monitor, edge: Edge, shared: Rc<SharedBars>) -> Self {
        let window = gtk::ApplicationWindow::new(app);
        window.add_css_class("ostrobar");
        if edge.is_side() {
            window.add_css_class("side");
        }
        window.init_layer_shell();
        window.set_namespace(Some(crate::captures::BAR_LAYER));
        window.set_layer(Layer::Top);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        for (window_side, opposite_edge, bar_edge) in [
            (LayerEdge::Top, Edge::Bottom, edge),
            (LayerEdge::Bottom, Edge::Top, edge),
            (LayerEdge::Left, Edge::Right, edge),
            (LayerEdge::Right, Edge::Left, edge),
        ] {
            window.set_anchor(window_side, bar_edge != opposite_edge);
        }
        let bar = ScreenBar::new(edge, shared);
        window.set_child(Some(&bar));
        connect_keyboard_handlers(&window, &bar);
        Self {
            window,
            bar,
            monitor: monitor.clone(),
            edge,
            copy: RefCell::default(),
            created_at: Instant::now(),
        }
    }

    /// If `is_yielded` is true, what is open gives up the keyboard and the cursor to a window that needs an
    /// answer now. If it is false, it takes them back.
    pub fn set_input_yielded(&self, is_yielded: bool) {
        self.bar.set_input_yielded(is_yielded);
        update_keyboard_mode(&self.window, &self.bar);
    }

    /// Sets whether the bar is above fullscreen windows too.
    pub fn set_above_fullscreen(&self, is_above: bool) {
        let layer = if is_above { Layer::Overlay } else { Layer::Top };
        if self.window.layer() != layer {
            self.window.set_layer(layer);
            if let Some(copy) = self.copy.borrow().as_ref() {
                copy.set_layer(layer);
            }
        }
    }

    /// Gives the bar a copy for captures without these pills. None takes the copy away.
    pub fn set_pills_left_out_of_copy(&self, app: &gtk::Application, pills: Option<&BTreeSet<String>>) {
        let mut copy = self.copy.borrow_mut();
        if copy.as_ref().map(|copy| &copy.left_out_pills) == pills {
            return;
        }
        // Another copy is made, because the old picture may show a pill that has just been hidden.
        copy.take();
        *copy = pills.map(|pills| BarCopy::new(app, &self.monitor, self.window.layer(), pills.clone()));
        self.bar.set_copy(copy.as_ref().map(|copy| (copy.picture.clone(), copy.left_out_pills.clone())));
    }

    pub fn has_copy(&self) -> bool {
        self.copy.borrow().is_some()
    }

    /// Moves the copy to where the bar is. `areas` are those of all bars, as the compositor gives them. Returns false if the bar
    /// isn't among them.
    pub fn place_copy(&self, areas: &[Area]) -> bool {
        let Some(copy) = &*self.copy.borrow() else { return true };
        let (size, screen) = ((self.window.width(), self.window.height()), self.monitor.geometry());
        let screen_area = Area {
            x: screen.x().into(),
            y: screen.y().into(),
            width: screen.width().into(),
            height: screen.height().into(),
        };
        let offset = bar_copy::bar_offset(areas, self.edge, size, screen_area);
        offset.inspect(|offset| copy.set_offset(*offset)).is_some()
    }

    /// Sets how much of the screen the bar keeps for itself. The window is always as deep as the whole
    /// screen. If it grew with each card, the compositor would stretch or move the whole bar until it was
    /// drawn again. Clicks outside the bar go through the window, as set in `ScreenBar::update_input_region`.
    pub fn set_thickness(&self, thickness: i32) {
        self.window.set_exclusive_zone(if reserves_space() { thickness } else { 0 });
        let screen = self.monitor.geometry();
        if self.edge.is_side() {
            self.window.set_default_size(screen.width(), 1);
        } else {
            self.window.set_default_size(1, screen.height());
        }
    }

    /// Returns how thick the bar is, in pixels: the theme's height, or on a side bar what its characters
    /// need. `is_wide` gives a side bar room for four characters across instead of two.
    pub fn thickness(&self, theme: &Theme, is_wide: bool) -> i32 {
        let bar_height = theme.sizes.bar_height;
        if !self.edge.is_side() {
            return bar_height;
        }
        let text_width = |text: &str| {
            let layout = self.window.create_pango_layout(Some(text));
            let attributes = gtk::pango::AttrList::new();
            attributes
                .insert(gtk::pango::AttrSize::new_size_absolute(theme.tab_text_size() * gtk::pango::SCALE));
            attributes.insert(gtk::pango::AttrString::new_family(&theme.font));
            layout.set_attributes(Some(&attributes));
            layout.pixel_size().0
        };
        let icon_width = theme.tab_icon_size();
        let content_width = if is_wide {
            text_width("0000").max(icon_width + theme.spacing(1.0) + text_width("00"))
        } else {
            text_width("00").max(icon_width)
        };
        bar_height
            .max(content_width + 2 * theme.tab_padding() + theme.sizes.bar_height - theme.sizes.pill_height)
    }
}

/// Whether the bar is a guest on a desktop that already has a bar. The environment variable `OSTROBAR_GUEST`
/// says so. A guest keeps no part of the screen for itself and doesn't take the keyboard. With the value
/// `keys` it takes the keyboard, and with `alone`, for when the other bar is closed meanwhile, it does both.
pub fn is_secondary_bar() -> bool {
    !is_main_bar_or_secondary_with(&[])
}

fn reserves_space() -> bool {
    is_main_bar_or_secondary_with(&["alone"])
}

fn can_take_keyboard() -> bool {
    is_main_bar_or_secondary_with(&["keys", "alone"])
}

fn is_main_bar_or_secondary_with(allowed_values: &[&str]) -> bool {
    std::env::var_os("OSTROBAR_GUEST")
        .is_none_or(|guest| allowed_values.iter().any(|allowed_value| guest == *allowed_value))
}

fn update_keyboard_mode(window: &gtk::ApplicationWindow, bar: &ScreenBar) {
    let takes_keyboard = bar.wants_keyboard() && !bar.has_yielded_input() && can_take_keyboard();
    window.set_keyboard_mode(if takes_keyboard { KeyboardMode::Exclusive } else { KeyboardMode::None });
}

/// How long to wait before checking why the keyboard was lost. The news about what the compositor did comes
/// another way than the loss itself, and has arrived after this time.
const KEYBOARD_LOSS_CHECK_DELAY: Duration = Duration::from_millis(50);
/// How late the bar may notice that the keyboard was lost, if it is busy drawing.
const MAX_LOSS_DETECTION_DELAY: Duration = Duration::from_secs(1);

/// Finds out why an open card lost the keyboard. If the user went elsewhere, the card closes. But if a window
/// opened where the user isn't, and the compositor then gave the keyboard back to the window that had it
/// before, the card takes it again. `keyboard_since` is when the card got the keyboard.
fn handle_keyboard_loss(window: &gtk::ApplicationWindow, bar: &ScreenBar, keyboard_since: Instant) {
    // This is counted from now, because the check below may come late.
    let since = Instant::now()
        .checked_sub(MAX_LOSS_DETECTION_DELAY)
        .map_or(keyboard_since, |earliest| earliest.max(keyboard_since));
    glib::timeout_add_local_once(
        KEYBOARD_LOSS_CHECK_DELAY,
        glib::clone!(
            #[weak]
            window,
            #[weak]
            bar,
            move || {
                if window.is_active() || !bar.wants_keyboard() || bar.has_yielded_input() {
                    return;
                }
                if bar.was_keyboard_returned(since) {
                    update_keyboard_mode(&window, &bar)
                } else {
                    bar.close_and_release_keyboard()
                }
            }
        ),
    );
}

/// Makes a pinned card take the keyboard. It holds the keyboard firmly until the cursor comes onto the bar.
/// If it let go before that, Hyprland would give the keyboard to the window under the cursor. After that, a
/// click elsewhere takes the keyboard, and the card closes when it loses it.
fn connect_keyboard_handlers(window: &gtk::ApplicationWindow, bar: &ScreenBar) {
    bar.connect_keyboard_change(glib::clone!(
        #[weak]
        window,
        #[weak]
        bar,
        move |_| {
            // The user opened a card while another window was waiting for an answer, so the user wants the
            // bar.
            bar.set_input_yielded(false);
            update_keyboard_mode(&window, &bar);
        }
    ));
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(glib::clone!(
        #[weak]
        window,
        #[weak]
        bar,
        move |_, _, _| {
            if window.is_active() && bar.wants_keyboard() && window.keyboard_mode() == KeyboardMode::Exclusive
            {
                window.set_keyboard_mode(KeyboardMode::OnDemand);
            }
        }
    ));
    window.add_controller(motion);
    let keyboard_since = Cell::new(None);
    window.connect_is_active_notify(glib::clone!(
        #[weak]
        bar,
        move |window| {
            // The list of a drop-down is a window of its own, and it has the keyboard while it is open.
            let focused_native = GtkWindowExt::focus(window).and_then(|w| w.native());
            if focused_native.is_some_and(|n| n.is::<gtk::Popover>()) {
                return;
            }
            let held_since = keyboard_since.replace(window.is_active().then(Instant::now));
            if let Some(held_since) =
                held_since.filter(|_| !window.is_active() && bar.wants_keyboard() && !bar.has_yielded_input())
            {
                handle_keyboard_loss(window, &bar, held_since);
            }
        }
    ));
    // The first handler gives the bar's shortcuts their keys before anything in the card gets them. The
    // second one gives the pill's own shortcuts the keys that nothing in the card wanted.
    let shortcut_keys = gtk::EventControllerKey::new();
    shortcut_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    shortcut_keys.connect_key_pressed(glib::clone!(
        #[weak]
        bar,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |controller, key, _, modifiers| {
            bar.report_use();
            let is_modifier = controller
                .current_event()
                .and_then(|e| e.downcast::<gdk::KeyEvent>().ok())
                .is_some_and(|e| e.is_modifier());
            let config_name = key_config_name(key, modifiers);
            let pressed_key = to_key(key, modifiers);
            let is_taken = bar.root().is_some_and(|window| {
                listening::take_key(&window, key, is_modifier, &pressed_key, config_name)
            });
            (is_taken || bar.handle_key(&pressed_key)).into()
        }
    ));
    window.add_controller(shortcut_keys);
    let unused_keys = gtk::EventControllerKey::new();
    unused_keys.connect_key_pressed(glib::clone!(
        #[weak]
        bar,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            bar.send_key_to_pill(to_key(key, modifiers));
            glib::Propagation::Proceed
        }
    ));
    window.add_controller(unused_keys);
}

fn to_key(key: gdk::Key, modifiers: gdk::ModifierType) -> Key {
    Key::from_press(&key.name().unwrap_or_default(), key.to_unicode(), held_modifiers(modifiers))
}

/// Returns the key as it is written in the user's config.
fn key_config_name(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<String> {
    Key::text_of_press(&key.name()?, key.to_unicode(), held_modifiers(modifiers))
}

fn held_modifiers(modifiers: gdk::ModifierType) -> Modifiers {
    Modifiers {
        logo: modifiers.contains(gdk::ModifierType::SUPER_MASK),
        control: modifiers.contains(gdk::ModifierType::CONTROL_MASK),
        alt: modifiers.contains(gdk::ModifierType::ALT_MASK),
        shift: modifiers.contains(gdk::ModifierType::SHIFT_MASK),
    }
}
