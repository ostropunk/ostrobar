//! How far something has played. The time is counted on here between the messages from the pill.

use crate::{centred::CenteredText, elements::SLIDER_REST_TIME, screen_reader, timer::Timer};
use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::texts::format_duration;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

/// Where the playing was at a certain moment. `seconds` and `length` are in seconds, and `measured_at` is that moment.
#[derive(Debug, Clone, Copy)]
pub struct PlayPosition {
    seconds: f64,
    length: f64,
    is_playing: bool,
    measured_at: Instant,
}

impl PlayPosition {
    pub fn new(seconds: f64, length: f64, is_playing: bool) -> Self {
        Self { seconds, length, is_playing, measured_at: Instant::now() }
    }

    /// Returns where it is now, in seconds.
    pub fn current_seconds(&self) -> f64 {
        let elapsed = if self.is_playing { self.measured_at.elapsed().as_secs_f64() } else { 0.0 };
        (self.seconds + elapsed).min(self.length)
    }

    pub fn length(&self) -> f64 {
        self.length
    }

    pub fn fraction(&self) -> f32 {
        if self.length > 0.0 { (self.current_seconds() / self.length) as f32 } else { 0.0 }
    }

    /// Returns the time until its next whole second, or None if it isn't moving.
    fn until_next_second(&self) -> Option<Duration> {
        let is_moving = self.is_playing && self.current_seconds() < self.length;
        is_moving.then(|| Duration::from_secs_f64(1.02 - self.current_seconds().fract()))
    }
}

/// Writes a place in what is playing, such as "4:05".
fn position_text(seconds: f64) -> String {
    format_duration(seconds as i64)
}

/// Calls `show` at each whole second while the playing goes on, until the timer that `timer_of` returns is stopped or the widget is
/// gone.
pub fn run_each_second<W: IsA<gtk::Widget>>(
    widget: &W,
    position: PlayPosition,
    timer_of: fn(&W) -> &Timer,
    show: fn(&W),
) {
    let Some(delay) = position.until_next_second() else { return timer_of(widget).stop() };
    let weak = widget.downgrade();
    timer_of(widget).start(delay, move || {
        if let Some(widget) = weak.upgrade() {
            show(&widget);
            run_each_second(&widget, position, timer_of, show);
        }
    });
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct TintedTab {
        pub color: Cell<Option<gdk::RGBA>>,
        pub line_color: Cell<Option<gdk::RGBA>>,
        pub position: Cell<Option<PlayPosition>>,
        /// How far the tab continues past this widget at each end, in pixels.
        pub inset: Cell<i32>,
        pub radius: Cell<f32>,
        /// Whether the corners are rounded at the start and at the end of the tab.
        pub rounded_ends: Cell<(bool, bool)>,
        pub is_on_side_bar: Cell<bool>,
        pub tick_timer: Timer,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TintedTab {
        const NAME: &'static str = "OstrobarTint";
        type Type = super::TintedTab;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for TintedTab {
        fn dispose(&self) {
            self.tick_timer.stop();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for TintedTab {
        fn measure(&self, orientation: gtk::Orientation, size: i32) -> (i32, i32, i32, i32) {
            let (minimum, natural, ..) =
                self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(orientation, size));
            (minimum, natural, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let (_, natural, ..) = child.measure(gtk::Orientation::Horizontal, -1);
                // On a side bar, the background is as wide as the tab, and the content is in the middle of
                // it.
                let child_width = if self.is_on_side_bar.get() { natural.min(width) } else { width };
                let offset = graphene::Point::new(((width - child_width) / 2) as f32, 0.0);
                child.allocate(child_width, height, -1, Some(gsk::Transform::new().translate(&offset)));
            }
        }
        fn map(&self) {
            self.parent_map();
            self.obj().start_timer();
        }
        fn unmap(&self) {
            self.tick_timer.stop();
            self.parent_unmap();
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let inset = self.inset.get() as f32;
            let area = if self.is_on_side_bar.get() {
                graphene::Rect::new(0.0, -inset, w, h + 2.0 * inset)
            } else {
                graphene::Rect::new(-inset, 0.0, w + 2.0 * inset, h)
            };
            let corner_size = |is_round: bool| {
                let radius = if is_round { self.radius.get() } else { 0.0 };
                graphene::Size::new(radius, radius)
            };
            let (start, end) =
                (corner_size(self.rounded_ends.get().0), corner_size(self.rounded_ends.get().1));
            let outline = match self.is_on_side_bar.get() {
                true => gsk::RoundedRect::new(area, start, start, end, end),
                false => gsk::RoundedRect::new(area, start, end, end, start),
            };
            if let Some(color) = self.color.get() {
                snapshot.push_rounded_clip(&outline);
                snapshot.append_color(&color, &area);
                snapshot.pop();
            }
            if let (Some(position), Some(line_color)) =
                (self.position.get().filter(|playhead| playhead.length > 0.0), self.line_color.get())
            {
                let line_length = (area.width() - 8.0) * position.fraction();
                let line = graphene::Rect::new(
                    area.x() + 4.0,
                    area.y() + area.height() - 2.0,
                    line_length.round(),
                    2.0,
                );
                snapshot.append_color(&line_color.with_alpha(0.35), &line);
            }
            self.parent_snapshot(snapshot);
        }
    }
}

glib::wrapper! {
    /// The content of a tab whose whole surface has a background of its own, with a line that shows how far
    /// something has played.
    pub struct TintedTab(ObjectSubclass<imp::TintedTab>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl TintedTab {
    /// `position_line` is how far it has played, and the colour of the line. None gives no line.
    pub fn new(
        child: &gtk::Widget,
        color: gdk::RGBA,
        position_line: Option<(PlayPosition, gdk::RGBA)>,
        is_on_side_bar: bool,
    ) -> Self {
        let tint: Self =
            glib::Object::builder().property("accessible-role", gtk::AccessibleRole::Generic).build();
        let imp = tint.imp();
        imp.color.set(Some(color));
        imp.position.set(position_line.map(|(position, _)| position));
        imp.line_color.set(position_line.map(|(_, line_color)| line_color));
        imp.is_on_side_bar.set(is_on_side_bar);
        child.set_parent(&tint);
        tint
    }

    /// Sets the tab's measures around this widget, so that the background can cover the whole tab.
    pub fn set_tab_shape(&self, inset: i32, radius: f32, rounded_ends: (bool, bool)) {
        let imp = self.imp();
        imp.inset.set(inset);
        imp.radius.set(radius);
        if imp.rounded_ends.replace(rounded_ends) != rounded_ends {
            self.queue_draw();
        }
    }

    fn start_timer(&self) {
        if let Some(position) = self.imp().position.get() {
            run_each_second(
                self,
                position,
                |tint| &tint.imp().tick_timer,
                gtk::prelude::WidgetExt::queue_draw,
            );
        }
    }
}

type MovedHandler = Rc<dyn Fn(f64)>;

mod seek {
    use super::*;

    #[derive(Default)]
    pub struct SeekBar {
        pub scale: gtk::Scale,
        pub time_texts: RefCell<Option<[CenteredText; 2]>>,
        pub position: Cell<Option<PlayPosition>>,
        /// Whether the bar itself is moving the slider now, and not the user.
        pub is_changed_by_bar: Cell<bool>,
        pub on_moved: RefCell<Option<MovedHandler>>,
        /// The timer that runs when the user has moved the slider and the pill hasn't been told yet.
        pub rest_timer: Timer,
        pub tick_timer: Timer,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SeekBar {
        const NAME: &'static str = "OstrobarSeek";
        type Type = super::SeekBar;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for SeekBar {
        fn dispose(&self) {
            self.tick_timer.stop();
            self.rest_timer.stop();
        }
    }
    impl WidgetImpl for SeekBar {
        fn map(&self) {
            self.parent_map();
            self.obj().start_timer();
        }
        fn unmap(&self) {
            self.tick_timer.stop();
            self.parent_unmap();
        }
    }
    impl BoxImpl for SeekBar {}
}

glib::wrapper! {
    /// The current time, a slider to move along, and the whole length.
    pub struct SeekBar(ObjectSubclass<seek::SeekBar>) @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl SeekBar {
    /// `step` is how far the arrow keys move, in seconds. `time_texts` are the two texts for the times, and `text_width`
    /// is the width of each in pixels.
    pub fn new(step: f64, time_texts: [CenteredText; 2], text_width: i32, gap: i32) -> Self {
        let seek_bar: Self = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Generic)
            .property("spacing", gap)
            .build();
        let imp = seek_bar.imp();
        let scale = &imp.scale;
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.add_css_class("highlight");
        scale.set_increments(step, step);
        for time_text in &time_texts {
            time_text.set_visible(true);
            time_text.set_width_request(text_width);
        }
        seek_bar.append(&time_texts[0]);
        seek_bar.append(scale);
        seek_bar.append(&time_texts[1]);
        // The slider may have been left behind by `tick`, and the keys move it from where it is.
        let key_controller = gtk::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = seek_bar.downgrade();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if !matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::Escape) {
                weak.upgrade().iter().for_each(Self::update_slider);
            }
            glib::Propagation::Proceed
        });
        scale.add_controller(key_controller);
        imp.time_texts.replace(Some(time_texts));
        let weak = seek_bar.downgrade();
        scale.connect_value_changed(move |_| {
            if let Some(seek_bar) = weak.upgrade().filter(|seek_bar| !seek_bar.imp().is_changed_by_bar.get())
            {
                seek_bar.show_time(seek_bar.imp().scale.value());
                seek_bar.send_when_rested();
            }
        });
        seek_bar
    }

    pub fn scale(&self) -> gtk::Scale {
        self.imp().scale.clone()
    }

    /// Calls `on_moved` with the new time in seconds, when the user has moved the slider and let go of it.
    pub fn connect_moved(&self, on_moved: impl Fn(f64) + 'static) {
        self.imp().on_moved.replace(Some(Rc::new(on_moved)));
    }

    pub fn set_position(&self, position: PlayPosition) {
        self.imp().position.set(Some(position));
        self.update_slider();
        if self.is_mapped() {
            self.start_timer();
        }
    }

    fn start_timer(&self) {
        self.update_slider();
        if let Some(position) = self.imp().position.get() {
            run_each_second(self, position, |seek_bar| &seek_bar.imp().tick_timer, Self::tick);
        }
    }

    /// Shows the time as it goes. A screen reader would say a slider with the keyboard focus again each time it
    /// moves, so then only the text is changed.
    fn tick(&self) {
        match self.imp().position.get() {
            Some(position)
                if screen_reader::is_running() && self.imp().scale.has_focus() && !self.is_dragged() =>
            {
                self.show_time(position.current_seconds())
            }
            _ => self.update_slider(),
        }
    }

    fn show_time(&self, seconds: f64) {
        let (Some(position), Some([current_text, length_text])) =
            (self.imp().position.get(), &*self.imp().time_texts.borrow())
        else {
            return;
        };
        current_text.set_text(&position_text(seconds));
        length_text.set_text(&position_text(position.length()));
        let scale = &self.imp().scale;
        scale.update_property(&[gtk::accessible::Property::ValueText(&position_text(scale.value()))]);
    }

    fn is_dragged(&self) -> bool {
        self.imp().rest_timer.is_running() || self.imp().scale.state_flags().contains(gtk::StateFlags::ACTIVE)
    }

    /// Shows the current time, unless the user is moving the slider.
    fn update_slider(&self) {
        let imp = self.imp();
        let Some(position) = imp.position.get().filter(|_| !self.is_dragged()) else { return };
        imp.is_changed_by_bar.set(true);
        // If the length isn't known, there is nowhere to move.
        imp.scale.set_sensitive(position.length() > 0.0);
        imp.scale.set_range(0.0, position.length().max(1.0));
        imp.scale.set_value(position.current_seconds());
        imp.is_changed_by_bar.set(false);
        self.show_time(position.current_seconds());
    }

    fn send_when_rested(&self) {
        let weak = self.downgrade();
        self.imp().rest_timer.start(SLIDER_REST_TIME, move || {
            let Some(seek_bar) = weak.upgrade() else { return };
            let imp = seek_bar.imp();
            if imp.scale.state_flags().contains(gtk::StateFlags::ACTIVE) {
                return seek_bar.send_when_rested();
            }
            let seconds = imp.scale.value();
            // The slider counts on from the new place at once, without waiting for the player to say where it
            // is.
            if let Some(position) = imp.position.get() {
                imp.position.set(Some(PlayPosition::new(seconds, position.length, position.is_playing)));
                seek_bar.start_timer();
            }
            let on_moved = imp.on_moved.borrow().clone();
            on_moved.iter().for_each(|send_move| send_move(seconds));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{PlayPosition, position_text};

    #[test]
    fn positions_are_written_as_times() {
        assert_eq!([0.0, 65.9, 3725.0, -1.0].map(position_text), ["0:00", "1:05", "1:02:05", "0:00"]);
    }

    #[test]
    fn counts_on_only_while_it_runs() {
        let paused = PlayPosition::new(5.0, 10.0, false);
        assert_eq!(
            (paused.current_seconds(), paused.fraction(), paused.until_next_second()),
            (5.0, 0.5, None)
        );
        let playing = PlayPosition::new(9.5, 10.0, true);
        assert!(playing.current_seconds() >= 9.5 && playing.until_next_second().is_some());
        assert_eq!(PlayPosition::new(12.0, 10.0, true).until_next_second(), None, "at its end");
        assert_eq!(PlayPosition::new(3.0, 0.0, true).fraction(), 0.0, "no length known");
    }
}
