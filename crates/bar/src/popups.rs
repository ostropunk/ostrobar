//! Popups: small views that appear by themselves, under a pill's tab or in a corner of the screen. Each group
//! of popups has its own window.

use crate::{
    elements::{CardContext, Element, FormatSettings, UsedHandler},
    timer::Timer,
};
use gtk::{AccessibleAnnouncementPriority as Priority, gdk, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::{card::Rect, layout::Edge, theme::Theme};
use ostrobar_protocol::{
    message::{Corner, Popup, PopupSpot},
    node::Node,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

/// Where the popups are: under a tab, with the place given as if the bar was at the top, or at a corner of
/// the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum PopupPlace {
    Under(Edge, Rect),
    Corner(PopupSpot),
}

/// How long a popup stays.
struct PopupTimer {
    seconds: Cell<Option<f64>>,
    /// Whether the cursor is on the popup. The popup doesn't go away meanwhile.
    is_hovered: Cell<bool>,
    /// Whether the popup is hidden behind an open card. Its time stands still meanwhile.
    is_paused: Cell<bool>,
    /// How much was left when the timer last started or was paused.
    time_left: Cell<Option<Duration>>,
    started_at: Cell<Option<Instant>>,
    /// The timer that is running.
    timer: Timer,
    /// Called when the time is up.
    on_timeout: Box<dyn Fn()>,
}

impl PopupTimer {
    fn new(seconds: Option<f64>, on_timeout: impl Fn() + 'static) -> Rc<Self> {
        Rc::new(Self {
            seconds: Cell::new(seconds),
            is_hovered: Cell::default(),
            is_paused: Cell::default(),
            time_left: Cell::default(),
            started_at: Cell::default(),
            timer: Timer::default(),
            on_timeout: Box::new(on_timeout),
        })
    }

    /// Starts the time from the beginning.
    fn restart(self: &Rc<Self>) {
        let seconds = self.seconds.get().filter(|s| *s >= 0.0);
        self.time_left.set(seconds.and_then(|s| Duration::try_from_secs_f64(s).ok()));
        self.run();
    }

    /// Runs for the time that is left, unless something holds the popup.
    fn run(self: &Rc<Self>) {
        self.stop();
        let Some(time_left) = self.time_left.get() else { return };
        if self.is_hovered.get() || self.is_paused.get() {
            return;
        }
        self.started_at.set(Some(Instant::now()));
        let weak_timer = Rc::downgrade(self);
        self.timer.start(time_left, move || {
            if let Some(popup_timer) = weak_timer.upgrade() {
                (popup_timer.on_timeout)();
            }
        });
    }

    fn stop(&self) {
        self.started_at.take();
        self.timer.stop();
    }

    /// Stops the time and remembers how much is left.
    fn pause(&self) {
        self.is_paused.set(true);
        if let Some(started_at) = self.started_at.get() {
            self.time_left.set(self.time_left.get().map(|time| time.saturating_sub(started_at.elapsed())));
        }
        self.stop();
    }

    /// Goes on with the time that was left at [`Self::pause`].
    fn resume(self: &Rc<Self>) {
        if self.is_paused.replace(false) {
            // GTK doesn't always say that the cursor has left something that was hidden.
            self.is_hovered.set(false);
            self.run();
        }
    }
}

struct ShownPopup {
    popup: Popup,
    content: Element,
    frame: gtk::Box,
    timer: Rc<PopupTimer>,
}

impl Drop for ShownPopup {
    fn drop(&mut self) {
        self.timer.stop();
    }
}

pub struct Popups {
    window: gtk::Window,
    column: gtk::Box,
    context: Rc<CardContext>,
    shown_popups: Vec<ShownPopup>,
    more_content: Option<(Node, Element)>,
    keyboard_focus: Rc<KeyboardFocus>,
    on_timeout: Rc<dyn Fn(&str)>,
}

/// Whether one of the popups has the keyboard focus, so that the user can write in it.
struct KeyboardFocus {
    window: glib::WeakRef<gtk::Window>,
    monitor: gdk::Monitor,
    /// The popups' layer while they don't have the keyboard.
    resting_layer: Layer,
    /// The action that is sent when the user presses Esc or goes elsewhere. It is only set while one of the
    /// popups has the keyboard focus.
    leave_action: RefCell<Option<String>>,
    /// The popup that had the keyboard last. It doesn't get it again until its pill has taken the field away, because
    /// the user may have left it.
    focused_popup: RefCell<Option<String>>,
    context: Rc<CardContext>,
    /// A window behind the popups that covers everything else on the screen while a popup has the keyboard
    /// focus. A click on it means that the user went elsewhere.
    click_catcher: RefCell<Option<gtk::Window>>,
}

impl KeyboardFocus {
    /// Takes the keyboard. While the popups have it, they are above the window that covers the rest of the screen.
    fn take(self: &Rc<Self>, popup_id: String, leave_action: String) {
        self.focused_popup.replace(Some(popup_id));
        self.leave_action.replace(Some(leave_action));
        let click_catcher = gtk::Window::new();
        click_catcher.set_child(Some(&gtk::Box::builder().css_classes(["around"]).build()));
        click_catcher.add_css_class("ostrobar");
        click_catcher.init_layer_shell();
        click_catcher.set_namespace(Some("ostrobar-around"));
        click_catcher.set_layer(Layer::Top);
        click_catcher.set_monitor(Some(&self.monitor));
        click_catcher.set_exclusive_zone(-1);
        [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right]
            .into_iter()
            .for_each(|edge| click_catcher.set_anchor(edge, true));
        let (click, weak_focus) = (gtk::GestureClick::builder().button(0).build(), Rc::downgrade(self));
        click.connect_pressed(move |_, _, _, _| {
            weak_focus.upgrade().inspect(|focus| _ = focus.leave());
        });
        click_catcher.add_controller(click);
        click_catcher.present();
        self.click_catcher.replace(Some(click_catcher));
        self.set_window_mode(Layer::Overlay, KeyboardMode::Exclusive);
    }

    /// Gives up the keyboard, and returns the action to send if the popups had it.
    fn release(&self) -> Option<String> {
        self.set_window_mode(self.resting_layer, KeyboardMode::None);
        if let Some(click_catcher) = self.click_catcher.take() {
            click_catcher.destroy();
        }
        self.leave_action.take()
    }

    /// The user goes elsewhere. The keyboard is given up at once, because the pill may not answer. Returns whether the
    /// popups had the keyboard.
    fn leave(&self) -> bool {
        if self.leave_action.borrow().is_none() {
            return false;
        }
        let action = self.release();
        action.iter().for_each(|action| (self.context.on_used)(action, None));
        true
    }

    fn set_window_mode(&self, layer: Layer, keyboard_mode: KeyboardMode) {
        if let Some(window) = self.window.upgrade() {
            window.set_layer(layer);
            window.set_keyboard_mode(keyboard_mode);
        }
    }
}

impl Popups {
    pub fn new(
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        group: &str,
        is_above_fullscreen: bool,
        (theme, formats): (Rc<Theme>, FormatSettings),
        on_action: UsedHandler,
        on_timeout: impl Fn(&str) + 'static,
    ) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some(&crate::captures::popups_layer(group)));
        window.set_monitor(Some(monitor));
        let column = gtk::Box::new(gtk::Orientation::Vertical, theme.spacing(1.5));
        window.set_child(Some(&column));
        let size_groups = [(); 2].map(|()| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
        let [label_widths, value_widths] = size_groups;
        // A pill can't draw its own pixels in a popup.
        let on_resized = Box::new(|_: &str, _| {});
        let context = Rc::new(CardContext {
            theme,
            formats,
            label_widths,
            value_widths,
            on_used: on_action,
            on_resized,
            key_tips: Default::default(),
        });
        let keyboard_focus = Rc::new(KeyboardFocus {
            window: window.downgrade(),
            monitor: monitor.clone(),
            resting_layer: if is_above_fullscreen { Layer::Overlay } else { Layer::Top },
            leave_action: RefCell::default(),
            focused_popup: RefCell::default(),
            context: context.clone(),
            click_catcher: RefCell::default(),
        });
        keyboard_focus.release();
        let key_controller = gtk::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let focus_to_leave = keyboard_focus.clone();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape && focus_to_leave.leave() {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(key_controller);
        let focus_to_leave = keyboard_focus.clone();
        window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                focus_to_leave.leave();
            }
        });
        Self {
            window,
            column,
            context,
            shown_popups: Vec::new(),
            more_content: None,
            keyboard_focus,
            on_timeout: Rc::new(on_timeout),
        }
    }

    /// Shows these popups, and removes the others. `announced` lists what a screen reader has already said: the id
    /// of each popup, and the text.
    pub fn set_popups(
        &mut self,
        popups: &[Popup],
        more_node: Option<&Node>,
        announced: &mut Vec<(String, String)>,
    ) {
        let mut old_popups = std::mem::take(&mut self.shown_popups);
        for popup in popups {
            let old_popup = old_popups
                .iter()
                .position(|shown_popup| shown_popup.popup.id == popup.id)
                .map(|i| old_popups.remove(i));
            let shown_popup = match old_popup {
                Some(old_popup) => Self::update_popup(old_popup, popup),
                None => self.build_popup(popup),
            };
            self.shown_popups.push(shown_popup);
        }
        old_popups.iter().for_each(|shown_popup| self.column.remove(&shown_popup.frame));
        if self.more_content.as_ref().map(|(node, _)| node) != more_node {
            if let Some((_, content)) = self.more_content.take() {
                self.column.remove(&content.widget);
            }
            self.more_content = more_node.map(|node| (node.clone(), Element::new(node, &self.context)));
            if let Some((_, content)) = &self.more_content {
                content.widget.set_halign(gtk::Align::Center);
                self.column.append(&content.widget);
            }
        }
        announced.retain(|(id, _)| popups.iter().any(|popup| popup.id == *id));
        self.window.present();
        for shown_popup in &self.shown_popups {
            shown_popup.timer.resume();
            let Popup { id, view, urgent, unspoken, .. } = &shown_popup.popup;
            let announcement = (id.clone(), view.title.clone());
            if !unspoken && !announced.contains(&announcement) {
                self.announce(&view.title, if *urgent { Priority::High } else { Priority::Medium });
                announced.retain(|(announced_id, _)| announced_id != id);
                announced.push(announcement);
            }
        }
        self.update_keyboard_focus();
    }

    pub fn is_above_fullscreen(&self) -> bool {
        self.keyboard_focus.resting_layer == Layer::Overlay
    }

    /// Hides the popups until the next [`Self::set_popups`]. The window is kept, because a new one takes long to draw
    /// the first time.
    pub fn hide(&self) {
        // The user didn't go elsewhere, so the action must not be sent.
        if self.keyboard_focus.release().is_some() {
            self.keyboard_focus.focused_popup.take();
        }
        self.shown_popups.iter().for_each(|shown_popup| shown_popup.timer.pause());
        self.window.set_visible(false);
    }

    /// Makes a screen reader say the text, as soon as the window is on the screen. The window says it,
    /// because nothing is heard from an element that the screen reader hasn't asked about.
    fn announce(&self, text: &str, priority: Priority) {
        if self.window.is_mapped() {
            return self.window.announce(text, priority);
        }
        let (text, map_handler) = (text.to_owned(), Rc::new(RefCell::new(None)));
        let handler_to_remove = map_handler.clone();
        map_handler.replace(Some(self.window.connect_map(move |window| {
            handler_to_remove.take().into_iter().for_each(|handler_id| window.disconnect(handler_id));
            let (weak_window, text) = (window.downgrade(), text.clone());
            glib::idle_add_local_once(move || {
                if let Some(window) = weak_window.upgrade() {
                    window.announce(&text, priority);
                }
            });
        })));
    }

    fn build_popup(&self, popup: &Popup) -> ShownPopup {
        let content = Element::new(&popup.view.root, &self.context);
        let frame = gtk::Box::builder().accessible_role(gtk::AccessibleRole::Group).build();
        frame.add_css_class("popup");
        content.widget.set_hexpand(true);
        frame.append(&content.widget);
        self.column.append(&frame);
        let (id, on_timeout) = (popup.id.clone(), self.on_timeout.clone());
        let timer = PopupTimer::new(popup.seconds, move || on_timeout(&id));
        let motion = gtk::EventControllerMotion::new();
        let (enter_timer, leave_timer) = (timer.clone(), timer.clone());
        motion.connect_enter(move |_, _, _| {
            enter_timer.is_hovered.set(true);
            enter_timer.stop();
        });
        motion.connect_leave(move |_| {
            leave_timer.is_hovered.set(false);
            leave_timer.restart();
        });
        frame.add_controller(motion);
        timer.restart();
        let shown_popup = ShownPopup { popup: popup.clone(), content, frame, timer };
        shown_popup.update_style_and_label();
        shown_popup
    }

    fn update_popup(mut shown_popup: ShownPopup, popup: &Popup) -> ShownPopup {
        if shown_popup.popup == *popup {
            return shown_popup;
        }
        let old_widget = shown_popup.content.widget.clone();
        if shown_popup.content.update(&popup.view.root) {
            shown_popup.frame.remove(&old_widget);
            shown_popup.content.widget.set_hexpand(true);
            shown_popup.frame.append(&shown_popup.content.widget);
        }
        shown_popup.popup = popup.clone();
        shown_popup.timer.seconds.set(popup.seconds);
        shown_popup.timer.restart();
        shown_popup.update_style_and_label();
        shown_popup
    }

    /// Gives the keyboard focus to the popup that has a field to write in, but only once. If there is no such
    /// popup, the user's keyboard focus isn't touched.
    fn update_keyboard_focus(&self) {
        let wanted_focus = self.shown_popups.iter().find_map(|shown_popup| {
            Some((
                shown_popup,
                shown_popup.content.find_focus_target(shown_popup.popup.view.focus.as_ref()?)?,
            ))
        });
        let has_keyboard = self.keyboard_focus.leave_action.borrow().is_some();
        match wanted_focus {
            Some((shown_popup, field))
                if !has_keyboard
                    && self.keyboard_focus.focused_popup.borrow().as_ref() != Some(&shown_popup.popup.id) =>
            {
                let leave_action = shown_popup.content.back_action(field).unwrap_or_default();
                self.keyboard_focus.take(shown_popup.popup.id.clone(), leave_action.into());
                field.grab_focus();
            }
            Some(_) => {}
            None => {
                self.keyboard_focus.release();
                self.keyboard_focus.focused_popup.take();
            }
        }
    }

    /// Returns the width that the first popup's view asks for, and the height that is needed at that width.
    pub fn size(&self) -> (i32, i32) {
        let width = self
            .shown_popups
            .first()
            .map_or(1, |shown_popup| self.context.theme.card_width(shown_popup.popup.view.width));
        (width, self.column.measure(gtk::Orientation::Vertical, width).1.max(1))
    }

    pub fn place_window(&self, place: &PopupPlace) {
        let (width, height) = self.size();
        self.window.set_default_size(width, height);
        let (margins, exclusive_zone) = match place {
            PopupPlace::Under(edge, rect) => {
                let (edge_side, start_side) = if edge.is_side() {
                    (if *edge == Edge::Left { LayerEdge::Left } else { LayerEdge::Right }, LayerEdge::Top)
                } else {
                    (if *edge == Edge::Top { LayerEdge::Top } else { LayerEdge::Bottom }, LayerEdge::Left)
                };
                // The place is measured from the edge of the screen itself, not from the edge of the bar.
                ([(edge_side, rect.y as i32), (start_side, rect.x as i32)], -1)
            }
            PopupPlace::Corner(spot) => {
                let margin_or_default = |chosen_margin: Option<f64>| {
                    chosen_margin
                        .filter(|n| *n >= 0.0)
                        .map_or(self.context.theme.sizes.panel_margin, |n| n as i32)
                };
                let is_top = matches!(spot.corner, Corner::TopLeft | Corner::TopRight);
                let is_left = matches!(spot.corner, Corner::TopLeft | Corner::BottomLeft);
                let margins = [
                    (if is_top { LayerEdge::Top } else { LayerEdge::Bottom }, margin_or_default(spot.y)),
                    (if is_left { LayerEdge::Left } else { LayerEdge::Right }, margin_or_default(spot.x)),
                ];
                (margins, 0)
            }
        };
        self.window.set_exclusive_zone(exclusive_zone);
        for edge in [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right] {
            let margin = margins.iter().find(|(side, _)| *side == edge).map(|(_, margin)| *margin);
            self.window.set_anchor(edge, margin.is_some());
            self.window.set_margin(edge, margin.unwrap_or(0));
        }
        self.order_popups(margins[0].0 == LayerEdge::Bottom);
    }

    /// Puts the first popup nearest the edge of the screen that they are at, and `more_content` after the
    /// last one.
    fn order_popups(&self, from_bottom: bool) {
        let mut widgets: Vec<gtk::Widget> =
            self.shown_popups.iter().map(|shown_popup| shown_popup.frame.clone().upcast()).collect();
        widgets.extend(self.more_content.as_ref().map(|(_, content)| content.widget.clone()));
        if from_bottom {
            widgets.reverse();
        }
        let mut previous_widget: Option<&gtk::Widget> = None;
        for widget in &widgets {
            self.column.reorder_child_after(widget, previous_widget);
            previous_widget = Some(widget);
        }
    }
}

impl ShownPopup {
    fn update_style_and_label(&self) {
        if self.popup.urgent {
            self.frame.add_css_class("urgent");
        } else {
            self.frame.remove_css_class("urgent");
        }
        self.frame.update_property(&[gtk::accessible::Property::Label(&self.popup.view.title)]);
    }
}

impl Drop for Popups {
    fn drop(&mut self) {
        self.hide();
        self.window.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_stands_still_while_a_popup_is_hidden() {
        crate::timer::with_main_loop(check_that_the_time_stands_still);
    }

    fn check_that_the_time_stands_still(context: &glib::MainContext) {
        let timeout_count = Rc::new(Cell::new(0));
        let popup_timer = PopupTimer::new(Some(60.0), {
            let timeout_count = timeout_count.clone();
            move || timeout_count.set(timeout_count.get() + 1)
        });
        let whole_time = Duration::from_secs(60);
        popup_timer.restart();
        std::thread::sleep(Duration::from_millis(5));
        popup_timer.pause();
        let time_left = popup_timer.time_left.get().unwrap();
        assert!(time_left <= whole_time - Duration::from_millis(5), "{time_left:?}");

        std::thread::sleep(Duration::from_millis(5));
        popup_timer.pause();
        assert_eq!(popup_timer.time_left.get(), Some(time_left), "no time passes while it is hidden");
        popup_timer.resume();
        assert!(popup_timer.timer.is_running());
        assert_eq!(popup_timer.time_left.get(), Some(time_left));

        // GTK can say that the cursor has left the popup after it was hidden, and that starts its time again.
        popup_timer.pause();
        popup_timer.restart();
        assert!(!popup_timer.timer.is_running());
        popup_timer.resume();
        assert!(popup_timer.timer.is_running());
        assert_eq!(popup_timer.time_left.get(), Some(whole_time));

        // The time runs out as usual afterwards.
        popup_timer.pause();
        popup_timer.time_left.set(Some(Duration::from_millis(1)));
        popup_timer.resume();
        while popup_timer.timer.is_running() {
            context.iteration(true);
        }
        assert_eq!(timeout_count.get(), 1);

        // A popup without a time stays.
        popup_timer.seconds.set(None);
        popup_timer.restart();
        popup_timer.pause();
        popup_timer.resume();
        assert!(!popup_timer.timer.is_running());
    }
}
