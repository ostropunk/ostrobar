//! The magnifying glass that follows the cursor. It is a plugin for the compositor. If it is loaded, it can be
//! turned on and changed here, and otherwise it can be installed.

use crate::{
    Got,
    parts::{button, choice, faint, heading, toggle},
};
use ostrobar_pill::Words;
use ostrobar_protocol::node::{Kind, Node};
use serde::Deserialize;

/// The lens as the plugin has it. Its settings may come from the compositor's config, so they are taken from here
/// and not from the bar's config.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lens {
    on: bool,
    zoom: f64,
    size: f64,
    color: String,
    in_captures: bool,
}

/// The colour that the border has if nothing else is chosen.
const AMBER: &str = "#ffb000";

pub fn section(got: &Got, words: &Words) -> Vec<Node> {
    let t = |key: &str| words.t(key, &[]);
    let mut parts = vec![heading(t("lens"))];
    let Some(lens) = &got.lens else {
        parts.push(faint(t("lens_what")));
        parts.push(button(t("lens_install"), "", "setUp:lens"));
        return parts;
    };
    let slider = |label: &str, value: f64, [min, max, step]: [f64; 3], said: String, action: &str| {
        let slider = Kind::Slider {
            label: t(label),
            value,
            min,
            max,
            step,
            text: Some(said),
            color: None,
            live: false,
            action: action.into(),
        };
        Node::from(slider).id(action)
    };
    // The bar's config is only asked for the name of a theme colour, which the plugin doesn't know.
    let own = got.text("lens", "color");
    let color = if own.is_empty() || own.starts_with('#') { lens.color.clone() } else { own };
    let mut colors = vec![(AMBER.to_owned(), t("lens_amber")), ("accent".into(), t("lens_accent"))];
    if !colors.iter().any(|(its, _)| *its == color) {
        colors.push((color.clone(), color.clone()));
    }
    let zoom = words.number(lens.zoom, 2);
    parts.extend([
        toggle(t("lens_on"), lens.on, "lens:on"),
        slider("lens_zoom", lens.zoom, [1.25, 10.0, 0.25], format!("{zoom}×"), "set:lens.zoom"),
        slider("lens_size", lens.size, [100.0, 1000.0, 20.0], format!("{} px", lens.size), "set:lens.size"),
        choice(t("lens_border"), colors, &color, "set:lens.color"),
        toggle(t("lens_in_captures"), lens.in_captures, "set:lens.inCaptures"),
        faint(t("lens_keys")),
    ]);
    parts
}
