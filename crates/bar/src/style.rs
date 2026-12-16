//! The theme as GTK's CSS, for what GTK draws itself.

use gtk4::gdk;
use ostrobar_core::theme::{Rgb, Theme};
use std::fmt::Write;

pub fn rgba(color: Rgb, alpha: f64) -> gdk::RGBA {
    let part = |v: u8| f32::from(v) / 255.0;
    gdk::RGBA::new(part(color.0), part(color.1), part(color.2), alpha as f32)
}

/// The font's name comes from the user's config: only what a name can hold.
fn font(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect()
}

pub fn css(theme: &Theme) -> String {
    let mut css = String::new();
    let hex = |name| theme.role(name).hex();
    _ = write!(
        css,
        "window.ostrobar {{ background: none; color: {text}; font-family: \"{font}\"; font-size: {size}px; }}
         .ostrobar button.tab {{ all: unset; padding: 0 {inset}px; border-radius: {radius}px; color: {text}; transition: background {ms}ms; }}
         .ostrobar.side button.tab {{ padding: {inset}px 0; }}
         .ostrobar button.tab:hover {{ background: {high}; }}
         .ostrobar button.tab:focus-visible {{ outline: 2px solid {accent}; outline-offset: -2px; }}
         .ostrobar button.tab.nothing {{ background: none; }}",
        text = hex("text"),
        high = hex("bgHigh"),
        accent = hex("accent"),
        font = font(&theme.font),
        size = theme.tab_text(),
        inset = theme.tab_inset(),
        radius = theme.sizes.radius,
        ms = if theme.reduce_motion { 0 } else { 150 },
    );
    css
}
