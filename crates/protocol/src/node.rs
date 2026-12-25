//! The elements that a view is made of, and the containers that arrange them.

use crate::{
    drawing::{Area, Shape},
    look::{Align, Color, TextSize},
};
use serde::{Deserialize, Serialize};

/// One element of a view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// The element's name in the view. `update` uses it to replace the element. The bar also uses it to
    /// remember where the keyboard is, what has been typed and how far the user has scrolled. Text fields and
    /// things that scroll must have one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// What a screen reader says instead of the text, such as "2,4 millimetres" for "2.4 mm". On a container
    /// where nothing can be used, the whole container is read as one thing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken: Option<String>,
    /// What a screen reader says after the name and what kind of element it is, for what the user doesn't
    /// always want to hear. Users can turn it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_details: Option<String>,
    /// In a card, a screen reader says the element when it appears or changes while the card is open, such as
    /// a result or an error. Don't use it on something that has the keyboard focus, because that is said
    /// anyway, or on something that changes all the time.
    #[serde(default, skip_serializing_if = "is_false")]
    pub announce: bool,
    /// The element takes the space that is left in its container.
    #[serde(default, skip_serializing_if = "is_false")]
    pub grow: bool,
    /// On a tab, the element is left out when the bar is short of space. Use it for what matters least: where
    /// a departure goes, but not how many minutes are left.
    #[serde(default, skip_serializing_if = "is_false")]
    pub extra: bool,
    /// On a tab, the element is only shown on this kind of bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<BarKind>,
    /// In a card, the action that the mouse wheel sends over the element. Its value is the number of steps,
    /// where up is positive. There must be another way to do the same thing with the keyboard. On a slider, ←
    /// and → send it too, so they can go past the slider's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<String>,
    /// In a card, the action that Esc sends instead of closing the card, for going back a step, such as from
    /// an event to its day. If several elements around the keyboard have one, the nearest is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_escape: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
}

/// The kinds of bar that a tab can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarKind {
    /// A bar at the top or bottom of the screen.
    Across,
    /// A bar at the side of the screen.
    Side,
    /// The part that is folded out from a side bar.
    Folded,
}

impl From<Kind> for Node {
    fn from(kind: Kind) -> Self {
        Self {
            id: None,
            spoken: None,
            spoken_details: None,
            announce: false,
            grow: false,
            extra: false,
            only: None,
            wheel: None,
            on_escape: None,
            kind,
        }
    }
}

impl Node {
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn spoken(mut self, text: impl Into<String>) -> Self {
        self.spoken = Some(text.into());
        self
    }
    pub fn spoken_details(mut self, text: impl Into<String>) -> Self {
        self.spoken_details = Some(text.into()).filter(|text| !text.is_empty());
        self
    }
    pub fn announce(mut self) -> Self {
        self.announce = true;
        self
    }
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    pub fn extra(mut self) -> Self {
        self.extra = true;
        self
    }

    pub fn only(mut self, bar_kind: BarKind) -> Self {
        self.only = Some(bar_kind);
        self
    }

    pub fn wheel(mut self, action: impl Into<String>) -> Self {
        self.wheel = Some(action.into());
        self
    }
    pub fn on_escape(mut self, action: impl Into<String>) -> Self {
        self.on_escape = Some(action.into());
        self
    }

    /// Whether the user can do something with the element, and not only read it.
    pub fn is_interactive(&self) -> bool {
        match &self.kind {
            Kind::Button { .. }
            | Kind::Chip { .. }
            | Kind::Toggle { .. }
            | Kind::Slider { .. }
            | Kind::TextField { .. }
            | Kind::TextArea { .. }
            | Kind::SecretField { .. }
            | Kind::TimeField { .. }
            | Kind::DropDown { .. }
            | Kind::Playhead { .. }
            | Kind::Choices { takes_focus: true, .. }
            | Kind::Surface { view_only: false, .. }
            | Kind::Pad { .. }
            | Kind::Press { .. } => true,
            Kind::Row { action, .. } => action.is_some(),
            Kind::Drawing { areas, .. } => !areas.is_empty(),
            _ => false,
        }
    }

    /// Whether there is a text field in it that wants the keyboard at once, with `focus_in_peek` in
    /// [`Kind::TextField`].
    pub fn has_field_focused_in_peek(&self) -> bool {
        matches!(self.kind, Kind::TextField { focus_in_peek: true, .. })
            || self.children().iter().any(Self::has_field_focused_in_peek)
    }

    /// Whether a screen reader reads the container as one thing. That is so when it has a `spoken` text and
    /// nothing in it can be used.
    pub fn is_read_as_one(&self) -> bool {
        fn has_interactive_part(node: &Node) -> bool {
            // The keyboard can also stop at a list that scrolls.
            node.is_interactive()
                || matches!(node.kind, Kind::Scroll { .. })
                || node.children().iter().any(has_interactive_part)
        }
        !self.children().is_empty()
            && self.spoken.as_ref().is_some_and(|s| !s.is_empty())
            && !has_interactive_part(self)
    }

    /// Whether any part of it can be left out when space is short.
    pub fn has_extra_part(&self) -> bool {
        self.extra || self.children().iter().any(Self::has_extra_part)
    }

    /// Finds the element with this id, in this element or anywhere inside it.
    pub fn find(&self, id: &str) -> Option<&Self> {
        if self.id.as_deref() == Some(id) {
            return Some(self);
        }
        self.children().iter().find_map(|child| child.find(id))
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Self> {
        if self.id.as_deref() == Some(id) {
            return Some(self);
        }
        self.children_mut().iter_mut().find_map(|child| child.find_mut(id))
    }

    pub fn children(&self) -> &[Node] {
        match &self.kind {
            Kind::Column { children, .. }
            | Kind::Line { children, .. }
            | Kind::Grid { children, .. }
            | Kind::Table { children, .. }
            | Kind::Stack { children }
            | Kind::Group { children, .. } => children,
            Kind::Scroll { child, .. }
            | Kind::Frame { child, .. }
            | Kind::Tinted { child, .. }
            | Kind::Press { child, .. } => std::slice::from_ref(child),
            _ => &[],
        }
    }

    pub fn children_mut(&mut self) -> &mut [Node] {
        match &mut self.kind {
            Kind::Column { children, .. }
            | Kind::Line { children, .. }
            | Kind::Grid { children, .. }
            | Kind::Table { children, .. }
            | Kind::Stack { children }
            | Kind::Group { children, .. } => children,
            Kind::Scroll { child, .. }
            | Kind::Frame { child, .. }
            | Kind::Tinted { child, .. }
            | Kind::Press { child, .. } => std::slice::from_mut(child),
            _ => &mut [],
        }
    }
}

/// The direction in which [`Kind::Bars`] grow: up from the bottom, down from the top, or both ways from the
/// middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarsDirection {
    #[default]
    Up,
    Down,
    Center,
}

/// A piece of the text in [`Kind::Rich`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underlined: bool,
    /// Makes the piece a link that sends this action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Shown while the pointer is on the link, to say where it goes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
}

/// The types of elements.
///
/// `action` is a name that the pill chooses. It comes back in an `action` message when the element is used.
/// `icon` is the name of one of the theme's icons, such as "bell", or a character from the icon font.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Kind {
    // ── elements ──
    Text {
        text: String,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default, skip_serializing_if = "is_false")]
        bold: bool,
        /// The text can take several lines. Otherwise it is cut off with "…".
        #[serde(default, skip_serializing_if = "is_false")]
        wrap: bool,
    },
    Heading {
        text: String,
    },
    /// A line of text that takes the space it gets, and scrolls if it is longer.
    Marquee {
        text: String,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default, skip_serializing_if = "is_false")]
        bold: bool,
    },
    /// Text on several lines, in several styles and with links. There must be another way to do what a link
    /// does, for the keyboard.
    Rich {
        runs: Vec<TextRun>,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// The most lines it may take. The last one is cut off with "…".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lines: Option<u16>,
    },
    Glyph {
        icon: String,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// The icon fades in and out for as long as something is going on, such as a recording.
        #[serde(default, skip_serializing_if = "is_false")]
        breathes: bool,
    },
    /// An app's icon. `app` is the app's id, such as "firefox", the name of an icon, or the path of a
    /// picture. It is one and a half times as big as text of the same `size`. If there is no such icon, the
    /// theme's "app" is shown.
    AppIcon {
        app: String,
        #[serde(default)]
        size: TextSize,
        /// The icon is dimmed, because nothing is going on in the app.
        #[serde(default, skip_serializing_if = "is_false")]
        faint: bool,
    },
    /// A round picture of who or what something is about, with the app's icon in the corner. `picture` is a
    /// path or the name of an icon. Without a picture, the app's icon is shown, and without that, `icon`.
    Avatar {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        picture: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        app: String,
        icon: String,
        #[serde(default, skip_serializing_if = "is_false")]
        faint: bool,
    },
    /// A button with a label, an icon or both. One with only an icon must have `spoken`. If `key_prompt` has a
    /// text, the button waits for the next key and sends it, and shows that text meanwhile.
    Button {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        action: String,
        #[serde(default, skip_serializing_if = "is_false")]
        accent: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        key_prompt: String,
    },
    /// One of several choices that are shown side by side.
    Chip {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        on: bool,
        /// The choice is one of many, so it is only small text without a box or an icon. The chosen one is
        /// brighter and underlined.
        #[serde(default, skip_serializing_if = "is_false")]
        plain: bool,
        action: String,
    },
    /// A name on the left and its value on the right. It can only be pressed if it has an `action`.
    Row {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        value: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        /// An app's icon, as in `AppIcon`. `icon` is only used if the app has none.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        app: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<String>,
    },
    Toggle {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        on: bool,
        action: String,
    },
    Slider {
        label: String,
        value: f64,
        #[serde(default)]
        min: f64,
        #[serde(default = "default_max")]
        max: f64,
        #[serde(default = "default_step")]
        step: f64,
        /// The text on the right. Without it, the value is shown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// Sends the value all the time as the slider moves, and not only when the user lets go.
        #[serde(default, skip_serializing_if = "is_false")]
        live: bool,
        action: String,
    },
    /// A field for one line of text. The bar keeps what is typed, until the pill sends another `text`.
    /// `action` is sent on Enter, and `edited`, if there is one, as the user types.
    TextField {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edited: Option<String>,
        /// An icon in front of the text.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        /// The id of some [`Kind::Choices`] that the field controls. The arrow keys, Page Up and Page Down
        /// move in them while the keyboard stays in the field, and Enter chooses. In this field, the pill's
        /// own shortcuts come before the bar's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picks: Option<String>,
        /// In a peek, the field gets the keyboard as soon as the peek opens. When the user starts to type,
        /// the full card opens.
        #[serde(default, skip_serializing_if = "is_false")]
        focus_in_peek: bool,
    },
    /// A field for several lines of text. As in [`Self::TextField`], the bar keeps what is typed. `edited` is
    /// sent when the user pauses or leaves the field. Enter starts a new line, and Ctrl+Enter sends `action`.
    TextArea {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        /// The height of the field, in rows of text.
        rows: u16,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edited: Option<String>,
    },
    /// A field for a password, a PIN or a token. It shows dots, and what is typed is never read aloud, logged
    /// or sent before the user is done. The pill can't fill in the field, so a saved secret never comes back
    /// to the screen.
    SecretField {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
        action: String,
    },
    /// A time of day, in minutes after midnight. It is shown as the user writes times.
    TimeField {
        label: String,
        minutes: u16,
        action: String,
    },
    DropDown {
        label: String,
        options: Vec<DropDownOption>,
        value: String,
        action: String,
    },
    /// Many things to choose from, as a list or as tiles. It is always `rows` rows of text high, and only the
    /// visible part is drawn. The keyboard is usually in a text field that `picks` from it. A click chooses
    /// too.
    Choices {
        items: Vec<ChoiceItem>,
        /// The id of the item that is marked when the choices are first shown, and when the items change.
        /// After that, the bar moves the mark.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        marked: String,
        /// Sent with the id of the item that the user chose.
        action: String,
        /// Sent with the id of the item that the user moved to with the keys. Among tiles, the pointer counts
        /// too.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mark_moved: Option<String>,
        /// Shows the items as tiles next to each other, each with only its `label` in large text.
        #[serde(default, skip_serializing_if = "is_false")]
        tiles: bool,
        rows: u16,
        /// The text in the middle when there is nothing to choose from.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        empty: String,
        /// No text field controls the choices, so they get the keyboard themselves.
        #[serde(default, skip_serializing_if = "is_false")]
        takes_focus: bool,
    },
    /// A bar that is filled from 0 to 1. Without a `label` and `text`, only the bar is shown. It then needs
    /// `spoken`, which can be `""` for a decoration.
    Meter {
        label: String,
        value: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
    },
    /// A number on the corner of what it is stacked on. Above 99, it says "99+".
    Badge {
        count: u32,
    },
    /// A picture from a file. `spoken` is required, but can be `""` for a decoration.
    Picture {
        path: String,
        /// The width of the picture divided by its height. The element then takes all the width there is,
        /// with the whole picture in the middle. The space is kept free even while `path` is empty. Without a
        /// ratio, the picture has its own size, or a smaller one if that doesn't fit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ratio: Option<f32>,
    },
    /// A square picture with rounded corners, `rows` rows of text high. On a tab, it is as high as an icon.
    /// Without a picture, `icon` is shown. `spoken` is required, but can be `""` for a decoration.
    ///
    /// In a card that grows out of its pill ([`crate::view::Style::Grown`]), the cover on the tab turns into
    /// the one with the same id in the card.
    Cover {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        path: String,
        icon: String,
        #[serde(default = "default_rows")]
        rows: u16,
    },
    /// Upright bars next to each other, such as those of a sound. On a tab, they are as high as the tab.
    /// `spoken` is required, but can be `""` for a decoration.
    ///
    /// An update with the same number of `values` only moves the bars. When another pill in the same box has
    /// grown into a card ([`crate::view::Style::Grown`]), the bars use the space next to that card.
    Bars {
        /// The height of each bar, from 0 to 1.
        values: Vec<f32>,
        #[serde(default)]
        direction: BarsDirection,
        /// The colours from the start of a bar to its tip, spread evenly.
        colors: Vec<Color>,
    },
    /// How far something has played: the time, a line to move along, and the whole length. The times are in
    /// seconds. While it `runs`, the bar counts on by itself. `spoken` is required.
    Playhead {
        at: f64,
        length: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        runs: bool,
        /// How many seconds ← and → move it.
        #[serde(default = "default_seek_step")]
        step: f64,
        action: String,
    },
    Separator,

    // ── containers ──
    /// Puts its elements below each other.
    Column {
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default)]
        align: Align,
        children: Vec<Node>,
    },
    /// Puts its elements side by side.
    Line {
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default)]
        align: Align,
        /// Elements that don't fit continue on the next line.
        #[serde(default, skip_serializing_if = "is_false")]
        wrap: bool,
        children: Vec<Node>,
    },
    /// Columns of the same width, filled row by row, as in a month. In the last row, an element with `grow`
    /// takes the columns that are left.
    Grid {
        columns: u16,
        #[serde(default = "default_gap")]
        gap: f32,
        children: Vec<Node>,
    },
    /// Several lines below each other, where the elements of each line are aligned in columns.
    Table {
        #[serde(default = "default_gap")]
        gap: f32,
        children: Vec<Node>,
    },
    /// Puts its elements on top of each other, with the last one in front.
    Stack {
        children: Vec<Node>,
    },
    /// Scrolls if its content is higher than `rows` rows of text.
    Scroll {
        rows: u16,
        /// Starts at the end, and stays there when more is added, as in a conversation.
        #[serde(default, skip_serializing_if = "is_false")]
        end: bool,
        child: Box<Node>,
    },
    /// A background, with the theme's rounded corners.
    Frame {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default = "default_gap")]
        padding: f32,
        child: Box<Node>,
    },
    /// Gives a whole tab a background of its own, with text that can be read on it. The colour is paler in a
    /// light theme. It must be the root of the tab. With a `length`, a line along the tab shows how far
    /// something has played, as in [`Kind::Playhead`].
    Tinted {
        color: Color,
        #[serde(default)]
        at: f64,
        #[serde(default)]
        length: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        runs: bool,
        child: Box<Node>,
    },
    /// Makes any element into something to press. `spoken` is required.
    Press {
        action: String,
        /// The action for a click with the middle or right button. There must be another way to do the same
        /// thing with the keyboard.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aside: Option<String>,
        child: Box<Node>,
    },
    /// Several elements that Tab stops at only once, such as the days of a month. The arrow keys move between
    /// them, and `current` is the id of the one that the keyboard is on.
    Group {
        current: String,
        /// With this action, the arrow keys are sent to the pill as "left", "right", "up" and "down". The
        /// pill answers with a new `current`, and the keyboard follows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arrow_action: Option<String>,
        children: Vec<Node>,
    },

    // ── drawn by the pill ──
    /// Shapes that the bar draws. `spoken` is required, but can be `""` for a decoration.
    Drawing {
        width: f32,
        height: f32,
        shapes: Vec<Shape>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        areas: Vec<Area>,
    },
    /// A drawing where the user picks a point, such as a colour. The bar marks the point, and the user moves
    /// it with the pointer or the arrow keys. All the while, `action` is sent with a text such as "0.25 0.8":
    /// how far across and how far down the point is, from 0 to 1. `spoken` is required.
    Pad {
        width: f32,
        height: f32,
        shapes: Vec<Shape>,
        /// Where the point is, from 0 to 1. Without one of them, the point only moves in the other direction,
        /// and the missing one is sent as 0.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f32>,
        /// How far an arrow key moves the point.
        #[serde(default = "default_pad_step")]
        step: f32,
        action: String,
    },
    /// Pixels that the pill has drawn itself, such as a map, in a file. The file has the rows from top to
    /// bottom, with four bytes for each pixel: blue, green, red and alpha. The colours are already multiplied
    /// by the alpha. `spoken` is required.
    ///
    /// `action` is sent with one of these texts. All but the first are left out if it is `view_only`:
    /// - "size 800 600 1": the space in pixels, and how many of them there are to one of the layout's
    /// - "drag -4 10"
    /// - "zoom 1 300 200": the steps of the wheel, and where the pointer is
    /// - "press 300 200": a click with the right button
    /// - "key left"
    Surface {
        /// The path of the file. If it is empty, there is nothing to draw yet.
        #[serde(default)]
        path: String,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        /// A number that must change each time the file has a new picture.
        #[serde(default)]
        frame: u64,
        /// The height, in rows of text.
        rows: u16,
        /// The surface is only for looking at.
        #[serde(default, skip_serializing_if = "is_false")]
        view_only: bool,
        action: String,
    },

    /// An element from a newer version. It is left out, and the rest of the view is shown.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropDownOption {
    pub value: String,
    pub label: String,
}

/// One of the items in [`Kind::Choices`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChoiceItem {
    pub id: String,
    pub label: String,
    /// Faint text before the label, such as a number.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lead: String,
    /// The item is the one in use now, and is highlighted.
    #[serde(skip_serializing_if = "is_false")]
    pub on: bool,
    /// Smaller text under the label.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// Text on the right.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// An app's icon, as in [`Kind::AppIcon`], instead of `icon`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub app: String,
    /// A picture before the label, from a file. If the path is empty, the space is kept free until there is a
    /// picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The colour of the icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// The item is dimmed, because it is uncertain or less useful now.
    #[serde(skip_serializing_if = "is_false")]
    pub faint: bool,
    /// What a screen reader says instead of the label, detail and value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoken: Option<String>,
}

impl ChoiceItem {
    /// Returns what a screen reader says for the item.
    pub fn spoken_text(&self) -> String {
        self.spoken.clone().unwrap_or_else(|| {
            let parts = [&self.label, &self.detail, &self.value].into_iter().filter(|part| !part.is_empty());
            parts.map(String::as_str).collect::<Vec<_>>().join(", ")
        })
    }
}

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}
fn default_max() -> f64 {
    100.0
}
fn default_step() -> f64 {
    1.0
}
fn default_seek_step() -> f64 {
    5.0
}
fn default_pad_step() -> f32 {
    0.02
}
fn default_rows() -> u16 {
    1
}
fn default_gap() -> f32 {
    2.0
}
