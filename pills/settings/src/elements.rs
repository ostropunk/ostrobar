//! The building blocks of the pages.

use ostrobar_pill::Texts;
use ostrobar_pill::elements::{TextField, bold_text, text};
pub use ostrobar_pill::elements::{button, capitalize, column, line, line_aligned, small_wrapped_text};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Color, TextSize},
    node::{DropDownOption, Kind, Node},
};

pub fn heading(text: String) -> Node {
    Kind::Heading { text }.into()
}

/// Builds the name of something that has settings of its own.
pub fn bold_accent(name: String) -> Node {
    bold_text(name, TextSize::Body, "accent")
}

/// Builds the name in front of a row of chips.
pub fn label_text(name: String) -> Node {
    text(name, TextSize::Body, "textSoft")
}

/// Builds a name that continues on more lines if it is long.
pub fn wrapped_label(name: String) -> Node {
    let color = Some(Color::theme("textSoft"));
    Kind::Text { text: name, size: TextSize::Body, color, bold: false, wrap: true }.into()
}

/// Builds the help text below a setting.
pub fn help_text(text: String) -> Node {
    small_wrapped_text(text, "textFaint")
}

/// Builds a name and its state. The state is shown with a sign and a word, so that it doesn't depend on
/// colour alone.
pub fn state_line(name: Node, spoken: &str, sign: &str, state: &str, is_on: bool) -> Node {
    let color = if is_on { "accent" } else { "textFaint" };
    line(1.0, vec![name.grow(), text(format!("{sign} {state}"), TextSize::Small, color)])
        .spoken(format!("{spoken}, {state}"))
}

/// Builds a row with a value and an icon at the end. It can be clicked if `action` isn't empty.
pub fn row(label: &str, value: String, icon: &str, action: String) -> Node {
    let id = format!("row {label} {action}");
    let action = Some(action).filter(|a| !a.is_empty());
    Node::from(Kind::Row {
        label: label.into(),
        value,
        icon: icon.into(),
        app: String::new(),
        color: None,
        action,
    })
    .id(id)
}

pub fn field(label: String, placeholder: String, text: String, action: &str) -> Node {
    Node::from(TextField { label, placeholder, text, action: action.into(), ..TextField::default() })
        .id(action)
}

/// Builds the button that copies a line, which has just been done if `is_copied`. `copied_item` is what the line is for.
pub fn copy_button(texts: &Texts, copied_item: Option<&str>, is_copied: bool, action: &str) -> Node {
    let (icon, text_key) = if is_copied { ("check", "copied") } else { ("clipboard", "copy") };
    let label = texts.t(text_key, &[]);
    let spoken = copied_item.map_or_else(|| label.clone(), |copied_item| format!("{copied_item}: {label}"));
    button("", icon, action).spoken(spoken).id(action)
}

pub fn chip(label: String, icon: &str, is_on: bool, action: String) -> Node {
    Kind::Chip { plain: false, label, icon: icon.into(), on: is_on, action }.into()
}

pub fn toggle(label: String, is_on: bool, action: &str) -> Node {
    Node::from(Kind::Toggle { label, icon: String::new(), on: is_on, action: action.into() }).id(action)
}

/// Builds a drop-down list. Each option is its value and its name.
pub fn drop_down(label: String, options: Vec<(String, String)>, value: &str, action: &str) -> Node {
    let options = options.into_iter().map(|(value, label)| DropDownOption { value, label }).collect();
    Node::from(Kind::DropDown { label, options, value: value.into(), action: action.into() }).id(action)
}

/// Builds a slider for one of the sizes, with its value as text on the right. If the user has set the size,
/// there is a button that goes back to the theme's value.
pub fn slider(texts: &Texts, label: String, size: &crate::SizeSetting, unit: &str, step: f64) -> Node {
    let action = format!("size:{}", size.key);
    let slider = Kind::Slider {
        label: label.clone(),
        value: size.value,
        min: size.least,
        max: size.most,
        step,
        text: Some(format!("{} {unit}", size.value)),
        color: None,
        live: false,
        action: action.clone(),
    };
    let mut parts = vec![Node::from(slider).id(action).grow()];
    if size.is_set_by_user {
        let spoken = format!("{label}: {}", texts.t("reset", &[]));
        parts.push(button(String::new(), "restart", &format!("reset:{}", size.key)).spoken(spoken));
    }
    line(1.0, parts).id(format!("row:{}", size.key))
}

/// Draws a small sample of a theme: its background with its main hues on it.
pub fn theme_sample(colors: &std::collections::BTreeMap<String, String>) -> Node {
    let theme_color = |name: &str| colors.get(name).map(|hex| Color::Data { data: hex.clone() });
    let theme_fill = |name: &str| Paint { fill: theme_color(name).map(Fill::Color), ..Paint::default() };
    let border = Paint { stroke: theme_color("border"), stroke_width: Some(1.0), ..theme_fill("bg") };
    let mut shapes =
        vec![Shape::Rect { x: 0.5, y: 0.5, width: 57.0, height: 17.0, radius: 8.5, paint: border }];
    for (index, hue) in ["red", "yellow", "green", "aqua", "blue", "purple"].iter().enumerate() {
        shapes.push(Shape::Circle {
            x: 9.0 + 8.0 * index as f32,
            y: 9.0,
            radius: 3.0,
            paint: theme_fill(hue),
        });
    }
    Node::from(Kind::Drawing { width: 58.0, height: 18.0, shapes, areas: Vec::new() }).spoken("")
}
