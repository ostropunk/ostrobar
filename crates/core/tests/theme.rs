//! Tests the theme: colours by name, text that is easy to read, and sizes that the user has changed.

use ostrobar_core::{
    Object,
    config::{Config, ConfigTexts},
    theme::{READABLE_CONTRAST, Rgb, Theme, is_theme_name, merge_objects},
};
use ostrobar_protocol::look::{CardWidth, Color, TextSize};
use serde_json::{Value, json};
use std::path::Path;

fn object(value: Value) -> Object {
    value.as_object().cloned().unwrap_or_default()
}

fn theme_with(user_config: &Value) -> Theme {
    let defaults = r#"{ "look": {}, "fonts": {}, "reduceMotion": false, "contrast": "theme" }"#;
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(ConfigTexts { defaults, user: &user_config.to_string(), last_good: "" });
    let file = object(json!({
        "palette": { "night": "#202020", "fog": "#606060" },
        "colors": { "bg": "night", "bgRaised": "night", "bgHigh": "#303030", "text": "fog", "accent": "aqua", "aqua": "#83C092",
                    "red": "red", "blue": "green", "green": "blue" },
        "icons": { "bell": "B", "battery": ["0", "1", "2"] },
        "font": { "family": "Some Font", "size": 14, "sizes": { "body": 12 } },
        "sizes": { "radius": 5, "pillHeight": 24, "unit": 4, "column": 200 }
    }));
    Theme::new("test/dark", &file, &config)
}

#[test]
fn a_colour_is_found_by_its_role() {
    let theme = theme_with(&json!({}));
    assert_eq!(theme.color_named("accent"), Rgb(0x83, 0xC0, 0x92), "a role that names another");
    assert_eq!(theme.color_named("text").to_hex(), "#606060", "one of the palette's");
    for missing in ["purple", "red", "blue", "nope"] {
        assert_eq!(theme.color_named(missing), Rgb::MISSING, "{missing}: not there, or only leads to itself");
    }
    assert_eq!(theme.color(&Color::theme("clear")), None);
    assert_eq!(theme.color(&Color::Data { data: "#1c6bba".into() }), Some(Rgb(0x1c, 0x6b, 0xba)));
}

#[test]
fn readable_moves_only_what_does_not_read() {
    let (plain_theme, readable_theme) =
        (theme_with(&json!({})), theme_with(&json!({ "contrast": "readable" })));
    assert!(plain_theme.color_named("text").contrast(plain_theme.color_named("bgHigh")) < READABLE_CONTRAST);
    for surface in ["bg", "bgRaised", "bgHigh"] {
        assert!(
            readable_theme.color_named("text").contrast(readable_theme.color_named(surface))
                >= READABLE_CONTRAST
        );
    }
    assert_eq!(readable_theme.color_named("aqua"), plain_theme.color_named("aqua"));
    assert_eq!(readable_theme.color_named("bg"), plain_theme.color_named("bg"));
}

#[test]
fn sizes_follow_the_look_and_the_scale() {
    let theme = theme_with(&json!({}));
    assert_eq!(
        (theme.sizes.radius, theme.sizes.card_radius, theme.spacing(1.5), theme.card_width(CardWidth::M)),
        (5, 5, 6, 600)
    );
    assert_eq!(
        (theme.text_size(TextSize::Body), theme.tab_text_size(), theme.tab_icon_size(), theme.animation_ms),
        (12, 14, 15, 280)
    );
    let scaled_theme = theme_with(&json!({ "look": { "scale": 150, "cardRadius": 10, "opacity": 80 } }));
    assert_eq!(
        (
            scaled_theme.sizes.radius,
            scaled_theme.sizes.card_radius,
            scaled_theme.spacing(0.5),
            scaled_theme.card_width(CardWidth::S)
        ),
        (8, 15, 3, 600)
    );
    assert_eq!((scaled_theme.text_size(TextSize::Body), scaled_theme.opacity), (18, 0.8));
}

#[test]
fn a_size_out_of_range_cannot_turn_the_bar_inside_out() {
    let theme = theme_with(
        &json!({ "look": { "radius": 99, "scale": 900, "opacity": 0, "boxGap": "wide", "odd": 1 } }),
    );
    assert_eq!((theme.scaled_px(1.0), theme.opacity), (2, 0.3));
    assert_eq!(
        (theme.sizes.radius, theme.sizes.box_gap),
        (24, 8),
        "at most half the pill's height; not a number: the theme's"
    );
    let radius_with = |look: serde_json::Value| theme_with(&json!({ "look": look })).sizes.radius;
    assert_eq!(radius_with(json!({ "radius": 12, "pillHeight": 16 })), 8, "half of the user's own height");
    assert_eq!(radius_with(json!({ "radius": 12, "pillHeight": 40 })), 12);
}

#[test]
fn motion_and_font_are_the_users() {
    let theme = theme_with(&json!({ "reduceMotion": true, "fonts": { "bar": " Inter " } }));
    assert_eq!((theme.animation_ms, theme.font.as_str()), (0, "Inter"));
    assert_eq!(theme_with(&json!({ "fonts": { "bar": "" } })).font, "Some Font");
}

#[test]
fn icons_by_name_and_by_share() {
    let theme = theme_with(&json!({}));
    assert_eq!((theme.icon("bell"), theme.icon("nope"), theme.icon("battery")), (Some("B"), None, None));
    assert_eq!(
        (theme.icon("battery.100"), theme.icon("battery.x")),
        (theme.icon_for_fraction("battery", 1.0), None)
    );
    let battery_icon = |fraction| theme.icon_for_fraction("battery", fraction);
    assert_eq!(
        [battery_icon(-1.0), battery_icon(0.5), battery_icon(1.0), battery_icon(7.0)],
        [Some("0"), Some("1"), Some("2"), Some("2")]
    );
}

#[test]
fn a_theme_goes_over_what_it_inherits() {
    let base = object(json!({ "font": { "size": 14, "sizes": { "body": 12, "tiny": 10 } }, "light": true }));
    let top = object(json!({ "font": { "sizes": { "body": 13 } }, "light": false }));
    assert_eq!(
        json!(merge_objects(base, top)),
        json!({ "font": { "size": 14, "sizes": { "body": 13, "tiny": 10 } }, "light": false })
    );
    assert!(is_theme_name("nord/dark") && is_theme_name("base") && is_theme_name("min-egen/mörk"));
    assert!(!is_theme_name("../x") && !is_theme_name("a/b/c") && !is_theme_name("/a") && !is_theme_name(""));
}
