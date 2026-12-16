//! A pill's tab on the bar: a button with what the pill shows in it.

use crate::nodes::{self, Look};
use gtk::{accessible::Property, gdk, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{side, spoken};
use ostrobar_protocol::{look::Color, message::PointerButton, view::View};

#[derive(Debug, Clone)]
pub struct Tab {
    pub button: gtk::Button,
    pub pill: String,
    pub instance: String,
    /// The pill that's centred in its box, when one is.
    pub anchor: bool,
    look: Look,
}

impl Tab {
    pub fn new(
        pill: &str,
        instance: &str,
        anchor: bool,
        look: Look,
        used: impl Fn(PointerButton) + 'static,
    ) -> Self {
        let button = gtk::Button::new();
        button.add_css_class("tab");
        button.set_visible(false);
        let used = std::rc::Rc::new(used);
        button.connect_clicked({
            let used = used.clone();
            move |_| used(PointerButton::Left)
        });
        let others = gtk::GestureClick::builder().button(0).build();
        others.connect_released(move |gesture, _, x, y| {
            let which = match gesture.current_button() {
                gdk::BUTTON_MIDDLE => PointerButton::Middle,
                gdk::BUTTON_SECONDARY => PointerButton::Right,
                _ => return,
            };
            // (let go outside it: changed one's mind)
            if gesture.widget().is_some_and(|w| w.contains(x, y)) {
                used(which);
            }
        });
        button.add_controller(others);
        Self { button, pill: pill.into(), instance: instance.into(), anchor, look }
    }

    /// What the pill shows, or that it shows nothing now.
    pub fn show(&self, view: Option<&View>) {
        self.button.remove_css_class("nothing");
        self.button.set_sensitive(true);
        let Some(view) = view else {
            self.button.set_visible(false);
            return;
        };
        let content = nodes::tab(&view.root, &self.look);
        let across =
            if self.look.side.is_some() { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
        // a side bar left it nothing: its name's first letter stands in
        let bare = self.look.side.is_some() && content.measure(across, -1).1 == 0;
        self.put(&if bare { self.look.glyph(&side::letter(&view.name), None) } else { content });
        self.button.update_property(&[Property::Label(&spoken::tab(view))]);
        self.button.set_visible(true);
    }

    /// The pill has no program, or it ended: its name, faint.
    pub fn nothing(&self) {
        let faint = Color::theme("textFaint");
        self.put(&match self.look.side {
            Some(_) => self.look.glyph(&side::letter(&self.pill), Some(&faint)),
            None => self.look.text(&self.pill, Some(&faint)),
        });
        self.button.update_property(&[Property::Label(&self.pill)]);
        self.button.add_css_class("nothing");
        self.button.set_sensitive(false);
        self.button.set_visible(true);
    }

    fn put(&self, content: &gtk::Widget) {
        content.set_halign(gtk::Align::Center);
        content.set_valign(if self.look.side.is_some() { gtk::Align::Center } else { gtk::Align::Fill });
        self.button.set_child(Some(content));
    }
}
