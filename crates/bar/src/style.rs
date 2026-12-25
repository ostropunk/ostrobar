//! The theme as CSS, for what GTK draws itself.

use crate::{
    nodes::{ICON_CLASS, PLAIN_COLORS},
    sheet::FOCUS_RING_SPACE,
};
use gtk4::gdk;
use ostrobar_core::theme::{Rgb, Theme};
use ostrobar_protocol::look::{COLORS, TextSize};

/// The height of a button, a field or a row in a card, in pixels at 100 % scale.
pub const ROW_HEIGHT: f64 = 24.0;

pub fn rgba(color: Rgb, alpha: f64) -> gdk::RGBA {
    let channel = |v: u8| f32::from(v) / 255.0;
    gdk::RGBA::new(channel(color.0), channel(color.1), channel(color.2), alpha as f32)
}

/// Returns the font's name with only the characters that such a name can have. It comes from the user's
/// config, so it could otherwise add CSS of its own.
fn safe_font_name(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect()
}

/// Returns how long a tab takes to change colour, in milliseconds.
fn fade_ms(theme: &Theme) -> u32 {
    if theme.reduce_motion { 0 } else { 150 }
}

pub fn css(theme: &Theme) -> String {
    let parts = [
        tabs_css,
        open_box_tabs_css,
        tab_icons_css,
        buttons_css,
        fields_css,
        choices_css,
        sliders_css,
        containers_css,
        focus_and_popups_css,
        colored_sliders_css,
    ];
    parts.iter().map(|part| part(theme)).collect()
}

/// The bar's window and its tabs.
fn tabs_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
    let mut css = format!(
        "window.ostrobar {{ background: none; color: {text}; font-family: \"{font}\"; font-size: {size}px; }}
         .ostrobar button.tab {{ all: unset; padding: 0 {inset}px; border-radius: {radius}px; color: {text}; transition: background {ms}ms; }}
         .ostrobar.side button.tab {{ padding: {inset}px 0; }}
         .ostrobar button.tab:hover {{ background: {high}; }}
         .ostrobar button.tab:focus-visible {{ outline: 2px solid {accent}; outline-offset: -2px; }}",
        text = hex("text"),
        high = hex("bgHigh"),
        accent = hex("accent"),
        font = safe_font_name(&theme.font),
        size = theme.tab_text_size(),
        inset = theme.tab_padding(),
        radius = theme.sizes.radius,
        ms = fade_ms(theme),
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

/// The tab whose card is open, the other tabs in its box, and the parts of a tab that can be clicked by
/// themselves.
fn open_box_tabs_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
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

/// The ordinary icons on a tab, and how they light up under the cursor and while the tab's card is open.
/// What is folded out from a side bar is lit all the time.
fn tab_icons_css(theme: &Theme) -> String {
    let ms = fade_ms(theme);
    let lit = theme.color_named("buttonHover").to_hex();
    let icon_css = |role: &str| {
        format!(
            "
         .ostrobar .{ICON_CLASS}.{role} {{ color: {}; transition: color {ms}ms; }}
         .ostrobar button.tab:hover .{ICON_CLASS}.{role}, .ostrobar button.tab.on .{ICON_CLASS}.{role}, .ostrobar .lit .{ICON_CLASS}.{role} {{ color: {lit}; }}",
            theme.color_named(role).to_hex()
        )
    };
    PLAIN_COLORS.into_iter().map(icon_css).collect()
}

/// Everything in a card that can be pressed.
fn buttons_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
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
        pad = theme.scaled_px(10.0),
        half = theme.scaled_px(6.0),
        apart = theme.scaled_px(9.0),
        low = theme.scaled_px(16.0),
        under = theme.scaled_px(2.0),
        row = theme.scaled_px(ROW_HEIGHT),
    )
}

/// Fields to write in, with one line or several.
fn fields_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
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
        body = theme.text_size(TextSize::Body),
        radius = theme.sizes.radius,
        pad = theme.scaled_px(10.0),
        half = theme.scaled_px(6.0),
        row = theme.scaled_px(ROW_HEIGHT),
        field = theme.scaled_px(36.0),
        mark = theme.scaled_px(38.0),
        error = hex("error"),
    )
}

/// Choices, as a list or as tiles.
fn choices_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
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
        half = theme.scaled_px(6.0),
    )
}

/// Sliders and switches.
fn sliders_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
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
        row = theme.scaled_px(ROW_HEIGHT),
    )
}

/// Containers, scrollbars, tooltips and the lists of drop-downs.
fn containers_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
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
        font = safe_font_name(&theme.font),
        border = hex("border"),
        select = hex("bgSelect"),
        bg = hex("bg"),
        high = hex("bgHigh"),
        text = hex("text"),
        body = theme.text_size(TextSize::Body),
        radius = theme.sizes.radius,
        half = theme.scaled_px(6.0),
        row = theme.scaled_px(ROW_HEIGHT),
    )
}

/// The ring that shows the keyboard focus, and what is shown outside the bar itself.
fn focus_and_popups_css(theme: &Theme) -> String {
    let hex = |name| theme.color_named(name).to_hex();
    format!(
        "
         .ostrobar button:focus-visible, .ostrobar entry:focus-within, .ostrobar .area:focus-within, .ostrobar scale:focus-visible, .ostrobar switch:focus-visible, .ostrobar .stop:focus-visible {{
             outline: 2px solid {accent}; outline-offset: -1px; }}
         .ostrobar button.word:focus-visible {{ outline: none; }}
         .ostrobar button.word:focus-visible > box {{ outline: 2px solid {accent}; outline-offset: {ring_gap}px; border-radius: {radius}px; }}
         .ostrobar .indicator {{ background: {bg}; border: 1px solid {border}; border-radius: {card}px; padding: 0 {pad_wide}px; }}
         /* It must have some colour, because a window without content isn't shown and gets no clicks. */
         .ostrobar .around {{ background: rgba(0, 0, 0, 0.005); }}
         .ostrobar .popup {{ background: {bg}; border: 1px solid {border}; border-radius: {card}px; padding: {pad}px; }}
         .ostrobar .popup.urgent {{ border-color: {error}; }}
         /* These have no padding of their own, so the ring would touch their text. */
         .ostrobar button.press:focus-visible, .ostrobar .stop:focus-visible {{ outline-offset: {ring_gap}px; border-radius: {radius}px; }}",
        ring_gap = FOCUS_RING_SPACE - 2,
        border = hex("border"),
        bg = hex("bg"),
        accent = hex("accent"),
        error = hex("error"),
        radius = theme.sizes.radius,
        card = theme.sizes.card_radius,
        pad_wide = theme.scaled_px(16.0),
        pad = theme.scaled_px(10.0),
    )
}

/// Sliders that have a colour of their own.
fn colored_sliders_css(theme: &Theme) -> String {
    let slider_css = |name: &&str| {
        format!("\n.ostrobar scale.{name} highlight {{ background: {}; }}", theme.color_named(name).to_hex())
    };
    COLORS.iter().filter(|name| **name != "clear").map(slider_css).collect()
}
