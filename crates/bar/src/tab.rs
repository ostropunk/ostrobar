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

    /// What the pill shows, or that it shows nothing now. `wrong`: in words, for one that shows this still
    /// but doesn't answer.
    pub fn show(&self, view: Option<&View>, wrong: Option<&str>) {
        let Some(view) = view else {
            self.button.set_visible(false);
            return;
        };
        let content = nodes::tab(&view.root, &self.look);
        let way = way(self.look.side.is_some());
        // a side bar left it nothing: its name's first letter stands in
        let bare = self.look.side.is_some() && content.measure(way, -1).1 == 0;
        let content = if bare { self.look.glyph(&side::letter(&view.name), None) } else { content };
        let said = spoken::tab(view);
        match wrong {
            None => self.put(&content, &said, true),
            Some(wrong) => {
                content.set_opacity(0.5);
                let both = gtk::Box::new(way, self.look.theme.space(1.5));
                both.append(&self.warning());
                both.append(&content);
                self.put(both.upcast_ref(), &format!("{wrong}. {said}"), true);
            }
        }
    }

    /// A ⚠ for one that isn't running, and what that is in words.
    pub fn trouble(&self, wrong: &str) {
        self.put(&self.warning(), wrong, true);
    }

    /// There's no program for it yet: its name, faint.
    pub fn nothing(&self) {
        let faint = Color::theme("textFaint");
        let content = match self.look.side {
            Some(_) => self.look.glyph(&side::letter(&self.pill), Some(&faint)),
            None => self.look.text(&self.pill, Some(&faint)),
        };
        self.put(&content, &self.pill, false);
    }

    /// The ⚠ box's: how many things are wrong.
    pub fn problems(&self, count: usize, said: &str) {
        let way = way(self.look.side.is_some());
        let both = gtk::Box::new(way, self.look.theme.space(1.5));
        both.append(&self.warning());
        if count > 1 {
            both.append(&self.look.text(&count.to_string(), None));
        }
        self.put(both.upcast_ref(), said, true);
    }

    fn warning(&self) -> gtk::Widget {
        let icon = self.look.theme.icon("warning").unwrap_or("!");
        self.look.glyph(icon, Some(&Color::theme("warning")))
    }

    fn put(&self, content: &gtk::Widget, said: &str, usable: bool) {
        content.set_halign(gtk::Align::Center);
        content.set_valign(if self.look.side.is_some() { gtk::Align::Center } else { gtk::Align::Fill });
        self.button.set_child(Some(content));
        self.button.update_property(&[Property::Label(said)]);
        if usable {
            self.button.remove_css_class("nothing");
        } else {
            self.button.add_css_class("nothing");
        }
        self.button.set_sensitive(usable);
        self.button.set_visible(true);
    }
}

/// The way a bar's things go.
fn way(side: bool) -> gtk::Orientation {
    if side { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal }
}
