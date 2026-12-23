//! The theme as GTK's CSS, for what GTK draws itself.

use crate::nodes::{ICON, PLAIN};
use gtk4::gdk;
use ostrobar_core::theme::{Rgb, Theme};
use ostrobar_protocol::look::{COLORS, TextSize};

/// How high a button, a field or a row on a card is, before the scale.
pub const ROW: f64 = 24.0;

pub fn rgba(color: Rgb, alpha: f64) -> gdk::RGBA {
    let part = |v: u8| f32::from(v) / 255.0;
    gdk::RGBA::new(part(color.0), part(color.1), part(color.2), alpha as f32)
}

/// The font's name comes from the user's config: only what a name can hold.
fn font(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect()
}

/// How long a tab takes to another colour (ms).
fn fade(theme: &Theme) -> u32 {
    if theme.reduce_motion { 0 } else { 150 }
}

pub fn css(theme: &Theme) -> String {
    let parts =
        [tabs, near_tabs, tab_icons, buttons, fields, choices, sliders, containers, around, colored_sliders];
    parts.iter().map(|part| part(theme)).collect()
}

/// The bar's window and its tabs.
fn tabs(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    let mut css = format!(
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
        ms = fade(theme),
    );
    if !theme.reduce_motion {
        css.push_str(
            "
         @keyframes breathes { to { opacity: 0.35; } }
         .ostrobar .breathes { animation: breathes 700ms ease-in-out infinite alternate; }",
        );
    }
    css
}

/// A tab whose card is open and those in its box, and the parts of a tab.
fn near_tabs(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar button.tab.on {{ background: none; }}
         .ostrobar button.tab.near {{ background: {raised}; border-radius: {tab}px; }}
         .ostrobar button.tab.near:hover {{ background: {high}; }}
         .ostrobar .part:hover {{ opacity: 0.6; }}",
        raised = hex("bgRaised"),
        high = hex("bgHigh"),
        tab = theme.sizes.tab_radius.min(theme.sizes.pill_height / 2),
    )
}

/// A tab's plain icons, and how they light up: under the pointer (a side bar's folded out is), and while its card is open.
fn tab_icons(theme: &Theme) -> String {
    let ms = fade(theme);
    let lit = theme.role("buttonHover").hex();
    let icon = |role: &str| {
        format!(
            "
         .ostrobar .{ICON}.{role} {{ color: {}; transition: color {ms}ms; }}
         .ostrobar button.tab:hover .{ICON}.{role}, .ostrobar button.tab.on .{ICON}.{role}, .ostrobar .lit .{ICON}.{role} {{ color: {lit}; }}",
            theme.role(role).hex()
        )
    };
    PLAIN.into_iter().map(icon).collect()
}

/// What's pressed on a card.
fn buttons(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar button.element, .ostrobar button.row, .ostrobar button.area, .ostrobar button.press {{
             all: unset; border-radius: {radius}px; color: {text}; }}
         .ostrobar button.element {{ background: {high}; padding: 0 {pad}px; min-height: {row}px; }}
         .ostrobar button.element:hover {{ background: {border}; }}
         .ostrobar button.element.accent, .ostrobar button.element.accent:hover {{ background: {accent}; }}
         .ostrobar button.word {{ all: unset; padding-right: {apart}px; }}
         .ostrobar button.word > box {{ min-height: {low}px; border-bottom: {under}px solid transparent; }}
         .ostrobar button.word:hover > box {{ background: {high}; }}
         .ostrobar button.word.accent > box {{ border-bottom-color: {accent}; }}
         .ostrobar button.row {{ padding: 0 {half}px; margin: 0 -{half}px; }}
         .ostrobar button.row:hover, .ostrobar button.press:hover {{ background: {high}; }}
         .ostrobar button.area:hover {{ background: alpha({text}, 0.06); }}",
        border = hex("border"),
        high = hex("bgHigh"),
        accent = hex("accent"),
        text = hex("text"),
        radius = theme.sizes.radius,
        pad = theme.px(10.0),
        half = theme.px(6.0),
        apart = theme.px(9.0),
        low = theme.px(16.0),
        under = theme.px(2.0),
        row = theme.px(ROW),
    )
}

/// What's written in, one line or many.
fn fields(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar entry, .ostrobar dropdown > button {{ all: unset; min-height: {row}px; padding: 0 {pad}px; border-radius: {radius}px;
             background: {raised}; color: {text}; caret-color: {accent}; font-size: {body}px; }}
         .ostrobar entry selection {{ background: {select}; color: {text}; }}
         .ostrobar entry placeholder {{ color: {faint}; }}
         .ostrobar .area {{ margin: 0; background: {raised}; border-radius: {radius}px; }}
         .ostrobar .area textview, .ostrobar .area textview text {{ background: none; color: {text}; caret-color: {accent}; font-size: {body}px; }}
         .ostrobar .area textview {{ padding: {half}px {pad}px; }}
         .ostrobar .area textview text selection {{ background: {select}; color: {text}; }}
         .ostrobar entry.wrong {{ outline: 2px solid {error}; outline-offset: -1px; }}
         .ostrobar entry.marked {{ min-height: {field}px; padding-left: {mark}px; }}",
        raised = hex("bgRaised"),
        select = hex("bgSelect"),
        faint = hex("textFaint"),
        accent = hex("accent"),
        text = hex("text"),
        body = theme.text(TextSize::Body),
        radius = theme.sizes.radius,
        pad = theme.px(10.0),
        half = theme.px(6.0),
        row = theme.px(ROW),
        field = theme.px(36.0),
        mark = theme.px(38.0),
        error = hex("error"),
    )
}

/// A long list, or tiles.
fn choices(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar .choices {{ background: none; color: {text}; }}
         .ostrobar .choices > row, .ostrobar .choices > child {{ all: unset; border-radius: {radius}px; padding: 0 {half}px; margin: 1px 0; }}
         .ostrobar .choices > child {{ padding: 0; margin: 1px; }}
         .ostrobar .choices > row:hover, .ostrobar .choices > child:hover {{ background: {raised}; }}
         .ostrobar .choices > row:selected, .ostrobar .choices > child:selected {{ background: {high}; }}
         .ostrobar .choices > child:selected {{ outline: 1px solid {select}; outline-offset: -1px; }}
         .ostrobar .choices.inside > child:selected {{ outline-color: {accent}; }}",
        raised = hex("bgRaised"),
        select = hex("bgSelect"),
        high = hex("bgHigh"),
        accent = hex("accent"),
        text = hex("text"),
        radius = theme.sizes.radius,
        half = theme.px(6.0),
    )
}

/// Sliders and switches.
fn sliders(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar scale {{ padding: 0 6px; min-height: {row}px; min-width: 60px; }}
         .ostrobar scale slider {{ min-width: 12px; min-height: 12px; margin: -3px -6px; padding: 0; border: none; box-shadow: none; border-radius: 6px; background: {text}; }}
         .ostrobar scale trough {{ background: {high}; min-height: 6px; border: none; border-radius: 3px; }}
         .ostrobar scale highlight {{ margin: 0; min-width: 0; background: {accent}; min-height: 6px; border: none; border-radius: 3px; }}
         .ostrobar switch {{ min-width: 30px; min-height: 16px; padding: 0; border: none; box-shadow: none; border-radius: 8px; background: {high}; }}
         .ostrobar switch slider {{ min-width: 12px; min-height: 12px; margin: 2px; padding: 0; border: none; box-shadow: none; border-radius: 6px; background: {dim}; }}
         .ostrobar switch:checked {{ background: {accent}; }}
         .ostrobar switch:checked slider {{ background: {on_accent}; }}
         .ostrobar switch image {{ -gtk-icon-size: 1px; opacity: 0; }}",
        dim = hex("textDim"),
        on_accent = hex("textOnAccent"),
        high = hex("bgHigh"),
        accent = hex("accent"),
        text = hex("text"),
        row = theme.px(ROW),
    )
}

/// What holds others, and the lists that drop down.
fn containers(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar separator {{ background: {high}; min-height: 1px; min-width: 1px; }}
         .ostrobar scrolledwindow {{ margin: 0 -{half}px; }}
         .ostrobar .alone scrolledwindow {{ margin: 0; }}
         .ostrobar viewport {{ padding: 0 {half}px; }}
         .ostrobar scrollbar {{ background: none; border: none; }}
         .ostrobar scrollbar slider {{ background: {select}; min-width: 4px; min-height: 24px; border-radius: 2px; border: none; }}
         .ostrobar scrolledwindow undershoot, .ostrobar scrolledwindow overshoot {{ background: none; box-shadow: none; }}
         .ostrobar popover contents {{ background: {bg}; color: {text}; border: 1px solid {border}; border-radius: {radius}px; box-shadow: none; padding: 4px; }}
         .ostrobar popover listview {{ font-size: {body}px; background: none; color: {text}; }}
         .ostrobar popover row {{ border-radius: {radius}px; min-height: {row}px; padding: 0 {half}px; }}
         .ostrobar popover row:hover, .ostrobar popover row:selected {{ background: {high}; color: {text}; }}
         tooltip.background {{ background: {bg}; color: {text}; border: 1px solid {border}; border-radius: {radius}px; box-shadow: none; }}
         tooltip label {{ font-family: \"{font}\"; font-size: {body}px; }}",
        font = font(&theme.font),
        border = hex("border"),
        select = hex("bgSelect"),
        bg = hex("bg"),
        high = hex("bgHigh"),
        text = hex("text"),
        body = theme.text(TextSize::Body),
        radius = theme.sizes.radius,
        half = theme.px(6.0),
        row = theme.px(ROW),
    )
}

/// The keyboard's ring, and what's shown outside the bar.
fn around(theme: &Theme) -> String {
    let hex = |name| theme.role(name).hex();
    format!(
        "
         .ostrobar button:focus-visible, .ostrobar entry:focus-within, .ostrobar .area:focus-within, .ostrobar scale:focus-visible, .ostrobar switch:focus-visible, .ostrobar .stop:focus-visible {{
             outline: 2px solid {accent}; outline-offset: -1px; }}
         .ostrobar button.word:focus-visible {{ outline: none; }}
         .ostrobar button.word:focus-visible > box {{ outline: 2px solid {accent}; outline-offset: 2px; border-radius: {radius}px; }}
         .ostrobar .indicator {{ background: {bg}; border: 1px solid {border}; border-radius: {card}px; padding: 0 {pad_wide}px; }}
         /* (a window with nothing in it isn't shown, and gets no clicks) */
         .ostrobar .around {{ background: rgba(0, 0, 0, 0.005); }}
         .ostrobar .popup {{ background: {bg}; border: 1px solid {border}; border-radius: {card}px; padding: {pad}px; }}
         .ostrobar .popup.urgent {{ border-color: {error}; }}
         .ostrobar .stop:focus-visible {{ outline-offset: 2px; border-radius: {radius}px; }}",
        border = hex("border"),
        bg = hex("bg"),
        accent = hex("accent"),
        error = hex("error"),
        radius = theme.sizes.radius,
        card = theme.sizes.card_radius,
        pad_wide = theme.px(16.0),
        pad = theme.px(10.0),
    )
}

/// A slider in a colour of its own.
fn colored_sliders(theme: &Theme) -> String {
    let one = |name: &&str| {
        format!("\n.ostrobar scale.{name} highlight {{ background: {}; }}", theme.role(name).hex())
    };
    COLORS.iter().filter(|name| **name != "clear").map(one).collect()
}
