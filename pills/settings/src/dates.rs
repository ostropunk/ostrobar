//! The pages for the date and time and for the units, which apply to all pills. Each choice is shown as it
//! would look now. The examples don't change with the time, because an update would close a list that is
//! open.

use crate::{
    Got,
    parts::{capital, choice, column, faint, small, toggle},
};
use ostrobar_pill::{Clock, Units, Words, now};
use ostrobar_protocol::{
    message::Surroundings,
    node::{Kind, Node},
};
use serde_json::json;

/// The date formats to choose from. The empty one gives 2026-11-25.
const PRESETS: [&str; 6] = ["", "dmy", "mdy", "dots", "long", "language"];
/// The choice for a pattern of the user's own.
pub const OWN: &str = "own";
/// The most characters that are kept of a pattern.
const LONGEST: usize = 40;

#[derive(Debug, Default)]
pub struct Dates {
    /// The surroundings without the user's settings, so that they show what the language uses.
    plain: Surroundings,
    /// Whether "Your own" has been chosen, even if no pattern has been entered yet.
    pub own: bool,
    /// The pattern while it is being typed.
    pub typed: Option<String>,
}

/// Returns the pattern as it is saved, or None if it is empty.
pub fn pattern(typed: &str) -> Option<String> {
    let pattern: String = typed.trim().chars().take(LONGEST).collect();
    Some(pattern).filter(|p| !p.is_empty())
}

impl Dates {
    pub fn set(&mut self, surroundings: &Surroundings) {
        self.plain = Surroundings {
            date_time: serde_json::Map::new(),
            units: serde_json::Map::new(),
            ..surroundings.clone()
        };
    }

    pub fn forget(&mut self) {
        self.own = false;
        self.typed = None;
    }

    /// Returns a clock as it would be with this one setting.
    fn with(&self, key: &str, value: &str) -> Clock {
        let own = json!({ "dateTime": { key: value } });
        Clock::new(&self.plain, &own.as_object().cloned().unwrap_or_default())
    }

    fn date(&self, pattern: &str, at: i64) -> String {
        self.with("date", pattern).date(at)
    }

    pub fn page(&self, got: &Got, words: &Words) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let at = now();
        let usual = self.with("", "");

        let face = |value: &'static str, key: &str| {
            (value, words.t(key, &[("time", self.with("clock", value).time(at).into())]))
        };
        let faces = vec![face("24h", "24_hour"), face("12h", "12_hour")];
        let language = if usual.twelve { "12h" } else { "24h" };
        let clock = follows(t("clock"), faces, language, got, ("dateTime", "clock"));

        // The language's own format is left out if one of the others looks the same.
        let like =
            PRESETS.iter().find(|p| **p != "language" && self.date(p, at) == self.date("language", at));
        let presets = PRESETS.iter().filter(|p| **p != "language" || like.is_none());
        let mut options: Vec<_> = presets.map(|p| ((*p).to_owned(), self.date(p, at))).collect();
        options.push((OWN.into(), capital(&t("your_own"))));
        let set = got.text("dateTime", "date");
        let preset = match set.as_str() {
            "iso" => Some(""),
            "language" => Some(like.copied().unwrap_or("language")),
            other => PRESETS.iter().find(|p| **p == other).copied(),
        };
        let chosen = preset.filter(|_| !self.own).unwrap_or(OWN);
        let mut all = vec![clock, choice(t("date"), options, chosen, "set:dateTime.date")];
        if chosen == OWN {
            let kept = if preset.is_none() { set } else { String::new() };
            let shown = self.typed.as_deref().unwrap_or(&kept);
            let shown = pattern(shown).map(|p| format!("→ {}", self.date(&p, at)));
            let field = Kind::TextField {
                label: capital(&t("your_own")),
                placeholder: "ddd d MMM yyyy".into(),
                text: kept,
                action: "pattern".into(),
                edited: Some("typing".into()),
                icon: String::new(),
                picks: None,
                ready: false,
            };
            all.push(Node::from(field).id("pattern"));
            all.push(small(shown.unwrap_or_default(), "textSoft").id("as it looks"));
        }

        let days = [("monday", 1), ("sunday", 0), ("saturday", 6)];
        let language =
            days.iter().find(|(_, day)| *day == usual.week_start).map_or("monday", |(name, _)| name);
        let days = days.iter().map(|(name, day)| (*name, capital(&usual.weekday(*day)))).collect();
        let week = vec![
            follows(t("week_starts_on"), days, language, got, ("dateTime", "weekStart")),
            toggle(
                t("week_numbers_in_the_calendar"),
                got.has("dateTime", "weekNumbers"),
                "set:dateTime.weekNumbers",
            ),
        ];
        column(3.0, vec![column(1.0, all), column(1.0, week), about(words)])
    }

    /// Builds the page for the units. They too have a usual value that comes from the language's country.
    pub fn units(&self, got: &Got, words: &Words) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let usual = Units::new(&self.plain, &serde_json::Map::new());
        let language = if usual.fahrenheit { "fahrenheit" } else { "celsius" };
        let both = vec![("celsius", t("celsius_c")), ("fahrenheit", t("fahrenheit_f"))];
        let temperature = follows(t("temperature"), both, language, got, ("units", "temperature"));
        column(3.0, vec![temperature, about(words)])
    }
}

fn about(words: &Words) -> Node {
    let star = format!("* {}", words.t("the_default_for_the_chosen_language", &[]));
    column(1.0, vec![faint(star), faint(words.t("a_pill_can_have_its_own", &[]))])
}

/// Builds a choice where the language has a usual value. That option has a star, and choosing it removes the
/// setting from the config.
fn follows(label: String, all: Vec<(&str, String)>, language: &str, got: &Got, key: (&str, &str)) -> Node {
    let (group, key) = key;
    let set = got.text(group, key);
    let known = set != language && all.iter().any(|(value, _)| *value == set);
    let options = all.into_iter().map(|(value, name)| {
        if value == language { (String::new(), format!("{name} *")) } else { (value.into(), name) }
    });
    choice(label, options.collect(), if known { &set } else { "" }, &format!("set:{group}.{key}"))
}
