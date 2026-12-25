//! The pages for the date and time and for the units, which apply to all pills. Each choice is shown as it
//! would look now. The examples don't change with the time, because an update would close a list that is
//! open.

use crate::{
    BarState,
    elements::{capitalize, column, drop_down, help_text, small_wrapped_text, toggle},
};
use ostrobar_pill::elements::TextField;
use ostrobar_pill::{DateTimeFormat, Texts, Units, now};
use ostrobar_protocol::{message::Surroundings, node::Node};
use serde_json::json;

/// The date formats to choose from. The empty one gives 2026-11-25.
const DATE_FORMATS: [&str; 6] = ["", "dmy", "mdy", "dots", "long", "language"];
/// The choice for a pattern of the user's own.
pub const OWN_PATTERN: &str = "own";
/// The most characters that are kept of a pattern.
const MAX_PATTERN_CHARACTERS: usize = 40;

#[derive(Debug, Default)]
pub struct Dates {
    /// The surroundings without the user's settings, so that they show what the language uses.
    language_surroundings: Surroundings,
    /// Whether "Your own" has been chosen, even if no pattern has been entered yet.
    pub is_own_chosen: bool,
    /// The pattern while it is being typed.
    pub typed_pattern: Option<String>,
}

/// Returns the pattern as it is saved, or None if it is empty.
pub fn clean_pattern(typed_pattern: &str) -> Option<String> {
    let pattern: String = typed_pattern.trim().chars().take(MAX_PATTERN_CHARACTERS).collect();
    Some(pattern).filter(|pattern| !pattern.is_empty())
}

impl Dates {
    pub fn set_surroundings(&mut self, surroundings: &Surroundings) {
        self.language_surroundings = Surroundings {
            date_time: serde_json::Map::new(),
            units: serde_json::Map::new(),
            ..surroundings.clone()
        };
    }

    pub fn reset(&mut self) {
        self.is_own_chosen = false;
        self.typed_pattern = None;
    }

    /// Returns a clock as it would be with this one setting.
    fn clock_with(&self, key: &str, value: &str) -> DateTimeFormat {
        let settings = json!({ "dateTime": { key: value } });
        DateTimeFormat::new(&self.language_surroundings, &settings.as_object().cloned().unwrap_or_default())
    }

    fn format_date(&self, pattern: &str, time: i64) -> String {
        self.clock_with("date", pattern).date_with_year_at(time)
    }

    pub fn dates_page(&self, bar_state: &BarState, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let time = now();
        let language_clock = self.clock_with("", "");

        let clock_option = |value: &'static str, key: &str| {
            (value, texts.t(key, &[("time", self.clock_with("clock", value).time(time).into())]))
        };
        let clock_options = vec![clock_option("24h", "24_hour"), clock_option("12h", "12_hour")];
        let language_value = if language_clock.is_twelve_hour { "12h" } else { "24h" };
        let clock_choice =
            choice_with_default(t("clock"), clock_options, language_value, bar_state, ("dateTime", "clock"));

        // The language's own format is left out if one of the others looks the same.
        let same_format = DATE_FORMATS.iter().find(|format| {
            **format != "language" && self.format_date(format, time) == self.format_date("language", time)
        });
        let presets = DATE_FORMATS.iter().filter(|format| **format != "language" || same_format.is_none());
        let mut options: Vec<_> =
            presets.map(|format| ((*format).to_owned(), self.format_date(format, time))).collect();
        options.push((OWN_PATTERN.into(), capitalize(&t("your_own"))));
        let saved_format = bar_state.member_text("dateTime", "date");
        let preset = match saved_format.as_str() {
            "iso" => Some(""),
            "language" => Some(same_format.copied().unwrap_or("language")),
            other => DATE_FORMATS.iter().find(|format| **format == other).copied(),
        };
        let chosen_format = preset.filter(|_| !self.is_own_chosen).unwrap_or(OWN_PATTERN);
        let mut date_nodes =
            vec![clock_choice, drop_down(t("date"), options, chosen_format, "set:dateTime.date")];
        if chosen_format == OWN_PATTERN {
            let saved_pattern = if preset.is_none() { saved_format } else { String::new() };
            let shown_pattern = self.typed_pattern.as_deref().unwrap_or(&saved_pattern);
            let example =
                clean_pattern(shown_pattern).map(|pattern| format!("→ {}", self.format_date(&pattern, time)));
            let field = TextField {
                label: capitalize(&t("your_own")),
                placeholder: "ddd d MMM yyyy".into(),
                text: saved_pattern,
                action: "pattern".into(),
                edited: Some("typing".into()),
                ..TextField::default()
            };
            date_nodes.push(Node::from(field).id("pattern"));
            date_nodes.push(small_wrapped_text(example.unwrap_or_default(), "textSoft").id("as it looks"));
        }

        let days = [("monday", 1), ("sunday", 0), ("saturday", 6)];
        let language_value =
            days.iter().find(|(_, day)| *day == language_clock.week_start).map_or("monday", |(name, _)| name);
        let days =
            days.iter().map(|(name, day)| (*name, capitalize(&language_clock.weekday_name(*day)))).collect();
        let week_nodes = vec![
            choice_with_default(
                t("week_starts_on"),
                days,
                language_value,
                bar_state,
                ("dateTime", "weekStart"),
            ),
            toggle(
                t("week_numbers_in_the_calendar"),
                bar_state.is_nested_setting_on("dateTime", "weekNumbers"),
                "set:dateTime.weekNumbers",
            ),
        ];
        column(3.0, vec![column(1.0, date_nodes), column(1.0, week_nodes), default_note(texts)])
    }

    /// Builds the page for the units. They too have a usual value that comes from the language's country.
    pub fn units_page(&self, bar_state: &BarState, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let language_units = Units::new(&self.language_surroundings, &serde_json::Map::new());
        let language_value = if language_units.is_fahrenheit { "fahrenheit" } else { "celsius" };
        let temperature_options = vec![("celsius", t("celsius_c")), ("fahrenheit", t("fahrenheit_f"))];
        let temperature = choice_with_default(
            t("temperature"),
            temperature_options,
            language_value,
            bar_state,
            ("units", "temperature"),
        );
        column(3.0, vec![temperature, default_note(texts)])
    }
}

fn default_note(texts: &Texts) -> Node {
    let star = format!("* {}", texts.t("the_default_for_the_chosen_language", &[]));
    column(1.0, vec![help_text(star), help_text(texts.t("a_pill_can_have_its_own", &[]))])
}

/// Builds a choice where the language has a usual value. That option has a star, and choosing it removes the
/// setting from the config.
fn choice_with_default(
    label: String,
    options: Vec<(&str, String)>,
    language_value: &str,
    bar_state: &BarState,
    setting_path: (&str, &str),
) -> Node {
    let (group, key) = setting_path;
    let saved_value = bar_state.member_text(group, key);
    let is_known = saved_value != language_value && options.iter().any(|(value, _)| *value == saved_value);
    let options = options.into_iter().map(|(value, name)| {
        if value == language_value { (String::new(), format!("{name} *")) } else { (value.into(), name) }
    });
    drop_down(
        label,
        options.collect(),
        if is_known { &saved_value } else { "" },
        &format!("set:{group}.{key}"),
    )
}
