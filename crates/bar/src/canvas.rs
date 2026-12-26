//! A drawing. The shapes are drawn with GSK, and the areas that can be clicked are real buttons on top of it,
//! so the keyboard and the screen reader Orca find them without any code of ours.

use crate::style::rgba;
use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::{focus_moves::Direction, theme::Theme};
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
        pub is_fixed: Cell<bool>,
        pub shapes: RefCell<Vec<Shape>>,
        pub area_buttons: RefCell<Vec<(Area, gtk::Button)>>,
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
            for (_, button) in self.area_buttons.take() {
                button.unparent();
            }
        }
    }

    impl WidgetImpl for Canvas {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            if self.is_fixed.get() {
                gtk::SizeRequestMode::ConstantSize
            } else {
                gtk::SizeRequestMode::HeightForWidth
            }
        }
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.size.get();
            if self.is_fixed.get() {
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
            for (area, button) in self.area_buttons.borrow().iter() {
                let (_, w, ..) = button.measure(gtk::Orientation::Horizontal, -1);
                let transform =
                    gsk::Transform::new().translate(&graphene::Point::new(area.x * scale, area.y * scale));
                button.allocate(
                    ((area.width * scale) as i32).max(w),
                    (area.height * scale) as i32,
                    -1,
                    Some(transform),
                );
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let Some(theme) = self.theme.borrow().clone() else { return };
            let scale = obj.width() as f32 / self.size.get().0;
            snapshot.save();
            snapshot.scale(scale, scale);
            for shape in self.shapes.borrow().iter() {
                draw_shape(&obj, snapshot, shape, &theme);
            }
            if let Some(pad) = self.pad.borrow().as_ref() {
                pad.draw_mark(snapshot, self.size.get());
            }
            snapshot.restore();
            for (_, button) in self.area_buttons.borrow().iter() {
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
        self.imp().is_fixed.set(true);
        self.queue_resize();
    }

    pub fn is_fixed(&self) -> bool {
        self.imp().is_fixed.get()
    }

    pub fn new(
        width: f32,
        height: f32,
        shapes: &[Shape],
        areas: &[Area],
        theme: &Rc<Theme>,
        on_used: impl Fn(&str) + Clone + 'static,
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
            let (on_used_clone, action) = (on_used.clone(), area.action.clone());
            button.connect_clicked(move |_| on_used_clone(&action));
            button.set_parent(&canvas);
            imp.area_buttons.borrow_mut().push((area.clone(), button));
        }
        canvas
    }
}

/// Makes a drawing something to point in: holds the place that is pointed at and who is told when it moves.
pub struct Pad {
    point: (Option<f32>, Option<f32>),
    step: f32,
    on_moved: Rc<dyn Fn(String)>,
}

impl Pad {
    /// Draws the mark at the chosen place. It is white with a black edge, so that it shows on every colour.
    /// If it can only move in one direction, it is a bar across the drawing.
    fn draw_mark(&self, snapshot: &gtk::Snapshot, (width, height): (f32, f32)) {
        const MARK_SIZE: f32 = 14.0;
        const BAR_THICKNESS: f32 = 8.0;
        let (w, h) = match self.point {
            (Some(_), Some(_)) => (MARK_SIZE, MARK_SIZE),
            (None, _) => (width + BAR_THICKNESS / 2.0, BAR_THICKNESS),
            (_, None) => (BAR_THICKNESS, height + BAR_THICKNESS / 2.0),
        };
        let (x, y) = (self.point.0.unwrap_or(0.5) * width, self.point.1.unwrap_or(0.5) * height);
        let rect = graphene::Rect::new(x - w / 2.0, y - h / 2.0, w, h);
        let corner_radius = if w == h { MARK_SIZE / 2.0 } else { 2.0 };
        let outline = gsk::RoundedRect::from_rect(rect, corner_radius);
        for (color, line_width) in [(gdk::RGBA::BLACK, 3.5), (gdk::RGBA::WHITE, 1.5)] {
            let path = gsk::PathBuilder::new();
            path.add_rounded_rect(&outline);
            snapshot.append_stroke(&path.to_path(), &gsk::Stroke::new(line_width), &color);
        }
    }
}

impl Canvas {
    /// Lets the user point in the drawing. `on_moved` is told the place as shares of the width and the height,
    /// such as "0.25 0.8". If a part of `point` is None, the mark doesn't move in that direction.
    pub fn make_pointable(
        &self,
        point: (Option<f32>, Option<f32>),
        step: f32,
        on_moved: impl Fn(String) + 'static,
    ) {
        self.imp().pad.replace(Some(Pad { point, step, on_moved: Rc::new(on_moved) }));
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
                canvas.point_at(x, y);
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |drag, dx, dy| {
                if let Some((x, y)) = drag.start_point() {
                    canvas.point_at(x + dx, y + dy);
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

    fn point_at(&self, x: f64, y: f64) {
        let fraction = |position: f64, length: i32| (position as f32 / length.max(1) as f32).clamp(0.0, 1.0);
        self.move_mark((fraction(x, self.width()), fraction(y, self.height())));
    }

    /// Moves the mark one step with an arrow key. Returns false if there is nothing to point in, or if Up or
    /// Down is pressed at the edge, so that the keyboard goes on to what is there.
    pub fn step_mark(&self, direction: Direction) -> bool {
        let Some(((x, y), step)) = self.imp().pad.borrow().as_ref().map(|pad| (pad.point, pad.step)) else {
            return false;
        };
        let (dx, dy) = match direction {
            Direction::Left => (-step, 0.0),
            Direction::Right => (step, 0.0),
            Direction::Up => (0.0, -step),
            Direction::Down => (0.0, step),
        };
        // If the mark can only move in one direction, every arrow key moves it that way.
        let (dx, dy) = match (x, y) {
            (None, _) => (0.0, dx + dy),
            (_, None) => (dx + dy, 0.0),
            _ => (dx, dy),
        };
        let stepped =
            |start: Option<f32>, distance: f32| (start.unwrap_or_default() + distance).clamp(0.0, 1.0);
        self.move_mark((stepped(x, dx), stepped(y, dy)))
            || matches!(direction, Direction::Left | Direction::Right)
    }

    /// Moves the mark. Returns true if that is a new place.
    fn move_mark(&self, (x, y): (f32, f32)) -> bool {
        let on_moved = {
            let mut pad = self.imp().pad.borrow_mut();
            let Some(pad) = pad.as_mut() else { return false };
            let new_point = (pad.point.0.map(|_| x), pad.point.1.map(|_| y));
            if new_point == pad.point {
                return false;
            }
            pad.point = new_point;
            pad.on_moved.clone()
        };
        self.queue_draw();
        let (x, y) = self.imp().pad.borrow().as_ref().map(|pad| pad.point).unwrap_or_default();
        on_moved(format!("{} {}", x.unwrap_or_default(), y.unwrap_or_default()));
        true
    }

    /// Shows the pill's latest shapes and place. While the user holds the mark, the user decides where it is,
    /// so the pill's place is ignored.
    pub fn update_pad(&self, shapes: &[Shape], point: (Option<f32>, Option<f32>)) {
        self.imp().shapes.replace(shapes.to_vec());
        if !self.is_dragged() {
            self.set_point(point);
        }
        self.queue_draw();
    }

    /// Puts the mark at this place, without telling the pill.
    pub fn set_point(&self, point: (Option<f32>, Option<f32>)) {
        if let Some(pad) = self.imp().pad.borrow_mut().as_mut() {
            pad.point = point;
        }
        self.queue_draw();
    }

    #[cfg(test)]
    pub fn point(&self) -> (Option<f32>, Option<f32>) {
        self.imp().pad.borrow().as_ref().map(|pad| pad.point).unwrap_or_default()
    }

    pub fn is_dragged(&self) -> bool {
        self.state_flags().contains(gtk::StateFlags::ACTIVE)
    }
}

fn theme_color(theme: &Theme, color: &Color) -> gtk::gdk::RGBA {
    theme.color(color).map_or(gtk::gdk::RGBA::TRANSPARENT, |c| rgba(c, 1.0))
}

fn draw_shape(widget: &Canvas, snapshot: &gtk::Snapshot, shape: &Shape, theme: &Theme) {
    let circle_path = |x, y, r| {
        let path = gsk::PathBuilder::new();
        path.add_circle(&graphene::Point::new(x, y), r);
        path.to_path()
    };
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => {
            let path = gsk::PathBuilder::new();
            let rect = graphene::Rect::new(*x, *y, *width, *height);
            path.add_rounded_rect(&gsk::RoundedRect::from_rect(rect, *radius));
            paint_path(snapshot, &path.to_path(), paint, theme);
        }
        Shape::Circle { x, y, radius, paint } => {
            paint_path(snapshot, &circle_path(*x, *y, *radius), paint, theme)
        }
        Shape::Path { d, paint } => {
            if let Ok(path) = gsk::Path::parse(d) {
                paint_path(snapshot, &path, paint, theme);
            }
        }
        Shape::Text { x, y, text, size, color: text_color, anchor } => {
            let layout = widget.create_pango_layout(Some(text));
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrSize::new_size_absolute(theme.text_size(*size) * pango::SCALE));
            layout.set_attributes(Some(&attributes));
            let width = layout.pixel_size().0 as f32;
            let offset = match anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => width / 2.0,
                Anchor::End => width,
            };
            let baseline = layout.baseline() as f32 / pango::SCALE as f32;
            snapshot.save();
            snapshot.translate(&graphene::Point::new(x - offset, y - baseline));
            let drawn_color = text_color.clone().unwrap_or(Color::theme("text"));
            snapshot.append_layout(&layout, &theme_color(theme, &drawn_color));
            snapshot.restore();
        }
        Shape::Unknown => {}
    }
}

fn paint_path(snapshot: &gtk::Snapshot, path: &gsk::Path, paint: &Paint, theme: &Theme) {
    let opacity = paint.opacity.unwrap_or(1.0);
    if opacity < 1.0 {
        snapshot.push_opacity(f64::from(opacity));
    }
    match &paint.fill {
        Some(Fill::Color(color)) => {
            snapshot.append_fill(path, gsk::FillRule::Winding, &theme_color(theme, color))
        }
        Some(Fill::Gradient { colors, from, to }) => {
            if let Some(bounds) = path.bounds() {
                let last_index = colors.len().saturating_sub(1).max(1) as f32;
                let stops: Vec<_> = colors
                    .iter()
                    .enumerate()
                    .map(|(i, c)| gsk::ColorStop::new(i as f32 / last_index, theme_color(theme, c)))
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
        let stroke_style = gsk::Stroke::new(paint.stroke_width.unwrap_or(1.0));
        stroke_style.set_line_join(gsk::LineJoin::Round);
        snapshot.append_stroke(path, &stroke_style, &theme_color(theme, stroke));
    }
    if opacity < 1.0 {
        snapshot.pop();
    }
}
