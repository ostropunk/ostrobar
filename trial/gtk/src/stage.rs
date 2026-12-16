//! The box of pills, and the card or panel it opens: one widget that lays out, clips and animates them.
//! The content is laid out once at its final size; only the frame round it moves.

use crate::nodes::{self, Ids, rgba};
use gtk::{cairo, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_protocol::{
    look::Color,
    view::{Part, Style},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Duration,
};
use trial_common::{
    BAR, BOX_RIGHT, CARD_RADIUS, FLARE_TOP, Frames, GAP, LEAVE_MS, MARGIN, PAD, PEEK_MS, PILL, Pill, RADIUS,
    Rect, bridge, ease,
};

type Shown = Option<(usize, Part)>;

mod imp {
    use super::*;

    pub struct Body {
        pub widget: gtk::Widget,
        pub ids: Ids,
    }

    #[derive(Default)]
    pub struct Stage {
        pub pills: RefCell<Vec<Pill>>,
        pub bottom: Cell<bool>,
        pub strip: RefCell<Option<gtk::Box>>,
        pub tabs: RefCell<Vec<gtk::Button>>,
        pub tab_ids: RefCell<Vec<Ids>>,
        pub bodies: RefCell<HashMap<(usize, Part), Body>>,
        pub shown: Cell<Shown>,
        /// Still drawn while it closes.
        pub drawn: Cell<Shown>,
        pub panel: Cell<bool>,
        pub strip_at: Cell<Rect>,
        pub from: Cell<Rect>,
        pub now: Cell<Rect>,
        pub to: Cell<Rect>,
        pub started: Cell<Option<i64>>,
        pub last: Cell<i64>,
        pub moving: Cell<bool>,
        pub frames: RefCell<Frames>,
        pub waiting: RefCell<Option<glib::SourceId>>,
        pub on_pinned: RefCell<Option<Box<dyn Fn(bool)>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "TrialStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Stage {
        fn dispose(&self) {
            for (_, body) in self.bodies.take() {
                body.widget.unparent();
            }
            if let Some(strip) = self.strip.take() {
                strip.unparent();
            }
        }
    }

    impl WidgetImpl for Stage {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (1, 1, -1, -1)
        }

        /// Everything is reckoned as on a top bar, and turned over for one along the bottom.
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let (width, height) = (width as f32, height as f32);
            let flip = |r: Rect| if self.bottom.get() { r.flip(height) } else { r };
            let strip = self.strip.borrow();
            let strip = strip.as_ref().expect("the strip");
            let strip_w = strip.measure(gtk::Orientation::Horizontal, -1).1 as f32;
            let home = Rect::new(width - BOX_RIGHT - strip_w, (BAR - PILL) / 2.0, strip_w, PILL);
            place(strip, flip(home));
            self.strip_at.set(home);

            let mut to = if self.panel.get() {
                Rect { h: 0.0, y: home.y + PILL + GAP, ..self.now.get() }
            } else {
                home
            };
            if let Some((pill, part)) = self.drawn.get() {
                let pills = self.pills.borrow();
                let w = trial_common::width(pills[pill].views[&part].width).min(width - 2.0 * MARGIN);
                let bodies = self.bodies.borrow();
                let body = &bodies[&(pill, part)].widget;
                let h = body.measure(gtk::Orientation::Vertical, (w - 2.0 * PAD) as i32).1 as f32;
                let frame = if self.panel.get() {
                    Rect::new(width - MARGIN - w, home.y + PILL + GAP, w, h + 2.0 * PAD)
                } else {
                    Rect::new(width - BOX_RIGHT - w, home.y, w, PILL + h + 1.5 * PAD)
                };
                let top = if self.panel.get() { frame.y + PAD } else { frame.y + PILL + PAD / 2.0 };
                place(body, flip(Rect::new(frame.x + PAD, top, w - 2.0 * PAD, h)));
                if self.shown.get().is_some() {
                    to = frame;
                } else if self.panel.get() {
                    to = Rect { h: 0.0, ..frame };
                }
            }
            if self.now.get() == Rect::default() {
                self.now.set(to);
                self.to.set(to);
            }
            if to != self.to.get() {
                self.obj().go(to);
            }
            self.obj().set_input();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let height = obj.height() as f32;
            let bottom = self.bottom.get();
            let (bg, border) = (rgba(&Color::theme("bg")), rgba(&Color::theme("border")));
            let (home, now) = (self.strip_at.get(), self.now.get());
            let panel = self.panel.get();
            let open = if panel { now.h > 0.5 } else { now != home };

            snapshot.save();
            if bottom {
                snapshot.translate(&graphene::Point::new(0.0, height));
                snapshot.scale(1.0, -1.0);
            }
            let square = if panel && open { 0.0 } else { RADIUS };
            // (an open card takes its place: its corners are rounder)
            if panel || !open {
                snapshot.append_color_in(&bg, home, [RADIUS, RADIUS, square, square]);
            }
            if open && panel {
                let (fill, line) = bridge(home.x + FLARE_TOP, home.w - 2.0 * FLARE_TOP, home.y + PILL, GAP);
                framed(snapshot, now, &bg, &border, CARD_RADIUS.min(now.h / 2.0));
                if let (Ok(fill), Ok(line)) = (gsk::Path::parse(&fill), gsk::Path::parse(&line)) {
                    snapshot.append_fill(&fill, gsk::FillRule::Winding, &bg);
                    snapshot.append_stroke(&line, &gsk::Stroke::new(1.0), &border);
                }
            } else if open {
                let grown = ((now.h - home.h) / 40.0).clamp(0.0, 1.0);
                framed(snapshot, now, &bg, &border, RADIUS + (CARD_RADIUS - RADIUS) * grown);
            }
            snapshot.restore();

            if open && let Some(shown) = self.drawn.get() {
                let frame = if bottom { now.flip(height) } else { now };
                let to = self.to.get();
                let part = if self.shown.get().is_some() {
                    now.h / to.h
                } else {
                    now.h / self.from.get().h.max(1.0)
                };
                snapshot.push_rounded_clip(&rounded(frame, [CARD_RADIUS; 4]));
                snapshot.push_opacity(f64::from(part.clamp(0.0, 1.0)));
                obj.snapshot_child(&self.bodies.borrow()[&shown].widget, snapshot);
                snapshot.pop();
                snapshot.pop();
            }
            if let Some(strip) = self.strip.borrow().as_ref() {
                obj.snapshot_child(strip, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<imp::Stage>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn place(widget: &impl IsA<gtk::Widget>, r: Rect) {
    let at = gsk::Transform::new().translate(&graphene::Point::new(r.x.round(), r.y.round()));
    widget.allocate(r.w as i32, r.h as i32, -1, Some(at));
}

fn rounded(r: Rect, corners: [f32; 4]) -> gsk::RoundedRect {
    let [a, b, c, d] = corners.map(|r| graphene::Size::new(r, r));
    gsk::RoundedRect::new(graphene::Rect::new(r.x, r.y, r.w, r.h), a, b, c, d)
}

trait Fills {
    fn append_color_in(&self, color: &gtk::gdk::RGBA, rect: Rect, corners: [f32; 4]);
}
impl Fills for gtk::Snapshot {
    fn append_color_in(&self, color: &gtk::gdk::RGBA, rect: Rect, corners: [f32; 4]) {
        self.push_rounded_clip(&rounded(rect, corners));
        self.append_color(color, &graphene::Rect::new(rect.x, rect.y, rect.w, rect.h));
        self.pop();
    }
}

fn framed(snapshot: &gtk::Snapshot, r: Rect, bg: &gtk::gdk::RGBA, border: &gtk::gdk::RGBA, radius: f32) {
    snapshot.append_color_in(bg, r, [radius; 4]);
    snapshot.append_border(&rounded(r, [radius; 4]), &[1.0; 4], &[*border; 4]);
}

impl Stage {
    pub fn new(pills: Vec<Pill>, bottom: bool) -> Self {
        let stage: Self = glib::Object::new();
        let imp = stage.imp();
        let strip = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        for (i, pill) in pills.iter().enumerate() {
            let view = &pill.views[&Part::Tab];
            let mut ids = Ids::new();
            let tab = gtk::Button::builder().child(&nodes::build(&view.root, &mut ids)).build();
            tab.add_css_class("tab");
            tab.update_property(&[gtk::accessible::Property::Label(&view.name)]);
            tab.connect_clicked(glib::clone!(
                #[weak]
                stage,
                move |_| if stage.imp().shown.get() == Some((i, Part::Full)) {
                    stage.close()
                } else {
                    stage.open(i, Part::Full)
                }
            ));
            let motion = gtk::EventControllerMotion::new();
            motion.connect_enter(glib::clone!(
                #[weak]
                stage,
                move |_, _, _| if !stage.pinned() {
                    stage.later(PEEK_MS, move |s| s.open(i, Part::Peek));
                }
            ));
            tab.add_controller(motion);
            strip.append(&tab);
            imp.tabs.borrow_mut().push(tab);
            imp.tab_ids.borrow_mut().push(ids);
        }
        strip.set_parent(&stage);
        imp.strip.replace(Some(strip));
        imp.pills.replace(pills);
        imp.bottom.set(bottom);
        let motion = gtk::EventControllerMotion::new();
        motion.connect_leave(glib::clone!(
            #[weak]
            stage,
            move |_| if !stage.pinned() {
                stage.later(LEAVE_MS, |s| s.close());
            }
        ));
        motion.connect_enter(glib::clone!(
            #[weak]
            stage,
            move |_, _, _| stage.wait_no_more()
        ));
        stage.add_controller(motion);
        stage
    }

    pub fn connect_pinned(&self, f: impl Fn(bool) + 'static) {
        self.imp().on_pinned.replace(Some(Box::new(f)));
    }

    pub fn pinned(&self) -> bool {
        matches!(self.imp().shown.get(), Some((_, Part::Full)))
    }

    fn wait_no_more(&self) {
        if let Some(id) = self.imp().waiting.take() {
            id.remove();
        }
    }

    fn later(&self, ms: u64, f: impl FnOnce(&Self) + 'static) {
        self.wait_no_more();
        let id = glib::timeout_add_local_once(
            Duration::from_millis(ms),
            glib::clone!(
                #[weak(rename_to = stage)]
                self,
                move || {
                    stage.imp().waiting.take();
                    f(&stage);
                }
            ),
        );
        self.imp().waiting.replace(Some(id));
    }

    pub fn open(&self, pill: usize, part: Part) {
        self.wait_no_more();
        let imp = self.imp();
        let key = (pill, part);
        if imp.shown.get() == Some(key) {
            return;
        }
        let focus = {
            let pills = imp.pills.borrow();
            let view = &pills[pill].views[&part];
            let mut bodies = imp.bodies.borrow_mut();
            for (k, body) in bodies.iter() {
                body.widget.set_visible(*k == key);
            }
            let body = bodies.entry(key).or_insert_with(|| {
                let mut ids = Ids::new();
                let widget = nodes::build(&view.root, &mut ids);
                widget.set_parent(self);
                imp::Body { widget, ids }
            });
            body.widget.set_visible(true);
            let panel = view.style == Style::Panel;
            if imp.panel.replace(panel) != panel || (panel && imp.now.get().h < 1.0) {
                // the other kind of frame: it starts from its own closed state
                let home = imp.strip_at.get();
                let w = trial_common::width(view.width);
                let closed = Rect::new(self.width() as f32 - MARGIN - w, home.y + PILL + GAP, w, 0.0);
                imp.now.set(if panel { closed } else { home });
                imp.to.set(imp.now.get());
            }
            view.focus.as_ref().and_then(|id| body.ids.get(id).cloned())
        };
        imp.shown.set(Some(key));
        imp.drawn.set(Some(key));
        for (i, tab) in imp.tabs.borrow().iter().enumerate() {
            if i == pill { tab.add_css_class("on") } else { tab.remove_css_class("on") }
        }
        self.queue_allocate();
        if part == Part::Full {
            if let Some(f) = imp.on_pinned.borrow().as_ref() {
                f(true);
            }
            if let Some(widget) = focus {
                widget.grab_focus();
            } else {
                self.child_focus(gtk::DirectionType::TabForward);
            }
        }
    }

    pub fn close(&self) {
        self.wait_no_more();
        let imp = self.imp();
        let was = imp.shown.take();
        if was.is_none() {
            return;
        }
        imp.tabs.borrow().iter().for_each(|t| t.remove_css_class("on"));
        self.queue_allocate();
        if matches!(was, Some((_, Part::Full)))
            && let Some(f) = imp.on_pinned.borrow().as_ref()
        {
            f(false);
        }
    }

    pub fn play_updates(&self) {
        let imp = self.imp();
        for (i, pill) in imp.pills.borrow().iter().enumerate() {
            for (part, new) in &pill.updates {
                if *part == Part::Tab {
                    nodes::update(new, &mut imp.tab_ids.borrow_mut()[i]);
                } else if let Some(body) = imp.bodies.borrow_mut().get_mut(&(i, *part)) {
                    nodes::update(new, &mut body.ids);
                }
            }
        }
    }

    fn go(&self, to: Rect) {
        let imp = self.imp();
        imp.from.set(imp.now.get());
        imp.to.set(to);
        imp.started.set(None);
        if imp.moving.replace(true) {
            return;
        }
        imp.last.set(0);
        self.add_tick_callback(|stage, clock| {
            let imp = stage.imp();
            let time = clock.frame_time();
            let last = imp.last.replace(time);
            if last > 0 {
                imp.frames.borrow_mut().add((time - last) as f32 / 1000.0);
            }
            let start = imp.started.get().unwrap_or(time);
            imp.started.set(Some(start));
            let ms = (time - start) as f32 / 1000.0;
            let t = ease(ms);
            imp.now.set(if t >= 1.0 { imp.to.get() } else { imp.from.get().to(imp.to.get(), t) });
            stage.queue_draw();
            if t < 1.0 {
                return glib::ControlFlow::Continue;
            }
            imp.moving.set(false);
            imp.frames.borrow_mut().tell(if imp.shown.get().is_some() { "opening" } else { "closing" });
            if imp.shown.get().is_none()
                && let Some(key) = imp.drawn.take()
            {
                imp.bodies.borrow()[&key].widget.set_visible(false);
            }
            glib::ControlFlow::Break
        });
    }

    /// Where the pointer is ours: the box, and the open frame with the way to it. The rest clicks through.
    fn set_input(&self) {
        let imp = self.imp();
        let Some(surface) = self.native().and_then(|n| n.surface()) else { return };
        let height = self.height() as f32;
        let int = |r: Rect| {
            let r = if imp.bottom.get() { r.flip(height) } else { r };
            cairo::RectangleInt::new(r.x as i32, r.y as i32, r.w.ceil() as i32, r.h.ceil() as i32)
        };
        let home = imp.strip_at.get();
        let region = cairo::Region::create_rectangle(&int(home));
        if imp.shown.get().is_some() {
            _ = region.union_rectangle(&int(imp.to.get()));
            if imp.panel.get() {
                _ = region.union_rectangle(&int(Rect { h: PILL + GAP, ..home }));
            }
        }
        surface.set_input_region(Some(&region));
    }
}
