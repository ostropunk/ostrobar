//! Things by themselves: a form for each automation, with only what applies, one setting a row. What else is written in one
//! by hand stays as it is.

use crate::{
    Got,
    pages::{follow, schemes, variant},
    parts::{bold_accent, button, capital, chip, choice, column, faint, field, heading, line, small, toggle},
};
use jiff::civil::Date;
use ostrobar_pill::{Clock, Words};
use ostrobar_protocol::{
    look::Align,
    node::{Kind, Node},
};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

type Object = Map<String, Json>;

const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// With the key of what each is called.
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
/// What's filled in when something's turned on.
const EVENING: &str = "18:00";
const NIGHT: (&str, &str) = ("22:00", "07:00");
const WARM: u32 = 3500;
/// `"nightLight": true`.
const WARM_AS_TRUE: &str = "4000";
/// How long before or after the sun it can be, in minutes.
const FARTHEST: i32 = 12 * 60;
const DAY: i32 = 24 * 60;

/// What's been said in the form and isn't in the config, or can't be. Each by "INDEX:KEY".
#[derive(Debug, Default)]
pub struct Draft {
    /// Turned on, and still empty.
    on: BTreeSet<String>,
    /// Before the sun, and no time yet.
    before: BTreeMap<String, bool>,
    /// What was typed last and can't be.
    wrong: Option<String>,
}

/// What an action came to.
#[derive(Debug, PartialEq)]
pub enum Done {
    /// The list is to be written.
    Changed,
    /// Only the form is another.
    Shown,
}

// ── a start or an end ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    Clock,
    Sunrise,
    Sunset,
}

/// "07:30", "sunset-00:30": minutes after midnight, or after the sun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Time {
    at: At,
    minutes: i32,
}

impl Time {
    fn read(value: Option<&Json>) -> Option<Self> {
        let text: String = value?.as_str()?.split_whitespace().collect();
        let (base, offset) = match text.find(['+', '-']) {
            Some(i) => {
                let by = length(&text[i + 1..])?;
                (&text[..i], if text[i..].starts_with('-') { -by } else { by })
            }
            None => (text.as_str(), 0),
        };
        match base {
            "sunrise" => Some(Self { at: At::Sunrise, minutes: offset }),
            "sunset" => Some(Self { at: At::Sunset, minutes: offset }),
            clock => {
                let minutes = length(clock).filter(|m| clock.contains(':') && *m < DAY)?;
                Some(Self { at: At::Clock, minutes: (minutes + offset).rem_euclid(DAY) })
            }
        }
    }

    fn written(self) -> String {
        let name = match self.at {
            At::Clock => return hours(self.minutes),
            At::Sunrise => "sunrise",
            At::Sunset => "sunset",
        };
        match self.minutes {
            0 => name.into(),
            by => format!("{name}{}{}", if by < 0 { '-' } else { '+' }, hours(by.abs())),
        }
    }
}

fn hours(minutes: i32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// "1:30", "90", "90m" or "1h" in minutes.
fn length(text: &str) -> Option<i32> {
    let number = |text: &str| {
        let is = (1..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<i32>().ok().filter(|_| is)
    };
    if let Some((hours, minutes)) = text.split_once(':') {
        let minutes = number(minutes).filter(|m| minutes.len() == 2 && *m < 60)?;
        return Some(number(hours)? * 60 + minutes);
    }
    match text.strip_suffix('h') {
        Some(hours) => Some(number(hours)? * 60),
        None => number(text.strip_suffix('m').unwrap_or(text)),
    }
}

/// How its start and end go together, as ⚙ has them to choose from.
fn when(one: &Object) -> &'static str {
    if !one.contains_key("from") && !one.contains_key("to") {
        return "all";
    }
    let at = |key| Time::read(one.get(key)).map(|time| time.at);
    match (at("from"), at("to")) {
        (Some(At::Sunrise), Some(At::Sunset)) => "light",
        (Some(At::Sunset), Some(At::Sunrise)) => "dark",
        (Some(At::Clock), Some(At::Clock)) => "time",
        // (one end by the sun and the other by the clock: written by hand)
        _ => "mixed",
    }
}

// ── reading one ──

fn text<'a>(one: &'a Object, key: &str) -> &'a str {
    one.get(key).and_then(Json::as_str).unwrap_or_default()
}

/// A word, or a list of them.
fn words_of(value: Option<&Json>) -> Vec<String> {
    let Some(value) = value else { return Vec::new() };
    let all = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
    all.iter().filter_map(Json::as_str).map(Into::into).collect()
}

/// One of them by itself is written as a word; none: not at all.
fn word_or_list(mut all: Vec<String>) -> Json {
    match all.len() {
        0 => Json::Null,
        1 => json!(all.remove(0)),
        _ => json!(all),
    }
}

fn toggled(mut all: Vec<String>, one: &str) -> Vec<String> {
    let before = all.len();
    all.retain(|other| other != one);
    if all.len() == before {
        all.push(one.into());
    }
    all
}

fn put(one: &mut Object, key: &str, value: Json) {
    if value.is_null() || value == "" {
        one.shift_remove(key);
    } else {
        one.insert(key.into(), value);
    }
}

fn repeat(one: &Object) -> Object {
    one.get("repeat").and_then(Json::as_object).cloned().unwrap_or_default()
}

fn every(repeat: &Object) -> &str {
    Some(text(repeat, "every")).filter(|every| !every.is_empty()).unwrap_or("day")
}

fn date(repeat: &Object, key: &str) -> Option<Date> {
    text(repeat, key).trim().parse().ok()
}

fn weekday(date: Date) -> &'static str {
    WEEKDAYS[date.weekday().to_monday_zero_offset() as usize]
}

/// A week's days: those named ("Monday" too), else its start's.
fn days(repeat: &Object) -> Vec<String> {
    match repeat.get("days") {
        Some(days) => {
            let short = |day: String| day.to_lowercase().chars().take(3).collect();
            words_of(Some(days)).into_iter().map(short).collect()
        }
        None => date(repeat, "start").map(|start| weekday(start).into()).into_iter().collect(),
    }
}

/// A year's first and last day, "MM-DD".
fn between(repeat: &Object) -> Option<[String; 2]> {
    repeat.get("between").map(|days| words_of(Some(days)))?.try_into().ok()
}

/// The first automation there is, or the next.
fn new() -> Json {
    json!({ "from": "sunset", "to": "sunrise", "variant": "dark" })
}

// ── changing ──

/// What's chosen or typed: "INDEX:KEY" and its value. None: it can't be that, and the form says so.
pub fn act(all: &mut Vec<Json>, action: &str, value: &Json, draft: &mut Draft, got: &Got) -> Option<Done> {
    draft.wrong = None;
    if action == "add" {
        all.push(new());
        return Some(Done::Changed);
    }
    let (at, key) = action.split_once(':')?;
    let at: usize = at.parse().ok().filter(|at| *at < all.len())?;
    match key {
        "up" | "down" | "remove" => {
            // (what's said of one by its number isn't about it any more)
            *draft = Draft::default();
            match key {
                "up" if at > 0 => all.swap(at, at - 1),
                "down" if at + 1 < all.len() => all.swap(at, at + 1),
                "remove" => _ = all.remove(at),
                _ => return Some(Done::Shown),
            }
            return Some(Done::Changed);
        }
        _ => {}
    }
    let before = all[at].clone();
    let done = change(all[at].as_object_mut()?, action, key, value, draft, got);
    if done.is_none() {
        all[at] = before;
        draft.wrong = Some(action.into());
        return Some(Done::Shown);
    }
    Some(if all[at] == before { Done::Shown } else { Done::Changed })
}

fn change(
    one: &mut Object,
    action: &str,
    key: &str,
    value: &Json,
    draft: &mut Draft,
    got: &Got,
) -> Option<()> {
    let said = value.as_str().unwrap_or_default().trim();
    let on = value == true;
    let (what, part) = key.split_once('.').unwrap_or((key, ""));
    match (what, part) {
        ("when", _) => {
            let (from, to) = match said {
                "light" => (json!("sunrise"), json!("sunset")),
                "dark" => (json!("sunset"), json!("sunrise")),
                "time" => (json!(NIGHT.0), json!(NIGHT.1)),
                "all" => (Json::Null, Json::Null),
                _ => return Some(()),
            };
            put(one, "from", from);
            put(one, "to", to);
        }
        ("from" | "to", _) => {
            let id = action.split_once('.').map_or(action, |(id, _)| id);
            let time = change_time(Time::read(one.get(what)), id, what, part, value, draft)?;
            if let Some(time) = time {
                put(one, what, json!(time.written()));
            }
        }
        ("repeat", _) => change_repeat(one, part, said)?,
        ("weather", _) => {
            let all = toggled(words_of(one.get("weather")), part);
            put(one, "weather", word_or_list(all));
        }
        ("temperature", _) => {
            let mut bounds = one.get(what).and_then(Json::as_object).cloned().unwrap_or_default();
            put(&mut bounds, part, number(said)?);
            put(one, what, if bounds.is_empty() { Json::Null } else { Json::Object(bounds) });
        }
        ("app", _) => {
            let all = said.split(',').map(str::trim).filter(|app| !app.is_empty());
            put(one, "app", word_or_list(all.map(Into::into).collect()));
        }
        ("look", "") => wear(one, "", if on { "dark" } else { "" }),
        ("look", "scheme") => {
            let light = is_light(one, got);
            wear(one, said, &nearest(got, said, light));
        }
        ("look", _) => {
            let scheme = text(one, "theme").split('/').next().unwrap_or_default().to_owned();
            wear(one, &scheme, said);
        }
        ("nightLight", "") => put(one, what, if on { json!(WARM) } else { Json::Null }),
        ("nightLight", _) => put(one, what, json!(said.parse::<u32>().ok().filter(|kelvin| *kelvin > 0)?)),
        ("wallpaper" | "launch", "") => {
            if on {
                draft.on.insert(action.into());
                return Some(());
            }
            draft.on.remove(action);
            put(one, what, Json::Null);
            if what == "launch" {
                put(one, "close", Json::Null);
            }
        }
        ("wallpaper" | "launch", _) => put(one, what, json!(said)),
        ("dnd" | "close", _) => put(one, what, if on { json!(true) } else { Json::Null }),
        ("mode", "") => {
            let first = got.modes().into_iter().next().filter(|_| on);
            put(one, what, json!(first));
        }
        ("mode", _) => put(one, what, json!(said)),
        _ => {}
    }
    Some(())
}

/// `Some(None)`: nothing to write yet.
fn change_time(
    now: Option<Time>,
    id: &str,
    end: &str,
    part: &str,
    value: &Json,
    draft: &mut Draft,
) -> Option<Option<Time>> {
    let said = value.as_str().unwrap_or_default().trim();
    let offset = now.filter(|time| time.at != At::Clock).map_or(0, |time| time.minutes);
    let time = match part {
        "" => Time { at: At::Clock, minutes: value.as_f64()? as i32 },
        "at" => {
            let at = match said {
                "sunrise" => At::Sunrise,
                "sunset" => At::Sunset,
                _ => {
                    let usual = json!(if end == "from" { EVENING } else { NIGHT.1 });
                    return Some(Time::read(Some(&usual)));
                }
            };
            Time { at, minutes: offset }
        }
        "before" => {
            let before = said == "true";
            draft.before.insert(id.into(), before);
            let now = now.filter(|_| offset != 0);
            return Some(now.map(|now| Time { minutes: signed(offset.abs(), before), ..now }));
        }
        _ => {
            let by = if said.is_empty() { 0 } else { length(said).filter(|by| *by <= FARTHEST)? };
            let before = draft.before.get(id).copied().unwrap_or(offset < 0);
            Time { minutes: signed(by, before), ..now? }
        }
    };
    Some(Some(time))
}

fn signed(by: i32, before: bool) -> i32 {
    if before { -by } else { by }
}

/// "-3", "−3,5": a number, or null for nothing.
fn number(said: &str) -> Option<Json> {
    if said.is_empty() {
        return Some(Json::Null);
    }
    let number: f64 = said.replace('−', "-").replace(',', ".").parse().ok()?;
    number.is_finite().then(|| if number.fract() == 0.0 { json!(number as i64) } else { json!(number) })
}

fn change_repeat(one: &mut Object, part: &str, said: &str) -> Option<()> {
    change_repeat_on(one, part, said, ostrobar_pill::today(ostrobar_pill::now()))
}

fn change_repeat_on(one: &mut Object, part: &str, said: &str, today: Date) -> Option<()> {
    let mut repeat = repeat(one);
    match part {
        "every" => {
            if every(&repeat) != said {
                repeat.shift_remove("days");
                repeat.shift_remove("between");
            }
            put(&mut repeat, part, json!(said));
        }
        "interval" => {
            let interval =
                if said.is_empty() { 1 } else { said.parse::<u32>().ok().filter(|n| *n < 1000)? };
            put(&mut repeat, part, if interval > 1 { json!(interval) } else { Json::Null });
        }
        "start" | "until" => {
            let date = if said.is_empty() { None } else { Some(said.parse::<Date>().ok()?) };
            put(&mut repeat, part, json!(date.map(|date| date.to_string())));
        }
        "first" | "last" => {
            let (month, day) = said.split_once('-')?;
            // (a leap year: the 29th of February is a day of the year too)
            let day = Date::new(2024, month.trim().parse().ok()?, day.trim().parse().ok()?).ok()?;
            let day = day.strftime("%m-%d").to_string();
            let [first, last] = between(&repeat).unwrap_or_else(|| [day.clone(), day.clone()]);
            put(
                &mut repeat,
                "between",
                if part == "first" { json!([day, last]) } else { json!([first, day]) },
            );
        }
        day => {
            let mut days = toggled(days(&repeat), day);
            days.sort_by_key(|day| WEEKDAYS.iter().position(|one| one == day));
            put(&mut repeat, "days", if days.is_empty() { Json::Null } else { json!(days) });
        }
    }
    let has = |repeat: &Object, key: &str| repeat.contains_key(key);
    // (it's counted from somewhere, and a week or a year without days would be all of it)
    let every = every(&repeat).to_owned();
    let starts = has(&repeat, "start");
    if every == "year" && !has(&repeat, "between") && !starts {
        let day = today.strftime("%m-%d").to_string();
        put(&mut repeat, "between", json!([day, day]));
    }
    if !starts && (every == "month" || has(&repeat, "interval")) {
        put(&mut repeat, "start", json!(today.to_string()));
    }
    if every == "week" && !has(&repeat, "days") && !has(&repeat, "start") {
        put(&mut repeat, "days", json!([weekday(today)]));
    }
    if every == "day" && !["interval", "start", "until"].iter().any(|key| has(&repeat, key)) {
        one.shift_remove("repeat");
        return Some(());
    }
    put(&mut repeat, "every", json!(every));
    one.insert("repeat".into(), Json::Object(repeat));
    Some(())
}

// ── its theme ──

/// The theme as it is and only lighter or darker (`scheme` ""), or another.
fn wear(one: &mut Object, scheme: &str, variant: &str) {
    let (theme, variant) =
        if scheme.is_empty() { (String::new(), variant) } else { (format!("{scheme}/{variant}"), "") };
    put(one, "variant", json!(variant));
    put(one, "theme", json!(theme));
}

fn is_light(one: &Object, got: &Got) -> bool {
    match text(one, "theme") {
        "" => text(one, "variant") == "light",
        theme => got.themes.iter().any(|t| t.name == theme && t.light),
    }
}

/// The scheme's variant that's as light or dark, else its first. Of no scheme: the word for it.
fn nearest(got: &Got, scheme: &str, light: bool) -> String {
    if scheme.is_empty() {
        return if light { "light" } else { "dark" }.into();
    }
    let all = schemes(&got.themes);
    let its = all.iter().find(|(name, _)| *name == scheme).map(|(_, all)| all.as_slice()).unwrap_or_default();
    let best = its.iter().find(|theme| theme.light == light).or(its.first());
    best.map_or("dark", |theme| variant(theme)).into()
}

// ── the page ──

struct Form<'a> {
    got: &'a Got,
    words: &'a Words,
    clock: &'a Clock,
    draft: &'a Draft,
}

pub fn page(got: &Got, words: &Words, clock: &Clock, draft: &Draft) -> Node {
    let form = Form { got, words, clock, draft };
    let all = got.automation_list();
    let mut parts = vec![faint(form.t("each_automation_holds_while_its"))];
    parts.extend(follow(got, words));
    let empty = Object::new();
    for (at, one) in all.iter().enumerate() {
        let its = form.one(at, all.len(), one.as_object().unwrap_or(&empty));
        parts.push(Kind::Separator.into());
        parts.push(column(1.5, its).id(format!("automation {at}")));
    }
    parts.push(Kind::Separator.into());
    parts.push(line(0.0, vec![button(form.t("add_an_automation"), "plus", "auto:add").id("auto:add")]));
    if all.iter().any(|one| is_warm(one.get("nightLight"))) {
        parts.push(form.exceptions());
    }
    column(2.0, parts)
}

fn is_warm(night_light: Option<&Json>) -> bool {
    night_light.is_some_and(|warm| !warm.is_null() && *warm != false && *warm != 0)
}

/// What doesn't fit goes on the next line, after the row's name.
fn chips(name: String, chips: Vec<Node>) -> Node {
    let mut children = vec![crate::parts::named(name)];
    children.extend(chips);
    Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into()
}

impl Form<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn one(&self, at: usize, count: usize, one: &Object) -> Vec<Node> {
        let mut all = vec![self.title(at, count)];
        all.extend(self.times(at, one));
        all.extend(self.repeats(at, one));
        let weather = words_of(one.get("weather"));
        let weathers = WEATHERS.iter().map(|(name, word)| {
            self.chip(self.t(word), weather.iter().any(|one| one == name), at, &format!("weather.{name}"))
        });
        all.push(chips(self.t("weather"), weathers.collect()));
        let bounds = one.get("temperature").and_then(Json::as_object);
        for side in ["below", "above"] {
            let label = self.part(&self.t("temperature"), &self.t(side));
            let now = bounds.and_then(|bounds| bounds.get(side)).map(ToString::to_string);
            all.extend(self.typed(
                at,
                &format!("temperature.{side}"),
                label,
                "°C",
                now.unwrap_or_default(),
                "not_a_number",
            ));
        }
        let apps = words_of(one.get("app")).join(", ");
        all.extend(self.typed(at, "app", self.t("app"), &self.t("window_classes_comma_between"), apps, ""));
        all.push(heading(self.t("then")));
        all.extend(self.look(at, one));
        all.extend(self.sets(at, one));
        all
    }

    fn title(&self, at: usize, count: usize) -> Node {
        let number = [("index", (at + 1).into())];
        let sign = |label: &str, key: &str, says: &str| {
            let action = format!("auto:{at}:{key}");
            button(label, "", &action).spoken(self.words.t(says, &number)).id(action)
        };
        let mut parts = vec![bold_accent(self.words.t("automation", &number)).grow()];
        if at > 0 {
            parts.push(sign("↑", "up", "move_automation_up"));
        }
        if at + 1 < count {
            parts.push(sign("↓", "down", "move_automation_down"));
        }
        parts.push(sign("✕", "remove", "remove_automation"));
        line(1.0, parts)
    }

    fn times(&self, at: usize, one: &Object) -> Vec<Node> {
        let mode = when(one);
        let mut options = self.options(&[
            ("all", "all_day"),
            ("light", "when_light"),
            ("dark", "when_dark"),
            ("time", "time"),
        ]);
        if mode == "mixed" {
            options.push(("mixed".into(), self.t("mixed")));
        }
        let mut all = vec![choice(self.t("when"), options, mode, &format!("auto:{at}:when"))];
        if mode == "all" {
            return all;
        }
        for (end, name) in [("from", "starts"), ("to", "ends")] {
            let (name, time) = (self.t(name), Time::read(one.get(end)));
            let id = format!("{at}:{end}");
            if mode == "mixed" {
                let now = match time.map(|time| time.at) {
                    Some(At::Clock) => "time",
                    Some(At::Sunrise) => "sunrise",
                    Some(At::Sunset) => "sunset",
                    None => "",
                };
                let options = self.options(&[("time", "time"), ("sunrise", "sunrise"), ("sunset", "sunset")]);
                all.push(choice(name.clone(), options, now, &format!("auto:{id}.at")));
            }
            let Some(time) = time else { continue };
            if time.at == At::Clock {
                let action = format!("auto:{id}");
                let minutes = time.minutes.try_into().unwrap_or_default();
                let field = Kind::TimeField { label: name, minutes, action: action.clone() };
                all.push(Node::from(field).id(action));
                continue;
            }
            let before = self.draft.before.get(&id).copied().unwrap_or(time.minutes < 0);
            let sides = vec![
                ("true".to_owned(), capital(&self.t("before"))),
                ("false".to_owned(), capital(&self.t("after"))),
            ];
            let sun = capital(&self.t(if time.at == At::Sunrise { "sunrise" } else { "sunset" }));
            let by = if time.minutes == 0 { String::new() } else { hours(time.minutes.abs()) };
            let action = format!("auto:{id}.by");
            let spoken = self.words.t("how_long_before_or_after", &[("label", name.as_str().into())]);
            let field = field(sun, "00:00".into(), by, &action).spoken(spoken).grow();
            let side = choice(name, sides, &before.to_string(), &format!("auto:{id}.before")).grow();
            all.push(line(1.0, vec![side, field]));
            all.extend(self.wrong(&action, "not_a_time_hh_mm"));
        }
        all
    }

    fn repeats(&self, at: usize, one: &Object) -> Vec<Node> {
        let repeat = repeat(one);
        let every = every(&repeat);
        let options = self.options(&[
            ("day", "every_day"),
            ("week", "every_week"),
            ("month", "every_month"),
            ("year", "every_year"),
        ]);
        let label = self.t("repeats");
        let mut all = vec![choice(label.clone(), options, every, &format!("auto:{at}:repeat.every"))];
        // (which day of the month or the year: its start's)
        let start = date(&repeat, "start").map(|start| match every {
            "month" if !repeat.contains_key("days") => {
                self.words.t("day_n", &[("n", f64::from(start.day()).into())])
            }
            "year" if !repeat.contains_key("between") => self.clock.written(start, "d MMMM"),
            _ => String::new(),
        });
        all.extend(start.filter(|day| !day.is_empty()).map(faint));
        if every == "week" {
            let on = days(&repeat);
            let first = usize::from(self.clock.week_start);
            let days = (0..7).map(|i| {
                // (0 is Sunday in one, Monday in the other)
                let day = (first + i) % 7;
                let name = WEEKDAYS[(day + 6) % 7];
                // (a Sunday, and the days after it)
                let short = self.clock.written(Date::constant(2023, 1, 1 + day as i8), "ddd");
                let chip = self.chip(short, on.iter().any(|one| one == name), at, &format!("repeat.{name}"));
                chip.spoken(self.clock.weekday(day as u8))
            });
            all.push(chips(String::new(), days.collect()));
        }
        let interval = repeat.get("interval").and_then(Json::as_f64).filter(|n| *n > 1.0);
        let typed = interval.map(|n| n.to_string()).unwrap_or_default();
        let key = "repeat.interval";
        let interval = self.typed(at, key, capital(&self.t("interval")), "1", typed, "not_a_number");
        let spoken = self.t("interval_spoken");
        all.extend(interval.into_iter().map(|node| {
            if node.id.as_deref() == Some(&format!("auto:{at}:{key}")) {
                node.spoken(spoken.clone())
            } else {
                node
            }
        }));
        let dates = ["start", "until", "interval"].iter().any(|key| repeat.contains_key(*key));
        if every == "day" && !dates {
            return all;
        }
        let [first, last] = between(&repeat).unwrap_or_default();
        let ends = if every == "year" {
            [("first", first), ("last", last)]
        } else {
            ["start", "until"].map(|key| (key, text(&repeat, key).to_owned()))
        };
        let hint = self.t(if every == "year" { "mm_dd" } else { "yyyy_mm_dd" });
        for ((key, now), word) in ends.into_iter().zip(["first_day", "last_day"]) {
            let label = capital(&self.t(word));
            all.extend(self.typed(at, &format!("repeat.{key}"), label, &hint, now, "not_a_date"));
        }
        all
    }

    /// The theme it puts on: the same one, lighter or darker, or another.
    fn look(&self, at: usize, one: &Object) -> Vec<Node> {
        let (theme, variant) = (text(one, "theme"), text(one, "variant"));
        let on = !theme.is_empty() || !variant.is_empty();
        let mut all = vec![self.switch(self.t("theme"), on, at, "look")];
        if !on {
            return all;
        }
        let schemes = schemes(&self.got.themes);
        let (scheme, variant) = theme.split_once('/').unwrap_or(("", variant));
        let mut options = vec![(String::new(), self.t("same_theme"))];
        options.extend(schemes.iter().map(|(name, all)| {
            ((*name).to_owned(), all.first().map(|theme| theme.title.clone()).unwrap_or_default())
        }));
        all.push(choice(
            self.t("theme"),
            or_as_it_is(options, scheme),
            scheme,
            &format!("auto:{at}:look.scheme"),
        ));
        let options = match schemes.iter().find(|(name, _)| *name == scheme) {
            Some((_, all)) => {
                all.iter().map(|t| (crate::pages::variant(t).to_owned(), t.variant.clone())).collect()
            }
            None => ["light", "dark"]
                .map(|name| (name.to_owned(), capital(&self.t(&format!("mode.{name}")))))
                .to_vec(),
        };
        let action = format!("auto:{at}:look.variant");
        all.push(choice(self.t("variant"), or_as_it_is(options, variant), variant, &action));
        all
    }

    /// The other things it sets: each on or off, and what it's set to while it's on.
    fn sets(&self, at: usize, one: &Object) -> Vec<Node> {
        let night = capital(&self.t("night_light"));
        let warm = one.get("nightLight");
        let mut all = vec![self.switch(night.clone(), is_warm(warm), at, "nightLight")];
        if is_warm(warm) {
            let kelvin = warm.filter(|warm| **warm != true).map(ToString::to_string);
            let kelvin = kelvin.unwrap_or_else(|| WARM_AS_TRUE.into());
            let label = format!("{night} (K)");
            all.extend(self.typed(at, "nightLight.kelvin", label, &WARM.to_string(), kelvin, "not_a_number"));
        }
        let hint = self.t("a_picture_or_a_folder_of");
        all.extend(self.filled(at, one, "wallpaper", &hint));
        all.push(self.switch(
            capital(&self.t("do_not_disturb")),
            one.get("dnd") == Some(&json!(true)),
            at,
            "dnd",
        ));
        let (mode, modes) = (text(one, "mode"), self.got.modes());
        if !modes.is_empty() || !mode.is_empty() {
            all.push(self.switch(self.t("bar_mode"), !mode.is_empty(), at, "mode"));
        }
        if !mode.is_empty() {
            let options = modes.into_iter().map(|name| (name.clone(), name)).collect();
            let options = or_as_it_is(options, mode);
            all.push(choice(self.t("bar_mode"), options, mode, &format!("auto:{at}:mode.name")));
        }
        let launch = self.filled(at, one, "launch", &self.t("launch_a_command"));
        let on = launch.len() > 1;
        all.extend(launch);
        if on {
            let close = one.get("close") == Some(&json!(true));
            all.push(self.switch(self.t("close_when_it_ends"), close, at, "close"));
        }
        all
    }

    /// One that's a text: on while that's still empty too.
    fn filled(&self, at: usize, one: &Object, key: &str, hint: &str) -> Vec<Node> {
        let (name, now) = (self.t(key), text(one, key));
        let on = !now.is_empty() || self.draft.on.contains(&format!("{at}:{key}"));
        let mut all = vec![self.switch(name.clone(), on, at, key)];
        if on {
            all.extend(self.typed(at, &format!("{key}.text"), name, hint, now.into(), ""));
        }
        all
    }

    fn switch(&self, label: String, on: bool, at: usize, key: &str) -> Node {
        toggle(label, on, &format!("auto:{at}:{key}"))
    }

    fn chip(&self, label: String, on: bool, at: usize, key: &str) -> Node {
        let action = format!("auto:{at}:{key}");
        chip(label, "", on, action.clone()).id(action)
    }

    /// A field, and under it what's wrong with what was typed.
    fn typed(&self, at: usize, key: &str, label: String, hint: &str, now: String, wrong: &str) -> Vec<Node> {
        let action = format!("auto:{at}:{key}");
        let mut all = vec![field(label, hint.into(), now, &action)];
        all.extend(self.wrong(&action, wrong));
        all
    }

    fn wrong(&self, action: &str, says: &str) -> Option<Node> {
        let is = self.draft.wrong.as_deref().is_some_and(|wrong| action.strip_prefix("auto:") == Some(wrong));
        is.then(|| small(self.t(if says.is_empty() { "not_a_number" } else { says }), "error"))
    }

    fn part(&self, label: &str, part: &str) -> String {
        self.words.t("choice_in", &[("label", label.into()), ("choice", part.into())])
    }

    /// Each value with the key of its name.
    fn options(&self, all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(value, key)| ((*value).to_owned(), capital(&self.t(key)))).collect()
    }

    /// When the night light is off all the same.
    fn exceptions(&self) -> Node {
        let now = self.got.settings.get("nightLightExceptions");
        let apps = words_of(now.and_then(|now| now.get("apps"))).join(", ");
        let label = self.t("the_night_light_pauses_for");
        let hint = self.t("window_classes_comma_between");
        let field = field(self.t("app"), hint, apps, "pausedBy").spoken(label.clone());
        let fullscreen = now.and_then(|now| now.get("fullscreen")) != Some(&json!(false));
        let switch =
            toggle(capital(&self.t("fullscreen_windows")), fullscreen, "set:nightLightExceptions.fullscreen");
        column(1.0, vec![heading(label), field, switch])
    }
}

/// What's chosen is among them, though there's no such thing.
fn or_as_it_is(mut options: Vec<(String, String)>, now: &str) -> Vec<(String, String)> {
    if !options.iter().any(|(value, _)| value == now) {
        options.push((now.into(), now.into()));
    }
    options
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// One after the other, on the first automation; what's left of it.
    fn after(one: Json, steps: &[(&str, Json)]) -> Json {
        let got: Got = serde_json::from_value(json!({
            "settings": { "modes": { "game": {} } },
            "themes": [
                { "name": "nord/dark", "scheme": "nord", "title": "Nord", "variant": "Dark", "light": false, "order": 1.0, "colors": {} },
                { "name": "nord/snow", "scheme": "nord", "title": "Nord", "variant": "Snow", "light": true, "order": 2.0, "colors": {} },
            ],
        }))
        .unwrap();
        let (mut all, mut draft) = (vec![one], Draft::default());
        for (action, value) in steps {
            act(&mut all, &format!("0:{action}"), value, &mut draft, &got).unwrap();
        }
        all.remove(0)
    }

    #[test]
    fn times() {
        let dark = json!({ "from": "sunset", "to": "sunrise" });
        assert_eq!(when(dark.as_object().unwrap()), "dark");
        // before was chosen first, and then how long
        let half = after(dark.clone(), &[("from.before", json!("true")), ("from.by", json!("30"))]);
        assert_eq!(half, json!({ "from": "sunset-00:30", "to": "sunrise" }));
        assert_eq!(after(half.clone(), &[("from.before", json!("false"))])["from"], "sunset+00:30");
        assert_eq!(after(half.clone(), &[("from.by", json!("1:15"))])["from"], "sunset-01:15");
        assert_eq!(after(half.clone(), &[("from.by", json!(""))])["from"], "sunset");
        for wrong in ["13:00", "soon", "1:7"] {
            assert_eq!(after(half.clone(), &[("from.by", json!(wrong))]), half);
        }
        assert_eq!(after(half, &[("when", json!("time")), ("to", json!(390.0))])["to"], "06:30");
        assert_eq!(after(dark.clone(), &[("when", json!("all"))]), json!({}));
        let mixed = after(dark, &[("to.at", json!("time"))]);
        assert_eq!((when(mixed.as_object().unwrap()), &mixed["to"]), ("mixed", &json!("07:00")));
    }

    #[test]
    fn repeating() {
        let on = |one: Json, steps: &[(&str, &str)]| {
            let mut one = one.as_object().unwrap().clone();
            for (part, said) in steps {
                change_repeat_on(&mut one, part, said, Date::constant(2026, 12, 18)).unwrap();
            }
            one.get("repeat").cloned().unwrap_or_default()
        };
        // today's weekday, then more of them, Monday first
        assert_eq!(on(json!({}), &[("every", "week")]), json!({ "every": "week", "days": ["fri"] }));
        assert_eq!(on(json!({}), &[("every", "week"), ("mon", "")])["days"], json!(["mon", "fri"]));
        assert_eq!(on(json!({}), &[("every", "week"), ("fri", "")])["days"], json!(["fri"]), "never none");
        assert_eq!(on(json!({}), &[("every", "month")]), json!({ "every": "month", "start": "2026-12-18" }));
        assert_eq!(
            on(json!({}), &[("every", "year"), ("last", "2-28")])["between"],
            json!(["12-18", "02-28"])
        );
        assert_eq!(on(json!({}), &[("interval", "2")])["start"], "2026-12-18");
        let week = json!({ "repeat": { "every": "week", "days": ["Monday"] } });
        assert_eq!(on(week.clone(), &[("every", "day")]), Json::Null);
        assert_eq!(on(week, &[("tue", "")])["days"], json!(["mon", "tue"]));
        assert_eq!(change_repeat_on(&mut Object::new(), "start", "18/12", Date::constant(2026, 1, 1)), None);
    }

    #[test]
    fn what_it_sets() {
        let light = after(json!({}), &[("look", json!(true)), ("look.variant", json!("light"))]);
        assert_eq!(light, json!({ "variant": "light" }));
        let nord = after(light, &[("look.scheme", json!("nord"))]);
        assert_eq!(nord, json!({ "theme": "nord/snow" }), "as light as it was");
        assert_eq!(after(nord.clone(), &[("look.scheme", json!(""))]), json!({ "variant": "light" }));
        assert_eq!(after(nord, &[("look", json!(false))]), json!({}));
        let on =
            after(json!({}), &[("nightLight", json!(true)), ("dnd", json!(true)), ("mode", json!(true))]);
        assert_eq!(on, json!({ "nightLight": 3500, "dnd": true, "mode": "game" }));
        assert_eq!(after(json!({}), &[("launch", json!(true))]), json!({}), "nothing to start yet");
        let runs = [("launch.text", json!(" steam ")), ("close", json!(true))];
        let runs = after(json!({ "event": true }), &runs);
        assert_eq!(runs, json!({ "event": true, "launch": "steam", "close": true }));
        assert_eq!(
            after(runs, &[("launch", json!(false))]),
            json!({ "event": true }),
            "what's by hand stays"
        );
    }

    #[test]
    fn what_it_waits_for() {
        let cold = [("temperature.below", json!("−3,5")), ("temperature.above", json!("-10"))];
        let cold = after(json!({}), &cold);
        assert_eq!(cold, json!({ "temperature": { "below": -3.5, "above": -10 } }));
        assert_eq!(after(cold.clone(), &[("temperature.below", json!("cold"))]), cold);
        let none = [("temperature.below", json!("")), ("temperature.above", json!(""))];
        assert_eq!(after(cold, &none), json!({}));
        let wet = after(json!({ "weather": "rain" }), &[("weather.snow", json!(true))]);
        assert_eq!(wet, json!({ "weather": ["rain", "snow"] }));
        assert_eq!(after(wet, &[("weather.rain", json!(false))]), json!({ "weather": "snow" }));
        assert_eq!(after(json!({}), &[("app", json!("mpv, , vlc"))]), json!({ "app": ["mpv", "vlc"] }));
    }

    #[test]
    fn in_the_list() {
        let (mut all, mut draft, got) = (Vec::new(), Draft::default(), Got::default());
        let mut act = |all: &mut Vec<Json>, action: &str| act(all, action, &Json::Null, &mut draft, &got);
        assert_eq!(act(&mut all, "add"), Some(Done::Changed));
        all.push(json!({ "dnd": true }));
        assert_eq!((act(&mut all, "1:up"), &all[0]), (Some(Done::Changed), &json!({ "dnd": true })));
        assert_eq!(act(&mut all, "0:up"), Some(Done::Shown));
        assert_eq!((act(&mut all, "0:remove"), all.len()), (Some(Done::Changed), 1));
        assert_eq!(act(&mut all, "7:remove"), None);
    }
}
