//! A drawing. The shapes are drawn with GSK, and the areas that can be clicked are real buttons on top of it,
//! so the keyboard and the screen reader Orca find them without any code of ours.

use crate::style::rgba;
use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::{steps::Way, theme::Theme};
use ostrobar_protocol::{
    drawing::{Anchor, Area, Fill, Paint, Shape},
    look::Color,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub size: Cell<(f32, f32)>,
        /// Whether the drawing keeps the size it was given. Otherwise it is scaled to the width there is.
        pub fixed: Cell<bool>,
        pub shapes: RefCell<Vec<Shape>>,
        pub areas: RefCell<Vec<(Area, gtk::Button)>>,
        pub theme: RefCell<Option<Rc<Theme>>>,
        pub pad: RefCell<Option<super::Pad>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "OstrobarCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Canvas {
        fn dispose(&self) {
            for (_, button) in self.areas.take() {
                button.unparent();
            }
        }
    }

    impl WidgetImpl for Canvas {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            if self.fixed.get() {
                gtk::SizeRequestMode::ConstantSize
            } else {
                gtk::SizeRequestMode::HeightForWidth
            }
        }
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.size.get();
            if self.fixed.get() {
                let size = if orientation == gtk::Orientation::Vertical { h } else { w }.ceil() as i32;
                return (size, size, -1, -1);
            }
            let size = match orientation {
                gtk::Orientation::Vertical if for_size > 0 => (for_size as f32 * h / w).ceil() as i32,
                gtk::Orientation::Vertical => h as i32,
                _ => return (1, w as i32, -1, -1),
            };
            (size, size, -1, -1)
        }
        fn size_allocate(&self, width: i32, _height: i32, _baseline: i32) {
            let scale = width as f32 / self.size.get().0;
            for (a, button) in self.areas.borrow().iter() {
                let (_, w, ..) = button.measure(gtk::Orientation::Horizontal, -1);
                let at = gsk::Transform::new().translate(&graphene::Point::new(a.x * scale, a.y * scale));
                button.allocate(((a.width * scale) as i32).max(w), (a.height * scale) as i32, -1, Some(at));
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let Some(theme) = self.theme.borrow().clone() else { return };
            let scale = obj.width() as f32 / self.size.get().0;
            snapshot.save();
            snapshot.scale(scale, scale);
            for shape in self.shapes.borrow().iter() {
                draw(&obj, snapshot, shape, &theme);
            }
            if let Some(pad) = self.pad.borrow().as_ref() {
                pad.mark(snapshot, self.size.get());
            }
            snapshot.restore();
            for (_, button) in self.areas.borrow().iter() {
                obj.snapshot_child(button, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub fn fix_size(&self) {
        self.imp().fixed.set(true);
        self.queue_resize();
    }

    pub fn is_fixed(&self) -> bool {
        self.imp().fixed.get()
    }

    pub fn new(
        width: f32,
        height: f32,
        shapes: &[Shape],
        areas: &[Area],
        theme: &Rc<Theme>,
        used: impl Fn(&str) + Clone + 'static,
    ) -> Self {
        let canvas: Self = glib::Object::new();
        let imp = canvas.imp();
        imp.size.set((width, height));
        imp.shapes.replace(shapes.to_vec());
        imp.theme.replace(Some(theme.clone()));
        for area in areas {
            let button = gtk::Button::new();
            button.add_css_class("area");
            button.update_property(&[gtk::accessible::Property::Label(&area.spoken)]);
            let (used, action) = (used.clone(), area.action.clone());
            button.connect_clicked(move |_| used(&action));
            button.set_parent(&canvas);
            imp.areas.borrow_mut().push((area.clone(), button));
        }
        canvas
    }
}

/// Makes a drawing something to point in: holds the place that is pointed at and who is told when it moves.
pub struct Pad {
    at: (Option<f32>, Option<f32>),
    step: f32,
    moved: Rc<dyn Fn(String)>,
}

impl Pad {
    /// Draws the mark at the chosen place. It is white with a black edge, so that it shows on every colour.
    /// If it can only move in one direction, it is a bar across the drawing.
    fn mark(&self, snapshot: &gtk::Snapshot, (width, height): (f32, f32)) {
        const SIZE: f32 = 14.0;
        const THIN: f32 = 8.0;
        let (w, h) = match self.at {
            (Some(_), Some(_)) => (SIZE, SIZE),
            (None, _) => (width + THIN / 2.0, THIN),
            (_, None) => (THIN, height + THIN / 2.0),
        };
        let (x, y) = (self.at.0.unwrap_or(0.5) * width, self.at.1.unwrap_or(0.5) * height);
        let rect = graphene::Rect::new(x - w / 2.0, y - h / 2.0, w, h);
        let round = if w == h { SIZE / 2.0 } else { 2.0 };
        let outline = gsk::RoundedRect::from_rect(rect, round);
        for (color, wide) in [(gdk::RGBA::BLACK, 3.5), (gdk::RGBA::WHITE, 1.5)] {
            let path = gsk::PathBuilder::new();
            path.add_rounded_rect(&outline);
            snapshot.append_stroke(&path.to_path(), &gsk::Stroke::new(wide), &color);
        }
    }
}

impl Canvas {
    /// Lets the user point in the drawing. `moved` is told the place as shares of the width and the height,
    /// such as "0.25 0.8". If a part of `at` is None, the mark doesn't move in that direction.
    pub fn pointed(&self, at: (Option<f32>, Option<f32>), step: f32, moved: impl Fn(String) + 'static) {
        self.imp().pad.replace(Some(Pad { at, step, moved: Rc::new(moved) }));
        self.set_focusable(true);
        self.add_css_class("stop");
        self.set_cursor_from_name(Some("crosshair"));
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |drag, x, y| {
                // Otherwise the card would take this for a click on itself.
                drag.set_state(gtk::EventSequenceState::Claimed);
                canvas.set_state_flags(gtk::StateFlags::ACTIVE, false);
                canvas.grab_focus();
                canvas.point(x, y);
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |drag, dx, dy| {
                if let Some((x, y)) = drag.start_point() {
                    canvas.point(x + dx, y + dy);
                }
            }
        ));
        drag.connect_end(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |_, _| canvas.unset_state_flags(gtk::StateFlags::ACTIVE)
        ));
        self.add_controller(drag);
    }

    fn point(&self, x: f64, y: f64) {
        let share = |at: f64, of: i32| (at as f32 / of.max(1) as f32).clamp(0.0, 1.0);
        self.go((share(x, self.width()), share(y, self.height())));
    }

    /// Moves the mark one step with an arrow key. Returns false if there is nothing to point in, or if Up or
    /// Down is pressed at the edge, so that the keyboard goes on to what is there.
    pub fn step(&self, way: Way) -> bool {
        let Some(((x, y), step)) = self.imp().pad.borrow().as_ref().map(|pad| (pad.at, pad.step)) else {
            return false;
        };
        let (dx, dy) = match way {
            Way::Left => (-step, 0.0),
            Way::Right => (step, 0.0),
            Way::Up => (0.0, -step),
            Way::Down => (0.0, step),
        };
        // If the mark can only move in one direction, every arrow key moves it that way.
        let (dx, dy) = match (x, y) {
            (None, _) => (0.0, dx + dy),
            (_, None) => (dx + dy, 0.0),
            _ => (dx, dy),
        };
        let to = |at: Option<f32>, by: f32| (at.unwrap_or_default() + by).clamp(0.0, 1.0);
        self.go((to(x, dx), to(y, dy))) || matches!(way, Way::Left | Way::Right)
    }

    /// Moves the mark. Returns true if that is a new place.
    fn go(&self, (x, y): (f32, f32)) -> bool {
        let moved = {
            let mut pad = self.imp().pad.borrow_mut();
            let Some(pad) = pad.as_mut() else { return false };
            let to = (pad.at.0.map(|_| x), pad.at.1.map(|_| y));
            if to == pad.at {
                return false;
            }
            pad.at = to;
            pad.moved.clone()
        };
        self.queue_draw();
        let (x, y) = self.imp().pad.borrow().as_ref().map(|pad| pad.at).unwrap_or_default();
        moved(format!("{} {}", x.unwrap_or_default(), y.unwrap_or_default()));
        true
    }

    /// Shows the pill's latest shapes and place. While the user holds the mark, the user decides where it is,
    /// so the pill's place is ignored.
    pub fn set_pad(&self, shapes: &[Shape], at: (Option<f32>, Option<f32>)) {
        self.imp().shapes.replace(shapes.to_vec());
        if !self.is_held()
            && let Some(pad) = self.imp().pad.borrow_mut().as_mut()
        {
            pad.at = at;
        }
        self.queue_draw();
    }

    pub fn is_held(&self) -> bool {
        self.state_flags().contains(gtk::StateFlags::ACTIVE)
    }
}

fn color(theme: &Theme, color: &Color) -> gtk::gdk::RGBA {
    theme.color(color).map_or(gtk::gdk::RGBA::TRANSPARENT, |c| rgba(c, 1.0))
}

fn draw(widget: &Canvas, snapshot: &gtk::Snapshot, shape: &Shape, theme: &Theme) {
    let circle = |x, y, r| {
        let path = gsk::PathBuilder::new();
        path.add_circle(&graphene::Point::new(x, y), r);
        path.to_path()
    };
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => {
            let path = gsk::PathBuilder::new();
            let rect = graphene::Rect::new(*x, *y, *width, *height);
            path.add_rounded_rect(&gsk::RoundedRect::from_rect(rect, *radius));
            painted(snapshot, &path.to_path(), paint, theme);
        }
        Shape::Circle { x, y, radius, paint } => painted(snapshot, &circle(*x, *y, *radius), paint, theme),
        Shape::Path { d, paint } => {
            if let Ok(path) = gsk::Path::parse(d) {
                painted(snapshot, &path, paint, theme);
            }
        }
        Shape::Text { x, y, text, size, color: ink, anchor } => {
            let layout = widget.create_pango_layout(Some(text));
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrSize::new_size_absolute(theme.text(*size) * pango::SCALE));
            layout.set_attributes(Some(&attributes));
            let width = layout.pixel_size().0 as f32;
            let left = match anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => width / 2.0,
                Anchor::End => width,
            };
            let baseline = layout.baseline() as f32 / pango::SCALE as f32;
            snapshot.save();
            snapshot.translate(&graphene::Point::new(x - left, y - baseline));
            let ink = ink.clone().unwrap_or(Color::theme("text"));
            snapshot.append_layout(&layout, &color(theme, &ink));
            snapshot.restore();
        }
        Shape::Unknown => {}
    }
}

fn painted(snapshot: &gtk::Snapshot, path: &gsk::Path, paint: &Paint, theme: &Theme) {
    let opacity = paint.opacity.unwrap_or(1.0);
    if opacity < 1.0 {
        snapshot.push_opacity(f64::from(opacity));
    }
    match &paint.fill {
        Some(Fill::Color(plain)) => snapshot.append_fill(path, gsk::FillRule::Winding, &color(theme, plain)),
        Some(Fill::Gradient { colors, from, to }) => {
            if let Some(bounds) = path.bounds() {
                let last = colors.len().saturating_sub(1).max(1) as f32;
                let stops: Vec<_> = colors
                    .iter()
                    .enumerate()
                    .map(|(i, c)| gsk::ColorStop::new(i as f32 / last, color(theme, c)))
                    .collect();
                snapshot.push_fill(path, gsk::FillRule::Winding);
                let point = |p: &[f32; 2]| graphene::Point::new(p[0], p[1]);
                snapshot.append_linear_gradient(&bounds, &point(from), &point(to), &stops);
                snapshot.pop();
            }
        }
        None => {}
    }
    if let Some(stroke) = &paint.stroke {
        let line = gsk::Stroke::new(paint.stroke_width.unwrap_or(1.0));
        line.set_line_join(gsk::LineJoin::Round);
        snapshot.append_stroke(path, &line, &color(theme, stroke));
    }
    if opacity < 1.0 {
        snapshot.pop();
    }
}
