//! A few characters in the middle of the screen, as large as there is room for. They are used for a
//! countdown.

use crate::style::rgba;
use gtk::{cairo, gdk, glib, gsk, pango, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use ostrobar_core::theme::Theme;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// The most that the characters may take of the screen: a digit of its height, and two digits of its width.
const MAX_HEIGHT_FRACTION: f64 = 0.7;
const MAX_WIDTH_FRACTION: f64 = 0.9;
/// A new text starts a little larger and fainter than it ends. SETTLE_TIME_US is how long the change takes, in
/// microseconds. START_EXTRA_SCALE and START_LOST_OPACITY are how much larger and fainter it is at the start.
const SETTLE_TIME_US: f64 = 450_000.0;
const START_EXTRA_SCALE: f64 = 0.12;
const START_LOST_OPACITY: f64 = 0.6;
/// How opaque the text is, from 0 to 1.
const TEXT_OPACITY: f64 = 0.92;
/// The dark edge that makes the text readable on any background. It is drawn as several lines on top of each
/// other. Each one has a width, as a share of the font size, and an opacity.
const OUTLINE_LINES: [(f64, f64); 4] = [(0.10, 0.10), (0.07, 0.15), (0.04, 0.2), (0.015, 0.4)];
/// The font size used for measuring, in pixels.
const MEASURING_FONT_SIZE: f64 = 100.0;

pub struct LargeText {
    window: gtk::Window,
    area: gtk::DrawingArea,
    text: Rc<RefCell<String>>,
    /// When the current text came, in microseconds. If it is 0, the text hasn't been drawn yet. If it is
    /// None, the text has reached its final size.
    text_started_at: Rc<Cell<Option<i64>>>,
    reduces_motion: bool,
}

impl LargeText {
    pub fn new(app: &gtk::Application, monitor: &gdk::Monitor, theme: &Theme, text: &str) -> Self {
        let window = gtk::Window::builder().application(app).build();
        window.add_css_class("ostrobar");
        window.init_layer_shell();
        window.set_namespace(Some(crate::captures::LARGE_TEXT_LAYER));
        window.set_layer(Layer::Overlay);
        window.set_monitor(Some(monitor));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        let area = gtk::DrawingArea::builder().accessible_role(gtk::AccessibleRole::Presentation).build();
        let (shown_text, text_started_at) =
            (Rc::new(RefCell::new(String::new())), Rc::new(Cell::new(None::<i64>)));
        let (text_color, outline_color) =
            (rgba(theme.color_named("text"), 1.0), rgba(theme.color_named("bgSolid"), 1.0));
        let font = theme.font.clone();
        area.set_draw_func({
            let (shown_text, text_started_at) = (shown_text.clone(), text_started_at.clone());
            move |area, context, width, height| {
                let frame_time = area.frame_clock().map_or(0, |clock| clock.frame_time());
                let progress = match text_started_at.get() {
                    Some(0) => 0.0,
                    Some(started_at) => ((frame_time - started_at) as f64 / SETTLE_TIME_US).clamp(0.0, 1.0),
                    None => 1.0,
                };
                let remaining = (1.0 - progress).powi(3);
                let (scale, opacity) = (
                    1.0 + START_EXTRA_SCALE * remaining,
                    TEXT_OPACITY * (1.0 - START_LOST_OPACITY * remaining),
                );
                let size = (f64::from(width), f64::from(height));
                if let Err(e) = draw_text(
                    area,
                    context,
                    &shown_text.borrow(),
                    &font,
                    size,
                    (scale, opacity),
                    (&text_color, &outline_color),
                ) {
                    log::warn!("the large \"{}\" isn't drawn: {e}", shown_text.borrow());
                }
            }
        });
        window.set_child(Some(&area));
        // Clicks go through the window, since the user may be getting something ready meanwhile.
        window.connect_map(|window| {
            if let Some(surface) = window.surface() {
                surface.set_input_region(Some(&cairo::Region::create()));
            }
        });
        let large_text =
            Self { window, area, text: shown_text, text_started_at, reduces_motion: theme.reduce_motion };
        large_text.set_text(text);
        large_text.window.present();
        large_text
    }

    pub fn set_text(&self, text: &str) {
        text.clone_into(&mut self.text.borrow_mut());
        self.area.queue_draw();
        if self.reduces_motion || self.text_started_at.replace(Some(0)).is_some() {
            return;
        }
        let text_started_at = self.text_started_at.clone();
        self.area.add_tick_callback(move |area, clock| {
            let frame_time = clock.frame_time();
            let started_at = text_started_at.get().filter(|time| *time > 0).unwrap_or(frame_time);
            let has_settled = (frame_time - started_at) as f64 > SETTLE_TIME_US;
            text_started_at.set((!has_settled).then_some(started_at));
            area.queue_draw();
            if has_settled { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    }
}

impl Drop for LargeText {
    fn drop(&mut self) {
        self.window.destroy();
    }
}

/// Draws the text. `scale` makes it larger than its final size, and `opacity` is how opaque it is.
fn draw_text(
    area: &gtk::DrawingArea,
    context: &cairo::Context,
    text: &str,
    font: &str,
    (width, height): (f64, f64),
    (scale, opacity): (f64, f64),
    (text_color, outline_color): (&gdk::RGBA, &gdk::RGBA),
) -> Result<(), cairo::Error> {
    let layout = area.create_pango_layout(None);
    let mut font_description = pango::FontDescription::from_string(font);
    font_description.set_weight(pango::Weight::Heavy);
    let mut extents_at = |size: f64, text: &str| {
        font_description.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font_description));
        layout.set_text(text);
        layout.pixel_extents().0
    };
    // The size is the same for one digit as for two, so that the digits don't change size during a countdown.
    let (digit_extents, two_digit_extents) =
        (extents_at(MEASURING_FONT_SIZE, "0"), extents_at(MEASURING_FONT_SIZE, "10"));
    let scale_to_fit = (height * MAX_HEIGHT_FRACTION / f64::from(digit_extents.height().max(1)))
        .min(width * MAX_WIDTH_FRACTION / f64::from(two_digit_extents.width().max(1)));
    let font_size = MEASURING_FONT_SIZE * scale_to_fit;
    // The middle of the digits themselves is placed in the middle of the screen, and not the middle of the
    // line of text.
    let (digit_extents, text_extents) = (extents_at(font_size, "0"), extents_at(font_size, text));
    let middle_of = |start: i32, length: i32| f64::from(start) + f64::from(length) / 2.0;
    context.translate(width / 2.0, height / 2.0);
    context.scale(scale, scale);
    context.translate(
        -middle_of(text_extents.x(), text_extents.width()),
        -middle_of(digit_extents.y(), digit_extents.height()),
    );
    let path = gsk::PathBuilder::new();
    path.add_layout(&layout);
    path.to_path().to_cairo(context);
    context.set_line_join(cairo::LineJoin::Round);
    let set_color = |color: &gdk::RGBA, alpha: f64| {
        let [r, g, b] = [color.red(), color.green(), color.blue()].map(f64::from);
        context.set_source_rgba(r, g, b, alpha);
    };
    for (line_width, alpha) in OUTLINE_LINES {
        set_color(outline_color, alpha * opacity);
        context.set_line_width(font_size * line_width);
        context.stroke_preserve()?;
    }
    set_color(text_color, opacity);
    context.fill()
}
