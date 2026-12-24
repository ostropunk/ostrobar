//! The building blocks of the pages.

use ostrobar_pill::Words;
use ostrobar_pill::parts::{bold, text};
pub use ostrobar_pill::parts::{button, capital, column, line, line_aligned, small};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Color, TextSize},
    node::{Choice, Kind, Node},
};

pub fn heading(text: String) -> Node {
    Kind::Heading { text }.into()
}

/// Builds the name of something that has settings of its own.
pub fn bold_accent(name: String) -> Node {
    bold(name, TextSize::Body, "accent")
}

/// Builds the name in front of a row of chips.
pub fn named(name: String) -> Node {
    text(name, TextSize::Body, "textSoft")
}

/// Builds a name that continues on more lines if it is long.
pub fn named_in_full(name: String) -> Node {
    let color = Some(Color::theme("textSoft"));
    Kind::Text { text: name, size: TextSize::Body, color, bold: false, wrap: true }.into()
}

/// Builds the help text below a setting.
pub fn faint(said: String) -> Node {
    small(said, "textFaint")
}

/// Builds a name and its state. The state is shown with a sign and a word, so that it doesn't depend on
/// colour alone.
pub fn stated(name: Node, spoken: &str, sign: &str, said: &str, is_so: bool) -> Node {
    let color = if is_so { "accent" } else { "textFaint" };
    line(1.0, vec![name.grow(), text(format!("{sign} {said}"), TextSize::Small, color)])
        .spoken(format!("{spoken}, {said}"))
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
    Node::from(Kind::TextField {
        label,
        placeholder,
        text,
        action: action.into(),
        edited: None,
        icon: String::new(),
        picks: None,
        ready: false,
    })
    .id(action)
}

/// Builds the button that copies a line, which has just been done if `copied`. `of` is what the line is for.
pub fn copy_button(words: &Words, of: Option<&str>, copied: bool, action: &str) -> Node {
    let (icon, says) = if copied { ("check", "copied") } else { ("clipboard", "copy") };
    let says = words.t(says, &[]);
    let says = of.map_or_else(|| says.clone(), |of| format!("{of}: {says}"));
    button("", icon, action).spoken(says).id(action)
}

pub fn chip(label: String, icon: &str, on: bool, action: String) -> Node {
    Kind::Chip { plain: false, label, icon: icon.into(), on, action }.into()
}

pub fn toggle(label: String, on: bool, action: &str) -> Node {
    Node::from(Kind::Toggle { label, icon: String::new(), on, action: action.into() }).id(action)
}

/// Builds a drop-down list. Each option is its value and its name.
pub fn choice(label: String, options: Vec<(String, String)>, value: &str, action: &str) -> Node {
    let options = options.into_iter().map(|(value, label)| Choice { value, label }).collect();
    Node::from(Kind::DropDown { label, options, value: value.into(), action: action.into() }).id(action)
}

/// Builds a slider for one of the sizes, with its value as text on the right. If the user has set the size,
/// there is a button that goes back to the theme's value.
pub fn slider(words: &Words, label: String, at: &crate::Size, unit: &str, step: f64) -> Node {
    let action = format!("size:{}", at.key);
    let slider = Kind::Slider {
        label: label.clone(),
        value: at.value,
        min: at.least,
        max: at.most,
        step,
        text: Some(format!("{} {unit}", at.value)),
        color: None,
        live: false,
        action: action.clone(),
    };
    let mut parts = vec![Node::from(slider).id(action).grow()];
    if at.own {
        let said = format!("{label}: {}", words.t("reset", &[]));
        parts.push(button(String::new(), "restart", &format!("reset:{}", at.key)).spoken(said));
    }
    line(1.0, parts).id(format!("row:{}", at.key))
}

/// Draws a small sample of a theme: its background with its main hues on it.
pub fn swatch(colors: &std::collections::BTreeMap<String, String>) -> Node {
    let color = |name: &str| colors.get(name).map(|hex| Color::Data { data: hex.clone() });
    let fill = |name: &str| Paint { fill: color(name).map(Fill::Color), ..Paint::default() };
    let border = Paint { stroke: color("border"), stroke_width: Some(1.0), ..fill("bg") };
    let mut shapes =
        vec![Shape::Rect { x: 0.5, y: 0.5, width: 57.0, height: 17.0, radius: 8.5, paint: border }];
    for (i, hue) in ["red", "yellow", "green", "aqua", "blue", "purple"].iter().enumerate() {
        shapes.push(Shape::Circle { x: 9.0 + 8.0 * i as f32, y: 9.0, radius: 3.0, paint: fill(hue) });
    }
    Node::from(Kind::Drawing { width: 58.0, height: 18.0, shapes, areas: Vec::new() }).spoken("")
}
