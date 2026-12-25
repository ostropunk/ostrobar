//! The page with the automations: a form for each, which shows only what applies, with one setting per row.
//! Anything else that is written by hand in an automation stays as it is.

use crate::{
    BarState,
    elements::{
        bold_accent, button, capitalize, chip, column, drop_down, field, heading, help_text, line,
        small_wrapped_text, toggle,
    },
    pages::{automations_switch, group_by_scheme, variant_id},
};
use jiff::civil::Date;
use ostrobar_pill::{DateTimeFormat, Texts};
use ostrobar_protocol::{
    look::Align,
    node::{Kind, Node},
};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

type Object = Map<String, Json>;

const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// The kinds of weather as they are written in the config, each with the key of its name.
const WEATHERS: [(&str, &str); 8] = [
    ("clear", "clear_sky"),
    ("partly", "partly_cloudy"),
    ("cloudy", "cloudy"),
    ("fog", "fog"),
    ("rain", "rain"),
    ("sleet", "sleet"),
    ("snow", "snow"),
    ("thunder", "thunder"),
];
/// The values that are filled in when something is turned on.
const DEFAULT_START: &str = "18:00";
const DEFAULT_TIMES: (&str, &str) = ("22:00", "07:00");
const DEFAULT_KELVIN: u32 = 3500;
/// The colour temperature that is shown for `"nightLight": true`, in kelvin.
const KELVIN_FOR_TRUE: &str = "4000";
/// The longest time before or after sunrise or sunset, in minutes.
const MAX_SUN_OFFSET_MINUTES: i32 = 12 * 60;
const DAY_MINUTES: i32 = 24 * 60;

/// What the user has entered in the form that isn't in the config, either because it isn't complete or
/// because it isn't valid. The keys are "INDEX:KEY", with the index of the automation.
#[derive(Debug, Default)]
pub struct Draft {
    /// The settings that are turned on but still have no value.
    enabled_settings: BTreeSet<String>,
    /// Whether a time is before sunrise or sunset, chosen when no length of time has been entered yet.
    is_before_sun: BTreeMap<String, bool>,
    /// The field whose last input wasn't valid.
    invalid_field: Option<String>,
}

/// The result of an action.
#[derive(Debug, PartialEq)]
pub enum ActionResult {
    /// The list of automations has changed and has to be written to the config.
    Changed,
    /// Only the form has changed.
    OnlyFormChanged,
}

// ── a start or an end ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeBase {
    Clock,
    Sunrise,
    Sunset,
}

/// A start or an end, written as "07:30" or "sunset-00:30". `minutes` counts from midnight, or from sunrise
/// or sunset, and is negative before those.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AutomationTime {
    base: TimeBase,
    minutes: i32,
}

impl AutomationTime {
    fn read(value: Option<&Json>) -> Option<Self> {
        let text: String = value?.as_str()?.split_whitespace().collect();
        let (base, offset) = match text.find(['+', '-']) {
            Some(index) => {
                let offset = parse_minutes(&text[index + 1..])?;
                (&text[..index], if text[index..].starts_with('-') { -offset } else { offset })
            }
            None => (text.as_str(), 0),
        };
        match base {
            "sunrise" => Some(Self { base: TimeBase::Sunrise, minutes: offset }),
            "sunset" => Some(Self { base: TimeBase::Sunset, minutes: offset }),
            clock => {
                let minutes =
                    parse_minutes(clock).filter(|minutes| clock.contains(':') && *minutes < DAY_MINUTES)?;
                Some(Self { base: TimeBase::Clock, minutes: (minutes + offset).rem_euclid(DAY_MINUTES) })
            }
        }
    }

    fn to_text(self) -> String {
        let name = match self.base {
            TimeBase::Clock => return format_minutes(self.minutes),
            TimeBase::Sunrise => "sunrise",
            TimeBase::Sunset => "sunset",
        };
        match self.minutes {
            0 => name.into(),
            offset => format!("{name}{}{}", if offset < 0 { '-' } else { '+' }, format_minutes(offset.abs())),
        }
    }
}

fn format_minutes(minutes: i32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Reads a length of time such as "1:30", "90", "90m" or "1h", in minutes.
fn parse_minutes(text: &str) -> Option<i32> {
    let read_number = |text: &str| {
        let is_valid = (1..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<i32>().ok().filter(|_| is_valid)
    };
    if let Some((hours, minutes)) = text.split_once(':') {
        let minutes = read_number(minutes).filter(|value| minutes.len() == 2 && *value < 60)?;
        return Some(read_number(hours)? * 60 + minutes);
    }
    match text.strip_suffix('h') {
        Some(hours) => Some(read_number(hours)? * 60),
        None => read_number(text.strip_suffix('m').unwrap_or(text)),
    }
}

/// Returns the choice in the form that matches the start and the end of an automation.
fn time_choice(automation: &Object) -> &'static str {
    if !automation.contains_key("from") && !automation.contains_key("to") {
        return "all";
    }
    let time_base = |key| AutomationTime::read(automation.get(key)).map(|time| time.base);
    match (time_base("from"), time_base("to")) {
        (Some(TimeBase::Sunrise), Some(TimeBase::Sunset)) => "light",
        (Some(TimeBase::Sunset), Some(TimeBase::Sunrise)) => "dark",
        (Some(TimeBase::Clock), Some(TimeBase::Clock)) => "time",
        // For example, one end follows the sun and the other the clock. This has been written by hand.
        _ => "mixed",
    }
}

// ── reading one ──

fn text_value<'a>(automation: &'a Object, key: &str) -> &'a str {
    automation.get(key).and_then(Json::as_str).unwrap_or_default()
}

/// Reads a value that is either a word or a list of words.
fn read_words(value: Option<&Json>) -> Vec<String> {
    let Some(value) = value else { return Vec::new() };
    let values = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
    values.iter().filter_map(Json::as_str).map(Into::into).collect()
}

/// Returns the value to write for a list of words: null for none, which removes the setting, and just the
/// word if there is only one.
fn words_to_json(mut words: Vec<String>) -> Json {
    match words.len() {
        0 => Json::Null,
        1 => json!(words.remove(0)),
        _ => json!(words),
    }
}

fn toggle_word(mut words: Vec<String>, word: &str) -> Vec<String> {
    let old_count = words.len();
    words.retain(|other| other != word);
    if words.len() == old_count {
        words.push(word.into());
    }
    words
}

fn set_value(object: &mut Object, key: &str, value: Json) {
    if value.is_null() || value == "" {
        object.shift_remove(key);
    } else {
        object.insert(key.into(), value);
    }
}

fn repeat_settings(automation: &Object) -> Object {
    automation.get("repeat").and_then(Json::as_object).cloned().unwrap_or_default()
}

fn repeat_unit(repeat: &Object) -> &str {
    Some(text_value(repeat, "every")).filter(|every| !every.is_empty()).unwrap_or("day")
}

fn read_date(repeat: &Object, key: &str) -> Option<Date> {
    text_value(repeat, key).trim().parse().ok()
}

fn weekday_key(date: Date) -> &'static str {
    WEEKDAYS[date.weekday().to_monday_zero_offset() as usize]
}

/// Returns the days of a weekly automation as in `WEEKDAYS`. They are the days in the config, which may be
/// written out like "Monday", or otherwise the weekday of its start date.
fn repeat_days(repeat: &Object) -> Vec<String> {
    match repeat.get("days") {
        Some(days) => {
            let shorten = |day: String| day.to_lowercase().chars().take(3).collect();
            read_words(Some(days)).into_iter().map(shorten).collect()
        }
        None => read_date(repeat, "start").map(|start| weekday_key(start).into()).into_iter().collect(),
    }
}

/// Returns the first and the last day of a yearly automation, as "MM-DD".
fn yearly_range(repeat: &Object) -> Option<[String; 2]> {
    repeat.get("between").map(|days| read_words(Some(days)))?.try_into().ok()
}

/// Returns the automation that is added when the user asks for a new one.
fn new_automation() -> Json {
    json!({ "from": "sunset", "to": "sunrise", "variant": "dark" })
}

// ── changing ──

/// Carries out an action from the page: "add", or "INDEX:KEY" with the value that was chosen or typed. A
/// value that isn't valid leaves the automation as it was, and the form says so. Returns None if there is no
/// such automation.
pub fn handle_action(
    automations: &mut Vec<Json>,
    action: &str,
    value: &Json,
    draft: &mut Draft,
    bar_state: &BarState,
) -> Option<ActionResult> {
    draft.invalid_field = None;
    if action == "add" {
        automations.push(new_automation());
        return Some(ActionResult::Changed);
    }
    let (index, key) = action.split_once(':')?;
    let index: usize = index.parse().ok().filter(|index| *index < automations.len())?;
    match key {
        "up" | "down" | "remove" => {
            // The draft refers to the automations by index, and the indexes no longer match.
            *draft = Draft::default();
            match key {
                "up" if index > 0 => automations.swap(index, index - 1),
                "down" if index + 1 < automations.len() => automations.swap(index, index + 1),
                "remove" => _ = automations.remove(index),
                _ => return Some(ActionResult::OnlyFormChanged),
            }
            return Some(ActionResult::Changed);
        }
        _ => {}
    }
    let old_automation = automations[index].clone();
    let result = change_setting(automations[index].as_object_mut()?, action, key, value, draft, bar_state);
    if result.is_none() {
        automations[index] = old_automation;
        draft.invalid_field = Some(action.into());
        return Some(ActionResult::OnlyFormChanged);
    }
    Some(if automations[index] == old_automation {
        ActionResult::OnlyFormChanged
    } else {
        ActionResult::Changed
    })
}

fn change_setting(
    automation: &mut Object,
    action: &str,
    key: &str,
    value: &Json,
    draft: &mut Draft,
    bar_state: &BarState,
) -> Option<()> {
    let input = value.as_str().unwrap_or_default().trim();
    let is_on = value == true;
    let (setting, part) = key.split_once('.').unwrap_or((key, ""));
    match (setting, part) {
        ("when", _) => {
            let (from, to) = match input {
                "light" => (json!("sunrise"), json!("sunset")),
                "dark" => (json!("sunset"), json!("sunrise")),
                "time" => (json!(DEFAULT_TIMES.0), json!(DEFAULT_TIMES.1)),
                "all" => (Json::Null, Json::Null),
                _ => return Some(()),
            };
            set_value(automation, "from", from);
            set_value(automation, "to", to);
        }
        ("from" | "to", _) => {
            let time_id = action.split_once('.').map_or(action, |(time_id, _)| time_id);
            let time = changed_time(
                AutomationTime::read(automation.get(setting)),
                time_id,
                setting,
                part,
                value,
                draft,
            )?;
            if let Some(time) = time {
                set_value(automation, setting, json!(time.to_text()));
            }
        }
        ("repeat", _) => change_repeat(automation, part, input)?,
        ("weather", _) => {
            let weather_kinds = toggle_word(read_words(automation.get("weather")), part);
            set_value(automation, "weather", words_to_json(weather_kinds));
        }
        ("temperature", _) => {
            let mut bounds = automation.get(setting).and_then(Json::as_object).cloned().unwrap_or_default();
            set_value(&mut bounds, part, parse_number(input)?);
            set_value(automation, setting, if bounds.is_empty() { Json::Null } else { Json::Object(bounds) });
        }
        ("app", _) => {
            let apps = input.split(',').map(str::trim).filter(|app| !app.is_empty());
            set_value(automation, "app", words_to_json(apps.map(Into::into).collect()));
        }
        ("theme", "") => set_theme(automation, "", if is_on { "dark" } else { "" }),
        ("theme", "scheme") => {
            let is_light = is_light(automation, bar_state);
            set_theme(automation, input, &closest_variant(bar_state, input, is_light));
        }
        ("theme", _) => {
            let scheme = text_value(automation, "theme").split('/').next().unwrap_or_default().to_owned();
            set_theme(automation, &scheme, input);
        }
        ("nightLight", "") => {
            set_value(automation, setting, if is_on { json!(DEFAULT_KELVIN) } else { Json::Null })
        }
        ("nightLight", _) => {
            set_value(automation, setting, json!(input.parse::<u32>().ok().filter(|kelvin| *kelvin > 0)?))
        }
        ("wallpaper" | "launch", "") => {
            if is_on {
                draft.enabled_settings.insert(action.into());
                return Some(());
            }
            draft.enabled_settings.remove(action);
            set_value(automation, setting, Json::Null);
            if setting == "launch" {
                set_value(automation, "close", Json::Null);
            }
        }
        ("wallpaper" | "launch", _) => set_value(automation, setting, json!(input)),
        ("doNotDisturb" | "close", _) => {
            set_value(automation, setting, if is_on { json!(true) } else { Json::Null })
        }
        ("mode", "") => {
            let first_mode = bar_state.mode_names().into_iter().next().filter(|_| is_on);
            set_value(automation, setting, json!(first_mode));
        }
        ("mode", _) => set_value(automation, setting, json!(input)),
        _ => {}
    }
    Some(())
}

/// Returns the new time for a start or an end. Returns None if the input isn't valid, and `Some(None)` if
/// there is nothing to write yet.
fn changed_time(
    current_time: Option<AutomationTime>,
    time_id: &str,
    end_key: &str,
    part: &str,
    value: &Json,
    draft: &mut Draft,
) -> Option<Option<AutomationTime>> {
    let input = value.as_str().unwrap_or_default().trim();
    let offset = current_time.filter(|time| time.base != TimeBase::Clock).map_or(0, |time| time.minutes);
    let time = match part {
        "" => AutomationTime { base: TimeBase::Clock, minutes: value.as_f64()? as i32 },
        "at" => {
            let base = match input {
                "sunrise" => TimeBase::Sunrise,
                "sunset" => TimeBase::Sunset,
                _ => {
                    let default_time = json!(if end_key == "from" { DEFAULT_START } else { DEFAULT_TIMES.1 });
                    return Some(AutomationTime::read(Some(&default_time)));
                }
            };
            AutomationTime { base, minutes: offset }
        }
        "before" => {
            let is_before = input == "true";
            draft.is_before_sun.insert(time_id.into(), is_before);
            let current_time = current_time.filter(|_| offset != 0);
            return Some(
                current_time
                    .map(|time| AutomationTime { minutes: signed_offset(offset.abs(), is_before), ..time }),
            );
        }
        _ => {
            let new_offset = if input.is_empty() {
                0
            } else {
                parse_minutes(input).filter(|new_offset| *new_offset <= MAX_SUN_OFFSET_MINUTES)?
            };
            let is_before = draft.is_before_sun.get(time_id).copied().unwrap_or(offset < 0);
            AutomationTime { minutes: signed_offset(new_offset, is_before), ..current_time? }
        }
    };
    Some(Some(time))
}

fn signed_offset(offset: i32, is_before: bool) -> i32 {
    if is_before { -offset } else { offset }
}

/// Reads a number such as "-3" or "−3,5". An empty text gives null. Returns None if it isn't a number.
fn parse_number(input: &str) -> Option<Json> {
    if input.is_empty() {
        return Some(Json::Null);
    }
    let number: f64 = input.replace('−', "-").replace(',', ".").parse().ok()?;
    number.is_finite().then(|| if number.fract() == 0.0 { json!(number as i64) } else { json!(number) })
}

fn change_repeat(automation: &mut Object, part: &str, input: &str) -> Option<()> {
    change_repeat_from(automation, part, input, ostrobar_pill::date_of(ostrobar_pill::now()))
}

fn change_repeat_from(automation: &mut Object, part: &str, input: &str, today: Date) -> Option<()> {
    let mut repeat = repeat_settings(automation);
    match part {
        "every" => {
            if repeat_unit(&repeat) != input {
                repeat.shift_remove("days");
                repeat.shift_remove("between");
            }
            set_value(&mut repeat, part, json!(input));
        }
        "interval" => {
            let interval =
                if input.is_empty() { 1 } else { input.parse::<u32>().ok().filter(|count| *count < 1000)? };
            set_value(&mut repeat, part, if interval > 1 { json!(interval) } else { Json::Null });
        }
        "start" | "until" => {
            let date = if input.is_empty() { None } else { Some(input.parse::<Date>().ok()?) };
            set_value(&mut repeat, part, json!(date.map(|date| date.to_string())));
        }
        "first" | "last" => {
            let (month, day) = input.split_once('-')?;
            // 2024 is a leap year, so that 29 February is accepted too.
            let day = Date::new(2024, month.trim().parse().ok()?, day.trim().parse().ok()?).ok()?;
            let day = day.strftime("%m-%d").to_string();
            let [first, last] = yearly_range(&repeat).unwrap_or_else(|| [day.clone(), day.clone()]);
            set_value(
                &mut repeat,
                "between",
                if part == "first" { json!([day, last]) } else { json!([first, day]) },
            );
        }
        day => {
            let mut days = toggle_word(repeat_days(&repeat), day);
            days.sort_by_key(|day| WEEKDAYS.iter().position(|weekday| weekday == day));
            set_value(&mut repeat, "days", if days.is_empty() { Json::Null } else { json!(days) });
        }
    }
    let has_key = |repeat: &Object, key: &str| repeat.contains_key(key);
    // The rest fills in what the repetition needs. An interval and a monthly automation are counted from a
    // start date. A weekly or yearly automation without any days would apply all the time.
    let unit = repeat_unit(&repeat).to_owned();
    let has_start = has_key(&repeat, "start");
    if unit == "year" && !has_key(&repeat, "between") && !has_start {
        let day = today.strftime("%m-%d").to_string();
        set_value(&mut repeat, "between", json!([day, day]));
    }
    if !has_start && (unit == "month" || has_key(&repeat, "interval")) {
        set_value(&mut repeat, "start", json!(today.to_string()));
    }
    if unit == "week" && !has_key(&repeat, "days") && !has_key(&repeat, "start") {
        set_value(&mut repeat, "days", json!([weekday_key(today)]));
    }
    if unit == "day" && !["interval", "start", "until"].iter().any(|key| has_key(&repeat, key)) {
        automation.shift_remove("repeat");
        return Some(());
    }
    set_value(&mut repeat, "every", json!(unit));
    automation.insert("repeat".into(), Json::Object(repeat));
    Some(())
}

// ── its theme ──

/// Sets an automation's theme. If `scheme` is empty, the current theme is kept and only its light or dark
/// variant is used.
fn set_theme(automation: &mut Object, scheme: &str, variant: &str) {
    let (theme, variant) =
        if scheme.is_empty() { (String::new(), variant) } else { (format!("{scheme}/{variant}"), "") };
    set_value(automation, "variant", json!(variant));
    set_value(automation, "theme", json!(theme));
}

fn is_light(automation: &Object, bar_state: &BarState) -> bool {
    match text_value(automation, "theme") {
        "" => text_value(automation, "variant") == "light",
        theme_name => bar_state.themes.iter().any(|theme| theme.name == theme_name && theme.light),
    }
}

/// Returns the variant of the scheme that is light or dark as asked, or its first variant if there is none.
/// If the scheme is empty, it is just "light" or "dark".
fn closest_variant(bar_state: &BarState, scheme: &str, is_light: bool) -> String {
    if scheme.is_empty() {
        return if is_light { "light" } else { "dark" }.into();
    }
    let schemes = group_by_scheme(&bar_state.themes);
    let variants = schemes
        .iter()
        .find(|(name, _)| *name == scheme)
        .map(|(_, variants)| variants.as_slice())
        .unwrap_or_default();
    let best_match = variants.iter().find(|theme| theme.light == is_light).or(variants.first());
    best_match.map_or("dark", |theme| variant_id(theme)).into()
}

// ── the page ──

struct Form<'a> {
    bar_state: &'a BarState,
    texts: &'a Texts,
    date_time_format: &'a DateTimeFormat,
    draft: &'a Draft,
}

pub fn page(bar_state: &BarState, texts: &Texts, date_time_format: &DateTimeFormat, draft: &Draft) -> Node {
    let form = Form { bar_state, texts, date_time_format, draft };
    let automations = bar_state.automation_list();
    let mut parts = vec![help_text(form.t("each_automation_holds_while_its"))];
    parts.extend(automations_switch(bar_state, texts));
    let empty = Object::new();
    for (index, automation) in automations.iter().enumerate() {
        let nodes = form.automation_nodes(index, automations.len(), automation.as_object().unwrap_or(&empty));
        parts.push(Kind::Separator.into());
        let name = texts.t("automation", &[("index", (index + 1).into())]);
        parts.push(column(1.5, nodes).id(format!("automation {index}")).spoken(name));
    }
    parts.push(Kind::Separator.into());
    parts.push(line(0.0, vec![button(form.t("add_an_automation"), "plus", "auto:add").id("auto:add")]));
    if automations.iter().any(|automation| is_night_light_on(automation.get("nightLight"))) {
        parts.push(form.night_light_exceptions());
    }
    column(2.0, parts)
}

fn is_night_light_on(night_light: Option<&Json>) -> bool {
    night_light.is_some_and(|value| !value.is_null() && *value != false && *value != 0)
}

/// Builds a row of chips after a name. Chips that don't fit continue on the next line.
fn chip_line(name: String, chips: Vec<Node>) -> Node {
    let mut children = vec![crate::elements::label_text(name)];
    children.extend(chips);
    Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into()
}

impl Form<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn automation_nodes(&self, index: usize, count: usize, automation: &Object) -> Vec<Node> {
        let mut nodes = vec![self.title_line(index, count)];
        nodes.extend(self.time_nodes(index, automation));
        nodes.extend(self.repeat_nodes(index, automation));
        let weather_kinds = read_words(automation.get("weather"));
        let weather_chips = WEATHERS.iter().map(|(name, text_key)| {
            self.chip(
                self.t(text_key),
                weather_kinds.iter().any(|kind| kind == name),
                index,
                &format!("weather.{name}"),
            )
        });
        nodes.push(chip_line(self.t("weather"), weather_chips.collect()));
        let bounds = automation.get("temperature").and_then(Json::as_object);
        for bound in ["below", "above"] {
            let label = self.label_with_part(&self.t("temperature"), &self.t(bound));
            let value = bounds.and_then(|bounds| bounds.get(bound)).map(ToString::to_string);
            nodes.extend(self.text_field_nodes(
                index,
                &format!("temperature.{bound}"),
                label,
                "°C",
                value.unwrap_or_default(),
                "not_a_number",
            ));
        }
        let apps = read_words(automation.get("app")).join(", ");
        nodes.extend(self.text_field_nodes(
            index,
            "app",
            self.t("app"),
            &self.t("window_classes_comma_between"),
            apps,
            "",
        ));
        nodes.push(heading(self.t("then")));
        nodes.extend(self.theme_nodes(index, automation));
        nodes.extend(self.setting_nodes(index, automation));
        nodes
    }

    fn title_line(&self, index: usize, count: usize) -> Node {
        let text_values = [("index", (index + 1).into())];
        let sign_button = |label: &str, key: &str, spoken_key: &str| {
            let action = format!("auto:{index}:{key}");
            button(label, "", &action).spoken(self.texts.t(spoken_key, &text_values)).id(action)
        };
        let mut parts = vec![bold_accent(self.texts.t("automation", &text_values)).grow()];
        if index > 0 {
            parts.push(sign_button("↑", "up", "move_automation_up"));
        }
        if index + 1 < count {
            parts.push(sign_button("↓", "down", "move_automation_down"));
        }
        parts.push(sign_button("✕", "remove", "remove_automation"));
        line(1.0, parts)
    }

    fn time_nodes(&self, index: usize, automation: &Object) -> Vec<Node> {
        let time_choice = time_choice(automation);
        let mut options = self.translated_options(&[
            ("all", "all_day"),
            ("light", "when_light"),
            ("dark", "when_dark"),
            ("time", "time"),
        ]);
        if time_choice == "mixed" {
            options.push(("mixed".into(), self.t("mixed")));
        }
        let mut nodes = vec![drop_down(self.t("when"), options, time_choice, &format!("auto:{index}:when"))];
        if time_choice == "all" {
            return nodes;
        }
        for (end_key, name_key) in [("from", "starts"), ("to", "ends")] {
            let (name, time) = (self.t(name_key), AutomationTime::read(automation.get(end_key)));
            let time_id = format!("{index}:{end_key}");
            if time_choice == "mixed" {
                let base = match time.map(|time| time.base) {
                    Some(TimeBase::Clock) => "time",
                    Some(TimeBase::Sunrise) => "sunrise",
                    Some(TimeBase::Sunset) => "sunset",
                    None => "",
                };
                let options = self.translated_options(&[
                    ("time", "time"),
                    ("sunrise", "sunrise"),
                    ("sunset", "sunset"),
                ]);
                nodes.push(drop_down(name.clone(), options, base, &format!("auto:{time_id}.at")));
            }
            let Some(time) = time else { continue };
            if time.base == TimeBase::Clock {
                let action = format!("auto:{time_id}");
                let minutes = time.minutes.try_into().unwrap_or_default();
                let field = Kind::TimeField { label: name, minutes, action: action.clone() };
                nodes.push(Node::from(field).id(action));
                continue;
            }
            let is_before = self.draft.is_before_sun.get(&time_id).copied().unwrap_or(time.minutes < 0);
            let side_options = vec![
                ("true".to_owned(), capitalize(&self.t("before"))),
                ("false".to_owned(), capitalize(&self.t("after"))),
            ];
            let sun_text =
                capitalize(&self.t(if time.base == TimeBase::Sunrise { "sunrise" } else { "sunset" }));
            let offset_text =
                if time.minutes == 0 { String::new() } else { format_minutes(time.minutes.abs()) };
            let action = format!("auto:{time_id}.by");
            let spoken = self.texts.t("how_long_before_or_after", &[("label", name.as_str().into())]);
            let field = field(sun_text, "00:00".into(), offset_text, &action).spoken(spoken).grow();
            let side_choice =
                drop_down(name, side_options, &is_before.to_string(), &format!("auto:{time_id}.before"))
                    .grow();
            nodes.push(line(1.0, vec![side_choice, field]));
            nodes.extend(self.problem_node(&action, "not_a_time_hh_mm"));
        }
        nodes
    }

    fn repeat_nodes(&self, index: usize, automation: &Object) -> Vec<Node> {
        let repeat = repeat_settings(automation);
        let unit = repeat_unit(&repeat);
        let options = self.translated_options(&[
            ("day", "every_day"),
            ("week", "every_week"),
            ("month", "every_month"),
            ("year", "every_year"),
        ]);
        let label = self.t("repeats");
        let mut nodes = vec![drop_down(label.clone(), options, unit, &format!("auto:{index}:repeat.every"))];
        // If no days are given, the start date decides which day of the month or the year it is, so that day
        // is shown.
        let start_day = read_date(&repeat, "start").map(|start| match unit {
            "month" if !repeat.contains_key("days") => {
                self.texts.t("day_n", &[("n", f64::from(start.day()).into())])
            }
            "year" if !repeat.contains_key("between") => self.date_time_format.format_date(start, "d MMMM"),
            _ => String::new(),
        });
        nodes.extend(start_day.filter(|day| !day.is_empty()).map(help_text));
        if unit == "week" {
            let chosen_days = repeat_days(&repeat);
            let first_weekday = usize::from(self.date_time_format.week_start);
            let day_chips = (0..7).map(|offset| {
                // `day` is 0 for Sunday, but the first of `WEEKDAYS` is Monday.
                let day = (first_weekday + offset) % 7;
                let name = WEEKDAYS[(day + 6) % 7];
                // 1 January 2023 was a Sunday, so adding `day` gives a date on the right weekday.
                let short_name =
                    self.date_time_format.format_date(Date::constant(2023, 1, 1 + day as i8), "ddd");
                let chip = self.chip(
                    short_name,
                    chosen_days.iter().any(|chosen_day| chosen_day == name),
                    index,
                    &format!("repeat.{name}"),
                );
                chip.spoken(self.date_time_format.weekday_name(day as u8))
            });
            nodes.push(chip_line(String::new(), day_chips.collect()));
        }
        let interval = repeat.get("interval").and_then(Json::as_f64).filter(|number| *number > 1.0);
        let interval_text = interval.map(|number| number.to_string()).unwrap_or_default();
        let key = "repeat.interval";
        let interval_nodes = self.text_field_nodes(
            index,
            key,
            capitalize(&self.t("interval")),
            "1",
            interval_text,
            "not_a_number",
        );
        let spoken = self.t("interval_spoken");
        nodes.extend(interval_nodes.into_iter().map(|node| {
            if node.id.as_deref() == Some(&format!("auto:{index}:{key}")) {
                node.spoken(spoken.clone())
            } else {
                node
            }
        }));
        let has_date_fields = ["start", "until", "interval"].iter().any(|key| repeat.contains_key(*key));
        if unit == "day" && !has_date_fields {
            return nodes;
        }
        let [first, last] = yearly_range(&repeat).unwrap_or_default();
        let date_fields = if unit == "year" {
            [("first", first), ("last", last)]
        } else {
            ["start", "until"].map(|key| (key, text_value(&repeat, key).to_owned()))
        };
        let hint = self.t(if unit == "year" { "mm_dd" } else { "yyyy_mm_dd" });
        for ((key, value), text_key) in date_fields.into_iter().zip(["first_day", "last_day"]) {
            let label = capitalize(&self.t(text_key));
            nodes.extend(self.text_field_nodes(
                index,
                &format!("repeat.{key}"),
                label,
                &hint,
                value,
                "not_a_date",
            ));
        }
        nodes
    }

    /// Builds the settings for the theme: the current theme but lighter or darker, or another theme.
    fn theme_nodes(&self, index: usize, automation: &Object) -> Vec<Node> {
        let (theme, variant) = (text_value(automation, "theme"), text_value(automation, "variant"));
        let is_on = !theme.is_empty() || !variant.is_empty();
        let mut nodes =
            vec![self.switch(self.t("theme"), is_on, index, "theme").spoken(self.t("change_the_theme"))];
        if !is_on {
            return nodes;
        }
        let schemes = group_by_scheme(&self.bar_state.themes);
        let (scheme, variant) = theme.split_once('/').unwrap_or(("", variant));
        let mut options = vec![(String::new(), self.t("same_theme"))];
        options.extend(schemes.iter().map(|(name, variants)| {
            ((*name).to_owned(), variants.first().map(|theme| theme.title.clone()).unwrap_or_default())
        }));
        nodes.push(drop_down(
            self.t("theme"),
            with_current_value(options, scheme),
            scheme,
            &format!("auto:{index}:theme.scheme"),
        ));
        let options = match schemes.iter().find(|(name, _)| *name == scheme) {
            Some((_, variants)) => variants
                .iter()
                .map(|theme| (crate::pages::variant_id(theme).to_owned(), theme.variant.clone()))
                .collect(),
            None => ["light", "dark"]
                .map(|name| (name.to_owned(), capitalize(&self.t(&format!("mode.{name}")))))
                .to_vec(),
        };
        let action = format!("auto:{index}:theme.variant");
        nodes.push(drop_down(self.t("variant"), with_current_value(options, variant), variant, &action));
        nodes
    }

    /// Builds the other settings of the automation. Each can be turned on or off, and its value is shown
    /// while it is on.
    fn setting_nodes(&self, index: usize, automation: &Object) -> Vec<Node> {
        let night_light_text = capitalize(&self.t("night_light"));
        let night_light = automation.get("nightLight");
        let mut nodes =
            vec![self.switch(night_light_text.clone(), is_night_light_on(night_light), index, "nightLight")];
        if is_night_light_on(night_light) {
            let kelvin = night_light.filter(|value| **value != true).map(ToString::to_string);
            let kelvin = kelvin.unwrap_or_else(|| KELVIN_FOR_TRUE.into());
            let label = format!("{night_light_text} (K)");
            nodes.extend(self.text_field_nodes(
                index,
                "nightLight.kelvin",
                label,
                &DEFAULT_KELVIN.to_string(),
                kelvin,
                "not_a_number",
            ));
        }
        let hint = self.t("a_picture_or_a_folder_of");
        nodes.extend(self.text_setting_nodes(index, automation, "wallpaper", &hint));
        nodes.push(self.switch(
            capitalize(&self.t("do_not_disturb")),
            automation.get("doNotDisturb") == Some(&json!(true)),
            index,
            "doNotDisturb",
        ));
        let (mode, mode_names) = (text_value(automation, "mode"), self.bar_state.mode_names());
        if !mode_names.is_empty() || !mode.is_empty() {
            let mode_switch = self.switch(self.t("bar_mode"), !mode.is_empty(), index, "mode");
            nodes.push(mode_switch.spoken(self.t("change_the_bar_mode")));
        }
        if !mode.is_empty() {
            let options = mode_names.into_iter().map(|name| (name.clone(), name)).collect();
            let options = with_current_value(options, mode);
            nodes.push(drop_down(self.t("bar_mode"), options, mode, &format!("auto:{index}:mode.name")));
        }
        let launch_nodes = self.text_setting_nodes(index, automation, "launch", &self.t("launch_a_command"));
        let is_on = launch_nodes.len() > 1;
        nodes.extend(launch_nodes);
        if is_on {
            let is_closing = automation.get("close") == Some(&json!(true));
            nodes.push(self.switch(self.t("close_when_it_ends"), is_closing, index, "close"));
        }
        nodes
    }

    /// Builds a setting whose value is a text. It is also shown as on while the text is still empty.
    fn text_setting_nodes(&self, index: usize, automation: &Object, key: &str, hint: &str) -> Vec<Node> {
        let (name, value) = (self.t(key), text_value(automation, key));
        let is_on = !value.is_empty() || self.draft.enabled_settings.contains(&format!("{index}:{key}"));
        let mut nodes = vec![self.switch(name.clone(), is_on, index, key)];
        if is_on {
            nodes.extend(self.text_field_nodes(index, &format!("{key}.text"), name, hint, value.into(), ""));
        }
        nodes
    }

    fn switch(&self, label: String, is_on: bool, index: usize, key: &str) -> Node {
        toggle(label, is_on, &format!("auto:{index}:{key}"))
    }

    fn chip(&self, label: String, is_on: bool, index: usize, key: &str) -> Node {
        let action = format!("auto:{index}:{key}");
        chip(label, "", is_on, action.clone()).id(action)
    }

    /// Builds a text field. If what was typed isn't valid, a message is shown below it.
    fn text_field_nodes(
        &self,
        index: usize,
        key: &str,
        label: String,
        hint: &str,
        value: String,
        problem_key: &str,
    ) -> Vec<Node> {
        let action = format!("auto:{index}:{key}");
        let mut nodes = vec![field(label, hint.into(), value, &action)];
        nodes.extend(self.problem_node(&action, problem_key));
        nodes
    }

    fn problem_node(&self, action: &str, problem_key: &str) -> Option<Node> {
        let is_invalid = self
            .draft
            .invalid_field
            .as_deref()
            .is_some_and(|invalid_field| action.strip_prefix("auto:") == Some(invalid_field));
        is_invalid.then(|| {
            small_wrapped_text(
                self.t(if problem_key.is_empty() { "not_a_number" } else { problem_key }),
                "error",
            )
            .announce()
        })
    }

    fn label_with_part(&self, label: &str, part: &str) -> String {
        self.texts.t("choice_in", &[("label", label.into()), ("choice", part.into())])
    }

    /// Returns the options for a choice. `options` has each value with the key of its name.
    fn translated_options(&self, options: &[(&str, &str)]) -> Vec<(String, String)> {
        options.iter().map(|(value, key)| ((*value).to_owned(), capitalize(&self.t(key)))).collect()
    }

    /// Builds the settings for when the night light is off even though an automation turns it on.
    fn night_light_exceptions(&self) -> Node {
        let exceptions = self.bar_state.settings.get("nightLightExceptions");
        let apps = read_words(exceptions.and_then(|exceptions| exceptions.get("apps"))).join(", ");
        let label = self.t("the_night_light_pauses_for");
        let hint = self.t("window_classes_comma_between");
        let field = field(self.t("app"), hint, apps, "pausedBy").spoken(label.clone());
        let is_fullscreen_on =
            exceptions.and_then(|exceptions| exceptions.get("fullscreen")) != Some(&json!(false));
        let switch = toggle(
            capitalize(&self.t("fullscreen_windows")),
            is_fullscreen_on,
            "set:nightLightExceptions.fullscreen",
        );
        column(1.0, vec![heading(label), field, switch])
    }
}

/// Adds the current value to the options if it isn't among them, so that it is shown even if there is no such
/// thing.
fn with_current_value(mut options: Vec<(String, String)>, current_value: &str) -> Vec<(String, String)> {
    if !options.iter().any(|(value, _)| value == current_value) {
        options.push((current_value.into(), current_value.into()));
    }
    options
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Carries out the steps one after the other on a single automation, and returns the result.
    fn apply_steps(automation: Json, steps: &[(&str, Json)]) -> Json {
        let bar_state: BarState = serde_json::from_value(json!({
            "settings": { "modes": { "game": {} } },
            "themes": [
                { "name": "nord/dark", "scheme": "nord", "title": "Nord", "variant": "Dark", "light": false, "order": 1.0, "colors": {} },
                { "name": "nord/snow", "scheme": "nord", "title": "Nord", "variant": "Snow", "light": true, "order": 2.0, "colors": {} },
            ],
        }))
        .unwrap();
        let (mut automations, mut draft) = (vec![automation], Draft::default());
        for (action, value) in steps {
            handle_action(&mut automations, &format!("0:{action}"), value, &mut draft, &bar_state).unwrap();
        }
        automations.remove(0)
    }

    #[test]
    fn times_are_changed() {
        let dark = json!({ "from": "sunset", "to": "sunrise" });
        assert_eq!(time_choice(dark.as_object().unwrap()), "dark");
        // "Before" is chosen first, and then the length of time.
        let half_hour_before =
            apply_steps(dark.clone(), &[("from.before", json!("true")), ("from.by", json!("30"))]);
        assert_eq!(half_hour_before, json!({ "from": "sunset-00:30", "to": "sunrise" }));
        assert_eq!(
            apply_steps(half_hour_before.clone(), &[("from.before", json!("false"))])["from"],
            "sunset+00:30"
        );
        assert_eq!(
            apply_steps(half_hour_before.clone(), &[("from.by", json!("1:15"))])["from"],
            "sunset-01:15"
        );
        assert_eq!(apply_steps(half_hour_before.clone(), &[("from.by", json!(""))])["from"], "sunset");
        for input in ["13:00", "soon", "1:7"] {
            assert_eq!(apply_steps(half_hour_before.clone(), &[("from.by", json!(input))]), half_hour_before);
        }
        assert_eq!(
            apply_steps(half_hour_before, &[("when", json!("time")), ("to", json!(390.0))])["to"],
            "06:30"
        );
        assert_eq!(apply_steps(dark.clone(), &[("when", json!("all"))]), json!({}));
        let mixed = apply_steps(dark, &[("to.at", json!("time"))]);
        assert_eq!((time_choice(mixed.as_object().unwrap()), &mixed["to"]), ("mixed", &json!("07:00")));
    }

    #[test]
    fn repetitions_are_completed() {
        let change_repeats = |automation: Json, steps: &[(&str, &str)]| {
            let mut automation = automation.as_object().unwrap().clone();
            for (part, input) in steps {
                change_repeat_from(&mut automation, part, input, Date::constant(2026, 12, 18)).unwrap();
            }
            automation.get("repeat").cloned().unwrap_or_default()
        };
        // It begins with today's weekday. Days that are added are sorted with Monday first.
        assert_eq!(
            change_repeats(json!({}), &[("every", "week")]),
            json!({ "every": "week", "days": ["fri"] })
        );
        assert_eq!(
            change_repeats(json!({}), &[("every", "week"), ("mon", "")])["days"],
            json!(["mon", "fri"])
        );
        assert_eq!(
            change_repeats(json!({}), &[("every", "week"), ("fri", "")])["days"],
            json!(["fri"]),
            "never none"
        );
        assert_eq!(
            change_repeats(json!({}), &[("every", "month")]),
            json!({ "every": "month", "start": "2026-12-18" })
        );
        assert_eq!(
            change_repeats(json!({}), &[("every", "year"), ("last", "2-28")])["between"],
            json!(["12-18", "02-28"])
        );
        assert_eq!(change_repeats(json!({}), &[("interval", "2")])["start"], "2026-12-18");
        let week = json!({ "repeat": { "every": "week", "days": ["Monday"] } });
        assert_eq!(change_repeats(week.clone(), &[("every", "day")]), Json::Null);
        assert_eq!(change_repeats(week, &[("tue", "")])["days"], json!(["mon", "tue"]));
        assert_eq!(
            change_repeat_from(&mut Object::new(), "start", "18/12", Date::constant(2026, 1, 1)),
            None
        );
    }

    #[test]
    fn settings_are_turned_on_and_off() {
        let light = apply_steps(json!({}), &[("theme", json!(true)), ("theme.variant", json!("light"))]);
        assert_eq!(light, json!({ "variant": "light" }));
        let nord = apply_steps(light, &[("theme.scheme", json!("nord"))]);
        assert_eq!(nord, json!({ "theme": "nord/snow" }), "as light as it was");
        assert_eq!(apply_steps(nord.clone(), &[("theme.scheme", json!(""))]), json!({ "variant": "light" }));
        assert_eq!(apply_steps(nord, &[("theme", json!(false))]), json!({}));
        let turned_on = apply_steps(
            json!({}),
            &[("nightLight", json!(true)), ("doNotDisturb", json!(true)), ("mode", json!(true))],
        );
        assert_eq!(turned_on, json!({ "nightLight": 3500, "doNotDisturb": true, "mode": "game" }));
        assert_eq!(apply_steps(json!({}), &[("launch", json!(true))]), json!({}), "nothing to start yet");
        let steps = [("launch.text", json!(" steam ")), ("close", json!(true))];
        let launching = apply_steps(json!({ "event": true }), &steps);
        assert_eq!(launching, json!({ "event": true, "launch": "steam", "close": true }));
        assert_eq!(
            apply_steps(launching, &[("launch", json!(false))]),
            json!({ "event": true }),
            "what's by hand stays"
        );
    }

    #[test]
    fn conditions_are_read() {
        let steps = [("temperature.below", json!("−3,5")), ("temperature.above", json!("-10"))];
        let cold = apply_steps(json!({}), &steps);
        assert_eq!(cold, json!({ "temperature": { "below": -3.5, "above": -10 } }));
        assert_eq!(apply_steps(cold.clone(), &[("temperature.below", json!("cold"))]), cold);
        let steps = [("temperature.below", json!("")), ("temperature.above", json!(""))];
        assert_eq!(apply_steps(cold, &steps), json!({}));
        let wet = apply_steps(json!({ "weather": "rain" }), &[("weather.snow", json!(true))]);
        assert_eq!(wet, json!({ "weather": ["rain", "snow"] }));
        assert_eq!(apply_steps(wet, &[("weather.rain", json!(false))]), json!({ "weather": "snow" }));
        assert_eq!(apply_steps(json!({}), &[("app", json!("mpv, , vlc"))]), json!({ "app": ["mpv", "vlc"] }));
    }

    #[test]
    fn automations_are_moved_and_removed() {
        let (mut automations, mut draft, bar_state) = (Vec::new(), Draft::default(), BarState::default());
        let mut handle_action = |automations: &mut Vec<Json>, action: &str| {
            handle_action(automations, action, &Json::Null, &mut draft, &bar_state)
        };
        assert_eq!(handle_action(&mut automations, "add"), Some(ActionResult::Changed));
        automations.push(json!({ "doNotDisturb": true }));
        assert_eq!(
            (handle_action(&mut automations, "1:up"), &automations[0]),
            (Some(ActionResult::Changed), &json!({ "doNotDisturb": true }))
        );
        assert_eq!(handle_action(&mut automations, "0:up"), Some(ActionResult::OnlyFormChanged));
        assert_eq!(
            (handle_action(&mut automations, "0:remove"), automations.len()),
            (Some(ActionResult::Changed), 1)
        );
        assert_eq!(handle_action(&mut automations, "7:remove"), None);
    }
}
