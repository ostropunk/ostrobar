//! What a view is built of: elements the bar draws, and containers that lay them out.

use crate::{
    drawing::{Area, Shape},
    look::{Align, Color, TextSize},
};
use serde::{Deserialize, Serialize};

/// One part of a view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// Its name in the view: what an update replaces, and how the bar knows it again (the keyboard's
    /// place, what's typed, how far it's scrolled). Needed by fields and scrolled parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// What a screen reader says instead of what it shows ("2,4 millimetres" for "2.4 mm"). On a container with
    /// nothing to use in it: all of it is one thing, read as one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken: Option<String>,
    /// Takes the room that's left in its container.
    #[serde(default, skip_serializing_if = "is_false")]
    pub grow: bool,
    /// On a tab: left out when the bar is short of room, so what's left still says the most important (a
    /// departure's minutes, not where it goes).
    #[serde(default, skip_serializing_if = "is_false")]
    pub extra: bool,
    /// On a tab: shown only there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<Only>,
    /// In a card: an action for the wheel over it, with how many steps (up is more). Only a shorter way:
    /// the keyboard needs another to the same. On a slider ← and → send it too, so they may go past its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<String>,
    /// In a card: the action Esc sends while the keyboard is in it, instead of closing the card. A step back
    /// (from an event to its day); the nearest around the keyboard wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
}

/// The ways a tab is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Only {
    /// On a bar along the top or bottom.
    Across,
    /// On a side bar, upright.
    Side,
    /// Folded out from a side bar.
    Folded,
}

impl From<Kind> for Node {
    fn from(kind: Kind) -> Self {
        Self { id: None, spoken: None, grow: false, extra: false, only: None, wheel: None, back: None, kind }
    }
}

impl Node {
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn spoken(mut self, words: impl Into<String>) -> Self {
        self.spoken = Some(words.into());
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

    pub fn only(mut self, at: Only) -> Self {
        self.only = Some(at);
        self
    }

    pub fn wheel(mut self, action: impl Into<String>) -> Self {
        self.wheel = Some(action.into());
        self
    }
    pub fn back(mut self, action: impl Into<String>) -> Self {
        self.back = Some(action.into());
        self
    }

    /// It's used, not only read.
    pub fn is_used(&self) -> bool {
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
            | Kind::Choices { alone: true, .. }
            | Kind::Surface { still: false, .. }
            | Kind::Pad { .. }
            | Kind::Press { .. } => true,
            Kind::Row { action, .. } => action.is_some(),
            Kind::Drawing { areas, .. } => !areas.is_empty(),
            _ => false,
        }
    }

    /// A field that waits for the keyboard is in it ([`Kind::TextField`]'s `ready`).
    pub fn is_ready(&self) -> bool {
        matches!(self.kind, Kind::TextField { ready: true, .. }) || self.children().iter().any(Self::is_ready)
    }

    /// A container that's one thing, read as one: it says what it is, and nothing in it is used.
    pub fn is_whole(&self) -> bool {
        fn used(node: &Node) -> bool {
            // (a list that scrolls is a stop too)
            node.is_used() || matches!(node.kind, Kind::Scroll { .. }) || node.children().iter().any(used)
        }
        !self.children().is_empty() && self.spoken.as_ref().is_some_and(|s| !s.is_empty()) && !used(self)
    }

    /// Whether some of it may be left out.
    pub fn has_extra(&self) -> bool {
        self.extra || self.children().iter().any(Self::has_extra)
    }

    /// The one with that id: this, or one within it.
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

/// Where [`Kind::Bars`] grow: from the bottom, from the top, or from the middle both ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Grow {
    #[default]
    Up,
    Down,
    Center,
}

/// A piece of [`Kind::Rich`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underlined: bool,
    /// It's a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Shown while the pointer is on the link: where it goes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
}

/// `action` is a name of the pill's own: it comes back in an `action` message when the part is used.
/// `icon` is one of the theme's by name ("bell"), or a character of the icon font.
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
        /// Goes on over several lines; else it's cut with "…".
        #[serde(default, skip_serializing_if = "is_false")]
        wrap: bool,
    },
    Heading {
        text: String,
    },
    /// A line that takes the room it gets, and moves along in it when it's longer.
    Rolling {
        text: String,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default, skip_serializing_if = "is_false")]
        bold: bool,
    },
    /// Text over several lines, some of it unlike the rest, with links. A link is only a shorter way: the keyboard needs
    /// another to the same.
    Rich {
        runs: Vec<Run>,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// No more lines than this: the last ends in "…".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lines: Option<u16>,
    },
    Glyph {
        icon: String,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// It goes fainter and back, all the while: something's going on (a recording).
        #[serde(default, skip_serializing_if = "is_false")]
        breathes: bool,
    },
    /// An app's own icon, as the desktop has it: by the app's id ("firefox"), an icon's name or a picture's path.
    /// Half again as big as text of its `size`. None there: the theme's "app".
    AppIcon {
        app: String,
        #[serde(default)]
        size: TextSize,
        /// Less of it: there's nothing about it now.
        #[serde(default, skip_serializing_if = "is_false")]
        faint: bool,
    },
    /// Who or what something is about: a round picture (a file's path, or an icon's name) with the app's own icon on its
    /// corner. No picture: the app's icon (as in `AppIcon`); none either: `icon`.
    Avatar {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        picture: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        app: String,
        icon: String,
        #[serde(default, skip_serializing_if = "is_false")]
        faint: bool,
    },
    /// A label, an icon, or both. An icon alone needs `spoken`. One that `listens` takes the next key that's pressed, and says
    /// that meanwhile.
    Button {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        action: String,
        #[serde(default, skip_serializing_if = "is_false")]
        accent: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        listens: String,
    },
    /// A choice among several, shown side by side.
    Chip {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        on: bool,
        /// One of many: small text without a box or an icon. What's chosen is brighter and underlined.
        #[serde(default, skip_serializing_if = "is_false")]
        plain: bool,
        action: String,
    },
    /// A name on the left, its value on the right; with an `action`, clickable.
    Row {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        value: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        /// An app's own icon (as in `AppIcon`) instead of `icon`, which is shown when there's none.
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
        #[serde(default = "hundred")]
        max: f64,
        #[serde(default = "one")]
        step: f64,
        /// Shown on the right, else the value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        /// Tells its value all the way as it's moved, not only where it stops.
        #[serde(default, skip_serializing_if = "is_false")]
        live: bool,
        action: String,
    },
    /// The bar keeps what's typed; a new `text` from the pill replaces it. `action` on Enter, `edited`
    /// (if given) as it's typed.
    TextField {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edited: Option<String>,
        /// In front of what's typed.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        icon: String,
        /// The id of [`Kind::Choices`] the keys move in while the keyboard stays here: the arrows, Page Up and Page Down,
        /// and Enter takes the one they're on. The pill's own keys go before the bar's here.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picks: Option<String>,
        /// In a peek: it has the keyboard as soon as that's open, and the full view opens when it's typed in.
        #[serde(default, skip_serializing_if = "is_false")]
        ready: bool,
    },
    /// A text of many lines. The bar keeps what's typed, as in a [`Self::TextField`]; `edited` comes when the typing has
    /// rested a moment, and when the keyboard goes elsewhere. `action` on Ctrl+Enter; Enter is a new line.
    TextArea {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
        /// So many rows of text high.
        rows: u16,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edited: Option<String>,
    },
    /// A password, PIN or token: dots on the screen, never read aloud, logged or sent as it's typed.
    /// The pill can't fill it in, so a kept secret is never sent back to the screen.
    SecretField {
        label: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
        action: String,
    },
    /// A time of day, in minutes after midnight, shown as the user's clock has it.
    TimeField {
        label: String,
        minutes: u16,
        action: String,
    },
    DropDown {
        label: String,
        options: Vec<Choice>,
        value: String,
        action: String,
    },
    /// Many to choose from, as a list or as tiles. Always `rows` rows of text high, and only what's seen of it is drawn.
    /// A field that `picks` in it has the keyboard; a click takes one too.
    Choices {
        items: Vec<Item>,
        /// The id of the one the keys are on as it's shown, and again when there are others in it. The bar moves it.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        current: String,
        /// Taken: with its id.
        action: String,
        /// The keys came to another: with its id. Among tiles the pointer too, while it's on one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<String>,
        /// Beside each other, each only its `label`, large.
        #[serde(default, skip_serializing_if = "is_false")]
        tiles: bool,
        rows: u16,
        /// Said in the middle when there are none.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        empty: String,
        /// No field picks in it: the keyboard comes to it itself.
        #[serde(default, skip_serializing_if = "is_false")]
        alone: bool,
    },
    /// A value from 0 to 1. Without `label` and `text` it's the line alone, and needs `spoken`.
    Meter {
        label: String,
        value: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
    },
    /// A count on the corner of what it's stacked on; over 99 it reads "99+".
    Badge {
        count: u32,
    },
    /// A picture file. Needs `spoken`, or "" when it's only for show.
    Picture {
        path: String,
        /// Its width for a height of 1: it's as wide as there's room for, with all of the picture in the middle. The room
        /// is taken before there's a picture too (`path` ""). Else it's as big as the file says, or smaller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ratio: Option<f32>,
    },
    /// A square picture, filled and rounded, this many rows of text high; on a tab as high as an icon. No picture: `icon`.
    /// Needs `spoken`, or "" when it's only for show. In a card grown out of its pill ([`crate::view::Style::Grown`]) it
    /// comes from the one with the same id on the tab.
    Cover {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        path: String,
        icon: String,
        #[serde(default = "row")]
        rows: u16,
    },
    /// Upright bars beside each other, such as a sound's: on a tab as high as that. Beside a card that has grown out of
    /// another pill of its box ([`crate::view::Style::Grown`]) they use the room there. New `values`, as many, only move
    /// them. Needs `spoken`, or "" when they're only for show.
    Bars {
        /// 0 to 1 each.
        values: Vec<f32>,
        #[serde(default)]
        direction: Grow,
        /// From where they start to their tip, spread evenly.
        colors: Vec<Color>,
    },
    /// Where in something that plays it is: the time, a line to move along, the whole time. In seconds. The bar counts on
    /// by itself while it `runs`. Needs `spoken`.
    Playhead {
        at: f64,
        length: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        runs: bool,
        /// How far ← and → go.
        #[serde(default = "five")]
        step: f64,
        action: String,
    },
    Separator,

    // ── containers ──
    /// One under the other.
    Column {
        #[serde(default = "gap")]
        gap: f32,
        #[serde(default)]
        align: Align,
        children: Vec<Node>,
    },
    /// Side by side.
    Line {
        #[serde(default = "gap")]
        gap: f32,
        #[serde(default)]
        align: Align,
        /// What doesn't fit goes on the next line.
        #[serde(default, skip_serializing_if = "is_false")]
        wrap: bool,
        children: Vec<Node>,
    },
    /// Equal columns, filled row by row (a month). In the last row one that `grow`s takes the columns that are left.
    Grid {
        columns: u16,
        #[serde(default = "gap")]
        gap: f32,
        children: Vec<Node>,
    },
    /// Lines one under the other, with their parts under each other too.
    Table {
        #[serde(default = "gap")]
        gap: f32,
        children: Vec<Node>,
    },
    /// On top of each other, the last one uppermost.
    Stack {
        children: Vec<Node>,
    },
    /// Scrolls when it's higher than `rows` rows of text.
    Scroll {
        rows: u16,
        /// It's shown from its end, and stays there as more comes: a conversation.
        #[serde(default, skip_serializing_if = "is_false")]
        end: bool,
        child: Box<Node>,
    },
    /// A background, rounded as the theme has it.
    Frame {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default = "gap")]
        padding: f32,
        child: Box<Node>,
    },
    /// A tab's root: all of the tab in a colour of its own (paler on a light theme), with text that reads on it. With a
    /// `length`, a line along it shows how far it is, as in [`Kind::Playhead`].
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
    /// Anything, made clickable. Needs `spoken`.
    Press {
        action: String,
        /// For a click with the middle or the right button. Only a shorter way: the keyboard needs another to the same.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aside: Option<String>,
        child: Box<Node>,
    },
    /// Several parts that are one keyboard stop (a month's days): the arrows move inside it, and
    /// `current` is the id of the one it's on.
    Group {
        current: String,
        /// With an action, the arrows are told to the pill ("left", "right", "up", "down"), which says what's
        /// `current` then: the keyboard goes along.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arrows: Option<String>,
        children: Vec<Node>,
    },

    // ── the pill's own ──
    /// Shapes the bar draws. Needs `spoken`, or "" when it's only for show.
    Drawing {
        width: f32,
        height: f32,
        shapes: Vec<Shape>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        areas: Vec<Area>,
    },
    /// A drawing to point in, such as a colour to pick: where in it is marked, and moved with the pointer and the arrows.
    /// `action` gets a text, "0.25 0.8": how far across and down, 0 to 1, all the way as it's moved. Needs `spoken`.
    Pad {
        width: f32,
        height: f32,
        shapes: Vec<Shape>,
        /// Without one it's only moved the other way, and that's 0.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f32>,
        /// How far an arrow goes.
        #[serde(default = "fiftieth")]
        step: f32,
        action: String,
    },
    /// The pill's own pixels (a map), in a file: `width` × `height` of four bytes each (blue, green, red, alpha; the colours
    /// multiplied by it), row by row. `action` gets a text: "size 800 600 1" (its room in pixels, and how many of them to one
    /// of the layout's), and, when it isn't `still`, "drag -4 10", "zoom 1 300 200" (steps of the wheel, and where),
    /// "press 300 200" (the right button) and "key left". Needs `spoken`.
    Surface {
        /// Empty: nothing is drawn yet.
        #[serde(default)]
        path: String,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        /// Another each time there's something new in the file.
        #[serde(default)]
        frame: u64,
        /// How high, in rows of text.
        rows: u16,
        /// Only to look at.
        #[serde(default, skip_serializing_if = "is_false")]
        still: bool,
        action: String,
    },

    /// From a newer pill: left out, the rest of the view shows.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// One of [`Kind::Choices`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: String,
    pub label: String,
    /// Before the label, faint: its number.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lead: String,
    /// It's the one it's about now: highlighted.
    #[serde(skip_serializing_if = "is_false")]
    pub on: bool,
    /// Under the label, smaller.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// On the right.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// An app's own icon (as in [`Kind::AppIcon`]) instead of `icon`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub app: String,
    /// A picture's file, before the label. Room is made for it before it's there too (`""`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The icon's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Not sure yet, or of less use now.
    #[serde(skip_serializing_if = "is_false")]
    pub faint: bool,
    /// What a screen reader says instead of its label, detail and value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoken: Option<String>,
}

impl Item {
    /// What a screen reader says.
    pub fn said(&self) -> String {
        self.spoken.clone().unwrap_or_else(|| {
            let parts = [&self.label, &self.detail, &self.value].into_iter().filter(|part| !part.is_empty());
            parts.map(String::as_str).collect::<Vec<_>>().join(", ")
        })
    }
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}
fn hundred() -> f64 {
    100.0
}
fn one() -> f64 {
    1.0
}
fn five() -> f64 {
    5.0
}
fn fiftieth() -> f32 {
    0.02
}
fn row() -> u16 {
    1
}
fn gap() -> f32 {
    2.0
}
