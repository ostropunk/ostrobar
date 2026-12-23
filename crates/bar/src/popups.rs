//! Popups: small views that appear by themselves, under a pill's tab or in a corner of the screen. Each group
//! of popups has its own window.

use crate::elements::{Kit, Live, Says, Used};
use gtk::{AccessibleAnnouncementPriority as Priority, gdk, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::{card::Rect, layout::Edge, theme::Theme};
use ostrobar_protocol::{
    message::{Corner, Popup, Spot},
    node::Node,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// Where the popups are: under a tab, with the place given as if the bar was at the top, or at a corner of
/// the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum At {
    Under(Edge, Rect),
    Corner(Spot),
}

/// How long a popup stays.
struct Time {
    seconds: Cell<Option<f64>>,
    /// Whether the pointer is on the popup. The popup doesn't go away meanwhile.
    held: Cell<bool>,
    /// The timer that is running.
    goes: RefCell<Option<glib::SourceId>>,
    /// Called when the time is up.
    gone: Box<dyn Fn()>,
}

impl Time {
    /// Starts the time from the beginning.
    fn begin(self: &Rc<Self>) {
        self.stop();
        let seconds = self.seconds.get().filter(|s| s.is_finite() && *s >= 0.0 && !self.held.get());
        let Some(time) = seconds.and_then(|s| Duration::try_from_secs_f64(s).ok()) else { return };
        let this = Rc::downgrade(self);
        let goes = glib::timeout_add_local_once(time, move || {
            if let Some(this) = this.upgrade() {
                // This timer has run out, so it must not be removed later.
                this.goes.take();
                (this.gone)();
            }
        });
        self.goes.replace(Some(goes));
    }

    fn stop(&self) {
        if let Some(goes) = self.goes.take() {
            goes.remove();
        }
    }
}

struct One {
    popup: Popup,
    live: Live,
    frame: gtk::Box,
    time: Rc<Time>,
}

impl Drop for One {
    fn drop(&mut self) {
        self.time.stop();
    }
}

pub struct Popups {
    window: gtk::Window,
    column: gtk::Box,
    kit: Rc<Kit>,
    all: Vec<One>,
    more: Option<(Node, Live)>,
    /// The action that is sent when the user presses Esc or goes elsewhere. It is only set while one of the
    /// popups has the keyboard focus.
    back: Rc<RefCell<Option<String>>>,
    gone: Rc<dyn Fn(&str)>,
    /// Whether the popups are above fullscreen windows.
    over: bool,
    monitor: gdk::Monitor,
    /// A window behind the popups that covers everything else on the screen while a popup has the keyboard
    /// focus. A click on it means that the user went elsewhere.
    around: RefCell<Option<gtk::Window>>,
    leave: Rc<dyn Fn() -> bool>,
}

impl Popups {
    pub fn new(
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        group: &str,
        over: bool,
        (theme, says): (Rc<Theme>, Says),
        used: Used,
        gone: impl Fn(&str) + 'static,
    ) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some(&crate::captures::popups(group)));
        window.set_monitor(Some(monitor));
        let column = gtk::Box::new(gtk::Orientation::Vertical, theme.space(1.5));
        window.set_child(Some(&column));
        let groups = [(); 2].map(|()| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
        let [names, values] = groups;
        // A pill can't draw its own pixels in a popup.
        let laid = Box::new(|_: &str, _| {});
        let kit = Rc::new(Kit { theme, says, names, values, used, laid, tips: Default::default() });
        let back: Rc<RefCell<Option<String>>> = Rc::default();
        let leave: Rc<dyn Fn() -> bool> = Rc::new({
            let (kit, back) = (kit.clone(), back.clone());
            move || {
                let action = back.take();
                action.iter().for_each(|action| (kit.used)(action, None));
                action.is_some()
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let esc = leave.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape && esc() {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);
        let away = leave.clone();
        window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                away();
            }
        });
        let popups = Self {
            window,
            column,
            kit,
            all: Vec::new(),
            more: None,
            back,
            gone: Rc::new(gone),
            over,
            monitor: monitor.clone(),
            around: RefCell::default(),
            leave,
        };
        popups.take(false);
        popups
    }

    /// Shows these popups, and removes the others. `told` lists what a screen reader has already said: the id
    /// of each popup, and the text.
    pub fn set(&mut self, popups: &[Popup], more: Option<&Node>, told: &mut Vec<(String, String)>) {
        let mut before = std::mem::take(&mut self.all);
        for popup in popups {
            let had = before.iter().position(|one| one.popup.id == popup.id).map(|i| before.remove(i));
            let one = match had {
                Some(one) => Self::changed(one, popup),
                None => self.made(popup),
            };
            self.all.push(one);
        }
        before.iter().for_each(|one| self.column.remove(&one.frame));
        if self.more.as_ref().map(|(node, _)| node) != more {
            if let Some((_, live)) = self.more.take() {
                self.column.remove(&live.widget);
            }
            self.more = more.map(|node| (node.clone(), Live::new(node, &self.kit)));
            if let Some((_, live)) = &self.more {
                live.widget.set_halign(gtk::Align::Center);
                self.column.append(&live.widget);
            }
        }
        told.retain(|(id, _)| popups.iter().any(|popup| popup.id == *id));
        self.window.present();
        for one in &self.all {
            let Popup { id, view, urgent, silent, .. } = &one.popup;
            let said = (id.clone(), view.name.clone());
            if !silent && !told.contains(&said) {
                self.say(&view.name, if *urgent { Priority::High } else { Priority::Medium });
                told.retain(|(told, _)| told != id);
                told.push(said);
            }
        }
        self.keyboard();
    }

    /// Makes a screen reader say the text, as soon as the window is on the screen. The window says it,
    /// because nothing is heard from an element that the screen reader hasn't asked about.
    fn say(&self, text: &str, how: Priority) {
        if self.window.is_mapped() {
            return self.window.announce(text, how);
        }
        let (text, waits) = (text.to_owned(), Rc::new(RefCell::new(None)));
        let its = waits.clone();
        waits.replace(Some(self.window.connect_map(move |window| {
            its.take().into_iter().for_each(|id| window.disconnect(id));
            let (window, text) = (window.downgrade(), text.clone());
            glib::idle_add_local_once(move || {
                if let Some(window) = window.upgrade() {
                    window.announce(&text, how);
                }
            });
        })));
    }

    fn made(&self, popup: &Popup) -> One {
        let live = Live::new(&popup.view.root, &self.kit);
        let frame = gtk::Box::builder().accessible_role(gtk::AccessibleRole::Group).build();
        frame.add_css_class("popup");
        live.widget.set_hexpand(true);
        frame.append(&live.widget);
        self.column.append(&frame);
        let (id, gone) = (popup.id.clone(), self.gone.clone());
        let time = Rc::new(Time {
            seconds: Cell::new(popup.seconds),
            held: Cell::new(false),
            goes: RefCell::default(),
            gone: Box::new(move || gone(&id)),
        });
        let pointer = gtk::EventControllerMotion::new();
        let (enters, leaves) = (time.clone(), time.clone());
        pointer.connect_enter(move |_, _, _| {
            enters.held.set(true);
            enters.stop();
        });
        pointer.connect_leave(move |_| {
            leaves.held.set(false);
            leaves.begin();
        });
        frame.add_controller(pointer);
        time.begin();
        let one = One { popup: popup.clone(), live, frame, time };
        one.look();
        one
    }

    fn changed(mut one: One, popup: &Popup) -> One {
        if one.popup == *popup {
            return one;
        }
        let before = one.live.widget.clone();
        if one.live.set(&popup.view.root) {
            one.frame.remove(&before);
            one.live.widget.set_hexpand(true);
            one.frame.append(&one.live.widget);
        }
        one.popup = popup.clone();
        one.time.seconds.set(popup.seconds);
        one.time.begin();
        one.look();
        one
    }

    /// Gives the keyboard focus to the popup that has a field to write in, but only once. If there is no such
    /// popup, the user's keyboard focus isn't touched.
    fn keyboard(&self) {
        let wants =
            self.all.iter().find_map(|one| Some((one, one.live.find(one.popup.view.focus.as_ref()?)?)));
        let had = self.back.borrow().is_some();
        match wants {
            Some((one, field)) if !had => {
                self.back.replace(Some(one.live.back(field).unwrap_or_default().into()));
                self.take(true);
                field.grab_focus();
            }
            Some(_) => {}
            None => {
                self.back.take();
                self.take(false);
            }
        }
    }

    /// Takes or gives up the keyboard. While the popups have it, they are above the window that covers the
    /// rest of the screen and catches clicks elsewhere.
    fn take(&self, takes: bool) {
        self.window.set_layer(if takes || self.over { Layer::Overlay } else { Layer::Top });
        self.window.set_keyboard_mode(if takes { KeyboardMode::Exclusive } else { KeyboardMode::None });
        let around = takes.then(|| {
            let around = gtk::Window::new();
            around.set_child(Some(&gtk::Box::builder().css_classes(["around"]).build()));
            around.add_css_class("ostrobar");
            around.init_layer_shell();
            around.set_namespace(Some("ostrobar-around"));
            around.set_layer(Layer::Top);
            around.set_monitor(Some(&self.monitor));
            around.set_exclusive_zone(-1);
            [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right]
                .into_iter()
                .for_each(|edge| around.set_anchor(edge, true));
            let (click, leave) = (gtk::GestureClick::builder().button(0).build(), self.leave.clone());
            click.connect_pressed(move |_, _, _, _| {
                leave();
            });
            around.add_controller(click);
            around.present();
            around
        });
        if let Some(before) = self.around.replace(around) {
            before.destroy();
        }
    }

    /// Returns the width that the first popup's view asks for, and the height that is needed at that width.
    pub fn size(&self) -> (i32, i32) {
        let wide = self.all.first().map_or(1, |one| self.kit.theme.card(one.popup.view.width));
        (wide, self.column.measure(gtk::Orientation::Vertical, wide).1.max(1))
    }

    pub fn put(&self, at: &At) {
        let (wide, high) = self.size();
        self.window.set_default_size(wide, high);
        let (sides, zone) = match at {
            At::Under(edge, rect) => {
                let (across, along) = if edge.is_side() {
                    (if *edge == Edge::Left { LayerEdge::Left } else { LayerEdge::Right }, LayerEdge::Top)
                } else {
                    (if *edge == Edge::Top { LayerEdge::Top } else { LayerEdge::Bottom }, LayerEdge::Left)
                };
                // The place is measured from the edge of the screen itself, not from the edge of the bar.
                ([(across, rect.y as i32), (along, rect.x as i32)], -1)
            }
            At::Corner(spot) => {
                let margin = |said: Option<f64>| {
                    said.filter(|n| *n >= 0.0).map_or(self.kit.theme.sizes.panel_margin, |n| n as i32)
                };
                let top = matches!(spot.corner, Corner::TopLeft | Corner::TopRight);
                let left = matches!(spot.corner, Corner::TopLeft | Corner::BottomLeft);
                let sides = [
                    (if top { LayerEdge::Top } else { LayerEdge::Bottom }, margin(spot.y)),
                    (if left { LayerEdge::Left } else { LayerEdge::Right }, margin(spot.x)),
                ];
                (sides, 0)
            }
        };
        self.window.set_exclusive_zone(zone);
        for edge in [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right] {
            let margin = sides.iter().find(|(side, _)| *side == edge).map(|(_, margin)| *margin);
            self.window.set_anchor(edge, margin.is_some());
            self.window.set_margin(edge, margin.unwrap_or(0));
        }
        self.order(sides[0].0 == LayerEdge::Bottom);
    }

    /// Puts the first popup nearest the edge of the screen that they are at, and `more` after the last one.
    fn order(&self, upwards: bool) {
        let mut all: Vec<gtk::Widget> = self.all.iter().map(|one| one.frame.clone().upcast()).collect();
        all.extend(self.more.as_ref().map(|(_, live)| live.widget.clone()));
        if upwards {
            all.reverse();
        }
        let mut before: Option<&gtk::Widget> = None;
        for widget in &all {
            self.column.reorder_child_after(widget, before);
            before = Some(widget);
        }
    }
}

impl One {
    fn look(&self) {
        if self.popup.urgent {
            self.frame.add_css_class("urgent");
        } else {
            self.frame.remove_css_class("urgent");
        }
        self.frame.update_property(&[gtk::accessible::Property::Label(&self.popup.view.name)]);
    }
}

impl Drop for Popups {
    fn drop(&mut self) {
        // The user didn't go elsewhere, so the action must not be sent.
        self.back.take();
        if let Some(around) = self.around.take() {
            around.destroy();
        }
        self.window.destroy();
    }
}
