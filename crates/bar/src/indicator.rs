//! Shows a level, such as the volume, on top of everything for a moment. It is used where the bar can't be
//! seen.

use crate::elements::{Kit, Live, Says};
use gtk::{cairo, gdk, glib, prelude::*};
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
    live: Live,
    monitor: gdk::Monitor,
    /// The timer that removes the indicator.
    pub goes: Option<glib::SourceId>,
}

impl Indicator {
    /// Shows a new indicator, along the bottom of the screen if `below` is set and otherwise along the top.
    pub fn new(
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        below: bool,
        (theme, says): (Rc<Theme>, Says),
        node: &Node,
    ) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some("ostrobar-indicator"));
        window.set_layer(Layer::Overlay);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        let edge = if below { Edge::Bottom } else { Edge::Top };
        window.set_anchor(edge, true);
        window.set_margin(edge, theme.px(24.0));
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.add_css_class("indicator");
        content.set_size_request(theme.px(260.0), theme.px(48.0));
        let group = || gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let kit = Kit {
            theme,
            says,
            names: group(),
            values: group(),
            used: Box::new(|_, _| {}),
            laid: Box::new(|_, _| {}),
            tips: Default::default(),
        };
        let live = Live::new(node, &Rc::new(kit));
        live.widget.set_hexpand(true);
        content.append(&live.widget);
        window.set_child(Some(&content));
        // Clicks go through the indicator, to what is under it.
        window.connect_map(|window| {
            if let Some(surface) = window.surface() {
                surface.set_input_region(Some(&cairo::Region::create()));
            }
        });
        window.present();
        Self { window, live, monitor: monitor.clone(), goes: None }
    }

    /// Shows another level in this indicator. Returns false if the indicator is on another screen, and then
    /// nothing changes.
    pub fn set(&mut self, monitor: &gdk::Monitor, node: &Node) -> bool {
        let here = self.monitor == *monitor;
        if here {
            self.live.set(node);
        }
        here
    }
}

impl Drop for Indicator {
    fn drop(&mut self) {
        if let Some(goes) = self.goes.take() {
            goes.remove();
        }
        self.window.destroy();
    }
}

/// Makes what the indicator shows: an icon, a meter and a text. `off` makes them faint.
pub fn node(icon: String, level: f64, text: String, off: bool) -> Node {
    let color = |on| Some(Color::theme(if off { "textFaint" } else { on }));
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    let meter = Kind::Meter { label: String::new(), value: level, text: None, color: color("accent") };
    let children = vec![
        Kind::Glyph { icon, size: TextSize::Title, color: color("text"), breathes: false }.into(),
        Node::from(meter).spoken(text.clone()).grow(),
        Kind::Text { text, size: TextSize::Body, color: color("text"), bold: false, wrap: false }.into(),
    ];
    Kind::Line { gap: 4.0, align: Align::Center, wrap: false, children }.into()
}
