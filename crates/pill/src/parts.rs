//! The parts most views are made of.

use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Kind, Node},
    view::{Style, View},
};

/// Beside a pressed tab's content, within its background.
const ROOM: f32 = 4.0;

/// A tab, or a card that's grown out of the box; a tab has no width. `name`: what a screen reader calls it.
pub fn view(root: Node, name: String, width: CardWidth) -> View {
    View { root, name, width, style: Style::Card, focus: None }
}

/// A tab that's a button, with a background while what it's for is shown. Its action is "press".
pub fn press_tab(content: Node, shown: bool, name: String) -> View {
    // (a little room at both ends: with a background or not, it's as wide)
    let end = || {
        let room = Kind::Drawing { width: ROOM, height: ROOM, shapes: Vec::new(), areas: Vec::new() };
        Node::from(room).spoken("")
    };
    let mut content = line(0.0, vec![end(), content, end()]);
    if shown {
        let color = Some(Color::theme("focused"));
        content = Kind::Frame { color, padding: 0.0, child: Box::new(content) }.into();
    }
    let press = Kind::Press { action: "press".into(), aside: None, child: Box::new(content) };
    view(Node::from(press).spoken(name.clone()), name, CardWidth::S)
}

/// One under the other, as wide as the card.
pub fn column(gap: f32, children: Vec<Node>) -> Node {
    aligned(gap, Align::Fill, children)
}

/// One under the other, each as wide as it is.
pub fn aligned(gap: f32, align: Align, children: Vec<Node>) -> Node {
    Kind::Column { gap, align, children }.into()
}

/// Side by side.
pub fn line(gap: f32, children: Vec<Node>) -> Node {
    line_aligned(gap, Align::Center, children)
}

pub fn line_aligned(gap: f32, align: Align, children: Vec<Node>) -> Node {
    Kind::Line { gap, align, wrap: false, children }.into()
}

/// One of a few to choose from.
pub fn chip(label: impl Into<String>, on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let chip =
        Kind::Chip { plain: false, label: label.into(), icon: String::new(), on, action: action.clone() };
    Node::from(chip).id(action)
}

/// One that's only an icon; `says`: what it does, for a screen reader.
pub fn icon_chip(icon: &str, says: impl Into<String>, on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let chip =
        Kind::Chip { plain: false, label: String::new(), icon: icon.into(), on, action: action.clone() };
    Node::from(chip).id(action).spoken(says.into())
}

/// One of many to choose from, as text without a box.
pub fn word(label: impl Into<String>, on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let chip =
        Kind::Chip { label: label.into(), icon: String::new(), on, plain: true, action: action.clone() };
    Node::from(chip).id(action)
}

/// Anything, made clickable. `says`: for a screen reader.
pub fn press(child: Node, action: impl Into<String>, says: impl Into<String>) -> Node {
    let action = action.into();
    let press = Kind::Press { action: action.clone(), aside: None, child: Box::new(child) };
    Node::from(press).id(action).spoken(says.into())
}

/// Over as many lines as it takes.
pub fn wrapped(gap: f32, children: Vec<Node>) -> Node {
    Kind::Line { gap, align: Align::Start, wrap: true, children }.into()
}

/// A line of a list that's clicked.
pub fn row(label: &str, value: String, icon: &str, action: &str) -> Node {
    let (label, icon, does) = (label.into(), icon.into(), Some(action.into()));
    Node::from(Kind::Row { label, value, icon, app: String::new(), color: None, action: does }).id(action)
}

/// "Send to", and a chip for each pill that takes it: `action` and its id, "send:phone.send".
pub fn send_to(label: String, action: &str, takers: &[Receiver]) -> Node {
    let mut children = vec![small(label, "textSoft")];
    children.extend(takers.iter().map(|one| {
        let action = format!("{action}:{}", one.id);
        let (label, icon) = (one.label.clone(), one.icon.clone());
        Node::from(Kind::Chip { plain: false, label, icon, on: false, action: action.clone() }).id(action)
    }));
    Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into()
}

/// It scrolls when it's higher than so many rows of text.
pub fn scroll(rows: u16, child: Node) -> Node {
    Kind::Scroll { rows, end: false, child: Box::new(child) }.into()
}

/// `color`: one of the theme's, by name.
pub fn text(text: impl Into<String>, size: TextSize, color: &str) -> Node {
    Kind::Text { text: text.into(), size, color: Some(Color::theme(color)), bold: false, wrap: false }.into()
}

pub fn bold(text: impl Into<String>, size: TextSize, color: &str) -> Node {
    Kind::Text { text: text.into(), size, color: Some(Color::theme(color)), bold: true, wrap: false }.into()
}

/// Small text over several lines.
pub fn small(text: impl Into<String>, color: &str) -> Node {
    let color = Some(Color::theme(color));
    Kind::Text { text: text.into(), size: TextSize::Small, color, bold: false, wrap: true }.into()
}

pub fn glyph(icon: &str, size: TextSize, color: &str) -> Node {
    Kind::Glyph { icon: icon.into(), size, color: Some(Color::theme(color)), breathes: false }.into()
}

pub fn button(label: impl Into<String>, icon: &str, action: &str) -> Node {
    Kind::Button {
        label: label.into(),
        icon: icon.into(),
        action: action.into(),
        accent: false,
        listens: String::new(),
    }
    .into()
}

/// Its first letter a capital.
pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
