//! The theme as CSS.

use crate::settings::Settings;
use ostrobar_core::theme::Theme;

/// The width of the marks beside the line to read, in pixels at 100 % scale. The text keeps this far from the edges.
pub const MARK_WIDTH: f64 = 36.0;

/// Returns the font's name with only the characters that such a name can have. It comes from the user's config, so it could
/// otherwise add CSS of its own.
fn safe_font_name(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect()
}

pub fn css(theme: &Theme, settings: &Settings) -> String {
    let hex = |name| theme.color_named(name).to_hex();
    format!(
        "window.prompter {{ background: {background}; color: {text}; font-family: \"{font}\"; }}
         .prompter .speech {{ font-size: {text_size}px; }}
         .prompter .mark {{ color: {accent}; font-size: {mark_size}px; }}
         .prompter .state {{ padding: {padding}px; font-size: {small_size}px; }}
         .prompter .warning {{ background: {text}; color: {background}; font-weight: bold; }}
         .prompter .light {{ background: {text}; }}
         .prompter .dark {{ background: {background}; }}
         .prompter .mirrored {{ transform: scale(-1, 1); }}",
        background = hex("bgSolid"),
        text = hex("text"),
        accent = hex("accent"),
        font = safe_font_name(&theme.font),
        text_size = theme.scaled_px(settings.text_size),
        mark_size = theme.scaled_px(MARK_WIDTH / 2.0),
        small_size = theme.tab_text_size(),
        padding = theme.spacing(1.0),
    )
}
