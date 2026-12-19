//! A theme of one's own, from one colour ([`crate::maker`]). It starts from the one that's on. The bar wears it while it's made;
//! what's made is kept as the theme "Current" when the page is left, or by a name.

use crate::{
    Got,
    maker::{self, Checks, Colors, HARMONIES, Hsv, Recipe},
    pages::parts,
    parts::{button, choice, column, faint, field, line, toggle},
};
use ostrobar_pill::{
    Words,
    parts::{aligned, small},
};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, Color},
    message::Value,
    node::{Kind, Node},
};
use serde::Deserialize;
use serde_json::{Value as Json, json};

/// The theme it's kept as without a name.
const CURRENT: &str = "Current";
/// The first colour, among those that are changed.
pub const BASE: &str = "base";
/// Those that can be set by hand.
const SHOWN: [&str; 14] = [
    "bg",
    "text",
    "accent",
    "highlight",
    "error",
    "warning",
    "success",
    "red",
    "orange",
    "yellow",
    "green",
    "aqua",
    "blue",
    "purple",
];
/// The most colourful the slider goes.
const VIVID: f64 = 0.25;
/// The square and the strip beside it.
const SQUARE: f32 = 170.0;
const STRIP: f32 = 20.0;

/// How a theme was made, as its file has it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Made {
    base: String,
    harmony: String,
    set: bool,
    pins: Colors,
}

#[derive(Debug)]
pub struct Editor {
    /// The theme it started from: back to that when it's cancelled.
    before: String,
    /// The one that's on, as far as it has seen to it, and how that was made.
    on: String,
    made: Option<Made>,
    hue: f64,
    chroma: f64,
    lightness: f64,
    harmony: String,
    light: bool,
    set: bool,
    pins: Colors,
    /// The colour whose row is shown.
    editing: String,
    draft: Option<Draft>,
    /// Something's different from what is kept.
    pub changed: bool,
    name: String,
    /// Why it couldn't be kept.
    pub why: String,
}

/// The colour in the picker, until it's set.
#[derive(Debug)]
struct Draft {
    at: Hsv,
    /// As it was typed, when it was.
    color: String,
    moved: bool,
}

/// What's to be done about something that was used.
pub enum Done {
    /// The page is another, and what's worn.
    Shown,
    /// And the keyboard goes there.
    At(String),
    /// From the screen, for that colour.
    Pick(String),
    /// Kept by its name, or without one.
    Keep { named: bool },
    /// As it was: the theme to go back to, if it's another.
    Cancel(Option<String>),
}

impl Editor {
    pub fn new(got: &Got) -> Self {
        let on = got.theme.name.clone();
        let made = got.theme.made.clone().filter(|made| maker::read(&made.base).is_some());
        let accent =
            got.themes.iter().find(|theme| theme.name == on).and_then(|theme| theme.colors.get("accent"));
        let mut new = Self {
            before: on.clone(),
            on,
            made: got.theme.made.clone(),
            hue: 0.0,
            chroma: 0.1,
            lightness: 0.7,
            harmony: HARMONIES[0].into(),
            light: got.theme.light,
            set: false,
            pins: Colors::new(),
            editing: String::new(),
            draft: None,
            changed: false,
            name: String::new(),
            why: String::new(),
        };
        match made {
            Some(made) => {
                new.set_base(&made.base);
                if HARMONIES.contains(&made.harmony.as_str()) {
                    new.harmony = made.harmony;
                }
                (new.set, new.pins) = (made.set, made.pins);
            }
            None => _ = accent.map(|accent| new.set_base(accent)),
        }
        new
    }

    /// Nothing's being made, and another theme is on than the one it started from.
    pub fn is_old(&self, got: &Got) -> bool {
        !self.changed && self.draft.is_none() && (&self.on, &self.made) != (&got.theme.name, &got.theme.made)
    }

    /// It's kept without a name, as that theme. (Cancel still goes back to the one before.)
    pub fn is_kept(&mut self, on: &str) {
        let recipe = self.recipe();
        self.on = on.into();
        self.made =
            Some(Made { base: recipe.base, harmony: recipe.harmony, set: recipe.set, pins: recipe.pins });
    }

    fn set_base(&mut self, hex: &str) -> bool {
        let Some(rgb) = maker::read(hex) else { return false };
        let seen = maker::oklch(rgb);
        (self.lightness, self.chroma) = (seen.l, seen.c);
        // (a grey has no hue: the one before stays)
        if seen.c > 0.005 {
            self.hue = seen.h;
        }
        true
    }

    fn base(&self) -> String {
        maker::color(self.lightness, self.chroma, self.hue)
    }

    fn recipe(&self) -> Recipe {
        let (harmony, pins) = (self.harmony.clone(), self.pins.clone());
        Recipe { base: self.base(), harmony, light: self.light, set: self.set, pins }
    }

    /// With what's in the picker.
    fn shown(&self) -> (Colors, Checks) {
        let mut recipe = self.recipe();
        if let Some(draft) = self.draft.as_ref().filter(|draft| draft.moved) {
            if self.editing == BASE {
                recipe.base.clone_from(&draft.color);
            } else {
                recipe.pins.insert(self.editing.clone(), draft.color.clone());
            }
        }
        maker::make(&recipe)
    }

    /// For the bar to wear; null: the theme that's on.
    pub fn preview(&self) -> Json {
        if self.is_worn() { json!({ "light": self.light, "colors": self.shown().0 }) } else { Json::Null }
    }

    /// To be kept, without what's still in the picker.
    pub fn theme(&self, named: bool) -> Json {
        let recipe = self.recipe();
        let mut made = json!({ "base": recipe.base, "harmony": recipe.harmony });
        if recipe.set {
            made["set"] = true.into();
        }
        if !recipe.pins.is_empty() {
            made["pins"] = json!(recipe.pins);
        }
        let name = if named { &self.name } else { CURRENT };
        json!({ "name": name, "light": recipe.light, "made": made, "colors": maker::make(&recipe).0 })
    }

    /// One of them as it's set now.
    fn now(&self, name: &str) -> String {
        if name == BASE {
            return self.base();
        }
        maker::make(&self.recipe()).0.remove(name).unwrap_or_default()
    }

    fn set_color(&mut self, name: &str, color: &str) -> bool {
        let Some(rgb) = maker::read(color) else { return false };
        if name == BASE {
            self.set_base(color);
        } else {
            self.pins.insert(name.into(), maker::hex(rgb));
        }
        self.touch();
        true
    }

    /// True: the bar's wearing something that isn't kept.
    pub fn is_worn(&self) -> bool {
        self.changed || self.draft.as_ref().is_some_and(|draft| draft.moved)
    }

    fn touch(&mut self) {
        self.changed = true;
        self.why.clear();
    }

    fn pick(&mut self, color: &str) {
        let at = maker::hsv(maker::read(color).unwrap_or_default());
        self.draft = Some(Draft { at, color: color.into(), moved: false });
    }

    /// Typed, or from the screen: into the picker if it's open on that colour, else it's set at once.
    pub fn got_color(&mut self, name: &str, color: &str) {
        let Some(rgb) = maker::read(color) else { return };
        match self.draft.as_mut().filter(|_| self.editing == name) {
            Some(draft) => {
                let (before, at) = (draft.at, maker::hsv(rgb));
                // (a grey has no hue, and black no strength: those before stay)
                draft.at.v = at.v;
                draft.at.s = if at.v > 0.0 { at.s } else { before.s };
                draft.at.h = if at.s > 0.0 { at.h } else { before.h };
                (draft.color, draft.moved) = (maker::hex(rgb), true);
            }
            None => _ = self.set_color(name, color),
        }
    }

    /// `action`: "hue", "pin:error"…
    pub fn act(&mut self, action: &str, value: Option<&Value>) -> Option<Done> {
        let (what, name) = action.split_once(':').unwrap_or((action, ""));
        let number = match value {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        };
        let text = match value {
            Some(Value::Text(text)) => text.as_str(),
            _ => "",
        };
        match what {
            "hue" => self.hue = number?,
            "chroma" => self.chroma = number? / 100.0 * VIVID,
            "lightness" => self.lightness = number? / 100.0,
            "harmony" => self.harmony = text.into(),
            "light" => self.light = text == "true",
            "set" => self.set = matches!(value, Some(Value::Bool(true))),
            "color" => {
                self.got_color(name, text);
                return Some(Done::Shown);
            }
            "row" => {
                let is_open = self.draft.is_some();
                if self.editing != name {
                    self.editing = name.into();
                    if is_open {
                        self.pick(&self.now(name));
                    }
                }
                return Some(Done::Shown);
            }
            "picker" => {
                self.editing = name.into();
                self.pick(&self.now(name));
                return Some(Done::Shown);
            }
            "square" | "strip" => {
                let (x, y) = text.split_once(' ')?;
                let (x, y) = (x.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
                let draft = self.draft.as_mut()?;
                if what == "strip" {
                    // (360 is 0 again)
                    draft.at.h = (y * 360.0).min(359.0);
                } else {
                    (draft.at.s, draft.at.v) = (x, 1.0 - y);
                }
                (draft.color, draft.moved) = (maker::hex(maker::from_hsv(draft.at)), true);
                return Some(Done::Shown);
            }
            "take" | "drop" => {
                let draft = self.draft.take()?;
                let name = self.editing.clone();
                if what == "take" {
                    self.set_color(&name, &draft.color);
                }
                return Some(Done::At(square_id(&name)));
            }
            "unpin" => {
                self.draft = None;
                self.pins.remove(name);
                self.touch();
                return Some(Done::At(square_id(name)));
            }
            "screen" => return Some(Done::Pick(name.into())),
            "name" => {
                self.name = text.trim().into();
                self.why.clear();
                return Some(Done::Shown);
            }
            "save" => return Some(Done::Keep { named: true }),
            "done" => return Some(Done::Keep { named: false }),
            "cancel" => return Some(Done::Cancel((self.before != self.on).then(|| self.before.clone()))),
            _ => return None,
        }
        self.touch();
        Some(Done::Shown)
    }

    /// `can_pick`: there's a program for it.
    pub fn page(&self, words: &Words, can_pick: bool) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let (colors, checks) = self.shown();
        let ends = line(
            1.0,
            vec![button(t("editor_done"), "", "editor:done"), button(t("cancel"), "", "editor:cancel")],
        );

        let mut base = vec![self.row(BASE, words, can_pick)];
        if self.editing == BASE {
            base.extend(self.picker(words));
        }
        base.extend([
            slider(t("editor_hue"), "hue", self.hue, 359.0, format!("{:.0}°", self.hue)),
            percent(words, t("editor_colourfulness"), "chroma", self.chroma / VIVID, 0.0, 100.0),
            percent(words, t("editor_lightness"), "lightness", self.lightness, 30.0, 95.0),
        ]);
        let harmonies = HARMONIES.map(|one| (one.into(), t(&format!("editor_harmony_{one}"))));
        base.push(choice(t("editor_harmony"), harmonies.into(), &self.harmony, "editor:harmony"));
        let variants = vec![("false".into(), t("editor_dark")), ("true".into(), t("editor_light"))];
        base.push(choice(t("variant"), variants, &self.light.to_string(), "editor:light"));

        let set = vec![
            toggle(t("editor_set_palette"), self.set, "editor:set"),
            faint(t("editor_set_palette_note")),
        ];

        let dots = SHOWN.iter().map(|name| self.dot(name, colors.get(*name), words)).collect();
        let dots = Kind::Line { gap: 2.0, align: Align::Start, wrap: true, children: dots };
        let reads = |n: f64| words.number(n, 1).into();
        let readable =
            [("text", reads(checks.text)), ("accent", reads(checks.accent)), ("faint", reads(checks.faint))];
        let apart = t(if checks.ok { "editor_apart_ok" } else { "editor_apart_low" });
        let said = format!("{}  ·  {apart}", words.t("editor_readable", &readable));
        let mut own = vec![
            crate::parts::heading(t("editor_colours")),
            Node::from(dots).id("dots"),
            small(said, if checks.ok { "textDim" } else { "warning" }),
            faint(t("editor_colours_note")),
        ];
        if !self.editing.is_empty() && self.editing != BASE {
            own.push(self.row(&self.editing, words, can_pick));
            own.extend(self.picker(words));
        }

        let typed = Kind::TextField {
            label: t("editor_name"),
            placeholder: t("editor_name_placeholder"),
            text: String::new(),
            action: "editor:name".into(),
            // (the button that uses it is the next thing pressed)
            edited: Some("editor:name".into()),
            icon: String::new(),
            picks: None,
            ready: false,
        };
        // (another theme: an empty field)
        let mut keep = vec![Node::from(typed).id(format!("editor:name {}", self.before))];
        if self.changed && !self.name.is_empty() {
            keep.push(button(t("editor_save"), "", "editor:save").id("editor:save"));
        }
        if !self.why.is_empty() {
            let why = match self.why.as_str() {
                "name" => t("editor_why_name"),
                "builtin" => t("editor_why_builtin"),
                other => other.into(),
            };
            keep.push(small(why, "error"));
        }
        parts(vec![vec![ends], base, set, own, keep])
    }

    /// A colour as it is: written, picked from the screen, or in the picker.
    fn row(&self, name: &str, words: &Words, can_pick: bool) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let called = called(name, words);
        let draft = self.draft.as_ref().filter(|_| self.editing == name);
        let color = draft.map_or_else(|| self.now(name), |draft| draft.color.clone());
        let square = Kind::Press {
            action: format!("editor:picker:{name}"),
            aside: None,
            child: Box::new(patch(&color, (44.0, 22.0), draft.is_some())),
        };
        let square =
            Node::from(square).spoken(format!("{called}: {}", t("editor_picker"))).id(square_id(name));
        let all =
            vec![field(called.clone(), String::new(), color, &format!("editor:color:{name}")).grow(), square];
        let one = |key: &str, action: &str| {
            let action = format!("editor:{action}:{name}");
            button(t(key), "", &action).spoken(format!("{called}: {}", t(key))).id(action)
        };
        let mut ways = Vec::new();
        if can_pick {
            ways.push(one("editor_pick_from_the_screen", "screen"));
        }
        if self.pins.contains_key(name) {
            ways.push(one("editor_worked_out", "unpin"));
        }
        let ways = Kind::Line { gap: 1.0, align: Align::Start, wrap: true, children: ways };
        column(1.0, vec![line(1.0, all), ways.into()]).id(format!("row {name}"))
    }

    /// One of the theme's colours, with its name under it; ringed when it's set by hand.
    fn dot(&self, name: &str, color: Option<&String>, words: &Words) -> Node {
        let (called, is_set) = (called(name, words), self.pins.contains_key(name));
        let ring = if is_set { ("text", 3.0) } else { ("border", 1.0) };
        let fill = Fill::Color(Color::Data { data: color.cloned().unwrap_or_default() });
        let paint = Paint {
            fill: Some(fill),
            stroke: Some(Color::theme(ring.0)),
            stroke_width: Some(ring.1),
            opacity: None,
        };
        let dot = Shape::Circle { x: 11.0, y: 11.0, radius: 9.0, paint };
        let dot = Kind::Drawing { width: 22.0, height: 22.0, shapes: vec![dot], areas: Vec::new() };
        let dot = line(0.0, vec![Node::from(dot).spoken("")]);
        let under = small(called.clone(), if self.editing == name { "accent" } else { "textDim" });
        let action = format!("editor:row:{name}");
        let said = if is_set { format!("{called}, {}", words.t("editor_by_hand", &[])) } else { called };
        let child = Box::new(aligned(0.5, Align::Center, vec![dot, under]));
        Node::from(Kind::Press { action: action.clone(), aside: None, child }).spoken(said).id(action)
    }

    /// As drawing programs have it: a square of one hue, and a strip with them all.
    fn picker(&self, words: &Words) -> Option<Node> {
        let draft = self.draft.as_ref()?;
        let t = |key: &str| words.t(key, &[]);
        let (called, Hsv { h, s, v }) = (called(&self.editing, words), draft.at);
        let data = |hex: &str| Color::Data { data: hex.into() };
        let full = maker::from_hsv(Hsv { h, s: 1.0, v: 1.0 });
        let filled = |(width, height): (f32, f32), colors: Vec<Color>, opacity: Option<f32>, to: [f32; 2]| {
            let fill = Some(Fill::Gradient { colors, from: [0.0, 0.0], to });
            let paint = Paint { fill, opacity, ..Paint::default() };
            Shape::Rect { x: 0.0, y: 0.0, width, height, radius: 0.0, paint }
        };
        let all = (SQUARE, SQUARE);
        let across = filled(all, vec![data("#ffffff"), data(&maker::hex(full))], None, [SQUARE, 0.0]);
        let down = filled(all, vec![Color::theme("clear"), data("#000000")], None, [0.0, SQUARE]);
        let word = t(&format!("colour.{}", maker::name(maker::read(&draft.color).unwrap_or_default())));
        let square = Kind::Pad {
            width: SQUARE,
            height: SQUARE,
            shapes: vec![across, down],
            x: Some(s as f32),
            y: Some(1.0 - v as f32),
            step: 0.02,
            action: "editor:square".into(),
        };
        let square = Node::from(square)
            .spoken(format!("{called}: {}: {word}, {}", t("editor_picker"), draft.color))
            .id("editor:square");
        let hues = ["#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ff0000"];
        let hues = filled((STRIP, SQUARE), hues.map(data).into(), None, [0.0, SQUARE]);
        let strip = Kind::Pad {
            width: STRIP,
            height: SQUARE,
            shapes: vec![hues],
            x: None,
            y: Some((h / 360.0) as f32),
            step: 5.0 / 360.0,
            action: "editor:strip".into(),
        };
        let hue = t(&format!("colour.{}", maker::hue_name(maker::oklch(full))));
        let strip = Node::from(strip)
            .spoken(format!("{called}: {}: {hue}, {h:.0}°", t("editor_hue")))
            .id("editor:strip");
        let one =
            |key: &str, action: &str| button(t(key), "", action).spoken(format!("{called}: {}", t(key)));
        let set = Kind::Button {
            label: t("editor_set"),
            icon: String::new(),
            action: "editor:take".into(),
            accent: true,
            listens: String::new(),
        };
        let set = Node::from(set).spoken(format!("{called}: {}", t("editor_set")));
        let before = self.now(&self.editing);
        let beside = column(
            2.0,
            vec![
                line(
                    0.5,
                    vec![patch(&before, (48.0, 24.0), false), patch(&draft.color, (48.0, 24.0), false)],
                ),
                small(word, "text"),
                line(1.0, vec![set, one("cancel", "editor:drop")]),
            ],
        );
        let child = Box::new(line(4.0, vec![square, strip, beside.grow()]));
        Some(Node::from(Kind::Frame { color: None, padding: 3.0, child }).id("picker"))
    }
}

fn square_id(name: &str) -> String {
    format!("square {name}")
}

/// What the colour is called.
fn called(name: &str, words: &Words) -> String {
    if name == BASE { words.t("editor_colour", &[]) } else { words.t(&format!("editor_c_{name}"), &[]) }
}

fn patch(color: &str, (width, height): (f32, f32), on: bool) -> Node {
    let (edge, wide) = if on { ("accent", 2.0) } else { ("border", 1.0) };
    let paint = Paint {
        fill: Some(Fill::Color(Color::Data { data: color.into() })),
        stroke: Some(Color::theme(edge)),
        stroke_width: Some(wide),
        opacity: None,
    };
    let (x, y) = (wide / 2.0, wide / 2.0);
    let shape = Shape::Rect { x, y, width: width - wide, height: height - wide, radius: 5.0, paint };
    Node::from(Kind::Drawing { width, height, shapes: vec![shape], areas: Vec::new() }).spoken("")
}

fn slider(label: String, what: &str, value: f64, max: f64, said: String) -> Node {
    between(label, what, value, (0.0, max), said)
}

fn percent(words: &Words, label: String, what: &str, share: f64, min: f64, max: f64) -> Node {
    let value = (share * 100.0).round();
    between(label, what, value, (min, max), words.t("percent", &[("n", words.number(value, 0).into())]))
}

fn between(label: String, what: &str, value: f64, (min, max): (f64, f64), said: String) -> Node {
    let action = format!("editor:{what}");
    let slider = Kind::Slider {
        label,
        value: value.clamp(min, max).round(),
        min,
        max,
        step: 1.0,
        text: Some(said),
        color: None,
        live: true,
        action: action.clone(),
    };
    Node::from(slider).id(action)
}
