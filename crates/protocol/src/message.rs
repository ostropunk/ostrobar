//! The messages. `request` is a number the asking side makes up; the answer carries it back.

use crate::{
    node::{Node, is_false},
    view::{Part, View},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::{collections::BTreeMap, fmt};

/// Which of the pill's places something is about. A pill is one process, however many screens it's on.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// Which of its entries in config.json (a pill may be there twice, with different settings).
    pub instance: String,
    /// The screen. From the pill, none means every screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// Which of its tabs, for a pill that has several ([`FromPill::Tabs`]): each with its own card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
}

impl Place {
    /// An entry's, on every screen.
    pub fn of(instance: impl Into<String>) -> Self {
        Self { instance: instance.into(), screen: None, tab: None }
    }
}

/// One of a pill's [`FromPill::Popups`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Popup {
    pub id: String,
    /// With `focus`: it has the keyboard, for a field to write in, until the user goes elsewhere (its `back` is sent then).
    pub view: View,
    /// How long it stays: [`ToPill::PopupGone`] says when that's passed. Not counted while the pointer is on it, or it
    /// waits. None: until the pill takes it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// It matters more than others: it's seen on it, and a screen reader says it at once.
    #[serde(default, skip_serializing_if = "is_false")]
    pub urgent: bool,
    /// A screen reader doesn't say its `name` as it comes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub silent: bool,
}

/// A place on a screen, from one of its corners.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Spot {
    /// None, or one that isn't there: the one the user is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    #[serde(default)]
    pub corner: Corner,
    /// In pixels; none: the theme's margin.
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

/// What an element was set to.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
    Secret { secret: String },
}

/// Never shows a secret, so one can't reach a log by way of `{:?}`.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(b) => b.fmt(f),
            Self::Number(n) => n.fmt(f),
            Self::Text(t) => t.fmt(f),
            Self::Secret { .. } => f.write_str("(secret)"),
        }
    }
}

/// Where the user is, or lives: the config's, or the keyring's.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    #[serde(default)]
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// It's where the user lives. The name is the word for that then, never the address.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
}

/// Never shows it, as with a secret.
impl fmt::Debug for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(a place)")
    }
}

/// The result of `move` and `keep`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kept {
    /// Done, kept in the keyring.
    Keyring,
    /// Done, kept as text in config.json: there's no keyring.
    Config,
    /// Not done: the keyring wasn't unlocked.
    Locked,
    /// Not done: the keyring in use isn't running.
    Away,
    /// Not done: the pill may not, or the value isn't valid.
    Refused,
    /// Not done: it couldn't be written.
    #[serde(other)]
    Failed,
}

/// What a pill needs to know to say things the user's way.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Surroundings {
    pub language: String,
    /// "sv_SE": how that language writes times and dates.
    #[serde(default)]
    pub locale: String,
    /// config.json's "dateTime" and "units", worked out: "24h", a date's pattern, "monday", "celsius". Never empty.
    pub date_time: Map<String, Json>,
    pub units: Map<String, Json>,
    pub theme: String,
    pub light: bool,
    pub reduce_motion: bool,
    /// The theme's colours as #rrggbb, for a pill that draws its own pixels.
    pub colors: BTreeMap<String, String>,
    /// The pill's own keys, by action: the user's, else its "keys".
    #[serde(default)]
    pub keys: BTreeMap<String, Vec<String>>,
    /// It isn't on a bar: it's kept for what it does without that ("services" in config.json).
    #[serde(default, skip_serializing_if = "is_false")]
    pub service: bool,
    /// A screen reader runs. What's shown is the same: only what moves by itself may wait for the user.
    #[serde(default, skip_serializing_if = "is_false")]
    pub screen_reader: bool,
    /// The mode the bar is in ("modes" in config.json).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<BarMode>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BarMode {
    pub name: String,
    /// All its entry says: what's for a pill to heed is there too.
    pub says: Map<String, Json>,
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
    /// A standard format: "geo", "text/calendar", "text/uri-list"…
    #[serde(rename = "type")]
    pub kind: String,
    pub data: String,
    #[serde(default)]
    pub label: String,
    /// What the thing is to its sender, the same each time: sent again it's updated, not doubled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Something a pill takes from others, or answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receiver {
    /// "<pill>.<what>": "clock.alarm".
    pub id: String,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub questions: Vec<String>,
    pub label: String,
    #[serde(default)]
    pub icon: String,
    /// It only shows what it gets: something from outside may go there unasked.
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
    /// The first message. The pill answers with its own hello.
    Hello {
        api: u32,
        pill: String,
        /// Each entry in config.json, with its settings (the defaults filled in).
        instances: BTreeMap<String, Map<String, Json>>,
        surroundings: Surroundings,
        /// Its own folder for what it keeps.
        state_dir: String,
    },
    Settings {
        instances: BTreeMap<String, Map<String, Json>>,
    },
    Surroundings {
        surroundings: Surroundings,
    },
    /// To one that manages the bar: the user wants to change these settings.
    ShowSettings {
        pill: String,
        instance: String,
    },
    /// Where the bar is, to a pill whose hello says it needs to know, when that's known and when it's another. None:
    /// it can't be told (the keyring wasn't unlocked).
    Location {
        location: Option<Location>,
    },
    /// The result of its `move` or `keep`. The new location or settings are sent first.
    Kept {
        request: u64,
        outcome: Kept,
    },
    /// On show somewhere, or nowhere: nothing needs polling for then.
    Seen {
        seen: bool,
    },
    /// The pointer or keyboard has come to the tab: a card may open in a moment.
    Prepare {
        place: Place,
    },
    Opened {
        place: Place,
        part: Part,
        /// How many rows of text there's room for on that screen, in a panel.
        #[serde(default)]
        rows: u16,
    },
    Closed {
        place: Place,
        /// By a click on its tab, not by one elsewhere, Esc or another card.
        #[serde(default, skip_serializing_if = "is_false")]
        by_tab: bool,
    },
    Action {
        place: Place,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
    },
    /// A click on the tab that doesn't open or close a card.
    Click {
        place: Place,
        button: PointerButton,
    },
    /// One of the pill's own keys (its "keys"), by the action's name.
    Key {
        place: Place,
        action: String,
        /// The `id` of the part the keyboard is on (the nearest around it that has one).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<String>,
    },
    /// A popup has been there for its time.
    PopupGone {
        place: Place,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        group: String,
        id: String,
    },
    /// A command from outside (`ostrobar call weather refresh`).
    Call {
        request: u64,
        command: String,
        args: Vec<String>,
    },
    /// Answered with a pong, or the pill counts as hung.
    Ping {
        request: u64,
    },

    // Share, as a receiver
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
    // Share, as a sender
    Targets {
        request: u64,
        targets: Vec<Receiver>,
    },
    /// `id` is none when it wasn't taken, or its receiver stopped answering.
    Sent {
        request: u64,
        id: Option<String>,
        info: String,
    },
    State {
        request: u64,
        state: ParcelState,
    },
    /// One answer; `last` when no more will come.
    Answer {
        request: u64,
        by: Option<Receiver>,
        answer: Json,
        last: bool,
    },

    /// The user wants nothing kept about them: what the pill's `<Name>Config.json` says it `"keeps"` is to go.
    Forget,
    /// To a pill that manages the bar: something `manage` gives may be another now.
    Changed,
    /// What `manage` gave, or why not.
    Managed {
        request: u64,
        result: Result<Json, String>,
    },
    /// The bar is closing, or the pill was taken off it. It then gets a moment to end by itself.
    Bye,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "msg", rename_all = "camelCase", rename_all_fields = "camelCase")]
// (a message lives only while it's read or written: its size doesn't matter)
#[allow(clippy::large_enum_variant)]
pub enum FromPill {
    Hello {
        api: u32,
        /// Its commands from outside.
        #[serde(default)]
        commands: Vec<String>,
        #[serde(default)]
        receivers: Vec<Receiver>,
        /// Changes the bar itself (`manage`). Said here so the user can be told; not a lock.
        #[serde(default, skip_serializing_if = "is_false")]
        manages: bool,
        /// What of the user's it needs to be told: "location". The bar tells nobody else, and knows who's
        /// told, so the user can be shown it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        needs: Vec<String>,
    },
    Show {
        place: Place,
        part: Part,
        view: View,
    },
    /// Only what changed: each node takes the place of the one with its id.
    Update {
        place: Place,
        part: Part,
        nodes: Vec<Node>,
    },
    /// Its tabs, for an entry that has several (a workspace each), in their order; each is shown with `show` and
    /// a `place` with its `tab`. Those left out go. Without a `screen`: on every screen.
    Tabs {
        place: Place,
        tabs: Vec<String>,
    },
    /// What's wrong with an entry's settings, in the pill's own words: it's said on the bar's ⚠. Empty: nothing any more.
    Wrong {
        instance: String,
        says: Vec<String>,
    },
    /// Nothing to show: the tab goes with its cards (an empty tray). Back with the next `show` of its tab.
    Hide {
        place: Place,
    },
    Open {
        place: Place,
        part: Part,
    },
    Close {
        place: Place,
        /// For a window that comes or is gone to: the bar lets the keyboard go too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        away: bool,
    },
    /// A level that was changed (the volume), for where the bar can't be seen, as under a fullscreen window: it's shown
    /// on the screen for a moment. Where the bar is seen, nothing is.
    Indicate {
        icon: String,
        /// 0 to 1; more is shown as full.
        level: f64,
        text: String,
        /// It's off (muted): shown faint.
        #[serde(default, skip_serializing_if = "is_false")]
        off: bool,
    },
    /// Something on its open card that the keyboard isn't on has changed (a new row): a screen reader says it.
    Announce {
        place: Place,
        text: String,
    },
    /// A few characters, as large as the screen the user is on lets, over everything: a countdown. It stays until
    /// another comes; empty: it goes.
    Large {
        text: String,
        /// What a screen reader says with it, or without any text.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        spoken: String,
    },
    /// Small views under its tab (beside it, on a side bar) on the screen the user is on, the first nearest the bar; in
    /// a corner of the screen when it has no tab there. All there are of that `group`: those left out go. They wait
    /// while a card is open there.
    Popups {
        place: Place,
        /// Those of another group are in a place of their own.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        group: String,
        /// Not at its tab but here.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spot: Option<Spot>,
        /// Over a fullscreen window too.
        #[serde(default, skip_serializing_if = "is_false")]
        over: bool,
        /// Whether screenshots and recordings show them; none: as the user has it for all.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        captured: Option<bool>,
        popups: Vec<Popup>,
        /// After the last: that there are more.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        more: Option<Node>,
    },
    /// Its own setting, kept in the user's config.json.
    Set {
        instance: String,
        setting: String,
        value: Json,
    },
    /// Its own setting, kept in the keyring; config.json then says "keyring". An empty one is removed.
    Keep {
        request: u64,
        instance: String,
        setting: String,
        value: Value,
    },
    /// The user chose another place for the bar in this pill's card. Only from a pill that's told where the bar is, and
    /// right after the user did something in its card.
    Move {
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

    // Share, as a receiver
    /// `info`: what the sender may tell ("Alarm 07:40"); none: not taken, `why` says it.
    Receipt {
        request: u64,
        info: Option<String>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        why: String,
    },
    ParcelState {
        request: u64,
        state: ParcelState,
    },
    /// null: not a question it can answer.
    Answer {
        request: u64,
        answer: Json,
    },
    // Share, as a sender
    Targets {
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
