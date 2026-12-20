//! The small containers and shapes of a card that GTK has no plain one for.

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_protocol::look::Align;
use std::cell::Cell;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Form {
    /// Side by side, and on the next line what doesn't fit.
    Flow { gap: i32, align: Align },
    /// One child on a background.
    Frame { padding: i32, radius: f32, color: gdk::RGBA },
    /// No child: a share of a track, filled.
    Share { share: f32, track: gdk::RGBA, color: gdk::RGBA },
    /// One child, in room of this width for a height of 1.
    Ratio(f32),
    /// Two children, one of them shown: a tab in full, and short.
    Either { second: bool },
    #[default]
    Nothing,
}

/// Where what has these sizes goes in this width: x, y, width and height. And how high that makes it.
fn flow(sizes: impl Iterator<Item = (i32, i32)>, gap: i32, align: Align, width: i32) -> (Vec<[i32; 4]>, i32) {
    let (mut x, mut y, mut high, mut first) = (0, 0, 0, 0);
    let mut all: Vec<[i32; 4]> = Vec::new();
    let settle = |row: &mut [[i32; 4]], high: i32| {
        for [_, y, _, h] in row {
            *y += match align {
                Align::Start => 0,
                Align::Center => (high - *h) / 2,
                Align::End => high - *h,
                Align::Fill => {
                    *h = high;
                    0
                }
            };
        }
    };
    for (w, h) in sizes {
        if x > 0 && x + w > width {
            settle(&mut all[first..], high);
            (x, y, high, first) = (0, y + high + gap, 0, all.len());
        }
        all.push([x, y, w, h]);
        x += w + gap;
        high = high.max(h);
    }
    settle(&mut all[first..], high);
    (all, y + high)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Pane {
        pub form: Cell<Form>,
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
        /// Where each child goes in this width, and how high that makes it.
        fn flow(&self, gap: i32, align: Align, width: i32) -> (Vec<(gtk::Widget, [i32; 4])>, i32) {
            let children = self.obj().children();
            let sizes = children.iter().map(|child| {
                let w = child.measure(gtk::Orientation::Horizontal, -1).1.min(width);
                (w, child.measure(gtk::Orientation::Vertical, w).1)
            });
            let (places, height) = flow(sizes, gap, align, width);
            (children.into_iter().zip(places).collect(), height)
        }
    }

    impl WidgetImpl for Pane {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, way: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let across = way == gtk::Orientation::Horizontal;
            let (least, natural) = match self.form.get() {
                Form::Nothing => (0, 0),
                Form::Either { .. } => {
                    let each = self.obj().all().into_iter().map(|c| c.measure(way, -1));
                    each.fold((0, 0), |(_, most), m| (0, most.max(m.1)))
                }
                Form::Share { .. } if across => (1, 60),
                Form::Share { .. } => (6, 6),
                Form::Ratio(_) if across => (1, 60),
                Form::Ratio(ratio) => {
                    let width = if for_size < 0 { 60 } else { for_size };
                    let height = (width as f32 / ratio).round() as i32;
                    (height, height)
                }
                Form::Frame { padding, .. } => {
                    let inner = if for_size < 0 { -1 } else { (for_size - 2 * padding).max(0) };
                    let child = self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(way, inner));
                    (child.0 + 2 * padding, child.1 + 2 * padding)
                }
                Form::Flow { gap, .. } if across => {
                    let widths = self.obj().children().into_iter().map(|c| c.measure(way, -1));
                    let all = widths.fold((0, -gap), |(least, all), w| (least.max(w.0), all + w.1 + gap));
                    (all.0, all.1.max(all.0))
                }
                Form::Flow { gap, align } => {
                    let height = self.flow(gap, align, if for_size < 0 { i32::MAX / 2 } else { for_size }).1;
                    (height, height)
                }
            };
            (least, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let place = |child: &gtk::Widget, [x, y, w, h]: [i32; 4]| {
                let at = gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32));
                child.allocate(w, h, -1, Some(at));
            };
            match self.form.get() {
                Form::Either { .. } => {
                    let all = self.obj().all();
                    all.iter().filter(|c| c.is_child_visible()).for_each(|c| place(c, [0, 0, width, height]));
                }
                Form::Flow { gap, align } => {
                    self.flow(gap, align, width).0.iter().for_each(|(c, at)| place(c, *at));
                }
                Form::Frame { padding: p, .. } => {
                    if let Some(child) = self.obj().first_child() {
                        place(&child, [p, p, (width - 2 * p).max(0), (height - 2 * p).max(0)]);
                    }
                }
                Form::Ratio(_) => {
                    if let Some(child) = self.obj().first_child() {
                        // (GTK wants each child measured before it's placed)
                        child.measure(gtk::Orientation::Horizontal, -1);
                        place(&child, [0, 0, width, height]);
                    }
                }
                _ => {}
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let fill = |w: f32, h: f32, y: f32, radius: f32, color: &gdk::RGBA| {
                let rect = graphene::Rect::new(0.0, y, w, h);
                snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, radius));
                snapshot.append_color(color, &rect);
                snapshot.pop();
            };
            match self.form.get() {
                Form::Frame { radius, color, .. } => fill(w, h, 0.0, radius, &color),
                Form::Share { share, track, color } => {
                    let (thick, share) = (6.0_f32.min(h), share.clamp(0.0, 1.0));
                    let y = ((h - thick) / 2.0).floor();
                    fill(w, thick, y, thick / 2.0, &track);
                    if share > 0.0 {
                        // (a little is still seen)
                        fill((w * share).max(thick), thick, y, thick / 2.0, &color);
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
    pub fn new(form: Form, role: gtk::AccessibleRole) -> Self {
        let pane: Self = glib::Object::builder().property("accessible-role", role).build();
        pane.imp().form.set(form);
        pane
    }

    pub fn set_form(&self, form: Form) {
        self.imp().form.set(form);
        self.queue_resize();
    }

    /// Which of the two is shown. (Asked while it's laid out: nothing's queued but itself.)
    pub fn choose(&self, second: bool) {
        for (i, child) in self.all().iter().enumerate() {
            child.set_child_visible((i == 1) == second);
        }
        if self.imp().form.replace(Form::Either { second }) != (Form::Either { second }) {
            self.queue_allocate();
        }
    }

    pub fn all(&self) -> Vec<gtk::Widget> {
        std::iter::successors(self.first_child(), gtk::prelude::WidgetExt::next_sibling).collect()
    }

    /// Those that are shown.
    fn children(&self) -> Vec<gtk::Widget> {
        self.all().into_iter().filter(gtk::prelude::WidgetExt::is_visible).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_is_aligned_by_itself() {
        let sizes = || [(50, 10), (40, 24), (60, 11)].into_iter();
        let ys = |align| flow(sizes(), 5, align, 100).0.iter().map(|at| at[1]).collect::<Vec<_>>();
        assert_eq!(
            flow(sizes(), 5, Align::Start, 100),
            (vec![[0, 0, 50, 10], [55, 0, 40, 24], [0, 29, 60, 11]], 40)
        );
        assert_eq!(ys(Align::Center), [7, 0, 29]);
        assert_eq!(ys(Align::End), [14, 0, 29]);
        assert_eq!(flow(sizes(), 5, Align::Fill, 100).0[0], [0, 0, 50, 24]);
    }
}
