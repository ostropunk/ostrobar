//! A bar's window: along one edge of a screen.

use crate::rail::Rail;
use gtk::{gdk, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::{layout::Edge, theme::Theme};

#[derive(Debug)]
pub struct BarWindow {
    pub window: gtk::ApplicationWindow,
    pub rail: Rail,
    pub monitor: gdk::Monitor,
    edge: Edge,
}

impl BarWindow {
    pub fn new(app: &gtk::Application, monitor: &gdk::Monitor, edge: Edge) -> Self {
        let window = gtk::ApplicationWindow::new(app);
        window.add_css_class("ostrobar");
        if edge.is_side() {
            window.add_css_class("side");
        }
        window.init_layer_shell();
        window.set_namespace(Some("ostrobar-rs"));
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
        let rail = Rail::new(edge.is_side());
        window.set_child(Some(&rail));
        Self { window, rail, monitor: monitor.clone(), edge }
    }

    /// How thick it is, and how much of the screen it keeps for itself.
    pub fn set_thickness(&self, thickness: i32) {
        self.window.set_exclusive_zone(thickness);
        if self.edge.is_side() {
            self.window.set_default_size(thickness, 1);
        } else {
            self.window.set_default_size(1, thickness);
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
