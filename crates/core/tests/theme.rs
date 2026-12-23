//! Tests the theme: colours by name, text that is easy to read, and sizes that the user has changed.

use ostrobar_core::{
    Object,
    config::{Config, Texts},
    theme::{READABLE, Rgb, Theme, is_name, merged},
};
use ostrobar_protocol::look::{CardWidth, Color, TextSize};
use serde_json::{Value, json};
use std::path::Path;

fn object(v: Value) -> Object {
    v.as_object().cloned().unwrap_or_default()
}

fn theme(yours: &Value) -> Theme {
    let defaults = r#"{ "look": {}, "fonts": {}, "reduceMotion": false, "contrast": "theme" }"#;
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(Texts { defaults, yours: &yours.to_string(), last_good: "" });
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
    let t = theme(&json!({}));
    assert_eq!(t.role("accent"), Rgb(0x83, 0xC0, 0x92), "a role that names another");
    assert_eq!(t.role("text").hex(), "#606060", "one of the palette's");
    for missing in ["purple", "red", "blue", "nope"] {
        assert_eq!(t.role(missing), Rgb::MISSING, "{missing}: not there, or only leads to itself");
    }
    assert_eq!(t.color(&Color::theme("clear")), None);
    assert_eq!(t.color(&Color::Data { data: "#1c6bba".into() }), Some(Rgb(0x1c, 0x6b, 0xba)));
}

#[test]
fn readable_moves_only_what_does_not_read() {
    let (plain, readable) = (theme(&json!({})), theme(&json!({ "contrast": "readable" })));
    assert!(plain.role("text").contrast(plain.role("bgHigh")) < READABLE);
    for surface in ["bg", "bgRaised", "bgHigh"] {
        assert!(readable.role("text").contrast(readable.role(surface)) >= READABLE);
    }
    assert_eq!(readable.role("aqua"), plain.role("aqua"));
    assert_eq!(readable.role("bg"), plain.role("bg"));
}

#[test]
fn sizes_follow_the_look_and_the_scale() {
    let t = theme(&json!({}));
    assert_eq!((t.sizes.radius, t.sizes.card_radius, t.space(1.5), t.card(CardWidth::M)), (5, 5, 6, 600));
    assert_eq!((t.text(TextSize::Body), t.tab_text(), t.tab_icon(), t.animation), (12, 14, 15, 280));
    let t = theme(&json!({ "look": { "scale": 150, "cardRadius": 10, "opacity": 80 } }));
    assert_eq!((t.sizes.radius, t.sizes.card_radius, t.space(0.5), t.card(CardWidth::S)), (8, 15, 3, 600));
    assert_eq!((t.text(TextSize::Body), t.opacity), (18, 0.8));
}

#[test]
fn a_size_out_of_range_cannot_turn_the_bar_inside_out() {
    let t =
        theme(&json!({ "look": { "radius": 99, "scale": 900, "opacity": 0, "boxGap": "wide", "odd": 1 } }));
    assert_eq!((t.px(1.0), t.opacity), (2, 0.3));
    assert_eq!(
        (t.sizes.radius, t.sizes.box_gap),
        (24, 8),
        "at most half the pill's height; not a number: the theme's"
    );
}

#[test]
fn motion_and_font_are_the_users() {
    let t = theme(&json!({ "reduceMotion": true, "fonts": { "bar": " Inter " } }));
    assert_eq!((t.animation, t.font.as_str()), (0, "Inter"));
    assert_eq!(theme(&json!({ "fonts": { "bar": "" } })).font, "Some Font");
}

#[test]
fn icons_by_name_and_by_share() {
    let t = theme(&json!({}));
    assert_eq!((t.icon("bell"), t.icon("nope"), t.icon("battery")), (Some("B"), None, None));
    assert_eq!((t.icon("battery.100"), t.icon("battery.x")), (t.icon_at("battery", 1.0), None));
    let at = |share| t.icon_at("battery", share);
    assert_eq!([at(-1.0), at(0.5), at(1.0), at(7.0)], [Some("0"), Some("1"), Some("2"), Some("2")]);
}

#[test]
fn a_theme_goes_over_what_it_inherits() {
    let base = object(json!({ "font": { "size": 14, "sizes": { "body": 12, "tiny": 10 } }, "light": true }));
    let over = object(json!({ "font": { "sizes": { "body": 13 } }, "light": false }));
    assert_eq!(
        json!(merged(base, over)),
        json!({ "font": { "size": 14, "sizes": { "body": 13, "tiny": 10 } }, "light": false })
    );
    assert!(is_name("nord/dark") && is_name("base") && is_name("min-egen/mörk"));
    assert!(!is_name("../x") && !is_name("a/b/c") && !is_name("/a") && !is_name(""));
}
