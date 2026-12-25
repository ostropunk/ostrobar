//! The messages themselves.
//!
//! The side that asks for something chooses a number for `request`. The answer has the same number, so that
//! the two can be matched.

use crate::{
    node::{Node, is_false},
    view::{Part, View},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::{collections::BTreeMap, fmt};

/// Where a pill is shown. A pill is one process, even when it is on several screens or several times on the
/// bar.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// The pill's entry in config.json. A pill can have several entries, with different settings.
    pub instance: String,
    /// The screen. When a pill sends `None`, it means every screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// The name of the tab, if the entry has several ([`FromPill::Tabs`]). Each tab has its own card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
}

impl Place {
    /// The place of an entry on every screen.
    pub fn for_instance(instance: impl Into<String>) -> Self {
        Self { instance: instance.into(), screen: None, tab: None }
    }
}

/// One popup in [`FromPill::Popups`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Popup {
    pub id: String,
    /// What the popup shows. If the view has a `focus`, the popup gets the keyboard, so that the user can
    /// type in it. When the user goes somewhere else, the view's `on_escape` action is sent.
    pub view: View,
    /// How long the popup stays, in seconds. The time stands still while the cursor is on the popup or the
    /// popup is waiting. When the time is up, the pill gets [`ToPill::PopupGone`]. With `None`, the popup
    /// stays until the pill removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// The popup is important. It looks different from the others, and a screen reader interrupts to read it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub urgent: bool,
    /// A screen reader doesn't read the popup's `title` when it appears.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unspoken: bool,
}

/// A position on a screen, counted from one of its corners.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PopupSpot {
    /// The name of the screen. With `None` or an unknown name, it is the screen that the user is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    #[serde(default)]
    pub corner: Corner,
    /// The distance from the corner in pixels. With `None`, it is the theme's margin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    BottomLeft,
    BottomRight,
    #[default]
    #[serde(other)]
    TopRight,
}

/// The value that the user gave an element.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ElementValue {
    Bool(bool),
    Number(f64),
    Text(String),
    Secret { secret: String },
}

/// Hides secrets, so that `{:?}` can't write one to a log.
impl fmt::Debug for ElementValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(value) => value.fmt(f),
            Self::Number(number) => number.fmt(f),
            Self::Text(text) => text.fmt(f),
            Self::Secret { .. } => f.write_str("(secret)"),
        }
    }
}

/// The place of the bar or of the user's home, from config.json or the keyring.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    #[serde(default)]
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// The place is the user's home. `name` is then only the word for home, never the address.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
}

/// Hides the place, so that `{:?}` can't write it to a log.
impl fmt::Debug for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(a place)")
    }
}

/// How a `setBarLocation` or `keep` went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SaveOutcome {
    /// Saved in the keyring.
    Keyring,
    /// Saved as text in config.json, because there is no keyring.
    Config,
    /// Not saved: the keyring wasn't unlocked.
    Locked,
    /// Not saved: the user's keyring isn't running.
    KeyringNotRunning,
    /// Not saved: the pill isn't allowed to, or the value isn't valid.
    Refused,
    /// Not saved: it couldn't be written.
    #[serde(other)]
    Failed,
}

/// What a pill needs to know to follow the user's language, units and theme.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Surroundings {
    pub language: String,
    /// The language and country, such as "sv_SE". It decides how dates and times are written.
    #[serde(default)]
    pub locale: String,
    /// `date_time` and `units` are the settings with the same names in config.json. The bar has already
    /// replaced "follow the language" with real values, such as "24h", "monday" or "celsius", so nothing here
    /// is empty.
    pub date_time: Map<String, Json>,
    pub units: Map<String, Json>,
    pub theme: String,
    pub light: bool,
    pub reduce_motion: bool,
    /// The theme's colours as #rrggbb, for a pill that draws its own pixels.
    pub colors: BTreeMap<String, String>,
    /// The pill's shortcuts, by action. They are the user's own if there are any, and otherwise those in the
    /// pill's "keys".
    #[serde(default)]
    pub keys: BTreeMap<String, Vec<String>>,
    /// The pill isn't on a bar. It only runs for what it does in the background, because "services" in
    /// config.json lists it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub runs_in_background: bool,
    /// A screen reader is running. Show the same things as usual, but let things that move by themselves wait
    /// until the user asks for them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub screen_reader: bool,
    /// The bar's current mode, from "modes" in config.json.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<BarMode>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BarMode {
    pub name: String,
    /// All the settings of the mode, including those that are meant for pills.
    pub settings: Map<String, Json>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parcel {
    /// The format of `data`, such as "geo", "text/calendar" or "text/uri-list".
    #[serde(rename = "type")]
    pub kind: String,
    pub data: String,
    #[serde(default)]
    pub label: String,
    /// The sender's own name for this thing. If it is sent again with the same key, the receiver updates it
    /// instead of adding another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Something that a pill can receive from other pills, or answer questions about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receiver {
    /// The pill and what it receives, such as "clock.alarm".
    pub id: String,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub questions: Vec<String>,
    pub label: String,
    #[serde(default)]
    pub icon: String,
    /// The pill only shows what it receives. Things from outside the bar can then be sent to it without
    /// asking the user.
    #[serde(default, skip_serializing_if = "is_false")]
    pub shows: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParcelState {
    Active,
    Done,
    Gone,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "msg", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ToPill {
    /// The first message to a pill. The pill answers with its own `hello`.
    Hello {
        api: u32,
        pill: String,
        /// The pill's entries in config.json, with their settings. Settings that the user hasn't changed have
        /// their usual values.
        instances: BTreeMap<String, Map<String, Json>>,
        surroundings: Surroundings,
        /// A folder where the pill can keep its own files.
        state_dir: String,
    },
    Settings {
        instances: BTreeMap<String, Map<String, Json>>,
    },
    Surroundings {
        surroundings: Surroundings,
    },
    /// The user wants to change the settings of this entry. It is only sent to the pill that manages the bar.
    ShowSettings {
        pill: String,
        instance: String,
    },
    /// Where the bar is. It is sent to pills that ask for it in `needs`, once the place is known and each
    /// time it changes. `None` means that it couldn't be read, for example because the keyring is locked.
    Location {
        location: Option<Location>,
    },
    /// The answer to `setBarLocation` and `keep`. The new location or settings are sent before it.
    Saved {
        request: u64,
        outcome: SaveOutcome,
    },
    /// Whether the pill is shown on a screen, and whether the user is away from the computer. What is shown must be
    /// right even while the user is away, because the screen is usually still on. A pill that isn't shown can rest. A
    /// pill shouldn't fetch anything from the network while it isn't shown or the user is away.
    Visible {
        visible: bool,
        #[serde(default)]
        user_away: bool,
    },
    /// The cursor or the keyboard has come to the tab, so a card may open soon.
    Prepare {
        place: Place,
    },
    Opened {
        place: Place,
        part: Part,
        /// How many rows of text there is space for in a panel on that screen.
        #[serde(default)]
        rows: u16,
    },
    Closed {
        place: Place,
        /// The user closed the card with a click on its tab, and not with Esc, a click somewhere else or by
        /// opening another card.
        #[serde(default, skip_serializing_if = "is_false")]
        by_tab: bool,
    },
    Action {
        place: Place,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<ElementValue>,
    },
    /// A click on the tab that doesn't open or close a card.
    Click {
        place: Place,
        button: PointerButton,
    },
    /// One of the pill's own shortcuts was pressed. `action` is its name in "keys".
    Key {
        place: Place,
        action: String,
        /// The `id` of the element that the keyboard is on. If that element has none, it is the `id` of the
        /// nearest one around it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<String>,
    },
    /// A popup's time is up.
    PopupGone {
        place: Place,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        group: String,
        id: String,
    },
    /// A command from outside, such as `ostrobar call weather refresh`.
    Call {
        request: u64,
        command: String,
        args: Vec<String>,
    },
    /// Asks whether the pill is still working. If it doesn't answer with `pong`, the bar treats it as stuck.
    Ping {
        request: u64,
    },

    // ── Share: for a pill that receives ──
    Parcel {
        request: u64,
        receiver: String,
        id: String,
        from: String,
        parcel: Parcel,
    },
    Withdraw {
        receiver: String,
        id: String,
    },
    ParcelState {
        request: u64,
        receiver: String,
        id: String,
    },
    Question {
        request: u64,
        receiver: String,
        question: String,
        data: Json,
    },
    // ── Share: for a pill that sends ──
    Receivers {
        request: u64,
        receivers: Vec<Receiver>,
    },
    /// How sending went. `id` is `None` if the receiver said no or didn't answer.
    Sent {
        request: u64,
        id: Option<String>,
        info: String,
    },
    State {
        request: u64,
        state: ParcelState,
    },
    /// An answer to the pill's question. `last` is true when no more answers will come.
    Answer {
        request: u64,
        by: Option<Receiver>,
        answer: Json,
        last: bool,
    },

    /// The user wants the bar to forget everything about them. The pill must delete what its
    /// `<Name>Config.json` lists under `"storedData"`.
    ForgetUser,
    /// Something that `manage` returns may have changed. It is only sent to a pill that manages the bar.
    BarChanged,
    /// The answer to `manage`: either a result, or why it failed.
    Managed {
        request: u64,
        result: Result<Json, String>,
    },
    /// The bar is closing, or the pill was removed from it. The pill gets a moment to finish.
    Bye,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "msg", rename_all = "camelCase", rename_all_fields = "camelCase")]
// The size of the largest variant doesn't matter here, since a message is dropped as soon as it has been read
// or written.
#[allow(clippy::large_enum_variant)]
pub enum FromPill {
    Hello {
        api: u32,
        /// The pill's commands, which can be run from outside the bar.
        #[serde(default)]
        commands: Vec<String>,
        #[serde(default)]
        receivers: Vec<Receiver>,
        /// The pill wants to read or change the bar's settings with `manage`. Any pill can claim this. It is
        /// said here so that the user can be told, and doesn't protect anything.
        #[serde(default, skip_serializing_if = "is_false")]
        manages: bool,
        /// What the pill needs to know about the user, such as "location". Only pills that ask get it, so the
        /// bar can show the user which ones do.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        needs: Vec<String>,
    },
    Show {
        place: Place,
        part: Part,
        view: View,
    },
    /// Replaces the elements that have the same ids, and leaves the rest of the view as it is.
    Update {
        place: Place,
        part: Part,
        nodes: Vec<Node>,
    },
    /// Gives an entry several tabs, such as one for each workspace. `tabs` has their names in order, and a
    /// tab that is no longer listed is removed. Each one is then shown with `show`, with its name as `tab` in
    /// `place`. Without a `screen`, the tabs are on every screen.
    Tabs {
        place: Place,
        tabs: Vec<String>,
    },
    /// What is wrong with an entry's settings, written for the user. The bar shows it under ⚠. An empty list
    /// means that all is well again.
    SettingsProblems {
        instance: String,
        problems: Vec<String>,
    },
    /// Removes the tab and its cards, because there is nothing to show, as when the tray is empty. The next
    /// `show` of the tab brings it back.
    Hide {
        place: Place,
    },
    Open {
        place: Place,
        part: Part,
    },
    Close {
        place: Place,
        /// The card closes because a window is about to take over, so the bar lets go of the keyboard too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        away: bool,
    },
    /// Shows a level that was changed, such as the volume, on the screen for a moment. It is only shown where
    /// the bar can't be seen, for example under a fullscreen window.
    Indicate {
        icon: String,
        /// From 0 to 1. A higher value is shown as full.
        level: f64,
        text: String,
        /// The thing is turned off, such as when the sound is muted. The level is then faint.
        #[serde(default, skip_serializing_if = "is_false")]
        off: bool,
    },
    /// Has a screen reader say that something has changed in the open card, somewhere the keyboard isn't,
    /// such as a new row.
    Announce {
        place: Place,
        text: String,
    },
    /// Shows a few characters on top of everything, as large as fits on the user's screen, such as a
    /// countdown. They stay until the next text comes. An empty text removes them.
    Large {
        text: String,
        /// What a screen reader says instead. It can also be used without any text.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        spoken: String,
    },
    /// Shows small views next to the pill's tab, on the screen that the user is on. The first one is nearest
    /// to the bar. If the pill has no tab there, they are shown in a corner of the screen.
    ///
    /// The list replaces all the popups in the same `group`. The popups wait while a card is open on that
    /// screen.
    Popups {
        place: Place,
        /// The name of the group. Each group is shown in a place of its own.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        group: String,
        /// Shows the popups here instead of at the tab.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spot: Option<PopupSpot>,
        /// Shows the popups on top of fullscreen windows too.
        #[serde(default, skip_serializing_if = "is_false")]
        over: bool,
        /// Whether screenshots and recordings show the popups. With `None`, the user's setting for all popups
        /// decides.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        captured: Option<bool>,
        popups: Vec<Popup>,
        /// Shown after the last popup, to say that there are more.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        more: Option<Node>,
    },
    /// Changes one of the pill's own settings in the user's config.json.
    Set {
        instance: String,
        setting: String,
        value: Json,
    },
    /// Saves one of the pill's own settings in the keyring, and writes "keyring" in config.json. An empty
    /// value removes it.
    Keep {
        request: u64,
        instance: String,
        setting: String,
        value: ElementValue,
    },
    /// Moves the bar to a place that the user chose in the pill's card. The bar only accepts it from a pill
    /// that is told where the bar is, and only right after the user did something in its card.
    SetBarLocation {
        request: u64,
        location: Location,
    },
    Reply {
        request: u64,
        ok: bool,
        text: String,
    },
    Pong {
        request: u64,
    },

    // ── Share: for a pill that receives ──
    /// `info` is what the sender may know about it, such as "Alarm 07:40". With `None`, the pill said no, and
    /// `reason` explains it.
    Receipt {
        request: u64,
        info: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        reason: String,
    },
    ParcelState {
        request: u64,
        state: ParcelState,
    },
    /// The answer. It is null if the pill can't answer the question.
    Answer {
        request: u64,
        answer: Json,
    },
    // ── Share: for a pill that sends ──
    Receivers {
        request: u64,
        #[serde(rename = "type", alias = "kind")]
        kind: String,
    },
    Send {
        request: u64,
        to: String,
        parcel: Parcel,
    },
    Withdraw {
        to: String,
        id: String,
    },
    State {
        request: u64,
        to: String,
        id: String,
    },
    Ask {
        request: u64,
        question: String,
        data: Json,
    },

    Manage {
        request: u64,
        command: String,
        data: Json,
    },
    #[serde(other)]
    Unknown,
}
