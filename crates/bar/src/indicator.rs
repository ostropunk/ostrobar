//! Shows a level, such as the volume, on top of everything for a moment. It is used where the bar can't be
//! seen.

use crate::{
    elements::{CardContext, Element, FormatSettings},
    timer::Timer,
};
use gtk::{cairo, gdk, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::theme::Theme;
use ostrobar_protocol::{
    look::{Align, Color, TextSize},
    node::{Kind, Node},
};
use std::rc::Rc;

pub struct Indicator {
    window: gtk::Window,
    content: Element,
    monitor: gdk::Monitor,
    /// The timer that removes the indicator.
    pub removal_timer: Timer,
}

impl Indicator {
    /// Shows a new indicator, along the bottom of the screen if `is_at_bottom` is set and otherwise along the top.
    pub fn new(
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        is_at_bottom: bool,
        (theme, formats): (Rc<Theme>, FormatSettings),
        node: &Node,
    ) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some(crate::captures::INDICATOR_LAYER));
        window.set_layer(Layer::Overlay);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        let edge = if is_at_bottom { Edge::Bottom } else { Edge::Top };
        window.set_anchor(edge, true);
        window.set_margin(edge, theme.scaled_px(24.0));
        let container = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        container.add_css_class("indicator");
        container.set_size_request(theme.scaled_px(260.0), theme.scaled_px(48.0));
        let new_size_group = || gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let context = CardContext {
            theme,
            formats,
            label_widths: new_size_group(),
            value_widths: new_size_group(),
            on_used: Box::new(|_, _| {}),
            on_resized: Box::new(|_, _| {}),
            key_tips: Default::default(),
        };
        let content = Element::new(node, &Rc::new(context));
        content.widget.set_hexpand(true);
        container.append(&content.widget);
        window.set_child(Some(&container));
        // Clicks go through the indicator, to what is under it.
        window.connect_map(|window| {
            if let Some(surface) = window.surface() {
                surface.set_input_region(Some(&cairo::Region::create()));
            }
        });
        window.present();
        Self { window, content, monitor: monitor.clone(), removal_timer: Timer::default() }
    }

    /// Shows another level in this indicator. Returns false if the indicator is on another screen, and then
    /// nothing changes.
    pub fn update_level(&mut self, monitor: &gdk::Monitor, node: &Node) -> bool {
        let is_same_monitor = self.monitor == *monitor;
        if is_same_monitor {
            self.content.update(node);
        }
        is_same_monitor
    }
}

impl Drop for Indicator {
    fn drop(&mut self) {
        self.removal_timer.stop();
        self.window.destroy();
    }
}

/// Makes what the indicator shows: an icon, a meter and a text. `is_off` makes them faint.
pub fn indicator_node(icon: String, level: f64, text: String, is_off: bool) -> Node {
    let color = |color_role| Some(Color::theme(if is_off { "textFaint" } else { color_role }));
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    let meter = Kind::Meter { label: String::new(), value: level, text: None, color: color("accent") };
    let children = vec![
        Kind::Glyph { icon, size: TextSize::Title, color: color("text"), breathes: false }.into(),
        Node::from(meter).spoken(text.clone()).grow(),
        Kind::Text { text, size: TextSize::Body, color: color("text"), bold: false, wrap: false }.into(),
    ];
    Kind::Line { gap: 4.0, align: Align::Center, wrap: false, children }.into()
}
