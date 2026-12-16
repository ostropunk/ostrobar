//! The boxes along a bar: lays their tabs out, and draws the boxes round them.

use crate::{style::rgba, tab::Tab};
use gtk::{glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    place::{Anchor, Room, Rows, places, span},
    theme::Theme,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// A box: its tabs, in order.
#[derive(Debug, Clone)]
pub struct TabBox {
    pub anchor: bool,
    pub tabs: Vec<Tab>,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Rail {
        /// Its start, centre and end.
        pub rows: RefCell<[Vec<TabBox>; 3]>,
        pub theme: RefCell<Option<Rc<Theme>>>,
        /// A side bar's: it runs downwards.
        pub side: Cell<bool>,
        pub thickness: Cell<i32>,
        /// Where each shown box is, to draw it.
        pub drawn: RefCell<Vec<graphene::Rect>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Rail {
        const NAME: &'static str = "OstrobarRail";
        type Type = super::Rail;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Rail {
        fn dispose(&self) {
            self.obj().clear();
        }
    }

    impl WidgetImpl for Rail {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let along = (orientation == gtk::Orientation::Vertical) == self.side.get();
            let size = if along { 1 } else { self.thickness.get() };
            (size, size, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let Some(theme) = self.theme.borrow().clone() else { return };
            let side = self.side.get();
            let way = if side { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
            let (length, across) = if side { (height, width) } else { (width, height) };
            // a pill is the bar's thickness less the theme's room round it
            let thick = across - (theme.sizes.bar_height - theme.sizes.pill_height);
            let edge = (across - thick) / 2;
            let gap = theme.space(0.5);

            let rows = self.rows.borrow();
            let tab_length = |tab: &Tab| {
                if tab.button.is_visible() {
                    tab.button.measure(way, if side { thick } else { -1 }).1
                } else {
                    0
                }
            };
            let lengths: [Vec<Vec<i32>>; 3] = rows
                .each_ref()
                .map(|row| row.iter().map(|b| b.tabs.iter().map(tab_length).collect()).collect());
            let boxes =
                lengths.each_ref().map(|row| row.iter().map(|b: &Vec<i32>| span(b, gap)).collect::<Vec<_>>());
            let anchor = rows[1].iter().position(|b| b.anchor).map(|index| {
                let tabs = &lengths[1][index];
                let pill = rows[1][index].tabs.iter().position(|t| t.anchor).filter(|i| tabs[*i] > 0);
                let middle = match pill {
                    Some(i) => span(&[&tabs[..i], &[tabs[i]]].concat(), gap) - tabs[i] / 2,
                    None => boxes[1][index] / 2,
                };
                Anchor { index, middle }
            });
            let at = places(
                Rows { start: &boxes[0], center: &boxes[1], end: &boxes[2] },
                Room { length, before: theme.px(10.0), after: theme.space(2.0), gap: theme.sizes.box_gap },
                anchor,
            );

            let rect = |along: i32, length: i32| {
                if side { (edge, along, thick, length) } else { (along, edge, length, thick) }
            };
            let mut drawn = Vec::new();
            for ((row, at), (lengths, boxes)) in rows.iter().zip(&at).zip(lengths.iter().zip(&boxes)) {
                for (i, tab_box) in row.iter().enumerate() {
                    let mut along = at[i];
                    if boxes[i] > 0 {
                        let (x, y, w, h) = rect(along, boxes[i]);
                        drawn.push(graphene::Rect::new(x as f32, y as f32, w as f32, h as f32));
                    }
                    for (tab, length) in
                        tab_box.tabs.iter().zip(&lengths[i]).filter(|(_, length)| **length > 0)
                    {
                        let (x, y, w, h) = rect(along, *length);
                        let to = gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32));
                        tab.button.allocate(w, h, -1, Some(to));
                        along += length + gap;
                    }
                }
            }
            self.drawn.replace(drawn);
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(theme) = self.theme.borrow().clone() else { return };
            let color = rgba(theme.role("bg"), theme.opacity);
            for rect in self.drawn.borrow().iter() {
                snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(*rect, theme.sizes.radius as f32));
                snapshot.append_color(&color, rect);
                snapshot.pop();
            }
            self.parent_snapshot(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Rail(ObjectSubclass<imp::Rail>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Rail {
    pub fn new(side: bool) -> Self {
        let rail: Self = glib::Object::new();
        rail.imp().side.set(side);
        rail
    }

    pub fn set(&self, rows: [Vec<TabBox>; 3], theme: Rc<Theme>, thickness: i32) {
        self.clear();
        for tab in rows.iter().flatten().flat_map(|b| &b.tabs) {
            tab.button.set_parent(self);
        }
        let imp = self.imp();
        imp.rows.replace(rows);
        imp.theme.replace(Some(theme));
        imp.thickness.set(thickness);
        self.queue_resize();
    }

    pub fn for_tabs(&self, mut f: impl FnMut(&Tab)) {
        self.imp().rows.borrow().iter().flatten().flat_map(|b| &b.tabs).for_each(&mut f);
    }

    fn clear(&self) {
        for tab in self.imp().rows.take().iter().flatten().flat_map(|b| &b.tabs) {
            tab.button.unparent();
        }
    }
}
