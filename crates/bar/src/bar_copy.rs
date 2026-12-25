//! A copy of the bar without the pills that are hidden in captures. While a pill is hidden, captures show the copy instead of the bar.
//! It lies right under the bar, where the user doesn't see it.

use crate::{captures::BAR_COPY_LAYER, screen_bar::ScreenBar};
use gtk::{cairo, gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use ostrobar_compositor::Area;
use ostrobar_core::layout::Edge;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct BarPicture {
        pub drawing: RefCell<Option<gsk::RenderNode>>,
        /// Where the bar's window is on the screen. None until that is known, and then nothing is drawn.
        pub offset: Cell<Option<(i32, i32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for BarPicture {
        const NAME: &'static str = "OstrobarBarPicture";
        type Type = super::BarPicture;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for BarPicture {}

    impl WidgetImpl for BarPicture {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if let (Some(drawing), Some((x, y))) = (self.drawing.borrow().as_ref(), self.offset.get()) {
                snapshot.translate(&graphene::Point::new(x as f32, y as f32));
                snapshot.append_node(drawing);
            }
        }
    }
}

glib::wrapper! {
    /// Shows what a bar has drawn for its copy.
    pub struct BarPicture(ObjectSubclass<imp::BarPicture>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl BarPicture {
    pub fn set_drawing(&self, drawing: Option<gsk::RenderNode>) {
        self.imp().drawing.replace(drawing);
        self.queue_draw();
    }
}

/// The window of the copy. It covers the whole screen, as the bar's own window does for its cards.
#[derive(Debug)]
pub struct BarCopy {
    window: gtk::Window,
    picture: BarPicture,
}

impl BarCopy {
    pub fn new(app: &gtk::Application, monitor: &gdk::Monitor, layer: Layer) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some(BAR_COPY_LAYER));
        window.set_layer(layer);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        for edge in [LayerEdge::Top, LayerEdge::Bottom, LayerEdge::Left, LayerEdge::Right] {
            window.set_anchor(edge, true);
        }
        // The cursor only meets the bar itself.
        window.connect_map(|window| {
            if let Some(surface) = window.surface() {
                surface.set_input_region(Some(&cairo::Region::create()));
            }
        });
        let picture: BarPicture = glib::Object::new();
        window.set_child(Some(&picture));
        window.present();
        Self { window, picture }
    }

    /// Has the bar draw its copy here, without these pills.
    pub fn follow(&self, bar: &ScreenBar, left_out_pills: BTreeSet<String>) {
        bar.set_copy(Some((self.picture.clone(), left_out_pills)));
    }

    pub fn set_layer(&self, layer: Layer) {
        self.window.set_layer(layer);
    }

    /// Puts the picture where the bar is on the screen. Another bar on the same screen can have pushed it aside.
    pub fn set_offset(&self, offset: (i32, i32)) {
        if self.picture.imp().offset.replace(Some(offset)) != Some(offset) {
            self.picture.queue_draw();
        }
    }
}

impl Drop for BarCopy {
    fn drop(&mut self) {
        self.window.destroy();
    }
}

/// Finds out how far a bar's window is from the corner of its screen. `areas` are those of all bars, `size` is the size of the
/// window and `screen` is the area of its screen. Two bars of the same size are along opposite edges, and each is as near to its own as it can be.
pub fn bar_offset(areas: &[Area], edge: Edge, size: (i32, i32), screen: Area) -> Option<(i32, i32)> {
    let size = (i64::from(size.0), i64::from(size.1));
    let is_on_screen = |area: &&Area| {
        let center = (area.x + area.width / 2, area.y + area.height / 2);
        (screen.x..screen.x + screen.width).contains(&center.0)
            && (screen.y..screen.y + screen.height).contains(&center.1)
    };
    let fitting_areas = areas.iter().filter(is_on_screen).filter(|area| (area.width, area.height) == size);
    let area = fitting_areas.max_by_key(|area| match edge {
        Edge::Top => area.y,
        Edge::Bottom => -area.y,
        Edge::Left => area.x,
        Edge::Right => -area.x,
    })?;
    Some(((area.x - screen.x) as i32, (area.y - screen.y) as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bar_is_found_among_the_others() {
        let area = |x, y, width, height| Area { x, y, width, height };
        let screen = area(1000, 0, 800, 600);
        // The bar at the top came first, then the left one, and then the one at the bottom.
        let bars = [area(1000, 0, 800, 600), area(1000, 30, 800, 570), area(1040, 0, 760, 600)];
        let other_screen = area(0, 0, 800, 600);
        let areas = [&bars[..], &[other_screen]].concat();
        assert_eq!(bar_offset(&areas, Edge::Top, (800, 600), screen), Some((0, 0)));
        assert_eq!(bar_offset(&areas, Edge::Left, (800, 570), screen), Some((0, 30)));
        assert_eq!(bar_offset(&areas, Edge::Bottom, (760, 600), screen), Some((40, 0)));
        assert_eq!(bar_offset(&areas, Edge::Top, (10, 10), screen), None, "it isn't on the screen yet");
        // Another program has a panel of its own at the top, so the bars there have the same size but not the same place.
        let areas = [area(1000, 20, 800, 600), area(1000, 0, 800, 600)];
        assert_eq!(bar_offset(&areas, Edge::Top, (800, 600), screen), Some((0, 20)));
        assert_eq!(bar_offset(&areas, Edge::Bottom, (800, 600), screen), Some((0, 0)));
    }
}
