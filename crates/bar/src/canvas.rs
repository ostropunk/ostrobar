//! A drawing: the shapes through GSK, and its areas as real buttons on top, so the keyboard and Orca
//! find them with nothing of ours in between.

use crate::style::rgba;
use gtk::{glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::theme::Theme;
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
        /// As big as it says, not as wide as there's room for.
        pub fixed: Cell<bool>,
        pub shapes: RefCell<Vec<Shape>>,
        pub areas: RefCell<Vec<(Area, gtk::Button)>>,
        pub theme: RefCell<Option<Rc<Theme>>>,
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
