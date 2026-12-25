//! The magnifying glass that follows the cursor. It is a plugin for the compositor. If it is loaded, it can be
//! turned on and changed here, and otherwise it can be installed.

use crate::{
    BarState,
    elements::{button, drop_down, heading, help_text, toggle},
};
use ostrobar_pill::Texts;
use ostrobar_protocol::node::{Kind, Node};
use serde::Deserialize;

/// The lens as the plugin has it. Its settings may come from the compositor's config, so they are taken from here
/// and not from the bar's config.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LensState {
    on: bool,
    zoom: f64,
    size: f64,
    color: String,
    in_captures: bool,
}

/// The colour that the border has if nothing else is chosen.
const DEFAULT_BORDER_COLOR: &str = "#ffb000";

pub fn lens_section(bar_state: &BarState, texts: &Texts) -> Vec<Node> {
    let t = |key: &str| texts.t(key, &[]);
    let mut parts = vec![heading(t("lens"))];
    let Some(lens) = &bar_state.lens else {
        parts.push(help_text(t("lens_what")));
        parts.push(button(t("lens_install"), "", "setUp:lens"));
        return parts;
    };
    let lens_slider =
        |label: &str, value: f64, [min, max, step]: [f64; 3], value_text: String, action: &str| {
            let slider = Kind::Slider {
                label: t(label),
                value,
                min,
                max,
                step,
                text: Some(value_text),
                color: None,
                live: false,
                action: action.into(),
            };
            Node::from(slider).id(action)
        };
    // The bar's config is only asked for the name of a theme colour, which the plugin doesn't know.
    let own_color = bar_state.member_text("lens", "color");
    let color =
        if own_color.is_empty() || own_color.starts_with('#') { lens.color.clone() } else { own_color };
    let mut colors =
        vec![(DEFAULT_BORDER_COLOR.to_owned(), t("lens_amber")), ("accent".into(), t("lens_accent"))];
    if !colors.iter().any(|(value, _)| *value == color) {
        colors.push((color.clone(), color.clone()));
    }
    let zoom_text = texts.format_number(lens.zoom, 2);
    parts.extend([
        toggle(t("lens_on"), lens.on, "lens:on"),
        lens_slider("lens_zoom", lens.zoom, [1.25, 10.0, 0.25], format!("{zoom_text}×"), "set:lens.zoom"),
        lens_slider(
            "lens_size",
            lens.size,
            [100.0, 1000.0, 20.0],
            format!("{} px", lens.size),
            "set:lens.size",
        ),
        drop_down(t("lens_border"), colors, &color, "set:lens.color"),
        toggle(t("lens_in_captures"), lens.in_captures, "set:lens.inCaptures"),
        help_text(t("lens_keys")),
    ]);
    parts
}
