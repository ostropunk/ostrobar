//! A few characters in the middle of a screen, as large as there's room for: a countdown.

use crate::style::rgba;
use gtk::{cairo, gdk, glib, gsk, pango, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::theme::Theme;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// So much of the screen's height a digit takes, and of its width two of them.
const HIGH: f64 = 0.7;
const WIDE: f64 = 0.9;
/// A new one comes a little larger and fainter than it is after this, in µs.
const SETTLES: f64 = 450_000.0;
const LARGER: f64 = 0.12;
const FAINTER: f64 = 0.6;
/// How opaque it is.
const SOLID: f64 = 0.92;
/// The dark edge it's read by over anything: so many lines around it, each wider and paler.
const EDGE: [(f64, f64); 4] = [(0.10, 0.10), (0.07, 0.15), (0.04, 0.2), (0.015, 0.4)];
/// What the font is measured at.
const MEASURE: f64 = 100.0;

pub struct Large {
    window: gtk::Window,
    area: gtk::DrawingArea,
    text: Rc<RefCell<String>>,
    /// When this one came, in µs; 0: it hasn't been drawn yet; none: it has settled.
    came: Rc<Cell<Option<i64>>>,
    still: bool,
}

impl Large {
    pub fn new(app: &gtk::Application, monitor: &gdk::Monitor, theme: &Theme, text: &str) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some("ostrobar-rs-large"));
        window.set_layer(Layer::Overlay);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        let area = gtk::DrawingArea::builder().accessible_role(gtk::AccessibleRole::Presentation).build();
        let (shown, came) = (Rc::new(RefCell::new(String::new())), Rc::new(Cell::new(None::<i64>)));
        let (ink, edge) = (rgba(theme.role("text"), 1.0), rgba(theme.role("bgSolid"), 1.0));
        let font = theme.font.clone();
        area.set_draw_func({
            let (shown, came) = (shown.clone(), came.clone());
            move |area, cairo, width, height| {
                let now = area.frame_clock().map_or(0, |clock| clock.frame_time());
                let since = match came.get() {
                    Some(0) => 0.0,
                    Some(came) => ((now - came) as f64 / SETTLES).clamp(0.0, 1.0),
                    None => 1.0,
                };
                let left = (1.0 - since).powi(3);
                let (scale, solid) = (1.0 + LARGER * left, SOLID * (1.0 - FAINTER * left));
                let room = (f64::from(width), f64::from(height));
                if let Err(e) = draw(area, cairo, &shown.borrow(), &font, room, (scale, solid), (&ink, &edge))
                {
                    log::warn!("the large \"{}\" isn't drawn: {e}", shown.borrow());
                }
            }
        });
        window.set_child(Some(&area));
        // (clicks go through: the user gets ready meanwhile)
        window.connect_map(|window| {
            if let Some(surface) = window.surface() {
                surface.set_input_region(Some(&cairo::Region::create()));
            }
        });
        let new = Self { window, area, text: shown, came, still: theme.reduce_motion };
        new.set(text);
        new.window.present();
        new
    }

    pub fn set(&self, text: &str) {
        text.clone_into(&mut self.text.borrow_mut());
        self.area.queue_draw();
        if self.still || self.came.replace(Some(0)).is_some() {
            return;
        }
        let came = self.came.clone();
        self.area.add_tick_callback(move |area, clock| {
            let now = clock.frame_time();
            let began = came.get().filter(|at| *at > 0).unwrap_or(now);
            let settled = (now - began) as f64 > SETTLES;
            came.set((!settled).then_some(began));
            area.queue_draw();
            if settled { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    }
}

impl Drop for Large {
    fn drop(&mut self) {
        self.window.destroy();
    }
}

/// `how`: its scale, and how opaque it is.
fn draw(
    area: &gtk::DrawingArea,
    cairo: &cairo::Context,
    text: &str,
    font: &str,
    (width, height): (f64, f64),
    (scale, solid): (f64, f64),
    (ink, edge): (&gdk::RGBA, &gdk::RGBA),
) -> Result<(), cairo::Error> {
    let layout = area.create_pango_layout(None);
    let mut described = pango::FontDescription::from_string(font);
    described.set_weight(pango::Weight::Heavy);
    let mut sized = |px: f64, text: &str| {
        described.set_absolute_size(px * f64::from(pango::SCALE));
        layout.set_font_description(Some(&described));
        layout.set_text(text);
        layout.pixel_extents().0
    };
    // (as two digits have room, so that each of them is as large)
    let (digit, two) = (sized(MEASURE, "0"), sized(MEASURE, "10"));
    let fits =
        (height * HIGH / f64::from(digit.height().max(1))).min(width * WIDE / f64::from(two.width().max(1)));
    let px = MEASURE * fits;
    // (the digits' own middle in the screen's, not the line's)
    let (digit, its) = (sized(px, "0"), sized(px, text));
    let middle = |from: i32, long: i32| f64::from(from) + f64::from(long) / 2.0;
    cairo.translate(width / 2.0, height / 2.0);
    cairo.scale(scale, scale);
    cairo.translate(-middle(its.x(), its.width()), -middle(digit.y(), digit.height()));
    let path = gsk::PathBuilder::new();
    path.add_layout(&layout);
    path.to_path().to_cairo(cairo);
    cairo.set_line_join(cairo::LineJoin::Round);
    let paint = |color: &gdk::RGBA, alpha: f64| {
        let [r, g, b] = [color.red(), color.green(), color.blue()].map(f64::from);
        cairo.set_source_rgba(r, g, b, alpha);
    };
    for (wide, alpha) in EDGE {
        paint(edge, alpha * solid);
        cairo.set_line_width(px * wide);
        cairo.stroke_preserve()?;
    }
    paint(ink, solid);
    cairo.fill()
}
