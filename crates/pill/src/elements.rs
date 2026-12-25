//! Functions for the elements that most views are made of.

use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Kind, Node},
    view::{Style, View},
};

/// Creates a view for a tab, or for a card that grows out of the box. `title` is what a screen reader calls
/// it. A tab ignores the width.
pub fn view(root: Node, title: String, width: CardWidth) -> View {
    View { root, title, width, style: Style::Card, focus: None }
}

/// Creates a tab that works as a button, with the action "press". It has a background when `is_open` is
/// true, which means that what it opens is open.
pub fn button_tab(mut content: Node, is_open: bool, name: String) -> View {
    if is_open {
        let color = Some(Color::theme("focused"));
        content = Kind::Frame { color, padding: 0.0, child: Box::new(content) }.into();
    }
    let press = Kind::Press { action: "press".into(), aside: None, child: Box::new(content) };
    view(Node::from(press).spoken(name.clone()), name, CardWidth::S)
}

/// Puts elements below each other, as wide as the card.
pub fn column(gap: f32, children: Vec<Node>) -> Node {
    column_aligned(gap, Align::Fill, children)
}

/// Puts elements below each other, each with its own width.
pub fn column_aligned(gap: f32, align: Align, children: Vec<Node>) -> Node {
    Kind::Column { gap, align, children }.into()
}

/// Puts elements side by side.
pub fn line(gap: f32, children: Vec<Node>) -> Node {
    line_aligned(gap, Align::Center, children)
}

pub fn line_aligned(gap: f32, align: Align, children: Vec<Node>) -> Node {
    Kind::Line { gap, align, wrap: false, children }.into()
}

/// Creates a switch that is on or off. Its id is the action.
pub fn toggle(label: impl Into<String>, is_on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let toggle = Kind::Toggle { label: label.into(), icon: String::new(), on: is_on, action: action.clone() };
    Node::from(toggle).id(action)
}

/// Creates one of a few choices.
pub fn chip(label: impl Into<String>, is_on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let chip = Kind::Chip {
        plain: false,
        label: label.into(),
        icon: String::new(),
        on: is_on,
        action: action.clone(),
    };
    Node::from(chip).id(action)
}

/// Creates a choice that is only an icon. `spoken` is what a screen reader says about it.
pub fn icon_chip(icon: &str, spoken: impl Into<String>, is_on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let chip = Kind::Chip {
        plain: false,
        label: String::new(),
        icon: icon.into(),
        on: is_on,
        action: action.clone(),
    };
    Node::from(chip).id(action).spoken(spoken.into())
}

/// Creates one of many choices, as text without a box.
pub fn plain_chip(label: impl Into<String>, is_on: bool, action: impl Into<String>) -> Node {
    let action = action.into();
    let chip = Kind::Chip {
        label: label.into(),
        icon: String::new(),
        on: is_on,
        plain: true,
        action: action.clone(),
    };
    Node::from(chip).id(action)
}

/// Makes an element into something to press. `spoken` is what a screen reader says about it.
pub fn pressable(child: Node, action: impl Into<String>, spoken: impl Into<String>) -> Node {
    let action = action.into();
    let press = Kind::Press { action: action.clone(), aside: None, child: Box::new(child) };
    Node::from(press).id(action).spoken(spoken.into())
}

/// Puts elements side by side, on as many lines as they need.
pub fn wrapped_line(gap: f32, children: Vec<Node>) -> Node {
    Kind::Line { gap, align: Align::Start, wrap: true, children }.into()
}

/// Creates a line in a list, which can be pressed.
pub fn row(label: &str, value: String, icon: &str, action: &str) -> Node {
    let (label, icon, row_action) = (label.into(), icon.into(), Some(action.into()));
    Node::from(Kind::Row { label, value, icon, app: String::new(), color: None, action: row_action })
        .id(action)
}

/// Shows "Send to" and a button for each pill that can receive the thing. The button's action is `action` and
/// the receiver's id, such as "send:phone.send".
pub fn send_to_line(label: String, action: &str, receivers: &[Receiver]) -> Node {
    let mut children = vec![small_wrapped_text(label.as_str(), "textSoft")];
    children.extend(receivers.iter().map(|receiver| {
        let action = format!("{action}:{}", receiver.id);
        let (receiver_label, icon) = (receiver.label.clone(), receiver.icon.clone());
        // A card can have several of these, with the same receivers.
        let spoken = format!("{label}: {receiver_label}");
        let chip =
            Kind::Chip { plain: false, label: receiver_label, icon, on: false, action: action.clone() };
        Node::from(chip).id(action).spoken(spoken)
    }));
    Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into()
}

/// Makes an element scroll if it is higher than `rows` rows of text.
pub fn scrollable(rows: u16, child: Node) -> Node {
    Kind::Scroll { rows, end: false, child: Box::new(child) }.into()
}

/// Creates a text. `color` is the name of one of the theme's colours.
pub fn text(text: impl Into<String>, size: TextSize, color: &str) -> Node {
    Kind::Text { text: text.into(), size, color: Some(Color::theme(color)), bold: false, wrap: false }.into()
}

pub fn bold_text(text: impl Into<String>, size: TextSize, color: &str) -> Node {
    Kind::Text { text: text.into(), size, color: Some(Color::theme(color)), bold: true, wrap: false }.into()
}

/// Creates small text that can take several lines.
pub fn small_wrapped_text(text: impl Into<String>, color: &str) -> Node {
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
        key_prompt: String::new(),
    }
    .into()
}

/// Creates the button for what the user most likely wants to do. It stands out from the others, so a card
/// should only have one.
pub fn main_button(label: impl Into<String>, icon: &str, action: &str) -> Node {
    Kind::Button {
        label: label.into(),
        icon: icon.into(),
        action: action.into(),
        accent: true,
        key_prompt: String::new(),
    }
    .into()
}

/// A field for one line of text. Fill in what is needed, and leave the rest to `..TextField::default()`. The
/// fields are explained at [`Kind::TextField`].
///
/// The bar keeps what the user types. To empty the field or fill it with another text, give it a new id as
/// well, such as one with a number that goes up.
#[derive(Debug, Default)]
pub struct TextField {
    pub label: String,
    pub placeholder: String,
    pub text: String,
    pub action: String,
    pub edited: Option<String>,
    pub icon: String,
    pub picks: Option<String>,
    pub focus_in_peek: bool,
}

/// A field without a label is called what its placeholder says by a screen reader.
impl From<TextField> for Node {
    fn from(field: TextField) -> Self {
        let TextField { label, placeholder, text, action, edited, icon, picks, focus_in_peek } = field;
        let spoken = label.is_empty().then(|| placeholder.clone());
        let node = Self::from(Kind::TextField {
            label,
            placeholder,
            text,
            action,
            edited,
            icon,
            picks,
            focus_in_peek,
        });
        match spoken {
            Some(spoken) => node.spoken(spoken),
            None => node,
        }
    }
}

/// Makes the first letter a capital.
pub fn capitalize(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
