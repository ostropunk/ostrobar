//! How far something has played. The time is counted on here between the messages from the pill.

use crate::{centred::Centred, elements::RESTED, reader};
use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

/// Where the playing was at a certain moment. `at` and `length` are in seconds, and `since` is that moment.
#[derive(Debug, Clone, Copy)]
pub struct Head {
    at: f64,
    length: f64,
    runs: bool,
    since: Instant,
}

impl Head {
    pub fn new(at: f64, length: f64, runs: bool) -> Self {
        Self { at, length, runs, since: Instant::now() }
    }

    /// Returns where it is now, in seconds.
    pub fn now(&self) -> f64 {
        let gone = if self.runs { self.since.elapsed().as_secs_f64() } else { 0.0 };
        (self.at + gone).min(self.length)
    }

    pub fn length(&self) -> f64 {
        self.length
    }

    pub fn share(&self) -> f32 {
        if self.length > 0.0 { (self.now() / self.length) as f32 } else { 0.0 }
    }

    /// Returns the time until its next whole second, or None if it isn't moving.
    fn next(&self) -> Option<Duration> {
        let moves = self.runs && self.now() < self.length;
        moves.then(|| Duration::from_secs_f64(1.02 - self.now().fract()))
    }
}

/// Writes a time as "4:05" or "1:02:05".
pub fn said(seconds: f64) -> String {
    let all = seconds.max(0.0) as u64;
    let (h, m, s) = (all / 3600, all / 60 % 60, all % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The timer for a widget that shows how far something has played. It runs out at the next whole second.
#[derive(Default)]
pub struct Ticking(RefCell<Option<glib::SourceId>>);

impl Ticking {
    pub fn stop(&self) {
        if let Some(id) = self.0.take() {
            id.remove();
        }
    }

    fn start(&self, head: &Head, tick: impl FnOnce() + 'static) {
        self.stop();
        if let Some(next) = head.next() {
            self.0.replace(Some(glib::timeout_add_local_once(next, tick)));
        }
    }
}

/// Calls `show` at each whole second while the playing goes on, until `ticking` is stopped or the widget is
/// gone.
pub fn follow<W: IsA<gtk::Widget>>(widget: &W, head: Head, ticking: fn(&W) -> &Ticking, show: fn(&W)) {
    let weak = widget.downgrade();
    ticking(widget).start(&head, move || {
        if let Some(widget) = weak.upgrade() {
            // This timer has run out, so it must not be removed later.
            ticking(&widget).0.take();
            show(&widget);
            follow(&widget, head, ticking, show);
        }
    });
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Tint {
        pub color: Cell<Option<gdk::RGBA>>,
        pub ink: Cell<Option<gdk::RGBA>>,
        pub head: Cell<Option<Head>>,
        /// How far the tab continues past this widget at each end, in pixels.
        pub inset: Cell<i32>,
        pub radius: Cell<f32>,
        /// Whether the corners are rounded at the start and at the end of the tab.
        pub ends: Cell<(bool, bool)>,
        pub side: Cell<bool>,
        pub ticking: Ticking,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tint {
        const NAME: &'static str = "OstrobarTint";
        type Type = super::Tint;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Tint {
        fn dispose(&self) {
            self.ticking.stop();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Tint {
        fn measure(&self, way: gtk::Orientation, size: i32) -> (i32, i32, i32, i32) {
            let (least, natural, ..) =
                self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(way, size));
            (least, natural, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let (_, natural, ..) = child.measure(gtk::Orientation::Horizontal, -1);
                // On a side bar, the background is as wide as the tab, and the content is in the middle of
                // it.
                let wide = if self.side.get() { natural.min(width) } else { width };
                let to = graphene::Point::new(((width - wide) / 2) as f32, 0.0);
                child.allocate(wide, height, -1, Some(gsk::Transform::new().translate(&to)));
            }
        }
        fn map(&self) {
            self.parent_map();
            self.obj().run();
        }
        fn unmap(&self) {
            self.ticking.stop();
            self.parent_unmap();
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let i = self.inset.get() as f32;
            let all = if self.side.get() {
                graphene::Rect::new(0.0, -i, w, h + 2.0 * i)
            } else {
                graphene::Rect::new(-i, 0.0, w + 2.0 * i, h)
            };
            let size = |round: bool| {
                let r = if round { self.radius.get() } else { 0.0 };
                graphene::Size::new(r, r)
            };
            let (start, end) = (size(self.ends.get().0), size(self.ends.get().1));
            let form = match self.side.get() {
                true => gsk::RoundedRect::new(all, start, start, end, end),
                false => gsk::RoundedRect::new(all, start, end, end, start),
            };
            if let Some(color) = self.color.get() {
                snapshot.push_rounded_clip(&form);
                snapshot.append_color(&color, &all);
                snapshot.pop();
            }
            if let (Some(head), Some(ink)) =
                (self.head.get().filter(|head| head.length > 0.0), self.ink.get())
            {
                let long = (all.width() - 8.0) * head.share();
                let line =
                    graphene::Rect::new(all.x() + 4.0, all.y() + all.height() - 2.0, long.round(), 2.0);
                snapshot.append_color(&ink.with_alpha(0.35), &line);
            }
            self.parent_snapshot(snapshot);
        }
    }
}

glib::wrapper! {
    /// The content of a tab whose whole surface has a background of its own, with a line that shows how far
    /// something has played.
    pub struct Tint(ObjectSubclass<imp::Tint>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Tint {
    /// `line` is how far it has played, and the colour of the line. None gives no line.
    pub fn new(child: &gtk::Widget, color: gdk::RGBA, line: Option<(Head, gdk::RGBA)>, side: bool) -> Self {
        let new: Self =
            glib::Object::builder().property("accessible-role", gtk::AccessibleRole::Generic).build();
        let imp = new.imp();
        imp.color.set(Some(color));
        imp.head.set(line.map(|(head, _)| head));
        imp.ink.set(line.map(|(_, ink)| ink));
        imp.side.set(side);
        child.set_parent(&new);
        new
    }

    /// Sets the tab's measures around this widget, so that the background can cover the whole tab.
    pub fn fit(&self, inset: i32, radius: f32, ends: (bool, bool)) {
        let imp = self.imp();
        imp.inset.set(inset);
        imp.radius.set(radius);
        if imp.ends.replace(ends) != ends {
            self.queue_draw();
        }
    }

    fn run(&self) {
        if let Some(head) = self.imp().head.get() {
            follow(self, head, |tint| &tint.imp().ticking, gtk::prelude::WidgetExt::queue_draw);
        }
    }
}

type Moved = Rc<dyn Fn(f64)>;

mod seek {
    use super::*;

    #[derive(Default)]
    pub struct Seek {
        pub scale: gtk::Scale,
        pub said: RefCell<Option<[Centred; 2]>>,
        pub head: Cell<Option<Head>>,
        /// Whether the bar itself is moving the slider now, and not the user.
        pub quiet: Cell<bool>,
        pub moved: RefCell<Option<Moved>>,
        /// The timer that runs when the user has moved the slider and the pill hasn't been told yet.
        pub resting: RefCell<Option<glib::SourceId>>,
        pub ticking: Ticking,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Seek {
        const NAME: &'static str = "OstrobarSeek";
        type Type = super::Seek;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for Seek {
        fn dispose(&self) {
            self.ticking.stop();
            if let Some(id) = self.resting.take() {
                id.remove();
            }
        }
    }
    impl WidgetImpl for Seek {
        fn map(&self) {
            self.parent_map();
            self.obj().run();
        }
        fn unmap(&self) {
            self.ticking.stop();
            self.parent_unmap();
        }
    }
    impl BoxImpl for Seek {}
}

glib::wrapper! {
    /// The current time, a slider to move along, and the whole length.
    pub struct Seek(ObjectSubclass<seek::Seek>) @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Seek {
    /// `step` is how far the arrow keys move, in seconds. `said` are the two texts for the times, and `wide`
    /// is the width of each in pixels.
    pub fn new(step: f64, said: [Centred; 2], wide: i32, gap: i32) -> Self {
        let new: Self = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Generic)
            .property("spacing", gap)
            .build();
        let imp = new.imp();
        let scale = &imp.scale;
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.add_css_class("highlight");
        scale.set_increments(step, step);
        for one in &said {
            one.set_visible(true);
            one.set_width_request(wide);
        }
        new.append(&said[0]);
        new.append(scale);
        new.append(&said[1]);
        // The slider may have been left behind by `tick`, and the keys move it from where it is.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let seek = new.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if !matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::Escape) {
                seek.upgrade().iter().for_each(Self::show);
            }
            glib::Propagation::Proceed
        });
        scale.add_controller(keys);
        imp.said.replace(Some(said));
        let seek = new.downgrade();
        scale.connect_value_changed(move |_| {
            if let Some(seek) = seek.upgrade().filter(|seek| !seek.imp().quiet.get()) {
                seek.say(seek.imp().scale.value());
                seek.rest();
            }
        });
        new
    }

    pub fn scale(&self) -> gtk::Scale {
        self.imp().scale.clone()
    }

    /// Calls `moved` with the new time in seconds, when the user has moved the slider and let go of it.
    pub fn connect_moved(&self, moved: impl Fn(f64) + 'static) {
        self.imp().moved.replace(Some(Rc::new(moved)));
    }

    pub fn set(&self, head: Head) {
        self.imp().head.set(Some(head));
        self.show();
        if self.is_mapped() {
            self.run();
        }
    }

    fn run(&self) {
        self.show();
        if let Some(head) = self.imp().head.get() {
            follow(self, head, |seek| &seek.imp().ticking, Self::tick);
        }
    }

    /// Shows the time as it goes. A screen reader would say a slider with the keyboard focus again each time it
    /// moves, so then only the text is changed.
    fn tick(&self) {
        match self.imp().head.get() {
            Some(head) if reader::runs() && self.imp().scale.has_focus() && !self.held() => {
                self.say(head.now())
            }
            _ => self.show(),
        }
    }

    fn say(&self, at: f64) {
        let (Some(head), Some([now, all])) = (self.imp().head.get(), &*self.imp().said.borrow()) else {
            return;
        };
        now.set_text(&said(at));
        all.set_text(&said(head.length()));
        let scale = &self.imp().scale;
        scale.update_property(&[gtk::accessible::Property::ValueText(&said(scale.value()))]);
    }

    fn held(&self) -> bool {
        self.imp().resting.borrow().is_some()
            || self.imp().scale.state_flags().contains(gtk::StateFlags::ACTIVE)
    }

    /// Shows the current time, unless the user is moving the slider.
    fn show(&self) {
        let imp = self.imp();
        let Some(head) = imp.head.get().filter(|_| !self.held()) else { return };
        imp.quiet.set(true);
        // If the length isn't known, there is nowhere to move.
        imp.scale.set_sensitive(head.length() > 0.0);
        imp.scale.set_range(0.0, head.length().max(1.0));
        imp.scale.set_value(head.now());
        imp.quiet.set(false);
        self.say(head.now());
    }

    fn rest(&self) {
        let weak = self.downgrade();
        let rested = glib::timeout_add_local_once(RESTED, move || {
            let Some(seek) = weak.upgrade() else { return };
            let imp = seek.imp();
            imp.resting.take();
            if imp.scale.state_flags().contains(gtk::StateFlags::ACTIVE) {
                return seek.rest();
            }
            let to = imp.scale.value();
            // The slider counts on from the new place at once, without waiting for the player to say where it
            // is.
            if let Some(head) = imp.head.get() {
                imp.head.set(Some(Head::new(to, head.length, head.runs)));
                seek.run();
            }
            let moved = imp.moved.borrow().clone();
            moved.iter().for_each(|moved| moved(to));
        });
        if let Some(before) = self.imp().resting.replace(Some(rested)) {
            before.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Head, said};

    #[test]
    fn times() {
        assert_eq!([0.0, 65.9, 3725.0, -1.0].map(said), ["0:00", "1:05", "1:02:05", "0:00"]);
    }

    #[test]
    fn counts_on_only_while_it_runs() {
        let still = Head::new(5.0, 10.0, false);
        assert_eq!((still.now(), still.share(), still.next()), (5.0, 0.5, None));
        let runs = Head::new(9.5, 10.0, true);
        assert!(runs.now() >= 9.5 && runs.next().is_some());
        assert_eq!(Head::new(12.0, 10.0, true).next(), None, "at its end");
        assert_eq!(Head::new(3.0, 0.0, true).share(), 0.0, "no length known");
    }
}
