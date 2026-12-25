//! The small containers and shapes in a card that GTK has no simple widget for.

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::cell::Cell;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum PaneForm {
    /// Puts the children beside each other, and continues on the next line when they don't fit.
    Flow { gap: i32 },
    /// One child on a background.
    Frame { padding: i32, radius: f32, color: gdk::RGBA },
    /// No children: a bar that is filled to a share of its length, from 0 to 1.
    MeterBar { fraction: f32, track: gdk::RGBA, color: gdk::RGBA },
    /// One child in a space with this width for each unit of height.
    AspectRatio(f32),
    /// Two children that only one is shown of: a tab's full form and its short form.
    OneOfTwo { shows_second: bool },
    #[default]
    Empty,
}

/// Returns the place of each child in this width, as x, y, width and height, and the height of them all. Each
/// child gets the full height of its row, and its `valign` decides where it is in that height.
fn flow_places(sizes: impl Iterator<Item = (i32, i32)>, gap: i32, width: i32) -> (Vec<[i32; 4]>, i32) {
    let (mut x, mut y, mut row_height, mut row_start) = (0, 0, 0, 0);
    let mut places: Vec<[i32; 4]> = Vec::new();
    for (w, h) in sizes {
        if x > 0 && x + w > width {
            places[row_start..].iter_mut().for_each(|place| place[3] = row_height);
            (x, y, row_height, row_start) = (0, y + row_height + gap, 0, places.len());
        }
        places.push([x, y, w, h]);
        x += w + gap;
        row_height = row_height.max(h);
    }
    places[row_start..].iter_mut().for_each(|place| place[3] = row_height);
    (places, y + row_height)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Pane {
        pub form: Cell<PaneForm>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Pane {
        const NAME: &'static str = "OstrobarPane";
        type Type = super::Pane;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Pane {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl Pane {
        /// Returns the children with their places in this width, and the height of them all.
        fn flow_children(&self, gap: i32, width: i32) -> (Vec<(gtk::Widget, [i32; 4])>, i32) {
            let children = self.obj().visible_children();
            let sizes = children.iter().map(|child| {
                let w = child.measure(gtk::Orientation::Horizontal, -1).1.min(width);
                (w, child.measure(gtk::Orientation::Vertical, w).1)
            });
            let (places, height) = flow_places(sizes, gap, width);
            (children.into_iter().zip(places).collect(), height)
        }
    }

    impl WidgetImpl for Pane {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let is_horizontal = orientation == gtk::Orientation::Horizontal;
            let (minimum, natural) = match self.form.get() {
                PaneForm::Empty => (0, 0),
                PaneForm::OneOfTwo { .. } => {
                    let child_sizes =
                        self.obj().all_children().into_iter().map(|child| child.measure(orientation, -1));
                    child_sizes.fold((0, 0), |(_, largest), child_size| (0, largest.max(child_size.1)))
                }
                PaneForm::MeterBar { .. } if is_horizontal => (1, 60),
                PaneForm::MeterBar { .. } => (6, 6),
                PaneForm::AspectRatio(_) if is_horizontal => (1, 60),
                PaneForm::AspectRatio(ratio) => {
                    let width = if for_size < 0 { 60 } else { for_size };
                    let height = (width as f32 / ratio).round() as i32;
                    (height, height)
                }
                PaneForm::Frame { padding, .. } => {
                    let inner_size = if for_size < 0 { -1 } else { (for_size - 2 * padding).max(0) };
                    let child = self
                        .obj()
                        .first_child()
                        .map_or((0, 0, -1, -1), |child| child.measure(orientation, inner_size));
                    (child.0 + 2 * padding, child.1 + 2 * padding)
                }
                PaneForm::Flow { gap } if is_horizontal => {
                    let child_widths =
                        self.obj().visible_children().into_iter().map(|child| child.measure(orientation, -1));
                    let total = child_widths.fold((0, -gap), |(minimum, natural), child_width| {
                        (minimum.max(child_width.0), natural + child_width.1 + gap)
                    });
                    (total.0, total.1.max(total.0))
                }
                PaneForm::Flow { gap } => {
                    let height =
                        self.flow_children(gap, if for_size < 0 { i32::MAX / 2 } else { for_size }).1;
                    (height, height)
                }
            };
            (minimum, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let place_child = |child: &gtk::Widget, [x, y, w, h]: [i32; 4]| {
                let transform = gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32));
                child.allocate(w, h, -1, Some(transform));
            };
            match self.form.get() {
                PaneForm::OneOfTwo { .. } => {
                    let children = self.obj().all_children();
                    children
                        .iter()
                        .filter(|child| child.is_child_visible())
                        .for_each(|child| place_child(child, [0, 0, width, height]));
                }
                PaneForm::Flow { gap } => {
                    self.flow_children(gap, width)
                        .0
                        .iter()
                        .for_each(|(child, place)| place_child(child, *place));
                }
                PaneForm::Frame { padding: inset, .. } => {
                    if let Some(child) = self.obj().first_child() {
                        place_child(
                            &child,
                            [inset, inset, (width - 2 * inset).max(0), (height - 2 * inset).max(0)],
                        );
                    }
                }
                PaneForm::AspectRatio(_) => {
                    if let Some(child) = self.obj().first_child() {
                        // GTK requires that a child is measured before it is placed.
                        child.measure(gtk::Orientation::Horizontal, -1);
                        place_child(&child, [0, 0, width, height]);
                    }
                }
                _ => {}
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let fill_rounded = |w: f32, h: f32, y: f32, radius: f32, color: &gdk::RGBA| {
                let rect = graphene::Rect::new(0.0, y, w, h);
                snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, radius));
                snapshot.append_color(color, &rect);
                snapshot.pop();
            };
            match self.form.get() {
                PaneForm::Frame { radius, color, .. } => fill_rounded(w, h, 0.0, radius, &color),
                PaneForm::MeterBar { fraction: share, track, color } => {
                    let (thickness, share) = (6.0_f32.min(h), share.clamp(0.0, 1.0));
                    let y = ((h - thickness) / 2.0).floor();
                    fill_rounded(w, thickness, y, thickness / 2.0, &track);
                    if share > 0.0 {
                        // Even a very small share is still visible.
                        fill_rounded((w * share).max(thickness), thickness, y, thickness / 2.0, &color);
                    }
                }
                _ => {}
            }
            self.parent_snapshot(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Pane(ObjectSubclass<imp::Pane>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Pane {
    pub fn new(form: PaneForm, role: gtk::AccessibleRole) -> Self {
        let pane: Self = glib::Object::builder().property("accessible-role", role).build();
        pane.imp().form.set(form);
        pane
    }

    pub fn set_form(&self, form: PaneForm) {
        self.imp().form.set(form);
        self.queue_resize();
    }

    /// Chooses which of the two children is shown. This is called while the bar is being laid out, so it only
    /// asks for a new layout of this widget.
    pub fn show_child(&self, shows_second: bool) {
        for (i, child) in self.all_children().iter().enumerate() {
            child.set_child_visible((i == 1) == shows_second);
        }
        if self.imp().form.replace(PaneForm::OneOfTwo { shows_second })
            != (PaneForm::OneOfTwo { shows_second })
        {
            self.queue_allocate();
        }
    }

    pub fn all_children(&self) -> Vec<gtk::Widget> {
        std::iter::successors(self.first_child(), gtk::prelude::WidgetExt::next_sibling).collect()
    }

    /// Returns the children that are visible.
    fn visible_children(&self) -> Vec<gtk::Widget> {
        self.all_children().into_iter().filter(gtk::prelude::WidgetExt::is_visible).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_child_is_as_high_as_its_row() {
        let sizes = [(50, 10), (40, 24), (60, 11)];
        let places = vec![[0, 0, 50, 24], [55, 0, 40, 24], [0, 29, 60, 11]];
        assert_eq!(flow_places(sizes.into_iter(), 5, 100), (places, 40));
    }
}
